use xray_rust::{render::{Mesh,Vertex,Material,DrawMode,Texture,world::{Quality,shrink},gpu::grass::GrassStream},physics::Session,upstream::native::{Installation,decode_texture,MAX_RESOURCE}};
use std::collections::BTreeMap;
pub fn create(install:&Installation,level:&str,quality:Quality,remaining:usize)->Result<GrassStream,String>{
    let (radius,count)=match quality{Quality::Low=>(42.,2800),Quality::Medium=>(60.,5000),Quality::High=>(85.,8500)};
    let data=install.detail_source(level)?;
    let budget=remaining.min(12*1024*1024);
    let mut textures=BTreeMap::new();let mut texture_bytes=0;
    let mut bend_bounds=BTreeMap::new();
    for (id,m) in data.models.iter().enumerate(){
        let Some(path)=m.as_ref().and_then(|m|m.texture.as_deref()) else{continue;};
        let Ok(t)=install.decoded_texture(path,0).and_then(|t|shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},128)) else{continue;};
        if texture_bytes+t.rgba.len()>4*1024*1024||texture_bytes+t.rgba.len()>budget/3{continue;}
        let Some(model)=m.as_ref() else{continue;};
        let min_y=model.positions.iter().map(|v|v[1]).fold(f32::INFINITY,f32::min);
        let max_y=model.positions.iter().map(|v|v[1]).fold(f32::NEG_INFINITY,f32::max);
        bend_bounds.insert(id,(min_y,(max_y-min_y).max(0.01)));
        texture_bytes+=t.rgba.len();textures.insert(id,t);
    }
    println!("XRAY_DETAILS_SOURCE: planted_slots={}; models={}; texture_bytes={texture_bytes}; radius={radius}",data.planted_slots,textures.len());
    Ok(GrassStream::new(12.,Box::new(move |session:&Session|{
        let plants=data.sample(session.player.feet,radius,count)?;
        let mut groups=BTreeMap::<usize,(Vec<Vertex>,Vec<u32>)>::new();let mut geometry=0usize;
        for p in &plants{
            let Some(m)=data.models.get(p.model).and_then(Option::as_ref) else{continue;};
            let Some(&(min_y,height))=bend_bounds.get(&p.model) else{continue;};
            let cost=m.positions.len()*std::mem::size_of::<Vertex>()+m.indices.len()*4;
            if geometry+cost>budget.saturating_sub(texture_bytes){break;}
            let Some(base)=session.world.detail_ground(p.position,p.height) else{continue;};
            let (vertices,indices)=groups.entry(p.model).or_default();
            if vertices.len()+m.positions.len()>2_000_000||indices.len()+m.indices.len()>6_000_000{continue;}
            let offset=vertices.len() as u32;let (s,c)=p.yaw.sin_cos();
            vertices.extend(m.positions.iter().zip(&m.uv).map(|(v,uv)|{
                let bend=((v[1]-min_y)/height).clamp(0.,1.);
                // Negative light packs the bend weight in the integer part and
                // the original light in the fractional part for grass only.
                Vertex{position:[base[0]+p.scale*(c*v[0]+s*v[2]),base[1]+p.scale*v[1],base[2]+p.scale*(-s*v[0]+c*v[2])],
                    uv:*uv,light:-(1.+(bend*255.).round()+p.light.clamp(0.,1.)*0.5)}
            }));
            indices.extend(m.indices.iter().map(|i|offset+*i));geometry+=cost;
        }
        let mut meshes=Vec::new();
        for (id,(vertices,indices)) in groups{
            let Some(t)=textures.get(&id)else{continue;};
            let m=Mesh{vertices,indices,material:Material{name:format!("grass:{id}"),texture:Texture{width:t.width,height:t.height,rgba:t.rgba.clone()},mode:DrawMode::Cutout(96)}};
            m.validate()?;meshes.push(m);
        }
        Ok(meshes)
    })))
}
