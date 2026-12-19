//! Experimental direct Rust bindings to the pinned XRF libraries.
//! Use only trusted local installations; upstream decoders are not sandboxed.
use std::path::Path;
use xrf_archive::{ArchiveFileDescriptor, ArchiveProject};
use xrf_vfs::{XrayMountMode, XraySearch, XraySearchPlan};

pub const MAX_RESOURCE: usize = 64 * 1024 * 1024;

fn err(e: impl std::fmt::Display) -> String { e.to_string() }

pub struct Archives { project: ArchiveProject }
impl Archives {
    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Self { project: ArchiveProject::new(path).map_err(err)? })
    }
    pub fn files(&self) -> impl Iterator<Item = &ArchiveFileDescriptor> {
        self.project.files.values().filter(|e| !e.is_directory)
    }
    /// Exact entry name, as listed by XRF; no filesystem extraction.
    pub fn read(&self, name: &str, limit: usize) -> Result<Vec<u8>, String> {
        let entry = self.files().find(|e| e.name.as_ref() == name).ok_or("archive entry missing")?;
        let limit = limit.min(MAX_RESOURCE);
        if entry.size_real as usize > limit || entry.size_compressed as usize > MAX_RESOURCE {
            return Err("archive entry exceeds read limit".into());
        }
        let bytes = self.project.read_file_bytes(name).map_err(err)?;
        if bytes.len() != entry.size_real as usize || ArchiveFileDescriptor::crc_of(&bytes) != entry.crc {
            return Err("archive entry size or CRC mismatch".into());
        }
        Ok(bytes)
    }
}

pub struct Installation { search: XraySearch, root:std::path::PathBuf, characters:std::sync::OnceLock<retail_compat::CharacterCatalog>, placed:std::sync::OnceLock<(String,std::sync::Arc<xrf_spawn::SpawnLevelObjects>)>, textures:std::sync::Mutex<texture_cache::Cache> }
impl Installation {
    pub fn model_paths(&self) -> Vec<String> {
        let mut paths: Vec<String> = self.search.list_assets(xrf_vfs::XrayAssetType::Ogf).iter().map(|a| a.get_logical_path().as_str().to_owned()).collect();
        paths.sort(); paths.dedup(); paths
    }
    pub fn open(root: &Path) -> Result<Self, String> {
        let search = XraySearchPlan::new()
            .with_root_mode("game", root, XrayMountMode::Installation).map_err(err)?
            .open().map_err(err)?;
        if search.is_empty() || !search.list_skipped_sources().is_empty() {
            return Err("installation mounts missing or unreadable".into());
        }
        Ok(Self { search,root:root.to_path_buf(),characters:std::sync::OnceLock::new(),placed:std::sync::OnceLock::new(),textures:std::sync::Mutex::new(texture_cache::Cache::new()) })
    }
    pub fn root(&self)->&Path{&self.root}
    /// The mounted installation is treated as immutable during one session.
    /// Persistent cache keys are derived from the actual source bytes.
    pub fn decoded_texture(&self,path:&str,mip:u32)->Result<RgbaTexture,String>{
        match self.textures.lock(){
            Ok(mut cache)=>cache.get(path,mip,||self.read(path,MAX_RESOURCE)),
            Err(_)=>decode_texture(&self.read(path,MAX_RESOURCE)?,mip),
        }
    }
    /// Cache the exact nearest-resized level-zero texture separately from full mips.
    pub fn decoded_texture_sized(&self,path:&str,side:u32)->Result<RgbaTexture,String>{
        match self.textures.lock(){
            Ok(mut cache)=>cache.get_sized(path,side,||self.read(path,MAX_RESOURCE)),
            Err(_)=>texture_cache::resize(decode_texture(&self.read(path,MAX_RESOURCE)?,0)?,side),
        }
    }
    pub fn texture_cache_report(&self){if let Ok(c)=self.textures.lock(){c.report();}}
    pub fn read(&self, logical: &str, limit: usize) -> Result<Vec<u8>, String> {
        let limit = limit.min(MAX_RESOURCE);
        let size = self.search.read_size(logical).ok_or("resource missing or size unavailable")?;
        if size > limit as u64 { return Err("resource exceeds read limit".into()); }
        let bytes = self.search.read(logical).map_err(err)?;
        if bytes.len() > limit || bytes.len() as u64 != size { return Err("resource size changed".into()); }
        Ok(bytes)
    }
}

