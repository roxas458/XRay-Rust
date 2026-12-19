//! Session-local game inventory. Each item has exactly one owner.
use std::collections::{BTreeMap,VecDeque};

pub type Id=u32;
pub const MAX_ITEMS:usize=100_000;
pub const MAX_EVENTS:usize=4096;
pub const GENERATED_BASE:Id=0x4000_0000;
pub const GENERATED_LIMIT:Id=4096;

pub mod retail;
pub mod profile;
pub mod maintenance;
pub mod upgrades;
pub mod service;
#[derive(Clone,Debug)]
pub struct ItemDef{pub section:String,pub name:String,pub grams:u32,pub price:Option<u32>,pub slots:Vec<u16>,pub visual:Option<String>}
#[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub enum Owner{Ground,Player,Container(Id),Trader(Id),Consumed}
#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
pub struct Item{pub id:Id,pub section:String,pub owner:Owner,pub position:[f32;3]}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum HolderKind{Container,Trader}
#[derive(Clone,Debug)]
pub struct Holder{pub id:Id,pub name:String,pub kind:HolderKind,pub position:[f32;3],pub capacity:u64,pub money:u64}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Change{pub id:Id,pub section:String,pub from:Owner,pub to:Owner}
fn finite(p:[f32;3])->bool{p.iter().all(|v|v.is_finite()&&v.abs()<1.0e6)}
pub fn nearby(a:[f32;3],b:[f32;3])->bool{finite(a)&&finite(b)&&a.iter().zip(b).map(|(x,y)|(x-y).powi(2)).sum::<f32>()<=9.}
#[derive(Clone)]
pub struct Inventory{
    definitions:BTreeMap<String,ItemDef>,profiles:BTreeMap<String,profile::Profile>,descriptions:BTreeMap<String,String>,items:BTreeMap<Id,Item>,holders:BTreeMap<Id,Holder>,
    equipped:BTreeMap<u16,Id>,capacity:u64,money:u64,events:VecDeque<Change>,
    generated:BTreeMap<Id,Owner>,actor_object:Option<Id>,trade_rules:BTreeMap<Id,retail::TradePolicy>,authored_trade:std::collections::BTreeSet<Id>,
    maintenance:BTreeMap<String,maintenance::MaintenanceProfile>,equipment_states:BTreeMap<Id,maintenance::EquipmentState>,
    portions:BTreeMap<String,u16>,remaining_uses:BTreeMap<Id,u16>,services:BTreeMap<Id,BTreeMap<String,maintenance::RepairRule>>,trade_min_condition:BTreeMap<Id,u16>,
    upgrade_layouts:BTreeMap<String,std::sync::Arc<upgrades::UpgradeLayout>>,
    script_providers:BTreeMap<Id,service::ProviderPolicy>,upgrade_rules:BTreeMap<String,BTreeMap<String,service::UpgradeRule>>,installed_upgrades:BTreeMap<Id,Vec<String>>,
}
impl Inventory{
    pub fn new(capacity:u64,money:u64)->Result<Self,String>{
        if capacity==0||capacity>10_000_000||money>1_000_000_000{return Err("invalid inventory limits".into());}
        Ok(Self{definitions:BTreeMap::new(),profiles:BTreeMap::new(),descriptions:BTreeMap::new(),items:BTreeMap::new(),holders:BTreeMap::new(),equipped:BTreeMap::new(),capacity,money,events:VecDeque::new(),generated:BTreeMap::new(),actor_object:None,trade_rules:BTreeMap::new(),authored_trade:Default::default(),upgrade_layouts:BTreeMap::new(),script_providers:Default::default(),upgrade_rules:Default::default(),installed_upgrades:Default::default(),maintenance:BTreeMap::new(),equipment_states:BTreeMap::new(),portions:BTreeMap::new(),remaining_uses:BTreeMap::new(),services:BTreeMap::new(),trade_min_condition:BTreeMap::new()})
    }
    pub fn define(&mut self,mut d:ItemDef)->Result<(),String>{
        if d.section.is_empty()||d.section.len()>256||d.grams>1_000_000||d.slots.len()>32||self.definitions.len()>=32768||self.definitions.contains_key(&d.section){return Err("invalid or duplicate item definition".into());}
        d.slots.sort_unstable();d.slots.dedup();self.definitions.insert(d.section.clone(),d);Ok(())
    }
    pub fn set_profile(&mut self,section:&str,mut profile:profile::Profile){
        if !self.definitions.contains_key(section){return;}
        profile.effect=profile.effect.filter(|e|e.valid());
        if profile.effect.is_some()&&self.upgrade_rules.contains_key(section){return;}
        self.profiles.insert(section.to_owned(),profile);
    }
    pub fn profile(&self,section:&str)->profile::Profile{self.profiles.get(section).copied().unwrap_or_default()}
    pub fn use_effect(&self,id:Id)->Option<profile::UseEffect>{
        let item=self.item(id)?;
        (item.owner==Owner::Player).then(||self.profile(&item.section).effect).flatten()
    }
    /// Consumed instances remain reserved for save and server identity.
    /// No new ground or player item can be made from a consumed instance.
    pub fn use_item(&mut self,id:Id,vitals:&mut Vitals)->Result<(),String>{
        let effect=self.use_effect(id).ok_or("item is not a supported player-owned consumable")?;
        let uses=self.remaining_uses(id).filter(|v|*v>0).ok_or("no remaining uses")?;
        if uses==1&&self.events.len()>=MAX_EVENTS{return Err("inventory event queue full".into());}
        let mut next=*vitals;
        next.apply_effect(effect)?;
        if uses>1{
            // A partially used item retains its owner and identity.
            self.remaining_uses.insert(id,uses-1);
        }else{
            let item=self.items.get_mut(&id).ok_or("unknown item")?;
            let section=item.section.clone();
            item.owner=Owner::Consumed;
            self.remaining_uses.remove(&id);
            self.equipped.retain(|_,v|*v!=id);
            self.events.push_back(Change{id,section,from:Owner::Player,to:Owner::Consumed});
        }
        *vitals=next;Ok(())
    }
    pub fn add_holder(&mut self,h:Holder)->Result<(),String>{
        if !finite(h.position)||h.capacity==0||h.capacity>100_000_000||h.money>1_000_000_000||self.holders.len()>=16384||self.holders.contains_key(&h.id){return Err("invalid or duplicate holder".into());}
        self.holders.insert(h.id,h);Ok(())
    }
    pub fn insert(&mut self,item:Item)->Result<(),String>{
        if self.items.len()>=MAX_ITEMS||self.items.contains_key(&item.id)||!finite(item.position)||!self.definitions.contains_key(&item.section){return Err("invalid or duplicate item".into());}
        self.check_room(item.owner,self.definitions[&item.section].grams.into())?;
        self.items.insert(item.id,item);Ok(())
    }
    pub fn set_actor_object(&mut self,id:Id){self.actor_object=Some(id);}
    pub fn actor_object(&self)->Option<Id>{self.actor_object}
    pub fn set_initial_money(&mut self,money:u64)->Result<(),String>{if money>1_000_000_000{return Err("invalid initial money".into());}self.money=money;Ok(())}
    pub fn insert_supply(&mut self,section:&str,owner:Owner,position:[f32;3])->Result<Id,String>{
        if matches!(owner,Owner::Ground|Owner::Consumed)||self.generated.len()>=GENERATED_LIMIT as usize{return Err("invalid supply owner or budget".into());}
        let id=GENERATED_BASE+self.generated.len() as u32;
        self.insert(Item{id,section:section.to_owned(),owner,position})?;
        self.generated.insert(id,owner);Ok(id)
    }
    pub fn generated_supplies(&self)->impl Iterator<Item=(Id,Owner)>+'_ {self.generated.iter().map(|(&id,&owner)|(id,owner))}
    pub fn install_trade_policy(&mut self,id:Id,policy:retail::TradePolicy)->Result<(),String>{
        if !self.holder(id).is_some_and(|h|h.kind==HolderKind::Trader){return Err("unknown trader policy owner".into());}
        self.trade_rules.insert(id,policy);Ok(())
    }
    /// Imported holders may not fall back to synthetic preview prices.
    pub fn require_authored_trade(&mut self,trader:Id)->Result<(),String>{
        if !self.holder(trader).is_some_and(|h|h.kind==HolderKind::Trader){return Err("unknown trader".into());}
        self.authored_trade.insert(trader);Ok(())
    }
    pub fn quote_for(&self,id:Id,trader:Id,buy:bool)->Option<u64>{self.quote_for_with_relation(id,trader,buy,None)}
    pub fn quote_for_with_relation(&self,id:Id,trader:Id,buy:bool,relation:Option<retail::TradeRelation>)->Option<u64>{
        self.holder(trader).filter(|h|h.kind==HolderKind::Trader)?;
        let item=self.item(id)?;if item.owner!=(if buy{Owner::Trader(trader)}else{Owner::Player}){return None;}let base=self.definition(&item.section)?.price?;
        if !buy&&self.trade_min_condition.get(&trader).is_some_and(|min|self.equipment_state(id).is_some_and(|state|state.condition<*min)){return None;}
        if self.authored_trade.contains(&trader){
            if self.requires_state_price(id){return None;}
            return self.trade_rules.get(&trader)?.quote_with_relation(&item.section,base,buy,relation);
        }
        if let Some(policy)=self.trade_rules.get(&trader){policy.quote_with_relation(&item.section,base,buy,relation)}else{self.quote(id,buy)}
    }
    pub fn definitions(&self)->impl Iterator<Item=&ItemDef>{self.definitions.values()}
    pub fn items(&self)->impl Iterator<Item=&Item>{self.items.values()}
    pub fn holders(&self)->impl Iterator<Item=&Holder>{self.holders.values()}
    pub fn item(&self,id:Id)->Option<&Item>{self.items.get(&id)}
    pub fn definition(&self,section:&str)->Option<&ItemDef>{self.definitions.get(section)}
    pub fn set_description(&mut self,section:&str,description:&str){if self.definitions.contains_key(section)&&description.len()<=4096{self.descriptions.insert(section.to_owned(),description.to_owned());}}
    pub fn description(&self,section:&str)->Option<&str>{self.descriptions.get(section).map(String::as_str)}
    pub fn holder(&self,id:Id)->Option<&Holder>{self.holders.get(&id)}
    pub fn update_holder_position(&mut self,id:Id,position:[f32;3])->Result<(),String>{
        if !finite(position){return Err("invalid holder position".into());}
        self.holders.get_mut(&id).ok_or("unknown holder")?.position=position;Ok(())
    }
    pub fn equipped(&self)->impl Iterator<Item=(u16,Id)>+'_ {self.equipped.iter().map(|(s,i)|(*s,*i))}
    pub fn money(&self)->u64{self.money}
    pub fn capacity(&self)->u64{self.capacity}
    pub fn mass(&self,owner:Owner)->u64{self.items.values().filter(|i|i.owner==owner).map(|i|u64::from(self.item_mass(i.id).expect("validated item definition and modification state"))).sum()}
    pub fn count(&self,section:&str)->usize{self.items.values().filter(|i|i.owner==Owner::Player&&i.section==section).count()}
    fn check_room(&self,owner:Owner,grams:u64)->Result<(),String>{
        let limit=match owner{
            Owner::Ground=>return Ok(()),
            Owner::Consumed=>return Err("consumed item cannot be inserted".into()),
            Owner::Player=>self.capacity,
            Owner::Container(id)=>self.holders.get(&id).filter(|h|h.kind==HolderKind::Container).ok_or("unknown container")?.capacity,
            Owner::Trader(id)=>self.holders.get(&id).filter(|h|h.kind==HolderKind::Trader).ok_or("unknown trader")?.capacity,
        };
        if self.mass(owner).checked_add(grams).ok_or("mass overflow")?>limit{return Err("inventory capacity exceeded".into());}Ok(())
    }
    fn check_access(&self,owner:Owner,position:[f32;3],observer:[f32;3])->Result<(),String>{
        let location=match owner{Owner::Player=>return Ok(()),Owner::Consumed=>return Err("item has been consumed".into()),Owner::Ground=>position,Owner::Container(id)|Owner::Trader(id)=>self.holders.get(&id).ok_or("unknown holder")?.position};
        if !nearby(location,observer){return Err("item or holder is out of reach".into());}Ok(())
    }
    fn move_item(&mut self,id:Id,from:Owner,to:Owner,observer:[f32;3])->Result<(),String>{
        if from==to||!finite(observer)||self.events.len()>=MAX_EVENTS{return Err("invalid transfer or event queue full".into());}
        let item=self.items.get(&id).ok_or("unknown item")?;
        if item.owner!=from{return Err("item owner changed".into());}
        self.check_access(from,item.position,observer)?;
        self.check_access(to,observer,observer)?;
        self.check_room(to,u64::from(self.item_mass(id).ok_or("invalid item mass")?))?;
        let section=item.section.clone();
        let item=self.items.get_mut(&id).unwrap();item.owner=to;
        if to==Owner::Ground{item.position=observer;}
        if from==Owner::Player{self.equipped.retain(|_,v|*v!=id);}
        self.events.push_back(Change{id,section,from,to});Ok(())
    }
    pub fn pickup(&mut self,id:Id,observer:[f32;3])->Result<(),String>{self.move_item(id,Owner::Ground,Owner::Player,observer)}
    pub fn drop_item(&mut self,id:Id,observer:[f32;3])->Result<(),String>{self.move_item(id,Owner::Player,Owner::Ground,observer)}
    pub fn take(&mut self,id:Id,holder:Id,observer:[f32;3])->Result<(),String>{self.move_item(id,Owner::Container(holder),Owner::Player,observer)}
    pub fn store(&mut self,id:Id,holder:Id,observer:[f32;3])->Result<(),String>{self.move_item(id,Owner::Player,Owner::Container(holder),observer)}
    pub fn equip(&mut self,id:Id,slot:u16)->Result<(),String>{
        let item=self.items.get(&id).ok_or("unknown item")?;
        if item.owner!=Owner::Player||!self.definitions[&item.section].slots.contains(&slot){return Err("item cannot occupy this slot".into());}
        if self.equipped.get(&slot).is_some_and(|&other|other!=id){return Err("slot occupied".into());}
        self.equipped.retain(|_,v|*v!=id);self.equipped.insert(slot,id);Ok(())
    }
    /// Swap a valid player-owned item into a slot; the previous item stays in the bag.
    pub fn equip_replace(&mut self,id:Id,slot:u16)->Result<(),String>{
        let item=self.items.get(&id).ok_or("unknown item")?;
        if item.owner!=Owner::Player||!self.definitions[&item.section].slots.contains(&slot){return Err("item cannot occupy this slot".into());}
        self.equipped.retain(|_,v|*v!=id);self.equipped.insert(slot,id);Ok(())
    }
    pub fn unequip(&mut self,slot:u16)->bool{self.equipped.remove(&slot).is_some()}
    pub fn quote(&self,id:Id,buy:bool)->Option<u64>{let item=self.item(id)?;if item.owner==Owner::Consumed{return None;}let base=u64::from(self.definition(&item.section)?.price?);if base==0{return None;}Some(if buy{base}else{(base/2).max(1)})}
    /// Revalidate the actual holder quote before transferring item and balances.
    pub fn trade(&mut self,id:Id,trader:Id,buy:bool,observer:[f32;3])->Result<u64,String>{
        self.trade_with_relation(id,trader,buy,observer,None,None)
    }
    pub fn trade_with_relation(&mut self,id:Id,trader:Id,buy:bool,observer:[f32;3],relation:Option<retail::TradeRelation>,expected_price:Option<u64>)->Result<u64,String>{
        let item=self.items.get(&id).ok_or("unknown item")?;
        let h=self.holders.get(&trader).filter(|h|h.kind==HolderKind::Trader).ok_or("unknown trader")?;
        let _=item;
        let price=self.quote_for_with_relation(id,trader,buy,relation).ok_or("item not accepted by trader or has no positive cost")?;
        if expected_price.is_some_and(|v|v!=price){return Err("trade price changed".into());}
        let (from,to,player_money,trader_money)=if buy{
            (Owner::Trader(trader),Owner::Player,self.money.checked_sub(price).ok_or("insufficient player funds")?,h.money.checked_add(price).ok_or("trader balance overflow")?)
        }else{
            (Owner::Player,Owner::Trader(trader),self.money.checked_add(price).ok_or("player balance overflow")?,h.money.checked_sub(price).ok_or("insufficient trader funds")?)
        };
        if player_money>1_000_000_000||trader_money>1_000_000_000{return Err("balance exceeds preview limit".into());}
        self.move_item(id,from,to,observer)?;
        self.money=player_money;self.holders.get_mut(&trader).unwrap().money=trader_money;Ok(price)
    }
    pub fn exchange(&mut self,id:Id,holder:Id,incoming:bool,observer:[f32;3])->Result<Option<u64>,String>{
        match self.holder(holder).ok_or("unknown holder")?.kind{
            HolderKind::Container=>{if incoming{self.take(id,holder,observer)?;}else{self.store(id,holder,observer)?;}Ok(None)},
            HolderKind::Trader=>self.trade(id,holder,incoming,observer).map(Some),
        }
    }
    pub fn drain(&mut self)->Vec<Change>{self.events.drain(..).collect()}
}
/// Normalised in-game health and stamina, independent from real-world measurements.
#[derive(Clone,Copy,Debug)]
pub struct Vitals{health:f32,stamina:f32,radiation:f32}
impl Default for Vitals{fn default()->Self{Self{health:1.,stamina:1.,radiation:0.}}}
impl Vitals{
    pub fn health(&self)->f32{self.health}
    pub fn stamina(&self)->f32{self.stamina}
    pub fn radiation(&self)->f32{self.radiation}
    pub fn set_radiation(&mut self,value:f32)->Result<(),String>{
        if !value.is_finite(){return Err("invalid radiation".into());}
        self.radiation=value.clamp(0.,1.);Ok(())
    }
    fn apply_effect(&mut self,effect:profile::UseEffect)->Result<(),String>{
        if !effect.valid()||self.health<=0.{return Err("item cannot be used".into());}
        let health=(self.health+effect.health).clamp(0.,1.);
        let stamina=(self.stamina+effect.stamina).clamp(0.,1.);
        let radiation=(self.radiation+effect.radiation).clamp(0.,1.);
        if (health,stamina,radiation)==(self.health,self.stamina,self.radiation){return Err("item has no applicable effect".into());}
        self.health=health;self.stamina=stamina;self.radiation=radiation;Ok(())
    }
    pub fn set_health(&mut self,value:f32)->Result<(),String>{if !value.is_finite(){return Err("invalid health".into());}self.health=value.clamp(0.,1.);Ok(())}
    pub fn change_power(&mut self,delta:f32){if delta.is_finite(){self.stamina=(self.stamina+delta).clamp(0.,1.);}}
    pub fn jump_with_cost(&mut self,cost:f32)->bool{if self.health<=0.||!cost.is_finite()||cost<0.||self.stamina<cost{return false;}self.change_power(-cost);true}
    pub fn can_sprint(&self)->bool{self.health>0.&&self.stamina>0.08}
    pub fn jump(&mut self)->bool{if self.health<=0.||self.stamina<0.15{return false;}self.stamina=(self.stamina-0.15).max(0.);true}
    pub fn step(&mut self,dt:f32,sprinting:bool){
        if !dt.is_finite()||dt<0.{return;}
        self.stamina=(self.stamina+dt.min(0.25)*if sprinting{-0.12}else{0.10}).clamp(0.,1.);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn sample()->Inventory{
        let mut i=Inventory::new(2000,100).unwrap();
        i.define(ItemDef{section:"sample".into(),name:"Sample".into(),grams:1000,price:Some(40),slots:vec![2],visual:None}).unwrap();
        for (id,kind) in [(10,HolderKind::Container),(11,HolderKind::Trader)]{i.add_holder(Holder{id,name:"holder".into(),kind,position:[0.;3],capacity:5000,money:100}).unwrap();}
        for (id,owner) in [(1,Owner::Ground),(2,Owner::Container(10)),(3,Owner::Trader(11)),(4,Owner::Ground)]{i.insert(Item{id,section:"sample".into(),owner,position:[0.;3]}).unwrap();}
        i
    }
    #[test]fn changed_relation_quote_does_not_transfer(){
        use retail::{TradePolicy,Factors,TradeRelation};
        let mut i=sample();i.require_authored_trade(11).unwrap();
        i.install_trade_policy(11,TradePolicy{merchant_buy:Factors::new(0.25,0.75).unwrap(),merchant_sell:Factors::new(2.,1.).unwrap(),buy_overrides:Default::default(),sell_overrides:Default::default()}).unwrap();
        let price=i.quote_for_with_relation(3,11,true,TradeRelation::from_basis_points(10_000)).unwrap();
        assert!(i.trade_with_relation(3,11,true,[0.;3],TradeRelation::from_basis_points(0),Some(price)).is_err());
        assert_eq!(i.money(),100);assert_eq!(i.item(3).unwrap().owner,Owner::Trader(11));
    }
    #[test]fn authored_trade_transaction_and_equip_replacement(){
        use retail::{TradePolicy,Factors};
        let mut i=sample();
        i.install_trade_policy(11,TradePolicy{merchant_buy:Factors::parse("0.5").unwrap(),merchant_sell:Factors::parse("1.5").unwrap(),buy_overrides:BTreeMap::new(),sell_overrides:BTreeMap::new()}).unwrap();
        assert_eq!(i.trade(3,11,true,[0.;3]).unwrap(),60);
        assert_eq!(i.money(),40);
        i.pickup(1,[0.;3]).unwrap();i.equip(3,2).unwrap();i.equip_replace(1,2).unwrap();
        assert_eq!(i.equipped().collect::<Vec<_>>(),vec![(2,1)]);
        assert_eq!(i.item(3).unwrap().owner,Owner::Player);
        assert_eq!(i.trade(3,11,false,[0.;3]).unwrap(),20);assert_eq!(i.money(),60);
        let mut blocked=BTreeMap::new();blocked.insert("sample".into(),None);
        i.install_trade_policy(11,TradePolicy{merchant_buy:Factors::parse("0.5").unwrap(),merchant_sell:Factors::parse("1.5").unwrap(),buy_overrides:BTreeMap::new(),sell_overrides:blocked}).unwrap();
        assert!(i.trade(3,11,true,[0.;3]).is_err());assert_eq!(i.money(),60);
    }
    #[test]fn exchange_preserves_ownership_and_funds_on_failure(){let mut i=sample();assert!(i.exchange(3,10,true,[0.;3]).is_err());assert!(i.exchange(3,11,true,[99.,0.,0.]).is_err());assert_eq!(i.money(),100);assert_eq!(i.item(3).unwrap().owner,Owner::Trader(11));assert_eq!(i.exchange(3,11,true,[0.;3]).unwrap(),Some(40));assert!(i.exchange(3,11,true,[0.;3]).is_err());assert_eq!(i.money(),60);}
    #[test]fn exchange_container_clears_equipment(){let mut i=sample();i.pickup(1,[0.;3]).unwrap();i.equip(1,2).unwrap();i.exchange(1,10,false,[0.;3]).unwrap();assert_eq!(i.equipped().count(),0);assert_eq!(i.exchange(1,10,true,[0.;3]).unwrap(),None);assert_eq!(i.money(),100);}
    #[test]fn no_duplicate_pickup(){let mut i=sample();i.pickup(1,[0.;3]).unwrap();assert!(i.pickup(1,[0.;3]).is_err());assert_eq!(i.count("sample"),1);}
    #[test]fn capacity_atomic(){let mut i=sample();i.pickup(1,[0.;3]).unwrap();i.take(2,10,[0.;3]).unwrap();assert!(i.pickup(4,[0.;3]).is_err());assert_eq!(i.item(4).unwrap().owner,Owner::Ground);}
    #[test]fn equipment_cleared_on_drop(){let mut i=sample();i.pickup(1,[0.;3]).unwrap();i.equip(1,2).unwrap();i.drop_item(1,[1.,0.,0.]).unwrap();assert_eq!(i.equipped().count(),0);assert_eq!(i.item(1).unwrap().position,[1.,0.,0.]);}
    #[test]fn invalid_slot(){let mut i=sample();i.pickup(1,[0.;3]).unwrap();assert!(i.equip(1,3).is_err());}
    #[test]fn container_roundtrip(){let mut i=sample();i.take(2,10,[0.;3]).unwrap();i.store(2,10,[0.;3]).unwrap();assert_eq!(i.mass(Owner::Container(10)),1000);}
    #[test]fn distance_check(){let mut i=sample();assert!(i.pickup(1,[50.,0.,0.]).is_err());assert!(i.take(2,10,[50.,0.,0.]).is_err());}
    #[test]fn moved_holder_out_of_reach(){let mut i=sample();i.update_holder_position(11,[20.,0.,0.]).unwrap();assert!(i.trade(3,11,true,[0.;3]).is_err());assert_eq!(i.money(),100);assert!(i.trade(3,11,true,[20.,0.,0.]).is_ok());}
    #[test]fn trade_conserves_money(){let mut i=sample();i.trade(3,11,true,[0.;3]).unwrap();assert_eq!(i.money(),60);i.trade(3,11,false,[0.;3]).unwrap();assert_eq!(i.money()+i.holder(11).unwrap().money,200);}
    #[test]fn trade_capacity_atomic(){let mut i=sample();i.pickup(1,[0.;3]).unwrap();i.pickup(4,[0.;3]).unwrap();assert!(i.trade(3,11,true,[0.;3]).is_err());assert_eq!(i.money(),100);assert_eq!(i.item(3).unwrap().owner,Owner::Trader(11));}
    #[test]fn cannot_bypass_trade(){let mut i=sample();assert!(i.take(3,11,[0.;3]).is_err());}
    #[test]fn stamina_bounds(){let mut v=Vitals::default();for _ in 0..100{v.step(0.25,true);}assert!(!v.can_sprint());for _ in 0..100{v.step(0.25,false);}assert_eq!(v.stamina(),1.);assert!(v.jump());assert!(v.stamina()<1.);}
    #[test]fn health_validation(){let mut v=Vitals::default();assert!(v.set_health(f32::NAN).is_err());v.set_health(-1.).unwrap();assert_eq!(v.health(),0.);assert!(!v.can_sprint());}
}


