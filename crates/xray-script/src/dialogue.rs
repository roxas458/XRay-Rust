use std::collections::BTreeMap;
use crate::{Story,Effect};
#[derive(Clone,Debug,Default)]
pub struct Gate{pub required:Vec<String>,pub absent:Vec<String>,pub unsupported:Vec<String>}
impl Gate{
    pub fn permits(&self,s:&Story)->bool{self.unsupported.is_empty()&&self.required.iter().all(|k|s.has(k))&&self.absent.iter().all(|k|!s.has(k))}
    /// Candidate only: actual predicates run upon selection. Legacy callers
    /// still fail closed through permits().
    pub fn permits_callbacks(&self,s:&Story,mut known:impl FnMut(&str)->bool)->bool{
        self.required.iter().all(|k|s.has(k))&&self.absent.iter().all(|k|!s.has(k))&&
        self.unsupported.iter().all(|v|v.strip_prefix("precondition: ").or_else(||v.strip_prefix("action: ")).is_some_and(|path|crate::lua::persistent::callback(path).is_some()&&known(path)))
    }
}
#[derive(Clone,Debug)]
pub struct Phrase{pub id:String,pub text:Option<String>,pub next:Vec<String>,pub gate:Gate,pub effects:Vec<Effect>,pub final_line:bool}
#[derive(Clone,Debug)]
pub struct Dialog{pub id:String,pub gate:Gate,pub entry_effects:Vec<Effect>,pub phrases:BTreeMap<String,Phrase>}
impl Dialog{
    pub fn validate(&self)->Result<(),String>{
        if self.phrases.is_empty()||self.phrases.len()>4096||!self.phrases.contains_key("0"){return Err("dialog has no supported entry or exceeds budget".into());}
        let mut links=0usize;
        for (id,p) in &self.phrases{
            links=links.saturating_add(p.next.len());
            let mut seen=std::collections::BTreeSet::new();
            if links>65536||id!=&p.id||p.next.iter().any(|n|!self.phrases.contains_key(n)||!seen.insert(n)){return Err("invalid dialog reference".into());}
        }
        Ok(())
    }
}
pub struct Conversation<'a>{dialog:&'a Dialog,current:String,pub finished:bool}
impl<'a> Conversation<'a>{
    pub fn start(dialog:&'a Dialog,story:&mut Story)->Result<Self,String>{
        dialog.validate()?;
        if !dialog.gate.permits(story){return Err("dialog condition unavailable or unsatisfied".into());}
        let p=&dialog.phrases["0"];
        // Preview deliberately refuses unsupported entry callbacks rather than skipping them.
        if !p.gate.permits(story){return Err("entry condition unavailable or unsatisfied".into());}
        let mut next=story.clone();for e in dialog.entry_effects.iter().chain(&p.effects){e.apply(&mut next)?;}*story=next;
        Ok(Self{dialog,current:"0".into(),finished:p.final_line||p.next.is_empty()})
    }
    pub fn phrase(&self)->&Phrase{&self.dialog.phrases[&self.current]}
    pub fn options(&self,story:&Story)->Vec<&Phrase>{
        if self.finished{return Vec::new();}
        self.phrase().next.iter().filter_map(|id|self.dialog.phrases.get(id)).filter(|p|p.gate.permits(story)).collect()
    }
    pub fn choose(&mut self,id:&str,story:&mut Story)->Result<(),String>{
        if !self.options(story).iter().any(|p|p.id==id){return Err("phrase is not an available choice".into());}
        let p=&self.dialog.phrases[id];
        let mut next=story.clone();for e in &p.effects{e.apply(&mut next)?;}*story=next;
        self.current=id.into();self.finished=p.final_line||p.next.is_empty();Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn dialog()->Dialog{
        let a=Phrase{id:"0".into(),text:None,next:vec!["1".into()],gate:Gate::default(),effects:vec![],final_line:false};
        let b=Phrase{id:"1".into(),text:None,next:vec![],gate:Gate{required:vec!["ready".into()],..Default::default()},effects:vec![Effect::Give("done".into())],final_line:true};
        Dialog{id:"demo".into(),entry_effects:vec![],gate:Gate::default(),phrases:[(a.id.clone(),a),(b.id.clone(),b)].into_iter().collect()}
    }
    #[test]fn entry_effects_are_transactional(){let mut d=dialog();d.entry_effects=vec![Effect::Give("entered".into()),Effect::Task("missing".into(),crate::TaskState::Completed)];let mut s=Story::default();assert!(Conversation::start(&d,&mut s).is_err());assert!(!s.has("entered"));d.entry_effects.pop();assert!(Conversation::start(&d,&mut s).is_ok());assert!(s.has("entered"));}
    #[test]fn gated_choice(){let d=dialog();let mut s=Story::default();let mut c=Conversation::start(&d,&mut s).unwrap();assert!(c.options(&s).is_empty());s.set_info("ready",true).unwrap();c.choose("1",&mut s).unwrap();assert!(s.has("done")&&c.finished);}
    #[test]fn unsupported_fails_closed(){let mut d=dialog();d.gate.unsupported.push("original.callback".into());assert!(Conversation::start(&d,&mut Story::default()).is_err());}
    #[test]fn duplicate_choice_links_are_rejected(){
        let mut d=dialog();d.phrases.get_mut("0").unwrap().next.push("1".into());
        assert!(d.validate().is_err());
    }
    #[test]fn broken_link(){let mut d=dialog();d.phrases.remove("1");assert!(d.validate().is_err());}
}

