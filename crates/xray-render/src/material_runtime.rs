//! Typed material routing and validation-scoped, device-local pipeline cache.
use crate::{BlendClass,DrawMode};
use std::{collections::HashMap,hash::Hash,sync::Arc};

#[derive(Clone,Copy,Debug,Hash,PartialEq,Eq)]
pub enum Variant{Opaque,Alpha,Additive,Multiply,WaterSnapshot}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum MaterialPass{ShadowDepth,GBuffer,ForwardOpaque,ForwardTransparent}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct MaterialPlan{blend:BlendClass,shadowless:bool}
impl MaterialPlan{
    pub fn new(mode:DrawMode,shadowless:bool)->Self{Self{blend:mode.blend_class(),shadowless}}
    pub fn participates(self,pass:MaterialPass)->bool{
        let opaque=self.blend==BlendClass::Opaque;
        match pass{MaterialPass::ShadowDepth=>opaque&&!self.shadowless,MaterialPass::GBuffer|MaterialPass::ForwardOpaque=>opaque,MaterialPass::ForwardTransparent=>!opaque}
    }
    pub fn variant(self,snapshot:bool)->Variant{
        match self.blend{BlendClass::Opaque=>Variant::Opaque,BlendClass::Alpha=>Variant::Alpha,BlendClass::Additive=>Variant::Additive,BlendClass::Multiply=>Variant::Multiply,BlendClass::Water if snapshot=>Variant::WaterSnapshot,BlendClass::Water=>Variant::Alpha}
    }
}
/// Pending objects may be used for initialization but are not retained until
/// the caller has successfully resolved the GPU validation scope.
pub struct Pending<K,V>{objects:Vec<(K,Arc<V>)>}
impl<K,V> Default for Pending<K,V>{fn default()->Self{Self{objects:Vec::new()}}}
pub struct PipelineCache<K,V>{objects:HashMap<K,Arc<V>>,limit:usize,hits:u64,misses:u64}
impl<K:Copy+Eq+Hash,V> PipelineCache<K,V>{
    pub fn new(limit:usize)->Self{Self{objects:HashMap::new(),limit,hits:0,misses:0}}
    pub fn get(&mut self,pending:&mut Pending<K,V>,key:K,create:impl FnOnce()->V)->Arc<V>{
        if let Some(value)=self.objects.get(&key).or_else(||pending.objects.iter().find(|(k,_)|*k==key).map(|(_,v)|v)){
            self.hits=self.hits.saturating_add(1);return value.clone();
        }
        self.misses=self.misses.saturating_add(1);
        let value=Arc::new(create());pending.objects.push((key,value.clone()));value
    }
    pub fn commit(&mut self,pending:Pending<K,V>){
        for (key,value) in pending.objects{if self.objects.len()<self.limit{self.objects.entry(key).or_insert(value);}}
    }
    pub fn stats(&self)->(usize,u64,u64){(self.objects.len(),self.hits,self.misses)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn passes_preserve_cutout_and_transparency(){
        let c=MaterialPlan::new(DrawMode::Cutout(96),false);
        assert!(c.participates(MaterialPass::ShadowDepth));assert!(c.participates(MaterialPass::GBuffer));assert!(!c.participates(MaterialPass::ForwardTransparent));
        assert!(!MaterialPlan::new(DrawMode::Opaque,true).participates(MaterialPass::ShadowDepth));
        let w=MaterialPlan::new(DrawMode::Water,false);
        assert!(!w.participates(MaterialPass::GBuffer));assert_eq!(w.variant(true),Variant::WaterSnapshot);assert_eq!(w.variant(false),Variant::Alpha);
    }
    #[test]fn cache_reuses_only_validated_variants(){
        let mut c=PipelineCache::new(4);let mut p=Pending::default();
        let a=c.get(&mut p,(1,Variant::Alpha),||12);
        assert!(Arc::ptr_eq(&a,&c.get(&mut p,(1,Variant::Alpha),||99)));
        c.commit(p);let mut p=Pending::default();
        assert!(Arc::ptr_eq(&a,&c.get(&mut p,(1,Variant::Alpha),||99)));
        assert_eq!(*c.get(&mut p,(2,Variant::Alpha),||21),21);
        drop(p);assert_eq!(c.stats(),(1,2,2));
        let mut retry=Pending::default();assert_eq!(*c.get(&mut retry,(2,Variant::Alpha),||22),22);
    }
    #[test]fn cache_capacity_is_bounded(){
        let mut c=PipelineCache::new(1);let mut p=Pending::default();
        c.get(&mut p,Variant::Opaque,||1);c.get(&mut p,Variant::Alpha,||2);c.commit(p);
        assert_eq!(c.stats().0,1);
    }
}
