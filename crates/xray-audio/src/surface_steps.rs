//! Choose only authored, cached step sounds for the actual ground material.
use std::collections::BTreeMap;
#[derive(Default)]
pub struct SurfaceSteps{rows:BTreeMap<u16,Vec<String>>,next:BTreeMap<u16,usize>}
impl SurfaceSteps{
    pub fn new(rows:BTreeMap<u16,Vec<String>>)->Self{Self{rows,next:BTreeMap::new()}}
    pub fn next(&mut self,material:Option<u16>)->Option<&str>{
        let id=material?;let clips=self.rows.get(&id)?;if clips.is_empty(){return None;}
        let n=self.next.entry(id).or_default();let clip=&clips[*n%clips.len()];*n=n.wrapping_add(1);Some(clip)
    }
    pub fn reset(&mut self){self.next.clear();}
    pub fn len(&self)->usize{self.rows.len()}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn surface_variants_rotate_independently(){
        let mut s=SurfaceSteps::new(BTreeMap::from([(1,vec!["a".into(),"b".into()]),(2,vec!["c".into()])]));
        assert_eq!(s.next(Some(1)),Some("a"));assert_eq!(s.next(Some(2)),Some("c"));assert_eq!(s.next(Some(1)),Some("b"));assert_eq!(s.next(Some(9)),None);assert_eq!(s.next(None),None);
        s.reset();assert_eq!(s.next(Some(1)),Some("a"));
    }
}
