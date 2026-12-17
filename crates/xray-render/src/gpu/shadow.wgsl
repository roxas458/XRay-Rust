struct Light { matrix:mat4x4<f32>, settings:vec4<f32>, }
struct Material { values:vec4<f32>, }
@group(0) @binding(0) var<uniform> light:Light;
@group(1) @binding(0) var tex:texture_2d<f32>;
@group(1) @binding(1) var tex_sampler:sampler;
@group(1) @binding(2) var<uniform> material:Material;
struct Input { @location(0) position:vec3<f32>, @location(1) uv:vec2<f32>, @location(2) vertex_light:f32, }
struct Output { @builtin(position) clip:vec4<f32>, @location(0) uv:vec2<f32>, }
fn vegetation_offset(p:vec3<f32>,bend:f32,kind:f32,time:f32)->vec3<f32>{
    let amplitude=select(1.0,2.0,kind>1.5);
    let wave=sin(time*1.8+p.x*0.12+p.z*0.09);
    let gust=0.82+0.18*sin(time*0.43+p.x*0.035+p.z*0.025);
    let secondary=cos(time*1.2+p.z*0.14);
    let flutter=sin(time*3.1+p.x*0.41+p.z*0.27);
    let flex=bend*bend*amplitude;
    return vec3<f32>((wave*0.12*gust+flutter*0.018)*flex,-abs(wave)*0.014*flex,(secondary*0.07*gust+flutter*0.012)*flex);
}
@vertex fn vs_main(v:Input)->Output{
    var o:Output;var pos=v.position;
    if material.values.w>0.5 {
        let packed=max(-v.vertex_light-1.0,0.0);
        let bend=floor(packed)/255.0;
        pos+=vegetation_offset(pos,bend,material.values.w,light.settings.y);
    }
    o.clip=light.matrix*vec4<f32>(pos,1.0);o.uv=v.uv;return o;
}
@fragment fn fs_main(v:Output){
    if material.values.x==1.0 {
        let alpha=textureSample(tex,tex_sampler,v.uv).a;
        if alpha<material.values.y{discard;}
    }
}
