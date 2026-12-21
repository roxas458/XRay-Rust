//! Best-effort, versioned DDS decode cache. No original data is modified.
//! Fixed slots cap committed disk usage; corrupt/stale records are misses.
use super::{RgbaTexture,decode_texture};
use sha2::{Digest,Sha256};
use xray_core::cache::BudgetCache;
use std::{fs::{self,OpenOptions},io::{Read,Write},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
const RAM:usize=32*1024*1024;
const SLOT:usize=4*1024*1024;
const HEADER:usize=80;
const MAGIC:&[u8;8]=b"XRRDDS03";
static TEMP:AtomicU64=AtomicU64::new(0);
fn key(bytes:&[u8],mip:u32)->[u8;32]{
    let mut h=Sha256::new();h.update(b"XRRDDS03:xrf-fdf3e918:rgba");h.update(mip.to_le_bytes());h.update(bytes);h.finalize().into()
}
fn sized_key(bytes:&[u8],side:u32)->[u8;32]{
    let mut h=Sha256::new();h.update(b"XRRDDS03:xrf-fdf3e918:nearest-rgba-v1");h.update(side.to_le_bytes());h.update(bytes);h.finalize().into()
}
/// Exact nearest sampling used by world::shrink; no filtering of authored alpha or light channels.
pub(super) fn resize(t:RgbaTexture,side:u32)->Result<RgbaTexture,String>{
    if side==0{return Err("zero texture limit".into());}
    validate_size(&t)?;
    if t.width.max(t.height)<=side{return Ok(t);}
    resize_ref(&t,side)
}
fn validate_size(t:&RgbaTexture)->Result<(),String>{
    let bytes=u64::from(t.width).checked_mul(u64::from(t.height)).and_then(|n|n.checked_mul(4));
    if t.width==0||t.height==0||bytes!=Some(t.pixels.len() as u64){return Err("invalid decoded texture".into());}
    Ok(())
}
/// Sample directly from the retained full-size image; do not clone its pixels first.
fn resize_ref(t:&RgbaTexture,side:u32)->Result<RgbaTexture,String>{
    if side==0{return Err("zero texture limit".into());}
    validate_size(t)?;
    let largest=t.width.max(t.height);
    if largest<=side{return Ok(t.clone());}
    let w=(u64::from(t.width)*u64::from(side)/u64::from(largest)).max(1) as u32;
    let h=(u64::from(t.height)*u64::from(side)/u64::from(largest)).max(1) as u32;
    let mut pixels=Vec::with_capacity(w as usize*h as usize*4);
    for y in 0..h{
        let row=(u64::from(y)*u64::from(t.height)/u64::from(h))*u64::from(t.width);
        for x in 0..w{
            let i=((row+u64::from(x)*u64::from(t.width)/u64::from(w))*4) as usize;
            pixels.extend_from_slice(&t.pixels[i..i+4]);
        }
    }
    Ok(RgbaTexture{width:w,height:h,pixels})
}
fn payload_digest(width:u32,height:u32,pixels:&[u8])->[u8;32]{
    let mut h=Sha256::new();h.update(width.to_le_bytes());h.update(height.to_le_bytes());h.update(pixels);h.finalize().into()
}
#[cfg(test)]
fn decode_record(buf:&[u8],id:&[u8;32])->Option<RgbaTexture>{
    if buf.len()<HEADER||buf.len()>HEADER+SLOT||&buf[..8]!=MAGIC||&buf[8..40]!=id{return None;}
    let width=u32::from_le_bytes(buf[40..44].try_into().ok()?);let height=u32::from_le_bytes(buf[44..48].try_into().ok()?);
    let len=(width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if width==0||height==0||len!=buf.len()-HEADER||len>SLOT{return None;}
    let digest=payload_digest(width,height,&buf[HEADER..]);
    if buf[48..80]!=digest{return None;}
    Some(RgbaTexture{width,height,pixels:buf[HEADER..].to_vec()})
}
fn slot(dir:&Path,id:&[u8;32])->PathBuf{
    let index=(u16::from(id[0])<<2)|u16::from(id[1]>>6);
    dir.join(format!("{index:03x}.rgba"))
}
fn read_slot(dir:&Path,id:&[u8;32])->Option<RgbaTexture>{
    let mut file=fs::File::open(slot(dir,id)).ok()?;
    let size=file.metadata().ok()?.len() as usize;
    if !(HEADER..=HEADER+SLOT).contains(&size){return None;}
    let mut header=[0u8;HEADER];file.read_exact(&mut header).ok()?;
    if &header[..8]!=MAGIC||&header[8..40]!=id{return None;}
    let width=u32::from_le_bytes(header[40..44].try_into().ok()?);
    let height=u32::from_le_bytes(header[44..48].try_into().ok()?);
    let len=(width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if width==0||height==0||len!=size-HEADER||len>SLOT{return None;}
    let mut pixels=vec![0;len];file.read_exact(&mut pixels).ok()?;
    let mut extra=[0u8;1];if file.read(&mut extra).ok()?!=0{return None;}
    if header[48..80]!=payload_digest(width,height,&pixels){return None;}
    Some(RgbaTexture{width,height,pixels})
}
fn write_slot(dir:&Path,id:&[u8;32],t:&RgbaTexture)->std::io::Result<()>{
    if t.pixels.len()>SLOT{return Ok(());}
    let temp=dir.join(format!("tmp-{}-{}",std::process::id(),TEMP.fetch_add(1,Ordering::Relaxed)));
    let mut file=OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result=(||{
        file.write_all(MAGIC)?;file.write_all(id)?;file.write_all(&t.width.to_le_bytes())?;file.write_all(&t.height.to_le_bytes())?;
        file.write_all(&payload_digest(t.width,t.height,&t.pixels))?;file.write_all(&t.pixels)?;drop(file);
        let target=slot(dir,id);
        // Windows rename does not replace existing files. Readers treat the
        // small replacement gap as a miss; never write into a live record.
        if fs::rename(&temp,&target).is_err(){let _=fs::remove_file(&target);fs::rename(&temp,&target)?;}Ok(())
    })();
    let _=fs::remove_file(&temp);result
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
enum Request{Mip(u32),Side(u32)}
pub(super) struct Cache{dir:Option<PathBuf>,ram:BudgetCache<(String,Request),RgbaTexture>,ram_hits:u64,disk_hits:u64,decoded:u64,slow_logs:u64,source_ms:u128,decode_ms:u128,disk_ms:u128}
impl Cache{
    pub fn new()->Self{
        let dir=if std::env::var("XRAY_DISABLE_DISK_CACHE").as_deref()==Ok("1"){None}else{
            std::env::var_os("LOCALAPPDATA").or_else(||std::env::var_os("XDG_CACHE_HOME")).map(PathBuf::from)
                .map(|p|p.join("XRay-Rust").join("dds-v3")).filter(|p|fs::create_dir_all(p).is_ok())
        };
        Self{dir,ram:BudgetCache::new(RAM,1024),ram_hits:0,disk_hits:0,decoded:0,slow_logs:0,source_ms:0,decode_ms:0,disk_ms:0}
    }
    pub fn get(&mut self,path:&str,mip:u32,read:impl FnOnce()->Result<Vec<u8>,String>)->Result<RgbaTexture,String>{
        self.get_request(path,Request::Mip(mip),read)
    }
    pub fn get_sized(&mut self,path:&str,side:u32,read:impl FnOnce()->Result<Vec<u8>,String>)->Result<RgbaTexture,String>{
        if side==0{return Err("zero texture limit".into());}
        self.get_request(path,Request::Side(side),read)
    }
    fn get_request(&mut self,path:&str,request:Request,read:impl FnOnce()->Result<Vec<u8>,String>)->Result<RgbaTexture,String>{
        let index=(path.replace('/',"\\").to_ascii_lowercase(),request);
        if let Some(t)=self.ram.get(&index){
            self.ram_hits=self.ram_hits.saturating_add(1);return Ok(t.clone());
        }
        if let Request::Side(side)=request{
            let full=(index.0.clone(),Request::Mip(0));
            if let Some(original)=self.ram.get(&full){
                let t=resize_ref(original,side)?;
                self.ram_hits=self.ram_hits.saturating_add(1);
                self.remember(index,&t);return Ok(t);
            }
        }
        let started=std::time::Instant::now();
        let phase=std::time::Instant::now();let source=read()?;let source_ms=phase.elapsed().as_millis();self.source_ms+=source_ms;
        let phase=std::time::Instant::now();
        let id=self.dir.as_ref().map(|_|match request{Request::Mip(mip)=>key(&source,mip),Request::Side(side)=>sized_key(&source,side)});
        let cached=self.dir.as_ref().zip(id.as_ref()).and_then(|(d,k)|read_slot(d,k));
        self.disk_ms+=phase.elapsed().as_millis();
        let disk_hit=cached.is_some();
        let t=if let Some(t)=cached{self.disk_hits+=1;t}else{
            let phase=std::time::Instant::now();
            let t=match request{
                Request::Mip(mip)=>decode_texture(&source,mip)?,
                Request::Side(side)=>{
                    let original=decode_texture(&source,0)?;
                    if original.pixels.len()<=4*1024*1024&&original.width.max(original.height)>side{
                        self.remember((index.0.clone(),Request::Mip(0)),&original);
                    }
                    resize(original,side)?
                }
            };
            self.decode_ms+=phase.elapsed().as_millis();self.decoded+=1;
            let phase=std::time::Instant::now();
            if let Some((d,k))=self.dir.as_ref().zip(id.as_ref()){let _=write_slot(d,k,&t);}
            self.disk_ms+=phase.elapsed().as_millis();t
        };
        let elapsed=started.elapsed().as_millis();
        if elapsed>=100&&self.slow_logs<64{
            self.slow_logs+=1;println!("XRAY_DDS_SLOW: path={path}; request={request:?}; disk_hit={disk_hit}; source_bytes={}; rgba_bytes={}; source_ms={source_ms}; total_ms={elapsed}",source.len(),t.pixels.len());
        }
        self.remember(index,&t);
        Ok(t)
    }
    fn remember(&mut self,index:(String,Request),t:&RgbaTexture){
        if t.pixels.len()>RAM/2{return;}
        self.ram.insert(index,t.clone(),t.pixels.len());
    }
    pub fn report(&self){println!("XRAY_DDS_CACHE: ram_hits={}; disk_hits={}; decoded={}; ram_bytes={}; disk_enabled={}; ram_evictions={}",self.ram_hits,self.disk_hits,self.decoded,self.ram.used_bytes(),self.dir.is_some(),self.ram.stats().evictions);println!("XRAY_DDS_TIMING: source_ms={}; decode_resize_ms={}; disk_hash_io_ms={}; slow_logs={}",self.source_ms,self.decode_ms,self.disk_ms,self.slow_logs); }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn rejects_stale_and_corrupt_payload(){
        let id=key(b"source",0);let mut b=Vec::new();b.extend(MAGIC);b.extend(id);b.extend(2u32.to_le_bytes());b.extend(1u32.to_le_bytes());b.extend(payload_digest(2,1,&[1,2,3,4,5,6,7,8]));b.extend([1,2,3,4,5,6,7,8]);
        assert_eq!(decode_record(&b,&id).unwrap().pixels,vec![1,2,3,4,5,6,7,8]);
        let mut swapped=b.clone();swapped[40..44].copy_from_slice(&1u32.to_le_bytes());swapped[44..48].copy_from_slice(&2u32.to_le_bytes());assert!(decode_record(&swapped,&id).is_none());
        assert!(decode_record(&b,&key(b"source",1)).is_none());assert!(decode_record(&b,&key(b"changed",0)).is_none());
        b[80]=9;assert!(decode_record(&b,&id).is_none());
    }
    #[test]fn sized_keys_and_slots_distinguish_variants(){
        assert_ne!(sized_key(b"source",128),sized_key(b"source",256));
        assert_ne!(sized_key(b"source",128),key(b"source",128));
        let mut a=[0u8;32];let mut b=a;b[1]=64;a[0]=0;
        assert_ne!(slot(Path::new("cache"),&a),slot(Path::new("cache"),&b));
    }
    #[test]fn resize_preserves_exact_texels_and_alpha(){
        let t=RgbaTexture{width:4,height:2,pixels:(0..32).collect()};
        let t=resize(t,2).unwrap();assert_eq!((t.width,t.height),(2,1));
        assert_eq!(t.pixels,vec![0,1,2,3,8,9,10,11]);
    }
    #[test]fn resize_rejects_overflowing_dimensions(){
        let image=RgbaTexture{width:u32::MAX,height:u32::MAX,pixels:vec![]};
        assert!(resize_ref(&image,128).is_err());
        assert!(resize(image,128).is_err());
    }
    #[test]fn full_ram_entry_serves_sized_variant_without_source_read(){
        let mut c=Cache::new();c.dir=None;
        c.remember(("textures\\test.dds".into(),Request::Mip(0)),&RgbaTexture{width:4,height:2,pixels:(0..32).collect()});
        let t=c.get_sized("Textures/test.dds",2,||panic!("unexpected source read")).unwrap();
        assert_eq!(t.pixels,vec![0,1,2,3,8,9,10,11]);
        assert_eq!(c.ram_hits,1);assert_eq!(c.ram.used_bytes(),40);
    }
    #[test]fn ram_hit_does_not_read_source_again(){
        let mut c=Cache::new();c.dir=None;
        c.remember(("test".into(),Request::Mip(0)),&RgbaTexture{width:1,height:1,pixels:vec![0;4]});
        assert_eq!(c.get("test",0,||panic!("unexpected source read")).unwrap().pixels.len(),4);assert_eq!(c.ram_hits,1);
    }
}

#[cfg(test)]
#[test]
fn decoded_payloads_share_bounded_recency_index(){
    let mut c=Cache::new();c.dir=None;c.ram.set_limits(8,2);
    let tex=RgbaTexture{width:1,height:1,pixels:vec![7;4]};
    c.remember(("a".into(),Request::Mip(0)),&tex);
    c.remember(("b".into(),Request::Mip(0)),&tex);
    c.get("a",0,||panic!("unexpected source read")).unwrap();
    c.remember(("c".into(),Request::Mip(0)),&tex);
    assert!(c.ram.peek(&("b".into(),Request::Mip(0))).is_none());
    assert!(c.ram.peek(&("a".into(),Request::Mip(0))).is_some());
    assert_eq!(c.ram.used_bytes(),8);
    assert_eq!(c.ram.stats().evictions,1);
}
