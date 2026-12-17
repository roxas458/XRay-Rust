//! Conservative procedural layer for nearby standing idle NPCs.
//! Exact OGF joint names and direct hierarchy only; no guessed indices.
use glam::Vec3;
use xray_game::skeleton::{Rig,Joint,PoseLayer,evaluate_layers};
use xray_physics::CollisionWorld;
fn to_world(p:Vec3,origin:Vec3,s:f32,c:f32)->Vec3{
    origin+Vec3::new(c*p.x-s*p.z,p.y,-s*p.x-c*p.z)
}
fn to_local(p:Vec3,origin:Vec3,s:f32,c:f32)->Vec3{
    let p=p-origin;Vec3::new(c*p.x-s*p.z,p.y,-s*p.x-c*p.z)
}
pub(super) fn apply(rig:&Rig,pose:&mut Vec<Joint>,origin:[f32;3],yaw:f32,observer:[f32;3],world:&CollisionWorld){
    let origin=Vec3::from_array(origin);let observer=Vec3::from_array(observer);
    if !origin.is_finite()||!observer.is_finite()||!yaw.is_finite(){return;}
    let (s,c)=yaw.sin_cos();let Some(bind)=rig.world_pose(&rig.bind_pose())else{return;};
    let mut correction=pose.clone();let mut mask=vec![0.;pose.len()];
    for side in ["l","r"]{
        let (Some(upper),Some(lower),Some(tip))=(rig.named_joint(&format!("bip01_{side}_thigh")),rig.named_joint(&format!("bip01_{side}_calf")),rig.named_joint(&format!("bip01_{side}_foot")))else{continue;};
        let Some(current)=rig.world_pose(&correction)else{continue;};
        let ankle=to_world(current[tip].w_axis.truncate(),origin,s,c);
        let offset=bind[tip].w_axis.y.clamp(0.02,0.18);
        let contact=ankle-Vec3::Y*offset;
        let Some(ground)=world.npc_foot_ground(contact.to_array())else{continue;};
        let dy=ground[1]-contact.y;if dy.abs()>0.14||dy.abs()<0.005{continue;}
        let target=to_local(ankle+Vec3::Y*dy,origin,s,c);
        if rig.solve_limb(&mut correction,upper,lower,tip,target){mask[upper]=0.75;mask[lower]=0.75;}
    }
    // A small ambient look toward a nearby observer in the forward hemisphere.
    let d=observer-origin;
    if d.length_squared()<36.&&d.x*d.x+d.z*d.z>0.25{
        let relative=(d.x.atan2(d.z)-yaw+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;
        if relative.abs()<1.2{
            let turn=-relative.clamp(-0.65,0.65);
            if let Some(i)=rig.named_joint("bip01_spine2"){if rig.yaw_joint(&mut correction,i,turn*0.25){mask[i]=1.;}}
            if let Some(i)=rig.named_joint("bip01_head"){if rig.yaw_joint(&mut correction,i,turn*0.65){mask[i]=1.;}}
        }
    }
    if mask.iter().any(|w|*w>0.){
        if let Some(p)=evaluate_layers(pose,&[PoseLayer{pose:&correction,weight:1.,mask:Some(&mask)}]){*pose=p;}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn mirrored_space_roundtrip(){
        let origin=Vec3::new(2.,3.,4.);let p=Vec3::new(1.,2.,3.);
        let (s,c)=0.7f32.sin_cos();
        assert!(to_local(to_world(p,origin,s,c),origin,s,c).distance(p)<0.00001);
    }
}
