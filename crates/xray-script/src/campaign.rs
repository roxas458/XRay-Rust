//! Bounded declarative subset of authored CoP logic. Unknown callbacks fail closed.
use crate::{Story,Effect,dialogue::Gate};
use std::collections::{BTreeMap,BTreeSet};
pub mod tasks;
#[derive(Clone,Debug)]
pub struct Branch{pub gate:Gate,pub next:Option<String>,pub effects:Vec<Effect>,pub terminal:bool,pub zones:Vec<(String,bool)>}
fn identifier(s:&str)->bool{!s.is_empty()&&s.len()<=256&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'@'||b==b'.')}
fn tokens(text:&str,gate:bool)->Result<Vec<(bool,String)>,String>{
    let mut out=Vec::new();
    for token in text.split_whitespace(){
        let (positive,key)=if let Some(k)=token.strip_prefix('+'){(true,k)}else if let Some(k)=token.strip_prefix('-'){(false,k)}else{return Err("unsupported condition or action callback".into());};
        if !identifier(key)||out.len()>=64{return Err(if gate{"invalid condition"}else{"invalid effect"}.into());}
        out.push((positive,key.to_owned()));
    }Ok(out)
}
fn argument<'a>(token:&'a str,prefix:&str)->Option<&'a str>{
    token.strip_prefix(prefix)?.strip_suffix(')').filter(|s|identifier(s))
}
pub fn parse_branch(text:&str)->Result<Branch,String>{
    if text.len()>4096||text.contains(','){return Err("compound condition list unsupported".into());}
    let mut rest=text.trim();let mut gate=Gate::default();let mut zones=Vec::new();
    if let Some(s)=rest.strip_prefix('{'){
        let (cond,tail)=s.split_once('}').ok_or("unterminated condition")?;
        for token in cond.split_whitespace(){
            if gate.required.len()+gate.absent.len()+zones.len()>=64{return Err("condition budget".into());}
            if let Some(zone)=argument(token,"=actor_in_zone("){zones.push((zone.to_owned(),true));}
            else if let Some(zone)=argument(token,"!actor_in_zone("){zones.push((zone.to_owned(),false));}
            else if let Some(key)=argument(token,"=has_alife_info(").or_else(||argument(token,"!dont_has_alife_info(")){gate.required.push(key.to_owned());}
            else if let Some(key)=argument(token,"=dont_has_alife_info(").or_else(||argument(token,"!has_alife_info(")){gate.absent.push(key.to_owned());}
            else{for (positive,key) in tokens(token,true)?{if positive{gate.required.push(key);}else{gate.absent.push(key);}}}
        }
        rest=tail.trim();
    }
    let (target,effects)=if let Some((head,tail))=rest.split_once('%'){
        let tail=tail.strip_suffix('%').ok_or("unterminated action")?;
        let mut effects=Vec::new();
        for token in tail.split_whitespace(){
            if effects.len()>=64{return Err("effect budget".into());}
            if let Some(task)=argument(token,"=give_task("){effects.push(Effect::Task(task.to_owned(),crate::TaskState::Active));}
            else if let Some(key)=argument(token,"=give_info_portion("){effects.push(Effect::Give(key.to_owned()));}
            else if let Some(key)=argument(token,"=disable_info_portion("){effects.push(Effect::Remove(key.to_owned()));}
            else{for (positive,key) in tokens(token,false)?{effects.push(if positive{Effect::Give(key)}else{Effect::Remove(key)});}}
        }
        (head.trim(),effects)
    }else{(rest,Vec::new())};
    let next=if target.is_empty()||target=="nil"{None}else if identifier(target){Some(target.into())}else{return Err("unsupported transition target".into());};
    if target.is_empty()&&effects.is_empty(){return Err("empty branch".into());}
    Ok(Branch{gate,next,effects,terminal:target=="nil",zones})
}
/// Parse ordered alternatives in one authored event. A malformed or unsupported
/// alternative rejects the entire list; a fallback never bypasses it.
pub fn parse_branches(text:&str)->Result<Vec<Branch>,String>{
    if text.len()>4096{return Err("condition list too large".into());}
    let mut branches=Vec::new();
    let mut start=0;
    let mut condition=false;
    let mut action=false;
    for (i,c) in text.char_indices(){
        match c{
            '{' if !condition&&!action=>condition=true,
            '}' if condition&&!action=>condition=false,
            '%' if !condition=>action=!action,
            ',' if !condition&&!action=>{
                if branches.len()>=63{return Err("condition list budget".into());}
                branches.push(parse_branch(&text[start..i])?);
                start=i+1;
            },
            _=>{}
        }
    }
    if condition||action{return Err("unterminated condition list".into());}
    branches.push(parse_branch(&text[start..])?);
    if branches.iter().take(branches.len()-1).any(|b|b.gate.required.is_empty()&&b.gate.absent.is_empty()&&b.zones.is_empty()){
        return Err("unreachable condition alternative".into());
    }
    Ok(branches)
}
#[derive(Clone,Debug)]
pub struct Rule{pub branch:Branch,pub after:Option<f32>}
#[derive(Clone,Debug)]
pub struct Machine{pub id:String,pub initial:String,pub states:BTreeMap<String,Vec<Rule>>}
impl Machine{
    pub fn validate(&self)->Result<(),String>{
        if !identifier(&self.id)||self.states.len()>128||!self.states.contains_key(&self.initial){return Err("invalid authored state machine".into());}
        for (name,rules) in &self.states{
            if !identifier(name)||name=="__finished"||marker(&self.id,name).len()>256||rules.len()>64{return Err("state budget".into());}
            for r in rules{if r.branch.next.as_ref().is_some_and(|s|!self.states.contains_key(s))||r.after.is_some_and(|v|!v.is_finite()||v<0.){return Err("unresolved state or timer".into());}}
        }Ok(())
    }
}
#[derive(Clone,Debug)]
pub struct TaskMeta{pub title:String,pub description:String,pub target:String}
#[derive(Default)]
pub struct Runtime{pub machines:Vec<Machine>,pub tasks:BTreeMap<String,TaskMeta>,pub difficulty:Option<Difficulty>,pub exits:Vec<LevelExit>,pub changers:Vec<LevelChanger>,pub zones:BTreeMap<String,Zone>,pub npc_dialogues:crate::dialogue::Bindings,pub story_objects:BTreeMap<u32,StoryObject>,pub story_npcs:BTreeMap<u32,u32>,pub npc_bindings:BTreeMap<u32,String>,pub actor_binding:Option<String>,pub objects:std::sync::Arc<xray_game::objects::Catalog>,pub declared_info:std::sync::Arc<BTreeSet<String>>,pub info_disables:std::sync::Arc<BTreeMap<String,Vec<String>>>,pub task_status_callbacks:BTreeMap<String,String>,pub task_plans:BTreeMap<String,tasks::TaskPlan>,inside:Option<BTreeSet<String>>,elapsed:f32,ages:BTreeMap<String,(String,f32)>}
#[derive(Clone,Debug)]
pub struct StoryObject{pub spawn_id:u16,pub name:String,pub section:String}
#[derive(Clone,Debug,Default,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimerSave{pub elapsed:f32,pub states:Vec<(String,String,f32)>}
/// A validated restore plan for the runtime that prepared it. Use before
/// any native scene mutation, and commit without further validation.
pub struct PreparedRuntimeState{elapsed:f32,ages:BTreeMap<String,(String,f32)>,inside:BTreeSet<String>}
#[derive(Clone,Debug)]
pub struct Difficulty{pub name:String,pub factors:BTreeMap<String,f32>}
#[derive(Clone,Debug)]
pub struct LevelExit{pub from:u8,pub to:u8,pub source:u16,pub destination:u16}
fn marker(id:&str,state:&str)->String{format!("xrr.logic.{id}.{state}")}
impl Runtime{
    pub fn zone_status(&self,name:&str)->Option<bool>{
        if !self.zones.contains_key(name){return None;}
        self.inside.as_ref().map(|s|s.contains(name))
    }
    fn membership(&self,point:[f32;3])->Result<BTreeSet<String>,String>{
        if !point.iter().all(|v|v.is_finite())||self.zones.len()>2048{return Err("invalid zone sample".into());}
        Ok(self.zones.iter().filter(|(_,z)|z.contains(point)).map(|(n,_)|n.clone()).collect())
    }
    pub fn sample_actor(&mut self,story:&mut Story,point:[f32;3])->Result<(),String>{
        let current=self.membership(point)?;
        let empty=BTreeSet::new();let previous=self.inside.as_ref().unwrap_or(&empty);
        if &current!=previous{
            let mut next=story.clone();
            for name in current.difference(previous){next.signal(&format!("zone_enter:{name}"))?;}
            for name in previous.difference(&current){next.signal(&format!("zone_leave:{name}"))?;}
            *story=next;
        }
        self.inside=Some(current);Ok(())
    }
    pub fn validate_actor_sample(&self,point:[f32;3])->Result<(),String>{self.membership(point).map(|_|())}
    pub fn rebase_actor(&mut self,point:[f32;3])->Result<(),String>{
        self.inside=Some(self.membership(point)?);Ok(())
    }
    pub fn grant_task(&self,story:&mut Story,id:&str)->Result<(),String>{
        if !self.tasks.contains_key(id){return Err(format!("unresolved task: {id}"));}
        if story.task(id).is_none(){story.set_task(id,crate::TaskState::Active)?;}
        Ok(())
    }
    fn validate_authored_effect(&self,effect:&Effect)->Result<(),String>{
        if let Effect::Task(id,state)=effect{
            if !self.tasks.contains_key(id){return Err(format!("unresolved task: {id}"));}
            if *state!=crate::TaskState::Active&&self.task_plans.contains_key(id){
                return Err(format!("native-managed task must finish through authored conditions: {id}"));
            }
        }
        Ok(())
    }
    /// Match the Lua campaign task authority for native dialogue and logic
    /// actions. The task manager alone commits its terminal state and reward.
    /// Callers stage their story transaction before applying a batch.
    pub fn apply_authored_effect(&self,story:&mut Story,effect:&Effect)->Result<(),String>{
        self.validate_authored_effect(effect)?;
        if let Effect::Task(id,crate::TaskState::Active)=effect{self.grant_task(story,id)}else{effect.apply(story)}
    }
    pub fn validate_references(&self,machine:&Machine)->Result<(),String>{
        machine.validate()?;
        for rule in machine.states.values().flatten(){
            for (name,_) in &rule.branch.zones{
                if !self.zones.contains_key(name){return Err(format!("unresolved zone: {name}"));}
            }
            for effect in &rule.branch.effects{
                self.validate_authored_effect(effect)?;
            }
        }
        Ok(())
    }
    pub fn validate_story(&self,story:&Story)->Result<(),String>{
        for machine in &self.machines{
            let active=machine.states.keys().filter(|s|story.has(&marker(&machine.id,s))).count();
            if active>1||active>0&&story.has(&marker(&machine.id,"__finished")){
                return Err("contradictory saved campaign state".into());
            }
        }
        Ok(())
    }
    pub fn timer_snapshot(&self,story:&Story)->TimerSave{
        TimerSave{elapsed:self.elapsed,states:self.ages.iter().filter(|(id,(state,_))|story.has(&marker(id,state))).map(|(id,(state,age))|(id.clone(),state.clone(),*age)).collect()}
    }
    pub fn validate_timers(&self,story:&Story,save:&TimerSave)->Result<(),String>{
        self.validate_story(story)?;
        if !save.elapsed.is_finite()||!(0.0..0.25).contains(&save.elapsed)||save.states.len()>128{return Err("invalid saved campaign time".into());}
        let mut ids=BTreeSet::new();
        for (id,state,age) in &save.states{
            if !ids.insert(id)||!age.is_finite()||*age<0.||*age>1.0e9||
                !self.machines.iter().any(|m|m.id==*id&&m.states.contains_key(state))||
                !story.has(&marker(id,state)){return Err("invalid saved campaign timer".into());}
        }
        Ok(())
    }
    pub fn prepare_restore(&self,story:&Story,save:&TimerSave,point:[f32;3])->Result<PreparedRuntimeState,String>{
        self.validate_timers(story,save)?;
        let inside=self.membership(point)?;
        Ok(PreparedRuntimeState{elapsed:save.elapsed,ages:save.states.iter().map(|(id,state,age)|(id.clone(),(state.clone(),*age))).collect(),inside})
    }
    pub fn commit_restore(&mut self,prepared:PreparedRuntimeState){
        self.elapsed=prepared.elapsed;self.ages=prepared.ages;self.inside=Some(prepared.inside);
    }
    pub fn restore_timers(&mut self,story:&Story,save:&TimerSave)->Result<(),String>{
        self.validate_timers(story,save)?;
        self.elapsed=save.elapsed;self.ages=save.states.iter().map(|(id,state,age)|(id.clone(),(state.clone(),*age))).collect();self.inside=None;Ok(())
    }
    /// Persist active state in story info storage; timer snapshots preserve
    /// simulated elapsed time. No flags are invented for unsupported callbacks.
    pub fn update(&mut self,story:&mut Story,dt:f32)->Result<usize,String>{
        if !dt.is_finite()||dt<0.{return Err("invalid campaign delta".into());}
        let elapsed=self.elapsed+dt.min(0.25);if elapsed<0.25{self.elapsed=elapsed;return Ok(0);}
        if self.machines.len()>128{return Err("machine budget".into());}
        let mut ids=BTreeSet::new();
        let mut markers=BTreeSet::new();
        for machine in &self.machines{
            self.validate_references(machine)?;
            if !ids.insert(&machine.id){return Err("duplicate machine id".into());}
            for state in machine.states.keys().map(String::as_str).chain(std::iter::once("__finished")){
                if !markers.insert(marker(&machine.id,state)){return Err("colliding machine state marker".into());}
            }
        }
        let mut next=story.clone();let mut ages=self.ages.clone();let mut changed=0;
        for machine in &self.machines{
            let active=machine.states.keys().filter(|s|next.has(&marker(&machine.id,s))).cloned().collect::<Vec<_>>();
            if active.len()>1{return Err("multiple active logic states".into());}
            let done=marker(&machine.id,"__finished");
            if next.has(&done){
                if !active.is_empty(){return Err("finished machine has active state".into());}
                continue;
            }
            let current=active.first().cloned().unwrap_or_else(||machine.initial.clone());
            let age=ages.entry(machine.id.clone()).or_insert((current.clone(),0.));
            if age.0!=current{*age=(current.clone(),0.);}
            age.1=(age.1+elapsed).min(1.0e9);
            if active.is_empty(){next.set_info(&marker(&machine.id,&current),true)?;}
            let Some(rule)=machine.states[&current].iter().find(|r|r.after.is_none_or(|t|age.1>=t)&&r.branch.gate.permits(&next)&&r.branch.zones.iter().all(|(name,inside)|self.zone_status(name)==Some(*inside)))else{continue;};
            for effect in &rule.branch.effects{
                self.apply_authored_effect(&mut next,effect)?;
            }
            if let Some(target)=&rule.branch.next{
                if target!=&current{next.set_info(&marker(&machine.id,&current),false)?;next.set_info(&marker(&machine.id,target),true)?;*age=(target.clone(),0.);}
                else{age.1=0.;}
            }else if rule.branch.terminal{
                next.set_info(&marker(&machine.id,&current),false)?;next.set_info(&done,true)?;
            }else{age.1=0.;}
            changed+=1;
        }
        ages.retain(|id,(state,_)|next.has(&marker(id,state)));
        *story=next;self.ages=ages;self.elapsed=0.;Ok(changed)
    }
    pub fn reset_timers(&mut self){self.elapsed=0.;self.ages.clear();self.inside=None;}
}
/// Preserve real cross-level graph edges for discovery. A graph edge is not
/// a player level-changer trigger and cannot itself authorize a transition.
pub fn exits(graph:&xray_alife::GameGraph,level:u8)->Vec<LevelExit>{
    let mut seen=BTreeSet::new();let mut result=Vec::new();
    for (i,v) in graph.vertices.iter().enumerate().filter(|(_,v)|v.level==level){
        for &(j,_) in &v.edges{if let Some(to)=graph.vertices.get(usize::from(j)){
            if to.level!=level&&seen.insert((i,j)){result.push(LevelExit{from:level,to:to.level,source:i as u16,destination:j});}
        }}
        if result.len()>=512{result.truncate(512);break;}
    }result
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn conditions(){let b=parse_branch("{+ready -done} next %+done -ready%").unwrap();let mut s=Story::default();assert!(!b.gate.permits(&s));s.set_info("ready",true).unwrap();assert!(b.gate.permits(&s));}
    #[test]fn unsupported(){assert!(parse_branch("{=unknown_zone(zone)} next").is_err());assert!(parse_branch("next %=unknown_task(t)%").is_err());assert!(parse_branch("{+a} x, y").is_err());}
    #[test]fn state_persist(){let mut r=Runtime::default();r.machines.push(Machine{id:"actor".into(),initial:"start".into(),states:[("start".into(),vec![Rule{branch:parse_branch("end %+intro%").unwrap(),after:Some(0.5)}]),("end".into(),vec![])].into_iter().collect()});let mut s=Story::default();r.update(&mut s,0.25).unwrap();assert!(!s.has("intro"));r.update(&mut s,0.25).unwrap();assert!(s.has("intro"));let saved=s.snapshot();let mut restored=Story::default();restored.restore(&saved).unwrap();r.reset_timers();assert_eq!(r.update(&mut restored,0.25).unwrap(),0);}
    #[test]fn finished_machine_releases_timer(){
        let mut r=Runtime::default();r.machines.push(Machine{id:"actor".into(),initial:"start".into(),states:[("start".into(),vec![Rule{branch:parse_branch("nil %+done%").unwrap(),after:None}])].into_iter().collect()});
        let mut s=Story::default();assert_eq!(r.update(&mut s,0.25).unwrap(),1);assert!(s.has("done"));
        assert!(r.ages.is_empty());assert_eq!(r.update(&mut s,0.25).unwrap(),0);
    }
    #[test]fn reject_missing_state(){let m=Machine{id:"a".into(),initial:"a".into(),states:[("a".into(),vec![Rule{branch:parse_branch("missing %+flag%").unwrap(),after:None}])].into_iter().collect()};assert!(m.validate().is_err());}
}

