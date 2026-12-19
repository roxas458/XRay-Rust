//! Opt-in deferred opaque lighting with forward scene composition before HDR post.
use super::{GpuMesh,Mat4,Vertex};
const FORMATS:[wgpu::TextureFormat;3]=[wgpu::TextureFormat::Rgba16Float,wgpu::TextureFormat::Rgba8Unorm,wgpu::TextureFormat::Rgba8Unorm];
fn bytes(w:u32,h:u32)->u64{crate::framegraph::gbuffer_bytes(w,h)}
struct Targets{_textures:[wgpu::Texture;3],views:[wgpu::TextureView;3],group:wgpu::BindGroup}
pub(super) struct Deferred{
    geometry:wgpu::RenderPipeline,resolve:wgpu::RenderPipeline,layout:wgpu::BindGroupLayout,
    empty:wgpu::BindGroup,uniform:wgpu::Buffer,targets:Targets,post:Option<super::post::Post>,ssao:bool,ssao_high:bool,reflection:Option<super::reflection::Reflection>,last:std::cell::Cell<std::time::Instant>,
}
impl Targets{
    fn new(device:&wgpu::Device,w:u32,h:u32,depth:&wgpu::TextureView,layout:&wgpu::BindGroupLayout,uniform:&wgpu::Buffer)->Self{
        let textures=FORMATS.map(|format|device.create_texture(&wgpu::TextureDescriptor{label:Some("G-buffer"),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}));
        let views=textures.each_ref().map(|t|t.create_view(&Default::default()));
        let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("G-buffer resolve inputs"),layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&views[0])},
            wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&views[1])},
            wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::TextureView(&views[2])},
            wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(depth)},
            wgpu::BindGroupEntry{binding:4,resource:uniform.as_entire_binding()}]});
        println!("XRAY_GBUFFER: width={w}; height={h}; bytes={}",bytes(w,h));
        Self{_textures:textures,views,group}
    }
}
impl Deferred{
    pub fn new(device:&wgpu::Device,camera:&wgpu::BindGroupLayout,material:&wgpu::BindGroupLayout,shadow:&wgpu::BindGroupLayout,shader:&wgpu::ShaderModule,format:wgpu::TextureFormat,w:u32,h:u32,depth:&wgpu::TextureView,water_layout:&wgpu::BindGroupLayout,plan:crate::framegraph::Layout)->Option<Self>{
        if !plan.deferred||!plan.valid(){return None;}
        let geometry_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("G-buffer geometry layout"),bind_group_layouts:&[camera,material],push_constant_ranges:&[]});
        let targets=FORMATS.map(|format|Some(wgpu::ColorTargetState{format,blend:None,write_mask:wgpu::ColorWrites::ALL}));
        let geometry=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("G-buffer geometry"),layout:Some(&geometry_layout),
            vertex:wgpu::VertexState{module:shader,entry_point:"vs_main",buffers:&[wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<Vertex>() as u64,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32]}]},
            fragment:Some(wgpu::FragmentState{module:shader,entry_point:"fs_geometry",targets:&targets}),
            primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Less,stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview:None});
        let mut entries=Vec::new();
        for binding in 0..4{entries.push(wgpu::BindGroupLayoutEntry{binding,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:if binding==3{wgpu::TextureSampleType::Depth}else{wgpu::TextureSampleType::Float{filterable:false}},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None});}
        entries.push(wgpu::BindGroupLayoutEntry{binding:4,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None});
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("G-buffer input layout"),entries:&entries});
        let empty_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:None,entries:&[]});
        let empty=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&empty_layout,entries:&[]});
        let resolve_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("deferred resolve layout"),bind_group_layouts:&[camera,&empty_layout,shadow,&layout],push_constant_ranges:&[]});
        let post=plan.hdr.then(||super::post::Post::new(device,format,w,h,plan.bloom_blur,plan.fxaa));
        let output=if post.is_some(){wgpu::TextureFormat::Rgba16Float}else{format};
        let resolve=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("deferred light resolve"),layout:Some(&resolve_layout),
            vertex:wgpu::VertexState{module:shader,entry_point:"vs_resolve",buffers:&[]},fragment:Some(wgpu::FragmentState{module:shader,entry_point:if post.is_some(){"fs_resolve_hdr"}else{"fs_resolve"},targets:&[Some(wgpu::ColorTargetState{format:output,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),
            primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None});
        let uniform=device.create_buffer(&wgpu::BufferDescriptor{label:Some("inverse camera"),size:144,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let targets=Targets::new(device,w,h,depth,&layout,&uniform);
        let reflection=post.as_ref().filter(|_|plan.snapshot).map(|p|super::reflection::Reflection::new(device,camera,shadow,water_layout,w,h,p.view(),depth,&targets.views[1],&targets.views[2],&targets.views[0],&uniform));
        println!("XRAY_REFLECTIONS: enabled={}",reflection.is_some());
        let ssao_high=std::env::var("XRAY_SSAO_HIGH").as_deref()==Ok("1");
        let ssao=std::env::var("XRAY_SSAO").as_deref()==Ok("1")||ssao_high;
        println!("XRAY_HDR: enabled={}; ssao={ssao}",post.is_some());
        Some(Self{geometry,resolve,layout,empty,uniform,targets,post,ssao,ssao_high,reflection,last:std::cell::Cell::new(std::time::Instant::now())})
    }
    pub fn resize(&mut self,device:&wgpu::Device,w:u32,h:u32,depth:&wgpu::TextureView,water_layout:&wgpu::BindGroupLayout){
        self.targets=Targets::new(device,w,h,depth,&self.layout,&self.uniform);
        if let Some(p)=self.post.as_mut(){
            p.resize(device,w,h);
            if let Some(r)=self.reflection.as_mut(){r.resize(device,water_layout,w,h,p.view(),depth,&self.targets.views[1],&self.targets.views[2],&self.targets.views[0],&self.uniform);}
        }
    }
    pub fn prepare(&self,queue:&wgpu::Queue,vp:Mat4,inverse:Mat4){
        let mut data=[0.0_f32;36];data[..16].copy_from_slice(&inverse.to_cols_array());data[16..32].copy_from_slice(&vp.to_cols_array());data[32]=if self.ssao{1.}else{0.};data[33]=if self.ssao_high{1.}else{0.};
        queue.write_buffer(&self.uniform,0,bytemuck::cast_slice(&data));
    }
    pub fn geometry<'a>(&'a self,encoder:&mut wgpu::CommandEncoder,depth:&wgpu::TextureView,camera:&'a wgpu::BindGroup,meshes:&'a [GpuMesh],draws:&super::draw_list::DrawList)->(usize,u64){
        let colors=self.targets.views.each_ref().map(|view|Some(wgpu::RenderPassColorAttachment{view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),store:wgpu::StoreOp::Store}}));
        let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("opaque G-buffer"),color_attachments:&colors,depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:depth,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.),store:wgpu::StoreOp::Store}),stencil_ops:None}),occlusion_query_set:None,timestamp_writes:None});
        pass.set_pipeline(&self.geometry);pass.set_bind_group(0,camera,&[]);
        draws.opaque(&mut pass,meshes)
    }
    pub fn hdr_view(&self)->Option<&wgpu::TextureView>{self.post.as_ref().map(|p|p.view())}
    pub fn resolve(&self,encoder:&mut wgpu::CommandEncoder,target:&wgpu::TextureView,camera:&wgpu::BindGroup,shadow:&wgpu::BindGroup){
        {
        let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("deferred resolve"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:target,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,occlusion_query_set:None,timestamp_writes:None});
        pass.set_pipeline(&self.resolve);pass.set_bind_group(0,camera,&[]);pass.set_bind_group(1,&self.empty,&[]);pass.set_bind_group(2,shadow,&[]);pass.set_bind_group(3,&self.targets.group,&[]);pass.draw(0..3,0..1);
        }
    }
    pub fn water_group(&self)->Option<&wgpu::BindGroup>{self.reflection.as_ref().and_then(|r|r.water_group())}
    pub fn snapshot(&self,encoder:&mut wgpu::CommandEncoder){if let Some(r)=&self.reflection{r.snapshot(encoder);}}
    pub fn screen_effects(&self,encoder:&mut wgpu::CommandEncoder,target:&wgpu::TextureView,camera:&wgpu::BindGroup,shadow:&wgpu::BindGroup){if let Some(r)=&self.reflection{r.effects(encoder,target,camera,shadow);}}
    pub fn post_pass(&self,stage:crate::framegraph::Pass,encoder:&mut wgpu::CommandEncoder,queue:&wgpu::Queue,view:&wgpu::TextureView){
        if let Some(p)=&self.post{
            let dt=if stage==crate::framegraph::Pass::Exposure{let now=std::time::Instant::now();now.duration_since(self.last.replace(now)).as_secs_f32()}else{0.};
            p.encode(stage,encoder,queue,view,dt);
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn inverse_lh_projection_round_trip(){
        let vp=Mat4::perspective_lh(1.,1.5,0.06,2000.)*Mat4::look_at_lh(glam::Vec3::new(1.,2.,3.),glam::Vec3::new(0.,2.,10.),glam::Vec3::Y);
        let p=glam::Vec3::new(2.,3.,15.);let q=vp.project_point3(p);
        assert!(vp.inverse().project_point3(q).distance(p)<0.001);
    }
}
