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
#[cfg(test)]
mod tests{
    use super::*;
    fn pixel(rgba:[u8;4])->Texture{Texture{width:1,height:1,rgba:rgba.to_vec()}}
    #[test]fn packed_pair_decodes_flat_normal_and_gloss(){
        let t=decode_pair(&pixel([80,255,127,127]),&pixel([128,128,128,0])).unwrap();
        assert_eq!(t.rgba,vec![128,128,255,80]);
    }
    #[test]fn rejects_mismatched_pair(){assert!(decode_pair(&pixel([0;4]),&Texture{width:2,height:1,rgba:vec![0;8]}).is_err());}
}
