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
        let mut objects=xray_game::objects::Catalog::from_rows(placed.objects.iter().enumerate().map(|(i,o)|{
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
        // Import balances where the packet actually provides them; no invented trader funds.
        let mut inventory=Inventory::new(capacity,0)?;
        use xray_game::objects::{ObjectId,Parent};
        let mut owners=BTreeMap::<ObjectId,Owner>::new();
        let mut actor_position=None;
        for (i,o) in placed.objects.iter().enumerate(){
            let h=&o.header;let class=o.inherited.get_class();
            let key=ObjectId::Placed(i as u32);
            if objects.parent(key)!=Some(Parent::Root)||objects.packet(h.id)!=Some(key){continue;}
            let pos=[h.position.x,h.position.y,h.position.z];
            if class==AlifeClass::SeActor{
                if actor_position.is_none(){actor_position=Some(pos);owners.insert(key,Owner::Player);inventory.set_actor_object(i as u32);if let Some(t)=o.inherited.get_trader(){inventory.set_initial_money(u64::from(t.money).min(1_000_000_000))?;}}
                continue;
            }
            let kind=match class{AlifeClass::CseAlifeInventoryBox=>HolderKind::Container,AlifeClass::CseAlifeTrader=>HolderKind::Trader,_=>continue};
            let id=i as u32;
            let owner=if kind==HolderKind::Container{Owner::Container(id)}else{Owner::Trader(id)};
            if inventory.add_holder(Holder{id,name:h.name.clone(),kind,position:pos,capacity:500_000,money:if kind==HolderKind::Trader{o.inherited.get_trader().map(|t|u64::from(t.money).min(1_000_000_000)).unwrap_or(0)}else{0}}).is_ok(){owners.insert(key,owner);}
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
        use xray_game::inventory::retail::{supplies,Factors,TradePolicy};
        let mut supplied=0usize;let mut unsupported=0usize;let mut policies=0usize;
        // Exact character supplies (no random profile inference). Scan mounted XML once.
        let character_supplies=self.explicit_supply_catalog();
        for (i,o) in placed.objects.iter().enumerate(){
            let h=&o.header;let Some(owner)=owners.get(&ObjectId::Placed(i as u32)).copied()else{continue;};
            let pos=[h.position.x,h.position.y,h.position.z];
            let custom=o.inherited.get_abstract().map(|a|a.custom_data.as_str()).unwrap_or("");
            let (mut wanted,skipped)=supplies(custom);unsupported+=skipped;
            let disable=custom.lines().any(|l|l.trim().eq_ignore_ascii_case("[dont_spawn_character_supplies]"));
            if !disable{
                if let Some(t)=o.inherited.get_trader(){
                    let explicit=t.specific_character.trim().trim_matches('"');
                    let profile=t.character_profile.trim().trim_matches('"');
                    let specific=if explicit.is_empty(){character_supplies.1.get(profile).map(String::as_str).unwrap_or("")}else{explicit};
                    if let Some(text)=character_supplies.0.get(specific){
                        let (rows,n)=supplies(text);unsupported+=n;
                        for (section,count) in rows{let v=wanted.entry(section).or_default();*v=(*v+count).min(64);}
                    }
                }
            }
            // The original PDA spawn is independent of the character-supply opt-out.
            if o.inherited.get_trader().is_some()&&get("device_pda","inv_weight").is_some(){wanted.entry("device_pda".into()).or_insert(1);}
            if let Owner::Trader(id)=owner{
                let section=get(&h.section,"trade_section").unwrap_or("trade").trim().trim_matches('"');
                let factors=|side:&str|{
                    let hostile=get(section,&format!("{side}_price_factor_hostile"))?.trim().parse::<f64>().ok()?;
                    let friendly=get(section,&format!("{side}_price_factor_friendly"))?.trim().parse::<f64>().ok()?;
                    Factors::new(hostile,friendly)
                };
                if let (Some(buy),Some(sell))=(factors("buy"),factors("sell")){
                    let rules=|key:&str| -> BTreeMap<String,Option<Factors>> {
                        let mut out=BTreeMap::new();
                        if let Some(name)=get(section,key).map(str::trim).filter(|v|!v.is_empty()){
                            if let Some(rows)=config.ltx.section(name){for (item,value) in rows.iter().take(32768){out.insert(item.to_string(),Factors::parse(value));}}
                        }out
                    };
                    inventory.install_trade_policy(id,TradePolicy{merchant_buy:buy,merchant_sell:sell,buy_overrides:rules("buy_condition"),sell_overrides:rules("sell_condition")})?;policies+=1;
                }
            }
            for (section,count) in wanted{
                let existing=inventory.items().filter(|v|v.owner==owner&&v.section==section).count() as u32;
                if existing>=count{continue;}
                if inventory.definition(&section).is_none(){
                    let Some(mass)=get(&section,"inv_weight").and_then(grams)else{unsupported+=1;continue;};
                    let d=ItemDef{section:section.clone(),name:get(&section,"inv_name").unwrap_or(&section).to_owned(),grams:mass,
                        price:get(&section,"cost").and_then(|v|v.trim().parse().ok()),slots:get(&section,"slot").into_iter().flat_map(|v|v.split(',')).filter_map(|v|v.trim().parse().ok()).take(32).collect(),
                        visual:get(&section,"visual").map(str::to_owned)};
                    if inventory.define(d).is_err(){unsupported+=1;continue;}
                    if let Some(desc)=get(&section,"description"){inventory.set_description(&section,desc);}
                }
                for _ in existing..count{match inventory.insert_supply(&section,owner,pos){Ok(_)=>supplied+=1,Err(_)=>{unsupported+=1;break;}}}
            }
        }
        objects.register_supplies(&inventory)?;
        objects.validate_inventory(&inventory)?;
        println!("XRAY_INVENTORY_SUPPLIES: generated={supplied}; unsupported={unsupported}; trade_policies={policies}; player_items={}; money={}",inventory.items().filter(|i|i.owner==Owner::Player).count(),inventory.money());
        Ok(InventoryReport{inventory,skipped:placed.skipped.len(),unresolved,actor_position})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn mass_units(){assert_eq!(grams("0.125"),Some(125));assert_eq!(grams("-1"),None);assert_eq!(grams("NaN"),None);}
}

impl Installation{
    fn explicit_supply_catalog(&self)->(BTreeMap<String,String>,BTreeMap<String,String>){
        fn add(map:&mut BTreeMap<String,String>,bad:&mut BTreeSet<String>,key:&str,value:String){
            if bad.contains(key){return;}
            if map.get(key).is_some_and(|v|v!=&value){map.remove(key);bad.insert(key.to_owned());}else{map.insert(key.to_owned(),value);}
        }
        let mut supplies=BTreeMap::new();let mut aliases=BTreeMap::new();let mut bad=BTreeSet::new();let mut bad_alias=BTreeSet::new();let mut total=0usize;
        let mut paths=self.search.list_files().iter().map(|a|a.get_logical_path().as_str().to_owned()).filter(|p|{
            let p=p.replace('/',"\\").to_ascii_lowercase();p.starts_with("configs\\gameplay\\")&&p.ends_with(".xml")&&(p.contains("character_desc")||p.contains("npc_profile"))
        }).collect::<Vec<_>>();paths.sort();
        for path in paths.into_iter().take(128){
            let Ok(bytes)=self.read(&path,8*1024*1024)else{continue;};total+=bytes.len();if total>32*1024*1024{break;}
            let Ok(doc)=self.character_document(&path,&bytes)else{continue;};
            for c in doc.elements_named("specific_character"){
                if let (Some(id),Some(s))=(c.find_attribute("id"),c.children_named("supplies").next()){
                    add(&mut supplies,&mut bad,id,s.get_text().to_owned());
                }
            }
            for c in doc.elements_named("character"){
                let Some(id)=c.find_attribute("id")else{continue;};let mut rows=c.children_named("specific_character");
                if let Some(s)=rows.next(){if rows.next().is_none(){add(&mut aliases,&mut bad_alias,id,s.get_text().trim().to_owned());}}
            }
        }(supplies,aliases)
    }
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
