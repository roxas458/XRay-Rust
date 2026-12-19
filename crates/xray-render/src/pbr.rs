//! Conservative legacy material defaults; these are not authored metal/rough maps.
use crate::DrawMode;
pub fn is_glass(name:&str)->bool{
    name.to_ascii_lowercase().split(|c:char|!c.is_ascii_alphanumeric()).any(|s|matches!(s,"glass"|"window"|"windows"|"glassbroken"))
}
pub fn legacy_profile(name:&str,mode:DrawMode)->[f32;4]{
    let path=name.to_ascii_lowercase();
    let metal=path.split(|c:char|!c.is_ascii_alphanumeric()).any(|s|matches!(s,"metal"|"steel"|"iron"|"aluminium"|"aluminum"|"chrome"));
    match mode{
        DrawMode::Water=>[0.,0.15,0.,0.],
        DrawMode::Blend(_) if is_glass(name)=>[0.,0.18,0.,1.],
        DrawMode::Blend(_)|DrawMode::Additive(_)|DrawMode::Multiply=>[0.,0.5,0.,0.],
        DrawMode::Cutout(_)=>[0.,1.,0.,0.],
        DrawMode::Opaque if path.starts_with("foliage:")=>[0.,1.,0.,0.],
        DrawMode::Opaque if metal=>[0.75,0.72,1.,0.],
        DrawMode::Opaque=>[0.,0.85,1.,0.],
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn wind_deformation_matches_shadow_shader(){
        fn wind(s:&str)->&str{let start=s.find("fn vegetation_offset(").unwrap();let end=s[start..].find("\n}").unwrap()+2; &s[start..start+end]}
        assert_eq!(wind(include_str!("preview.wgsl")),wind(include_str!("gpu/shadow.wgsl")));
    }
    #[test]fn gbuffer_material_flag_bytes_roundtrip(){
        for bits in 0u32..8{let unorm=(bits as f32/255.*255.).round() as u32;assert_eq!(unorm,bits);}
    }
    #[test]fn glass_only_for_explicit_material_names(){
        assert_eq!(legacy_profile("textures/glass/window",DrawMode::Blend(0))[3],1.);
        assert_eq!(legacy_profile("textures/particles/smoke",DrawMode::Blend(0))[3],0.);
        assert!(!is_glass("fiberglass"));
    }
    #[test]fn conservative_legacy_defaults(){
        assert_eq!(legacy_profile("brick_wall",DrawMode::Opaque)[0],0.);
        assert_eq!(legacy_profile("textures/metal/steel",DrawMode::Opaque)[0],0.75);
        assert_eq!(legacy_profile("metallurgy",DrawMode::Opaque)[0],0.);
    }
    #[test]fn profile_values_fit_normalized_gbuffer(){
        for name in ["","metal_plate","foliage:grass","wall"]{for mode in [DrawMode::Opaque,DrawMode::Cutout(96),DrawMode::Blend(0),DrawMode::Water]{assert!(legacy_profile(name,mode).iter().all(|v|(0.0..=1.0).contains(v)));}}
    }
    #[test]fn non_ground_materials_exclude_puddles(){
        for mode in [DrawMode::Water,DrawMode::Blend(0),DrawMode::Cutout(96),DrawMode::Additive(0),DrawMode::Multiply]{assert_eq!(legacy_profile("metal",mode)[2],0.);}
        assert_eq!(legacy_profile("foliage:tree",DrawMode::Opaque)[2],0.);
    }
}