#[derive(Debug,Clone)]
pub struct RgbaTexture { pub width: u32, pub height: u32, pub pixels: Vec<u8> }
/// Bound the decoded extent before handing a mip index to the format reader.
fn dds_mip_extent(width:u32,height:u32,levels:u32,mip:u32)->Result<(u32,u32),String>{
    let max=width.max(height);
    if width==0||height==0||levels==0||levels>u32::BITS-max.leading_zeros()||mip>=levels{return Err("invalid DDS mip hierarchy".into());}
    Ok(((width>>mip).max(1),(height>>mip).max(1)))
}
pub fn decode_texture(bytes: &[u8], mip: u32) -> Result<RgbaTexture, String> {
    if bytes.len() > MAX_RESOURCE { return Err("DDS too large".into()); }
    let metadata = xrf_dds::DdsFile::read_metadata_from_bytes(bytes).map_err(err)?;
    if metadata.width == 0 || metadata.height == 0 ||
        u64::from(metadata.width) * u64::from(metadata.height) > (MAX_RESOURCE / 4) as u64 {
        return Err("DDS dimensions exceed decode budget".into());
    }
    let expected=dds_mip_extent(metadata.width,metadata.height,metadata.mipmap_levels,mip)?;
    let file = xrf_dds::DdsFile::read_from_bytes(bytes).map_err(err)?;
    let image = file.decode_rgba(mip).map_err(err)?;
    let (width, height) = image.dimensions();
    let pixels = image.into_raw();
    if (width,height)!=expected||pixels.len()>MAX_RESOURCE||pixels.len() as u64!=u64::from(width)*u64::from(height)*4 { return Err("invalid decoded DDS extent or payload".into()); }
    Ok(RgbaTexture { width, height, pixels })
}

#[cfg(test)]
mod dds_extent_tests{
    use super::dds_mip_extent;
    #[test]fn odd_and_single_axis_mips(){assert_eq!(dds_mip_extent(9,5,4,1).unwrap(),(4,2));assert_eq!(dds_mip_extent(1,8,4,3).unwrap(),(1,1));}
    #[test]fn rejects_invalid_declared_mips(){assert!(dds_mip_extent(4,4,32,1).is_err());assert!(dds_mip_extent(0,8,4,0).is_err());assert!(dds_mip_extent(4,4,3,3).is_err());assert!(dds_mip_extent(4,4,0,0).is_err());}
}
pub fn read_ogf(bytes: Vec<u8>) -> Result<xrf_ogf::OgfFile, String> {
    if bytes.len() > MAX_RESOURCE { return Err("OGF too large".into()); }
    xrf_ogf::OgfFile::read_from_bytes(bytes).map_err(err)
}
pub fn read_omf(bytes: Vec<u8>) -> Result<xrf_omf::OmfFile, String> {
    if bytes.len() > MAX_RESOURCE { return Err("OMF too large".into()); }
    xrf_omf::OmfFile::read_from_bytes(bytes).map_err(err)
}


