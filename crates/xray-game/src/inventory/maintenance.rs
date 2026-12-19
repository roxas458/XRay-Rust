//! Independent virtual equipment wear, service quotes and item economics.
use super::{Inventory,Id,Owner,HolderKind,nearby};

pub const FULL_CONDITION:u16=10_000;
pub const MAX_REINFORCEMENT:u8=3;
pub const MAX_PORTIONS:u16=64;
const BALANCE_LIMIT:u64=1_000_000_000;

#[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentState{pub condition:u16,pub reinforcement:u8}
impl Default for EquipmentState{
    fn default()->Self{Self{condition:FULL_CONDITION,reinforcement:0}}
}
impl EquipmentState{
    pub fn valid(self)->bool{self.condition<=FULL_CONDITION&&self.reinforcement<=MAX_REINFORCEMENT}
    pub fn fraction(self)->f32{f32::from(self.condition)/f32::from(FULL_CONDITION)}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct MaintenanceProfile{
    pub initial_condition:u16,pub wear_per_minute:u16,pub max_reinforcement:u8,
}
impl Default for MaintenanceProfile{
    fn default()->Self{Self{initial_condition:FULL_CONDITION,wear_per_minute:10,max_reinforcement:MAX_REINFORCEMENT}}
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
    /// Authored condition is normalized. xrr_* options control only the
    /// independent simulation; no retail upgrade tree is inferred.
    pub fn from_config(mut read:impl FnMut(&str)->Option<String>,equippable:bool,consumable:bool)->Option<Self>{
        if consumable||!read("use_condition").as_deref().and_then(flag).unwrap_or(equippable){return None;}
        let mut result=Self::default();
        if let Some(n)=read("condition").as_deref().and_then(condition_from_config){result.initial_condition=n;}
        if let Some(n)=read("xrr_wear_per_minute").as_deref().and_then(|v|value(v).parse::<u16>().ok()).filter(|n|*n<=1000){result.wear_per_minute=n;}
        if let Some(n)=read("xrr_reinforcement_limit").as_deref().and_then(|v|value(v).parse::<u8>().ok()).filter(|n|*n<=MAX_REINFORCEMENT){result.max_reinforcement=n;}
        Some(result)
    }
    pub fn valid(self)->bool{self.initial_condition<=FULL_CONDITION&&self.wear_per_minute<=1000&&self.max_reinforcement<=MAX_REINFORCEMENT}
    pub fn initial(self)->EquipmentState{EquipmentState{condition:self.initial_condition,reinforcement:0}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ServicePolicy{pub repair:bool,pub reinforce:bool}
impl Default for ServicePolicy{fn default()->Self{Self{repair:true,reinforce:true}}}
impl ServicePolicy{
    pub fn from_config(mut read:impl FnMut(&str)->Option<String>)->Self{
        Self{repair:read("xrr_allow_repair").as_deref().and_then(flag).unwrap_or(true),
            reinforce:read("xrr_allow_reinforcement").as_deref().and_then(flag).unwrap_or(true)}
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ServiceKind{Repair,Reinforce}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct ServiceQuote{pub item:Id,pub trader:Id,pub kind:ServiceKind,pub before:EquipmentState,pub price:u64}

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
        let profile=self.maintenance.get(&item.section)?;
        Some(self.equipment_states.get(&id).copied().unwrap_or_else(||profile.initial()))
    }
    pub fn remaining_uses(&self,id:Id)->Option<u16>{
        let item=self.item(id)?;
        self.profile(&item.section).effect?;
        Some(if item.owner==Owner::Consumed{0}else{self.remaining_uses.get(&id).copied().unwrap_or_else(||self.portions.get(&item.section).copied().unwrap_or(1))})
    }
    fn persist_equipment(&mut self,id:Id,state:EquipmentState){
        if self.item(id).and_then(|i|self.maintenance.get(&i.section)).is_some_and(|p|p.initial()==state){self.equipment_states.remove(&id);}
        else{self.equipment_states.insert(id,state);}
    }
    /// Apply abstract wear to an existing durable item; a broken item is
    /// automatically removed from any active equipment slot.
    pub fn apply_wear(&mut self,id:Id,amount:u16)->Result<EquipmentState,String>{
        let mut state=self.equipment_state(id).ok_or("item has no maintenance state")?;
        let amount=if amount==0{0}else{
            let retained=100u32-u32::from(state.reinforcement)*15;
            (u32::from(amount)*retained).div_ceil(100) as u16
        };
        state.condition=state.condition.saturating_sub(amount);
        self.persist_equipment(id,state);
        if state.condition==0{self.equipped.retain(|_,v|*v!=id);}
        Ok(state)
    }
    /// Run once per bounded active gameplay interval, never per rendered tile.
    pub fn wear_equipped_minute(&mut self){
        let ids=self.equipped.values().copied().collect::<Vec<_>>();
        for id in ids{
            if let Some(rate)=self.item(id).and_then(|i|self.maintenance.get(&i.section)).map(|p|p.wear_per_minute){
                if rate>0{let _=self.apply_wear(id,rate);}
            }
        }
    }
    pub fn install_service_policy(&mut self,trader:Id,policy:ServicePolicy)->Result<(),String>{
        if !self.holder(trader).is_some_and(|h|h.kind==HolderKind::Trader){return Err("unknown service provider".into());}
        self.services.insert(trader,policy);Ok(())
    }
    pub fn set_trade_min_condition(&mut self,trader:Id,condition:u16)->Result<(),String>{
        if condition>FULL_CONDITION||!self.holder(trader).is_some_and(|h|h.kind==HolderKind::Trader){return Err("invalid trade condition limit".into());}
        self.trade_min_condition.insert(trader,condition);Ok(())
    }
    pub(super) fn market_value(&self,id:Id,price:u64)->Option<u64>{
        if !(1..=BALANCE_LIMIT).contains(&price){return None;}
        let mut price=price;
        if let Some(state)=self.equipment_state(id){
            let factor=2000+8000*u64::from(state.condition)/u64::from(FULL_CONDITION);
            price=(price*factor/u64::from(FULL_CONDITION)).max(1);
        }
        if let Some(uses)=self.remaining_uses(id){
            let total=self.item(id).and_then(|i|self.portions.get(&i.section)).copied().unwrap_or(1);
            if uses==0{return None;}
            price=(price*u64::from(uses)/u64::from(total)).max(1);
        }
        Some(price)
    }
    pub fn service_quote(&self,item:Id,trader:Id,kind:ServiceKind)->Option<ServiceQuote>{
        self.holder(trader).filter(|h|h.kind==HolderKind::Trader)?;
        let policy=self.services.get(&trader)?;
        let i=self.item(item).filter(|i|i.owner==Owner::Player)?;
        let state=self.equipment_state(item)?;
        let profile=self.maintenance.get(&i.section)?;
        let base=u64::from(self.definition(&i.section)?.price?);
        if base==0{return None;}
        let price=match kind{
            ServiceKind::Repair if policy.repair&&state.condition<FULL_CONDITION=>{
                (base*30*u64::from(FULL_CONDITION-state.condition)).div_ceil(100*u64::from(FULL_CONDITION)).max(1)
            },
            ServiceKind::Reinforce if policy.reinforce&&state.reinforcement<profile.max_reinforcement&&state.condition>=8000=>{
                (base*u64::from(state.reinforcement+1)).div_ceil(4).max(1)
            },
            _=>return None,
        };
        if price>BALANCE_LIMIT{return None;}
        Some(ServiceQuote{item,trader,kind,before:state,price})
    }
    /// Quotes bind both price and prior item state. Validate access and both
    /// balances before mutating anything; the provider receives the fee.
    pub fn perform_service(&mut self,quote:ServiceQuote,observer:[f32;3])->Result<(),String>{
        if self.service_quote(quote.item,quote.trader,quote.kind)!=Some(quote){return Err("service quote changed or unavailable".into());}
        let holder=self.holder(quote.trader).ok_or("unknown service provider")?;
        if !nearby(holder.position,observer){return Err("service provider out of reach".into());}
        let player=self.money.checked_sub(quote.price).ok_or("insufficient funds")?;
        let merchant=holder.money.checked_add(quote.price).filter(|v|*v<=BALANCE_LIMIT).ok_or("provider balance overflow")?;
        let mut state=quote.before;
        match quote.kind{ServiceKind::Repair=>state.condition=FULL_CONDITION,ServiceKind::Reinforce=>state.reinforcement+=1}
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
        i.set_maintenance("gear",MaintenanceProfile{wear_per_minute:100,..Default::default()}).unwrap();
        i.define(ItemDef{section:"supply".into(),name:"Supply".into(),grams:50,price:Some(60),slots:vec![],visual:None}).unwrap();
        i.set_profile("supply",Profile{effect:Some(UseEffect{health:0.2,..Default::default()}),..Default::default()});
        i.set_consumable_portions("supply",3).unwrap();
        i.insert(Item{id:1,section:"gear".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.insert(Item{id:2,section:"supply".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.add_holder(Holder{id:10,name:"provider".into(),kind:HolderKind::Trader,position:[0.;3],capacity:2000,money:300}).unwrap();
        i.install_service_policy(10,ServicePolicy::default()).unwrap();i
    }
    #[test]fn config_limits_and_opt_out(){
        let p=MaintenanceProfile::from_config(|key|match key{
            "use_condition"=>Some("TRUE ; enabled".into()),
            "condition"=>Some("0.75".into()),
            "xrr_wear_per_minute"=>Some("25".into()),
            "xrr_reinforcement_limit"=>Some("2".into()),_=>None,
        },false,false).unwrap();
        assert_eq!((p.initial_condition,p.wear_per_minute,p.max_reinforcement),(7500,25,2));
        assert!(MaintenanceProfile::from_config(|_|Some("false".into()),true,false).is_none());
        assert!(MaintenanceProfile::from_config(|_|None,true,true).is_none());
        assert_eq!(portions_from_config("3 ; uses"),Some(3));
        assert_eq!(portions_from_config("65"),None);assert_eq!(condition_from_config("NaN"),None);
    }
    #[test]fn breakage_clears_slot_and_repair_restores_eligibility(){
        let mut i=fixture();i.equip(1,2).unwrap();i.wear_equipped_minute();
        assert_eq!(i.equipment_state(1).unwrap().condition,9900);
        i.apply_wear(1,10_000).unwrap();assert_eq!(i.equipped().count(),0);
        assert!(i.equip(1,2).is_err());assert!(i.equip_replace(1,2).is_err());
        let quote=i.service_quote(1,10,ServiceKind::Repair).unwrap();
        assert_eq!(quote.price,30);i.perform_service(quote,[0.;3]).unwrap();
        assert_eq!(i.equipment_state(1),Some(EquipmentState::default()));i.equip(1,2).unwrap();
    }
    #[test]fn service_rechecks_quote_distance_and_conserves_money(){
        let mut i=fixture();i.apply_wear(1,5000).unwrap();
        let stale=i.service_quote(1,10,ServiceKind::Repair).unwrap();assert_eq!(stale.price,15);
        i.apply_wear(1,1000).unwrap();
        let q=i.service_quote(1,10,ServiceKind::Repair).unwrap();
        let before=i.equipment_state(1);
        assert!(i.perform_service(stale,[0.;3]).is_err());assert!(i.perform_service(q,[4.,0.,0.]).is_err());
        assert_eq!(i.equipment_state(1),before);assert_eq!(i.money(),500);
        i.perform_service(q,[0.;3]).unwrap();
        assert_eq!(i.money()+i.holder(10).unwrap().money,800);
        assert!(i.perform_service(q,[0.;3]).is_err());
    }
    #[test]fn reinforcement_reduces_abstract_wear_and_is_bounded(){
        let mut i=fixture();
        for level in 1..=MAX_REINFORCEMENT{
            let q=i.service_quote(1,10,ServiceKind::Reinforce).unwrap();
            i.perform_service(q,[0.;3]).unwrap();assert_eq!(i.equipment_state(1).unwrap().reinforcement,level);
        }
        assert!(i.service_quote(1,10,ServiceKind::Reinforce).is_none());
        i.apply_wear(1,100).unwrap();assert_eq!(i.equipment_state(1).unwrap().condition,9945);
    }
    #[test]fn unavailable_services_and_funds_leave_state_unchanged(){
        let mut i=fixture();i.apply_wear(1,5000).unwrap();
        let q=i.service_quote(1,10,ServiceKind::Repair).unwrap();i.set_initial_money(0).unwrap();
        assert!(i.perform_service(q,[0.;3]).is_err());assert_eq!(i.equipment_state(1),Some(q.before));assert_eq!(i.holder(10).unwrap().money,300);
        i.install_service_policy(10,ServicePolicy{repair:false,reinforce:false}).unwrap();
        assert!(i.service_quote(1,10,ServiceKind::Repair).is_none());
    }
    #[test]fn worn_items_have_lower_quotes_and_merchant_may_reject(){
        let mut i=fixture();assert_eq!(i.quote_for(1,10,false),Some(50));
        i.apply_wear(1,5000).unwrap();assert_eq!(i.quote_for(1,10,false),Some(30));
        i.set_trade_min_condition(10,6000).unwrap();
        assert!(i.trade(1,10,false,[0.;3]).is_err());assert_eq!(i.item(1).unwrap().owner,Owner::Player);
        i.set_trade_min_condition(10,5000).unwrap();assert_eq!(i.trade(1,10,false,[0.;3]).unwrap(),30);
        assert_eq!(i.quote_for(1,10,true),Some(60));
    }
    #[test]fn portions_keep_identity_and_consume_once(){
        let mut i=fixture();let mut vitals=Vitals::default();vitals.set_health(0.1).unwrap();
        i.use_item(2,&mut vitals).unwrap();assert_eq!(i.remaining_uses(2),Some(2));
        assert_eq!(i.item(2).unwrap().owner,Owner::Player);assert!(i.drain().is_empty());
        assert_eq!(i.quote_for(2,10,false),Some(20));
        vitals.set_health(1.).unwrap();assert!(i.use_item(2,&mut vitals).is_err());assert_eq!(i.remaining_uses(2),Some(2));
        vitals.set_health(0.1).unwrap();i.use_item(2,&mut vitals).unwrap();i.use_item(2,&mut vitals).unwrap();
        assert_eq!(i.remaining_uses(2),Some(0));assert_eq!(i.item(2).unwrap().owner,Owner::Consumed);
        let events=i.drain();assert_eq!(events.len(),1);assert_eq!(events[0].to,Owner::Consumed);
        assert!(i.use_item(2,&mut vitals).is_err());
    }
    #[test]fn partially_used_item_transfers_without_refilling(){
        let mut i=fixture();let mut v=Vitals::default();v.set_health(0.1).unwrap();i.use_item(2,&mut v).unwrap();
        assert_eq!(i.trade(2,10,false,[0.;3]).unwrap(),20);assert_eq!(i.remaining_uses(2),Some(2));
        assert_eq!(i.trade(2,10,true,[0.;3]).unwrap(),40);assert_eq!(i.remaining_uses(2),Some(2));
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
