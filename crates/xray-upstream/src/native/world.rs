//! Experimental level geometry extraction, using the existing pinned XRF libraries.
use super::{Installation, PreviewMesh, err};
use xrf_level::{LevelFile, LevelGeomSource, LevelShaderEntry, LevelDetailsFile};
use xrf_material::{XraySurfaceResolver,XraySurfaceDraw,XrayTextureScope};
use xrf_vfs::XrayLogicalPath;
use std::collections::BTreeMap;

const INPUT_LIMIT: u64 = 256 * 1024 * 1024;
const GEOMETRY_BUDGET: usize = 192 * 1024 * 1024;

#[derive(Default, Debug)]
pub struct WorldStats {
    pub visuals: usize, pub drawable: usize, pub loaded: usize,
    pub skipped: usize, pub triangles: usize,
    pub fastpath_buffers: Option<(usize, usize)>,
    pub invisible: usize, pub details: Option<(usize,u64)>,
}
#[derive(Clone,Debug)]
pub struct Surface {
    pub name:String, pub base:Option<String>, pub mask:Option<String>, pub layers:[Option<String>;4],
    pub terrain:bool, pub lightmap:Option<String>, pub mode:u8, pub cutoff:u8,
}
pub struct WorldMesh { pub mesh:PreviewMesh, pub surface:usize, pub light_uv:Vec<Option<[f32;2]>> }
pub struct World { pub meshes:Vec<WorldMesh>, pub surfaces:Vec<Surface>, pub stats:WorldStats }