/// Explicit character bindings, never infer a dialogue from its filename or
/// a nearby unrelated actor. Multiple allowed starts retain authored order.
#[derive(Clone,Debug,Default)]
pub struct Bindings{pub by_npc:BTreeMap<u32,Vec<String>>,pub dialogs:BTreeMap<String,Dialog>}
impl Bindings{
    /// Validate immutable authored graphs once when installing a campaign.
    /// Keep the order of surviving NPC bindings, including fallback starts.
    pub fn prune_invalid(&mut self)->usize{
        let before=self.dialogs.len();
        self.dialogs.retain(|id,d|id==&d.id&&d.validate().is_ok());
        let dialogs=&self.dialogs;
        self.by_npc.retain(|_,ids|{
            ids.retain(|id|dialogs.contains_key(id));
            !ids.is_empty()
        });
        before-self.dialogs.len()
    }
    pub fn available(&self,npc:u32,story:&Story)->Option<&Dialog>{
        self.by_npc.get(&npc)?.iter().filter_map(|id|self.dialogs.get(id)).find(|d|
            d.gate.permits(story)&&d.phrases.get("0").is_some_and(|p|p.gate.permits(story))&&d.validate().is_ok())
    }
}
#[cfg(test)]
mod binding_tests{
    use super::*;
    #[test]fn invalid_dialogue_does_not_shadow_valid_binding(){
        let phrase=Phrase{id:"0".into(),text:None,next:vec![],gate:Gate::default(),effects:vec![],final_line:true};
        let valid=Dialog{id:"valid".into(),gate:Gate::default(),entry_effects:vec![],phrases:[("0".into(),phrase)].into_iter().collect()};
        let mut invalid=valid.clone();invalid.id="invalid".into();invalid.phrases.get_mut("0").unwrap().next.push("missing".into());
        let mut b=Bindings::default();b.by_npc.insert(7,vec!["invalid".into(),"valid".into()]);
        b.dialogs.insert("invalid".into(),invalid);b.dialogs.insert("valid".into(),valid);
        assert_eq!(b.available(7,&Story::default()).unwrap().id,"valid");
    }
    #[test]fn prune_invalid_preserves_authored_order(){
        let phrase=Phrase{id:"0".into(),text:None,next:vec![],gate:Gate::default(),effects:vec![],final_line:true};
        let good=Dialog{id:"good".into(),gate:Gate::default(),entry_effects:vec![],phrases:[("0".into(),phrase)].into_iter().collect()};
        let mut other=good.clone();other.id="other".into();
        let mut bad=good.clone();bad.id="bad".into();bad.phrases.clear();
        let mut b=Bindings::default();b.dialogs.insert("good".into(),good);b.dialogs.insert("other".into(),other);b.dialogs.insert("bad".into(),bad);
        b.by_npc.insert(7,vec!["bad".into(),"other".into(),"missing".into(),"good".into()]);
        b.by_npc.insert(9,vec!["bad".into()]);
        assert_eq!(b.prune_invalid(),1);
        assert_eq!(b.by_npc[&7],vec!["other".to_owned(),"good".to_owned()]);
        assert!(!b.by_npc.contains_key(&9));
    }
    #[test]fn correct_npc_and_gate(){
        let p=Phrase{id:"0".into(),text:None,next:vec![],gate:Gate::default(),effects:vec![],final_line:true};
        let d=Dialog{id:"intro".into(),entry_effects:vec![],gate:Gate{required:vec!["ready".into()],..Default::default()},phrases:[("0".into(),p)].into_iter().collect()};
        let mut b=Bindings::default();b.by_npc.insert(7,vec!["intro".into()]);b.dialogs.insert("intro".into(),d);
        let mut s=Story::default();assert!(b.available(7,&s).is_none());s.set_info("ready",true).unwrap();assert!(b.available(8,&s).is_none());assert_eq!(b.available(7,&s).unwrap().id,"intro");
    }
}

#[cfg(test)]
mod callback_gate_tests{
    use super::*;
    #[test]fn known_callback_candidate_only(){
        let s=Story::default();let mut g=Gate{unsupported:vec!["precondition: intro.allowed".into()],..Default::default()};
        assert!(!g.permits(&s));assert!(g.permits_callbacks(&s,|p|p=="intro.allowed"));assert!(!g.permits_callbacks(&s,|_|false));
        g.unsupported.push("script_text: intro.text".into());assert!(!g.permits_callbacks(&s,|_|true));
    }
}
