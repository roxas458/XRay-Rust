//! One-shot playback clock for an actually resolved clip. A signal is
//! emitted once, not on loop wrap or guessed animation duration.
pub fn valid_name(s:&str)->bool{
    !s.is_empty()&&s.len()<=128&&s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.'))&&!s.starts_with("auto-")
}
#[derive(Clone,Debug,Default)]
pub struct Playback{key:Option<(u32,String,u64)>,elapsed:f32,finished:bool}
impl Playback{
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
    #[test]fn missing_duration_never_finishes(){let mut p=Playback::default();assert!(p.advance(1,"wait",0,0.25,0.).is_none());assert!(p.advance(1,"auto-idle",0,0.25,0.5).is_none());}
}
