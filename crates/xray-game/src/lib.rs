#![forbid(unsafe_code)]
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind { Actor,Npc,Squad,Prop,Door,Item,Other }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Life { Offline,Online,Removed }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Motion { Idle,Walk,Run }
#[derive(Clone,Debug)]
pub struct Entity {
    pub id:u32, pub spawn_id:u16, pub section:String, pub name:String,
    pub kind:Kind, pub position:[f32;3], pub transform:[f32;16],
    pub visual:Option<String>, pub health:Option<f32>, pub attached:bool,
    pub life:Life,
}
impl Entity{
    pub fn drawable(&self)->bool{!self.attached&&self.kind!=Kind::Actor&&self.life==Life::Online&&self.visual.is_some()}
    pub fn solid_proxy(&self)->bool{matches!(self.kind,Kind::Prop|Kind::Door)}
    pub fn transform_point(&self,p:[f32;3])->[f32;3]{
        std::array::from_fn(|i|self.transform[i]*p[0]+self.transform[4+i]*p[1]+self.transform[8+i]*p[2]+self.transform[12+i])
    }
}
#[derive(Default)]
pub struct Registry{objects:BTreeMap<u32,Entity>}
impl Registry{
    pub fn insert(&mut self,mut entity:Entity)->Result<(),String>{
        if self.objects.len()>=100_000{return Err("entity registry full".into());}
        if self.objects.contains_key(&entity.id){return Err("duplicate entity id".into());}
        if entity.position.iter().chain(entity.transform.iter()).any(|x|!x.is_finite()||x.abs()>1.0e6){return Err("invalid entity transform".into());}
        entity.life=Life::Offline;
        self.objects.insert(entity.id,entity);Ok(())
    }
    pub fn iter(&self)->impl Iterator<Item=&Entity>{self.objects.values()}
    pub fn activate(&mut self,center:[f32;3],radius:f32){
        if radius<=0.||!radius.is_finite()||center.iter().any(|v|!v.is_finite()){return;}
        // Finite f32 inputs can still overflow squared-distance arithmetic.
        // Widen before subtraction so a distant object never becomes online
        // because both the squared distance and radius turned into infinity.
        let radius2=f64::from(radius).powi(2);
        for e in self.objects.values_mut(){
            if e.life==Life::Removed{continue;}
            let d=e.position.iter().zip(center).map(|(x,y)|(f64::from(*x)-f64::from(y)).powi(2)).sum::<f64>();
            e.life=if d<=radius2{Life::Online}else{Life::Offline};
        }
    }
    /// Tombstones survive activation and prevent ID reuse within this registry.
    pub fn remove(&mut self,id:u32)->bool{
        if let Some(e)=self.objects.get_mut(&id){e.life=Life::Removed;true}else{false}
    }
}
pub fn locomotion(speed:f32)->Motion{
    if !speed.is_finite()||speed.abs()<0.1{Motion::Idle}else if speed.abs()<3.5{Motion::Walk}else{Motion::Run}
}
/// Prototype clip matching, not the original game's animation graph.
pub fn select_clip<'a>(names:&'a [String],motion:Motion)->Option<&'a str>{
    // Prefer complete standing locomotion cycles rather than short head,
    // torso, scripted animpoint, transition or item-specific idle fragments.
    let preferred:&[&str]=match motion{
        Motion::Idle=>&["idle_0_idle_1","idle_0_idle_0","stand_idle_0","idle_0","idle","stand"],
        Motion::Walk=>&["walk_fwd_0","walk_fwd","walk_forward","walk"],
        Motion::Run=>&["run_fwd_0","run_fwd","run_forward","run"],
    };
    for key in preferred{if let Some(n)=names.iter().find(|n|n.eq_ignore_ascii_case(key)){return Some(n);}}
    let tags=match motion{Motion::Idle=>["idle","stand"],Motion::Walk=>["walk","move"],Motion::Run=>["run","sprint"]};
    let excluded=["death","dead","attack","hit","wounded","reload","fire","shoot","turn","back","left","right","head","torso","legs","animpoint","crouch","sit","sleep","jump","panic","transition","_into","_out","_in_","_end","_start","aim","look","talk"];
    tags.into_iter().find_map(|tag|names.iter().filter(|n|{
        let s=n.to_ascii_lowercase();s.split('_').any(|p|p==tag)&&!excluded.iter().any(|v|s.contains(v))
    }).min_by_key(|n|{
        let s=n.to_ascii_lowercase();let prefix=if s.starts_with(tag){0}else{1};let direction=if motion==Motion::Idle||s.contains("fwd")||s.contains("forward"){0}else{1};(prefix,direction,s.len(),s)
    }).map(String::as_str))
}

