#![forbid(unsafe_code)]
//! Non-combat, bounded level-local simulation. No scripting or cross-level transfer.
use std::{cmp::Ordering,collections::{BinaryHeap,HashMap}};
use xray_game::Motion;
pub type Point=[f32;3];
pub const NONE:u32=u32::MAX;
/// NPC ID, next node, route goal, edge progress, optional root mode/distance.
pub type SavedMotion=(u32,u32,u32,f32,Option<(bool,f32)>);
const MAX_NODES:usize=4_000_000;
pub fn distance(a:Point,b:Point)->f32{a.iter().zip(b).map(|(x,y)|(x-y).powi(2)).sum::<f32>().sqrt()}
fn turn_toward(current:f32,target:f32,max_step:f32)->f32{
    let diff=(target-current+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;
    (current+diff.clamp(-max_step,max_step)).rem_euclid(std::f32::consts::TAU)
}
pub fn spawn_separated(a:Point,b:Point)->bool{
    (a[1]-b[1]).abs()>=1.78||(a[0]-b[0]).hypot(a[2]-b[2])>=0.85
}
fn valid(p:Point)->bool{p.iter().all(|v|v.is_finite()&&v.abs()<1.0e6)}
#[derive(Clone,Copy,Debug)]
pub struct Node{pub position:Point,pub links:[u32;4]}
/// Static directed graph: cache only unconstrained, deterministic A* queries.
type RouteKey=(u32,u32,usize);
#[derive(Default)]
struct RouteCache{rows:std::collections::VecDeque<(RouteKey,Option<Vec<u32>>)>,nodes:usize}
impl RouteCache{
    fn get(&mut self,key:RouteKey)->Option<Option<Vec<u32>>>{
        let i=self.rows.iter().position(|r|r.0==key)?;
        let row=self.rows.remove(i)?;let result=row.1.clone();self.rows.push_back(row);Some(result)
    }
    fn insert(&mut self,key:RouteKey,route:Option<Vec<u32>>){
        const MAX_ENTRIES:usize=128;const MAX_CACHED_NODES:usize=32768;
        let n=route.as_ref().map_or(0,Vec::len);if n>MAX_CACHED_NODES{return;}
        if let Some(i)=self.rows.iter().position(|r|r.0==key){
            if let Some((_,old))=self.rows.remove(i){self.nodes-=old.as_ref().map_or(0,Vec::len);}
        }
        while self.rows.len()>=MAX_ENTRIES||self.nodes+n>MAX_CACHED_NODES{
            let Some((_,old))=self.rows.pop_front()else{break;};self.nodes-=old.as_ref().map_or(0,Vec::len);
        }
        self.rows.push_back((key,route));self.nodes+=n;
    }
}
pub struct Navigation{nodes:Vec<Node>,routes:std::sync::Mutex<RouteCache>}
#[derive(Clone,Copy)]
struct Entry{node:u32,cost:f32,rank:f32}
impl PartialEq for Entry{fn eq(&self,o:&Self)->bool{self.node==o.node&&self.rank.total_cmp(&o.rank)==Ordering::Equal&&self.cost.total_cmp(&o.cost)==Ordering::Equal}}
impl Eq for Entry{}
impl Ord for Entry{fn cmp(&self,o:&Self)->Ordering{o.rank.total_cmp(&self.rank).then_with(||o.cost.total_cmp(&self.cost)).then_with(||o.node.cmp(&self.node))}}
impl PartialOrd for Entry{fn partial_cmp(&self,o:&Self)->Option<Ordering>{Some(self.cmp(o))}}
impl Navigation{
    pub fn new(nodes:Vec<Node>)->Result<Self,String>{
        if nodes.is_empty()||nodes.len()>MAX_NODES||nodes.iter().any(|n|!valid(n.position)||n.links.iter().any(|&i|i!=NONE&&i as usize>=nodes.len())){return Err("invalid navigation map".into());}
        Ok(Self{nodes,routes:Default::default()})
    }
    pub fn len(&self)->usize{self.nodes.len()}
    pub fn position(&self,i:u32)->Option<Point>{self.nodes.get(i as usize).map(|n|n.position)}
    pub fn links(&self,i:u32)->impl Iterator<Item=u32>+'_{
        self.nodes.get(i as usize).into_iter().flat_map(|n|n.links).filter(move |&x|x!=NONE&&x!=i)
    }
    pub fn nearest(&self,p:Point,max_distance:f32)->Option<u32>{
        if !valid(p)||!max_distance.is_finite()||max_distance<0.{return None;}
        self.nodes.iter().enumerate().map(|(i,n)|(i,distance(p,n.position))).filter(|(_,d)|*d<=max_distance)
            .min_by(|a,b|a.1.total_cmp(&b.1)).map(|(i,_)|i as u32)
    }
    pub fn anchor(&self,id:u32,p:Point)->Option<u32>{
        if self.position(id).is_some_and(|x|distance(x,p)<=8.){Some(id)}else{self.nearest(p,8.)}
    }
    /// A* over authored directed links, Euclidean cost and admissible Euclidean heuristic.
    /// Bounded directed neighbourhood for initial placement. Distinct nodes
    /// alone are insufficient: adjacent AI cells can overlap actor capsules.
    pub fn spawn_neighbourhood(&self,start:u32,origin:Point,radius:f32)->Vec<u32>{
        if self.position(start).is_none()||!valid(origin)||!radius.is_finite()||radius<=0.{return Vec::new();}
        let mut seen=std::collections::BTreeSet::from([start]);let mut queue=std::collections::VecDeque::from([start]);let mut result=Vec::new();
        while let Some(n)=queue.pop_front(){
            if result.len()>=512{break;}
            let Some(p)=self.position(n)else{continue;};
            if distance(p,origin)>radius|| (p[1]-origin[1]).abs()>0.85{continue;}
            result.push(n);
            for to in self.links(n){if seen.len()<1024&&seen.insert(to){queue.push_back(to);}}
        }
        result.sort_by(|a,b|distance(self.position(*a).unwrap(),origin).total_cmp(&distance(self.position(*b).unwrap(),origin)).then(a.cmp(b)));
        result
    }
    pub fn spawn_node(&self,start:u32,origin:Point,occupied:&[Point],radius:f32)->Option<u32>{
        self.spawn_neighbourhood(start,origin,radius).into_iter().find(|&n|self.position(n).is_some_and(|p|occupied.iter().all(|q|spawn_separated(p,*q))))
    }
    pub fn spawn_node_spaced(&self,start:u32,origin:Point,occupied:&[Point],radius:f32,spacing:f32)->Option<u32>{
        if !spacing.is_finite()||spacing<0.85{return None;}
        self.spawn_neighbourhood(start,origin,radius).into_iter().find(|&n|self.position(n).is_some_and(|p|occupied.iter().all(|q|spawn_separated(p,*q)&&((p[1]-q[1]).abs()>2.|| (p[0]-q[0]).hypot(p[2]-q[2])>=spacing))))
    }
    pub fn route(&self,start:u32,goal:u32,budget:usize)->Option<Vec<u32>>{
        let key=(start,goal,budget.min(30_000));
        if let Ok(mut cache)=self.routes.lock(){if let Some(route)=cache.get(key){return route;}}
        let route=self.route_avoiding(start,goal,key.2,|_,_|false);
        if let Ok(mut cache)=self.routes.lock(){cache.insert(key,route.clone());}
        route
    }
    /// A* with temporary directed edge exclusions. Authored links remain authoritative.
    pub fn route_avoiding(&self,start:u32,goal:u32,budget:usize,mut blocked:impl FnMut(u32,u32)->bool)->Option<Vec<u32>>{
        let target=self.position(goal)?;self.position(start)?;
        if start==goal{return Some(vec![start]);}
        let mut open=BinaryHeap::new();let mut seen=HashMap::<u32,(f32,u32)>::new();
        seen.insert(start,(0.,NONE));open.push(Entry{node:start,cost:0.,rank:distance(self.position(start)?,target)});
        let mut expanded=0;
        while let Some(e)=open.pop(){
            if e.cost>seen.get(&e.node)?.0{continue;}
            if e.node==goal{
                let mut path=vec![goal];let mut node=goal;
                while node!=start{node=seen.get(&node)?.1;path.push(node);if path.len()>4096{return None;}}
                path.reverse();return Some(path);
            }
            if expanded>=budget.min(30_000){return None;}expanded+=1;
            let p=self.position(e.node)?;
            for next in self.links(e.node){
                if blocked(e.node,next){continue;}
                let q=self.position(next)?;
                let cost=e.cost+distance(p,q).max(0.001);
                if seen.get(&next).is_none_or(|v|cost<v.0){
                    seen.insert(next,(cost,e.node));open.push(Entry{node:next,cost,rank:cost+distance(q,target)});
                }
            }
        }
        None
    }
}
#[derive(Clone,Debug)]
pub struct GameVertex{pub level:u8,pub position:Point,pub level_node:u32,pub edges:Vec<(u16,f32)>}
pub struct GameGraph{pub vertices:Vec<GameVertex>}
impl GameGraph{
    pub fn new(vertices:Vec<GameVertex>)->Result<Self,String>{
        if vertices.is_empty()||vertices.len()>65536||vertices.iter().any(|v|!valid(v.position)||v.edges.iter().any(|(i,c)|usize::from(*i)>=vertices.len()||!c.is_finite()||*c<0.)){return Err("invalid game graph".into());}
        Ok(Self{vertices})
    }
    /// Dijkstra: authored edge distances need not equal local Euclidean distances across levels.
    pub fn route(&self,start:u16,goal:u16)->Option<Vec<u16>>{
        self.vertices.get(start as usize)?;self.vertices.get(goal as usize)?;
        let mut open=BinaryHeap::new();let mut seen=HashMap::new();
        seen.insert(u32::from(start),(0.,NONE));open.push(Entry{node:start.into(),cost:0.,rank:0.});
        while let Some(e)=open.pop(){
            if e.cost>seen.get(&e.node)?.0{continue;}
            if e.node==u32::from(goal){
                let mut route=vec![goal];let mut i=e.node;
                while i!=u32::from(start){i=seen.get(&i)?.1;route.push(i as u16);if route.len()>65536{return None;}}
                route.reverse();return Some(route);
            }
            for &(n,w) in &self.vertices[e.node as usize].edges{
                let n=u32::from(n);let cost=e.cost+w;if !cost.is_finite(){continue;}
                if seen.get(&n).is_none_or(|v|cost<v.0){seen.insert(n,(cost,e.node));open.push(Entry{node:n,cost,rank:cost});}
            }
        }
        None
    }
}
#[derive(Clone,Debug)]
pub struct Terrain{pub name:String,pub position:Point,pub node:u32}
#[derive(Clone,Debug)]
pub struct Patrol{pub name:String,pub nodes:Vec<u32>,pub links:Vec<(usize,usize)>}
/// Try authored alternatives in stable order with a bounded total search cost.
fn patrol_route(nav:&Navigation,p:&Patrol,current:usize,node:u32)->Option<(usize,Vec<u32>)>{
    let target=*p.nodes.get(current)?;
    if target!=node{return nav.route(node,target,12_000).filter(|r|r.len()>1).map(|r|(current,r));}
    let branches=p.links.iter().filter(|(from,to)|*from==current&&*to<p.nodes.len()&&p.nodes[*to]!=node)
        .take(4).map(|&(_,to)|to).collect::<Vec<_>>();
    let budget=12_000/branches.len().max(1);
    branches.into_iter().find_map(|to|nav.route(node,p.nodes[to],budget).filter(|r|r.len()>1).map(|r|(to,r)))
}
fn running_mode(previous:Option<bool>,remaining:f32)->bool{
    remaining>match previous{Some(true)=>22.,Some(false)=>28.,None=>25.}
}

