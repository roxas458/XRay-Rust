//! Conservative sector visibility foundation. No occlusion is inferred from missing data.
use std::collections::VecDeque;
pub struct Portal{pub sectors:[u16;2],pub vertices:Vec<[f32;3]>}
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
    #[test]fn chain_and_cycle(){let g=Topology::new(4,vec![p(0,1),p(1,2),p(2,0),p(2,3)]).unwrap();assert_eq!(g.visible(0,|p|p.sectors!=[2,3]),Some(vec![true,true,true,false]));}
    #[test]fn invalid_start_and_graph(){let g=Topology::new(2,vec![p(0,1)]).unwrap();assert!(g.visible(2,|_|true).is_none());assert!(Topology::new(2,vec![p(0,2)]).is_none());}
    #[test]fn shared_and_unknown_batches(){let v=[true,false];assert!(batch_visible(&[0,1],Some(&v)));assert!(!batch_visible(&[1],Some(&v)));assert!(batch_visible(&[],Some(&v)));assert!(batch_visible(&[9],Some(&v)));assert!(batch_visible(&[1],None));}
}
