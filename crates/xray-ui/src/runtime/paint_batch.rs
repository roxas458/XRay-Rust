//! CPU-side preparation for independent egui UI surfaces.
//! Coordinates remain in logical points; the GPU backend performs HiDPI
//! conversion. Batches preserve painter order (including alpha blending).
use egui::{Pos2,Rect,Vec2};
#[cfg(any(feature="native-gpu",test))]
use egui::TextureId;
use egui::epaint::{ClippedPrimitive,Primitive,Vertex};
#[cfg(any(feature="native-gpu",test))]
use std::collections::BTreeMap;

const MAX_PRIMITIVES:usize=16_384;
const MAX_VERTICES:usize=1_000_000;
const MAX_INDICES:usize=3_000_000;
const MAX_BATCH_VERTICES:usize=65_536;
#[cfg(any(feature="native-gpu",test))]
const MAX_TEXTURES:usize=4096;
#[cfg(any(feature="native-gpu",test))]
const MAX_TEXTURE_SIDE:usize=8192;

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Viewport{size:[u32;2],pixels_per_point:f32}
impl Viewport{
    pub fn new(size:[u32;2],pixels_per_point:f32)->Result<Self,&'static str>{
        if size.iter().any(|&v|v==0||v>32768)||!pixels_per_point.is_finite()||!(0.25..=8.).contains(&pixels_per_point){
            return Err("invalid UI framebuffer dimensions or scale");
        }
        Ok(Self{size,pixels_per_point})
    }
    pub fn size(self)->[u32;2]{self.size}
    pub fn pixels_per_point(self)->f32{self.pixels_per_point}
    pub fn logical_rect(self)->Rect{
        Rect::from_min_size(Pos2::ZERO,Vec2::new(self.size[0] as f32/self.pixels_per_point,self.size[1] as f32/self.pixels_per_point))
    }
    fn clip(self,clip:Rect)->Result<Option<Rect>,&'static str>{
        if [clip.min.x,clip.min.y,clip.max.x,clip.max.y].iter().any(|v|v.is_nan()){return Err("invalid UI clip");}
        let clip=clip.intersect(self.logical_rect());
        if clip.width()<=0.||clip.height()<=0.{return Ok(None);}
        // Match the native renderer's rounded physical scissor and skip cuts
        // smaller than a physical pixel.
        let p=self.pixels_per_point;
        if (clip.max.x*p).round()<=(clip.min.x*p).round()||(clip.max.y*p).round()<=(clip.min.y*p).round(){return Ok(None);}
        Ok(Some(clip))
    }
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct BatchStats{
    pub primitives:usize,pub batches:usize,pub culled:usize,pub vertices:usize,pub indices:usize,
}
impl BatchStats{
    pub fn vertex_bytes(self)->usize{self.vertices.saturating_mul(std::mem::size_of::<Vertex>())}
    pub fn index_bytes(self)->usize{self.indices.saturating_mul(std::mem::size_of::<u32>())}
}
pub struct Batches{pub(crate) jobs:Vec<ClippedPrimitive>,pub stats:BatchStats}
impl Batches{
    pub fn jobs(&self)->&[ClippedPrimitive]{&self.jobs}
}
/// Merge only adjacent meshes with the same texture and clip rectangle.
/// Empty and fully clipped meshes are omitted. Custom GPU callbacks must be
/// handled in a separate pass and are not accepted by this independent UI.
pub fn prepare(viewport:Viewport,input:Vec<ClippedPrimitive>)->Result<Batches,&'static str>{
    if input.len()>MAX_PRIMITIVES{return Err("too many UI primitives");}
    let mut stats=BatchStats{primitives:input.len(),..Default::default()};
    let mut jobs:Vec<ClippedPrimitive>=Vec::with_capacity(input.len());
    let mut total_vertices=0usize;
    let mut total_indices=0usize;
    for job in input{
        let Primitive::Mesh(mesh)=job.primitive else{return Err("custom paint callback is not supported");};
        total_vertices=total_vertices.checked_add(mesh.vertices.len()).ok_or("UI vertex count overflow")?;
        total_indices=total_indices.checked_add(mesh.indices.len()).ok_or("UI index count overflow")?;
        if total_vertices>MAX_VERTICES||total_indices>MAX_INDICES{return Err("UI geometry budget exceeded");}
        if mesh.indices.len()%3!=0||!mesh.is_valid(){return Err("invalid UI triangle indices");}
        if mesh.vertices.iter().any(|v|[v.pos.x,v.pos.y,v.uv.x,v.uv.y].iter().any(|n|!n.is_finite()||n.abs()>1.0e8)){
            return Err("invalid UI vertex");
        }
        let Some(clip)=viewport.clip(job.clip_rect)? else{stats.culled+=1;continue;};
        if mesh.indices.is_empty(){stats.culled+=1;continue;}
        stats.vertices+=mesh.vertices.len();stats.indices+=mesh.indices.len();
        if let Some(last)=jobs.last_mut(){
            if last.clip_rect==clip{
                if let Primitive::Mesh(previous)=&mut last.primitive{
                    if previous.texture_id==mesh.texture_id&&previous.vertices.len()+mesh.vertices.len()<=MAX_BATCH_VERTICES{
                        previous.append(mesh);continue;
                    }
                }
            }
        }
        jobs.push(ClippedPrimitive{clip_rect:clip,primitive:Primitive::Mesh(mesh)});
    }
    stats.batches=jobs.len();
    Ok(Batches{jobs,stats})
}

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct TextureStats{pub resident_textures:usize,pub resident_bytes:usize,pub upload_count:usize,pub upload_bytes:usize}
/// Tracks both the font atlas and authored image textures. Validate the entire
/// ordered delta before any uploads so a rejected partial update cannot
/// invalidate the previously resident texture state.
#[cfg(any(feature="native-gpu",test))]
#[derive(Clone)]
pub(crate) struct TextureLedger{sizes:BTreeMap<TextureId,[usize;2]>,bytes:usize,budget:usize,upload_budget:usize,max_side:usize}
#[cfg(any(feature="native-gpu",test))]
impl TextureLedger{
    pub(crate) fn new(budget:usize,upload_budget:usize,max_side:u32)->Self{
        Self{sizes:BTreeMap::new(),bytes:0,budget,upload_budget,max_side:(max_side as usize).min(MAX_TEXTURE_SIDE)}
    }
    fn bytes(size:[usize;2])->Option<usize>{size[0].checked_mul(size[1])?.checked_mul(4)}
    pub(crate) fn staged(&self,delta:&egui::TexturesDelta)->Result<(Self,TextureStats),&'static str>{
        if delta.set.len()>MAX_TEXTURES||delta.free.len()>MAX_TEXTURES{return Err("UI texture delta count exceeded");}
        let mut next=self.clone();
        let mut stats=TextureStats::default();
        for (id,update) in &delta.set{
            if !matches!(id,TextureId::Managed(_)){return Err("external UI texture is not supported");}
            let size=update.image.size();
            if size.iter().any(|&v|v==0||v>next.max_side){return Err("invalid UI texture dimensions");}
            let pixels=match &update.image{
                egui::epaint::ImageData::Color(image)=>image.pixels.len(),
                egui::epaint::ImageData::Font(image)=>image.pixels.len(),
            };
            let bytes=Self::bytes(size).ok_or("UI texture size overflow")?;
            if pixels!=bytes/4{return Err("UI texture payload size mismatch");}
            stats.upload_count+=1;
            stats.upload_bytes=stats.upload_bytes.checked_add(bytes).ok_or("UI texture upload overflow")?;
            if stats.upload_bytes>next.upload_budget{return Err("UI texture upload budget exceeded");}
            if let Some(pos)=update.pos{
                let old=next.sizes.get(id).ok_or("partial update of missing UI texture")?;
                if pos[0].checked_add(size[0]).is_none_or(|v|v>old[0])||pos[1].checked_add(size[1]).is_none_or(|v|v>old[1]){
                    return Err("partial UI texture update out of bounds");
                }
            }else{
                let old=next.sizes.get(id).and_then(|&s|Self::bytes(s)).unwrap_or(0);
                let resident=next.bytes.checked_sub(old).and_then(|v|v.checked_add(bytes)).ok_or("UI texture accounting overflow")?;
                if resident>next.budget||(!next.sizes.contains_key(id)&&next.sizes.len()>=MAX_TEXTURES){
                    return Err("UI resident texture budget exceeded");
                }
                next.sizes.insert(*id,size);next.bytes=resident;
            }
        }
        stats.resident_textures=next.sizes.len();stats.resident_bytes=next.bytes;
        Ok((next,stats))
    }
    pub(crate) fn validate_jobs(&self,batches:&Batches)->Result<(),&'static str>{
        for job in batches.jobs(){
            if let Primitive::Mesh(mesh)=&job.primitive{
                if !self.sizes.contains_key(&mesh.texture_id){return Err("UI batch references a missing texture");}
            }
        }
        Ok(())
    }
    pub(crate) fn free(&mut self,ids:&[TextureId]){
        for id in ids{if let Some(size)=self.sizes.remove(id){self.bytes-=Self::bytes(size).unwrap_or(0);}}
    }
    pub(crate) fn resident(&self)->(usize,usize){(self.sizes.len(),self.bytes)}
}

