//! One-shot playback clock for an actually resolved clip. A signal is
//! emitted once, not on loop wrap or guessed animation duration.
pub fn valid_name(s:&str)->bool{
    !s.is_empty()&&s.len()<=128&&s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.'))&&!s.starts_with("auto-")
}
#[derive(Clone,Debug,Default)]
pub struct Playback{key:Option<(u32,String,u64)>,elapsed:f32,finished:bool}
/// Conservative preview of the default idle variant from the CoP state
/// library. Does not emulate item-slot variants, props or action sequences.
pub fn idle_alias(state:&str)->Option<&'static str>{
    match state{
        "wait"|"wait_trade"|"idle"=>Some("idle_0_idle_1"),
        "animpoint_stay_wall"=>Some("animpoint_stay_wall_idle_1"),
        "animpoint_stay_table"=>Some("animpoint_stay_table_idle_1"),
        "animpoint_sit_high"=>Some("animpoint_sit_high_idle_1"),
        "animpoint_sit_normal"=>Some("animpoint_sit_normal_idle_1"),
        "animpoint_sit_low"=>Some("animpoint_sit_low_idle_1"),
        _=>None
    }
}
/// Save normalized phase, so the exact clip duration is checked at restore.
pub type SavedPlayback=(u32,String,String,f32,bool);
impl Playback{
    pub fn phase(&self,id:u32,name:&str,epoch:u64,duration:f32)->Option<(f32,bool)>{
        if !duration.is_finite()||duration<=0.||!self.key.as_ref().is_some_and(|(i,n,e)|*i==id&&n==name&&*e==epoch){return None;}
        let phase=if self.finished{1.}else{(self.elapsed/duration).clamp(0.,1.-f32::EPSILON)};Some((phase,self.finished))
    }
    pub fn restore(&mut self,id:u32,name:&str,epoch:u64,fraction:f32,finished:bool,duration:f32,looped:bool)->bool{
        if !valid_name(name)||!fraction.is_finite()||!(0.0..=1.).contains(&fraction)||!duration.is_finite()||duration<=0.||
            (looped&&(finished||fraction>=1.))||(!looped&&finished!=(fraction>=1.)){return false;}
        self.key=Some((id,name.to_owned(),epoch));self.elapsed=fraction*duration;self.finished=finished;true
    }
    pub fn advance_loop(&mut self,id:u32,name:&str,epoch:u64,dt:f32,duration:f32)->Option<f32>{
        if !valid_name(name)||!dt.is_finite()||dt<0.||!duration.is_finite()||duration<=0.{return None;}
        if !self.key.as_ref().is_some_and(|(i,n,e)|*i==id&&n==name&&*e==epoch){self.key=Some((id,name.to_owned(),epoch));self.elapsed=0.;}
        self.finished=false;self.elapsed=(self.elapsed+dt.min(0.25)).rem_euclid(duration);Some((self.elapsed/duration).min(1.-f32::EPSILON))
    }
    pub fn clear(&mut self){*self=Self::default();}
    pub fn advance(&mut self,id:u32,name:&str,epoch:u64,dt:f32,duration:f32)->Option<(f32,bool)>{
        if !valid_name(name)||!dt.is_finite()||dt<0.||!duration.is_finite()||duration<=0.{return None;}
        if !self.key.as_ref().is_some_and(|(i,n,e)|*i==id&&n==name&&*e==epoch){
            self.key=Some((id,name.to_owned(),epoch));self.elapsed=0.;self.finished=false;
        }
        self.elapsed=(self.elapsed+dt.min(0.25)).min(duration);
        let done=self.elapsed>=duration&&!self.finished;if done{self.finished=true;}
        Some(((self.elapsed/duration).clamp(0.,1.),done))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn one_shot_and_reentry(){
        let mut p=Playback::default();assert_eq!(p.advance(1,"wait",0,0.25,0.5),Some((0.5,false)));
        assert_eq!(p.advance(1,"wait",0,0.25,0.5),Some((1.,true)));
        assert_eq!(p.advance(1,"wait",0,0.25,0.5),Some((1.,false)));
        assert_eq!(p.advance(1,"wait",1,0.25,0.5),Some((0.5,false)));
    }
    #[test]fn phase_roundtrip_and_loop(){
        let mut p=Playback::default();assert_eq!(p.advance(1,"wait",1,0.25,0.5),Some((0.5,false)));
        let (phase,done)=p.phase(1,"wait",1,0.5).unwrap();
        let mut q=Playback::default();assert!(q.restore(1,"wait",0,phase,done,0.5,false));
        assert_eq!(q.advance(1,"wait",0,0.25,0.5),Some((1.,true)));
        assert_eq!(q.advance_loop(1,"sit",2,0.25,0.5),Some(0.5));
        assert_eq!(q.advance_loop(1,"sit",2,0.25,0.5),Some(0.));
        assert!(!q.restore(1,"sit",2,1.,true,0.5,true));
    }
    #[test]fn limited_aliases(){assert_eq!(idle_alias("wait"),Some("idle_0_idle_1"));assert!(idle_alias("unknown").is_none());}
    #[test]fn missing_duration_never_finishes(){let mut p=Playback::default();assert!(p.advance(1,"wait",0,0.25,0.).is_none());assert!(p.advance(1,"auto-idle",0,0.25,0.5).is_none());}
}
