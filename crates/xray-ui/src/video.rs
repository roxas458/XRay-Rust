//! Optional local OGM preview decoding. No network, downloads or bundled decoder.
use std::{io::{Read,Write},path::Path,process::{Command,Stdio}};
pub const WIDTH:u32=384;
pub const HEIGHT:u32=216;
pub const FPS:u32=8;
const FRAME:usize=WIDTH as usize*HEIGHT as usize*4;
const MAX_FRAMES:usize=64;
pub struct Clip{pub width:u32,pub height:u32,pub fps:u32,pub frames:Vec<Vec<u8>>}
pub fn ogm_header(bytes:&[u8])->bool{
    if bytes.len()<28||&bytes[..4]!=b"OggS"||bytes[4]!=0{return false;}
    let n=bytes[26] as usize;
    let Some(lace)=bytes.get(27..27+n)else{return false;};
    let size=lace.iter().take_while(|&&v|v==255).count()*255+
        usize::from(lace.iter().copied().find(|&v|v<255).unwrap_or(0));
    let Some(packet)=bytes.get(27+n..27+n+size)else{return false;};
    packet.starts_with(b"\x80theora")||packet.starts_with(b"\x01video")
}
pub fn frame_index(seconds:f64,fps:u32,len:usize)->usize{
    if !seconds.is_finite()||seconds<0.||fps==0||len==0{return 0;}
    ((seconds*fps as f64).floor().rem_euclid(len as f64)) as usize
}
pub fn decode_preview(exe:&Path,bytes:Vec<u8>)->Result<Clip,String>{
    if !exe.is_absolute()||!exe.is_file(){return Err("XRAY_FFMPEG must point to a local executable".into());}
    if bytes.len()>32*1024*1024||!ogm_header(&bytes){return Err("unsupported OGM stream".into());}
    // Bounded 8-second, low-resolution loop. Explicit opt-in local decoder.
    let mut child=Command::new(exe).args(["-nostdin","-hide_banner","-loglevel","error","-protocol_whitelist","pipe","-max_alloc","67108864","-threads","1","-f","ogg","-i","pipe:0","-an","-sn","-dn","-filter_threads","1","-t","8","-vf","scale=384:216:force_original_aspect_ratio=decrease,pad=384:216:(ow-iw)/2:(oh-ih)/2,fps=8","-frames:v","64","-f","rawvideo","-pix_fmt","rgba","pipe:1"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e|e.to_string())?;
    let mut stdin=child.stdin.take().ok_or("decoder input unavailable")?;
    let writer=std::thread::spawn(move||{let _=stdin.write_all(&bytes);});
    let stdout=child.stdout.take().ok_or("decoder output unavailable")?;
    let mut output=Vec::new();let read=stdout.take((FRAME*MAX_FRAMES+1) as u64).read_to_end(&mut output);
    if read.is_err()||output.len()>FRAME*MAX_FRAMES{let _=child.kill();}
    let status=child.wait().map_err(|e|e.to_string())?;let _=writer.join();
    read.map_err(|e|e.to_string())?;
    if !status.success()||output.is_empty()||output.len()%FRAME!=0||output.len()>FRAME*MAX_FRAMES{return Err("OGM preview decoding failed".into());}
    let frames=output.chunks_exact(FRAME).map(|p|p.to_vec()).collect();
    Ok(Clip{width:WIDTH,height:HEIGHT,fps:FPS,frames})
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn loop_frames(){assert_eq!(frame_index(1.25,8,8),2);assert_eq!(frame_index(f64::NAN,8,8),0);}
    #[test]fn theora_header(){let mut b=vec![0;28];b[..4].copy_from_slice(b"OggS");b[26]=1;b[27]=7;b.extend_from_slice(b"\x80theora");assert!(ogm_header(&b));b.pop();assert!(!ogm_header(&b));}
}


/// Validate the identification packet before creating the decoder context.
/// This accepts legacy Ogg/Theora only; other OGM codecs use the old fallback.
fn theora_dimensions(bytes:&[u8])->Result<(u32,u32),String>{
    let mut at=0usize;
    for _ in 0..64{
        let h=bytes.get(at..at+27).ok_or("truncated Ogg header")?;
        if &h[..4]!=b"OggS"||h[4]!=0{return Err("invalid Ogg header".into());}
        let n=usize::from(h[26]);let table=bytes.get(at+27..at+27+n).ok_or("truncated Ogg lacing")?;
        let body=table.iter().map(|v|usize::from(*v)).sum::<usize>();
        let data=bytes.get(at+27+n..at+27+n+body).ok_or("truncated Ogg page")?;
        if h[5]&2!=0&&data.starts_with(b"\x80theora")&&data.len()>=42{
            let w=u32::from(u16::from_be_bytes([data[10],data[11]]))*16;
            let h=u32::from(u16::from_be_bytes([data[12],data[13]]))*16;
            if w==0||h==0||w>2048||h>2048||w*h>2_097_152{return Err("Theora dimensions outside budget".into());}
            return Ok((w,h));
        }
        at+=27+n+body;if at==bytes.len(){break;}
    }
    Err("Theora identification header missing".into())
}
/// Convert tightly packed decoded Y, Cb, Cr planes using BT.601 limited range.
pub fn rgba420(data:&[u8],w:usize,h:usize,crop:[usize;4],out:[usize;2])->Result<Vec<u8>,String>{
    let [x,y,cw,ch]=crop;let [ow,oh]=out;
    if w==0||h==0||w>2048||h>2048||w%2!=0||h%2!=0||cw==0||ch==0||ow==0||oh==0||ow>1280||oh>720||x.checked_add(cw).is_none_or(|v|v>w)||y.checked_add(ch).is_none_or(|v|v>h){return Err("invalid video dimensions".into());}
    let l=w*h;let c=l/4;
    if data.len()!=l+2*c{return Err("unexpected YUV420 plane size".into());}
    let mut rgba=Vec::with_capacity(ow*oh*4);
    for j in 0..oh{for i in 0..ow{
        let sx=x+i*cw/ow;let sy=y+j*ch/oh;let p=sy*w+sx;let q=(sy/2)*(w/2)+sx/2;
        let yy=(i32::from(data[p])-16).max(0);let cb=i32::from(data[l+q])-128;let cr=i32::from(data[l+c+q])-128;
        let chan=|v:i32|((v+128)>>8).clamp(0,255) as u8;
        rgba.extend_from_slice(&[chan(298*yy+409*cr),chan(298*yy-100*cb-208*cr),chan(298*yy+516*cb),255]);
    }}Ok(rgba)
}
#[cfg(feature="gui")]
struct DecoderCore{
    source:std::sync::Arc<Vec<u8>>,
    stream:siglus_omv_decoder::TheoraVideoStream<std::io::Cursor<SharedVideo>>,
    info:siglus_omv_decoder::VideoInfo,
    pub width:u32,pub height:u32,pub fps:f64,
}
#[cfg(feature="gui")]
#[derive(Clone)]
struct SharedVideo(std::sync::Arc<Vec<u8>>);
#[cfg(feature="gui")]
impl AsRef<[u8]> for SharedVideo{fn as_ref(&self)->&[u8]{self.0.as_slice()}}
#[cfg(feature="gui")]
impl DecoderCore{
    fn open(bytes:Vec<u8>)->Result<Self,String>{
        if bytes.len()>32*1024*1024{return Err("video exceeds input budget".into());}
        let (w,h)=theora_dimensions(&bytes)?;
        let source=std::sync::Arc::new(bytes);
        let stream=siglus_omv_decoder::TheoraVideoStream::open(std::io::Cursor::new(SharedVideo(source.clone()))).map_err(|e|e.to_string())?;
        let info=stream.info();
        if info.frame_width!=w as i32||info.frame_height!=h as i32||info.pic_x.checked_add(info.width).is_none_or(|v|v>info.frame_width)||info.pic_y.checked_add(info.height).is_none_or(|v|v>info.frame_height)||info.fmt!=siglus_omv_decoder::TH_PF_420||info.width<=0||info.height<=0||info.pic_x<0||info.pic_y<0||!info.fps.is_finite()||!(1.0..=60.).contains(&info.fps){return Err("unsupported Theora picture format".into());}
        let scale=(960./f64::from(info.width)).min(540./f64::from(info.height)).min(1.);
        let width=(f64::from(info.width)*scale).round().max(1.) as u32;
        let height=(f64::from(info.height)*scale).round().max(1.) as u32;
        Ok(Self{source,stream,info,width,height,fps:info.fps})
    }
    pub fn next_frame(&mut self)->Result<Vec<u8>,String>{
        let mut frame=self.stream.read_video_frame().map_err(|e|e.to_string())?;
        if frame.is_none(){
            self.stream=siglus_omv_decoder::TheoraVideoStream::open(std::io::Cursor::new(SharedVideo(self.source.clone()))).map_err(|e|e.to_string())?;
            frame=self.stream.read_video_frame().map_err(|e|e.to_string())?;
        }
        let i=self.info;
        rgba420(&frame.ok_or("empty Theora video")?,i.frame_width as usize,i.frame_height as usize,[i.pic_x as usize,i.pic_y as usize,i.width as usize,i.height as usize],[self.width as usize,self.height as usize])
    }
}
/// Keep the large decoder context and all its temporary frames off the UI
/// thread's stack. Only small messages and heap-backed pixel buffers cross.
#[cfg(feature="gui")]
pub struct NativeVideo{
    request:std::sync::mpsc::SyncSender<()>,
    response:std::sync::mpsc::Receiver<Result<Vec<u8>,String>>,
    pub width:u32,pub height:u32,pub fps:f64,
}
#[cfg(feature="gui")]
impl NativeVideo{
    pub fn open(bytes:Vec<u8>)->Result<Self,String>{
        use std::{sync::mpsc::sync_channel,time::Duration};
        if bytes.len()>32*1024*1024{return Err("video exceeds input budget".into());}
        theora_dimensions(&bytes)?;
        let (ready_tx,ready_rx)=sync_channel::<Result<(u32,u32,f64),String>>(1);
        let (request,requests)=sync_channel::<()>(1);
        let (responses,response)=sync_channel::<Result<Vec<u8>,String>>(1);
        std::thread::Builder::new().name("xray-theora".into()).stack_size(64*1024*1024).spawn(move||{
            let mut decoder=match DecoderCore::open(bytes){
                Ok(v)=>v,
                Err(e)=>{let _=ready_tx.send(Err(e));return;}
            };
            if ready_tx.send(Ok((decoder.width,decoder.height,decoder.fps))).is_err(){return;}
            while requests.recv().is_ok(){
                let frame=decoder.next_frame();
                let failed=frame.is_err();
                if responses.send(frame).is_err()||failed{break;}
            }
        }).map_err(|e|format!("Theora worker: {e}"))?;
        let (width,height,fps)=ready_rx.recv_timeout(Duration::from_secs(30)).map_err(|e|format!("Theora initialization: {e}"))??;
        Ok(Self{request,response,width,height,fps})
    }
    pub fn next_frame(&mut self)->Result<Vec<u8>,String>{
        self.request.try_send(()).map_err(|e|format!("Theora request: {e}"))?;
        self.response.recv_timeout(std::time::Duration::from_secs(10)).map_err(|e|format!("Theora frame: {e}"))?
    }
}
#[cfg(feature="gui")]
pub enum MenuVideo{Native(NativeVideo),Preview(Clip)}
#[cfg(test)]
mod native_tests{
    use super::*;
    #[test]fn black_and_white(){assert_eq!(rgba420(&[16,235,16,235,128,128],2,2,[0,0,2,2],[2,1]).unwrap(),vec![0,0,0,255,255,255,255,255]);}
    #[test]fn crop_bounds(){assert!(rgba420(&[0;6],2,2,[1,0,2,2],[2,2]).is_err());}
    #[test]fn invalid_ident(){assert!(theora_dimensions(b"OggS").is_err());}
}

#[cfg(all(test,feature="gui"))]
mod stream_smoke{
    #[test]fn native_theora_loop(){
        let Some(path)=std::env::var_os("XRAY_TEST_THEORA") else{eprintln!("SKIP: no synthetic Theora fixture");return;};
        let mut video=super::NativeVideo::open(std::fs::read(path).unwrap()).expect("open fixture");
        assert_eq!((video.width,video.height),(64,48));
        let first=video.next_frame().expect("first frame");
        assert_eq!(first.len(),64*48*4);
        assert!(first.chunks_exact(4).any(|p|p[0]!=p[1]||p[1]!=p[2]));
        for _ in 0..20{assert_eq!(video.next_frame().expect("decode through EOF").len(),first.len());}
    }
}