pub struct PreviewMesh {
    pub positions: Vec<[f32;3]>,
    pub uv: Vec<[f32;2]>,
    pub indices: Vec<u32>,
    pub texture: Option<String>,
}
/// Extract embedded geometry only; skinned vertices are shown in stored/rest coordinates.
pub fn preview_meshes(bytes:Vec<u8>)->Result<Vec<PreviewMesh>,String>{
    fn collect(file:&xrf_ogf::OgfFile,out:&mut Vec<PreviewMesh>,depth:usize)->Result<(),String>{
        if depth>32||out.len()>=128{return Err("visual hierarchy limit exceeded".into());}
        if file.geometry_container.is_some() && file.geometry.is_none(){return Err("external level buffers not supported by model viewer".into());}
        if let Some(g)=&file.geometry{
            let indices=g.indices.as_ref().ok_or("visual has no indices")?;
            let mut positions=Vec::new();let mut uv=Vec::new();
            if let Some(vs)=g.get_static_vertices(){
                for v in vs {positions.push([v.position.x,v.position.y,v.position.z]);let uv0=v.texture_coordinates.list_sets().next().unwrap_or(&[]);uv.push([uv0.first().copied().unwrap_or(0.),uv0.get(1).copied().unwrap_or(0.)]);}
            }else if let Some(vs)=g.get_skinned_vertices(){
                for v in vs{positions.push([v.position.x,v.position.y,v.position.z]);uv.push([v.texture_u,v.texture_v]);}
            }else{return Err("unsupported OGF vertex layout".into());}
            if positions.is_empty()||indices.is_empty()||indices.len()%3!=0{return Err("invalid geometry counts".into());}
            if positions.len()>2_000_000||indices.len()>6_000_000||indices.iter().any(|&i|usize::from(i)>=positions.len()){return Err("geometry count or index out of bounds".into());}
            out.push(PreviewMesh{positions,uv,indices:indices.iter().map(|&i|u32::from(i)).collect(),
                texture:file.texture.as_ref().map(|t|t.texture_name.clone()).filter(|s|!s.is_empty())});
        }
        if let Some(children)=&file.children{for child in &children.nested{collect(child,out,depth+1)?;}}
        Ok(())
    }
    let file=read_ogf(bytes)?;
    let mut out=Vec::new();collect(&file,&mut out,0)?;
    if out.is_empty()||out.len()>128{return Err("no supported embedded geometry".into());}Ok(out)
}
pub fn level_geometry_counts(bytes:Vec<u8>)->Result<(usize,usize),String>{
    if bytes.len()>MAX_RESOURCE{return Err("level geometry exceeds current read limit".into());}
    let geom=xrf_level::LevelGeomFile::read_from_bytes(bytes).map_err(err)?;
    Ok((geom.vertex_buffers.len(),geom.index_buffers.len()))
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    fn chunk(out:&mut Vec<u8>,id:u32,payload:&[u8]){
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
    }
    fn triangle()->Vec<u8>{
        let mut data=Vec::new();
        // OGF v4 normal visual: header, XYZ/normal/UV vertices and u16 indices.
        let mut header=vec![4,0,0,0];
        for f in [0f32,0.,0.,1.,1.,0.,0.5,0.5,0.,1.]{header.extend_from_slice(&f.to_le_bytes());}
        chunk(&mut data,1,&header);
        let mut verts=Vec::new();
        verts.extend_from_slice(&0x112u32.to_le_bytes());
        verts.extend_from_slice(&3u32.to_le_bytes());
        for v in [[0f32,0.,0.,0.,0.,1.,0.,0.],[1.,0.,0.,0.,0.,1.,1.,0.],[0.,1.,0.,0.,0.,1.,0.,1.]] {
            for f in v {verts.extend_from_slice(&f.to_le_bytes());}
        }
        chunk(&mut data,3,&verts);
        let mut indices=3u32.to_le_bytes().to_vec();
        for i in [0u16,1,2]{indices.extend_from_slice(&i.to_le_bytes());}
        chunk(&mut data,4,&indices);
        data
    }
    #[test] fn synthetic_ogf_triangle() {
        let meshes=preview_meshes(triangle()).unwrap();
        assert_eq!(meshes.len(),1);
        assert_eq!(meshes[0].indices,[0,1,2]);
        assert_eq!(meshes[0].positions[1],[1.,0.,0.]);
        assert_eq!(meshes[0].uv[2],[0.,1.]);
    }
    #[test] fn invalid_ogf_rejected(){assert!(preview_meshes(vec![1,0,0]).is_err());}
    #[test] fn synthetic_dds_rgba(){
        let mut b=vec![0u8;132];b[..4].copy_from_slice(b"DDS ");
        for (off,value) in [(4,124u32),(8,0x100f),(12,1),(16,1),(20,4),(76,32),(80,0x41),(88,32),(92,0xff),(96,0xff00),(100,0xff0000),(104,0xff000000),(108,0x1000)]{
            b[off..off+4].copy_from_slice(&value.to_le_bytes());
        }
        b[128..132].copy_from_slice(&[17,34,51,255]);
        let texture=decode_texture(&b,0).unwrap();
        assert_eq!((texture.width,texture.height),(1,1));
        assert_eq!(texture.pixels,[17,34,51,255]);
        assert!(decode_texture(&b,1).is_err());
    }
}

pub mod world;

pub mod entities;
mod texture_cache;

