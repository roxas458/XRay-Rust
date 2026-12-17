//! Bounded local directional shadow map, with alpha-tested casters.
use super::{Mat4,Vec3,GpuMesh,Vertex};
pub(super) struct Shadow{
    pub layout:wgpu::BindGroupLayout,pub group:wgpu::BindGroup,
    light_group:wgpu::BindGroup,uniform:wgpu::Buffer,view:wgpu::TextureView,_texture:wgpu::Texture,pipeline:wgpu::RenderPipeline,
}
impl Shadow{
    pub fn new(device:&wgpu::Device,materials:&wgpu::BindGroupLayout)->Self{
        let size=1024;
        let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("local sun shadow"),size:wgpu::Extent3d{width:size,height:size,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]});
        let view=texture.create_view(&Default::default());
        let uniform=device.create_buffer(&wgpu::BufferDescriptor{label:Some("sun matrix"),size:80,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let uniform_entry=wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None};
        let light_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shadow caster layout"),entries:&[uniform_entry.clone()]});
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shadow receiver layout"),entries:&[uniform_entry,
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),count:None}]});
        let sampler=device.create_sampler(&wgpu::SamplerDescriptor{compare:Some(wgpu::CompareFunction::LessEqual),mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()},
            wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&view)},
            wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)}]});
        let light_group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&light_layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()}]});
        let pipeline_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[&light_layout,materials],push_constant_ranges:&[]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("sun depth"),source:wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into())});
        let pipeline=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("local sun depth"),layout:Some(&pipeline_layout),vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<Vertex>() as u64,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32]}]},
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_main",targets:&[]}),primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Less,stencil:Default::default(),bias:wgpu::DepthBiasState{constant:2,slope_scale:1.5,clamp:0.}}),multisample:Default::default(),multiview:None});
        Self{layout,group,light_group,uniform,view,_texture:texture,pipeline}
    }
    pub fn prepare(&self,queue:&wgpu::Queue,eye:Vec3,direction:Vec3,time:f32,enabled:bool)->Option<Mat4>{
        let dir=direction.normalize_or_zero();
        let active=enabled&&dir.length_squared()>0.5&&dir.y< -0.02;
        let up=if dir.dot(Vec3::Y).abs()>0.95{Vec3::Z}else{Vec3::Y};
        let vp=if active{
            // Snap in the light's image plane, not unrelated world axes.
            let center=snap_center(eye,dir,up);
            Mat4::orthographic_lh(-60.,60.,-60.,60.,0.1,220.)*Mat4::look_at_lh(center-dir*100.,center,up)
        }else{Mat4::IDENTITY};
        let mut data=[0f32;20];data[..16].copy_from_slice(&vp.to_cols_array());data[16]=if active{1.}else{0.};data[17]=time;
        queue.write_buffer(&self.uniform,0,bytemuck::cast_slice(&data));active.then_some(vp)
    }
    pub fn draw(&self,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],vp:Option<Mat4>,eye:Vec3)->u64{
        let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("sun depth"),color_attachments:&[],depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&self.view,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.),store:wgpu::StoreOp::Store}),stencil_ops:None}),occlusion_query_set:None,timestamp_writes:None});
        let Some(vp)=vp else{return 0;};
        let frustum=super::visibility::Frustum::new(vp);
        let mut candidates=meshes.iter().filter(|m|!m.hidden&&!m.transparent&&!m.shadowless&&(m.dynamic||frustum.visible(m.bounds))).collect::<Vec<_>>();
        candidates.sort_by(|a,b|a.center.distance_squared(eye).total_cmp(&b.center.distance_squared(eye)));
        pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,&self.light_group,&[]);
        let mut triangles=0u64;
        for m in candidates{
            let n=u64::from(m.count)/3;
            if triangles+n>450_000{continue;}
            pass.set_bind_group(1,&m.material,&[]);pass.set_vertex_buffer(0,m.vertices.slice(..));pass.set_index_buffer(m.indices.slice(..),wgpu::IndexFormat::Uint32);pass.draw_indexed(0..m.count,0,0..1);
            triangles+=n;
        }triangles
    }
}

fn snap_center(eye:Vec3,dir:Vec3,up:Vec3)->Vec3{
    let right=up.cross(dir).normalize_or_zero();let vertical=dir.cross(right).normalize_or_zero();
    let step=120./1024.;
    let x=eye.dot(right);let y=eye.dot(vertical);
    eye+right*((x/step).round()*step-x)+vertical*((y/step).round()*step-y)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn shadow_center_is_stable_under_subtexel_motion(){
        let dir=Vec3::new(0.,-1.,1.).normalize();let r=Vec3::Y.cross(dir).normalize();
        let a=snap_center(Vec3::ZERO,dir,Vec3::Y);let b=snap_center(r*0.02,dir,Vec3::Y);
        assert!(a.distance(b)<0.0001);
    }
}
