//! Opt-in bounded preview of authored placed objects.
use xray_rust::{game::{Kind,Entity},render::{Mesh,Material,DrawMode,Vertex,Texture,Scene,world::shrink,gpu::DoorPreview},physics::Session,upstream::native::{Installation,PreviewMesh,decode_texture,MAX_RESOURCE}};
use std::{collections::BTreeMap,sync::Arc};

pub(crate) fn mesh(install:&Installation,p:&PreviewMesh,e:Option<&Entity>,cache:&mut BTreeMap<String,Arc<Texture>>,used:&mut usize)->Result<Mesh,String>{
    let path=p.texture.as_deref().map(xray_rust::render::world::texture_path).unwrap_or_default();
    let texture=if path.is_empty(){Texture::white()}else{
        if !cache.contains_key(&path){
            let t=install.read(&path,MAX_RESOURCE).and_then(|b|decode_texture(&b,0)).and_then(|t|shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},256));
            let t=match t{Ok(t) if *used+t.rgba.len()<=16*1024*1024=>t,_=>Texture::white()};
            *used+=t.rgba.len();cache.insert(path.clone(),Arc::new(t));
        }
        let t=&cache[&path];Texture{width:t.width,height:t.height,rgba:t.rgba.clone()}
    };
    let vertices=p.positions.iter().copied().zip(p.uv.iter().copied()).map(|(position,uv)|Vertex{
        position:e.map(|e|e.transform_point(position)).unwrap_or(position),uv,light:1.
    }).collect();
    let mode=if texture.rgba.chunks_exact(4).any(|p|p[3]<32)&&texture.rgba.chunks_exact(4).any(|p|p[3]>200){DrawMode::Cutout(96)}else{DrawMode::Opaque};
    let m=Mesh{vertices,indices:p.indices.clone(),material:Material{name:path,texture,mode}};
    m.validate()?;Ok(m)
}
pub fn animation_scene(install:&Installation,parts:&[PreviewMesh])->Result<Scene,String>{
    let mut cache=BTreeMap::new();let mut bytes=0;
    let meshes=parts.iter().map(|p|mesh(install,p,None,&mut cache,&mut bytes)).collect::<Result<Vec<_>,_>>()?;
    let scene=Scene{impostors:Default::default(),impostor_meshes:Default::default(),archive:None,hom:Vec::new(),topology:None,mesh_sectors:Default::default(),lod:Default::default(),meshes,normal_maps:Default::default(),surface_properties:Default::default(),lights:Vec::new(),detail_maps:Default::default(),height_maps:Default::default()};scene.bounds()?;Ok(scene)
}
pub fn populate(install:&Installation,level:&str,scene:&mut Scene,session:&mut Session)->Result<Vec<DoorPreview>,String>{
    populate_mode(install,level,scene,session,false)
}
pub fn populate_mode(install:&Installation,level:&str,scene:&mut Scene,session:&mut Session,unified:bool)->Result<Vec<DoorPreview>,String>{
    let first_model=scene.meshes.len();
    let budget=scene.remaining_bytes().min(32*1024*1024);
    let mut report=install.load_entities(level)?;
    let center=session.player.feet;
    report.registry.activate(center,1_000_000.);
    let mut models:BTreeMap<String,Option<Arc<Vec<PreviewMesh>>>>=BTreeMap::new();
    let mut textures=BTreeMap::new();let mut texture_bytes=0;
    let mut model_bytes=0usize;let mut added_bytes=0usize;
    let mut doors=Vec::new();let mut added=0;let mut npcs=0;let mut failed=0;let mut proxies=0;
    let mut entities=report.registry.iter().filter(|e|e.drawable()&&(!unified||matches!(e.kind,Kind::Prop|Kind::Door))).collect::<Vec<_>>();
    println!("XRAY_OBJECT_CANDIDATES: candidates={}; attached_props={}; budget={budget}",entities.len(),report.registry.iter().filter(|e|e.attached&&matches!(e.kind,Kind::Prop|Kind::Door)).count());
    let dist=|e:&Entity|e.position.iter().zip(center).map(|(a,b)|(a-b).powi(2)).sum::<f32>();
    entities.sort_by(|a,b|dist(a).total_cmp(&dist(b)));
    if let Some(e)=entities.first(){println!("XRAY_OBJECT_NEAREST: distance={:.1}",dist(e).sqrt());}
    for e in entities.into_iter().take(256){
        let reference=e.visual.as_deref().unwrap_or_default();
        let path=match install.resolve_model(reference){Ok(p)=>p,Err(err)=>{failed+=1;if failed<=8{println!("XRAY_OBJECT_SKIP: {}: {err}",e.section);}continue;}};
        if !models.contains_key(&path){
            let value=install.object_meshes(&path).ok().and_then(|parts|{
                let cost:usize=parts.iter().map(|p|p.positions.len()*20+p.indices.len()*4).sum();
                if model_bytes+cost>32*1024*1024{return None;}
                model_bytes+=cost;Some(Arc::new(parts))
            });models.insert(path.clone(),value);
        }
        let Some(parts)=models.get(&path).and_then(|p|p.as_ref()) else{failed+=1;continue;};
        let ms=match parts.iter().map(|p|mesh(install,p,Some(e),&mut textures,&mut texture_bytes)).collect::<Result<Vec<_>,_>>(){Ok(m)=>m,Err(_)=>{failed+=1;continue;}};
        let cost:usize=ms.iter().map(|m|m.vertices.len()*std::mem::size_of::<Vertex>()+m.indices.len()*4+m.material.texture.rgba.len()).sum();
        if added_bytes+cost>budget||scene.meshes.len()+ms.len()>4096{failed+=1;continue;}
        let mut min=[f32::INFINITY;3];let mut max=[f32::NEG_INFINITY;3];
        for v in ms.iter().flat_map(|m|m.vertices.iter()){for i in 0..3{min[i]=min[i].min(v.position[i]);max[i]=max[i].max(v.position[i]);}}
        let base=scene.meshes.len();
        if e.solid_proxy()&&!session.world.player_overlaps_box(&session.player,min,max){
            if let Ok(collider)=session.world.add_object_box(min,max){
                proxies+=1;
                if e.kind==Kind::Door{doors.push(DoorPreview{id:e.id,min,max,meshes:(base..base+ms.len()).collect(),collider,open:false});}
            }
        }
        added_bytes+=cost;scene.meshes.extend(ms);added+=1;
        if e.kind==Kind::Npc{npcs+=1;}
    }
    attach_model_normals(install,scene,first_model);
    scene.bounds()?;
    println!("XRAY_OBJECTS: loaded={added}; explicit_npcs={npcs}; proxies={proxies}; doors={}; skipped={failed}; global_spawn_count={}; unreadable_global={}; invalid={}",doors.len(),report.total,report.skipped,report.invalid);
    Ok(doors)
}

