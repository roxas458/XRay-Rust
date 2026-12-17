//! Native subset of CActor/CActorCondition. Coefficients are imported from
//! the installed game's resolved LTX; no original engine binary is needed.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct ConditionProfile{
    pub jump_speed:f32,pub jump_power:f32,pub stand_power:f32,pub walk_power:f32,
    pub jump_weight_power:f32,pub walk_weight_power:f32,pub overweight_jump_k:f32,pub overweight_walk_k:f32,
    pub accel_k:f32,pub sprint_k:f32,pub cant_walk:[f32;2],pub cant_sprint:[f32;2],
}
impl ConditionProfile{
    pub fn from_config(mut read:impl FnMut(&str)->Option<String>)->Result<Self,String>{
        let mut number=|key:&str,min:f32,max:f32|{
            read(key).and_then(|s|s.split(';').next()?.trim().parse::<f32>().ok()).filter(|v|v.is_finite()&&(min..=max).contains(v)).ok_or_else(||format!("missing or invalid actor coefficient {key}"))
        };
        let p=Self{
            jump_speed:number("jump_speed",0.1,30.)?,jump_power:number("jump_power",0.,10.)?,
            stand_power:number("stand_power",-10.,10.)?,walk_power:number("walk_power",0.,10.)?,
            jump_weight_power:number("jump_weight_power",0.,10.)?,walk_weight_power:number("walk_weight_power",0.,10.)?,
            overweight_jump_k:number("overweight_jump_k",0.,100.)?,overweight_walk_k:number("overweight_walk_k",0.,100.)?,
            accel_k:number("accel_k",0.,100.)?,sprint_k:number("sprint_k",0.,100.)?,
            cant_walk:[number("cant_walk_power_begin",0.,1.)?,number("cant_walk_power_end",0.,1.)?],
            cant_sprint:[number("cant_sprint_power_begin",0.,1.)?,number("cant_sprint_power_end",0.,1.)?],
        };
        if p.cant_walk[0]>p.cant_walk[1]||p.cant_sprint[0]>p.cant_sprint[1]{return Err("inverted actor condition thresholds".into());}
        Ok(p)
    }
    pub fn jump_cost(self,weight:f32)->f32{self.jump_power+self.jump_weight_power*weight*if weight>1.{self.overweight_jump_k}else{1.}}
    pub fn delta(self,dt:f32,weight:f32,moving:bool,accelerated:bool,sprint:bool)->f32{
        if !dt.is_finite()||dt<0.||!weight.is_finite()||weight<0.{return 0.;}
        let rate=if moving{(self.walk_power+self.walk_weight_power*weight*if weight>1.{self.overweight_walk_k}else{1.})*if accelerated{if sprint{self.sprint_k}else{self.accel_k}}else{1.}}else{self.stand_power};
        -rate*dt.min(0.25)
    }
}
#[derive(Clone,Copy,Debug,Default)]
pub struct ConditionFlags{pub cant_walk:bool,pub cant_sprint:bool}
impl ConditionFlags{
    pub fn update(&mut self,p:ConditionProfile,power:f32){
        fn update_flag(flag:&mut bool,power:f32,threshold:[f32;2]){if power<threshold[0]{*flag=true;}else if power>threshold[1]{*flag=false;}}
        update_flag(&mut self.cant_walk,power,p.cant_walk);update_flag(&mut self.cant_sprint,power,p.cant_sprint);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn profile()->ConditionProfile{
        let fields=std::collections::BTreeMap::from([("jump_speed","5"),("jump_power","0.1"),("stand_power","-0.05"),("walk_power","0.02"),("jump_weight_power","0.02"),("walk_weight_power","0.01"),("overweight_jump_k","2"),("overweight_walk_k","2"),("accel_k","2"),("sprint_k","3"),("cant_walk_power_begin","0.05"),("cant_walk_power_end","0.2"),("cant_sprint_power_begin","0.1"),("cant_sprint_power_end","0.3")]);
        ConditionProfile::from_config(|k|fields.get(k).map(|s|s.to_string())).unwrap()
    }
    #[test]fn original_condition_rates(){
        let p=profile();assert!((p.delta(0.2,0.,false,false,false)-0.01).abs()<1e-6);
        assert!((p.delta(0.2,2.,true,true,true)+0.036).abs()<1e-6);
        assert!((p.jump_cost(2.)-0.18).abs()<1e-6);
    }
    #[test]fn hysteresis_keeps_previous_state(){
        let p=profile();let mut f=ConditionFlags::default();f.update(p,0.01);assert!(f.cant_walk&&f.cant_sprint);
        f.update(p,0.15);assert!(f.cant_walk&&f.cant_sprint);f.update(p,0.25);assert!(!f.cant_walk&&f.cant_sprint);f.update(p,0.5);assert!(!f.cant_sprint);
    }
    #[test]fn invalid_or_incomplete_profile_rejected(){assert!(ConditionProfile::from_config(|_|Some("NaN".into())).is_err());assert!(ConditionProfile::from_config(|_|None).is_err());}
}
