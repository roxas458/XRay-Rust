//! Conservative spatial batches for static geometry; animated meshes remain uncullable.
use super::{Mat4, Vec3, Vertex};
use std::{collections::BTreeMap, ops::Range};
const CELL: f32 = 64.;
const MIN_TRIANGLES: usize = 512;
const MAX_CHUNKS: usize = 128;
fn fast_profile()->bool{static FAST:std::sync::OnceLock<bool>=std::sync::OnceLock::new();*FAST.get_or_init(||std::env::var("XRAY_FAST_RENDER").as_deref()==Ok("1"))}

#[derive(Clone, Copy, Debug)]
pub(super) struct Bounds { pub center: Vec3, pub radius: f32 }
impl Bounds {
    fn extents(min: Vec3, max: Vec3) -> Self {
        Self { center: (min + max) * 0.5, radius: (max - min).length() * 0.5 + 0.6 }
    }
    pub fn from_vertices(v: &[Vertex]) -> Self {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for p in v { let p = Vec3::from_array(p.position); if !p.is_finite(){return Self{center:Vec3::ZERO,radius:f32::INFINITY};} min = min.min(p); max = max.max(p); }
        Self::extents(min, max)
    }
    fn valid(self) -> bool { self.center.is_finite() && self.radius.is_finite() && self.radius >= 0. }
    #[cfg(test)]
    pub fn visible(self, vp: Mat4) -> bool { Frustum::new(vp).visible(self) }
}

/// Extract normalized WebGPU clip planes once per view.
pub(super) struct Frustum { planes: [glam::Vec4; 6] }
impl Frustum {
    pub fn new(vp: Mat4) -> Self {
        let r = vp.transpose().to_cols_array_2d();
        let [a,b,c,d] = r.map(glam::Vec4::from_array);
        Self { planes: [d+a,d-a,d+b,d-b,c,d-c].map(|p| {
            let l = p.truncate().length();
            if p.is_finite() && l.is_finite() && l > 1.0e-8 { p/l } else { glam::Vec4::ZERO }
        }) }
    }
    pub fn visible(&self, b: Bounds) -> bool {
        !b.valid() || self.planes.iter().all(|p| p.truncate().dot(b.center)+p.w >= -b.radius)
    }
    fn contains(&self, b: Bounds) -> bool {
        b.valid() && self.planes.iter().all(|p| *p!=glam::Vec4::ZERO && p.truncate().dot(b.center)+p.w >= b.radius)
    }
}
#[derive(Debug)]
pub(super) struct Chunk { range: Range<u32>, bounds: Bounds }

