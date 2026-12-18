//! HUD transforms and bounded player-owned quick slot shortcuts.
pub const QUICK_SLOTS:usize=4;
#[derive(Clone,Debug,Default)]
pub struct QuickSlots(pub [Option<String>;QUICK_SLOTS]);
impl QuickSlots{
    pub fn assign(&mut self,slot:usize,section:&str)->bool{
        if slot>=QUICK_SLOTS||section.is_empty()||section.len()>128||section.chars().any(char::is_control){return false;}
        self.0[slot]=Some(section.to_owned());true
    }
    pub fn clear(&mut self,slot:usize){if let Some(v)=self.0.get_mut(slot){*v=None;}}
    pub fn resolve<'a>(&self,slot:usize,items:impl Iterator<Item=(u32,&'a str)>)->Option<u32>{
        let section=self.0.get(slot)?.as_deref()?;items.filter(|(_,s)|*s==section).map(|(id,_)|id).min()
    }
}
/// Screen X/right and Y/down relative to the map center.
pub fn marker_offset(origin:[f32;3],target:[f32;3],yaw:f32,radius:f32)->Option<[f32;2]>{
    if !origin.iter().chain(target.iter()).all(|v|v.is_finite())||!yaw.is_finite()||!radius.is_finite()||radius<=0.{return None;}
    let dx=target[0]-origin[0];let dz=target[2]-origin[2];let (s,c)=yaw.sin_cos();
    let x=(-c*dx+s*dz)/radius;let y=(s*dx+c*dz)/radius;
    (x*x+y*y<=1.).then_some([x,y])
}
pub fn fraction(value:f32)->f32{if value.is_finite(){value.clamp(0.,1.)}else{0.}}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn compass_and_marker_rotation(){assert_eq!(marker_offset([0.;3],[0.,0.,-10.],0.,20.),Some([0.,-0.5]));let p=marker_offset([0.;3],[0.,0.,10.],std::f32::consts::FRAC_PI_2,20.).unwrap();assert!((p[0]-0.5).abs()<0.0001);assert!(marker_offset([0.;3],[0.,0.,21.],0.,20.).is_none());}
    #[test]fn quick_slot_resolves_current_items(){let mut q=QuickSlots::default();assert!(q.assign(0,"bandage"));assert_eq!(q.resolve(0,[(9,"bandage"),(2,"bandage"),(1,"other")].into_iter()),Some(2));assert_eq!(q.resolve(0,[(1,"other")].into_iter()),None);q.clear(0);assert_eq!(q.resolve(0,[(2,"bandage")].into_iter()),None);}
    #[test]fn fractions_are_bounded(){assert_eq!(fraction(f32::NAN),0.);assert_eq!(fraction(2.),1.);assert_eq!(fraction(-1.),0.);}
}

/// Active objective marker. Far targets remain on the radar rim.
pub fn edge_marker(origin:[f32;3],target:[f32;3],yaw:f32,radius:f32)->Option<([f32;2],bool)>{
    if !origin.iter().chain(target.iter()).all(|v|v.is_finite())||!yaw.is_finite()||!radius.is_finite()||radius<=0.{return None;}
    let dx=f64::from(target[0])-f64::from(origin[0]);let dz=f64::from(target[2])-f64::from(origin[2]);
    let (s,c)=yaw.sin_cos();let x=-f64::from(c)*dx+f64::from(s)*dz;let y=f64::from(s)*dx+f64::from(c)*dz;
    let distance=x.hypot(y);let radius=f64::from(radius);let divisor=distance.max(radius);
    Some(([(x/divisor) as f32,(y/divisor) as f32],distance>radius))
}
/// Heading corresponds to the camera's -Z forward axis at yaw zero.
pub fn heading(yaw:f32)->&'static str{
    if !yaw.is_finite(){return "—";}
    ["N","W","S","E"][((yaw.rem_euclid(std::f32::consts::TAU)/std::f32::consts::FRAC_PI_2).round() as usize)%4]
}
#[cfg(test)]
mod objective_tests{
    use super::*;
    #[test]fn far_targets_clamp_to_rim(){
        assert_eq!(edge_marker([0.;3],[0.,0.,-130.],0.,65.),Some(([0.,-1.],true)));
        assert_eq!(edge_marker([0.;3],[0.,0.,-32.5],0.,65.),Some(([0.,-0.5],false)));
        assert!(edge_marker([0.;3],[f32::NAN,0.,0.],0.,65.).is_none());
    }
    #[test]fn cardinal_heading(){
        assert_eq!(heading(0.),"N");assert_eq!(heading(std::f32::consts::FRAC_PI_2),"W");
        assert_eq!(heading(-std::f32::consts::FRAC_PI_2),"E");assert_eq!(heading(f32::NAN),"—");
    }
}