#[derive(Clone,Debug)]
pub struct Seed{pub id:u32,pub squad:Option<u16>,pub section:String,pub visual:Option<String>,pub position:Point,pub node:u32}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Behavior{Waiting,Patrol,VisitTerrain,AssignedJob}
#[derive(Clone,Debug)]
pub struct Agent{
    pub seed:Seed,pub position:Point,pub yaw:f32,pub online:bool,pub motion:Motion,pub behavior:Behavior,pub distance_travelled:f32,pub root_phase:Option<f32>,
    root_distance:f32,root_mode:Option<bool>,
    blocked_time:f32,avoid:Option<(u32,u32,f32)>,
    node:u32,route:Vec<u32>,cursor:usize,pause:f32,offline_time:f32,patrol:Option<(usize,usize)>,
    // Startup selection, not the mutable target of a later tick.
    incidental_patrol:Option<usize>,
}
/// Bounded initial locomotion job; not the original scripted scheme runtime.
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Job{pub name:String,pub terrain:u32,pub section:String,pub patrol:usize,pub priority:i32}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Group{pub key:u32,pub members:Vec<u32>,pub online:usize}
pub mod logic;
pub mod character;
pub mod animation;
pub mod population;
mod crowd;
pub mod switching;
#[derive(Clone,Debug)]
pub struct SmartCover{pub name:String,pub description:String,pub position:Point,pub node:u32,pub yaw:f32}
pub struct Simulation{switch_profile:switching::SwitchProfile,pub population:population::Population,pub world_graph:Option<population::WorldGraph>,pub story_npcs:std::collections::BTreeMap<u32,u32>,pub trader_npcs:std::collections::BTreeMap<u32,u32>,actor_trade_relations:std::collections::BTreeMap<u32,xray_game::inventory::retail::TradeRelation>,last_game_time:Option<f32>,pub characters:std::collections::BTreeMap<u32,character::Identity>,pub nav:Navigation,pub terrains:Vec<Terrain>,pub patrols:Vec<Patrol>,pub agents:Vec<Agent>,pub covers:std::collections::BTreeMap<String,SmartCover>,cover_owners:std::collections::BTreeMap<String,u32>,accumulator:f32,plan_cursor:usize,assigned:HashMap<u32,u32>,jobs:Vec<Job>,job_by_agent:HashMap<u32,usize>,job_names:HashMap<u32,Vec<String>>,logic:HashMap<(u32,String),logic::Scheme>,active_logic:HashMap<u32,logic::Active>,logic_elapsed:f32,job_refresh:f32,root_speeds:HashMap<u32,[Option<f32>;2]>,root_curves:HashMap<u32,[Option<std::sync::Arc<xray_game::skeleton::RootCurve>>;2]>,move_cursor:usize,exit_catalog:HashMap<(u32,String),(String,f32)>,exits:std::collections::BTreeMap<u32,logic::Exit>,pending_signals:HashMap<u32,std::collections::BTreeSet<String>>}
impl Simulation{
    /// Explicit relation values are not derived from faction or reputation.
    pub fn set_actor_trade_relation(&mut self,npc:u32,value:Option<xray_game::inventory::retail::TradeRelation>)->Result<(),String>{
        if !self.agents.iter().any(|a|a.seed.id==npc){return Err("unknown relation NPC".into());}
        match value{Some(v)=>{self.actor_trade_relations.insert(npc,v);},None=>{self.actor_trade_relations.remove(&npc);}}
        Ok(())
    }
    pub fn online_trader(&self,holder:u32)->Option<u32>{
        let id=*self.trader_npcs.get(&holder)?;
        self.agents.iter().any(|a|a.seed.id==id&&a.online).then_some(id)
    }
    pub fn trade_relation(&self,holder:u32)->Option<xray_game::inventory::retail::TradeRelation>{
        self.actor_trade_relations.get(&self.online_trader(holder)?).copied()
    }
    pub fn new(nav:Navigation,terrains:Vec<Terrain>,patrols:Vec<Patrol>,seeds:Vec<Seed>)->Self{
        let mut agents=Vec::new();let mut ids=std::collections::BTreeSet::new();
        for seed in seeds.into_iter().take(128){
            if !ids.insert(seed.id){continue;}
            let Some(node)=nav.anchor(seed.node,seed.position) else{continue;};
            let Some(position)=nav.position(node) else{continue;};
            let patrol=patrols.iter().enumerate().filter(|(_,p)|!p.name.starts_with("xrr.cover.")&&!p.name.starts_with("xrr.stationary.")).flat_map(|(i,p)|p.nodes.iter().enumerate().map(move |(j,&n)|(i,j,n)))
                .filter_map(|(i,j,n)|nav.position(n).map(|p|(i,j,distance(position,p))))
                .filter(|t|t.2<40.).min_by(|a,b|a.2.total_cmp(&b.2)).map(|(i,j,_)|(i,j));
            agents.push(Agent{seed,position,yaw:0.,online:false,motion:Motion::Idle,behavior:Behavior::Waiting,distance_travelled:0.,root_phase:None,root_distance:0.,root_mode:None,blocked_time:0.,avoid:None,node,route:Vec::new(),cursor:0,pause:0.,offline_time:0.,patrol,incidental_patrol:patrol.map(|(p,_)|p)});
        }
        Self{switch_profile:Default::default(),population:Default::default(),world_graph:None,story_npcs:Default::default(),trader_npcs:Default::default(),actor_trade_relations:Default::default(),last_game_time:None,characters:Default::default(),nav,terrains,patrols,agents,covers:Default::default(),cover_owners:Default::default(),accumulator:0.,plan_cursor:0,assigned:HashMap::new(),jobs:Vec::new(),job_by_agent:HashMap::new(),job_names:HashMap::new(),logic:HashMap::new(),active_logic:HashMap::new(),logic_elapsed:0.,job_refresh:0.,root_speeds:HashMap::new(),root_curves:HashMap::new(),move_cursor:0,exit_catalog:HashMap::new(),exits:Default::default(),pending_signals:HashMap::new()}
    }
    pub fn set_switch_profile(&mut self,profile:switching::SwitchProfile){self.switch_profile=profile;}
    pub fn switch_profile(&self)->switching::SwitchProfile{self.switch_profile}
    pub fn set_spawn_yaw(&mut self,id:u32,yaw:f32)->bool{
        if !yaw.is_finite(){return false;}
        let Some(a)=self.agents.iter_mut().find(|a|a.seed.id==id)else{return false;};a.yaw=yaw.rem_euclid(std::f32::consts::TAU);true
    }
    /// Keep a starting agent associated with its authored smart terrain.
    pub fn assign_terrain(&mut self,id:u32,node:u32)->bool{
        if !self.terrains.iter().any(|t|t.node==node){return false;}
        let Some(agent)=self.agents.iter_mut().find(|a|a.seed.id==id)else{return false;};
        if self.assigned.get(&id)==Some(&node){return true;}
        // Explicit startup assignments override incidental nearest-patrol guesses.
        self.job_by_agent.remove(&id);self.active_logic.remove(&id);self.pending_signals.remove(&id);self.exits.remove(&id);self.assigned.insert(id,node);agent.patrol=None;agent.incidental_patrol=None;agent.route.clear();agent.cursor=0;agent.pause=0.;true
    }
    pub fn set_job_names(&mut self,id:u32,mut names:Vec<String>){names.retain(|n|!n.is_empty()&&n.len()<=128);names.sort();names.dedup();names.truncate(4);if self.agents.iter().any(|a|a.seed.id==id){self.job_names.insert(id,names);}}
    fn job_matches(&self,a:&Agent,j:&Job)->bool{a.seed.section==j.section||self.job_names.get(&a.seed.id).is_some_and(|names|names.contains(&j.section))}
    /// Infer a home only when all matching authored exclusive jobs agree.
    /// Existing explicit homes remain authoritative.
    pub fn assign_exclusive_homes(&mut self,jobs:&[Job])->usize{
        self.assign_exclusive_homes_except(jobs,&std::collections::BTreeSet::new())
    }
    pub fn assign_exclusive_homes_except(&mut self,jobs:&[Job],excluded:&std::collections::BTreeSet<u32>)->usize{
        let homes=self.agents.iter().filter(|a|!self.assigned.contains_key(&a.seed.id)&&!excluded.contains(&a.seed.id)).filter_map(|a|{
            let names=self.job_names.get(&a.seed.id)?;
            let nodes=jobs.iter().filter(|j|names.contains(&j.section)).map(|j|j.terrain).collect::<std::collections::BTreeSet<_>>();
            if nodes.len()!=1{return None;}Some((a.seed.id,*nodes.iter().next()?))
        }).collect::<Vec<_>>();
        homes.into_iter().filter(|&(id,node)|self.assign_terrain(id,node)).count()
    }
    pub fn lifecycle_observations(&self)->impl Iterator<Item=xray_game::lifecycle::Observation>+'_ {
        self.agents.iter().map(|a|xray_game::lifecycle::Observation{id:a.seed.id,online:a.online,job_arrived:self.job_arrived(a.seed.id),scheme:self.active_scheme(a.seed.id).map(str::to_owned)})
    }
    pub fn assigned_terrain(&self,id:u32)->Option<u32>{self.assigned.get(&id).copied()}
    pub fn job(&self,id:u32)->Option<&Job>{self.job_by_agent.get(&id).and_then(|i|self.jobs.get(*i))}
    pub fn job_arrived(&self,id:u32)->bool{
        let Some(job)=self.job(id)else{return false;};
        let Some(agent)=self.agents.iter().find(|a|a.seed.id==id)else{return false;};
        let path=match self.active_logic.get(&id).and_then(|a|self.logic.get(&(job.terrain,job.name.clone())).and_then(|s|s.states.get(&a.state))){Some(state)=>state.patrol,None=>Some(job.patrol)};
        self.nav.position(agent.node).is_some_and(|p|distance(p,agent.position)<0.001)&&path.and_then(|i|self.patrols.get(i)).is_some_and(|p|p.nodes.contains(&agent.node))
    }
    /// Assign at most one NPC to each explicit job, preserving stable priority
    /// order and requiring the NPC's authored home and exact section.
    pub fn install_jobs(&mut self,mut jobs:Vec<Job>)->usize{
        jobs.retain(|j|!j.name.is_empty()&&j.name.len()<=240&&!j.section.is_empty()&&
            self.terrains.iter().any(|t|t.node==j.terrain)&&self.patrols.get(j.patrol).is_some_and(|p|!p.nodes.is_empty()&&p.nodes.iter().all(|n|self.nav.position(*n).is_some())));
        jobs.sort_by(|a,b|b.priority.cmp(&a.priority).then(a.name.cmp(&b.name)).then(a.terrain.cmp(&b.terrain)));
        // Duplicate identical declarations are harmless; conflicting jobs
        // with the same authored identity must not win by import order.
        let mut unique=std::collections::BTreeMap::<(u32,String),Job>::new();let mut conflicts=std::collections::BTreeSet::new();
        for j in jobs{
            let key=(j.terrain,j.name.clone());if conflicts.contains(&key){continue;}
            if let Some(old)=unique.get(&key){if old!=&j{unique.remove(&key);conflicts.insert(key);}}
            else{unique.insert(key,j);}
        }
        let mut jobs=unique.into_values().collect::<Vec<_>>();
        jobs.sort_by(|a,b|b.priority.cmp(&a.priority).then(a.name.cmp(&b.name)).then(a.terrain.cmp(&b.terrain)));
        jobs.truncate(1024);
        if !conflicts.is_empty(){eprintln!("XRAY_SMART_JOB_CONFLICTS: {}",conflicts.len());}
        // A replaced job table cannot leave old patrols or active routes behind.
        for a in &mut self.agents{if self.job_by_agent.contains_key(&a.seed.id){a.patrol=None;a.route.clear();a.cursor=0;a.pause=0.;a.motion=Motion::Idle;a.root_phase=None;}}
        self.jobs=jobs;self.job_by_agent.clear();self.active_logic.clear();self.pending_signals.clear();self.logic.clear();self.cover_owners.clear();self.exits.clear();self.exit_catalog.clear();
        self.refill_jobs();self.job_by_agent.len()
    }
    /// Refill vacancies without stealing a valid exclusive job. Stable priority
    /// and exact authored home/section restrictions remain in force.
    pub fn refill_jobs(&mut self)->usize{
        let stale=self.job_by_agent.iter().filter_map(|(&id,&i)|{
            let valid=self.jobs.get(i).is_some_and(|j|self.agents.iter().any(|a|a.seed.id==id&&self.job_matches(a,j))&&self.assigned.get(&id)==Some(&j.terrain));
            (!valid).then_some(id)
        }).collect::<Vec<_>>();
        for id in stale{
            self.job_by_agent.remove(&id);self.active_logic.remove(&id);self.pending_signals.remove(&id);self.exits.remove(&id);
            if let Some(a)=self.agents.iter_mut().find(|a|a.seed.id==id){a.patrol=None;a.route.clear();a.cursor=0;a.pause=0.;}
        }
        let mut occupied=self.job_by_agent.values().copied().collect::<std::collections::BTreeSet<_>>();
        let mut added=0;
        let mut ids=(0..self.agents.len()).collect::<Vec<_>>();ids.sort_by_key(|i|self.agents[*i].seed.id);
        // Freeze existing valid assignments. Match only vacancies and free
        // agents, so a flexible candidate cannot starve a constrained job.
        ids.retain(|i|{let a=&self.agents[*i];!self.job_by_agent.contains_key(&a.seed.id)&&self.nav.position(a.node).is_some_and(|p|distance(p,a.position)<0.001)});
        if ids.is_empty(){return 0;}
        let candidates=self.jobs.iter().enumerate().filter(|(index,_)|!occupied.contains(index)).filter_map(|(index,job)|{
            let matching=ids.iter().copied().filter(|i|{let a=&self.agents[*i];self.assigned.get(&a.seed.id)==Some(&job.terrain)&&self.job_matches(a,job)}).collect::<Vec<_>>();
            (!matching.is_empty()).then_some((index,matching))
        }).collect::<Vec<_>>();
        for (index,i) in population::match_vacancies(&candidates){
            let job=&self.jobs[index];
            let a=&mut self.agents[i];let id=a.seed.id;
            self.job_by_agent.insert(id,index);occupied.insert(index);added+=1;
            a.patrol=Some((job.patrol,0));a.route.clear();a.cursor=0;a.pause=0.;
            if let Some(s)=self.logic.get(&(job.terrain,job.name.clone())){
                a.patrol=s.states[&s.initial].patrol.map(|p|(p,0));
                self.active_logic.insert(id,logic::Active{state:s.initial.clone(),age:0.,game_age:0.,epoch:0});
            }
        }
        added
    }
    /// Resolve the last fully reached level node using the authored cross table.
    pub fn npc_game_vertex(&self,id:u32)->Option<u16>{
        let a=self.agents.iter().find(|a|a.seed.id==id)?;self.world_graph.as_ref()?.vertex(a.node)
    }
    pub fn npc_game_route(&self,id:u32,goal:u16)->Option<Vec<u16>>{
        let a=self.agents.iter().find(|a|a.seed.id==id)?;self.world_graph.as_ref()?.route_from_node(a.node,goal)
    }
    /// Stable group identities: authored spawn squad IDs and separately
    /// namespaced generated startup groups, never individual NPC IDs.
    pub fn groups(&self)->Vec<Group>{
        let mut groups=std::collections::BTreeMap::<u32,Group>::new();
        for a in &self.agents{
            let key=if let Some(id)=a.seed.squad{u32::from(id)}else if a.seed.id&0x8000_0000!=0{a.seed.id&0xffff_fff0}else{continue;};
            let group=groups.entry(key).or_insert(Group{key,members:Vec::new(),online:0});
            group.members.push(a.seed.id);group.online+=usize::from(a.online);
        }
        groups.into_values().collect()
    }
    fn plan(&mut self,i:usize){
        let id=self.agents[i].seed.id;
        let a=&self.agents[i];
        if self.exits.contains_key(&id)||a.cursor<a.route.len()||a.pause>0.{return;}
        // Assignment changes can clear an unfinished route. Return along
        // the unfinished edge to the last fully reached node before planning.
        if self.nav.position(a.node).is_some_and(|p|distance(p,a.position)>=0.001){
            let a=&mut self.agents[i];a.route=vec![a.node];a.cursor=0;a.blocked_time=0.;a.avoid=None;
            a.root_mode=None;a.root_phase=None;a.root_distance=0.;return;
        }
        // Reserve endpoints only when an agent actually needs a new route.
        let occupied=self.agents.iter().filter(|a|a.seed.id!=id).flat_map(|a|std::iter::once(a.position).chain(a.route.last().and_then(|n|self.nav.position(*n)))).collect::<Vec<_>>();
        let a=&mut self.agents[i];
        // Explicit jobs have precedence over incidental patrols and terrain
        // roaming; failed routes wait instead of leaving the assigned job.
        if let Some(job)=self.job_by_agent.get(&a.seed.id).and_then(|i|self.jobs.get(*i)){
            let state=self.active_logic.get(&a.seed.id).and_then(|a|self.logic.get(&(job.terrain,job.name.clone())).and_then(|s|s.states.get(&a.state)));
            if let Some(name)=state.and_then(|s|s.cover.as_ref()){
                if self.cover_owners.get(name)!=Some(&a.seed.id){a.pause=0.5;a.behavior=Behavior::Waiting;return;}
            }
            let path=match state{Some(s)=>s.patrol,None=>Some(job.patrol)};
            if state.is_none()&&path.is_some_and(|i|(self.patrols[i].name.starts_with("xrr.cover.")||self.patrols[i].name.starts_with("xrr.stationary."))){a.pause=1.;a.behavior=Behavior::Waiting;return;}
            let Some(path)=path else{a.pause=1.;a.behavior=Behavior::AssignedJob;return;};
            let p=&self.patrols[path];let j=a.patrol.filter(|(i,j)|*i==path&&*j<p.nodes.len()).map(|(_,j)|j).unwrap_or(0);
            if let Some((next,route))=patrol_route(&self.nav,p,j,a.node){
                a.route=route;a.cursor=1;a.patrol=Some((path,next));a.behavior=Behavior::AssignedJob;return;
            }
            if p.nodes.get(j)==Some(&a.node){
                if let Some(cover)=state.and_then(|s|s.cover.as_ref()).and_then(|n|self.covers.get(n)){a.yaw=cover.yaw;}
            }
            a.pause=2.;a.behavior=Behavior::AssignedJob;return;
        }
        // Do not invent a patrol for a non-random character whose original
        // exclusive job has not been resolved yet.
        if self.characters.get(&id).is_some_and(|c|c.no_random){
            a.patrol=None;a.pause=1.;a.behavior=Behavior::Waiting;return;
        }
        let mut goal=None;
        let assigned=self.assigned.get(&a.seed.id).copied();
        let home=assigned.and_then(|n|self.nav.position(n)).unwrap_or(a.seed.position);
        if let Some((p,j))=a.patrol{
            if let Some(patrol)=self.patrols.get(p).filter(|p|j<p.nodes.len()){
                if let Some((next,route))=patrol_route(&self.nav,patrol,j,a.node){
                    a.route=route;a.cursor=1;a.patrol=Some((p,next));a.behavior=Behavior::Patrol;return;
                }
                // Retain the authored target and wait rather than roam off the patrol.
                a.pause=2.;a.behavior=Behavior::Patrol;return;
            }
            a.patrol=None;
        }
        if goal.is_none(){
            if let Some(node)=assigned{
                if node!=a.node&&distance(home,a.position)>8.{goal=self.nav.spawn_node(node,home,&occupied,6.);a.behavior=Behavior::VisitTerrain;if goal.is_none(){a.pause=1.;a.behavior=Behavior::Waiting;return;}}
                else{a.pause=1.5+animation::individual_phase(a.seed.id)*3.;a.behavior=Behavior::Waiting;return;}
            }
        }
        if goal.is_none(){
            goal=self.terrains.iter().filter(|t|t.node!=a.node).filter_map(|t|self.nav.position(t.node).map(|p|(t.node,distance(p,a.position))))
                .filter(|(n,d)|*d<=100.&&self.nav.position(*n).is_some_and(|p|distance(p,home)<=120.&&occupied.iter().all(|q|spawn_separated(p,*q)))).min_by(|a,b|a.1.total_cmp(&b.1)).map(|(n,_)|n);
            if goal.is_some(){a.behavior=Behavior::VisitTerrain;}
        }
        if let Some(path)=goal.and_then(|g|self.nav.route(a.node,g,12_000)){
            if path.len()>1{a.route=path;a.cursor=1;return;}
        }
        // A linked neighbour is a bounded local fallback, never a straight-line shortcut.
        if let Some(n)=self.nav.links(a.node).filter(|&n|self.nav.position(n).is_some_and(|p|distance(p,home)<=120.&&occupied.iter().all(|q|spawn_separated(p,*q)))).min_by_key(|&n|n.wrapping_add(a.seed.id).rotate_left(7)){a.route=vec![a.node,n];a.cursor=1;a.behavior=Behavior::Patrol;}
        else{a.pause=2.;a.behavior=Behavior::Waiting;}
    }
    /// A model's validated RootMover net displacement sets its nominal
    /// navigation pace, bounded to the supported walking/running ranges.
    pub fn register_root_speeds(&mut self,id:u32,walk:Option<f32>,run:Option<f32>)->bool{
        if !self.agents.iter().any(|a|a.seed.id==id){return false;}
        let walk=walk.filter(|s|s.is_finite()&&(0.5..=2.5).contains(s));
        let run=run.filter(|s|s.is_finite()&&(2.5..=6.).contains(s));
        if walk.is_none()&&run.is_none(){self.root_speeds.remove(&id);return false;}
        self.root_speeds.insert(id,[walk,run]);true
    }
    pub fn register_root_curves(&mut self,id:u32,walk:Option<std::sync::Arc<xray_game::skeleton::RootCurve>>,run:Option<std::sync::Arc<xray_game::skeleton::RootCurve>>)->bool{
        if !self.agents.iter().any(|a|a.seed.id==id){return false;}
        let walk=walk.filter(|c|(0.5..=2.5).contains(&c.speed()));
        let run=run.filter(|c|(2.5..=6.).contains(&c.speed()));
        if walk.is_none()&&run.is_none(){self.root_curves.remove(&id);return false;}
        self.root_curves.insert(id,[walk,run]);true
    }
    pub fn advance(&mut self,elapsed:f32,observer:Point){self.advance_internal(elapsed,observer,false,|_,_,_|1.);}
    /// Collision callback returns the allowed fraction of a requested edge
    /// segment. Offline navigation retains the original graph-only path.
    pub fn advance_checked(&mut self,elapsed:f32,observer:Point,mut limit:impl FnMut(Point,Point)->f32){
        self.advance_internal(elapsed,observer,true,|_,from,to|limit(from,to));
    }
    pub fn advance_with_ids(&mut self,elapsed:f32,observer:Point,limit:impl FnMut(u32,Point,Point)->f32){self.advance_internal(elapsed,observer,true,limit);
    }
    fn advance_internal(&mut self,elapsed:f32,observer:Point,crowd_enabled:bool,mut limit:impl FnMut(u32,Point,Point)->f32){
        if !elapsed.is_finite()||elapsed<0.||!valid(observer){return;}
        self.accumulator=(self.accumulator+elapsed.min(0.25)).min(0.5);
        while self.accumulator>=0.1{self.accumulator-=0.1;self.step(observer,crowd_enabled,&mut limit);}
    }
    fn step(&mut self,observer:Point,crowd_enabled:bool,limit:&mut impl FnMut(u32,Point,Point)->f32){
        self.job_refresh+=0.1;
        if self.job_refresh>=1.{self.job_refresh=(self.job_refresh-1.).max(0.);self.refill_jobs();}
        self.refresh_cover_owners();
        let count=self.agents.len();if count==0{return;}
        for _ in 0..count.min(4){let i=self.plan_cursor%count;self.plan_cursor=(self.plan_cursor+1)%count;self.plan(i);}
        // All visibility states are decided before the sequential movement
        // pass, so an entering NPC participates in the same tick.
        let transitions=switching::plan(self.switch_profile,self.agents.iter().enumerate().map(|(index,a)|switching::Candidate{index,id:a.seed.id,online:a.online,distance:distance(a.position,observer)}),if crowd_enabled{4}else{usize::MAX});
        for i in transitions.leaving{
            let a=&mut self.agents[i];a.online=false;a.motion=Motion::Idle;a.root_phase=None;a.root_mode=None;a.root_distance=0.;a.offline_time=0.;a.blocked_time=0.;a.avoid=None;
        }
        for i in transitions.entering{
            // Online physics must not replay accumulated offline movement.
            let a=&mut self.agents[i];a.online=true;a.offline_time=0.;a.blocked_time=0.;a.avoid=None;
        }
        let mut bodies=self.agents.iter().map(|a|(a.seed.id,a.position,a.online)).collect::<Vec<_>>();
        let mut reroute_budget=2;
        for offset in 0..count{
            let i=(self.move_cursor+offset)%count;
            let a=&mut self.agents[i];
            if let Some((from,to,ttl))=a.avoid{a.avoid=if ttl>0.1{Some((from,to,ttl-0.1))}else{None};}
            a.offline_time+=0.1;
            let dt=if a.online{let dt=a.offline_time.min(0.1);a.offline_time=0.;dt}else if a.offline_time>=1.{let dt=a.offline_time;a.offline_time=0.;dt}else{continue;};
            a.pause=(a.pause-dt).max(0.);
            a.motion=Motion::Idle;
            if self.exits.contains_key(&a.seed.id){continue;}
            if a.pause>0.||a.cursor>=a.route.len(){continue;}
            // Replan only from the last fully reached node. If the current
            // edge is partially traversed, backtrack along that same edge.
            if a.online&&crowd_enabled&&a.blocked_time>=0.5&&reroute_budget>0&&a.route.get(a.cursor)!=Some(&a.node){
                reroute_budget-=1;a.blocked_time=0.;
                if let (Some(&goal),Some(&blocked))=(a.route.last(),a.route.get(a.cursor)){
                    if let Some(anchor)=self.nav.position(a.node){
                        let from=a.node;
                        if let Some(mut path)=self.nav.route_avoiding(from,goal,4000,|x,y|x==from&&y==blocked||a.avoid.is_some_and(|(p,q,_)|x==p&&y==q)){
                            if path.len()>1{
                                let at_anchor=distance(anchor,a.position)<0.001;
                                a.avoid=Some((from,blocked,2.));a.blocked_time=0.;
                                a.cursor=usize::from(at_anchor);a.route=std::mem::take(&mut path);a.root_phase=None;a.root_mode=None;a.root_distance=0.;
                            }
                        }
                    }
                }
            }
            let remaining=self.nav.position(*a.route.last().unwrap()).map(|p|distance(p,a.position)).unwrap_or(0.);
            let running=running_mode(a.root_mode,remaining);
            let speed=self.root_speeds.get(&a.seed.id).and_then(|s|s[usize::from(running)]).unwrap_or(if running{4.}else{1.5});
            let curve=if a.online{self.root_curves.get(&a.seed.id).and_then(|c|c[usize::from(running)].as_deref())}else{None};
            if a.root_mode!=Some(running){a.root_mode=Some(running);a.root_distance=0.;}
            let mut travel=curve.map_or(speed*dt,|c|c.travel(a.root_distance,dt));let mut obstructed=false;
            let before=a.distance_travelled;let mut turn_budget=dt*(if running{8.}else{6.});
            // Spend movement only on edges belonging to the current route.
            for _ in 0..32{
                if travel<=0.||a.cursor>=a.route.len(){break;}
                let n=a.route[a.cursor];let Some(target)=self.nav.position(n) else{a.route.clear();a.cursor=0;break;};
                let delta:Point=std::array::from_fn(|i|target[i]-a.position[i]);let len=distance(target,a.position);
                if len<=0.001{a.position=target;a.node=n;a.cursor+=1;continue;}
                let requested=travel.min(len);
                let next=std::array::from_fn(|i|a.position[i]+delta[i]*requested/len);
                let fraction=if a.online{
                    let f=limit(a.seed.id,a.position,next);let f=if f.is_finite(){f.clamp(0.,1.)}else{0.};
                    if crowd_enabled{f.min(crowd::fraction(a.seed.id,a.position,next,&bodies))}else{f}
                }else{1.};
                if fraction<0.95{obstructed=true;}
                let moved=requested*fraction;
                if moved<=0.0001{break;}
                let old=a.yaw;a.yaw=turn_toward(old,delta[0].atan2(delta[2]),turn_budget);
                turn_budget=(turn_budget-((a.yaw-old+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI).abs()).max(0.);
                a.motion=if running{Motion::Run}else{Motion::Walk};
                a.distance_travelled+=moved;
                if fraction>=1.&&len<=travel{a.position=target;a.node=n;a.cursor+=1;travel=(travel-len).max(0.);}
                else{for i in 0..3{a.position[i]+=delta[i]*moved/len;}break;}
            }
            if let Some(c)=curve{a.root_distance=(a.root_distance+(a.distance_travelled-before).max(0.)).rem_euclid(c.total());a.root_phase=Some(c.phase_at(a.root_distance));}else{a.root_phase=None;}
            bodies[i].1=a.position;
            a.blocked_time=if obstructed{(a.blocked_time+dt).min(2.)}else{0.};
            if a.cursor>=a.route.len(){a.pause=0.8+animation::individual_phase(a.seed.id)*1.6;a.motion=Motion::Idle;if a.behavior==Behavior::VisitTerrain{a.behavior=Behavior::Waiting;}a.blocked_time=0.;a.avoid=None;a.root_mode=None;a.root_phase=None;}
        }
        self.move_cursor=(self.move_cursor+1)%count;
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn nav()->Navigation{Navigation::new(vec![Node{position:[0.,0.,0.],links:[1,NONE,NONE,NONE]},Node{position:[1.,0.,0.],links:[2,NONE,NONE,NONE]},Node{position:[2.,0.,0.],links:[NONE;4]}]).unwrap()}
    fn seed()->Seed{Seed{id:1,squad:None,section:"npc".into(),visual:None,position:[0.;3],node:0}}
    #[test]fn patrol_skips_unreachable_branch_and_retains_endpoint(){
        let n=Navigation::new(vec![Node{position:[0.;3],links:[2,NONE,NONE,NONE]},Node{position:[1.,0.,1.],links:[NONE;4]},Node{position:[2.,0.,0.],links:[NONE;4]}]).unwrap();
        let p=Patrol{name:"p".into(),nodes:vec![0,1,2],links:vec![(0,1),(0,2)]};
        assert_eq!(patrol_route(&n,&p,0,0),Some((2,vec![0,2])));
        let mut s=Simulation::new(n,vec![],vec![p],vec![seed()]);
        for _ in 0..80{s.advance(0.1,[0.;3]);}
        assert_eq!(s.agents[0].node,2);assert_eq!(s.agents[0].patrol,Some((0,2)));
    }
    #[test]fn restore_patrol_anchor_discards_future_target(){
        let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,1,2],links:vec![(0,1),(1,2)]}],vec![seed()]);
        s.agents[0].patrol=Some((0,2));s.restore_nodes(&[(1,0,0.)]).unwrap();assert_eq!(s.agents[0].patrol,Some((0,0)));
    }
    #[test]fn locomotion_hysteresis(){
        assert!(!running_mode(Some(false),26.));assert!(running_mode(Some(true),24.));
        assert!(running_mode(Some(false),29.));assert!(!running_mode(Some(true),21.));
    }
    #[test]fn blocked_agent_takes_alternate_route(){
        let n=Navigation::new(vec![Node{position:[0.;3],links:[1,2,NONE,NONE]},Node{position:[1.,0.,0.],links:[3,NONE,NONE,NONE]},Node{position:[0.,0.,1.],links:[3,NONE,NONE,NONE]},Node{position:[2.,0.,0.],links:[NONE;4]}]).unwrap();
        let mut s=Simulation::new(n,vec![],vec![Patrol{name:"p".into(),nodes:vec![0,3],links:vec![(0,1)]}],vec![seed()]);
        for _ in 0..15{s.advance_checked(0.1,[0.;3],|from,to|if from[2]<0.001&&to[2]<0.001{0.}else{1.});}
        assert!(s.agents[0].position[2]>0.);
        assert!(s.agents[0].route.contains(&2));
    }
    #[test]fn temporary_edge_exclusion_preserves_directed_graph(){
        let n=Navigation::new(vec![Node{position:[0.;3],links:[1,2,NONE,NONE]},Node{position:[1.,0.,0.],links:[3,NONE,NONE,NONE]},Node{position:[0.,0.,1.],links:[3,NONE,NONE,NONE]},Node{position:[2.,0.,0.],links:[NONE;4]}]).unwrap();
        assert_eq!(n.route(0,3,20),Some(vec![0,1,3]));
        assert_eq!(n.route_avoiding(0,3,20,|a,b|a==0&&b==1),Some(vec![0,2,3]));
        assert!(n.route_avoiding(0,3,20,|a,_|a==0).is_none());
    }
    #[test]fn turn_uses_short_arc(){
        let a=turn_toward(6.2,0.1,0.05);
        assert!(a>6.2&&a<6.26);
        assert!((turn_toward(6.2,0.1,0.3)-0.1).abs()<0.0001);
    }
    #[test]fn cached_routes_are_budget_specific_and_exclusions_uncached(){
        let n=nav();assert!(n.route(0,2,0).is_none());assert_eq!(n.route(0,2,20),Some(vec![0,1,2]));
        assert!(n.route_avoiding(0,2,20,|_,_|true).is_none());assert_eq!(n.route(0,2,20),Some(vec![0,1,2]));
        assert_eq!(n.routes.lock().unwrap().rows.len(),2);
        let mut cache=RouteCache::default();for i in 0..140{cache.insert((i,0,1),Some(vec![0;1024]));}
        assert!(cache.rows.len()<=128);assert!(cache.nodes<=32768);assert!(cache.get((0,0,1)).is_none());
    }
    #[test]fn reassignment_mid_edge_returns_to_anchor(){
        let mut s=Simulation::new(nav(),vec![Terrain{name:"home".into(),position:[2.,0.,0.],node:2}],vec![],vec![seed()]);
        s.agents[0].position=[0.5,0.,0.];s.agents[0].route=vec![0,1,2];s.agents[0].cursor=1;
        assert!(s.assign_terrain(1,2));s.plan(0);
        assert_eq!(s.agents[0].route,vec![0]);assert_eq!(s.agents[0].cursor,0);
        s.advance_checked(0.1,[0.;3],|_,_|1.);assert!(s.agents[0].position[0]<0.5);
    }
    #[test]fn offline_switch_clears_stale_motion(){
        let mut s=Simulation::new(nav(),vec![],vec![],vec![seed()]);
        s.advance(0.1,[0.;3]);s.agents[0].motion=Motion::Run;s.agents[0].root_phase=Some(0.5);
        s.advance(0.1,[200.,0.,0.]);assert!(!s.agents[0].online);assert_eq!(s.agents[0].motion,Motion::Idle);assert!(s.agents[0].root_phase.is_none());
    }
    #[test]fn directed_path(){let n=nav();assert_eq!(n.route(0,2,20),Some(vec![0,1,2]));assert!(n.route(2,0,20).is_none());}
    #[test]fn search_limit(){assert!(nav().route(0,2,0).is_none());}
    #[test]fn invalid_links(){assert!(Navigation::new(vec![Node{position:[0.;3],links:[2;4]}]).is_err());}
    #[test]fn nearest(){assert_eq!(nav().nearest([1.1,0.,0.],0.5),Some(1));assert_eq!(nav().nearest([10.,0.,0.],1.),None);}
    #[test]fn weighted_global(){let v=|edges|GameVertex{level:0,position:[0.;3],level_node:0,edges};let g=GameGraph::new(vec![v(vec![(1,8.),(2,1.)]),v(vec![]),v(vec![(1,1.)])]).unwrap();assert_eq!(g.route(0,1),Some(vec![0,2,1]));}
    #[test]fn restore_between_patrol_waypoints_keeps_route_goal(){
        let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,2],links:vec![(0,1)]}],vec![seed()]);
        // Simulate overwriting a later session that had already discarded its target.
        s.agents[0].patrol=None;
        s.restore_nodes(&[(1,1,0.)]).unwrap();
        s.restore_motion(&[(1,2,2,0.5,None)]).unwrap();
        assert_eq!(s.agents[0].patrol,Some((0,1)));
        assert_eq!(s.agents[0].position,[1.5,0.,0.]);
        assert_eq!(s.motion_snapshot()[0].2,2);
    }
    #[test]fn reject_degenerate_saved_motion_edge(){
        let n=Navigation::new(vec![Node{position:[0.;3],links:[1,NONE,NONE,NONE]},Node{position:[0.;3],links:[NONE;4]}]).unwrap();
        let s=Simulation::new(n,vec![],vec![],vec![seed()]);
        assert!(s.validate_motion_save(&[(1,1,1,0.5,None)],&s.saved_nodes()).is_err());
    }
    #[test]fn partial_edge_and_root_phase_roundtrip(){
        use xray_game::skeleton::RootCurve;
        let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,2],links:vec![(0,1)]}],vec![seed()]);
        s.register_root_curves(1,Some(std::sync::Arc::new(RootCurve::new(vec![0.,0.25,2.],1.).unwrap())),None);
        s.advance_checked(0.1,[0.;3],|_,_|1.);
        let position=s.agents[0].position;let phase=s.agents[0].root_phase;let nodes=s.saved_nodes();let rows=s.motion_snapshot();
        assert_eq!(rows.len(),1);s.restore_nodes(&nodes).unwrap();s.restore_motion(&rows).unwrap();
        assert!(distance(s.agents[0].position,position)<0.0001);assert_eq!(s.agents[0].root_phase,phase);
        let mut bad=rows;bad[0].1=2;assert!(s.validate_motion_save(&bad,&nodes).is_err());
    }
    #[test]fn sampled_root_curve_uses_accepted_distance(){
        use xray_game::skeleton::RootCurve;
        let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,2],links:vec![(0,1)]}],vec![seed()]);
        let curve=std::sync::Arc::new(RootCurve::new(vec![0.,0.25,2.],1.).unwrap());
        assert!(s.register_root_curves(1,Some(curve),None));
        s.advance_checked(0.1,[0.;3],|_,_|0.5);
        assert!((s.agents[0].position[0]-0.025).abs()<0.0001);
        assert!((s.agents[0].root_phase.unwrap()-0.05).abs()<0.0001);
        s.advance_checked(0.1,[0.;3],|_,_|0.);
        assert!((s.agents[0].root_phase.unwrap()-0.05).abs()<0.0001);
    }
    #[test]fn root_pace_and_collision_preserve_graph_edges(){
        let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,2],links:vec![(0,1)]}],vec![seed()]);
        assert!(s.register_root_speeds(1,Some(2.),None));
        s.advance_checked(0.1,[0.;3],|_,_|0.);
        assert_eq!(s.agents[0].position,[0.;3]);assert_eq!(s.agents[0].node,0);
        s.advance_checked(0.1,[0.;3],|_,_|0.5);
        assert!((s.agents[0].position[0]-0.1).abs()<0.0001);
        assert_eq!(s.agents[0].node,0);
        s.advance(0.1,[0.;3]);assert!((s.agents[0].distance_travelled-0.3).abs()<0.0001);
        assert!(!s.register_root_speeds(1,Some(f32::NAN),Some(100.)));
    }
    #[test]fn moves_on_patrol(){let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,2],links:vec![(0,1)]}],vec![seed()]);for _ in 0..20{s.advance(0.1,[0.;3]);}assert_eq!(s.agents[0].position,[2.,0.,0.]);}
    #[test]fn entering_online_does_not_spend_offline_backlog(){
        let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,2],links:vec![(0,1)]}],vec![seed()]);
        for _ in 0..8{s.advance(0.1,[200.,0.,0.]);}
        let before=s.agents[0].position;
        s.advance_checked(0.1,[0.;3],|_,_|1.);
        assert!(distance(before,s.agents[0].position)<=0.151);
    }
    #[test]fn simulation_uses_authored_switch_profile(){
        let mut s=Simulation::new(nav(),vec![],vec![],vec![seed()]);s.set_switch_profile(switching::SwitchProfile::from_authored(20.,0.25).unwrap());
        s.advance(0.1,[16.,0.,0.]);assert!(!s.agents[0].online);
        s.advance(0.1,[0.;3]);assert!(s.agents[0].online);
        s.advance(0.1,[23.,0.,0.]);assert!(s.agents[0].online);
        s.advance(0.1,[40.,0.,0.]);assert!(!s.agents[0].online);
    }
    #[test]fn trade_relation_requires_current_online_npc_binding(){
        use xray_game::inventory::retail::TradeRelation;
        let mut s=Simulation::new(nav(),vec![],vec![],vec![seed()]);s.trader_npcs.insert(5,1);
        let relation=TradeRelation::from_basis_points(7500).unwrap();
        s.set_actor_trade_relation(1,Some(relation)).unwrap();assert_eq!(s.trade_relation(5),None);
        s.advance(0.1,[0.;3]);assert_eq!(s.trade_relation(5),Some(relation));
        s.set_actor_trade_relation(1,None).unwrap();assert_eq!(s.trade_relation(5),None);
        s.set_actor_trade_relation(1,Some(relation)).unwrap();s.advance(0.1,[200.,0.,0.]);assert_eq!(s.trade_relation(5),None);
    }
    #[test]fn online_hysteresis(){let mut s=Simulation::new(nav(),vec![],vec![],vec![seed()]);s.advance(0.1,[0.;3]);assert!(s.agents[0].online);s.advance(0.1,[90.,0.,0.]);assert!(s.agents[0].online);s.advance(0.1,[110.,0.,0.]);assert!(!s.agents[0].online);}
    #[test]fn offline_advances(){let mut s=Simulation::new(nav(),vec![],vec![],vec![seed()]);for _ in 0..30{s.advance(0.1,[200.,0.,0.]);}assert!(s.agents[0].position[0]>0.);assert!(!s.agents[0].online);}
    #[test]fn duplicate_seeds(){let s=Simulation::new(nav(),vec![],vec![],vec![seed(),seed()]);assert_eq!(s.agents.len(),1);}
}


