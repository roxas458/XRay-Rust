use std::{fs::{self, File}, io::Read, path::{Path, PathBuf}};

pub const DEFAULT_LIMIT: usize = 64 * 1024 * 1024;

// Portable relative paths only; reject traversal, drive letters and Windows ADS.
pub fn relative_path(input: &str) -> Result<PathBuf, String> {
    let normalized = input.replace('\\', "/");
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." || part == ".." ||
            part.ends_with('.') || part.ends_with(' ') ||
            part.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c)) {
            return Err("invalid resource path".into());
        }
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") ||
            ["COM", "LPT"].iter().any(|p| stem.strip_prefix(*p).map_or(false, |s| matches!(s, "1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9"|"¹"|"²"|"³"))) {
            return Err("reserved device name".into());
        }
        out.push(part);
    }
    Ok(out)
}

pub struct Vfs { root: PathBuf }
impl Vfs {
    pub fn from_game(root: &Path) -> Result<Self, String> {
        let game = root.canonicalize().map_err(|e| e.to_string())?;
        let data = game.join("gamedata").canonicalize().map_err(|e| e.to_string())?;
        if !data.is_dir() || !data.starts_with(&game) { return Err("invalid gamedata root".into()); }
        Ok(Self { root: data })
    }

    /// Read-only, loose-file backend. Intended for trusted, stable local game trees.
    /// Canonical containment is not a race-proof sandbox against concurrent changes.
    pub fn read(&self, path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        let relative = relative_path(path)?;
        let target = self.root.join(relative).canonicalize().map_err(|e| e.to_string())?;
        if !target.starts_with(&self.root) { return Err("resource outside gamedata".into()); }
        if !fs::metadata(&target).map_err(|e| e.to_string())?.is_file() {
            return Err("not a regular file".into());
        }
        let f = File::open(target).map_err(|e| e.to_string())?;
        let limit = max_bytes.min(DEFAULT_LIMIT);
        let mut bytes = Vec::new();
        f.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() > limit { return Err("resource exceeds size limit".into()); }
        Ok(bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn normalize() { assert_eq!(relative_path("configs\\test.ltx").unwrap(), PathBuf::from("configs").join("test.ltx")); }
    #[test] fn traversal() { for p in ["../x","a/../x","/x","C:\\x","a//b","a:stream","CON.txt","a."] { assert!(relative_path(p).is_err(), "{p}"); } }
    #[test] fn loose_read() {
        let root = std::env::temp_dir().join(format!("xray-rust-vfs-{}",std::process::id()));
        fs::create_dir(&root).unwrap();
        let data = root.join("gamedata");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("a.txt"), b"abc").unwrap();
        let v = Vfs::from_game(&root).unwrap();
        assert_eq!(v.read("a.txt",3).unwrap(), b"abc");
        assert!(v.read("a.txt",2).is_err());
        assert!(v.read("../a.txt",3).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
