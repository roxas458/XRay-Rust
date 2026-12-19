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
    pub sectors:usize,pub portals:usize,pub invalid_portals:usize,pub sector_drawables:usize,pub unresolved_sector_links:usize,pub lod_visuals:usize,pub lod_triangles_saved:usize,pub impostor_visuals:usize,
}
#[derive(Clone,Debug)]
pub struct Surface {
    pub name:String, pub shader_name:String,pub blend_approximation:bool,pub base:Option<String>, pub mask:Option<String>, pub layers:[Option<String>;4],
    pub terrain:bool, pub foliage:bool, pub lightmap:Option<String>, pub terrain_scale:f32, pub bump:Option<(String,String)>,pub parallax:bool,pub bump_from_sampler:bool,pub detail:Option<(String,f32)>,pub clamped:bool,pub shadowless:bool,pub emission:u8, pub mode:u8, pub cutoff:u8,
}
pub struct WorldMesh { pub visual_id:u32,pub sectors:Vec<u16>,pub far_indices:Option<Vec<u32>>,pub mesh:PreviewMesh, pub surface:usize, pub light_uv:Vec<Option<[f32;2]>>, pub vertex_light:Vec<(u8,Option<u8>)> }
pub struct RetailLight{pub position:[f32;3],pub color:[f32;3],pub range:f32,pub direction:[f32;3],pub cone:Option<[f32;2]>,pub attenuation:[f32;3]}
pub struct PortalRecord{pub sectors:[u16;2],pub vertices:Vec<[f32;3]>}
pub struct WorldImpostor{pub id:u32,pub children:Vec<u32>,pub positions:Vec<[f32;3]>,pub uv:Vec<[f32;2]>,pub light:Vec<(u8,u8)>,pub normals:[[f32;3];8],pub texture:String,pub center:[f32;3],pub radius:f32}
pub struct World { pub impostors:Vec<WorldImpostor>,pub hom:Vec<[[f32;3];3]>,pub sector_count:usize,pub portals:Option<Vec<PortalRecord>>,pub meshes:Vec<WorldMesh>, pub surfaces:Vec<Surface>, pub stats:WorldStats,pub lights:Vec<RetailLight> }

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
    pub fn load_world(&self, name:&str)->Result<World,String>{self.load_world_inner(name,true)}
    pub fn load_world_for_session(&self,name:&str)->Result<World,String>{self.load_world_inner(name,std::env::var("XRAY_WORLD_AUDIT").as_deref()==Ok("1"))}
    fn load_world_inner(&self,name:&str,audit_optional:bool)->Result<World,String>{
        level_name(name)?;
        let base=format!("levels\\{name}");
        let bytes=self.level_bytes(&format!("{base}\\level"))?;
        let mut reader=xrf_chunk::ChunkReader::from_vec(bytes).map_err(err)?;
        let chunks=reader.read_children().map_err(err)?;
        let level=LevelFile::read_from_chunks(&chunks).map_err(err)?;
        let visuals=LevelFile::read_visuals_from_chunks(&chunks).map_err(err)?.ok_or("no level visuals")?;
        drop(chunks);drop(reader);
        let lights=level.lights.as_ref().map(|chunk|chunk.lights.iter().filter(|l|matches!(l.kind,1|2)).take(4096).map(|l|RetailLight{position:[l.position.x,l.position.y,l.position.z],color:[l.diffuse.r,l.diffuse.g,l.diffuse.b],range:l.range,direction:[l.direction.x,l.direction.y,l.direction.z],cone:(l.kind==2).then_some([l.theta,l.phi]),attenuation:[l.attenuation_0,l.attenuation_1,l.attenuation_2]}).collect::<Vec<_>>()).unwrap_or_default();
        let (sector_count,portal_count,invalid_portals,sector_drawables,unresolved_sector_links)=audit_topology(&level,&visuals);
        let mut visual_sectors=vec![Vec::<u16>::new();visuals.visuals.len()];
        let portal_records=if sector_count>0&&sector_count<=4096&&portal_count<=16384&&invalid_portals==0&&unresolved_sector_links==0{
            let mut work=0usize;let mut valid=true;
            'sectors:for (id,sector) in level.get_sectors().iter().enumerate(){
                let mut seen=std::collections::BTreeSet::new();let mut pending=vec![sector.root];
                while let Some(index)=pending.pop(){
                    work+=1;if work>2_000_000{valid=false;break 'sectors;}
                    if !seen.insert(index){continue;}
                    let Some(v)=visuals.visuals.get(index as usize)else{valid=false;break 'sectors;};
                    visual_sectors[index as usize].push(id as u16);pending.extend(v.children.iter().copied());
                }
            }
            valid.then(||level.get_portals().iter().map(|p|PortalRecord{sectors:[p.sector_front,p.sector_back],vertices:p.get_polygon().unwrap_or(&[]).iter().map(|v|[v.x,v.y,v.z]).collect()}).collect::<Vec<_>>())
        }else{None};
        let hom_path=format!("{base}\\level.hom");
        let mut hom=Vec::new();
        if self.search.read_size(&hom_path).is_some(){
            match self.read(&hom_path,16*1024*1024).and_then(|b|xrf_level::LevelHomFile::read_from_bytes(b).map_err(err)){
                Ok(h)=>{
                    let valid=h.polygons.iter().filter(|p|p.vertices.iter().all(|v|[v.x,v.y,v.z].iter().all(|x|x.is_finite()&&x.abs()<1.0e6))).count();
                    if h.version==0&&h.polygons.len()<=32768&&(match std::env::var("XRAY_HOM_CULL").as_deref(){Ok("1")=>true,Ok("0")=>false,_=>std::env::var("XRAY_FAST_RENDER").as_deref()==Ok("1")}){
                        // Flag zero is not assumed to be two-sided: the runtime
                        // only considers explicitly flagged double-sided polygons.
                        hom=h.polygons.iter().filter(|p|p.flags==1&&p.vertices.iter().all(|v|[v.x,v.y,v.z].iter().all(|x|x.is_finite()&&x.abs()<1.0e6))).map(|p|p.vertices.map(|v|[v.x,v.y,v.z])).collect();
                    }
                    println!("XRAY_HOM: version={}; triangles={}; finite={valid}; candidates={}",h.version,h.polygons.len(),hom.len());
                }
                Err(e)=>eprintln!("XRAY_HOM: fallback: {e}"),
            }
        }
        let shaders=level.shaders.ok_or("no level shader table")?;
        let geom=LevelGeomSource::open_from_bytes(self.level_bytes(&format!("{base}\\level.geom"))?).map_err(err)?;
        let mut stats=WorldStats{visuals:visuals.visuals.len(),drawable:visuals.count_drawable(),sectors:sector_count,portals:portal_count,invalid_portals,sector_drawables,unresolved_sector_links,impostor_visuals:visuals.visuals.iter().filter(|v|v.lod.as_ref().is_some_and(|l|l.is_ok())).count(),..Default::default()};
        println!("XRAY_SECTORS: sectors={sector_count}; portals={portal_count}; invalid_portals={invalid_portals}; mapped_drawables={sector_drawables}; unresolved_links={unresolved_sector_links}; visibility=frustum_fallback");
        let mut lod_bytes=0usize;let authored_lod=std::env::var("XRAY_AUTHORED_LOD").as_deref()!=Ok("0");
        let fast=format!("{base}\\level.geomx");
        if audit_optional&&self.search.read_size(&fast).is_some(){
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
        if audit_optional&&self.search.read_size(&details).is_some(){
            match self.level_bytes(&details).and_then(|b|LevelDetailsFile::read_from_bytes(b).map_err(err)){
                Ok(d)=>stats.details=Some((d.objects.len(),d.get_planted_slots_count())),
                Err(e)=>eprintln!("detail library unavailable: {e}"),
            }
        }
        println!("XRAY_WORLD_AUDIT: optional_fastpath_and_detail_scan={audit_optional}");
        let mut meshes=Vec::new();let mut used=0usize;
        let mut vertex_cache:BTreeMap<(u32,u32,u32),std::sync::Arc<Vec<xrf_level::LevelVertex>>>=BTreeMap::new();let mut vertex_cache_bytes=0usize;let mut vertex_cache_hits=0usize;
        for (id,v) in visuals.visuals.iter().enumerate(){
            let Some(g)=v.geometry.as_ref() else {continue;};
            let table=match shaders.entries.get(usize::from(v.header.shader_id)){Some(LevelShaderEntry::Reference(r))=>Some((r.shader.clone(),r.textures.clone())),_=>None};
            let (shader,textures)=if let Some(t)=v.texture.as_ref().filter(|t|!t.texture_name.trim().is_empty()&&!t.shader_name.trim().is_empty()){
                let textures=table.as_ref().filter(|(shader,refs)|shader.eq_ignore_ascii_case(&t.shader_name)&&refs.first().is_some_and(|r|r.eq_ignore_ascii_case(&t.texture_name))).map(|(_,refs)|refs.clone()).unwrap_or_else(||vec![t.texture_name.clone()]);
                (t.shader_name.clone(),textures)
            }else{table.unwrap_or_default()};
            let key=(shader,textures);
            let surface=if let Some(&id)=cache.get(&key){id}else{
                let desc=resolver.describe(&key.0,&key.1);
                let locate=|s:&str|scope.locate_texture(&self.search,s);
                let base=desc.find_sampler("normal","s_base").filter(|s|!s.starts_with('$')).and_then(locate)
                    .or_else(||key.1.first().and_then(|s|locate(s)));
                // Ordinary CoP deferred materials bind s_hemi from slot 2.
                // Terrain binds s_lmap from slot 1, with different channel semantics.
                let is_lmap=|s:&str|s.replace('\\',"/").rsplit('/').next().is_some_and(|v|v.to_ascii_lowercase().starts_with("lmap"));
                let hemi_map=desc.find_sampler("normal","s_hemi").and_then(locate).or_else(||key.1.get(2).filter(|s|is_lmap(s)).and_then(|s|locate(s))).or_else(||key.1.iter().find(|s|is_lmap(s)&&s.to_ascii_lowercase().trim_end_matches(".dds").ends_with("_2")).and_then(|s|locate(s)));
                let (mut mode,mut cutoff,blend_approximation)=match desc.draw{
                    XraySurfaceDraw::Opaque=>(0,0,false),
                    XraySurfaceDraw::AlphaTested{reference}=>(1,reference,false),
                    XraySurfaceDraw::Blended{reference}=>(2,reference,false),
                    // Preserve descriptor families; exact authored blend factors may differ
                    // from the independent backend's conventional equations.
                    XraySurfaceDraw::Added{reference,..}=>(5,reference,true),
                    XraySurfaceDraw::Multiplied{..}=>(6,0,true),
                    XraySurfaceDraw::Invisible=>(3,0,false),
                    XraySurfaceDraw::Water{..}=>(4,0,false),
                };
                if mode==0&&foliage_shader(&key.0){mode=1;cutoff=96;}
                let terrain=desc.terrain.is_some() || key.1.first().is_some_and(|s|s.replace('\\',"/").to_ascii_lowercase().starts_with("terrain/"));
                let lightmap=if terrain{desc.find_sampler("normal","s_lmap").and_then(locate).or_else(||key.1.get(1).filter(|s|is_lmap(s)).and_then(|s|locate(s)))}else{hemi_map};
                let mask=desc.terrain.as_ref().and_then(|t|locate(&t.mask)).or_else(||if terrain{desc.find_sampler("normal","s_mask").and_then(locate).or_else(||key.1.first().and_then(|name|locate(&format!("{}_mask",name.trim_end_matches(".dds")))))}else{None});
                let layers=std::array::from_fn(|i|desc.terrain.as_ref().and_then(|t|locate(&t.layers[i].reference)).or_else(||if terrain{desc.find_sampler("normal",["s_dt_r","s_dt_g","s_dt_b","s_dt_a"][i]).and_then(locate)}else{None}));
                let metadata_bump=desc.bump.as_ref().and_then(|b|distinct_pair(locate(&b.bump.reference)?,locate(&b.companion.reference)?));
                let has_metadata=metadata_bump.is_some();
                let parallax=has_metadata&&desc.bump.as_ref().is_some_and(|b|matches!(b.mode,xrf_material::XrayBumpMode::Parallax));
                let bump=metadata_bump.or_else(||{
                    let a=desc.find_sampler("normal","s_bump").filter(|s|!s.starts_with('$')).and_then(locate)?;
                    let b=desc.find_sampler("normal","s_bumpX").filter(|s|!s.starts_with('$')).and_then(locate)?;
                    distinct_pair(a,b)
                });
                let bump_from_sampler=bump.is_some()&&!has_metadata;
                let detail=desc.detail.as_ref().and_then(|d|{if !d.scale.is_finite()||!(0.1..=128.).contains(&d.scale){return None;}Some((locate(&d.reference)?,d.scale))});
                let terrain_scale=detail.as_ref().map(|(_,scale)|*scale).or_else(||{
                    if !terrain{return None;}
                    let reference=key.1.first()?;
                    let material=xrf_material::XrayMaterialResolver::describe_texture(&self.search,&scope,reference);
                    material.detail.as_ref().map(|d|d.scale).filter(|v|v.is_finite()&&(0.1..=128.).contains(v))
                }).unwrap_or(16.);
                let name=key.1.first().cloned().unwrap_or_default();
                let id=surfaces.len();
                let foliage=mode==1&&foliage_shader(&key.0)&&!desc.is_object_lod;
                let emission=desc.emission.map_or(0,|e|if e.get_light()>1.{2}else{1});
                surfaces.push(Surface{name,shader_name:key.0.clone(),blend_approximation,base,mask,layers,terrain,foliage,lightmap,terrain_scale,bump,parallax,bump_from_sampler,detail,mode,cutoff,clamped:desc.is_texture_clamped,shadowless:desc.is_shadowless,emission});
                cache.insert(key,id);id
            };
            if surfaces[surface].mode==3{stats.invisible+=1;continue;}
            let result=(||->Result<WorldMesh,String>{
                if g.vertex_count==0 || g.vertex_count>2_000_000 || g.index_count>6_000_000 {
                    return Err("invalid visual range size".into());
                }
                let vertex_key=(g.vertex_buffer_id,g.vertex_base,g.vertex_count);
                let vertices=if let Some(cached)=vertex_cache.get(&vertex_key){vertex_cache_hits+=1;std::sync::Arc::clone(cached)}else{
                    let decoded=std::sync::Arc::new(geom.read_vertices(g.vertex_buffer_id,g.vertex_base,g.vertex_count).map_err(err)?);
                    let cost=std::mem::size_of_val(decoded.as_slice());
                    if v.tree.is_some()&&cost<=16usize.saturating_mul(1024*1024).saturating_sub(vertex_cache_bytes){vertex_cache_bytes+=cost;vertex_cache.insert(vertex_key,decoded.clone());}
                    decoded
                };
                let indices=geom.read_full_detail_indices(v).map_err(err)?.ok_or("missing indices")?;
                if indices.is_empty()||indices.len()%3!=0||indices.iter().any(|&i|usize::from(i)>=vertices.len()){
                    return Err("invalid triangle range".into());
                }
                let mut positions=Vec::with_capacity(vertices.len());
                let mut uv=Vec::with_capacity(vertices.len());
                let mut light_uv=Vec::with_capacity(vertices.len());let mut vertex_light=Vec::with_capacity(vertices.len());
                let placement=v.get_placement();
                for vertex in vertices.iter() {
                    let p=[vertex.position.x,vertex.position.y,vertex.position.z];
                    let p=match placement.as_ref(){Some(m)=>transform(p,&m.values),None=>p};
                    let t=[vertex.texture_coordinate.x,vertex.texture_coordinate.y];
                    if p.iter().chain(t.iter()).any(|x|!x.is_finite()||x.abs()>1.0e12){return Err("invalid coordinates".into());}
                    positions.push(p);uv.push(t);vertex_light.push((vertex.hemi,vertex.color.as_ref().map(|c|c.sun)));
                    light_uv.push(vertex.lightmap_coordinate.as_ref().map(|t|[t.x,t.y]).filter(|t|t.iter().all(|x|x.is_finite())));
                }
                let far_indices=if surfaces[surface].mode<=1&&!surfaces[surface].terrain&&lod_bytes<8*1024*1024&&authored_lod{
                    v.get_windows(geom.get_file()).ok().flatten().and_then(|windows|{
                        let window=windows.iter().skip(1).filter(|w|w.triangles>0&&usize::from(w.triangles)*3<indices.len()&&usize::from(w.vertices)<=positions.len()&&w.vertices>0).min_by_key(|w|w.triangles)?;
                        let count=u32::from(window.triangles)*3;
                        if window.offset.checked_add(count)? > g.index_count||lod_bytes+count as usize*4>8*1024*1024{return None;}
                        let base=g.index_base.checked_add(window.offset)?;
                        let run=geom.read_indices(g.index_buffer_id,base,count).ok()?;
                        if run.len()!=count as usize||run.iter().any(|&i|i>=window.vertices){return None;}
                        Some(run.into_iter().map(u32::from).collect::<Vec<_>>())
                    })
                }else{None};
                Ok(WorldMesh{visual_id:id as u32,sectors:if portal_records.is_some(){std::mem::take(&mut visual_sectors[id])}else{Vec::new()},far_indices,mesh:PreviewMesh{positions,uv,indices:indices.into_iter().map(u32::from).collect(),texture:surfaces[surface].base.clone()},surface,light_uv,vertex_light})
            })();
            match result{
                Ok(mesh)=>{
                    let extra=mesh.far_indices.as_ref().map_or(0,|i|i.len()*4);
                    if let Some(i)=&mesh.far_indices{lod_bytes+=extra;stats.lod_visuals+=1;stats.lod_triangles_saved+=(mesh.mesh.indices.len()-i.len())/3;}
                    let cost=mesh.mesh.positions.len()*36+mesh.mesh.indices.len()*4+extra;
                    used=used.checked_add(cost).ok_or("geometry budget overflow")?;
                    if used>GEOMETRY_BUDGET*2{return Err("world geometry exceeds 384 MiB budget".into());}
                    stats.triangles+=mesh.mesh.indices.len()/3;stats.loaded+=1;meshes.push(mesh);
                }
                Err(e)=>{stats.skipped+=1;if stats.skipped<=20{eprintln!("visual {id} skipped: {e}");}}
            }
        }
        println!("XRAY_GEOMETRY_CACHE: entries={}; bytes={vertex_cache_bytes}; hits={vertex_cache_hits}",vertex_cache.len());
        drop(vertex_cache);
        if meshes.is_empty(){return Err("no supported world geometry".into());}
        let mut impostors=Vec::new();
        if std::env::var("XRAY_MT_LOD").as_deref()==Ok("1"){
            let loaded=meshes.iter().map(|m|(m.visual_id,m)).collect::<BTreeMap<_,_>>();
            let mut claimed=std::collections::BTreeSet::new();
            for (id,v) in visuals.visuals.iter().enumerate(){
                if impostors.len()>=128{break;}
                let Some(Ok(lod))=&v.lod else{continue;};
                if v.geometry.is_some()||v.children.is_empty(){continue;}
                let mut pending=v.children.clone();let mut seen=std::collections::BTreeSet::new();let mut children=Vec::new();let mut valid=true;
                while let Some(child)=pending.pop(){
                    if !seen.insert(child){continue;}
                    if seen.len()>4096{valid=false;break;}
                    let Some(c)=visuals.visuals.get(child as usize)else{valid=false;break;};
                    if c.lod.is_some(){valid=false;break;}
                    if c.geometry.is_some(){
                        let Some(m)=loaded.get(&child)else{valid=false;break;};
                        if c.tree.is_none()||surfaces[m.surface].mode>1||claimed.contains(&child){valid=false;break;}
                        children.push(child);
                    }
                    pending.extend(c.children.iter().copied());
                }
                if !valid||children.is_empty(){continue;}
                let reference=v.texture.as_ref().map(|t|t.texture_name.as_str()).filter(|s|!s.is_empty()).or_else(||match shaders.entries.get(usize::from(v.header.shader_id)){Some(LevelShaderEntry::Reference(r))=>r.textures.first().map(String::as_str),_=>None});
                let Some(texture)=reference.and_then(|s|scope.locate_texture(&self.search,s))else{continue;};
                let mut positions=Vec::with_capacity(32);let mut uv=Vec::with_capacity(32);let mut light=Vec::with_capacity(32);
                let normals=std::array::from_fn(|i|{let n=lod.facets[i].get_normal();[n.x,n.y,n.z]});
                for facet in &lod.facets{for corner in &facet.vertices{
                    positions.push([corner.position.x,corner.position.y,corner.position.z]);uv.push([corner.texture_coordinate.x,corner.texture_coordinate.y]);light.push(((corner.rgb_hemi>>24) as u8,corner.sun));
                }}
                if positions.iter().flatten().chain(uv.iter().flatten()).chain(normals.iter().flatten()).any(|x|!x.is_finite()||x.abs()>1.0e6)||normals.iter().any(|n|n.iter().map(|x|x*x).sum::<f32>()<0.5){continue;}
                let mut lo=[f32::INFINITY;3];let mut hi=[f32::NEG_INFINITY;3];
                for p in positions.iter().chain(children.iter().flat_map(|id|loaded[id].mesh.positions.iter())){for k in 0..3{lo[k]=lo[k].min(p[k]);hi[k]=hi[k].max(p[k]);}}
                let center=std::array::from_fn(|k|(lo[k]+hi[k])*0.5);
                let radius=(0..3).map(|k|(hi[k]-lo[k]).powi(2)).sum::<f32>().sqrt()*0.5;
                if !radius.is_finite()||radius<=0.||radius>100.{continue;}
                claimed.extend(children.iter().copied());
                impostors.push(WorldImpostor{id:id as u32,children,positions,uv,light,normals,texture,center,radius});
            }
        }
        println!("XRAY_MT_LOD_IMPORT: accepted={}",impostors.len());
        // Record the actual authored shader identifiers rather than treating
        // every successfully loaded surface as an exactly compatible shader.
        let mut shader_counts=BTreeMap::<&str,(usize,usize)>::new();
        for s in &surfaces{
            let entry=shader_counts.entry(s.shader_name.as_str()).or_default();
            entry.0+=1;entry.1+=usize::from(s.blend_approximation);
        }
        println!("XRAY_BUMP_BINDINGS: resolved={}; sampler_fallback={}",surfaces.iter().filter(|s|s.bump.is_some()).count(),surfaces.iter().filter(|s|s.bump_from_sampler).count());
        println!("XRAY_SHADER_AUDIT: distinct={}; surfaces={}; approximate_blends={}",shader_counts.len(),surfaces.len(),surfaces.iter().filter(|s|s.blend_approximation).count());
        for (name,(count,approximate)) in shader_counts.into_iter().take(128){
            println!("XRAY_SHADER_FAMILY: name={name:?}; surfaces={count}; approximate_blends={approximate}");
        }
        Ok(World{impostors,hom,sector_count,portals:portal_records,meshes,surfaces,stats,lights})
    }
}
/// Audit original sector roots and reciprocal portal references without hiding geometry.
fn audit_topology(level:&LevelFile,visuals:&xrf_level::LevelVisualsChunk)->(usize,usize,usize,usize,usize){
    let sectors=level.get_sectors();let portals=level.get_portals();
    let mut invalid=0;let mut links=0;
    for (id,p) in portals.iter().enumerate(){
        let a=usize::from(p.sector_front);let b=usize::from(p.sector_back);
        let polygon=p.is_polygon()&&p.get_polygon().is_some_and(|vs|vs.iter().all(|v|[v.x,v.y,v.z].iter().all(|n|n.is_finite())));
        if a==b||!polygon||a>=sectors.len()||b>=sectors.len()||u16::try_from(id).ok().is_none_or(|id|!sectors[a].portals.contains(&id)||!sectors[b].portals.contains(&id)){invalid+=1;}
    }
    let mut seen=std::collections::BTreeSet::new();let mut pending=Vec::new();
    for (id,sector) in sectors.iter().enumerate(){
        pending.push(sector.root);
        for &p in &sector.portals{
            if portals.get(usize::from(p)).is_none_or(|p|usize::from(p.sector_front)!=id&&usize::from(p.sector_back)!=id){links+=1;}
        }
    }
    let mut mapped=0;
    while let Some(id)=pending.pop(){
        if !seen.insert(id){continue;}
        if let Some(v)=visuals.visuals.get(id as usize){
            if v.is_drawable(){mapped+=1;}
            pending.extend(v.children.iter().copied());
        }else{links+=1;}
    }
    (sectors.len(),portals.len(),invalid,mapped,links)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn level_names(){assert!(level_name("zaton").is_ok());assert!(level_name("jupiter_underground").is_ok());assert!(level_name("../zaton").is_err());}
    #[test]fn tree_translation(){let m=[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,12.,3.,-4.,1.];assert_eq!(transform([1.,2.,3.],&m),[13.,5.,-1.]);}
}


pub struct CollisionData {
    pub vertices:Vec<[f32;3]>,
    pub faces:Vec<[u32;3]>,pub sectors:Vec<u16>,pub materials:Vec<u16>,
    pub candidates:Vec<[f32;3]>,
}
impl Installation {
    pub fn game_materials(&self)->Result<Vec<(u16,[f32;6])>,String>{
        let file=xrf_gamemtl::GameMtlFile::read_from_bytes(self.read("gamemtl.xr",8*1024*1024)?).map_err(err)?;
        if file.materials.len()>16384{return Err("game material budget".into());}
        Ok(file.materials.into_iter().filter_map(|m|{
            let id=u16::try_from(m.id).ok().filter(|v|*v<16384)?;
            Some((id,[m.ph_friction,m.ph_damping,m.ph_spring,m.ph_bouncing,m.flotation_factor.unwrap_or(1.),m.sound_occlusion_factor]))
        }).collect())
    }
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
        let sectors=geometry.get_faces().iter().map(|f|f.sector).collect();
        let materials=geometry.get_faces().iter().map(|f|f.material).collect();
        drop(geometry);
        let game=format!("{base}\\level.game");
        let candidates=if self.search.read_size(&game).is_some(){
            match self.level_bytes(&game).and_then(|b|xrf_level::LevelGameFile::read_from_bytes(b).map_err(err)){
                Ok(g)=>g.rpoints.iter().take(4096).map(|p|[p.position.x,p.position.y,p.position.z]).collect(),
                Err(e)=>{eprintln!("optional respawn candidates unavailable: {e}");Vec::new()}
            }
        }else{Vec::new()};
        Ok(CollisionData{vertices,faces,sectors,materials,candidates})
    }
}

