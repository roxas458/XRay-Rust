//! Optional bounded base-color texture residency for static opaque world batches.
//! Retain a coarse texture, stage original decoded pixels, and replace the
//! active bind group only when promoting/demoting. No disk IO on the draw path.
use super::{GpuMesh,Vec3,visibility::Frustum};
use crate::Texture;
use std::{sync::Arc,time::{Instant,Duration}};
const STAGING:usize=16*1024*1024;
const RESIDENT:usize=8*1024*1024;
const PER_FRAME:usize=1024*1024;
const NEAR:f32=80.;
const FAR:f32=120.;
const GRACE:Duration=Duration::from_secs(3);
#[derive(Default)]pub(super) struct Stats{pub resident:usize,pub bytes:usize,pub uploaded:usize,pub evicted:usize,pub archive_loaded:usize,pub archive_failed:usize}
pub(super) struct Entry{source:Option<Texture>,archive_path:Option<String>,size:[u32;2],bytes:usize,failed:bool,coarse:Arc<wgpu::Texture>,clamped:bool,high:bool,last_needed:Instant}
impl Entry{
    pub fn new(source:Texture,archive_path:Option<String>,coarse:Arc<wgpu::Texture>,clamped:bool)->Self{
        let size=[source.width,source.height];let bytes=cost(&source);let source=if archive_path.is_some(){None}else{Some(source)};
        Self{source,archive_path,size,bytes,failed:false,coarse,clamped,high:false,last_needed:Instant::now()}
    }
    fn cost(&self)->usize{self.bytes}
}
fn cost(t:&Texture)->usize{t.rgba.len().saturating_add(crate::mip::cost(t.width,t.height))}
pub(super) fn stage(t:Texture,used:&mut usize)->(Texture,Option<Texture>){
    if t.validate().is_err()||t.width.max(t.height)<=64||cost(&t)>PER_FRAME||t.rgba.len()>STAGING.saturating_sub(*used){return (t,None);}
    let Ok(low)=crate::world::shrink_ref(&t,64)else{return (t,None);};
    *used+=t.rgba.len();(low,Some(t))
}
fn distance(m:&GpuMesh,eye:Vec3)->f32{(m.bounds.center.distance(eye)-m.bounds.radius).max(0.)}
fn fits(cost:usize,used:usize,cap:usize)->bool{cost<=cap.saturating_sub(used)}
fn upload(device:&wgpu::Device,queue:&wgpu::Queue,t:&Texture)->Option<Arc<wgpu::Texture>>{
    let mips=crate::mip::chain(t).ok()?;
    let texture=Arc::new(device.create_texture(&wgpu::TextureDescriptor{label:Some("streamed diffuse"),size:wgpu::Extent3d{width:t.width,height:t.height,depth_or_array_layers:1},mip_level_count:1+mips.len() as u32,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]}));
    for (i,t) in std::iter::once(t).chain(mips.iter()).enumerate(){
        queue.write_texture(wgpu::ImageCopyTexture{texture:&texture,mip_level:i as u32,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},&t.rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(t.width*4),rows_per_image:Some(t.height)},wgpu::Extent3d{width:t.width,height:t.height,depth_or_array_layers:1});
    }
    Some(texture)
}
fn bind(m:&mut GpuMesh,texture:Arc<wgpu::Texture>,device:&wgpu::Device,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler){
    let view=texture.create_view(&Default::default());
    let normal=m._normal.create_view(&Default::default());let detail=m._detail.create_view(&Default::default());let height=m._height.create_view(&Default::default());
    m.material=device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("streamed material"),layout,entries:&[
        wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},
        wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(sampler)},
        wgpu::BindGroupEntry{binding:2,resource:m._params.as_entire_binding()},
        wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(&normal)},
        wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&detail)},
        wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::TextureView(&height)}]});
    m._texture=texture;
}
pub(super) fn update(meshes:&mut [GpuMesh],device:&wgpu::Device,queue:&wgpu::Queue,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler,clamp:&wgpu::Sampler,frustum:&Frustum,sector_mask:Option<&[bool]>,eye:Vec3,mut archive:Option<&mut crate::archive::Client>)->Stats{
    let now=Instant::now();let mut stats=Stats::default();let mut candidates=Vec::new();
    for (i,m) in meshes.iter_mut().enumerate(){
        let Some(mut entry)=m.stream.take()else{continue;};
        let dist=distance(m,eye);let visible=!m.hidden&&(m.dynamic||frustum.visible(m.bounds))&&(m.dynamic||crate::portal::batch_visible(&m.sectors,sector_mask));
        let needed=visible&&dist<=if entry.high{FAR}else{NEAR};
        if needed{entry.last_needed=now;}
        if entry.high&&!needed&&now.duration_since(entry.last_needed)>=GRACE{
            bind(m,entry.coarse.clone(),device,layout,if entry.clamped{clamp}else{sampler});
            entry.high=false;stats.evicted+=1;
        }
        if entry.high{stats.resident+=1;stats.bytes+=entry.cost();}
        else if needed&&!entry.failed{candidates.push((dist,i));}
        m.stream=Some(entry);
    }
    if let Some(response)=archive.as_mut().and_then(|a|a.poll()){
        if let Some(m)=meshes.get_mut(response.mesh){
            let needed=!m.hidden&&(m.dynamic||frustum.visible(m.bounds))&&(m.dynamic||crate::portal::batch_visible(&m.sectors,sector_mask))&&distance(m,eye)<=NEAR;
            if let Some(mut entry)=m.stream.take(){
                match response.texture{
                    Ok(t) if [t.width,t.height]==entry.size&&cost(&t)==entry.bytes=>{
                        if !entry.high&&needed&&fits(entry.bytes,stats.bytes,RESIDENT)&&fits(entry.bytes,stats.uploaded,PER_FRAME){
                            if let Some(texture)=upload(device,queue,&t){bind(m,texture,device,layout,if entry.clamped{clamp}else{sampler});entry.high=true;stats.resident+=1;stats.bytes+=entry.bytes;stats.uploaded+=entry.bytes;stats.archive_loaded+=1;}
                        }
                    }
                    _=>{entry.failed=true;stats.archive_failed+=1;eprintln!("XRAY_ARCHIVE_STREAM: decode or size mismatch for mesh {}",response.mesh);}
                }
                m.stream=Some(entry);
            }
        }
    }
    candidates.sort_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_,i) in candidates{
        let m=&mut meshes[i];let Some(mut entry)=m.stream.take()else{continue;};let cost=entry.cost();
        if !entry.high&&!entry.failed&&fits(cost,stats.bytes,RESIDENT)&&fits(cost,stats.uploaded,PER_FRAME){
            if let Some(source)=&entry.source{
                if let Some(texture)=upload(device,queue,source){
                    bind(m,texture,device,layout,if entry.clamped{clamp}else{sampler});entry.high=true;
                    stats.resident+=1;stats.bytes+=cost;stats.uploaded+=cost;
                }
            }else if let (Some(path),Some(client))=(&entry.archive_path,archive.as_mut()){
                if client.closed(){entry.failed=true;}else if client.ready(){client.submit(crate::archive::Request{mesh:i,path:path.clone(),side:entry.size[0].max(entry.size[1])});}
            }
        }
        m.stream=Some(entry);
    }
    stats
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn staging_caps_and_preserves_original(){
        let t=Texture{width:128,height:128,rgba:vec![7;128*128*4]};let mut used=0;
        let (low,source)=stage(t,&mut used);assert_eq!((low.width,low.height),(64,64));assert_eq!(used,65536);assert_eq!(source.unwrap().rgba[0],7);
        let t=Texture{width:128,height:128,rgba:vec![9;128*128*4]};let mut used=STAGING;
        let (full,source)=stage(t,&mut used);assert!(source.is_none());assert_eq!(full.width,128);
    }
    #[test]fn residency_and_upload_caps(){assert!(fits(128,RESIDENT-128,RESIDENT));assert!(!fits(129,RESIDENT-128,RESIDENT));assert!(!fits(PER_FRAME+1,0,PER_FRAME));}
}
