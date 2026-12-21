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

#[cfg(test)]
mod lifecycle_integration {
    use super::*;
    use xray_core::event_queue::EventQueue;
    use game::lifecycle::{Observation,Tracker,EventKind};
    use script::ui_events::{EventQueue as LuaQueue,UiEvent,Handler};

    fn observed(id:u32,online:bool)->Observation{
        Observation{id,online,job_arrived:false,scheme:None}
    }

    #[test]
    fn snapshot_batch_backpressure_and_reset_are_consistent(){
        let mut tracker=Tracker::default();
        let mut queue=EventQueue::new(3);
        assert!(queue.try_extend(&tracker.observe([observed(1,true)]).unwrap()));
        let next=tracker.observe([observed(2,true)]).unwrap();
        assert_eq!(next.len(),4);
        assert!(!queue.try_extend(&next));
        assert_eq!(queue.len(),2);
        assert_eq!(queue.stats().rejected,4);
        assert_eq!(queue.pop().unwrap().kind,EventKind::Registered);
        assert_eq!(queue.pop().unwrap().kind,EventKind::Online);
        // Recreate the transient consumer at an explicit session boundary.
        tracker.clear();queue.reset();
        assert!(queue.try_extend(&tracker.observe([observed(7,false)]).unwrap()));
        let event=queue.pop().unwrap();assert_eq!(event.id,7);
        let mut bridge=LuaQueue::new(2);
        bridge.push(UiEvent::Activated{name:event.kind.as_str().into()}).unwrap();
        let handler=Handler::new("local event=...; return event.kind=='activated' and event.id=='registered'").unwrap();
        assert_eq!(bridge.dispatch(&handler,1)[0].1,Ok(true));
        assert_eq!(queue.stats().delivered,1);
        assert!(queue.is_empty());
    }
}
