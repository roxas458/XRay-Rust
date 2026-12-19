#![forbid(unsafe_code)]
pub mod lua;
pub mod ui_events;
pub mod dialogue;
use std::collections::{BTreeMap,BTreeSet,VecDeque};

pub const MAX_EVENTS:usize=4096;
fn valid_id(id:&str)->bool{!id.is_empty()&&id.len()<=256&&!id.chars().any(char::is_control)}
#[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub enum TaskState{Active,Completed,Failed}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Event{Info{key:String,present:bool},Task{key:String,state:TaskState},Signal(String)}
#[derive(Clone,Default)]
pub struct Story{
    info:BTreeSet<String>,info_disables:std::sync::Arc<BTreeMap<String,Vec<String>>>,tasks:BTreeMap<String,TaskState>,events:VecDeque<Event>,npc_signals:VecDeque<(u32,String)>,
}
impl Story{
    pub fn has(&self,key:&str)->bool{self.info.contains(key)}
    pub fn info_count(&self)->usize{self.info.len()}
    pub fn task(&self,key:&str)->Option<TaskState>{self.tasks.get(key).copied()}
    pub fn tasks(&self)->impl Iterator<Item=(&str,TaskState)>+'_ {self.tasks.iter().map(|(k,v)|(k.as_str(),*v))}
    pub fn emit(&mut self,event:Event)->Result<(),String>{
        if self.events.len()>=MAX_EVENTS{return Err("event queue full".into());}
        self.events.push_back(event);Ok(())
    }
    /// Mounted definitions are not saved and never grant any flags on install.
    pub fn install_info_disables(&mut self,rules:std::sync::Arc<BTreeMap<String,Vec<String>>>){self.info_disables=rules;}
    pub(crate) fn set_script_info(&mut self,key:&str,present:bool)->Result<(),String>{
        if key.starts_with("xrr."){return Err("internal story marker is read-only to scripts".into());}
        self.set_info(key,present)
    }
    pub fn set_info(&mut self,key:&str,present:bool)->Result<(),String>{
        if !valid_id(key){return Err("invalid info portion".into());}
        if self.has(key)==present{return Ok(());}
        if !present{
            self.emit(Event::Info{key:key.into(),present:false})?;self.info.remove(key);return Ok(());
        }
        // Granting a portion removes its declared exclusions. Preflight every
        // change and the event budget before touching either state or events.
        let mut removed=BTreeSet::new();
        if let Some(disables)=self.info_disables.get(key){
            if disables.len()>256{return Err("info disable budget".into());}
            for id in disables{
                if !valid_id(id)||id==key||id.starts_with("xrr."){return Err("invalid info disable reference".into());}
                if self.has(id){removed.insert(id.clone());}
            }
        }
        if self.info.len()-removed.len()>=32768{return Err("info portion budget exceeded".into());}
        if self.events.len().saturating_add(removed.len()).saturating_add(1)>MAX_EVENTS{return Err("event queue full".into());}
        self.events.push_back(Event::Info{key:key.into(),present:true});self.info.insert(key.into());
        for id in removed{self.info.remove(&id);self.events.push_back(Event::Info{key:id,present:false});}
        Ok(())
    }
    pub fn set_task(&mut self,key:&str,state:TaskState)->Result<(),String>{
        if !valid_id(key){return Err("invalid task id".into());}
        let old=self.task(key);
        if old==Some(state){return Ok(());}
        if !matches!((old,state),(None,TaskState::Active)|(Some(TaskState::Active),TaskState::Completed|TaskState::Failed)){return Err("invalid task transition".into());}
        if self.tasks.len()>=8192&&old.is_none(){return Err("task budget exceeded".into());}
        self.emit(Event::Task{key:key.into(),state})?;
        self.tasks.insert(key.into(),state);Ok(())
    }
    pub fn signal(&mut self,name:&str)->Result<(),String>{
        if !valid_id(name){return Err("invalid signal".into());}self.emit(Event::Signal(name.into()))
    }
    pub fn drain(&mut self)->Vec<Event>{self.events.drain(..).collect()}
    /// Transient commands committed with native story transactions; not saved.
    pub fn queue_npc_signal(&mut self,id:u32,signal:&str)->Result<(),String>{
        if signal.is_empty()||signal.len()>96||!signal.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid NPC signal".into());}
        if self.npc_signals.len()>=128{return Err("NPC signal queue full".into());}
        self.npc_signals.push_back((id,signal.to_owned()));Ok(())
    }
    pub fn drain_npc_signals(&mut self)->Vec<(u32,String)>{self.npc_signals.drain(..).collect()}
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Effect{Give(String),Remove(String),Task(String,TaskState),Signal(String)}
impl Effect{pub fn apply(&self,s:&mut Story)->Result<(),String>{
    match self{Self::Give(k)=>s.set_info(k,true),Self::Remove(k)=>s.set_info(k,false),Self::Task(k,v)=>s.set_task(k,*v),Self::Signal(k)=>s.signal(k)}
}}
pub struct Trigger{pub event:Event,pub effects:Vec<Effect>,pub once:bool,pub fired:bool}
/// Event batches are processed transactionally and bounded. Newly generated events
/// are returned for the caller's next update, never recursively dispatched here.
pub fn dispatch(story:&mut Story,triggers:&mut [Trigger],events:&[Event])->Result<usize,String>{
    if triggers.len()>1024||events.len()>MAX_EVENTS||triggers.iter().any(|t|t.effects.len()>256){return Err("trigger budget exceeded".into());}
    if triggers.is_empty()||events.is_empty(){return Ok(0);}
    let mut next=story.clone();let mut fired=Vec::new();let mut effect_count=0usize;
    for event in events{
        for (i,t) in triggers.iter().enumerate(){
            if &t.event!=event||t.once&&(t.fired||fired.contains(&i)){continue;}
            if fired.len()>=1024{return Err("trigger dispatch limit exceeded".into());}
            effect_count+=t.effects.len();if effect_count>4096{return Err("trigger effect budget exceeded".into());}
            for effect in &t.effects{effect.apply(&mut next)?;}
            fired.push(i);
        }
    }
    *story=next;for &i in &fired{triggers[i].fired=true;}Ok(fired.len())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn oversized_trigger_is_atomic(){
        let mut s=Story::default();let event=Event::Signal("go".into());let mut t=[Trigger{event:event.clone(),effects:vec![Effect::Give("ready".into());257],once:true,fired:false}];
        assert!(dispatch(&mut s,&mut t,&[event]).is_err());assert!(!s.has("ready"));assert!(!t[0].fired);
    }
    #[test]fn script_cannot_change_internal_markers(){
        let mut s=Story::default();s.set_info("xrr.task.init.first",true).unwrap();
        assert!(s.set_script_info("xrr.task.init.first",false).is_err());
        assert!(s.set_script_info("xrr.logic.actor.__finished",true).is_err());
        assert!(s.has("xrr.task.init.first"));assert!(!s.has("xrr.logic.actor.__finished"));
        s.set_script_info("ready",true).unwrap();assert!(s.has("ready"));
    }
    #[test]fn info_idempotent(){let mut s=Story::default();s.set_info("a",true).unwrap();s.set_info("a",true).unwrap();assert_eq!(s.drain().len(),1);s.set_info("a",false).unwrap();assert!(!s.has("a"));}
    #[test]fn authored_info_exclusions_survive_restore_without_replay(){
        let mut s=Story::default();
        s.install_info_disables(std::sync::Arc::new(BTreeMap::from([("new".into(),vec!["old".into()])])));
        s.set_info("old",true).unwrap();let saved=s.snapshot();
        s.set_info("new",true).unwrap();assert!(s.has("new"));assert!(!s.has("old"));
        s.restore(&saved).unwrap();assert!(s.has("old"));assert!(!s.has("new"));assert!(s.drain().is_empty());
        s.set_info("new",true).unwrap();assert!(!s.has("old"));
        assert_eq!(s.drain(),vec![Event::Info{key:"new".into(),present:true},Event::Info{key:"old".into(),present:false}]);
    }
    #[test]fn info_exclusions_are_atomic_at_event_limit(){
        let mut s=Story::default();s.install_info_disables(std::sync::Arc::new(BTreeMap::from([("new".into(),vec!["old".into()])])));
        s.set_info("old",true).unwrap();while s.events.len()<MAX_EVENTS-1{s.signal("fill").unwrap();}
        assert!(s.set_info("new",true).is_err());assert!(s.has("old"));assert!(!s.has("new"));assert_eq!(s.events.len(),MAX_EVENTS-1);
    }
    #[test]fn task_transitions(){let mut s=Story::default();assert!(s.set_task("a",TaskState::Completed).is_err());s.set_task("a",TaskState::Active).unwrap();s.set_task("a",TaskState::Completed).unwrap();assert!(s.set_task("a",TaskState::Active).is_err());}
    #[test]fn trigger_once(){let mut s=Story::default();let e=Event::Signal("enter".into());let mut t=[Trigger{event:e.clone(),effects:vec![Effect::Give("started".into())],once:true,fired:false}];assert_eq!(dispatch(&mut s,&mut t,&[e.clone(),e]).unwrap(),1);assert!(s.has("started"));}
    #[test]fn trigger_atomic(){let mut s=Story::default();let e=Event::Signal("enter".into());let mut t=[Trigger{event:e.clone(),effects:vec![Effect::Give("a".into()),Effect::Task("missing".into(),TaskState::Completed)],once:true,fired:false}];assert!(dispatch(&mut s,&mut t,&[e]).is_err());assert!(!s.has("a"));assert!(!t[0].fired);}
}


