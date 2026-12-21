use crate::{Scene, Vertex,material_runtime::{MaterialPlan,Variant,PipelineCache,Pending},texture_prepare::{MipPolicy,TextureKey}};
use xray_physics::{Session,Input as PlayerInput};
use xray_core::time::FrameClock;
use glam::{Mat4, Vec3};
use std::{sync::Arc, collections::HashSet, time::{Duration,Instant}};
use wgpu::util::DeviceExt;
use winit::{event::{Event, WindowEvent, ElementState, MouseButton, DeviceEvent}, event_loop::EventLoop,
    keyboard::{KeyCode, PhysicalKey}, window::{Window, WindowBuilder}};

pub mod live;
pub mod inventory;
pub mod environment;
pub mod ui;
pub mod grass;
pub mod sky;
mod visibility;
mod advanced_visibility;
mod gpu_timer;
mod streaming;
mod shadow;
mod rain;
mod skinning;
mod camera_basis;
mod deferred;
mod post;
mod reflection;
mod draw_list;
mod visibility_prep;
use crate::framegraph::{self,Pass,TargetPlan,Schedule,Request,Layout};

struct GpuMesh {
    base_vertices:Vec<Vertex>, hidden:bool, actor_shadow_only:bool,
    vertices: wgpu::Buffer, indices: wgpu::Buffer, count: u32,
    material: Arc<wgpu::BindGroup>, _texture: Arc<wgpu::Texture>, _normal:Arc<wgpu::Texture>,_detail:Arc<wgpu::Texture>,_height:Arc<wgpu::Texture>, _params:wgpu::Buffer, transparent:bool,material_plan:MaterialPlan, center:Vec3,bounds:visibility::Bounds,dynamic:bool,spatial:Vec<visibility::Chunk>,lod:Vec<visibility::LodDraw>,sectors:Vec<u16>,stream:Option<streaming::Entry>,impostor:Option<crate::impostor::Group>,facet_cache:std::cell::Cell<Option<u32>>,
}
impl GpuMesh {
    fn ranges<'a>(&'a self,frustum:&'a visibility::Frustum,eye:Option<Vec3>)->impl Iterator<Item=std::ops::Range<u32>>+'a {
        let authored=!self.lod.is_empty()&&!self.dynamic;
        let facet=self.impostor.zip(eye).filter(|(g,e)|g.far(e.to_array())).map(|(g,e)|{let facet=g.stable_facet(e.to_array(),self.facet_cache.get());self.facet_cache.set(Some(facet));let i=facet*6;i..i+6});
        let normal=visibility::ranges(frustum,self.bounds,self.dynamic,&self.spatial,self.count).take(if authored||self.impostor.is_some(){0}else{usize::MAX});
        let draws=if authored{self.lod.as_slice()}else{&[]};
        normal.chain(visibility::lod_ranges(draws,frustum,eye)).chain(facet)
    }
}
struct State {
    surface: wgpu::Surface<'static>, device: wgpu::Device, queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration, depth: wgpu::TextureView,deferred:Option<deferred::Deferred>,
    render_shader:wgpu::ShaderModule,render_request:Request,target_plan:TargetPlan,schedule:Schedule,forward_schedule:Schedule,draw_list:draw_list::DrawList,visibility_prep:visibility_prep::Scratch,parallel_visibility:bool,
    pipeline: Arc<wgpu::RenderPipeline>,scene_cache:SceneCache, transparent_pipeline:TransparentPipelines,hdr_transparent:Option<TransparentPipelines>,water_pipeline:Option<Arc<wgpu::RenderPipeline>>,water_layout:wgpu::BindGroupLayout, camera: wgpu::Buffer, camera_group: wgpu::BindGroup,camera_layout:wgpu::BindGroupLayout,env_pair:Option<(usize,usize)>,env_fallback:wgpu::TextureView,env_sampler:wgpu::Sampler,brdf_lut:wgpu::TextureView,probes:wgpu::Buffer,wetness:f32,visual_clock:FrameClock, atmosphere:wgpu::Buffer,local_lights:wgpu::Buffer,lights:Vec<crate::lighting::LocalLight>,light_selection:crate::lighting::LightSelection,
    shadow:shadow::Shadow,rain:rain::Rain,topology:Option<crate::portal::Topology>,hom:Vec<[[f32;3];3]>,hom_stats:(usize,usize,f64),portal_enabled:bool,portal_stats:(Option<u16>,usize,usize),stream_stats:streaming::Stats,stream_scratch:streaming::Scratch,stream_limits:streaming::Limits,gpu_timer:Option<gpu_timer::Timer>,archive:Option<crate::archive::Client>,submitted:(usize,u64,u64),perf_cull:(u64,f64),tick_ms:f64,sky:Option<sky::SkyRenderer>,grass:Option<grass::GrassStream>,material_layout:wgpu::BindGroupLayout,sampler:wgpu::Sampler,clamp_sampler:wgpu::Sampler,wind_time:f32,
    skinning:Option<skinning::Skinning>, meshes: Vec<GpuMesh>, center: Vec3, radius:f32, yaw:f32, pitch:f32, zoom:f32, drawable:bool, free:bool, eye:Vec3, third_person:bool, held:HashSet<KeyCode>, looking:bool, focused:bool, frame_clock:FrameClock, player:Option<Session>, jump:bool, animation:Option<Playback>, doors:Vec<DoorPreview>, live:Option<live::LivePreview>, inventory:Option<inventory::InventoryView>, environment:Option<environment::EnvironmentView>, ui:Option<ui::GameUi>, pending_present:Option<wgpu::PresentMode>,
}
fn upload_normal(device:&wgpu::Device,queue:&wgpu::Queue,t:&crate::Texture)->wgpu::Texture{upload_aux(device,queue,t,wgpu::TextureFormat::Rgba8Unorm)}
fn upload_normal_mips(device:&wgpu::Device,queue:&wgpu::Queue,t:&crate::Texture,budget:usize)->(wgpu::Texture,usize){
    let mips=crate::normal::mip_chain(t,budget).unwrap_or_default();
    let size=wgpu::Extent3d{width:t.width,height:t.height,depth_or_array_layers:1};
    let tex=device.create_texture(&wgpu::TextureDescriptor{label:Some("normalized bump mip chain"),size,mip_level_count:1+mips.len() as u32,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
    for (i,p) in std::iter::once(t).chain(mips.iter()).enumerate(){
        queue.write_texture(wgpu::ImageCopyTexture{texture:&tex,mip_level:i as u32,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&p.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(p.width*4),rows_per_image:Some(p.height)},wgpu::Extent3d{width:p.width,height:p.height,depth_or_array_layers:1});
    }
    (tex,mips.iter().map(|p|p.rgba.len()).sum())
}
fn upload_aux(device:&wgpu::Device,queue:&wgpu::Queue,t:&crate::Texture,format:wgpu::TextureFormat)->wgpu::Texture{
    let size=wgpu::Extent3d{width:t.width,height:t.height,depth_or_array_layers:1};
    let tex=device.create_texture(&wgpu::TextureDescriptor{label:Some("linear tangent normal"),size,mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
    queue.write_texture(wgpu::ImageCopyTexture{texture:&tex,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&t.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(t.width*4),rows_per_image:Some(t.height)},size);tex
}
fn depth(device:&wgpu::Device,w:u32,h:u32)->wgpu::TextureView {
    device.create_texture(&wgpu::TextureDescriptor{label:Some("depth"),size:wgpu::Extent3d{width:w,height:h,depth_or_array_layers:1},
        mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Depth32Float,
        usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::TEXTURE_BINDING,view_formats:&[]}).create_view(&Default::default())
}
fn make_camera_group(device:&wgpu::Device,layout:&wgpu::BindGroupLayout,camera:&wgpu::Buffer,atmosphere:&wgpu::Buffer,lights:&wgpu::Buffer,a:&wgpu::TextureView,b:&wgpu::TextureView,sampler:&wgpu::Sampler,lut:&wgpu::TextureView,probes:&wgpu::Buffer)->wgpu::BindGroup{
    device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("camera and environment"),layout,entries:&[
        wgpu::BindGroupEntry{binding:0,resource:camera.as_entire_binding()},wgpu::BindGroupEntry{binding:1,resource:atmosphere.as_entire_binding()},wgpu::BindGroupEntry{binding:2,resource:lights.as_entire_binding()},
        wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(a)},wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(b)},wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::Sampler(sampler)},wgpu::BindGroupEntry{binding:6,resource:wgpu::BindingResource::TextureView(lut)},wgpu::BindGroupEntry{binding:7,resource:probes.as_entire_binding()}]})
}
fn approach_wetness(current:f32,rain:f32,dt:f32)->f32{
    let rate=if rain>current{0.8}else{0.12};
    current+(rain-current)*(1.-(-rate*dt.clamp(0.,0.25)).exp())
}
#[cfg(test)]
mod wet_tests{
    use super::*;
    #[test]fn wetness_accumulates_and_drains(){let wet=approach_wetness(0.,1.,0.25);assert!(wet>0.&&wet<1.);assert!(approach_wetness(wet,0.,0.25)<wet);assert_eq!(approach_wetness(wet,1.,0.),wet);}
}
type SceneKey=(wgpu::TextureFormat,Variant);
type SceneCache=PipelineCache<SceneKey,wgpu::RenderPipeline>;
type SceneBatch=Pending<SceneKey,wgpu::RenderPipeline>;
fn cached_pipeline(cache:&mut SceneCache,batch:&mut SceneBatch,device:&wgpu::Device,shader:&wgpu::ShaderModule,camera:&wgpu::BindGroupLayout,material:&wgpu::BindGroupLayout,shadow:&wgpu::BindGroupLayout,water:&wgpu::BindGroupLayout,variant:Variant,format:wgpu::TextureFormat)->Arc<wgpu::RenderPipeline>{
    cache.get(batch,(format,variant),||{
        use wgpu::{BlendComponent,BlendFactor,BlendOperation,BlendState};
        let alpha=BlendComponent{src_factor:BlendFactor::Zero,dst_factor:BlendFactor::One,operation:BlendOperation::Add};
        let blend=match variant{
            Variant::Opaque=>None,Variant::Alpha|Variant::WaterSnapshot=>Some(BlendState::ALPHA_BLENDING),
            Variant::Additive=>Some(BlendState{color:BlendComponent{src_factor:BlendFactor::SrcAlpha,dst_factor:BlendFactor::One,operation:BlendOperation::Add},alpha}),
            Variant::Multiply=>Some(BlendState{color:BlendComponent{src_factor:BlendFactor::Dst,dst_factor:BlendFactor::Zero,operation:BlendOperation::Add},alpha}),
        };
        let mut layouts=vec![camera,material,shadow];if variant==Variant::WaterSnapshot{layouts.push(water);}
        let layout=device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor{label:None,bind_group_layouts:&layouts,push_constant_ranges:&[]});
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor{label:Some("scene shader variant"),layout:Some(&layout),
            vertex:wgpu::VertexState{module:shader,entry_point:"vs_main",buffers:&[wgpu::VertexBufferLayout{array_stride:std::mem::size_of::<Vertex>() as u64,step_mode:wgpu::VertexStepMode::Vertex,attributes:&wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32]}]},
            fragment:Some(wgpu::FragmentState{module:shader,entry_point:if variant==Variant::WaterSnapshot{"fs_water_scene"}else{"fs_main"},targets:&[Some(wgpu::ColorTargetState{format,blend,write_mask:wgpu::ColorWrites::ALL})]}),
            primitive:wgpu::PrimitiveState{cull_mode:None,..Default::default()},
            depth_stencil:Some(wgpu::DepthStencilState{format:wgpu::TextureFormat::Depth32Float,depth_write_enabled:variant==Variant::Opaque,depth_compare:wgpu::CompareFunction::Less,stencil:Default::default(),bias:Default::default()}),
            multisample:Default::default(),multiview:None})
    })
}
struct TransparentPipelines{alpha:Arc<wgpu::RenderPipeline>,additive:Arc<wgpu::RenderPipeline>,multiply:Arc<wgpu::RenderPipeline>}
impl TransparentPipelines{
    fn new(cache:&mut SceneCache,batch:&mut SceneBatch,device:&wgpu::Device,shader:&wgpu::ShaderModule,camera:&wgpu::BindGroupLayout,material:&wgpu::BindGroupLayout,shadow:&wgpu::BindGroupLayout,water:&wgpu::BindGroupLayout,format:wgpu::TextureFormat)->Self{
        let mut make=|variant|cached_pipeline(cache,batch,device,shader,camera,material,shadow,water,variant,format);
        Self{alpha:make(Variant::Alpha),additive:make(Variant::Additive),multiply:make(Variant::Multiply)}
    }
    fn pipeline(&self,variant:Variant)->&wgpu::RenderPipeline{
        match variant{Variant::Additive=>&self.additive,Variant::Multiply=>&self.multiply,_=>&self.alpha}
    }
}
fn report_cache(cache:&SceneCache){let (entries,hits,misses)=cache.stats();println!("XRAY_PIPELINE_CACHE: entries={entries}; hits={hits}; misses={misses}");}
fn render_request(playing:bool)->Request{
    if !playing{return Request::default();}
    let enabled=|key|std::env::var(key).as_deref()==Ok("1");
    Request{deferred:enabled("XRAY_DEFERRED")||enabled("XRAY_SSAO")||enabled("XRAY_SSAO_HIGH"),hdr:enabled("XRAY_HDR"),snapshot:reflection::requested(),bloom_blur:enabled("XRAY_BLOOM_BLUR"),fxaa:enabled("XRAY_FXAA")}
}
fn target_budget()->u64{
    std::env::var("XRAY_FRAME_BUDGET_MIB").ok().and_then(|v|v.parse::<u64>().ok()).map_or(framegraph::DEFAULT_BUDGET,|v|v.clamp(64,512)*framegraph::MIB)
}
fn report_plan(p:TargetPlan){
    println!("XRAY_RENDER_PATH: {}",p.layout.name());
    println!("XRAY_FRAME_PLAN: width={}; height={}; target_bytes={}; budget={}; deferred={}; hdr={}; snapshot={}; bloom_blur={}; fxaa={}",p.width,p.height,p.bytes,p.budget,p.layout.deferred,p.layout.hdr,p.layout.snapshot,p.layout.bloom_blur,p.layout.fxaa);
}
type Advanced=(deferred::Deferred,Option<TransparentPipelines>,Option<Arc<wgpu::RenderPipeline>>);
async fn build_advanced(cache:&mut SceneCache,device:&wgpu::Device,camera:&wgpu::BindGroupLayout,material:&wgpu::BindGroupLayout,shadow:&wgpu::BindGroupLayout,shader:&wgpu::ShaderModule,format:wgpu::TextureFormat,plan:TargetPlan,depth:&wgpu::TextureView,water:&wgpu::BindGroupLayout)->Option<Advanced>{
    if !plan.layout.deferred{return None;}
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut batch=SceneBatch::default();
    let deferred=deferred::Deferred::new(device,camera,material,shadow,shader,format,plan.width,plan.height,depth,water,plan.layout);
    let hdr=plan.layout.hdr.then(||TransparentPipelines::new(cache,&mut batch,device,shader,camera,material,shadow,water,wgpu::TextureFormat::Rgba16Float));
    let water_pipeline=deferred.as_ref().filter(|d|d.water_group().is_some()).map(|_|cached_pipeline(cache,&mut batch,device,shader,camera,material,shadow,water,Variant::WaterSnapshot,wgpu::TextureFormat::Rgba16Float));
    if let Some(e)=device.pop_error_scope().await{eprintln!("XRAY_DEFERRED: forward fallback: {e}");return None;}
    deferred.map(|d|{cache.commit(batch);(d,hdr,water_pipeline)})
}
impl State {
    async fn new(window:Arc<Window>,mut scene:Scene,free:bool,player:Option<Session>,animation:Option<Playback>,doors:Vec<DoorPreview>,live:Option<live::LivePreview>,inventory:Option<inventory::InventoryView>,mut environment:Option<environment::EnvironmentView>,mut ui_config:Option<ui::UiConfig>)->Result<Self,String>{
        let (center,radius)=if scene.meshes.is_empty()&&player.is_none()&&ui_config.is_some(){([0.;3],1.)}else{scene.bounds()?};
        let instance=wgpu::Instance::new(wgpu::InstanceDescriptor{backends:wgpu::Backends::VULKAN|wgpu::Backends::DX12|wgpu::Backends::METAL,..Default::default()});
        let surface=instance.create_surface(window.clone()).map_err(|e|e.to_string())?;
        let adapter=instance.request_adapter(&wgpu::RequestAdapterOptions{power_preference:wgpu::PowerPreference::HighPerformance,
            compatible_surface:Some(&surface),force_fallback_adapter:false}).await.ok_or("no compatible GPU")?;
        eprintln!("GPU: {:?}",adapter.get_info());
        let info=adapter.get_info();println!("XRAY_GPU_CAPS: backend={:?}; timestamp_query_supported={}; max_buffer_size={}; max_texture_side={}",info.backend,adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY),adapter.limits().max_buffer_size,adapter.limits().max_texture_dimension_2d);
        let timestamp=std::env::var("XRAY_GPU_TIMING").as_deref()!=Ok("0")&&adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let features=if timestamp{wgpu::Features::TIMESTAMP_QUERY}else{wgpu::Features::empty()};
        let mut descriptor=wgpu::DeviceDescriptor{label:Some("XRay GPU"),required_features:features,required_limits:wgpu::Limits::default().using_resolution(adapter.limits())};
        // Keep the existing renderer available if the optional feature cannot be enabled.
        let (device,queue)=match adapter.request_device(&descriptor,None).await{Ok(pair)=>pair,Err(e) if timestamp=>{eprintln!("XRAY_GPU_TIMING: optional feature unavailable: {e}");descriptor.required_features=wgpu::Features::empty();adapter.request_device(&descriptor,None).await.map_err(|e|e.to_string())?},Err(e)=>return Err(e.to_string())};
        let gpu_timer=device.features().contains(wgpu::Features::TIMESTAMP_QUERY).then(||gpu_timer::Timer::new(&device,&queue));
        println!("XRAY_GPU_TIMING: enabled={}",gpu_timer.is_some());
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let size=window.inner_size();
        let max_side=device.limits().max_texture_dimension_2d;
        if size.width>max_side || size.height>max_side {return Err("window exceeds GPU texture limit".into());}
        // Preflight original textures, including optional maps, before staging or allocating any GPU scene resources.
        scene.validate_texture_limit(max_side)?;
        let mut config=surface.get_default_config(&adapter,size.width.max(1),size.height.max(1)).ok_or("surface has no configuration")?;
        if surface.get_capabilities(&adapter).usages.contains(wgpu::TextureUsages::COPY_SRC){config.usage|=wgpu::TextureUsages::COPY_SRC;}
        surface.configure(&device,&config);
        let camera=device.create_buffer(&wgpu::BufferDescriptor{label:Some("camera"),size:80,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let atmosphere=device.create_buffer(&wgpu::BufferDescriptor{label:Some("atmosphere"),size:160,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let local_lights=device.create_buffer(&wgpu::BufferDescriptor{label:Some("local light uniform"),size:512,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let camera_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("camera layout"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:3,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::Cube,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:4,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::Cube,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:5,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None},
            wgpu::BindGroupLayoutEntry{binding:6,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:7,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None}]});
        let fallback=device.create_texture(&wgpu::TextureDescriptor{label:Some("fallback environment"),size:wgpu::Extent3d{width:1,height:1,depth_or_array_layers:6},mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
        queue.write_texture(wgpu::ImageCopyTexture{texture:&fallback,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&[0u8;24],wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(4),rows_per_image:Some(1)},wgpu::Extent3d{width:1,height:1,depth_or_array_layers:6});
        let env_fallback=fallback.create_view(&wgpu::TextureViewDescriptor{dimension:Some(wgpu::TextureViewDimension::Cube),..Default::default()});
        let env_sampler=device.create_sampler(&wgpu::SamplerDescriptor{mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::FilterMode::Linear,..Default::default()});
        let brdf_lut=crate::gi::upload_lut(&device,&queue);
        let probes=device.create_buffer(&wgpu::BufferDescriptor{label:Some("ambient probes"),size:256,usage:wgpu::BufferUsages::UNIFORM|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        let camera_group=make_camera_group(&device,&camera_layout,&camera,&atmosphere,&local_lights,&env_fallback,&env_fallback,&env_sampler,&brdf_lut,&probes);
        let material_layout=device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor{label:Some("material layout"),entries:&[
            wgpu::BindGroupLayoutEntry{binding:0,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:1,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),count:None},
            wgpu::BindGroupLayoutEntry{binding:2,visibility:wgpu::ShaderStages::VERTEX_FRAGMENT,ty:wgpu::BindingType::Buffer{ty:wgpu::BufferBindingType::Uniform,has_dynamic_offset:false,min_binding_size:None},count:None},
            wgpu::BindGroupLayoutEntry{binding:3,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:4,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None},
            wgpu::BindGroupLayoutEntry{binding:5,visibility:wgpu::ShaderStages::FRAGMENT,ty:wgpu::BindingType::Texture{sample_type:wgpu::TextureSampleType::Float{filterable:true},view_dimension:wgpu::TextureViewDimension::D2,multisampled:false},count:None}]});
        let sampler=device.create_sampler(&wgpu::SamplerDescriptor{address_mode_u:wgpu::AddressMode::Repeat,address_mode_v:wgpu::AddressMode::Repeat,mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::FilterMode::Linear,..Default::default()});
        let clamp_sampler=device.create_sampler(&wgpu::SamplerDescriptor{address_mode_u:wgpu::AddressMode::ClampToEdge,address_mode_v:wgpu::AddressMode::ClampToEdge,mag_filter:wgpu::FilterMode::Linear,min_filter:wgpu::FilterMode::Linear,mipmap_filter:wgpu::FilterMode::Linear,..Default::default()});
        let shadow=shadow::Shadow::new(&device,&material_layout);
        let rain=rain::Rain::new(&device,config.format);
        let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("preview"),source:wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into())});
        let water_layout=reflection::water_layout(&device);
        let mut scene_cache=SceneCache::new(16);let mut scene_batch=SceneBatch::default();
        let pipeline=cached_pipeline(&mut scene_cache,&mut scene_batch,&device,&shader,&camera_layout,&material_layout,&shadow.layout,&water_layout,Variant::Opaque,config.format);
        let transparent_pipeline=TransparentPipelines::new(&mut scene_cache,&mut scene_batch,&device,&shader,&camera_layout,&material_layout,&shadow.layout,&water_layout,config.format);
        let render_request=render_request(player.is_some());
        let mut target_plan=TargetPlan::choose(config.width,config.height,max_side,target_budget(),render_request).ok_or("window exceeds internal frame-target budget")?;
        let mut payload=crate::diagnostics::GpuPayload::default();
        let mut meshes=Vec::new();
        let mut texture_cache=std::collections::HashMap::<TextureKey,Arc<wgpu::Texture>>::new();
        let mip_budget=scene.remaining_bytes().min(16*1024*1024);let mut mip_bytes=0usize;
        // Only use unused scene headroom; do not steal the existing diffuse mip cap.
        let normal_mip_budget=scene.remaining_bytes().saturating_sub(mip_budget).min(8*1024*1024);let mut normal_mip_bytes=0usize;
        let flat=Arc::new(upload_normal(&device,&queue,&crate::normal::flat()));
        let mut normal_cache=std::collections::HashMap::<(*const crate::Texture,bool),Arc<wgpu::Texture>>::new();
        let neutral_detail=Arc::new(upload_aux(&device,&queue,&crate::Texture::white(),wgpu::TextureFormat::Rgba8UnormSrgb));
        let mut detail_cache=std::collections::HashMap::<*const crate::Texture,Arc<wgpu::Texture>>::new();
        let mut height_cache=std::collections::HashMap::<*const crate::Texture,Arc<wgpu::Texture>>::new();
        let spatial_enabled=free&&visibility::enabled();
        let lod_enabled=free&&std::env::var("XRAY_AUTHORED_LOD").as_deref()!=Ok("0");
        let stream_enabled=free&&(scene.archive.is_some()||std::env::var("XRAY_TEXTURE_STREAM").as_deref()==Ok("1"));
        let stream_limits=streaming::Limits::from_env();let mut staging_bytes=0usize;
        let cutout_setting=std::env::var("XRAY_CUTOUT_MIPS");
        let cutout_mips=free&&cutout_setting.as_deref()!=Ok("0");
        let all_cutout_mips=cutout_mips&&cutout_setting.as_deref()==Ok("1");
        let foliage_reserve=if cutout_mips&&scene.meshes.iter().any(|m|m.material.name.starts_with("foliage:")&&matches!(m.material.mode,crate::DrawMode::Cutout(_))){mip_budget/4}else{0};
        let mut foliage_mip_bytes=0usize;
        for m in scene.meshes {
            let transparent=m.material.mode.transparent();
            let mut values=m.material.mode.params(free);
            if m.material.name.starts_with("foliage:"){values[3]=2.;}
            let n=scene.normal_maps.get(&m.material.name);
            let normal=if let Some(n)=n{
                let key=(Arc::as_ptr(n),m.material.name.starts_with("terrain:"));
                normal_cache.entry(key).or_insert_with(||{
                    let (texture,extra)=if m.material.name.starts_with("terrain:"){(upload_normal(&device,&queue,n),0)}else{upload_normal_mips(&device,&queue,n,normal_mip_budget.saturating_sub(normal_mip_bytes))};
                    normal_mip_bytes+=extra;payload.textures+=(n.rgba.len()+extra) as u64;Arc::new(texture)
                }).clone()
            }else{flat.clone()};
            let properties=scene.surface_properties.get(&m.material.name).copied().unwrap_or_default();
            let d=scene.detail_maps.get(&m.material.name);
            let detail=if let Some(d)=d{let key=Arc::as_ptr(&d.texture);detail_cache.entry(key).or_insert_with(||{payload.textures+=d.texture.rgba.len() as u64;Arc::new(upload_aux(&device,&queue,&d.texture,wgpu::TextureFormat::Rgba8UnormSrgb))}).clone()}else{neutral_detail.clone()};
            let h=scene.height_maps.get(&m.material.name);
            let height=if let Some(h)=h{height_cache.entry(Arc::as_ptr(h)).or_insert_with(||{payload.textures+=h.rgba.len() as u64;Arc::new(upload_normal(&device,&queue,h))}).clone()}else{flat.clone()};
            let terrain=m.material.name.starts_with("terrain:")&&d.is_some()&&h.is_some();
            let params_data=[values,[if n.is_some(){1.}else{0.},properties.emission_factor(),d.map_or(0.,|d|d.scale),if terrain{-1.}else if h.is_some(){1.}else{0.}],crate::pbr::legacy_profile(if properties.legacy_glass{"glass"}else if properties.legacy_metal{"metal"}else{&m.material.name},m.material.mode)];
            let params=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("material params"),contents:bytemuck::cast_slice(&params_data),usage:wgpu::BufferUsages::UNIFORM});
            let mesh_center=m.vertices.iter().fold(Vec3::ZERO,|a,v|a+Vec3::from_array(v.position))/m.vertices.len() as f32;
            payload.vertices+=(m.vertices.len()*std::mem::size_of::<Vertex>()) as u64;
            payload.indices+=(m.indices.len()*4) as u64;
            payload.uniforms+=48;
            let t=m.material.texture;
            let archive_path=scene.archive.as_ref().and_then(|a|a.path(&m.material.name)).map(str::to_owned);
            let dynamic=animation.is_some()||live.as_ref().is_some_and(|l|l.owns_mesh(meshes.len()))||inventory.as_ref().is_some_and(|i|i.owns_mesh(meshes.len()));
            let (t,source)=if stream_enabled&&!dynamic&&matches!(m.material.mode,crate::DrawMode::Opaque)&&m.material.name.parse::<usize>().is_ok(){streaming::stage(t,&mut staging_bytes,archive_path.is_some(),stream_limits)}else{(t,None)};
            if t.width>device.limits().max_texture_dimension_2d||t.height>device.limits().max_texture_dimension_2d{return Err("texture exceeds GPU dimension limit".into());}
            let extent=wgpu::Extent3d{width:t.width,height:t.height,depth_or_array_layers:1};
            let policy=MipPolicy::for_material(m.material.mode,t.width.max(t.height)>16,cutout_mips&&(all_cutout_mips||values[3]>0.5));
            let key=TextureKey::new(&t,policy);
            let texture=if let Some(cached)=texture_cache.get(&key){Arc::clone(cached)}else{
            let foliage_mip=values[3]>0.5&&matches!(policy,MipPolicy::Cutout(_));
            let available=mip_budget.saturating_sub(mip_bytes).saturating_sub(if foliage_mip{0}else{foliage_reserve.saturating_sub(foliage_mip_bytes)});
            let mips=policy.levels(&t,available).unwrap_or_default();
            let texture=Arc::new(device.create_texture(&wgpu::TextureDescriptor{label:Some(&m.material.name),size:extent,mip_level_count:1+mips.len() as u32,sample_count:1,
                dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]}));
            queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},
                &t.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(t.width*4),rows_per_image:Some(t.height)},extent);
            for (i,mip) in mips.iter().enumerate(){
                let size=wgpu::Extent3d{width:mip.width,height:mip.height,depth_or_array_layers:1};
                queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:i as u32+1,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&mip.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(mip.width*4),rows_per_image:Some(mip.height)},size);
                mip_bytes+=mip.rgba.len();if foliage_mip{foliage_mip_bytes+=mip.rgba.len();}payload.textures+=mip.rgba.len() as u64;
            }
            payload.textures+=t.rgba.len() as u64;
            texture_cache.insert(key,Arc::clone(&texture));texture};
            let view=texture.create_view(&Default::default());let normal_view=normal.create_view(&Default::default());let detail_view=detail.create_view(&Default::default());let height_view=height.create_view(&Default::default());
            let material=Arc::new(device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&material_layout,entries:&[
                wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},
                wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(if properties.clamped{&clamp_sampler}else{&sampler})},wgpu::BindGroupEntry{binding:2,resource:params.as_entire_binding()},wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(&normal_view)},wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&detail_view)},wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::TextureView(&height_view)}]}));
            let live_mesh=live.as_ref().is_some_and(|l|l.owns_mesh(meshes.len()));
            let usage=wgpu::BufferUsages::VERTEX|wgpu::BufferUsages::COPY_DST|if live_mesh{wgpu::BufferUsages::STORAGE}else{wgpu::BufferUsages::empty()};
            let vertices=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("vertices"),contents:bytemuck::cast_slice::<Vertex,u8>(&m.vertices),usage});
            let mut index_data=m.indices;
            let count=index_data.len() as u32;
            let bounds=visibility::Bounds::from_vertices(&m.vertices);
            let impostor=scene.impostor_meshes.get(&meshes.len()).and_then(|id|scene.impostors.get(id)).copied();
            let lod=if !dynamic&&!transparent&&(lod_enabled||!scene.impostors.is_empty()){scene.lod.remove(&meshes.len()).map_or_else(Vec::new,|mut spans|{if !lod_enabled{for span in &mut spans{span.far.clear();}}visibility::build_lod(&m.vertices,&mut index_data,spans,bounds,&scene.impostors)})}else{Vec::new()};
            payload.indices+=(index_data.len()-count as usize) as u64*4;
            let spatial=if spatial_enabled&&!dynamic&&!transparent&&lod.is_empty()&&impostor.is_none(){visibility::partition(&m.vertices,&mut index_data)}else{Vec::new()};
            let indices=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("indices"),contents:bytemuck::cast_slice(&index_data),usage:wgpu::BufferUsages::INDEX});
            let base_vertices=if dynamic{m.vertices}else{Vec::new()};
            let sectors=scene.mesh_sectors.remove(&meshes.len()).unwrap_or_default();
            let stream=source.map(|source|streaming::Entry::new(source,archive_path,texture.clone(),material.clone(),properties.clamped));
            meshes.push(GpuMesh{base_vertices,hidden:false,actor_shadow_only:false,vertices,indices,count,material,_texture:texture,_normal:normal,_detail:detail,_height:height,_params:params,transparent,material_plan:MaterialPlan::new(m.material.mode,properties.shadowless),center:mesh_center,bounds,dynamic,spatial,lod,sectors,stream,impostor,facet_cache:std::cell::Cell::new(None)});
        }
        println!("XRAY_SPATIAL: enabled={spatial_enabled}; partitioned_meshes={}; chunks={}",meshes.iter().filter(|m|!m.spatial.is_empty()).count(),meshes.iter().map(|m|m.spatial.len()).sum::<usize>());
        println!("XRAY_AUTHORED_LOD: enabled={lod_enabled}; batches={}",meshes.iter().filter(|m|!m.lod.is_empty()).count());
        println!("XRAY_GPU_TEXTURES: meshes={}; unique_textures={}",meshes.len(),texture_cache.len());
        println!("XRAY_GPU_PAYLOAD: vertices={}; indices={}; unique_texture_bytes={}; material_uniforms={}; estimated_scene_payload_bytes={}",payload.vertices,payload.indices,payload.textures,payload.uniforms,payload.total());
        println!("XRAY_GPU_NORMALS: unique={}; mip_bytes={normal_mip_bytes}; mip_budget={normal_mip_budget}",normal_cache.len());
        println!("XRAY_STREAM_INIT: enabled={stream_enabled}; staged_bytes={staging_bytes}; staged_meshes={}",meshes.iter().filter(|m|m.stream.is_some()).count());
        println!("XRAY_GPU_MIPS: bytes={mip_bytes}; budget={mip_budget}; cutout={cutout_mips}; foliage_mip_bytes={foliage_mip_bytes}");
        println!("XRAY_GPU_DETAIL: unique={}",detail_cache.len());
        drop(texture_cache);drop(normal_cache);drop(detail_cache);drop(height_cache);
        // Isolate compute initialization validation from the existing renderer.
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut skinning=live.as_ref().and_then(|l|skinning::Skinning::new(&device,l,&meshes));
        if let Some(error)=device.pop_error_scope().await{
            eprintln!("XRAY_GPU_SKINNING: CPU fallback: {error}");skinning=None;
        }
        println!("XRAY_GPU_SKINNING: parts={}",skinning.as_ref().map_or(0,|s|s.part_count()));
        let sky=environment.as_mut().and_then(|e|e.take_sky()).and_then(|s|sky::SkyRenderer::new(&device,&queue,config.format,s));
        let d=depth(&device,config.width,config.height);
        if let Some(error)=device.pop_error_scope().await {return Err(format!("GPU initialization validation: {error}"));}
        scene_cache.commit(scene_batch);
        let (deferred,hdr_transparent,water_pipeline)=match build_advanced(&mut scene_cache,&device,&camera_layout,&material_layout,&shadow.layout,&shader,config.format,target_plan,&d,&water_layout).await{
            Some((d,h,w))=>(Some(d),h,w),
            None=>{target_plan=TargetPlan::exact(config.width,config.height,target_plan.budget,Layout::FORWARD).ok_or("forward target exceeds budget")?;(None,None,None)}
        };
        report_plan(target_plan);report_cache(&scene_cache);
        let archive=scene.archive.or_else(||meshes.iter().any(|m|m.stream.is_some()).then(crate::archive::memory_client));
        println!("XRAY_STREAM_LIMITS: staging={}; resident={}; per_frame={}; image={}",stream_limits.staging,stream_limits.resident,stream_limits.upload,stream_limits.image);
        let schedule=Schedule::new(target_plan.layout);
        let eye=player.as_ref().map(|s|Vec3::from_array(s.player.eye())).unwrap_or(Vec3::from_array(center)+Vec3::new(0.,radius*0.8,radius*1.6));
        let playing=player.is_some();
        let mut grass=ui_config.as_mut().and_then(|c|c.grass.take());
        if let Some(g)=grass.as_mut(){g.set_first(meshes.len());}
        let ui=ui_config.map(|c|ui::GameUi::new(&window,&device,config.format,c));
        window.set_cursor_visible(true);
        Ok(Self{surface,device,queue,config,depth:d,deferred,render_shader:shader,render_request,target_plan,schedule,forward_schedule:Schedule::new(Layout::FORWARD),draw_list:Default::default(),visibility_prep:Default::default(),parallel_visibility:visibility_prep::enabled(),pipeline,scene_cache,transparent_pipeline,hdr_transparent,water_pipeline,water_layout,camera,camera_group,camera_layout,env_pair:None,env_fallback,env_sampler,brdf_lut,probes,wetness:0.,visual_clock:FrameClock::new(Duration::from_millis(250)).expect("constant visual clock limit"),atmosphere,local_lights,lights:scene.lights,light_selection:Default::default(),shadow,rain,topology:scene.topology,hom:scene.hom,hom_stats:(0,0,0.),portal_enabled:free&&(match std::env::var("XRAY_PORTAL_CULL").as_deref(){Ok("1")=>true,Ok("0")=>false,_=>std::env::var("XRAY_FAST_RENDER").as_deref()==Ok("1")}),portal_stats:(None,0,0),stream_stats:Default::default(),stream_scratch:Default::default(),stream_limits,gpu_timer,archive,submitted:(0,0,0),perf_cull:(0,0.),tick_ms:0.,sky,grass,material_layout,sampler,clamp_sampler,wind_time:0.,skinning,meshes,center:Vec3::from_array(center),radius,yaw:if free{0.}else{0.6},pitch:if playing{0.}else if free{0.46}else{0.25},zoom:3.5,drawable:size.width>0&&size.height>0,free,eye,third_person:false,held:HashSet::new(),looking:false,focused:window.has_focus(),frame_clock:FrameClock::new(Duration::from_millis(100)).expect("constant frame clock limit"),player,jump:false,animation,doors,live,inventory,environment,ui,pending_present:None})
    }
    fn release_optional_gpu_resources(&mut self){
        let idle=self.grass.as_mut().map_or(0,|g|g.release_idle());
        if let Some(mut worker)=self.archive.take(){worker.close();}
        let streamed=streaming::release_high(&mut self.meshes,&mut self.stream_scratch);
        self.stream_stats=Default::default();
        eprintln!("XRAY_GPU_PRESSURE: released_idle_buffers={idle}; released_streamed_payload={streamed}");
    }
    fn resize(&mut self,w:u32,h:u32){
        let Some(mut plan)=TargetPlan::choose(w,h,self.device.limits().max_texture_dimension_2d,self.target_plan.budget,self.render_request)else{
            self.drawable=false;self.suspend_simulation();return;
        };
        self.drawable=true;
        self.config.width=w;self.config.height=h;
        self.surface.configure(&self.device,&self.config);
        if w==self.target_plan.width&&h==self.target_plan.height&&plan.layout==self.target_plan.layout{return;}
        self.depth=depth(&self.device,w,h);
        let reuse=plan.layout==self.target_plan.layout&&self.deferred.is_some();
        let mut valid=false;
        if reuse{
            self.device.push_error_scope(wgpu::ErrorFilter::Validation);
            if let Some(d)=self.deferred.as_mut(){d.resize(&self.device,w,h,&self.depth,&self.water_layout);}
            match pollster::block_on(self.device.pop_error_scope()){None=>valid=true,Some(e)=>eprintln!("XRAY_DEFERRED: target resize validation: {e}")}
        }
        if !valid{
            self.deferred=None;self.hdr_transparent=None;self.water_pipeline=None;
            if let Some((d,h,w))=pollster::block_on(build_advanced(&mut self.scene_cache,&self.device,&self.camera_layout,&self.material_layout,&self.shadow.layout,&self.render_shader,self.config.format,plan,&self.depth,&self.water_layout)){
                self.deferred=Some(d);self.hdr_transparent=h;self.water_pipeline=w;
            }else{
                plan=TargetPlan::exact(w,h,plan.budget,Layout::FORWARD).expect("forward fits any valid target plan");
            }
        }
        self.target_plan=plan;self.schedule=Schedule::new(plan.layout);report_plan(plan);
    }
    fn key(&mut self,k:KeyCode){
        match k{KeyCode::ArrowLeft=>self.yaw=(self.yaw-0.12).rem_euclid(std::f32::consts::TAU),KeyCode::ArrowRight=>self.yaw=(self.yaw+0.12).rem_euclid(std::f32::consts::TAU),
            KeyCode::ArrowUp=>self.pitch=(self.pitch+0.12).min(1.45),KeyCode::ArrowDown=>self.pitch=(self.pitch-0.12).max(-1.45),
            KeyCode::KeyW=>self.zoom=(self.zoom*0.9).max(1.4),KeyCode::KeyS=>self.zoom=(self.zoom*1.1).min(40.),_=>{}}
    }
    fn forward(&self)->Vec3{
        camera_basis::forward(self.yaw,self.pitch)
    }
    fn simulation_active(&self)->bool{
        self.drawable&&self.focused&&!self.ui.as_ref().is_some_and(|u|u.panels.paused())
    }
    /// Drop stale input edges and time baselines at a lifecycle transition.
    /// Rendering the UI remains independent of advancing the simulation.
    fn suspend_simulation(&mut self){
        self.frame_clock.suspend();
        self.visual_clock.suspend();
        self.held.clear();self.looking=false;self.jump=false;
        if let Some(session)=self.player.as_mut(){session.suspend_timing();}
    }
    fn tick(&mut self){
        if !self.simulation_active(){self.suspend_simulation();return;}
        let elapsed=self.frame_clock.sample(Instant::now(),true);
        if elapsed.is_zero(){return;}
        let dt=elapsed.as_secs_f32();
        self.wind_time=(self.wind_time+dt).rem_euclid(3600.);
        if let Some(a)=self.animation.as_mut(){
            a.elapsed=(a.elapsed+dt).rem_euclid(a.seconds);
            let index=((a.elapsed/a.seconds)*a.frames.len() as f32) as usize;
            let index=index.min(a.frames.len()-1);
            if a.last!=Some(index){
                for (mesh,positions) in self.meshes.iter_mut().zip(&a.frames[index]){
                    for (v,p) in mesh.base_vertices.iter_mut().zip(positions){v.position=*p;}
                    self.queue.write_buffer(&mesh.vertices,0,bytemuck::cast_slice(&mesh.base_vertices));
                }
                a.last=Some(index);
            }
        }
        if !self.free{return;}
        if let Some(session)=self.player.as_mut(){
            let forward=camera_basis::forward(self.yaw,0.);
            let right=camera_basis::right(forward);
            let mut direction=Vec3::ZERO;
            for (key,axis) in [(KeyCode::KeyW,forward),(KeyCode::KeyS,-forward),(KeyCode::KeyD,right),(KeyCode::KeyA,-right)]{
                if self.held.contains(&key){direction+=axis;}
            }
            if let Some(i)=self.inventory.as_ref(){session.player.set_carried_weight(i.inventory.mass(xray_game::inventory::Owner::Player),i.inventory.capacity());}
            session.advance_precise(elapsed.as_secs_f64(),PlayerInput{move_x:direction.x,move_z:direction.z,sprint:self.held.contains(&KeyCode::ShiftLeft)||self.held.contains(&KeyCode::ShiftRight),crouch:self.held.contains(&KeyCode::ControlLeft)||self.held.contains(&KeyCode::ControlRight),jump:std::mem::take(&mut self.jump)});
            self.eye=Vec3::from_array(session.player.eye());
            if let Some(e)=self.environment.as_mut(){
                let feet=session.player.feet;let grounded=session.player.grounded;
                e.advance_with_surface(dt,self.eye.to_array(),self.yaw,feet,grounded,||session.ground_material());
            }
            if let Some(live)=self.live.as_mut(){if let Some(i)=self.inventory.as_mut(){for (id,signal) in i.story.drain_npc_signals(){if !live.sim.queue_signal(id,&signal){eprintln!("XRAY_NPC_SIGNAL_SKIP: {id}: {signal}");}}live.sim.update_logic_at(dt,self.environment.as_ref().map(|e|e.seconds()),|k|i.story.has(k));}live.advance(dt,session.player.feet,&mut self.meshes,&self.queue,&self.device,self.skinning.as_ref(),&mut session.world);}
            if let Some(i)=self.inventory.as_mut(){i.campaign_tick(dt,session.player.feet,self.live.as_ref().map(|l|&l.sim));}
            if let Some(g)=self.grass.as_mut(){g.advance(dt,session,&mut self.meshes,&self.device,&self.queue,&self.material_layout,&self.sampler);}
            return;
        }
        let forward=self.forward();let right=camera_basis::right(forward);
        let mut move_dir=Vec3::ZERO;
        for (key,axis) in [(KeyCode::KeyW,forward),(KeyCode::KeyS,-forward),(KeyCode::KeyD,right),(KeyCode::KeyA,-right),(KeyCode::Space,Vec3::Y),(KeyCode::ControlLeft,-Vec3::Y)]{
            if self.held.contains(&key){move_dir+=axis;}
        }
        let speed=if self.held.contains(&KeyCode::ShiftLeft)||self.held.contains(&KeyCode::ShiftRight){80.}else{20.};
        self.eye+=move_dir.normalize_or_zero()*speed*dt;
    }
    fn inventory_key(&mut self,key:KeyCode){
        let Some(session)=self.player.as_ref() else{return;};
        let Some(view)=self.inventory.as_mut() else{return;};
        let result=match key{
            KeyCode::KeyF=>view.pick(session.player.feet),
            KeyCode::KeyG=>view.drop_last(session.player.feet),
            KeyCode::KeyI=>{view.print();return;},
            _=>return,
        };
        if let Some(u)=self.ui.as_mut(){let lang=u.panels.settings.language;let message=match &result{Ok(())=>if key==KeyCode::KeyF{lang.text("Item picked up","Предмет подобран")}else{lang.text("Item dropped","Предмет выброшен")},Err(_)=>lang.text("No available item","Нет доступного предмета")};u.notice(message.to_owned());}
        if let Err(e)=result{eprintln!("XRAY_INVENTORY: {e}");}
        view.refresh(&mut self.meshes,&self.queue);
    }
    fn interact(&mut self){
        let Some(session)=self.player.as_mut() else{return;};
        let feet=Vec3::from_array(session.player.feet);
        let Some(i)=self.doors.iter().enumerate().filter(|(_,d)|feet.distance_squared(Vec3::from_array(d.center()))<=6.25)
            .min_by(|(_,a),(_,b)|feet.distance_squared(Vec3::from_array(a.center())).total_cmp(&feet.distance_squared(Vec3::from_array(b.center())))).map(|(i,_)|i) else{return;};
        let door=&mut self.doors[i];
        if door.open&&(session.world.player_overlaps_box(&session.player,door.min,door.max)||session.world.npc_overlaps_box(door.min,door.max)){return;}
        let open=!door.open;
        if session.world.set_object_enabled(door.collider,!open){
            door.open=open;
            for &index in &door.meshes{if let Some(m)=self.meshes.get_mut(index){m.hidden=open;}}
            println!("XRAY_DOOR: id={}; open={open}",door.id);
        }
    }
    fn apply_door_visuals(&mut self){for door in &self.doors{for &index in &door.meshes{if let Some(m)=self.meshes.get_mut(index){m.hidden=door.open;}}}}
    fn draw(&mut self,window:&Window)->Result<(),wgpu::SurfaceError>{
        if !self.drawable{return Ok(());}
        let simulation_active=self.simulation_active();
        if !simulation_active{self.suspend_simulation();}
        let draw_start=Instant::now();
        let frame=self.surface.get_current_texture()?;
        let dt=self.visual_clock.sample(Instant::now(),simulation_active).as_secs_f32();
        // Both camera and visible/shadow body use the same presentation pose.
        // Game logic, collisions and saved positions keep the current fixed pose.
        let presentation=self.player.as_ref().map(Session::presentation_sample);
        if let (Some(sample),Some(v))=(presentation,self.live.as_mut().and_then(|l|l.player_visual.as_mut())){
            v.update(dt,sample.pose.feet,sample.motion,self.yaw,self.third_person,&mut self.meshes,&self.queue,&self.device,self.skinning.as_ref());
        }
        let presentation_eye=presentation.map_or(self.eye,|sample|Vec3::from_array(sample.pose.eye()));
        let dir=Vec3::new(self.yaw.sin()*self.pitch.cos(),self.pitch.sin(),self.yaw.cos()*self.pitch.cos());
        let aspect=self.config.width as f32/self.config.height as f32;
        let eye=self.center+dir*self.radius*self.zoom/aspect.min(1.0);
        let view_eye=if self.third_person {self.player.as_ref().map_or(presentation_eye,|p|camera_basis::chase_eye(presentation_eye,self.forward(),|a,b|p.world.interaction_clear(a.to_array(),b.to_array())))}else{presentation_eye};
        let vp=if self.free {
            camera_basis::perspective(view_eye,view_eye+self.forward(),70f32.to_radians(),aspect,if self.player.is_some(){0.06}else{0.2},(self.radius*8.).max(2000.))
        }else{
            camera_basis::perspective(eye,self.center,50f32.to_radians(),aspect,self.radius*0.01,self.radius*100.)
        };
        let mut camera_data=[0.0_f32;20];camera_data[..16].copy_from_slice(&vp.to_cols_array());
        camera_data[16]=self.config.width as f32;camera_data[17]=self.config.height as f32;
        self.queue.write_buffer(&self.camera,0,bytemuck::cast_slice(&camera_data));
        let mut sky_index=None;
        let mut sky_tint=[0.;3];let mut sky_blend=0.;let mut hemi_color=[0.;3];let mut sun_shafts=0.;
        let sky_forward=self.forward();
        let atmospheric=std::env::var("XRAY_ATMOSPHERE").as_deref()==Ok("1");
        let mut clear=if self.free{wgpu::Color{r:0.30,g:0.39,b:0.47,a:1.}}else{wgpu::Color{r:0.025,g:0.035,b:0.045,a:1.}};
        let camera_pos=if self.free{view_eye}else{eye};
        let mut env=[[0.30,0.39,0.47,0.55],[350.,2300.,0.,0.],[-0.4,-1.,-0.25,0.],[0.5,0.5,0.5,0.],[0.5,0.5,0.5,0.],[camera_pos.x,camera_pos.y,camera_pos.z,0.]];
        if let Some(e)=self.environment.as_mut(){
            e.set_observer(camera_pos.to_array());let s=e.sample();sky_tint=s.sky;sky_blend=s.blend;hemi_color=s.hemi;sun_shafts=s.sun_shafts;
            if self.free{sky_index=self.sky.as_ref().and_then(|sky|sky.prepare(&self.queue,s,sky_forward,aspect,self.wind_time,atmospheric));}
            // The authored sky color is a multiplier, so use a neutral sky base.
            clear=wgpu::Color{r:f64::from((s.sky[0]*0.32).clamp(0.,1.)),g:f64::from((s.sky[1]*0.42).clamp(0.,1.)),b:f64::from((s.sky[2]*0.55).clamp(0.,1.)),a:1.};
            let fog=s.fog.map(crate::world::display_to_linear);
            let [fog_start,fog_end]=crate::lighting::fog_range(s.fog_density,s.fog_distance);
            env=[[fog[0],fog[1],fog[2],s.fog_density],[fog_start,fog_end,s.rain,1.],
                 [s.direction[0],s.direction[1],s.direction[2],0.],[s.sun[0],s.sun[1],s.sun[2],0.],[s.ambient[0],s.ambient[1],s.ambient[2],0.],[camera_pos.x,camera_pos.y,camera_pos.z,0.]];
        }
        env[2][3]=self.wind_time;
        static VOLUME_HIGH:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        env[5][3]=if atmospheric{if *VOLUME_HIGH.get_or_init(||std::env::var("XRAY_VOLUME_HIGH").as_deref()==Ok("1")){2.}else{1.}}else{0.};
        let pair=sky_index.map(|(a,b,_,_)|(a,b));
        if pair!=self.env_pair{
            let views=pair.and_then(|(a,b)|self.sky.as_ref().and_then(|s|s.environment_views(a,b)));
            let (a,b)=views.as_ref().map_or((&self.env_fallback,&self.env_fallback),|(a,b)|(a,b));
            self.camera_group=make_camera_group(&self.device,&self.camera_layout,&self.camera,&self.atmosphere,&self.local_lights,a,b,&self.env_sampler,&self.brdf_lut,&self.probes);
            self.env_pair=pair;
        }
        self.wetness=approach_wetness(self.wetness,env[1][2],dt);
        env[3][3]=if pair.is_some(){1.}else{0.};env[4][3]=sky_blend;
        if std::env::var("XRAY_LIGHT_PROBES").as_deref()==Ok("1"){if let Some(e)=&self.environment{env[4][..3].copy_from_slice(&e.global_ambient());}}
        let mut data=[0f32;40];data[..24].copy_from_slice(bytemuck::cast_slice::<[f32;4],f32>(&env));
        data[24..28].copy_from_slice(&[sky_tint[0],sky_tint[1],sky_tint[2],if std::env::var("XRAY_WET_SURFACES").as_deref()==Ok("1")||std::env::var("XRAY_PUDDLES").as_deref()==Ok("1"){self.wetness}else{0.}]);
        data[28]=if std::env::var("XRAY_PBR").as_deref()==Ok("1"){1.}else{0.};
        data[29]=if std::env::var("XRAY_PUDDLES").as_deref()==Ok("1"){1.}else{0.};
        data[30]=if std::env::var("XRAY_WATER_SSR").as_deref()==Ok("1"){1.}else{0.};
        data[31]=if std::env::var("XRAY_WATER_REFRACTION").as_deref()==Ok("1"){1.}else{0.};
        data[32]=if std::env::var("XRAY_IBL").as_deref()==Ok("1"){1.}else{0.};
        data[33]=if std::env::var("XRAY_LIGHT_PROBES").as_deref()==Ok("1"){1.}else{0.};
        data[34]=if pair.is_some_and(|(a,b)|a==b){1.}else{0.};
        // Experimental fidelity paths preserve the previous baseline unless explicitly requested.
        static SHAFTS:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        static RETAIL_LIGHTING:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        data[35]=if *SHAFTS.get_or_init(||std::env::var("XRAY_SUN_SHAFTS").as_deref()==Ok("1")){sun_shafts}else{0.};
        data[36..39].copy_from_slice(&hemi_color);
        data[39]=if *RETAIL_LIGHTING.get_or_init(||std::env::var("XRAY_RETAIL_LIGHTING").as_deref()==Ok("1")){1.}else{0.};
        let probes=if data[33]>0.5{self.environment.as_ref().map_or([[[0f32;4];2];8],|e|e.ambient_probes(camera_pos.to_array()))}else{[[[0f32;4];2];8]};
        self.queue.write_buffer(&self.probes,0,bytemuck::cast_slice(&probes));
        self.queue.write_buffer(&self.atmosphere,0,bytemuck::cast_slice(&data));
        let lights=self.light_selection.update(&self.lights,camera_pos.to_array());
        self.queue.write_buffer(&self.local_lights,0,bytemuck::cast_slice(&lights));
        let frustum=visibility::Frustum::new(vp);
        static PORTAL_DIAGNOSTICS:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
        let portal_work=self.portal_enabled||*PORTAL_DIAGNOSTICS.get_or_init(||std::env::var("XRAY_PORTAL_DIAGNOSTICS").as_deref()==Ok("1"));
        let visibility_started=Instant::now();
        let sector=self.topology.as_ref().filter(|_|portal_work).and_then(|_|self.player.as_ref()).and_then(|s|s.world.camera_sector_near(camera_pos.to_array()));
        let reachable=self.topology.as_ref().filter(|_|portal_work).zip(sector).and_then(|(topology,sector)|{
            let seeds=topology.boundary_seeds(sector,|p|advanced_visibility::portal_near(p,camera_pos));
            topology.clipped(&seeds,|p|advanced_visibility::portal_window(p,vp,camera_pos))
        });
        self.portal_stats=(sector,reachable.as_ref().map_or(0,|v|v.iter().filter(|&&b|b).count()),self.topology.as_ref().map_or(0,|t|t.count()));
        let portal_ms=visibility_started.elapsed().as_secs_f64()*1000.;
        let sector_mask=if self.portal_enabled{reachable.as_deref()}else{None};
        let hom_started=Instant::now();let hom=advanced_visibility::HomFrame::new(vp,&self.hom);
        self.visibility_prep.rebuild(&self.meshes,&frustum,&hom,sector_mask,self.parallel_visibility);
        self.hom_stats=(hom.count(),self.visibility_prep.results.iter().filter(|d|d.hom_hidden).count(),portal_ms+hom_started.elapsed().as_secs_f64()*1000.);
        self.stream_stats=streaming::update(&mut self.meshes,&self.device,&self.queue,&self.material_layout,&self.sampler,&self.clamp_sampler,&self.visibility_prep.results,camera_pos,self.archive.as_mut(),&mut self.stream_scratch,self.stream_limits);
        let view=frame.texture.create_view(&Default::default());
        let mut enc=self.device.create_command_encoder(&Default::default());
        let timed=self.gpu_timer.as_mut().is_some_and(|timer|timer.begin(&self.device,&mut enc));
        let rain_count=self.rain.prepare(&self.queue,vp,camera_pos,self.wind_time,if self.player.is_some(){env[1][2]}else{0.});
        let mut submitted=(0usize,0u64,0u64);
        let eligible_triangles=self.meshes.iter().filter(|m|!m.hidden).map(|m|u64::from(m.count)/3).sum::<u64>();
        self.draw_list.rebuild(&self.meshes,&frustum,camera_pos,&self.visibility_prep.results);
        let inverse_vp=self.deferred.as_ref().map(|_|vp.inverse()).filter(|m|m.is_finite());
        let active_deferred=self.deferred.as_ref().filter(|_|inverse_vp.is_some());
        let hdr=active_deferred.and_then(|d|d.hdr_view());
        let scene_view=hdr.unwrap_or(&view);
        let schedule=if active_deferred.is_some(){&self.schedule}else{&self.forward_schedule};
        for &stage in schedule.world(){
            match stage{
                Pass::Shadows=>{
                    let sun=Vec3::new(env[2][0],env[2][1],env[2][2]);
                    let shadow_vp=self.shadow.prepare(&self.queue,camera_pos,sun,self.wind_time,self.player.is_some()&&env[3][0]+env[3][1]+env[3][2]>0.05);
                    let spot=self.shadow.prepare_spot(&self.queue,&lights,self.wind_time);
                    let rain_triangles=self.shadow.rain_pass(&self.queue,&mut enc,&self.meshes,camera_pos,self.wind_time,data[27]);
                    submitted.2=rain_triangles+self.shadow.draw(&mut enc,&self.meshes,shadow_vp,camera_pos)+self.shadow.draw_spot(&mut enc,&self.meshes,spot);
                }
                Pass::Geometry=>{
                    let d=active_deferred.expect("deferred geometry");
                    d.prepare(&self.queue,vp,inverse_vp.expect("validated inverse camera"));
                    let (draws,triangles)=d.geometry(&mut enc,&self.depth,&self.camera_group,&self.meshes,&self.draw_list);
                    submitted.0+=draws;submitted.1+=triangles;
                }
                Pass::Background=>{
                    let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("deferred background"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:scene_view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Clear(clear),store:wgpu::StoreOp::Store}})],depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&self.depth,depth_ops:Some(wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}),stencil_ops:None}),occlusion_query_set:None,timestamp_writes:None});
                    if let (Some(sky),Some(index))=(&self.sky,sky_index){sky.draw(index,&mut pass,hdr.is_some());}
                }
                Pass::Lighting=>active_deferred.expect("deferred lighting").resolve(&mut enc,scene_view,&self.camera_group,&self.shadow.group),
                Pass::Snapshot=>active_deferred.expect("snapshot").snapshot(&mut enc),
                Pass::ScreenEffects=>active_deferred.expect("screen effects").screen_effects(&mut enc,scene_view,&self.camera_group,&self.shadow.group),
                Pass::Compose=>{
                    let mut pass=enc.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("model preview"),
                        color_attachments:&[Some(wgpu::RenderPassColorAttachment{view:scene_view,resolve_target:None,ops:wgpu::Operations{load:if active_deferred.is_some(){wgpu::LoadOp::Load}else{wgpu::LoadOp::Clear(clear)},store:wgpu::StoreOp::Store}})],
                        depth_stencil_attachment:Some(wgpu::RenderPassDepthStencilAttachment{view:&self.depth,depth_ops:Some(wgpu::Operations{load:if active_deferred.is_some(){wgpu::LoadOp::Load}else{wgpu::LoadOp::Clear(1.)},store:wgpu::StoreOp::Discard}),stencil_ops:None}),
                        occlusion_query_set:None,timestamp_writes:None});
                    if active_deferred.is_none(){if let (Some(sky),Some(index))=(&self.sky,sky_index){sky.draw(index,&mut pass,false);}}
                    if active_deferred.is_none(){
                        pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,&self.camera_group,&[]);pass.set_bind_group(2,&self.shadow.group,&[]);
                        let (draws,triangles)=self.draw_list.opaque(&mut pass,&self.meshes);submitted.0+=draws;submitted.1+=triangles;
                    }
                    if self.draw_list.counts().1>0{
                        let pipelines=if hdr.is_some(){self.hdr_transparent.as_ref().expect("HDR transparent pipeline")}else{&self.transparent_pipeline};
                        let water=self.water_pipeline.as_deref().zip(active_deferred.and_then(|d|d.water_group()));
                        let (draws,triangles)=self.draw_list.transparent(&mut pass,&self.meshes,pipelines,water,&self.camera_group,&self.shadow.group);
                        submitted.0+=draws;submitted.1+=triangles;
                    }
                    self.rain.draw(rain_count,&mut pass,hdr.is_some());
                }
                Pass::Exposure|Pass::Bloom|Pass::BlurHorizontal|Pass::BlurVertical|Pass::Tone=>active_deferred.expect("HDR post").post_pass(stage,&mut enc,&self.queue,&view),
                Pass::Capture|Pass::Ui|Pass::Present=>unreachable!("presentation tail is recorded separately"),
            }
        }
        if timed{if let Some(timer)=self.gpu_timer.as_ref(){timer.end(&mut enc);}}
        self.submitted=submitted;
        self.perf_cull.0=eligible_triangles.saturating_sub(submitted.1);
        let capture=self.ui.as_mut().and_then(|u|u.capture_slot.take()).and_then(|slot|thumbnail::encode(&self.device,&mut enc,&frame.texture,&self.config).map(|b|(slot,b)));
        let mut commands=Vec::new();
        if let Some(mut ui)=self.ui.take(){commands=ui.frame(self,window,&view,&mut enc);self.ui=Some(ui);}
        if simulation_active!=self.simulation_active(){self.suspend_simulation();}
        commands.push(enc.finish());self.queue.submit(commands);
        if timed{if let Some(timer)=self.gpu_timer.as_mut(){timer.submitted();}}
        frame.present();
        if let Some((slot,capture))=capture{if let Some(b)=thumbnail::read(&self.device,capture){if let Some(u)=self.ui.as_mut(){u.store_thumbnail(slot,&b);}}}
        if let Some(mode)=self.pending_present.take(){if self.config.present_mode!=mode{self.config.present_mode=mode;self.surface.configure(&self.device,&self.config);}}
        self.perf_cull.1=draw_start.elapsed().as_secs_f64()*1000.;
        Ok(())
    }
}
pub fn run(scene:Scene)->Result<(),String>{run_mode(scene,false,None,None,Vec::new(),None,None,None,None)}
pub fn run_world(scene:Scene)->Result<(),String>{run_mode(scene,true,None,None,Vec::new(),None,None,None,None)}
pub fn play_world(scene:Scene,session:Session)->Result<(),String>{run_mode(scene,true,Some(session),None,Vec::new(),None,None,None,None)}
pub struct DoorPreview{pub id:u32,pub min:[f32;3],pub max:[f32;3],pub meshes:Vec<usize>,pub collider:xray_physics::ObjectCollider,pub open:bool}
impl DoorPreview{fn center(&self)->[f32;3]{std::array::from_fn(|i|(self.min[i]+self.max[i])*0.5)}}
struct Playback{frames:Vec<Vec<Vec<[f32;3]>>>,seconds:f32,elapsed:f32,last:Option<usize>}
pub fn run_animated(scene:Scene,frames:Vec<Vec<Vec<[f32;3]>>>,seconds:f32)->Result<(),String>{
    if frames.is_empty()||!seconds.is_finite()||seconds<=0.||frames.iter().any(|f|f.len()!=scene.meshes.len()||f.iter().zip(&scene.meshes).any(|(p,m)|p.len()!=m.vertices.len()||p.iter().flatten().any(|v|!v.is_finite()))){return Err("invalid animation frames".into());}
    run_mode(scene,false,None,Some(Playback{frames,seconds,elapsed:0.,last:None}),Vec::new(),None,None,None,None)
}
pub fn play_populated(scene:Scene,session:Session,doors:Vec<DoorPreview>)->Result<(),String>{run_mode(scene,true,Some(session),None,doors,None,None,None,None)}
pub fn play_alife(scene:Scene,session:Session,doors:Vec<DoorPreview>,live:live::LivePreview)->Result<(),String>{run_mode(scene,true,Some(session),None,doors,Some(live),None,None,None)}
pub fn play_inventory(scene:Scene,session:Session,view:inventory::InventoryView)->Result<(),String>{run_mode(scene,true,Some(session),None,Vec::new(),None,Some(view),None,None)}
pub fn play_environment(scene:Scene,session:Session,view:environment::EnvironmentView)->Result<(),String>{run_mode(scene,true,Some(session),None,Vec::new(),None,None,Some(view),None)}
pub fn play_session(scene:Scene,session:Session,doors:Vec<DoorPreview>,live:live::LivePreview,inventory:inventory::InventoryView,environment:environment::EnvironmentView,config:ui::UiConfig)->Result<(),String>{
    run_mode(scene,true,Some(session),None,doors,Some(live),Some(inventory),Some(environment),Some(config))
}
pub struct PreparedSession{
    pub scene:Scene,pub session:Session,pub doors:Vec<DoorPreview>,pub live:live::LivePreview,
    pub inventory:inventory::PreparedInventory,pub environment:environment::PreparedEnvironment,pub config:ui::UiConfig,
}
pub struct DeferredLoader{
    pub prepare:Arc<dyn Fn(u8,&mut dyn FnMut(f32,&str))->Result<PreparedSession,String>+Send+Sync>,
}
enum LoadMessage{Progress(f32,String),Ready(Result<PreparedSession,String>)}
struct PendingLoad{request:ui::StartRequest,receiver:std::sync::mpsc::Receiver<LoadMessage>}
#[cfg(test)]
#[test]fn prepared_session_can_cross_worker_boundary(){
    fn assert_send<T:Send>(){}
    assert_send::<PreparedSession>();
}
pub fn play_deferred(config:ui::UiConfig,loader:DeferredLoader)->Result<(),String>{
    run_mode_inner(Scene{impostors:Default::default(),impostor_meshes:Default::default(),archive:None,hom:Vec::new(),topology:None,mesh_sectors:Default::default(),lod:Default::default(),meshes:vec![],normal_maps:Default::default(),surface_properties:Default::default(),lights:Vec::new(),detail_maps:Default::default(),height_maps:Default::default()},false,None,None,vec![],None,None,None,Some(config),Some(loader))
}
fn run_mode(scene:Scene,free:bool,player:Option<Session>,animation:Option<Playback>,doors:Vec<DoorPreview>,live:Option<live::LivePreview>,inventory:Option<inventory::InventoryView>,environment:Option<environment::EnvironmentView>,ui_config:Option<ui::UiConfig>)->Result<(),String>{
    run_mode_inner(scene,free,player,animation,doors,live,inventory,environment,ui_config,None)
}
mod thumbnail;
fn apply_window_preferences(window:&Window,g:&xray_ui::preferences::Graphics){
    window.set_fullscreen(if g.fullscreen{Some(winit::window::Fullscreen::Borderless(None))}else{None});
    if !g.fullscreen{if let Some((w,h))=g.resolution.size(){let _=window.request_inner_size(winit::dpi::PhysicalSize::new(w,h));}}
}
fn apply_graphics(g:&xray_ui::preferences::Graphics){for (key,on) in g.environment(){std::env::set_var(key,if on{"1"}else{"0"});}}
fn run_mode_inner(scene:Scene,free:bool,player:Option<Session>,animation:Option<Playback>,doors:Vec<DoorPreview>,live:Option<live::LivePreview>,inventory:Option<inventory::InventoryView>,environment:Option<environment::EnvironmentView>,ui_config:Option<ui::UiConfig>,mut deferred:Option<DeferredLoader>)->Result<(),String>{
    let events=EventLoop::new().map_err(|e|e.to_string())?;
    let window=Arc::new(WindowBuilder::new().with_title(concat!("XRay-Rust ",env!("CARGO_PKG_VERSION")," | Scene preview")).with_inner_size(winit::dpi::LogicalSize::new(1024,720)).build(&events).map_err(|e|e.to_string())?);
    if let Some(p)=ui_config.as_ref().and_then(|c|xray_ui::preferences::read(&c.path).ok()){apply_graphics(&p.graphics);apply_window_preferences(&window,&p.graphics);}
    let mut state_slot=Some(pollster::block_on(State::new(window.clone(),scene,free,player,animation,doors,live,inventory,environment,ui_config))?);
    let mut first_frame=true;
    let mut title_time=Instant::now();
    let mut perf_time=Instant::now();
    let mut previous_frame:Option<Instant>=None;
    let mut frame_stats=crate::diagnostics::FrameStats::default();
    let mut performance_label=String::new();
    let fatal=Arc::new(std::sync::atomic::AtomicBool::new(false));
    let event_fatal=Arc::clone(&fatal);
    let mut pending:Option<PendingLoad>=None;
    window.request_redraw();
    // EventLoop::run owns its closure. Runtime fatal GPU errors are logged.
    let result=events.run(move |event,target|{
        if matches!(&event,Event::AboutToWait){
            if let Some(state)=state_slot.as_mut(){
                if state.player.is_none(){
                    if pending.is_none(){
                        if let Some(request)=state.ui.as_mut().and_then(|u|u.take_start()){
                            if let Some(loader)=deferred.as_ref(){
                                let prepare=Arc::clone(&loader.prepare);let difficulty=request.difficulty;
                                let (tx,receiver)=std::sync::mpsc::channel();
                                match std::thread::Builder::new().name("xray-session-loader".into()).stack_size(32*1024*1024).spawn(move||{
                                    let started=Instant::now();let mut last=started;let mut previous=String::from("startup");
                                    let result=prepare(difficulty,&mut |fraction,label|{
                                        let now=Instant::now();
                                        println!("XRAY_LOAD_STAGE: previous={previous}; stage_ms={}; total_ms={}; next={label}",now.duration_since(last).as_millis(),now.duration_since(started).as_millis());
                                        last=now;previous=label.to_owned();
                                        let _=tx.send(LoadMessage::Progress(fraction,label.to_owned()));
                                    });
                                    println!("XRAY_LOAD_CPU: success={}; last_stage={previous}; stage_ms={}; total_ms={}",result.is_ok(),last.elapsed().as_millis(),started.elapsed().as_millis());
                                    let _=tx.send(LoadMessage::Ready(result));
                                }){
                                    Ok(_)=>{pending=Some(PendingLoad{request,receiver});}
                                    Err(e)=>{if let Some(u)=state.ui.as_mut(){u.fail_start(e.to_string());}}
                                }
                            }else if let Some(u)=state.ui.as_mut(){u.fail_start("session loader unavailable".into());}
                        }
                    }
                    let mut ready=None;
                    if let Some(work)=pending.as_ref(){
                        for _ in 0..32{
                            match work.receiver.try_recv(){
                                Ok(LoadMessage::Progress(fraction,label))=>{
                                    println!("XRAY_LOADING: {:.0}%; {label}",fraction*100.);
                                    if let Some(u)=state.ui.as_mut(){u.set_loading(fraction,&label);}
                                },
                                Ok(LoadMessage::Ready(result))=>{ready=Some(result);break;}
                                Err(std::sync::mpsc::TryRecvError::Empty)=>break,
                                Err(std::sync::mpsc::TryRecvError::Disconnected)=>{ready=Some(Err("session loader worker stopped".into()));break;}
                            }
                        }
                    }
                    if let Some(prepared)=ready{
                        let request=pending.take().expect("pending session").request;
                        let mut report=|fraction:f32,label:&str|{
                            println!("XRAY_LOADING: {:.0}%; {label}",fraction*100.);
                            if let Some(u)=state.ui.as_mut(){u.set_loading(fraction,label);}
                            if let Err(e)=state.draw(&window){eprintln!("loading screen: {e:?}");}
                        };
                        match prepared{
                            Ok(prepared)=>{
                                report(0.96,"GPU resources");
                                let settings=state.ui.as_ref().map(|u|u.panels.settings.clone()).unwrap_or_default();
                                let graphics=state.ui.as_ref().map(|u|u.panels.graphics.clone()).unwrap_or_else(xray_ui::preferences::Graphics::from_environment);
                                if state.ui.as_ref().is_some_and(|u|u.has_preferences()){apply_graphics(&graphics);}
                                // Release the menu device, media workers and surface before creating the world renderer.
                                drop(state_slot.take());
                                let PreparedSession{scene,session,doors,live,inventory,environment,config}=prepared;
                                let gpu_started=Instant::now();
                                let inventory=inventory.activate();let environment=environment.activate();
                                match pollster::block_on(State::new(window.clone(),scene,true,Some(session),None,doors,Some(live),Some(inventory),Some(environment),Some(config))){
                                    Ok(mut world)=>{
                                        if let Some(mut u)=world.ui.take(){
                                            u.panels.settings=settings;u.panels.graphics=graphics;u.panels.difficulty=request.difficulty;
                                            u.panels.screen=xray_ui::panels::Screen::Game;
                                            if let Some(slot)=request.slot{if let Err(e)=u.load(&mut world,slot){u.panels.status=e;u.panels.screen=xray_ui::panels::Screen::Pause;}}
                                            world.ui=Some(u);
                                        }
                                        println!("XRAY_LOAD_GPU: total_ms={}",gpu_started.elapsed().as_millis());
                                        println!("XRAY_LOADING: 100%; session ready");
                                        state_slot=Some(world);deferred=None;first_frame=true;previous_frame=None;
                                    },
                                    Err(e)=>{eprintln!("world initialization: {e}");event_fatal.store(true,std::sync::atomic::Ordering::Relaxed);target.exit();return;}
                                }
                            },
                            Err(e)=>{if let Some(u)=state.ui.as_mut(){u.fail_start(e);}}
                        }
                    }
                }
            }
        }
        let Some(state)=state_slot.as_mut()else{return;};
        if state.free || state.animation.is_some() || state.ui.is_some() {
            match &event {
                Event::DeviceEvent{event:DeviceEvent::MouseMotion{delta},..} if state.looking&&state.simulation_active()=>{
                    let sensitivity=state.ui.as_ref().map_or(1.,|u|u.panels.settings.sensitivity);
                    state.yaw=(state.yaw+delta.0 as f32*0.003*sensitivity).rem_euclid(std::f32::consts::TAU);
                    state.pitch=(state.pitch+delta.1 as f32*0.003*sensitivity).clamp(-1.45,1.45);
                }
                Event::AboutToWait=>{
                    let tick_started=Instant::now();state.tick();state.tick_ms=tick_started.elapsed().as_secs_f64()*1000.;
                    if title_time.elapsed().as_secs_f32()>=0.25{
                        title_time=Instant::now();
                        if let (Some(i),Some(p))=(state.inventory.as_ref(),state.player.as_ref()){
                            window.set_title(&format!("{}{}",i.title(p.player.vitals.health(),p.player.vitals.stamina()),performance_label));
                        }else if let Some(e)=state.environment.as_ref(){window.set_title(&format!("{}{}",e.title(),performance_label));}
                    }
                    if state.drawable{window.request_redraw();}
                },
                _=>{}
            }
        }
        if let Event::WindowEvent{window_id,event}=event{
            if window_id!=window.id(){return;}
            if let Some(u)=state.ui.as_mut(){u.event(&window,&event);}
            match event{
                WindowEvent::CloseRequested=>target.exit(),
                WindowEvent::Resized(s)=>{
                    state.resize(s.width,s.height);
                    if !state.drawable{previous_frame=None;frame_stats.reset();perf_time=Instant::now();performance_label.clear();}
                    window.request_redraw();
                }
                WindowEvent::Focused(focused)=>{
                    state.focused=focused;
                    if !focused{
                        state.suspend_simulation();
                        previous_frame=None;frame_stats.reset();perf_time=Instant::now();performance_label.clear();
                        if let Some(u)=state.ui.as_mut(){u.panels.cancel_inventory_gesture();if !u.panels.paused(){u.panels.screen=xray_ui::panels::Screen::Pause;}}
                    }
                }
                WindowEvent::MouseInput{state:s,button:MouseButton::Right,..}=>{state.looking=s==ElementState::Pressed&&state.simulation_active();}
                WindowEvent::KeyboardInput{event,..}=>{
                    if let PhysicalKey::Code(k)=event.physical_key{
                        if event.state==ElementState::Pressed{
                            if k==KeyCode::Escape{
                                if let Some(u)=state.ui.as_mut(){if !event.repeat{u.panels.escape();state.suspend_simulation();}}else{target.exit();}
                            }else if state.ui.as_ref().is_some_and(|u|u.panels.paused()){
                                if !event.repeat{if let Some(u)=state.ui.as_mut(){let screen=u.panels.screen;if !u.wants_keyboard()&&((k==KeyCode::KeyI&&screen==xray_ui::panels::Screen::Inventory)||(k==KeyCode::KeyP&&screen==xray_ui::panels::Screen::Pda)){u.panels.escape();state.suspend_simulation();}}}
                            } 
                            else if state.free&&state.simulation_active(){
                                if matches!(k,KeyCode::KeyI|KeyCode::KeyP)&&!event.repeat{if let Some(u)=state.ui.as_mut(){u.panels.screen=if k==KeyCode::KeyP{xray_ui::panels::Screen::Pda}else{xray_ui::panels::Screen::Inventory};state.suspend_simulation();return;}}
                                if !event.repeat{if let Some(slot)=match k{KeyCode::F1=>Some(0),KeyCode::F2=>Some(1),KeyCode::F3=>Some(2),KeyCode::F4=>Some(3),_=>None}{if let (Some(u),Some(i),Some(p))=(state.ui.as_mut(),state.inventory.as_mut(),state.player.as_mut()){if u.quick_action(slot,p,i){i.refresh(&mut state.meshes,&state.queue);}state.held.clear();state.looking=false;state.jump=false;return;}}}
                                let fresh=state.held.insert(k);
                                if fresh && state.player.is_some(){
                                    if k==KeyCode::F6{state.third_person=!state.third_person;}
                                    if k==KeyCode::Space{state.jump=true;}
                                    if k==KeyCode::KeyE{state.interact();}
                                    if let Some(e)=state.environment.as_mut(){
                                        if k==KeyCode::KeyT{e.skip_hour();}
                                        if k==KeyCode::KeyJ||k==KeyCode::KeyK{e.action(k==KeyCode::KeyK,(state.eye+Vec3::new(0.,0.,-2.)).to_array());}
                                    }
                                    if matches!(k,KeyCode::KeyF|KeyCode::KeyG|KeyCode::KeyI){state.inventory_key(k);}
                                    if k==KeyCode::KeyR{if let Some(s)=state.player.as_mut(){s.reset();state.eye=Vec3::from_array(s.player.eye());}}
                                }
                            }
                            else if !state.free&&state.simulation_active(){state.key(k);window.request_redraw();}
                        }else{state.held.remove(&k);}
                    }
                }
                WindowEvent::RedrawRequested=>match state.draw(&window){
                    Ok(())=>{
                        if state.ui.as_ref().is_some_and(|u|u.quit){target.exit();}
                        if first_frame && state.drawable { eprintln!("XRAY_RENDER: first frame presented"); first_frame=false; }
                        let active=state.simulation_active();
                        let now=Instant::now();
                        if active{
                            if let Some(last)=previous_frame.replace(now){frame_stats.record(now.duration_since(last).as_secs_f64());}
                            if now.duration_since(perf_time).as_secs_f64()>=5.{
                                if let Some(r)=frame_stats.report(){
                                    let (visible,triangles,shadow_triangles)=state.submitted;
                                    if let Some(l)=state.live.as_ref(){println!("XRAY_NPC_VISIBILITY: online={}; allocated_slots={}; visible_slots={}",l.sim.agents.iter().filter(|a|a.online).count(),l.visuals.len(),l.visuals.iter().filter(|a|state.meshes.get(a.first).is_some_and(|m|!m.hidden)).count());}

                                    println!("XRAY_PERF: frames={}; fps={:.1}; average_ms={:.2}; max_ms={:.2}; submitted_meshes={visible}; submitted_triangles={triangles}; shadow_triangles={shadow_triangles}; resolution={}x{}",r.frames,r.fps,r.average_ms,r.max_ms,state.config.width,state.config.height);
                                    println!("XRAY_STREAM: resident={}; resident_bytes={}; uploaded_bytes={}; evicted={}; archive_loaded={}; archive_failed={}; pressure_evicted={}; staged_bytes={}; promotions={}",state.stream_stats.resident,state.stream_stats.bytes,state.stream_stats.uploaded,state.stream_stats.evicted,state.stream_stats.archive_loaded,state.stream_stats.archive_failed,state.stream_stats.pressure_evicted,state.stream_stats.staged_bytes,state.stream_stats.promotions);
                                    println!("XRAY_STREAM_QUEUE: reserved={}; prepared={}; jobs={}; slices={}; abandoned={}; worker_failed={}",state.stream_stats.reserved_bytes,state.stream_stats.prepared_bytes,state.stream_stats.pending_jobs,state.stream_stats.upload_slices,state.stream_stats.abandoned,state.stream_stats.worker_failed);report_cache(&state.scene_cache);
                                    let memory=state.stream_stats.memory();
                                    println!("XRAY_STREAM_MEMORY: retained_cpu={}; additional_prepared_cpu={}; known_cpu_bytes={}; resident_gpu={}; pending_gpu={}; known_gpu_bytes={}; residency_limit={}",memory.retained_cpu,memory.prepared_cpu,memory.cpu_bytes(),memory.resident_gpu,memory.pending_gpu,memory.gpu_bytes(),state.stream_limits.resident);
                                    println!("XRAY_VISIBILITY_PREP: jobs={}; parallel={}",state.visibility_prep.results.len(),state.visibility_prep.parallel);
                                    if let Some(timer)=state.gpu_timer.as_ref(){println!("XRAY_GPU_TIME: samples={}; last_scene_ms={:?}; mean_scene_ms={:?}",timer.samples(),timer.last_ms(),timer.mean_ms());}
                                    println!("XRAY_HOM_RUNTIME: candidates={}; hidden_batches={}; cpu_visibility_ms={:.2}",state.hom_stats.0,state.hom_stats.1,state.hom_stats.2);
                                    println!("XRAY_PORTAL_RUNTIME: enabled={}; sector={:?}; reachable={}/{}",state.portal_enabled,state.portal_stats.0,state.portal_stats.1,state.portal_stats.2);
                                    println!("XRAY_CPU_TIME: tick_ms={:.2}; draw_present_ms={:.2}; visibility_ms={:.2}",state.tick_ms,state.perf_cull.1,state.hom_stats.2);
                                    let clock=state.frame_clock.stats();let visual=state.visual_clock.stats();
                                    println!("XRAY_FRAME_CLOCK: samples={}; clamped={}; discarded_ms={:.3}; regressions={}; visual_clamped={}; visual_discarded_ms={:.3}",clock.samples,clock.clamped_samples,clock.dropped.as_secs_f64()*1000.,clock.regressions,visual.clamped_samples,visual.dropped.as_secs_f64()*1000.);
                                    if let Some(session)=state.player.as_ref(){
                                        let timing=session.timing_stats();
                                        println!("XRAY_FIXED_CLOCK: batches={}; steps={}; discarded_ms={:.3}; phase={:.6}",timing.batches,timing.total_steps,timing.dropped_seconds*1000.,timing.interpolation);
                                        let motion=session.player.motion_sample();let support=session.player.support_stats();
                                        println!("XRAY_CHARACTER_MOTION: horizontal_speed={:.3}; vertical_speed={:.3}; grounded={}; support_rays={}; support_cache_hits={}; presentation_offset={:.6}",motion.horizontal_speed(),motion.velocity[1],motion.grounded,support.rays,support.cache_hits,Vec3::from_array(session.presentation_pose().feet).distance(Vec3::from_array(session.player.feet)));
                                    }
                                    if let Some(inventory)=state.inventory.as_ref(){
                                        let events=inventory.event_queue_stats();
                                        println!("XRAY_LIFECYCLE_QUEUE: pending={}; high_water={}; accepted={}; dequeued={}; rejected={}; discarded={}",events.pending,events.high_water,events.accepted,events.delivered,events.rejected,events.discarded);
                                    }
                                    println!("XRAY_CULL: draw_calls={visible}; excluded_triangles_cull_and_lod={}; cpu_draw_present_ms={:.2}",state.perf_cull.0,state.perf_cull.1);
                                    let (opaque,transparent,ranges)=state.draw_list.counts();
                                    println!("XRAY_DRAW_LIST: opaque_meshes={opaque}; transparent_meshes={transparent}; ranges={ranges}; merged_ranges={}",state.draw_list.merged);
                                    performance_label=format!(" | {:.0} FPS",r.fps);
                                }
                                frame_stats.reset();perf_time=now;
                            }
                        }else{previous_frame=None;frame_stats.reset();perf_time=now;performance_label.clear();}
                    },
                    Err(wgpu::SurfaceError::Lost|wgpu::SurfaceError::Outdated)=>{eprintln!("XRAY_GPU_SURFACE: reconfiguring lost or outdated surface");let s=window.inner_size();state.resize(s.width,s.height);window.request_redraw();}
                    Err(wgpu::SurfaceError::Timeout)=>eprintln!("surface timeout"),
                    Err(wgpu::SurfaceError::OutOfMemory)=>{state.release_optional_gpu_resources();eprintln!("XRAY_GPU_FATAL: surface out of memory; exiting safely (device recreation unavailable)");event_fatal.store(true,std::sync::atomic::Ordering::Relaxed);target.exit();}
                },_=>{}
            }
        }
    });
    result.map_err(|e|e.to_string())?;
    if fatal.load(std::sync::atomic::Ordering::Relaxed){return Err("GPU out of memory".into());}
    Ok(())
}
