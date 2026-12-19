//! Bounded concentric directional cascades and two ranked spotlight maps.
use super::{Mat4,Vec3,GpuMesh,Vertex};
pub(super) struct Shadow{
    pub layout:wgpu::BindGroupLayout,pub group:wgpu::BindGroup,
    sun:ShadowArray,spot:ShadowArray,rain:ShadowArray,rain_enabled:bool,pipeline:wgpu::RenderPipeline,
    fast:bool,spot_enabled:bool,cascades:bool,quality:ShadowQuality,pcf:bool,candidates:std::cell::RefCell<Vec<(f32,usize)>>,previous_spot:std::cell::Cell<Option<[[f32;4];4]>>,
}
const SUN_EXTENTS:[f32;3]=[30.,90.,240.];
const SUN_BUDGETS:[u64;3]=[150_000,150_000,150_000];
const SPOT_COUNT:usize=2;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct ShadowQuality{sun:u32,spot:u32,rain:u32,bytes:u64}
impl ShadowQuality{
    fn choose(requested:u32,limit:u32,budget:u64,cascades:bool,spots:bool,rain:bool)->Self{
        let limit=limit.max(1);
        let spot=if spots{512.min(limit)}else{1};let rain_size=if rain{512.min(limit)}else{1};
        let fixed=4*(u64::from(spot).pow(2)*(if spots{2}else{1})+u64::from(rain_size).pow(2));
        let layers=if cascades{3}else{1};
        let max_side=requested.clamp(256,2048).min(limit);
        let sun=[2048u32,1024,512,256,128,64,32,16,8,4,2,1].into_iter()
            .find(|&side|side<=max_side&&fixed+4*u64::from(side).pow(2)*layers<=budget).unwrap_or(1);
        Self{sun,spot,rain:rain_size,bytes:fixed+4*u64::from(sun).pow(2)*layers}
    }
}
struct Layer{uniform:wgpu::Buffer,group:wgpu::BindGroup,view:wgpu::TextureView}
struct ShadowArray{_texture:wgpu::Texture,view:wgpu::TextureView,uniform:wgpu::Buffer,layers:Vec<Layer>}
impl ShadowArray{
    fn new(device:&wgpu::Device,layout:&wgpu::BindGroupLayout,size:u32,count:u32,allocated:u32)->Self{
        let texture=device.create_texture(&wgpu::TextureDescriptor{label:Some("shadow array"),size:wgpu::Extent3d{width:size,height:size,depth_or_array_layers:allocated},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]});
        let view=texture.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::D2Array),..Default::default()});
        let make_uniform=|size|device.create_buffer(&wgpu::BufferDescriptor{label:Some("shadow matrices"),size,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let uniform=make_uniform(80*u64::from(count));
        let layers=(0..allocated).map(|i|{
            let uniform=make_uniform(80);
            let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout,entries:&[wgpu::BindGroupEntry{binding:0,resource:uniform.as_entire_binding()}]});
            let view=texture.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::D2),base_array_layer:i,array_layer_count:Some(1),..Default::default()});
            Layer{uniform,group,view}
        }).collect();
        Self{_texture:texture,view,uniform,layers}
    }
    fn upload(&self,queue:&wgpu::Queue,index:usize,vp:Option<Mat4>,time:f32,tag:f32,high_pcf:bool){
        let mut data=[0f32;20];data[..16].copy_from_slice(&vp.unwrap_or(Mat4::IDENTITY).to_cols_array());data[16]=if vp.is_some(){1.}else{0.};data[17]=time;data[18]=tag;data[19]=if high_pcf{1.}else{0.};
        if let Some(layer)=self.layers.get(index){queue.write_buffer(&layer.uniform,0,bytemuck::cast_slice(&data));}
        queue.write_buffer(&self.uniform,(index*80) as u64,bytemuck::cast_slice(&data));
    }
}
impl Shadow{
    pub fn new(device:&wgpu::Device,materials:&wgpu::BindGroupLayout)->Self{
        let spot_enabled=std::env::var("XRAY_LOCAL_SHADOWS").as_deref()==Ok("1");
        let cascades=std::env::var("XRAY_CSM").as_deref()==Ok("1");
        let uniform_entry=wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None};
        let light_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shadow caster layout"),entries:&[uniform_entry.clone()]});
        let rain_enabled=std::env::var("XRAY_RAIN_OCCLUSION").as_deref()==Ok("1");
        let requested=std::env::var("XRAY_SHADOW_SIZE").ok().and_then(|v|v.parse().ok()).unwrap_or(1024);
        let mib=std::env::var("XRAY_SHADOW_BUDGET_MIB").ok().and_then(|v|v.parse::<u64>().ok()).unwrap_or(32).clamp(8,64);
        let quality=ShadowQuality::choose(requested,device.limits().max_texture_dimension_2d,mib*1024*1024,cascades,spot_enabled,rain_enabled);
        let pcf=std::env::var("XRAY_SHADOW_PCF").as_deref()==Ok("1");
        let sun=ShadowArray::new(device,&light_layout,quality.sun,3,if cascades{3}else{1});
        let spot=ShadowArray::new(device,&light_layout,quality.spot,2,if spot_enabled{2}else{1});
        let rain=ShadowArray::new(device,&light_layout,quality.rain,1,1);
        println!("XRAY_SHADOW_PLAN: sun={}; spot={}; rain={}; bytes={}; budget_mib={mib}; pcf={pcf}",quality.sun,quality.spot,quality.rain,quality.bytes);
        let layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("shadow receiver layout"),entries:&[uniform_entry,
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2Array,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),count:None},
            wgpu::BindGroupLayoutEntry{binding:3,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:4,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2Array,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:5,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:6,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Depth,view_dimension:wgpu::TextureViewDimension::D2Array,multisampled:false},count:None}]});
        let sampler=device.create_sampler(&wgpu::SamplerDescriptor{compare:Some(wgpu::CompareFunction::LessEqual),mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,..Default::default()});
        let group=device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&layout,entries:&[
            wgpu::BindGroupEntry{binding:0,resource:sun.uniform.as_entire_binding()},
            wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::TextureView(&sun.view)},
            wgpu::BindGroupEntry{binding:2,resource:wgpu::BindingResource::Sampler(&sampler)},
            wgpu::BindGroupEntry{binding:3,resource:spot.uniform.as_entire_binding()},
            wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&spot.view)},wgpu::BindGroupEntry{binding:5,resource:rain.uniform.as_entire_binding()},wgpu::BindGroupEntry{binding:6,resource:wgpu::BindingResource::TextureView(&rain.view)}]});
        let pipeline_layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&[&light_layout,materials],push_constant_ranges:&[]});
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("sun depth"),source:wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into())});
        let pipeline=device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("local sun depth"),layout:Some(&pipeline_layout),vertex:wgpu::VertexState{module:&shader,entry_point:"vs_main",buffers:&[wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<Vertex>() as u64,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32]}]},
            fragment:Some(wgpu::FragmentState{module:&shader,entry_point:"fs_main",targets:&[]}),primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:true,depth_compare:wgpu::CompareFunction::Less,stencil:Default::default(),bias:wgpu::DepthBiasState{constant:2,slope_scale:1.5,clamp:0.}}),multisample:Default::default(),multiview:None});
        Self{layout,group,sun,spot,rain,rain_enabled,pipeline,fast:std::env::var("XRAY_FAST_RENDER").as_deref()==Ok("1"),spot_enabled,cascades,quality,pcf,candidates:Default::default(),previous_spot:std::cell::Cell::new(None)}
    }
    pub fn prepare(&self,queue:&wgpu::Queue,eye:Vec3,direction:Vec3,time:f32,enabled:bool)->[Option<Mat4>;3]{
        let dir=direction.normalize_or_zero();
        let active=enabled&&eye.is_finite()&&dir.length_squared()>0.5&&dir.y< -0.02;
        let result=std::array::from_fn(|i|{
            let extent=if self.cascades{SUN_EXTENTS[i]}else{60.};
            let vp=if active&&(self.cascades||i==0){Some(sun_projection_at(eye,dir,extent,self.quality.sun))}else{None};
            self.sun.upload(queue,i,vp,time,extent,self.pcf);vp
        });result
    }
    pub fn prepare_spot(&self,queue:&wgpu::Queue,lights:&[[[f32;4];4];crate::lighting::ACTIVE_LIGHTS],time:f32)->[Option<(Mat4,Vec3)>;SPOT_COUNT]{
        let chosen=if self.spot_enabled{choose_spots(lights,self.previous_spot.get())}else{[None;SPOT_COUNT]};
        self.previous_spot.set(chosen[0].map(|i|lights[i]));
        std::array::from_fn(|slot|{
            let candidate=chosen[slot].and_then(|i|spot_projection(&lights[i]).map(|(vp,p)|(i,vp,p)));
            self.spot.upload(queue,slot,candidate.map(|(_,vp,_)|vp),time,candidate.map_or(-1.,|(i,_,_)|i as f32),false);
            candidate.map(|(_,vp,p)|(vp,p))
        })
    }
    pub fn draw_spot(&self,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],spots:[Option<(Mat4,Vec3)>;SPOT_COUNT])->u64{
        spots.into_iter().take(self.spot.layers.len()).enumerate().map(|(i,spot)|{
            let (vp,eye)=spot.map_or((None,Vec3::ZERO),|(vp,p)|(Some(vp),p));
            let layer=&self.spot.layers[i];self.draw_depth(encoder,meshes,vp,eye,&layer.view,&layer.group,60_000)
        }).sum()
    }
    pub fn draw(&self,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],vps:[Option<Mat4>;3],eye:Vec3)->u64{
        vps.into_iter().take(self.sun.layers.len()).enumerate().map(|(i,vp)|{
            let layer=&self.sun.layers[i];self.draw_depth(encoder,meshes,vp,eye,&layer.view,&layer.group,if self.fast{if self.cascades{100_000}else{250_000}}else if self.cascades{SUN_BUDGETS[i]}else{450_000})
        }).sum()
    }
    pub fn rain_pass(&self,queue:&wgpu::Queue,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],eye:Vec3,time:f32,wetness:f32)->u64{
        let vp=(self.rain_enabled&&wetness>0.005&&eye.is_finite()).then(||rain_projection_at(eye,self.quality.rain));
        self.rain.upload(queue,0,vp,time,0.,false);
        let layer=&self.rain.layers[0];
        self.draw_depth(encoder,meshes,vp,eye,&layer.view,&layer.group,160_000)
    }
    fn draw_depth(&self,encoder:&mut wgpu::CommandEncoder,meshes:&[GpuMesh],vp:Option<Mat4>,eye:Vec3,view:&wgpu::TextureView,group:&wgpu::BindGroup,budget:u64)->u64{
        // Disabled receiver layers are not sampled; active layers still clear.
        let Some(vp)=vp else{return 0;};
        let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("light depth"),color_attachments:&[],depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Clear(1.),store:wgpu::StoreOp::Store}),stencil_ops:None}),occlusion_query_set:None,timestamp_writes:None});
        let frustum=super::visibility::Frustum::new(vp);
        let mut candidates=self.candidates.borrow_mut();candidates.clear();
        candidates.extend(meshes.iter().enumerate().filter(|(_,m)|(!m.hidden||m.actor_shadow_only)&&m.material_plan.participates(crate::material_runtime::MaterialPass::ShadowDepth)&&(m.dynamic||frustum.visible(m.bounds))).map(|(i,m)|(m.center.distance_squared(eye),i)));
        candidates.sort_unstable_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,group,&[]);
        let mut triangles=0u64;
        for &(_,i) in candidates.iter(){
            let m=&meshes[i];
            if budget.saturating_sub(triangles)==0{break;}
            let mut bound=false;
            let authored=self.fast&&!m.dynamic&&!m.lod.is_empty();
            let ranges=m.ranges(&frustum,None).take(if authored{0}else{usize::MAX}).chain(super::visibility::shadow_lod_ranges(if authored{&m.lod}else{&[]},&frustum,eye));
            for range in ranges{
                let n=u64::from(range.end-range.start)/3;
                if triangles+n>budget{continue;}
                if !bound{pass.set_bind_group(1,&m.material,&[]);pass.set_vertex_buffer(0,m.vertices.slice(..));pass.set_index_buffer(m.indices.slice(..),wgpu::IndexFormat::Uint32);bound=true;}
                pass.draw_indexed(range,0,0..1);triangles+=n;
            }
        }triangles
    }
}

