use xray_rust::{render::{Scene,Mesh,Vertex,Material,DrawMode,Texture,world::{Quality,shrink}},physics::Session,upstream::native::{Installation,decode_texture,MAX_RESOURCE}};
use std::collections::BTreeMap;
pub fn attach(install:&Installation,level:&str,scene:&mut Scene,session:&Session,quality:Quality)->Result<(),String>{
    let (radius,count)=match quality{Quality::Low=>(35.,2200),Quality::Medium=>(50.,4500),Quality::High=>(75.,8000)};
    let data=install.detail_preview(level,session.player.feet,radius,count)?;
    let budget=scene.remaining_bytes().min(12*1024*1024);
    let mut groups=BTreeMap::<usize,(Vec<Vertex>,Vec<u32>)>::new();let mut geometry=0usize;let mut planted=0;
    for p in &data.plants{
        let Some(m)=data.models[p.model].as_ref() else{continue;};
        let cost=m.positions.len()*std::mem::size_of::<Vertex>()+m.indices.len()*4;
        if geometry+cost>budget.saturating_sub(4*1024*1024){break;}
        let Some(base)=session.world.detail_ground(p.position,p.height) else{continue;};
        let (vertices,indices)=groups.entry(p.model).or_default();
        if vertices.len()+m.positions.len()>2_000_000||indices.len()+m.indices.len()>6_000_000{continue;}
        let offset=vertices.len() as u32;let (s,c)=p.yaw.sin_cos();
        vertices.extend(m.positions.iter().zip(&m.uv).map(|(v,uv)|Vertex{
            position:[base[0]+p.scale*(c*v[0]+s*v[2]),base[1]+p.scale*v[1],base[2]+p.scale*(-s*v[0]+c*v[2])],
            uv:*uv,light:p.light}));
        indices.extend(m.indices.iter().map(|i|offset+*i));geometry+=cost;planted+=1;
    }
    let mut texture_bytes=0;let mut drawn=0;
    for (id,(vertices,indices)) in groups{
        if scene.meshes.len()>=4096{break;}
        let Some(path)=data.models[id].as_ref().and_then(|m|m.texture.as_deref()) else{continue;};
        let Ok(t)=install.read(path,MAX_RESOURCE).and_then(|b|decode_texture(&b,0)).and_then(|t|shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},128)) else{continue;};
        let cost=vertices.len()*std::mem::size_of::<Vertex>()+indices.len()*4+t.rgba.len();
        if cost>scene.remaining_bytes()||texture_bytes+t.rgba.len()>4*1024*1024{continue;}
        let mesh=Mesh{vertices,indices,material:Material{name:path.into(),texture:t,mode:DrawMode::Cutout(96)}};
        if mesh.validate().is_ok(){texture_bytes+=mesh.material.texture.rgba.len();scene.meshes.push(mesh);drawn+=1;}
    }
    println!("XRAY_DETAILS: planted_slots={}; sampled_instances={planted}; rendered_batches={drawn}; radius={radius}; geometry_bytes={geometry}",data.planted_slots);
    Ok(())
}
