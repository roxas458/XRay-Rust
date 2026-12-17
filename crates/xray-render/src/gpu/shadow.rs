//! Bounded local directional shadow map, with alpha-tested casters.
use super::{Mat4,Vec3,GpuMesh,Vertex};
pub(super) struct Shadow{
    pub layout:wgpu::BindGroupLayout,pub group:wgpu::BindGroup,
    light_group:wgpu::BindGroup,uniform:wgpu::Buffer,view:wgpu::TextureView,_texture:wgpu::Texture,pipeline:wgpu::RenderPipeline,
    spot_group:wgpu::BindGroup,spot_uniform:wgpu::Buffer,spot_view:wgpu::TextureView,_spot_texture:wgpu::Texture,spot_enabled:bool,previous_spot:std::cell::Cell<Option<[[f32;4];4]>>,
}
impl Shadow{
    pub fn new(device:&wgpu::Device,materials:&wgpu::BindGroupLayout)->Self{
        let size=1024;
        let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("local sun shadow"),size:wgpu::Extent3d{width:size,height:size,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]});
        let view=texture.create_view(&Default::default());
        let uniform=device.create_buffer(&wgpu::BufferDescriptor{label:Some("sun matrix"),size:80,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let spot_enabled=std::env::var("XRAY_LOCAL_SHADOWS").as_deref()==Ok("1");
        let spot_size=if spot_enabled{512}else{1};
        let spot_texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("spot depth"),size:wgpu::Extent3d{width:spot_size,height:spot_size,depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]});
        let spot_view=spot_texture.create_view(&Default::default());
        let spot_uniform=device.create_buffer(&wgpu::BufferDescriptor{label:Some("spot matrix"),size:80,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let uniform_entry=wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None};
        let light_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shadow caster layout"),entries:&[uniform_entry.clone()]});
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shadow receiver layout"),entries:&[uniform_entry,
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),count:None},
            wgpu::BindGroupLayoutEntry{binding:3,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:4,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None}]});
        let sampler=device.create_sampler(&wgpu::SamplerDescriptor{compare:Some(wgpu::CompareFunction::LessEqual),mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()},
            wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&view)},
            wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)},
            wgpu::BindGroupEntry{binding:3,resource:spot_uniform.as_entire_binding()},wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&spot_view)}]});
        let spot_group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&light_layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:spot_uniform.as_entire_binding()}]});
        let light_group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&light_layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()}]});
        let pipeline_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[&light_layout,materials],push_constant_ranges:&[]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("sun depth"),source:wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into())});
        let pipeline=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("local sun depth"),layout:Some(&pipeline_layout),vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<Vertex>() as u64,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32]}]},
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_main",targets:&[]}),primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Less,stencil:Default::default(),bias:wgpu::DepthBiasState{constant:2,slope_scale:1.5,clamp:0.}}),multisample:Default::default(),multiview:None});
        Self{layout,group,light_group,uniform,view,_texture:texture,pipeline,spot_group,spot_uniform,spot_view,_spot_texture:spot_texture,spot_enabled,previous_spot:std::cell::Cell::new(None)}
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
    pub fn prepare_spot(&self,queue:&wgpu::Queue,lights:&[[[f32;4];4];crate::lighting::ACTIVE_LIGHTS],time:f32)->Option<(Mat4,Vec3)>{
        let chosen=if self.spot_enabled{choose_spot(lights,self.previous_spot.get())}else{None};
        self.previous_spot.set(chosen.map(|i|lights[i]));
        let candidate=chosen.and_then(|i|spot_projection(&lights[i]).map(|(vp,p)|(i,vp,p)));
        let mut data=[0f32;20];let vp=candidate.map_or(Mat4::IDENTITY,|(_,vp,_)|vp);
        data[..16].copy_from_slice(&vp.to_cols_array());data[16]=if candidate.is_some(){1.}else{0.};data[17]=time;data[18]=candidate.map_or(-1.,|(i,_,_)|i as f32);
        queue.write_buffer(&self.spot_uniform,0,bytemuck::cast_slice(&data));candidate.map(|(_,vp,p)|(vp,p))
    }
    pub fn draw_spot(&self,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],spot:Option<(Mat4,Vec3)>)->u64{
        let (vp,eye)=spot.map_or((None,Vec3::ZERO),|(vp,p)|(Some(vp),p));
        self.draw_depth(encoder,meshes,vp,eye,&self.spot_view,&self.spot_group,120_000)
    }
    pub fn draw(&self,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],vp:Option<Mat4>,eye:Vec3)->u64{
        self.draw_depth(encoder,meshes,vp,eye,&self.view,&self.light_group,450_000)
    }
    fn draw_depth(&self,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],vp:Option<Mat4>,eye:Vec3,view:&wgpu::TextureView,group:&wgpu::BindGroup,budget:u64)->u64{
        let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("light depth"),color_attachments:&[],depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.),store:wgpu::StoreOp::Store}),stencil_ops:None}),occlusion_query_set:None,timestamp_writes:None});
        let Some(vp)=vp else{return 0;};
        let frustum=super::visibility::Frustum::new(vp);
        let mut candidates=meshes.iter().filter(|m|!m.hidden&&!m.transparent&&!m.shadowless&&(m.dynamic||frustum.visible(m.bounds))).collect::<Vec<_>>();
        candidates.sort_by(|a,b|a.center.distance_squared(eye).total_cmp(&b.center.distance_squared(eye)));
        pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,group,&[]);
        let mut triangles=0u64;
        for m in candidates{
            let n=u64::from(m.count)/3;
            if triangles+n>budget{continue;}
            pass.set_bind_group(1,&m.material,&[]);pass.set_vertex_buffer(0,m.vertices.slice(..));pass.set_index_buffer(m.indices.slice(..),wgpu::IndexFormat::Uint32);pass.draw_indexed(0..m.count,0,0..1);
            triangles+=n;
        }triangles
    }
}

