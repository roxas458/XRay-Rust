//! Legacy DXT cubemap reader for original weather sky textures. Each face
//! is decoded by the existing DDS decoder, with strict payload bounds.
use super::{Installation,RgbaTexture,decode_texture,MAX_RESOURCE};
use xrf_vfs::XrayAssetType;
fn word(data:&[u8],at:usize)->u32{u32::from_le_bytes(data[at..at+4].try_into().unwrap())}
fn set(data:&mut [u8],at:usize,value:u32){data[at..at+4].copy_from_slice(&value.to_le_bytes());}
fn layout(bytes:&[u8])->Result<(usize,usize),String>{
    if bytes.len()<128||bytes.len()>MAX_RESOURCE||&bytes[..4]!=b"DDS "||word(bytes,4)!=124||word(bytes,76)!=32{return Err("invalid cube DDS header".into());}
    let w=word(bytes,16);let h=word(bytes,12);
    if w==0||w!=h||w>2048||word(bytes,112)&0xfe00!=0xfe00||word(bytes,112)&0x200000!=0{return Err("expected complete square legacy cubemap".into());}
    let block=match &bytes[84..88]{b"DXT1"=>8,b"DXT3"|b"DXT5"=>16,_=>return Err("unsupported sky cube format".into())};
    let mip=word(bytes,28).max(1);
    if mip>32-w.leading_zeros(){return Err("invalid cube mip count".into());}
    let size=|n:u32|n.div_ceil(4) as usize*n.div_ceil(4) as usize*block;
    let top=size(w);let chain=(0..mip).map(|i|size((w>>i).max(1))).sum::<usize>();
    if bytes.len()!=128+6*chain{return Err("unexpected cube payload length".into());}
    Ok((top,chain))
}
pub fn decode_cube(bytes:&[u8])->Result<[RgbaTexture;6],String>{
    let (top,chain)=layout(bytes)?;
    let mut faces=Vec::with_capacity(6);
    for i in 0..6{
        let mut face=bytes[..128].to_vec();
        let flags=word(&face,8)&!0x20000;set(&mut face,8,flags);
        set(&mut face,20,top as u32);set(&mut face,28,1);
        set(&mut face,108,0x1000);set(&mut face,112,0);
        let at=128+i*chain;face.extend_from_slice(&bytes[at..at+top]);
        faces.push(decode_texture(&face,0)?);
    }
    faces.try_into().map_err(|_|"cube face count mismatch".into())
}
impl Installation{
    pub fn sky_cube(&self,reference:&str)->Result<[RgbaTexture;6],String>{
        let r=self.search.resolve(XrayAssetType::Dds,reference.trim().trim_matches('"')).map_err(super::err)?;
        let p=r.get_asset().ok_or("sky cube not found")?.get_logical_path().as_str().to_owned();
        decode_cube(&self.read(&p,MAX_RESOURCE)?)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn header()->Vec<u8>{
        let mut d=vec![0;128+6*16];d[..4].copy_from_slice(b"DDS ");set(&mut d,4,124);set(&mut d,76,32);
        set(&mut d,12,4);set(&mut d,16,4);set(&mut d,28,2);set(&mut d,112,0xfe00);d[84..88].copy_from_slice(b"DXT1");d
    }
    #[test]fn cube_chain(){assert_eq!(layout(&header()).unwrap(),(8,16));}
    #[test]fn incomplete_cube(){let mut d=header();d.pop();assert!(layout(&d).is_err());}
}
