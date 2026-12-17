//! CPU-side batching and texture budget for the first world preview.
use crate::{Mesh,Material,Scene,Texture,Vertex,DrawMode};
use std::collections::BTreeMap;

pub struct Part {pub impostor:Option<u32>,pub sectors:Vec<u16>,pub vertices:Vec<Vertex>,pub indices:Vec<u32>,pub texture:String,pub mode:DrawMode,pub far_indices:Option<Vec<u32>>}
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
    shrink_ref(&t,max_side)
}
pub fn shrink_ref(t:&Texture,max_side:u32)->Result<Texture,String>{
    t.validate()?;
    if max_side==0{return Err("zero texture limit".into());}
    if t.width.max(t.height)<=max_side{return Ok(Texture{width:t.width,height:t.height,rgba:t.rgba.clone()});}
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
#[derive(Clone,Copy,Debug)]
pub enum Quality { Low,Medium,High }
impl Quality {
    pub fn parse(s:&str)->Result<Self,String>{match s{"low"=>Ok(Self::Low),"medium"=>Ok(Self::Medium),"high"=>Ok(Self::High),_=>Err("quality must be low, medium or high".into())}}
    pub fn side(self)->u32{match self{Self::Low=>256,Self::Medium=>512,Self::High=>1024}}
    pub fn terrain_side(self)->u32{match self{Self::Low=>512,Self::Medium|Self::High=>1024}}
    pub fn normal_side(self)->u32{match self{Self::Low=>128,Self::Medium=>256,Self::High=>512}}
    pub fn normal_budget(self)->usize{(match self{Self::Low=>8,Self::Medium=>16,Self::High=>24})*1024*1024}
    pub fn budget(self)->usize{(match self{Self::Low=>96,Self::Medium=>128,Self::High=>160})*1024*1024}
}
pub fn batch(parts:Vec<Part>,load:impl FnMut(&str)->Result<Texture,String>)->Result<(Scene,usize),String>{
    batch_quality(parts,Quality::Low,load)
}
pub fn batch_quality(parts:Vec<Part>,quality:Quality,mut load:impl FnMut(&str)->Result<Texture,String>)->Result<(Scene,usize),String>{
    batch_quality_sized(parts,quality,|name,_|load(name))
}
pub fn batch_quality_sized(parts:Vec<Part>,quality:Quality,mut load:impl FnMut(&str,u32)->Result<Texture,String>)->Result<(Scene,usize),String>{
    let mut groups:BTreeMap<(String,DrawMode),Vec<Part>>=BTreeMap::new();
    for p in parts{groups.entry((p.texture.clone(),p.mode)).or_default().push(p);}
    let mut meshes=Vec::new();let mut mesh_sectors=BTreeMap::new();let mut lod= BTreeMap::new();let mut missing=0;let mut resized=0;let mut tex_bytes=0usize;
    let mut groups=groups.into_iter().collect::<Vec<_>>();
    groups.sort_by_key(|((name,_),_)|!name.starts_with("terrain:"));
    let mut remaining=groups.len();
    for ((name,mode),parts) in groups {
        let vertex_count=parts.iter().try_fold(0usize,|sum,p|sum.checked_add(p.vertices.len())).ok_or("batch vertex overflow")?;
        let index_count=parts.iter().try_fold(0usize,|sum,p|sum.checked_add(p.indices.len())).ok_or("batch index overflow")?;
        if vertex_count>2_000_000||index_count>6_000_000{return Err("invalid batch mesh counts".into());}
        let mut vertices=Vec::new();let mut indices=Vec::new();
        vertices.try_reserve_exact(vertex_count).map_err(|_|"batch vertex allocation failed")?;
        indices.try_reserve_exact(index_count).map_err(|_|"batch index allocation failed")?;
        let mut spans=Vec::new();let mut sectors=std::collections::BTreeSet::new();let mut mapped=true;
        for p in parts{
            if p.sectors.is_empty(){mapped=false;}else{sectors.extend(p.sectors.iter().copied());}
            let base=u32::try_from(vertices.len()).map_err(|_|"vertex count overflow")?;
            if p.vertices.is_empty()||p.indices.is_empty()||p.indices.len()%3!=0||p.indices.iter().any(|&i|i as usize>=p.vertices.len()){
                return Err("invalid world part".into());
            }
            if vertices.len()+p.vertices.len()>2_000_000||indices.len()+p.indices.len()>6_000_000{
                return Err("material batch exceeds mesh limit".into());
            }
            let start=indices.len() as u32;
            let far=p.far_indices.filter(|f|!mode.transparent()&&!f.is_empty()&&f.len()%3==0&&f.len()<p.indices.len()&&f.iter().all(|&i|(i as usize)<p.vertices.len())).unwrap_or_default();
            if !mode.transparent()&&(!far.is_empty()||p.impostor.is_some()){
                spans.push(crate::LodSpan{near:start..start+p.indices.len() as u32,far:far.into_iter().map(|i|i+base).collect(),impostor:p.impostor});
            }
            indices.extend(p.indices.into_iter().map(|i|i+base));vertices.extend(p.vertices);
        }
        let texture=if name.is_empty(){Texture::white()}else{
            let cap=if name.starts_with("terrain:"){quality.terrain_side().min(texture_side(1024,quality.budget().saturating_sub(tex_bytes),1))}else{texture_side(quality.side(),quality.budget().saturating_sub(tex_bytes),remaining)};
            match load(&name,cap).and_then(|t|{if t.width.max(t.height)>cap{resized+=1;}shrink(t,cap)}){
                Ok(t) if tex_bytes+t.rgba.len()<=quality.budget()=>t,
                Ok(_)=>{missing+=1;Texture::white()},
                Err(e)=>{missing+=1;if missing<=20{eprintln!("texture {name}: {e}");}Texture::white()}
            }
        };
        remaining=remaining.saturating_sub(1);
        tex_bytes+=texture.rgba.len();
        if mapped&&!sectors.is_empty(){mesh_sectors.insert(meshes.len(),sectors.into_iter().collect());}
        if !spans.is_empty(){lod.insert(meshes.len(),spans);}
        meshes.push(Mesh{vertices,indices,material:Material{name,texture,mode}});
    }
    let scene=Scene{impostors:Default::default(),impostor_meshes:Default::default(),archive:None,hom:Vec::new(),topology:None,mesh_sectors,lod,meshes,normal_maps:Default::default(),surface_properties:Default::default(),lights:Vec::new(),detail_maps:Default::default(),height_maps:Default::default()};scene.bounds()?;
    println!("World batches: {}; texture bytes: {tex_bytes}; fallback materials: {missing}; downscaled materials: {resized}",scene.meshes.len());
    Ok((scene,missing))
}
#[cfg(test)]
mod tests{
    use super::*;
    fn part()->Part{Part{impostor:None,sectors:Vec::new(),vertices:vec![Vertex{position:[0.,0.,0.],uv:[0.,0.],light:1.};3],indices:vec![0,1,2],texture:"x".into(),mode:DrawMode::Opaque,far_indices:None}}
    #[test]fn loader_receives_final_material_cap(){
        let mut caps=Vec::new();
        batch_quality_sized(vec![part()],Quality::Low,|name,cap|{assert_eq!(name,"x");caps.push(cap);Ok(Texture::white())}).unwrap();
        assert_eq!(caps,vec![256]);
    }
    #[test]fn batches_rebase(){let(s,_)=batch(vec![part(),part()],|_|Ok(Texture::white())).unwrap();assert_eq!(s.meshes[0].indices,[0,1,2,3,4,5]);}
    #[test]fn bad_index(){let mut p=part();p.indices[1]=5;assert!(batch(vec![p],|_|Ok(Texture::white())).is_err());}
    #[test]fn borrowed_shrink_preserves_source(){let t=Texture{width:128,height:64,rgba:vec![7;128*64*4]};let low=shrink_ref(&t,64).unwrap();assert_eq!((low.width,low.height),(64,32));assert_eq!(t.rgba.len(),128*64*4);assert!(low.rgba.iter().all(|&b|b==7));}
    #[test]fn shrink_preserves_aspect(){let t=shrink(Texture{width:8,height:4,rgba:vec![1;128]},4).unwrap();assert_eq!((t.width,t.height,t.rgba.len()),(4,2,32));}
    #[test]fn paired_light_channels_match_scalar(){
        let t=Texture{width:2,height:2,rgba:(0..16).map(|n|n*13).collect()};
        for uv in [[0.,0.],[0.33,0.73],[1.,1.],[-1.,2.]]{assert_eq!(light_channels(&t,uv,[3,1]),[light_channel(&t,uv,3),light_channel(&t,uv,1)]);}
    }
    #[test]fn path_normalization(){assert_eq!(texture_path("Textures\\A.DDS"),"textures/a.dds");}
}


