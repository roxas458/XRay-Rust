//! Condition metadata and explicitly authorized maintenance transactions.
//! No elapsed-time wear, inferred repair price, or reinforcement simulation.
use super::{Inventory,Id,Owner,HolderKind,nearby};

pub const FULL_CONDITION:u16=10_000;
// Only used to validate historical format-2 saves written by 0.84.0.
pub const MAX_REINFORCEMENT:u8=3;
pub const MAX_PORTIONS:u16=64;
const BALANCE_LIMIT:u64=1_000_000_000;

#[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentState{
    pub condition:u16,
    /// Legacy saved metadata; never changes wear, price or eligibility.
    pub reinforcement:u8,
}
impl Default for EquipmentState{
    fn default()->Self{Self{condition:FULL_CONDITION,reinforcement:0}}
}
impl EquipmentState{
    pub fn valid(self)->bool{self.condition<=FULL_CONDITION&&self.reinforcement<=MAX_REINFORCEMENT}
    pub fn fraction(self)->f32{f32::from(self.condition)/f32::from(FULL_CONDITION)}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct MaintenanceProfile{pub initial_condition:u16}
impl Default for MaintenanceProfile{
    fn default()->Self{Self{initial_condition:FULL_CONDITION}}
}
fn value(s:&str)->&str{s.split(';').next().unwrap_or("").trim().trim_matches('"')}
fn flag(s:&str)->Option<bool>{
    match value(s).to_ascii_lowercase().as_str(){"1"|"true"|"on"|"yes"=>Some(true),"0"|"false"|"off"|"no"=>Some(false),_=>None}
}
pub fn condition_from_config(s:&str)->Option<u16>{
    let n=value(s).parse::<f32>().ok()?;
    (n.is_finite()&&(0.0..=1.0).contains(&n)).then(||(n*f32::from(FULL_CONDITION)).round() as u16)
}
pub fn portions_from_config(s:&str)->Option<u16>{
    value(s).parse::<u16>().ok().filter(|n|(1..=MAX_PORTIONS).contains(n))
}
impl MaintenanceProfile{
    /// Do not infer condition tracking or wear rules from the presence of a slot.
    pub fn from_config(mut read:impl FnMut(&str)->Option<String>,_equippable:bool,consumable:bool)->Option<Self>{
        if consumable||read("use_condition").as_deref().and_then(flag)!=Some(true){return None;}
        let initial_condition=match read("condition"){
            Some(v)=>condition_from_config(&v)?,
            None=>FULL_CONDITION,
        };
        Some(Self{initial_condition})
    }
    pub fn valid(self)->bool{self.initial_condition<=FULL_CONDITION}
    pub fn initial(self)->EquipmentState{EquipmentState{condition:self.initial_condition,reinforcement:0}}
}
/// An independent engine provider can authorize a repair for a specific
/// item definition. Mounted resources do not automatically install any rule.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct RepairRule{pub price:u64,pub target_condition:u16}
impl RepairRule{
    fn valid(self)->bool{self.price<=BALANCE_LIMIT&&self.target_condition<=FULL_CONDITION}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ServiceKind{Repair}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ServiceQuote{
    pub item:Id,pub trader:Id,pub kind:ServiceKind,pub before:EquipmentState,
    pub price:u64,pub target_condition:u16,
}

impl Inventory{
    pub fn set_maintenance(&mut self,section:&str,profile:MaintenanceProfile)->Result<(),String>{
        if !profile.valid()||self.definition(section).is_none()||self.profile(section).effect.is_some(){return Err("invalid equipment maintenance profile".into());}
        self.maintenance.insert(section.to_owned(),profile);Ok(())
    }
    pub fn set_consumable_portions(&mut self,section:&str,portions:u16)->Result<(),String>{
        if !(1..=MAX_PORTIONS).contains(&portions)||self.profile(section).effect.is_none()||self.maintenance.contains_key(section){return Err("invalid consumable portions".into());}
        self.portions.insert(section.to_owned(),portions);Ok(())
    }
    pub fn equipment_state(&self,id:Id)->Option<EquipmentState>{
        let item=self.item(id)?;
        if item.owner==Owner::Consumed{return None;}
        self.equipment_states.get(&id).copied().or_else(||self.maintenance.get(&item.section).map(|p|p.initial()))
    }
    pub fn remaining_uses(&self,id:Id)->Option<u16>{
        let item=self.item(id)?;
        self.profile(&item.section).effect?;
        Some(if item.owner==Owner::Consumed{0}else{self.remaining_uses.get(&id).copied().unwrap_or_else(||self.portions.get(&item.section).copied().unwrap_or(1))})
    }
    pub(super) fn persist_equipment(&mut self,id:Id,state:EquipmentState){
        if self.item(id).and_then(|i|self.maintenance.get(&i.section)).is_some_and(|p|p.initial()==state){self.equipment_states.remove(&id);}
        else{self.equipment_states.insert(id,state);}
    }
    /// Apply an explicit condition loss supplied by an authorized gameplay
    /// caller. No passive timer, guessed modifier or automatic slot change.
    pub fn apply_wear(&mut self,id:Id,amount:u16)->Result<EquipmentState,String>{
        let item=self.item(id).ok_or("unknown item")?;
        if !self.maintenance.contains_key(&item.section){return Err("condition tracking is not enabled".into());}
        let mut state=self.equipment_state(id).ok_or("item has no maintenance state")?;
        state.condition=state.condition.saturating_sub(amount);
        self.persist_equipment(id,state);
        Ok(state)
    }
    pub fn install_repair_rule(&mut self,trader:Id,section:&str,rule:RepairRule)->Result<(),String>{
        if !rule.valid()||!self.holder(trader).is_some_and(|h|h.kind==HolderKind::Trader)||!self.maintenance.contains_key(section){
            return Err("invalid explicit repair rule".into());
        }
        let rules=self.services.entry(trader).or_default();
        rules.insert(section.to_owned(),rule);Ok(())
    }
    pub fn remove_repair_rule(&mut self,trader:Id,section:&str){
        if let Some(rules)=self.services.get_mut(&trader){rules.remove(section);}
    }
    pub fn set_trade_min_condition(&mut self,trader:Id,condition:u16)->Result<(),String>{
        if condition>FULL_CONDITION||!self.holder(trader).is_some_and(|h|h.kind==HolderKind::Trader){return Err("invalid trade condition limit".into());}
        self.trade_min_condition.insert(trader,condition);Ok(())
    }
    /// A mounted-data quote cannot use a fabricated value for damaged or
    /// partly consumed items. A future price resolver must supply it.
    pub(super) fn requires_state_price(&self,id:Id)->bool{
        if !self.installed_upgrades(id).is_empty(){return true;}
        if self.equipment_state(id).is_some_and(|s|s.condition!=FULL_CONDITION||s.reinforcement!=0){return true;}
        if let Some(uses)=self.remaining_uses(id){
            let total=self.item(id).and_then(|i|self.portions.get(&i.section)).copied().unwrap_or(1);
            return uses!=total;
        }
        false
    }
    pub fn service_quote(&self,item:Id,trader:Id,kind:ServiceKind)->Option<ServiceQuote>{
        self.holder(trader).filter(|h|h.kind==HolderKind::Trader)?;
        let i=self.item(item).filter(|i|i.owner==Owner::Player)?;
        if !self.maintenance.contains_key(&i.section){return None;}
        let rule=*self.services.get(&trader)?.get(&i.section)?;
        let state=self.equipment_state(item)?;
        if state.condition>=rule.target_condition{return None;}
        Some(ServiceQuote{item,trader,kind,before:state,price:rule.price,target_condition:rule.target_condition})
    }
    /// Revalidate the explicit rule, condition, access and funds before
    /// mutating any state. Script adapters use the separate service module.
    pub fn perform_service(&mut self,quote:ServiceQuote,observer:[f32;3])->Result<(),String>{
        if self.service_quote(quote.item,quote.trader,quote.kind)!=Some(quote){return Err("service quote changed or unavailable".into());}
        let holder=self.holder(quote.trader).ok_or("unknown service provider")?;
        if !nearby(holder.position,observer){return Err("service provider out of reach".into());}
        let player=self.money.checked_sub(quote.price).ok_or("insufficient funds")?;
        let merchant=holder.money.checked_add(quote.price).filter(|v|*v<=BALANCE_LIMIT).ok_or("provider balance overflow")?;
        let state=EquipmentState{condition:quote.target_condition,..quote.before};
        self.persist_equipment(quote.item,state);
        self.money=player;self.holders.get_mut(&quote.trader).expect("validated service provider").money=merchant;
        Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::inventory::{ItemDef,Item,Holder,Vitals,profile::{Profile,UseEffect}};
    fn fixture()->Inventory{
        let mut i=Inventory::new(2000,500).unwrap();
        i.define(ItemDef{section:"gear".into(),name:"Gear".into(),grams:100,price:Some(100),slots:vec![2],visual:None}).unwrap();
        i.set_maintenance("gear",MaintenanceProfile::default()).unwrap();
        i.define(ItemDef{section:"supply".into(),name:"Supply".into(),grams:50,price:Some(60),slots:vec![],visual:None}).unwrap();
        i.set_profile("supply",Profile{effect:Some(UseEffect{health:0.2,..Default::default()}),..Default::default()});
        i.set_consumable_portions("supply",3).unwrap();
        i.insert(Item{id:1,section:"gear".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.insert(Item{id:2,section:"supply".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.add_holder(Holder{id:10,name:"provider".into(),kind:HolderKind::Trader,position:[0.;3],capacity:2000,money:300}).unwrap();
        i
    }
    #[test]fn config_requires_explicit_condition_and_ignores_legacy_options(){
        let p=MaintenanceProfile::from_config(|key|match key{
            "use_condition"=>Some("TRUE ; enabled".into()),"condition"=>Some("0.75".into()),
            "xrr_wear_per_minute"=>Some("25".into()),"xrr_reinforcement_limit"=>Some("2".into()),_=>None,
        },false,false).unwrap();
        assert_eq!(p.initial_condition,7500);
        assert!(MaintenanceProfile::from_config(|_|None,true,false).is_none());
        assert!(MaintenanceProfile::from_config(|_|Some("false".into()),true,false).is_none());
        assert!(MaintenanceProfile::from_config(|_|None,true,true).is_none());
        assert_eq!(portions_from_config("3 ; uses"),Some(3));
        assert_eq!(portions_from_config("65"),None);assert_eq!(condition_from_config("NaN"),None);
    }
    #[test]fn wear_does_not_change_equipment_slots_or_use_legacy_level(){
        let mut i=fixture();i.equip(1,2).unwrap();
        let mut save=i.snapshot();
        save.equipment_states.push((1,EquipmentState{condition:100,reinforcement:3}));
        i.restore(&save).unwrap();
        i.apply_wear(1,100).unwrap();
        assert_eq!(i.equipment_state(1).unwrap().condition,0);
        assert_eq!(i.equipped().collect::<Vec<_>>(),vec![(2,1)]);
    }
    #[test]fn services_absent_by_default_and_explicit_quotes_are_atomic(){
        let mut i=fixture();i.apply_wear(1,5000).unwrap();
        assert!(i.service_quote(1,10,ServiceKind::Repair).is_none());
        i.install_repair_rule(10,"gear",RepairRule{price:20,target_condition:9000}).unwrap();
        let stale=i.service_quote(1,10,ServiceKind::Repair).unwrap();
        i.apply_wear(1,1000).unwrap();
        let q=i.service_quote(1,10,ServiceKind::Repair).unwrap();
        let before=i.equipment_state(1);
        assert!(i.perform_service(stale,[0.;3]).is_err());assert!(i.perform_service(q,[4.,0.,0.]).is_err());
        assert_eq!(i.equipment_state(1),before);assert_eq!(i.money(),500);
        i.perform_service(q,[0.;3]).unwrap();
        assert_eq!(i.equipment_state(1).unwrap().condition,9000);
        assert_eq!(i.money()+i.holder(10).unwrap().money,800);
        assert!(i.perform_service(q,[0.;3]).is_err());
    }
    #[test]fn withdrawn_repair_rule_and_insufficient_funds_do_not_mutate(){
        let mut i=fixture();i.apply_wear(1,5000).unwrap();
        i.install_repair_rule(10,"gear",RepairRule{price:20,target_condition:9000}).unwrap();
        let q=i.service_quote(1,10,ServiceKind::Repair).unwrap();i.set_initial_money(0).unwrap();
        assert!(i.perform_service(q,[0.;3]).is_err());assert_eq!(i.equipment_state(1),Some(q.before));assert_eq!(i.holder(10).unwrap().money,300);
        i.remove_repair_rule(10,"gear");
        assert!(i.service_quote(1,10,ServiceKind::Repair).is_none());
    }
    #[test]fn mounted_trade_blocks_missing_policy_and_unknown_state_price(){
        use crate::inventory::retail::{TradePolicy,Factors};
        let mut i=fixture();i.require_authored_trade(10).unwrap();
        assert_eq!(i.quote_for(1,10,false),None);
        i.install_trade_policy(10,TradePolicy{merchant_buy:Factors::parse("0.5").unwrap(),merchant_sell:Factors::parse("1.0").unwrap(),buy_overrides:Default::default(),sell_overrides:Default::default()}).unwrap();
        assert_eq!(i.quote_for(1,10,false),Some(50));
        i.apply_wear(1,5000).unwrap();assert_eq!(i.quote_for(1,10,false),None);
        assert!(i.trade(1,10,false,[0.;3]).is_err());assert_eq!(i.item(1).unwrap().owner,Owner::Player);
        assert_eq!(i.money(),500);assert_eq!(i.holder(10).unwrap().money,300);
    }
    #[test]fn legacy_equipment_without_condition_flag_restores_without_enabling_wear(){
        let mut i=fixture();
        i.maintenance.remove("gear");
        let mut save=i.snapshot();
        save.equipment_states.push((1,EquipmentState{condition:6000,reinforcement:2}));
        i.restore(&save).unwrap();
        assert_eq!(i.equipment_state(1).unwrap().condition,6000);
        assert!(i.apply_wear(1,1).is_err());
        assert!(i.service_quote(1,10,ServiceKind::Repair).is_none());
        assert_eq!(i.snapshot().equipment_states,save.equipment_states);
    }
    #[test]fn partial_consumable_requires_state_aware_imported_price(){
        use crate::inventory::retail::{TradePolicy,Factors};
        let mut i=fixture();i.require_authored_trade(10).unwrap();
        i.install_trade_policy(10,TradePolicy{merchant_buy:Factors::parse("0.5").unwrap(),merchant_sell:Factors::parse("1.0").unwrap(),buy_overrides:Default::default(),sell_overrides:Default::default()}).unwrap();
        assert_eq!(i.quote_for(2,10,false),Some(30));
        let mut v=Vitals::default();v.set_health(0.1).unwrap();i.use_item(2,&mut v).unwrap();
        assert_eq!(i.quote_for(2,10,false),None);
        assert_eq!(i.remaining_uses(2),Some(2));
    }
    #[test]fn portions_keep_identity_and_consume_once(){
        let mut i=fixture();let mut vitals=Vitals::default();vitals.set_health(0.1).unwrap();
        i.use_item(2,&mut vitals).unwrap();assert_eq!(i.remaining_uses(2),Some(2));
        assert_eq!(i.item(2).unwrap().owner,Owner::Player);assert!(i.drain().is_empty());
        assert_eq!(i.quote_for(2,10,false),Some(30));
        vitals.set_health(1.).unwrap();assert!(i.use_item(2,&mut vitals).is_err());assert_eq!(i.remaining_uses(2),Some(2));
        vitals.set_health(0.1).unwrap();i.use_item(2,&mut vitals).unwrap();i.use_item(2,&mut vitals).unwrap();
        assert_eq!(i.remaining_uses(2),Some(0));assert_eq!(i.item(2).unwrap().owner,Owner::Consumed);
        let events=i.drain();assert_eq!(events.len(),1);assert_eq!(events[0].to,Owner::Consumed);
        assert!(i.use_item(2,&mut vitals).is_err());
    }
    #[test]fn partially_used_item_transfers_without_refilling(){
        let mut i=fixture();let mut v=Vitals::default();v.set_health(0.1).unwrap();i.use_item(2,&mut v).unwrap();
        assert_eq!(i.trade(2,10,false,[0.;3]).unwrap(),30);assert_eq!(i.remaining_uses(2),Some(2));
        assert_eq!(i.trade(2,10,true,[0.;3]).unwrap(),60);assert_eq!(i.remaining_uses(2),Some(2));
        assert_eq!(i.item(2).unwrap().owner,Owner::Player);
    }
    #[test]fn state_roundtrip_and_corrupt_metadata_are_atomic(){
        let mut i=fixture();let initial=i.snapshot();
        i.apply_wear(1,2100).unwrap();let mut v=Vitals::default();v.set_health(0.1).unwrap();i.use_item(2,&mut v).unwrap();
        let saved=i.snapshot();i.restore(&initial).unwrap();assert_eq!(i.equipment_state(1),Some(EquipmentState::default()));assert_eq!(i.remaining_uses(2),Some(3));
        i.restore(&saved).unwrap();assert_eq!(i.equipment_state(1).unwrap().condition,7900);assert_eq!(i.remaining_uses(2),Some(2));
        let mut invalid=saved.clone();invalid.remaining_uses.push((2,1));assert!(i.restore(&invalid).is_err());assert_eq!(i.remaining_uses(2),Some(2));
        let mut invalid=saved;invalid.equipment_states[0].1.condition=10_001;assert!(i.restore(&invalid).is_err());assert_eq!(i.equipment_state(1).unwrap().condition,7900);
    }
}
