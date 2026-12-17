//! Level-local population and job allocation. Authored IDs are kept distinct
//! from generated startup groups. No arbitrary cross-level teleportation.
use std::collections::{BTreeMap,BTreeSet};
use std::sync::Arc;
use xray_game::objects::{Catalog,ObjectId,Class};
use super::{GameGraph,Simulation};

#[derive(Clone,Debug)]
pub struct SquadOrigin{pub key:u32,pub section:String,pub placed:Option<ObjectId>,pub initial_home:Option<u32>}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct SquadState{pub key:u32,pub members:Vec<ObjectId>,pub online:usize,pub home:Option<u32>,pub mixed_homes:bool}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct TerrainState{pub node:u32,pub residents:usize,pub online:usize,pub occupied_jobs:usize,pub available_jobs:usize}
#[derive(Default)]
pub struct Population{
    origins:BTreeMap<u32,SquadOrigin>,
    members:BTreeMap<u32,ObjectId>,
}
impl Population{
    pub fn from_catalog(sim:&Simulation,catalog:&Catalog,origins:Vec<SquadOrigin>)->Result<Self,String>{
        let mut result=Self::default();
        for origin in origins{
            if origin.section.is_empty()||origin.section.len()>1024||origin.placed.is_some_and(|id|!catalog.record(id).is_some_and(|r|r.class==Class::Squad))||origin.initial_home.is_some_and(|n|!sim.terrains.iter().any(|t|t.node==n))||result.origins.contains_key(&origin.key){
                return Err("invalid or duplicate squad origin".into());
            }
            result.origins.insert(origin.key,origin);
        }
        for a in &sim.agents{
            if let Some(id)=catalog.npc(a.seed.id){result.members.insert(a.seed.id,id);}
        }
        Ok(result)
    }
    pub fn canonical(&self,id:u32)->Option<ObjectId>{self.members.get(&id).copied()}
    pub fn origin(&self,key:u32)->Option<&SquadOrigin>{self.origins.get(&key)}
    pub fn squads(&self,sim:&Simulation)->Vec<SquadState>{
        sim.groups().into_iter().map(|g|{
            let mut homes=BTreeSet::new();
            for id in &g.members{homes.insert(sim.assigned_terrain(*id));}
            let mixed_homes=homes.len()>1;
            let home=if mixed_homes{None}else{homes.into_iter().next().flatten()};
            let members=g.members.iter().filter_map(|id|self.canonical(*id)).collect();
            SquadState{key:g.key,members,online:g.online,home,mixed_homes}
        }).collect()
    }
    pub fn terrain_states(&self,sim:&Simulation)->Vec<TerrainState>{
        let mut states=BTreeMap::new();
        for t in &sim.terrains{states.entry(t.node).or_insert(TerrainState{node:t.node,residents:0,online:0,occupied_jobs:0,available_jobs:0});}
        for a in &sim.agents{
            if let Some(t)=sim.assigned_terrain(a.seed.id).and_then(|n|states.get_mut(&n)){
                t.residents+=1;t.online+=usize::from(a.online);
            }
        }
        for (i,j) in sim.jobs.iter().enumerate(){
            if let Some(t)=states.get_mut(&j.terrain){
                if sim.job_by_agent.values().any(|v|*v==i){t.occupied_jobs+=1;}else{t.available_jobs+=1;}
            }
        }
        states.into_values().collect()
    }
}

/// Compact level-node to game-vertex mapping. Invalid/unreachable cross-table
/// cells are represented by NONE, never guessed from Euclidean distance.
pub struct WorldGraph{graph:Arc<GameGraph>,level:u8,cells:Vec<u32>}
impl WorldGraph{
    pub fn new(graph:Arc<GameGraph>,level:u8,node_count:usize,rows:impl IntoIterator<Item=(u16,f32)>)->Result<Self,String>{
        if node_count>4_000_000{return Err("cross table exceeds node budget".into());}
        let mut cells=Vec::with_capacity(node_count);
        for (id,distance) in rows{
            if cells.len()>=node_count{return Err("cross table length mismatch".into());}
            let v=if distance.is_finite()&&distance>=0.&&graph.vertices.get(usize::from(id)).is_some_and(|v|v.level==level){u32::from(id)}else{u32::MAX};
            cells.push(v);
        }
        if cells.len()!=node_count{return Err("cross table length mismatch".into());}
        Ok(Self{graph,level,cells})
    }
    pub fn vertex(&self,node:u32)->Option<u16>{u16::try_from(*self.cells.get(node as usize)?).ok()}
    pub fn mapped_nodes(&self)->usize{self.cells.iter().filter(|v|**v!=u32::MAX).count()}
    pub fn level(&self)->u8{self.level}
    /// Planning only: local motion still follows the validated level graph.
    pub fn route_from_node(&self,node:u32,goal:u16)->Option<Vec<u16>>{self.graph.route(self.vertex(node)?,goal)}
}