/// Common decoded server-class dispatch for inventory and A-Life imports.
fn server_class(class:xrf_spawn::AlifeClass)->xray_game::objects::Class{
    use xrf_spawn::AlifeClass as A;use xray_game::objects::Class as C;
    match class{
        A::SeActor=>C::Actor,A::CseAlifeTrader=>C::Trader,
        A::SeStalker|A::SeMonster=>C::Npc,A::SimSquadScripted=>C::Squad,
        A::CseAlifeInventoryBox=>C::Container,c if c.is_inventory_item()=>C::Item,_=>C::Other,
    }
}
pub mod alife;

pub mod story;

pub mod inventory;

pub mod environment;


impl Installation{
    pub fn ui_paths(&self)->Vec<String>{
        let mut paths=self.search.list_files().iter().map(|a|a.get_logical_path().as_str().to_owned()).filter(|p|{
            let n=p.replace('/',"\\").to_ascii_lowercase();
            (n.starts_with("configs\\ui\\")&&n.ends_with(".xml"))||(n.starts_with("textures\\ui\\")&&n.ends_with(".dds"))
        }).collect::<Vec<_>>();paths.sort();paths.dedup();paths
    }
    pub fn ui_xml(&self,path:&str)->Result<usize,String>{
        let n=path.replace('/',"\\").to_ascii_lowercase();
        if !n.starts_with("configs\\ui\\")||!n.ends_with(".xml"){return Err("expected interface XML".into());}
        let data=self.read(path,4*1024*1024)?;
        let text=xrf_xml::XmlEngineSource::decode(&data).map_err(err)?;
        if text.lines().any(|l|l.trim_start().starts_with("#include")){return Err("interface XML include expansion not implemented".into());}
        let doc=xrf_xml::XmlDocument::parse(&text,xrf_xml::XmlParseOptions::default()).map_err(err)?;
        Ok(doc.elements_named("texture").count())
    }
}


/// Spawn assets have no single-directory reference rule in XRF. Resolve the
/// campaign file by its mounted logical path, not by the generic asset resolver.
fn select_all_spawn(paths: &[String]) -> Result<&str, String> {
    let normalize = |p: &str| p.replace('/', "\\").to_ascii_lowercase();
    for preferred in ["spawns\\all.spawn", "all.spawn"] {
        if let Some(path) = paths.iter().find(|p| normalize(p) == preferred) {
            return Ok(path.as_str());
        }
    }
    let mut candidates = paths.iter().filter(|p| {
        normalize(p).rsplit('\\').next() == Some("all.spawn")
    });
    let first = candidates.next().ok_or("all.spawn not found in mounted game resources")?;
    if candidates.next().is_some() {
        return Err("multiple noncanonical all.spawn paths; cannot choose safely".into());
    }
    Ok(first.as_str())
}
impl Installation {
    /// One installation-scoped decoded roster. Keep only the first level;
    /// other level requests bypass this bounded cache, never reuse wrong data.
    pub(super) fn level_objects(&self,level:&str)->Result<std::sync::Arc<xrf_spawn::SpawnLevelObjects>,String>{
        if let Some((name,objects))=self.placed.get(){
            if name.eq_ignore_ascii_case(level){println!("XRAY_SPAWN_CACHE: hit; level={level}");return Ok(objects.clone());}
        }
        let started=std::time::Instant::now();
        let mut reader=xrf_chunk::ChunkReader::from_vec(self.read_all_spawn()?).map_err(err)?;
        let chunks=reader.read_children().map_err(err)?;
        let objects=std::sync::Arc::new(xrf_spawn::SpawnFile::read_level_objects_from_chunks(&chunks,level).map_err(err)?);
        if objects.objects.len()<=100_000{let _=self.placed.set((level.to_owned(),objects.clone()));}
        println!("XRAY_SPAWN_CACHE: decoded; level={level}; objects={}; ms={}",objects.objects.len(),started.elapsed().as_millis());
        Ok(objects)
    }
    pub fn read_all_spawn(&self) -> Result<Vec<u8>, String> {
        let paths = self.search.list_assets(xrf_vfs::XrayAssetType::Spawn)
            .iter().map(|a| a.get_logical_path().as_str().to_owned()).collect::<Vec<_>>();
        let path = select_all_spawn(&paths)?;
        let size = self.search.read_size(path).ok_or("spawn size unavailable")?;
        if size == 0 || size > 256 * 1024 * 1024 {
            return Err("spawn size outside input budget".into());
        }
        let bytes = self.search.read(path).map_err(err)?;
        if bytes.len() as u64 != size { return Err("spawn size changed".into()); }
        println!("XRAY_SPAWN_RESOURCE: path={path}; bytes={size}");
        Ok(bytes)
    }
}
#[cfg(test)]
mod spawn_resolution_tests {
    use super::*;
    #[test] fn prefers_campaign_path() {
        let paths = vec!["other/all.spawn".into(), "all.spawn".into(), "spawns\\all.spawn".into()];
        assert_eq!(select_all_spawn(&paths).unwrap(), "spawns\\all.spawn");
    }
    #[test] fn case_and_separator() {
        let paths = vec!["Spawns/ALL.SPAWN".into()];
        assert_eq!(select_all_spawn(&paths).unwrap(), "Spawns/ALL.SPAWN");
    }
    #[test] fn no_random_spawn() {
        assert!(select_all_spawn(&["spawns\\test.spawn".into()]).is_err());
    }
    #[test] fn unique_fallback() {
        assert_eq!(select_all_spawn(&["alternate\\all.spawn".into()]).unwrap(), "alternate\\all.spawn");
        assert!(select_all_spawn(&["a\\all.spawn".into(),"b\\all.spawn".into()]).is_err());
    }
}

