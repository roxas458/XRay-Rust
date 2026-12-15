//! Experimental level geometry extraction, using the existing pinned XRF libraries.
use super::{Installation, PreviewMesh, err};
use xrf_level::{LevelFile, LevelGeomSource, LevelShaderEntry};

const INPUT_LIMIT: u64 = 256 * 1024 * 1024;
const GEOMETRY_BUDGET: usize = 192 * 1024 * 1024;

#[derive(Default, Debug)]
pub struct WorldStats {
    pub visuals: usize, pub drawable: usize, pub loaded: usize,
    pub skipped: usize, pub triangles: usize,
    pub fastpath_buffers: Option<(usize, usize)>,
}
pub struct World { pub meshes: Vec<PreviewMesh>, pub stats: WorldStats }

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
        let mut meshes=Vec::new();let mut used=0usize;
        for (id,v) in visuals.visuals.iter().enumerate(){
            let Some(g)=v.geometry.as_ref() else {continue;};
            let result=(||->Result<PreviewMesh,String>{
                if g.vertex_count==0 || g.vertex_count>2_000_000 || g.index_count>6_000_000 {
                    return Err("invalid visual range size".into());
                }
                let vertices=geom.read_vertices(g.vertex_buffer_id,g.vertex_base,g.vertex_count).map_err(err)?;
                let indices=geom.read_full_detail_indices(v).map_err(err)?.ok_or("missing indices")?;
                if indices.is_empty()||indices.len()%3!=0||indices.iter().any(|&i|usize::from(i)>=vertices.len()){
                    return Err("invalid triangle range".into());
                }
                let texture=v.texture.as_ref().map(|t|t.texture_name.clone()).or_else(|| {
                    match shaders.entries.get(usize::from(v.header.shader_id)){
                        Some(LevelShaderEntry::Reference(r))=>r.textures.first().cloned(),
                        _=>None,
                    }
                }).filter(|s|!s.is_empty());
                let mut positions=Vec::with_capacity(vertices.len());
                let mut uv=Vec::with_capacity(vertices.len());
                for vertex in vertices {
                    let p=[vertex.position.x,vertex.position.y,vertex.position.z];
                    let p=match v.get_placement(){Some(m)=>transform(p,&m.values),None=>p};
                    let t=[vertex.texture_coordinate.x,vertex.texture_coordinate.y];
                    if p.iter().chain(t.iter()).any(|x|!x.is_finite()||x.abs()>1.0e12){return Err("invalid coordinates".into());}
                    positions.push(p);uv.push(t);
                }
                Ok(PreviewMesh{positions,uv,indices:indices.into_iter().map(u32::from).collect(),texture})
            })();
            match result{
                Ok(mesh)=>{
                    let cost=mesh.positions.len()*20+mesh.indices.len()*4;
                    used=used.checked_add(cost).ok_or("geometry budget overflow")?;
                    if used>GEOMETRY_BUDGET{return Err("world geometry exceeds 192 MiB budget".into());}
                    stats.triangles+=mesh.indices.len()/3;stats.loaded+=1;meshes.push(mesh);
                }
                Err(e)=>{stats.skipped+=1;if stats.skipped<=20{eprintln!("visual {id} skipped: {e}");}}
            }
        }
        if meshes.is_empty(){return Err("no supported world geometry".into());}
        Ok(World{meshes,stats})
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn level_names(){assert!(level_name("zaton").is_ok());assert!(level_name("jupiter_underground").is_ok());assert!(level_name("../zaton").is_err());}
    #[test]fn tree_translation(){let m=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,12.,3.,-4.,1.];assert_eq!(transform([1.,2.,3.],&m),[13.,5.,-1.]);}
}
