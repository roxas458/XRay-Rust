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

#[cfg(test)]
mod shared_resource_contract {
    use super::*;
    use std::sync::Arc;
    struct SyntheticSource;
    impl resources::ResourceSource for SyntheticSource {
        fn read(&self, _: &str, _: usize) -> Result<Vec<u8>, String> { Ok(vec![255;16]) }
    }

    #[test]
    fn resources_and_ui_obey_same_recency_and_budget_contract() {
        let mut source=resources::ResourceManager::new(SyntheticSource,32);
        let mut ui=ui::runtime::assets::Cache::new(32,2);
        let info=ui::runtime::assets::TextureInfo{size:[2,2],revision:0};
        for key in ["a","b"] {
            assert!(ui.get(key).is_none());
            assert!(ui.insert(key,info,source.load(key).unwrap()));
        }
        let hot=source.load("a").unwrap();
        assert!(Arc::ptr_eq(&hot,ui.get("a").unwrap().0));
        assert!(ui.get("c").is_none());
        assert!(ui.insert("c",info,source.load("c").unwrap()));
        assert_eq!(source.cache_stats(),ui.stats());
        assert!(ui.info("b").is_none());
        source.set_cache_budget(16);
        ui.set_limits(16,2);
        assert_eq!(source.cache_stats(),ui.stats());
        assert_eq!(&*hot,&[255;16]);
    }
}