fn choose_spot(lights:&[[[f32;4];4]],previous:Option<[[f32;4];4]>)->Option<usize>{
    // Keep an eligible previous light among the first three ranked spots.
    let mut ranked=lights.iter().enumerate().filter(|(_,l)|spot_projection(l).is_some());
    let first=ranked.next()?.0;
    if previous==Some(lights[first]){return Some(first);}
    ranked.take(2).find(|(_,l)|Some(**l)==previous).map(|(i,_)|i).or(Some(first))
}
fn spot_projection(l:&[[f32;4];4])->Option<(Mat4,Vec3)>{
    if l[1][3]<0.5||l[0][3]<0.5||l[0][3]>120.{return None;}
    let p=Vec3::from_array([l[0][0],l[0][1],l[0][2]]);
    let dir=Vec3::from_array([l[2][0],l[2][1],l[2][2]]).normalize_or_zero();
    let fov=2.*l[2][3].clamp(-1.,1.).acos();
    if !p.is_finite()||dir.length_squared()<0.5||!(0.1..=2.8).contains(&fov){return None;}
    let up=if dir.dot(Vec3::Y).abs()>0.95{Vec3::Z}else{Vec3::Y};
    Some((Mat4::perspective_lh(fov,1.,0.08,l[0][3])*Mat4::look_at_lh(p,p+dir,up),p))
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
    #[test]fn spotlight_selection_preserves_recent_ranked_light(){
        let a=[[0.,0.,0.,10.],[1.,1.,1.,1.],[0.,0.,1.,0.5],[1.,0.,0.,0.8]];
        let mut b=a;b[0][0]=2.;let mut c=a;c[0][0]=3.;let mut d=a;d[0][0]=4.;
        assert_eq!(choose_spot(&[a,b,c,d],Some(c)),Some(2));assert_eq!(choose_spot(&[a,b,c,d],Some(d)),Some(0));assert_eq!(choose_spot(&[a,b],None),Some(0));
    }
    #[test]fn spotlight_projection_matches_authored_direction(){
        let l=[[0.,0.,0.,10.],[1.,1.,1.,1.],[0.,0.,1.,0.5],[1.,0.,0.,0.8]];
        let (vp,_)=spot_projection(&l).unwrap();let center=vp.project_point3(Vec3::Z*5.);
        assert!(center.x.abs()<0.001&&center.y.abs()<0.001&&center.z>0.&&center.z<1.);
        let mut point=l;point[1][3]=0.;assert!(spot_projection(&point).is_none());
    }
    #[test]fn shadow_center_is_stable_under_subtexel_motion(){
        let dir=Vec3::new(0.,-1.,1.).normalize();let r=Vec3::Y.cross(dir).normalize();
        let a=snap_center(Vec3::ZERO,dir,Vec3::Y);let b=snap_center(r*0.02,dir,Vec3::Y);
        assert!(a.distance(b)<0.0001);
    }
}
