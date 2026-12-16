struct Camera { view_proj: mat4x4<f32>, }
struct MaterialParams { values: vec4<f32>, }
@group(0) @binding(0) var<uniform> camera: Camera;
struct Atmosphere { fog:vec4<f32>, distance:vec4<f32>, direction:vec4<f32>, sun:vec4<f32>, ambient:vec4<f32>, }
@group(0) @binding(1) var<uniform> atmosphere: Atmosphere;
@group(1) @binding(0) var color_tex: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
@group(1) @binding(2) var<uniform> material: MaterialParams;
struct ShadowParams { matrix:mat4x4<f32>, settings:vec4<f32>, }
@group(2) @binding(0) var<uniform> shadow:ShadowParams;
@group(2) @binding(1) var shadow_depth:texture_depth_2d;
@group(2) @binding(2) var shadow_sampler:sampler_comparison;
struct In { @location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) light: f32, }
struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) world_pos: vec3<f32>, @location(2) light: f32, @location(3) depth: f32, }
@vertex fn vs_main(v: In) -> Out {
    var o: Out;
    var pos=v.position;
    var light=v.light;
    if material.values.w>0.5 {
        let packed=max(-v.light-1.0,0.0);
        let bend=floor(packed)/255.0;
        light=fract(packed)*2.0;
        let wave=sin(atmosphere.direction.w*1.8+pos.x*0.12+pos.z*0.09);
        let amplitude=select(1.0,2.0,material.values.w>1.5);
        pos.x += wave*bend*bend*0.12*amplitude;
        pos.z += cos(atmosphere.direction.w*1.2+pos.z*0.14)*bend*bend*0.07*amplitude;
    }
    o.clip = camera.view_proj * vec4<f32>(pos,1.0);
    o.uv = v.uv;
    o.world_pos = pos;
    o.light = light;
    o.depth = o.clip.w;
    return o;
}
@fragment fn fs_main(v: Out) -> @location(0) vec4<f32> {
    let n = cross(dpdx(v.world_pos), dpdy(v.world_pos));
    let normal = n / max(length(n), 0.000001);
    let texel = textureSample(color_tex,color_sampler,v.uv);
    let mode = material.values.x;
    if ((mode == 1.0 || mode == 2.0) && texel.a < material.values.y) { discard; }
    let light = (0.50 + 0.50 * abs(dot(normal,normalize(vec3<f32>(0.4,1.0,0.25))))) * clamp(v.light,0.0,1.0);
    var rgb = texel.rgb * light;
    if atmosphere.distance.w > 0.5 {
        // Two-sided preview surfaces need consistent diffuse shading.
        let sun = abs(dot(normal,-normalize(atmosphere.direction.xyz)));
        // Authored lightmap hemisphere values act as baked occlusion.
        // Separate diffuse ambient and direct sunlight rather than applying
        // the same attenuation to both. This is not a dynamic shadow map.
        let ao=clamp(v.light,0.0,1.0);
        let indirect=atmosphere.ambient.rgb*(0.30+0.70*ao);
        var visibility=1.0;
        let sc=shadow.matrix*vec4<f32>(v.world_pos,1.0);
        let suv=vec2<f32>(sc.x*0.5+0.5,0.5-sc.y*0.5);
        if shadow.settings.x>0.5 && all(suv>=vec2<f32>(0.0)) && all(suv<=vec2<f32>(1.0)) && sc.z>=0.0 && sc.z<=1.0 {
            visibility=textureSampleCompareLevel(shadow_depth,shadow_sampler,suv,sc.z-0.0015);
        }
        let direct=atmosphere.sun.rgb*sun*ao*ao*mix(0.18,1.0,visibility);
        rgb=texel.rgb*max(indirect+direct,vec3<f32>(0.045));
        rgb *= 1.0 - 0.18*atmosphere.distance.z;
    }
    var alpha = 1.0;
    if mode == 2.0 { alpha = texel.a; }
    if mode == 3.0 {
        let ripple=sin(v.world_pos.x*0.42+atmosphere.direction.w*1.2)*cos(v.world_pos.z*0.36-atmosphere.direction.w);
        let fresnel=pow(1.0-clamp(abs(normal.y),0.0,1.0),2.0);
        let reflected=atmosphere.fog.rgb*(0.8+0.12*ripple);
        rgb=mix(rgb,mix(vec3<f32>(0.06,0.16,0.18),reflected,0.42+0.38*fresnel),0.70);
        alpha = 0.70;
    }
    if material.values.z > 0.5 {
        let fog = smoothstep(atmosphere.distance.x,max(atmosphere.distance.x+1.0,atmosphere.distance.y),max(v.depth,0.0)) * atmosphere.fog.w;
        rgb = mix(rgb,atmosphere.fog.rgb,fog);
    }
    return vec4<f32>(rgb,alpha);
}
