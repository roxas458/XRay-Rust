#![forbid(unsafe_code)]
use std::{collections::BTreeMap,io::Cursor};
use kira::sound::static_sound::StaticSoundData;
pub mod weather;
pub mod ambient;
pub mod surface_steps;
#[cfg(feature="output")]
pub mod playback;

pub const MAX_OGG:usize=8*1024*1024;
pub const MAX_FRAMES:usize=48_000*90;
pub const MENU_DECODE_BYTES:usize=48*1024*1024;
pub const MENU_BANK_BYTES:usize=56*1024*1024;
pub fn decode(bytes:Vec<u8>)->Result<StaticSoundData,String>{decode_bounded(bytes,MAX_FRAMES)}
/// Longer authored menu tracks have a separate, bounded decode budget.
pub fn decode_menu(bytes:Vec<u8>)->Result<StaticSoundData,String>{
    let mut sound=decode_bounded(bytes,48_000*240)?;
    // Decimate long music only as needed to fit the shared UI cache. The
    // two-sample average preserves duration; effects retain their rate.
    while std::mem::size_of_val(sound.frames.as_ref())>MENU_DECODE_BYTES&&sound.sample_rate>=32_000&&sound.sample_rate%2==0{
        sound.frames=sound.frames.chunks(2).map(|p|if p.len()==2{(p[0]+p[1])*0.5}else{p[0]}).collect::<Vec<_>>().into();sound.sample_rate/=2;
    }
    if std::mem::size_of_val(sound.frames.as_ref())>MENU_DECODE_BYTES{return Err("menu decoded cache budget exceeded".into());}Ok(sound)
}
fn decode_bounded(bytes:Vec<u8>,max_frames:usize)->Result<StaticSoundData,String>{
    if bytes.len()>MAX_OGG||!bytes.starts_with(b"OggS"){return Err("invalid or oversized OGG".into());}
    // Check granule positions before decoding to reject very long trusted game assets.
    let mut at=0;let mut pages=0;let mut serial=None;
    while at<bytes.len(){
        let h=bytes.get(at..at+27).ok_or("truncated OGG page")?;
        if &h[..4]!=b"OggS"||h[4]!=0{return Err("invalid OGG page".into());}
        let stream=u32::from_le_bytes(h[14..18].try_into().unwrap());
        if serial.is_some_and(|s|s!=stream){return Err("multiple OGG streams unsupported".into());}
        serial=Some(stream);
        let granule=u64::from_le_bytes(h[6..14].try_into().unwrap());
        if granule!=u64::MAX&&granule>max_frames as u64{return Err("OGG frame budget exceeded".into());}
        let n=h[26] as usize;
        let lacing=bytes.get(at+27..at+27+n).ok_or("truncated OGG lacing")?;
        let body:usize=lacing.iter().map(|&x|usize::from(x)).sum();
        at=at.checked_add(27+n+body).ok_or("OGG length overflow")?;
        if at>bytes.len(){return Err("truncated OGG payload".into());}
        pages+=1;if pages>100_000{return Err("OGG page budget exceeded".into());}
    }
    let sound=StaticSoundData::from_cursor(Cursor::new(bytes)).map_err(|e|format!("{e:?}"))?;
    if sound.sample_rate==0||sound.sample_rate>192_000||sound.frames.is_empty()||sound.frames.len()>max_frames{return Err("decoded sound exceeds budget".into());}
    Ok(sound)
}
/// Cheap range rejection before allocating a spatial emitter. Unknown listener
/// position preserves playback during initialization.
pub(crate) fn in_listener_range(listener:Option<[f32;3]>,source:[f32;3],range:f32)->bool{
    listener.is_none_or(|p|p.iter().zip(source).map(|(a,b)|(*a-b).powi(2)).sum::<f32>()<range*range)
}
pub struct Bank{clips:BTreeMap<String,StaticSoundData>,bytes:usize,budget:usize}
impl Bank{
    pub fn new(budget:usize)->Self{Self{clips:BTreeMap::new(),bytes:0,budget:budget.min(64*1024*1024)}}
    pub fn insert(&mut self,key:String,data:StaticSoundData)->Result<(),String>{
        if self.clips.contains_key(&key){return Ok(());}
        let cost=std::mem::size_of_val(data.frames.as_ref());
        if cost==0||data.sample_rate==0||data.sample_rate>192_000||self.clips.len()>=256||cost>self.budget.saturating_sub(self.bytes){return Err("audio cache budget exceeded".into());}
        self.bytes+=cost;self.clips.insert(key,data);Ok(())
    }
    pub fn get(&self,key:&str)->Option<&StaticSoundData>{self.clips.get(key)}
    pub fn len(&self)->usize{self.clips.len()}
    pub fn bytes(&self)->usize{self.bytes}
}
#[derive(Default)]
pub struct Footsteps{last:Option<[f32;3]>,distance:f32}
impl Footsteps{
    pub fn update(&mut self,p:[f32;3],grounded:bool)->bool{
        if p.iter().any(|v|!v.is_finite()){self.last=None;self.distance=0.;return false;}
        if !grounded{self.last=None;self.distance=0.;return false;}
        let old=self.last.replace(p);
        let Some(old)=old else{return false;};
        let d=((p[0]-old[0]).powi(2)+(p[2]-old[2]).powi(2)).sqrt();
        if d>2.{self.distance=0.;return false;}
        self.distance+=d;if self.distance>=0.85{self.distance%=0.85;true}else{false}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn spatial_range_rejects_only_known_inaudible_sources(){
        assert!(in_listener_range(None,[100.,0.,0.],5.));
        assert!(in_listener_range(Some([0.;3]),[3.,0.,4.],6.));
        assert!(!in_listener_range(Some([0.;3]),[3.,0.,4.],5.));
    }
    #[test]fn menu_decode_still_rejects_bad_ogg(){assert!(decode_menu(vec![0;30]).is_err());}
    #[test]fn rejects_bad_ogg(){assert!(decode(vec![0;30]).is_err());assert!(decode(b"OggS".to_vec()).is_err());}
    #[test]fn footsteps_ground_only(){let mut f=Footsteps::default();assert!(!f.update([0.;3],true));assert!(!f.update([0.5,0.,0.],true));assert!(f.update([1.,0.,0.],true));assert!(!f.update([2.,0.,0.],false));}
    #[test]fn no_airborne_distance_on_landing(){let mut f=Footsteps::default();f.update([0.;3],true);f.update([0.5,1.,0.],false);assert!(!f.update([1.5,0.,0.],true));assert!(!f.update([2.,0.,0.],true));assert!(f.update([2.5,0.,0.],true));}
    #[test]fn no_teleport_step(){let mut f=Footsteps::default();f.update([0.;3],true);assert!(!f.update([20.,0.,0.],true));}
}


/// Half-rate ambient cache for long clips. Keep explicit effects and voices at
/// their original sample rate; pair averaging is a low-cost anti-alias filter.
pub fn compact_ambient(mut data:StaticSoundData)->StaticSoundData{
    if data.sample_rate>=44_100&&data.sample_rate%2==0&&data.duration().as_secs_f32()>2.&&data.frames.len()>1{
        data.frames=data.frames.chunks(2).map(|p|if p.len()==2{(p[0]+p[1])*0.5}else{p[0]}).collect::<Vec<_>>().into();
        data.sample_rate/=2;
    }
    data
}


/// Reconstruct the legacy two-mono-file music representation without
/// altering original sound files. Reject mismatched sample rates/lengths.
pub fn stereo_pair(mut left:StaticSoundData,right:StaticSoundData)->Result<StaticSoundData,String>{
    if left.sample_rate!=right.sample_rate||left.frames.len()!=right.frames.len()||left.frames.is_empty(){return Err("menu stereo pair mismatch".into());}
    let frames=left.frames.iter().zip(right.frames.iter()).map(|(l,r)|{
        let mut frame=*l;
        frame.left=(l.left+l.right)*0.5;
        frame.right=(r.left+r.right)*0.5;
        frame
    }).collect::<Vec<_>>();
    left.frames=frames.into();Ok(left)
}
