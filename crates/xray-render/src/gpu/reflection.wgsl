struct Atmosphere { fog:vec4<f32>, distance:vec4<f32>, direction:vec4<f32>, sun:vec4<f32>, ambient:vec4<f32>, eye:vec4<f32>, environment:vec4<f32>, controls:vec4<f32>, gi:vec4<f32>, hemi:vec4<f32>, }
struct Camera { inverse_vp:mat4x4<f32>, vp:mat4x4<f32>, settings:vec4<f32>, }
@group(0) @binding(1) var<uniform> atmosphere:Atmosphere;
@group(1) @binding(0) var depth_tex:texture_depth_2d;
@group(1) @binding(1) var normal_tex:texture_2d<f32>;
@group(1) @binding(2) var scene:texture_2d<f32>;
@group(1) @binding(3) var<uniform> camera:Camera;
@group(1) @binding(4) var properties_tex:texture_2d<f32>;
@group(2) @binding(2) var shadow_sampler:sampler_comparison;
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

@vertex fn vs_main(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{
    let p=vec2<f32>(f32((i<<1u)&2u),f32(i&2u));
    return vec4<f32>(p*2.0-vec2<f32>(1.0),0.0,1.0);
}

fn reconstruct(p:vec2<f32>,size:vec2<f32>,z:f32)->vec3<f32>{
    let ndc=vec2<f32>(p.x/size.x*2.0-1.0,1.0-p.y/size.y*2.0);
    let h=camera.inverse_vp*vec4<f32>(ndc,z,1.0);
    return h.xyz/max(h.w,0.000001);
}
@fragment fn fs_main(@builtin(position) pixel:vec4<f32>)->@location(0) vec4<f32>{
    let coord=vec2<i32>(pixel.xy);
    let z=textureLoad(depth_tex,coord,0);
    if z>=1.0{discard;}
    let size=vec2<f32>(textureDimensions(depth_tex,0));
    let world=reconstruct(pixel.xy,size,z);
    let packed=textureLoad(normal_tex,coord,0);
    let n=packed.xyz*2.0-vec3<f32>(1.0);
    let normal=n/max(length(n),0.0001);
    let delta=world-atmosphere.eye.xyz;
    let distance=length(delta);
    let incoming=delta/max(distance,0.0001);
    if distance<0.001||length(n)<0.001||distance>90.0{discard;}
    let oriented=select(normal,-normal,dot(normal,incoming)>0.0);
    let props=textureLoad(properties_tex,coord,0);
    let bits=u32(round(props.y*255.0));
    let eligible=select(0.0,1.0,(bits&4u)!=0u&&props.x*2.0<0.5);
    var wet=0.0;
    if eligible>0.0&&atmosphere.environment.w>0.0&&abs(normal.y)>0.45{
        wet=rain_exposure(world)*atmosphere.environment.w*(1.0-clamp(props.x*2.0,0.0,1.0))*smoothstep(0.45,0.9,abs(normal.y))*(1.0-smoothstep(35.0,100.0,distance));
    }
    let puddle_pattern=sin(world.x*0.47+sin(world.z*0.27))*cos(world.z*0.39)+0.3*sin(world.x*1.1+world.z*0.8);
    let puddle=atmosphere.controls.y*eligible*smoothstep(0.55,0.9,wet)*smoothstep(0.92,0.995,abs(normal.y))*smoothstep(0.1,0.65,puddle_pattern);
    wet=clamp(wet,0.0,1.0);
    let rough=mix(mix(clamp(props.w-packed.w*0.65,0.12,1.0),0.24,wet),0.08,clamp(puddle,0.0,1.0));
    let gloss=mix(mix(packed.w,max(packed.w,0.7),wet),max(1.0-rough,props.z*0.55),atmosphere.controls.x);
    let reflectivity=max(gloss,puddle)*(1.0-smoothstep(0.65,1.0,rough));
    if reflectivity<0.12{discard;}
    let ray=reflect(incoming,oriented);
    let origin=world+oriented*0.10;
    var previous=-1.0;var previous_t=0.0;
    var bracket=false;
    for(var i=0u;i<24u;i+=1u){
        let t=0.20+0.12*f32(i)+0.045*f32(i*i);
        let point=origin+ray*t;
        let clip=camera.vp*vec4<f32>(point,1.0);
        if clip.w<=0.01{break;}
        let ndc=clip.xyz/clip.w;
        let uv=vec2<f32>(ndc.x*0.5+0.5,0.5-ndc.y*0.5);
        if any(uv<=vec2<f32>(0.0))||any(uv>=vec2<f32>(1.0))||ndc.z<0.0||ndc.z>1.0{break;}
        let q=vec2<i32>(uv*size);
        let hit_z=textureLoad(depth_tex,q,0);
        if hit_z>=1.0||all(abs(q-coord)<=vec2<i32>(2)){bracket=false;continue;}
        let hit=reconstruct(vec2<f32>(q)+vec2<f32>(0.5),size,hit_z);
        let hit_depth=(camera.vp*vec4<f32>(hit,1.0)).w;
        let diff=clip.w-hit_depth;
        if bracket&&previous<0.0&&diff>=0.0&&diff<0.25+t*0.045{
            // Refine the ray crossing against full-resolution depth, then
            // accept only a matching surface from the half-resolution snapshot.
            var lo=previous_t;var hi=t;var refined_q=q;var refined_uv=uv;var refined_depth=hit_depth;
            for(var j=0u;j<3u;j+=1u){
                let mid=(lo+hi)*0.5;
                let projected=camera.vp*vec4<f32>(origin+ray*mid,1.0);
                if projected.w<=0.01{break;}
                let n=projected.xyz/projected.w;
                let u=vec2<f32>(n.x*0.5+0.5,0.5-n.y*0.5);
                if any(u<=vec2<f32>(0.0))||any(u>=vec2<f32>(1.0))||n.z<0.0||n.z>1.0{break;}
                let c=vec2<i32>(u*size);let dz=textureLoad(depth_tex,c,0);
                if dz>=1.0||all(abs(c-coord)<=vec2<i32>(2)){break;}
                let w=reconstruct(vec2<f32>(c)+vec2<f32>(0.5),size,dz);
                let d=(camera.vp*vec4<f32>(w,1.0)).w;let error=projected.w-d;
                if error<0.0{lo=mid;}else if error<0.25+mid*0.045{hi=mid;refined_q=c;refined_uv=u;refined_depth=d;}else{break;}
            }
            let ss=vec2<i32>(textureDimensions(scene,0));
            let hit_sample=textureLoad(scene,clamp(refined_q/2,vec2<i32>(0),ss-vec2<i32>(1)),0);
            let mismatch=abs(hit_sample.a-refined_depth);
            let tolerance=max(0.12,refined_depth*0.021);
            let match_weight=1.0-smoothstep(tolerance*0.5,tolerance,mismatch);
            if hit_sample.a>0.0&&hit_sample.a<65000.0&&match_weight>0.0{
                let edge=min(min(refined_uv.x,1.0-refined_uv.x),min(refined_uv.y,1.0-refined_uv.y));
                let fresnel=0.04+0.96*pow(1.0-clamp(abs(dot(incoming,oriented)),0.0,1.0),5.0);
                let receiver_fade=1.0-smoothstep(65.0,90.0,distance);
                let alpha=reflectivity*(0.2+0.65*fresnel)*smoothstep(0.0,0.09,edge)*(1.0-smoothstep(15.0,28.0,hi))*match_weight*receiver_fade;
                return vec4<f32>(hit_sample.rgb,clamp(alpha,0.0,0.85));
            }
        }
        previous=diff;previous_t=t;bracket=true;
    }
    return vec4<f32>(0.0);
}
