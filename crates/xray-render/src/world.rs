//! CPU-side batching and texture budget for the first world preview.
use crate::{Mesh,Material,Scene,Texture,Vertex};
use std::collections::BTreeMap;

pub struct Part {pub vertices:Vec<Vertex>,pub indices:Vec<u32>,pub texture:String}
pub fn texture_path(name:&str)->String{
    let name=name.replace('\\',"/").to_ascii_lowercase();
    let prefix=if name.starts_with("textures/"){""}else{"textures/"};
    let suffix=if name.ends_with(".dds"){""}else{".dds"};
    format!("{prefix}{name}{suffix}")
}
pub fn shrink(t:Texture,max_side:u32)->Result<Texture,String>{
    t.validate()?;
    if max_side==0{return Err("zero texture limit".into());}
    if t.width.max(t.height)<=max_side{return Ok(t);}
    let w=(u64::from(t.width)*u64::from(max_side)/u64::from(t.width.max(t.height))).max(1) as u32;
    let h=(u64::from(t.height)*u64::from(max_side)/u64::from(t.width.max(t.height))).max(1) as u32;
    let mut rgba=Vec::with_capacity((w*h*4) as usize);
    for y in 0..h{for x in 0..w{
        let sx=u64::from(x)*u64::from(t.width)/u64::from(w);
        let sy=u64::from(y)*u64::from(t.height)/u64::from(h);
        let i=((sy*u64::from(t.width)+sx)*4) as usize;
        rgba.extend_from_slice(&t.rgba[i..i+4]);
    }}
    Ok(Texture{width:w,height:h,rgba})
}
pub fn batch(parts:Vec<Part>,mut load:impl FnMut(&str)->Result<Texture,String>)->Result<(Scene,usize),String>{
    let mut groups:BTreeMap<String,Vec<Part>>=BTreeMap::new();
    for p in parts{groups.entry(p.texture.clone()).or_default().push(p);}
    let mut meshes=Vec::new();let mut missing=0;let mut tex_bytes=0usize;
    for (name,parts) in groups {
        let mut vertices=Vec::new();let mut indices=Vec::new();
        for p in parts{
            let base=u32::try_from(vertices.len()).map_err(|_|"vertex count overflow")?;
            if p.vertices.is_empty()||p.indices.is_empty()||p.indices.len()%3!=0||p.indices.iter().any(|&i|i as usize>=p.vertices.len()){
                return Err("invalid world part".into());
            }
            if vertices.len()+p.vertices.len()>2_000_000||indices.len()+p.indices.len()>6_000_000{
                return Err("material batch exceeds mesh limit".into());
            }
            indices.extend(p.indices.into_iter().map(|i|i+base));vertices.extend(p.vertices);
        }
        let texture=if name.is_empty(){Texture::white()}else{
            match load(&name).and_then(|t|shrink(t,256)){
                Ok(t) if tex_bytes+t.rgba.len()<=96*1024*1024=>t,
                Ok(_)=>{missing+=1;Texture::white()},
                Err(e)=>{missing+=1;if missing<=20{eprintln!("texture {name}: {e}");}Texture::white()}
            }
        };
        tex_bytes+=texture.rgba.len();
        meshes.push(Mesh{vertices,indices,material:Material{name,texture}});
    }
    let scene=Scene{meshes};scene.bounds()?;
    println!("World batches: {}; texture bytes: {tex_bytes}; fallback materials: {missing}",scene.meshes.len());
    Ok((scene,missing))
}
#[cfg(test)]
mod tests{
    use super::*;
    fn part()->Part{Part{vertices:vec![Vertex{position:[0.,0.,0.],uv:[0.,0.]};3],indices:vec![0,1,2],texture:"x".into()}}
    #[test]fn batches_rebase(){let(s,_)=batch(vec![part(),part()],|_|Ok(Texture::white())).unwrap();assert_eq!(s.meshes[0].indices,[0,1,2,3,4,5]);}
    #[test]fn bad_index(){let mut p=part();p.indices[1]=5;assert!(batch(vec![p],|_|Ok(Texture::white())).is_err());}
    #[test]fn shrink_preserves_aspect(){let t=shrink(Texture{width:8,height:4,rgba:vec![1;128]},4).unwrap();assert_eq!((t.width,t.height,t.rgba.len()),(4,2,32));}
    #[test]fn path_normalization(){assert_eq!(texture_path("Textures\\A.DDS"),"textures/a.dds");}
}