fn level_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 80 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err("invalid level name".into());
    }
    Ok(())
}
fn transform(p: [f32;3], m: &[f32;16]) -> [f32;3] {
    std::array::from_fn(|i| p[0]*m[i]+p[1]*m[4+i]+p[2]*m[8+i]+m[12+i])
}
impl Installation {
    fn level_bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        let size=self.search.read_size(name).ok_or_else(|| format!("missing {name}"))?;
        if size>INPUT_LIMIT {return Err(format!("{name} exceeds 256 MiB limit"));}
        let data=self.search.read(name).map_err(err)?;
        if data.len() as u64!=size {return Err("level resource size changed".into());}
        Ok(data)
    }
    pub fn load_world(&self, name:&str)->Result<World,String>{
        level_name(name)?;
        let base=format!("levels\\{name}");
        let bytes=self.level_bytes(&format!("{base}\\level"))?;
        let level=LevelFile::read_from_bytes(bytes.clone()).map_err(err)?;
        let visuals=LevelFile::read_visuals_from_bytes(bytes).map_err(err)?.ok_or("no level visuals")?;
        let shaders=level.shaders.ok_or("no level shader table")?;
        let geom=LevelGeomSource::open_from_bytes(self.level_bytes(&format!("{base}\\level.geom"))?).map_err(err)?;
        let mut stats=WorldStats{visuals:visuals.visuals.len(),drawable:visuals.count_drawable(),..Default::default()};
        let fast=format!("{base}\\level.geomx");
        if self.search.read_size(&fast).is_some(){
            match self.level_bytes(&fast).and_then(|b|xrf_level::LevelGeomFile::read_from_bytes(b).map_err(err)){
                Ok(g)=>stats.fastpath_buffers=Some((g.vertex_buffers.len(),g.index_buffers.len())),
                Err(e)=>eprintln!("optional fastpath unavailable: {e}"),
            }
        }
        let scope=XrayTextureScope::of_level(XrayLogicalPath::new(&base).map_err(err)?);
        let resolver=XraySurfaceResolver::open(&self.search,scope.clone());
        let mut surfaces=Vec::<Surface>::new();
        let mut cache=BTreeMap::<(String,Vec<String>),usize>::new();
        let details=format!("{base}\\level.details");
        if self.search.read_size(&details).is_some(){
            match self.level_bytes(&details).and_then(|b|LevelDetailsFile::read_from_bytes(b).map_err(err)){
                Ok(d)=>stats.details=Some((d.objects.len(),d.get_planted_slots_count())),
                Err(e)=>eprintln!("detail library unavailable: {e}"),
            }
        }
        let mut meshes=Vec::new();let mut used=0usize;
        for (id,v) in visuals.visuals.iter().enumerate(){
            let Some(g)=v.geometry.as_ref() else {continue;};
            let (shader,textures)=if let Some(t)=v.texture.as_ref().filter(|t|!t.texture_name.trim().is_empty()&&!t.shader_name.trim().is_empty()) {
                (t.shader_name.clone(),vec![t.texture_name.clone()])
            }else{
                match shaders.entries.get(usize::from(v.header.shader_id)){
                    Some(LevelShaderEntry::Reference(r))=>(r.shader.clone(),r.textures.clone()),
                    _=>(String::new(),Vec::new())
                }
            };
            let key=(shader,textures);
            let surface=if let Some(&id)=cache.get(&key){id}else{
                let desc=resolver.describe(&key.0,&key.1);
                let locate=|s:&str|scope.locate_texture(&self.search,s);
                let base=desc.find_sampler("normal","s_base").filter(|s|!s.starts_with('
                let lightmap=key.1.iter().find(|s|s.to_ascii_lowercase().starts_with("lmap")).and_then(|s|locate(s));
                let (mut mode,mut cutoff)=match desc.draw{
                    XraySurfaceDraw::Opaque=>(0,0),
                    XraySurfaceDraw::AlphaTested{reference}=>(1,reference),
                    XraySurfaceDraw::Blended{reference}|XraySurfaceDraw::Added{reference,..}=>(2,reference),
                    XraySurfaceDraw::Multiplied{..}=>(2,0),
                    XraySurfaceDraw::Invisible=>(3,0),
                    XraySurfaceDraw::Water{..}=>(4,0),
                };
                // Unresolved retail foliage shaders often fall back to opaque.
                // Keep explicit XRF classifications; recover cutout for known
                // foliage shader names only when the resolver defaulted opaque.
                if mode==0&&foliage_shader(&key.0){mode=1;cutoff=96;}
                let terrain=desc.terrain.is_some() || key.1.first().is_some_and(|s|s.replace('\\',"/").to_ascii_lowercase().starts_with("terrain/"));
                let mask=desc.terrain.as_ref().and_then(|t|locate(&t.mask));
                let layers=std::array::from_fn(|i|desc.terrain.as_ref().and_then(|t|locate(&t.layers[i].reference)));
                let name=key.1.first().cloned().unwrap_or_default();
                let id=surfaces.len();
                surfaces.push(Surface{name,base,mask,layers,terrain,lightmap,mode,cutoff});
                cache.insert(key,id);id
            };
            if surfaces[surface].mode==3{stats.invisible+=1;continue;}
            let result=(||->Result<WorldMesh,String>{
                if g.vertex_count==0 || g.vertex_count>2_000_000 || g.index_count>6_000_000 {
                    return Err("invalid visual range size".into());
                }
                let vertices=geom.read_vertices(g.vertex_buffer_id,g.vertex_base,g.vertex_count).map_err(err)?;
                let indices=geom.read_full_detail_indices(v).map_err(err)?.ok_or("missing indices")?;
                if indices.is_empty()||indices.len()%3!=0||indices.iter().any(|&i|usize::from(i)>=vertices.len()){
                    return Err("invalid triangle range".into());
                }
                let mut positions=Vec::with_capacity(vertices.len());
                let mut uv=Vec::with_capacity(vertices.len());
                let mut light_uv=Vec::with_capacity(vertices.len());
                for vertex in vertices {
                    let p=[vertex.position.x,vertex.position.y,vertex.position.z];
                    let p=match v.get_placement(){Some(m)=>transform(p,&m.values),None=>p};
                    let t=[vertex.texture_coordinate.x,vertex.texture_coordinate.y];
                    if p.iter().chain(t.iter()).any(|x|!x.is_finite()||x.abs()>1.0e12){return Err("invalid coordinates".into());}
                    positions.push(p);uv.push(t);
                    light_uv.push(vertex.lightmap_coordinate.map(|t|[t.x,t.y]).filter(|t|t.iter().all(|x|x.is_finite())));
                }
                Ok(WorldMesh{mesh:PreviewMesh{positions,uv,indices:indices.into_iter().map(u32::from).collect(),texture:surfaces[surface].base.clone()},surface,light_uv})
            })();
            match result{
                Ok(mesh)=>{
                    let cost=mesh.mesh.positions.len()*32+mesh.mesh.indices.len()*4;
                    used=used.checked_add(cost).ok_or("geometry budget overflow")?;
                    if used>GEOMETRY_BUDGET*2{return Err("world geometry exceeds 384 MiB budget".into());}
                    stats.triangles+=mesh.mesh.indices.len()/3;stats.loaded+=1;meshes.push(mesh);
                }
                Err(e)=>{stats.skipped+=1;if stats.skipped<=20{eprintln!("visual {id} skipped: {e}");}}
            }
        }
        if meshes.is_empty(){return Err("no supported world geometry".into());}
        Ok(World{meshes,surfaces,stats})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn level_names(){assert!(level_name("zaton").is_ok());assert!(level_name("jupiter_underground").is_ok());assert!(level_name("../zaton").is_err());}
    #[test]fn tree_translation(){let m=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,12.,3.,-4.,1.];assert_eq!(transform([1.,2.,3.],&m),[13.,5.,-1.]);}
}


pub struct CollisionData {
    pub vertices:Vec<[f32;3]>,
    pub faces:Vec<[u32;3]>,
    pub candidates:Vec<[f32;3]>,
}
impl Installation {
    pub fn load_collision(&self,name:&str)->Result<CollisionData,String>{
        level_name(name)?;
        let base=format!("levels\\{name}");
        let bytes=self.level_bytes(&format!("{base}\\level.cform"))?;
        if bytes.len()<36{return Err("truncated collision form header".into());}
        let read32=|offset:usize|u32::from_le_bytes(bytes[offset..offset+4].try_into().unwrap());
        if read32(0)!=4{return Err("unsupported CFORM version".into());}
        let vertices=u64::from(read32(4));let faces=u64::from(read32(8));
        if vertices==0||faces==0||vertices>4_000_000||faces>6_000_000||36+vertices*12+faces*16!=bytes.len() as u64{return Err("invalid CFORM counts or length".into());}
        let (_,geometry)=xrf_level::LevelCformFile::read_with_geometry_from_bytes(bytes).map_err(err)?;
        let vertices=geometry.get_vertices().iter().map(|v|[v.x,v.y,v.z]).collect();
        let faces=geometry.get_faces().iter().map(|f|f.vertices).collect();
        drop(geometry);
        let game=format!("{base}\\level.game");
        let candidates=if self.search.read_size(&game).is_some(){
            match self.level_bytes(&game).and_then(|b|xrf_level::LevelGameFile::read_from_bytes(b).map_err(err)){
                Ok(g)=>g.rpoints.iter().take(4096).map(|p|[p.position.x,p.position.y,p.position.z]).collect(),
                Err(e)=>{eprintln!("optional respawn candidates unavailable: {e}");Vec::new()}
            }
        }else{Vec::new()};
        Ok(CollisionData{vertices,faces,candidates})
    }
}
)).and_then(locate)
                    .or_else(||key.1.first().and_then(|s|locate(s)));
                let lightmap=key.1.get(2).filter(|s|s.to_ascii_lowercase().starts_with("lmap")).and_then(|s|locate(s));
                let (mode,cutoff)=match desc.draw{
                    XraySurfaceDraw::Opaque=>(0,0),
                    XraySurfaceDraw::AlphaTested{reference}=>(1,reference),
                    XraySurfaceDraw::Blended{reference}|XraySurfaceDraw::Added{reference,..}=>(2,reference),
                    XraySurfaceDraw::Multiplied{..}=>(2,0),
                    XraySurfaceDraw::Invisible=>(3,0),
                    XraySurfaceDraw::Water{..}=>(4,0),
                };
                let terrain=desc.terrain.is_some() || key.1.first().is_some_and(|s|s.replace('\\',"/").to_ascii_lowercase().starts_with("terrain/"));
                let mask=desc.terrain.as_ref().and_then(|t|locate(&t.mask));
                let layers=std::array::from_fn(|i|desc.terrain.as_ref().and_then(|t|locate(&t.layers[i].reference)));
                let name=key.1.first().cloned().unwrap_or_default();
                let id=surfaces.len();
                surfaces.push(Surface{name,base,mask,layers,terrain,lightmap,mode,cutoff});
                cache.insert(key,id);id
            };
            if surfaces[surface].mode==3{stats.invisible+=1;continue;}
            let result=(||->Result<WorldMesh,String>{
                if g.vertex_count==0 || g.vertex_count>2_000_000 || g.index_count>6_000_000 {
                    return Err("invalid visual range size".into());
                }
                let vertices=geom.read_vertices(g.vertex_buffer_id,g.vertex_base,g.vertex_count).map_err(err)?;
                let indices=geom.read_full_detail_indices(v).map_err(err)?.ok_or("missing indices")?;
                if indices.is_empty()||indices.len()%3!=0||indices.iter().any(|&i|usize::from(i)>=vertices.len()){
                    return Err("invalid triangle range".into());
                }
                let mut positions=Vec::with_capacity(vertices.len());
                let mut uv=Vec::with_capacity(vertices.len());
                let mut light_uv=Vec::with_capacity(vertices.len());
                for vertex in vertices {
                    let p=[vertex.position.x,vertex.position.y,vertex.position.z];
                    let p=match v.get_placement(){Some(m)=>transform(p,&m.values),None=>p};
                    let t=[vertex.texture_coordinate.x,vertex.texture_coordinate.y];
                    if p.iter().chain(t.iter()).any(|x|!x.is_finite()||x.abs()>1.0e12){return Err("invalid coordinates".into());}
                    positions.push(p);uv.push(t);
                    light_uv.push(vertex.lightmap_coordinate.map(|t|[t.x,t.y]).filter(|t|t.iter().all(|x|x.is_finite())));
                }
                Ok(WorldMesh{mesh:PreviewMesh{positions,uv,indices:indices.into_iter().map(u32::from).collect(),texture:surfaces[surface].base.clone()},surface,light_uv})
            })();
            match result{
                Ok(mesh)=>{
                    let cost=mesh.mesh.positions.len()*32+mesh.mesh.indices.len()*4;
                    used=used.checked_add(cost).ok_or("geometry budget overflow")?;
                    if used>GEOMETRY_BUDGET*2{return Err("world geometry exceeds 384 MiB budget".into());}
                    stats.triangles+=mesh.mesh.indices.len()/3;stats.loaded+=1;meshes.push(mesh);
                }
                Err(e)=>{stats.skipped+=1;if stats.skipped<=20{eprintln!("visual {id} skipped: {e}");}}
            }
        }
        if meshes.is_empty(){return Err("no supported world geometry".into());}
        Ok(World{meshes,surfaces,stats})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn level_names(){assert!(level_name("zaton").is_ok());assert!(level_name("jupiter_underground").is_ok());assert!(level_name("../zaton").is_err());}
    #[test]fn tree_translation(){let m=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,12.,3.,-4.,1.];assert_eq!(transform([1.,2.,3.],&m),[13.,5.,-1.]);}
}


