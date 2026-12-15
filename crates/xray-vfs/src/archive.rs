use std::{fs::File, io::{Read, Seek, SeekFrom}, path::Path};
use xray_core::binary::Reader;

const COMPRESSED: u32 = 1 << 31;
const MAX_CHUNKS: usize = 100_000;
#[derive(Debug, PartialEq, Eq)]
pub struct Chunk {
    pub id: u32,
    pub compressed: bool,
    pub offset: u64,
    pub size: u32,
}

/// Experimental chunk-envelope inspection, not a DB directory decoder.
/// Payloads are skipped without allocating their advertised size.
pub fn inspect<R: Read + Seek>(mut stream: R) -> Result<Vec<Chunk>, String> {
    let len = stream.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    stream.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut pos = 0u64;
    let mut chunks = Vec::new();
    while pos < len {
        if chunks.len() >= MAX_CHUNKS { return Err("chunk count limit exceeded".into()); }
        if len - pos < 8 { return Err("truncated chunk header".into()); }
        let mut header = [0u8; 8];
        stream.read_exact(&mut header).map_err(|e| e.to_string())?;
        let mut r = Reader::new(&header);
        let tag = r.u32()?;
        let size = r.u32()?;
        let offset = pos.checked_add(8).ok_or("offset overflow")?;
        let end = offset.checked_add(u64::from(size)).ok_or("chunk overflow")?;
        if end > len { return Err("chunk exceeds file size".into()); }
        chunks.push(Chunk { id: tag & !COMPRESSED, compressed: tag & COMPRESSED != 0, offset, size });
        stream.seek(SeekFrom::Start(end)).map_err(|e| e.to_string())?;
        pos = end;
    }
    Ok(chunks)
}
pub fn inspect_file(path: &Path) -> Result<Vec<Chunk>, String> {
    if !path.is_file() { return Err("not an archive file".into()); }
    inspect(File::open(path).map_err(|e| e.to_string())?)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test] fn envelope() {
        let data = [1,0,0,128,2,0,0,0,7,8,2,0,0,0,0,0,0,0];
        let c = inspect(Cursor::new(data)).unwrap();
        assert_eq!(c, vec![Chunk{id:1,compressed:true,offset:8,size:2}, Chunk{id:2,compressed:false,offset:18,size:0}]);
    }
    #[test] fn truncated_header() { assert!(inspect(Cursor::new([1,0])).is_err()); }
    #[test] fn truncated_payload() { assert!(inspect(Cursor::new([1,0,0,0,9,0,0,0])).is_err()); }
    #[test] fn empty() { assert!(inspect(Cursor::new(Vec::<u8>::new())).unwrap().is_empty()); }
}
