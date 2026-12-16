//! Bounded declarative subset of authored CoP logic. Unknown callbacks fail closed.
use crate::{Story,Effect,dialogue::Gate};
use std::collections::{BTreeMap,BTreeSet};
#[derive(Clone,Debug)]
pub struct Branch{pub gate:Gate,pub next:Option<String>,pub effects:Vec<Effect>,pub terminal:bool}
fn identifier(s:&str)->bool{!s.is_empty()&&s.len()<=256&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'@'||b==b'.')}
fn tokens(text:&str,gate:bool)->Result<Vec<(bool,String)>,String>{
    let mut out=Vec::new();
    for token in text.split_whitespace(){
        let (positive,key)=if let Some(k)=token.strip_prefix('+'){(true,k)}else if let Some(k)=token.strip_prefix('-'){(false,k)}else{return Err("unsupported condition or action callback".into());};
        if !identifier(key)||out.len()>=64{return Err(if gate{"invalid condition"}else{"invalid effect"}.into());}
        out.push((positive,key.to_owned()));
    }Ok(out)
}
pub fn parse_branch(text:&str)->Result<Branch,String>{
    if text.len()>4096||text.contains(','){return Err("compound condition list unsupported".into());}
    let mut rest=text.trim();let mut gate=Gate::default();
    if let Some(s)=rest.strip_prefix('{'){
        let (cond,tail)=s.split_once('}').ok_or("unterminated condition")?;
        for (positive,key) in tokens(cond,true)?{if positive{gate.required.push(key);}else{gate.absent.push(key);}}
        rest=tail.trim();
    }
    let (target,effects)=if let Some((head,tail))=rest.split_once('%'){
        let tail=tail.strip_suffix('%').ok_or("unterminated action")?;
        let effects=tokens(tail,false)?.into_iter().map(|(positive,key)|if positive{Effect::Give(key)}else{Effect::Remove(key)}).collect();
        (head.trim(),effects)
    }else{(rest,Vec::new())};
    let next=if target.is_empty()||target=="nil"{None}else if identifier(target){Some(target.into())}else{return Err("unsupported transition target".into());};
    if target.is_empty()&&effects.is_empty(){return Err("empty branch".into());}
    Ok(Branch{gate,next,effects,terminal:target=="nil"})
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
pub struct Runtime{pub machines:Vec<Machine>,pub tasks:BTreeMap<String,TaskMeta>,pub difficulty:Option<Difficulty>,pub exits:Vec<LevelExit>,pub changers:Vec<LevelChanger>,elapsed:f32,ages:BTreeMap<String,(String,f32)>}
#[derive(Clone,Debug)]
pub struct Difficulty{pub name:String,pub factors:BTreeMap<String,f32>}
#[derive(Clone,Debug)]
pub struct LevelExit{pub from:u8,pub to:u8,pub source:u16,pub destination:u16}
fn marker(id:&str,state:&str)->String{format!("xrr.logic.{id}.{state}")}
impl Runtime{
    /// Persist the active state in existing story info storage; timers restart
    /// after a load. No authored flags are invented for unsupported callbacks.
    pub fn update(&mut self,story:&mut Story,dt:f32)->Result<usize,String>{
        if !dt.is_finite()||dt<0.{return Err("invalid campaign delta".into());}
        self.elapsed+=dt.min(0.25);if self.elapsed<0.25{return Ok(0);}
        let elapsed=std::mem::take(&mut self.elapsed);
        let mut next=story.clone();let mut ages=self.ages.clone();let mut changed=0;
        for machine in self.machines.iter().take(128){
            machine.validate()?;
            let active=machine.states.keys().filter(|s|next.has(&marker(&machine.id,s))).cloned().collect::<Vec<_>>();
            if active.len()>1{return Err("multiple active logic states".into());}
            let done=marker(&machine.id,"__finished");
            if next.has(&done){continue;}
            let current=active.first().cloned().unwrap_or_else(||machine.initial.clone());
            let age=ages.entry(machine.id.clone()).or_insert((current.clone(),0.));
            if age.0!=current{*age=(current.clone(),0.);}
            age.1+=elapsed;
            if active.is_empty(){next.set_info(&marker(&machine.id,&current),true)?;}
            let Some(rule)=machine.states[&current].iter().find(|r|r.after.is_none_or(|t|age.1>=t)&&r.branch.gate.permits(&next))else{continue;};
            for effect in &rule.branch.effects{effect.apply(&mut next)?;}
            if let Some(target)=&rule.branch.next{
                if target!=&current{next.set_info(&marker(&machine.id,&current),false)?;next.set_info(&marker(&machine.id,target),true)?;*age=(target.clone(),0.);}
                else{age.1=0.;}
            }else if rule.branch.terminal{
                next.set_info(&marker(&machine.id,&current),false)?;next.set_info(&done,true)?;
            }else{age.1=0.;}
            changed+=1;
        }
        *story=next;self.ages=ages;Ok(changed)
    }
    pub fn reset_timers(&mut self){self.elapsed=0.;self.ages.clear();}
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
    #[test]fn unsupported(){assert!(parse_branch("{=actor_in_zone(zone)} next").is_err());assert!(parse_branch("next %=give_task(t)%").is_err());assert!(parse_branch("{+a} x, y").is_err());}
    #[test]fn state_persist(){let mut r=Runtime::default();r.machines.push(Machine{id:"actor".into(),initial:"start".into(),states:[("start".into(),vec![Rule{branch:parse_branch("end %+intro%").unwrap(),after:Some(0.5)}]),("end".into(),vec![])].into_iter().collect()});let mut s=Story::default();r.update(&mut s,0.25).unwrap();assert!(!s.has("intro"));r.update(&mut s,0.25).unwrap();assert!(s.has("intro"));let saved=s.snapshot();let mut restored=Story::default();restored.restore(&saved).unwrap();r.reset_timers();assert_eq!(r.update(&mut restored,0.25).unwrap(),0);}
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
