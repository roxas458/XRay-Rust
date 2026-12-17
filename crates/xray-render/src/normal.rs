//! Decode a retail packed bump and correction pair into a linear tangent-space
//! normal + gloss texture. The independent WGSL renderer uses an approximate
//! tangent frame derived from positions/UVs, not the original deferred shader.
use crate::Texture;
pub fn flat()->Texture{Texture{width:1,height:1,rgba:vec![128,128,255,0]}}
pub fn decode_pair(main:&Texture,correction:&Texture)->Result<Texture,String>{
    main.validate()?;correction.validate()?;
    if main.width!=correction.width||main.height!=correction.height{return Err("bump pair dimensions differ".into());}
    decode_pair_sized(main,correction,main.width.max(main.height))
}
/// Exact equivalent of nearest-resizing the decoded normal/gloss pair.
/// Decode only texels retained by the output, not the discarded full image.
pub fn decode_pair_sized(main:&Texture,correction:&Texture,side:u32)->Result<Texture,String>{
    main.validate()?;correction.validate()?;
    if main.width!=correction.width||main.height!=correction.height{return Err("bump pair dimensions differ".into());}
    if side==0{return Err("zero texture limit".into());}
    let largest=main.width.max(main.height);let side=side.min(largest);
    let width=(u64::from(main.width)*u64::from(side)/u64::from(largest)).max(1) as u32;
    let height=(u64::from(main.height)*u64::from(side)/u64::from(largest)).max(1) as u32;
    let mut rgba=Vec::with_capacity(width as usize*height as usize*4);
    for y in 0..height{for x in 0..width{
        let sx=u64::from(x)*u64::from(main.width)/u64::from(width);
        let sy=u64::from(y)*u64::from(main.height)/u64::from(height);
        let at=((sy*u64::from(main.width)+sx)*4) as usize;
        let n=&main.rgba[at..at+4];let e=&correction.rgba[at..at+4];
        let mut v=std::array::from_fn::<_,3,_>(|i|(f32::from(n[3-i])+f32::from(e[i]))/255.-1.);
        let len=(v.iter().map(|x|x*x).sum::<f32>()).sqrt();
        if len>0.001&&len.is_finite(){for x in &mut v{*x/=len;}}else{v=[0.,0.,1.];}
        for x in v{rgba.push(((x*0.5+0.5).clamp(0.,1.)*255.).round() as u8);}
        rgba.push(n[0]);
    }}
    Ok(Texture{width,height,rgba})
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
/// Four independent linear normal/gloss tiles with periodic one-texel gutters.
pub fn terrain_atlas(layers:[Option<&Texture>;4],side:u32)->Result<Texture,String>{
    if !(16..=512).contains(&side)||layers.iter().all(Option::is_none){return Err("invalid terrain normal atlas".into());}
    for t in layers.iter().flatten(){t.validate()?;}
    let stride=side+2;let width=stride*2;let height=width+1;
    let mut rgba=vec![0u8;(width*height*4) as usize];
    for (i,t) in layers.into_iter().enumerate(){
        for y in 0..stride{for x in 0..stride{
            let px=(x as i32-1).rem_euclid(side as i32) as u32;
            let py=(y as i32-1).rem_euclid(side as i32) as u32;
            let p=t.map(|t|{
                let sx=((u64::from(px)*2+1)*u64::from(t.width)/(2*u64::from(side))) as u32;
                let sy=((u64::from(py)*2+1)*u64::from(t.height)/(2*u64::from(side))) as u32;
                let at=((sy*t.width+sx)*4) as usize;
                <[u8;4]>::try_from(&t.rgba[at..at+4]).unwrap()
            }).unwrap_or([128,128,255,0]);
            let dx=i as u32%2*stride+x;let dy=i as u32/2*stride+y;
            let at=((dy*width+dx)*4) as usize;rgba[at..at+4].copy_from_slice(&p);
        }}
    }
    for p in rgba[(width*width*4) as usize..].chunks_exact_mut(4){p.copy_from_slice(&[128,128,255,0]);}
    Ok(Texture{width,height,rgba})
}
#[cfg(test)]
mod tests{
    use super::*;
    fn pixel(rgba:[u8;4])->Texture{Texture{width:1,height:1,rgba:rgba.to_vec()}}
    #[test]fn sized_pair_matches_full_decode_then_shrink(){
        let a=Texture{width:4,height:3,rgba:(0..48).map(|i|(i*7%256) as u8).collect()};
        let b=Texture{width:4,height:3,rgba:(0..48).map(|i|(i*13%256) as u8).collect()};
        let expected=crate::world::shrink(decode_pair(&a,&b).unwrap(),2).unwrap();
        let actual=decode_pair_sized(&a,&b,2).unwrap();
        assert_eq!((actual.width,actual.height),(expected.width,expected.height));
        assert_eq!(actual.rgba,expected.rgba);
        assert!(decode_pair_sized(&a,&b,0).is_err());
    }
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
    #[test]fn terrain_normal_tiles_keep_gutters_and_neutral_missing_layers(){
        let src=Texture{width:2,height:1,rgba:vec![255,128,128,70,128,128,255,90]};
        let a=terrain_atlas([Some(&src),None,None,None],16).unwrap();
        assert_eq!((a.width,a.height),(36,37));
        let at=|x:usize,y:usize|&a.rgba[(y*36+x)*4..(y*36+x)*4+4];
        assert_eq!(at(0,1),at(16,1));assert_eq!(at(17,1),at(1,1));
        assert_eq!(at(19,1),&[128,128,255,0]);assert_eq!(at(1,1)[3],70);
    }
    #[test]fn height_uses_companion_alpha(){assert_eq!(decode_height(&pixel([10,20,30,140])).unwrap().rgba,vec![140,140,140,255]);}
    #[test]fn rejects_mismatched_pair(){assert!(decode_pair(&pixel([0;4]),&Texture{width:2,height:1,rgba:vec![0;8]}).is_err());}
}
