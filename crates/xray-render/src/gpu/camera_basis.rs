//! Retail X-Ray world coordinates are left-handed, Y-up. Keep the existing
//! persisted yaw convention (zero looks along -Z); no asset reflection here.
use super::{Mat4,Vec3};
pub(super) fn forward(yaw:f32,pitch:f32)->Vec3{
    Vec3::new(-yaw.sin()*pitch.cos(),-pitch.sin(),-yaw.cos()*pitch.cos())
}
pub(super) fn right(forward:Vec3)->Vec3{Vec3::Y.cross(forward).normalize_or_zero()}
pub(super) fn basis(forward:Vec3)->(Vec3,Vec3){
    let r=right(forward);
    (r,forward.cross(r).normalize_or_zero())
}
pub(super) fn perspective(eye:Vec3,target:Vec3,fov:f32,aspect:f32,near:f32,far:f32)->Mat4{
    // glam's LH projection already uses the 0..1 depth range required by wgpu.
    Mat4::perspective_lh(fov,aspect,near,far)*Mat4::look_at_lh(eye,target,Vec3::Y)
}
/// Collision-limited chase camera; gameplay eye remains unchanged.
pub(super) fn chase_eye(eye:Vec3,forward:Vec3,mut clear:impl FnMut(Vec3,Vec3)->bool)->Vec3{
    if !eye.is_finite()||!forward.is_finite(){return eye;}
    let offset=-forward.normalize_or_zero()*3.0;
    if clear(eye,eye+offset){return eye+offset;}
    let(mut lo,mut hi)=(0.0f32,1.0f32);
    for _ in 0..8{let mid=(lo+hi)*0.5;if clear(eye,eye+offset*mid){lo=mid;}else{hi=mid;}}
    eye+offset*(lo-0.05).max(0.0)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn chase_camera_stops_before_wall(){
        let eye=Vec3::ZERO;let f=-Vec3::Z;
        assert_eq!(chase_eye(eye,f,|_,_|true),Vec3::Z*3.);
        let p=chase_eye(eye,f,|_,b|b.z<1.);
        assert!(p.z>0.7&&p.z<1.);
        assert_eq!(chase_eye(eye,f,|_,_|false),eye);
    }
    #[test]fn authored_positive_x_is_screen_right_when_facing_positive_z(){
        let vp=perspective(Vec3::ZERO,Vec3::Z,1.,1.,0.1,100.);
        let p=vp.project_point3(Vec3::new(1.,0.,5.));
        assert!(p.x>0.&&p.z>0.&&p.z<1.);
        assert!(vp.project_point3(Vec3::new(-1.,0.,5.)).x<0.);
    }
    #[test]fn screen_basis_matches_projection_and_mouse_yaw(){
        for yaw in [0.,0.7,1.57,3.14,5.2]{
            let f=forward(yaw,0.2);let (r,u)=basis(f);
            let vp=perspective(Vec3::ZERO,f,1.,1.,0.1,100.);
            assert!(vp.project_point3(f*5.+r).x>0.);
            assert!(vp.project_point3(f*5.+u).y>0.);
            assert!(forward(yaw+0.01,0.2).dot(r)>0.);
            assert!((r.dot(f)).abs()<0.0001);
        }
    }
    #[test]fn movement_right_matches_camera_on_flat_ground(){
        let f=forward(0.,0.);
        assert_eq!(f,-Vec3::Z);assert_eq!(right(f),-Vec3::X);
        let vp=perspective(Vec3::ZERO,f,1.,1.,0.1,100.);
        assert!(vp.project_point3(f*4.+right(f)).x>0.);
    }
}