fn indexed_bounds(vertices:&[Vertex],indices:&[u32],fallback:Bounds)->Bounds{
    if indices.is_empty(){return fallback;}
    let mut min=Vec3::splat(f32::INFINITY);let mut max=Vec3::splat(f32::NEG_INFINITY);
    for &i in indices{
        let Some(v)=vertices.get(i as usize)else{return fallback;};let p=Vec3::from_array(v.position);
        if !p.is_finite(){return fallback;}min=min.min(p);max=max.max(p);
    }
    Bounds::extents(min,max)
}
/// Camera-only authored LOD ranges; full-detail gaps stay intact.
pub(super) struct LodDraw{near:Range<u32>,far:Option<Range<u32>>,bounds:Bounds,coarse:std::cell::Cell<bool>,impostor:Option<crate::impostor::Group>}
pub(super) fn build_lod(vertices:&[Vertex],indices:&mut Vec<u32>,spans:Vec<crate::LodSpan>,bounds:Bounds,groups:&BTreeMap<u32,crate::impostor::Group>)->Vec<LodDraw>{
    let full_count=indices.len() as u32;let mut cursor=0;let mut out=Vec::new();
    for span in spans{
        if cursor<span.near.start{out.push(LodDraw{near:cursor..span.near.start,far:None,bounds:indexed_bounds(vertices,&indices[cursor as usize..span.near.start as usize],bounds),coarse:std::cell::Cell::new(false),impostor:None});}
        let mut min=Vec3::splat(f32::INFINITY);let mut max=Vec3::splat(f32::NEG_INFINITY);
        for &i in indices[span.near.start as usize..span.near.end as usize].iter().chain(span.far.iter()){
            let p=Vec3::from_array(vertices[i as usize].position);min=min.min(p);max=max.max(p);
        }
        let start=indices.len() as u32;indices.extend(span.far);
        let far=(start<indices.len() as u32).then_some(start..indices.len() as u32);
        cursor=span.near.end;out.push(LodDraw{near:span.near,far,bounds:Bounds::extents(min,max),coarse:std::cell::Cell::new(false),impostor:span.impostor.and_then(|id|groups.get(&id).copied())});
    }
    if cursor<full_count{out.push(LodDraw{near:cursor..full_count,far:None,bounds:indexed_bounds(vertices,&indices[cursor as usize..full_count as usize],bounds),coarse:std::cell::Cell::new(false),impostor:None});}
    out
}
fn aggressive_lod()->bool{static VALUE:std::sync::OnceLock<bool>=std::sync::OnceLock::new();*VALUE.get_or_init(||std::env::var("XRAY_AGGRESSIVE_LOD").as_deref()==Ok("1")||fast_profile())}
fn use_far(bounds:Bounds,eye:Vec3,previous:bool)->bool{
    let threshold=if aggressive_lod(){(bounds.radius*40.).max(45.)}else{(bounds.radius*50.).max(60.)}*if previous{0.90}else{1.10};
    bounds.valid()&&eye.is_finite()&&bounds.center.distance_squared(eye)>threshold.powi(2)
}
pub(super) fn shadow_lod_ranges<'a>(draws:&'a [LodDraw],frustum:&'a Frustum,eye:Vec3)->impl Iterator<Item=Range<u32>>+'a{
    // Never replace a shadow caster with a camera-facing impostor.
    let mut it=draws.iter().filter(move |d|frustum.visible(d.bounds)).map(move |d|{
        if fast_profile()&&use_far(d.bounds,eye,false){if let Some(far)=&d.far{return far.clone();}}
        d.near.clone()
    });
    let mut pending=None;
    std::iter::from_fn(move ||{
        let mut r:Range<u32>=pending.take().or_else(||it.next())?;
        for next in it.by_ref(){if r.end==next.start{r.end=next.end;}else{pending=Some(next);break;}}
        Some(r)
    })
}
pub(super) fn lod_ranges<'a>(draws:&'a [LodDraw],frustum:&'a Frustum,eye:Option<Vec3>)->impl Iterator<Item=Range<u32>>+'a{
    let mut it=draws.iter().filter(move |d|frustum.visible(d.bounds)&&!eye.zip(d.impostor).is_some_and(|(eye,g)|g.far(eye.to_array()))).map(move |d|{
        if let (Some(eye),Some(far))=(eye,&d.far){
            let coarse=use_far(d.bounds,eye,d.coarse.get());d.coarse.set(coarse);
            if coarse{return far.clone();}
        }
        d.near.clone()
    });
    let mut pending=None;
    std::iter::from_fn(move ||{
        let mut r:Range<u32>=pending.take().or_else(||it.next())?;
        for next in it.by_ref(){if r.end==next.start{r.end=next.end;}else{pending=Some(next);break;}}
        Some(r)
    })
}
pub(super) fn enabled() -> bool {
    std::env::var("XRAY_SPATIAL_CULL").as_deref() != Ok("0")
}

/// Keep one vertex/index buffer and one material per mesh. Reorder complete
/// triangles by centroid cell; bounds contain every referenced vertex, including
/// triangles crossing cell boundaries. Never reorder transparent or dynamic meshes.
pub(super) fn partition(vertices: &[Vertex], indices: &mut Vec<u32>) -> Vec<Chunk> {
    partition_cells(vertices,indices,if fast_profile(){32.}else{CELL})
}
fn partition_cells(vertices:&[Vertex],indices:&mut Vec<u32>,mut cell_size:f32)->Vec<Chunk>{
    if indices.len()/3 < MIN_TRIANGLES || indices.len()%3 != 0 || indices.len() > u32::MAX as usize {
        return Vec::new();
    }
    let mut groups = BTreeMap::<[i32;3], Vec<u32>>::new();
    // Retry larger cells rather than abandoning culling for expansive batches.
    loop {
    groups.clear();
    for tri in indices.chunks_exact(3) {
        let Some(a) = vertices.get(tri[0] as usize) else { return Vec::new(); };
        let Some(b) = vertices.get(tri[1] as usize) else { return Vec::new(); };
        let Some(c) = vertices.get(tri[2] as usize) else { return Vec::new(); };
        let p = (Vec3::from_array(a.position) + Vec3::from_array(b.position) + Vec3::from_array(c.position))/3.;
        if !p.is_finite() { return Vec::new(); }
        let cell = p.to_array().map(|x| (x/cell_size).floor() as i32);
        groups.entry(cell).or_default().extend_from_slice(tri);
        if groups.len() > MAX_CHUNKS { break; }
    }
    if groups.len()<=MAX_CHUNKS{break;}
    cell_size*=2.;if cell_size>256.{return Vec::new();}
    }
    if groups.len() < 2 { return Vec::new(); }
    indices.clear();
    let mut chunks = Vec::with_capacity(groups.len());
    for (_, group) in groups {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &i in &group {
            let p = Vec3::from_array(vertices[i as usize].position);
            min = min.min(p); max = max.max(p);
        }
        let start = indices.len() as u32;
        indices.extend(group);
        chunks.push(Chunk { range: start..indices.len() as u32, bounds: Bounds::extents(min,max) });
    }
    chunks
}