mod retail_compat;

pub mod details;

pub mod sky;


impl Installation {
    /// Decode mounted UI XML without changing the original files.
    pub fn ui_source(&self,path:&str)->Result<String,String>{
        let p=path.replace('/',"\\").to_ascii_lowercase();
        if !p.starts_with("configs\\ui\\")||!p.ends_with(".xml")||p.split('\\').any(|s|s==".."||s=="."||s.is_empty()){return Err("invalid UI XML path".into());}
        xrf_xml::XmlEngineSource::decode(&self.read(path,4*1024*1024)?).map_err(err)
    }
}

impl Installation{
    pub fn mounted_paths(&self)->Vec<String>{self.search.list_files().iter().map(|a|a.get_logical_path().as_str().to_owned()).collect()}
    pub fn global_map_texture(&self)->Result<String,String>{
        use xrf_ltx_project::{LtxProject,LtxProjectOptions};
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let maps=project.config_path("game_maps_single.ltx").and_then(|p|project.read_resolution(&p));
        if let Ok(config)=maps{if let Some(reference)=config.ltx.get_from("global_map","texture"){if let Ok(path)=self.resolve_ui_texture(reference){return Ok(path);}}}
        let config=project.system_ltx().map_err(err)?;
        let reference=config.ltx.get_from("global_map","texture").ok_or("global map texture missing")?;
        self.resolve_ui_texture(reference)
    }
    pub fn level_map_resource(&self,level:&str)->Result<(String,[f32;4]),String>{
        if level.is_empty()||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid map level".into());}
        // CoP first uses the level-local [level_map] section, then game_maps_single.
        let local=format!("levels\\{level}\\level.ltx");
        if let Ok(data)=self.read(&local,2*1024*1024){
            if let Ok(source)=xrf_xml::XmlEngineSource::decode(&data){
                match local_map_fields(&source).and_then(|(reference,bounds)|Ok((self.resolve_ui_texture(&reference)?,bounds))){
                    Ok(map)=>{println!("XRAY_MAP_SOURCE: {local} [level_map]");return Ok(map);},
                    Err(e)=>println!("XRAY_MAP_LOCAL_SKIP: {local}: {e}")
                }
            }
        }
        use xrf_ltx_project::{LtxProject,LtxProjectOptions};
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=project.config_path("game_maps_single.ltx").and_then(|p|project.read_resolution(&p)).map_err(err)?;
        let alternate=format!("{level}_map");
        let section=if config.ltx.get_from(level,"bound_rect").is_some(){level}else{alternate.as_str()};
        let bounds=config.ltx.get_from(section,"bound_rect").ok_or_else(||format!("map bounds missing for {level}"))?.split(',').map(|s|s.trim().parse::<f32>().map_err(|_|"invalid map bounds")).collect::<Result<Vec<_>,_>>()?;
        let bounds:[f32;4]=bounds.try_into().map_err(|_|"map rectangle needs four coordinates")?;
        if bounds.iter().any(|v|!v.is_finite())||bounds[2]<=bounds[0]||bounds[3]<=bounds[1]{return Err("invalid map bounds".into());}
        let reference=config.ltx.get_from(section,"texture").ok_or("map texture missing")?;
        Ok((self.resolve_ui_texture(reference)?,bounds))
    }
}


