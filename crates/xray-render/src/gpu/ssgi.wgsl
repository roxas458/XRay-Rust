// One-bounce local screen-space radiance gathering; no temporal history.
struct Atmosphere { fog:vec4<f32>, distance:vec4<f32>, direction:vec4<f32>, sun:vec4<f32>, ambient:vec4<f32>, eye:vec4<f32>, environment:vec4<f32>, controls:vec4<f32>, gi:vec4<f32>, hemi:vec4<f32>, }
struct Camera { inverse_vp:mat4x4<f32>, vp:mat4x4<f32>, settings:vec4<f32>, }
@group(0) @binding(1) var<uniform> atmosphere:Atmosphere;
@group(1) @binding(0) var depth_tex:texture_depth_2d;
@group(1) @binding(1) var normal_tex:texture_2d<f32>;
@group(1) @binding(2) var scene:texture_2d<f32>;
@group(1) @binding(3) var<uniform> camera:Camera;
@group(1) @binding(4) var properties_tex:texture_2d<f32>;
@group(1) @binding(5) var albedo_tex:texture_2d<f32>;
@vertex fn vs_main(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{
    let p=vec2<f32>(f32((i<<1u)&2u),f32(i&2u));
    return vec4<f32>(p*2.0-vec2<f32>(1.0),0.0,1.0);
}
fn reconstruct(p:vec2<f32>,size:vec2<f32>,z:f32)->vec3<f32>{
    let h=camera.inverse_vp*vec4<f32>(p.x/size.x*2.0-1.0,1.0-p.y/size.y*2.0,z,1.0);
    return h.xyz/max(h.w,0.000001);
}
fn oriented_normal(q:vec2<i32>,p:vec3<f32>)->vec3<f32>{
    let n=textureLoad(normal_tex,q,0).xyz*2.0-vec3<f32>(1.0);
    let nn=n/max(length(n),0.0001);
    return select(-nn,nn,dot(nn,atmosphere.eye.xyz-p)>=0.0);
}
@fragment fn fs_main(@builtin(position) pixel:vec4<f32>)->@location(0) vec4<f32>{
    let q=vec2<i32>(pixel.xy);
    let z=textureLoad(depth_tex,q,0);
    if z>=1.0{return vec4<f32>(0.0);}
    let size=vec2<f32>(textureDimensions(depth_tex,0));
    let p=reconstruct(pixel.xy,size,z);
    let n=oriented_normal(q,p);
    let props=textureLoad(properties_tex,q,0);
    let bits=u32(round(props.y*255.0));
    // Emissive, nearly metallic, or degenerate receivers need no diffuse gather.
    let metal=clamp(props.z*max(atmosphere.controls.x,atmosphere.hemi.w),0.0,1.0);
    if props.x>0.25||metal>0.95||length(n)<0.001{return vec4<f32>(0.0);}
    let distance=length(p-atmosphere.eye.xyz);
    if distance>50.0{return vec4<f32>(0.0);}
    let radius=clamp(size.y*0.9/max(distance,1.0),4.0,48.0);
    let snapshot_size=vec2<i32>(textureDimensions(scene,0));
    var sum=vec3<f32>(0.0);
    for(var i=0u;i<12u;i+=1u){
        let angle=f32(i)*2.39996323;
        let ring=sqrt((f32(i)+0.5)/12.0);
        let sample_q=q+vec2<i32>(round(vec2<f32>(cos(angle),sin(angle))*radius*ring));
        if any(sample_q<vec2<i32>(0))||any(sample_q>=vec2<i32>(size)){continue;}
        let sz=textureLoad(depth_tex,sample_q,0);
        if sz>=1.0{continue;}
        let sp=reconstruct(vec2<f32>(sample_q)+vec2<f32>(0.5),size,sz);
        let delta=sp-p;let len=length(delta);
        if len<0.08||len>3.5{continue;}
        let dir=delta/len;
        let sn=oriented_normal(sample_q,sp);
        let weight=max(dot(n,dir),0.0)*max(dot(sn,-dir),0.0)*(1.0-smoothstep(1.0,3.5,len))/(1.0+len*len);
        if weight<0.001{continue;}
        let mid=(p+sp)*0.5;
        let clip=camera.vp*vec4<f32>(mid,1.0);
        if clip.w<=0.01{continue;}
        let uv=vec2<f32>(clip.x/clip.w*0.5+0.5,0.5-clip.y/clip.w*0.5);
        if any(uv<vec2<f32>(0.0))||any(uv>=vec2<f32>(1.0)){continue;}
        let mq=vec2<i32>(uv*size);let mz=textureLoad(depth_tex,mq,0);
        if mz<1.0{
            let mp=reconstruct(vec2<f32>(mq)+vec2<f32>(0.5),size,mz);
            let md=(camera.vp*vec4<f32>(mp,1.0)).w;
            if md+0.15<clip.w{continue;}
        }
        let sq=clamp(sample_q/2,vec2<i32>(0),snapshot_size-vec2<i32>(1));
        let texel=textureLoad(scene,sq,0);
        let source_depth=(camera.vp*vec4<f32>(sp,1.0)).w;
        let tolerance=max(0.12,source_depth*0.021);
        let agreement=1.0-smoothstep(tolerance*0.5,tolerance,abs(texel.a-source_depth));
        if texel.a>0.0&&texel.a<65000.0{sum+=min(max(texel.rgb,vec3<f32>(0.0)),vec3<f32>(4.0))*weight*agreement;}
    }
    let a=textureLoad(albedo_tex,q,0);
    let fog=select(0.0,smoothstep(atmosphere.distance.x,max(atmosphere.distance.x+1.0,atmosphere.distance.y),distance),(bits&1u)!=0u);
    let bounce=min(sum/12.0*0.85,vec3<f32>(0.45))*a.rgb*(1.0-metal)*mix(0.3,1.0,floor(a.a/32.0)/31.0)*(1.0-smoothstep(30.0,50.0,distance))*(1.0-fog);
    return vec4<f32>(bounce,0.0);
}
