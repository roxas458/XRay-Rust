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
    records:BTreeMap<ObjectId,Record>,packets:BTreeMap<u16,ObjectId>,
    stories:BTreeMap<u32,ObjectId>,npcs:BTreeMap<u32,ObjectId>,bound:BTreeSet<ObjectId>,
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
            (id,Record{class:r.class,section:r.section,name:r.name,packet_id:(r.packet_id!=u16::MAX).then_some(r.packet_id),spawn_id:(r.spawn_id!=u16::MAX).then_some(r.spawn_id),authored_parent,origin:None})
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
            if self.records.len()>=MAX_RECORDS||self.records.contains_key(&id){return Err("generated object registry full or duplicate".into());}
            self.records.insert(id,Record{class:Class::Npc,section:section.to_owned(),name:String::new(),packet_id:None,spawn_id:None,authored_parent:Parent::Root,origin});
            id
        };
        self.npcs.insert(legacy,id);self.bound.insert(id);Ok(id)
    }
    /// Release only a generated binding; placed records are immutable.
    /// Caller must separately remove simulation, physics and script state.
    pub fn release_generated(&mut self,legacy:u32)->bool{
        let Some(id @ ObjectId::GeneratedNpc(_))=self.npc(legacy)else{return false;};
        self.npcs.remove(&legacy);self.bound.remove(&id);self.records.remove(&id);true
    }
    pub fn inventory_id(id:u32)->ObjectId{if (crate::inventory::GENERATED_BASE..crate::inventory::GENERATED_BASE+crate::inventory::GENERATED_LIMIT).contains(&id){ObjectId::GeneratedItem(id)}else{ObjectId::Placed(id)}}
    /// Register the deterministic initial supply roster before gameplay.
    pub fn register_supplies(&mut self,inventory:&Inventory)->Result<(),String>{
        for (id,owner) in inventory.generated_supplies(){
            let item=inventory.item(id).ok_or("missing initial supply")?;
            let key=Self::inventory_id(id);
            let parent=match owner{Owner::Player=>inventory.actor_object().map(ObjectId::Placed).filter(|id|self.record(*id).is_some_and(|r|r.class==Class::Actor&&r.authored_parent==Parent::Root)),Owner::Container(id)|Owner::Trader(id)=>Some(ObjectId::Placed(id)),Owner::Ground=>None};
            let parent=parent.filter(|p|self.records.contains_key(p)).ok_or("missing supply origin")?;
            if self.records.contains_key(&key)||self.records.len()>=MAX_RECORDS{return Err("duplicate or excessive supply record".into());}
            self.records.insert(key,Record{class:Class::Item,section:item.section.clone(),name:item.section.clone(),packet_id:None,spawn_id:None,authored_parent:Parent::Attached(parent),origin:Some(parent)});
        }Ok(())
    }
    pub fn validate_inventory(&self,inventory:&Inventory)->Result<(),String>{
        if let Some(actor)=inventory.actor_object(){if self.unique_root_actor()!=Some(ObjectId::Placed(actor)){return Err("inventory actor differs from spawn registry".into());}}
        for h in inventory.holders(){
            let class=match h.kind{HolderKind::Container=>Class::Container,HolderKind::Trader=>Class::Trader};
            if !self.record(ObjectId::Placed(h.id)).is_some_and(|r|r.class==class&&r.authored_parent==Parent::Root){return Err(format!("holder {} differs from spawn registry",h.id));}
        }
        for item in inventory.items(){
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