impl Simulation{
    pub fn motion_snapshot(&self)->Vec<SavedMotion>{
        self.agents.iter().filter_map(|a|{
            if self.exits.contains_key(&a.seed.id){return None;}
            let next=*a.route.get(a.cursor)?;let goal=*a.route.last()?;
            if !self.nav.links(a.node).any(|n|n==next){return None;}
            let from=self.nav.position(a.node)?;let to=self.nav.position(next)?;let len=distance(from,to);
            if len<0.001{return None;}
            let progress=distance(from,a.position)/len;
            if !progress.is_finite()||!(0.0..1.0).contains(&progress){return None;}
            let expected:Point=std::array::from_fn(|i|from[i]+(to[i]-from[i])*progress);
            if distance(expected,a.position)>0.002{return None;}
            let root=a.root_mode.and_then(|m|self.root_curves.get(&a.seed.id)?.get(usize::from(m))?.as_ref().map(|_|(m,a.root_distance)));
            Some((a.seed.id,next,goal,progress,root))
        }).collect()
    }
    pub fn validate_motion_save(&self,rows:&[SavedMotion],nodes:&[(u32,u32,f32)])->Result<(),String>{
        if rows.len()>128{return Err("NPC motion save budget".into());}
        let mut ids=std::collections::BTreeSet::new();
        for (id,next,goal,progress,root) in rows{
            let node=nodes.iter().find(|r|r.0==*id).ok_or("motion anchor missing")?.1;
            if !ids.insert(*id)||!self.agents.iter().any(|a|a.seed.id==*id)||!progress.is_finite()||!(0.0..1.0).contains(progress)||!self.nav.links(node).any(|n|n==*next)||self.nav.route(*next,*goal,12_000).is_none(){return Err("invalid NPC motion route".into());}
            let from=self.nav.position(node).ok_or("motion anchor missing")?;
            let to=self.nav.position(*next).ok_or("motion target missing")?;
            if distance(from,to)<0.001{return Err("degenerate saved NPC edge".into());}
            if let Some((running,d))=root{
                let c=self.root_curves.get(id).and_then(|c|c[usize::from(*running)].as_ref()).ok_or("saved root curve unavailable")?;
                if !d.is_finite()||*d<0.||*d>=c.total(){return Err("invalid root distance".into());}
            }
        }Ok(())
    }
    pub fn restore_motion(&mut self,rows:&[SavedMotion])->Result<(),String>{
        self.validate_motion_save(rows,&self.saved_nodes())?;
        for (id,next,goal,progress,root) in rows{
            let a=self.agents.iter_mut().find(|a|a.seed.id==*id).ok_or("motion NPC missing")?;
            let from=self.nav.position(a.node).ok_or("motion anchor missing")?;let to=self.nav.position(*next).ok_or("motion target missing")?;
            let mut path=vec![a.node];path.extend(self.nav.route(*next,*goal,12_000).ok_or("motion route missing")?);
            a.position=std::array::from_fn(|i|from[i]+(to[i]-from[i])* *progress);a.route=path;a.cursor=1;a.pause=0.;
            if let Some((p,_))=a.patrol{if let Some(j)=self.patrols.get(p).and_then(|p|p.nodes.iter().position(|n|n==goal)){a.patrol=Some((p,j));}}
            if let Some((running,d))=root{
                let c=self.root_curves[id][usize::from(*running)].as_ref().unwrap();
                a.root_mode=Some(*running);a.root_distance=*d;a.root_phase=Some(c.phase_at(*d));
                a.motion=if *running{Motion::Run}else{Motion::Walk};
            }
        }Ok(())
    }
    pub fn saved_nodes(&self)->Vec<(u32,u32,f32)>{self.agents.iter().map(|a|(a.seed.id,a.node,a.yaw)).collect()}
    pub fn validate_nodes(&self,rows:&[(u32,u32,f32)])->Result<(),String>{
        if rows.len()!=self.agents.len(){return Err("NPC count mismatch".into());}
        let mut ids=std::collections::BTreeSet::new();
        for &(id,node,yaw) in rows{
            if !ids.insert(id)||!yaw.is_finite()||self.nav.position(node).is_none()||!self.agents.iter().any(|a|a.seed.id==id){return Err("invalid saved NPC anchor".into());}
        }Ok(())
    }
    pub fn restore_nodes(&mut self,rows:&[(u32,u32,f32)])->Result<(),String>{
        self.validate_nodes(rows)?;
        for a in &mut self.agents{
            let &(_,node,yaw)=rows.iter().find(|r|r.0==a.seed.id).unwrap();
            a.node=node;a.position=self.nav.position(node).unwrap();a.yaw=yaw.rem_euclid(std::f32::consts::TAU);
            a.route.clear();a.cursor=0;a.pause=0.;a.offline_time=0.;a.motion=Motion::Idle;a.behavior=Behavior::Waiting;a.online=false;a.distance_travelled=0.;a.blocked_time=0.;a.avoid=None;a.root_phase=None;a.root_distance=0.;a.root_mode=None;
            if let Some(job)=self.job_by_agent.get(&a.seed.id).and_then(|i|self.jobs.get(*i)){
                let p=&self.patrols[job.patrol];a.patrol=Some((job.patrol,p.nodes.iter().position(|n|*n==node).unwrap_or(0)));
            }else{
                // Reconstruct from authored startup selection and saved anchor,
                // not the patrol target in the session being overwritten.
                a.patrol=if self.assigned.contains_key(&a.seed.id)||self.characters.get(&a.seed.id).is_some_and(|c|c.no_random){None}else{
                    a.incidental_patrol.and_then(|p|self.patrols.get(p).and_then(|patrol|{
                        patrol.nodes.iter().enumerate().filter_map(|(j,&n)|self.nav.position(n).map(|pos|(j,distance(a.position,pos))))
                            .min_by(|a,b|a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))).map(|(j,_)|(p,j))
                    }))
                };
            }
        }self.pending_signals.clear();self.accumulator=0.;self.plan_cursor=0;self.move_cursor=0;self.job_refresh=0.;Ok(())
    }
}

