//! Import the original graph and authored local AI links without altering the installation.
use super::{Installation,err};
use xray_alife::{Navigation,Node,NONE,GameGraph,GameVertex,Terrain,Patrol,Seed,Simulation};
use xrf_spawn::{SpawnFile,AlifeClass,AlifeObjectInherited};
use xrf_chunk::ChunkReader;
use xrf_vfs::XrayAssetType;
use xrf_ltx_project::{LtxProject,LtxProjectOptions};

pub struct AlifeData{
    pub game:GameGraph,pub simulation:Simulation,pub level_id:u8,
    pub squads:usize,pub generated:usize,pub unresolved_squads:usize,pub skipped_objects:usize,
}
fn list(value:&str)->Vec<String>{value.split(',').map(|s|s.trim().trim_matches('"')).filter(|s|!s.is_empty()).map(str::to_owned).take(16).collect()}
impl Installation{
    pub fn load_alife(&self,level:&str)->Result<AlifeData,String>{
        if level.is_empty()||level.len()>80||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid level name".into());}
        let asset=self.search.resolve(XrayAssetType::Spawn,"all.spawn").map_err(err)?;
        let path=asset.get_asset().ok_or("all.spawn not found")?.get_logical_path().as_str().to_owned();
        let size=self.search.read_size(&path).ok_or("spawn size unavailable")?;
        if size>256*1024*1024{return Err("spawn exceeds input budget".into());}
        let bytes=self.search.read(&path).map_err(err)?;
        if bytes.len() as u64!=size{return Err("spawn size changed".into());}
        let mut reader=ChunkReader::from_vec(bytes).map_err(err)?;
        let chunks=reader.read_children().map_err(err)?;
        let graph=SpawnFile::read_graphs_from_chunks(&chunks).map_err(err)?;
        let level_id=graph.levels.iter().find(|l|l.name.eq_ignore_ascii_case(level)).ok_or("level missing in embedded game graph")?.id;
        let level_view=SpawnFile::read_level_graph_from_chunks(&chunks,level).map_err(err)?;
        let placed=SpawnFile::read_level_objects_from_chunks(&chunks,level).map_err(err)?;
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
        let game=GameGraph::new(graph.vertices.iter().map(|v|->Result<GameVertex,String>{
            let edges=graph.get_edges(v).ok_or("invalid game vertex edge range")?;
            Ok(GameVertex{level:v.level_id,position:[v.level_point.x,v.level_point.y,v.level_point.z],level_node:v.level_vertex_id,edges:edges.iter().map(|e|(e.game_vertex_id,e.distance)).collect()})
        }).collect::<Result<Vec<_>,_>>()?)?;
        let mut patrols=Vec::new();
        for p in level_view.patrols.into_iter().take(8192){
            if p.points.is_empty()||p.points.len()>4096{continue;}
            let ids=p.points.iter().map(|p|p.level_vertex_id).collect::<Vec<_>>();
            if p.points.iter().any(|p|game.vertices.get(p.game_vertex_id as usize).is_none_or(|v|v.level!=level_id))||ids.iter().any(|&n|nav.position(n).is_none()){continue;}
            let links=p.links.iter().flat_map(|l|l.links.iter().map(move |(to,_)|(l.index as usize,*to as usize))).filter(|(a,b)|*a<ids.len()&&*b<ids.len()).collect();
            patrols.push(Patrol{name:p.name,nodes:ids,links});
        }
        let mut terrains=Vec::new();
        let mut seeds=Vec::new();
        let mut squads=0;let mut generated=0;let mut unresolved_squads=0;
        // Real section names and visual fields, read through the mounted config tree.
        let configs=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let system=configs.system_ltx().map_err(err);
        let squad_cfg=configs.config_path("misc\\squad_descr.ltx").and_then(|p|configs.read_resolution(&p)).ok();
        if let Err(e)=&system{eprintln!("system config unavailable: {e}");}
        let field=|section:&str,key:&str|->Option<String>{
            squad_cfg.as_ref().and_then(|c|c.ltx.get_from(section,key)).or_else(||system.as_ref().ok().and_then(|c|c.ltx.get_from(section,key))).map(str::to_owned)
        };
        let skipped_objects=placed.skipped.len();
        for (i,o) in placed.objects.iter().enumerate(){
            let h=&o.header;let pos=[h.position.x,h.position.y,h.position.z];
            let node=o.inherited.get_abstract().map(|a|a.level_vertex_id).unwrap_or(NONE);
            let class=o.inherited.get_class();
            if class==AlifeClass::SeSmartTerrain{
                if let Some(node)=nav.anchor(node,pos){terrains.push(Terrain{name:h.name.clone(),position:pos,node});}
            }
            if matches!(class,AlifeClass::SeStalker|AlifeClass::SeMonster|AlifeClass::CseAlifeTrader)&&!h.has_parent(){
                if seeds.len()<128{
                    let visual=o.inherited.get_visual().filter(|s|!s.is_empty()).map(str::to_owned).or_else(||field(&h.section,"visual"));
                    seeds.push(Seed{id:(i as u32)*16,squad:None,section:h.section.clone(),visual,position:pos,node});
                }
            }
            if let AlifeObjectInherited::SimSquadScripted(squad)=&o.inherited{
                squads+=1;
                // Existing member ids are not regenerated. Scripted population is intentionally not guessed.
                if !squad.base.members.is_empty(){unresolved_squads+=1;continue;}
                let members=field(&h.section,"npc").map(|s|list(&s)).unwrap_or_default();
                let members=if members.is_empty(){
                    let choices=field(&h.section,"npc_random").map(|s|list(&s)).unwrap_or_default();
                    let count=field(&h.section,"npc_in_squad").and_then(|s|s.split(',').next()?.trim().parse::<usize>().ok()).unwrap_or(0).min(8);
                    if choices.is_empty(){Vec::new()}else{(0..count).map(|j|choices[(i+j)%choices.len()].clone()).collect()}
                }else{members};
                if members.is_empty(){unresolved_squads+=1;continue;}
                let mut added=0;
                for (j,section) in members.into_iter().take(8).enumerate(){
                    if seeds.len()>=128{break;}
                    if field(&section,"class").is_none(){continue;}
                    // Spread on actual linked nodes; never invent a path across unlinked cells.
                    let Some(anchor)=nav.anchor(node,pos) else{continue;};
                    let n=if j==0{anchor}else{nav.links(anchor).nth((j-1)%4).unwrap_or(anchor)};
                    let position=nav.position(n).unwrap_or(pos);
                    if seeds.iter().any(|s|s.position==position){continue;}
                    seeds.push(Seed{id:(i as u32)*16+j as u32+1,squad:Some(h.spawn_id),visual:field(&section,"visual"),section,position,node:n});
                    generated+=1;added+=1;
                }
                if added==0{unresolved_squads+=1;}
            }
        }
        let simulation=Simulation::new(nav,terrains,patrols,seeds);
        Ok(AlifeData{game,simulation,level_id,squads,generated,unresolved_squads,skipped_objects})
    }
}
#[cfg(test)]
mod tests{use super::*;#[test]fn config_members(){assert_eq!(list(" a, b, ,\"c\" "),vec!["a","b","c"]);}}
