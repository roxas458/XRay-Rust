//! Optional bounded base-color texture residency for static opaque world batches.
//! Retain a coarse texture, stage original decoded pixels, and replace the
//! active bind group only when promoting/demoting. No disk IO on the draw path.
use super::{GpuMesh,Vec3,visibility::Frustum};
use crate::Texture;
use std::{sync::Arc,time::{Instant,Duration},hash::{Hash,Hasher}};
const STAGING:usize=16*1024*1024;
const RESIDENT:usize=8*1024*1024;
const PER_FRAME:usize=1024*1024;
const NEAR:f32=80.;
const FAR:f32=120.;
const GRACE:Duration=Duration::from_secs(3);
const PROMOTIONS:usize=4;
#[derive(Default)]pub(super) struct Stats{pub resident:usize,pub bytes:usize,pub uploaded:usize,pub evicted:usize,pub archive_loaded:usize,pub archive_failed:usize,pub pressure_evicted:usize,pub staged_bytes:usize,pub promotions:usize}
#[derive(Default)]pub(super) struct Scratch{candidates:Vec<(f32,usize)>,victims:Vec<(Instant,usize,usize)>}
pub(super) struct Entry{source:Option<Texture>,archive_path:Option<String>,size:[u32;2],bytes:usize,fingerprint:Option<u64>,failed:bool,coarse:Arc<wgpu::Texture>,clamped:bool,high:bool,last_needed:Instant}
impl Entry{
    pub fn new(source:Texture,archive_path:Option<String>,coarse:Arc<wgpu::Texture>,clamped:bool)->Self{
        let size=[source.width,source.height];let bytes=cost(&source);let fingerprint=archive_path.as_ref().map(|_|fingerprint(&source));let source=if archive_path.is_some(){None}else{Some(source)};
        Self{source,archive_path,size,bytes,fingerprint,failed:false,coarse,clamped,high:false,last_needed:Instant::now()}
    }
    fn cost(&self)->usize{self.bytes}
}
/// Session-local content check: an archive response must match the exact
/// prepared diffuse image, not just its dimensions. Not a security hash.
fn fingerprint(t:&Texture)->u64{
    let mut h=std::collections::hash_map::DefaultHasher::new();
    t.width.hash(&mut h);t.height.hash(&mut h);t.rgba.hash(&mut h);h.finish()
}
fn cost(t:&Texture)->usize{t.rgba.len().saturating_add(crate::mip::cost(t.width,t.height))}
pub(super) fn stage(t:Texture,used:&mut usize,archived:bool)->(Texture,Option<Texture>){
    if t.validate().is_err()||t.width.max(t.height)<=64||cost(&t)>PER_FRAME||!archived&&t.rgba.len()>STAGING.saturating_sub(*used){return (t,None);}
    let Ok(low)=crate::world::shrink_ref(&t,64)else{return (t,None);};
    if !archived{*used+=t.rgba.len();}(low,Some(t))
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
fn needed(m:&GpuMesh,high:bool,frustum:&Frustum,sector_mask:Option<&[bool]>,dist:f32)->bool{
    !m.hidden&&(m.dynamic||frustum.visible(m.bounds))&&(m.dynamic||crate::portal::batch_visible(&m.sectors,sector_mask))&&dist<=if high{FAR}else{NEAR}
}
/// Only reclaim already invisible/out-of-range residents. Do not evict a
/// needed texture to promote another or partially evict for impossible work.
fn room_possible(bytes:usize,used:usize,reclaimable:usize)->bool{
    fits(bytes,used.saturating_sub(reclaimable),RESIDENT)
}
fn make_room(meshes:&mut [GpuMesh],victims:&mut Vec<(Instant,usize,usize)>,reclaimable:&mut usize,bytes:usize,stats:&mut Stats,device:&wgpu::Device,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler,clamp:&wgpu::Sampler)->bool{
    if !room_possible(bytes,stats.bytes,*reclaimable){return false;}
    while !fits(bytes,stats.bytes,RESIDENT){
        let Some((_,i,n))=victims.pop()else{return false;};
        *reclaimable=reclaimable.saturating_sub(n);
        let m=&mut meshes[i];let Some(mut entry)=m.stream.take()else{continue;};
        if entry.high{
            bind(m,entry.coarse.clone(),device,layout,if entry.clamped{clamp}else{sampler});
            entry.high=false;stats.evicted+=1;stats.pressure_evicted+=1;
            stats.resident=stats.resident.saturating_sub(1);stats.bytes=stats.bytes.saturating_sub(entry.cost());
        }
        m.stream=Some(entry);
    }
    true
}
pub(super) fn update(meshes:&mut [GpuMesh],device:&wgpu::Device,queue:&wgpu::Queue,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler,clamp:&wgpu::Sampler,frustum:&Frustum,sector_mask:Option<&[bool]>,eye:Vec3,mut archive:Option<&mut crate::archive::Client>,scratch:&mut Scratch)->Stats{
    let now=Instant::now();let mut stats=Stats::default();
    let Scratch{candidates,victims}=scratch;candidates.clear();victims.clear();let mut reclaimable=0usize;
    for (i,m) in meshes.iter_mut().enumerate(){
        let Some(mut entry)=m.stream.take()else{continue;};
        stats.staged_bytes+=entry.source.as_ref().map_or(0,|t|t.rgba.len());
        let dist=distance(m,eye);let wanted=needed(m,entry.high,frustum,sector_mask,dist);
        if wanted{entry.last_needed=now;}
        if entry.high&&!wanted&&now.duration_since(entry.last_needed)>=GRACE{
            bind(m,entry.coarse.clone(),device,layout,if entry.clamped{clamp}else{sampler});
            entry.high=false;stats.evicted+=1;
        }
        if entry.high{
            stats.resident+=1;stats.bytes+=entry.cost();
            if !wanted{victims.push((entry.last_needed,i,entry.cost()));reclaimable+=entry.cost();}
        }else if wanted&&!entry.failed{candidates.push((dist,i));}
        m.stream=Some(entry);
    }
    // Oldest unused entry first; stable mesh-index tie break.
    victims.sort_by(|a,b|b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    if let Some(response)=archive.as_mut().and_then(|a|a.poll()){
        let i=response.mesh;
        if let Some(m)=meshes.get(i){
            if let Some(entry)=m.stream.as_ref(){
                let bytes=entry.bytes;
                let wanted=needed(m,false,frustum,sector_mask,distance(m,eye))&&!entry.high&&!entry.failed;
                let valid=response.texture.as_ref().is_ok_and(|t|t.validate().is_ok()&&[t.width,t.height]==entry.size&&cost(t)==bytes&&entry.fingerprint==Some(fingerprint(t)));
                if !valid{
                    if let Some(entry)=meshes[i].stream.as_mut(){entry.failed=true;}
                    stats.archive_failed+=1;eprintln!("XRAY_ARCHIVE_STREAM: invalid or changed texture for mesh {i}; keeping coarse texture");
                }else if wanted&&fits(bytes,stats.uploaded,PER_FRAME)&&make_room(meshes,victims,&mut reclaimable,bytes,&mut stats,device,layout,sampler,clamp){
                    if let Ok(t)=response.texture{
                        let m=&mut meshes[i];let mut entry=m.stream.take().expect("validated stream entry");
                        if let Some(texture)=upload(device,queue,&t){
                            bind(m,texture,device,layout,if entry.clamped{clamp}else{sampler});entry.high=true;
                            stats.resident+=1;stats.bytes+=bytes;stats.uploaded+=bytes;stats.archive_loaded+=1;stats.promotions+=1;
                        }else{entry.failed=true;stats.archive_failed+=1;}
                        m.stream=Some(entry);
                    }
                }
            }
        }
    }
    candidates.sort_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for &(_,i) in candidates.iter(){
        if stats.promotions>=PROMOTIONS{break;}
        let Some(entry)=meshes[i].stream.as_ref()else{continue;};
        let bytes=entry.cost();
        if entry.high||entry.failed||!fits(bytes,stats.uploaded,PER_FRAME)||!room_possible(bytes,stats.bytes,reclaimable){continue;}
        if entry.source.is_some(){
            if !make_room(meshes,victims,&mut reclaimable,bytes,&mut stats,device,layout,sampler,clamp){continue;}
            let m=&mut meshes[i];let mut entry=m.stream.take().expect("validated stream entry");
            if let Some(texture)=entry.source.as_ref().and_then(|source|upload(device,queue,source)){
                bind(m,texture,device,layout,if entry.clamped{clamp}else{sampler});entry.high=true;
                stats.resident+=1;stats.bytes+=bytes;stats.uploaded+=bytes;stats.promotions+=1;
            }else{entry.failed=true;}
            m.stream=Some(entry);
        }else if let (Some(path),Some(client))=(&entry.archive_path,archive.as_mut()){
            if client.closed(){if let Some(e)=meshes[i].stream.as_mut(){e.failed=true;}}
            else if client.ready(){client.submit(crate::archive::Request{mesh:i,path:path.clone(),side:entry.size[0].max(entry.size[1])});}
        }
    }
    stats
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn staging_caps_and_preserves_original(){
        let t=Texture{width:128,height:128,rgba:vec![7;128*128*4]};let mut used=0;
        let (low,source)=stage(t,&mut used,false);assert_eq!((low.width,low.height),(64,64));assert_eq!(used,65536);assert_eq!(source.unwrap().rgba[0],7);
        let t=Texture{width:128,height:128,rgba:vec![9;128*128*4]};let mut used=STAGING;
        let (full,source)=stage(t,&mut used,false);assert!(source.is_none());assert_eq!(full.width,128);
    }
    #[test]fn archive_staging_does_not_charge_retained_ram(){
        let t=Texture{width:128,height:128,rgba:vec![7;128*128*4]};let mut used=STAGING;
        let (low,source)=stage(t,&mut used,true);
        assert_eq!(low.width,64);assert!(source.is_some());assert_eq!(used,STAGING);
    }
    #[test]fn pressure_reclaims_only_if_enough(){
        assert!(!room_possible(200,RESIDENT,199));assert!(room_possible(200,RESIDENT,200));
        assert!(!room_possible(RESIDENT+1,0,0));
    }
    #[test]fn same_dimensions_different_pixels_are_not_the_same_source(){
        let a=Texture::white();let mut b=Texture::white();b.rgba[0]=1;
        assert_ne!(fingerprint(&a),fingerprint(&b));
    }
    #[test]fn residency_and_upload_caps(){assert!(fits(128,RESIDENT-128,RESIDENT));assert!(!fits(129,RESIDENT-128,RESIDENT));assert!(!fits(PER_FRAME+1,0,PER_FRAME));}
}
