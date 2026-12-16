//! Camera-relative sky from authored legacy DDS cube faces.
use crate::Texture;
use super::Vec3;
pub struct SkyAssets{pub cubes:Vec<[Texture;6]>,pub frames:Vec<Option<usize>>}
pub(super) struct SkyRenderer{
    pipeline:wgpu::RenderPipeline,uniform:wgpu::Buffer,groups:Vec<wgpu::BindGroup>,_textures:Vec<wgpu::Texture>,frames:Vec<Option<usize>>,
}
impl SkyRenderer{
    pub fn new(device:&wgpu::Device,queue:&wgpu::Queue,format:wgpu::TextureFormat,assets:SkyAssets)->Option<Self>{
        if assets.cubes.is_empty()||assets.cubes.len()>24{return None;}
        if assets.cubes.iter().any(|c|c.iter().any(|f|f.validate().is_err()||f.width!=f.height||f.width!=c[0].width||f.width>128)){return None;}
        let uniform=device.create_buffer(&wgpu::BufferDescriptor{label:Some("sky camera"),size:64,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("sky layout"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::Cube,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None}]});
        let sampler=device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let pipeline_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("sky pipeline layout"),bind_group_layouts:&[&layout],push_constant_ranges:&[]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("retail sky"),source:wgpu::ShaderSource::Wgsl(include_str!("sky.wgsl").into())});
        let pipeline=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("sky pipeline"),layout:Some(&pipeline_layout),
            vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[]},
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_main",targets:&[Some(wgpu::ColorTargetState{format,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),
            primitive:Default::default(),depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:false,depth_compare:wgpu::CompareFunction::Always,stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview:None});
        let mut groups=Vec::new();let mut textures=Vec::new();let mut bytes=0usize;
        for faces in assets.cubes{
            let side=faces[0].width;
            let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("retail sky cube"),size:wgpu::Extent3d{width:side,height:side,depth_or_array_layers:6},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
            for (i,f) in faces.iter().enumerate(){
                queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:0,origin:wgpu::Origin3d{x:0,y:0,z:i as u32},aspect:wgpu::TextureAspect::All},&f.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(side*4),rows_per_image:Some(side)},wgpu::Extent3d{width:side,height:side,depth_or_array_layers:1});
                bytes+=f.rgba.len();
            }
            let view=texture.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::Cube),..Default::default()});
            groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&layout,entries:&[
                wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()},
                wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&view)},
                wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)}]}));
            textures.push(texture);
        }
        println!("XRAY_SKY_GPU: cubes={}; texture_bytes={bytes}",textures.len());
        Some(Self{pipeline,uniform,groups,_textures:textures,frames:assets.frames})
    }
    pub fn prepare(&self,queue:&wgpu::Queue,key:usize,forward:Vec3,aspect:f32,tint:[f32;3])->Option<usize>{
        let id=self.frames.get(key).copied().flatten()?;
        if id>=self.groups.len(){return None;}
        let right=forward.cross(Vec3::Y).normalize_or_zero();let up=right.cross(forward).normalize_or_zero();
        let scale=(35_f32.to_radians()).tan();
        let values=[[right.x,right.y,right.z,aspect*scale],[up.x,up.y,up.z,scale],[forward.x,forward.y,forward.z,0.],[tint[0],tint[1],tint[2],0.]];
        queue.write_buffer(&self.uniform,0,bytemuck::cast_slice(&values));Some(id)
    }
    pub fn draw<'a>(&'a self,id:usize,pass:&mut wgpu::RenderPass<'a>){
        pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,&self.groups[id],&[]);pass.draw(0..3,0..1);
    }
}
