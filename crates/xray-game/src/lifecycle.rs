//! Session-local object lifecycle projection. Simulation remains authoritative;
//! the tracker translates snapshots to ordered events for script consumers.
use std::collections::BTreeMap;

pub const MAX_TRACKED:usize=128;
pub const MAX_PENDING:usize=1024;
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Observation{pub id:u32,pub online:bool,pub job_arrived:bool,pub scheme:Option<String>}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum EventKind{Registered,Online,Offline,JobArrived,SchemeChanged,Unregistered}
impl EventKind{
    pub fn as_str(self)->&'static str{match self{
        Self::Registered=>"registered",Self::Online=>"online",Self::Offline=>"offline",
        Self::JobArrived=>"job_arrived",Self::SchemeChanged=>"scheme_changed",Self::Unregistered=>"unregistered",
    }}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Event{pub id:u32,pub kind:EventKind}
#[derive(Default)]
pub struct Tracker{objects:BTreeMap<u32,Observation>}
impl Tracker{
    pub fn clear(&mut self){self.objects.clear();}
    /// Reject duplicate or oversized snapshots before changing the registry.
    /// Removed objects are taken offline before unregistering; a newly seen
    /// online object is registered before its online event.
    pub fn observe(&mut self,rows:impl IntoIterator<Item=Observation>)->Result<Vec<Event>,String>{
        let mut next=BTreeMap::new();
        for row in rows{
            if next.len()>=MAX_TRACKED||row.scheme.as_ref().is_some_and(|s|s.len()>256)||next.contains_key(&row.id){return Err("invalid lifecycle snapshot".into());}
            next.insert(row.id,row);
        }
        let mut events=Vec::new();
        for (&id,old) in &self.objects{
            if !next.contains_key(&id){
                if old.online{events.push(Event{id,kind:EventKind::Offline});}
                events.push(Event{id,kind:EventKind::Unregistered});
            }
        }
        for (&id,now) in &next{
            let old=self.objects.get(&id);
            if old.is_none(){events.push(Event{id,kind:EventKind::Registered});}
            if old.is_some_and(|v|v.online)!=now.online{
                events.push(Event{id,kind:if now.online{EventKind::Online}else{EventKind::Offline}});
            }
            if now.job_arrived&&!old.is_some_and(|v|v.job_arrived){events.push(Event{id,kind:EventKind::JobArrived});}
            if old.and_then(|v|v.scheme.as_deref())!=now.scheme.as_deref(){events.push(Event{id,kind:EventKind::SchemeChanged});}
        }
        self.objects=next;Ok(events)
    }
}
/// Hysteresis shared by the existing A-Life admission and removal passes.
/// The caller keeps its per-tick admission budget; this function never
/// spawns or removes the underlying object.
pub fn wants_online(online:bool,distance:f32,enter:f32,leave:f32)->bool{
    if !distance.is_finite()||distance<0.||!enter.is_finite()||!leave.is_finite()||enter<0.||leave<enter{return online;}
    distance<=if online{leave}else{enter}
}
#[cfg(test)]
mod tests{
    use super::*;
    fn row(id:u32,online:bool)->Observation{Observation{id,online,job_arrived:false,scheme:None}}
    fn kinds(events:Vec<Event>)->Vec<EventKind>{events.into_iter().map(|e|e.kind).collect()}
    #[test]fn ordered_lifetime(){
        use EventKind::*;let mut r=Tracker::default();
        assert_eq!(kinds(r.observe([row(7,true)]).unwrap()),vec![Registered,Online]);
        assert!(r.observe([row(7,true)]).unwrap().is_empty());
        assert_eq!(kinds(r.observe([row(7,false)]).unwrap()),vec![Offline]);
        assert_eq!(kinds(r.observe([row(7,true)]).unwrap()),vec![Online]);
        assert_eq!(kinds(r.observe([]).unwrap()),vec![Offline,Unregistered]);
        assert_eq!(kinds(r.observe([row(7,false)]).unwrap()),vec![Registered]);
    }
    #[test]fn rejected_snapshot_is_atomic(){
        let mut r=Tracker::default();r.observe([row(3,true)]).unwrap();
        assert!(r.observe([row(3,false),row(3,true)]).is_err());
        assert!(r.observe((0..129).map(|id|row(id,false))).is_err());
        assert!(r.observe([row(3,true)]).unwrap().is_empty());
    }
    #[test]fn stable_order_and_scheme_edges(){
        let mut r=Tracker::default();
        let a=row(9,false);let mut b=row(2,true);b.job_arrived=true;b.scheme=Some("remark@wait".into());
        let events=r.observe([a.clone(),b.clone()]).unwrap();assert_eq!(events.iter().map(|e|e.id).collect::<Vec<_>>(),vec![2,2,2,2,9]);
        assert!(r.observe([b.clone(),a]).unwrap().is_empty());
        b.scheme=None;b.job_arrived=false;
        let e=r.observe([b]).unwrap();assert_eq!(e.last().unwrap().kind,EventKind::SchemeChanged);
    }
    #[test]fn switching_hysteresis(){
        assert!(!wants_online(false,90.,80.,100.));assert!(wants_online(true,90.,80.,100.));
        assert!(wants_online(false,80.,80.,100.));assert!(wants_online(true,100.,80.,100.));
        assert!(!wants_online(true,100.1,80.,100.));assert!(wants_online(true,f32::NAN,80.,100.));
    }
}
