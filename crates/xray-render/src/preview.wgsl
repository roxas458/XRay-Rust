struct Camera { view_proj: mat4x4<f32>, }
struct MaterialParams { values: vec4<f32>, surface:vec4<f32>, }
@group(0) @binding(0) var<uniform> camera: Camera;
struct Atmosphere { fog:vec4<f32>, distance:vec4<f32>, direction:vec4<f32>, sun:vec4<f32>, ambient:vec4<f32>, eye:vec4<f32>, }
@group(0) @binding(1) var<uniform> atmosphere: Atmosphere;
struct LocalLight { position_range:vec4<f32>, color_kind:vec4<f32>, direction_outer:vec4<f32>, attenuation_inner:vec4<f32>, }
struct LocalLights { values:array<LocalLight,8>, }
@group(0) @binding(2) var<uniform> lights:LocalLights;
fn local_illumination(p:vec3<f32>,n:vec3<f32>)->vec3<f32>{
    var result=vec3<f32>(0.0);
    for(var i=0u;i<8u;i+=1u){
        let l=lights.values[i];let r=l.position_range.w;
        let delta=l.position_range.xyz-p;let d2=dot(delta,delta);
        if r>0.0 && d2<r*r {
            let d=sqrt(max(d2,0.000001));let incoming=delta/d;
            var cone=1.0;
            if l.color_kind.w>0.5 {
                let outer=l.direction_outer.w;let inner=max(outer+0.0001,l.attenuation_inner.w);
                cone=smoothstep(outer,inner,dot(-incoming,l.direction_outer.xyz));
            }
            let fall=1.0-smoothstep(0.0,r,d);
            let denom=max(dot(l.attenuation_inner.xyz,vec3<f32>(1.0,d,d2)),1.0);
            result+=l.color_kind.rgb*abs(dot(n,incoming))*cone*fall*fall/denom;
        }
    }
    return min(result,vec3<f32>(4.0));
}
@group(1) @binding(0) var color_tex: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
@group(1) @binding(2) var<uniform> material: MaterialParams;
@group(1) @binding(3) var normal_tex:texture_2d<f32>;
@group(1) @binding(4) var detail_tex:texture_2d<f32>;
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
    let dx=dpdx(v.world_pos);
    let dy=dpdy(v.world_pos);
    let ux=dpdx(v.uv);
    let uy=dpdy(v.uv);
    let n=cross(dx,dy);
    var normal=n/max(length(n),0.000001);
    var texel=textureSample(color_tex,color_sampler,v.uv);
    let scale=material.surface.z;
    if scale>0.0 && v.depth<55.0 {
        let detail=textureSampleGrad(detail_tex,color_sampler,v.uv*scale,ux*scale,uy*scale).rgb;
        let fade=(1.0-smoothstep(15.0,55.0,v.depth))*0.65;
        texel=vec4<f32>(texel.rgb*mix(vec3<f32>(1.0),clamp(detail*2.0,vec3<f32>(0.3),vec3<f32>(1.8)),fade),texel.a);
    }
    var gloss=0.0;
    let det=ux.x*uy.y-ux.y*uy.x;
    if material.surface.x>0.5 && v.depth<90.0 && abs(det)>0.00000001 && length(n)>0.000001 {
        let map=textureSampleGrad(normal_tex,color_sampler,v.uv,ux,uy);
        let t=(dx*uy.y-dy*ux.y)/det;
        let b=(dy*ux.x-dx*uy.x)/det;
        let tangent=t/max(length(t),0.000001);
        let bitangent=b-tangent*dot(tangent,b);
        let bit=bitangent/max(length(bitangent),0.000001);
        let local=map.rgb*2.0-vec3<f32>(1.0);
        let mapped=tangent*local.x+bit*local.y+normal*local.z;
        if length(mapped)>0.001 {
            let fade=1.0-smoothstep(35.0,90.0,v.depth);
            let mixed=mix(normal,mapped/length(mapped),fade*0.8);
            normal=mixed/max(length(mixed),0.000001);
            gloss=map.a*map.a*fade;
        }
    }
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
            let bias=0.0008+0.002*(1.0-sun);
            let sample_visibility=textureSampleCompareLevel(shadow_depth,shadow_sampler,suv,sc.z-bias);
            let edge=min(min(suv.x,1.0-suv.x),min(suv.y,1.0-suv.y));
            visibility=mix(1.0,sample_visibility,smoothstep(0.0,0.08,edge));
        }
        let to_eye=atmosphere.eye.xyz-v.world_pos;
        let view_dir=to_eye/max(length(to_eye),0.0001);
        let half_vector=view_dir-normalize(atmosphere.direction.xyz);
        let half_dir=half_vector/max(length(half_vector),0.0001);
        let highlight=gloss*0.14*pow(abs(dot(normal,half_dir)),16.0)*sun;
        let direct=atmosphere.sun.rgb*(sun+highlight)*ao*ao*mix(0.18,1.0,visibility);
        let local=local_illumination(v.world_pos,normal);
        rgb=texel.rgb*max(indirect+direct+local,vec3<f32>(0.045));
        rgb *= 1.0 - 0.18*atmosphere.distance.z;
    }
    // Authored self-lit materials retain visible color in darkness. This
    // is a bounded forward approximation, not the retail emissive pass.
    if material.surface.y>0.5 {
        rgb=max(rgb,texel.rgb*material.surface.y);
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
