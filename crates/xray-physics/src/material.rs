//! Authored game material coefficients indexed by CFORM material ID.
//! Only flotation currently affects the kinematic player. Rapier is not ODE.
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Surface{pub friction:f32,pub damping:f32,pub spring:f32,pub bounce:f32,pub flotation:f32,pub sound_transmission:f32}
impl Surface{
    pub fn valid(self)->bool{
        [self.friction,self.damping,self.spring].into_iter().all(|v|v.is_finite()&&(0.0..=10000.).contains(&v))&&
        [self.bounce,self.flotation,self.sound_transmission].into_iter().all(|v|v.is_finite()&&(0.0..=1.).contains(&v))
    }
}
#[derive(Default)]
pub struct Library{rows:BTreeMap<u16,Surface>}
impl Library{
    pub fn new(rows:impl IntoIterator<Item=(u16,Surface)>)->Result<Self,String>{
        let mut out=BTreeMap::new();
        for (id,m) in rows{
            if id>=16384||!m.valid()||out.insert(id,m).is_some(){return Err("invalid or duplicate game material".into());}
        }Ok(Self{rows:out})
    }
    pub fn get(&self,id:u16)->Option<&Surface>{self.rows.get(&id)}
    pub fn len(&self)->usize{self.rows.len()}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn material_ids_are_not_array_indices(){
        let m=Surface{friction:1.,damping:1.,spring:1.,bounce:0.1,flotation:0.5,sound_transmission:0.};
        let lib=Library::new([(9,m)]).unwrap();assert_eq!(lib.get(9),Some(&m));assert!(lib.get(0).is_none());
        assert!(Library::new([(9,m),(9,m)]).is_err());assert!(Library::new([(0,Surface{flotation:f32::NAN,..m})]).is_err());
    }
}
