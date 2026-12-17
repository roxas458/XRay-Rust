//! Conservative horizontal swept capsule separation for graph-bound NPCs.
//! Vertical intervals reject actors on separate storeys. This is a query
//! proxy, not a dynamic rigid body or an impulse solver.
use super::Point;
const RADIUS_SUM:f32=0.56;
const HEIGHT:f32=1.78;
pub(super) fn fraction(id:u32,from:Point,to:Point,bodies:&[(u32,Point,bool)])->f32{
    if from.iter().chain(&to).any(|v|!v.is_finite()||v.abs()>1.0e6){return 0.;}
    let dx=to[0]-from[0];let dz=to[2]-from[2];
    let a=dx*dx+dz*dz;
    if a<1.0e-8{return 1.;}
    let mut result=1.0_f32;
    for &(other,p,online) in bodies{
        if other==id||!online||p.iter().any(|v|!v.is_finite()||v.abs()>1.0e6)||p[1]>=from[1].max(to[1])+HEIGHT||p[1]+HEIGHT<=from[1].min(to[1]){continue;}
        let x=from[0]-p[0];let z=from[2]-p[2];
        let b=x*dx+z*dz;let c=x*x+z*z-RADIUS_SUM*RADIUS_SUM;
        // Already overlapping: allow separation, never deeper penetration.
        if c<=0.{if b<0.{result=0.;}continue;}
        if b>=0.{continue;}
        let discriminant=b*b-a*c;if discriminant<0.{continue;}
        let hit=(-b-discriminant.sqrt())/a;
        if (0.0..=1.).contains(&hit){result=result.min((hit-0.001/a.sqrt()).max(0.));}
    }result
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn invalid_crowd_coordinates_are_isolated(){
        assert_eq!(fraction(1,[f32::NAN,0.,0.],[1.,0.,0.],&[]),0.);
        assert_eq!(fraction(1,[0.;3],[1.,0.,0.],&[(2,[f32::NAN,0.,0.],true)]),1.);
    }
    #[test]fn swept_proxy_blocks_crossing_and_allows_separation(){
        let bodies=[(2,[1.,0.,0.],true)];
        let f=fraction(1,[0.;3],[2.,0.,0.],&bodies);assert!(f>0.20&&f<0.23);
        assert_eq!(fraction(1,[0.8,0.,0.],[0.6,0.,0.],&bodies),1.);
        assert_eq!(fraction(1,[0.8,0.,0.],[0.9,0.,0.],&bodies),0.);
        assert_eq!(fraction(1,[0.,3.,0.],[2.,3.,0.],&bodies),1.);
    }
}
