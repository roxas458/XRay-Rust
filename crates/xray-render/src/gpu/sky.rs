//! Camera-relative sky from authored legacy DDS cube faces.
use crate::Texture;
use super::Vec3;
pub struct SkyAssets{pub cubes:Vec<[Texture;6]>,pub frames:Vec<Option<usize>>,pub clouds:Vec<Texture>,pub cloud_frames:Vec<Option<usize>>}
fn cloud_index(frames:&[Option<usize>],key:usize,groups:usize)->usize{
    frames.get(key).copied().flatten().and_then(|i|i.checked_add(1)).filter(|&i|i<groups).unwrap_or(0)
}
pub(super) struct SkyRenderer{
    pipeline:wgpu::RenderPipeline,hdr_pipeline:wgpu::RenderPipeline,uniform:wgpu::Buffer,groups:Vec<wgpu::BindGroup>,_textures:Vec<wgpu::Texture>,frames:Vec<Option<usize>>,cloud_groups:Vec<wgpu::BindGroup>,cloud_frames:Vec<Option<usize>>,_cloud_textures:Vec<wgpu::Texture>,
}
impl SkyRenderer{
    pub fn new(device:&wgpu::Device,queue:&wgpu::Queue,format:wgpu::TextureFormat,assets:SkyAssets)->Option<Self>{
        if assets.cubes.is_empty()||assets.cubes.len()>24{return None;}
        if assets.cubes.iter().any(|c|c.iter().any(|f|f.validate().is_err()||f.width!=f.height||f.width!=c[0].width||f.width>128)){return None;}
        let uniform=device.create_buffer(&wgpu::BufferDescriptor{label:Some("sky camera"),size:144,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("sky layout"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::Cube,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None}]});
        let sampler=device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let cloud_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("cloud layout"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None}]});
        let cloud_sampler=device.create_sampler(&wgpu::SamplerDescriptor{address_mode_u:wgpu::AddressMode::Repeat,address_mode_v:wgpu::AddressMode::Repeat,mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::FilterMode::Linear,..Default::default()});
        let pipeline_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:Some("sky pipeline layout"),bind_group_layouts:&[&layout,&layout,&cloud_layout,&cloud_layout],push_constant_ranges:&[]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("retail sky"),source:wgpu::ShaderSource::Wgsl(include_str!("sky.wgsl").into())});
        let make_pipeline=|format|device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("sky pipeline"),layout:Some(&pipeline_layout),
            vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[]},
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_main",targets:&[Some(wgpu::ColorTargetState{format,blend:None,write_mask:wgpu::ColorWrites::ALL})]}),
            primitive:Default::default(),depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:false,depth_compare:wgpu::CompareFunction::LessEqual,stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview:None});
        let pipeline=make_pipeline(format);let hdr_pipeline=make_pipeline(wgpu::TextureFormat::Rgba16Float);
        let mut groups=Vec::new();let mut textures=Vec::new();let mut bytes=0usize;
        for faces in assets.cubes{
            let side=faces[0].width;
            let mip_count=if std::env::var("XRAY_IBL").as_deref()==Ok("1"){side.ilog2()+1}else{1};
            let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("retail sky cube"),size:wgpu::Extent3d{width:side,height:side,depth_or_array_layers:6},mip_level_count:mip_count,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
            for (i,f) in faces.iter().enumerate(){
                queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:0,origin:wgpu::Origin3d{x:0,y:0,z:i as u32},aspect:wgpu::TextureAspect::All},&f.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(side*4),rows_per_image:Some(side)},wgpu::Extent3d{width:side,height:side,depth_or_array_layers:1});
                bytes+=f.rgba.len();
                if mip_count>1{
                    for (level,mip) in crate::mip::chain(f).ok()?.iter().enumerate(){
                        queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:level as u32+1,origin:wgpu::Origin3d{x:0,y:0,z:i as u32},aspect:wgpu::TextureAspect::All},&mip.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(mip.width*4),rows_per_image:Some(mip.height)},wgpu::Extent3d{width:mip.width,height:mip.height,depth_or_array_layers:1});
                        bytes+=mip.rgba.len();
                    }
                }
            }
            let view=texture.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::Cube),..Default::default()});
            groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&layout,entries:&[
                wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()},
                wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&view)},
                wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)}]}));
            textures.push(texture);
        }
        let mut cloud_groups=Vec::new();let mut cloud_textures=Vec::new();
        let cloud_mip_budget=2*1024*1024usize;let mut cloud_mip_bytes=0usize;
        // Index zero is a transparent fallback; authored cloud indices are +1.
        for t in std::iter::once(Texture{width:1,height:1,rgba:vec![0;4]}).chain(assets.clouds.into_iter()){
            if t.validate().is_err()||t.width.max(t.height)>256{return None;}
            let extent=wgpu::Extent3d{width:t.width,height:t.height,depth_or_array_layers:1};
            let mips=crate::mip::alpha_chain_budgeted(&t,cloud_mip_budget.saturating_sub(cloud_mip_bytes)).unwrap_or_default();
            let tex=device.create_texture(&wgpu::TextureDescriptor{label:Some("clouds"),size:extent,mip_level_count:1+mips.len() as u32,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
            for (i,p) in std::iter::once(&t).chain(mips.iter()).enumerate(){
                queue.write_texture(wgpu::ImageCopyTexture{texture:&tex,mip_level:i as u32,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&p.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(p.width*4),rows_per_image:Some(p.height)},wgpu::Extent3d{width:p.width,height:p.height,depth_or_array_layers:1});
            }
            let extra=mips.iter().map(|p|p.rgba.len()).sum::<usize>();cloud_mip_bytes+=extra;bytes+=extra;
            let view=tex.create_view(&Default::default());bytes+=t.rgba.len();
            cloud_groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&cloud_layout,entries:&[
                wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(&cloud_sampler)}]}));
            cloud_textures.push(tex);
        }
        println!("XRAY_SKY_GPU: cubes={}; texture_bytes={bytes}; cloud_mip_bytes={cloud_mip_bytes}; cloud_mip_budget={cloud_mip_budget}",textures.len());
        Some(Self{pipeline,hdr_pipeline,uniform,groups,_textures:textures,frames:assets.frames,cloud_groups,cloud_frames:assets.cloud_frames,_cloud_textures:cloud_textures})
    }
    pub fn prepare(&self,queue:&wgpu::Queue,s:xray_audio::weather::Sample,forward:Vec3,aspect:f32,time:f32,atmospheric:bool)->Option<(usize,usize,usize,usize)>{
        let a=self.frames.get(s.previous).copied().flatten();
        let b=self.frames.get(s.next).copied().flatten();
        let a=a.or(b)?;let b=b.unwrap_or(a);
        if a>=self.groups.len()||b>=self.groups.len(){return None;}
        let ca=cloud_index(&self.cloud_frames,s.previous,self.cloud_groups.len());
        let cb=cloud_index(&self.cloud_frames,s.next,self.cloud_groups.len());
        let (right,up)=super::camera_basis::basis(forward);
        let scale=(35_f32.to_radians()).tan();
        let fog=s.fog.map(crate::world::display_to_linear);
        let values=[[right.x,right.y,right.z,aspect*scale],[up.x,up.y,up.z,scale],[forward.x,forward.y,forward.z,s.blend],[s.sky[0],s.sky[1],s.sky[2],if a==b{1.}else{0.}],s.clouds,[time,s.blend,s.rain,if atmospheric{1.}else{0.}],[s.direction[0],s.direction[1],s.direction[2],if ca==cb{1.}else{0.}],[s.sun[0],s.sun[1],s.sun[2],0.],[fog[0],fog[1],fog[2],s.fog_density.clamp(0.,1.)]];
        queue.write_buffer(&self.uniform,0,bytemuck::cast_slice(&values));Some((a,b,ca,cb))
    }
    pub(super) fn environment_views(&self,a:usize,b:usize)->Option<(wgpu::TextureView,wgpu::TextureView)>{
        let view=|t:&wgpu::Texture|t.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::Cube),..Default::default()});
        Some((view(self._textures.get(a)?),view(self._textures.get(b)?)))
    }
    pub fn draw<'a>(&'a self,id:(usize,usize,usize,usize),pass:&mut wgpu::RenderPass<'a>,hdr:bool){
        pass.set_pipeline(if hdr{&self.hdr_pipeline}else{&self.pipeline});pass.set_bind_group(0,&self.groups[id.0],&[]);pass.set_bind_group(1,&self.groups[id.1],&[]);pass.set_bind_group(2,&self.cloud_groups[id.2],&[]);pass.set_bind_group(3,&self.cloud_groups[id.3],&[]);pass.draw(0..3,0..1);
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn authored_cloud_indices_and_fallback(){
        let frames=[Some(0),None,Some(2),Some(usize::MAX)];
        assert_eq!(cloud_index(&frames,0,3),1);
        assert_eq!(cloud_index(&frames,1,3),0);
        assert_eq!(cloud_index(&frames,2,3),0);
        assert_eq!(cloud_index(&frames,3,3),0);
        assert_eq!(cloud_index(&frames,4,3),0);
    }
}