#[cfg(test)]
mod branch_tests{
    use super::*;
    #[test]fn actions_without_target_remain_active(){let b=parse_branch("{+ready} %+done -ready%").unwrap();assert!(!b.terminal);assert!(b.next.is_none());}
    #[test]fn explicit_nil(){assert!(parse_branch("nil").unwrap().terminal);}
}

#[derive(Clone,Debug)]
pub struct LevelChanger{pub name:String,pub position:[f32;3],pub target:String,pub destination:[f32;3],pub enabled:bool,pub game_vertex:u16,pub level_vertex:u32}

#[cfg(test)]
mod ordered_tests{
    use super::*;
    fn machine(id:&str,text:&str)->Machine{
        let rules=parse_branches(text).unwrap().into_iter().map(|branch|Rule{branch,after:None}).collect();
        Machine{id:id.into(),initial:"start".into(),states:[("start".into(),rules),("end".into(),vec![])].into_iter().collect()}
    }
    #[test]fn first_matching_alternative_wins(){
        let mut r=Runtime::default();r.machines.push(machine("actor","{+ready} end %+first%, {-done} end %+second%, nil"));
        let mut s=Story::default();s.set_info("ready",true).unwrap();
        assert_eq!(r.update(&mut s,0.25).unwrap(),1);assert!(s.has("first"));assert!(!s.has("second"));
    }
    #[test]fn fallback_when_no_condition_matches(){
        let mut r=Runtime::default();r.machines.push(machine("actor","{+ready} end %+first%, nil %+fallback%"));
        let mut s=Story::default();r.update(&mut s,0.25).unwrap();assert!(s.has("fallback"));assert!(!s.has("first"));
    }
    #[test]fn unsupported_or_malformed_alternative_rejects_all(){
        for text in ["{=unknown(a,b)} end, nil","{+a} end,","nil, {+a} end","{+a end, nil","{+a} end %+b, nil"]{
            assert!(parse_branches(text).is_err(),"{text}");
        }
    }
    #[test]fn duplicate_machine_ids_rejected(){
        let mut r=Runtime::default();r.machines.push(machine("actor","nil"));r.machines.push(machine("actor","nil"));
        let mut s=Story::default();assert!(r.update(&mut s,0.25).is_err());assert_eq!(s.info_count(),0);
    }
    #[test]fn inconsistent_saved_state_rejected(){
        let mut r=Runtime::default();r.machines.push(machine("actor","nil"));
        let mut s=Story::default();s.set_info("xrr.logic.actor.start",true).unwrap();s.set_info("xrr.logic.actor.__finished",true).unwrap();
        assert!(r.update(&mut s,0.25).is_err());
    }
}

