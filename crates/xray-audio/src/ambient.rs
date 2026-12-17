//! Independent, bounded real-time scheduling for authored ambient channels.
use std::collections::{BTreeMap,BTreeSet};
#[derive(Clone,Debug,PartialEq)]
pub struct Channel{pub name:String,pub sounds:Vec<String>,pub distance:[f32;2],pub initial:[f32;2],pub repeat:[f32;2]}
impl Channel{
    pub fn valid(&self)->bool{
        let range=|r:[f32;2],limit:f32|r.iter().all(|v|v.is_finite()&&(0.0..=limit).contains(v))&&r[0]<=r[1];
        !self.name.is_empty()&&!self.sounds.is_empty()&&self.sounds.len()<=64&&range(self.distance,300.)&&range(self.initial,3600.)&&range(self.repeat,3600.)
    }
}
#[derive(Clone,Debug,PartialEq)]
pub struct Event{pub sound:String,pub position:[f32;3],pub max_distance:f32}
#[derive(Default)]
pub struct Scheduler{channels:BTreeMap<String,(Channel,f32)>,sequence:u64}
impl Scheduler{
    fn unit(&mut self)->f32{
        self.sequence=self.sequence.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.sequence>>40) as f32)/16777216.
    }
    fn between(&mut self,r:[f32;2])->f32{r[0]+(r[1]-r[0])*self.unit()}
    pub fn reset(&mut self){self.channels.clear();}
    pub fn advance(&mut self,dt:f32,eye:[f32;3],desired:&[Channel],mut cached:impl FnMut(&str)->bool)->Vec<Event>{
        if !dt.is_finite()||dt<0.||eye.iter().any(|v|!v.is_finite()||v.abs()>1.0e6){return vec![];}
        let mut keep=BTreeSet::new();
        for c in desired.iter().filter(|c|c.valid()).take(32){
            if !keep.insert(c.name.clone()){continue;}
            if self.channels.get(&c.name).is_some_and(|(old,_)|old==c){continue;}
            let wait=self.between(c.initial);self.channels.insert(c.name.clone(),(c.clone(),wait));
        }
        self.channels.retain(|name,_|keep.contains(name));
        let mut ready=Vec::new();
        for (name,(_,wait)) in &mut self.channels{*wait=(*wait-dt.min(0.25)).max(-3600.);if *wait<=0.{ready.push((name.clone(),*wait));}}
        let mut out=Vec::new();
        ready.sort_by(|a,b|a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        for (name,_) in ready.into_iter().take(4){
            let Some((c,_))=self.channels.remove(&name)else{continue;};
            let wait=self.between(c.repeat).max(0.25);
            let mut available=[0usize;64];let mut count=0;
            for (i,s) in c.sounds.iter().enumerate(){if cached(s){available[count]=i;count+=1;}}
            if count>0{
                let pick=(self.unit()*count as f32) as usize;
                let angle=self.unit()*std::f32::consts::TAU;let radius=self.between(c.distance);
                out.push(Event{sound:c.sounds[available[pick.min(count-1)]].clone(),position:[eye[0]+radius*angle.cos(),eye[1],eye[2]+radius*angle.sin()],max_distance:(c.distance[1]*2.).clamp(2.,600.)});
            }
            self.channels.insert(name,(c,wait));
        }
        out
    }
}
#[cfg(test)]mod tests{
    use super::*;
    fn channel(name:&str,wait:f32)->Channel{Channel{name:name.into(),sounds:vec![name.into()],distance:[5.,5.],initial:[wait,wait],repeat:[1.,1.]}}
    #[test]fn independent_timers_survive_unchanged_weather(){
        let mut s=Scheduler::default();let channels=[channel("a",0.),channel("b",0.5)];
        let a=s.advance(0.25,[0.;3],&channels,|_|true);assert_eq!(a.len(),1);assert_eq!(a[0].sound,"a");
        let b=s.advance(0.25,[0.;3],&channels,|_|true);assert_eq!(b.len(),1);assert_eq!(b[0].sound,"b");
        assert!((b[0].position[0].hypot(b[0].position[2])-5.).abs()<1e-4);
    }
    #[test]fn overdue_channels_are_not_starved_by_event_cap(){
        let mut s=Scheduler::default();let channels=(0..8).map(|i|{let mut c=channel(&i.to_string(),0.);c.repeat=[0.25,0.25];c}).collect::<Vec<_>>();
        let a=s.advance(0.25,[0.;3],&channels,|_|true);
        let b=s.advance(0.25,[0.;3],&channels,|_|true);
        assert_eq!(a.len(),4);assert_eq!(b.len(),4);
        assert!(a.iter().all(|e|b.iter().all(|f|f.sound!=e.sound)));
    }
    #[test]fn only_cached_variants_are_chosen(){
        let mut s=Scheduler::default();let mut c=channel("a",0.);
        c.sounds=vec!["missing".into(),"cached".into(),"absent".into()];
        let events=s.advance(0.25,[0.;3],&[c],|k|k=="cached");
        assert_eq!(events.len(),1);assert_eq!(events[0].sound,"cached");
    }
    #[test]fn removed_channels_and_missing_clips_do_not_emit(){
        let mut s=Scheduler::default();assert!(s.advance(0.1,[0.;3],&[channel("a",0.)],|_|false).is_empty());
        assert!(s.advance(0.25,[0.;3],&[],|_|true).is_empty());assert!(s.channels.is_empty());
    }
}
