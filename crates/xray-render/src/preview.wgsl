struct Camera { view_proj: mat4x4<f32>, viewport:vec4<f32>, }
struct MaterialParams { values: vec4<f32>, surface:vec4<f32>, pbr:vec4<f32>, }
@group(0) @binding(0) var<uniform> camera: Camera;
struct Atmosphere { fog:vec4<f32>, distance:vec4<f32>, direction:vec4<f32>, sun:vec4<f32>, ambient:vec4<f32>, eye:vec4<f32>, environment:vec4<f32>, controls:vec4<f32>, gi:vec4<f32>, hemi:vec4<f32>, }
@group(0) @binding(1) var<uniform> atmosphere: Atmosphere;
struct LocalLight { position_range:vec4<f32>, color_kind:vec4<f32>, direction_outer:vec4<f32>, attenuation_inner:vec4<f32>, }
struct LocalLights { values:array<LocalLight,8>, }
@group(0) @binding(2) var<uniform> lights:LocalLights;
@group(0) @binding(3) var env_a:texture_cube<f32>;
@group(0) @binding(4) var env_b:texture_cube<f32>;
@group(0) @binding(5) var env_sampler:sampler;
@group(0) @binding(6) var brdf_lut:texture_2d<f32>;
struct AmbientProbe { position_radius:vec4<f32>, color_power:vec4<f32>, }
struct AmbientProbes { values:array<AmbientProbe,8>, }
@group(0) @binding(7) var<uniform> probes:AmbientProbes;
fn environment_lod(direction:vec3<f32>,roughness:f32)->vec3<f32>{
    if atmosphere.sun.w<0.5{return mix(atmosphere.ambient.rgb,atmosphere.fog.rgb,clamp(direction.y*0.5+0.5,0.0,1.0));}
    let a=roughness*f32(textureNumLevels(env_a)-1u);
    let b=roughness*f32(textureNumLevels(env_b)-1u);
    let first=textureSampleLevel(env_a,env_sampler,direction,a).rgb;
    if atmosphere.gi.z>0.5{return first*atmosphere.environment.rgb;}
    return mix(first,textureSampleLevel(env_b,env_sampler,direction,b).rgb,atmosphere.ambient.w)*atmosphere.environment.rgb;
}
fn probe_ambient(p:vec3<f32>)->vec3<f32>{
    if atmosphere.gi.y<0.5{return atmosphere.ambient.rgb;}
    var total=1.0;var color=atmosphere.ambient.rgb;
    for(var i=0u;i<8u;i+=1u){
        let probe=probes.values[i];
        let r=probe.position_radius.w;
        if r>0.0{
            let weight=max(1.0-length(p-probe.position_radius.xyz)/r,0.0)*probe.color_power.w;
            total+=weight;color+=probe.color_power.rgb*weight;
        }
    }
    return color/total;
}
fn environment_color(direction:vec3<f32>)->vec3<f32>{
    if atmosphere.sun.w>0.5{
        let first=textureSampleLevel(env_a,env_sampler,direction,0.0).rgb;
        if atmosphere.gi.z>0.5{return first*atmosphere.environment.rgb;}
        return mix(first,textureSampleLevel(env_b,env_sampler,direction,0.0).rgb,atmosphere.ambient.w)*atmosphere.environment.rgb;
    }
    return mix(atmosphere.ambient.rgb,atmosphere.fog.rgb,clamp(direction.y*0.5+0.5,0.0,1.0));
}
struct RainShadowParams { matrix:mat4x4<f32>, settings:vec4<f32>, }
@group(2) @binding(5) var<uniform> rain_shadow:RainShadowParams;
@group(2) @binding(6) var rain_depth:texture_depth_2d_array;
fn rain_exposure(p:vec3<f32>)->f32{
    if rain_shadow.settings.x<0.5{return 1.0;}
    let c=rain_shadow.matrix*vec4<f32>(p,1.0);
    let uv=vec2<f32>(c.x*0.5+0.5,0.5-c.y*0.5);
    if any(uv<vec2<f32>(0.0))||any(uv>vec2<f32>(1.0))||c.z<0.0||c.z>1.0{return 1.0;}
    let edge=min(min(uv.x,1.0-uv.x),min(uv.y,1.0-uv.y));
    let value=textureSampleCompareLevel(rain_depth,shadow_sampler,uv,0,c.z-0.0025);
    return mix(1.0,value,smoothstep(0.0,0.07,edge));
}
fn wet_factor(normal:vec3<f32>,position:vec3<f32>)->f32{
    if atmosphere.environment.w<=0.0||abs(normal.y)<=0.45{return 0.0;}
    let distance=length(position-atmosphere.eye.xyz);
    if distance>=100.0{return 0.0;}
    return rain_exposure(position)*atmosphere.environment.w*smoothstep(0.45,0.9,abs(normal.y))*(1.0-smoothstep(35.0,100.0,distance));
}
// One attenuation/cone contract for both legacy and physically based paths.
fn light_attenuation(l:LocalLight,d:f32,d2:f32,incoming:vec3<f32>)->f32{
    var cone=1.0;
    if l.color_kind.w>0.5{
        cone=smoothstep(l.direction_outer.w,max(l.direction_outer.w+0.0001,l.attenuation_inner.w),dot(-incoming,l.direction_outer.xyz));
    }
    let fall=1.0-smoothstep(0.0,l.position_range.w,d);
    let denom=max(dot(l.attenuation_inner.xyz,vec3<f32>(1.0,d,d2)),1.0);
    return cone*fall*fall/denom;
}
fn local_illumination(p:vec3<f32>,n:vec3<f32>)->vec3<f32>{
    var result=vec3<f32>(0.0);
    for(var i=0u;i<8u;i+=1u){
        let l=lights.values[i];let r=l.position_range.w;
        let delta=l.position_range.xyz-p;let d2=dot(delta,delta);
        if r>0.0 && d2<r*r {
            let d=sqrt(max(d2,0.000001));let incoming=delta/d;
            let diffuse=max(dot(n,incoming),0.0);
            let power=light_attenuation(l,d,d2,incoming);
            if diffuse>0.0&&power>0.0{result+=l.color_kind.rgb*diffuse*power*spot_visibility(i,p,diffuse);}
        }
    }
    return min(result,vec3<f32>(4.0));
}
@group(1) @binding(0) var color_tex: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
@group(1) @binding(2) var<uniform> material: MaterialParams;
@group(1) @binding(3) var normal_tex:texture_2d<f32>;
@group(1) @binding(4) var detail_tex:texture_2d<f32>;
@group(1) @binding(5) var height_tex:texture_2d<f32>;
struct ShadowParams { matrix:mat4x4<f32>, settings:vec4<f32>, }
struct SunShadows { layers:array<ShadowParams,3>, }
struct SpotShadows { layers:array<ShadowParams,2>, }
@group(2) @binding(0) var<uniform> shadow:SunShadows;
@group(2) @binding(1) var shadow_depth:texture_depth_2d_array;
@group(2) @binding(2) var shadow_sampler:sampler_comparison;
@group(2) @binding(3) var<uniform> spot_shadow:SpotShadows;
@group(2) @binding(4) var spot_depth:texture_depth_2d_array;
fn sun_visibility(p:vec3<f32>,slope:f32)->f32{
    // Resolve from the nearest cascade. Fully interior pixels have no
    // contribution from larger cascades, but boundary blending is retained.
    var visibility=0.0;var remaining=1.0;
    for(var i=0;i<3;i+=1){
        let layer=shadow.layers[i];
        if layer.settings.x<0.5 {continue;}
        let sc=layer.matrix*vec4<f32>(p,1.0);
        let uv=vec2<f32>(sc.x*0.5+0.5,0.5-sc.y*0.5);
        if any(uv<vec2<f32>(0.0))||any(uv>vec2<f32>(1.0))||sc.z<0.0||sc.z>1.0{continue;}
        let dims=vec2<f32>(textureDimensions(shadow_depth,0));
        let bias=clamp((0.0008+0.002*(1.0-clamp(slope,0.0,1.0)))*1024.0/dims.x,0.0004,0.005);
        let edge=min(min(uv.x,1.0-uv.x),min(uv.y,1.0-uv.y));
        let weight=smoothstep(0.0,0.08,edge);
        if weight>0.0{
            var sample_visibility=textureSampleCompareLevel(shadow_depth,shadow_sampler,uv,i,sc.z-bias);
            if layer.settings.w>0.5{
                let texel=0.75/dims;
                var total=0.0;
                for(var y=0u;y<2u;y+=1u){for(var x=0u;x<2u;x+=1u){
                    let offset=(vec2<f32>(f32(x),f32(y))*2.0-vec2<f32>(1.0))*texel;
                    total+=textureSampleCompareLevel(shadow_depth,shadow_sampler,clamp(uv+offset,vec2<f32>(0.0),vec2<f32>(1.0)),i,sc.z-bias);
                }}
                sample_visibility=total*0.25;
            }
            visibility+=remaining*weight*sample_visibility;
            remaining*=1.0-weight;
            if remaining<=0.0{return visibility;}
        }
    }
    return visibility+remaining;
}
fn spot_visibility(i:u32,p:vec3<f32>,slope:f32)->f32{
    var slot=-1;
    for(var j=0;j<2;j+=1){
        if spot_shadow.layers[j].settings.x>0.5&&abs(f32(i)-spot_shadow.layers[j].settings.z)<0.1{slot=j;}
    }
    if slot<0{return 1.0;}
    let h=spot_shadow.layers[slot].matrix*vec4<f32>(p,1.0);
    if h.w<=0.0 {return 1.0;}
    let c=h.xyz/h.w;let uv=vec2<f32>(c.x*0.5+0.5,0.5-c.y*0.5);
    if any(uv<vec2<f32>(0.0))||any(uv>vec2<f32>(1.0))||c.z<0.0||c.z>1.0{return 1.0;}
    let bias=0.001+0.002*(1.0-clamp(slope,0.0,1.0));
    let edge=min(min(uv.x,1.0-uv.x),min(uv.y,1.0-uv.y));
    if edge<=0.0{return 1.0;}
    let texel=0.75/vec2<f32>(textureDimensions(spot_depth,0));
    var visibility=0.0;
    for(var y=0u;y<2u;y+=1u){for(var x=0u;x<2u;x+=1u){
        let offset=(vec2<f32>(f32(x),f32(y))*2.0-vec2<f32>(1.0))*texel;
        visibility+=textureSampleCompareLevel(spot_depth,shadow_sampler,uv+offset,slot,c.z-bias);
    }}
    return mix(1.0,visibility*0.25,smoothstep(0.0,0.04,edge));
}
struct In { @location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) light: f32, }
struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) world_pos: vec3<f32>, @location(2) light: f32, @location(3) depth: f32, @location(4) sun_access:f32, }
fn vegetation_offset(p:vec3<f32>,bend:f32,kind:f32,time:f32)->vec3<f32>{
    let amplitude=select(1.0,2.0,kind>1.5);
    let wave=sin(time*1.8+p.x*0.12+p.z*0.09);
    let gust=0.82+0.18*sin(time*0.43+p.x*0.035+p.z*0.025);
    let secondary=cos(time*1.2+p.z*0.14);
    let flutter=sin(time*3.1+p.x*0.41+p.z*0.27);
    let flex=bend*bend*amplitude;
    return vec3<f32>((wave*0.12*gust+flutter*0.018)*flex,-abs(wave)*0.014*flex,(secondary*0.07*gust+flutter*0.012)*flex);
}
@vertex fn vs_main(v: In) -> Out {
    var o: Out;
    var pos=v.position;
    var light=v.light;var sun_access=1.0;
    if material.values.w>0.5 {
        let packed=max(-v.light-1.0,0.0);
        let bend=floor(packed)/255.0;
        light=fract(packed)*2.0;
        pos+=vegetation_offset(pos,bend,material.values.w,atmosphere.direction.w);
        sun_access=light;
    }else if v.light>=2.0{
        let packed=u32(v.light-2.0);light=f32(packed>>8u)/255.0;sun_access=f32(packed&255u)/255.0;
    }
    o.clip = camera.view_proj * vec4<f32>(pos,1.0);
    o.uv = v.uv;
    o.world_pos = pos;
    o.light = light;o.sun_access=sun_access;
    o.depth = o.clip.w;
    return o;
}
struct SurfaceSample { albedo:vec4<f32>, normal:vec3<f32>, gloss:f32, ao:f32, emission:f32, }
// The terrain detail atlas has four independent periodic tiles with gutters.
// Sample only mip zero and fade to the stored per-layer mean at unresolved frequencies.
fn terrain_detail(uv:vec2<f32>,world_xz:vec2<f32>,wx:vec2<f32>,wy:vec2<f32>,depth:f32,scale:f32)->vec3<f32>{
    let dimensions=vec2<f32>(textureDimensions(detail_tex,0));
    let stride=vec2<f32>(dimensions.x,dimensions.y-1.0)*0.5;let inner=stride-vec2<f32>(2.0);
    // World-aligned close detail avoids stretching a few repeats across the
    // entire level mask. The mask remains in its original authored UV space.
    // Fade high frequencies into the authored layer average in the distance.
    let repeat_rate=clamp(scale/128.0,0.0625,0.5);
    let tile_uv=vec2<f32>(1.0)+fract(world_xz*repeat_rate)*inner;
    let mask_size=vec2<f32>(textureDimensions(height_tex,0));
    let mask_uv=clamp(uv,vec2<f32>(0.5)/mask_size,vec2<f32>(1.0)-vec2<f32>(0.5)/mask_size);
    let weights=textureSampleLevel(height_tex,color_sampler,mask_uv,0.0);
    let sum=dot(weights,vec4<f32>(1.0));
    if sum<0.0001{return vec3<f32>(1.0);}
    let gx=wx*repeat_rate;let gy=wy*repeat_rate;
    let lengths=vec2<f32>(length(gx*inner),length(gy*inner));
    let footprint=max(lengths.x,lengths.y);
    let minor=min(lengths.x,lengths.y);
    let major_axis=select(gy,gx,lengths.x>=lengths.y);
    let anisotropic=footprint>1.5&&minor<footprint*0.6;
    let fade=(1.0-smoothstep(1.0,4.0,select(footprint,max(minor,footprint*0.5),anisotropic)))*(1.0-smoothstep(35.0,100.0,depth));
    var rgb=vec3<f32>(0.0);
    for(var i=0u;i<4u;i+=1u){
        if weights[i]>0.0001{
            let offset=vec2<f32>(f32(i%2u),f32(i/2u))*stride;
            let mean=textureLoad(detail_tex,vec2<i32>(i32(i),i32(dimensions.y)-1),0).rgb;
            var color=mean;
            if fade>0.0{
                var detail_color=mean;
                // Two taps along the dominant footprint, wrapping inside
                // the same authored tile before adding its atlas offset.
                if anisotropic{
                    let uv0=vec2<f32>(1.0)+fract(world_xz*repeat_rate-major_axis*0.25)*inner;
                    let uv1=vec2<f32>(1.0)+fract(world_xz*repeat_rate+major_axis*0.25)*inner;
                    detail_color=0.5*(textureSampleLevel(detail_tex,color_sampler,(uv0+offset)/dimensions,0.0).rgb+
                        textureSampleLevel(detail_tex,color_sampler,(uv1+offset)/dimensions,0.0).rgb);
                }else{detail_color=textureSampleLevel(detail_tex,color_sampler,(tile_uv+offset)/dimensions,0.0).rgb;}
                color=mix(mean,detail_color,fade);
            }
            rgb+=color*(weights[i]/sum);
        }
    }
    // A detail of sRGB 0.5 is neutral in the legacy multiply-by-two rule.
    return clamp(rgb/0.21404114,vec3<f32>(0.0),vec3<f32>(4.0));
}
// Normal atlas uses the same authored RGBA weights and periodic coordinates
// as diffuse. Do not generate mipmaps across tile boundaries.
fn terrain_normal(uv:vec2<f32>,p:vec2<f32>,wx:vec2<f32>,wy:vec2<f32>,depth:f32,scale:f32)->vec4<f32>{
    let dimensions=vec2<f32>(textureDimensions(normal_tex,0));
    let stride=vec2<f32>(dimensions.x,dimensions.y-1.0)*0.5;
    let inner=stride-vec2<f32>(2.0);
    let repeat_rate=clamp(scale/128.0,0.0625,0.5);
    let tile=vec2<f32>(1.0)+fract(p*repeat_rate)*inner;
    let ms=vec2<f32>(textureDimensions(height_tex,0));
    let weights=textureSampleLevel(height_tex,color_sampler,clamp(uv,vec2<f32>(0.5)/ms,vec2<f32>(1.0)-vec2<f32>(0.5)/ms),0.0);
    let sum=dot(weights,vec4<f32>(1.0));
    if sum<0.0001{return vec4<f32>(0.0,0.0,1.0,0.0);}
    let footprint=max(length(wx*repeat_rate*inner),length(wy*repeat_rate*inner));
    let fade=(1.0-smoothstep(1.0,4.0,footprint))*(1.0-smoothstep(35.0,100.0,depth));
    if fade<=0.0{return vec4<f32>(0.0,0.0,1.0,0.0);}
    var blended=vec4<f32>(0.0);
    for(var i=0u;i<4u;i+=1u){
        if weights[i]>0.0001{
            let offset=vec2<f32>(f32(i%2u),f32(i/2u))*stride;
            let v=textureSampleLevel(normal_tex,color_sampler,(tile+offset)/dimensions,0.0);
            blended+=vec4<f32>(v.rgb*2.0-vec3<f32>(1.0),v.a)*(weights[i]/sum);
        }
    }
    let local=mix(vec3<f32>(0.0,0.0,1.0),blended.xyz,fade);
    return vec4<f32>(local/max(length(local),0.0001),blended.w*fade);
}
fn sample_surface(v:Out)->SurfaceSample {
    let dx=dpdx(v.world_pos);
    let dy=dpdy(v.world_pos);
    let ux=dpdx(v.uv);
    let uy=dpdy(v.uv);
    let n=cross(dx,dy);
    var normal=n/max(length(n),0.000001);
    let view_delta=atmosphere.eye.xyz-v.world_pos;
    if dot(normal,view_delta)<0.0{normal=-normal;}
    let det=ux.x*uy.y-ux.y*uy.x;
    var uv=v.uv;
    if material.surface.w>0.5 && material.values.x==0.0 && v.depth<20.0 && abs(det)>0.00000001 && length(n)>0.000001 {
        let t=(dx*uy.y-dy*ux.y)/det;let b=(dy*ux.x-dx*uy.x)/det;
        let tangent=t/max(length(t),0.000001);
        let bitangent=b-tangent*dot(tangent,b);let bit=bitangent/max(length(bitangent),0.000001);
        let view=atmosphere.eye.xyz-v.world_pos;let eye=view/max(length(view),0.000001);
        let direction=vec2<f32>(dot(eye,tangent),dot(eye,bit))*0.02/max(abs(dot(eye,normal)),0.3);
        let fade=1.0-smoothstep(8.0,20.0,v.depth);
        let height=textureSampleGrad(height_tex,color_sampler,uv,ux,uy).r;
        let first=clamp(direction*(height-0.5),vec2<f32>(-0.025),vec2<f32>(0.025))*fade;
        let second=textureSampleGrad(height_tex,color_sampler,uv+first,ux,uy).r;
        let refined=clamp(direction*((height+second)*0.5-0.5),vec2<f32>(-0.025),vec2<f32>(0.025))*fade;
        uv+=refined;
    }
    var texel=textureSampleGrad(color_tex,color_sampler,uv,ux,uy);
    // All derivatives are computed above. Discard the same alpha-tested
    // fragments as before, prior to expensive detail and tangent-space work.
    let mode=material.values.x;
    if ((mode==1.0||mode==2.0)&&texel.a<material.values.y){discard;}
    let scale=material.surface.z;
    if material.surface.w<0.0 && scale>0.0 {
        texel=vec4<f32>(texel.rgb*terrain_detail(uv,v.world_pos.xz,dx.xz,dy.xz,v.depth,scale),texel.a);
    }else if scale>0.0 && v.depth<55.0 {
        let detail=textureSampleGrad(detail_tex,color_sampler,uv*scale,ux*scale,uy*scale).rgb;
        let footprint=max(length(ux*scale),length(uy*scale));
        let fade=(1.0-smoothstep(15.0,55.0,v.depth))*(1.0-smoothstep(0.08,0.25,footprint))*0.65;
        texel=vec4<f32>(texel.rgb*mix(vec3<f32>(1.0),clamp(detail/0.21404114,vec3<f32>(0.3),vec3<f32>(2.5)),fade),texel.a);
    }
    var gloss=0.0;
    if material.surface.x>0.5 && material.surface.w<0.0 && scale>0.0 && v.depth<100.0 {
        let map=terrain_normal(uv,v.world_pos.xz,dx.xz,dy.xz,v.depth,scale);
        let x=vec3<f32>(1.0,0.0,0.0);
        let tangent=x-normal*dot(x,normal);
        if length(tangent)>0.001{
            let t=normalize(tangent);let b=normalize(cross(t,normal));
            let mapped=t*map.x+b*map.y+normal*map.z;
            if length(mapped)>0.001{normal=normalize(mapped);gloss=map.w*map.w;}
        }
    }else if material.surface.x>0.5 && v.depth<90.0 && abs(det)>0.00000001 && length(n)>0.000001 {
        let map=textureSampleGrad(normal_tex,color_sampler,uv,ux,uy);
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
    return SurfaceSample(texel,normal,gloss,clamp(v.light,0.0,1.0),material.surface.y);
}
fn brdf(albedo:vec3<f32>,n:vec3<f32>,v:vec3<f32>,l:vec3<f32>,roughness:f32,metallic:f32)->vec3<f32>{
    let h0=v+l;let h=h0/max(length(h0),0.0001);
    let nv=max(dot(n,v),0.0001);let nl=max(dot(n,l),0.0);
    let nh=max(dot(n,h),0.0);let vh=clamp(dot(v,h),0.0,1.0);
    let a=roughness*roughness;let a2=a*a;
    let d0=nh*nh*(a2-1.0)+1.0;
    let distribution=a2/max(3.14159265*d0*d0,0.00001);
    let k=(roughness+1.0)*(roughness+1.0)/8.0;
    let geometry=(nv/(nv*(1.0-k)+k))*(nl/max(nl*(1.0-k)+k,0.0001));
    let f0=mix(vec3<f32>(0.04),albedo,metallic);
    let f=f0+(vec3<f32>(1.0)-f0)*pow(1.0-vh,5.0);
    let specular=distribution*geometry*f/max(4.0*nv*nl,0.0001);
    let diffuse=(vec3<f32>(1.0)-f)*(1.0-metallic)*albedo/3.14159265;
    return (diffuse+specular)*nl;
}
fn pbr_local(albedo:vec3<f32>,n:vec3<f32>,v:vec3<f32>,p:vec3<f32>,rough:f32,metal:f32)->vec3<f32>{
    var rgb=vec3<f32>(0.0);
    for(var i=0u;i<8u;i+=1u){
        let l=lights.values[i];let delta=l.position_range.xyz-p;let d2=dot(delta,delta);let r=l.position_range.w;
        if r>0.0&&d2<r*r{
            let d=sqrt(max(d2,0.000001));let incoming=delta/d;
            let power=light_attenuation(l,d,d2,incoming);
            let nl=max(dot(n,incoming),0.0);
            if nl>0.0&&power>0.0{rgb+=brdf(albedo,n,v,incoming,rough,metal)*l.color_kind.rgb*power*spot_visibility(i,p,nl);}
        }
    }
    return min(rgb,vec3<f32>(8.0));
}
fn legacy_roughness(gloss:f32,base:f32)->f32{return clamp(base-gloss*0.65,0.12,1.0);}
fn puddle_factor(p:vec3<f32>,n:vec3<f32>,wet:f32,eligible:f32)->f32{
    if atmosphere.controls.y<=0.0||eligible<=0.0||wet<=0.55||abs(n.y)<=0.92{return 0.0;}
    let puddle_pattern=sin(p.x*0.47+sin(p.z*0.27))*cos(p.z*0.39)+0.3*sin(p.x*1.1+p.z*0.8);
    return atmosphere.controls.y*eligible*smoothstep(0.55,0.9,wet)*smoothstep(0.92,0.995,abs(n.y))*smoothstep(0.1,0.65,puddle_pattern);
}
fn shade_surface(albedo:vec3<f32>,normal:vec3<f32>,gloss:f32,ao:f32,sun_access:f32,emission:f32,position:vec3<f32>,contact_ao:f32,profile:vec3<f32>,foliage:bool)->vec3<f32>{
    let light = (0.50 + 0.50 * abs(dot(normal,normalize(vec3<f32>(0.4,1.0,0.25))))) * clamp(ao,0.0,1.0);
    var rgb = albedo * light;
    if atmosphere.distance.w > 0.5 {
        // Two-sided preview surfaces need consistent diffuse shading.
        let sun_direction=-atmosphere.direction.xyz/max(length(atmosphere.direction.xyz),0.0001);
        let ndl=dot(normal,sun_direction);
        let sun=select(max(ndl,0.0),clamp(abs(ndl)*0.7+0.15,0.0,1.0),foliage);
        // Authored lightmap hemisphere values act as baked occlusion.
        // Separate diffuse ambient and direct sunlight rather than applying
        // the same attenuation to both. This is not a dynamic shadow map.
        
        let ambient=probe_ambient(position);
        let sky_access=clamp(ao,0.0,1.0);
        let hemi_orientation=select(0.35+0.65*clamp(normal.y*0.5+0.5,0.0,1.0),0.60+0.40*abs(normal.y),foliage);
        let hemisphere=atmosphere.hemi.rgb*hemi_orientation*sky_access;
        let retail_lighting=atmosphere.hemi.w>0.5;
        let baked=clamp(ao,0.0,1.0);
        // Keep local/direct illumination independent from the baked
        // hemisphere term; modulated ambient avoids bright indoor leaks.
        let ambient_factor=select(1.0,0.55+0.45*baked,retail_lighting);
        // Bounded diffuse bounce retains readable shaded surfaces without adding sunlight.
        let bounce=min(vec3<f32>(0.12),vec3<f32>(0.045)+max(ambient,atmosphere.hemi.rgb)*0.20);
        let indirect=max(ambient*ambient_factor+hemisphere,bounce)*contact_ao;
        let daylight=smoothstep(-0.02,0.08,sun_direction.y);
        let solar_access=clamp(sun_access,0.0,1.0)*daylight;
        var visibility=1.0;
        if solar_access>0.001&&(sun>0.0||foliage){visibility=sun_visibility(position,sun);}
        let to_eye=atmosphere.eye.xyz-position;
        let view_dir=to_eye/max(length(to_eye),0.0001);
        let half_vector=view_dir+sun_direction;
        let half_dir=half_vector/max(length(half_vector),0.0001);
        var wet=0.0;
        if profile.z>0.5&&emission<0.5{wet=wet_factor(normal,position)*(1.0-clamp(emission,0.0,1.0))*profile.z;}
        let puddle=puddle_factor(position,normal,wet,profile.z);
        let shine=mix(gloss,max(gloss,0.7),wet)*select(1.0,0.35,foliage);
        // A dielectric's highlight is reflected light, not diffuse
        // albedo. Keep it separate so dark materials retain solar glints.
        let highlight=shine*0.14*pow(max(dot(normal,half_dir),0.0),16.0)*sun;
        let solar=atmosphere.sun.rgb*solar_access*mix(0.10,1.0,visibility);
        let direct=solar*sun;
        // Two-sided leaf transmission approximation: light behind the
        // visible leaf, bounded by the authored sunlight and shadow map.
        let leaf_transmission=select(0.0,0.24*max(-ndl,0.0)*max(dot(-view_dir,sun_direction),0.0),foliage);
        let transmitted=albedo*solar*leaf_transmission*vec3<f32>(0.95,1.0,0.70);
        // Do not pay for legacy local light sampling in the PBR branch.
        var local=vec3<f32>(0.0);
        if atmosphere.controls.x<=0.5{local=local_illumination(position,normal);}
        rgb=albedo*(indirect+direct+local)+solar*highlight;
        // Low-cost analytic sky response, not a reflected scene or cubemap.
        let facing=abs(dot(normal,view_dir));
        let sky_reflection=reflect(-view_dir,select(-normal,normal,dot(normal,view_dir)>=0.0));
        
        let fresnel=0.04+0.96*pow(1.0-clamp(facing,0.0,1.0),5.0);
        if atmosphere.controls.x<=0.5&&retail_lighting&&profile.x>0.5{
            let metal=clamp(profile.x,0.0,1.0);
            let f0=mix(vec3<f32>(0.04),albedo,metal);
            let f=f0+(vec3<f32>(1.0)-f0)*pow(1.0-clamp(facing,0.0,1.0),5.0);
            let rough=legacy_roughness(gloss,profile.y);
            let reflected=environment_lod(sky_reflection,rough);
            // Separate tinted specular from the diffuse response; this is
            // an independent legacy approximation, not the retail LUT.
            rgb=albedo*(indirect+local+direct)*(1.0-metal*0.65);
            rgb+=f*solar*highlight;
            rgb+=reflected*f*(0.15+0.5*shine)*baked*contact_ao;
        }else if atmosphere.controls.x<=0.5{
            rgb*=1.0-wet*0.25;
            if shine>0.001{rgb+=environment_color(sky_reflection)*shine*fresnel*(0.12+wet*0.28)*contact_ao*(0.2+0.8*baked);}
        }
        if atmosphere.controls.x>0.5{
            let n=select(-normal,normal,dot(normal,view_dir)>=0.0);
            let rough=mix(mix(legacy_roughness(gloss,profile.y),0.24,wet),0.08,puddle);
            let metal=clamp(profile.x,0.0,1.0);
            let base=albedo*(1.0-wet*0.25);
            let incoming=sun_direction;
            let sun_term=brdf(base,n,view_dir,incoming,rough,metal)*solar;
            let f0=mix(vec3<f32>(0.04),base,metal);
            let f=f0+(vec3<f32>(1.0)-f0)*pow(1.0-clamp(dot(n,view_dir),0.0,1.0),5.0);
            let env_color=environment_color(reflect(-view_dir,n));
            var indirect_spec=mix(env_color,ambient,rough*rough)*f*(1.0-rough*0.65)*contact_ao;
            var indirect_diffuse=base*indirect*(1.0-metal);
            if atmosphere.gi.x>0.5{
                let nv=clamp(dot(n,view_dir),0.0,1.0);
                let lut=textureSampleLevel(brdf_lut,env_sampler,vec2<f32>(nv,rough),0.0).rg;
                let spec=environment_lod(reflect(-view_dir,n),rough);
                let baked=clamp(ao,0.0,1.0)*contact_ao;
                indirect_spec=spec*(f0*lut.x+vec3<f32>(lut.y))*baked;
                let diffuse_env=environment_lod(n,1.0);
                indirect_diffuse=base*(1.0-metal)*(vec3<f32>(1.0)-f)*mix(ambient,diffuse_env,0.35)*baked;
            }
            rgb=indirect_diffuse+sun_term+pbr_local(base,n,view_dir,position,rough,metal)+indirect_spec;
        }
        rgb+=transmitted;
        if puddle>0.0{rgb=mix(rgb,environment_color(sky_reflection)*0.55+rgb*0.35,puddle*0.6);}
        // Weather keyframes already provide the direct and ambient colors;
        // do not darken every interior and self-lit surface again solely for rain.
    }
    // Authored self-lit materials retain visible color in darkness. This
    // is a bounded forward approximation, not the retail emissive pass.
    if emission>0.5 {
        rgb=max(rgb,albedo*emission);
    }
    return rgb;
}
// Authored weather intensity controls a bounded shadowed near-volume integral.
// The extra term is independent of the existing fog approximation. Only
// points covered by active sun maps contribute, preventing unshadowed leaks
// outside the cascade coverage. Eight midpoint samples, no new GPU targets.
fn sun_shafts(position:vec3<f32>)->vec3<f32>{
    if atmosphere.gi.w<=0.0||atmosphere.distance.w<0.5||shadow.layers[0].settings.x<0.5{return vec3<f32>(0.0);}
    let delta=position-atmosphere.eye.xyz;
    let distance=length(delta);
    if distance<0.01{return vec3<f32>(0.0);}
    let ray=delta/distance;let sun=-normalize(atmosphere.direction.xyz);
    if sun.y<=0.02{return vec3<f32>(0.0);}
    let phase=pow(max(dot(ray,sun),0.0),6.0);
    if phase<0.001{return vec3<f32>(0.0);}
    let path=min(distance,48.0);
    var sum=0.0;
    for(var i=0u;i<8u;i+=1u){
        let t=(f32(i)+0.5)*path/8.0;
        let p=atmosphere.eye.xyz+ray*t;
        var coverage=0.0;
        for(var j=0u;j<3u;j+=1u){
            let layer=shadow.layers[j];
            if layer.settings.x<0.5{continue;}
            let sc=layer.matrix*vec4<f32>(p,1.0);
            let edge=min(1.0-abs(sc.x),1.0-abs(sc.y));
            if sc.z>=0.0&&sc.z<=1.0{coverage=max(coverage,smoothstep(0.0,0.16,edge));}
        }
        if coverage>0.0{sum+=coverage*sun_visibility(p,1.0)*exp(-t/64.0);}
    }
    return atmosphere.sun.rgb*phase*(sum/8.0)*(1.0-exp(-path/32.0))*atmosphere.gi.w*0.18*(1.0-atmosphere.distance.z*0.7);
}
// Observer-relative height fog: integrate a bounded exponential density
// profile analytically. The near-horizontal limit avoids cancellation.
struct FogPath{amount:f32,extinction:f32,path:f32,gradient:f32,average:f32,}
fn fog_path(position:vec3<f32>,depth:f32)->FogPath{
    let start=atmosphere.distance.x;let finish=max(start+1.0,atmosphere.distance.y);
    let delta=position-atmosphere.eye.xyz;
    let distance=length(delta);
    let travel=select(max(depth,0.0),distance,atmosphere.distance.w>0.5);
    let linear_fog=smoothstep(start,finish,travel);
    let base=select(linear_fog*atmosphere.fog.w,linear_fog,atmosphere.distance.w>0.5);
    let path=min(distance,max(atmosphere.distance.y,0.0));
    let density=clamp(atmosphere.fog.w*(1.0+0.20*atmosphere.distance.z),0.0,1.0);
    if atmosphere.eye.w<0.5||atmosphere.distance.w<0.5||density<=0.001||path<=0.01{return FogPath(base,0.0,0.0,0.0,1.0);}
    let gradient=clamp(delta.y/max(distance,0.0001)*path*0.015,-1.2,3.0);
    var average=1.0-0.5*gradient+gradient*gradient/6.0;
    if abs(gradient)>0.01{average=(1.0-exp(-gradient))/gradient;}
    let optical=average*path/max(atmosphere.distance.y,10.0)*density*2.0;
    let extinction=1.0-exp(-max(optical,0.0));
    return FogPath(clamp(max(base,extinction),0.0,1.0),extinction,path,gradient,average);
}
fn apply_fog(rgb:vec3<f32>,position:vec3<f32>,depth:f32)->vec3<f32>{
    let fog=fog_path(position,depth);
    let base=mix(rgb,atmosphere.fog.rgb,fog.amount);
    let shafts=sun_shafts(position);
    if fog.extinction<=0.001{return base+shafts;}
    let delta=position-atmosphere.eye.xyz;
    let ray=delta/max(length(delta),0.0001);
    let sun=-atmosphere.direction.xyz/max(length(atmosphere.direction.xyz),0.0001);
    if sun.y<=0.02{return base+shafts;}
    let count=select(4u,8u,atmosphere.eye.w>1.5);
    var illumination=0.0;
    for(var i=0u;i<count;i+=1u){
        let fraction=(f32(i)+0.5)/f32(count);
        let weight=exp(-fog.gradient*fraction);
        illumination+=weight*sun_visibility(atmosphere.eye.xyz+ray*fog.path*fraction,1.0);
    }
    let mu=clamp(dot(ray,sun),-1.0,1.0);
    // Broad molecular response and bounded anisotropic aerosol phase.
    let g=0.55;
    let aerosol=(1.0-g*g)/pow(max(1.0+g*g-2.0*g*mu,0.1),1.5);
    let phase=0.12*(1.0+mu*mu)+0.18*min(aerosol,4.0);
    let lit=clamp(illumination/(f32(count)*max(fog.average,0.001)),0.0,1.0);
    let scattering=atmosphere.sun.rgb*phase*lit*fog.extinction*0.28*(1.0-atmosphere.distance.z*0.7);
    return base+scattering+shafts;
}
fn water_normal_at(v:Out)->vec3<f32>{
    let t=atmosphere.direction.w;
    let ripple=sin(v.world_pos.x*0.42+t*1.2)*cos(v.world_pos.z*0.36-t);
    let ripple2=sin(dot(v.world_pos.xz,vec2<f32>(0.31,0.63))-t*1.5);
    let water_uv=v.uv*1.7+vec2<f32>(t*0.023,-t*0.017);
    let dx=dpdx(v.uv);let dy=dpdy(v.uv);
    let fade=1.0-smoothstep(35.0,115.0,v.depth);
    var waves=vec2<f32>(0.0);
    if material.surface.x>0.5&&fade>0.0{
        let a=textureSampleGrad(normal_tex,color_sampler,water_uv,dx*1.7,dy*1.7).rg*2.0-vec2<f32>(1.0);
        let b=textureSampleGrad(normal_tex,color_sampler,v.uv*2.3+vec2<f32>(-t*0.014,t*0.019),dx*2.3,dy*2.3).rg*2.0-vec2<f32>(1.0);
        waves=a*0.65+b*0.35;
    }
    let rain=1.0+0.30*atmosphere.distance.z;
    return normalize(vec3<f32>((0.07*ripple+0.035*ripple2+waves.x*0.12)*fade*rain,1.0,(0.05*ripple2+waves.y*0.12)*fade*rain));
}
// Straight-alpha water compositing. Opaque screen samples already include fog.
struct WaterLayer { normal:vec3<f32>, fresnel:f32, body:vec3<f32>, reflected:vec3<f32>, glint:vec3<f32>, }
fn water_layer(v:Out)->WaterLayer{
    let eye=atmosphere.eye.xyz-v.world_pos;
    let view=eye/max(length(eye),0.0001);
    var n=water_normal_at(v);
    if dot(n,view)<0.0{n=-n;}
    let facing=clamp(dot(n,view),0.0,1.0);
    let grazing=1.0-facing;let g2=grazing*grazing;
    let fresnel=0.0204+0.9796*g2*g2*grazing;
    let tint=textureSampleGrad(color_tex,color_sampler,v.uv,dpdx(v.uv),dpdy(v.uv)).rgb;
    let body=tint*(vec3<f32>(0.12)+probe_ambient(v.world_pos)*0.60+atmosphere.hemi.rgb*0.25);
    let reflected=environment_lod(reflect(-view,n),clamp(0.08+0.18*atmosphere.distance.z+0.18*smoothstep(45.0,120.0,v.depth),0.0,1.0));
    let sun=-normalize(atmosphere.direction.xyz);
    let h=view+sun;
    let ndl=max(dot(n,sun),0.0);
    var glint=vec3<f32>(0.0);
    if ndl>0.0&&sun.y>0.0{
        let spec=pow(max(dot(n,h/max(length(h),0.0001)),0.0),mix(96.0,38.0,atmosphere.distance.z))*ndl;
        if spec>0.001{glint=atmosphere.sun.rgb*spec*sun_visibility(v.world_pos,ndl)*0.45*clamp(v.sun_access,0.0,1.0);}
    }
    return WaterLayer(n,fresnel,body,reflected,glint);
}
fn water_composite(v:Out,w:WaterLayer,scene:vec3<f32>,scene_confidence:f32,thickness:f32,reflection:vec4<f32>)->vec4<f32>{
    let absorption=mix(0.28,1.0-exp(-max(thickness,0.0)*0.16),scene_confidence);
    let body_weight=(1.0-w.fresnel)*clamp(absorption,0.08,0.96);
    let scene_weight=max(1.0-w.fresnel-body_weight,0.0)*scene_confidence;
    let reflection_weight=w.fresnel*clamp(reflection.a,0.0,1.0);
    let intrinsic_weight=max(body_weight+w.fresnel-reflection_weight,0.0);
    let alpha=clamp(body_weight+w.fresnel+scene_weight,0.001,1.0);
    var intrinsic=(w.body*body_weight+w.reflected*(w.fresnel-reflection_weight)+w.glint)/max(intrinsic_weight,0.001);
    if material.values.z>0.5{intrinsic=apply_fog(intrinsic,v.world_pos,v.depth);}
    // Scene and SSR samples have already passed opaque lighting and fog.
    let premul=intrinsic*intrinsic_weight+scene*scene_weight+reflection.rgb*reflection_weight;
    return vec4<f32>(premul/alpha,alpha);
}
fn shade_forward(v:Out)->vec4<f32>{
    let mode=material.values.x;
    if mode==3.0{return water_composite(v,water_layer(v),vec3<f32>(0.0),0.0,0.0,vec4<f32>(0.0));}
    // Generic additive/multiplicative texture families are not opaque lit
    // surfaces. Fog attenuates their contribution, rather than adding fog twice.
    if mode==4.0||mode==5.0{
        let texel=textureSampleGrad(color_tex,color_sampler,v.uv,dpdx(v.uv),dpdy(v.uv));
        if mode==4.0&&texel.a<material.values.y{discard;}
        var visibility=1.0;
        if material.values.z>0.5{visibility=1.0-fog_path(v.world_pos,v.depth).amount;}
        let opacity=clamp(texel.a*visibility,0.0,1.0);
        if mode==4.0{return vec4<f32>(max(texel.rgb,vec3<f32>(0.0)),opacity);}
        return vec4<f32>(mix(vec3<f32>(1.0),clamp(texel.rgb,vec3<f32>(0.0),vec3<f32>(1.0)),opacity),1.0);
    }
    let surface=sample_surface(v);
    let texel=surface.albedo;let normal=surface.normal;
    var rgb=shade_surface(texel.rgb,normal,surface.gloss,surface.ao,v.sun_access,surface.emission,v.world_pos,1.0,material.pbr.xyz,material.values.w>0.5);
    var alpha=1.0;
    if mode == 2.0 {
        alpha=texel.a;
        if material.pbr.w>0.5{
            let eye=atmosphere.eye.xyz-v.world_pos;
            let view=eye/max(length(eye),0.0001);
            let f=0.04+0.96*pow(1.0-clamp(abs(dot(normal,view)),0.0,1.0),5.0);
            let reflected=environment_color(reflect(-view,normal));
            rgb=mix(rgb,reflected,f*0.35);
            alpha=clamp(alpha+(1.0-alpha)*f*0.55,0.0,1.0);
        }
    }
    if material.values.z > 0.5 {
        rgb=apply_fog(rgb,v.world_pos,v.depth);
    }
    return vec4<f32>(rgb,alpha);
}

@fragment fn fs_main(v:Out)->@location(0) vec4<f32>{return shade_forward(v);}
@group(3) @binding(5) var opaque_snapshot:texture_2d<f32>;
// Trace against the immutable half-resolution opaque color/linear-depth snapshot.
fn snapshot_coord(uv:vec2<f32>,size:vec2<i32>)->vec2<i32>{
    // Snapshot owns a 2x2 source block, including the final odd row/column.
    return clamp(vec2<i32>(uv*camera.viewport.xy)/2,vec2<i32>(0),size-vec2<i32>(1));
}
fn water_screen_reflection(v:Out,n:vec3<f32>)->vec4<f32>{
    let size=vec2<i32>(textureDimensions(opaque_snapshot,0));
    let delta=v.world_pos-atmosphere.eye.xyz;
    let distance=length(delta);
    if distance<0.001||distance>=90.0{return vec4<f32>(0.0);}
    let incoming=delta/max(distance,0.0001);
    let oriented=select(n,-n,dot(n,incoming)>0.0);
    let ray=reflect(incoming,oriented);
    let origin=v.world_pos+oriented*0.08;
    var prev=0.0;var previous_t=0.0;var valid=false;
    for(var i=0u;i<20u;i+=1u){
        let t=0.18+0.18*f32(i)+0.06*f32(i*i);
        let clip=camera.view_proj*vec4<f32>(origin+ray*t,1.0);
        if clip.w<=0.01{break;}
        let ndc=clip.xyz/clip.w;
        let uv=vec2<f32>(ndc.x*0.5+0.5,0.5-ndc.y*0.5);
        if any(uv<=vec2<f32>(0.0))||any(uv>=vec2<f32>(1.0))||ndc.z<0.0||ndc.z>1.0{break;}
        let q=snapshot_coord(uv,size);
        let hit=textureLoad(opaque_snapshot,q,0);
        if hit.a>65000.0{valid=false;continue;}
        let diff=clip.w-hit.a;
        if valid&&prev<0.0&&diff>=0.0&&diff<0.35+t*0.06{
            // Refine a valid front/back depth bracket at the original
            // snapshot resolution. Retain the coarse hit if refinement fails.
            var lo=previous_t;var hi=t;var refined=hit;var refined_uv=uv;
            for(var j=0u;j<3u;j+=1u){
                let mid=(lo+hi)*0.5;
                let h=camera.view_proj*vec4<f32>(origin+ray*mid,1.0);
                if h.w<=0.01{break;}
                let n=h.xyz/h.w;
                let u=vec2<f32>(n.x*0.5+0.5,0.5-n.y*0.5);
                if any(u<=vec2<f32>(0.0))||any(u>=vec2<f32>(1.0))||n.z<0.0||n.z>1.0{break;}
                let hit_sample=textureLoad(opaque_snapshot,snapshot_coord(u,size),0);
                if hit_sample.a>65000.0{break;}
                let error=h.w-hit_sample.a;
                if error<0.0{lo=mid;}else if error<0.35+mid*0.06{hi=mid;refined=hit_sample;refined_uv=u;}else{break;}
            }
            let edge=min(min(refined_uv.x,1.0-refined_uv.x),min(refined_uv.y,1.0-refined_uv.y));
            let confidence=smoothstep(0.0,0.08,edge)*(1.0-smoothstep(12.0,25.0,hi))*(1.0-smoothstep(65.0,90.0,distance));
            return vec4<f32>(refined.rgb,confidence);
        }
        prev=diff;previous_t=t;valid=true;
    }
    return vec4<f32>(0.0);
}
fn valid_water_depth(z:f32,water_depth:f32)->bool{
    // Half-float depth has increasing quantization error at distance.
    return z<65000.0&&z>water_depth+max(0.08,water_depth*0.0015);
}
@fragment fn fs_water_scene(v:Out)->@location(0) vec4<f32>{
    if material.values.x!=3.0{return shade_forward(v);}
    let w=water_layer(v);
    var refracted=vec3<f32>(0.0);var confidence=0.0;var thickness=0.0;
    if atmosphere.controls.w>0.5{
        let size=vec2<i32>(textureDimensions(opaque_snapshot,0));
        let center=clamp(vec2<i32>(v.clip.xy*0.5),vec2<i32>(0),size-vec2<i32>(1));
        let base=textureLoad(opaque_snapshot,center,0);
        if valid_water_depth(base.a,v.depth){
            let view_distance=length(atmosphere.eye.xyz-v.world_pos);
            let scale=clamp(view_distance/max(v.depth,0.1),1.0,4.0);
            let original_thickness=(base.a-v.depth)*scale;
            // Project the world-space perturbed normal into screen space.
            let shifted=camera.view_proj*vec4<f32>(v.world_pos+vec3<f32>(w.normal.x,0.0,w.normal.z)*min(original_thickness,3.0),1.0);
            var offset=vec2<f32>(0.0);
            if shifted.w>0.01{
                offset=(shifted.xy/shifted.w*vec2<f32>(0.5,-0.5)+vec2<f32>(0.5))*(camera.viewport.xy*0.5)-v.clip.xy*0.5;
            }
            let q=center+vec2<i32>(round(clamp(offset,vec2<f32>(-5.0),vec2<f32>(5.0))));
            var refracted_hit=base;
            if all(q>=vec2<i32>(0))&&all(q<size){
                let candidate=textureLoad(opaque_snapshot,q,0);
                if valid_water_depth(candidate.a,v.depth)&&abs(candidate.a-base.a)<max(0.5,original_thickness*0.75){refracted_hit=candidate;}
            }
            thickness=min((refracted_hit.a-v.depth)*scale,32.0);
            let edge=min(min(v.clip.x,v.clip.y),min(camera.viewport.x-v.clip.x,camera.viewport.y-v.clip.y));
            confidence=smoothstep(0.0,12.0,edge)*smoothstep(0.08,0.4,thickness);
            refracted=refracted_hit.rgb;
        }
    }
    var reflection=vec4<f32>(0.0);
    if atmosphere.controls.z>0.5&&w.fresnel>0.035{reflection=water_screen_reflection(v,w.normal);}
    return water_composite(v,w,refracted,confidence,thickness,reflection);
}
struct GBufferOut {
    @location(0) albedo:vec4<f32>,
    @location(1) normal_gloss:vec4<f32>,
    @location(2) properties:vec4<f32>,
}
@fragment fn fs_geometry(v:Out)->GBufferOut{
    let s=sample_surface(v);
    // 5 bits each, stored as an exact integer in the existing RGBA16Float alpha.
    let packed=round(clamp(s.ao,0.0,1.0)*31.0)*32.0+round(clamp(v.sun_access,0.0,1.0)*31.0);
    // Store exact byte flags in the existing UNORM channel, not an extra
    // G-buffer target: fog=1, vegetation=2, wet-material eligibility=4.
    let bits=select(0u,1u,material.values.z>0.5)|select(0u,2u,material.values.w>0.5)|select(0u,4u,material.pbr.z>0.5);
    return GBufferOut(vec4<f32>(s.albedo.rgb,packed),
        vec4<f32>(s.normal*0.5+vec3<f32>(0.5),s.gloss),
        vec4<f32>(s.emission*0.5,f32(bits)/255.0,material.pbr.x,material.pbr.y));
}
struct ResolveCamera { inverse_vp:mat4x4<f32>, vp:mat4x4<f32>, settings:vec4<f32>, }
@group(3) @binding(0) var g_albedo:texture_2d<f32>;
@group(3) @binding(1) var g_normal:texture_2d<f32>;
@group(3) @binding(2) var g_properties:texture_2d<f32>;
@group(3) @binding(3) var g_depth:texture_depth_2d;
@group(3) @binding(4) var<uniform> resolve_camera:ResolveCamera;
@vertex fn vs_resolve(@builtin(vertex_index) id:u32)->@builtin(position) vec4<f32>{
    let p=vec2<f32>(f32((id<<1u)&2u),f32(id&2u));
    return vec4<f32>(p*2.0-vec2<f32>(1.0),0.0,1.0);
}
fn world_from_depth(coord:vec2<f32>,size:vec2<f32>,z:f32)->vec3<f32>{
    let ndc=vec2<f32>(coord.x/size.x*2.0-1.0,1.0-coord.y/size.y*2.0);
    let p=resolve_camera.inverse_vp*vec4<f32>(ndc,z,1.0);
    return p.xyz/max(p.w,0.0000001);
}
fn screen_ao(coord:vec2<i32>,size:vec2<f32>,world:vec3<f32>,normal:vec3<f32>)->f32{
    if resolve_camera.settings.x<0.5{return 1.0;}
    let eye=atmosphere.eye.xyz-world;
    let distance=length(eye);
    if distance>45.0{return 1.0;}
    let n=select(-normal,normal,dot(normal,eye)>=0.0);
    let radius=clamp(size.y*0.35/max(distance,1.0),2.0,18.0);
    var sum=0.0;
    let count=select(8u,16u,resolve_camera.settings.y>0.5);
    let rotation=select(0.0,fract(sin(dot(vec2<f32>(coord),vec2<f32>(12.9898,78.233)))*43758.5453)*6.2831853,resolve_camera.settings.y>0.5);
    for(var i=0u;i<count;i+=1u){
        let angle=f32(i)*6.2831853/f32(count)+rotation;
        let ring=select(0.55,1.0,(i%2u)==0u);
        let q=coord+vec2<i32>(round(vec2<f32>(cos(angle),sin(angle))*radius*ring));
        if any(q<vec2<i32>(0))||any(q>=vec2<i32>(size)){continue;}
        let z=textureLoad(g_depth,q,0);
        if z>=1.0{continue;}
        let delta=world_from_depth(vec2<f32>(q)+vec2<f32>(0.5),size,z)-world;
        let len=length(delta);
        if len>0.025&&len<1.2{
            sum+=max(dot(n,delta/len)-0.12,0.0)*(1.0-smoothstep(0.15,1.2,len));
        }
    }
    return 1.0-clamp(sum/f32(count)*1.6,0.0,0.55)*(1.0-smoothstep(25.0,45.0,distance));
}
fn resolve_surface(pixel:vec4<f32>,hdr:bool)->vec4<f32>{
    let coord=vec2<i32>(pixel.xy);
    let z=textureLoad(g_depth,coord,0);
    if z>=1.0 {discard;}
    let size=vec2<f32>(textureDimensions(g_albedo,0));
    let ndc=vec2<f32>(pixel.x/size.x*2.0-1.0,1.0-pixel.y/size.y*2.0);
    let p=resolve_camera.inverse_vp*vec4<f32>(ndc,z,1.0);
    if abs(p.w)<0.0000001 {discard;}
    let world=p.xyz/p.w;
    let a=textureLoad(g_albedo,coord,0);
    let n=textureLoad(g_normal,coord,0);
    let flags=textureLoad(g_properties,coord,0);
    let v=n.xyz*2.0-vec3<f32>(1.0);
    let normal=v/max(length(v),0.000001);
    let contact_ao=screen_ao(coord,size,world,normal);
    let bits=u32(round(flags.y*255.0));
    var rgb=shade_surface(a.rgb,normal,n.w,floor(a.a/32.0)/31.0,(a.a-floor(a.a/32.0)*32.0)/31.0,flags.x*2.0,world,contact_ao,vec3<f32>(flags.z,flags.w,select(0.0,1.0,(bits&4u)!=0u)),(bits&2u)!=0u);
    // Initial bounded highlight shoulder on opaque geometry only. This is
    // not a full scene HDR target, exposure or post-processing chain.
    if !hdr {rgb=rgb/(vec3<f32>(1.0)+max(rgb-vec3<f32>(0.8),vec3<f32>(0.0)));}
    if (bits&1u)!=0u {
        let depth=(resolve_camera.vp*vec4<f32>(world,1.0)).w;
        rgb=apply_fog(rgb,world,depth);
    }
    return vec4<f32>(rgb,1.0);
}

@fragment fn fs_resolve(@builtin(position) pixel:vec4<f32>)->@location(0) vec4<f32>{return resolve_surface(pixel,false);}
@fragment fn fs_resolve_hdr(@builtin(position) pixel:vec4<f32>)->@location(0) vec4<f32>{return resolve_surface(pixel,true);}