// Authored volume geometry in engine world coordinates. Point membership is
// deliberately separate from physics collision and level-transfer authorization.
#[derive(Clone,Debug)]
pub enum Volume{Sphere{center:[f32;3],radius:f32},Box{center:[f32;3],axes:[[f32;3];3]}}
fn sub(a:[f32;3],b:[f32;3])->[f32;3]{std::array::from_fn(|i|a[i]-b[i])}
fn dot(a:[f32;3],b:[f32;3])->f32{a.iter().zip(b).map(|(x,y)|x*y).sum()}
fn cross(a:[f32;3],b:[f32;3])->[f32;3]{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn bounded(p:[f32;3])->bool{p.iter().all(|v|v.is_finite()&&v.abs()<=1.0e6)}
impl Volume{
    pub fn valid(&self)->bool{match self{
        Self::Sphere{center,radius}=>bounded(*center)&&radius.is_finite()&&*radius>0.&&*radius<=1.0e5,
        Self::Box{center,axes:[a,b,c]}=>bounded(*center)&&[a,b,c].iter().all(|v|bounded(**v))&&{
            let d=dot(*a,cross(*b,*c));d.is_finite()&&d.abs()>1e-8
        }
    }}
    pub fn contains(&self,p:[f32;3])->bool{
        if !bounded(p)||!self.valid(){return false;}
        match self{
            Self::Sphere{center,radius}=>{let d=sub(p,*center);dot(d,d)<=radius*radius},
            Self::Box{center,axes:[a,b,c]}=>{
                let d=sub(p,*center);let det=dot(*a,cross(*b,*c));
                [dot(d,cross(*b,*c)),dot(d,cross(*c,*a)),dot(d,cross(*a,*b))].into_iter().all(|n|(n/det).abs()<=0.5)
            }
        }
    }
}
#[derive(Clone,Debug)]
pub struct Zone{pub volumes:Vec<Volume>}
impl Zone{
    pub fn valid(&self)->bool{!self.volumes.is_empty()&&self.volumes.len()<=255&&self.volumes.iter().all(Volume::valid)}
    pub fn contains(&self,p:[f32;3])->bool{self.volumes.iter().any(|v|v.contains(p))}
}

#[cfg(test)]
mod campaign_event_tests{
    use super::*;
    fn zone()->Zone{Zone{volumes:vec![Volume::Sphere{center:[2.,0.,0.],radius:1.}]}}
    fn task()->TaskMeta{TaskMeta{title:"title".into(),description:String::new(),target:String::new()}}
    #[test]fn sphere_edges(){let z=zone();assert!(z.contains([3.,0.,0.]));assert!(!z.contains([3.01,0.,0.]));}
    #[test]fn rotated_box_and_degenerate(){
        let b=Volume::Box{center:[4.,0.,0.],axes:[[0.,0.,2.],[0.,2.,0.],[-4.,0.,0.]]};
        assert!(b.contains([5.9,0.,0.9]));assert!(!b.contains([4.,0.,1.1]));
        assert!(!Volume::Box{center:[0.;3],axes:[[1.,0.,0.];3]}.valid());
    }
    #[test]fn invalid_actor_sample_does_not_change_zone_state(){
        let mut r=Runtime::default();r.zones.insert("test".into(),zone());r.rebase_actor([2.,0.,0.]).unwrap();
        assert!(r.validate_actor_sample([f32::NAN,0.,0.]).is_err());assert_eq!(r.zone_status("test"),Some(true));
    }
    #[test]fn prepared_restore_rejects_bad_time_or_position_without_mutation(){
        let mut r=Runtime::default();r.zones.insert("test".into(),zone());r.rebase_actor([2.,0.,0.]).unwrap();
        let s=Story::default();let saved=TimerSave{elapsed:0.1,states:vec![]};
        assert!(r.prepare_restore(&s,&saved,[0.,f32::NAN,0.]).is_err());
        assert!(r.prepare_restore(&s,&TimerSave{elapsed:0.25,states:vec![]},[0.;3]).is_err());
        assert_eq!(r.zone_status("test"),Some(true));assert_eq!(r.timer_snapshot(&s).elapsed,0.);
    }
    #[test]fn prepared_restore_rebases_without_synthetic_zone_events(){
        let mut r=Runtime::default();r.zones.insert("test".into(),zone());r.rebase_actor([0.;3]).unwrap();
        let mut s=Story::default();let saved=TimerSave{elapsed:0.125,states:vec![]};
        let plan=r.prepare_restore(&s,&saved,[2.,0.,0.]).unwrap();
        assert_eq!(r.zone_status("test"),Some(false));
        r.commit_restore(plan);
        assert_eq!(r.zone_status("test"),Some(true));assert_eq!(r.timer_snapshot(&s).elapsed,0.125);
        r.sample_actor(&mut s,[2.,0.,0.]).unwrap();assert!(s.drain().is_empty());
    }
    #[test]fn zone_edges_and_rebase(){
        let mut r=Runtime::default();r.zones.insert("test".into(),zone());let mut s=Story::default();
        r.sample_actor(&mut s,[2.,0.,0.]).unwrap();r.sample_actor(&mut s,[2.,0.,0.]).unwrap();
        assert_eq!(s.drain(),vec![crate::Event::Signal("zone_enter:test".into())]);
        r.sample_actor(&mut s,[0.;3]).unwrap();assert_eq!(s.drain(),vec![crate::Event::Signal("zone_leave:test".into())]);
        r.reset_timers();r.rebase_actor([2.,0.,0.]).unwrap();r.sample_actor(&mut s,[2.,0.,0.]).unwrap();assert!(s.drain().is_empty());
    }
    #[test]fn zone_condition_and_authored_task(){
        let mut r=Runtime::default();r.zones.insert("test".into(),zone());r.tasks.insert("intro".into(),task());
        let branch=parse_branch("{=actor_in_zone(test)} nil %=give_task(intro)%").unwrap();
        r.machines.push(Machine{id:"intro".into(),initial:"start".into(),states:[("start".into(),vec![Rule{branch,after:None}])].into_iter().collect()});
        let mut s=Story::default();r.sample_actor(&mut s,[0.;3]).unwrap();assert_eq!(r.update(&mut s,0.25).unwrap(),0);
        r.sample_actor(&mut s,[2.,0.,0.]).unwrap();assert_eq!(r.update(&mut s,0.25).unwrap(),1);assert_eq!(s.task("intro"),Some(crate::TaskState::Active));
        s.set_task("intro",crate::TaskState::Completed).unwrap();r.grant_task(&mut s,"intro").unwrap();assert_eq!(s.task("intro"),Some(crate::TaskState::Completed));
        assert!(r.grant_task(&mut s,"missing").is_err());
    }
    #[test]fn unknown_negative_zone_cannot_pass(){
        let mut r=Runtime::default();let branch=parse_branch("{!actor_in_zone(missing)} nil %+done%").unwrap();
        r.machines.push(Machine{id:"test".into(),initial:"start".into(),states:[("start".into(),vec![Rule{branch,after:None}])].into_iter().collect()});
        let mut s=Story::default();assert!(r.update(&mut s,0.25).is_err());assert!(!s.has("done"));
    }
}

