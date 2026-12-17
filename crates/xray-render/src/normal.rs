//! Decode a retail packed bump and correction pair into a linear tangent-space
//! normal + gloss texture. The independent WGSL renderer uses an approximate
//! tangent frame derived from positions/UVs, not the original deferred shader.
use crate::Texture;
pub fn flat()->Texture{Texture{width:1,height:1,rgba:vec![128,128,255,0]}}
pub fn decode_pair(main:&Texture,correction:&Texture)->Result<Texture,String>{
    main.validate()?;correction.validate()?;
    if main.width!=correction.width||main.height!=correction.height{return Err("bump pair dimensions differ".into());}
    let mut rgba=Vec::with_capacity(main.rgba.len());
    for (n,e) in main.rgba.chunks_exact(4).zip(correction.rgba.chunks_exact(4)){
        let mut v=std::array::from_fn::<_,3,_>(|i|(f32::from(n[3-i])+f32::from(e[i]))/255.-1.);
        let len=(v.iter().map(|x|x*x).sum::<f32>()).sqrt();
        if len>0.001&&len.is_finite(){for x in &mut v{*x/=len;}}else{v=[0.,0.,1.];}
        for x in v{rgba.push(((x*0.5+0.5).clamp(0.,1.)*255.).round() as u8);}
        rgba.push(n[0]);
    }
    Ok(Texture{width:main.width,height:main.height,rgba})
}
/// The retail correction texture's alpha stores height, independently of
/// the RGB normal correction. Retain it as linear data, not sRGB.
pub fn decode_height(companion:&Texture)->Result<Texture,String>{
    companion.validate()?;
    let mut rgba=Vec::with_capacity(companion.rgba.len());
    for p in companion.rgba.chunks_exact(4){rgba.extend_from_slice(&[p[3],p[3],p[3],255]);}
    Ok(Texture{width:companion.width,height:companion.height,rgba})
}
/// Linear tangent normal mips. Average the vector before normalization;
/// preserve the independently encoded gloss channel. Odd sizes cover all texels.
pub fn mip_chain(base:&Texture,budget:usize)->Result<Vec<Texture>,String>{
    base.validate()?;
    let mut levels:Vec<Texture>=Vec::new();let mut remaining=budget;
    loop{
        let src=levels.last().unwrap_or(base);
        if src.width==1&&src.height==1{break;}
        let w=(src.width/2).max(1);let h=(src.height/2).max(1);
        let bytes=w as usize*h as usize*4;if bytes>remaining{break;}remaining-=bytes;
        let mut rgba=Vec::with_capacity(bytes);
        for y in 0..h{for x in 0..w{
            let (x0,x1,y0,y1)=(x*src.width/w,(x+1)*src.width/w,y*src.height/h,(y+1)*src.height/h);
            let mut v=[0f32;3];let mut gloss=0u32;
            for yy in y0..y1{for xx in x0..x1{
                let i=((yy*src.width+xx)*4) as usize;
                for k in 0..3{v[k]+=f32::from(src.rgba[i+k])/127.5-1.;}
                gloss+=u32::from(src.rgba[i+3]);
            }}
            let count=(x1-x0)*(y1-y0);
            let length=v.iter().map(|x|x*x).sum::<f32>().sqrt();
            if length>0.001*count as f32&&length.is_finite(){for a in &mut v{*a/=length;}}else{v=[0.,0.,1.];}
            rgba.extend(v.map(|a|((a*0.5+0.5).clamp(0.,1.)*255.).round() as u8));
            rgba.push((gloss as f32/count as f32).round() as u8);
        }}
        levels.push(Texture{width:w,height:h,rgba});
    }
    Ok(levels)
}
#[cfg(test)]
mod tests{
    use super::*;
    fn pixel(rgba:[u8;4])->Texture{Texture{width:1,height:1,rgba:rgba.to_vec()}}
    #[test]fn packed_pair_decodes_flat_normal_and_gloss(){
        let t=decode_pair(&pixel([80,255,127,127]),&pixel([128,128,128,0])).unwrap();
        assert_eq!(t.rgba,vec![128,128,255,80]);
    }
    #[test]fn normal_mips_renormalize_and_preserve_gloss(){
        let src=Texture{width:3,height:1,rgba:vec![255,128,128,30,128,128,255,90,128,128,255,150]};
        assert!(mip_chain(&src,3).unwrap().is_empty());
        let m=mip_chain(&src,4).unwrap();assert_eq!(m.len(),1);assert_eq!(m[0].rgba[3],90);
        let v=m[0].rgba[..3].iter().map(|&x|(f32::from(x)/127.5-1.).powi(2)).sum::<f32>();
        assert!((v-1.).abs()<0.02);assert!(m[0].rgba[2]>m[0].rgba[0]);
    }
    #[test]fn height_uses_companion_alpha(){assert_eq!(decode_height(&pixel([10,20,30,140])).unwrap().rgba,vec![140,140,140,255]);}
    #[test]fn rejects_mismatched_pair(){assert!(decode_pair(&pixel([0;4]),&Texture{width:2,height:1,rgba:vec![0;8]}).is_err());}
}