/// Allocate nothing per frame, preserve a single draw for fully visible meshes,
/// and merge adjacent visible index ranges. Dynamic meshes always retain their
/// entire original index range because their rest bounds may be stale.
pub(super) fn ranges<'a>(frustum: &'a Frustum, bounds: Bounds, dynamic: bool,
    chunks: &'a [Chunk], count: u32) -> impl Iterator<Item=Range<u32>> + 'a {
    let visible = dynamic || frustum.visible(bounds);
    let whole = visible && (dynamic || chunks.is_empty() || frustum.contains(bounds));
    let partial = visible && !whole;
    let mut pending = whole.then_some(0..count);
    let bridge=fast_profile()&&!dynamic;
    let candidates = if partial { chunks } else { &[] };
    let mut next = candidates.iter().filter(move |c| frustum.visible(c.bounds)).map(|c| c.range.clone());
    std::iter::from_fn(move || {
        let mut range = pending.take().or_else(|| next.next())?;
        let mut extra=0u32;
        for other in next.by_ref() {
            if range.end == other.start || (bridge&&bridge_gap(&range,&other,extra)) {
                extra+=other.start.saturating_sub(range.end);range.end = other.end;
            }
            else { pending = Some(other); break; }
        }
        Some(range)
    })
}
// Bridging is limited to already-frustum-rejected spatial chunks. No
// authored LOD ranges or impostor gaps may use this policy.
fn bridge_gap(a:&Range<u32>,b:&Range<u32>,extra:u32)->bool{
    let Some(gap)=b.start.checked_sub(a.end)else{return false;};
    let kept=a.end.saturating_sub(a.start).saturating_sub(extra).saturating_add(b.end.saturating_sub(b.start));
    gap%3==0&&extra.saturating_add(gap)<=96&&extra.saturating_add(gap)<=kept/8
}
#[cfg(test)]
mod tests {
    use super::*;
    fn b(x:f32,z:f32) -> Bounds { Bounds { center: Vec3::new(x,0.,z), radius: 0.1 } }
    fn vertex(x:f32,y:f32,z:f32) -> Vertex { Vertex { position:[x,y,z], uv:[0.;2], light:1. } }
    fn fixture() -> (Vec<Vertex>, Vec<u32>) {
        let v = vec![vertex(0.,0.,0.5),vertex(0.1,0.,0.5),vertex(0.,0.1,0.5),
                     vertex(130.,0.,0.5),vertex(130.1,0.,0.5),vertex(130.,0.1,0.5)];
        let i = (0..256).flat_map(|_| [3,4,5,0,1,2]).collect();
        (v,i)
    }
    #[test] fn lod_gaps_use_local_geometry_bounds(){
        let vertices=vec![vertex(0.,0.,0.5),vertex(0.1,0.,0.5),vertex(0.,0.1,0.5),vertex(20.,0.,0.5),vertex(20.1,0.,0.5),vertex(20.,0.1,0.5)];
        let mut indices=vec![3,4,5,0,1,2,3,5,4];
        let bounds=Bounds::from_vertices(&vertices);
        let draws=build_lod(&vertices,&mut indices,vec![crate::LodSpan{near:3..6,far:vec![],impostor:None}],bounds,&BTreeMap::new());
        assert_eq!(lod_ranges(&draws,&Frustum::new(Mat4::IDENTITY),None).collect::<Vec<_>>(),vec![3..6]);
        assert_eq!(draws[0].near,0..3);assert_eq!(draws[2].near,6..9);
    }
    #[test] fn authored_lod_preserves_full_range_and_switches(){
        let vertices=vec![vertex(0.,0.,0.5),vertex(0.1,0.,0.5),vertex(0.,0.1,0.5)];
        let mut indices=vec![0,1,2,0,2,1,0,1,2];
        let bounds=Bounds::from_vertices(&vertices);
        let spans=vec![crate::LodSpan{near:0..6,far:vec![0,1,2],impostor:None}];
        let draws=build_lod(&vertices,&mut indices,spans,bounds,&BTreeMap::new());let f=Frustum::new(Mat4::IDENTITY);
        assert_eq!(&indices[..9],&[0,1,2,0,2,1,0,1,2]);
        assert_eq!(lod_ranges(&draws,&f,Some(Vec3::ZERO)).collect::<Vec<_>>(),vec![0..9]);
        assert_eq!(lod_ranges(&draws,&f,Some(Vec3::new(0.,0.,200.))).collect::<Vec<_>>(),vec![9..12,6..9]);
        assert_eq!(lod_ranges(&draws,&f,None).collect::<Vec<_>>(),vec![0..9]);
    }
    #[test] fn lod_large_object_stays_detailed(){assert!(!use_far(Bounds{center:Vec3::ZERO,radius:20.},Vec3::new(0.,0.,100.),false));assert!(use_far(b(0.,0.5),Vec3::new(0.,0.,100.),false));}
    #[test] fn impostor_children_keep_shadow_and_missing_group_fallback(){
        let vertices=vec![vertex(0.,0.,0.5),vertex(0.1,0.,0.5),vertex(0.,0.1,0.5)];
        let f=Frustum::new(Mat4::IDENTITY);let bounds=Bounds::from_vertices(&vertices);
        let mut indices=vec![0,1,2];
        let span=||crate::LodSpan{near:0..3,far:vec![],impostor:Some(7)};
        let missing=build_lod(&vertices,&mut indices,vec![span()],bounds,&BTreeMap::new());
        let eye=Some(Vec3::new(0.,0.,200.));
        assert_eq!(lod_ranges(&missing,&f,eye).collect::<Vec<_>>(),vec![0..3]);
        let groups=BTreeMap::from([(7,crate::impostor::Group{center:[0.;3],radius:1.,normals:[[0.,1.,0.];8]})]);
        let draws=build_lod(&vertices,&mut indices,vec![span()],bounds,&groups);
        assert!(lod_ranges(&draws,&f,eye).next().is_none());
        assert_eq!(lod_ranges(&draws,&f,None).collect::<Vec<_>>(),vec![0..3]);
    }
    #[test] fn lod_hysteresis_retains_previous_level(){let bounds=b(0.,0.5);let eye=Vec3::new(60.,0.,0.5);assert!(!use_far(bounds,eye,false));assert!(use_far(bounds,eye,true));assert!(!use_far(bounds,Vec3::ZERO,true));}
    #[test] fn invalid_vertex_bounds_remain_visible(){
        let bounds=Bounds::from_vertices(&[vertex(100.,0.,0.),vertex(f32::NAN,0.,0.)]);
        assert!(!bounds.valid());assert!(Frustum::new(Mat4::IDENTITY).visible(bounds));
    }
    #[test] fn degenerate_frustum_does_not_claim_containment(){
        let frustum=Frustum::new(Mat4::ZERO);
        let bounds=Bounds{center:Vec3::ZERO,radius:0.};
        assert!(frustum.visible(bounds));assert!(!frustum.contains(bounds));
    }
    #[test] fn identity_clip() {
        assert!(b(0.,0.5).visible(Mat4::IDENTITY)); assert!(!b(2.,0.5).visible(Mat4::IDENTITY));
        assert!(!b(0.,-1.).visible(Mat4::IDENTITY)); assert!(b(1.05,0.5).visible(Mat4::IDENTITY));
    }
    #[test] fn partition_preserves_triangles_and_count() {
        let (v,mut i)=fixture(); let original=i.clone(); let c=partition(&v,&mut i);
        assert_eq!(c.len(),2); assert_eq!(i.len(),original.len());
        let sorted=|a:&[u32]| { let mut t:Vec<_>=a.chunks_exact(3).map(|p|[p[0],p[1],p[2]]).collect(); t.sort_unstable(); t };
        assert_eq!(sorted(&i),sorted(&original));
        assert_eq!(c[0].range,0..768); assert_eq!(c[1].range,768..1536);
    }
    #[test] fn distant_cell_culled_and_dynamic_preserved() {
        let (v,mut i)=fixture(); let c=partition(&v,&mut i); let f=Frustum::new(Mat4::IDENTITY);
        let bounds=Bounds::from_vertices(&v);
        assert_eq!(ranges(&f,bounds,false,&c,i.len() as u32).collect::<Vec<_>>(),vec![0..768]);
        assert_eq!(ranges(&f,bounds,true,&c,i.len() as u32).collect::<Vec<_>>(),vec![0..1536]);
    }
    #[test] fn draw_gap_bridging_limits_extra_triangles(){
        assert!(bridge_gap(&(0..300),&(312..612),0));
        assert!(!bridge_gap(&(0..300),&(399..699),0));
        assert!(!bridge_gap(&(0..3),&(6..9),0));
        assert!(!bridge_gap(&(0..300),&(312..612),90));
        assert!(!bridge_gap(&(0..300),&(299..612),0));
    }
    #[test] fn adjacent_ranges_merge_and_gaps_remain() {
        let f=Frustum::new(Mat4::IDENTITY);
        let c=[Chunk{range:0..3,bounds:b(0.,0.5)},Chunk{range:3..6,bounds:b(0.,0.5)},
               Chunk{range:6..9,bounds:b(8.,0.5)},Chunk{range:9..12,bounds:b(0.,0.5)}];
        let bounds=Bounds{center:Vec3::ZERO,radius:10.};
        assert_eq!(ranges(&f,bounds,false,&c,12).collect::<Vec<_>>(),vec![0..6,9..12]);
    }
    #[test] fn full_visibility_and_outside() {
        let f=Frustum::new(Mat4::IDENTITY); let c=[Chunk{range:0..3,bounds:b(0.,0.5)}];
        assert_eq!(ranges(&f,b(0.,0.5),false,&c,3).collect::<Vec<_>>(),vec![0..3]);
        assert_eq!(ranges(&f,b(5.,0.5),false,&c,3).count(),0);
    }
    #[test] fn crossing_triangle_bounds_cover_vertices() {
        let (mut v,mut i)=fixture(); v[0].position[0]=-100.;
        let c=partition(&v,&mut i);
        assert_eq!(c.len(),2);
        for chunk in c { for &id in &i[chunk.range.start as usize..chunk.range.end as usize] {
            assert!(chunk.bounds.center.distance(Vec3::from_array(v[id as usize].position)) <= chunk.bounds.radius);
        }}
    }
    #[test] fn small_or_invalid_mesh_unchanged() {
        let (v,mut i)=fixture(); let mut small=vec![0,1,2];
        assert!(partition(&v,&mut small).is_empty()); assert_eq!(small,vec![0,1,2]);
        i[0]=99; let original=i.clone(); assert!(partition(&v,&mut i).is_empty()); assert_eq!(i,original);
    }
    #[test] fn adaptive_cells_retain_large_batches(){
        let mut v=Vec::new();let mut i=Vec::new();
        for n in 0..129{for _ in 0..4{let a=v.len() as u32;let x=n as f32*128.;v.extend([vertex(x,0.,0.),vertex(x+1.,0.,0.),vertex(x,1.,0.)]);i.extend([a,a+1,a+2]);}}
        let original=i.clone();let chunks=partition_cells(&v,&mut i,64.);
        assert_eq!(chunks.len(),65);assert_eq!(i,original);
    }
    #[test] fn shadow_ranges_preserve_full_geometry_without_far_indices(){
        let d=LodDraw{near:0..3,far:None,bounds:b(0.,0.5),coarse:std::cell::Cell::new(false),impostor:None};
        let f=Frustum::new(Mat4::IDENTITY);
        assert_eq!(shadow_lod_ranges(&[d],&f,Vec3::new(0.,0.,200.)).collect::<Vec<_>>(),vec![0..3]);
    }
    #[test] fn excessive_cell_count_falls_back_without_reordering() {
        let mut v=Vec::new(); let mut i=Vec::new();
        for n in 0..129 { for _ in 0..4 { let a=v.len() as u32;
            v.extend([vertex(n as f32*512.,0.,0.),vertex(n as f32*512.+1.,0.,0.),vertex(n as f32*512.,1.,0.)]);
            i.extend([a,a+1,a+2]);
        }}
        let original=i.clone(); assert!(partition(&v,&mut i).is_empty()); assert_eq!(i,original);
    }
}
