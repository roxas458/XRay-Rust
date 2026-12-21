#![forbid(unsafe_code)]
use std::{collections::BTreeSet, path::Path, sync::Arc};
use xray_core::{cache::{BudgetCache, CacheStats}, ltx::{self, Sections}};
use xray_vfs::vfs::{relative_path, Vfs, DEFAULT_LIMIT};

pub trait ResourceSource {
    fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String>;
}
impl ResourceSource for Vfs {
    fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String> { Vfs::read(self, name, limit) }
}
#[cfg(feature = "native-xrf")]
impl ResourceSource for xray_upstream::native::Installation {
    fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String> { self.read(name, limit) }
}

pub struct ResourceManager<S> {
    source: S,
    cache: BudgetCache<String, Arc<[u8]>>,
}
impl<S: ResourceSource> ResourceManager<S> {
    pub fn new(source: S, budget: usize) -> Self {
        Self { source, cache: BudgetCache::new(budget.min(DEFAULT_LIMIT), 4096) }
    }
    pub fn load(&mut self, name: &str) -> Result<Arc<[u8]>, String> {
        let key = normalized(name)?;
        if let Some(bytes) = self.cache.get(&key) { return Ok(Arc::clone(bytes)); }
        let bytes: Arc<[u8]> = self.source.read(&key, DEFAULT_LIMIT)?.into();
        if bytes.len() > DEFAULT_LIMIT { return Err("resource exceeds size limit".into()); }
        self.cache.insert(key, Arc::clone(&bytes), bytes.len());
        Ok(bytes)
    }
    pub fn clear(&mut self) { self.cache.clear(); }
    pub fn cached_bytes(&self) -> usize { self.cache.used_bytes() }
    pub fn cache_stats(&self) -> CacheStats { self.cache.stats() }
    /// Invalidate a changed source entry without dropping unrelated assets.
    pub fn invalidate(&mut self, name: &str) -> Result<bool, String> {
        Ok(self.cache.remove(&normalized(name)?).is_some())
    }
    pub fn set_cache_budget(&mut self, bytes: usize) {
        self.cache.set_limits(bytes.min(DEFAULT_LIMIT), 4096);
    }
    pub fn ltx(&self, name: &str) -> Result<Sections, String> { load_ltx(&self.source, name) }
}
impl ResourceManager<Vfs> {
    pub fn loose(root: &Path, budget: usize) -> Result<Self, String> {
        Ok(Self::new(Vfs::from_game(root)?, budget))
    }
}
#[cfg(feature = "native-xrf")]
impl ResourceManager<xray_upstream::native::Installation> {
    pub fn installation(root: &Path, budget: usize) -> Result<Self, String> {
        Ok(Self::new(xray_upstream::native::Installation::open(root)?, budget))
    }
    pub fn texture(&mut self, name: &str, mip: u32) -> Result<xray_upstream::native::RgbaTexture, String> {
        xray_upstream::native::decode_texture(&self.load(name)?, mip)
    }
}

fn normalized(name: &str) -> Result<String, String> {
    relative_path(name)?;
    Ok(name.replace('\\', "/"))
}

// Resolve includes against the containing file. Parent steps may remain inside
// the logical root, but never escape it. Absolute paths and device names fail.
fn include_name(parent: &str, child: &str) -> Result<String, String> {
    let child = child.replace('\\', "/");
    let mut parts: Vec<&str> = parent.split('/').collect();
    parts.pop();
    for p in child.split('/') {
        match p {
            "" => return Err("absolute or empty include path".into()),
            "." => {},
            ".." => { parts.pop().ok_or("include escapes resource root")?; },
            p => { relative_path(p)?; parts.push(p); }
        }
    }
    normalized(&parts.join("/"))
}