#[cfg(test)]
mod timer_save_tests{
    use super::*;
    fn runtime()->Runtime{
        let mut r=Runtime::default();
        r.machines.push(Machine{id:"intro".into(),initial:"wait".into(),states:[("wait".into(),vec![Rule{branch:parse_branch("nil %+ready%").unwrap(),after:Some(1.)}])].into_iter().collect()});r
    }
    #[test]fn timer_continues_after_load(){
        let mut r=runtime();let mut s=Story::default();r.update(&mut s,0.25).unwrap();r.update(&mut s,0.25).unwrap();r.update(&mut s,0.125).unwrap();
        let saved=r.timer_snapshot(&s);let mut other=runtime();let mut restored=Story::default();restored.restore(&s.snapshot()).unwrap();other.restore_timers(&restored,&saved).unwrap();
        other.update(&mut restored,0.125).unwrap();assert!(!restored.has("ready"));other.update(&mut restored,0.25).unwrap();assert!(restored.has("ready"));
    }
    #[test]fn invalid_timer_does_not_replace_state(){
        let mut r=runtime();let mut s=Story::default();r.update(&mut s,0.25).unwrap();let mut bad=r.timer_snapshot(&s);bad.states[0].2=f32::NAN;
        assert!(r.restore_timers(&s,&bad).is_err());assert_eq!(r.timer_snapshot(&s).states[0].2,0.25);
        bad.states[0].2=0.25;bad.states[0].1="unknown".into();assert!(r.restore_timers(&s,&bad).is_err());
    }
}

