//! Bounded split-sum BRDF integration and authored ambient-volume selection.
use xray_audio::weather::LocalEnvironment;
use glam::Vec3;
const SIDE:u32=32;
fn integrate(nv:f32,rough:f32)->[f32;2]{
    let nv=nv.clamp(0.001,1.);let rough=rough.clamp(0.08,1.);
    let v=Vec3::new((1.-nv*nv).sqrt(),0.,nv);
    let a=rough*rough;let k=rough*rough*0.5;
    let mut result=[0.;2];
    for i in 0u32..64{
        let u=(i as f32+0.5)/64.;
        let q=(i.reverse_bits() as f64/4294967296.) as f32;
        let phi=std::f32::consts::TAU*u;
        let ct=((1.-q)/(1.+(a*a-1.)*q)).sqrt();
        let st=(1.-ct*ct).max(0.).sqrt();
        let h=Vec3::new(phi.cos()*st,phi.sin()*st,ct);
        let vh=v.dot(h).max(0.);
        let l=2.*vh*h-v;let nl=l.z.max(0.);
        if nl>0.{
            let g=(nv/(nv*(1.-k)+k))*(nl/(nl*(1.-k)+k));
            let vis=g*vh/(ct*nv).max(0.0001);
            let f=(1.-vh).powi(5);
            result[0]+=(1.-f)*vis;result[1]+=f*vis;
        }
    }
    result.map(|x|(x/64.).clamp(0.,1.))
}
pub(super) fn upload_lut(device:&wgpu::Device,queue:&wgpu::Queue)->wgpu::TextureView{
    // The CPU LUT depends only on the integrator, not the current scene or GPU.
    static LUT:std::sync::OnceLock<Vec<u8>>=std::sync::OnceLock::new();
    let rgba=LUT.get_or_init(||{
        let mut rgba=Vec::with_capacity((SIDE*SIDE*4) as usize);
        for y in 0..SIDE{for x in 0..SIDE{
            let [a,b]=integrate((x as f32+0.5)/SIDE as f32,(y as f32+0.5)/SIDE as f32);
            rgba.extend_from_slice(&[(a*255.).round() as u8,(b*255.).round() as u8,0,255]);
        }}rgba
    });
    let size=wgpu::Extent3d{width:SIDE,height:SIDE,depth_or_array_layers:1};
    let t=device.create_texture(&wgpu::TextureDescriptor{label:Some("BRDF integration LUT"),size,mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:wgpu::TextureFormat::Rgba8Unorm,usage:wgpu::TextureUsages::TEXTURE_BINDING|wgpu::TextureUsages::COPY_DST,view_formats:&[]});
    queue.write_texture(wgpu::ImageCopyTexture{texture:&t,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},rgba,wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(SIDE*4),rows_per_image:Some(SIDE)},size);
    t.create_view(&Default::default())
}
pub(super) fn select_probes(mods:&[LocalEnvironment],p:[f32;3])->[[[f32;4];2];8]{
    let mut out=[[[0.;4];2];8];
    let eye=Vec3::from_array(p);
    if !eye.is_finite(){return out;}
    // Prioritize influential overlapping authored ambient volumes rather
    // than treating all containing volumes as a distance-zero tie.
    // Fixed top-eight selection, avoiding a temporary allocation and full
    // sort over potentially thousands of local environment volumes.
    let mut ranked:[Option<(f32,f32,usize,&LocalEnvironment)>;8]=[None;8];
    for (i,m) in mods.iter().take(4096).enumerate().filter(|(_,m)|m.valid()&&m.flags&8!=0&&m.power>0.){
        let outside=(Vec3::from_array(m.position).distance(eye)-m.radius).max(0.);
        let candidate=(m.weight(p),outside,i,m);
        if let Some(j)=ranked.iter().position(|v|v.as_ref().is_none_or(|v|v.0.total_cmp(&candidate.0).then(candidate.1.total_cmp(&v.1)).then(candidate.2.cmp(&v.2)).is_lt())){
            for k in (j+1..ranked.len()).rev(){ranked[k]=ranked[k-1];}
            ranked[j]=Some(candidate);
        }
    }
    for (dst,(_,_,_,m)) in out.iter_mut().zip(ranked.into_iter().flatten()){
        dst[0]=[m.position[0],m.position[1],m.position[2],m.radius];
        dst[1]=[m.ambient[0].clamp(0.,2.),m.ambient[1].clamp(0.,2.),m.ambient[2].clamp(0.,2.),m.power.min(32.)];
    }out
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn lut_is_finite_and_bounded(){for r in [0.08,0.5,1.]{for nv in [0.001,0.5,1.]{assert!(integrate(nv,r).iter().all(|v|v.is_finite()&&(0.0..=1.0).contains(v)));}}}
    #[test]fn ambient_probes_filter_and_bound_authored_volumes(){
        let m=LocalEnvironment{position:[0.;3],radius:10.,power:1.,distance:100.,fog:[0.;3],density:0.,ambient:[0.2,0.3,0.4],sky:[0.;3],hemi:[0.;3],flags:8};
        let mut ignored=m.clone();ignored.flags=1;
        let mut far=m.clone();far.position=[100.,0.,0.];
        let out=select_probes(&[ignored,far,m],[0.;3]);
        assert_eq!(out[0][0],[0.,0.,0.,10.]);
        assert_eq!(out[0][1],[0.2,0.3,0.4,1.]);
        assert_eq!(out[1][0][0],100.);
        assert_eq!(out[2],[[0.;4];2]);
    }
    #[test]fn overlapping_ambient_prefers_influence(){
        let m=LocalEnvironment{position:[0.;3],radius:10.,power:1.,distance:100.,fog:[0.;3],density:0.,ambient:[0.2;3],sky:[0.;3],hemi:[0.;3],flags:8};
        let mut strong=m.clone();strong.power=3.;strong.ambient=[0.6;3];
        let out=select_probes(&[m,strong],[0.;3]);
        assert_eq!(out[0][1],[0.6,0.6,0.6,3.]);
    }
    #[test]fn top_eight_probe_selection_is_bounded_and_stable(){
        let m=LocalEnvironment{position:[0.;3],radius:10.,power:1.,distance:100.,fog:[0.;3],density:0.,ambient:[0.2;3],sky:[0.;3],hemi:[0.;3],flags:8};
        let mods=(0..16).map(|i|{let mut p=m.clone();p.ambient=[i as f32/16.;3];p.power=1.+i as f32; p}).collect::<Vec<_>>();
        let out=select_probes(&mods,[0.;3]);assert_eq!(out[0][1][3],16.);assert_eq!(out[7][1][3],9.);
        let mods=vec![m.clone(),m];let out=select_probes(&mods,[0.;3]);assert_eq!(out[0],out[1]);
    }
    #[test]fn empty_probes_are_disabled(){assert_eq!(select_probes(&[],[0.;3]),[[[0.;4];2];8]);}
}
