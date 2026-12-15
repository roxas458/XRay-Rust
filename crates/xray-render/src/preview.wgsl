struct Camera { view_proj: mat4x4<f32>, }
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var color_tex: texture_2d<f32>;
@group(1) @binding(1) var color_sampler: sampler;
struct In { @location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, }
struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, }
@vertex fn vs_main(v: In) -> Out {
    var o: Out;
    o.clip = camera.view_proj * vec4<f32>(v.position,1.0);
    o.uv = v.uv;
    return o;
}
@fragment fn fs_main(v: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(color_tex,color_sampler,v.uv).rgb,1.0);
}
