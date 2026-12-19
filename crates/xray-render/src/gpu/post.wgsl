@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var bloom:texture_2d<f32>;
@group(0) @binding(2) var samp:sampler;
@group(0) @binding(3) var<storage,read> exposure:vec4<f32>;
struct Out{@builtin(position) position:vec4<f32>,@location(0) uv:vec2<f32>,}
@vertex fn vs_main(@builtin(vertex_index) id:u32)->Out{
    let p=vec2<f32>(f32((id<<1u)&2u),f32(id&2u));
    return Out(vec4<f32>(p*2.0-vec2<f32>(1.0),0.0,1.0),vec2<f32>(p.x,1.0-p.y));
}
// Exposure-relative soft knee and bounded highlight contribution.
fn bloom_source(rgb:vec3<f32>)->vec3<f32>{
    let brightness=max(rgb.r,max(rgb.g,rgb.b));
    let knee=clamp(brightness-0.5,0.0,1.0);
    let contribution=max(brightness-1.0,knee*knee*0.5)/max(brightness,0.0001);
    return rgb*contribution;
}
@fragment fn fs_bloom(v:Out)->@location(0) vec4<f32>{
    let step=3.0/vec2<f32>(textureDimensions(hdr,0));
    var sum=vec3<f32>(0.0);var total=0.0;
    for(var y=-1;y<=1;y+=1){for(var x=-1;x<=1;x+=1){
        let s=textureSampleLevel(hdr,samp,v.uv+vec2<f32>(f32(x),f32(y))*step,0.0);
        let rgb=max(s.rgb*exposure.x,vec3<f32>(0.0));
        let weight=f32((2-abs(x))*(2-abs(y)));
        let highlight=bloom_source(rgb);
        let firefly_weight=1.0/(1.0+max(highlight.r,max(highlight.g,highlight.b))*0.08);
        sum+=highlight*weight*firefly_weight;total+=weight*firefly_weight;
    }}
    return vec4<f32>(sum/total,1.0);
}
fn tone_map(x:vec3<f32>)->vec3<f32>{
    let c=clamp(x,vec3<f32>(0.0),vec3<f32>(65504.0));
    return clamp((c*(2.51*c+vec3<f32>(0.03)))/(c*(2.43*c+vec3<f32>(0.59))+vec3<f32>(0.14)),vec3<f32>(0.0),vec3<f32>(1.0));
}
@fragment fn fs_tone(v:Out)->@location(0) vec4<f32>{
    let c=textureLoad(hdr,vec2<i32>(v.position.xy),0);
    let x=max(c.rgb*exposure.x+textureSampleLevel(bloom,samp,v.uv,0.0).rgb*0.18,vec3<f32>(0.0));
    let mapped=tone_map(x);
    return vec4<f32>(mapped,1.0);
}

// Separate render targets keep reads and writes disjoint.
fn blur_at(uv:vec2<f32>,axis:vec2<f32>)->vec4<f32>{
    let d=axis/vec2<f32>(textureDimensions(hdr,0));
    var c=textureSampleLevel(hdr,samp,uv,0.0)*0.4;
    c+=(textureSampleLevel(hdr,samp,uv+d,0.0)+textureSampleLevel(hdr,samp,uv-d,0.0))*0.24;
    c+=(textureSampleLevel(hdr,samp,uv+d*2.0,0.0)+textureSampleLevel(hdr,samp,uv-d*2.0,0.0))*0.06;
    return c;
}
@fragment fn fs_blur_h(v:Out)->@location(0) vec4<f32>{return blur_at(v.uv,vec2<f32>(1.0,0.0));}
@fragment fn fs_blur_v(v:Out)->@location(0) vec4<f32>{return blur_at(v.uv,vec2<f32>(0.0,1.0));}
fn display_color(uv:vec2<f32>)->vec3<f32>{
    let x=max(textureSampleLevel(hdr,samp,uv,0.0).rgb*exposure.x+textureSampleLevel(bloom,samp,uv,0.0).rgb*0.18,vec3<f32>(0.0));
    return tone_map(x);
}
fn luma(rgb:vec3<f32>)->f32{return dot(rgb,vec3<f32>(0.2126,0.7152,0.0722));}
// Spatial luma-edge filter after tone mapping; no temporal history or motion vectors.
@fragment fn fs_tone_fxaa(v:Out)->@location(0) vec4<f32>{
    let px=1.0/vec2<f32>(textureDimensions(hdr,0));
    let center=display_color(v.uv);
    let nw=luma(display_color(v.uv+vec2<f32>(-1.0,-1.0)*px));
    let ne=luma(display_color(v.uv+vec2<f32>(1.0,-1.0)*px));
    let sw=luma(display_color(v.uv+vec2<f32>(-1.0,1.0)*px));
    let se=luma(display_color(v.uv+vec2<f32>(1.0,1.0)*px));
    let m=luma(center);
    let lo=min(m,min(min(nw,ne),min(sw,se)));
    let hi=max(m,max(max(nw,ne),max(sw,se)));
    if hi-lo<max(0.0312,hi*0.125){return vec4<f32>(center,1.0);}
    let dir=vec2<f32>(-((nw+ne)-(sw+se)),(nw+sw)-(ne+se));
    let reduction=max((nw+ne+sw+se)*0.03125,0.0078125);
    let delta=clamp(dir/(min(abs(dir.x),abs(dir.y))+reduction),vec2<f32>(-8.0),vec2<f32>(8.0))*px;
    let a=(display_color(v.uv-delta/6.0)+display_color(v.uv+delta/6.0))*0.5;
    let b=a*0.5+(display_color(v.uv-delta*0.5)+display_color(v.uv+delta*0.5))*0.25;
    let lb=luma(b);
    return vec4<f32>(select(b,a,lb<lo||lb>hi),1.0);
}
