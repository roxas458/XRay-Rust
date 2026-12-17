//! Small, level-local projection of authored non-combat logic states.
//! Supported authored state, animation and signal projection; not a full retail Lua scheme interpreter.
use super::{Simulation,distance};
use std::collections::{BTreeMap,BTreeSet,HashMap};
#[derive(Clone,Debug)]
pub struct Rule{pub target:String,pub after:f32,pub game_after:Option<f32>,pub required:Vec<String>,pub absent:Vec<String>,pub signal:Option<String>}
#[derive(Clone,Debug)]
pub struct State{pub patrol:Option<usize>,pub rules:Vec<Rule>,pub cover:Option<String>,pub animation:Option<String>,pub animation_loop:bool}
#[derive(Clone,Debug)]
pub struct Scheme{pub initial:String,pub states:BTreeMap<String,State>}
#[derive(Clone,Debug)]
pub(super) struct Active{pub state:String,pub age:f32,pub game_age:f32,pub epoch:u64}
pub type SavedLogic=Vec<(u32,String,String,f32)>;
#[derive(Clone,Debug)]
pub(super) struct Exit{source:String,target:String,clip:String,elapsed:f32,seconds:f32}
/// NPC, source state, target state, exact clip, normalized elapsed phase.
pub type SavedExits=Vec<(u32,String,String,String,f32)>;
pub fn valid_signal(s:&str)->bool{!s.is_empty()&&s.len()<=96&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')}
impl Scheme{
    pub fn valid(&self,paths:usize)->bool{
        !self.states.is_empty()&&self.states.len()<=64&&self.states.contains_key(&self.initial)&&
        self.states.iter().all(|(id,s)|!id.is_empty()&&id.len()<=128&&s.patrol.is_none_or(|i|i<paths)&&s.cover.as_deref().is_none_or(valid_signal)&&s.animation.as_deref().is_none_or(super::animation::valid_name)&&s.rules.len()<=32&&s.rules.iter().all(|r|
            self.states.contains_key(&r.target)&&r.after.is_finite()&&(0.0..=1.0e9).contains(&r.after)&&r.game_after.is_none_or(|v|v.is_finite()&&(0.0..=1.0e9).contains(&v))&&r.required.len()+r.absent.len()<=16&&r.signal.as_deref().is_none_or(valid_signal)))
    }
}
impl Simulation{
    pub fn install_logic(&mut self,schemes:HashMap<(u32,String),Scheme>)->usize{
        self.logic=schemes.into_iter().filter(|(k,s)|s.valid(self.patrols.len())&&self.jobs.iter().any(|j|j.terrain==k.0&&j.name==k.1)).collect();
        self.active_logic.clear();self.pending_signals.clear();self.exits.clear();self.exit_catalog.clear();self.logic_elapsed=0.;self.last_game_time=None;
        let ids=self.agents.iter().map(|a|a.seed.id).collect::<Vec<_>>();
        for id in ids{if let Some(job)=self.job(id){if let Some(s)=self.logic.get(&(job.terrain,job.name.clone())){let state=s.initial.clone();self.active_logic.insert(id,Active{state,age:0.,game_age:0.,epoch:0});}}}
        // Initial state, including a stationary remark, owns movement from
        // the first tick. Do not retain a placeholder job's patrol.
        for a in &mut self.agents{
            let Some(j)=self.job_by_agent.get(&a.seed.id).and_then(|i|self.jobs.get(*i))else{continue;};
            let Some(s)=self.logic.get(&(j.terrain,j.name.clone()))else{continue;};
            a.patrol=s.states[&s.initial].patrol.map(|p|(p,0));a.route.clear();a.cursor=0;a.pause=0.;
        }
        self.cover_owners.clear();self.refresh_cover_owners();self.active_logic.len()
    }
    pub fn active_scheme(&self,id:u32)->Option<&str>{self.active_logic.get(&id).map(|a|a.state.as_str())}
    pub fn state_age(&self,id:u32)->Option<f32>{self.active_logic.get(&id).map(|a|a.age)}
    pub fn animation_names(&self,id:u32)->Vec<String>{
        let Some(a)=self.agents.iter().find(|a|a.seed.id==id)else{return Vec::new();};
        let Some(home)=self.assigned.get(&id)else{return Vec::new();};
        // Include all compatible authored jobs, including currently vacant ones.
        self.jobs.iter().filter(|j|j.terrain==*home&&self.job_matches(a,j))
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
    pub fn register_exit(&mut self,id:u32,base:&str,clip:&str,seconds:f32)->bool{
        if !seconds.is_finite()||!(0.05..=10.).contains(&seconds)||!super::animation::exit_candidates(base).iter().any(|n|n==clip)||
            !self.animation_names(id).iter().any(|n|n==base){return false;}
        self.exit_catalog.insert((id,base.to_owned()),(clip.to_owned(),seconds));true
    }
    pub fn exit_sample(&self,id:u32)->Option<(&str,u64,f32)>{
        let e=self.exits.get(&id)?;let active=self.active_logic.get(&id)?;
        Some((&e.clip,active.epoch,(e.elapsed/e.seconds).clamp(0.,1.)))
    }
    pub fn exit_snapshot(&self)->SavedExits{
        self.exits.iter().map(|(&id,e)|(id,e.source.clone(),e.target.clone(),e.clip.clone(),(e.elapsed/e.seconds).clamp(0.,1.))).collect()
    }
    pub fn validate_exit_save(&self,rows:&SavedExits,logic:&SavedLogic,nodes:&[(u32,u32,f32)])->Result<(),String>{
        if rows.len()>128{return Err("exit save budget".into());}
        let mut ids=BTreeSet::new();let mut covers=BTreeSet::new();
        for (id,source,target,clip,phase) in rows{
            if !ids.insert(*id)||!phase.is_finite()||!(0.0..=1.0).contains(phase)||!logic.iter().any(|r|r.0==*id&&r.2==*source){return Err("invalid exit state".into());}
            let s=self.state_for(*id,source).ok_or("exit source missing")?;
            let t=self.state_for(*id,target).ok_or("exit target missing")?;
            let cover=s.cover.as_ref().filter(|c|t.cover.as_ref()!=Some(*c)).ok_or("exit cover missing")?;
            let node=self.covers.get(cover).ok_or("unknown exit cover")?.node;
            if !covers.insert(cover)||!nodes.iter().any(|r|r.0==*id&&r.1==node)||!s.rules.iter().any(|r|r.target==*target){return Err("invalid exit route".into());}
            let base=s.animation.as_ref().ok_or("exit animation missing")?;
            let (expected,_)=self.exit_catalog.get(&(*id,base.clone())).ok_or("exit clip unavailable")?;
            if !s.animation_loop||expected!=clip{return Err("exit clip mismatch".into());}
        }Ok(())
    }
    pub fn restore_exits(&mut self,rows:&SavedExits)->Result<(),String>{
        self.validate_exit_save(rows,&self.logic_snapshot(),&self.saved_nodes())?;
        self.exits.clear();
        for (id,source,target,clip,phase) in rows{
            let base=self.state_for(*id,source).and_then(|s|s.animation.clone()).ok_or("exit animation missing")?;
            let seconds=self.exit_catalog[&(*id,base)].1;
            self.exits.insert(*id,Exit{source:source.clone(),target:target.clone(),clip:clip.clone(),elapsed:phase*seconds,seconds});
            if let Some(a)=self.agents.iter_mut().find(|a|a.seed.id==*id){a.route.clear();a.cursor=0;a.pause=0.;a.motion=xray_game::Motion::Idle;}
            if let Some(cover)=self.state_for(*id,source).and_then(|s|s.cover.clone()){self.cover_owners.insert(cover,*id);}
        }Ok(())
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
            if self.cover_owner(cover)!=Some(id)||npc.node!=c.node||distance(npc.position,self.nav.position(c.node)?)>0.001||npc.motion!=xray_game::Motion::Idle{return None;}
        }
        Some((name,a.epoch,state.animation_loop))
    }
    /// Queue a signal only for an active state's authored signal rule.
    /// No animation or patrol completion signals are fabricated.
    /// Only explicit native projection rules named anim_mark_<name> receive
    /// a mark. Never turn an arbitrary OMF label into anim_end or a Lua call.
    pub fn queue_animation_mark(&mut self,id:u32,mark:&str)->bool{
        if !valid_signal(mark)||mark.len()>80{return false;}
        self.queue_signal(id,&format!("anim_mark_{mark}"))
    }
    /// Explicit projected event rules only; reject events from an old
    /// state epoch or a pending animpoint exit.
    pub fn queue_animation_boundary(&mut self,id:u32,epoch:u64,mark:&str,enter:bool)->bool{
        if !valid_signal(mark)||mark.len()>80||self.active_animation(id).is_none_or(|(_,current,_)|current!=epoch){return false;}
        if enter{self.queue_animation_mark(id,mark)}else{self.queue_signal(id,&format!("anim_mark_end_{mark}"))}
    }
    pub fn queue_signal(&mut self,id:u32,signal:&str)->bool{
        if !valid_signal(signal)||self.exits.contains_key(&id){return false;}
        let Some(job)=self.job(id)else{return false;};
        let Some(active)=self.active_logic.get(&id)else{return false;};
        let Some(state)=self.logic.get(&(job.terrain,job.name.clone())).and_then(|s|s.states.get(&active.state))else{return false;};
        if !state.rules.iter().any(|r|r.signal.as_deref()==Some(signal)){return false;}
        let pending=self.pending_signals.entry(id).or_default();
        if pending.len()>=32&&!pending.contains(signal){return false;}
        pending.insert(signal.to_owned());true
    }
    /// Sample the session clock; a midnight wrap is forward progress. A large
    /// discontinuity is rebased rather than treated as elapsed state time.
    pub fn update_logic_at(&mut self,dt:f32,game_seconds:Option<f32>,has:impl Fn(&str)->bool){
        if !dt.is_finite()||dt<=0.{return;}
        if let Some(now)=game_seconds.filter(|v|v.is_finite()&&(0.0..86400.0).contains(v)){
            let elapsed=self.last_game_time.replace(now).map_or(0.,|old|(now-old).rem_euclid(86400.));
            if elapsed<=3600.5{for a in self.active_logic.values_mut(){a.game_age=(a.game_age+elapsed).min(1.0e9);}}
        }else{self.last_game_time=None;}
        self.update_logic(dt,has);
    }
    pub fn update_logic(&mut self,dt:f32,has:impl Fn(&str)->bool){
        if !dt.is_finite()||dt<=0.{return;}
        for e in self.exits.values_mut(){e.elapsed=(e.elapsed+dt.min(0.25)).min(e.seconds);}
        self.logic_elapsed=(self.logic_elapsed+dt.min(0.25)).min(0.5);
        if self.logic_elapsed<0.25{return;}
        let delta=std::mem::take(&mut self.logic_elapsed);
        for agent in &mut self.agents{
            let id=agent.seed.id;
            let Some(job)=self.job_by_agent.get(&id).and_then(|i|self.jobs.get(*i))else{continue;};
            let Some(scheme)=self.logic.get(&(job.terrain,job.name.clone()))else{continue;};
            let Some(active)=self.active_logic.get_mut(&id)else{continue;};
            if let Some(e)=self.exits.get(&id){
                if e.elapsed<e.seconds{continue;}
                let target=e.target.clone();self.exits.remove(&id);
                active.state=target;active.age=0.;active.game_age=0.;active.epoch=active.epoch.wrapping_add(1);self.pending_signals.remove(&id);
                agent.patrol=scheme.states[&active.state].patrol.map(|p|(p,0));agent.route.clear();agent.cursor=0;agent.pause=0.;
                continue;
            }
            active.age=(active.age+delta).min(1.0e9);
            // Change routes only at a graph anchor, never cut an unfinished edge.
            if !self.nav.position(agent.node).is_some_and(|p|distance(p,agent.position)<0.001){continue;}
            let Some(state)=scheme.states.get(&active.state)else{continue;};
            let Some(rule)=state.rules.iter().find(|r|active.age>=r.after&&r.game_after.is_none_or(|v|active.game_age>=v)&&r.required.iter().all(|k|has(k))&&r.absent.iter().all(|k|!has(k))&&r.signal.as_ref().is_none_or(|s|self.pending_signals.get(&id).is_some_and(|p|p.contains(s))))else{continue;};
            if let Some(cover)=state.cover.as_ref().filter(|c|scheme.states[&rule.target].cover.as_ref()!=Some(*c)){
                if state.animation_loop&&self.cover_owners.get(cover)==Some(&id)&&self.covers.get(cover).is_some_and(|c|c.node==agent.node){
                    if let Some((clip,seconds))=state.animation.as_ref().and_then(|base|self.exit_catalog.get(&(id,base.clone()))){
                        self.exits.insert(id,Exit{source:active.state.clone(),target:rule.target.clone(),clip:clip.clone(),seconds:*seconds,elapsed:0.});
                        agent.route.clear();agent.cursor=0;agent.pause=0.;agent.motion=xray_game::Motion::Idle;
                        self.pending_signals.remove(&id);continue;
                    }
                }
            }
            active.state=rule.target.clone();active.age=0.;active.game_age=0.;active.epoch=active.epoch.wrapping_add(1);self.pending_signals.remove(&id);
            agent.patrol=scheme.states[&active.state].patrol.map(|p|(p,0));agent.route.clear();agent.cursor=0;agent.pause=0.;
        }
        // Release completed exits and acquire new reservations immediately,
        // rather than waiting for the next navigation simulation tick.
        self.refresh_cover_owners();
    }
    pub fn logic_snapshot(&self)->SavedLogic{
        let mut rows=self.active_logic.iter().filter_map(|(id,a)|self.job(*id).map(|j|(*id,j.name.clone(),a.state.clone(),a.age))).collect::<Vec<_>>();
        rows.sort_by_key(|r|r.0);rows
    }
    pub fn game_timer_snapshot(&self)->Vec<(u32,f32)>{
        let mut rows=self.active_logic.iter().filter_map(|(&id,a)|self.job(id).map(|_|(id,a.game_age))).collect::<Vec<_>>();rows.sort_by_key(|r|r.0);rows
    }
    pub fn validate_game_timers(&self,rows:&[(u32,f32)],logic:&SavedLogic)->Result<(),String>{
        let mut ids=BTreeSet::new();
        if rows.len()>128||rows.iter().any(|(id,age)|!ids.insert(*id)||!age.is_finite()||!(0.0..=1.0e9).contains(age)||!logic.iter().any(|r|r.0==*id)){return Err("invalid NPC game timer save".into());}Ok(())
    }
    pub fn restore_game_timers(&mut self,rows:&[(u32,f32)])->Result<(),String>{
        self.validate_game_timers(rows,&self.logic_snapshot())?;
        for a in self.active_logic.values_mut(){a.game_age=0.;}
        for &(id,age) in rows{if let Some(a)=self.active_logic.get_mut(&id){a.game_age=age;}}
        self.last_game_time=None;Ok(())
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
        self.logic_elapsed=0.;self.last_game_time=None;self.active_logic.clear();self.pending_signals.clear();self.exits.clear();
        for a in &mut self.agents{
            let id=a.seed.id;
            let Some(j)=self.job_by_agent.get(&id).and_then(|i|self.jobs.get(*i))else{continue;};
            let Some(s)=self.logic.get(&(j.terrain,j.name.clone()))else{continue;};
            let (state,age)=rows.iter().find(|r|r.0==id).map(|r|(r.2.clone(),r.3)).unwrap_or_else(||(s.initial.clone(),0.));
            a.patrol=s.states[&state].patrol.map(|p|(p,self.patrols[p].nodes.iter().position(|n|*n==a.node).unwrap_or(0)));
            a.route.clear();a.cursor=0;a.pause=0.;self.active_logic.insert(id,Active{state,age,game_age:0.,epoch:0});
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
        let scheme=Scheme{initial:"walker@start".into(),states:[("walker@start".into(),State{patrol:Some(0),cover:None,animation:None,animation_loop:false,rules:vec![Rule{target:"remark@wait".into(),after:0.5,game_after:None,required:vec!["ready".into()],absent:vec![],signal:None}]}),("remark@wait".into(),State{patrol:None,cover:None,animation:None,animation_loop:false,rules:vec![]})].into_iter().collect()};
        assert_eq!(s.install_logic([((0,"j".into()),scheme)].into_iter().collect()),1);s
    }
    #[test]fn restore_discards_stale_active_record(){let mut s=sim();let rows=s.logic_snapshot();s.active_logic.insert(999,Active{state:"stale".into(),age:0.,game_age:10.,epoch:0});assert!(!s.game_timer_snapshot().iter().any(|r|r.0==999));s.restore_logic(&rows).unwrap();assert!(s.active_scheme(999).is_none());}
    #[test]fn game_timer_save_roundtrip(){let mut s=sim();s.update_logic_at(0.25,Some(100.),|_|false);s.update_logic_at(0.25,Some(115.),|_|false);let logic=s.logic_snapshot();let timers=s.game_timer_snapshot();let mut t=sim();t.restore_logic(&logic).unwrap();t.restore_game_timers(&timers).unwrap();assert_eq!(t.game_timer_snapshot(),timers);assert!(t.restore_game_timers(&[(999,1.)]).is_err());assert_eq!(t.game_timer_snapshot(),timers);}
    #[test]fn game_timer_wrap_and_rebase(){
        let mut s=sim();let r=&mut s.logic.get_mut(&(0,"j".into())).unwrap().states.get_mut("walker@start").unwrap().rules[0];r.after=0.;r.game_after=Some(20.);
        s.update_logic_at(0.25,Some(86390.),|_|true);assert_eq!(s.active_scheme(1),Some("walker@start"));
        s.update_logic_at(0.25,Some(5.),|_|true);assert_eq!(s.active_scheme(1),Some("walker@start"));
        s.update_logic_at(0.25,Some(10.),|_|true);assert_eq!(s.active_scheme(1),Some("remark@wait"));
    }
    #[test]fn named_job_animation_catalog(){
        let mut s=sim();s.set_job_names(1,vec!["named".into()]);
        s.jobs[0].section="named".into();
        s.logic.get_mut(&(0,"j".into())).unwrap().states.get_mut("remark@wait").unwrap().animation=Some("idle_0_idle_1".into());
        assert_eq!(s.animation_names(1),vec!["idle_0_idle_1"]);
    }
    #[test]fn initial_remark_does_not_move(){
        let mut s=sim();let mut schemes=s.logic.clone();
        schemes.get_mut(&(0,"j".into())).unwrap().initial="remark@wait".into();
        s.install_logic(schemes);
        for _ in 0..30{s.advance(0.1,[0.;3]);}
        assert_eq!(s.agents[0].position,[0.;3]);assert_eq!(s.active_scheme(1),Some("remark@wait"));
    }
    #[test]fn conditional_transition_and_save(){let mut s=sim();s.update_logic(0.25,|_|true);let save=s.logic_snapshot();let mut t=sim();t.restore_logic(&save).unwrap();t.update_logic(0.25,|_|false);assert_eq!(t.active_scheme(1),Some("walker@start"));t.update_logic(0.25,|_|true);assert_eq!(t.active_scheme(1),Some("remark@wait"));for _ in 0..30{t.advance(0.1,[0.;3]);}assert_eq!(t.agents[0].position,[0.;3]);}
    #[test]fn boundary_dispatch_rejects_stale_epoch(){
        let mut s=sim();
        let state=s.logic.get_mut(&(0,"j".into())).unwrap().states.get_mut("walker@start").unwrap();
        state.animation=Some("idle_0_idle_1".into());
        state.rules[0].signal=Some("anim_mark_end_Left".into());state.rules[0].after=0.;
        let epoch=s.active_animation(1).unwrap().1;
        assert!(!s.queue_animation_boundary(1,epoch.wrapping_add(1),"Left",false));
        assert!(!s.queue_animation_boundary(1,epoch,"Left",true));
        assert!(s.queue_animation_boundary(1,epoch,"Left",false));
    }
    #[test]fn mark_dispatch_requires_explicit_rule(){
        let mut s=sim();
        let rule=&mut s.logic.get_mut(&(0,"j".into())).unwrap().states.get_mut("walker@start").unwrap().rules[0];
        rule.signal=Some("anim_mark_Left".into());rule.after=0.;
        assert!(!s.queue_animation_mark(1,"unknown"));
        assert!(!s.queue_animation_mark(1,"bad name"));
        assert!(s.queue_animation_mark(1,"Left"));s.update_logic(0.25,|_|true);
        assert_eq!(s.active_scheme(1),Some("remark@wait"));
    }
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
    #[test]fn exit_holds_reservation_and_roundtrips(){
        let mut s=sim();
        s.covers.insert("point".into(),crate::SmartCover{name:"point".into(),description:"sit".into(),position:[0.;3],node:0,yaw:0.});
        let state=s.logic.get_mut(&(0,"j".into())).unwrap().states.get_mut("walker@start").unwrap();
        state.cover=Some("point".into());state.animation=Some("animpoint_sit_normal_idle_1".into());state.animation_loop=true;
        s.refresh_cover_owners();
        assert!(s.register_exit(1,"animpoint_sit_normal_idle_1","animpoint_sit_normal_out_0",0.5));
        s.update_logic(0.25,|_|true);s.update_logic(0.25,|_|true);
        assert_eq!(s.active_scheme(1),Some("walker@start"));assert_eq!(s.cover_owner("point"),Some(1));
        assert!(!s.queue_signal(1,"anim_end"));
        s.update_logic(0.25,|_|false);
        let rows=s.exit_snapshot();assert_eq!(rows[0].4,0.5);
        let logic=s.logic_snapshot();let nodes=s.saved_nodes();s.restore_nodes(&nodes).unwrap();s.restore_logic(&logic).unwrap();s.restore_exits(&rows).unwrap();
        assert_eq!(s.exit_sample(1).unwrap().2,0.5);
        s.advance(0.1,[0.;3]);assert_eq!(s.agents[0].position,[0.;3]);
        s.update_logic(0.25,|_|false);s.refresh_cover_owners();
        assert_eq!(s.active_scheme(1),Some("remark@wait"));assert_eq!(s.cover_owner("point"),None);assert!(s.exit_sample(1).is_none());
    }
    #[test]fn invalid_exit_clip_does_not_register(){
        let mut s=sim();
        assert!(!s.register_exit(1,"animpoint_sit_normal_idle_1","animpoint_sit_normal_out_0",0.5));
        assert!(!s.register_exit(1,"idle_0_idle_1","idle_0_idle_2",f32::NAN));
        assert!(s.exit_snapshot().is_empty());
    }
    #[test]fn invalid_save_rejected(){let mut s=sim();let mut rows=s.logic_snapshot();rows[0].2="missing".into();assert!(s.restore_logic(&rows).is_err());assert_eq!(s.active_scheme(1),Some("walker@start"));}
}
