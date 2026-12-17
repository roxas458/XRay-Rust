struct Light { matrix:mat4x4<f32>, settings:vec4<f32>, }
struct Material { values:vec4<f32>, }
@group(0) @binding(0) var<uniform> light:Light;
@group(1) @binding(0) var tex:texture_2d<f32>;
@group(1) @binding(1) var tex_sampler:sampler;
@group(1) @binding(2) var<uniform> material:Material;
struct Input { @location(0) position:vec3<f32>, @location(1) uv:vec2<f32>, @location(2) vertex_light:f32, }
struct Output { @builtin(position) clip:vec4<f32>, @location(0) uv:vec2<f32>, }
@vertex fn vs_main(v:Input)->Output{
    var o:Output;var pos=v.position;
    if material.values.w>0.5 {
        let packed=max(-v.vertex_light-1.0,0.0);
        let bend=floor(packed)/255.0;
        let amplitude=select(1.0,2.0,material.values.w>1.5);
        pos.x+=sin(light.settings.y*1.8+pos.x*0.12+pos.z*0.09)*bend*bend*0.12*amplitude;
        pos.z+=cos(light.settings.y*1.2+pos.z*0.14)*bend*bend*0.07*amplitude;
    }
    o.clip=light.matrix*vec4<f32>(pos,1.0);o.uv=v.uv;return o;
}
@fragment fn fs_main(v:Output){
    if material.values.x==1.0 {
        let alpha=textureSample(tex,tex_sampler,v.uv).a;
        if alpha<material.values.y{discard;}
    }
}
