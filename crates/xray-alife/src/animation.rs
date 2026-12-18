//! One-shot playback clock for an actually resolved clip. A signal is
//! emitted once, not on loop wrap or guessed animation duration.
pub fn valid_name(s:&str)->bool{
    !s.is_empty()&&s.len()<=128&&s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.'))&&!s.starts_with("auto-")
}
#[derive(Clone,Debug,Default)]
pub struct Playback{key:Option<(u32,String,u64)>,elapsed:f32,finished:bool,cycles:u32}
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

/// Only resolved exact OMF names may play. These candidates are a limited
/// naming-convention projection, not a Lua state-library interpreter.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Variant{Idle,Entry,Background}
pub fn variants(base:&str)->Vec<(String,Variant)>{
    if !valid_name(base){return Vec::new();}
    let mut result=vec![(base.to_owned(),Variant::Idle)];
    if base=="idle_0_idle_1"||base.starts_with("animpoint_"){
        if let Some(prefix)=base.strip_suffix("_idle_1"){
            if base.starts_with("animpoint_"){
                for suffix in ["_in_0","_in_1","_into_0","_into_1"]{
                    let n=format!("{prefix}{suffix}");if valid_name(&n){result.push((n,Variant::Entry));}
                }
            }
            for suffix in ["_idle_0","_idle_2","_idle_3","_idle_4"]{
                let n=format!("{prefix}{suffix}");if valid_name(&n){result.push((n,Variant::Background));}
            }
        }
    }
    result
}
/// Exact-name probes only; the original resource reader must resolve them.
pub fn exit_candidates(base:&str)->Vec<String>{
    if !valid_name(base)||!base.starts_with("animpoint_"){return Vec::new();}
    let Some(prefix)=base.strip_suffix("_idle_1")else{return Vec::new();};
    ["_out_0","_out_1","_exit_0","_exit_1"].into_iter().map(|s|format!("{prefix}{s}")).filter(|n|valid_name(n)).collect()
}
pub fn variant(base:&str,name:&str)->Option<Variant>{variants(base).into_iter().find(|(n,_)|n==name).map(|(_,v)|v)}
/// Extract exact quoted motion references from a bounded local Lua source.
pub fn literal_motion_names(bytes:&[u8])->std::collections::BTreeSet<String>{
    let mut out=std::collections::BTreeSet::new();if bytes.len()>1024*1024{return out;}
    let mut i=0;
    while i<bytes.len()&&out.len()<4096{
        if bytes.get(i..i+2)==Some(b"--"){
            if bytes.get(i+2..i+4)==Some(b"[["){
                i+=4;while i+1<bytes.len()&&bytes.get(i..i+2)!=Some(b"]]"){i+=1;}i=(i+2).min(bytes.len());
            }else{while i<bytes.len()&&bytes[i]!=b'\n'{i+=1;}}
            continue;
        }
        if !matches!(bytes[i],b'\''|b'"'){i+=1;continue;}
        let quote=bytes[i];i+=1;let start=i;
        while i<bytes.len()&&bytes[i]!=quote&&bytes[i]!=b'\n'{
            if bytes[i]==b'\\'{i=(i+2).min(bytes.len());}else{i+=1;}
        }
        if i<bytes.len()&&bytes[i]==quote{
            if let Ok(n)=std::str::from_utf8(&bytes[start..i]){if valid_name(n){out.insert(n.to_owned());}}i+=1;
        }
    }
    out
}
/// Looping graph has an optional entry, an idle loop and occasional
/// deterministic background one-shots. No gameplay anim_end is generated.
impl Playback{
    pub fn cycles(&self)->u32{self.cycles}
    pub fn set_cycles(&mut self,cycles:u32){self.cycles=cycles;}
    pub fn current(&self,id:u32,epoch:u64)->Option<&str>{
        self.key.as_ref().filter(|(i,_,e)|*i==id&&*e==epoch).map(|(_,n,_)|n.as_str())
    }
    pub fn advance_graph(&mut self,id:u32,base:&str,epoch:u64,dt:f32,mut duration:impl FnMut(&str)->Option<f32>)->Option<(String,f32,bool)>{
        if !valid_name(base)||!dt.is_finite()||dt<0.{return None;}
        let valid_duration=|d:f32|d.is_finite()&&d>0.;
        let base_seconds=duration(base).filter(|d|valid_duration(*d))?;
        let options=variants(base);
        let mut current=self.current(id,epoch).filter(|n|options.iter().any(|(candidate,_)|candidate==*n)).map(str::to_owned);
        if current.as_deref().is_some_and(|n|duration(n).filter(|d|valid_duration(*d)).is_none()){current=None;}
        let name=if let Some(n)=current{n}else{
            self.cycles=0;
            options.iter().find(|(n,k)|*k==Variant::Entry&&duration(n).is_some_and(valid_duration)).map(|(n,_)|n.clone()).unwrap_or_else(||base.to_owned())
        };
        let kind=options.iter().find(|(n,_)|n==&name).map(|(_,kind)|*kind)?;
        let seconds=duration(&name).filter(|d|valid_duration(*d))?;
        if kind!=Variant::Idle{
            let elapsed=self.phase(id,&name,epoch,seconds).map_or(0.,|p|p.0*seconds);
            let carry=(elapsed+dt.min(0.25)-seconds).max(0.);
            let (phase,done)=self.advance(id,&name,epoch,dt,seconds)?;
            if done||self.finished{
                let phase=self.advance_loop(id,base,epoch,carry,base_seconds)?;
                return Some((base.to_owned(),phase,true));
            }
            return Some((name,phase,false));
        }
        let before=self.phase(id,base,epoch,seconds).map_or(0.,|p|p.0);
        let phase=self.advance_loop(id,base,epoch,dt,seconds)?;
        if before+dt.min(0.25)/seconds>=1.{
            self.cycles=self.cycles.wrapping_add(1);
            // Seeded by NPC/state/cycle, not wall-clock or global RNG.
            let seed=id.wrapping_mul(0x9e3779b9)^self.cycles.wrapping_mul(0x85ebca6b);
            if self.cycles%3==0{
                let ready=options.iter().filter(|(n,k)|*k==Variant::Background&&duration(n).is_some_and(valid_duration)).collect::<Vec<_>>();
                if !ready.is_empty(){
                    let n=ready[(seed as usize)%ready.len()].0.clone();
                    let d=duration(&n).filter(|d|valid_duration(*d))?;
                    let (p,_)=self.advance(id,&n,epoch,0.,d)?;
                    return Some((n,p,false));
                }
            }
        }
        Some((base.to_owned(),phase,true))
    }
}