#[cfg(test)]
mod assigned_tests{
    use super::*;
    #[test]fn authored_home(){let nav=Navigation::new(vec![Node{position:[0.,0.,0.],links:[1,NONE,NONE,NONE]},Node{position:[12.,0.,0.],links:[0,NONE,NONE,NONE]}]).unwrap();let mut s=Simulation::new(nav,vec![Terrain{name:"home".into(),position:[12.,0.,0.],node:1}],vec![],vec![Seed{id:5,squad:None,section:"test".into(),visual:None,position:[0.;3],node:0}]);assert!(!s.assign_terrain(5,99));assert!(s.assign_terrain(5,1));for _ in 0..100{s.advance(0.1,[0.;3]);}assert_eq!(s.agents[0].position,[12.,0.,0.]);}
}

#[cfg(test)]
mod job_tests{
    use super::*;
    fn sim()->Simulation{
        let nav=Navigation::new(vec![Node{position:[0.;3],links:[1,NONE,NONE,NONE]},Node{position:[1.,0.,0.],links:[2,NONE,NONE,NONE]},Node{position:[2.,0.,0.],links:[NONE;4]}]).unwrap();
        let seeds=(0..2).map(|i|Seed{id:0x8000_0000+i,squad:None,section:"named_npc".into(),visual:None,position:[0.;3],node:0}).collect();
        let mut s=Simulation::new(nav,vec![Terrain{name:"home".into(),position:[0.;3],node:0}],vec![Patrol{name:"job".into(),nodes:vec![1,2],links:vec![(0,1)]}],seeds);
        for i in 0..2{assert!(s.assign_terrain(0x8000_0000+i,0));}s
    }
    #[test]fn exclusive_and_stable(){let mut s=sim();let job=Job{name:"one".into(),terrain:0,section:"named_npc".into(),patrol:0,priority:100};assert_eq!(s.install_jobs(vec![job.clone(),job]),1);assert!(s.job(0x8000_0000).is_some());assert!(s.job(0x8000_0001).is_none());for _ in 0..100{s.advance(0.1,[0.;3]);}assert!(s.job_arrived(0x8000_0000));assert_eq!(s.agents[0].position,[2.,0.,0.]);}
    #[test]fn conflicting_job_identity_is_not_selected(){
        let mut s=sim();
        let a=Job{name:"one".into(),terrain:0,section:"named_npc".into(),patrol:0,priority:1};let mut b=a.clone();b.priority=2;
        assert_eq!(s.install_jobs(vec![a.clone(),b,a]),0);assert!(s.jobs.is_empty());
    }
    #[test]fn refill_waits_for_navigation_anchor(){
        let mut s=sim();
        s.agents[0].position=[0.5,0.,0.];
        s.agents[1].position=[0.5,0.,0.];
        assert_eq!(s.install_jobs(vec![Job{name:"one".into(),terrain:0,section:"named_npc".into(),patrol:0,priority:1}]),0);
        s.agents[1].position=[0.;3];assert_eq!(s.refill_jobs(),1);
        assert!(s.job(0x8000_0000).is_none());assert!(s.job(0x8000_0001).is_some());
    }
    #[test]fn refill_vacancy_preserves_exclusivity(){
        let mut s=sim();let job=Job{name:"one".into(),terrain:0,section:"named_npc".into(),patrol:0,priority:1};
        s.install_jobs(vec![job]);assert_eq!(s.refill_jobs(),0);
        s.agents.retain(|a|a.seed.id!=0x8000_0000);
        for _ in 0..12{s.advance(0.1,[0.;3]);}
        assert!(s.job(0x8000_0000).is_none());assert_eq!(s.job(0x8000_0001).unwrap().name,"one");
        assert_eq!(s.refill_jobs(),0);
    }
    #[test]fn vacancy_matching_reassigns_only_provisional_jobs(){
        let mut s=sim();
        s.set_job_names(0x8000_0000,vec!["special".into()]);
        let jobs=vec![Job{name:"general".into(),terrain:0,section:"named_npc".into(),patrol:0,priority:100},Job{name:"special".into(),terrain:0,section:"special".into(),patrol:0,priority:50}];
        assert_eq!(s.install_jobs(jobs),2);
        assert_eq!(s.job(0x8000_0000).unwrap().name,"special");
        assert_eq!(s.job(0x8000_0001).unwrap().name,"general");
        assert!(s.assign_terrain(0x8000_0000,0));
        assert_eq!(s.refill_jobs(),0);
        assert_eq!(s.job(0x8000_0000).unwrap().name,"special");
    }
    #[test]fn exact_section_required(){let mut s=sim();assert_eq!(s.install_jobs(vec![Job{name:"one".into(),terrain:0,section:"other".into(),patrol:0,priority:1}]),0);}
    #[test]fn startup_group_identity(){let mut s=sim();s.advance(0.1,[0.;3]);assert_eq!(s.groups(),vec![Group{key:0x8000_0000,members:vec![0x8000_0000,0x8000_0001],online:2}]);}
}

