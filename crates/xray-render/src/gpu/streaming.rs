//! Bounded level-texture residency with async CPU preparation and incremental
//! GPU row uploads. The coarse binding remains active until every mip row
//! has been queued. No disk IO or mip generation during camera rendering.
use super::{GpuMesh,Vec3,visibility_prep::Decision};
use crate::{Texture,texture_prepare::{MipPolicy,TextureKey,PreparedTexture,UploadCursor}};
use std::{sync::Arc,time::{Instant,Duration}};
const MIB:usize=1024*1024;
const NEAR:f32=80.;
const FAR:f32=120.;
const GRACE:Duration=Duration::from_secs(3);
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct Limits{pub staging:usize,pub resident:usize,pub upload:usize,pub image:usize}
impl Default for Limits{fn default()->Self{Self::from_units(16,8,1024)}}
impl Limits{
    fn from_units(staging:usize,resident:usize,upload_kib:usize)->Self{
        let resident=resident.clamp(4,64)*MIB;
        Self{staging:staging.clamp(4,64)*MIB,resident,upload:upload_kib.clamp(256,4096)*1024,image:resident.min(8*MIB)}
    }
    pub fn from_env()->Self{
        let read=|k,default|std::env::var(k).ok().and_then(|v|v.parse::<usize>().ok()).unwrap_or(default);
        Self::from_units(read("XRAY_STREAM_STAGING_MIB",16),read("XRAY_STREAM_RESIDENT_MIB",8),read("XRAY_STREAM_UPLOAD_KIB",1024))
    }
}
#[derive(Default)]pub(super) struct Stats{
    pub resident:usize,pub bytes:usize,pub uploaded:usize,pub evicted:usize,pub archive_loaded:usize,pub archive_failed:usize,pub pressure_evicted:usize,pub staged_bytes:usize,pub promotions:usize,
    pub reserved_bytes:usize,pub prepared_bytes:usize,pub pending_jobs:usize,pub upload_slices:usize,pub abandoned:usize,pub worker_failed:usize,
}
impl Stats{
    pub fn memory(&self)->crate::diagnostics::StreamingMemory{crate::diagnostics::StreamingMemory{retained_cpu:self.staged_bytes,prepared_cpu:self.prepared_bytes,resident_gpu:self.bytes,pending_gpu:self.reserved_bytes}}
}
#[derive(Default)]pub(super) struct Scratch{
    candidates:Vec<(f32,usize)>,victims:Vec<(Instant,usize,usize)>,
    requested:Option<(usize,u64)>,upload:Option<PendingUpload>,
}
pub(super) struct Entry{
    source:Option<Arc<Texture>>,archive_path:Option<String>,key:TextureKey,bytes:usize,failed:bool,
    coarse:Arc<wgpu::Texture>,coarse_material:Arc<wgpu::BindGroup>,clamped:bool,high:bool,last_needed:Instant,
}
impl Entry{
    pub fn new(source:Texture,archive_path:Option<String>,coarse:Arc<wgpu::Texture>,coarse_material:Arc<wgpu::BindGroup>,clamped:bool)->Self{
        let bytes=cost(&source);let key=TextureKey::new(&source,MipPolicy::Color);
        let source=if archive_path.is_some(){None}else{Some(Arc::new(source))};
        Self{source,archive_path,key,bytes,failed:false,coarse,coarse_material,clamped,high:false,last_needed:Instant::now()}
    }
    fn cost(&self)->usize{self.bytes}
    fn demote(&mut self,m:&mut GpuMesh){m._texture=self.coarse.clone();m.material=self.coarse_material.clone();self.high=false;}
}
fn cost(t:&Texture)->usize{t.rgba.len().saturating_add(crate::mip::cost(t.width,t.height))}
pub(super) fn stage(t:Texture,used:&mut usize,archived:bool,limits:Limits)->(Texture,Option<Texture>){
    if t.validate().is_err()||t.width.max(t.height)<=64||cost(&t)>limits.image||t.width as usize*4>limits.upload||!archived&&t.rgba.len()>limits.staging.saturating_sub(*used){return (t,None);}
    let Ok(low)=crate::world::shrink_ref(&t,64)else{return (t,None);};
    if !archived{*used+=t.rgba.len();}(low,Some(t))
}
fn distance(m:&GpuMesh,eye:Vec3)->f32{(m.bounds.center.distance(eye)-m.bounds.radius).max(0.)}
fn fits(cost:usize,used:usize,cap:usize)->bool{used<=cap&&cost<=cap-used}
fn room_possible(bytes:usize,used:usize,reclaimable:usize,cap:usize)->bool{fits(bytes,used.saturating_sub(reclaimable),cap)}
struct PendingUpload{mesh:usize,prepared:PreparedTexture,texture:Arc<wgpu::Texture>,cursor:UploadCursor,archive:bool}
impl PendingUpload{
    fn new(device:&wgpu::Device,mesh:usize,prepared:PreparedTexture,archive:bool)->Self{
        let key=prepared.key();
        let texture=Arc::new(device.create_texture(&wgpu::TextureDescriptor{label:Some("pending streamed diffuse"),size:wgpu::Extent3d{width:key.width,height:key.height,depth_or_array_layers:1},mip_level_count:prepared.level_count(),sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8UnormSrgb,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]}));
        Self{mesh,prepared,texture,cursor:Default::default(),archive}
    }
    fn advance(&mut self,queue:&wgpu::Queue,limits:Limits,stats:&mut Stats)->bool{
        while let Some(s)=self.cursor.next(&self.prepared,limits.upload.saturating_sub(stats.uploaded)){
            let t=self.prepared.level(s.level).expect("prepared level");
            queue.write_texture(wgpu::ImageCopyTexture{texture:&self.texture,mip_level:s.level,origin:wgpu::Origin3d{x:0,y:s.row,z:0},aspect:wgpu::TextureAspect::All},
                &t.rgba[s.offset..s.offset+s.bytes],wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(t.width*4),rows_per_image:Some(s.rows)},
                wgpu::Extent3d{width:t.width,height:s.rows,depth_or_array_layers:1});
            stats.uploaded+=s.bytes;stats.upload_slices+=1;
        }
        self.cursor.complete(&self.prepared)
    }
}
fn bind(m:&mut GpuMesh,texture:Arc<wgpu::Texture>,device:&wgpu::Device,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler){
    let view=texture.create_view(&Default::default());
    let normal=m._normal.create_view(&Default::default());let detail=m._detail.create_view(&Default::default());let height=m._height.create_view(&Default::default());
    m.material=Arc::new(device.create_bind_group(&wgpu::BindGroupDescriptor{label:Some("streamed material"),layout,entries:&[
        wgpu::BindGroupEntry{binding:0,resource:wgpu::BindingResource::TextureView(&view)},
        wgpu::BindGroupEntry{binding:1,resource:wgpu::BindingResource::Sampler(sampler)},
        wgpu::BindGroupEntry{binding:2,resource:m._params.as_entire_binding()},
        wgpu::BindGroupEntry{binding:3,resource:wgpu::BindingResource::TextureView(&normal)},
        wgpu::BindGroupEntry{binding:4,resource:wgpu::BindingResource::TextureView(&detail)},
        wgpu::BindGroupEntry{binding:5,resource:wgpu::BindingResource::TextureView(&height)}]}));
    m._texture=texture;
}

