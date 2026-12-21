//! Session-local object lifecycle projection. Simulation remains authoritative;
//! the tracker translates snapshots to ordered events for script consumers.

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
/// Sorted, bounded snapshots. Retain two contiguous buffers across frames,
/// releasing removed observations but avoiding a map node allocation per row.
#[derive(Default)]
pub struct Tracker{objects:Vec<Observation>,scratch:Vec<Observation>}
impl Tracker{
    pub fn clear(&mut self){self.objects.clear();self.scratch.clear();}
    pub fn len(&self)->usize{self.objects.len()}
    pub fn is_empty(&self)->bool{self.objects.is_empty()}
    /// Reject duplicate or oversized snapshots before changing the registry.
    /// Removed objects are taken offline before unregistering; a newly seen
    /// online object is registered before its online event.
    pub fn observe(&mut self,rows:impl IntoIterator<Item=Observation>)->Result<Vec<Event>,String>{
        self.scratch.clear();
        for row in rows{
            if self.scratch.len()>=MAX_TRACKED||row.scheme.as_ref().is_some_and(|s|s.len()>256){
                self.scratch.clear();return Err("invalid lifecycle snapshot".into());
            }
            self.scratch.push(row);
        }
        self.scratch.sort_unstable_by_key(|row|row.id);
        if self.scratch.windows(2).any(|pair|pair[0].id==pair[1].id){
            self.scratch.clear();return Err("invalid lifecycle snapshot".into());
        }
        let mut events=Vec::new();
        // Two linear merge passes after sorting. Emit every removal before
        // any insertion/update regardless of producer iteration order.
        let mut next_index=0;
        for old in &self.objects{
            while self.scratch.get(next_index).is_some_and(|row|row.id<old.id){next_index+=1;}
            if self.scratch.get(next_index).is_none_or(|row|row.id!=old.id){
                if old.online{events.push(Event{id:old.id,kind:EventKind::Offline});}
                events.push(Event{id:old.id,kind:EventKind::Unregistered});
            }
        }
        let mut old_index=0;
        for now in &self.scratch{
            let id=now.id;
            while self.objects.get(old_index).is_some_and(|row|row.id<id){old_index+=1;}
            let old=self.objects.get(old_index).filter(|row|row.id==id);
            if old.is_none(){events.push(Event{id,kind:EventKind::Registered});}
            if old.is_some_and(|v|v.online)!=now.online{
                events.push(Event{id,kind:if now.online{EventKind::Online}else{EventKind::Offline}});
            }
            if now.job_arrived&&!old.is_some_and(|v|v.job_arrived){events.push(Event{id,kind:EventKind::JobArrived});}
            if old.and_then(|v|v.scheme.as_deref())!=now.scheme.as_deref(){events.push(Event{id,kind:EventKind::SchemeChanged});}
        }
        std::mem::swap(&mut self.objects,&mut self.scratch);
        self.scratch.clear();
        Ok(events)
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
    #[test]fn reordered_roster_reuses_snapshot_buffers(){
        let mut r=Tracker::default();
        r.observe((0..32).map(|id|row(id,true))).unwrap();
        assert!(r.observe((0..32).rev().map(|id|row(id,true))).unwrap().is_empty());
        let capacities=(r.objects.capacity(),r.scratch.capacity());
        for _ in 0..20{
            assert!(r.observe((0..32).rev().map(|id|row(id,true))).unwrap().is_empty());
        }
        assert_eq!((r.objects.capacity(),r.scratch.capacity()),capacities);
        assert!(r.scratch.is_empty());assert_eq!(r.len(),32);
        r.clear();assert!(r.is_empty());
    }
    #[test]fn maximum_replacement_batch_preserves_removal_order(){
        let mut r=Tracker::default();
        let n=MAX_TRACKED as u32;
        r.observe((0..n).rev().map(|id|row(id,true))).unwrap();
        let events=r.observe((n..2*n).rev().map(|id|Observation{id,online:true,job_arrived:true,scheme:Some("sample".into())})).unwrap();
        assert_eq!(events.len(),MAX_TRACKED*6);
        assert!(events.len()<=MAX_PENDING);
        assert_eq!(events[0],Event{id:0,kind:EventKind::Offline});
        assert_eq!(events[MAX_TRACKED*2-1],Event{id:n-1,kind:EventKind::Unregistered});
        assert_eq!(events[MAX_TRACKED*2],Event{id:n,kind:EventKind::Registered});
    }
    #[test]fn invalid_late_row_does_not_change_tracked_snapshot(){
        let mut r=Tracker::default();r.observe([row(1,true)]).unwrap();
        let mut bad=row(8,false);bad.scheme=Some("x".repeat(257));
        assert!(r.observe([row(2,false),bad]).is_err());
        assert_eq!(r.len(),1);assert!(r.scratch.is_empty());
        assert!(r.observe([row(1,true)]).unwrap().is_empty());
    }
    #[test]fn switching_hysteresis(){
        assert!(!wants_online(false,90.,80.,100.));assert!(wants_online(true,90.,80.,100.));
        assert!(wants_online(false,80.,80.,100.));assert!(wants_online(true,100.,80.,100.));
        assert!(!wants_online(true,100.1,80.,100.));assert!(wants_online(true,f32::NAN,80.,100.));
    }
}
