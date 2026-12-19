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
pub struct Cache<T>{entries:BTreeMap<String,Entry<T>>,budget:usize,limit:usize,used:usize,clock:u64}
impl<T> Cache<T>{
    pub fn new(byte_budget:usize,entry_limit:usize)->Self{
        Self{entries:BTreeMap::new(),budget:byte_budget,limit:entry_limit.min(4096),used:0,clock:0}
    }
    pub fn used_bytes(&self)->usize{self.used}
    pub fn len(&self)->usize{self.entries.len()}
    pub fn is_empty(&self)->bool{self.entries.is_empty()}
    pub fn info(&self,key:&str)->Option<TextureInfo>{self.entries.get(key).map(|e|e.info)}
    pub fn get(&mut self,key:&str)->Option<(&T,TextureInfo)>{
        let e=self.entries.get_mut(key)?;
        self.clock=self.clock.saturating_add(1);e.last_use=self.clock;
        Some((&e.value,e.info))
    }
    pub fn remove(&mut self,key:&str)->bool{
        if let Some(e)=self.entries.remove(key){self.used-=e.bytes;true}else{false}
    }
    /// Validate and evict before creating the new texture. A failed
    /// size validation never disturbs existing entries.
    pub fn prepare(&mut self,key:&str,info:TextureInfo)->bool{
        let Some(bytes)=info.bytes()else{return false;};
        if !valid_id(key)||bytes>self.budget||self.limit==0{return false;}
        self.remove(key);
        while self.used>self.budget-bytes||self.entries.len()>=self.limit{
            let Some(victim)=self.entries.iter().min_by_key(|(_,e)|e.last_use).map(|(k,_)|k.clone())else{return false;};
            self.remove(&victim);
        }
        true
    }
    pub fn insert(&mut self,key:&str,info:TextureInfo,value:T)->bool{
        if !self.prepare(key,info){return false;}
        let Some(bytes)=info.bytes()else{return false;};
        self.clock=self.clock.saturating_add(1);self.used+=bytes;
        self.entries.insert(key.to_owned(),Entry{value,info,bytes,last_use:self.clock});true
    }
}
#[cfg(feature="gui")]
pub mod gui{
    use super::*;
    use egui::{ColorImage,Context,FontFamily,TextureHandle,TextureId,TextureOptions};
    /// Keep a single cache per egui context. Multiple sprites share one handle.
    pub struct Resources{
        pub atlas:Atlas,
        textures:Cache<TextureHandle>,
        fonts:BTreeMap<String,FontFamily>,
    }
    impl Resources{
        pub fn new(byte_budget:usize,entry_limit:usize)->Self{
            let mut fonts=BTreeMap::new();
            fonts.insert("proportional".into(),FontFamily::Proportional);
            fonts.insert("monospace".into(),FontFamily::Monospace);
            Self{atlas:Atlas::default(),textures:Cache::new(byte_budget,entry_limit),fonts}
        }
        pub fn used_bytes(&self)->usize{self.textures.used_bytes()}
        pub fn texture_count(&self)->usize{self.textures.len()}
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
            if info.bytes()!=Some(rgba.len()){return false;}
            if self.textures.info(key)==Some(info){self.textures.get(key);return true;}
            if !self.textures.prepare(key,info){return false;}
            let [w,h]=info.size;
            let image=ColorImage::from_rgba_unmultiplied([w as usize,h as usize],rgba);
            let tex=ctx.load_texture(key,image,TextureOptions::LINEAR);
            self.textures.insert(key,info,tex)
        }
        pub fn sprite(&mut self,id:&str,rect:Rect)->Option<(TextureId,Rect,[f32;4])>{
            let sprite=self.atlas.get(id)?;
            let info=self.textures.info(&sprite.texture)?;
            let uv=sprite.uv(info.size)?;
            let dst=sprite.fit(rect)?;
            let (handle,_)=self.textures.get(&sprite.texture)?;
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
