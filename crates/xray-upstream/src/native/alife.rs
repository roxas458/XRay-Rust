//! Import the original graph and authored local AI links without altering the installation.
use super::{Installation,err};
use xray_alife::{Navigation,Node,NONE,GameGraph,GameVertex,Terrain,Patrol,Seed,Simulation};
use xrf_spawn::{SpawnFile,AlifeClass,AlifeObjectInherited};
use xrf_chunk::ChunkReader;
use xrf_ltx_project::{LtxProject,LtxProjectOptions};

pub struct AlifeData{
    pub game:std::sync::Arc<GameGraph>,pub simulation:Simulation,pub level_id:u8,pub objects:xray_game::objects::Catalog,
    pub squads:usize,pub generated:usize,pub unresolved_squads:usize,pub skipped_objects:usize,
    pub actor_custom_data:Option<String>,pub changers:Vec<xray_script::campaign::LevelChanger>,
    pub zones:std::collections::BTreeMap<String,xray_script::campaign::Zone>,
    pub npc_profiles:std::collections::BTreeMap<u32,(String,String)>,
    pub npc_bindings:std::collections::BTreeMap<u32,String>,pub actor_binding:Option<String>,
    pub story_objects:std::collections::BTreeMap<u32,xray_script::campaign::StoryObject>,
}
fn list(value:&str)->Vec<String>{value.split(',').map(|s|s.trim().trim_matches('"')).filter(|s|!s.is_empty()).map(str::to_owned).take(16).collect()}
impl Installation{
    pub fn load_alife(&self,level:&str)->Result<AlifeData,String>{
        if level.is_empty()||level.len()>80||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid level name".into());}
        let bytes=self.read_all_spawn()?;
        let mut reader=ChunkReader::from_vec(bytes).map_err(err)?;
        let chunks=reader.read_children().map_err(err)?;
        let graph=SpawnFile::read_graphs_from_chunks(&chunks).map_err(err)?;
        let level_id=graph.levels.iter().find(|l|l.name.eq_ignore_ascii_case(level)).ok_or("level missing in embedded game graph")?.id;
        let level_view=SpawnFile::read_level_graph_from_chunks(&chunks,level).map_err(err)?;
        let placed=self.level_objects(level)?;
        drop(chunks);drop(reader);
        let mut objects=xray_game::objects::Catalog::from_rows(placed.objects.iter().enumerate().map(|(i,o)|{
            use xray_game::objects::SpawnRow;
            let h=&o.header;let class=super::server_class(o.inherited.get_class());
            SpawnRow{index:i as u32,packet_id:h.id,spawn_id:h.spawn_id,parent_packet:h.has_parent().then_some(h.parent_id),
                story_id:o.inherited.get_abstract().map(|a|a.story_id),section:h.section.clone(),name:h.name.clone(),class}
        }))?;
        let ai_path=format!("levels\\{level}\\level.ai");
        let ai_size=self.search.read_size(&ai_path).ok_or("level.ai missing")?;
        if ai_size>128*1024*1024{return Err("AI map exceeds input budget".into());}
        let ai_bytes=self.search.read(&ai_path).map_err(err)?;
        if ai_bytes.len() as u64!=ai_size{return Err("AI map size changed".into());}
        let (ai,nodes)=xrf_level::LevelAiFile::read_with_nodes_from_bytes(ai_bytes).map_err(err)?;
        ai.header.get_grid().map_err(err)?;
        let cross=graph.get_ranked_levels().into_iter().find(|(l,_)|l.id==level_id).and_then(|(_,c)|c).ok_or("no graph cross table for level")?;
        if cross.level_guid!=ai.header.guid||cross.game_guid!=graph.header.guid||cross.nodes_count!=ai.header.count{return Err("level.ai and game graph identity mismatch".into());}
        if nodes.get_count()>4_000_000{return Err("AI node budget exceeded".into());}
        let nav=Navigation::new(nodes.iter_nodes().map(|n|{
            let p=ai.header.get_node_position(&n);
            let mut links=[NONE;4];for (dst,src) in links.iter_mut().zip(n.get_neighbours(ai.header.count)){*dst=src;}
            Node{position:[p.x,p.y,p.z],links}
        }).collect())?;
        let game=std::sync::Arc::new(GameGraph::new(graph.vertices.iter().map(|v|->Result<GameVertex,String>{
            let edges=graph.get_edges(v).ok_or("invalid game vertex edge range")?;
            Ok(GameVertex{level:v.level_id,position:[v.level_point.x,v.level_point.y,v.level_point.z],level_node:v.level_vertex_id,edges:edges.iter().map(|e|(e.game_vertex_id,e.distance)).collect()})
        }).collect::<Result<Vec<_>,_>>()?)?);
        let world_graph=xray_alife::population::WorldGraph::new(game.clone(),level_id,nav.len(),cross.cells.iter().map(|c|(c.game_vertex_id,c.distance)))?;
        let mut patrols=Vec::new();
        for p in level_view.patrols.into_iter().take(8192){
            if p.points.is_empty()||p.points.len()>4096{continue;}
            let ids=p.points.iter().map(|p|p.level_vertex_id).collect::<Vec<_>>();
            if p.points.iter().any(|p|game.vertices.get(p.game_vertex_id as usize).is_none_or(|v|v.level!=level_id))||ids.iter().any(|&n|nav.position(n).is_none()){continue;}
            let links=p.links.iter().flat_map(|l|l.links.iter().map(move |(to,_)|(l.index as usize,*to as usize))).filter(|(a,b)|*a<ids.len()&&*b<ids.len()).collect();
            patrols.push(Patrol{name:p.name,nodes:ids,links});
        }
        let mut terrains=Vec::new();let mut covers=std::collections::BTreeMap::new();let mut duplicate_covers=std::collections::BTreeSet::new();
        let mut seeds=Vec::new();let mut spawn_yaws=std::collections::BTreeMap::new();let mut spawn_names=std::collections::BTreeMap::new();let mut spawn_adjusted=0usize;let mut spawn_unplaced=0usize;
        let mut squads=0;let mut generated=0;let mut unresolved_squads=0;
        // Real section names and visual fields, read through the mounted config tree.
        let configs=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let system=configs.system_ltx().map_err(err);
        // CALifeSwitchManager loads these from the resolved simulator section.
        let switch_profile=system.as_ref().ok().and_then(|c|{
            let d=c.ltx.get_from("alife","switch_distance")?.trim().parse::<f32>().ok()?;
            let k=c.ltx.get_from("alife","switch_factor")?.trim().parse::<f32>().ok()?;
            xray_alife::switching::SwitchProfile::from_authored(d,k).ok()
        });
        let squad_cfg=configs.config_path("misc\\squad_descr.ltx").and_then(|p|configs.read_resolution(&p)).ok();
        let regional=configs.config_path(&format!("misc\\squad_descr_{level}.ltx")).and_then(|p|configs.read_resolution(&p)).ok();
        let short=match level{"zaton"=>"zat","jupiter"=>"jup","pripyat"=>"pri",v=>v};
        let short_cfg=configs.config_path(&format!("misc\\squad_descr_{short}.ltx")).and_then(|p|configs.read_resolution(&p)).ok();
        let (profiles,profile_pools,profile_aliases,character_records,requirements)=self.character_visuals();
        // Keep repeated model/identity queries for one candidate consistent.
        let selected=std::cell::RefCell::new(std::collections::BTreeMap::<(u32,String),Option<(String,String)>>::new());
        let used=std::cell::RefCell::new(placed.objects.iter().filter_map(|o|o.inherited.get_trader()).map(|t|t.specific_character.trim().trim_matches('"').to_owned()).filter(|s|!s.is_empty()).collect::<std::collections::BTreeSet<_>>());
        let choose=|profile:&str,id:u32|{
            let profile=profile.trim().trim_matches('"');
            let key=(id,profile.to_owned());
            if let Some(value)=selected.borrow().get(&key){return value.clone();}
            let specific=profile_aliases.get(profile).map_or(profile,String::as_str);
            let result=profiles.get(specific).map(|v|(specific.to_owned(),v.clone())).or_else(||{
                let pool=profile_pools.get(profile)?;
                let used=used.borrow();
                let c=xray_alife::character::pick(pool.iter().filter_map(|(id,_)|character_records.get(id)),requirements.get(profile).copied().unwrap_or_default(),&used,id)?;
                Some((c.specific_id.clone(),c.visual.clone()?))
            });
            if let Some((specific,_))=&result{used.borrow_mut().insert(specific.clone());}
            selected.borrow_mut().insert(key,result.clone());result
        };
        if let Err(e)=&system{eprintln!("system config unavailable: {e}");}
        let field=|section:&str,key:&str|->Option<String>{
            regional.as_ref().and_then(|c|c.ltx.get_from(section,key)).or_else(||short_cfg.as_ref().and_then(|c|c.ltx.get_from(section,key))).or_else(||squad_cfg.as_ref().and_then(|c|c.ltx.get_from(section,key))).or_else(||system.as_ref().ok().and_then(|c|c.ltx.get_from(section,key))).map(str::to_owned)
        };
        let identity_for=|section:&str,id:u32|{
            // An exact authored member ID/alias must not be overwritten by
            // the member's inherited generic character_profile.
            let profile=field(section,"character_profile");
            if character_records.contains_key(section)||profile_aliases.contains_key(section){
                return choose(section,id);
            }
            profile.as_deref().and_then(|p|choose(p,id)).or_else(||choose(section,id))
        };
        let visual_for=|section:&str,id:u32|identity_for(section,id).map(|(_,visual)|visual)
            .or_else(||field(section,"visual").filter(|s|!s.trim().is_empty()));
        let skipped_objects=placed.skipped.len();let mut actor_custom_data=None;let mut changers=Vec::new();
        let mut zones=std::collections::BTreeMap::new();let mut ambiguous=std::collections::BTreeSet::new();
        let mut npc_profiles=std::collections::BTreeMap::new();
        let mut assignments=Vec::new();
        let mut squad_origins=Vec::new();
        // Member references are server object IDs, not synthetic preview IDs.
        let mut packet_counts=std::collections::BTreeMap::<u16,usize>::new();
        for o in &placed.objects{*packet_counts.entry(o.header.id).or_default()+=1;}
        let mut group_counts=std::collections::BTreeMap::<u16,usize>::new();
        for o in &placed.objects{if matches!(&o.inherited,AlifeObjectInherited::SimSquadScripted(_)){*group_counts.entry(o.header.spawn_id).or_default()+=1;}}
        let mut member_groups=std::collections::BTreeMap::<u16,u16>::new();
        let mut conflicting_members=std::collections::BTreeSet::new();
        let mut terrain_packets=std::collections::BTreeMap::<u32,u32>::new();
        let mut group_terrain=std::collections::BTreeMap::<u16,u32>::new();
        for o in &placed.objects{
            let h=&o.header;
            if o.inherited.get_class()==AlifeClass::SeSmartTerrain&&h.id!=u16::MAX&&packet_counts.get(&h.id)==Some(&1){
                let pos=[h.position.x,h.position.y,h.position.z];
                if let Some(node)=o.inherited.get_abstract().and_then(|a|nav.anchor(a.level_vertex_id,pos)){terrain_packets.insert(u32::from(h.id),node);}
            }
            if let AlifeObjectInherited::SimSquadScripted(s)=&o.inherited{
                if h.spawn_id==u16::MAX||group_counts.get(&h.spawn_id)!=Some(&1){continue;}
                if let Some(terrain)=s.assigned_terrain_id{group_terrain.insert(h.spawn_id,terrain);}
                for &member in &s.base.members{
                    if member==u16::MAX||packet_counts.get(&member)!=Some(&1){continue;}
                    if member_groups.insert(member,h.spawn_id).is_some_and(|old|old!=h.spawn_id){conflicting_members.insert(member);}
                }
            }
        }
        member_groups.retain(|id,_|!conflicting_members.contains(id));
        let mut linked_members=std::collections::BTreeMap::<u16,u16>::new();
        let mut story_objects=std::collections::BTreeMap::new();let mut ambiguous_story=std::collections::BTreeSet::new();
        let mut story_npcs=std::collections::BTreeMap::new();let mut trader_npcs=std::collections::BTreeMap::new();
        for (i,o) in placed.objects.iter().enumerate(){
            let h=&o.header;let pos=[h.position.x,h.position.y,h.position.z];
            let node=o.inherited.get_abstract().map(|a|a.level_vertex_id).unwrap_or(NONE);
            let class=o.inherited.get_class();
            if let Some(a)=o.inherited.get_abstract(){
                let id=a.story_id;
                if id!=u32::MAX&&!ambiguous_story.contains(&id){
                    if story_objects.contains_key(&id){story_objects.remove(&id);ambiguous_story.insert(id);}
                    else if story_objects.len()<8192{story_objects.insert(id,xray_script::campaign::StoryObject{spawn_id:h.spawn_id,name:h.name.clone(),section:h.section.clone()});}
                }
            }
            if class==AlifeClass::SeActor&&!h.has_parent()&&actor_custom_data.is_none(){actor_custom_data=o.inherited.get_abstract().map(|a|a.custom_data.clone());}
            if let AlifeObjectInherited::CseAlifeSpaceRestrictor(c)=&o.inherited{
                if !h.has_parent()&&zones.len()<2048&&h.name.len()<=240&&!h.name.is_empty()&&h.name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'@'||b==b'.'){
                    let name=h.name.clone();
                    if !ambiguous.contains(&name){
                        if zones.contains_key(&name){zones.remove(&name);ambiguous.insert(name);}
                        else if let Some(zone)=authored_zone(&c.shape,xrf_visual::VisualTransform::of_spawn(&h.position,&h.direction).mirrored().to_matrix()){
                            zones.insert(name,zone);
                        }else{ambiguous.insert(name);}
                    }
                }
            }
            if let AlifeObjectInherited::SeLevelChanger(c)=&o.inherited{
                let destination=[c.dest_position.x,c.dest_position.y,c.dest_position.z];
                let target=c.dest_level_name.trim();
                if changers.len()<256&&!target.is_empty()&&target.len()<=80&&target.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')&&destination.iter().chain(pos.iter()).all(|v|v.is_finite()&&v.abs()<1.0e6){
                    changers.push(xray_script::campaign::LevelChanger{name:h.name.clone(),position:pos,target:target.to_owned(),destination,enabled:c.enabled!=0,game_vertex:c.dest_game_vertex_id,level_vertex:c.dest_level_vertex_id});
                }
            }
            if let AlifeObjectInherited::SeSmartCover(c)=&o.inherited{
                if c.base.is_combat_cover==0&&!h.has_parent()&&covers.len()<1024&&xray_alife::logic::valid_signal(&h.name)&&!duplicate_covers.contains(&h.name){
                    if covers.contains_key(&h.name){covers.remove(&h.name);duplicate_covers.insert(h.name.clone());}
                    else if let Some(anchor)=nav.anchor(node,pos).filter(|n|nav.position(*n).is_some_and(|p|xray_alife::distance(p,pos)<=1.0)){
                        let m=xrf_visual::VisualTransform::of_spawn(&h.position,&h.direction).mirrored().to_matrix();
                        if m.iter().all(|v|v.is_finite())&&m[8].hypot(m[10])>0.001{
                            covers.insert(h.name.clone(),xray_alife::SmartCover{name:h.name.clone(),description:c.base.description.clone(),position:pos,node:anchor,yaw:m[8].atan2(m[10])});
                        }
                    }
                }
            }
            if class==AlifeClass::SeSmartTerrain{
                if let Some(node)=nav.anchor(node,pos){terrains.push(Terrain{name:h.name.clone(),position:pos,node});}
            }
            if matches!(class,AlifeClass::SeStalker|AlifeClass::SeMonster|AlifeClass::CseAlifeTrader)&&!h.has_parent(){
                if seeds.len()<128{
                    let id=(i as u32)*16;
                    let explicit=o.inherited.get_trader().map(|t|t.specific_character.trim().trim_matches('"')).filter(|s|!s.is_empty());
                    // A specific spawn identity is authoritative, even when its XML is missing.
                    let identity=if let Some(specific)=explicit{
                        profiles.get(specific).map(|v|(specific.to_owned(),v.clone()))
                    }else{
                        o.inherited.get_trader().and_then(|t|choose(&t.character_profile,id)).or_else(||identity_for(&h.section,id))
                    };
                    let visual=identity.as_ref().map(|(_,v)|v.clone())
                        .or_else(||o.inherited.get_visual().filter(|s|!s.is_empty()).map(str::to_owned))
                        .or_else(||if explicit.is_none(){visual_for(&h.section,id)}else{None});
                    spawn_names.insert(id,h.name.clone());
                    if let Some(t)=o.inherited.get_trader(){
                        let specific=if let Some(specific)=explicit{specific.to_owned()}else{identity.as_ref().filter(|(_,v)|visual.as_ref()==Some(v)).map(|(name,_)|name.clone()).unwrap_or_default()};
                        npc_profiles.insert(id,(specific,t.character_profile.clone()));
                    }else if let Some((name,v))=identity.filter(|(_,v)|visual.as_ref()==Some(v)){
                        let _=v;npc_profiles.insert(id,(name,field(&h.section,"character_profile").unwrap_or_default()));
                    }
                    let Some(anchor)=nav.anchor(node,pos)else{spawn_unplaced+=1;continue;};
                    let occupied=seeds.iter().filter_map(|s:&Seed|nav.position(s.node)).collect::<Vec<_>>();
                    let Some(chosen)=nav.spawn_node(anchor,pos,&occupied,8.)else{spawn_unplaced+=1;continue;};
                    spawn_adjusted+=usize::from(chosen!=anchor);
                    let m=xrf_visual::VisualTransform::of_spawn(&h.position,&h.direction).mirrored().to_matrix();
                    if m[8].is_finite()&&m[10].is_finite()&&m[8].hypot(m[10])>0.001{spawn_yaws.insert(id,m[8].atan2(m[10]));}
                    let squad=member_groups.get(&h.id).copied();
                    if let Some(group)=squad{linked_members.insert(h.id,group);}
                    if let Some(story_id)=o.inherited.get_abstract().map(|a|a.story_id).filter(|v|*v!=u32::MAX){story_npcs.insert(story_id,id);}
                    if class==AlifeClass::CseAlifeTrader&&h.id!=u16::MAX&&packet_counts.get(&h.id)==Some(&1){trader_npcs.insert(i as u32,id);}
                    seeds.push(Seed{id,squad,section:h.section.clone(),visual,position:nav.position(chosen).unwrap_or(pos),node:chosen});
                }
            }
            if let AlifeObjectInherited::SimSquadScripted(squad)=&o.inherited{
                squads+=1;
                if h.spawn_id==u16::MAX||group_counts.get(&h.spawn_id)!=Some(&1){
                    if squad.base.members.is_empty(){unresolved_squads+=1;}continue;
                }
                squad_origins.push(xray_alife::population::SquadOrigin{key:u32::from(h.spawn_id),section:h.section.clone(),placed:Some(xray_game::objects::ObjectId::Placed(i as u32)),initial_home:group_terrain.get(&h.spawn_id).and_then(|id|terrain_packets.get(id)).copied()});
                // Existing member ids are not regenerated. Scripted population is intentionally not guessed.
                if !squad.base.members.is_empty(){continue;}
                let members=field(&h.section,"npc").map(|s|list(&s)).unwrap_or_default();
                let members=if members.is_empty(){
                    let choices=field(&h.section,"npc_random").map(|s|list(&s)).unwrap_or_default();
                    let count=field(&h.section,"npc_in_squad").and_then(|s|xray_alife::population::population_count(&s,i as u32)).unwrap_or(0);
                    if choices.is_empty(){Vec::new()}else{(0..count).map(|j|choices[(i+j)%choices.len()].clone()).collect()}
                }else{members};
                if members.is_empty(){unresolved_squads+=1;continue;}
                let mut added=0;
                for (j,section) in members.into_iter().take(8).enumerate(){
                    if seeds.len()>=128{break;}
                    if field(&section,"class").is_none(){continue;}
                    // Spread on actual linked nodes; never invent a path across unlinked cells.
                    let Some(anchor)=nav.anchor(node,pos) else{continue;};
                    let occupied=seeds.iter().filter_map(|s|nav.position(s.node)).collect::<Vec<_>>();
                    let Some(n)=nav.spawn_node(anchor,pos,&occupied,12.)else{spawn_unplaced+=1;continue;};
                    let Some(position)=nav.position(n)else{continue;};
                    let id=(i as u32)*16+j as u32+1;
                    let specific=identity_for(&section,id).map(|(name,_)|name).unwrap_or_default();
                    let profile=field(&section,"character_profile").unwrap_or_default();
                    seeds.push(Seed{id,squad:Some(h.spawn_id),visual:visual_for(&section,id),section,position,node:n});
                    if !specific.is_empty()||!profile.is_empty(){npc_profiles.insert(id,(specific,profile));}
                    generated+=1;added+=1;
                }
                if added==0{unresolved_squads+=1;}
            }
        }
        // Count unresolved existing squads after all members have been visited.
        for o in &placed.objects{if let AlifeObjectInherited::SimSquadScripted(s)=&o.inherited{
            if !s.base.members.is_empty()&&s.base.members.iter().any(|id|linked_members.get(id)!=Some(&o.header.spawn_id)){unresolved_squads+=1;}
        }}
        // CoP creates starting squads via simulation.ltx rather than storing
        // every NPC in all.spawn. Import explicit section -> smart assignments.
        let mut startup=0usize;let mut startup_missing=0usize;
        let initial=configs.config_path("misc\\simulation.ltx").and_then(|p|configs.read_resolution(&p)).ok();
        let start_section=format!("start_position_{level}");
        if let Some(initial)=initial.as_ref(){
            if let Some(rows)=initial.ltx.section(&start_section).or_else(||initial.ltx.section(&format!("start_position_{short}"))).or_else(||initial.ltx.section("start_position")){
                for (idx,(section,target)) in rows.iter().take(1024).enumerate(){
                    if seeds.len()>=128{break;}
                    let target=target.trim().trim_matches('"');
                    let Some((terrain,section))=xray_alife::population::startup_target(&terrains,section,target) else{startup_missing+=1;continue;};
                    let mut members=field(section,"npc").map(|v|list(&v)).unwrap_or_default();
                    if members.is_empty(){
                        let choices=field(section,"npc_random").map(|v|list(&v)).unwrap_or_default();
                        let count=field(section,"npc_in_squad").and_then(|s|xray_alife::population::population_count(&s,idx as u32)).unwrap_or(0);
                        if !choices.is_empty(){members=(0..count).map(|j|choices[(idx+j)%choices.len()].clone()).collect();}
                    }
                    if members.is_empty(){startup_missing+=1;continue;}
                    squad_origins.push(xray_alife::population::SquadOrigin{key:0x8000_0000|(idx as u32*16),section:section.to_owned(),placed:None,initial_home:Some(terrain.node)});
                    // Place each generated member on a reachable node with
                    // horizontal capsule clearance, including earlier squads.
                    for (j,member) in members.into_iter().take(8).enumerate(){
                        if seeds.len()>=128{break;}
                        if field(&member,"class").is_none(){startup_missing+=1;continue;}
                        let occupied=seeds.iter().filter_map(|s|nav.position(s.node)).collect::<Vec<_>>();
                        let Some(n)=nav.spawn_node_spaced(terrain.node,terrain.position,&occupied,24.,1.8).or_else(||nav.spawn_node_spaced(terrain.node,terrain.position,&occupied,16.,1.2))else{startup_missing+=1;spawn_unplaced+=1;continue;};
                        let Some(position)=nav.position(n) else{continue;};
                        seeds.push(Seed{id:0x8000_0000|(idx as u32*16+j as u32),squad:None,section:member.clone(),visual:visual_for(&member,0x8000_0000|(idx as u32*16+j as u32)),position,node:n});
                        let id=0x8000_0000|(idx as u32*16+j as u32);
                        let specific=identity_for(&member,id).map(|(name,_)|name).unwrap_or_default();
                        let profile=field(&member,"character_profile").unwrap_or_default();
                        println!("XRAY_STARTUP_NPC: id={id}; member={member}; profile={profile}; specific={specific}; home={}",terrain.name);
                        if !specific.is_empty()||!profile.is_empty(){npc_profiles.insert(id,(specific,profile));}
                        assignments.push((id,terrain.node));
                        startup+=1;
                    }
                }
            }else{eprintln!("XRAY_ALIFE_START: missing section {start_section}");}
        }else{eprintln!("XRAY_ALIFE_START: simulation.ltx unavailable");}
        println!("XRAY_ALIFE_START: smart_terrains={}; authored_squads={squads}; startup_agents={startup}; unresolved={startup_missing}; total_seeds={}",terrains.len(),seeds.len());
                // Cover navigation anchors are derived from real spawn records, not
        // synthetic world positions. One-node paths never invent graph edges.
        let mut cover_paths=std::collections::BTreeMap::new();
        for (name,cover) in &covers{
            let i=patrols.len();patrols.push(Patrol{name:format!("xrr.cover.{name}"),nodes:vec![cover.node],links:vec![]});cover_paths.insert(name.clone(),i);
        }
        for seed in &seeds{
            if let Some(node)=seed.squad.and_then(|id|group_terrain.get(&id)).and_then(|id|terrain_packets.get(id)){assignments.push((seed.id,*node));}
        }
        println!("XRAY_SQUAD_LINKS: linked={}; unique_references={}; conflicting={}; explicit_or_startup_assignments={}",linked_members.len(),member_groups.len(),conflicting_members.len(),assignments.len());
        // Stationary jobs need a valid bookkeeping anchor, not an invented path.
        let mut stationary_paths=std::collections::BTreeMap::new();
        for t in &terrains{
            stationary_paths.entry(t.node).or_insert_with(||{let i=patrols.len();patrols.push(Patrol{name:format!("xrr.stationary.{}",t.name),nodes:vec![t.node],links:vec![]});i});
        }
        let (jobs,logic)=self.smart_jobs(level,&terrains,&patrols,&cover_paths,&covers,&stationary_paths);
        let mut simulation=Simulation::new(nav,terrains,patrols,seeds);simulation.covers=covers;simulation.world_graph=Some(world_graph);
        if let Some(profile)=switch_profile{simulation.set_switch_profile(profile);}
        let profile=simulation.switch_profile();
        println!("XRAY_ALIFE_SWITCH: authored={}; enter={}; leave={}; admission_budget=4",switch_profile.is_some(),profile.enter(),profile.leave());
        for a in &simulation.agents{spawn_yaws.entry(a.seed.id).or_insert_with(||xray_alife::animation::individual_phase(a.seed.id)*std::f32::consts::TAU);}
        for (id,yaw) in spawn_yaws{simulation.set_spawn_yaw(id,yaw);}
        println!("XRAY_NPC_PLACEMENT: adjusted={spawn_adjusted}; no_clear_node={spawn_unplaced}; min_horizontal_spacing=0.85");println!("XRAY_SMART_COVERS: {}",simulation.covers.len());

        // Do not retain profile bindings for spawn candidates that could not be placed.
        let agent_ids=simulation.agents.iter().map(|a|a.seed.id).collect::<std::collections::BTreeSet<_>>();
        let mut rejected=0;
        for a in &simulation.agents{
            let id=a.seed.id;
            let (placed,squad)=if id&0x8000_0000!=0{(None,None)}else if id%16==0{(Some(id/16),None)}else{(None,Some(id/16))};
            if let Err(e)=objects.bind_npc(id,&a.seed.section,placed,squad){rejected+=1;eprintln!("XRAY_OBJECT_BIND_SKIP: {id}: {e}");}
        }
        println!("XRAY_OBJECT_REGISTRY: records={}; npcs={}; unresolved_parents={}; rejected_npcs={rejected}",objects.len(),objects.npc_count(),objects.unresolved_parents());
        npc_profiles.retain(|id,_|agent_ids.contains(id));
        story_npcs.retain(|key,id|story_objects.contains_key(key)&&!ambiguous_story.contains(key)&&agent_ids.contains(id));
        trader_npcs.retain(|_,id|agent_ids.contains(id));
        simulation.story_npcs=story_npcs;simulation.trader_npcs=trader_npcs;
        let mut trade_relations=0usize;
        if let Ok(config)=&system{
            let links=simulation.trader_npcs.iter().map(|(&holder,&npc)|(holder,npc)).collect::<Vec<_>>();
            for (holder,npc) in links{
                let Some(object)=placed.objects.get(holder as usize)else{continue;};
                let Some(raw)=config.ltx.get_from(&object.header.section,"xrr_actor_trade_relation")else{continue;};
                if let Some(relation)=xray_game::inventory::retail::TradeRelation::from_config(raw){
                    if simulation.set_actor_trade_relation(npc,Some(relation)).is_ok(){trade_relations+=1;}
                }else{eprintln!("XRAY_TRADE_RELATION_UNRESOLVED: {holder}");}
            }
        }
        println!("XRAY_TRADE_RELATIONS: explicit={trade_relations}");
        println!("XRAY_STORY_NPC_LINKS: story_ids={}; traders={}",simulation.story_npcs.len(),simulation.trader_npcs.len());
        for (&id,(specific,profile)) in &npc_profiles{
            if let Some(record)=character_records.get(specific){let mut record=record.clone();record.profile_id=profile.clone();simulation.characters.insert(id,record);}
        }
        println!("XRAY_NPC_CHARACTER_DATA: resolved={}; unresolved={}; names={}; communities={}; ranks={}; reputations={}; non_random={}",simulation.characters.len(),npc_profiles.len().saturating_sub(simulation.characters.len()),simulation.characters.values().filter(|c|c.name_key.is_some()).count(),simulation.characters.values().filter(|c|c.community.is_some()).count(),simulation.characters.values().filter(|c|c.rank.is_some()).count(),simulation.characters.values().filter(|c|c.reputation.is_some()).count(),simulation.characters.values().filter(|c|c.no_random).count());
        for (id,c) in simulation.characters.iter().filter(|(_,c)|c.no_random){println!("XRAY_NPC_NAMED: id={id}; specific={}; profile={}; name_key={:?}; community={:?}; rank={:?}; reputation={:?}; visual={:?}",c.specific_id,c.profile_id,c.name_key,c.community,c.rank,c.reputation,c.visual);}
        let unique_identities=npc_profiles.values().filter(|(id,_)|!id.is_empty()).map(|(id,_)|id).collect::<std::collections::BTreeSet<_>>().len();
        println!("XRAY_NPC_IDENTITIES: profiles={}; specific={}; unique={}",npc_profiles.len(),npc_profiles.values().filter(|(id,_)|!id.is_empty()).count(),unique_identities);
        let identity=simulation.agents.iter().map(|a|{let id=a.seed.id;let mut names=Vec::new();if let Some(n)=spawn_names.get(&id){names.push(n.clone());}if let Some((specific,profile))=npc_profiles.get(&id){names.push(specific.clone());names.push(profile.clone());}(id,names)}).collect::<Vec<_>>();
        for (id,names) in identity{simulation.set_job_names(id,names);}
        let (homes,home_conflicts)=xray_alife::population::authored_homes(assignments);
        let assigned=homes.into_iter().filter(|&(id,node)|simulation.assign_terrain(id,node)).count();
        // Keep ambiguous authored references out of heuristic home assignment.
        let named_homes=simulation.assign_exclusive_homes_except(&jobs,&home_conflicts);
        let nearby=simulation.agents.iter().filter(|a|a.seed.id&0x8000_0000==0&&a.seed.squad.is_none()&&!home_conflicts.contains(&a.seed.id)&&simulation.assigned_terrain(a.seed.id).is_none()&&!simulation.characters.get(&a.seed.id).is_some_and(|c|c.no_random)).filter_map(|a|{
            simulation.terrains.iter().filter(|t|xray_alife::distance(t.position,a.position)<25.).min_by(|x,y|xray_alife::distance(x.position,a.position).total_cmp(&xray_alife::distance(y.position,a.position))).map(|t|(a.seed.id,t.node))
        }).collect::<Vec<_>>();
        let nearby=nearby.into_iter().filter(|&(id,node)|simulation.assign_terrain(id,node)).count();
        println!("XRAY_SMART_HOME: exclusive={named_homes}; nearby_preview={nearby}; conflicting_authored={}",home_conflicts.len());
        let discovered=jobs.len();let job_count=simulation.install_jobs(jobs);let dynamic=simulation.install_logic(logic);println!("XRAY_NPC_LOGIC: active={dynamic}");
        // The entire terrain roster is available now, independent of packet order.
        for origin in &mut squad_origins{
            origin.initial_home=origin.initial_home.filter(|n|simulation.terrains.iter().any(|t|t.node==*n));
        }
        simulation.population=xray_alife::population::Population::from_catalog(&simulation,&objects,squad_origins)?;
        let groups=simulation.population.squads(&simulation);let terrain_state=simulation.population.terrain_states(&simulation);
        let missing=simulation.agents.iter().filter(|a|simulation.population.canonical(a.seed.id).is_none()).count();
        let graph_mapped=simulation.agents.iter().filter(|a|simulation.npc_game_vertex(a.seed.id).is_some()).count();
        println!("XRAY_ALIFE_POPULATION: groups={}; mixed_homes={}; registered_npcs={}; missing_registry={missing}; graph_mapped_npcs={graph_mapped}; terrain_residents={}; vacant_jobs={}",groups.len(),groups.iter().filter(|g|g.mixed_homes).count(),simulation.agents.len()-missing,terrain_state.iter().map(|t|t.residents).sum::<usize>(),terrain_state.iter().map(|t|t.available_jobs).sum::<usize>());
        println!("XRAY_SMART_ASSIGNMENTS: {assigned}; supported_jobs={discovered}; occupied_jobs={job_count}; groups={}",simulation.groups().len());
        let npc_bindings=simulation.agents.iter().filter_map(|a|{
            let binding=field(&a.seed.section,"script_binding")?;
            let binding=binding.trim().trim_matches('"');
            if xray_script::lua::persistent::callback(binding).is_none(){
                eprintln!("XRAY_SCRIPT_BINDING_SKIP: npc={}; invalid authored callback",a.seed.id);return None;
            }
            Some((a.seed.id,binding.to_owned()))
        }).collect::<std::collections::BTreeMap<_,_>>();
        println!("XRAY_SCRIPT_BINDINGS: declared_npcs={}; modules={}",npc_bindings.len(),npc_bindings.values().filter_map(|p|xray_script::lua::persistent::callback(p).map(|(m,_)|m)).collect::<std::collections::BTreeSet<_>>().len());
        let actor_binding=objects.unique_root_actor().and_then(|id|objects.record(id)).and_then(|r|field(&r.section,"script_binding")).map(|v|v.trim().trim_matches('"').to_owned()).filter(|v|xray_script::lua::persistent::callback(v).is_some());
        println!("XRAY_ACTOR_SCRIPT_BINDING: {:?}",actor_binding);
        Ok(AlifeData{game,simulation,level_id,objects,squads,generated,unresolved_squads,skipped_objects,actor_custom_data,changers,zones,npc_profiles,npc_bindings,actor_binding,story_objects})
    }
}
#[cfg(test)]
mod tests{use super::*;#[test]fn config_members(){assert_eq!(list(" a, b, ,\"c\" "),vec!["a","b","c"]);}}

fn authored_zone(shapes:&[xrf_spawn::Shape],m:[f32;16])->Option<xray_script::campaign::Zone>{
    use xray_script::campaign::{Zone,Volume};
    use xrf_spawn::Shape;
    if m.iter().any(|v|!v.is_finite())||shapes.is_empty()||shapes.len()>255{return None;}
    let rotate=|p:[f32;3]|-> [f32;3]{std::array::from_fn(|i|m[i]*p[0]+m[4+i]*p[1]+m[8+i]*p[2])};
    let point=|p:[f32;3]|-> [f32;3]{let v=rotate(p);std::array::from_fn(|i|v[i]+m[12+i])};
    let volumes=shapes.iter().map(|s|match s{
        Shape::Sphere(v)=>Volume::Sphere{center:point([v.center.x,v.center.y,v.center.z]),radius:v.radius},
        Shape::Box(v)=>Volume::Box{center:point([v.translation.x,v.translation.y,v.translation.z]),
            axes:[rotate([v.x_axis.x,v.x_axis.y,v.x_axis.z]),rotate([v.y_axis.x,v.y_axis.y,v.y_axis.z]),rotate([v.z_axis.x,v.z_axis.y,v.z_axis.z])]},
    }).collect();
    let zone=Zone{volumes};zone.valid().then_some(zone)
}

fn safe_component(s:&str)->bool{!s.is_empty()&&s.len()<=128&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'@')}
fn exclusive_path(value:&str)->Option<String>{
    let p=value.trim().trim_matches('"').replace('/',"\\");
    if p.len()>240||!p.ends_with(".ltx")||p.split('\\').any(|s|s.is_empty()||s=="."||s==".."||!s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'.'||b==b'@')){return None;}
    Some(if p.starts_with("scripts\\"){p}else{format!("scripts\\{p}")})
}
fn exact_suitable(value:&str)->Option<&str>{
    let v=value.trim().strip_prefix("{=check_npc_name(")?;
    let (name,tail)=v.split_once(")}")?;
    // Accept the exact predicate alone or its explicit true/false condlist.
    if !matches!(tail.trim(),""|"true"|"true, false"|"true,false"){return None;}
    let name=name.trim();safe_component(name).then_some(name)
}
impl Installation{
    /// Initial walker-only jobs with an exact NPC-name condition and an
    /// unambiguous original path. No dynamic scheme or suitability guessing.
    fn smart_jobs(&self,level:&str,terrains:&[Terrain],patrols:&[Patrol],cover_paths:&std::collections::BTreeMap<String,usize>,covers:&std::collections::BTreeMap<String,xray_alife::SmartCover>,stationary_paths:&std::collections::BTreeMap<u32,usize>)->(Vec<xray_alife::Job>,std::collections::HashMap<(u32,String),xray_alife::logic::Scheme>){
        let Ok(project)=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default())else{return Default::default();};
        let mut jobs=Vec::new();let mut schemes=std::collections::HashMap::new();let mut inspected=0usize;let mut unsupported=0usize;
        for terrain in terrains.iter().take(512){
            if !safe_component(&terrain.name){continue;}
            let path=format!("scripts\\{level}\\smart\\{}.ltx",terrain.name);
            let Ok(config)=project.config_path(&path).and_then(|p|project.read_resolution(&p))else{continue;};
            if config.ltx.section("smart_terrain").is_none(){continue;}
            let Some(exclusive)=config.ltx.section("exclusive")else{continue;};
            for (key,value) in exclusive.iter().take(64){
                if inspected>=1024{return (jobs,schemes);}inspected+=1;
                if !safe_component(key){continue;}
                let Some(path)=exclusive_path(value)else{continue;};
                let Ok(c)=project.config_path(&path).and_then(|p|project.read_resolution(&p))else{continue;};
                let logic=format!("logic@{key}");
                let Some(section)=c.ltx.get_from(&logic,"suitable").and_then(exact_suitable)else{continue;};
                let Some(active)=c.ltx.get_from(&logic,"active").map(str::trim).filter(|v|v.starts_with("walker@")||v.starts_with("camper@")||v.starts_with("animpoint@")||v.starts_with("remark@"))else{continue;};
                let patrol=if active.starts_with("remark@"){
                    let Some(&i)=stationary_paths.get(&terrain.node)else{continue;};i
                }else if active.starts_with("animpoint@"){
                    let Some(name)=c.ltx.get_from(active,"cover_name").map(str::trim)else{continue;};
                    let Some(&i)=cover_paths.get(name)else{continue;};i
                }else{
                    let Some(walk)=c.ltx.get_from(active,"path_walk").map(str::trim).filter(|v|safe_component(v))else{continue;};
                    let qualified=format!("{}_{walk}",terrain.name);
                    let mut matches=patrols.iter().enumerate().filter(|(_,p)|p.name==qualified||p.name==walk);
                    let Some((i,_))=matches.next()else{continue;};if matches.next().is_some(){continue;}i
                };
                let Some(priority)=c.ltx.get_from(&logic,"prior").and_then(|v|v.trim().parse::<i32>().ok())else{continue;};
                jobs.push(xray_alife::Job{name:key.to_owned(),terrain:terrain.node,section:section.to_owned(),patrol,priority});
                // Walk the reachable subset only. Unsupported transitions
                // retain the previous static job rather than guessing effects.
                let mut pending=vec![active.to_owned()];let mut states=std::collections::BTreeMap::new();let mut valid=true;
                while let Some(state)=pending.pop(){
                    if states.contains_key(&state){continue;}
                    if states.len()>=64{valid=false;break;}
                    let Some(rows)=c.ltx.section(&state)else{valid=false;break;};
                    let kind=state.split('@').next().unwrap_or("");
                    let mut cover=None;let mut animation=None;let mut animation_loop=false;
                    let path=match kind{
                        "walker"|"camper"=>{
                            let Some(walk)=c.ltx.get_from(&state,"path_walk").map(str::trim).filter(|v|safe_component(v))else{valid=false;break;};
                            let qualified=format!("{}_{walk}",terrain.name);
                            let mut found=patrols.iter().enumerate().filter(|(_,p)|p.name==qualified||p.name==walk);
                            let Some((i,_))=found.next()else{valid=false;break;};if found.next().is_some(){valid=false;break;}Some(i)
                        },
                        "remark"=>{
                            // Only exact motion names are used by the renderer;
                            // retail logical state aliases are not guessed.
                            if let Some(name)=c.ltx.get_from(&state,"anim").map(str::trim).filter(|n|xray_alife::animation::valid_name(n)){
                                if let Some(clip)=xray_alife::animation::idle_alias(name){animation=Some(clip.to_owned());animation_loop=true;}else{animation=Some(name.to_owned());}
                            }None
                        },
                        "animpoint"=>{
                            let Some(name)=c.ltx.get_from(&state,"cover_name").map(str::trim)else{valid=false;break;};
                            let Some(&i)=cover_paths.get(name)else{valid=false;break;};cover=Some(name.to_owned());
                            if let Some(c)=covers.get(name){animation=xray_alife::animation::idle_alias(&c.description).filter(|_|c.description.starts_with("animpoint_")).map(str::to_owned);animation_loop=animation.is_some();}Some(i)
                        },
                        _=>{valid=false;break;}
                    };
                    let mut rules=Vec::new();
                    for (k,v) in rows.iter(){
                        if !k.starts_with("on_"){continue;}
                        // An unknown branch must not become an unconditional
                        // transition. Retain the supported state and omit this
                        // entire rule group, reporting the lost behavior.
                        let Some(branches)=parse_npc_rules(k,v)else{unsupported+=1;continue;};
                        if rules.len()+branches.len()>32{valid=false;break;}
                        for rule in branches{pending.push(rule.target.clone());rules.push(rule);}
                    }
                    if !valid{break;}
                    states.insert(state,xray_alife::logic::State{patrol:path,rules,cover,animation,animation_loop});
                }
                if valid{let scheme=xray_alife::logic::Scheme{initial:active.to_owned(),states};if scheme.valid(patrols.len()){schemes.insert((terrain.node,key.to_owned()),scheme);}}
            }
        }
        println!("XRAY_NPC_SCHEMES: supported={}; unsupported_rule_groups={unsupported}",schemes.len());
        (jobs,schemes)
    }
}
#[cfg(test)]
mod smart_job_import_tests{
    use super::*;
    #[test]fn exact_condition_only(){assert_eq!(exact_suitable("{=check_npc_name(named_npc)}"),Some("named_npc"));assert!(exact_suitable("{=check_npc_name(named_npc) +flag}").is_none());assert_eq!(exact_suitable("{=check_npc_name(named_npc)} true, false"),Some("named_npc"));assert!(exact_suitable("{=check_npc_name(named_npc)} false").is_none());}
    #[test]fn config_reference(){assert_eq!(exclusive_path("zaton/test.ltx").as_deref(),Some("scripts\\zaton\\test.ltx"));assert!(exclusive_path("../test.ltx").is_none());}
}

