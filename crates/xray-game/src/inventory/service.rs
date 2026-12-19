//! Independent, opt-in Lua service contract. Configuration provides effects;
//! a trusted callback may grant/deny a quote and supply its price. Native
//! inventory remains the only authority for ownership, funds and state.
use super::{Inventory,Id,Owner,HolderKind,nearby,maintenance::{EquipmentState,FULL_CONDITION}};

pub const MAX_INSTALLED:usize=64;
pub const MAX_SAVED_MODIFICATIONS:usize=100_000;
const LIMIT:u64=1_000_000_000;

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct ProviderPolicy{pub repair_callback:Option<String>,pub upgrades:bool}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct UpgradeRule{
    pub callback:String,
    pub mass_grams:Option<u32>,
    pub condition_target:Option<u16>,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum ServiceAction{Repair,Upgrade(String)}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct ServiceRequest{pub item:Id,pub provider:Id,pub action:ServiceAction}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct ServiceInput{
    pub request:ServiceRequest,pub section:String,pub callback:String,
    pub before:Option<EquipmentState>,pub installed:Vec<String>,pub grams:u32,
    pub effect:Option<UpgradeRule>,pub effect_section:Option<String>,
    pub authored_callbacks:std::collections::BTreeMap<String,String>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Terms{pub price:u64,pub condition_target:Option<u16>}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct ScriptQuote{pub input:ServiceInput,pub terms:Terms}
fn part(s:&str)->bool{
    !s.is_empty()&&s.len()<=96&&s.bytes().next().is_some_and(|b|b.is_ascii_alphabetic()||b==b'_')&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')
}
fn path(s:&str)->bool{s.split_once('.').is_some_and(|(m,f)|part(m)&&part(f))}
fn clean(s:&str)->&str{s.split(';').next().unwrap_or("").trim().trim_matches('"')}
impl ProviderPolicy{
    pub fn from_config(mut read:impl FnMut(&str)->Option<String>)->Result<Option<Self>,String>{
        let repair_callback=read("xrr_repair_adapter").map(|v|clean(&v).to_owned());
        let upgrades=match read("xrr_upgrade_provider").as_deref().map(clean){
            None|Some("false"|"0")=>false,Some("true"|"1")=>true,
            _=>return Err("invalid explicit upgrade provider flag".into()),
        };
        if repair_callback.as_deref().is_some_and(|v|!path(v)){return Err("invalid repair callback".into());}
        if repair_callback.is_none()&&!upgrades{return Ok(None);}
        Ok(Some(Self{repair_callback,upgrades}))
    }
}
impl UpgradeRule{
    pub fn from_config(callback:Option<&str>,mut read:impl FnMut(&str)->Option<String>)->Result<Option<Self>,String>{
        let Some(callback)=callback else{return Ok(None);};
        let mass_grams=read("xrr_mass_grams").map(|v|clean(&v).parse::<u32>().map_err(|_|"invalid configured mass")).transpose()?;
        let condition_target=read("xrr_condition_target").map(|v|super::maintenance::condition_from_config(&v).ok_or("invalid configured condition")).transpose()?;
        let result=Self{callback:clean(callback).to_owned(),mass_grams,condition_target};
        if !result.valid(){return Err("unsupported or invalid configured upgrade effect".into());}
        Ok(Some(result))
    }
    fn valid(&self)->bool{
        path(&self.callback)&&(self.mass_grams.is_some()||self.condition_target.is_some())&&
        self.mass_grams.is_none_or(|v|v<=1_000_000)&&self.condition_target.is_none_or(|v|v<=FULL_CONDITION)
    }
}
impl Inventory{
    pub fn install_provider_policy(&mut self,provider:Id,policy:ProviderPolicy)->Result<(),String>{
        if !self.holder(provider).is_some_and(|h|h.kind==HolderKind::Trader)||
            policy.repair_callback.as_deref().is_some_and(|v|!path(v)){
            return Err("invalid script service provider".into());
        }
        self.script_providers.insert(provider,policy);Ok(())
    }
    pub fn install_upgrade_rule(&mut self,section:&str,node:&str,rule:UpgradeRule)->Result<(),String>{
        if !rule.valid()||self.profile(section).effect.is_some()||
            !self.upgrade_layout(section).is_some_and(|l|l.nodes.contains_key(node))||
            (rule.condition_target.is_some()&&!self.maintenance.contains_key(section)){
            return Err("invalid explicit upgrade rule".into());
        }
        // Rules and graph are immutable once an installed instance depends on them.
        if !self.installed_upgrades.is_empty()&&self.items.values().any(|i|i.section==section&&self.installed_upgrades.contains_key(&i.id)){
            return Err("cannot change rules for installed upgrades".into());
        }
        let rules=self.upgrade_rules.entry(section.to_owned()).or_default();
        rules.insert(node.to_owned(),rule);Ok(())
    }
    pub fn installed_upgrades(&self,id:Id)->&[String]{
        self.installed_upgrades.get(&id).map(Vec::as_slice).unwrap_or(&[])
    }
    pub fn item_mass(&self,id:Id)->Option<u32>{
        let item=self.item(id)?;
        self.mass_with_upgrades(&item.section,self.installed_upgrades(id))
    }
    pub(super) fn mass_with_upgrades(&self,section:&str,installed:&[String])->Option<u32>{
        let mut mass=self.definition(section)?.grams;
        for node in installed{
            if let Some(v)=self.upgrade_rules.get(section)?.get(node)?.mass_grams{mass=v;}
        }
        Some(mass)
    }
    fn node_available(&self,section:&str,installed:&[String],node:&str)->bool{
        if installed.len()>=MAX_INSTALLED||installed.iter().any(|v|v==node){return false;}
        let Some(layout)=self.upgrade_layout(section)else{return false;};
        let Some((group,members))=layout.groups.iter().find(|(_,g)|g.elements.iter().any(|v|v==node))else{return false;};
        if members.elements.iter().any(|v|installed.contains(v)){return false;}
        if !self.upgrade_rules.get(section).is_some_and(|r|r.contains_key(node)){return false;}
        layout.roots.contains(group)||installed.iter().any(|v|layout.nodes.get(v).is_some_and(|n|n.next_groups.contains(group)))
    }
    pub(super) fn validate_installed(&self,section:&str,installed:&[String])->Result<(),String>{
        if installed.is_empty()||installed.len()>MAX_INSTALLED||self.profile(section).effect.is_some(){return Err("invalid installed modification state".into());}
        for (i,node) in installed.iter().enumerate(){
            if !self.node_available(section,&installed[..i],node){return Err("unavailable saved modification or dependency".into());}
        }
        Ok(())
    }
    pub fn service_requests(&self,item:Id,provider:Id)->Vec<ServiceRequest>{
        let mut result=Vec::new();
        let repair=ServiceRequest{item,provider,action:ServiceAction::Repair};
        if self.service_callback(&repair).is_some(){result.push(repair);}
        let Some(i)=self.item(item)else{return result;};
        if self.script_providers.get(&provider).is_some_and(|p|p.upgrades){
            if let Some(rules)=self.upgrade_rules.get(&i.section){
                for node in rules.keys(){
                    let r=ServiceRequest{item,provider,action:ServiceAction::Upgrade(node.clone())};
                    if self.service_callback(&r).is_some(){result.push(r);}
                }
            }
        }
        result
    }
    /// Cheap availability query: never execute Lua or clone graph metadata
    /// just to decide whether to display a service request.
    pub fn service_callback(&self,request:&ServiceRequest)->Option<&str>{
        let i=self.item(request.item).filter(|i|i.owner==Owner::Player)?;
        self.holder(request.provider).filter(|h|h.kind==HolderKind::Trader)?;
        let policy=self.script_providers.get(&request.provider)?;
        match &request.action{
            ServiceAction::Repair=>{
                if !self.maintenance.contains_key(&i.section)||self.equipment_state(i.id).is_none_or(|s|s.condition>=FULL_CONDITION){return None;}
                policy.repair_callback.as_deref()
            },
            ServiceAction::Upgrade(node)=>{
                if !policy.upgrades||!self.node_available(&i.section,self.installed_upgrades(i.id),node){return None;}
                self.upgrade_rules.get(&i.section)?.get(node).map(|r|r.callback.as_str())
            },
        }
    }
    pub fn service_input(&self,request:&ServiceRequest)->Result<ServiceInput,String>{
        let i=self.item(request.item).filter(|i|i.owner==Owner::Player).ok_or("item is not player-owned")?;
        self.holder(request.provider).filter(|h|h.kind==HolderKind::Trader).ok_or("service provider unavailable")?;
        let callback=self.service_callback(request).ok_or("configured service unavailable")?.to_owned();
        let before=self.equipment_state(i.id);
        let installed=self.installed_upgrades(i.id);
        let (effect,metadata)=match &request.action{
            ServiceAction::Repair=>(None,None),
            ServiceAction::Upgrade(node)=>{
                let rule=self.upgrade_rules.get(&i.section).and_then(|r|r.get(node)).ok_or("no explicit upgrade adapter")?;
                let data=self.upgrade_layout(&i.section).and_then(|l|l.nodes.get(node)).ok_or("missing upgrade metadata")?;
                (Some(rule.clone()),Some(data))
            },
        };
        Ok(ServiceInput{request:request.clone(),section:i.section.clone(),callback,before,installed:installed.to_vec(),grams:self.item_mass(i.id).ok_or("invalid item mass")?,effect,
            effect_section:metadata.map(|m|m.effect_section.clone()),authored_callbacks:metadata.map(|m|m.callbacks.clone()).unwrap_or_default()})
    }
    pub fn script_quote(&self,input:ServiceInput,terms:Terms)->Result<ScriptQuote,String>{
        if self.service_input(&input.request)?!=input{return Err("service input changed".into());}
        if terms.price>LIMIT{return Err("service price outside bounds".into());}
        match &input.request.action{
            ServiceAction::Repair=>{
                let before=input.before.ok_or("missing condition")?;
                if !terms.condition_target.is_some_and(|v|v>before.condition&&v<=FULL_CONDITION){return Err("invalid repair condition target".into());}
            },
            ServiceAction::Upgrade(_)=>{
                if terms.condition_target.is_some(){return Err("upgrade effects must come from configuration".into());}
                if input.effect.as_ref().and_then(|v|v.condition_target).is_some()&&input.before.is_none(){return Err("missing upgrade condition state".into());}
            },
        }
        Ok(ScriptQuote{input,terms})
    }
    /// A trusted runtime must pass a freshly evaluated quote. This method
    /// independently verifies native state and commits only after all checks.
    pub fn perform_script_service(&mut self,confirmed:&ScriptQuote,fresh:&ScriptQuote,observer:[f32;3])->Result<(),String>{
        if confirmed!=fresh||self.script_quote(fresh.input.clone(),fresh.terms)?!=*fresh{return Err("service quote changed".into());}
        let input=&fresh.input;let request=&input.request;
        let h=self.holder(request.provider).ok_or("provider unavailable")?;
        if !nearby(h.position,observer){return Err("service provider out of reach".into());}
        let player=self.money.checked_sub(fresh.terms.price).ok_or("insufficient funds")?;
        let merchant=h.money.checked_add(fresh.terms.price).filter(|v|*v<=LIMIT).ok_or("provider balance overflow")?;
        let mut condition=fresh.terms.condition_target;
        if let Some(rule)=&input.effect{
            condition=rule.condition_target;
            if let Some(mass)=rule.mass_grams{
                let new_weight=self.mass(Owner::Player).checked_sub(u64::from(input.grams)).and_then(|v|v.checked_add(u64::from(mass))).ok_or("mass overflow")?;
                if new_weight>self.capacity{return Err("inventory capacity exceeded".into());}
            }
        }
        let after=match condition{
            Some(v)=>Some(EquipmentState{condition:v,..input.before.ok_or("condition unavailable")?}),
            None=>None,
        };
        if let ServiceAction::Upgrade(node)=&request.action{
            let count=self.installed_upgrades.values().map(Vec::len).sum::<usize>();
            if count>=MAX_SAVED_MODIFICATIONS{return Err("installed modification budget exceeded".into());}
            self.installed_upgrades.entry(request.item).or_default().push(node.clone());
        }
        if let Some(state)=after{self.persist_equipment(request.item,state);}
        self.money=player;self.holders.get_mut(&request.provider).expect("validated provider").money=merchant;
        Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::inventory::{ItemDef,Item,Holder,maintenance::MaintenanceProfile,upgrades::{UpgradeLayout,UpgradeGroup,UpgradeNode}};
    use std::collections::BTreeMap;
    fn fixture()->Inventory{
        let mut i=Inventory::new(200,100).unwrap();
        i.define(ItemDef{section:"part".into(),name:"Part".into(),grams:100,price:Some(50),slots:vec![],visual:None}).unwrap();
        i.set_maintenance("part",MaintenanceProfile::default()).unwrap();
        i.insert(Item{id:1,section:"part".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.add_holder(Holder{id:5,name:"provider".into(),kind:HolderKind::Trader,position:[0.;3],capacity:500,money:50}).unwrap();
        let node=|next:Vec<String>|UpgradeNode{effect_section:"data".into(),next_groups:next,callbacks:Default::default()};
        i.install_upgrade_layout("part",UpgradeLayout{roots:vec!["root".into()],groups:BTreeMap::from([
            ("root".into(),UpgradeGroup{elements:vec!["a".into(),"b".into()]}),
            ("next".into(),UpgradeGroup{elements:vec!["c".into()]}),
        ]),nodes:BTreeMap::from([("a".into(),node(vec!["next".into()])),("b".into(),node(vec![])),("c".into(),node(vec![]))])}).unwrap();
        for (name,mass) in [("a",80),("b",400),("c",60)]{
            i.install_upgrade_rule("part",name,UpgradeRule{callback:"service.allow".into(),mass_grams:Some(mass),condition_target:None}).unwrap();
        }
        i.install_provider_policy(5,ProviderPolicy{repair_callback:Some("service.repair".into()),upgrades:true}).unwrap();
        i
    }
    fn request(action:ServiceAction)->ServiceRequest{ServiceRequest{item:1,provider:5,action}}
    fn quote(i:&Inventory,action:ServiceAction,price:u64,condition:Option<u16>)->ScriptQuote{
        i.script_quote(i.service_input(&request(action)).unwrap(),Terms{price,condition_target:condition}).unwrap()
    }
    #[test]fn modification_dependencies_and_mass_survive_transfer_and_restore(){
        let mut i=fixture();let old=i.snapshot();
        assert!(i.service_input(&request(ServiceAction::Upgrade("c".into()))).is_err());
        let a=quote(&i,ServiceAction::Upgrade("a".into()),10,None);
        i.perform_script_service(&a,&a,[0.;3]).unwrap();
        assert_eq!(i.mass(Owner::Player),80);
        assert!(i.service_input(&request(ServiceAction::Upgrade("b".into()))).is_err());
        let c=quote(&i,ServiceAction::Upgrade("c".into()),10,None);
        i.perform_script_service(&c,&c,[0.;3]).unwrap();
        let newer=i.snapshot();
        i.drop_item(1,[0.;3]).unwrap();assert_eq!(i.item_mass(1),Some(60));
        i.restore(&old).unwrap();assert_eq!(i.item_mass(1),Some(100));
        i.restore(&newer).unwrap();assert_eq!(i.item_mass(1),Some(60));
        assert_eq!(i.installed_upgrades(1),&["a".to_owned(),"c".to_owned()]);
    }
    #[test]fn rejects_capacity_stale_quote_and_missing_policy(){
        let mut i=fixture();
        let b=quote(&i,ServiceAction::Upgrade("b".into()),10,None);
        assert!(i.perform_script_service(&b,&b,[0.;3]).is_err());assert_eq!(i.money(),100);
        let a=quote(&i,ServiceAction::Upgrade("a".into()),10,None);
        let revised=quote(&i,ServiceAction::Upgrade("a".into()),11,None);
        assert!(i.perform_script_service(&a,&revised,[0.;3]).is_err());
        i.script_providers.clear();assert!(i.perform_script_service(&a,&a,[0.;3]).is_err());assert!(i.installed_upgrades(1).is_empty());
    }
    #[test]fn script_repair_revalidates_current_state_and_funds(){
        let mut i=fixture();i.apply_wear(1,4000).unwrap();
        let stale=quote(&i,ServiceAction::Repair,20,Some(9000));
        i.apply_wear(1,1000).unwrap();
        assert!(i.perform_script_service(&stale,&stale,[0.;3]).is_err());
        let expensive=quote(&i,ServiceAction::Repair,101,Some(8000));
        assert!(i.perform_script_service(&expensive,&expensive,[0.;3]).is_err());assert_eq!(i.money(),100);
        assert_eq!(i.equipment_state(1).unwrap().condition,5000);
        let q=quote(&i,ServiceAction::Repair,20,Some(8000));
        assert!(i.perform_script_service(&q,&q,[4.,0.,0.]).is_err());
        i.perform_script_service(&q,&q,[0.;3]).unwrap();
        assert_eq!(i.equipment_state(1).unwrap().condition,8000);assert_eq!(i.money(),80);assert_eq!(i.holder(5).unwrap().money,70);
    }
    #[test]fn rejects_invalid_saved_upgrade_order_atomically(){
        let mut i=fixture();let mut saved=i.snapshot();saved.installed_upgrades.push((1,vec!["c".into(),"a".into()]));
        assert!(i.restore(&saved).is_err());assert_eq!(i.item_mass(1),Some(100));
    }
    #[test]fn explicitly_configured_adapters_only(){
        assert_eq!(ProviderPolicy::from_config(|_|None).unwrap(),None);
        assert!(UpgradeRule::from_config(None,|_|Some("70".into())).unwrap().is_none());
        assert!(UpgradeRule::from_config(Some("not.a.path"),|_|None).is_err());
        assert!(UpgradeRule::from_config(Some("service.upgrade"),|k|(k=="xrr_mass_grams").then(||"80".into())).unwrap().is_some());
    }
}