fn distinct_pair(a:String,b:String)->Option<(String,String)>{
    (!a.is_empty()&&!b.is_empty()&&!a.starts_with('$')&&!b.starts_with('$')&&!a.replace('\\',"/").eq_ignore_ascii_case(&b.replace('\\',"/"))).then_some((a,b))
}
#[cfg(test)]
#[test]fn bump_pair_requires_two_distinct_real_bindings(){
    assert!(distinct_pair("textures\\a.dds".into(),"TEXTURES/a.dds".into()).is_none());
    assert!(distinct_pair("textures/a.dds".into(),"$rt".into()).is_none());
    assert!(distinct_pair("textures/a.dds".into(),"textures/b.dds".into()).is_some());
}
fn foliage_shader(name:&str)->bool{
    let s=name.replace('\\',"/").to_ascii_lowercase();
    s.split('/').any(|p|p.starts_with("tree")||p.starts_with("flora")||p.starts_with("foliage")||p.starts_with("leaf"))
}
#[cfg(test)]
mod foliage_tests{use super::*;#[test]fn foliage_names(){assert!(foliage_shader("flora\\tree"));assert!(!foliage_shader("default"));}}

impl Installation{
    /// Model materials use the shared THM descriptor. Resolve real inputs only;
    /// never infer normals from diffuse pixels or substitute a guessed path.
    pub fn model_bump_pair(&self,path:&str)->Option<(String,String)>{
        let normalized=path.replace('\\',"/").to_ascii_lowercase();
        let name=normalized.strip_prefix("textures/")?.strip_suffix(".dds")?;
        if name.is_empty()||name.len()>256{return None;}
        let scope=XrayTextureScope::shared();
        let desc=xrf_material::XrayMaterialResolver::describe_texture(&self.search,&scope,name);
        let (a,b)=desc.declared_bump_pair()?;
        distinct_pair(scope.locate_texture(&self.search,a)?,scope.locate_texture(&self.search,b)?)
    }
}