fn parse_npc_rule(key:&str,value:&str)->Option<xray_alife::logic::Rule>{
    let numbered=|prefix:&str|key.strip_prefix(prefix).is_some_and(|s|s.bytes().all(|b|b.is_ascii_digit()));
    let mut signal=None;let mut game_after=None;
    let (after,text)=if numbered("on_signal"){
        let (name,rest)=value.split_once('|')?;let name=name.trim();if !xray_alife::logic::valid_signal(name){return None;}signal=Some(name.to_owned());(0.,rest.trim())
    }else if numbered("on_game_timer"){
        let (seconds,rest)=value.split_once('|')?;let n=seconds.trim().parse::<f32>().ok()?;
        if !n.is_finite()||n<0.||n>1.0e9{return None;}game_after=Some(n);(0.,rest.trim())
    }else if numbered("on_timer"){
        let (ms,rest)=value.split_once('|')?;let n=ms.trim().parse::<f32>().ok()?/1000.;
        if !n.is_finite()||n<0.{return None;}(n,rest.trim())
    }else if numbered("on_info"){(0.,value.trim())}else{return None;};
    let (conditions,target)=if let Some(rest)=text.strip_prefix('{'){let (c,t)=rest.split_once('}')?;(c,t.trim())}else{("",text)};
    if !safe_component(target)||!target.contains('@'){return None;}
    let mut required=Vec::new();let mut absent=Vec::new();
    for token in conditions.split_whitespace(){
        let (dst,id)=if let Some(id)=token.strip_prefix('+'){(&mut required,id)}else if let Some(id)=token.strip_prefix('-'){(&mut absent,id)}else{return None;};
        if !safe_component(id)||dst.len()>=16{return None;}dst.push(id.to_owned());
    }
    if required.len()+absent.len()>16{return None;}
    Some(xray_alife::logic::Rule{target:target.to_owned(),after,game_after,required,absent,signal})
}
#[cfg(test)]
mod npc_rule_tests{
    use super::*;
    #[test]fn info_and_timer(){let r=parse_npc_rule("on_info2","{+ready -done} remark@wait").unwrap();assert_eq!(r.required,vec!["ready"]);assert_eq!(r.absent,vec!["done"]);assert_eq!(parse_npc_rule("on_timer","500 | walker@start").unwrap().after,0.5);}
    #[test]fn reject_unknown(){assert!(parse_npc_rule("on_signal","start | walker@start").is_some());assert!(parse_npc_rule("on_signal","bad signal | walker@start").is_none());assert!(parse_npc_rule("on_info","{=unknown} walker@start").is_none());assert!(parse_npc_rule("on_info","walker@start %+flag%").is_none());}
}

