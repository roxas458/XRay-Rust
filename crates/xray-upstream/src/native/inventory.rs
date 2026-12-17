//! Read authored inventory objects and resolve their LTX sections. No asset modification.
use super::{Installation,err};
use std::collections::{BTreeMap,BTreeSet};
use xray_game::inventory::{Inventory,Item,ItemDef,Owner,Holder,HolderKind};
use xrf_spawn::{SpawnFile,AlifeClass};
use xrf_chunk::ChunkReader;
use xrf_ltx_project::{LtxProject,LtxProjectOptions};

pub struct InventoryReport{pub inventory:Inventory,pub skipped:usize,pub unresolved:usize,pub actor_position:Option<[f32;3]>}
fn grams(value:&str)->Option<u32>{
    let kg=value.trim().parse::<f64>().ok()?;
    if !kg.is_finite()||!(0.0..=1000.0).contains(&kg){return None;}Some((kg*1000.).round() as u32)
}
impl Installation{
    pub fn load_inventory(&self,level:&str)->Result<InventoryReport,String>{
        if level.is_empty()||level.len()>80||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid level name".into());}
        let bytes=self.read_all_spawn()?;
        let mut reader=ChunkReader::from_vec(bytes).map_err(err)?;
        let chunks=reader.read_children().map_err(err)?;
        let placed=SpawnFile::read_level_objects_from_chunks(&chunks,level).map_err(err)?;
        let objects=xray_game::objects::Catalog::from_rows(placed.objects.iter().enumerate().map(|(i,o)|{
            use xray_game::objects::{Class,SpawnRow};
            let h=&o.header;let class=match o.inherited.get_class(){
                AlifeClass::SeActor=>Class::Actor,AlifeClass::CseAlifeTrader=>Class::Trader,
                AlifeClass::SeStalker|AlifeClass::SeMonster=>Class::Npc,
                AlifeClass::SimSquadScripted=>Class::Squad,AlifeClass::CseAlifeInventoryBox=>Class::Container,
                c if c.is_inventory_item()=>Class::Item,_=>Class::Other,
            };
            SpawnRow{index:i as u32,packet_id:h.id,spawn_id:h.spawn_id,parent_packet:h.has_parent().then_some(h.parent_id),
                story_id:o.inherited.get_abstract().map(|a|a.story_id),section:h.section.clone(),name:h.name.clone(),class}
        }))?;
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=project.system_ltx().map_err(err)?;
        let get=|section:&str,key:&str|config.ltx.get_from(section,key);
        let capacity=get("inventory","max_weight").and_then(grams).filter(|&v|v>0).map(u64::from).unwrap_or(50_000);
        // Explicit preview balances/capacity; not imported savegame wealth or retail trade rules.
        let mut inventory=Inventory::new(capacity,5000)?;
        use xray_game::objects::{ObjectId,Parent};
        let mut owners=BTreeMap::<ObjectId,Owner>::new();
        let mut actor_position=None;
        for (i,o) in placed.objects.iter().enumerate(){
            let h=&o.header;let class=o.inherited.get_class();
            let key=ObjectId::Placed(i as u32);
            if objects.parent(key)!=Some(Parent::Root)||objects.packet(h.id)!=Some(key){continue;}
            let pos=[h.position.x,h.position.y,h.position.z];
            if class==AlifeClass::SeActor{
                if actor_position.is_none(){actor_position=Some(pos);owners.insert(key,Owner::Player);}
                continue;
            }
            let kind=match class{AlifeClass::CseAlifeInventoryBox=>HolderKind::Container,AlifeClass::CseAlifeTrader=>HolderKind::Trader,_=>continue};
            let id=i as u32;
            let owner=if kind==HolderKind::Container{Owner::Container(id)}else{Owner::Trader(id)};
            if inventory.add_holder(Holder{id,name:h.name.clone(),kind,position:pos,capacity:500_000,money:if kind==HolderKind::Trader{100_000}else{0}}).is_ok(){owners.insert(key,owner);}
        }
        let mut missing=BTreeSet::new();let mut unresolved=0usize;
        for (i,o) in placed.objects.iter().enumerate(){
            if !o.inherited.get_class().is_inventory_item(){continue;}
            let h=&o.header;
            let owner=match objects.parent(ObjectId::Placed(i as u32)){
                Some(Parent::Root)=>Owner::Ground,Some(Parent::Attached(parent))=>match owners.get(&parent){Some(v)=>*v,None=>{unresolved+=1;continue;}},_=>{unresolved+=1;continue;}
            };
            if inventory.definition(&h.section).is_none(){
                if missing.contains(&h.section){unresolved+=1;continue;}
                let Some(mass)=get(&h.section,"inv_weight").and_then(grams) else{missing.insert(h.section.clone());unresolved+=1;continue;};
                let slots=get(&h.section,"slot").into_iter().flat_map(|s|s.split(',')).filter_map(|s|s.trim().parse::<u16>().ok()).take(32).collect();
                let d=ItemDef{section:h.section.clone(),name:get(&h.section,"inv_name").unwrap_or(&h.section).to_owned(),grams:mass,
                    price:get(&h.section,"cost").and_then(|s|s.trim().parse::<u32>().ok()),slots,
                    visual:o.inherited.get_visual().filter(|s|!s.is_empty()).or_else(||get(&h.section,"visual")).map(str::to_owned)};
                if inventory.define(d).is_err(){unresolved+=1;continue;}
                if let Some(desc)=get(&h.section,"description"){inventory.set_description(&h.section,desc);}
            }
            let position=[h.position.x,h.position.y,h.position.z];
            if inventory.insert(Item{id:i as u32,section:h.section.clone(),owner,position}).is_err(){unresolved+=1;}
        }
        objects.validate_inventory(&inventory)?;
        Ok(InventoryReport{inventory,skipped:placed.skipped.len(),unresolved,actor_position})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn mass_units(){assert_eq!(grams("0.125"),Some(125));assert_eq!(grams("-1"),None);assert_eq!(grams("NaN"),None);}
}

impl Installation{
    /// Original UI atlas coordinates only; independent of gameplay definitions.
    pub fn item_icon_cells(&self,sections:&[String])->Result<BTreeMap<String,[u32;4]>,String>{
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=project.system_ltx().map_err(err)?;
        let mut rows=BTreeMap::new();
        for section in sections.iter().take(32768){
            let read=|key:&str|config.ltx.get_from(section,key).and_then(|v|v.trim().parse::<u32>().ok());
            if let (Some(x),Some(y),Some(w),Some(h))=(read("inv_grid_x"),read("inv_grid_y"),read("inv_grid_width"),read("inv_grid_height")){
                if x<128&&y<128&&(1..=16).contains(&w)&&(1..=16).contains(&h){rows.insert(section.clone(),[x,y,w,h]);}
            }
        }
        Ok(rows)
    }
}
