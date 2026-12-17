//! Best-effort, versioned DDS decode cache. No original data is modified.
//! Fixed slots cap committed disk usage; corrupt/stale records are misses.
use super::{RgbaTexture,decode_texture};
use sha2::{Digest,Sha256};
use std::{collections::VecDeque,fs::{self,OpenOptions},io::{Read,Write},path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
const RAM:usize=16*1024*1024;
const SLOT:usize=4*1024*1024;
const HEADER:usize=80;
const MAGIC:&[u8;8]=b"XRRDDS03";
static TEMP:AtomicU64=AtomicU64::new(0);
fn key(bytes:&[u8],mip:u32)->[u8;32]{
    let mut h=Sha256::new();h.update(b"XRRDDS03:xrf-fdf3e918:rgba");h.update(mip.to_le_bytes());h.update(bytes);h.finalize().into()
}
fn payload_digest(width:u32,height:u32,pixels:&[u8])->[u8;32]{
    let mut h=Sha256::new();h.update(width.to_le_bytes());h.update(height.to_le_bytes());h.update(pixels);h.finalize().into()
}
fn decode_record(buf:&[u8],id:&[u8;32])->Option<RgbaTexture>{
    if buf.len()<HEADER||buf.len()>HEADER+SLOT||&buf[..8]!=MAGIC||&buf[8..40]!=id{return None;}
    let width=u32::from_le_bytes(buf[40..44].try_into().ok()?);let height=u32::from_le_bytes(buf[44..48].try_into().ok()?);
    let len=(width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if width==0||height==0||len!=buf.len()-HEADER||len>SLOT{return None;}
    let digest=payload_digest(width,height,&buf[HEADER..]);
    if buf[48..80]!=digest{return None;}
    Some(RgbaTexture{width,height,pixels:buf[HEADER..].to_vec()})
}
fn slot(dir:&Path,id:&[u8;32])->PathBuf{dir.join(format!("{:02x}.rgba",id[0]))}
fn read_slot(dir:&Path,id:&[u8;32])->Option<RgbaTexture>{
    let file=fs::File::open(slot(dir,id)).ok()?;
    if file.metadata().ok()?.len()>(HEADER+SLOT) as u64{return None;}
    let mut buf=Vec::new();file.take((HEADER+SLOT+1) as u64).read_to_end(&mut buf).ok()?;decode_record(&buf,id)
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
pub(super) struct Cache{dir:Option<PathBuf>,ram:VecDeque<((String,u32),RgbaTexture)>,bytes:usize,ram_hits:u64,disk_hits:u64,decoded:u64}
impl Cache{
    pub fn new()->Self{
        let dir=if std::env::var("XRAY_DISABLE_DISK_CACHE").as_deref()==Ok("1"){None}else{
            std::env::var_os("LOCALAPPDATA").or_else(||std::env::var_os("XDG_CACHE_HOME")).map(PathBuf::from)
                .map(|p|p.join("XRay-Rust").join("dds-v2")).filter(|p|fs::create_dir_all(p).is_ok())
        };
        Self{dir,ram:VecDeque::new(),bytes:0,ram_hits:0,disk_hits:0,decoded:0}
    }
    pub fn get(&mut self,path:&str,mip:u32,read:impl FnOnce()->Result<Vec<u8>,String>)->Result<RgbaTexture,String>{
        let index=(path.to_owned(),mip);
        if let Some(i)=self.ram.iter().position(|(k,_)|k==&index){
            let row=self.ram.remove(i).unwrap();let t=row.1.clone();self.ram.push_back(row);self.ram_hits+=1;return Ok(t);
        }
        let source=read()?;
        let id=self.dir.as_ref().map(|_|key(&source,mip));
        let cached=self.dir.as_ref().zip(id.as_ref()).and_then(|(d,k)|read_slot(d,k));
        let t=if let Some(t)=cached{self.disk_hits+=1;t}else{
            let t=decode_texture(&source,mip)?;self.decoded+=1;
            if let Some((d,k))=self.dir.as_ref().zip(id.as_ref()){let _=write_slot(d,k,&t);}t
        };
        if t.pixels.len()<=RAM/2{
            while self.bytes+t.pixels.len()>RAM{
                let Some((_,old))=self.ram.pop_front()else{break;};self.bytes-=old.pixels.len();
            }
            self.bytes+=t.pixels.len();self.ram.push_back((index,t.clone()));
        }
        Ok(t)
    }
    pub fn report(&self){println!("XRAY_DDS_CACHE: ram_hits={}; disk_hits={}; decoded={}; ram_bytes={}; disk_enabled={}",self.ram_hits,self.disk_hits,self.decoded,self.bytes,self.dir.is_some());}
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
    #[test]fn ram_hit_does_not_read_source_again(){
        let mut c=Cache{dir:None,ram:VecDeque::from([(("test".into(),0),RgbaTexture{width:1,height:1,pixels:vec![0;4]})]),bytes:4,ram_hits:0,disk_hits:0,decoded:0};
        assert_eq!(c.get("test",0,||panic!("unexpected source read")).unwrap().pixels.len(),4);assert_eq!(c.ram_hits,1);
    }
}
