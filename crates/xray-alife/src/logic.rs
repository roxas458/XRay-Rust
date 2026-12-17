//! Small, level-local projection of authored non-combat logic states.
//! No original animation, combat, cover or arbitrary script scheme emulation.
use super::{Simulation,distance};
use std::collections::{BTreeMap,BTreeSet,HashMap};
#[derive(Clone,Debug)]
pub struct Rule{pub target:String,pub after:f32,pub required:Vec<String>,pub absent:Vec<String>,pub signal:Option<String>}
#[derive(Clone,Debug)]
pub struct State{pub patrol:Option<usize>,pub rules:Vec<Rule>,pub cover:Option<String>,pub animation:Option<String>,pub animation_loop:bool}
#[derive(Clone,Debug)]
pub struct Scheme{pub initial:String,pub states:BTreeMap<String,State>}
#[derive(Clone,Debug)]
pub(super) struct Active{pub state:String,pub age:f32,pub epoch:u64}
pub type SavedLogic=Vec<(u32,String,String,f32)>;
pub fn valid_signal(s:&str)->bool{!s.is_empty()&&s.len()<=96&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')}
impl Scheme{
    pub fn valid(&self,paths:usize)->bool{
        !self.states.is_empty()&&self.states.len()<=64&&self.states.contains_key(&self.initial)&&
        self.states.iter().all(|(id,s)|!id.is_empty()&&id.len()<=128&&s.patrol.is_none_or(|i|i<paths)&&s.cover.as_deref().is_none_or(valid_signal)&&s.animation.as_deref().is_none_or(super::animation::valid_name)&&s.rules.len()<=32&&s.rules.iter().all(|r|
            self.states.contains_key(&r.target)&&r.after.is_finite()&&(0.0..=1.0e9).contains(&r.after)&&r.required.len()+r.absent.len()<=16&&r.signal.as_deref().is_none_or(valid_signal)))
    }
}
impl Simulation{
    pub fn install_logic(&mut self,schemes:HashMap<(u32,String),Scheme>)->usize{
        self.logic=schemes.into_iter().filter(|(k,s)|s.valid(self.patrols.len())&&self.jobs.iter().any(|j|j.terrain==k.0&&j.name==k.1)).collect();
        self.active_logic.clear();self.pending_signals.clear();self.logic_elapsed=0.;
        let ids=self.agents.iter().map(|a|a.seed.id).collect::<Vec<_>>();
        for id in ids{if let Some(job)=self.job(id){if let Some(s)=self.logic.get(&(job.terrain,job.name.clone())){let state=s.initial.clone();self.active_logic.insert(id,Active{state,age:0.,epoch:0});}}}
        self.cover_owners.clear();self.refresh_cover_owners();self.active_logic.len()
    }
    pub fn active_scheme(&self,id:u32)->Option<&str>{self.active_logic.get(&id).map(|a|a.state.as_str())}
    pub fn animation_names(&self,id:u32)->Vec<String>{
        let Some(a)=self.agents.iter().find(|a|a.seed.id==id)else{return Vec::new();};
        let Some(home)=self.assigned.get(&id)else{return Vec::new();};
        // Include all compatible authored jobs, including currently vacant ones.
        self.jobs.iter().filter(|j|j.terrain==*home&&j.section==a.seed.section)
            .filter_map(|j|self.logic.get(&(j.terrain,j.name.clone())))
            .flat_map(|s|s.states.values().filter_map(|s|s.animation.clone()))
            .collect::<BTreeSet<_>>().into_iter().collect()
    }
    fn state_for(&self,id:u32,state:&str)->Option<&State>{
        let j=self.job(id)?;self.logic.get(&(j.terrain,j.name.clone()))?.states.get(state)
    }
    pub fn animation_for_state(&self,id:u32,state:&str)->Option<(&str,bool)>{
        let state=self.state_for(id,state)?;Some((state.animation.as_deref()?,state.animation_loop))
    }
    pub fn cover_owner(&self,name:&str)->Option<u32>{self.cover_owners.get(name).copied()}
    pub(super) fn refresh_cover_owners(&mut self){
        let mut requested=BTreeMap::<String,Vec<(i32,u32)>>::new();
        for a in &self.agents{
            let id=a.seed.id;
            let Some(name)=self.active_scheme(id).and_then(|s|self.state_for(id,s)).and_then(|s|s.cover.as_ref())else{continue;};
            if self.covers.contains_key(name){requested.entry(name.clone()).or_default().push((self.job(id).map(|j|j.priority).unwrap_or(0),id));}
        }
        self.cover_owners.retain(|name,id|requested.get(name).is_some_and(|v|v.iter().any(|(_,i)|*i==*id)));
        for (name,mut candidates) in requested{
            candidates.sort_by(|a,b|b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            if let Some((_,id))=candidates.first(){self.cover_owners.entry(name).or_insert(*id);}
        }
    }
    pub fn active_animation(&self,id:u32)->Option<(&str,u64,bool)>{
        let j=self.job(id)?;let a=self.active_logic.get(&id)?;
        let state=self.logic.get(&(j.terrain,j.name.clone()))?.states.get(&a.state)?;
        let name=state.animation.as_deref()?;
        if let Some(cover)=&state.cover{
            let c=self.covers.get(cover)?;let npc=self.agents.iter().find(|npc|npc.seed.id==id)?;
            if self.cover_owner(cover)!=Some(id)||npc.node!=c.node||distance(npc.position,self.nav.position(c.node)?)>0.001{return None;}
        }
        Some((name,a.epoch,state.animation_loop))
    }
    /// Queue a signal only for an active state's authored signal rule.
    /// No animation or patrol completion signals are fabricated.
    pub fn queue_signal(&mut self,id:u32,signal:&str)->bool{
        if !valid_signal(signal){return false;}
        let Some(job)=self.job(id)else{return false;};
        let Some(active)=self.active_logic.get(&id)else{return false;};
        let Some(state)=self.logic.get(&(job.terrain,job.name.clone())).and_then(|s|s.states.get(&active.state))else{return false;};
        if !state.rules.iter().any(|r|r.signal.as_deref()==Some(signal)){return false;}
        let pending=self.pending_signals.entry(id).or_default();
        if pending.len()>=32&&!pending.contains(signal){return false;}
        pending.insert(signal.to_owned());true
    }
    pub fn update_logic(&mut self,dt:f32,has:impl Fn(&str)->bool){
        if !dt.is_finite()||dt<=0.{return;}
        self.logic_elapsed=(self.logic_elapsed+dt.min(0.25)).min(0.5);
        if self.logic_elapsed<0.25{return;}
        let delta=std::mem::take(&mut self.logic_elapsed);
        for agent in &mut self.agents{
            let id=agent.seed.id;
            let Some(job)=self.job_by_agent.get(&id).and_then(|i|self.jobs.get(*i))else{continue;};
            let Some(scheme)=self.logic.get(&(job.terrain,job.name.clone()))else{continue;};
            let Some(active)=self.active_logic.get_mut(&id)else{continue;};
            active.age=(active.age+delta).min(1.0e9);
            // Change routes only at a graph anchor, never cut an unfinished edge.
            if !self.nav.position(agent.node).is_some_and(|p|distance(p,agent.position)<0.001){continue;}
            let Some(state)=scheme.states.get(&active.state)else{continue;};
            let Some(rule)=state.rules.iter().find(|r|active.age>=r.after&&r.required.iter().all(|k|has(k))&&r.absent.iter().all(|k|!has(k))&&r.signal.as_ref().is_none_or(|s|self.pending_signals.get(&id).is_some_and(|p|p.contains(s))))else{continue;};
            active.state=rule.target.clone();active.age=0.;active.epoch=active.epoch.wrapping_add(1);self.pending_signals.remove(&id);
            agent.patrol=scheme.states[&active.state].patrol.map(|p|(p,0));agent.route.clear();agent.cursor=0;agent.pause=0.;
        }
    }
    pub fn logic_snapshot(&self)->SavedLogic{
        let mut rows=self.active_logic.iter().filter_map(|(id,a)|self.job(*id).map(|j|(*id,j.name.clone(),a.state.clone(),a.age))).collect::<Vec<_>>();
        rows.sort_by_key(|r|r.0);rows
    }
    pub fn validate_logic_save(&self,rows:&SavedLogic)->Result<(),String>{
        if rows.len()>128{return Err("NPC logic save budget".into());}
        let mut ids=BTreeSet::new();
        for (id,job,state,age) in rows{
            let j=self.job(*id).ok_or("saved NPC job unavailable")?;
            if !ids.insert(*id)||j.name!=*job||!age.is_finite()||!(0.0..=1.0e9).contains(age)||
                !self.logic.get(&(j.terrain,j.name.clone())).is_some_and(|s|s.states.contains_key(state)){return Err("invalid saved NPC logic".into());}
        }Ok(())
    }
    pub fn restore_logic(&mut self,rows:&SavedLogic)->Result<(),String>{
        self.validate_logic_save(rows)?;
        self.logic_elapsed=0.;self.pending_signals.clear();
        for a in &mut self.agents{
            let id=a.seed.id;
            let Some(j)=self.job_by_agent.get(&id).and_then(|i|self.jobs.get(*i))else{continue;};
            let Some(s)=self.logic.get(&(j.terrain,j.name.clone()))else{continue;};
            let (state,age)=rows.iter().find(|r|r.0==id).map(|r|(r.2.clone(),r.3)).unwrap_or_else(||(s.initial.clone(),0.));
            a.patrol=s.states[&state].patrol.map(|p|(p,self.patrols[p].nodes.iter().position(|n|*n==a.node).unwrap_or(0)));
            a.route.clear();a.cursor=0;a.pause=0.;self.active_logic.insert(id,Active{state,age,epoch:0});
        }self.cover_owners.clear();self.refresh_cover_owners();Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{Job,Navigation,Node,Patrol,Seed,Terrain,NONE};
    fn sim()->Simulation{
        let n=Navigation::new(vec![Node{position:[0.;3],links:[1,NONE,NONE,NONE]},Node{position:[1.,0.,0.],links:[0,NONE,NONE,NONE]}]).unwrap();
        let mut s=Simulation::new(n,vec![Terrain{name:"home".into(),position:[0.;3],node:0}],vec![Patrol{name:"walk".into(),nodes:vec![0,1],links:vec![(0,1)]}],vec![Seed{id:1,squad:None,section:"npc".into(),visual:None,position:[0.;3],node:0}]);
        s.assign_terrain(1,0);s.install_jobs(vec![Job{name:"j".into(),terrain:0,section:"npc".into(),patrol:0,priority:1}]);
        let scheme=Scheme{initial:"walker@start".into(),states:[("walker@start".into(),State{patrol:Some(0),cover:None,animation:None,animation_loop:false,rules:vec![Rule{target:"remark@wait".into(),after:0.5,required:vec!["ready".into()],absent:vec![],signal:None}]}),("remark@wait".into(),State{patrol:None,cover:None,animation:None,animation_loop:false,rules:vec![]})].into_iter().collect()};
        assert_eq!(s.install_logic([((0,"j".into()),scheme)].into_iter().collect()),1);s
    }
    #[test]fn conditional_transition_and_save(){let mut s=sim();s.update_logic(0.25,|_|true);let save=s.logic_snapshot();let mut t=sim();t.restore_logic(&save).unwrap();t.update_logic(0.25,|_|false);assert_eq!(t.active_scheme(1),Some("walker@start"));t.update_logic(0.25,|_|true);assert_eq!(t.active_scheme(1),Some("remark@wait"));for _ in 0..30{t.advance(0.1,[0.;3]);}assert_eq!(t.agents[0].position,[0.;3]);}
    #[test]fn scoped_signal_and_consumption(){
        let mut s=sim();let scheme=s.logic.get_mut(&(0,"j".into())).unwrap();
        let rule=&mut scheme.states.get_mut("walker@start").unwrap().rules[0];rule.signal=Some("start".into());rule.after=0.;
        assert!(!s.queue_signal(2,"start"));assert!(!s.queue_signal(1,"unknown"));
        s.update_logic(0.25,|_|true);assert_eq!(s.active_scheme(1),Some("walker@start"));
        assert!(s.queue_signal(1,"start"));s.update_logic(0.25,|_|true);assert_eq!(s.active_scheme(1),Some("remark@wait"));
        assert!(!s.queue_signal(1,"start"));assert!(!s.pending_signals.contains_key(&1));
    }
    #[test]fn cover_reservation_released_on_transition(){
        let mut s=sim();
        s.covers.insert("point".into(),crate::SmartCover{name:"point".into(),description:"sit".into(),position:[0.;3],node:0,yaw:0.});
        s.logic.get_mut(&(0,"j".into())).unwrap().states.get_mut("walker@start").unwrap().cover=Some("point".into());
        s.refresh_cover_owners();assert_eq!(s.cover_owner("point"),Some(1));
        s.update_logic(0.25,|_|true);s.update_logic(0.25,|_|true);s.refresh_cover_owners();assert_eq!(s.cover_owner("point"),None);
    }
    #[test]fn invalid_save_rejected(){let mut s=sim();let mut rows=s.logic_snapshot();rows[0].2="missing".into();assert!(s.restore_logic(&rows).is_err());assert_eq!(s.active_scheme(1),Some("walker@start"));}
}
