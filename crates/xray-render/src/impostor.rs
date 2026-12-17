//! Authored eight-facet tree impostor selection (single facet, no retail blend).
#[derive(Clone,Copy,Debug)]pub struct Group{pub center:[f32;3],pub radius:f32,pub normals:[[f32;3];8]}
impl Group{
    pub fn far(self,eye:[f32;3])->bool{
        let d2=(0..3).map(|i|(self.center[i]-eye[i]).powi(2)).sum::<f32>();
        d2.is_finite()&&self.radius.is_finite()&&self.radius>0.&&d2>(self.radius*60.).max(100.).powi(2)
    }
    pub fn facet(self,eye:[f32;3])->u32{self.stable_facet(eye,None)}
    /// Retain the previous authored facet while the direction scores are nearly tied.
    pub fn stable_facet(self,eye:[f32;3],previous:Option<u32>)->u32{
        let dir:[f32;3]=std::array::from_fn(|i|self.center[i]-eye[i]);
        let dot=|n:[f32;3]|(0..3).map(|i|dir[i]*n[i]).sum::<f32>();
        let best=self.normals.iter().enumerate().max_by(|(_,a),(_,b)|dot(**a).total_cmp(&dot(**b))).map_or(0,|(i,_)|i as u32);
        let len=dir.iter().map(|x|x*x).sum::<f32>().sqrt();
        if let Some(old)=previous.filter(|&old|old<8){if len.is_finite()&&dot(self.normals[best as usize])-dot(self.normals[old as usize])<=0.035*len{return old;}}
        best
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn angular_hysteresis_keeps_near_tie(){let mut n=[[0.,-1.,0.];8];n[0]=[1.,0.,0.];n[1]=[0.,0.,1.];let g=Group{center:[0.;3],radius:1.,normals:n};assert_eq!(g.stable_facet([-100.,0.,-101.],Some(0)),0);assert_eq!(g.stable_facet([0.,0.,-200.],Some(0)),1);}
    #[test]fn authored_facet_and_range(){let mut n=[[0.,1.,0.];8];n[1]=[1.,0.,0.];n[5]=[-1.,0.,0.];let g=Group{center:[0.;3],radius:1.,normals:n};assert!(!g.far([10.,0.,0.]));assert!(g.far([200.,0.,0.]));assert_eq!(g.facet([-200.,0.,0.]),1);assert_eq!(g.facet([200.,0.,0.]),5);}
}