#[cfg(test)]
mod signal_import_tests{
    use super::*;
    #[test]fn authored_signal_gate(){
        let r=parse_npc_rule("on_signal2","arrived | {+ready} remark@wait").unwrap();assert_eq!(r.signal.as_deref(),Some("arrived"));assert_eq!(r.required,vec!["ready"]);
    }
}

 // First matching branch wins; unsupported conditions/effects invalidate
 // the whole group. Only simple comma-separated state destinations.
fn parse_npc_rules(key:&str,value:&str)->Option<Vec<xray_alife::logic::Rule>>{
    if value.len()>4096{return None;}
    if !value.contains(','){return Some(vec![parse_npc_rule(key,value)?]);}
    let numbered=|prefix:&str|key.strip_prefix(prefix).is_some_and(|s|s.bytes().all(|b|b.is_ascii_digit()));
    let (prefix,body)=if numbered("on_info"){(String::new(),value)}else if numbered("on_timer")||numbered("on_game_timer")||numbered("on_signal"){
        let (head,body)=value.split_once('|')?;(format!("{head}|"),body)
    }else{return None;};
    let mut rules=Vec::new();
    for branch in body.split(','){
        if rules.len()>=16{return None;}
        let r=parse_npc_rule(key,&format!("{prefix}{}",branch.trim()))?;
        if rules.last().is_some_and(|previous:&xray_alife::logic::Rule|previous.required.is_empty()&&previous.absent.is_empty()){return None;}
        rules.push(r);
    }
    Some(rules)
}
#[cfg(test)]
mod condlist_0590_tests{
    use super::*;
    #[test]fn ordered_branches(){
        let rules=parse_npc_rules("on_info","{+ready} remark@ready, {-ready} walker@wait").unwrap();
        assert_eq!(rules[0].required,vec!["ready"]);assert_eq!(rules[1].target,"walker@wait");
    }
    #[test]fn game_timer_uses_seconds(){
        let r=parse_npc_rules("on_game_timer2","30 | {+ready} remark@ready, walker@wait").unwrap();
        assert_eq!(r.len(),2);assert!(r.iter().all(|v|v.after==0.&&v.game_after==Some(30.)));
        assert!(parse_npc_rule("on_game_timer","NaN | walker@wait").is_none());
    }
    #[test]fn timer_shared_by_branches(){
        let rules=parse_npc_rules("on_timer","500 | {+ready} remark@ready, walker@wait").unwrap();
        assert_eq!(rules.len(),2);assert!(rules.iter().all(|r|r.after==0.5));
    }
    #[test]fn unknown_branch_fails_closed(){
        assert!(parse_npc_rules("on_info","{=unknown} remark@ready, walker@wait").is_none());
        assert!(parse_npc_rules("on_info","walker@wait, {+ready} remark@ready").is_none());
    }
}