#[cfg(test)]
mod tests{
    use super::*;
    fn entity(id:u32)->Entity{Entity{id,spawn_id:0,section:"prop".into(),name:"a".into(),kind:Kind::Prop,position:[0.;3],transform:[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,3.,4.,5.,1.],visual:Some("a.ogf".into()),health:None,attached:false,life:Life::Offline}}
    #[test]fn unique_ids(){let mut r=Registry::default();r.insert(entity(1)).unwrap();assert!(r.insert(entity(1)).is_err());}
    #[test]fn lifecycle(){let mut r=Registry::default();r.insert(entity(1)).unwrap();r.activate([0.;3],1.);assert!(r.iter().next().unwrap().drawable());r.activate([10.;3],1.);assert!(!r.iter().next().unwrap().drawable());r.remove(1);r.activate([0.;3],1.);assert_eq!(r.iter().next().unwrap().life,Life::Removed);}
    #[test]fn activation_comparison_does_not_overflow(){
        let mut r=Registry::default();r.insert(entity(1)).unwrap();
        r.activate([f32::MAX,0.,0.],f32::MAX/2.);
        assert_eq!(r.iter().next().unwrap().life,Life::Offline);
        r.activate([f32::MAX,0.,0.],f32::MAX);
        assert_eq!(r.iter().next().unwrap().life,Life::Online);
    }
    #[test]fn removed_identity_cannot_be_reused_or_reactivated(){
        let mut r=Registry::default();r.insert(entity(1)).unwrap();
        assert!(r.remove(1));assert!(r.insert(entity(1)).is_err());
        r.activate([0.;3],f32::MAX);
        assert_eq!(r.iter().next().unwrap().life,Life::Removed);
    }
    #[test]fn invalid_activation_preserves_existing_state(){
        let mut r=Registry::default();r.insert(entity(1)).unwrap();
        r.activate([0.;3],1.);
        for radius in [f32::NAN,f32::INFINITY,0.,-1.] { r.activate([100.;3],radius); }
        r.activate([f32::NAN,0.,0.],1.);
        assert_eq!(r.iter().next().unwrap().life,Life::Online);
    }
    #[test]fn attachment(){let mut e=entity(1);e.life=Life::Online;e.attached=true;assert!(!e.drawable());}
    #[test]fn transform(){assert_eq!(entity(1).transform_point([1.,2.,3.]),[4.,6.,8.]);}
    #[test]fn motion_selection(){let names=vec!["idle_0".into(),"walk_fwd".into(),"run_fwd".into()];assert_eq!(select_clip(&names,locomotion(2.)),Some("walk_fwd"));assert_eq!(select_clip(&names,locomotion(5.)),Some("run_fwd"));}
}

pub mod inventory;

#[cfg(test)]
mod clip_compat_tests{use super::*;#[test]fn forward_not_turn(){let n=vec!["walk_turn".into(),"walk_fwd".into(),"walk".into()];assert_eq!(select_clip(&n,Motion::Walk),Some("walk_fwd"));}}

pub mod skeleton;

#[cfg(test)]
mod clip_0554_tests{
    use super::*;
    #[test]fn whole_body_idle_preferred(){let n=["head_idle_0","idle_0_idle_1","animpoint_sit_normal_idle_1","idle"].map(str::to_owned);assert_eq!(select_clip(&n,Motion::Idle),Some("idle_0_idle_1"));}
    #[test]fn reject_partial_and_special_idle(){let n=["head_idle_0","animpoint_sit_normal_idle_1","jump_idle","panic_stand_0"].map(str::to_owned);assert_eq!(select_clip(&n,Motion::Idle),None);}
}

pub mod lifecycle;

pub mod objects;

/// Authored actor condition parameters and runtime stamina state.
pub mod actor;
