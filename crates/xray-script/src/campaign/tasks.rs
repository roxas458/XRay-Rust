//! Native subset of CoP task-manager LTX. No guessed script callbacks.
use super::{Branch,Runtime,parse_branches,identifier};
use crate::{Story,TaskState};
use xray_game::inventory::Inventory;
use std::collections::BTreeMap;

#[derive(Clone,Debug)]
pub struct TaskPlan{
    rules:Vec<Vec<Branch>>,status_callback:Option<String>,init:Vec<Branch>,complete:Vec<Branch>,fail:Vec<Branch>,money:u64,
}
/// Explicit bridge result; unavailable is distinct from a quest still active.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum StatusPoll{Unavailable,Pending,Complete,Fail}
fn actions(text:&str)->Result<Vec<Branch>,String>{
    if text.trim().is_empty(){return Ok(vec![]);}
    let rows=parse_branches(text)?;
    if rows.iter().any(|b|b.next.is_some()||b.terminal){return Err("task action must contain effects only".into());}
    Ok(rows)
}
impl TaskPlan{
    pub fn parse(rows:&BTreeMap<String,String>)->Result<Option<Self>,String>{
        let mut rules=BTreeMap::new();
        for (k,v) in rows{
            if let Some(n)=k.strip_prefix("condlist_"){
                let n=n.parse::<u16>().map_err(|_|"invalid task condition index")?;
                if rules.insert(n,v).is_some()||rules.len()>64{return Err("duplicate or excessive task conditions".into());}
            }
        }
        let status_callback=rows.get("status_functor").map(|v|v.trim()).filter(|v|!v.is_empty()).map(str::to_owned);
        if rules.is_empty()&&status_callback.is_none(){return Ok(None);}
        if status_callback.as_ref().is_some_and(|v|crate::lua::persistent::callback(v).is_none())||status_callback.is_some()&&!rules.is_empty(){
            return Err("unsupported status functor or mixed condition authority".into());
        }
        // Repeated/reversed quests and unknown rewards must not be discarded.
        if rows.iter().any(|(k,v)|!v.trim().is_empty()&&(matches!(k.as_str(),"on_reversed"|"on_job_descr"|"time")||k.starts_with("reward_")&&k!="reward_money")){
            return Err("unsupported task functor, timer or reward".into());
        }
        let mut terminal=Vec::new();let mut branch_count=0usize;
        for v in rules.into_values(){
            let mut list=Vec::new();
            for b in parse_branches(v)?{
                branch_count+=1;if branch_count>128{return Err("task branch budget".into());}
                if b.terminal&&b.next.is_none()&&b.effects.is_empty(){list.push(b);continue;}
                if !matches!(b.next.as_deref(),Some("complete"|"fail"))||b.terminal||!b.effects.is_empty()||
                    b.gate.required.is_empty()&&b.gate.absent.is_empty()&&b.zones.is_empty(){
                    return Err("unsupported or unconditional task status".into());
                }
                list.push(b);
            }
            terminal.push(list);
        }
        let read=|k:&str|rows.get(k).map(String::as_str).unwrap_or("");
        let money=if read("reward_money").trim().is_empty(){0}else{read("reward_money").trim().parse::<u64>().map_err(|_|"unsupported money reward")?};
        if money>1_000_000_000{return Err("task reward budget".into());}
        Ok(Some(Self{rules:terminal,status_callback,init:actions(read("on_init"))?,complete:actions(read("on_complete"))?,fail:actions(read("on_fail"))?,money}))
    }
    fn validate(&self,runtime:&Runtime)->Result<(),String>{
        for b in self.rules.iter().flatten().chain(&self.init).chain(&self.complete).chain(&self.fail){
            for (name,_) in &b.zones{if !runtime.zones.contains_key(name){return Err(format!("unresolved task zone: {name}"));}}
            for e in &b.effects{runtime.validate_authored_effect(e)?;}
        }Ok(())
    }
}
fn task_marker(id:&str)->Result<String,String>{
    let marker=format!("xrr.task.init.{id}");
    if !identifier(id)||marker.len()>256{return Err("invalid task marker".into());}
    Ok(marker)
}
fn permits(r:&Runtime,b:&Branch,s:&Story)->bool{
    b.gate.permits(s)&&b.zones.iter().all(|(name,inside)|r.zone_status(name)==Some(*inside))
}
fn apply(r:&Runtime,branches:&[Branch],story:&mut Story)->Result<(),String>{
    if let Some(b)=branches.iter().find(|b|permits(r,b,story)){
        for e in &b.effects{
            r.apply_authored_effect(story,e)?;
        }
    }Ok(())
}
impl Runtime{
    /// Drop unresolved native plans after the complete level catalog is known.
    /// Metadata remains visible, but unsupported tasks are never auto-completed.
    pub fn validate_task_plans(&mut self){
        let bad=self.task_plans.iter().filter_map(|(id,p)|task_marker(id).and_then(|_|if self.tasks.contains_key(id){p.validate(self)}else{Err("missing task metadata".into())}).err().map(|e|(id.clone(),e))).collect::<Vec<_>>();
        for (id,e) in bad{self.task_plans.remove(&id);eprintln!("XRAY_TASK_PLAN_SKIP: {id}: {e}");}
    }
    /// Snapshot active tasks, so newly granted tasks wait until the next tick.
    /// Stage story and money together; commit once all operations succeed.
    pub fn tick_tasks(&self,story:&mut Story,inventory:&mut Inventory)->Result<usize,String>{self.tick_tasks_with(story,inventory,|_,_,_|Ok(StatusPoll::Unavailable))}
    pub fn tick_tasks_with(&self,story:&mut Story,inventory:&mut Inventory,mut status:impl FnMut(&str,&str,&Story)->Result<StatusPoll,String>)->Result<usize,String>{
        let active=story.tasks().filter(|(id,state)|*state==TaskState::Active&&self.task_plans.contains_key(*id)).map(|(id,_)|id.to_owned()).collect::<Vec<_>>();
        if active.is_empty(){return Ok(0);}
        let mut next=story.clone();let mut money=inventory.money();let mut changed=0;
        for id in active{
            let p=&self.task_plans[&id];
            if next.task(&id)!=Some(TaskState::Active){continue;}
            let marker=task_marker(&id)?;
            // Only stage a second Story when initialization is necessary.
            // Already initialized pending tasks can poll the shared staged
            // snapshot without cloning the entire story/event queue.
            let mut staged=None;
            if !next.has(&marker){
                let mut candidate=next.clone();
                apply(self,&p.init,&mut candidate)?;candidate.set_info(&marker,true)?;
                staged=Some(candidate);
            }
            let candidate=staged.as_ref().unwrap_or(&next);
            if candidate.task(&id)!=Some(TaskState::Active){
                if let Some(candidate)=staged{next=candidate;}continue;
            }
            let result=if let Some(path)=p.status_callback.as_deref(){
                status(path,&id,candidate).map_err(|e|format!("task {id}, callback {path}: {e}"))?
            }else{
                // Each numbered condlist has its own alternatives. A nil
                // result in one list must not mask a later numbered list.
                match p.rules.iter().filter_map(|list|list.iter().find(|b|permits(self,b,candidate))).find_map(|b|b.next.as_deref()){
                    Some("complete")=>StatusPoll::Complete,Some("fail")=>StatusPoll::Fail,_=>StatusPoll::Pending,
                }
            };
            if result==StatusPoll::Unavailable{continue;}
            if let Some(candidate)=staged{next=candidate;}
            if matches!(result,StatusPoll::Complete|StatusPoll::Fail){
                let complete=result==StatusPoll::Complete;
                next.set_task(&id,if complete{TaskState::Completed}else{TaskState::Failed})?;
                apply(self,if complete{&p.complete}else{&p.fail},&mut next)?;
                if complete{money=money.checked_add(p.money).filter(|v|*v<=1_000_000_000).ok_or("task reward balance overflow")?;}
                changed+=1;
            }
        }
        inventory.set_initial_money(money)?;*story=next;Ok(changed)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{campaign::TaskMeta,Effect};
    fn runtime()->Runtime{
        let mut r=Runtime::default();
        for id in ["first","second"]{r.tasks.insert(id.into(),TaskMeta{title:id.into(),description:String::new(),target:String::new()});}
        let rows=BTreeMap::from([("condlist_0".into(),"{+ready} complete".into()),("condlist_1".into(),"{+lost} fail".into()),("on_init".into(),"%+started%".into()),("on_complete".into(),"%+done =give_task(second)%".into()),("on_fail".into(),"%+failed%".into()),("reward_money".into(),"100".into())]);
        r.task_plans.insert("first".into(),TaskPlan::parse(&rows).unwrap().unwrap());r
    }
    #[test]fn invalid_task_plan_cannot_pause_valid_tasks(){
        let mut r=runtime();let id="x".repeat(256);let meta=r.tasks["first"].clone();let plan=r.task_plans["first"].clone();r.tasks.insert(id.clone(),meta);r.task_plans.insert(id.clone(),plan.clone());r.task_plans.insert("missing".into(),plan);
        r.validate_task_plans();assert!(!r.task_plans.contains_key(&id));assert!(!r.task_plans.contains_key("missing"));assert!(r.task_plans.contains_key("first"));
        let mut s=Story::default();let mut i=Inventory::new(1000,10).unwrap();r.grant_task(&mut s,&id).unwrap();r.grant_task(&mut s,"first").unwrap();s.set_info("ready",true).unwrap();assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),1);assert_eq!(i.money(),110);
    }
    #[test]fn authored_effect_cannot_bypass_native_task_reward(){
        let r=runtime();let mut s=Story::default();let mut i=Inventory::new(1000,10).unwrap();
        r.grant_task(&mut s,"first").unwrap();
        assert!(r.apply_authored_effect(&mut s,&Effect::Task("first".into(),TaskState::Completed)).is_err());
        assert!(r.apply_authored_effect(&mut s,&Effect::Task("unknown".into(),TaskState::Active)).is_err());
        assert_eq!(s.task("first"),Some(TaskState::Active));assert_eq!(i.money(),10);
        s.set_info("ready",true).unwrap();assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),1);assert_eq!(i.money(),110);
    }
    #[test]fn reward_once_across_save_restore(){
        let r=runtime();let mut s=Story::default();let mut i=Inventory::new(1000,10).unwrap();
        r.grant_task(&mut s,"first").unwrap();assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),0);assert!(s.has("started"));
        s.set_info("ready",true).unwrap();assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),1);
        assert!(s.has("done"));assert_eq!(s.task("second"),Some(TaskState::Active));assert_eq!(i.money(),110);
        let ss=s.snapshot();let is=i.snapshot();s.restore(&ss).unwrap();i.restore(&is).unwrap();
        assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),0);assert_eq!(i.money(),110);
    }
    #[test]fn callback_error_preserves_story_and_balance(){
        let mut r=runtime();let rows=BTreeMap::from([("status_functor".into(),"quest.status".into()),("on_init".into(),"%+init%".into())]);
        r.task_plans.insert("first".into(),TaskPlan::parse(&rows).unwrap().unwrap());let mut s=Story::default();let mut i=Inventory::new(1000,10).unwrap();r.grant_task(&mut s,"first").unwrap();
        let e=r.tick_tasks_with(&mut s,&mut i,|_,_,_|Err("bad callback".into())).unwrap_err();assert!(e.contains("first")&&e.contains("quest.status"));assert!(!s.has("init"));assert_eq!(s.task("first"),Some(TaskState::Active));assert_eq!(i.money(),10);
    }
    #[test]fn failure_never_pays(){let r=runtime();let mut s=Story::default();let mut i=Inventory::new(1000,10).unwrap();r.grant_task(&mut s,"first").unwrap();s.set_info("lost",true).unwrap();r.tick_tasks(&mut s,&mut i).unwrap();assert_eq!(s.task("first"),Some(TaskState::Failed));assert!(s.has("failed"));assert_eq!(i.money(),10);}
    #[test]fn overflow_rolls_back(){let r=runtime();let mut s=Story::default();let mut i=Inventory::new(1000,1_000_000_000).unwrap();r.grant_task(&mut s,"first").unwrap();s.set_info("ready",true).unwrap();assert!(r.tick_tasks(&mut s,&mut i).is_err());assert!(!s.has("started"));assert_eq!(s.task("first"),Some(TaskState::Active));assert_eq!(i.money(),1_000_000_000);}
    #[test]fn selected_status_functor_commits_init_and_reward_once(){
        let mut r=runtime();
        let rows=BTreeMap::from([("status_functor".into(),"quest.status".into()),("on_init".into(),"%+init%".into()),("reward_money".into(),"25".into())]);
        r.task_plans.insert("first".into(),TaskPlan::parse(&rows).unwrap().unwrap());
        let mut s=Story::default();let mut i=Inventory::new(1000,10).unwrap();r.grant_task(&mut s,"first").unwrap();
        assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),0);assert!(!s.has("init"));
        assert_eq!(r.tick_tasks_with(&mut s,&mut i,|path,id,st|{assert_eq!(path,"quest.status");assert_eq!(id,"first");assert!(st.has("init"));Ok(StatusPoll::Complete)}).unwrap(),1);
        assert!(s.has("init"));assert_eq!(i.money(),35);
        assert_eq!(r.tick_tasks_with(&mut s,&mut i,|_,_,_|panic!("completed task repolled")).unwrap(),0);assert_eq!(i.money(),35);
    }
    #[test]fn nil_status_is_pending_not_failure(){
        let mut r=runtime();let rows=BTreeMap::from([("condlist_0".into(),"{+ready} complete, nil".into())]);
        r.task_plans.insert("first".into(),TaskPlan::parse(&rows).unwrap().unwrap());
        let mut s=Story::default();let mut i=Inventory::new(1000,0).unwrap();r.grant_task(&mut s,"first").unwrap();
        assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),0);assert_eq!(s.task("first"),Some(TaskState::Active));
        s.set_info("ready",true).unwrap();assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),1);
    }
    #[test]fn nil_in_one_condlist_does_not_mask_later_failure(){
        let mut r=runtime();
        let rows=BTreeMap::from([("condlist_0".into(),"{+ready} complete, nil".into()),("condlist_1".into(),"{+lost} fail, nil".into())]);
        r.task_plans.insert("first".into(),TaskPlan::parse(&rows).unwrap().unwrap());
        let mut s=Story::default();let mut i=Inventory::new(1000,0).unwrap();
        r.grant_task(&mut s,"first").unwrap();s.set_info("lost",true).unwrap();
        assert_eq!(r.tick_tasks(&mut s,&mut i).unwrap(),1);assert_eq!(s.task("first"),Some(TaskState::Failed));
    }
    #[test]fn reject_custom_or_partial(){let mut rows=BTreeMap::from([("condlist_0".into(),"{+a} complete".into())]);assert!(TaskPlan::parse(&rows).is_ok());rows.insert("reward_item".into(),"example".into());assert!(TaskPlan::parse(&rows).is_err());rows.remove("reward_item");rows.insert("status_functor".into(),"custom".into());assert!(TaskPlan::parse(&rows).is_err());rows.remove("status_functor");rows.insert("condlist_1".into(),"{+b} reversed".into());assert!(TaskPlan::parse(&rows).is_err());}
}
