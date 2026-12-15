//! Experimental direct Rust bindings to the pinned XRF libraries.
//! Use only trusted local installations; upstream decoders are not sandboxed.
use std::path::Path;
use xrf_archive::{ArchiveFileDescriptor, ArchiveProject};
use xrf_vfs::{XrayMountMode, XraySearch, XraySearchPlan};

pub const MAX_RESOURCE: usize = 64 * 1024 * 1024;

fn err(e: impl std::fmt::Display) -> String { e.to_string() }

pub struct Archives { project: ArchiveProject }
impl Archives {
    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Self { project: ArchiveProject::new(path).map_err(err)? })
    }
    pub fn files(&self) -> impl Iterator<Item = &ArchiveFileDescriptor> {
        self.project.files.values().filter(|e| !e.is_directory)
    }
    /// Exact entry name, as listed by XRF; no filesystem extraction.
    pub fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String> {
        let entry = self.files().find(|e| e.name.as_ref() == name).ok_or("archive entry missing")?;
        let limit = limit.min(MAX_RESOURCE);
        if entry.size_real as usize > limit || entry.size_compressed as usize > MAX_RESOURCE {
            return Err("archive entry exceeds read limit".into());
        }
        let bytes = self.project.read_file_bytes(name).map_err(err)?;
        if bytes.len() != entry.size_real as usize || ArchiveFileDescriptor::crc_of(&bytes) != entry.crc {
            return Err("archive entry size or CRC mismatch".into());
        }
        Ok(bytes)
    }
}

pub struct Installation { search: XraySearch }
impl Installation {
    pub fn open(root: &Path) -> Result<Self, String> {
        let search = XraySearchPlan::new()
            .with_root_mode("game", root, XrayMountMode::Installation).map_err(err)?
            .open().map_err(err)?;
        if search.is_empty() || !search.list_skipped_sources().is_empty() {
            return Err("installation mounts missing or unreadable".into());
        }
        Ok(Self { search })
    }
    pub fn read(&self, logical: &str, limit: usize) -> Result<Vec<u8>, String> {
        let limit = limit.min(MAX_RESOURCE);
        let size = self.search.read_size(logical).ok_or("resource missing or size unavailable")?;
        if size > limit as u64 { return Err("resource exceeds read limit".into()); }
        let bytes = self.search.read(logical).map_err(err)?;
        if bytes.len() > limit || bytes.len() as u64 != size { return Err("resource size changed".into()); }
        Ok(bytes)
    }
}

#[derive(Debug)]
pub struct RgbaTexture { pub width: u32, pub height: u32, pub pixels: Vec<u8> }
pub fn decode_texture(bytes: &[u8], mip: u32) -> Result<RgbaTexture, String> {
    if bytes.len() > MAX_RESOURCE { return Err("DDS too large".into()); }
    let metadata = xrf_dds::DdsFile::read_metadata_from_bytes(bytes).map_err(err)?;
    if metadata.width == 0 || metadata.height == 0 ||
        u64::from(metadata.width) * u64::from(metadata.height) > (MAX_RESOURCE / 4) as u64 {
        return Err("DDS dimensions exceed decode budget".into());
    }
    if mip >= metadata.mipmap_levels { return Err("mip level out of range".into()); }
    let file = xrf_dds::DdsFile::read_from_bytes(bytes).map_err(err)?;
    let image = file.decode_rgba(mip).map_err(err)?;
    let (width, height) = image.dimensions();
    let pixels = image.into_raw();
    if pixels.len() > MAX_RESOURCE { return Err("decoded DDS too large".into()); }
    Ok(RgbaTexture { width, height, pixels })
}

pub fn read_ogf(bytes: Vec<u8>) -> Result<xrf_ogf::OgfFile, String> {
    if bytes.len() > MAX_RESOURCE { return Err("OGF too large".into()); }
    xrf_ogf::OgfFile::read_from_bytes(bytes).map_err(err)
}
pub fn read_omf(bytes: Vec<u8>) -> Result<xrf_omf::OmfFile, String> {
    if bytes.len() > MAX_RESOURCE { return Err("OMF too large".into()); }
    xrf_omf::OmfFile::read_from_bytes(bytes).map_err(err)
}