#[cfg(test)]
mod tests{
    use super::*;
    use egui::{Color32,TextureOptions};
    use egui::epaint::{Mesh,ImageDelta};
    fn viewport()->Viewport{Viewport::new([400,200],2.).unwrap()}
    fn quad(id:u64,clip:Rect,x:f32)->ClippedPrimitive{
        let mut mesh=Mesh::with_texture(TextureId::Managed(id));
        mesh.add_rect_with_uv(Rect::from_min_size(Pos2::new(x,0.),Vec2::splat(10.)),Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);
        ClippedPrimitive{clip_rect:clip,primitive:Primitive::Mesh(mesh)}
    }
    #[test]fn adjacent_batches_preserve_order_and_rebase_indices(){
        let r=viewport().logical_rect();
        let result=prepare(viewport(),vec![quad(0,r,0.),quad(0,r,10.),quad(1,r,20.),quad(0,r,30.)]).unwrap();
        assert_eq!(result.stats.batches,3);
        assert_eq!(result.stats.vertices,16);
        let Primitive::Mesh(first)=&result.jobs()[0].primitive else{panic!()};
        assert_eq!(first.indices.len(),12);assert_eq!(first.indices[6],4);
        assert_eq!(first.vertices[4].pos.x,10.);
    }
    #[test]fn different_clip_is_not_merged_and_outside_jobs_are_culled(){
        let r=viewport().logical_rect();
        let narrow=Rect::from_min_max(Pos2::ZERO,Pos2::new(20.,20.));
        let outside=Rect::from_min_size(Pos2::new(300.,300.),Vec2::splat(10.));
        let result=prepare(viewport(),vec![quad(0,r,0.),quad(0,narrow,0.),quad(0,outside,0.)]).unwrap();
        assert_eq!(result.stats.batches,2);assert_eq!(result.stats.culled,1);
    }
    #[test]fn logical_viewport_tracks_dpi_and_rejects_bad_inputs(){
        assert_eq!(viewport().logical_rect().size(),Vec2::new(200.,100.));
        assert!(Viewport::new([1,0],1.).is_err());assert!(Viewport::new([1,1],f32::NAN).is_err());
    }
    #[test]fn malformed_indices_are_rejected(){
        let mut job=quad(0,viewport().logical_rect(),0.);
        if let Primitive::Mesh(mesh)=&mut job.primitive{mesh.indices[0]=100;}
        assert!(prepare(viewport(),vec![job]).is_err());
    }
    fn full(size:[usize;2])->ImageDelta{ImageDelta::full(egui::ColorImage::new(size,Color32::WHITE),TextureOptions::LINEAR)}
    #[test]fn atlas_partial_updates_and_release_are_accounted(){
        let id=TextureId::Managed(0);
        let ledger=TextureLedger::new(64,64,16);
        let mut delta=egui::TexturesDelta::default();delta.set.push((id,full([4,4])));
        let (ledger,stats)=ledger.staged(&delta).unwrap();assert_eq!(stats.resident_bytes,64);
        delta.set.clear();delta.set.push((id,ImageDelta::partial([3,3],egui::ColorImage::new([1,1],Color32::BLACK),TextureOptions::LINEAR)));
        let (mut ledger,stats)=ledger.staged(&delta).unwrap();assert_eq!(stats.upload_bytes,4);assert_eq!(stats.resident_bytes,64);
        ledger.free(&[id]);assert_eq!(ledger.resident(),(0,0));
    }
    #[test]fn batch_references_must_be_resident(){
        let id=TextureId::Managed(0);
        let ledger=TextureLedger::new(64,64,16);
        let batch=prepare(viewport(),vec![quad(0,viewport().logical_rect(),0.)]).unwrap();
        assert!(ledger.validate_jobs(&batch).is_err());
        let mut delta=egui::TexturesDelta::default();delta.set.push((id,full([4,4])));
        let (ledger,_)=ledger.staged(&delta).unwrap();assert!(ledger.validate_jobs(&batch).is_ok());
    }
    #[test]fn invalid_or_over_budget_delta_does_not_change_residency(){
        let id=TextureId::Managed(0);let original=TextureLedger::new(16,64,16);
        let mut delta=egui::TexturesDelta::default();delta.set.push((id,full([2,2])));
        let (ledger,_)=original.staged(&delta).unwrap();
        delta.set.push((TextureId::Managed(1),full([2,2])));assert!(ledger.staged(&delta).is_err());
        assert_eq!(ledger.resident(),(1,16));
        delta.set.clear();delta.set.push((id,ImageDelta::partial([2,2],egui::ColorImage::new([1,1],Color32::WHITE),TextureOptions::LINEAR)));
        assert!(ledger.staged(&delta).is_err());assert_eq!(ledger.resident(),(1,16));
    }
}
