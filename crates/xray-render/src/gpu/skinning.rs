//! GPU deformation for validated NPC rigs. Compute writes the existing
//! interleaved render vertex buffer, shared by color and shadow passes.
use super::{GpuMesh,live::LivePreview};
use std::collections::BTreeMap;
use wgpu::util::DeviceExt;
const BUDGET:u64=32*1024*1024;
#[repr(C)]
#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
struct SkinVertex{position:[f32;4],indices:[u32;4],weights:[f32;4],surface:[f32;4]}
#[repr(C)]
#[derive(Clone,Copy,bytemuck::Pod,bytemuck::Zeroable)]
struct Settings{origin:[f32;4],rotation:[f32;4]}
struct Part{
    _rest:wgpu::Buffer,palette:wgpu::Buffer,settings:wgpu::Buffer,
    group:wgpu::BindGroup,count:u32,joints:usize,
}
pub(super) struct Skinning{pipeline:wgpu::ComputePipeline,parts:BTreeMap<usize,Part>}
fn groups(count:u32)->u32{count.div_ceil(64)}
impl Skinning{
    pub(super) fn part_count(&self)->usize{self.parts.len()}
    pub(super) fn new(device:&wgpu::Device,live:&LivePreview,meshes:&[GpuMesh])->Option<Self>{
        if std::env::var("XRAY_DISABLE_GPU_SKINNING").ok().as_deref()==Some("1"){return None;}
        let limits=device.limits();
        if limits.max_storage_buffers_per_shader_stage<3||limits.max_compute_invocations_per_workgroup<64||limits.max_compute_workgroup_size_x<64{return None;}
        if !live.visuals.iter().any(|v|v.model.rig.is_some()){return None;}
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("NPC skinning"),source:wgpu::ShaderSource::Wgsl(include_str!("skinning.wgsl").into())});
        let pipeline=device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor{label:Some("NPC skinning"),layout:None,module:&shader,entry_point:"skin"});
        let layout=pipeline.get_bind_group_layout(0);
        let mut parts=BTreeMap::new();let mut bytes=0u64;
        let binding_limit=u64::from(limits.max_storage_buffer_binding_size).min(limits.max_buffer_size);
        for visual in &live.visuals{
            let Some(rig)=visual.model.rig.as_ref()else{continue;};
            for (j,rest) in visual.model.rest.iter().enumerate(){
                let Some(index)=visual.first.checked_add(j)else{continue;};
                let Some(mesh)=meshes.get(index)else{continue;};
                let Some(weights)=rig.influences(j)else{continue;};
                let Ok(count)=u32::try_from(rest.len())else{continue;};
                if count==0||rest.len()!=weights.len()||rest.len()!=mesh.base_vertices.len()||groups(count)>limits.max_compute_workgroups_per_dimension{continue;}
                let joints=rig.joint_count();
                let input_bytes=u64::from(count)*64;let palette_bytes=joints as u64*64;
                let output_bytes=u64::from(count)*24;
                let cost=input_bytes+palette_bytes+32;
                if [input_bytes,palette_bytes,output_bytes].iter().any(|n|*n>binding_limit)||bytes+cost>BUDGET{continue;}
                let packed=rest.iter().zip(weights).zip(&mesh.base_vertices).map(|((p,w),v)|SkinVertex{
                    position:[p[0],p[1],p[2],1.],indices:w.indices.map(u32::from),weights:w.weights,surface:[v.uv[0],v.uv[1],v.light,0.]
                }).collect::<Vec<_>>();
                let rest=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("NPC rest"),contents:bytemuck::cast_slice(&packed),usage:wgpu::BufferUsages::STORAGE});
                let palette=device.create_buffer(&wgpu::BufferDescriptor{label:Some("NPC palette"),size:palette_bytes,usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
                let settings=device.create_buffer(&wgpu::BufferDescriptor{label:Some("NPC transform"),size:32,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
                let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("NPC skinning"),layout:&layout,entries:&[
                    wgpu::BindGroupEntry{binding:0,resource:rest.as_entire_binding()},
                    wgpu::BindGroupEntry{binding:1,resource:palette.as_entire_binding()},
                    wgpu::BindGroupEntry{binding:2,resource:mesh.vertices.as_entire_binding()},
                    wgpu::BindGroupEntry{binding:3,resource:settings.as_entire_binding()},
                ]});
                parts.insert(index,Part{_rest:rest,palette,settings,group,count,joints});bytes+=cost;
            }
        }
        eprintln!("XRAY_GPU_SKINNING_ALLOC: parts={}; extra_payload_bytes={bytes}",parts.len());
        (!parts.is_empty()).then_some(Self{pipeline,parts})
    }
    pub(super) fn encode(&self,index:usize,palette:&[glam::Mat4],origin:[f32;3],s:f32,c:f32,queue:&wgpu::Queue,encoder:&mut wgpu::CommandEncoder)->bool{
        let Some(part)=self.parts.get(&index)else{return false;};
        if palette.len()!=part.joints||palette.iter().any(|m|!m.is_finite())||origin.iter().chain([s,c].iter()).any(|x|!x.is_finite()){return false;}
        let matrices=palette.iter().map(|m|m.to_cols_array()).collect::<Vec<_>>();
        let settings=Settings{origin:[origin[0],origin[1],origin[2],0.],rotation:[s,c,0.,0.]};
        queue.write_buffer(&part.palette,0,bytemuck::cast_slice(&matrices));
        queue.write_buffer(&part.settings,0,bytemuck::bytes_of(&settings));
        let mut pass=encoder.begin_compute_pass(&wgpu::ComputePassDescriptor{label:Some("NPC skinning"),timestamp_writes:None});
        pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,&part.group,&[]);pass.dispatch_workgroups(groups(part.count),1,1);
        true
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn packed_shader_layout(){assert_eq!(std::mem::size_of::<SkinVertex>(),64);assert_eq!(std::mem::size_of::<Settings>(),32);assert_eq!(std::mem::size_of::<crate::Vertex>(),24);}
    #[test]fn dispatch_rounds_up(){assert_eq!(groups(1),1);assert_eq!(groups(64),1);assert_eq!(groups(65),2);assert_eq!(groups(100_000),1563);}
}