/// Accept a startup row only when exactly one named terrain matches and
/// its orientation is unambiguous. Case-insensitive X-Ray name matching.
pub fn startup_target<'a,'b>(terrains:&'a [super::Terrain],left:&'b str,right:&'b str)->Option<(&'a super::Terrain,&'b str)>{
    fn matches<'a>(terrains:&'a [super::Terrain],name:&str)->Vec<&'a super::Terrain>{
        terrains.iter().filter(|t|t.name.eq_ignore_ascii_case(name)).take(2).collect()
    }
    let a=matches(terrains,left);let b=matches(terrains,right);
    match (a.as_slice(),b.as_slice()){
        ([],[terrain]) if !left.is_empty()=>Some((*terrain,left)),
        ([terrain],[]) if !right.is_empty()=>Some((*terrain,right)),
        _=>None,
    }
}
/// Reject conflicting authored home references rather than silently letting
/// the last row win. Repeated identical rows are deduplicated.
pub fn authored_homes(rows:impl IntoIterator<Item=(u32,u32)>)->(BTreeMap<u32,u32>,BTreeSet<u32>){
    let mut homes=BTreeMap::new();let mut conflicts=BTreeSet::new();
    for (id,node) in rows{
        if conflicts.contains(&id){continue;}
        if homes.insert(id,node).is_some_and(|old|old!=node){homes.remove(&id);conflicts.insert(id);}
    }
    (homes,conflicts)
}
/// Deterministic preview of npc_in_squad: accepts a count or inclusive
/// min,max range. Original RNG is not emulated. Existing eight-member cap
/// is preserved to keep IDs/save namespaces and simulation budgets stable.
pub fn population_count(value:&str,seed:u32)->Option<usize>{
    let mut parts=value.trim().trim_matches('"').split(',');
    let min=parts.next()?.trim().parse::<usize>().ok()?;
    let max=match parts.next(){Some(v)=>v.trim().parse::<usize>().ok()?,None=>min};
    if parts.next().is_some()||min>max||max>1024{return None;}
    let min=min.min(8);let max=max.min(8);
    let mix=seed.wrapping_mul(0x9e3779b9).rotate_left(13)^0x85ebca6b;
    Some(min+(mix as usize)%(max-min+1))
}