/// Share resolved model bump maps by normalized diffuse path. The small
/// optional budget is separate from world materials and leaves mesh layout intact.
pub(crate) fn attach_model_normals(install:&Installation,scene:&mut Scene,first:usize){
    if std::env::var("XRAY_DISABLE_BUMP").as_deref()==Ok("1"){return;}
    let limit=scene.remaining_bytes().min(4*1024*1024);let mut used=0usize;
    let keys=scene.meshes.iter().skip(first).filter(|m|!m.material.mode.transparent()).map(|m|m.material.name.clone()).filter(|n|n.starts_with("textures/")).collect::<std::collections::BTreeSet<_>>();
    let mut pairs=BTreeMap::<(String,String),Option<Arc<Texture>>>::new();let mut count=0;
    let read=|p:&str|install.read(p,MAX_RESOURCE).and_then(|b|decode_texture(&b,0)).map(|t|Texture{width:t.width,height:t.height,rgba:t.pixels});
    for key in keys{
        if scene.normal_maps.contains_key(&key)||used>=limit{continue;}
        let Some(pair)=install.model_bump_pair(&key)else{continue;};
        if !pairs.contains_key(&pair){
            let t=read(&pair.0).and_then(|n|read(&pair.1).and_then(|e|xray_rust::render::normal::decode_pair(&n,&e))).and_then(|t|shrink(t,128)).ok().filter(|t|used+t.rgba.len()<=limit).map(Arc::new);
            if let Some(t)=&t{used+=t.rgba.len();}pairs.insert(pair.clone(),t);
        }
        if let Some(t)=pairs.get(&pair).and_then(Option::as_ref){scene.normal_maps.insert(key,t.clone());count+=1;}
    }
    println!("XRAY_MODEL_NORMALS: surfaces={count}; bytes={used}; budget={limit}");
}
