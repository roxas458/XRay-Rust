#![forbid(unsafe_code)]
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod framegraph;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct Vertex { pub position: [f32;3], pub uv: [f32;2], pub light: f32 }

pub struct Texture { pub width:u32, pub height:u32, pub rgba:Vec<u8> }
impl Texture {
    pub fn white() -> Self { Self { width:1, height:1, rgba:vec![255;4] } }
    pub fn validate(&self) -> Result<(),String> {
        let n = u64::from(self.width).checked_mul(u64::from(self.height))
            .and_then(|n|n.checked_mul(4)).ok_or("texture size overflow")?;
        if self.width==0 || self.height==0 || n>64*1024*1024 || n!=self.rgba.len() as u64 {
            return Err("invalid texture dimensions or payload".into());
        }
        Ok(())
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub enum DrawMode { Opaque, Cutout(u8), Blend(u8), Water, Additive(u8), Multiply }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum BlendClass { Opaque, Alpha, Water, Additive, Multiply }
impl DrawMode {
    pub fn blend_class(self)->BlendClass{match self{Self::Opaque|Self::Cutout(_)=>BlendClass::Opaque,Self::Blend(_)=>BlendClass::Alpha,Self::Water=>BlendClass::Water,Self::Additive(_)=>BlendClass::Additive,Self::Multiply=>BlendClass::Multiply}}
    pub fn transparent(self)->bool{self.blend_class()!=BlendClass::Opaque}
    pub fn params(self,world:bool)->[f32;4]{
        let (mode,cutoff)=match self{Self::Opaque=>(0.,0.),Self::Cutout(a)=>(1.,f32::from(a)/255.),Self::Blend(a)=>(2.,f32::from(a)/255.),Self::Water=>(3.,0.),Self::Additive(a)=>(4.,f32::from(a)/255.),Self::Multiply=>(5.,0.)};
        [mode,cutoff,if world{1.}else{0.},0.]
    }
}
pub struct Material { pub name:String, pub texture:Texture, pub mode:DrawMode }
pub struct Mesh { pub vertices:Vec<Vertex>, pub indices:Vec<u32>, pub material:Material }
impl Mesh {
    pub fn validate(&self) -> Result<(),String> {
        if self.vertices.is_empty() || self.indices.is_empty() || self.indices.len()%3!=0 ||
            self.vertices.len()>2_000_000 || self.indices.len()>6_000_000 {
            return Err("invalid mesh counts".into());
        }
        if self.vertices.iter().any(|v|v.position.iter().chain(v.uv.iter()).chain(std::iter::once(&v.light)).any(|x|!x.is_finite() || x.abs()>1.0e12)) {
            return Err("invalid vertex coordinates".into());
        }
        if self.indices.iter().any(|&i|i as usize>=self.vertices.len()) { return Err("index out of range".into()); }
        self.material.texture.validate()
    }
}
pub const SCENE_BUDGET:usize=384*1024*1024;
/// Authored material behavior, independent of texture identity.
#[derive(Clone,Copy,Debug,Default)]
pub struct SurfaceProperties{pub clamped:bool,pub shadowless:bool,pub emission:u8,pub legacy_metal:bool,pub legacy_glass:bool}
impl SurfaceProperties{
    pub fn emission_factor(self)->f32{match self.emission{1=>1.,2=>2.,_=>0.}}
}
pub struct DetailTexture{pub texture:std::sync::Arc<Texture>,pub scale:f32}
/// A full-detail index span and an authored alternative using the same vertices.
pub struct LodSpan{pub near:std::ops::Range<u32>,pub far:Vec<u32>,pub impostor:Option<u32>}
pub struct Scene { pub impostors:std::collections::BTreeMap<u32,impostor::Group>,pub impostor_meshes:std::collections::BTreeMap<usize,u32>,pub archive:Option<archive::Client>,pub hom:Vec<[[f32;3];3]>,pub topology:Option<portal::Topology>,pub mesh_sectors:std::collections::BTreeMap<usize,Vec<u16>>,pub lod:std::collections::BTreeMap<usize,Vec<LodSpan>>,pub meshes:Vec<Mesh>, pub normal_maps:std::collections::BTreeMap<String,std::sync::Arc<Texture>>,pub surface_properties:std::collections::BTreeMap<String,SurfaceProperties>,pub lights:Vec<lighting::LocalLight>,pub detail_maps:std::collections::BTreeMap<String,DetailTexture>,pub height_maps:std::collections::BTreeMap<String,std::sync::Arc<Texture>> }
impl Scene {
    /// Preflight GPU dimensions for all original diffuse and auxiliary maps,
    /// even if a diffuse image will initially be staged at coarse resolution.
    pub fn validate_texture_limit(&self,limit:u32)->Result<(),String>{
        for (name,t) in self.meshes.iter().map(|m|(m.material.name.as_str(),&m.material.texture))
            .chain(self.normal_maps.iter().map(|(n,t)|(n.as_str(),t.as_ref())))
            .chain(self.detail_maps.iter().map(|(n,d)|(n.as_str(),d.texture.as_ref())))
            .chain(self.height_maps.iter().map(|(n,t)|(n.as_str(),t.as_ref()))){
            if t.width==0||t.height==0||t.width>limit||t.height>limit{return Err(format!("texture {name} exceeds GPU dimension limit {limit}"));}
        }
        Ok(())
    }
    pub fn estimated_bytes(&self)->usize{
        self.meshes.iter().fold(self.hom.len().saturating_mul(36).saturating_add(self.lod_bytes()).saturating_add(self.normal_bytes()).saturating_add(self.detail_bytes()).saturating_add(self.height_bytes()).saturating_add(self.lights.len()*std::mem::size_of::<lighting::LocalLight>()),|sum,m|sum.saturating_add(m.vertices.len().saturating_mul(std::mem::size_of::<Vertex>())).saturating_add(m.indices.len().saturating_mul(4)).saturating_add(m.material.texture.rgba.len()))
    }
    fn lod_bytes(&self)->usize{self.lod.values().flatten().map(|s|s.far.len().saturating_mul(4)).fold(0usize,usize::saturating_add)}
    fn normal_bytes(&self)->usize{
        let mut seen=std::collections::BTreeSet::new();
        self.normal_maps.values().filter(|t|seen.insert(std::sync::Arc::as_ptr(t))).map(|t|t.rgba.len()).sum()
    }
    fn detail_bytes(&self)->usize{
        let mut seen=std::collections::BTreeSet::new();
        self.detail_maps.values().filter(|d|seen.insert(std::sync::Arc::as_ptr(&d.texture))).map(|d|d.texture.rgba.len()).sum()
    }
    fn height_bytes(&self)->usize{
        let mut seen=std::collections::BTreeSet::new();
        self.height_maps.values().filter(|t|seen.insert(std::sync::Arc::as_ptr(t))).map(|t|t.rgba.len()).sum()
    }
    pub fn remaining_bytes(&self)->usize{SCENE_BUDGET.saturating_sub(self.estimated_bytes())}
}
impl Scene {
    pub fn bounds(&self) -> Result<([f32;3],f32),String> {
        if self.meshes.is_empty() || self.meshes.len()>4096 { return Err("invalid scene mesh count".into()); }
        let mut min=[f32::INFINITY;3]; let mut max=[f32::NEG_INFINITY;3];
        if self.lights.len()>lighting::MAX_LEVEL_LIGHTS||self.lights.iter().any(|l|!l.valid()){return Err("invalid local light list".into());}
        let mut total=self.hom.len().saturating_mul(36)+self.lod_bytes()+self.normal_bytes()+self.detail_bytes()+self.height_bytes()+self.lights.len()*std::mem::size_of::<lighting::LocalLight>();
        if total>SCENE_BUDGET{return Err("scene exceeds memory budget".into());}
        for (&id,spans) in &self.lod{
            let m=self.meshes.get(id).ok_or("invalid LOD mesh")?;let mut end=0;
            for span in spans{
                if span.near.start<end||span.near.end<=span.near.start||span.near.end as usize>m.indices.len()||span.near.start%3!=0||span.near.end%3!=0||(span.far.is_empty()&&span.impostor.is_none())||span.far.len()%3!=0||span.far.len()>=(span.near.end-span.near.start) as usize||span.far.iter().any(|&i|i as usize>=m.vertices.len())||m.material.mode.transparent(){return Err("invalid LOD span".into());}
                end=span.near.end;
            }
        }
        for t in self.normal_maps.values().chain(self.height_maps.values()){t.validate()?;}
        for d in self.detail_maps.values(){d.texture.validate()?;if !d.scale.is_finite()||!(0.1..=128.).contains(&d.scale){return Err("invalid detail scale".into());}}
        for m in &self.meshes {
            m.validate()?;
            total=total.checked_add(m.vertices.len()*std::mem::size_of::<Vertex>()+m.indices.len()*4+m.material.texture.rgba.len()).ok_or("scene overflow")?;
            if total>SCENE_BUDGET { return Err("scene exceeds memory budget".into()); }
            for v in &m.vertices { for i in 0..3 { min[i]=min[i].min(v.position[i]); max[i]=max[i].max(v.position[i]); } }
        }
        let center=std::array::from_fn(|i|(min[i]+max[i])*0.5);
        let radius=((max[0]-min[0]).powi(2)+(max[1]-min[1]).powi(2)+(max[2]-min[2]).powi(2)).sqrt()*0.5;
        Ok((center,radius.max(0.01)))
    }
    pub fn demo() -> Self {
        Self { impostors:Default::default(),impostor_meshes:Default::default(),archive:None,hom:Vec::new(),topology:None,mesh_sectors:Default::default(),lod:Default::default(),normal_maps:Default::default(),surface_properties:Default::default(),lights:Vec::new(),detail_maps:Default::default(),height_maps:Default::default(),meshes:vec![Mesh { vertices:vec![
            Vertex{position:[-1.,-1.,0.],uv:[0.,1.],light:1.},Vertex{position:[1.,-1.,0.],uv:[1.,1.],light:1.},
            Vertex{position:[0.,1.,0.],uv:[0.5,0.],light:1.},Vertex{position:[0.,0.,1.],uv:[0.5,0.5],light:1.}],
            indices:vec![0,1,2,0,3,1,1,3,2,2,3,0],
            material:Material{name:"diagnostic".into(),mode:DrawMode::Opaque,texture:Texture{width:2,height:2,rgba:vec![230,180,90,255,50,100,150,255,50,100,150,255,230,180,90,255]}} }] }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn device_texture_preflight_covers_auxiliary_maps(){
        let mut s=Scene::demo();assert!(s.validate_texture_limit(2).is_ok());
        let oversized=std::sync::Arc::new(Texture{width:3,height:1,rgba:vec![0;12]});
        s.normal_maps.insert("normal".into(),oversized.clone());assert!(s.validate_texture_limit(2).is_err());s.normal_maps.clear();
        s.detail_maps.insert("detail".into(),DetailTexture{texture:oversized.clone(),scale:1.});assert!(s.validate_texture_limit(2).is_err());s.detail_maps.clear();
        s.height_maps.insert("height".into(),oversized);assert!(s.validate_texture_limit(2).is_err());s.height_maps.clear();
        assert!(s.validate_texture_limit(1).is_err());
    }
    #[test]fn material_modes_preserve_shader_and_blend_contract(){
        for (m,code,class) in [(DrawMode::Opaque,0.,BlendClass::Opaque),(DrawMode::Cutout(96),1.,BlendClass::Opaque),(DrawMode::Blend(32),2.,BlendClass::Alpha),(DrawMode::Water,3.,BlendClass::Water),(DrawMode::Additive(12),4.,BlendClass::Additive),(DrawMode::Multiply,5.,BlendClass::Multiply)]{
            assert_eq!(m.params(true)[0],code);assert_eq!(m.blend_class(),class);assert_eq!(m.transparent(),class!=BlendClass::Opaque);
        }
        assert_eq!(DrawMode::Additive(12).params(true)[1],12./255.);
    }
    #[test] fn demo_bounds(){let (c,r)=Scene::demo().bounds().unwrap();assert_eq!(c,[0.,0.,0.5]);assert!(r>1.);}
    #[test] fn bad_index(){let mut s=Scene::demo();s.meshes[0].indices[0]=99;assert!(s.bounds().is_err());}
    #[test] fn bad_vertex(){let mut s=Scene::demo();s.meshes[0].vertices[0].position[0]=f32::NAN;assert!(s.bounds().is_err());}
    #[test] fn bad_texture(){assert!(Texture{width:u32::MAX,height:u32::MAX,rgba:vec![]}.validate().is_err());}
    #[test] fn empty_scene(){assert!(Scene{impostors:Default::default(),impostor_meshes:Default::default(),archive:None,hom:Vec::new(),topology:None,mesh_sectors:Default::default(),lod:Default::default(),meshes:vec![],normal_maps:Default::default(),surface_properties:Default::default(),lights:Vec::new(),detail_maps:Default::default(),height_maps:Default::default()}.bounds().is_err());}
    #[test] fn malformed_triangles(){let mut s=Scene::demo();s.meshes[0].indices.pop();assert!(s.bounds().is_err());}
}

pub mod world;
pub mod portal;
pub mod archive;
pub mod texture_prepare;
pub mod material_runtime;
pub mod impostor;
pub mod normal;
pub mod pbr;
#[cfg(feature="gpu")]
mod gi;
pub mod mip;
pub mod lighting;

#[cfg(test)]
mod budget_tests{
    use super::*;
    #[test]fn emission_factor_is_bounded(){for (mode,value) in [(0,0.),(1,1.),(2,2.),(255,0.)]{assert_eq!(SurfaceProperties{emission:mode,..Default::default()}.emission_factor(),value);}}
    #[test]fn height_budget_counts_shared_texture_once(){let mut s=Scene::demo();let t=std::sync::Arc::new(Texture::white());let before=s.estimated_bytes();s.height_maps.insert("a".into(),t.clone());s.height_maps.insert("b".into(),t);assert_eq!(s.estimated_bytes(),before+4);}
    #[test]fn detail_budget_counts_shared_texture_once(){let mut s=Scene::demo();let t=std::sync::Arc::new(Texture::white());let before=s.estimated_bytes();for name in ["a","b"]{s.detail_maps.insert(name.into(),DetailTexture{texture:t.clone(),scale:4.});}assert_eq!(s.estimated_bytes(),before+4);s.detail_maps.get_mut("a").unwrap().scale=f32::NAN;assert!(s.bounds().is_err());}
    #[test]fn shared_normals_count_once(){let mut s=Scene::demo();let n=std::sync::Arc::new(crate::normal::flat());let b=s.estimated_bytes();s.normal_maps.insert("a".into(),n.clone());s.normal_maps.insert("b".into(),n);assert_eq!(s.estimated_bytes(),b+4);}
    #[test]fn lod_budget_and_validation(){let mut s=Scene::demo();let before=s.estimated_bytes();s.lod.insert(0,vec![LodSpan{near:0..6,far:vec![0,1,2],impostor:None}]);assert_eq!(s.estimated_bytes(),before+12);assert!(s.bounds().is_ok());s.lod.get_mut(&0).unwrap()[0].far[0]=99;assert!(s.bounds().is_err());}
    #[test]fn remaining_scene_budget(){let s=Scene::demo();assert_eq!(s.estimated_bytes()+s.remaining_bytes(),SCENE_BUDGET);}
}

pub mod diagnostics;

#[cfg(test)]
mod shader_tests{
    #[test]fn post_shader_has_all_scheduled_entries(){
        let m=naga::front::wgsl::parse_str(include_str!("gpu/post.wgsl")).expect("parse post WGSL");
        for name in ["fs_bloom","fs_blur_h","fs_blur_v","fs_tone","fs_tone_fxaa"]{
            assert!(m.entry_points.iter().any(|ep|ep.name==name&&ep.stage==naga::ShaderStage::Fragment),"missing {name}");
        }
    }
    #[test]fn validate_wgsl(){
        let mut failures=Vec::new();
        for (name,source) in [("preview.wgsl",include_str!("preview.wgsl")),("gpu/sky.wgsl",include_str!("gpu/sky.wgsl")),("gpu/shadow.wgsl",include_str!("gpu/shadow.wgsl")),("gpu/rain.wgsl",include_str!("gpu/rain.wgsl")),("gpu/skinning.wgsl",include_str!("gpu/skinning.wgsl")),("gpu/exposure.wgsl",include_str!("gpu/exposure.wgsl")),("gpu/post.wgsl",include_str!("gpu/post.wgsl")),("gpu/reflection.wgsl",include_str!("gpu/reflection.wgsl")),("gpu/snapshot.wgsl",include_str!("gpu/snapshot.wgsl")),("gpu/ssgi.wgsl",include_str!("gpu/ssgi.wgsl"))]{
            match naga::front::wgsl::parse_str(source){
                Ok(module)=>{
                    if let Err(e)=naga::valid::Validator::new(naga::valid::ValidationFlags::all(),naga::valid::Capabilities::all()).validate(&module){
                        failures.push(format!("{name}: WGSL validation\n{}",e.emit_to_string(source)));
                    }
                }
                Err(e)=>failures.push(format!("{name}: WGSL syntax\n{}",e.emit_to_string(source))),
            }
        }
        assert!(failures.is_empty(),"{}",failures.join("\n\n"));
    }
}