pub struct CollisionData {
    pub vertices:Vec<[f32;3]>,
    pub faces:Vec<[u32;3]>,
    pub candidates:Vec<[f32;3]>,
}
impl Installation {
    pub fn load_collision(&self,name:&str)->Result<CollisionData,String>{
        level_name(name)?;
        let base=format!("levels\\{name}");
        let bytes=self.level_bytes(&format!("{base}\\level.cform"))?;
        if bytes.len()<36{return Err("truncated collision form header".into());}
        let read32=|offset:usize|u32::from_le_bytes(bytes[offset..offset+4].try_into().unwrap());
        if read32(0)!=4{return Err("unsupported CFORM version".into());}
        let vertices=u64::from(read32(4));let faces=u64::from(read32(8));
        if vertices==0||faces==0||vertices>4_000_000||faces>6_000_000||36+vertices*12+faces*16!=bytes.len() as u64{return Err("invalid CFORM counts or length".into());}
        let (_,geometry)=xrf_level::LevelCformFile::read_with_geometry_from_bytes(bytes).map_err(err)?;
        let vertices=geometry.get_vertices().iter().map(|v|[v.x,v.y,v.z]).collect();
        let faces=geometry.get_faces().iter().map(|f|f.vertices).collect();
        drop(geometry);
        let game=format!("{base}\\level.game");
        let candidates=if self.search.read_size(&game).is_some(){
            match self.level_bytes(&game).and_then(|b|xrf_level::LevelGameFile::read_from_bytes(b).map_err(err)){
                Ok(g)=>g.rpoints.iter().take(4096).map(|p|[p.position.x,p.position.y,p.position.z]).collect(),
                Err(e)=>{eprintln!("optional respawn candidates unavailable: {e}");Vec::new()}
            }
        }else{Vec::new()};
        Ok(CollisionData{vertices,faces,candidates})
    }
}

fn foliage_shader(name:&str)->bool{
    let s=name.replace('\\',"/").to_ascii_lowercase();
    s.split('/').any(|p|p.starts_with("tree")||p.starts_with("flora")||p.starts_with("foliage")||p.starts_with("leaf"))
}
#[cfg(test)]
mod foliage_tests{use super::*;#[test]fn foliage_names(){assert!(foliage_shader("flora\\tree"));assert!(!foliage_shader("default"));}}