const LTX_LIMIT: usize = 8 * 1024 * 1024;
pub fn load_ltx(source: &impl ResourceSource, name: &str) -> Result<Sections, String> {
    fn expand(source: &impl ResourceSource, name: &str, active: &mut BTreeSet<String>,
              output: &mut String, remaining: &mut usize) -> Result<(), String> {
        if active.len() >= 32 { return Err("include depth exceeded".into()); }
        let key = name.to_ascii_lowercase();
        if !active.insert(key.clone()) { return Err(format!("include cycle: {name}")); }
        *remaining = remaining.checked_sub(1).ok_or("include count exceeded")?;
        let bytes = source.read(name, LTX_LIMIT)?;
        let text = ltx::decode(&bytes)?;
        for line in text.lines() {
            let trim = line.trim();
            if let Some(rest) = trim.strip_prefix("#include") {
                let rest = rest.trim();
                let (child, tail) = rest.strip_prefix('"').and_then(|s| s.split_once('"')).ok_or("invalid include syntax")?;
                if !tail.trim().is_empty() && !tail.trim().starts_with(';') && !tail.trim().starts_with("//") {
                    return Err("invalid include suffix".into());
                }
                expand(source, &include_name(name, child)?, active, output, remaining)?;
            } else {
                if line.len().saturating_add(1) > LTX_LIMIT - output.len() {
                    return Err("expanded LTX exceeds size limit".into());
                }
                output.push_str(line); output.push('\n');
            }
        }
        active.remove(&key);
        Ok(())
    }
    let mut output = String::new();
    let mut remaining = 1024;
    expand(source, &normalized(name)?, &mut BTreeSet::new(), &mut output, &mut remaining)?;
    ltx::parse_ltx(&output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    struct Memory(BTreeMap<String, Vec<u8>>);
    impl ResourceSource for Memory {
        fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String> {
            let bytes = self.0.get(name).ok_or("missing")?;
            if bytes.len() > limit { return Err("too large".into()); }
            Ok(bytes.clone())
        }
    }
    fn memory(pairs: &[(&str, &str)]) -> Memory {
        Memory(pairs.iter().map(|(k,v)| (k.to_string(), v.as_bytes().to_vec())).collect())
    }
    #[test] fn includes_and_inheritance() {
        let s = memory(&[("configs/main.ltx", "#include \"sub/base.ltx\"\n[child]:base\nx=2"),
                         ("configs/sub/base.ltx", "[base]\ny=1")]);
        assert_eq!(load_ltx(&s,"configs/main.ltx").unwrap()["child"]["y"], "1");
    }
    #[test] fn parent_include() { assert_eq!(include_name("a/b.ltx","../c.ltx").unwrap(),"c.ltx"); }
    #[test] fn rejects_escape() { assert!(include_name("a.ltx","../c.ltx").is_err()); }
    #[test] fn rejects_absolute() { assert!(include_name("a/b.ltx","C:\\c.ltx").is_err()); }
    #[test] fn rejects_cycle() {
        let s = memory(&[("a.ltx","#include \"b.ltx\""),("b.ltx","#include \"a.ltx\"")]);
        assert!(load_ltx(&s,"a.ltx").is_err());
    }
    #[test] fn missing_include() { assert!(load_ltx(&memory(&[("a.ltx","#include \"b.ltx\"")]),"a.ltx").is_err()); }
    #[test] fn cache_reuses() {
        let mut r = ResourceManager::new(memory(&[("a/b","abc")]),4);
        let a = r.load("a/b").unwrap();
        let b = r.load("a\\b").unwrap();
        assert!(Arc::ptr_eq(&a,&b));
        assert_eq!(r.cached_bytes(),3);
    }
    #[test] fn cache_budget() {
        let mut r = ResourceManager::new(memory(&[("a","abc"),("b","xyz")]),4);
        r.load("a").unwrap(); r.load("b").unwrap();
        assert_eq!(r.cached_bytes(),3);
        r.clear(); assert_eq!(r.cached_bytes(),0);
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    struct Source;
    impl ResourceSource for Source {
        fn read(&self, _: &str, _: usize) -> Result<Vec<u8>, String> { Ok(vec![1]) }
    }
    #[test] fn zero_budget_disables_cache() {
        let mut r = ResourceManager::new(Source, 0);
        r.load("a").unwrap();
        assert_eq!(r.cached_bytes(), 0);
        assert!(r.cache.is_empty());
    }
    #[test] fn full_entry_table_evicts_only_oldest() {
        let mut r = ResourceManager::new(Source, 8192);
        for i in 0..4097 { r.load(&format!("asset{i}")).unwrap(); }
        assert_eq!(r.cache.len(),4096);
        assert_eq!(r.cached_bytes(),4096);
        assert_eq!(r.cache_stats().evictions,1);
        assert!(r.cache.peek("asset0").is_none());
        assert!(r.cache.peek("asset4096").is_some());
    }
}

#[cfg(test)]
mod resource_lru_tests {
    use super::*;
    use std::cell::Cell;
    struct Counting(Cell<u32>);
    impl ResourceSource for Counting {
        fn read(&self, _: &str, _: usize) -> Result<Vec<u8>, String> {
            self.0.set(self.0.get() + 1);
            Ok(vec![self.0.get() as u8; 3])
        }
    }

    #[test]
    fn hot_resource_survives_pressure_and_reuses_allocation() {
        let mut r = ResourceManager::new(Counting(Cell::new(0)), 6);
        let a = r.load("a").unwrap();
        let b = r.load("b").unwrap();
        assert!(Arc::ptr_eq(&a, &r.load("a").unwrap()));
        r.load("c").unwrap();
        assert!(Arc::ptr_eq(&a, &r.load("a").unwrap()));
        assert!(!Arc::ptr_eq(&b, &r.load("b").unwrap()));
        assert_eq!(r.source.0.get(), 4);
        assert_eq!(r.cache_stats().evictions, 2);
    }

    #[test]
    fn invalidation_and_budget_change_preserve_live_handles() {
        let mut r = ResourceManager::new(Counting(Cell::new(0)), 6);
        let a = r.load("dir/a").unwrap();
        let b = r.load("b").unwrap();
        assert!(r.invalidate("dir\\a").unwrap());
        assert_eq!(r.cached_bytes(), 3);
        assert!(r.invalidate("../bad").is_err());
        assert!(Arc::ptr_eq(&b, &r.load("b").unwrap()));
        let next = r.load("dir/a").unwrap();
        assert!(!Arc::ptr_eq(&a, &next));
        r.set_cache_budget(0);
        assert_eq!(r.cached_bytes(), 0);
        assert_eq!(&*a, &[1,1,1]);
        assert_eq!(&*b, &[2,2,2]);
        assert_eq!(&*next, &[3,3,3]);
        assert_eq!(r.cache_stats().evictions, 2);
    }

    #[test]
    fn oversized_payload_bypasses_cache_without_eviction() {
        struct Mixed;
        impl ResourceSource for Mixed {
            fn read(&self, name: &str, _: usize) -> Result<Vec<u8>, String> {
                Ok(vec![1; if name == "large" { 7 } else { 3 }])
            }
        }
        let mut r = ResourceManager::new(Mixed, 6);
        let a = r.load("small").unwrap();
        assert_eq!(r.load("large").unwrap().len(), 7);
        assert!(Arc::ptr_eq(&a, &r.load("small").unwrap()));
        assert_eq!(r.cache_stats().evictions, 0);
    }
}