impl Installation{
    /// Resolve engine texture names through the same mounted VFS used by world materials.
    pub fn resolve_ui_texture(&self,reference:&str)->Result<String,String>{
        let reference=reference.trim().trim_matches('"').replace('/',"\\").to_ascii_lowercase();
        if reference.is_empty()||reference.contains(':')||reference.split('\\').any(|p|matches!(p,""|"."|"..")){return Err("invalid texture reference".into());}
        let mut logical=if reference.starts_with("textures\\"){reference.clone()}else{format!("textures\\{reference}")};
        if !logical.ends_with(".dds"){logical.push_str(".dds");}
        if self.search.read_size(&logical).is_some(){return Ok(logical);}
        let r=self.search.resolve(xrf_vfs::XrayAssetType::Dds,&reference).map_err(err)?;
        Ok(r.get_asset().ok_or_else(||format!("UI DDS not found: {reference}"))?.get_logical_path().as_str().to_owned())
    }
    pub fn font_texture(&self,font:&str)->Result<String,String>{
        use xrf_ltx_project::{LtxProject,LtxProjectOptions};
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        if let Ok(config)=project.system_ltx(){
            for section in [font,&format!("ui_font_{font}"),&format!("font_{font}")]{for key in ["texture","texture1024","texture1600","texture800"]{if let Some(t)=config.ltx.get_from(section,key){return Ok(t.trim().trim_matches('"').to_owned());}}}
        }
        let config=project.config_path("fonts.ltx").and_then(|p|project.read_resolution(&p)).map_err(err)?;
        for section in [font,&format!("ui_font_{font}"),&format!("font_{font}")]{for key in ["texture","texture1024","texture1600","texture800"]{if let Some(t)=config.ltx.get_from(section,key){return Ok(t.trim().trim_matches('"').to_owned());}}}
        Err("font texture alias not found".into())
    }
}

pub mod campaign;

fn local_map_fields(source:&str)->Result<(String,[f32;4]),String>{
    let mut in_map=false;let mut texture=None;let mut bounds=None;
    for line in source.trim_start_matches('\u{feff}').lines(){
        let line=line.split(';').next().unwrap_or("").trim();
        if let Some(section)=line.strip_prefix('[').and_then(|l|l.split_once(']')){in_map=section.0.trim().eq_ignore_ascii_case("level_map");continue;}
        if !in_map{continue;}
        let Some((key,value))=line.split_once('=')else{continue;};
        let value=value.trim().trim_matches('"');
        match key.trim().to_ascii_lowercase().as_str(){
            "texture"=>texture=Some(value.to_owned()),
            "bound_rect"=>{let v=value.split(',').map(|s|s.trim().parse::<f32>().map_err(|_|"invalid local map bounds")).collect::<Result<Vec<_>,_>>()?;
                let b:[f32;4]=v.try_into().map_err(|_|"local map needs four bounds")?;
                if !b.iter().all(|v|v.is_finite())||b[2]<=b[0]||b[3]<=b[1]{return Err("invalid local map rectangle".into());}
                bounds=Some(b);
            },
            _=>{}
        }
    }
    Ok((texture.filter(|s|!s.is_empty()).ok_or("local map texture missing")?,bounds.ok_or("local map bounds missing")?))
}
#[cfg(test)]
mod local_map_0551_tests{
    use super::*;
    #[test]fn map_from_level_ltx(){let (tex,b)=local_map_fields("[other]\ntexture=wrong\n[level_map]\ntexture = map\\map_zaton ; comment\nbound_rect = -100, -200, 300, 400\n").unwrap();assert_eq!(tex,"map\\map_zaton");assert_eq!(b,[-100.,-200.,300.,400.]);}
    #[test]fn reject_invalid_local_bounds(){assert!(local_map_fields("[level_map]\ntexture=map\\map_zaton\nbound_rect=1,0,0,2").is_err());}
}