impl Playback{
    pub fn phase(&self,id:u32,name:&str,epoch:u64,duration:f32)->Option<(f32,bool)>{
        if !duration.is_finite()||duration<=0.||!self.key.as_ref().is_some_and(|(i,n,e)|*i==id&&n==name&&*e==epoch){return None;}
        let phase=if self.finished{1.}else{(self.elapsed/duration).clamp(0.,1.-f32::EPSILON)};Some((phase,self.finished))
    }
    pub fn restore(&mut self,id:u32,name:&str,epoch:u64,fraction:f32,finished:bool,duration:f32,looped:bool)->bool{
        if !valid_name(name)||!fraction.is_finite()||!(0.0..=1.).contains(&fraction)||!duration.is_finite()||duration<=0.||
            (looped&&(finished||fraction>=1.))||(!looped&&finished!=(fraction>=1.)){return false;}
        self.key=Some((id,name.to_owned(),epoch));self.elapsed=fraction*duration;self.finished=finished;self.cycles=0;true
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
    #[test]fn literal_library_names(){
        let s=literal_motion_names(br#"-- "ignored"
idle = { "idle_0_idle_1", 'idle_0_idle_2' } --[[ "hidden" ]]
other = "not a clip""#);
        assert!(s.contains("idle_0_idle_1")&&s.contains("idle_0_idle_2"));
        assert!(!s.contains("ignored")&&!s.contains("hidden")&&!s.contains("not a clip"));
    }
    #[test]fn entry_carries_remaining_frame_into_idle(){
        let base="animpoint_stay_wall_idle_1";let entry="animpoint_stay_wall_in_0";
        let mut p=Playback::default();
        let (name,phase,looped)=p.advance_graph(1,base,1,0.25,|n|if n==entry{Some(0.125)}else if n==base{Some(0.5)}else{None}).unwrap();
        assert_eq!(name,base);assert!((phase-0.25).abs()<0.00001);assert!(looped);
    }
    #[test]fn graph_cycle_counter_resume(){
        let base="idle_0_idle_1";let bg="idle_0_idle_2";let d=|n:&str|[base,bg].contains(&n).then_some(0.5);
        let mut a=Playback::default();for _ in 0..5{a.advance_graph(8,base,12,0.25,d).unwrap();}
        let phase=a.phase(8,base,12,0.5).unwrap().0;
        let mut b=Playback::default();assert!(b.restore(8,base,0,phase,false,0.5,true));b.set_cycles(a.cycles());
        assert_eq!(a.advance_graph(8,base,12,0.25,d),b.advance_graph(8,base,0,0.25,d));
        assert_eq!(b.current(8,0),Some(bg));
    }
    #[test]fn graph_entry_and_background(){
        let base="animpoint_sit_normal_idle_1";let entry="animpoint_sit_normal_in_0";let bg="animpoint_sit_normal_idle_2";
        let d=|n:&str|[base,entry,bg].contains(&n).then_some(0.5);
        let mut p=Playback::default();
        assert_eq!(p.advance_graph(1,base,4,0.25,d),Some((entry.into(),0.5,false)));
        assert_eq!(p.advance_graph(1,base,4,0.25,d),Some((base.into(),0.,true)));
        for _ in 0..5{p.advance_graph(1,base,4,0.25,d).unwrap();}
        assert_eq!(p.advance_graph(1,base,4,0.25,d),Some((bg.into(),0.,false)));
        assert_eq!(p.advance_graph(1,base,4,0.25,d),Some((bg.into(),0.5,false)));
        assert_eq!(p.advance_graph(1,base,4,0.25,d),Some((base.into(),0.,true)));
    }
    #[test]fn graph_restore_and_missing_clips(){
        let base="animpoint_sit_low_idle_1";let entry="animpoint_sit_low_in_1";
        let mut p=Playback::default();
        assert!(p.restore(7,entry,0,0.5,false,1.,false));
        assert_eq!(p.advance_graph(7,base,0,0.25,|n|[base,entry].contains(&n).then_some(1.)),Some((entry.into(),0.75,false)));
        p.clear();
        assert_eq!(p.advance_graph(7,base,0,0.25,|n|(n==base).then_some(1.)),Some((base.into(),0.25,true)));
        assert!(p.advance_graph(7,base,0,0.25,|_|None).is_none());
        assert_eq!(variants("unknown"),vec![("unknown".to_owned(),Variant::Idle)]);
    }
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

/// Stable per-actor phase in [0,1), independent of visual slot order.
pub fn individual_phase(id:u32)->f32{
    let mut x=id.wrapping_add(0x9e3779b9);x=(x^(x>>16)).wrapping_mul(0x85ebca6b);x=(x^(x>>13)).wrapping_mul(0xc2b2ae35);x^=x>>16;
    (x>>8) as f32/16777216.
}
#[cfg(test)]
mod phase_0554_tests{use super::*;#[test]fn phase_is_stable_and_distinct(){assert_eq!(individual_phase(7),individual_phase(7));assert_ne!(individual_phase(7),individual_phase(8));assert!((0.0..1.0).contains(&individual_phase(u32::MAX)));}}
