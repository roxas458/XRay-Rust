/// Bounds-checked reader for little-endian resource formats.
pub struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self { Self { bytes, pos: 0 } }
    pub fn remaining(&self) -> usize { self.bytes.len() - self.pos }
    pub fn position(&self) -> usize { self.pos }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or("offset overflow")?;
        let data = self.bytes.get(self.pos..end).ok_or("truncated binary data")?;
        self.pos = end;
        Ok(data)
    }
    pub fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn f32(&mut self) -> Result<f32, String> { Ok(f32::from_bits(self.u32()?)) }
    pub fn string_z(&mut self, limit: usize) -> Result<&'a [u8], String> {
        let rest = &self.bytes[self.pos..];
        let end = rest.iter().take(limit.saturating_add(1)).position(|b| *b == 0)
            .ok_or("unterminated or oversized string")?;
        let data = self.take(end + 1)?;
        Ok(&data[..end])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn endian() { assert_eq!(Reader::new(&[1,2,3,4]).u32().unwrap(), 0x04030201); }
    #[test] fn truncated() { let mut r = Reader::new(&[1]); assert!(r.u32().is_err()); assert_eq!(r.position(),0); }
    #[test] fn string() { assert_eq!(Reader::new(b"abc\0").string_z(3).unwrap(), b"abc"); }
    #[test] fn oversized() { assert!(Reader::new(b"abc\0").string_z(2).is_err()); }
    #[test] fn overflow() { let mut r = Reader::new(&[1]); r.take(1).unwrap(); assert!(r.take(usize::MAX).is_err()); }
}
