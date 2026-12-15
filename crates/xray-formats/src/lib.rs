#![forbid(unsafe_code)]
use std::io::{Cursor, Read, Seek};
use xray_vfs::archive::{self, Chunk};

#[derive(Debug, PartialEq, Eq)]
pub struct DdsHeader {
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
    pub fourcc: [u8; 4],
    pub dxgi_format: Option<u32>,
    pub payload_offset: usize,
}

/// Metadata only; does not validate or decode pixel payloads.
pub fn dds_header(data: &[u8]) -> Result<DdsHeader, String> {
    use xray_core::binary::Reader;
    if data.len() < 128 || &data[..4] != b"DDS " { return Err("invalid or truncated DDS".into()); }
    let field = |at: usize| Reader::new(&data[at..]).u32();
    if field(4)? != 124 || field(76)? != 32 { return Err("invalid DDS header size".into()); }
    let height = field(12)?;
    let width = field(16)?;
    if width == 0 || height == 0 { return Err("zero DDS dimensions".into()); }
    let mip_count = field(28)?.max(1);
    let fourcc: [u8; 4] = data[84..88].try_into().map_err(|_| "invalid FourCC")?;
    let dx10 = field(80)? & 4 != 0 && &fourcc == b"DX10";
    let (dxgi_format, payload_offset) = if dx10 {
        if data.len() < 148 { return Err("truncated DX10 header".into()); }
        if field(140)? == 0 { return Err("zero DX10 array size".into()); }
        (Some(field(128)?), 148)
    } else { (None, 128) };
    Ok(DdsHeader { width, height, mip_count, fourcc, dxgi_format, payload_offset })
}

/// Generic chunk inspection shared by OGF/OMF; no geometry or motion decoding.
pub fn model_chunks<R: Read + Seek>(stream: R) -> Result<Vec<Chunk>, String> {
    let chunks = archive::inspect(stream)?;
    if chunks.is_empty() { return Err("empty model or motion stream".into()); }
    Ok(chunks)
}
pub fn model_chunks_bytes(data: &[u8]) -> Result<Vec<Chunk>, String> {
    model_chunks(Cursor::new(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn header() -> Vec<u8> {
        let mut b = vec![0;128];
        b[..4].copy_from_slice(b"DDS ");
        for (i,v) in [(4,124u32),(12,64),(16,128),(28,1),(76,32),(80,4)] {
            b[i..i+4].copy_from_slice(&v.to_le_bytes());
        }
        b[84..88].copy_from_slice(b"DXT1"); b
    }
    #[test] fn dds() { let h=dds_header(&header()).unwrap(); assert_eq!((h.width,h.height,h.payload_offset),(128,64,128)); }
    #[test] fn short() { assert!(dds_header(b"DDS ").is_err()); }
    #[test] fn zero_width() { let mut b=header(); b[16..20].fill(0); assert!(dds_header(&b).is_err()); }
    #[test] fn dx10_short() { let mut b=header(); b[84..88].copy_from_slice(b"DX10"); assert!(dds_header(&b).is_err()); }
    #[test] fn dx10() { let mut b=header(); b.resize(148,0); b[84..88].copy_from_slice(b"DX10"); b[128..132].copy_from_slice(&71u32.to_le_bytes()); b[140..144].copy_from_slice(&1u32.to_le_bytes()); assert_eq!(dds_header(&b).unwrap().dxgi_format,Some(71)); }
    #[test] fn chunks() { assert_eq!(model_chunks_bytes(&[1,0,0,0,0,0,0,0]).unwrap()[0].id,1); }
    #[test] fn malformed_chunks() { assert!(model_chunks_bytes(&[1,0,0,0,2,0,0,0]).is_err()); }
    #[test] fn empty_chunks() { assert!(model_chunks_bytes(&[]).is_err()); }
}
