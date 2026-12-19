//! Bounded procedural layer for nearby idle, walking and running humanoids.
//! Uses exact OGF bone names and preserves authored swing poses.
use glam::Vec3;
use xray_game::{Motion,skeleton::{Rig,Joint,apply_additive}};
use xray_physics::CollisionWorld;
fn to_world(p:Vec3,origin:Vec3,s:f32,c:f32)->Vec3{
    origin+Vec3::new(c*p.x-s*p.z,p.y,-s*p.x-c*p.z)
}
fn to_local(p:Vec3,origin:Vec3,s:f32,c:f32)->Vec3{
    let p=p-origin;Vec3::new(c*p.x-s*p.z,p.y,-s*p.x-c*p.z)
}
fn smooth(current:f32,target:f32,dt:f32,speed:f32)->f32{
    current+(target-current)*(1.-(-dt.clamp(0.,0.25)*speed).exp())
}
#[derive(Default)]
pub(super) struct IkState{look:f32,pelvis:f32,feet:[FootLock;2]}
#[derive(Default)]
struct FootLock{point:Option<Vec3>,age:f32}
impl FootLock{
    fn update(&mut self,contact:Option<Vec3>,dt:f32,max_drift:f32,max_age:f32)->Option<Vec3>{
        let Some(p)=contact.filter(|p|p.is_finite()) else{*self=Self::default();return None;};
        self.age+=dt.clamp(0.,0.25);
        if self.point.is_none_or(|old|old.distance(p)>max_drift)||self.age>max_age{self.point=Some(p);self.age=0.;}
        self.point
    }
}
struct Contact{upper:usize,lower:usize,tip:usize,target:Vec3,normal:Vec3,dy:f32}
pub(super) fn apply(rig:&Rig,pose:&mut Vec<Joint>,origin:[f32;3],yaw:f32,observer:[f32;3],world:&CollisionWorld,motion:Motion,dt:f32,state:&mut IkState){
    let origin=Vec3::from_array(origin);let observer=Vec3::from_array(observer);
    if !origin.is_finite()||!observer.is_finite()||!yaw.is_finite()||!dt.is_finite()||dt<0.{*state=IkState::default();return;}
    let walking=motion!=Motion::Idle;let running=motion==Motion::Run;
    let (s,c)=yaw.sin_cos();
    let Some(current)=rig.world_pose(pose)else{return;};
    let mut correction=pose.clone();let mut mask=vec![0.;pose.len()];
    let mut contacts=Vec::with_capacity(2);
    for (index,side) in ["l","r"].into_iter().enumerate(){
        let lock=&mut state.feet[index];
        let (Some(upper),Some(lower),Some(tip))=(rig.named_joint(&format!("bip01_{side}_thigh")),rig.named_joint(&format!("bip01_{side}_calf")),rig.named_joint(&format!("bip01_{side}_foot")))else{continue;};
        if rig.parent(tip)!=Some(lower)||rig.parent(lower)!=Some(upper){continue;}
        let ankle=to_world(current[tip].w_axis.truncate(),origin,s,c);
        let Some(height)=rig.bind_height(tip)else{continue;};let offset=height.clamp(0.02,0.18);
        let contact=ankle-Vec3::Y*offset;
        // A low animated foot is a conservative stance approximation.
        // Leave lifted swing feet alone; no authored contact curves yet.
        if walking&&current[tip].w_axis.y>height+(if running{0.025}else{0.055}){lock.update(None,dt,0.,0.);continue;}
        let Some((ground,normal))=world.npc_foot_contact(contact.to_array())else{lock.update(None,dt,0.,0.);continue;};
        let dy=ground[1]-contact.y;
        if dy.abs()>(if running{0.035}else if walking{0.07}else{0.14}){lock.update(None,dt,0.,0.);continue;}
        if walking&&dy<(if running{-0.015}else{-0.035}){lock.update(None,dt,0.,0.);continue;}
        let hit=Vec3::from_array(ground);
        let planted=lock.update(Some(hit),dt,if running{0.05}else if walking{0.10}else{0.12},if running{0.10}else if walking{0.20}else{0.5}).unwrap_or(hit);
        // Recheck the locked position against current collision geometry;
        // release on surface loss or a changed surface height.
        let (point,n)=match world.npc_foot_contact(planted.to_array()){
            Some((p,n)) if (p[1]-planted.y).abs()<0.025=>(Vec3::from_array(p),Vec3::from_array(n)),
            _=>{lock.update(None,dt,0.,0.);(hit,Vec3::from_array(normal))}
        };
        contacts.push(Contact{upper,lower,tip,target:to_local(point+Vec3::Y*offset,origin,s,c),normal:to_local(n,Vec3::ZERO,s,c),dy});
    }
    let desired=if !running&&contacts.len()==2{contacts.iter().map(|p|p.dy).fold(0.,f32::min).clamp(-0.06,0.)}else{0.};
    state.pelvis=smooth(state.pelvis,desired,dt,9.);
    if let Some(i)=rig.named_joint("bip01_pelvis"){
        if rig.offset_joint(&mut correction,i,Vec3::Y*state.pelvis){mask[i]=1.;}
    }
    for p in contacts{
        let weight=if running{0.2}else if walking{0.4}else{0.75};
        if rig.solve_limb(&mut correction,p.upper,p.lower,p.tip,p.target){mask[p.upper]=weight;mask[p.lower]=weight;}
        if rig.tilt_joint(&mut correction,p.tip,p.normal,0.16){mask[p.tip]=weight;}
    }
    let d=observer-origin;let mut desired=0.;
    if !walking&&d.length_squared()<36.&&d.x*d.x+d.z*d.z>0.25{
        let relative=(d.x.atan2(d.z)-yaw+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;
        if relative.abs()<1.2{desired=-relative.clamp(-0.65,0.65);}
    }
    state.look=smooth(state.look,desired,dt,6.);
    if let Some(i)=rig.named_joint("bip01_spine2"){if rig.yaw_joint(&mut correction,i,state.look*0.25){mask[i]=1.;}}
    if let Some(i)=rig.named_joint("bip01_head"){if rig.yaw_joint(&mut correction,i,state.look*0.65){mask[i]=1.;}}
    if mask.iter().any(|w|*w>0.){
        if let Some(p)=apply_additive(pose,pose,&correction,&mask,1.){*pose=p;}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn foot_lock_releases_on_swing_or_excess_drift(){
        let mut f=FootLock::default();
        assert_eq!(f.update(Some(Vec3::ZERO),0.05,0.1,0.2),Some(Vec3::ZERO));
        assert_eq!(f.update(Some(Vec3::X*0.04),0.05,0.1,0.2),Some(Vec3::ZERO));
        assert_eq!(f.update(Some(Vec3::X*0.2),0.05,0.1,0.2),Some(Vec3::X*0.2));
        assert_eq!(f.update(None,0.05,0.1,0.2),None);
    }
    #[test]fn invalid_contact_releases_lock(){
        let mut f=FootLock::default();
        assert!(f.update(Some(Vec3::ZERO),0.05,0.1,0.2).is_some());
        assert!(f.update(Some(Vec3::splat(f32::NAN)),0.05,0.1,0.2).is_none());
        assert_eq!(f.age,0.);
    }
    #[test]fn mirrored_space_roundtrip(){
        let origin=Vec3::new(2.,3.,4.);let p=Vec3::new(1.,2.,3.);
        let (s,c)=0.7f32.sin_cos();
        assert!(to_local(to_world(p,origin,s,c),origin,s,c).distance(p)<0.00001);
    }
    #[test]fn look_smoothing_does_not_overshoot(){
        let mut a=0.;for _ in 0..10{let b=smooth(a,0.65,0.05,6.);assert!(b>a&&b<0.65);a=b;}
        let b=smooth(a,0.,0.05,6.);assert!(b>0.&&b<a);
    }
}