/// Bridge ownership changes into story events. No retail quest completion is inferred.
pub fn inventory_events(story:&mut Story,changes:&[xray_game::inventory::Change])->Result<(),String>{
    use xray_game::inventory::Owner;
    let mut next=story.clone();
    for change in changes{
        let action=match (change.from,change.to){
            (_,Owner::Player)=>"inventory_acquired",
            (Owner::Player,_)=>"inventory_removed",
            _=>continue,
        };
        next.signal(&format!("{action}:{}",change.section))?;
    }
    *story=next;Ok(())
}
#[cfg(test)]
mod inventory_tests{
    use super::*;
    #[test]fn item_event(){
        use xray_game::inventory::{Change,Owner};
        let mut s=Story::default();
        inventory_events(&mut s,&[Change{id:1,section:"test".into(),from:Owner::Ground,to:Owner::Player}]).unwrap();
        assert_eq!(s.drain(),vec![Event::Signal("inventory_acquired:test".into())]);
    }
}


#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorySave{pub info:Vec<String>,pub tasks:Vec<(String,TaskState)>}
impl Story{
    pub fn snapshot(&self)->StorySave{StorySave{info:self.info.iter().cloned().collect(),tasks:self.tasks.iter().map(|(k,v)|(k.clone(),*v)).collect()}}
    pub fn restore(&mut self,s:&StorySave)->Result<(),String>{
        if s.info.len()>32768||s.tasks.len()>8192{return Err("story save exceeds limits".into());}
        let mut next=Self{info_disables:self.info_disables.clone(),..Self::default()};
        for k in &s.info{if !valid_id(k)||!next.info.insert(k.clone()){return Err("invalid or duplicate info portion".into());}}
        for (k,v) in &s.tasks{if !valid_id(k)||next.tasks.insert(k.clone(),*v).is_some(){return Err("invalid or duplicate task".into());}}
        *self=next;Ok(())
    }
}
#[cfg(test)]
mod save_tests{use super::*;#[test]fn completed_task_restore(){let mut s=Story::default();s.restore(&StorySave{info:vec!["intro".into()],tasks:vec![("a".into(),TaskState::Completed)]}).unwrap();assert!(s.has("intro"));assert_eq!(s.task("a"),Some(TaskState::Completed));assert!(s.drain().is_empty());}}

pub mod campaign;