fn needed(visible:&[Decision],mesh:usize,high:bool,dist:f32)->bool{
    visible.get(mesh).is_some_and(|d|d.coarse)&&dist<=if high{FAR}else{NEAR}
}
/// Reclaim only already invisible/out-of-range residents. An allocation is
/// reserved at its full final size before uploading even its first row.
fn make_room(meshes:&mut [GpuMesh],victims:&mut Vec<(Instant,usize,usize)>,reclaimable:&mut usize,bytes:usize,stats:&mut Stats,limits:Limits)->bool{
    if !room_possible(bytes,stats.bytes,*reclaimable,limits.resident){return false;}
    while !fits(bytes,stats.bytes,limits.resident){
        let Some((_,i,n))=victims.pop()else{return false;};
        *reclaimable=reclaimable.saturating_sub(n);
        let m=&mut meshes[i];let Some(mut entry)=m.stream.take()else{continue;};
        if entry.high{
            entry.demote(m);stats.evicted+=1;stats.pressure_evicted+=1;
            stats.resident=stats.resident.saturating_sub(1);stats.bytes=stats.bytes.saturating_sub(entry.cost());
        }
        m.stream=Some(entry);
    }
    true
}
pub(super) fn release_high(meshes:&mut [GpuMesh],scratch:&mut Scratch)->usize{
    // Caller closes the scene worker before discarding its outstanding ID.
    scratch.requested=None;
    let mut bytes=scratch.upload.take().map_or(0,|p|p.prepared.bytes());
    for m in meshes{if let Some(mut entry)=m.stream.take(){if entry.high{bytes=bytes.saturating_add(entry.cost());entry.demote(m);}m.stream=Some(entry);}}
    bytes
}
pub(super) fn update(meshes:&mut [GpuMesh],device:&wgpu::Device,queue:&wgpu::Queue,layout:&wgpu::BindGroupLayout,sampler:&wgpu::Sampler,clamp:&wgpu::Sampler,visible:&[Decision],eye:Vec3,mut archive:Option<&mut crate::archive::Client>,scratch:&mut Scratch,limits:Limits)->Stats{
    let now=Instant::now();let mut stats=Stats::default();
    let Scratch{candidates,victims,requested,upload}=scratch;candidates.clear();victims.clear();let mut reclaimable=0usize;
    for (i,m) in meshes.iter_mut().enumerate(){
        let Some(mut entry)=m.stream.take()else{continue;};
        stats.staged_bytes=stats.staged_bytes.saturating_add(entry.source.as_ref().map_or(0,|t|t.rgba.len()));
        let dist=distance(m,eye);let wanted=needed(visible,i,entry.high,dist);
        if wanted{entry.last_needed=now;}
        if entry.high&&!wanted&&now.duration_since(entry.last_needed)>=GRACE{entry.demote(m);stats.evicted+=1;}
        if entry.high{
            stats.resident+=1;stats.bytes=stats.bytes.saturating_add(entry.cost());
            if !wanted{victims.push((entry.last_needed,i,entry.cost()));reclaimable=reclaimable.saturating_add(entry.cost());}
        }else if wanted&&!entry.failed{candidates.push((dist,i));}
        m.stream=Some(entry);
    }
    victims.sort_unstable_by(|a,b|b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    if let Some(response)=archive.as_mut().and_then(|a|a.poll()){
        let i=response.mesh;
        let expected=*requested==Some((i,response.id));
        if expected{*requested=None;}
        if expected&&upload.is_none(){
            if let Some(m)=meshes.get(i){
                if let Some(entry)=m.stream.as_ref(){
                    let bytes=entry.bytes;
                    let wanted=needed(visible,i,false,distance(m,eye))&&!entry.high&&!entry.failed;
                    let valid=response.prepared.as_ref().is_ok_and(|t|t.key()==entry.key&&t.bytes()==bytes);
                    if !valid{
                        if let Some(entry)=meshes[i].stream.as_mut(){entry.failed=true;}
                        stats.worker_failed+=1;if response.archive{stats.archive_failed+=1;}
                        eprintln!("XRAY_TEXTURE_PREPARE: invalid, changed or failed texture for mesh {i}; keeping coarse binding");
                    }else if wanted&&make_room(meshes,victims,&mut reclaimable,bytes,&mut stats,limits){
                        if let Ok(prepared)=response.prepared{*upload=Some(PendingUpload::new(device,i,prepared,response.archive));}
                    }else{stats.abandoned+=1;}
                }
            }
        }else{stats.abandoned+=1;}
    }
    if archive.as_ref().is_some_and(|a|a.closed()){
        if let Some((i,_))=requested.take(){if let Some(e)=meshes.get_mut(i).and_then(|m|m.stream.as_mut()){e.failed=true;}stats.worker_failed+=1;}
    }
    if let Some(mut pending)=upload.take(){
        let i=pending.mesh;
        let eligible=meshes.get(i).is_some_and(|m|m.stream.as_ref().is_some_and(|e|!e.high&&!e.failed&&e.key==pending.prepared.key()&&needed(visible,i,true,distance(m,eye))));
        if eligible&&make_room(meshes,victims,&mut reclaimable,pending.prepared.bytes(),&mut stats,limits){
            if pending.advance(queue,limits,&mut stats){
                let m=&mut meshes[i];let mut entry=m.stream.take().expect("validated stream entry");
                bind(m,pending.texture,device,layout,if entry.clamped{clamp}else{sampler});
                entry.high=true;entry.last_needed=now;stats.resident+=1;stats.bytes=stats.bytes.saturating_add(entry.cost());stats.promotions+=1;
                if pending.archive{stats.archive_loaded+=1;}m.stream=Some(entry);
            }else{
                stats.reserved_bytes=pending.prepared.bytes();stats.prepared_bytes=pending.prepared.bytes().saturating_sub(meshes[i].stream.as_ref().and_then(|e|e.source.as_ref()).filter(|source|pending.prepared.shares_base(source)).map_or(0,|_|pending.prepared.base_bytes()));*upload=Some(pending);
            }
        }else{stats.abandoned+=1;}
    }
    // One prepared payload or one queued worker job, never both. Dispatch
    // preparation only when the full allocation could fit by evicting
    // invisible victims. Upload progress has a separate per-frame cap.
    if upload.is_none()&&requested.is_none(){
        if let Some(client)=archive.as_mut(){
            candidates.sort_unstable_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for &(_,i) in candidates.iter(){
                let Some(entry)=meshes[i].stream.as_ref()else{continue;};
                let bytes=entry.cost();
                if entry.high||entry.failed||!room_possible(bytes,stats.bytes,reclaimable,limits.resident){continue;}
                if client.closed(){
                    if let Some(e)=meshes[i].stream.as_mut(){e.failed=true;}stats.worker_failed+=1;continue;
                }
                if !client.ready(){break;}
                let id=if let Some(source)=&entry.source{client.submit_memory(i,source.clone(),bytes)}
                    else if let Some(path)=&entry.archive_path{client.submit(crate::archive::Request{mesh:i,path:path.clone(),side:entry.key.width.max(entry.key.height)},bytes)}
                    else{None};
                if let Some(id)=id{*requested=Some((i,id));break;}
            }
        }
    }
    stats.pending_jobs=usize::from(requested.is_some());
    stats
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn staging_caps_and_preserves_original(){
        let limits=Limits::default();let t=Texture{width:128,height:128,rgba:vec![7;128*128*4]};let mut used=0;
        let (low,source)=stage(t,&mut used,false,limits);assert_eq!((low.width,low.height),(64,64));assert_eq!(used,65536);assert_eq!(source.unwrap().rgba[0],7);
        let t=Texture{width:128,height:128,rgba:vec![9;128*128*4]};let mut used=limits.staging;
        let (full,source)=stage(t,&mut used,false,limits);assert!(source.is_none());assert_eq!(full.width,128);
    }
    #[test]fn archive_staging_does_not_charge_retained_ram(){
        let limits=Limits::default();let t=Texture{width:128,height:128,rgba:vec![7;128*128*4]};let mut used=limits.staging;
        let (low,source)=stage(t,&mut used,true,limits);
        assert_eq!(low.width,64);assert!(source.is_some());assert_eq!(used,limits.staging);
    }
    #[test]fn pressure_reclaims_only_if_enough(){
        let cap=Limits::default().resident;
        assert!(!room_possible(200,cap,199,cap));assert!(room_possible(200,cap,200,cap));
        assert!(!room_possible(cap+1,0,0,cap));
    }
    #[test]fn larger_image_can_be_staged_for_incremental_upload(){
        let l=Limits::from_units(16,8,256);let t=Texture{width:1024,height:1024,rgba:vec![7;1024*1024*4]};let bytes=cost(&t);let mut used=0;
        assert!(bytes>l.upload&&bytes<=l.image);assert!(stage(t,&mut used,false,l).1.is_some());
    }
    #[test]fn limits_are_bounded_and_image_never_exceeds_residency(){
        let l=Limits::from_units(0,0,usize::MAX);assert_eq!(l.staging,4*MIB);assert_eq!(l.resident,4*MIB);assert_eq!(l.upload,4*MIB);assert_eq!(l.image,l.resident);
        let l=Limits::from_units(usize::MAX,usize::MAX,0);assert_eq!(l.resident,64*MIB);assert_eq!(l.image,8*MIB);assert_eq!(l.upload,256*1024);
    }
    #[test]fn over_budget_even_zero_allocation_is_rejected(){assert!(!fits(0,101,100));assert!(fits(0,100,100));assert!(!fits(usize::MAX,1,usize::MAX));}
    #[test]fn pending_reservation_requires_full_capacity(){assert!(!room_possible(40,90,20,100));assert!(room_possible(40,90,30,100));}
    #[test]fn residency_and_upload_caps(){let l=Limits::default();assert!(fits(128,l.resident-128,l.resident));assert!(!fits(129,l.resident-128,l.resident));assert!(!fits(l.upload+1,0,l.upload));}
}
