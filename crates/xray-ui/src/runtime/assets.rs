//! Generic named atlas bindings and bounded texture residency.
//! Byte figures describe retained RGBA8 payloads, not driver allocations.
use std::collections::BTreeMap;
use crate::retail::Rect;

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Sprite{pub texture:String,pub x:u32,pub y:u32,pub width:u32,pub height:u32}
impl Sprite{
    pub fn uv(&self,size:[u32;2])->Option<[f32;4]>{
        let [w,h]=size;
        let right=self.x.checked_add(self.width)?;
        let bottom=self.y.checked_add(self.height)?;
        if w==0||h==0||self.width==0||self.height==0||right>w||bottom>h{return None;}
        Some([self.x as f32/w as f32,self.y as f32/h as f32,right as f32/w as f32,bottom as f32/h as f32])
    }
    pub fn fit(&self,rect:Rect)->Option<Rect>{
        if self.width==0||self.height==0{return None;}
        crate::core::fit(rect,self.width as f32/self.height as f32)
    }
}
fn valid_id(id:&str)->bool{!id.trim().is_empty()&&id.len()<=128}
#[derive(Default)]
pub struct Atlas{sprites:BTreeMap<String,Sprite>}
impl Atlas{
    pub fn register(&mut self,id:&str,sprite:Sprite)->bool{
        if !valid_id(id)||!valid_id(&sprite.texture)||sprite.width==0||sprite.height==0||
            sprite.x.checked_add(sprite.width).is_none()||sprite.y.checked_add(sprite.height).is_none()||
            (!self.sprites.contains_key(id)&&self.sprites.len()>=4096){return false;}
        self.sprites.insert(id.to_owned(),sprite);true
    }
    pub fn get(&self,id:&str)->Option<&Sprite>{self.sprites.get(id)}
    pub fn remove(&mut self,id:&str)->bool{self.sprites.remove(id).is_some()}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct TextureInfo{pub size:[u32;2],pub revision:u64}
impl TextureInfo{
    pub fn bytes(self)->Option<usize>{
        let [w,h]=self.size;
        if w==0||h==0||w>8192||h>8192{return None;}
        (w as usize).checked_mul(h as usize)?.checked_mul(4)
    }
}
struct Entry<T>{value:T,info:TextureInfo,bytes:usize,last_use:u64}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct CacheStats{pub hits:u64,pub misses:u64,pub evictions:u64,pub inserts:u64,pub bytes:usize,pub entries:usize}
pub struct Cache<T>{entries:BTreeMap<String,Entry<T>>,budget:usize,limit:usize,used:usize,clock:u64,stats:CacheStats}
impl<T> Cache<T>{
    pub fn new(byte_budget:usize,entry_limit:usize)->Self{
        Self{entries:BTreeMap::new(),budget:byte_budget,limit:entry_limit.min(4096),used:0,clock:0,stats:CacheStats::default()}
    }
    pub fn used_bytes(&self)->usize{self.used}
    pub fn stats(&self)->CacheStats{CacheStats{bytes:self.used,entries:self.entries.len(),..self.stats}}
    pub fn clear(&mut self){self.entries.clear();self.used=0;}
    pub fn len(&self)->usize{self.entries.len()}
    pub fn is_empty(&self)->bool{self.entries.is_empty()}
    pub fn info(&self,key:&str)->Option<TextureInfo>{self.entries.get(key).map(|e|e.info)}
    pub fn get(&mut self,key:&str)->Option<(&T,TextureInfo)>{
        let Some(e)=self.entries.get_mut(key)else{self.stats.misses=self.stats.misses.saturating_add(1);return None;};
        self.stats.hits=self.stats.hits.saturating_add(1);
        self.clock=self.clock.saturating_add(1);e.last_use=self.clock;
        Some((&e.value,e.info))
    }
    pub fn remove(&mut self,key:&str)->bool{
        if let Some(e)=self.entries.remove(key){self.used-=e.bytes;true}else{false}
    }
    fn evict_one(&mut self)->bool{
        let Some(victim)=self.entries.iter().min_by_key(|(_,e)|e.last_use).map(|(k,_)|k.clone())else{return false;};
        self.remove(&victim);
        self.stats.evictions=self.stats.evictions.saturating_add(1);true
    }
    pub fn set_limits(&mut self,byte_budget:usize,entry_limit:usize){
        self.budget=byte_budget;self.limit=entry_limit.min(4096);
        while self.used>self.budget||self.entries.len()>self.limit{if !self.evict_one(){break;}}
    }
    /// Validate and evict before creating the new texture. A failed
    /// size validation never disturbs existing entries.
    pub fn prepare(&mut self,key:&str,info:TextureInfo)->bool{
        let Some(bytes)=info.bytes()else{return false;};
        if !valid_id(key)||bytes>self.budget||self.limit==0{return false;}
        self.remove(key);
        while self.used>self.budget-bytes||self.entries.len()>=self.limit{
            if !self.evict_one(){return false;}
        }
        true
    }
    pub fn insert(&mut self,key:&str,info:TextureInfo,value:T)->bool{
        if !self.prepare(key,info){return false;}
        self.store_prepared(key,info,value)
    }
    fn store_prepared(&mut self,key:&str,info:TextureInfo,value:T)->bool{
        let Some(bytes)=info.bytes()else{return false;};
        if self.entries.contains_key(key)||self.entries.len()>=self.limit||bytes>self.budget.saturating_sub(self.used){return false;}
        self.stats.inserts=self.stats.inserts.saturating_add(1);
        self.clock=self.clock.saturating_add(1);self.used+=bytes;
        self.entries.insert(key.to_owned(),Entry{value,info,bytes,last_use:self.clock});true
    }
}
/// Upload throttling limits transient CPU allocations and GPU transfers.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct UploadBudget{remaining_bytes:usize,remaining_uploads:usize,pub deferred:u64}
impl Default for UploadBudget{
    fn default()->Self{Self{remaining_bytes:usize::MAX,remaining_uploads:usize::MAX,deferred:0}}
}
impl UploadBudget{
    pub fn begin(&mut self,bytes:usize,uploads:usize){self.remaining_bytes=bytes;self.remaining_uploads=uploads;}
    fn allows(&mut self,bytes:usize)->bool{
        if bytes>self.remaining_bytes||self.remaining_uploads==0{self.deferred=self.deferred.saturating_add(1);return false;}true
    }
    fn charge(&mut self,bytes:usize){self.remaining_bytes-=bytes;self.remaining_uploads-=1;}
}
#[cfg(feature="gui")]
pub mod gui{
    use super::*;
    use egui::{ColorImage,Context,FontFamily,TextureHandle,TextureId,TextureOptions};
    /// Keep a single cache per egui context. Multiple sprites share one handle.
    pub struct Resources{
        pub atlas:Atlas,
        textures:Cache<TextureHandle>,
        fonts:BTreeMap<String,FontFamily>,max_side:u32,uploads:UploadBudget,in_place_updates:u64,
    }
    impl Resources{
        pub fn new(byte_budget:usize,entry_limit:usize)->Self{
            let mut fonts=BTreeMap::new();
            fonts.insert("proportional".into(),FontFamily::Proportional);
            fonts.insert("monospace".into(),FontFamily::Monospace);
            Self{atlas:Atlas::default(),textures:Cache::new(byte_budget,entry_limit),fonts,max_side:8192,uploads:UploadBudget::default(),in_place_updates:0}
        }
        pub fn used_bytes(&self)->usize{self.textures.used_bytes()}
        pub fn texture_count(&self)->usize{self.textures.len()}
        pub fn stats(&self)->CacheStats{self.textures.stats()}
        pub fn set_budget(&mut self,bytes:usize,entries:usize){self.textures.set_limits(bytes,entries);}
        pub fn begin_upload_frame(&mut self,bytes:usize,count:usize){self.uploads.begin(bytes,count);}
        pub fn deferred_uploads(&self)->u64{self.uploads.deferred}
        pub fn in_place_updates(&self)->u64{self.in_place_updates}
        pub fn clear_textures(&mut self){self.textures.clear();}
        pub fn set_device_limit(&mut self,max_side:u32){
            self.max_side=max_side.min(8192);
            let too_large=self.textures.entries.iter().filter(|(_,e)|e.info.size.iter().any(|v|*v>self.max_side)).map(|(k,_)|k.clone()).collect::<Vec<_>>();
            for k in too_large{self.textures.remove(&k);}
        }
        /// Name a family already registered with the egui context. Font
        /// installation remains a host operation to avoid rebuilding atlases.
        pub fn font_alias(&mut self,id:&str,family:FontFamily)->bool{
            if !valid_id(id)||(!self.fonts.contains_key(id)&&self.fonts.len()>=64){return false;}
            self.fonts.insert(id.to_owned(),family);true
        }
        pub fn font(&self,id:Option<&str>)->FontFamily{
            id.and_then(|id|self.fonts.get(id)).cloned().unwrap_or(FontFamily::Proportional)
        }
        /// Revision belongs to the caller. Reusing the same revision and size
        /// intentionally reuses the upload. A changed image requires a new revision.
        pub fn upload(&mut self,ctx:&Context,key:&str,info:TextureInfo,rgba:&[u8])->bool{
            let device_side=ctx.input(|i|i.max_texture_side).min(self.max_side as usize);
            if info.size.iter().any(|v|*v as usize>device_side)||info.bytes()!=Some(rgba.len()){return false;}
            if self.textures.info(key)==Some(info){self.textures.get(key);return true;}
            if !self.uploads.allows(rgba.len()){return false;}
            let [w,h]=info.size;
            if self.textures.info(key).is_some_and(|old|old.size==info.size){
                // Same dimensions: queue a bounded sub-image update on the
                // existing texture ID, rather than freeing the atlas handle.
                let _=self.textures.get(key);
                if let Some(entry)=self.textures.entries.get_mut(key){
                    let image=ColorImage::from_rgba_unmultiplied([w as usize,h as usize],rgba);
                    entry.value.set_partial([0,0],image,TextureOptions::LINEAR);
                    entry.info=info;self.uploads.charge(rgba.len());
                    self.in_place_updates=self.in_place_updates.saturating_add(1);return true;
                }
            }
            if !self.textures.prepare(key,info){return false;}
            let image=ColorImage::from_rgba_unmultiplied([w as usize,h as usize],rgba);
            let tex=ctx.load_texture(key,image,TextureOptions::LINEAR);
            let stored=self.textures.store_prepared(key,info,tex);
            if stored{self.uploads.charge(rgba.len());}stored
        }
        pub fn sprite(&mut self,id:&str,rect:Rect)->Option<(TextureId,Rect,[f32;4])>{
            let sprite=self.atlas.get(id)?;
            let (handle,info)=self.textures.get(&sprite.texture)?;
            let uv=sprite.uv(info.size)?;
            let dst=sprite.fit(rect)?;
            Some((handle.id(),dst,uv))
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn info(revision:u64)->TextureInfo{TextureInfo{size:[2,2],revision}}
    #[test]fn shared_sprite_crop_bounds(){
        let mut a=Atlas::default();
        assert!(a.register("icon",Sprite{texture:"shared".into(),x:2,y:4,width:2,height:4}));
        let s=a.get("icon").unwrap();
        assert_eq!(s.uv([8,8]),Some([0.25,0.5,0.5,1.]));
        assert!(s.uv([3,8]).is_none());
        assert!(!a.register("bad",Sprite{texture:"shared".into(),x:u32::MAX,y:0,width:2,height:1}));
    }
    #[test]fn lru_and_byte_accounting(){
        let mut c=Cache::new(32,2);
        assert!(c.insert("a",info(1),10));assert!(c.insert("b",info(1),20));
        assert_eq!(c.get("a").map(|v|*v.0),Some(10));
        assert!(c.insert("c",info(1),30));assert!(c.info("b").is_none());assert_eq!(c.used_bytes(),32);
        assert!(c.insert("a",info(2),40));assert_eq!(c.used_bytes(),32);assert_eq!(c.info("a"),Some(info(2)));
        assert!(c.remove("c"));assert_eq!(c.used_bytes(),16);
    }
    #[test]fn rejected_allocation_keeps_cache(){
        let mut c=Cache::new(16,1);
        assert!(c.insert("valid",info(0),()));
        assert!(!c.insert("large",TextureInfo{size:[8192,8192],revision:0},()));
        assert!(c.info("valid").is_some());assert_eq!(c.used_bytes(),16);
    }
    #[test]fn invalid_dimensions(){
        assert_eq!(TextureInfo{size:[0,1],revision:0}.bytes(),None);
        assert_eq!(TextureInfo{size:[u32::MAX,1],revision:0}.bytes(),None);
    }
}

