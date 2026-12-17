//! Conservative experimental HOM: direct triangle coverage and two-level
//! screen tile depth coverage. Every rejected tile must be fully covered.
//! No depth readback, no guessed occluders, no temporal false-occlusion reuse.
use super::{Mat4,Vec3,visibility::Bounds};
use glam::Vec2;
use crate::portal::{Aperture,Portal};
const EPS:f32=0.002;
const MAX_OCCLUDERS:usize=64;
const SIDE:usize=32;
const BLOCK:usize=4;
const COARSE:usize=SIDE/BLOCK;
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
    // Entirely behind-eye polygons cannot open a view. Keep full aperture
    // for mixed signs, near-plane crossings and invalid projections.
    let mut clips=p.vertices.iter().map(|&v|vp*Vec3::from_array(v).extend(1.));
    if clips.clone().all(|v|v.is_finite()&&v.w< -1.0e-4){return None;}
    if clips.any(|v|!v.is_finite()||v.w<=1e-4||v.z<=0.){return Some(Aperture::FULL);}
    let mut lo=Vec2::splat(f32::INFINITY);let mut hi=Vec2::splat(f32::NEG_INFINITY);
    for &p in &p.vertices{
        let Some(v)=project(vp,Vec3::from_array(p))else{return Some(Aperture::FULL);};
        let q=v.truncate();lo=lo.min(q);hi=hi.max(q);
    }
    Aperture{min:(lo-Vec2::splat(EPS)).to_array(),max:(hi+Vec2::splat(EPS)).to_array()}.intersect(Aperture::FULL)
}
struct Occluder{p:[Vec2;3],depth:f32,area:f32,edges:[(Vec2,Vec2,f32);3]}
fn cross(a:Vec2,b:Vec2)->f32{a.x*b.y-a.y*b.x}
impl Occluder{
    fn new(vp:Mat4,triangle:[[f32;3];3])->Option<Self>{
        let [a,b,c]=triangle.map(Vec3::from_array);
        let [a,b,c]=[project(vp,a)?,project(vp,b)?,project(vp,c)?];
        let depth=a.z.max(b.z).max(c.z);if depth>=1.{return None;}
        let p=[a.truncate(),b.truncate(),c.truncate()];
        if p.iter().all(|p|p.x< -1.)||p.iter().all(|p|p.x>1.)||p.iter().all(|p|p.y< -1.)||p.iter().all(|p|p.y>1.){return None;}
        let area=cross(p[1]-p[0],p[2]-p[0]).abs();
        if !area.is_finite()||area<0.005{return None;}
        let sign=cross(p[1]-p[0],p[2]-p[0]).signum();
        let edges=std::array::from_fn(|i|{let a=p[i];let d=p[(i+1)%3]-a;let n=Vec2::new(-d.y,d.x)*sign;let margin=EPS*d.length();(n,a,margin)});
        Some(Self{p,depth,area,edges})
    }
    fn covers(&self,q:Vec2)->bool{
        self.edges.iter().all(|(n,a,margin)|n.dot(q-*a)>*margin+0.000001)
    }
}
pub(super) struct HomFrame{vp:Mat4,occluders:Vec<Occluder>,depth:Option<TileDepth>}
impl HomFrame{
    pub fn new(vp:Mat4,triangles:&[[[f32;3];3]])->Self{
        let mut occluders=triangles.iter().filter_map(|&t|Occluder::new(vp,t)).collect::<Vec<_>>();
        if occluders.len()>MAX_OCCLUDERS{occluders.select_nth_unstable_by(MAX_OCCLUDERS,|a,b|b.area.total_cmp(&a.area));occluders.truncate(MAX_OCCLUDERS);}
        let depth=(occluders.len()>1).then(||TileDepth::new(&occluders));
        Self{vp,occluders,depth}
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
        self.depth.as_ref().is_some_and(|tiles|tiles.occluded(lo,hi,depth))||self.occluders.iter().any(|o|o.depth+EPS<depth&&corners.iter().all(|&q|o.covers(q)))
    }
}
/// A cell stores a far-depth upper bound only if a single triangle covers
/// all four corners. Combining covered cells cannot invent coverage at seams.
struct TileDepth{fine:[f32;SIDE*SIDE],coarse:[f32;COARSE*COARSE]}
fn tile(v:f32)->usize{(((v+1.)*0.5*SIDE as f32).floor() as usize).min(SIDE-1)}
fn coord(i:usize)->f32{2.*i as f32/SIDE as f32-1.}
impl TileDepth{
    fn new(occluders:&[Occluder])->Self{
        let mut fine=[f32::INFINITY;SIDE*SIDE];
        for o in occluders{
            let lo=o.p.iter().copied().fold(Vec2::splat(f32::INFINITY),Vec2::min);
            let hi=o.p.iter().copied().fold(Vec2::splat(f32::NEG_INFINITY),Vec2::max);
            if hi.x< -1.||hi.y< -1.||lo.x>1.||lo.y>1.{continue;}
            for y in tile(lo.y)..=tile(hi.y){for x in tile(lo.x)..=tile(hi.x){
                let z=&mut fine[y*SIDE+x];if o.depth>=*z{continue;}
                let (l,r,b,t)=(coord(x),coord(x+1),coord(y),coord(y+1));
                if [Vec2::new(l,b),Vec2::new(r,b),Vec2::new(l,t),Vec2::new(r,t)].into_iter().all(|p|o.covers(p)){*z=o.depth;}
            }}
        }
        let mut coarse=[0.;COARSE*COARSE];
        for y in 0..COARSE{for x in 0..COARSE{
            let mut z=0f32;
            for dy in 0..BLOCK{for dx in 0..BLOCK{z=z.max(fine[(y*BLOCK+dy)*SIDE+x*BLOCK+dx]);}}
            coarse[y*COARSE+x]=z;
        }}
        Self{fine,coarse}
    }
    fn occluded(&self,lo:Vec2,hi:Vec2,depth:f32)->bool{
        if !lo.is_finite()||!hi.is_finite()||lo.x< -1.||lo.y< -1.||hi.x>1.||hi.y>1.||lo.x>hi.x||lo.y>hi.y{return false;}
        let (x0,x1,y0,y1)=(tile(lo.x),tile(hi.x),tile(lo.y),tile(hi.y));
        for cy in y0/BLOCK..=y1/BLOCK{for cx in x0/BLOCK..=x1/BLOCK{
            if self.coarse[cy*COARSE+cx]+EPS<depth{continue;}
            for y in y0.max(cy*BLOCK)..=y1.min(cy*BLOCK+BLOCK-1){
                for x in x0.max(cx*BLOCK)..=x1.min(cx*BLOCK+BLOCK-1){
                    if self.fine[y*SIDE+x]+EPS>=depth{return false;}
                }
            }
        }}
        true
    }
}
#[cfg(test)]mod tests{
    use super::*;
    fn frame()->HomFrame{HomFrame::new(Mat4::IDENTITY,&[[[-1.,-1.,0.2],[1.,-1.,0.2],[0.,1.,0.2]]])}
    #[test]fn offscreen_occluders_are_rejected(){assert!(Occluder::new(Mat4::IDENTITY,[[2.,0.,0.2],[3.,0.,0.2],[2.,1.,0.2]]).is_none());}
    #[test]fn full_coverage_and_depth_required(){let f=frame();assert!(f.occluded(Bounds{center:Vec3::new(0.,0.,0.7),radius:0.05}));assert!(!f.occluded(Bounds{center:Vec3::new(0.,0.,0.1),radius:0.05}));assert!(!f.occluded(Bounds{center:Vec3::new(0.9,0.9,0.7),radius:0.05}));}
    #[test]fn near_crossing_and_empty_are_visible(){let f=frame();assert!(!f.occluded(Bounds{center:Vec3::new(0.,0.,0.02),radius:0.05}));assert!(!HomFrame::new(Mat4::IDENTITY,&[]).occluded(Bounds{center:Vec3::new(0.,0.,0.7),radius:0.05}));}
    #[test]fn tile_union_respects_gaps_and_far_depth(){
        let mut t=TileDepth{fine:[0.2;SIDE*SIDE],coarse:[0.2;COARSE*COARSE]};
        let lo=Vec2::new(-0.2,-0.2);let hi=Vec2::new(0.2,0.2);
        assert!(t.occluded(lo,hi,0.5));assert!(!t.occluded(lo,hi,0.1));
        t.fine[16*SIDE+16]=f32::INFINITY;t.coarse[4*COARSE+4]=f32::INFINITY;
        assert!(!t.occluded(lo,hi,0.5));
        assert!(!t.occluded(Vec2::new(-2.,0.),hi,0.5));
    }
    #[test]fn real_tile_coverage_never_fills_uncovered_corner(){
        let f=HomFrame::new(Mat4::IDENTITY,&[[[-1.,-1.,0.2],[1.,-1.,0.2],[0.,1.,0.2]],[[-1.,-1.,0.3],[1.,-1.,0.3],[0.,1.,0.3]]]);
        assert!(f.depth.as_ref().unwrap().occluded(Vec2::new(-0.05,-0.05),Vec2::new(0.05,0.05),0.7));
        assert!(!f.depth.as_ref().unwrap().occluded(Vec2::new(0.8,0.8),Vec2::new(0.9,0.9),0.7));
    }
    #[test]fn portal_behind_eye_and_forward(){
        let vp=Mat4::perspective_lh(1.2,1.0,0.1,100.);
        let back=Portal{sectors:[0,1],vertices:vec![[0.,0.,-5.],[1.,0.,-5.],[0.,1.,-5.]]};
        let front=Portal{sectors:[0,1],vertices:vec![[0.,0.,5.],[1.,0.,5.],[0.,1.,5.]]};
        assert!(portal_window(&back,vp,Vec3::ZERO).is_none());
        let a=portal_window(&front,vp,Vec3::ZERO).unwrap();assert!(a.max[0]<1.&&a.max[1]<1.);
    }
    #[test]fn portal_near_plane_fallback(){let p=Portal{sectors:[0,1],vertices:vec![[5.,0.,-0.1],[5.,1.,0.1],[6.,0.,0.1]]};assert_eq!(portal_window(&p,Mat4::IDENTITY,Vec3::ZERO),Some(Aperture::FULL));}
}
