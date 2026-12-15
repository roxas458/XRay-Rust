#![forbid(unsafe_code)]
pub mod archive;
pub mod binary;
pub mod ltx;
pub mod vfs;
pub use ltx::{parse_ltx, parse_ltx_bytes, Sections};

use std::path::Path;
pub fn probe(root: &Path) -> Vec<(&'static str, bool)> {
    vec![
        ("fsgame.ltx", root.join("fsgame.ltx").is_file()),
        ("gamedata", root.join("gamedata").is_dir()),
        ("resources", root.join("resources").is_dir()),
        ("db", root.join("db").is_dir()),
        ("patches", root.join("patches").is_dir()),
    ]
}