#[cfg(test)]
mod water_contract_tests {
    // CPU reference of the shader's straight-alpha compositing weights.
    // These are numeric contract fixtures, not a GPU execution test.
    fn weights(fresnel:f32,absorption:f32,scene_confidence:f32,reflection_confidence:f32)->[f32;5]{
        let body=(1.-fresnel)*absorption.clamp(0.08,0.96);
        let scene=(1.-fresnel-body).max(0.)*scene_confidence;
        let ssr=fresnel*reflection_confidence;
        let intrinsic=body+fresnel-ssr;
        [body,scene,ssr,intrinsic,body+fresnel+scene]
    }
    #[test]fn water_without_snapshot_retains_transparency(){
        let w=weights(0.0204,0.28,0.,0.);
        assert!(w[4]>0.28&&w[4]<0.31);
        assert_eq!(w[1],0.);assert_eq!(w[2],0.);
    }
    #[test]fn water_snapshot_composites_once_and_conserves_weights(){
        for f in [0.0204,0.2,0.98,1.] {
            for a in [0.08,0.28,0.96] {
                for c in [0.,0.5,1.] {
                    let w=weights(f,a,c,c);
                    assert!(w.iter().all(|v|*v>=0.&&*v<=1.000001));
                    assert!((w[1]+w[2]+w[3]-w[4]).abs()<0.000001);
                    if c==1.{assert!((w[4]-1.).abs()<0.000001);}
                }
            }
        }
    }
}


