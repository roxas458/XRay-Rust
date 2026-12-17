//! Authored eight-facet tree impostor selection (single facet, no retail blend).
#[derive(Clone,Copy,Debug)]pub struct Group{pub center:[f32;3],pub radius:f32,pub normals:[[f32;3];8]}
impl Group{
    pub fn far(self,eye:[f32;3])->bool{
        let d2=(0..3).map(|i|(self.center[i]-eye[i]).powi(2)).sum::<f32>();
        d2.is_finite()&&self.radius.is_finite()&&self.radius>0.&&d2>(self.radius*60.).max(100.).powi(2)
    }
    pub fn facet(self,eye:[f32;3])->u32{
        let dir:[f32;3]=std::array::from_fn(|i|self.center[i]-eye[i]);
        let dot=|n:[f32;3]|(0..3).map(|i|dir[i]*n[i]).sum::<f32>();
        self.normals.iter().enumerate().max_by(|(_,a),(_,b)|dot(**a).total_cmp(&dot(**b))).map_or(0,|(i,_)|i as u32)
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn authored_facet_and_range(){let mut n=[[0.,1.,0.];8];n[1]=[1.,0.,0.];n[5]=[-1.,0.,0.];let g=Group{center:[0.;3],radius:1.,normals:n};assert!(!g.far([10.,0.,0.]));assert!(g.far([200.,0.,0.]));assert_eq!(g.facet([-200.,0.,0.]),1);assert_eq!(g.facet([200.,0.,0.]),5);}
}