#[cfg(test)]
mod budget_tests{
    use super::*;
    #[test]fn resizing_budget_evicts_lru_and_preserves_counters(){
        let mut c=Cache::new(48,3);let i=TextureInfo{size:[2,2],revision:0};
        c.insert("a",i,());c.insert("b",i,());c.insert("c",i,());
        c.get("a");assert!(c.get("missing").is_none());
        c.set_limits(16,3);assert_eq!(c.len(),1);assert!(c.info("a").is_some());
        assert_eq!(c.stats(),CacheStats{hits:1,misses:1,evictions:2,inserts:3,bytes:16,entries:1});
        c.clear();assert_eq!(c.stats().bytes,0);assert_eq!(c.stats().evictions,2);
    }
}

#[cfg(test)]
#[test]fn upload_budget_defers_and_resets_per_frame(){
    let mut budget=UploadBudget::default();budget.begin(16,1);
    assert!(budget.allows(16));budget.charge(16);assert!(!budget.allows(1));
    budget.begin(8,2);assert!(!budget.allows(9));assert!(budget.allows(8));
    assert_eq!(budget.deferred,2);
}

#[cfg(all(test,feature="gui"))]
mod gui_upload_tests{
    use super::*;
    #[test]fn same_size_atlas_revision_reuses_texture_id_and_budget(){
        let ctx=egui::Context::default();
        let mut resources=gui::Resources::new(16,1);
        assert!(resources.atlas.register("icon",Sprite{texture:"shared".into(),x:0,y:0,width:2,height:2}));
        let info=TextureInfo{size:[2,2],revision:1};
        let rect=Rect{x:0.,y:0.,w:20.,h:20.};
        assert!(resources.upload(&ctx,"shared",info,&[255;16]));
        let first=resources.sprite("icon",rect).unwrap().0;
        resources.begin_upload_frame(16,1);
        assert!(resources.upload(&ctx,"shared",TextureInfo{revision:2,..info},&[0;16]));
        assert_eq!(resources.sprite("icon",rect).unwrap().0,first);
        assert_eq!(resources.in_place_updates(),1);assert_eq!(resources.used_bytes(),16);
        assert!(!resources.upload(&ctx,"shared",TextureInfo{revision:3,..info},&[128;16]));
        assert_eq!(resources.sprite("icon",rect).unwrap().0,first);
    }
}
