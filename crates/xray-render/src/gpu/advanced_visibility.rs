//! Conservative experimental HOM: reject a batch only when one authored
//! triangle covers its entire projected padded bounding box at a nearer depth.
//! No depth readback, no guessed occluders, no temporal false-occlusion reuse.
use super::{Mat4,Vec3,visibility::Bounds};
use glam::Vec2;
use crate::portal::{Aperture,Portal};
const EPS:f32=0.002;
const MAX_OCCLUDERS:usize=64;
fn project(vp:Mat4,p:Vec3)->Option<Vec3>{
    let p=vp*p.extend(1.);
    if !p.is_finite()||p.w<=1e-4||p.z<=0.{return None;}
    let v=p.truncate()/p.w;v.is_finite().then_some(v)
}
pub(super) fn portal_near(p:&Portal,eye:Vec3)->bool{
    let (lo,hi)=p.vertices.iter().map(|&v|Vec3::from_array(v)).fold((Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY)),|(lo,hi),p|(lo.min(p),hi.max(p)));
    let delta=(lo-eye).max(eye-hi).max(Vec3::ZERO);
    delta.length_squared()<4.
}
pub(super) fn portal_window(p:&Portal,vp:Mat4,eye:Vec3)->Option<Aperture>{
    if portal_near(p,eye){return Some(Aperture::FULL);}
    let mut lo=Vec2::splat(f32::INFINITY);let mut hi=Vec2::splat(f32::NEG_INFINITY);
    for &p in &p.vertices{
        let Some(v)=project(vp,Vec3::from_array(p))else{return Some(Aperture::FULL);};
        let q=v.truncate();lo=lo.min(q);hi=hi.max(q);
    }
    Aperture{min:(lo-Vec2::splat(EPS)).to_array(),max:(hi+Vec2::splat(EPS)).to_array()}.intersect(Aperture::FULL)
}
struct Occluder{p:[Vec2;3],depth:f32,area:f32}
fn cross(a:Vec2,b:Vec2)->f32{a.x*b.y-a.y*b.x}
impl Occluder{
    fn new(vp:Mat4,triangle:[[f32;3];3])->Option<Self>{
        let [a,b,c]=triangle.map(Vec3::from_array);
        let [a,b,c]=[project(vp,a)?,project(vp,b)?,project(vp,c)?];
        let depth=a.z.max(b.z).max(c.z);if depth>=1.{return None;}
        let p=[a.truncate(),b.truncate(),c.truncate()];
        let area=cross(p[1]-p[0],p[2]-p[0]).abs();
        if !area.is_finite()||area<0.005{return None;}
        Some(Self{p,depth,area})
    }
    fn covers(&self,q:Vec2)->bool{
        let [a,b,c]=self.p;
        let sign=cross(b-a,c-a).signum();
        [(a,b),(b,c),(c,a)].into_iter().all(|(a,b)|cross(b-a,q-a)*sign>EPS*(b-a).length())
    }
}
pub(super) struct HomFrame{vp:Mat4,occluders:Vec<Occluder>}
impl HomFrame{
    pub fn new(vp:Mat4,triangles:&[[[f32;3];3]])->Self{
        let mut occluders=triangles.iter().filter_map(|&t|Occluder::new(vp,t)).collect::<Vec<_>>();
        occluders.sort_unstable_by(|a,b|b.area.total_cmp(&a.area));occluders.truncate(MAX_OCCLUDERS);
        Self{vp,occluders}
    }
    pub fn count(&self)->usize{self.occluders.len()}
    pub fn occluded(&self,b:Bounds)->bool{
        if self.occluders.is_empty()||!b.center.is_finite()||!b.radius.is_finite()||b.radius<=0.{return false;}
        let mut lo=Vec2::splat(f32::INFINITY);let mut hi=Vec2::splat(f32::NEG_INFINITY);let mut depth=f32::INFINITY;
        for x in [-1.,1.]{for y in [-1.,1.]{for z in [-1.,1.]{
            let Some(v)=project(self.vp,b.center+Vec3::new(x,y,z)*b.radius)else{return false;};
            lo=lo.min(v.truncate());hi=hi.max(v.truncate());depth=depth.min(v.z);
        }}}
        let corners=[lo,hi,Vec2::new(lo.x,hi.y),Vec2::new(hi.x,lo.y)];
        self.occluders.iter().any(|o|o.depth+EPS<depth&&corners.iter().all(|&q|o.covers(q)))
    }
}
#[cfg(test)]mod tests{
    use super::*;
    fn frame()->HomFrame{HomFrame::new(Mat4::IDENTITY,&[[[-1.,-1.,0.2],[1.,-1.,0.2],[0.,1.,0.2]]])}
    #[test]fn full_coverage_and_depth_required(){let f=frame();assert!(f.occluded(Bounds{center:Vec3::new(0.,0.,0.7),radius:0.05}));assert!(!f.occluded(Bounds{center:Vec3::new(0.,0.,0.1),radius:0.05}));assert!(!f.occluded(Bounds{center:Vec3::new(0.9,0.9,0.7),radius:0.05}));}
    #[test]fn near_crossing_and_empty_are_visible(){let f=frame();assert!(!f.occluded(Bounds{center:Vec3::new(0.,0.,0.02),radius:0.05}));assert!(!HomFrame::new(Mat4::IDENTITY,&[]).occluded(Bounds{center:Vec3::new(0.,0.,0.7),radius:0.05}));}
    #[test]fn portal_near_plane_fallback(){let p=Portal{sectors:[0,1],vertices:vec![[5.,0.,-0.1],[5.,1.,0.1],[6.,0.,0.1]]};assert_eq!(portal_window(&p,Mat4::IDENTITY,Vec3::ZERO),Some(Aperture::FULL));}
}