#[cfg(test)]
mod spawn_0554_tests{
    use super::*;
    #[test]fn preferred_spacing_uses_linked_node(){let n=Navigation::new(vec![Node{position:[0.;3],links:[1,NONE,NONE,NONE]},Node{position:[1.,0.,0.],links:[2,NONE,NONE,NONE]},Node{position:[2.,0.,0.],links:[NONE;4]}]).unwrap();assert_eq!(n.spawn_node_spaced(0,[0.;3],&[[0.;3]],3.,1.8),Some(2));}
    #[test]fn placement_uses_clear_linked_nodes(){let n=Navigation::new(vec![Node{position:[0.;3],links:[1,NONE,NONE,NONE]},Node{position:[0.3,0.,0.],links:[2,NONE,NONE,NONE]},Node{position:[1.,0.,0.],links:[NONE;4]},Node{position:[0.,0.,1.],links:[NONE;4]}]).unwrap();assert_eq!(n.spawn_node(0,[0.;3],&[[0.;3]],3.),Some(2));assert_eq!(n.spawn_node(0,[0.;3],&[[0.;3],[1.,0.,0.]],3.),None);}
    #[test]fn different_floor_is_not_overlap(){assert!(spawn_separated([0.;3],[0.,3.,0.]));assert!(!spawn_separated([0.;3],[0.2,0.,0.]));}
}

