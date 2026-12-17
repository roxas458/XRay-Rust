//! Conservative sector visibility foundation. No occlusion is inferred from missing data.
use std::collections::VecDeque;
pub struct Portal{pub sectors:[u16;2],pub vertices:Vec<[f32;3]>}
/// Conservative screen-space aperture; all coordinates are NDC.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Aperture{pub min:[f32;2],pub max:[f32;2]}
impl Aperture{
    pub const FULL:Self=Self{min:[-1.;2],max:[1.;2]};
    fn valid(self)->bool{(0..2).all(|i|self.min[i].is_finite()&&self.max[i].is_finite()&&self.min[i]<=self.max[i])}
    pub fn intersect(self,b:Self)->Option<Self>{
        let r=Self{min:std::array::from_fn(|i|self.min[i].max(b.min[i])),max:std::array::from_fn(|i|self.max[i].min(b.max[i]))};
        (0..2).all(|i|r.min[i]<=r.max[i]).then_some(r)
    }
    fn union(self,b:Self)->Self{Self{min:std::array::from_fn(|i|self.min[i].min(b.min[i])),max:std::array::from_fn(|i|self.max[i].max(b.max[i]))}}
}
pub struct Topology{portals:Vec<Portal>,adjacency:Vec<Vec<usize>>}
impl Topology{
    pub fn new(count:usize,portals:Vec<Portal>)->Option<Self>{
        if count==0||count>4096||portals.len()>16384{return None;}
        let mut adjacency=vec![Vec::new();count];
        for (i,p) in portals.iter().enumerate(){
            let [a,b]=p.sectors.map(usize::from);
            if a==b||a>=count||b>=count||!(3..=6).contains(&p.vertices.len())||p.vertices.iter().flatten().any(|v|!v.is_finite()||v.abs()>1.0e6){return None;}
            adjacency[a].push(i);adjacency[b].push(i);
        }
        Some(Self{portals,adjacency})
    }
    pub fn count(&self)->usize{self.adjacency.len()}
    /// Revisit sectors when another portal expands their visible aperture.
    /// A finite work cap returns None, requiring an unrestricted fallback.
    pub fn clipped(&self,starts:&[u16],mut project:impl FnMut(&Portal)->Option<Aperture>)->Option<Vec<bool>>{
        if starts.is_empty()||starts.iter().any(|&s|usize::from(s)>=self.count()){return None;}
        // Only project portals reachable from the current seed sectors.
        // Outer None means unvisited; Some(None) means definitely rejected.
        let mut projected=vec![None::<Option<Aperture>>;self.portals.len()];
        let mut windows=vec![None;self.count()];let mut queue=VecDeque::new();
        let mut queued=vec![false;self.count()];
        for &s in starts{let i=usize::from(s);if windows[i].is_none(){windows[i]=Some(Aperture::FULL);queued[i]=true;queue.push_back(i);}}
        let mut work=0usize;
        while let Some(s)=queue.pop_front(){
            queued[s]=false;
            let aperture=windows[s]?;
            for &id in &self.adjacency[s]{
                work+=1;if work>131072{return None;}
                let screen=*projected[id].get_or_insert_with(||project(&self.portals[id]));
                if screen.is_some_and(|p|!p.valid()){return None;}
                let Some(next)=screen.and_then(|p|aperture.intersect(p))else{continue;};
                let [a,b]=self.portals[id].sectors.map(usize::from);let other=if a==s{b}else{a};
                let merged=windows[other].map_or(next,|old|old.union(next));
                if windows[other]!=Some(merged){windows[other]=Some(merged);if !queued[other]{queued[other]=true;queue.push_back(other);}}
            }
        }
        Some(windows.into_iter().map(|w|w.is_some()).collect())
    }
    /// Seed both adjacent sectors near a portal to avoid boundary flicker.
    pub fn boundary_seeds(&self,start:u16,mut near:impl FnMut(&Portal)->bool)->Vec<u16>{
        let mut seeds=vec![start];
        if let Some(ids)=self.adjacency.get(usize::from(start)){
            for &id in ids{let p=&self.portals[id];if near(p){for s in p.sectors{if !seeds.contains(&s){seeds.push(s);}}}}
        }
        seeds
    }
    /// Reachability using only definitely rejected portal polygons. Using the
    /// original camera frustum for all steps overestimates visibility.
    pub fn visible(&self,start:u16,mut may_pass:impl FnMut(&Portal)->bool)->Option<Vec<bool>>{
        let start=usize::from(start);if start>=self.count(){return None;}
        let mut seen=vec![false;self.count()];let mut queue=VecDeque::from([start]);seen[start]=true;
        while let Some(s)=queue.pop_front(){
            for &id in &self.adjacency[s]{
                let p=&self.portals[id];let [a,b]=p.sectors.map(usize::from);let other=if a==s{b}else{a};
                if !seen[other]&&may_pass(p){seen[other]=true;queue.push_back(other);}
            }
        }
        Some(seen)
    }
}
/// Missing/invalid membership always renders. Shared batches render if ANY sector is visible.
pub fn batch_visible(sectors:&[u16],visible:Option<&[bool]>)->bool{
    let Some(visible)=visible else{return true;};
    sectors.is_empty()||sectors.iter().any(|&s|visible.get(usize::from(s)).copied().unwrap_or(true))
}
#[cfg(test)]mod tests{
    use super::*;
    fn p(a:u16,b:u16)->Portal{Portal{sectors:[a,b],vertices:vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]]}}
    #[test]fn disjoint_portals_stop_recursive_view(){
        let g=Topology::new(3,vec![p(0,1),p(1,2)]).unwrap();
        let mask=g.clipped(&[0],|p|Some(if p.sectors==[0,1]{Aperture{min:[-1.,-1.],max:[-0.2,1.]}}else{Aperture{min:[0.2,-1.],max:[1.,1.]}}));
        assert_eq!(mask,Some(vec![true,true,false]));
        assert_eq!(g.clipped(&[0,1],|_|Some(Aperture::FULL)),Some(vec![true,true,true]));
    }
    #[test]fn alternate_path_expands_aperture(){
        let g=Topology::new(4,vec![p(0,1),p(0,2),p(2,1),p(1,3)]).unwrap();
        let left=Aperture{min:[-1.,-1.],max:[-0.2,1.]};let right=Aperture{min:[0.2,-1.],max:[1.,1.]};
        assert_eq!(g.clipped(&[0],|p|Some(if p.sectors==[0,1]{left}else{right})),Some(vec![true,true,true,true]));
        assert_eq!(g.boundary_seeds(0,|p|p.sectors==[0,1]),vec![0,1]);
    }
    #[test]fn only_reachable_portals_are_projected_once(){
        let g=Topology::new(5,vec![p(0,1),p(1,2),p(3,4)]).unwrap();
        let mut calls=0;
        assert_eq!(g.clipped(&[0],|_|{calls+=1;Some(Aperture::FULL)}),Some(vec![true,true,true,false,false]));
        assert_eq!(calls,2);
        let mut calls=0;assert_eq!(g.clipped(&[0],|_|{calls+=1;None}),Some(vec![true,false,false,false,false]));assert_eq!(calls,1);
    }
    #[test]fn invalid_aperture_requests_unrestricted_fallback(){
        let g=Topology::new(2,vec![p(0,1)]).unwrap();
        for window in [Aperture{min:[f32::NAN,-1.],max:[1.,1.]},Aperture{min:[0.5,-1.],max:[-0.5,1.]}]{
            assert!(g.clipped(&[0],|_|Some(window)).is_none());
        }
    }
    #[test]fn chain_and_cycle(){let g=Topology::new(4,vec![p(0,1),p(1,2),p(2,0),p(2,3)]).unwrap();assert_eq!(g.visible(0,|p|p.sectors!=[2,3]),Some(vec![true,true,true,false]));}
    #[test]fn invalid_start_and_graph(){let g=Topology::new(2,vec![p(0,1)]).unwrap();assert!(g.visible(2,|_|true).is_none());assert!(Topology::new(2,vec![p(0,2)]).is_none());}
    #[test]fn shared_and_unknown_batches(){let v=[true,false];assert!(batch_visible(&[0,1],Some(&v)));assert!(!batch_visible(&[1],Some(&v)));assert!(batch_visible(&[],Some(&v)));assert!(batch_visible(&[9],Some(&v)));assert!(batch_visible(&[1],None));}
}
