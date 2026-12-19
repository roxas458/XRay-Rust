//! CPU-only visibility preparation. Workers receive immutable bounds and
//! write disjoint result slices; GPU handles and mutable LOD state remain
//! on the render thread.
use super::{GpuMesh,visibility::{Bounds,Frustum},advanced_visibility::HomFrame};
#[derive(Clone,Copy)]
struct Job{bounds:Bounds,allowed:bool,dynamic:bool,hom_eligible:bool}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub(super) struct Decision{pub coarse:bool,pub camera:bool,pub hom_hidden:bool}
fn resolve(jobs:&[Job],out:&mut [Decision],frustum:&Frustum,hom:&HomFrame){
    for (job,d) in jobs.iter().zip(out.iter_mut()){
        let coarse=job.allowed&&(job.dynamic||frustum.visible(job.bounds));
        let hidden=coarse&&job.hom_eligible&&hom.count()>0&&hom.occluded(job.bounds);
        *d=Decision{coarse,camera:coarse&&!hidden,hom_hidden:hidden};
    }
}
fn prepare(jobs:&[Job],out:&mut [Decision],frustum:&Frustum,hom:&HomFrame,parallel:bool)->bool{
    if parallel&&jobs.len()>=2{
        let ok=std::thread::scope(|scope|{
            let mid=jobs.len()/2;
            let (a,b)=jobs.split_at(mid);let (x,y)=out.split_at_mut(mid);
            match std::thread::Builder::new().name("xray-visibility".into()).spawn_scoped(scope,move||resolve(a,x,frustum,hom)){
                Ok(worker)=>{resolve(b,y,frustum,hom);worker.join().is_ok()},
                Err(_)=>false,
            }
        });
        if ok{return true;}
    }
    resolve(jobs,out,frustum,hom);false
}
#[derive(Default)]
pub(super) struct Scratch{jobs:Vec<Job>,pub results:Vec<Decision>,pub parallel:bool}
impl Scratch{
    pub fn rebuild(&mut self,meshes:&[GpuMesh],frustum:&Frustum,hom:&HomFrame,sector_mask:Option<&[bool]>,parallel:bool){
        self.jobs.clear();
        self.jobs.extend(meshes.iter().map(|m|Job{bounds:m.bounds,allowed:!m.hidden&&(m.dynamic||crate::portal::batch_visible(&m.sectors,sector_mask)),dynamic:m.dynamic,hom_eligible:!m.dynamic&&!m.transparent&&!m.sectors.is_empty()}));
        self.results.resize(self.jobs.len(),Decision::default());
        self.parallel=prepare(&self.jobs,&mut self.results,frustum,hom,parallel&&self.jobs.len()>=1024);
    }
}
pub(super) fn enabled()->bool{
    std::env::var("XRAY_PARALLEL_VISIBILITY").as_deref()==Ok("1")&&std::thread::available_parallelism().is_ok_and(|n|n.get()>1)
}
#[cfg(test)]
mod tests{
    use super::*;
    use glam::{Mat4,Vec3};
    #[test]fn serial_and_parallel_match_in_mesh_order(){
        let jobs=(0..1030).map(|i|Job{bounds:Bounds{center:Vec3::new(i as f32/100.,0.,0.5),radius:0.1},allowed:i%3!=0,dynamic:i%5==0,hom_eligible:true}).collect::<Vec<_>>();
        let f=Frustum::new(Mat4::IDENTITY);let h=HomFrame::new(Mat4::IDENTITY,&[]);
        let mut a=vec![Decision::default();jobs.len()];let mut b=a.clone();
        let _=prepare(&jobs,&mut a,&f,&h,false);let _=prepare(&jobs,&mut b,&f,&h,true);
        assert_eq!(a,b);assert!(!a[0].coarse);assert!(a[1000].camera);assert!(!a[1001].coarse);
    }
    #[test]fn rejected_static_and_allowed_dynamic_keep_separate_results(){
        let bounds=Bounds{center:Vec3::splat(100.),radius:0.01};
        let jobs=[Job{bounds,allowed:true,dynamic:false,hom_eligible:true},Job{bounds,allowed:true,dynamic:true,hom_eligible:false}];
        let f=Frustum::new(Mat4::IDENTITY);let h=HomFrame::new(Mat4::IDENTITY,&[]);let mut out=[Decision::default();2];
        resolve(&jobs,&mut out,&f,&h);assert!(!out[0].camera);assert!(out[1].camera);
    }
}
