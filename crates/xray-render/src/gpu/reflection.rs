//! Half-resolution immutable scene snapshot and bounded screen-space reflection pass.
pub(super) fn requested()->bool{ssr()||refraction()||water_ssr()||ssgi()}
fn ssgi()->bool{std::env::var("XRAY_SSGI").as_deref()==Ok("1")}
fn ssr()->bool{std::env::var("XRAY_SSR").as_deref()==Ok("1")}
fn water_ssr()->bool{std::env::var("XRAY_WATER_SSR").as_deref()==Ok("1")}
fn refraction()->bool{std::env::var("XRAY_WATER_REFRACTION").as_deref()==Ok("1")}
fn extent(w:u32,h:u32)->(u32,u32){(w.div_ceil(2),h.div_ceil(2))}
#[cfg(test)]fn bytes(w:u32,h:u32)->u64{crate::framegraph::snapshot_bytes(w,h)}
fn texture(binding:u32,depth:bool)->wgpu::BindGroupLayoutEntry{wgpu::BindGroupLayoutEntry{binding,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:if depth{wgpu::TextureSampleType::Depth}else{wgpu::TextureSampleType::Float{filterable:false}},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None}}
pub(super) fn water_layout(device:&wgpu::Device)->wgpu::BindGroupLayout{device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("water snapshot"),entries:&[texture(5,false)]})}
struct Targets{_texture:wgpu::Texture,view:wgpu::TextureView,copy:wgpu::BindGroup,trace:wgpu::BindGroup,water:wgpu::BindGroup}
pub(super) struct Reflection{copy_layout:wgpu::BindGroupLayout,trace_layout:wgpu::BindGroupLayout,copy:wgpu::RenderPipeline,trace:wgpu::RenderPipeline,gi:Option<wgpu::RenderPipeline>,targets:Targets,ssr:bool,refraction:bool}
impl Targets{
    fn new(device:&wgpu::Device,copy:&wgpu::BindGroupLayout,trace:&wgpu::BindGroupLayout,water:&wgpu::BindGroupLayout,w:u32,h:u32,source:&wgpu::TextureView,depth:&wgpu::TextureView,normal:&wgpu::TextureView,properties:&wgpu::TextureView,albedo:&wgpu::TextureView,uniform:&wgpu::Buffer)->Self{
        let (w,h)=extent(w,h);
        let t=device.create_texture(&wgpu::TextureDescriptor{label:Some("opaque HDR snapshot"),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba16Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]});
        let view=t.create_view(&Default::default());
        let copy=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:copy,entries:&[wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(source)},wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(depth)},wgpu::BindGroupEntry{binding:2,resource:uniform.as_entire_binding()}]});
        let trace=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:trace,entries:&[wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(depth)},wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(normal)},wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::TextureView(&view)},wgpu::BindGroupEntry{binding:3,resource:uniform.as_entire_binding()},wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(properties)},wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::TextureView(albedo)}]});
        let water=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:water,entries:&[wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::TextureView(&view)}]});
        Self{_texture:t,view,copy,trace,water}
    }
}
impl Reflection{
    pub fn new(device:&wgpu::Device,camera:&wgpu::BindGroupLayout,shadow:&wgpu::BindGroupLayout,water:&wgpu::BindGroupLayout,w:u32,h:u32,source:&wgpu::TextureView,depth:&wgpu::TextureView,normal:&wgpu::TextureView,properties:&wgpu::TextureView,albedo:&wgpu::TextureView,uniform:&wgpu::Buffer)->Self{
        let copy_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:None,entries:&[texture(0,false),texture(1,true),wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
        let trace_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:None,entries:&[texture(0,true),texture(1,false),texture(2,false),wgpu::BindGroupLayoutEntry{binding:3,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},texture(4,false),texture(5,false)]});
        let make=|source:&str,layouts:&[&wgpu::BindGroupLayout],blend| {
            let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:layouts,push_constant_ranges:&[]});
            let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:None,source:wgpu::ShaderSource::Wgsl(source.into())});
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("reflection pass"),layout:Some(&layout),vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[]},fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_main",targets:&[Some(wgpu::ColorTargetState{format:wgpu::TextureFormat::Rgba16Float,blend,write_mask:wgpu::ColorWrites::ALL})]}),primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None})
        };
        let copy=make(include_str!("snapshot.wgsl"),&[&copy_layout],None);
        let trace=make(include_str!("reflection.wgsl"),&[camera,&trace_layout,shadow],Some(wgpu::BlendState::ALPHA_BLENDING));
        let gi=ssgi().then(||make(include_str!("ssgi.wgsl"),&[camera,&trace_layout],Some(wgpu::BlendState{color:wgpu::BlendComponent{src_factor:wgpu::BlendFactor::One,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add},alpha:wgpu::BlendComponent{src_factor:wgpu::BlendFactor::Zero,dst_factor:wgpu::BlendFactor::One,operation:wgpu::BlendOperation::Add}})));
        let targets=Targets::new(device,&copy_layout,&trace_layout,water,w,h,source,depth,normal,properties,albedo,uniform);
        Self{copy_layout,trace_layout,copy,trace,gi,targets,ssr:ssr(),refraction:refraction()||water_ssr()}
    }
    pub fn resize(&mut self,device:&wgpu::Device,water:&wgpu::BindGroupLayout,w:u32,h:u32,source:&wgpu::TextureView,depth:&wgpu::TextureView,normal:&wgpu::TextureView,properties:&wgpu::TextureView,albedo:&wgpu::TextureView,uniform:&wgpu::Buffer){
        self.targets=Targets::new(device,&self.copy_layout,&self.trace_layout,water,w,h,source,depth,normal,properties,albedo,uniform);
    }
    pub fn water_group(&self)->Option<&wgpu::BindGroup>{self.refraction.then_some(&self.targets.water)}
    pub fn snapshot(&self,encoder:&mut wgpu::CommandEncoder){
        {
            let mut p=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("opaque snapshot"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:&self.targets.view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,occlusion_query_set:None,timestamp_writes:None});
            p.set_pipeline(&self.copy);p.set_bind_group(0,&self.targets.copy,&[]);p.draw(0..3,0..1);
        }
    }
    pub fn effects(&self,encoder:&mut wgpu::CommandEncoder,target:&wgpu::TextureView,camera:&wgpu::BindGroup,shadow:&wgpu::BindGroup){
        if let Some(gi)=&self.gi{
            let mut p=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("screen space diffuse bounce"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:target,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,occlusion_query_set:None,timestamp_writes:None});
            p.set_pipeline(gi);p.set_bind_group(0,camera,&[]);p.set_bind_group(1,&self.targets.trace,&[]);p.draw(0..3,0..1);
        }
        if self.ssr{
            let mut p=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("screen space reflections"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:target,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,occlusion_query_set:None,timestamp_writes:None});
            p.set_pipeline(&self.trace);p.set_bind_group(0,camera,&[]);p.set_bind_group(1,&self.targets.trace,&[]);p.set_bind_group(2,shadow,&[]);p.draw(0..3,0..1);
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn half_resolution_budget(){assert_eq!(extent(5,9),(3,5));assert_eq!(bytes(1920,1080),4_147_200);}
}
