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