#[cfg(test)]fn rain_projection(eye:Vec3)->Mat4{rain_projection_at(eye,512)}
fn rain_projection_at(eye:Vec3,resolution:u32)->Mat4{
    let step=140./resolution.max(1) as f32;
    let center=Vec3::new((eye.x/step).round()*step,eye.y,(eye.z/step).round()*step);
    Mat4::orthographic_lh(-70.,70.,-70.,70.,0.1,220.)*Mat4::look_at_lh(center+Vec3::Y*110.,center,Vec3::Z)
}
fn choose_spot(lights:&[[[f32;4];4]],previous:Option<[[f32;4];4]>)->Option<usize>{
    // Keep an eligible previous light among the first three ranked spots.
    let mut ranked=lights.iter().enumerate().filter(|(_,l)|spot_projection(l).is_some());
    let first=ranked.next()?.0;
    if previous==Some(lights[first]){return Some(first);}
    ranked.take(2).find(|(_,l)|Some(**l)==previous).map(|(i,_)|i).or(Some(first))
}
fn choose_spots(lights:&[[[f32;4];4]],previous:Option<[[f32;4];4]>)->[Option<usize>;2]{
    let first=choose_spot(lights,previous);
    let second=lights.iter().enumerate().find(|(i,l)|Some(*i)!=first&&spot_projection(l).is_some()).map(|(i,_)|i);
    [first,second]
}
#[cfg(test)]fn sun_projection(eye:Vec3,dir:Vec3,extent:f32)->Mat4{sun_projection_at(eye,dir,extent,1024)}
fn sun_projection_at(eye:Vec3,dir:Vec3,extent:f32,resolution:u32)->Mat4{
    let up=if dir.dot(Vec3::Y).abs()>0.95{Vec3::Z}else{Vec3::Y};
    let center=snap_extent(eye,dir,up,extent,resolution);
    let distance=(extent*1.5).max(100.);
    Mat4::orthographic_lh(-extent,extent,-extent,extent,0.1,distance*2.+extent)*Mat4::look_at_lh(center-dir*distance,center,up)
}
fn spot_projection(l:&[[f32;4];4])->Option<(Mat4,Vec3)>{
    if l.iter().flatten().any(|v|!v.is_finite())||l[1][3]<0.5||l[0][3]<0.5||l[0][3]>120.{return None;}
    let p=Vec3::from_array([l[0][0],l[0][1],l[0][2]]);
    let dir=Vec3::from_array([l[2][0],l[2][1],l[2][2]]).normalize_or_zero();
    let fov=2.*l[2][3].clamp(-1.,1.).acos();
    if !p.is_finite()||dir.length_squared()<0.5||!(0.1..=2.8).contains(&fov){return None;}
    let up=if dir.dot(Vec3::Y).abs()>0.95{Vec3::Z}else{Vec3::Y};
    Some((Mat4::perspective_lh(fov,1.,0.08,l[0][3])*Mat4::look_at_lh(p,p+dir,up),p))
}
#[cfg(test)]
fn snap_center(eye:Vec3,dir:Vec3,up:Vec3)->Vec3{snap_extent(eye,dir,up,60.,1024)}
fn snap_extent(eye:Vec3,dir:Vec3,up:Vec3,extent:f32,resolution:u32)->Vec3{
    let right=up.cross(dir).normalize_or_zero();let vertical=dir.cross(right).normalize_or_zero();
    let step=2.*extent/resolution.max(1) as f32;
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
    #[test]fn invalid_spot_range_is_rejected_before_projection(){
        let light=[[0.,0.,0.,f32::NAN],[1.,1.,1.,1.],[0.,0.,1.,0.9],[1.,0.,0.,1.]];
        assert!(spot_projection(&light).is_none());
    }
    #[test]fn spotlight_projection_matches_authored_direction(){
        let l=[[0.,0.,0.,10.],[1.,1.,1.,1.],[0.,0.,1.,0.5],[1.,0.,0.,0.8]];
        let (vp,_)=spot_projection(&l).unwrap();let center=vp.project_point3(Vec3::Z*5.);
        assert!(center.x.abs()<0.001&&center.y.abs()<0.001&&center.z>0.&&center.z<1.);
        let mut point=l;point[1][3]=0.;assert!(spot_projection(&point).is_none());
    }
    #[test]fn two_spots_are_distinct_and_ranked(){
        let a=[[0.,0.,0.,10.],[1.,1.,1.,1.],[0.,0.,1.,0.5],[1.,0.,0.,0.8]];
        let mut b=a;b[0][0]=2.;let mut c=a;c[0][0]=3.;
        assert_eq!(choose_spots(&[a,b,c],Some(c)),[Some(2),Some(0)]);
        assert_eq!(choose_spots(&[a],None),[Some(0),None]);
        assert_eq!(choose_spots(&[],None),[None,None]);
    }
    #[test]fn cascades_extend_coverage_and_keep_budget(){
        let dir=Vec3::new(0.,-1.,1.).normalize();
        let p=Vec3::X*100.;
        assert!(sun_projection(Vec3::ZERO,dir,SUN_EXTENTS[0]).project_point3(p).x.abs()>1.);
        assert!(sun_projection(Vec3::ZERO,dir,SUN_EXTENTS[2]).project_point3(p).x.abs()<1.);
        assert_eq!(SUN_BUDGETS.iter().sum::<u64>(),450_000);
    }
    #[test]fn rain_projection_orders_roofs_above_ground(){
        let m=rain_projection(Vec3::ZERO);
        let ground=m.project_point3(Vec3::ZERO);
        let roof=m.project_point3(Vec3::Y*5.);
        assert!(roof.z<ground.z&&roof.z>0.);
        assert!(m.project_point3(Vec3::X*100.).x.abs()>1.);
    }
    #[test]fn shadow_plan_counts_all_allocated_layers_and_reduces_resolution(){
        let mib=1024*1024;
        let high=ShadowQuality::choose(2048,4096,64*mib,true,true,true);
        assert_eq!(high.sun,2048);assert_eq!(high.bytes,51*mib);
        let low=ShadowQuality::choose(2048,4096,16*mib,true,true,true);
        assert_eq!(low.sun,1024);assert_eq!(low.bytes,15*mib);
        let limited=ShadowQuality::choose(2048,512,32*mib,true,false,false);
        assert_eq!(limited.sun,512);assert_eq!(limited.bytes,3*mib+8);
    }
    #[test]fn cascade_snapping_uses_actual_resolution(){
        let dir=Vec3::new(0.,-1.,1.).normalize();let right=Vec3::Y.cross(dir).normalize();
        let step=120./2048.;let a=snap_extent(Vec3::ZERO,dir,Vec3::Y,60.,2048);
        let b=snap_extent(right*(step*0.49),dir,Vec3::Y,60.,2048);
        let c=snap_extent(right*(step*0.6),dir,Vec3::Y,60.,2048);
        assert!(a.distance(b)<0.0001);assert!((a.distance(c)-step).abs()<0.0001);
    }
    #[test]fn shadow_center_is_stable_under_subtexel_motion(){
        let dir=Vec3::new(0.,-1.,1.).normalize();let r=Vec3::Y.cross(dir).normalize();
        let a=snap_center(Vec3::ZERO,dir,Vec3::Y);let b=snap_center(r*0.02,dir,Vec3::Y);
        assert!(a.distance(b)<0.0001);
    }
}
