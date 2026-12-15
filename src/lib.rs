#![forbid(unsafe_code)]
pub use xray_core::{binary, ltx};
pub use xray_vfs::{archive, vfs};
pub use xray_formats as formats;
pub use xray_upstream as upstream;
pub use xray_resources as resources;
pub use xray_render as render;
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

pub use xray_physics as physics;

pub use xray_game as game;

pub use xray_alife as alife;

pub use xray_script as script;

pub use xray_audio as audio;

pub use xray_ui as ui;
