#![forbid(unsafe_code)]
//! Non-combat, bounded level-local simulation. No scripting or cross-level transfer.
use std::{cmp::Ordering,collections::{BinaryHeap,HashMap}};
use xray_game::Motion;
pub type Point=[f32;3];
pub const NONE:u32=u32::MAX;
const MAX_NODES:usize=4_000_000;
pub fn distance(a:Point,b:Point)->f32{a.iter().zip(b).map(|(x,y)|(x-y).powi(2)).sum::<f32>().sqrt()}
fn valid(p:Point)->bool{p.iter().all(|v|v.is_finite()&&v.abs()<1.0e6)}
#[derive(Clone,Copy,Debug)]
pub struct Node{pub position:Point,pub links:[u32;4]}
pub struct Navigation{nodes:Vec<Node>}
#[derive(Clone,Copy)]
struct Entry{node:u32,cost:f32,rank:f32}
impl PartialEq for Entry{fn eq(&self,o:&Self)->bool{self.node==o.node&&self.rank.total_cmp(&o.rank)==Ordering::Equal&&self.cost.total_cmp(&o.cost)==Ordering::Equal}}
impl Eq for Entry{}
impl Ord for Entry{fn cmp(&self,o:&Self)->Ordering{o.rank.total_cmp(&self.rank).then_with(||o.cost.total_cmp(&self.cost)).then_with(||o.node.cmp(&self.node))}}
impl PartialOrd for Entry{fn partial_cmp(&self,o:&Self)->Option<Ordering>{Some(self.cmp(o))}}
impl Navigation{
    pub fn new(nodes:Vec<Node>)->Result<Self,String>{
        if nodes.is_empty()||nodes.len()>MAX_NODES||nodes.iter().any(|n|!valid(n.position)||n.links.iter().any(|&i|i!=NONE&&i as usize>=nodes.len())){return Err("invalid navigation map".into());}
        Ok(Self{nodes})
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
    pub fn route(&self,start:u32,goal:u32,budget:usize)->Option<Vec<u32>>{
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
#[derive(Clone,Debug)]
pub struct Seed{pub id:u32,pub squad:Option<u16>,pub section:String,pub visual:Option<String>,pub position:Point,pub node:u32}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Behavior{Waiting,Patrol,VisitTerrain}
#[derive(Clone,Debug)]
pub struct Agent{
    pub seed:Seed,pub position:Point,pub yaw:f32,pub online:bool,pub motion:Motion,pub behavior:Behavior,
    node:u32,route:Vec<u32>,cursor:usize,pause:f32,offline_time:f32,patrol:Option<(usize,usize)>,
}
pub struct Simulation{pub nav:Navigation,pub terrains:Vec<Terrain>,pub patrols:Vec<Patrol>,pub agents:Vec<Agent>,accumulator:f32,plan_cursor:usize,assigned:HashMap<u32,u32>}
impl Simulation{
    pub fn new(nav:Navigation,terrains:Vec<Terrain>,patrols:Vec<Patrol>,seeds:Vec<Seed>)->Self{
        let mut agents=Vec::new();let mut ids=std::collections::BTreeSet::new();
        for seed in seeds.into_iter().take(128){
            if !ids.insert(seed.id){continue;}
            let Some(node)=nav.anchor(seed.node,seed.position) else{continue;};
            let Some(position)=nav.position(node) else{continue;};
            let patrol=patrols.iter().enumerate().flat_map(|(i,p)|p.nodes.iter().enumerate().map(move |(j,&n)|(i,j,n)))
                .filter_map(|(i,j,n)|nav.position(n).map(|p|(i,j,distance(position,p))))
                .filter(|t|t.2<40.).min_by(|a,b|a.2.total_cmp(&b.2)).map(|(i,j,_)|(i,j));
            agents.push(Agent{seed,position,yaw:0.,online:false,motion:Motion::Idle,behavior:Behavior::Waiting,node,route:Vec::new(),cursor:0,pause:0.,offline_time:0.,patrol});
        }
        Self{nav,terrains,patrols,agents,accumulator:0.,plan_cursor:0,assigned:HashMap::new()}
    }
    /// Keep a starting agent associated with its authored smart terrain.
    pub fn assign_terrain(&mut self,id:u32,node:u32)->bool{
        if !self.terrains.iter().any(|t|t.node==node){return false;}
        let Some(agent)=self.agents.iter_mut().find(|a|a.seed.id==id)else{return false;};
        // Explicit startup assignments override incidental nearest-patrol guesses.
        self.assigned.insert(id,node);agent.patrol=None;agent.route.clear();agent.cursor=0;agent.pause=0.;true
    }
    fn plan(&mut self,i:usize){
        let a=&mut self.agents[i];
        if a.cursor<a.route.len()||a.pause>0.{return;}
        let mut goal=None;
        let assigned=self.assigned.get(&a.seed.id).copied();
        let home=assigned.and_then(|n|self.nav.position(n)).unwrap_or(a.seed.position);
        if let Some((p,j))=a.patrol{
            if let Some(patrol)=self.patrols.get(p){
                let current=patrol.nodes.get(j).copied();
                if current.is_some_and(|n|n!=a.node){goal=current;}
                else if let Some((_,to))=patrol.links.iter().find(|(from,to)|*from==j&&*to<patrol.nodes.len()){
                    goal=Some(patrol.nodes[*to]);a.patrol=Some((p,*to));
                }
                if goal.is_some(){a.behavior=Behavior::Patrol;}
            }
        }
        if goal.is_none(){
            if let Some(node)=assigned{
                if node!=a.node&&distance(home,a.position)>8.{goal=Some(node);a.behavior=Behavior::VisitTerrain;}
                else{a.pause=2.;a.behavior=Behavior::Waiting;return;}
            }
        }
        if goal.is_none(){
            goal=self.terrains.iter().filter(|t|t.node!=a.node).filter_map(|t|self.nav.position(t.node).map(|p|(t.node,distance(p,a.position))))
                .filter(|(n,d)|*d<=100.&&self.nav.position(*n).is_some_and(|p|distance(p,home)<=120.)).min_by(|a,b|a.1.total_cmp(&b.1)).map(|(n,_)|n);
            if goal.is_some(){a.behavior=Behavior::VisitTerrain;}
        }
        if let Some(path)=goal.and_then(|g|self.nav.route(a.node,g,12_000)){
            if path.len()>1{a.route=path;a.cursor=1;return;}
        }
        // A linked neighbour is a bounded local fallback, never a straight-line shortcut.
        if let Some(n)=self.nav.links(a.node).filter(|&n|self.nav.position(n).is_some_and(|p|distance(p,home)<=120.)).min_by_key(|&n|n.wrapping_add(a.seed.id).rotate_left(7)){a.route=vec![a.node,n];a.cursor=1;a.behavior=Behavior::Patrol;}
        else{a.pause=2.;a.behavior=Behavior::Waiting;}
    }
    pub fn advance(&mut self,elapsed:f32,observer:Point){
        if !elapsed.is_finite()||elapsed<0.||!valid(observer){return;}
        self.accumulator=(self.accumulator+elapsed.min(0.25)).min(0.5);
        while self.accumulator>=0.1{self.accumulator-=0.1;self.step(observer);}
    }
    fn step(&mut self,observer:Point){
        let count=self.agents.len();if count==0{return;}
        for _ in 0..count.min(4){let i=self.plan_cursor%count;self.plan_cursor=(self.plan_cursor+1)%count;self.plan(i);}
        for a in &mut self.agents{
            let d=distance(a.position,observer);
            a.online=if a.online{d<=100.}else{d<=80.};
            a.offline_time+=0.1;
            let dt=if a.online{let dt=a.offline_time;a.offline_time=0.;dt}else if a.offline_time>=1.{let dt=a.offline_time;a.offline_time=0.;dt}else{continue;};
            a.pause=(a.pause-dt).max(0.);
            a.motion=Motion::Idle;
            if a.pause>0.||a.cursor>=a.route.len(){continue;}
            let remaining=self.nav.position(*a.route.last().unwrap()).map(|p|distance(p,a.position)).unwrap_or(0.);
            let speed=if remaining>25.{4.}else{1.5};
            let mut travel=speed*dt;
            // Spend movement only on edges belonging to the current route.
            for _ in 0..32{
                if travel<=0.||a.cursor>=a.route.len(){break;}
                let n=a.route[a.cursor];let Some(target)=self.nav.position(n) else{a.route.clear();a.cursor=0;break;};
                let delta:Point=std::array::from_fn(|i|target[i]-a.position[i]);let len=distance(target,a.position);
                if len>0.001{
                    a.yaw=delta[0].atan2(delta[2]);a.motion=if speed>3.5{Motion::Run}else{Motion::Walk};
                }
                if len<=travel||len<=0.001{a.position=target;a.node=n;a.cursor+=1;travel=(travel-len).max(0.);}
                else{for i in 0..3{a.position[i]+=delta[i]*travel/len;}break;}
            }
            if a.cursor>=a.route.len(){a.pause=1.5;a.motion=Motion::Idle;a.behavior=Behavior::Waiting;}
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn nav()->Navigation{Navigation::new(vec![Node{position:[0.,0.,0.],links:[1,NONE,NONE,NONE]},Node{position:[1.,0.,0.],links:[2,NONE,NONE,NONE]},Node{position:[2.,0.,0.],links:[NONE;4]}]).unwrap()}
    fn seed()->Seed{Seed{id:1,squad:None,section:"npc".into(),visual:None,position:[0.;3],node:0}}
    #[test]fn directed_path(){let n=nav();assert_eq!(n.route(0,2,20),Some(vec![0,1,2]));assert!(n.route(2,0,20).is_none());}
    #[test]fn search_limit(){assert!(nav().route(0,2,0).is_none());}
    #[test]fn invalid_links(){assert!(Navigation::new(vec![Node{position:[0.;3],links:[2;4]}]).is_err());}
    #[test]fn nearest(){assert_eq!(nav().nearest([1.1,0.,0.],0.5),Some(1));assert_eq!(nav().nearest([10.,0.,0.],1.),None);}
    #[test]fn weighted_global(){let v=|edges|GameVertex{level:0,position:[0.;3],level_node:0,edges};let g=GameGraph::new(vec![v(vec![(1,8.),(2,1.)]),v(vec![]),v(vec![(1,1.)])]).unwrap();assert_eq!(g.route(0,1),Some(vec![0,2,1]));}
    #[test]fn moves_on_patrol(){let mut s=Simulation::new(nav(),vec![],vec![Patrol{name:"p".into(),nodes:vec![0,2],links:vec![(0,1)]}],vec![seed()]);for _ in 0..20{s.advance(0.1,[0.;3]);}assert_eq!(s.agents[0].position,[2.,0.,0.]);}
    #[test]fn online_hysteresis(){let mut s=Simulation::new(nav(),vec![],vec![],vec![seed()]);s.advance(0.1,[0.;3]);assert!(s.agents[0].online);s.advance(0.1,[90.,0.,0.]);assert!(s.agents[0].online);s.advance(0.1,[110.,0.,0.]);assert!(!s.agents[0].online);}
    #[test]fn offline_advances(){let mut s=Simulation::new(nav(),vec![],vec![],vec![seed()]);for _ in 0..30{s.advance(0.1,[200.,0.,0.]);}assert!(s.agents[0].position[0]>0.);assert!(!s.agents[0].online);}
    #[test]fn duplicate_seeds(){let s=Simulation::new(nav(),vec![],vec![],vec![seed(),seed()]);assert_eq!(s.agents.len(),1);}
}


impl Simulation{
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
            a.route.clear();a.cursor=0;a.pause=0.;a.offline_time=0.;a.motion=Motion::Idle;a.behavior=Behavior::Waiting;a.online=false;
        }self.accumulator=0.;self.plan_cursor=0;Ok(())
    }
}

#[cfg(test)]
mod assigned_tests{
    use super::*;
    #[test]fn authored_home(){let nav=Navigation::new(vec![Node{position:[0.,0.,0.],links:[1,NONE,NONE,NONE]},Node{position:[12.,0.,0.],links:[0,NONE,NONE,NONE]}]).unwrap();let mut s=Simulation::new(nav,vec![Terrain{name:"home".into(),position:[12.,0.,0.],node:1}],vec![],vec![Seed{id:5,squad:None,section:"test".into(),visual:None,position:[0.;3],node:0}]);assert!(!s.assign_terrain(5,99));assert!(s.assign_terrain(5,1));for _ in 0..100{s.advance(0.1,[0.;3]);}assert_eq!(s.agents[0].position,[12.,0.,0.]);}
}