/// Nearest lookup with explicit wrapping/clamping. Inputs are validated by callers.
fn pixel(t:&Texture,uv:[f32;2],repeat:bool)->[u8;4]{
    let coord=|u:f32,n:u32|{
        let u=if repeat{u.rem_euclid(1.)}else{u.clamp(0.,1.)};
        ((u*n as f32) as u32).min(n-1)
    };
    let i=(coord(uv[1],t.height)*t.width+coord(uv[0],t.width)) as usize*4;
    t.rgba[i..i+4].try_into().unwrap()
}
/// Preview approximation of hemisphere occlusion; not the retail light equation.
pub fn hemi(t:&Texture,uv:[f32;2])->f32{
    // Interpolate texel centers in the original lightmap coordinate domain.
    let x=uv[0].clamp(0.,1.)*t.width as f32-0.5;
    let y=uv[1].clamp(0.,1.)*t.height as f32-0.5;
    let i=x.floor() as i32;let j=y.floor() as i32;
    let a=x-x.floor();let b=y-y.floor();
    let at=|xx:i32,yy:i32|f32::from(t.rgba[((yy.clamp(0,t.height as i32-1) as u32*t.width+xx.clamp(0,t.width as i32-1) as u32)*4+3) as usize]);
    let v=(at(i,j)*(1.-a)+at(i+1,j)*a)*(1.-b)+(at(i,j+1)*(1.-a)+at(i+1,j+1)*a)*b;
    0.35+0.65*v/255.
}
/// Bake an RGBA terrain mask and up to four original diffuse layers into one texture.
/// CPU fallback for unavailable GPU layers; no layer normals. Tiling uses the supplied scale.
pub fn terrain(base:Option<&Texture>,mask:&Texture,layers:[Option<&Texture>;4],side:u32)->Result<Texture,String>{terrain_with_scale(base,mask,layers,side,16.)}
pub fn terrain_with_scale(base:Option<&Texture>,mask:&Texture,layers:[Option<&Texture>;4],side:u32,scale:f32)->Result<Texture,String>{
    mask.validate()?;if let Some(t)=base{t.validate()?;}
    for t in layers.iter().flatten(){t.validate()?;}
    if side==0||side>1024||!scale.is_finite()||!(0.1..=128.).contains(&scale){return Err("invalid terrain bake size or scale".into());}
    if layers.iter().all(Option::is_none){return Err("no terrain layers".into());}
    let mut rgba=Vec::with_capacity((side*side*4) as usize);
    for y in 0..side{for x in 0..side{
        let uv=[(x as f32+0.5)/side as f32,(y as f32+0.5)/side as f32];
        let weights=sample_channels(mask,uv,[0,1,2,3]);
        let sample_detail=|t:&Texture,uv:[f32;2]|-> [f32;4]{
            let x=uv[0].rem_euclid(1.)*t.width as f32-0.5;
            let y=uv[1].rem_euclid(1.)*t.height as f32-0.5;
            let x0=x.floor() as i32;let y0=y.floor() as i32;
            let a=x-x.floor();let b=y-y.floor();
            let at=|xx:i32,yy:i32,k:usize|f32::from(t.rgba[((yy.rem_euclid(t.height as i32) as u32*t.width+xx.rem_euclid(t.width as i32) as u32)*4) as usize+k]);
            std::array::from_fn(|k|(at(x0,y0,k)*(1.-a)+at(x0+1,y0,k)*a)*(1.-b)+(at(x0,y0+1,k)*(1.-a)+at(x0+1,y0+1,k)*a)*b)
        };
        let mut sum=0.;let mut rgb=[0.;3];
        for i in 0..4{if let Some(t)=layers[i]{
            let c=sample_detail(t,[uv[0]*scale,uv[1]*scale]);let w=weights[i];sum+=w;
            for k in 0..3{rgb[k]+=w*c[k];}
        }}
        let b=base.map(|t|pixel(t,uv,false)).unwrap_or([100,108,76,255]);
        for k in 0..3{rgba.push(if sum>0.{let detail=rgb[k]/sum;if base.is_some(){(f32::from(b[k])*detail/127.5).clamp(0.,255.).round() as u8}else{detail.clamp(0.,255.).round() as u8}}else{b[k]});}
        rgba.push(255);
    }}
    Ok(Texture{width:side,height:side,rgba})
}
pub fn terrain_placeholder()->Texture{Texture{width:1,height:1,rgba:vec![100,108,76,255]}}

