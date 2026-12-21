//! Asset-independent bounded I/O and same-directory replacement for
//! application-owned data. No serialization or platform-specific dependency.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub fn read_bounded(reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes=Vec::new();
    let ceiling=u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    reader.take(ceiling).read_to_end(&mut bytes)?;
    if bytes.len()>limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData,"payload exceeds byte limit"));
    }
    Ok(bytes)
}

/// A serializer can write directly into this bounded buffer. Unlike checking
/// serialized length afterwards, an over-budget write never grows the buffer.
pub struct BoundedBytes {
    bytes: Vec<u8>,
    limit: usize,
}

impl BoundedBytes {
    pub fn new(limit: usize) -> Self { Self { bytes:Vec::new(),limit } }
    pub fn as_slice(&self) -> &[u8] { &self.bytes }
    pub fn into_inner(self) -> Vec<u8> { self.bytes }
}

impl Write for BoundedBytes {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len()>self.limit-self.bytes.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData,"payload exceeds byte limit"));
        }
        let end=self.bytes.len()+buf.len();
        if end>self.bytes.capacity() {
            let capacity=self.bytes.capacity().saturating_mul(2).max(1024).min(self.limit).max(end);
            self.bytes.try_reserve_exact(capacity-self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> { Ok(()) }
}

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn temp_path(path:&Path,id:u64)->PathBuf {
    let mut raw=path.as_os_str().to_os_string();
    raw.push(format!(".tmp-{}-{id}",std::process::id()));
    PathBuf::from(raw)
}

fn create_temp(path:&Path, sequence:&AtomicU64)->io::Result<(PathBuf,File)>{
    // A previous process may have left a file with the same PID/sequence.
    // Retry a bounded number of names; never delete a temp we didn't create.
    for _ in 0..32 {
        let id=sequence.fetch_add(1,Ordering::Relaxed);
        let tmp=temp_path(path,id);
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file)=>return Ok((tmp,file)),
            Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists,"temporary name retry limit reached"))
}

/// Stage in the same directory, flush and sync the new file, then rename.
/// On failure, leave the prior destination untouched and clean up only the
/// temp file created by this call. No delete-and-replace fallback. This does
/// not guarantee directory-entry durability after power loss.
pub fn replace_file(path:&Path,bytes:&[u8])->io::Result<()> {
    replace_with_sequence(path,bytes,&SEQUENCE)
}

fn replace_with_sequence(path:&Path,bytes:&[u8],sequence:&AtomicU64)->io::Result<()> {
    let (tmp,mut file)=create_temp(path,sequence)?;
    let staged=file.write_all(bytes).and_then(|_|file.sync_all());
    // Close before attempting rename OR removing a failed temp (Windows).
    drop(file);
    let result=staged.and_then(|_|fs::rename(&tmp,path));
    if result.is_err() { let _=fs::remove_file(&tmp); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    struct Dir(PathBuf);
    impl Dir {
        fn new()->Self{
            let nonce=SEQUENCE.fetch_add(1,Ordering::Relaxed);
            let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let dir=std::env::temp_dir().join(format!("xray-io-{}-{now}-{nonce}",std::process::id()));
            fs::create_dir(&dir).unwrap();Self(dir)
        }
    }
    impl Drop for Dir{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}

    #[test]
    fn read_limit_checks_exact_boundary_and_extra_byte(){
        assert_eq!(read_bounded(Cursor::new(b"abc"),3).unwrap(),b"abc");
        assert_eq!(read_bounded(Cursor::new(b"abcd"),3).unwrap_err().kind(),io::ErrorKind::InvalidData);
        assert!(read_bounded(Cursor::new(b""),0).unwrap().is_empty());
        assert!(read_bounded(Cursor::new(b"x"),0).is_err());
    }
    #[test]
    fn rejected_serialization_chunk_is_non_destructive(){
        let mut out=BoundedBytes::new(5);
        out.write_all(b"abc").unwrap();
        assert!(out.write_all(b"def").is_err());
        assert_eq!(out.as_slice(),b"abc");
        out.write_all(b"de").unwrap();
        assert_eq!(out.into_inner(),b"abcde");
    }
    #[test]
    fn zero_budget_accepts_only_empty_writes(){
        let mut out=BoundedBytes::new(0);
        out.write_all(b"").unwrap();
        assert!(out.write_all(b"x").is_err());
        assert!(out.as_slice().is_empty());
    }
    #[test]
    fn stale_temp_names_do_not_get_deleted_or_block_commit(){
        let dir=Dir::new();let path=dir.0.join("state");
        let sequence=AtomicU64::new(0);
        let stale=temp_path(&path,0);
        fs::write(&stale,b"stale").unwrap();
        fs::write(&path,b"old").unwrap();
        replace_with_sequence(&path,b"new",&sequence).unwrap();
        assert_eq!(fs::read(&path).unwrap(),b"new");
        assert_eq!(fs::read(&stale).unwrap(),b"stale");
        assert!(!temp_path(&path,1).exists());
    }
    #[test]
    fn failed_rename_cleans_owned_temp_and_preserves_destination(){
        let dir=Dir::new();let path=dir.0.join("directory");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("marker"),b"keep").unwrap();
        let sequence=AtomicU64::new(0);
        assert!(replace_with_sequence(&path,b"new",&sequence).is_err());
        assert_eq!(fs::read(path.join("marker")).unwrap(),b"keep");
        assert!(!temp_path(&path,0).exists());
    }
    #[test]
    fn exhausted_temp_names_preserve_previous_file(){
        let dir=Dir::new();let path=dir.0.join("state");
        let sequence=AtomicU64::new(0);
        fs::write(&path,b"old").unwrap();
        for id in 0..32{fs::write(temp_path(&path,id),b"stale").unwrap();}
        assert!(replace_with_sequence(&path,b"new",&sequence).is_err());
        assert_eq!(fs::read(&path).unwrap(),b"old");
        for id in 0..32{assert_eq!(fs::read(temp_path(&path,id)).unwrap(),b"stale");}
    }
}