impl Runtime{
    /// Resolve only exact, valid local zone targets. Never guess coordinates.
    pub fn task_zone_target(&self,target:&str)->Option<[f32;3]>{
        let zone=self.zones.get(target)?;
        if !zone.valid(){return None;}
        match zone.volumes.first()?{Volume::Sphere{center,..}|Volume::Box{center,..}=>Some(*center)}
    }
}
#[cfg(test)]
mod task_target_tests{
    use super::*;
    #[test]fn target_requires_known_valid_zone(){let mut r=Runtime::default();assert_eq!(r.task_zone_target("missing"),None);r.zones.insert("target".into(),Zone{volumes:vec![Volume::Sphere{center:[1.,2.,3.],radius:2.}]});assert_eq!(r.task_zone_target("target"),Some([1.,2.,3.]));assert_eq!(r.task_zone_target("other"),None);}
}

#[cfg(test)]
mod info_0610_tests{
    use super::*;
    #[test]fn explicit_info_aliases(){
        let b=parse_branch("{=has_alife_info(ready) !has_alife_info(done)} nil %=give_info_portion(done) =disable_info_portion(ready)%").unwrap();
        let mut s=Story::default();s.set_info("ready",true).unwrap();assert!(b.gate.permits(&s));
        for e in b.effects{e.apply(&mut s).unwrap();}assert!(s.has("done")&&!s.has("ready"));
    }
    #[test]fn unknown_callback_does_not_allow_fallback(){
        assert!(parse_branches("{=xr_conditions.unknown(a)} next, nil").is_err());
    }
}
