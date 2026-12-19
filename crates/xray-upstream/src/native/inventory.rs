//! Read authored inventory objects and resolve their LTX sections. No asset modification.
use super::{Installation,err};
use std::collections::{BTreeMap,BTreeSet};
use xray_game::inventory::{Inventory,Item,ItemDef,Owner,Holder,HolderKind};
use xrf_spawn::AlifeClass;
use xrf_ltx_project::{LtxProject,LtxProjectOptions};

pub struct InventoryReport{pub inventory:Inventory,pub skipped:usize,pub unresolved:usize,pub actor_position:Option<[f32;3]>}
fn install_item_state(inventory:&mut Inventory,section:&str,mut get:impl FnMut(&str)->Option<String>)->Result<(),String>{
    use xray_game::inventory::maintenance::{MaintenanceProfile,portions_from_config};
    let consumable=inventory.profile(section).effect.is_some();
    let equippable=inventory.definition(section).is_some_and(|d|!d.slots.is_empty());
    if let Some(profile)=MaintenanceProfile::from_config(&mut get,equippable,consumable){inventory.set_maintenance(section,profile)?;}
    if consumable{
        if let Some(n)=get("eat_portions_num").as_deref().and_then(portions_from_config){inventory.set_consumable_portions(section,n)?;}
    }
    Ok(())
}
fn grams(value:&str)->Option<u32>{
    let kg=value.trim().parse::<f64>().ok()?;
    if !kg.is_finite()||!(0.0..=1000.0).contains(&kg){return None;}Some((kg*1000.).round() as u32)
}
impl Installation{
    pub fn load_inventory(&self,level:&str)->Result<InventoryReport,String>{
        if level.is_empty()||level.len()>80||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid level name".into());}
        let placed=self.level_objects(level)?;
        let mut objects=xray_game::objects::Catalog::from_rows(placed.objects.iter().enumerate().map(|(i,o)|{
            use xray_game::objects::SpawnRow;
            let h=&o.header;let class=super::server_class(o.inherited.get_class());
            SpawnRow{index:i as u32,packet_id:h.id,spawn_id:h.spawn_id,parent_packet:h.has_parent().then_some(h.parent_id),
                story_id:o.inherited.get_abstract().map(|a|a.story_id),section:h.section.clone(),name:h.name.clone(),class}
        }))?;
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=project.system_ltx().map_err(err)?;
        let get=|section:&str,key:&str|config.ltx.get_from(section,key);
        let actor_key=objects.unique_root_actor();
        let actor_section=actor_key.and_then(|id|objects.record(id)).map(|r|r.section.as_str());
        let capacity=actor_section.and_then(|s|get(s,"inv_max_weight")).and_then(grams).filter(|&v|v>0).or_else(||get("inventory","max_weight").and_then(grams).filter(|&v|v>0)).map(u64::from).unwrap_or(50_000);
        // Import balances where the packet actually provides them; no invented trader funds.
        let mut inventory=Inventory::new(capacity,0)?;
        use xray_game::objects::{ObjectId,Parent};
        let mut owners=BTreeMap::<ObjectId,Owner>::new();
        let mut actor_position=None;
        let actor=actor_key;println!("XRAY_INVENTORY_ACTOR: root={actor:?}");
        for (i,o) in placed.objects.iter().enumerate(){
            let h=&o.header;let class=o.inherited.get_class();
            let key=ObjectId::Placed(i as u32);
            if objects.parent(key)!=Some(Parent::Root){continue;}
            let pos=[h.position.x,h.position.y,h.position.z];
            if class==AlifeClass::SeActor{
                if actor==Some(key){actor_position=Some(pos);owners.insert(key,Owner::Player);inventory.set_actor_object(i as u32);if let Some(t)=o.inherited.get_trader(){inventory.set_initial_money(u64::from(t.money).min(1_000_000_000))?;}else if let Some(money)=get(&h.section,"money").and_then(|v|v.trim().parse::<u64>().ok()){inventory.set_initial_money(money)?;}}
                continue;
            }
            if objects.packet(h.id)!=Some(key){continue;}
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
                inventory.set_profile(&h.section,xray_game::inventory::profile::Profile::from_config(|key|get(&h.section,key).map(str::to_owned)));
                install_item_state(&mut inventory,&h.section,|key|get(&h.section,key).map(str::to_owned))?;
            }
            let position=[h.position.x,h.position.y,h.position.z];
            if inventory.insert(Item{id:i as u32,section:h.section.clone(),owner,position}).is_err(){unresolved+=1;}
        }
        use xray_game::inventory::retail::{supplies,Factors,TradePolicy};
        let mut supplied=0usize;let mut unsupported=0usize;let mut policies=0usize;
        // Exact character supplies (no random profile inference). Scan mounted XML once.
        let characters=self.character_catalog();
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
                    if let Some(text)=characters.supplies(explicit,profile){
                        let (rows,n)=supplies(text);unsupported+=n;
                        for (section,count) in rows{let v=wanted.entry(section).or_default();*v=(*v+count).min(64);}
                    }
                }
            }
            // The original PDA spawn is independent of the character-supply opt-out.
            if o.inherited.get_trader().is_some()&&get("device_pda","inv_weight").is_some(){wanted.entry("device_pda".into()).or_insert(1);}
            if let Owner::Trader(id)=owner{
                use xray_game::inventory::maintenance::condition_from_config;
                inventory.require_authored_trade(id)?;
                match xray_game::inventory::service::ProviderPolicy::from_config(|key|get(&h.section,key).map(str::to_owned)){
                    Ok(Some(policy))=>inventory.install_provider_policy(id,policy)?,
                    Ok(None)=>{},
                    Err(e)=>eprintln!("XRAY_SCRIPT_PROVIDER_UNRESOLVED: {id}: {e}"),
                }
                if let Some(section)=get(&h.section,"trade_section").map(|v|v.trim().trim_matches('"')).filter(|v|!v.is_empty()){
                    let min_valid=match get(section,"buy_item_condition_factor"){
                        Some(raw)=>match condition_from_config(raw){
                            Some(min)=>{inventory.set_trade_min_condition(id,min)?;true},
                            None=>false,
                        },
                        None=>true,
                    };
                    let factors=|side:&str|{
                        let hostile=get(section,&format!("{side}_price_factor_hostile"))?.trim().parse::<f64>().ok()?;
                        let friendly=get(section,&format!("{side}_price_factor_friendly"))?.trim().parse::<f64>().ok()?;
                        Factors::new(hostile,friendly)
                    };
                    if let (true,Some(buy),Some(sell))=(min_valid,factors("buy"),factors("sell")){
                        let rules=|key:&str| -> Option<BTreeMap<String,Option<Factors>>> {
                            let mut out=BTreeMap::new();
                            if let Some(name)=get(section,key).map(|v|v.trim().trim_matches('"')).filter(|v|!v.is_empty()){
                                let rows=config.ltx.section(name)?;
                                for (item,value) in rows.iter(){if out.len()>=32768{return None;}out.insert(item.to_string(),Factors::parse(value));}
                            }
                            Some(out)
                        };
                        if let (Some(buy_overrides),Some(sell_overrides))=(rules("buy_condition"),rules("sell_condition")){
                            inventory.install_trade_policy(id,TradePolicy{merchant_buy:buy,merchant_sell:sell,buy_overrides,sell_overrides})?;policies+=1;
                        }
                    }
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
                    inventory.set_profile(&section,xray_game::inventory::profile::Profile::from_config(|key|get(&section,key).map(str::to_owned)));
                    install_item_state(&mut inventory,&section,|key|get(&section,key).map(str::to_owned))?;
                }
                for _ in existing..count{match inventory.insert_supply(&section,owner,pos){Ok(_)=>supplied+=1,Err(_)=>{unsupported+=1;break;}}}
            }
        }
        // Resolve topology, then opt-in independent adapter rules. Missing
        // effects or callbacks do not enable synthetic modifications.
        let definitions=inventory.definitions().map(|d|d.section.clone()).collect::<Vec<_>>();
        let mut upgrade_unresolved=0usize;let mut adapters=0usize;
        for section in definitions{
            let Some(roots)=get(&section,"upgrades").filter(|v|!v.trim().is_empty())else{continue;};
            if inventory.upgrade_layout_count()>=256{upgrade_unresolved+=1;continue;}
            let result=xray_game::inventory::upgrades::UpgradeLayout::from_config(roots,
                |s,k|get(s,k).map(str::to_owned),|s|config.ltx.section(s).is_some())
                .and_then(|layout|inventory.install_upgrade_layout(&section,layout));
            if let Err(e)=result{upgrade_unresolved+=1;eprintln!("XRAY_UPGRADE_UNRESOLVED: {section}: {e}");continue;}
            let nodes=inventory.upgrade_layout(&section).map(|l|l.nodes.iter().map(|(id,node)|(id.clone(),node.effect_section.clone())).collect::<Vec<_>>()).unwrap_or_default();
            for (id,effect) in nodes{
                match xray_game::inventory::service::UpgradeRule::from_config(get(&id,"xrr_upgrade_adapter"),|key|get(&effect,key).map(str::to_owned)){
                    Ok(Some(rule))=>match inventory.install_upgrade_rule(&section,&id,rule){
                        Ok(())=>adapters+=1,Err(e)=>eprintln!("XRAY_UPGRADE_ADAPTER_UNRESOLVED: {section}/{id}: {e}"),
                    },
                    Ok(None)=>{},
                    Err(e)=>eprintln!("XRAY_UPGRADE_ADAPTER_UNRESOLVED: {section}/{id}: {e}"),
                }
            }
        }
        println!("XRAY_UPGRADE_LAYOUTS: loaded={}; unresolved={upgrade_unresolved}; explicit_adapters={adapters}",inventory.upgrade_layout_count());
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
    /// OpenXRay CMaterialManager reads the actor's material from its section.
    /// The pair table is already resolved by the original material editor.
    pub fn actor_step_sounds(&self,section:&str)->Result<std::collections::BTreeMap<u16,Vec<String>>,String>{
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=project.system_ltx().map_err(err)?;
        let name=config.ltx.get_from(section,"material").map(|v|v.trim().trim_matches('"')).filter(|v|!v.is_empty()).ok_or("actor material not declared")?;
        let file=xrf_gamemtl::GameMtlFile::read_from_bytes(self.read("gamemtl.xr",8*1024*1024)?).map_err(err)?;
        if file.materials.len()>16384||file.pairs.len()>65536{return Err("material pair budget exceeded".into());}
        let mut matches=file.materials.iter().filter(|m|m.name.eq_ignore_ascii_case(name));
        let actor=matches.next().ok_or("actor material not found")?.id;
        if matches.next().is_some(){return Err("ambiguous actor material".into());}
        let mut known=std::collections::BTreeSet::new();let mut duplicate=std::collections::BTreeSet::new();
        for m in &file.materials{if !known.insert(m.id){duplicate.insert(m.id);}}
        if duplicate.contains(&actor){return Err("ambiguous actor material ID".into());}
        let mut result=std::collections::BTreeMap::new();let mut seen=std::collections::BTreeSet::new();
        // Last pair for the same two IDs wins, including an empty step list.
        for pair in file.pairs.iter().rev(){
            let id=if pair.material_a==actor{pair.material_b}else if pair.material_b==actor{pair.material_a}else{continue;};
            if id>=16384||!known.contains(&id)||duplicate.contains(&id)||!seen.insert(id){continue;}
            let mut sounds=Vec::new();
            for s in xrf_gamemtl::GameMtlPair::split_list(&pair.step_sounds).into_iter().take(6){
                if !s.is_empty()&&!sounds.iter().any(|v|v==s){sounds.push(s.to_owned());}
            }
            if !sounds.is_empty(){result.insert(id as u16,sounds);}
        }
        Ok(result)
    }
    /// Read the authored condition section for the registered actor, not a guessed NPC profile.
    pub fn actor_visual(&self,section:&str)->Result<String,String>{
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=project.system_ltx().map_err(err)?;
        let visual=config.ltx.get_from(section,"visual").map(|v|v.split(';').next().unwrap_or("").trim().trim_matches('"')).filter(|v|!v.is_empty()).ok_or("missing actor visual")?;
        self.resolve_model(visual)
    }
    pub fn actor_condition(&self,section:&str)->Result<xray_game::actor::ConditionProfile,String>{
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=project.system_ltx().map_err(err)?;
        let condition=config.ltx.get_from(section,"condition_sect").map(|v|v.split(';').next().unwrap_or("").trim().trim_matches('"')).filter(|v|!v.is_empty()).unwrap_or(section);
        xray_game::actor::ConditionProfile::from_config(|key|{
            let value=config.ltx.get_from(if key=="jump_speed"{section}else{condition},key);
            if value.is_none()&&key=="stand_power"{
                // CActorCondition initializes stand power to zero; do not
                // fabricate regeneration when the mounted field is absent.
                eprintln!("XRAY_ACTOR_CONDITION_DEFAULT: section={condition}; stand_power=0 (missing)");return Some("0".into());
            }
            value.map(str::to_owned)
        })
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
