//! Bounded GPU-generated world-space rain streaks.
use super::{Mat4,Vec3};
pub(super) struct Rain{pipeline:wgpu::RenderPipeline,hdr_pipeline:wgpu::RenderPipeline,group:wgpu::BindGroup,uniform:wgpu::Buffer}
impl Rain{
    pub fn new(device:&wgpu::Device,format:wgpu::TextureFormat)->Self{
        let uniform=device.create_buffer(&wgpu::BufferDescriptor{label:Some("rain camera"),size:96,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:None,entries:&[wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
        let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()}]});
        let pipeline_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[&layout],push_constant_ranges:&[]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("rain"),source:wgpu::ShaderSource::Wgsl(include_str!("rain.wgsl").into())});
        let make_pipeline=|format|device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("rain streaks"),layout:Some(&pipeline_layout),vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[]},
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_main",targets:&[Some(wgpu::ColorTargetState{format,blend:Some(wgpu::BlendState::ALPHA_BLENDING),write_mask:wgpu::ColorWrites::ALL})]}),
            primitive:wgpu::PrimitiveState{topology:wgpu::PrimitiveTopology::LineList,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:false,depth_compare:wgpu::CompareFunction::LessEqual,stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview:None});
        let pipeline=make_pipeline(format);let hdr_pipeline=make_pipeline(wgpu::TextureFormat::Rgba16Float);
        Self{pipeline,hdr_pipeline,group,uniform}
    }
    pub fn prepare(&self,queue:&wgpu::Queue,vp:Mat4,eye:Vec3,time:f32,strength:f32)->u32{
        if strength<0.02{return 0;}
        let mut data=[0f32;24];data[..16].copy_from_slice(&vp.to_cols_array());data[16..20].copy_from_slice(&[eye.x,eye.y,eye.z,time]);data[20]=strength.clamp(0.,1.);
        queue.write_buffer(&self.uniform,0,bytemuck::cast_slice(&data));(strength.clamp(0.,1.)*1800.) as u32
    }
    pub fn draw<'a>(&'a self,count:u32,pass:&mut wgpu::RenderPass<'a>,hdr:bool){if count==0{return;}pass.set_pipeline(if hdr{&self.hdr_pipeline}else{&self.pipeline});pass.set_bind_group(0,&self.group,&[]);pass.draw(0..2,0..count);}
}
