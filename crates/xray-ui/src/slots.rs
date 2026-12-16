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
