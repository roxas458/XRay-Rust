//! Small moving vegetation cache. Static mesh indices never change.
use super::{GpuMesh,Vec3};
use crate::{Mesh,Vertex,DrawMode};
const EXTRA_MIP_BUDGET:usize=4*1024*1024;
const BASE_CACHE_BUDGET:usize=24*1024*1024;
const REGION_GEOMETRY_BUDGET:usize=32*1024*1024;
const POOL_BUDGET:u64=16*1024*1024;
const POOL_ENTRIES:usize=128;
#[derive(Default)]
struct BufferPool{free:Vec<wgpu::Buffer>,bytes:u64,hits:u64,misses:u64}
impl BufferPool{
    fn take(&mut self,device:&wgpu::Device,queue:&wgpu::Queue,data:&[u8],usage:wgpu::BufferUsages)->wgpu::Buffer{
        let size=data.len() as u64;
        debug_assert_eq!(size%wgpu::COPY_BUFFER_ALIGNMENT,0);
        let usage=usage|wgpu::BufferUsages::COPY_DST;
        if let Some(i)=self.free.iter().enumerate().filter(|(_,b)|b.usage()==usage&&reusable(b.size(),size)).min_by_key(|(_,b)|b.size()).map(|(i,_)|i){
            let b=self.free.swap_remove(i);self.bytes-=b.size();self.hits=self.hits.saturating_add(1);queue.write_buffer(&b,0,data);return b;
        }
        self.misses=self.misses.saturating_add(1);
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("grass pooled geometry"),contents:data,usage})
    }
    fn recycle(&mut self,b:wgpu::Buffer){
        if !b.usage().contains(wgpu::BufferUsages::COPY_DST)||b.size()>POOL_BUDGET{return;}
        while self.free.len()>=POOL_ENTRIES||b.size()>POOL_BUDGET.saturating_sub(self.bytes){
            let Some(old)=self.free.pop()else{return;};self.bytes-=old.size();
        }
        self.bytes+=b.size();self.free.push(b);
    }
}
fn reusable(cap:u64,need:u64)->bool{need>0&&cap>=need&&cap<=need.saturating_mul(2)}
use std::hash::{Hash,Hasher};
type TextureKey=(String,DrawMode,u32,u32,u64);
fn texture_key(m:&Mesh)->TextureKey{
    let t=&m.material.texture;let mut hasher=std::collections::hash_map::DefaultHasher::new();t.rgba.hash(&mut hasher);
    (m.material.name.clone(),m.material.mode,t.width,t.height,hasher.finish())
}
struct Cached{texture:Arc<wgpu::Texture>,base:usize,mips:usize}
use xray_physics::Session;
use wgpu::util::DeviceExt;
use std::{collections::BTreeMap,sync::Arc};
type Builder=Box<dyn FnMut(&Session)->Result<Vec<Mesh>,String>+Send>;
pub struct GrassStream{build:Builder,distance:f32,last:Option<[f32;3]>,cooldown:f32,first:usize,textures:BTreeMap<TextureKey,Cached>,flat:Option<Arc<wgpu::Texture>>,pool:BufferPool}
impl GrassStream{
    pub fn new(distance:f32,build:Builder)->Self{Self{build,distance,last:None,cooldown:0.,first:0,textures:BTreeMap::new(),flat:None,pool:Default::default()}}
    pub(super) fn release_idle(&mut self)->u64{let bytes=self.pool.bytes;self.pool.free.clear();self.pool.bytes=0;self.textures.retain(|_,v|Arc::strong_count(&v.texture)>1);bytes}
    pub(super) fn set_first(&mut self,first:usize){self.first=first;}
    pub(super) fn advance(&mut self,dt:f32,session:&Session,meshes:&mut Vec<GpuMesh>,device:&wgpu::Device,queue:&wgpu::Queue,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler){
        if !dt.is_finite()||dt<0.||!self.distance.is_finite()||self.distance<=0.{return;}
        self.cooldown=(self.cooldown-dt).max(0.);
        let feet=session.player.feet;if feet.iter().any(|v|!v.is_finite()){return;}
        if self.cooldown>0.||self.last.is_some_and(|p|!needs_refresh(p,feet,self.distance)){return;}
        self.cooldown=0.75;
        let started=std::time::Instant::now();
        let data=match (self.build)(session){Ok(m)=>m,Err(e)=>{eprintln!("XRAY_GRASS: {e}");self.cooldown=5.;return;}};
        if self.first>meshes.len()||self.first.saturating_add(data.len())>4096{self.cooldown=5.;return;}
        // Validate the complete replacement before allocating GPU resources.
        // Keep the previous grass region on a failed rebuild.
        if data.iter().any(|m|m.validate().is_err()||m.material.texture.width>device.limits().max_texture_dimension_2d||m.material.texture.height>device.limits().max_texture_dimension_2d){self.cooldown=5.;return;}
        // Gate the whole region before GPU allocations. Old and newly
        // required cached base images count against the same budget.
        let geometry=data.iter().fold(0usize,|sum,m|sum.saturating_add(m.vertices.len().saturating_mul(std::mem::size_of::<Vertex>())).saturating_add(m.indices.len().saturating_mul(4)));
        if geometry>REGION_GEOMETRY_BUDGET{self.cooldown=5.;return;}
        let keys=data.iter().map(texture_key).collect::<Vec<_>>();
        let mut new_keys=std::collections::BTreeSet::new();
        let base_used=self.textures.values().map(|t|t.base).sum::<usize>();
        let extra=data.iter().zip(&keys).filter(|(_,key)|!self.textures.contains_key(*key)&&new_keys.insert((**key).clone())).fold(0usize,|sum,(m,_)|sum.saturating_add(m.material.texture.rgba.len()));
        if extra>BASE_CACHE_BUDGET.saturating_sub(base_used){eprintln!("XRAY_GRASS: texture residency budget; retaining previous region");self.cooldown=5.;return;}
        let flat=self.flat.get_or_insert_with(||Arc::new(super::upload_normal(device,queue,&crate::normal::flat()))).clone();
        let normal_view=flat.create_view(&Default::default());
        let mut next=Vec::with_capacity(data.len());
        let mut triangles=0usize;
        let mut mip_bytes=self.textures.values().map(|v|v.mips).sum::<usize>();
        let use_mips=std::env::var("XRAY_CUTOUT_MIPS").as_deref()!=Ok("0");
        for (m,key) in data.into_iter().zip(keys){
            let name=m.material.name;let mode=m.material.mode;let t=m.material.texture;
            let extent=wgpu::Extent3d{width:t.width,height:t.height,depth_or_array_layers:1};
            let cached=self.textures.entry(key).or_insert_with(||{
                let mips=if use_mips{crate::mip::vegetation_chain_budgeted(&t,mode,EXTRA_MIP_BUDGET.saturating_sub(mip_bytes)).unwrap_or_default()}else{Vec::new()};
                let t_gpu=Arc::new(device.create_texture(&wgpu::TextureDescriptor{label:Some(&name),size:extent,mip_level_count:1+mips.len() as u32,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]}));
                queue.write_texture(wgpu::ImageCopyTexture{texture:&t_gpu,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&t.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(t.width*4),rows_per_image:Some(t.height)},extent);
                let mut extra=0usize;
                for (i,mip) in mips.iter().enumerate(){
                    let size=wgpu::Extent3d{width:mip.width,height:mip.height,depth_or_array_layers:1};
                    queue.write_texture(wgpu::ImageCopyTexture{texture:&t_gpu,mip_level:i as u32+1,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&mip.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(mip.width*4),rows_per_image:Some(mip.height)},size);
                    extra+=mip.rgba.len();
                }
                mip_bytes+=extra;
                Cached{texture:t_gpu,base:t.rgba.len(),mips:extra}
            });
            let texture=cached.texture.clone();
            let view=texture.create_view(&Default::default());
            let mut values=mode.params(true);values[3]=1.;
            let params=device.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("grass parameters"),contents:bytemuck::cast_slice(&[values,[0.0_f32;4],[0.0,1.0,0.0,0.0]]),usage:wgpu::BufferUsages::UNIFORM});
            let material=Arc::new(device.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout,entries:&[
                wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},
                wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(sampler)},
                wgpu::BindGroupEntry{binding:2,resource:params.as_entire_binding()},wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(&normal_view)},wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&normal_view)},wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::TextureView(&normal_view)}]}));
            let center=m.vertices.iter().fold(Vec3::ZERO,|a,v|a+Vec3::from_array(v.position))/m.vertices.len() as f32;
            let vertices=self.pool.take(device,queue,bytemuck::cast_slice::<Vertex,u8>(&m.vertices),wgpu::BufferUsages::VERTEX);
            let mut index_data=m.indices;
            let spatial=if super::visibility::enabled(){super::visibility::partition(&m.vertices,&mut index_data)}else{Vec::new()};
            let indices=self.pool.take(device,queue,bytemuck::cast_slice(&index_data),wgpu::BufferUsages::INDEX);
            triangles+=index_data.len()/3;
            let bounds=super::visibility::Bounds::from_vertices(&m.vertices);
            next.push(GpuMesh{base_vertices:Vec::new(),hidden:false,actor_shadow_only:false,vertices,indices,count:index_data.len() as u32,material,_texture:texture,_normal:flat.clone(),_detail:flat.clone(),_height:flat.clone(),_params:params,transparent:mode.transparent(),material_plan:crate::material_runtime::MaterialPlan::new(mode,false),center,bounds,dynamic:false,spatial,lod:Vec::new(),sectors:Vec::new(),stream:None,impostor:None,facet_cache:std::cell::Cell::new(None)});
        }
        for old in meshes.drain(self.first..){self.pool.recycle(old.vertices);self.pool.recycle(old.indices);}
        meshes.extend(next);self.last=Some(feet);
        println!("XRAY_GRASS_POOL: cached_buffers={}; cached_bytes={}; hits={}; misses={}",self.pool.free.len(),self.pool.bytes,self.pool.hits,self.pool.misses);
        self.textures.retain(|_,v|Arc::strong_count(&v.texture)>1);
        let mip_bytes=self.textures.values().map(|v|v.mips).sum::<usize>();
        let base_bytes=self.textures.values().map(|v|v.base).sum::<usize>();
        println!("XRAY_GRASS: batches={}; triangles={triangles}; resident_textures={}; mip_bytes={mip_bytes}; base_bytes={base_bytes}; geometry_bytes={geometry}; rebuild_ms={:.1}",meshes.len()-self.first,self.textures.len(),started.elapsed().as_secs_f64()*1000.);
    }
}
fn needs_refresh(a:[f32;3],b:[f32;3],d:f32)->bool{(a[0]-b[0]).powi(2)+(a[2]-b[2]).powi(2)>=d*d}
#[cfg(test)]
mod tests{use super::*;
#[test]fn texture_cache_key_distinguishes_payload_and_mode(){
    let mut scene=crate::Scene::demo();let m=&mut scene.meshes[0];let a=texture_key(m);
    m.material.texture.rgba[0]^=1;assert_ne!(a,texture_key(m));
    let b=texture_key(m);m.material.mode=DrawMode::Cutout(96);assert_ne!(b,texture_key(m));
}
#[test]fn buffer_reuse_bounds(){assert!(reusable(128,64));assert!(!reusable(129,64));assert!(!reusable(63,64));assert!(!reusable(0,0));}
#[test]fn moving_cache(){assert!(!needs_refresh([0.;3],[11.,100.,0.],12.));assert!(needs_refresh([0.;3],[12.,0.,0.],12.));}}
