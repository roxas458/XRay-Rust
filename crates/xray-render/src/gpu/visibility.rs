//! Conservative sphere/frustum tests. Animated mesh bounds are not culled.
use super::{Mat4,Vec3,Vertex};
#[derive(Clone,Copy,Debug)]
pub(super) struct Bounds{pub center:Vec3,pub radius:f32}
impl Bounds{
    pub fn from_vertices(v:&[Vertex])->Self{
        let mut min=Vec3::splat(f32::INFINITY);let mut max=Vec3::splat(f32::NEG_INFINITY);
        for p in v{let p=Vec3::from_array(p.position);min=min.min(p);max=max.max(p);}
        let center=(min+max)*0.5;
        Self{center,radius:(max-min).length()*0.5+0.6}
    }
    #[cfg(test)]
    pub fn visible(self,vp:Mat4)->bool{Frustum::new(vp).visible(self)}
}
/// Extract and normalize clip planes once per view, not for each mesh.
pub(super) struct Frustum{planes:[glam::Vec4;6]}
impl Frustum{
    pub fn new(vp:Mat4)->Self{
        let t=vp.transpose();let r=t.to_cols_array_2d();
        let a=glam::Vec4::from_array(r[0]);let b=glam::Vec4::from_array(r[1]);let c=glam::Vec4::from_array(r[2]);let d=glam::Vec4::from_array(r[3]);
        Self{planes:[d+a,d-a,d+b,d-b,c,d-c].map(|p|{let l=p.truncate().length();if l.is_finite()&&l>1.0e-8{p/l}else{glam::Vec4::ZERO}})}
    }
    pub fn visible(&self,bounds:Bounds)->bool{
        self.planes.iter().all(|p|p.truncate().dot(bounds.center)+p.w>=-bounds.radius)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn identity_clip(){let b=|x,z|Bounds{center:Vec3::new(x,0.,z),radius:0.1};
        assert!(b(0.,0.5).visible(Mat4::IDENTITY));assert!(!b(2.,0.5).visible(Mat4::IDENTITY));assert!(!b(0.,-1.).visible(Mat4::IDENTITY));assert!(b(1.05,0.5).visible(Mat4::IDENTITY));}
}
