//! Level-local canonical object identities, distinct from legacy preview IDs.
//! Authored attachment metadata is immutable. Actual item ownership belongs
//! to Inventory; A-Life remains authoritative for simulated NPC state.
use std::collections::{BTreeMap,BTreeSet};
use crate::inventory::{Inventory,HolderKind,Owner};

pub const MAX_RECORDS:usize=100_000;
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub enum ObjectId{Placed(u32),GeneratedNpc(u32),GeneratedItem(u32)}
impl ObjectId{
    pub fn encoded(self)->u64{match self{Self::Placed(i)=>u64::from(i),Self::GeneratedNpc(i)=>(1u64<<32)|u64::from(i),Self::GeneratedItem(i)=>(2u64<<32)|u64::from(i)}}
    pub fn decode(v:u64)->Option<Self>{match v>>32{0=>Some(Self::Placed(v as u32)),1=>Some(Self::GeneratedNpc(v as u32)),2=>Some(Self::GeneratedItem(v as u32)),_=>None}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Class{Actor,Npc,Trader,Container,Squad,Item,Other}
impl Class{
    pub fn name(self)->&'static str{match self{Self::Actor=>"actor",Self::Npc=>"npc",Self::Trader=>"trader",Self::Container=>"container",Self::Squad=>"squad",Self::Item=>"item",Self::Other=>"other"}}
}
#[derive(Clone,Debug)]
pub struct SpawnRow{
    pub index:u32,pub packet_id:u16,pub spawn_id:u16,pub parent_packet:Option<u16>,pub story_id:Option<u32>,
    pub section:String,pub name:String,pub class:Class,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Parent{Root,Attached(ObjectId),Unresolved}
#[derive(Clone,Debug)]
pub struct Record{
    pub class:Class,pub section:String,pub name:String,pub packet_id:Option<u16>,
    pub spawn_id:Option<u16>,pub authored_parent:Parent,pub origin:Option<ObjectId>,
}
#[derive(Clone,Debug,Default)]
pub struct Catalog{
    retired:BTreeSet<ObjectId>,
    records:BTreeMap<ObjectId,Record>,packets:BTreeMap<u16,ObjectId>,
    stories:BTreeMap<u32,ObjectId>,npcs:BTreeMap<u32,ObjectId>,bound:BTreeSet<ObjectId>,
}
/// The server-side factory builds records in one canonical namespace. The
/// authored class comes from the decoded spawn packet, not an inferred name.
/// Dynamic objects share this metadata; physics and A-Life own mutable motion.
struct ObjectFactory;
impl ObjectFactory{
    fn placed(row:SpawnRow,parent:Parent)->Record{
        Record{class:row.class,section:row.section,name:row.name,packet_id:(row.packet_id!=u16::MAX).then_some(row.packet_id),spawn_id:(row.spawn_id!=u16::MAX).then_some(row.spawn_id),authored_parent:parent,origin:None}
    }
    fn generated(class:Class,section:&str,parent:Parent,origin:Option<ObjectId>)->Result<Record,String>{
        if !matches!(class,Class::Npc|Class::Item)||section.is_empty()||section.len()>1024{return Err("invalid dynamic entity definition".into());}
        Ok(Record{class,section:section.to_owned(),name:if class==Class::Item{section.to_owned()}else{String::new()},packet_id:None,spawn_id:None,authored_parent:parent,origin})
    }
}
fn unique<K:Ord+Copy>(rows:impl IntoIterator<Item=(K,ObjectId)>)->BTreeMap<K,ObjectId>{
    let mut result=BTreeMap::new();let mut ambiguous=BTreeSet::new();
    for (key,id) in rows{
        if ambiguous.contains(&key){continue;}
        if result.insert(key,id).is_some(){result.remove(&key);ambiguous.insert(key);}
    }result
}
impl Catalog{
    pub fn from_rows(rows:impl IntoIterator<Item=SpawnRow>)->Result<Self,String>{
        let mut source=BTreeMap::new();
        for row in rows{
            if source.len()>=MAX_RECORDS||row.section.len()>1024||row.name.len()>4096||source.contains_key(&row.index){return Err("invalid or duplicate spawn catalog row".into());}
            source.insert(row.index,row);
        }
        let packets=unique(source.values().filter(|r|r.packet_id!=u16::MAX).map(|r|(r.packet_id,ObjectId::Placed(r.index))));
        let stories=unique(source.values().filter_map(|r|r.story_id.filter(|v|*v!=u32::MAX).map(|v|(v,ObjectId::Placed(r.index)))));
        let mut parents=BTreeMap::new();
        for (&i,r) in &source{
            let parent=match r.parent_packet{None=>Parent::Root,Some(p)=>packets.get(&p).copied().map(Parent::Attached).unwrap_or(Parent::Unresolved)};
            parents.insert(ObjectId::Placed(i),parent);
        }
        // Iterative validation: reject self-links, cycles and chains ending
        // in an unresolved attachment. No recursion on hostile spawn data.
        let mut valid=BTreeMap::<ObjectId,bool>::new();
        for &start in parents.keys(){
            if valid.contains_key(&start){continue;}
            let mut path=Vec::new();let mut seen=BTreeSet::new();let mut at=start;
            let good=loop{
                if let Some(&v)=valid.get(&at){break v;}
                if !seen.insert(at){break false;}
                path.push(at);
                match parents.get(&at){Some(Parent::Root)=>break true,Some(Parent::Attached(p))=>at=*p,_=>break false}
            };
            for id in path{valid.insert(id,good);}
        }
        let records=source.into_iter().map(|(i,r)|{
            let id=ObjectId::Placed(i);
            let authored_parent=if valid.get(&id)==Some(&true){parents[&id]}else{Parent::Unresolved};
            (id,ObjectFactory::placed(r,authored_parent))
        }).collect();
        Ok(Self{records,packets,stories,..Default::default()})
    }
    pub fn len(&self)->usize{self.records.len()}
    pub fn is_empty(&self)->bool{self.records.is_empty()}
    pub fn npc_count(&self)->usize{self.npcs.len()}
    pub fn unresolved_parents(&self)->usize{self.records.values().filter(|r|r.authored_parent==Parent::Unresolved).count()}
    pub fn record(&self,id:ObjectId)->Option<&Record>{self.records.get(&id)}
    pub fn packet(&self,id:u16)->Option<ObjectId>{self.packets.get(&id).copied()}
    /// Identify a unique authored root actor independently of packet aliases.
    pub fn unique_root_actor(&self)->Option<ObjectId>{
        let mut rows=self.records.iter().filter(|(id,r)|matches!(id,ObjectId::Placed(_))&&r.class==Class::Actor&&r.authored_parent==Parent::Root).map(|(id,_)|*id);
        let id=rows.next()?;if rows.next().is_some(){None}else{Some(id)}
    }
    pub fn story(&self,id:u32)->Option<ObjectId>{self.stories.get(&id).copied()}
    pub fn npc(&self,id:u32)->Option<ObjectId>{self.npcs.get(&id).copied()}
    pub fn parent(&self,id:ObjectId)->Option<Parent>{self.record(id).map(|r|r.authored_parent)}
    /// Bind an imported actor to the placed record. A generated actor has
    /// its own identity and may retain a squad source (not an attachment).
    pub fn bind_npc(&mut self,legacy:u32,section:&str,placed:Option<u32>,squad:Option<u32>)->Result<ObjectId,String>{
        if self.npcs.contains_key(&legacy)||section.is_empty()||section.len()>1024||placed.is_some()&&squad.is_some(){return Err("invalid or duplicate NPC binding".into());}
        let id=if let Some(index)=placed{
            let id=ObjectId::Placed(index);
            if !self.record(id).is_some_and(|r|matches!(r.class,Class::Npc|Class::Trader)&&r.section==section&&r.authored_parent==Parent::Root)||self.bound.contains(&id){return Err("placed NPC identity mismatch".into());}
            id
        }else{
            let origin=squad.map(ObjectId::Placed);
            if origin.is_some_and(|id|!self.record(id).is_some_and(|r|r.class==Class::Squad)){return Err("invalid generated squad origin".into());}
            let id=ObjectId::GeneratedNpc(legacy);
            if self.records.len().saturating_add(self.retired.len())>=MAX_RECORDS||self.records.contains_key(&id)||self.retired.contains(&id){return Err("generated object registry full, duplicate or retired ID".into());}
            self.records.insert(id,ObjectFactory::generated(Class::Npc,section,Parent::Root,origin)?);
            id
        };
        self.npcs.insert(legacy,id);self.bound.insert(id);Ok(id)
    }
    /// Release the runtime binding after simulation has unregistered an NPC.
    /// Placed metadata remains readable. Generated IDs are retired for this
    /// session so a stale handle cannot resolve to another generated entity.
    pub fn unregister_npc(&mut self,legacy:u32)->bool{
        let Some(id)=self.npc(legacy)else{return false;};
        if matches!(id,ObjectId::GeneratedNpc(_)){
            if self.records.values().any(|r|r.authored_parent==Parent::Attached(id)||r.origin==Some(id)){return false;}
            self.records.remove(&id);self.retired.insert(id);
        }
        self.npcs.remove(&legacy);self.bound.remove(&id);true
    }
    pub fn release_generated(&mut self,legacy:u32)->bool{
        if !matches!(self.npc(legacy),Some(ObjectId::GeneratedNpc(_))){return false;}
        self.unregister_npc(legacy)
    }
    pub fn retired_count(&self)->usize{self.retired.len()}
    pub fn authored_children(&self,parent:ObjectId)->impl Iterator<Item=ObjectId>+'_{
        self.records.iter().filter(move |(_,r)|r.authored_parent==Parent::Attached(parent)).map(|(&id,_)|id)
    }
    pub fn inventory_id(id:u32)->ObjectId{if (crate::inventory::GENERATED_BASE..crate::inventory::GENERATED_BASE+crate::inventory::GENERATED_LIMIT).contains(&id){ObjectId::GeneratedItem(id)}else{ObjectId::Placed(id)}}
    /// Register all deterministic initial supplies transactionally. Any
    /// invalid reference rejects the entire batch, leaving the catalog intact.
    pub fn register_supplies(&mut self,inventory:&Inventory)->Result<(),String>{
        let mut pending=BTreeMap::new();
        for (id,owner) in inventory.generated_supplies(){
            let item=inventory.item(id).ok_or("missing initial supply")?;
            let key=Self::inventory_id(id);
            let parent=self.owner_parent(owner,inventory.actor_object())?;
            let Parent::Attached(parent)=parent else{return Err("missing supply origin".into());};
            if self.records.contains_key(&key)||self.retired.contains(&key)||pending.contains_key(&key)||self.records.len().saturating_add(self.retired.len()).saturating_add(pending.len())>=MAX_RECORDS{return Err("duplicate or excessive supply record".into());}
            pending.insert(key,ObjectFactory::generated(Class::Item,&item.section,Parent::Attached(parent),Some(parent))?);
        }
        self.records.extend(pending);Ok(())
    }
    /// Resolve mutable inventory ownership against canonical server objects.
    /// This does not rewrite the immutable parent/origin from all.spawn.
    pub fn owner_parent(&self,owner:Owner,actor:Option<u32>)->Result<Parent,String>{
        let (id,class)=match owner{
            Owner::Ground=>return Ok(Parent::Root),
            Owner::Consumed=>return Err("consumed item has no runtime parent".into()),
            Owner::Player=>(ObjectId::Placed(actor.ok_or("missing inventory actor")?),Class::Actor),
            Owner::Container(id)=>(ObjectId::Placed(id),Class::Container),
            Owner::Trader(id)=>(ObjectId::Placed(id),Class::Trader),
        };
        if !self.record(id).is_some_and(|r|r.class==class&&r.authored_parent==Parent::Root){return Err("invalid inventory owner identity".into());}
        if class==Class::Actor&&self.unique_root_actor()!=Some(id){return Err("ambiguous inventory actor".into());}
        Ok(Parent::Attached(id))
    }
    pub fn inventory_parent(&self,inventory:&Inventory,id:u32)->Result<Parent,String>{
        let item=inventory.item(id).ok_or("unknown inventory item")?;
        if !self.record(Self::inventory_id(id)).is_some_and(|r|r.class==Class::Item&&r.section==item.section){return Err("inventory item differs from server record".into());}
        self.owner_parent(item.owner,inventory.actor_object())
    }
    pub fn validate_inventory(&self,inventory:&Inventory)->Result<(),String>{
        if let Some(actor)=inventory.actor_object(){if self.unique_root_actor()!=Some(ObjectId::Placed(actor)){return Err("inventory actor differs from spawn registry".into());}}
        for h in inventory.holders(){
            let class=match h.kind{HolderKind::Container=>Class::Container,HolderKind::Trader=>Class::Trader};
            if !self.record(ObjectId::Placed(h.id)).is_some_and(|r|r.class==class&&r.authored_parent==Parent::Root){return Err(format!("holder {} differs from spawn registry",h.id));}
        }
        let actor=self.unique_root_actor();
        for item in inventory.items(){
            if item.owner==Owner::Player&&actor.is_some()&&inventory.actor_object().map(ObjectId::Placed)!=actor{return Err("player inventory has no matching authored actor".into());}
            if !self.record(Self::inventory_id(item.id)).is_some_and(|r|r.class==Class::Item&&r.section==item.section){return Err(format!("item {} differs from spawn registry",item.id));}
            let target=match item.owner{Owner::Container(id)=>Some((id,Class::Container)),Owner::Trader(id)=>Some((id,Class::Trader)),_=>None};
            if target.is_some_and(|(id,class)|!self.record(ObjectId::Placed(id)).is_some_and(|r|r.class==class)){return Err("inventory owner differs from spawn registry".into());}
        }Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn row(i:u32,packet:u16,parent:Option<u16>,class:Class)->SpawnRow{SpawnRow{index:i,packet_id:packet,spawn_id:0,parent_packet:parent,story_id:None,section:"test".into(),name:"test".into(),class}}
    #[test]fn root_actor_does_not_require_packet_identity(){
        let c=Catalog::from_rows([row(2,u16::MAX,None,Class::Actor),row(3,u16::MAX,None,Class::Npc)]).unwrap();assert_eq!(c.unique_root_actor(),Some(ObjectId::Placed(2)));assert_eq!(c.packet(u16::MAX),None);
        let c=Catalog::from_rows([row(2,7,None,Class::Actor),row(3,8,None,Class::Actor)]).unwrap();assert_eq!(c.unique_root_actor(),None);
    }
    #[test]fn identity_namespaces_and_binding(){
        let mut c=Catalog::from_rows([row(2,7,None,Class::Npc),row(3,8,None,Class::Squad)]).unwrap();
        assert_eq!(c.bind_npc(32,"test",Some(2),None).unwrap(),ObjectId::Placed(2));
        let g=c.bind_npc(49,"test",None,Some(3)).unwrap();assert_eq!(g,ObjectId::GeneratedNpc(49));
        assert_eq!(ObjectId::decode(g.encoded()),Some(g));assert_ne!(g.encoded(),ObjectId::Placed(49).encoded());
        assert_eq!(c.record(g).unwrap().origin,Some(ObjectId::Placed(3)));
        assert!(c.bind_npc(33,"test",Some(2),None).is_err());assert!(c.release_generated(49));assert!(c.record(g).is_none());assert!(!c.release_generated(32));
    }
    #[test]fn generated_ids_are_not_reused_after_release(){
        let mut c=Catalog::from_rows([row(0,1,None,Class::Npc)]).unwrap();
        c.bind_npc(12,"test",None,None).unwrap();assert!(c.unregister_npc(12));assert_eq!(c.retired_count(),1);
        assert!(c.bind_npc(12,"test",None,None).is_err());assert!(c.npc(12).is_none());
        c.bind_npc(16,"test",Some(0),None).unwrap();assert!(c.unregister_npc(16));assert!(c.record(ObjectId::Placed(0)).is_some());assert!(c.npc(16).is_none());
    }
    #[test]fn supply_batch_rejects_wrong_owner_atomically(){
        use crate::inventory::{Inventory,ItemDef,Holder,HolderKind};
        let mut c=Catalog::from_rows([row(0,1,None,Class::Actor),row(1,2,None,Class::Npc)]).unwrap();
        let mut i=Inventory::new(1000,0).unwrap();i.set_actor_object(0);
        i.define(ItemDef{section:"test".into(),name:"test".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        i.add_holder(Holder{id:1,name:"box".into(),kind:HolderKind::Container,position:[0.;3],capacity:1000,money:0}).unwrap();
        let good=i.insert_supply("test",Owner::Player,[0.;3]).unwrap();
        i.insert_supply("test",Owner::Container(1),[0.;3]).unwrap();
        assert!(c.register_supplies(&i).is_err());assert_eq!(c.len(),2);assert!(c.record(Catalog::inventory_id(good)).is_none());
    }
    #[test]fn live_parent_is_separate_from_authored_parent(){
        use crate::inventory::{Inventory,ItemDef};
        let mut c=Catalog::from_rows([row(0,1,None,Class::Actor)]).unwrap();let mut i=Inventory::new(1000,0).unwrap();
        i.set_actor_object(0);i.define(ItemDef{section:"test".into(),name:"test".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        let id=i.insert_supply("test",Owner::Player,[0.;3]).unwrap();c.register_supplies(&i).unwrap();
        let actor=ObjectId::Placed(0);let key=Catalog::inventory_id(id);
        assert_eq!(c.authored_children(actor).collect::<Vec<_>>(),vec![key]);assert_eq!(c.inventory_parent(&i,id).unwrap(),Parent::Attached(actor));
        i.drop_item(id,[0.;3]).unwrap();assert_eq!(c.inventory_parent(&i,id).unwrap(),Parent::Root);assert_eq!(c.parent(key),Some(Parent::Attached(actor)));
        i.pickup(id,[0.;3]).unwrap();assert_eq!(c.inventory_parent(&i,id).unwrap(),Parent::Attached(actor));
    }
    #[test]fn duplicate_packet_and_story_are_not_aliases(){
        let mut a=row(0,7,None,Class::Actor);a.story_id=Some(42);let mut b=row(1,7,None,Class::Npc);b.story_id=Some(42);
        let c=Catalog::from_rows([a,b,row(2,9,Some(7),Class::Item)]).unwrap();
        assert_eq!(c.packet(7),None);assert_eq!(c.story(42),None);assert_eq!(c.parent(ObjectId::Placed(2)),Some(Parent::Unresolved));
    }
    #[test]fn parent_chain_and_cycle(){
        let c=Catalog::from_rows([row(0,1,None,Class::Actor),row(1,2,Some(1),Class::Item),row(2,3,Some(4),Class::Item),row(3,4,Some(3),Class::Item),row(4,5,Some(3),Class::Item)]).unwrap();
        assert_eq!(c.parent(ObjectId::Placed(1)),Some(Parent::Attached(ObjectId::Placed(0))));assert_eq!(c.unresolved_parents(),3);
    }
    #[test]fn generated_supply_identity_survives_transfer_and_restore(){
        use crate::inventory::{Inventory,ItemDef,Owner};
        let mut c=Catalog::from_rows([row(0,1,None,Class::Actor)]).unwrap();
        let mut i=Inventory::new(1000,0).unwrap();
        i.set_actor_object(0);
        i.define(ItemDef{section:"test".into(),name:"test".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        let id=i.insert_supply("test",Owner::Player,[0.;3]).unwrap();
        c.register_supplies(&i).unwrap();let key=Catalog::inventory_id(id);
        assert_eq!(ObjectId::decode(key.encoded()),Some(key));
        assert_eq!(c.parent(key),Some(Parent::Attached(ObjectId::Placed(0))));
        let saved=i.snapshot();i.drop_item(id,[0.;3]).unwrap();assert!(c.validate_inventory(&i).is_ok());
        i.restore(&saved).unwrap();assert!(c.validate_inventory(&i).is_ok());
        assert_eq!(i.item(id).unwrap().owner,Owner::Player);
    }
    #[test]fn player_items_require_matching_actor_when_authored(){
        use crate::inventory::{Inventory,Item,ItemDef,Owner};
        let c=Catalog::from_rows([row(0,1,None,Class::Actor),row(1,2,None,Class::Item)]).unwrap();
        let mut i=Inventory::new(1000,0).unwrap();i.define(ItemDef{section:"test".into(),name:"test".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        i.insert(Item{id:1,section:"test".into(),owner:Owner::Ground,position:[0.;3]}).unwrap();
        i.pickup(1,[0.;3]).unwrap();assert!(c.validate_inventory(&i).is_err());
        i.set_actor_object(0);assert!(c.validate_inventory(&i).is_ok());
    }
    #[test]fn restored_inventory_is_checked_by_section(){
        use crate::inventory::{Inventory,Item,ItemDef,Owner};
        let c=Catalog::from_rows([row(0,1,None,Class::Item)]).unwrap();
        let mut i=Inventory::new(1000,0).unwrap();
        i.define(ItemDef{section:"test".into(),name:"test".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        i.insert(Item{id:0,section:"test".into(),owner:Owner::Ground,position:[0.;3]}).unwrap();
        i.pickup(0,[0.;3]).unwrap();let s=i.snapshot();i.drop_item(0,[0.;3]).unwrap();i.restore(&s).unwrap();
        assert!(c.validate_inventory(&i).is_ok());assert_eq!(i.item(0).unwrap().owner,Owner::Player);
        let other=Catalog::from_rows([row(0,1,None,Class::Npc)]).unwrap();assert!(other.validate_inventory(&i).is_err());
    }
}