/// Priority-ordered maximum matching of vacancies. A later vacancy may
/// move an earlier provisional assignment to another eligible agent, never
/// displacing an occupied job or leaving the earlier vacancy unmatched.
pub(super) fn match_vacancies(candidates:&[(usize,Vec<usize>)])->Vec<(usize,usize)>{
    fn augment(job:usize,rows:&[(usize,Vec<usize>)],assigned:&mut BTreeMap<usize,usize>,seen:&mut BTreeSet<usize>)->bool{
        // Prefer a free candidate before moving an earlier provisional
        // assignment. This keeps stable ordering for equivalent jobs.
        for &agent in &rows[job].1{
            if !seen.contains(&agent)&&!assigned.contains_key(&agent){
                seen.insert(agent);assigned.insert(agent,job);return true;
            }
        }
        for &agent in &rows[job].1{
            if !seen.insert(agent){continue;}
            if assigned.get(&agent).copied().is_none_or(|old|augment(old,rows,assigned,seen)){
                assigned.insert(agent,job);return true;
            }
        }false
    }
    let mut assigned=BTreeMap::new();
    let available=candidates.iter().flat_map(|(_,ids)|ids.iter().copied()).collect::<BTreeSet<_>>().len();
    for job in 0..candidates.len(){
        if assigned.len()==available{break;}
        augment(job,candidates,&mut assigned,&mut BTreeSet::new());
    }
    let mut result=assigned.into_iter().map(|(agent,job)|(candidates[job].0,agent)).collect::<Vec<_>>();
    result.sort_unstable();result
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{GameVertex,Navigation,Node,NONE,Terrain,Seed};
    #[test]fn startup_orientation_requires_unique_terrain(){
        let t=|name:&str,node|Terrain{name:name.into(),position:[0.;3],node};
        let terrains=[t("home",1),t("other",2)];
        assert_eq!(startup_target(&terrains,"squad","HOME").map(|(t,s)|(t.node,s)),Some((1,"squad")));
        assert_eq!(startup_target(&terrains,"home","squad").map(|(t,s)|(t.node,s)),Some((1,"squad")));
        assert!(startup_target(&terrains,"home","other").is_none());
        let ambiguous=[t("home",1),t("HOME",2)];assert!(startup_target(&ambiguous,"squad","home").is_none());
    }
    #[test]fn conflicting_authored_homes_are_quarantined(){
        let (homes,bad)=authored_homes([(1,4),(1,4),(2,5),(2,6),(2,5),(3,7)]);
        assert_eq!(homes,BTreeMap::from([(1,4),(3,7)]));assert_eq!(bad,BTreeSet::from([2]));
    }
    #[test]fn ranges_are_bounded_and_deterministic(){
        assert_eq!(population_count("3",0),Some(3));assert_eq!(population_count("9, 12",0),Some(8));
        assert_eq!(population_count("2,1",0),None);assert_eq!(population_count("1,2,3",0),None);
        let counts=(0..64).map(|i|population_count("2,4",i).unwrap()).collect::<BTreeSet<_>>();
        assert_eq!(counts,BTreeSet::from([2,3,4]));
    }
    #[test]fn vacancy_matching_preserves_priority(){
        assert_eq!(match_vacancies(&[(0,vec![0,1]),(1,vec![0]),(2,vec![0])]),vec![(0,1),(1,0)]);
        assert_eq!(match_vacancies(&[(1,vec![3]),(2,vec![3])]),vec![(1,3)]);
        assert_eq!(match_vacancies(&[(0,vec![0,1]),(1,vec![0,1])]),vec![(0,0),(1,1)]);
    }
    #[test]fn cross_table_uses_global_graph_and_rejects_bad_cells(){
        let graph=Arc::new(GameGraph::new(vec![
            GameVertex{level:1,position:[0.;3],level_node:0,edges:vec![(1,5.)]},
            GameVertex{level:2,position:[0.;3],level_node:0,edges:vec![]},
        ]).unwrap());
        let w=WorldGraph::new(graph.clone(),1,3,[(0,0.),(1,1.),(0,f32::NAN)]).unwrap();
        assert_eq!(w.mapped_nodes(),1);assert_eq!(w.route_from_node(0,1),Some(vec![0,1]));
        assert_eq!(w.vertex(1),None);assert_eq!(w.vertex(2),None);
        assert!(WorldGraph::new(graph,1,1,[]).is_err());
    }
    #[test]fn registry_group_and_home_projection(){
        let nav=Navigation::new(vec![Node{position:[0.;3],links:[NONE;4]}]).unwrap();
        let seed=Seed{id:0x80000000,squad:None,section:"npc".into(),visual:None,position:[0.;3],node:0};
        let mut s=Simulation::new(nav,vec![Terrain{name:"home".into(),position:[0.;3],node:0}],vec![],vec![seed]);
        assert!(s.assign_terrain(0x80000000,0));
        let mut c=Catalog::default();let id=c.bind_npc(0x80000000,"npc",None,None).unwrap();
        let p=Population::from_catalog(&s,&c,vec![SquadOrigin{key:0x80000000,section:"squad".into(),placed:None,initial_home:Some(0)}]).unwrap();
        assert_eq!(p.squads(&s)[0].members,vec![id]);assert_eq!(p.squads(&s)[0].home,Some(0));
        assert_eq!(p.terrain_states(&s)[0].residents,1);
    }
}
