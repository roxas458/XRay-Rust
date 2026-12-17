@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var bloom:texture_2d<f32>;
@group(0) @binding(2) var samp:sampler;
@group(0) @binding(3) var<storage,read> exposure:vec4<f32>;
struct Out{@builtin(position) position:vec4<f32>,@location(0) uv:vec2<f32>,}
@vertex fn vs_main(@builtin(vertex_index) id:u32)->Out{
    let p=vec2<f32>(f32((id<<1u)&2u),f32(id&2u));
    return Out(vec4<f32>(p*2.0-vec2<f32>(1.0),0.0,1.0),vec2<f32>(p.x,1.0-p.y));
}
@fragment fn fs_bloom(v:Out)->@location(0) vec4<f32>{
    let step=3.0/vec2<f32>(textureDimensions(hdr,0));
    var sum=vec3<f32>(0.0);var total=0.0;
    for(var y=-1;y<=1;y+=1){for(var x=-1;x<=1;x+=1){
        let s=textureSampleLevel(hdr,samp,v.uv+vec2<f32>(f32(x),f32(y))*step,0.0);
        let rgb=max(s.rgb*exposure.x,vec3<f32>(0.0));
        let brightness=max(rgb.r,max(rgb.g,rgb.b));
        let knee=clamp(brightness-0.5,0.0,1.0);
        let contribution=max(brightness-1.0,knee*knee*0.5)/max(brightness,0.0001);
        let weight=f32((2-abs(x))*(2-abs(y)));
        sum+=rgb*contribution*weight;total+=weight;
    }}
    return vec4<f32>(sum/total,1.0);
}
@fragment fn fs_tone(v:Out)->@location(0) vec4<f32>{
    let c=textureLoad(hdr,vec2<i32>(v.position.xy),0);
    let x=max(c.rgb*exposure.x+textureSampleLevel(bloom,samp,v.uv,0.0).rgb*0.18,vec3<f32>(0.0));
    let mapped=clamp((x*(2.51*x+vec3<f32>(0.03)))/(x*(2.43*x+vec3<f32>(0.59))+vec3<f32>(0.14)),vec3<f32>(0.0),vec3<f32>(1.0));
    return vec4<f32>(mapped,1.0);
}