#[cfg(test)]
mod advanced_optics_contracts {
    // CPU reference of the bounded height integral in preview.wgsl.
    // These are numeric contract fixtures, not a GPU execution test.
    fn average(x:f64)->f64{
        let x=x.clamp(-1.2,3.);
        if x.abs()<=0.01{1.-0.5*x+x*x/6.}else{(1.-(-x).exp())/x}
    }
    fn extinction(gradient:f64,path:f64,density:f64,horizon:f64)->f64{
        1.-(-average(gradient)*path.max(0.)/horizon.max(10.)*density.clamp(0.,1.)*2.).exp()
    }
    #[test]fn height_integral_is_finite_and_agrees_with_midpoint_reference(){
        for x in [-1.2,-0.5,-0.001,0.,0.001,0.5,3.]{
            let numeric=(0..1000).map(|i|(-x*(i as f64+0.5)/1000.).exp()).sum::<f64>()/1000.;
            assert!((average(x)-numeric).abs()<0.00001);
        }
    }
    #[test]fn height_fog_is_bounded_and_density_ordered(){
        assert_eq!(extinction(0.,50.,0.,100.),0.);
        assert!(extinction(-1.,80.,0.5,100.)>extinction(1.,80.,0.5,100.));
        assert!(extinction(0.,80.,0.8,100.)>extinction(0.,80.,0.2,100.));
        for g in [-100.,0.,100.]{assert!((0.0..=1.0).contains(&extinction(g,500.,1.,100.)));}
    }
    #[test]fn additive_and_multiply_are_neutral_in_full_fog(){
        let dst=0.4_f32;let src=0.25_f32;let alpha=0.5_f32;
        for transmission in [0.,0.5,1.]{
            let coverage=alpha*transmission;
            let add=dst+src*coverage;
            let multiply=dst*(1.-coverage+src*coverage);
            assert!(add>=dst&&multiply<=dst);
            if transmission==0.{assert_eq!(add,dst);assert_eq!(multiply,dst);}
        }
    }
    #[test]fn odd_snapshot_coordinates_cover_source_blocks(){
        let width=5_u32;let height=9_u32;
        for y in 0..height{for x in 0..width{
            let uv=[(x as f32+0.5)/width as f32,(y as f32+0.5)/height as f32];
            let q=[(uv[0]*width as f32) as u32/2,(uv[1]*height as f32) as u32/2];
            assert_eq!(q,[x/2,y/2]);assert!(q[0]<width.div_ceil(2)&&q[1]<height.div_ceil(2));
        }}
    }
    #[test]fn snapshot_matching_rejects_foreground_bleed(){
        fn agree(full:f32,half:f32)->bool{half<65000.&&(half-full).abs()<0.12_f32.max(full*0.021)}
        assert!(agree(20.,20.1));assert!(!agree(20.,10.));assert!(!agree(20.,65504.));
    }
}
