//! Fixed independent slots next to the explicit preview save path.
use std::path::{Path,PathBuf};
pub const SLOTS:usize=8;
pub fn path(base:&Path,slot:usize)->Result<PathBuf,String>{
    if slot>=SLOTS{return Err("invalid save slot".into());}
    if base.extension().and_then(|e|e.to_str())!=Some("xrsave"){return Err("preview saves require .xrsave extension".into());}
    if slot==0{return Ok(base.to_owned());}
    let mut name=base.file_stem().ok_or("invalid save path")?.to_os_string();
    name.push(format!(".slot-{slot}.xrsave"));Ok(base.with_file_name(name))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn slots(){let p=Path::new("session.xrsave");assert_eq!(path(p,0).unwrap(),p);assert_eq!(path(p,2).unwrap(),Path::new("session.slot-2.xrsave"));assert!(path(p,8).is_err());assert!(path(Path::new("retail.sav"),0).is_err());}
}

// Only consider slots validated by the caller; never choose retail .sav files.
pub fn latest(base:&Path,valid:impl Fn(usize)->bool)->Option<usize>{
    (0..SLOTS).filter(|&i|valid(i)).filter_map(|i|{
        let modified=std::fs::metadata(path(base,i).ok()?).ok()?.modified().ok()?;
        Some((modified,i))
    }).max().map(|(_,i)|i)
}
#[cfg(test)]
mod latest_tests{
    use super::*;
    #[test]fn no_valid_slots(){assert_eq!(latest(Path::new("unused.xrsave"),|_|false),None);}
}

fn fresh_sidecar(base:&Path,slot:usize,extension:&str)->Option<PathBuf>{
    let save=path(base,slot).ok()?;let side=save.with_extension(extension);
    let a=std::fs::metadata(&save).ok()?.modified().ok()?;let b=std::fs::metadata(&side).ok()?.modified().ok()?;
    (b>=a).then_some(side)
}
pub fn name(base:&Path,slot:usize)->Option<String>{
    use std::io::Read;
    let p=fresh_sidecar(base,slot,"xrname")?;
    let mut bytes=Vec::new();std::fs::File::open(p).ok()?.take(513).read_to_end(&mut bytes).ok()?;
    if bytes.len()>512{return None;}let n=String::from_utf8(bytes).ok()?;valid_name(&n).then_some(n)
}
pub fn valid_name(name:&str)->bool{!name.trim().is_empty()&&name.chars().count()<=64&&!name.chars().any(char::is_control)}
pub fn set_name(base:&Path,slot:usize,name:&str)->Result<(),String>{
    let p=path(base,slot)?.with_extension("xrname");let n=name.trim();
    if n.is_empty(){if p.exists(){std::fs::remove_file(p).map_err(|e|e.to_string())?;}return Ok(());}
    if !valid_name(n){return Err("invalid save name (1–64 characters)".into());}
    crate::preferences::write_bytes(&p,n.as_bytes())
}
/// Clear stale presentation metadata after a successful slot replacement.
pub fn clear_metadata(base:&Path,slot:usize)->Result<(),String>{
    let save=path(base,slot)?;let mut error=None;
    for extension in ["xrname","xrthumb"]{if let Err(e)=std::fs::remove_file(save.with_extension(extension)){if e.kind()!=std::io::ErrorKind::NotFound{error=Some(e.to_string());}}}
    error.map_or(Ok(()),Err)
}
pub const THUMB_SIDE:usize=128;
pub fn thumbnail_path(base:&Path,slot:usize)->Result<PathBuf,String>{Ok(path(base,slot)?.with_extension("xrthumb"))}
pub fn thumbnail(base:&Path,slot:usize)->Option<Vec<u8>>{
    use std::io::Read;
    let mut b=Vec::new();std::fs::File::open(fresh_sidecar(base,slot,"xrthumb")?).ok()?.take((THUMB_SIDE*THUMB_SIDE*4+1) as u64).read_to_end(&mut b).ok()?;
    (b.len()==THUMB_SIDE*THUMB_SIDE*4).then_some(b)
}
pub fn set_thumbnail(base:&Path,slot:usize,b:&[u8])->Result<(),String>{
    if b.len()!=THUMB_SIDE*THUMB_SIDE*4{return Err("invalid thumbnail size".into());}
    crate::preferences::write_bytes(&thumbnail_path(base,slot)?,b)
}
#[cfg(test)]
mod metadata_tests{use super::*;#[test]fn clearing_metadata_preserves_save_and_other_slot(){let dir=std::env::temp_dir().join(format!("xray-slot-metadata-{}-{:?}",std::process::id(),std::thread::current().id()));std::fs::create_dir_all(&dir).unwrap();let base=dir.join("session.xrsave");std::fs::write(&base,b"save").unwrap();set_name(&base,0,"old").unwrap();set_name(&base,1,"other").unwrap();set_thumbnail(&base,0,&vec![0;THUMB_SIDE*THUMB_SIDE*4]).unwrap();clear_metadata(&base,0).unwrap();assert_eq!(std::fs::read(&base).unwrap(),b"save");assert!(!base.with_extension("xrname").exists());assert!(!thumbnail_path(&base,0).unwrap().exists());assert!(path(&base,1).unwrap().with_extension("xrname").exists());clear_metadata(&base,0).unwrap();std::fs::remove_dir_all(dir).unwrap();}#[test]fn valid_display_names(){assert!(valid_name("Затон — утро"));assert!(!valid_name("bad\nname"));assert!(!valid_name(&"a".repeat(65)));}}
