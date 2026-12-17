//! Bounded preview of original detail meshes and slot palettes.
use super::{Installation,PreviewMesh,err};
use xrf_level::{LevelDetailsFile,LevelDetailsSlot,DETAIL_SLOT_METERS};
use xrf_material::XrayTextureScope;
use xrf_vfs::XrayLogicalPath;
pub struct Plant{pub model:usize,pub position:[f32;3],pub height:f32,pub scale:f32,pub yaw:f32,pub light:f32}
pub struct DetailPreview{pub models:Vec<Option<PreviewMesh>>,pub plants:Vec<Plant>,pub planted_slots:u64}
fn cell(index:usize,width:u32,ox:i32,oz:i32)->[f32;2]{
    [(index%width as usize) as f32*DETAIL_SLOT_METERS-ox as f32*DETAIL_SLOT_METERS,
     (index/width as usize) as f32*DETAIL_SLOT_METERS-oz as f32*DETAIL_SLOT_METERS]
}
fn unit(mut n:u32)->f32{n^=n>>16;n=n.wrapping_mul(0x7feb352d);n^=n>>15;n=n.wrapping_mul(0x846ca68b);((n^(n>>16))&0xffff) as f32/65535.}
pub struct DetailSource{data:LevelDetailsFile,pub models:Vec<Option<PreviewMesh>>,pub planted_slots:u64}
impl Installation{
    pub fn detail_source(&self,level:&str)->Result<DetailSource,String>{
        if level.is_empty()||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid detail preview bounds".into());}
        let base=format!("levels\\{level}");
        let d=LevelDetailsFile::read_from_bytes(self.read(&format!("{base}\\level.details"),64*1024*1024)?).map_err(err)?;
        let h=&d.header;
        if h.size_x==0||h.size_z==0||d.slots.len()>4_000_000||d.objects.len()>63{return Err("detail grid exceeds preview budget".into());}
        let scope=XrayTextureScope::of_level(XrayLogicalPath::new(&base).map_err(err)?);
        let models=d.objects.iter().map(|m|{
            if m.vertices.is_empty()||m.vertices.len()>4096||m.indices.is_empty()||m.indices.len()>16384||m.indices.iter().any(|&i|i as usize>=m.vertices.len())||!m.min_scale.is_finite()||!m.max_scale.is_finite()||m.min_scale<=0.||m.max_scale<m.min_scale||m.max_scale>20.{return None;}
            let texture=scope.locate_texture(&self.search,&m.texture)?;
            let positions=m.vertices.iter().map(|v|[v.position.x,v.position.y,v.position.z]).collect::<Vec<_>>();
            let uv=m.vertices.iter().map(|v|[v.u,v.v]).collect::<Vec<_>>();
            if positions.iter().flatten().chain(uv.iter().flatten()).any(|x|!x.is_finite()||x.abs()>1000.){return None;}
            Some(PreviewMesh{positions,uv,indices:m.indices.iter().copied().map(u32::from).collect(),texture:Some(texture)})
        }).collect::<Vec<_>>();
        let planted_slots=d.get_planted_slots_count();
        Ok(DetailSource{data:d,models,planted_slots})
    }
    pub fn detail_preview(&self,level:&str,observer:[f32;3],radius:f32,limit:usize)->Result<DetailPreview,String>{
        let source=self.detail_source(level)?;
        let plants=source.sample(observer,radius,limit)?;
        Ok(DetailPreview{models:source.models,plants,planted_slots:source.planted_slots})
    }
}
impl DetailSource{
    pub fn sample(&self,observer:[f32;3],radius:f32,limit:usize)->Result<Vec<Plant>,String>{
        if !radius.is_finite()||!(2.0..=120.).contains(&radius)||observer.iter().any(|v|!v.is_finite()){return Err("invalid detail preview bounds".into());}
        let d=&self.data;let h=&d.header;let models=&self.models;
        let range=|v:f32,offset:i32,size:u32|{
            let lo=((v-radius)/DETAIL_SLOT_METERS+offset as f32-1.).floor().clamp(0.,size as f32) as usize;
            let hi=((v+radius)/DETAIL_SLOT_METERS+offset as f32+2.).ceil().clamp(0.,size as f32) as usize;
            lo..hi
        };
        let xs=range(observer[0],h.offset_x,h.size_x);let zs=range(observer[2],h.offset_z,h.size_z);
        let mut candidates=Vec::new();
        for z in zs{for x in xs.clone(){
            let i=z*h.size_x as usize+x;let Some(words)=d.slots.get(i) else{continue;};
            let [x,z]=cell(i,h.size_x,h.offset_x,h.offset_z);
            let dist=(x+1.-observer[0]).powi(2)+(z+1.-observer[2]).powi(2);
            if dist<=radius*radius&&LevelDetailsSlot::of(words).is_planted(){candidates.push((dist,i,x,z));}
        }}
        candidates.sort_by(|a,b|a.0.total_cmp(&b.0));
        let mut plants=Vec::new();
        'slots:for (dist,i,x,z) in candidates{
            let words=&d.slots[i];let slot=LevelDetailsSlot::of(words);let l=LevelDetailsSlot::get_light(words);
            for (c,id) in slot.objects.iter().enumerate(){
                let Some(id)=id.map(usize::from) else{continue;};
                if !LevelDetailsSlot::has_density(words,c)||models.get(id).is_none_or(Option::is_none){continue;}
                let palette=(words[2+c/2]>>(16*(c%2)))&0xffff;
                let density=(0..4).map(|j|(palette>>(j*4))&15).sum::<u32>() as f32/60.;
                let seed=(i as u32).wrapping_mul(4).wrapping_add(c as u32);
                // Distance LOD: keep dense nearby detail, reduce far vegetation sampling.
                let lod=detail_density(dist,radius);
                if unit(seed)>density*lod{continue;}
                let m=&d.objects[id];
                let p=[x+(c%2) as f32+0.15+0.7*unit(seed^0x51),slot.base_height,z+(c/2) as f32+0.15+0.7*unit(seed^0xa5)];
                plants.push(Plant{model:id,position:p,height:slot.height,scale:m.min_scale+(m.max_scale-m.min_scale)*unit(seed^0x1337),yaw:unit(seed^0x374)*std::f32::consts::TAU,light:0.35+0.65*f32::from(l.hemi.max(l.sun))/15.});
                if plants.len()>=limit.clamp(1,12000){break 'slots;}
            }
        }
        Ok(plants)
    }
}
fn detail_density(dist_sq:f32,radius:f32)->f32{
    let t=(dist_sq.sqrt()/radius).clamp(0.,1.);
    if t<=0.45{1.}else{let x=((t-0.45)/0.55).clamp(0.,1.);1.-0.65*x*x*(3.-2.*x)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn density_is_continuous_and_monotonic(){assert_eq!(detail_density(0.,100.),1.);assert!((detail_density(10000.,100.)-0.35).abs()<0.0001);assert!((detail_density(45.01f32.powi(2),100.)-1.).abs()<0.001);assert!(detail_density(70f32.powi(2),100.)>detail_density(90f32.powi(2),100.));}
    #[test]fn grid_offset(){assert_eq!(cell(0,10,5,4),[-10.,-8.]);assert_eq!(cell(11,10,5,4),[-8.,-6.]);}
    #[test]fn deterministic_variation(){assert_eq!(unit(3),unit(3));assert!((0.0..=1.).contains(&unit(u32::MAX)));}
}