#[cfg(test)]
mod identity_0554_tests{
    use super::*;
    #[test]fn named_job_matches_spawn_identity(){
        let n=Navigation::new(vec![Node{position:[0.;3],links:[NONE;4]}]).unwrap();
        let mut s=Simulation::new(n,vec![Terrain{name:"home".into(),position:[0.;3],node:0}],vec![Patrol{name:"job".into(),nodes:vec![0],links:vec![]}],vec![Seed{id:3,squad:None,section:"generic".into(),visual:None,position:[0.;3],node:0}]);
        s.assign_terrain(3,0);s.set_job_names(3,vec!["named_npc".into()]);assert_eq!(s.install_jobs(vec![Job{name:"job".into(),terrain:0,section:"named_npc".into(),patrol:0,priority:1}]),1);
    }
}

#[cfg(test)]
mod home_0580_tests{
    use super::*;
    fn fixture()->Simulation{
        let nav=Navigation::new(vec![Node{position:[0.;3],links:[1,NONE,NONE,NONE]},Node{position:[1.,0.,0.],links:[0,NONE,NONE,NONE]}]).unwrap();
        let mut s=Simulation::new(nav,vec![Terrain{name:"a".into(),position:[0.;3],node:0},Terrain{name:"b".into(),position:[1.,0.,0.],node:1}],vec![],vec![Seed{id:1,squad:None,section:"generic".into(),visual:None,position:[0.;3],node:0}]);
        s.set_job_names(1,vec!["named".into()]);s
    }
    fn job(node:u32)->Job{Job{name:"job".into(),terrain:node,section:"named".into(),patrol:0,priority:1}}
    #[test]fn unique_home_only(){let mut s=fixture();assert_eq!(s.assign_exclusive_homes(&[job(0),job(1)]),0);assert_eq!(s.assign_exclusive_homes(&[job(1)]),1);assert_eq!(s.assigned_terrain(1),Some(1));assert_eq!(s.assign_exclusive_homes(&[job(0)]),0);}
    #[test]fn named_without_job_waits(){let mut s=fixture();s.characters.insert(1,character::Identity{no_random:true,..Default::default()});for _ in 0..50{s.advance(0.1,[0.;3]);}assert_eq!(s.agents[0].position,[0.;3]);}
    #[test]fn online_switch_discards_subsecond_movement_debt(){let mut s=fixture();for _ in 0..5{s.advance(0.1,[500.,0.,0.]);}assert!(s.agents[0].offline_time>0.3);s.advance(0.1,[0.;3]);assert!(s.agents[0].online);assert_eq!(s.agents[0].offline_time,0.0);}
}
