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
    pub fn visible(self,vp:Mat4)->bool{
        let t=vp.transpose();let r=t.to_cols_array_2d();
        let a=glam::Vec4::from_array(r[0]);let b=glam::Vec4::from_array(r[1]);let c=glam::Vec4::from_array(r[2]);let d=glam::Vec4::from_array(r[3]);
        [d+a,d-a,d+b,d-b,c,d-c].into_iter().all(|p|{
            let n=p.truncate();n.dot(self.center)+p.w>=-self.radius*n.length()
        })
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn identity_clip(){let b=|x,z|Bounds{center:Vec3::new(x,0.,z),radius:0.1};
        assert!(b(0.,0.5).visible(Mat4::IDENTITY));assert!(!b(2.,0.5).visible(Mat4::IDENTITY));assert!(!b(0.,-1.).visible(Mat4::IDENTITY));assert!(b(1.05,0.5).visible(Mat4::IDENTITY));}
}