#[cfg(test)]
mod material_tests{
    use super::*;
    fn solid(c:[u8;4])->Texture{Texture{width:1,height:1,rgba:c.to_vec()}}
    #[test]fn mask_selects_layer(){
        let mask=solid([0,255,0,0]);let red=solid([255,0,0,255]);let green=solid([0,255,0,255]);
        let t=terrain(None,&mask,[Some(&red),Some(&green),None,None],2).unwrap();
        assert!(t.rgba.chunks_exact(4).all(|p|p==[0,255,0,255]));
    }
    #[test]fn mask_no_layers(){assert!(terrain(None,&solid([255;4]),[None;4],1).is_err());}
    #[test]fn hemi_range(){assert!((hemi(&solid([0;4]),[2.,-1.])-0.35).abs()<0.001);assert_eq!(hemi(&solid([255;4]),[0.,0.]),1.);}
    #[test]fn lightmap_bilinear_midpoint(){let t=Texture{width:2,height:1,rgba:vec![0,0,0,0,0,0,0,255]};assert!((hemi(&t,[0.5,0.5])-0.675).abs()<0.0001);}
    #[test]fn quality_limits(){assert_eq!(Quality::parse("high").unwrap().side(),1024);assert!(Quality::parse("ultra").is_err());}
}

/// Allocate a fair share of the remaining budget instead of making later
/// materials white when earlier ones consume the entire texture cache.
fn texture_side(max:u32,remaining:usize,groups:usize)->u32{
    let share=remaining/groups.max(1)/4;
    let side=(share as f64).sqrt().floor() as u32;
    max.min(side.max(1))
}
#[cfg(test)]
mod budget_compat_tests{
    use super::*;
    #[test]fn shares_budget(){assert_eq!(texture_side(256,96*1024*1024,640),198);assert_eq!(texture_side(256,4,1),1);}
    #[test]fn low_quality_cap(){assert_eq!(texture_side(256,64*1024*1024,1),256);}
}

