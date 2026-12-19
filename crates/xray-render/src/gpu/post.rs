//! GPU-only exposure and bloom after full world composition.
const FORMAT:wgpu::TextureFormat=wgpu::TextureFormat::Rgba16Float;
fn quarter(w:u32,h:u32)->(u32,u32){(w.div_ceil(4),h.div_ceil(4))}
#[cfg(test)]fn bytes(w:u32,h:u32)->u64{crate::framegraph::post_bytes(w,h,false)}
struct BlurTargets{_texture:wgpu::Texture,view:wgpu::TextureView,horizontal:wgpu::BindGroup,vertical:wgpu::BindGroup}
struct Targets{_hdr:wgpu::Texture,hdr:wgpu::TextureView,_bloom:wgpu::Texture,bloom:wgpu::TextureView,group:wgpu::BindGroup,bloom_group:wgpu::BindGroup,exposure_group:wgpu::BindGroup,blur:Option<BlurTargets>}
pub(super) struct Post{targets:Targets,layout:wgpu::BindGroupLayout,exposure_layout:wgpu::BindGroupLayout,exposure:wgpu::Buffer,params:wgpu::Buffer,sampler:wgpu::Sampler,adapt:wgpu::ComputePipeline,bloom:wgpu::RenderPipeline,tone:wgpu::RenderPipeline,blur:Option<(wgpu::RenderPipeline,wgpu::RenderPipeline)>}
fn target(device:&wgpu::Device,w:u32,h:u32)->wgpu::Texture{
    device.create_texture(&wgpu::TextureDescriptor{label:Some("HDR post target"),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:FORMAT,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]})
}
impl Targets{
    fn new(device:&wgpu::Device,w:u32,h:u32,layout:&wgpu::BindGroupLayout,exposure_layout:&wgpu::BindGroupLayout,exposure:&wgpu::Buffer,params:&wgpu::Buffer,sampler:&wgpu::Sampler,blur_enabled:bool)->Self{
        let ht=target(device,w,h);let (a,b)=quarter(w,h);let bt=target(device,a,b);
        let hdr=ht.create_view(&Default::default());let bloom=bt.create_view(&Default::default());
        let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("HDR composite"),layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&hdr)},
            wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&bloom)},
            wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(sampler)},
            wgpu::BindGroupEntry{binding:3,resource:exposure.as_entire_binding()}]});
        let bloom_group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("bloom inputs"),layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&hdr)},wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&hdr)},wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(sampler)},wgpu::BindGroupEntry{binding:3,resource:exposure.as_entire_binding()}]});
        let exposure_group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("HDR adaptation"),layout:exposure_layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&hdr)},
            wgpu::BindGroupEntry{binding:1,resource:exposure.as_entire_binding()},
            wgpu::BindGroupEntry{binding:2,resource:params.as_entire_binding()}]});
        let blur=blur_enabled.then(||{
            let texture=target(device,a,b);let view=texture.create_view(&Default::default());
            let input=|source:&wgpu::TextureView|device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("bloom blur input"),layout,entries:&[
                wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(source)},
                wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(source)},
                wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(sampler)},
                wgpu::BindGroupEntry{binding:3,resource:exposure.as_entire_binding()}]});
            let horizontal=input(&bloom);let vertical=input(&view);
            BlurTargets{_texture:texture,view,horizontal,vertical}
        });
        println!("XRAY_HDR_TARGETS: bytes={}",crate::framegraph::post_bytes(w,h,blur_enabled));
        Self{_hdr:ht,hdr,_bloom:bt,bloom,group,bloom_group,exposure_group,blur}
    }
}
impl Post{
    pub fn new(device:&wgpu::Device,format:wgpu::TextureFormat,w:u32,h:u32,blur_enabled:bool,fxaa:bool)->Self{
        use wgpu::util::DeviceExt;
        let exposure=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("exposure"),contents:bytemuck::cast_slice(&[1.0_f32,0.,0.,0.]),usage:wgpu::BufferUsages::STORAGE});
        let params=device.create_buffer(&wgpu::BufferDescriptor{label:Some("exposure dt"),size:16,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let sampler=device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let tex=|binding,visibility|wgpu::BindGroupLayoutEntry{binding,visibility,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None};
        let buffer=|binding,visibility,ty|wgpu::BindGroupLayoutEntry{binding,visibility,ty:wgpu::BindingType::Buffer{ty,has_dynamic_offset:false,min_binding_size:None},count:None};
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("post layout"),entries:&[
            tex(0,wgpu::ShaderStages::FRAGMENT),tex(1,wgpu::ShaderStages::FRAGMENT),
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None},
            buffer(3,wgpu::ShaderStages::FRAGMENT,wgpu::BufferBindingType::Storage{read_only:true})]});
        let exposure_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("adapt layout"),entries:&[
            tex(0,wgpu::ShaderStages::COMPUTE),buffer(1,wgpu::ShaderStages::COMPUTE,wgpu::BufferBindingType::Storage{read_only:false}),buffer(2,wgpu::ShaderStages::COMPUTE,wgpu::BufferBindingType::Uniform)]});
        let compute_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[&exposure_layout],push_constant_ranges:&[]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("exposure compute"),source:wgpu::ShaderSource::Wgsl(include_str!("exposure.wgsl").into())});
        let adapt=device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor{label:Some("exposure adapt"),layout:Some(&compute_layout),module:&shader,entry_point:"adapt"});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("HDR post"),source:wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into())});
        // Bloom has its own layout/group: the output texture must not also
        // be bound as a sampled input in that pass.
        let render_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[&layout],push_constant_ranges:&[]});
        let make=|entry,format|device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("HDR post pass"),layout:Some(&render_layout),vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[]},fragment:Some(wgpu::FragmentState{module:&shader,entry_point:entry,targets:&[Some(wgpu::ColorTargetState{format,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),primitive:Default::default(),depth_stencil:None,multisample:Default::default(),multiview:None});
        let bloom=make("fs_bloom",FORMAT);let tone=make(if fxaa{"fs_tone_fxaa"}else{"fs_tone"},format);
        let blur=blur_enabled.then(||(make("fs_blur_h",FORMAT),make("fs_blur_v",FORMAT)));
        let targets=Targets::new(device,w,h,&layout,&exposure_layout,&exposure,&params,&sampler,blur_enabled);
        Self{targets,layout,exposure_layout,exposure,params,sampler,adapt,bloom,tone,blur}
    }
    pub fn view(&self)->&wgpu::TextureView{&self.targets.hdr}
    pub fn resize(&mut self,device:&wgpu::Device,w:u32,h:u32){self.targets=Targets::new(device,w,h,&self.layout,&self.exposure_layout,&self.exposure,&self.params,&self.sampler,self.blur.is_some());}
    pub fn encode(&self,stage:crate::framegraph::Pass,encoder:&mut wgpu::CommandEncoder,queue:&wgpu::Queue,output:&wgpu::TextureView,dt:f32){
        use crate::framegraph::Pass;
        if stage==Pass::Exposure{
            queue.write_buffer(&self.params,0,bytemuck::cast_slice(&[dt.clamp(0.,0.1),0.,0.,0.]));
            let mut p=encoder.begin_compute_pass(&wgpu::ComputePassDescriptor{label:Some("exposure"),timestamp_writes:None});
            p.set_pipeline(&self.adapt);p.set_bind_group(0,&self.targets.exposure_group,&[]);p.dispatch_workgroups(1,1,1);return;
        }
        let (label,pipeline,group,view)=match stage{
            Pass::Bloom=>("quarter bloom",&self.bloom,&self.targets.bloom_group,&self.targets.bloom),
            Pass::BlurHorizontal=>{
                let (Some((h,_)),Some(t))=(&self.blur,&self.targets.blur)else{return;};
                ("bloom horizontal",h,&t.horizontal,&t.view)
            }
            Pass::BlurVertical=>{
                let (Some((_,v)),Some(t))=(&self.blur,&self.targets.blur)else{return;};
                ("bloom vertical",v,&t.vertical,&self.targets.bloom)
            }
            Pass::Tone=>("tone mapping",&self.tone,&self.targets.group,output),
            _=>return,
        };
        let mut p=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some(label),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,occlusion_query_set:None,timestamp_writes:None});
        p.set_pipeline(pipeline);p.set_bind_group(0,group,&[]);p.draw(0..3,0..1);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn hdr_budget_includes_quarter_bloom(){assert_eq!(bytes(1920,1080),17_625_600);assert_eq!(quarter(5,9),(2,3));}
}
