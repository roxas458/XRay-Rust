//! Bounded preview animation bridge. Physics for NPCs is not implemented.
use super::{GpuMesh,Vec3};
use std::sync::Arc;
use xray_alife::Simulation;
use xray_game::Motion;
pub struct Clip{pub frames:Vec<Vec<Vec<[f32;3]>>>,pub seconds:f32}
pub struct Model{pub rest:Vec<Vec<[f32;3]>>,pub clips:[Option<Clip>;3]}
pub struct ActorVisual{pub agent:usize,pub first:usize,pub model:Arc<Model>,pub elapsed:f32,pub motion:Motion}
pub struct LivePreview{pub sim:Simulation,pub visuals:Vec<ActorVisual>,pub upload_clock:f32}
impl LivePreview{
    pub(super) fn owns_mesh(&self,index:usize)->bool{self.visuals.iter().any(|a|index>=a.first&&index-a.first<a.model.rest.len())}
    pub(super) fn advance(&mut self,dt:f32,observer:[f32;3],meshes:&mut [GpuMesh],queue:&wgpu::Queue){
        self.sim.advance(dt,observer);
        self.upload_clock+=dt;
        if self.upload_clock<1./20.{return;}
        let elapsed=self.upload_clock;self.upload_clock=0.;
        for visual in &mut self.visuals{
            let Some(a)=self.sim.agents.get(visual.agent) else{continue;};
            if a.motion!=visual.motion{visual.motion=a.motion;visual.elapsed=0.;}
            visual.elapsed+=elapsed;
            let mode=match a.motion{Motion::Idle=>0,Motion::Walk=>1,Motion::Run=>2};
            let clip=visual.model.clips[mode].as_ref().or_else(||if mode==2{visual.model.clips[1].as_ref()}else{None});
            let (positions,next,blend)=clip.filter(|c|c.seconds.is_finite()&&c.seconds>0.&&!c.frames.is_empty()).map(|c|{
                let frame=(visual.elapsed.rem_euclid(c.seconds)/c.seconds)*c.frames.len() as f32;
                let i=(frame as usize).min(c.frames.len()-1);
                (&c.frames[i],&c.frames[(i+1)%c.frames.len()],frame.fract())
            }).unwrap_or((&visual.model.rest,&visual.model.rest,0.));
            let (s,c)=a.yaw.sin_cos();
            for (j,local) in positions.iter().enumerate(){
                let Some(mesh)=meshes.get_mut(visual.first+j) else{continue;};
                mesh.hidden=!a.online;
                if mesh.hidden||mesh.base_vertices.len()!=local.len(){continue;}
                let other=next.get(j).filter(|p|p.len()==local.len()).unwrap_or(local);
                for ((v,p),q) in mesh.base_vertices.iter_mut().zip(local).zip(other){
                    let p:[f32;3]=std::array::from_fn(|k|p[k]+(q[k]-p[k])*blend);
                    v.position=[a.position[0]+c*p[0]+s*p[2],a.position[1]+p[1],a.position[2]-s*p[0]+c*p[2]];
                }
                mesh.center=Vec3::from_array(a.position);
                queue.write_buffer(&mesh.vertices,0,bytemuck::cast_slice(&mesh.base_vertices));
            }
        }
    }
}