#[cfg(test)]
mod terrain_budget_tests{use super::*;#[test]fn low_terrain_priority(){assert_eq!(Quality::Low.terrain_side(),512);assert_eq!(Quality::Low.side(),256);}}

/// Store four independent diffuse tiles with a one-texel periodic border.
/// The atlas is sampled explicitly at level zero to avoid cross-tile mip bleed.
/// Missing channels use the legacy neutral detail value rather than another
/// layer's invented color.
pub fn terrain_atlas(layers:[Option<&Texture>;4],side:u32)->Result<Texture,String>{
    if !(16..=512).contains(&side)||layers.iter().all(Option::is_none){return Err("invalid terrain atlas inputs".into());}
    for t in layers.iter().flatten(){t.validate()?;}
    let stride=side+2;let width=stride*2;let height=width+1;let mut rgba=vec![0u8;(width*height*4) as usize];
    let decode:[f32;256]=std::array::from_fn(|i|{let v=i as f32/255.;if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)}});
    let encode=|v:f32|{let s=if v<=0.0031308{12.92*v}else{1.055*v.powf(1./2.4)-0.055};(s.clamp(0.,1.)*255.).round() as u8};
    for (i,t) in layers.into_iter().enumerate(){let mut average=[0.;3];for y in 0..stride{for x in 0..stride{
        let px=(x as i32-1).rem_euclid(side as i32) as f32;
        let py=(y as i32-1).rem_euclid(side as i32) as f32;
        let p=t.map(|t|pixel(t,[(px+0.5)/side as f32,(py+0.5)/side as f32],true)).unwrap_or([128,128,128,255]);
        let dx=(i as u32%2)*stride+x;let dy=(i as u32/2)*stride+y;let at=((dy*width+dx)*4) as usize;rgba[at..at+4].copy_from_slice(&p);
        if x>0&&x<=side&&y>0&&y<=side{for k in 0..3{average[k]+=decode[p[k] as usize];}}
    }}let at=((width*width+i as u32)*4) as usize;for k in 0..3{rgba[at+k]=encode(average[k]/(side*side) as f32);}rgba[at+3]=255;}
    Ok(Texture{width,height,rgba})
}
/// Sample a linear lightmap channel, with clamped bilinear texel centers.
pub fn light_channel(t:&Texture,uv:[f32;2],channel:usize)->f32{
    let x=uv[0].clamp(0.,1.)*t.width as f32-0.5;let y=uv[1].clamp(0.,1.)*t.height as f32-0.5;
    let i=x.floor() as i32;let j=y.floor() as i32;let a=x-x.floor();let b=y-y.floor();
    let at=|xx:i32,yy:i32|f32::from(t.rgba[((yy.clamp(0,t.height as i32-1) as u32*t.width+xx.clamp(0,t.width as i32-1) as u32)*4+channel.min(3) as u32) as usize])/255.;
    (at(i,j)*(1.-a)+at(i+1,j)*a)*(1.-b)+(at(i,j+1)*(1.-a)+at(i+1,j+1)*a)*b
}
/// Share bilinear coordinates for two authored lightmap channels.
pub fn light_channels(t:&Texture,uv:[f32;2],channels:[usize;2])->[f32;2]{sample_channels(t,uv,channels)}
fn sample_channels<const N:usize>(t:&Texture,uv:[f32;2],channels:[usize;N])->[f32;N]{
    let x=uv[0].clamp(0.,1.)*t.width as f32-0.5;let y=uv[1].clamp(0.,1.)*t.height as f32-0.5;
    let xf=x.floor();let yf=y.floor();let i=xf as i32;let j=yf as i32;let a=x-xf;let b=y-yf;
    let offset=|xx:i32,yy:i32|((yy.clamp(0,t.height as i32-1) as u32*t.width+xx.clamp(0,t.width as i32-1) as u32)*4) as usize;
    let offsets=[offset(i,j),offset(i+1,j),offset(i,j+1),offset(i+1,j+1)];
    channels.map(|c|{let v=offsets.map(|i|f32::from(t.rgba[i+c.min(3)])/255.);(v[0]*(1.-a)+v[1]*a)*(1.-b)+(v[2]*(1.-a)+v[3]*a)*b})
}
/// Vertex-only packing. Decode before interpolation in the vertex shader.
/// Values in [0,1] remain the existing dynamic-mesh light convention.
pub fn pack_baked_light(hemi:f32,sun:f32)->f32{
    let quant=|v:f32|(v.clamp(0.,1.)*255.).round() as u32;
    (2+quant(hemi)*256+quant(sun)) as f32
}
#[cfg(test)]
mod terrain_0553_tests{
    use super::*;
    #[test]fn atlas_has_periodic_gutters(){let t=Texture{width:2,height:1,rgba:vec![255,0,0,255,0,255,0,255]};let a=terrain_atlas([Some(&t),None,None,None],16).unwrap();assert_eq!((a.width,a.height),(36,37));let at=|x:usize,y:usize|&a.rgba[(y*36+x)*4..(y*36+x)*4+4];assert_eq!(at(0,1),at(16,1));assert_eq!(at(17,1),at(1,1));assert_eq!(at(19,1),[128,128,128,255]);}
    #[test]fn atlas_average_is_linear_light(){let t=Texture{width:2,height:1,rgba:vec![0,0,0,255,255,255,255,255]};let a=terrain_atlas([Some(&t),None,None,None],16).unwrap();let at=(a.width*a.width*4) as usize;assert!((i32::from(a.rgba[at])-188).abs()<=1);}
    #[test]fn neutral_detail_keeps_base(){let base=Texture{width:1,height:1,rgba:vec![80,100,120,255]};let mask=Texture{width:1,height:1,rgba:vec![255,0,0,0]};let detail=Texture{width:1,height:1,rgba:vec![128,128,128,255]};let t=terrain(Some(&base),&mask,[Some(&detail),None,None,None],1).unwrap();assert!(t.rgba[..3].iter().zip(&base.rgba[..3]).all(|(a,b)|a.abs_diff(*b)<=1));}
    #[test]fn linear_light_channels_independent(){let t=Texture{width:2,height:1,rgba:vec![0,255,0,0,0,0,0,255]};assert_eq!(light_channel(&t,[0.25,0.5],1),1.);assert_eq!(light_channel(&t,[0.25,0.5],3),0.);assert!((light_channel(&t,[0.5,0.5],3)-0.5).abs()<0.0001);}
    #[test]fn vertex_packing_exact(){assert_eq!(pack_baked_light(0.,0.),2.);assert_eq!(pack_baked_light(1.,1.),65537.);assert_eq!(pack_baked_light(1.,0.),65282.);}
}

/// Retail fog color is treated as display-referred for the sRGB target;
/// this is an explicit legacy color-space approximation, not a measured gamma match.
pub fn display_to_linear(v:f32)->f32{
    let v=v.clamp(0.,1.);if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)}
}
#[cfg(test)]
mod color_0553_tests{
    use super::*;
    #[test]fn fog_display_midpoint(){assert!((display_to_linear(0.5)-0.21404114).abs()<0.00001);assert_eq!(display_to_linear(0.),0.);assert_eq!(display_to_linear(1.),1.);}
}
