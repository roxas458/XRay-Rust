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