#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InventorySave{
    pub items:Vec<Item>,pub equipped:Vec<(u16,Id)>,pub money:u64,pub balances:Vec<(Id,u64)>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub equipment_states:Vec<(Id,maintenance::EquipmentState)>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub remaining_uses:Vec<(Id,u16)>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub installed_upgrades:Vec<(Id,Vec<String>)>,
}
impl InventorySave{
    /// Bounds and identity checks independent of mounted definitions.
    pub fn validate_metadata(&self)->Result<(),String>{
        if self.items.len()>MAX_ITEMS||self.equipment_states.len()>self.items.len()||self.remaining_uses.len()>self.items.len()||self.installed_upgrades.len()>self.items.len(){return Err("inventory state exceeds limits".into());}
        if self.equipment_states.is_empty()&&self.remaining_uses.is_empty()&&self.installed_upgrades.is_empty(){return Ok(());}
        let ids=self.items.iter().filter(|i|i.owner!=Owner::Consumed).map(|i|i.id).collect::<std::collections::BTreeSet<_>>();
        let mut seen=std::collections::BTreeSet::new();
        if self.equipment_states.iter().any(|(id,state)|!seen.insert(*id)||!ids.contains(id)||!state.valid()){return Err("invalid equipment state metadata".into());}
        if self.remaining_uses.iter().any(|(id,n)|!seen.insert(*id)||!ids.contains(id)||!(1..=maintenance::MAX_PORTIONS).contains(n)){return Err("invalid consumable state metadata".into());}
        let mut modified=std::collections::BTreeSet::new();let mut count=0usize;
        for (id,nodes) in &self.installed_upgrades{
            if !ids.contains(id)||!modified.insert(*id)||nodes.is_empty()||nodes.len()>service::MAX_INSTALLED{return Err("invalid installed modification metadata".into());}
            let mut unique=std::collections::BTreeSet::new();
            if nodes.iter().any(|v|v.is_empty()||v.len()>256||!unique.insert(v)){return Err("invalid installed modification IDs".into());}
            count=count.saturating_add(nodes.len());
            if count>service::MAX_SAVED_MODIFICATIONS{return Err("installed modification metadata exceeds limits".into());}
        }
        Ok(())
    }
}
impl Inventory{
    pub fn snapshot(&self)->InventorySave{InventorySave{items:self.items.values().cloned().collect(),equipped:self.equipped().collect(),money:self.money,balances:self.holders.values().map(|h|(h.id,h.money)).collect(),equipment_states:self.equipment_states.iter().map(|(&id,&state)|(id,state)).collect(),remaining_uses:self.remaining_uses.iter().map(|(&id,&n)|(id,n)).collect(),installed_upgrades:self.installed_upgrades.iter().map(|(&id,nodes)|(id,nodes.clone())).collect()}}
    /// Restore only against this installation's original item IDs and definitions.
    pub fn restore(&mut self,s:&InventorySave)->Result<(),String>{
        if s.items.len()!=self.items.len()||s.balances.len()!=self.holders.len()||s.equipped.len()>32||s.money>1_000_000_000{return Err("inventory save identity or limits mismatch".into());}
        s.validate_metadata()?;
        let mut next=self.clone();next.items.clear();next.equipped.clear();next.events.clear();next.money=s.money;
        next.equipment_states.clear();next.remaining_uses.clear();next.installed_upgrades.clear();
        let saved_modifications:BTreeMap<Id,&[String]>=s.installed_upgrades.iter().map(|(id,nodes)|(*id,nodes.as_slice())).collect();
        let mut masses=BTreeMap::<(u8,u32),u64>::new();
        for item in &s.items{
            if !finite(item.position)||self.items.get(&item.id).is_none_or(|old|old.section!=item.section)||next.items.contains_key(&item.id){return Err("unknown, duplicate or invalid saved item".into());}
            let (key,limit)=match item.owner{
                Owner::Consumed=>{
                    if next.profile(&item.section).effect.is_none(){return Err("unsupported consumed item in save".into());}
                    ((4,0),u64::MAX)
                },
                Owner::Ground=>((0,0),u64::MAX),Owner::Player=>((1,0),next.capacity),
                Owner::Container(id)=>((2,id),next.holders.get(&id).filter(|h|h.kind==HolderKind::Container).ok_or("unknown saved container")?.capacity),
                Owner::Trader(id)=>((3,id),next.holders.get(&id).filter(|h|h.kind==HolderKind::Trader).ok_or("unknown saved trader")?.capacity),
            };
            let mass=masses.entry(key).or_default();
            let installed=saved_modifications.get(&item.id).copied().unwrap_or(&[]);
            if !installed.is_empty(){
                next.validate_installed(&item.section,installed)?;
                next.installed_upgrades.insert(item.id,installed.to_vec());
            }
            *mass=mass.checked_add(u64::from(next.mass_with_upgrades(&item.section,installed).ok_or("invalid saved item mass")?)).ok_or("mass overflow")?;
            if *mass>limit{return Err("saved owner capacity exceeded".into());}
            next.items.insert(item.id,item.clone());
        }
        for &(id,state) in &s.equipment_states{
            let item=next.item(id).ok_or("unknown saved equipment")?;
            // Legacy 0.84.0 tracked equipment solely because it had a slot.
            // Retain that saved metadata without enabling the removed rules.
            if item.owner==Owner::Consumed||next.profile(&item.section).effect.is_some()||
                (!next.maintenance.contains_key(&item.section)&&next.definition(&item.section).is_none_or(|d|d.slots.is_empty())){
                return Err("invalid saved equipment identity".into());
            }
            next.equipment_states.insert(id,state);
        }
        for &(id,uses) in &s.remaining_uses{
            let item=next.item(id).ok_or("unknown saved consumable")?;
            if item.owner==Owner::Consumed||next.profile(&item.section).effect.is_none()||uses>next.portions.get(&item.section).copied().unwrap_or(1){return Err("saved portions exceed profile limit".into());}
            next.remaining_uses.insert(id,uses);
        }
        let mut seen=std::collections::BTreeSet::new();
        for &(id,balance) in &s.balances{
            if !seen.insert(id)||balance>1_000_000_000{return Err("invalid holder balance".into());}
            next.holders.get_mut(&id).ok_or("unknown saved holder")?.money=balance;
        }
        let mut slots=std::collections::BTreeSet::new();let mut equipped=std::collections::BTreeSet::new();
        for &(slot,id) in &s.equipped{if !slots.insert(slot)||!equipped.insert(id){return Err("duplicate saved equipment".into());}next.equip(id,slot)?;}
        *self=next;Ok(())
    }
}
impl Vitals{
    pub fn restore(&mut self,health:f32,stamina:f32)->Result<(),String>{
        if !health.is_finite()||!stamina.is_finite()||!(0.0..=1.0).contains(&health)||!(0.0..=1.0).contains(&stamina){return Err("invalid saved vitals".into());}
        self.health=health;self.stamina=stamina;self.radiation=0.;Ok(())
    }
}
#[cfg(test)]
mod save_tests{
    use super::*;
    #[test]fn restores_inventory(){
        let mut i=Inventory::new(2000,5).unwrap();
        i.define(ItemDef{section:"a".into(),name:"a".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        i.insert(Item{id:1,section:"a".into(),owner:Owner::Ground,position:[0.;3]}).unwrap();
        let before=i.snapshot();i.pickup(1,[0.;3]).unwrap();let after=i.snapshot();i.restore(&before).unwrap();assert_eq!(i.count("a"),0);i.restore(&after).unwrap();assert_eq!(i.count("a"),1);
    }
    #[test]fn rejects_bad_snapshot(){let mut i=Inventory::new(2000,5).unwrap();let mut s=i.snapshot();s.money=u64::MAX;assert!(i.restore(&s).is_err());assert_eq!(i.money(),5);}
}

#[cfg(test)]
mod use_tests {
    use super::*;
    use profile::{Profile,UseEffect};
    fn fixture()->Inventory{
        let mut i=Inventory::new(1000,100).unwrap();
        for (section,effect) in [("supply",true),("other",false)]{
            i.define(ItemDef{section:section.into(),name:section.into(),grams:100,price:Some(10),slots:vec![1],visual:None}).unwrap();
            if effect{i.set_profile(section,Profile{effect:Some(UseEffect{health:0.25,stamina:0.5,radiation:-0.2}),..Default::default()});}
        }
        i.insert(Item{id:1,section:"supply".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.insert(Item{id:2,section:"supply".into(),owner:Owner::Ground,position:[0.;3]}).unwrap();
        i.insert(Item{id:3,section:"other".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.add_holder(Holder{id:5,name:"Test".into(),kind:HolderKind::Trader,position:[0.;3],capacity:1000,money:100}).unwrap();
        i
    }
    #[test]fn use_changes_vitals_and_removes_one_instance(){
        let mut i=fixture();let mut v=Vitals::default();
        v.restore(0.5,0.2).unwrap();v.set_radiation(0.4).unwrap();i.equip(1,1).unwrap();
        i.use_item(1,&mut v).unwrap();
        assert_eq!(v.health(),0.75);assert!((v.stamina()-0.7).abs()<1e-6);assert!((v.radiation()-0.2).abs()<1e-6);
        assert_eq!(i.item(1).unwrap().owner,Owner::Consumed);
        assert_eq!(i.mass(Owner::Player),100);assert_eq!(i.equipped().count(),0);
        let events=i.drain();assert_eq!(events.len(),1);assert_eq!(events[0].to,Owner::Consumed);
        assert!(i.use_item(1,&mut v).is_err());assert!(i.pickup(1,[0.;3]).is_err());assert!(i.trade(1,5,false,[0.;3]).is_err());
    }
    #[test]fn rejected_use_preserves_owner_and_vitals(){
        let mut i=fixture();let mut v=Vitals::default();
        for id in [1,2,3,7]{assert!(i.use_item(id,&mut v).is_err());}
        assert_eq!(i.count("supply"),1);assert_eq!(v.health(),1.);assert_eq!(v.stamina(),1.);assert_eq!(v.radiation(),0.);
        assert!(i.drain().is_empty());
    }
    #[test]fn consumed_identity_survives_save_restore(){
        let mut i=fixture();let mut v=Vitals::default();v.set_health(0.25).unwrap();
        let initial=i.snapshot();i.use_item(1,&mut v).unwrap();let used=i.snapshot();
        i.restore(&initial).unwrap();assert_eq!(i.count("supply"),1);
        i.restore(&used).unwrap();assert_eq!(i.count("supply"),0);
        let mut corrupt=used;corrupt.items.iter_mut().find(|r|r.id==3).unwrap().owner=Owner::Consumed;
        assert!(i.restore(&corrupt).is_err());assert_eq!(i.item(3).unwrap().owner,Owner::Player);
    }
    #[test]fn trade_quote_is_bound_to_owner_and_direction(){
        let mut i=fixture();
        assert_eq!(i.quote_for(1,5,true),None);assert_eq!(i.quote_for(2,5,false),None);
        assert_eq!(i.quote_for(1,5,false),Some(5));
        i.trade(1,5,false,[0.;3]).unwrap();
        assert_eq!(i.quote_for(1,5,false),None);assert_eq!(i.quote_for(1,5,true),Some(10));
    }
}
