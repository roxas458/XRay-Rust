struct Camera { inverse_vp:mat4x4<f32>, vp:mat4x4<f32>, settings:vec4<f32>, }
@group(0) @binding(0) var source:texture_2d<f32>;
@group(0) @binding(1) var depth_tex:texture_depth_2d;
@group(0) @binding(2) var<uniform> camera:Camera;
fn linear_depth(p:vec2<i32>,size:vec2<f32>)->f32{
    let z=textureLoad(depth_tex,p,0);
    if z>=1.0{return 65504.0;}
    let uv=(vec2<f32>(p)+vec2<f32>(0.5))/size;
    let h=camera.inverse_vp*vec4<f32>(uv.x*2.0-1.0,1.0-uv.y*2.0,z,1.0);
    if h.w<=0.000001{return 65504.0;}
    return clamp((camera.vp*vec4<f32>(h.xyz/h.w,1.0)).w,0.0,65504.0);
}
@vertex fn vs_main(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{
    let p=vec2<f32>(f32((i<<1u)&2u),f32(i&2u));
    return vec4<f32>(p*2.0-vec2<f32>(1.0),0.0,1.0);
}

@fragment fn fs_main(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{
    let q=vec2<i32>(p.xy)*2;
    let last=vec2<i32>(textureDimensions(source,0))-vec2<i32>(1);
    var colors:array<vec3<f32>,4>;
    var depths:array<f32,4>;
    var nearest=65504.0;
    let size=vec2<f32>(textureDimensions(source,0));
    for(var y=0;y<2;y+=1){for(var x=0;x<2;x+=1){
        let coord=min(q+vec2<i32>(x,y),last);
        let i=u32(y*2+x);
        colors[i]=textureLoad(source,coord,0).rgb;
        depths[i]=linear_depth(coord,size);
        nearest=min(nearest,depths[i]);
    }}
    // Keep color and depth on the same surface at geometry silhouettes.
    let tolerance=max(0.08,nearest*0.02);
    var c=vec3<f32>(0.0);var count=0.0;
    for(var i=0u;i<4u;i+=1u){
        if depths[i]-nearest<=tolerance&&(nearest>65000.0||depths[i]<=65000.0){
            c+=colors[i];count+=1.0;
        }
    }
    return vec4<f32>(c/max(count,1.0),nearest);
}
