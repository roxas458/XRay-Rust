//! Bounded color mip generation. Filter diffuse RGB in linear light and
//! keep alpha linear. Optional cutout mips preserve approximate alpha coverage.
use crate::Texture;
pub fn cost(w:u32,h:u32)->usize{
    let (mut w,mut h)=(w,h);let mut sum=0usize;
    while w>1||h>1{w=(w/2).max(1);h=(h/2).max(1);sum=sum.saturating_add((w as usize).saturating_mul(h as usize).saturating_mul(4));}
    sum
}
pub fn chain(base:&Texture)->Result<Vec<Texture>,String>{chain_budgeted(base,usize::MAX)}
/// Generate the finest contiguous mip prefix within an explicit byte cap.
pub fn chain_budgeted(base:&Texture,budget:usize)->Result<Vec<Texture>,String>{filtered_chain(base,budget,false)}
/// Alpha-weighted linear color filtering for clouds. Retain straight alpha
/// in the stored texture and avoid dark fringes from transparent texels.
pub fn alpha_chain_budgeted(base:&Texture,budget:usize)->Result<Vec<Texture>,String>{filtered_chain(base,budget,true)}
/// Generate alpha-weighted color levels, then independently match their
/// threshold coverage to the authored base image. No recursive alpha gain:
/// each level is first filtered from the unmodified chain.
pub fn cutout_chain_budgeted(base:&Texture,budget:usize,cutoff:u8)->Result<Vec<Texture>,String>{
    let mut levels=alpha_chain_budgeted(base,budget)?;
    if cutoff==0{return Ok(levels);}
    let count=base.rgba.chunks_exact(4).filter(|p|p[3]>=cutoff).count() as u64;
    let total=(base.rgba.len()/4) as u64;
    for t in &mut levels{
        let n=(t.rgba.len()/4) as u64;let target=(count*n+total/2)/total;
        let mut hist=[0u64;256];for p in t.rgba.chunks_exact(4){hist[p[3] as usize]+=1;}
        let scaled=|a:usize,gain:f32|((a as f32*gain).round().clamp(0.,255.)) as u8;
        let covered=|gain:f32|hist.iter().enumerate().filter(|(a,_)|scaled(*a,gain)>=cutoff).map(|(_,n)|*n).sum::<u64>();
        // Integer alpha ties cannot always match coverage exactly. Prefer the
        // closest count and then the smallest departure from gain 1.
        let mut lo=0.25f32;let mut hi=4.0f32;let mut best=1.0f32;let mut error=covered(best).abs_diff(target);
        for _ in 0..18{
            let gain=(lo+hi)*0.5;let c=covered(gain);let e=c.abs_diff(target);
            if e<error||e==error&&(gain-1.).abs()<(best-1.).abs(){best=gain;error=e;}
            if c<target{lo=gain;}else{hi=gain;}
        }
        for p in t.rgba.chunks_exact_mut(4){p[3]=scaled(p[3] as usize,best);}
    }
    Ok(levels)
}
/// Vegetation cache uses authored cutout threshold and a resident-byte cap.
pub fn vegetation_chain_budgeted(base:&Texture,mode:crate::DrawMode,budget:usize)->Result<Vec<Texture>,String>{
    match mode{
        crate::DrawMode::Cutout(c)=>cutout_chain_budgeted(base,budget,c),
        crate::DrawMode::Blend(_)=>alpha_chain_budgeted(base,budget),
        _=>Ok(Vec::new()),
    }
}
fn scaled_edge(index:u32,source:u32,target:u32)->u32{(u64::from(index)*u64::from(source)/u64::from(target)) as u32}
fn filtered_chain(base:&Texture,budget:usize,alpha_weighted:bool)->Result<Vec<Texture>,String>{
    base.validate()?;
    if (base.width==1&&base.height==1)||budget<((base.width/2).max(1) as usize)*((base.height/2).max(1) as usize)*4{return Ok(Vec::new());}
    let mut remaining=budget;
    static LINEAR:std::sync::OnceLock<[f32;256]>=std::sync::OnceLock::new();
    static ENCODE:std::sync::OnceLock<[u8;4096]>=std::sync::OnceLock::new();
    let linear=LINEAR.get_or_init(||std::array::from_fn(|i|{let v=i as f32/255.;if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)}}));
    let encode=ENCODE.get_or_init(||std::array::from_fn(|i|{let v=i as f32/4095.;let s=if v<=0.0031308{12.92*v}else{1.055*v.powf(1./2.4)-0.055};(s.clamp(0.,1.)*255.).round() as u8}));
    let mut levels:Vec<Texture>=Vec::new();
    loop{
        let p=levels.last().unwrap_or(base);
        if p.width==1&&p.height==1{break;}
        let w=(p.width/2).max(1);let h=(p.height/2).max(1);
        let bytes=(w as usize)*(h as usize)*4;
        if bytes>remaining{break;}
        remaining-=bytes;
        let mut rgba=Vec::with_capacity(bytes);
        for y in 0..h{for x in 0..w{
            let x0=scaled_edge(x,p.width,w);let x1=scaled_edge(x+1,p.width,w);
            let y0=scaled_edge(y,p.height,h);let y1=scaled_edge(y+1,p.height,h);
            let mut s=[0.0_f32;4];let count=((x1-x0)*(y1-y0)) as f32;
            for yy in y0..y1{for xx in x0..x1{
                let i=((yy*p.width+xx)*4) as usize;
                let alpha=f32::from(p.rgba[i+3]);
                let weight=if alpha_weighted{alpha/255.}else{1.};
                for k in 0..3{s[k]+=linear[p.rgba[i+k] as usize]*weight;}
                s[3]+=alpha;
            }}
            let divisor=if alpha_weighted{(s[3]/255.).max(0.000001)}else{count};
            for v in &s[..3]{rgba.push(encode[((v/divisor).clamp(0.,1.)*4095.).round() as usize]);}
            rgba.push((s[3]/count).round() as u8);
        }}
        levels.push(Texture{width:w,height:h,rgba});
    }
    Ok(levels)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn scaled_edge_does_not_overflow_for_wide_images(){
        assert_eq!(scaled_edge(65_536,131_072,65_536),131_072);
        assert_eq!(scaled_edge(1,5,2),2);
    }
    #[test]fn transparent_cloud_texels_do_not_darkening_color(){
        let t=Texture{width:2,height:1,rgba:vec![0,0,0,0,255,255,255,255]};
        let l=alpha_chain_budgeted(&t,4).unwrap();assert_eq!(l[0].rgba,vec![255,255,255,128]);
        assert!(alpha_chain_budgeted(&t,3).unwrap().is_empty());
    }
    #[test]fn cutout_mips_preserve_coverage_and_rgb(){
        // Two 2x2 groups: one with 3 covered texels, one with 1.
        let mut rgba=Vec::new();for a in [255,255,255,0,255,0,0,0]{rgba.extend_from_slice(&[80,120,40,a]);}
        let t=Texture{width:4,height:2,rgba};
        let levels=cutout_chain_budgeted(&t,8,200).unwrap();
        assert_eq!(levels.len(),1);assert_eq!(levels[0].rgba.chunks_exact(4).filter(|p|p[3]>=200).count(),1);
        assert!(levels[0].rgba.chunks_exact(4).all(|p|p[0].abs_diff(80)<=1&&p[1].abs_diff(120)<=1));
        assert!(cutout_chain_budgeted(&t,7,200).unwrap().is_empty());
    }
    #[test]fn fully_transparent_cutout_remains_transparent(){
        let t=Texture{width:4,height:4,rgba:vec![0;64]};
        assert!(cutout_chain_budgeted(&t,20,128).unwrap().iter().all(|t|t.rgba.chunks_exact(4).all(|p|p[3]==0)));
    }
    #[test]fn vegetation_cutout_uses_authored_threshold_and_budget(){
        let mut rgba=Vec::new();for a in [255,255,255,0,255,0,0,0]{rgba.extend_from_slice(&[80,120,40,a]);}
        let t=Texture{width:4,height:2,rgba};
        let m=vegetation_chain_budgeted(&t,crate::DrawMode::Cutout(200),8).unwrap();
        assert_eq!(m.len(),1);assert_eq!(m[0].rgba.chunks_exact(4).filter(|p|p[3]>=200).count(),1);
        assert!(vegetation_chain_budgeted(&t,crate::DrawMode::Cutout(200),7).unwrap().is_empty());
    }
    #[test]fn vegetation_blend_keeps_straight_alpha(){
        let t=Texture{width:2,height:1,rgba:vec![0,0,0,0,80,120,40,255]};
        let m=vegetation_chain_budgeted(&t,crate::DrawMode::Blend(0),4).unwrap();
        assert_eq!(m[0].rgba,vec![80,120,40,128]);
        assert!(vegetation_chain_budgeted(&t,crate::DrawMode::Opaque,4).unwrap().is_empty());
    }
    #[test]fn linear_color_average(){
        let t=Texture{width:2,height:1,rgba:vec![0,0,0,0,255,255,255,255]};
        let l=chain(&t).unwrap();assert_eq!(l.len(),1);assert!((i32::from(l[0].rgba[0])-188).abs()<=1);assert_eq!(l[0].rgba[3],128);
    }
    #[test]fn partial_chain_respects_budget(){let t=Texture{width:8,height:8,rgba:vec![255;256]};assert!(chain_budgeted(&t,63).unwrap().is_empty());let levels=chain_budgeted(&t,80).unwrap();assert_eq!(levels.iter().map(|t|t.rgba.len()).sum::<usize>(),80);assert_eq!((levels[1].width,levels[1].height),(2,2));assert_eq!(chain_budgeted(&t,84).unwrap().len(),3);}
    #[test]fn odd_sizes_include_final_texels(){
        let t=Texture{width:3,height:5,rgba:vec![255;60]};
        let l=chain(&t).unwrap();assert_eq!((l[0].width,l[0].height),(1,2));assert_eq!((l[1].width,l[1].height),(1,1));
        assert_eq!(l.iter().map(|t|t.rgba.len()).sum::<usize>(),cost(3,5));
    }
}
