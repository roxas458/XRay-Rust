struct SkyCamera { right:vec4<f32>, up:vec4<f32>, forward:vec4<f32>, tint:vec4<f32>, }
@group(0) @binding(0) var<uniform> camera:SkyCamera;
@group(0) @binding(1) var sky:texture_cube<f32>;
@group(0) @binding(2) var sky_sampler:sampler;
struct Output { @builtin(position) position:vec4<f32>, @location(0) plane:vec2<f32>, }
@vertex fn vs_main(@builtin(vertex_index) i:u32)->Output{
    var o:Output;
    let p=vec2<f32>(f32((i<<1u)&2u),f32(i&2u))*2.0-vec2<f32>(1.0);
    o.position=vec4<f32>(p,0.99999,1.0);o.plane=p;return o;
}
@fragment fn fs_main(v:Output)->@location(0) vec4<f32>{
    let direction=normalize(camera.forward.xyz+camera.right.xyz*v.plane.x*camera.right.w+camera.up.xyz*v.plane.y*camera.up.w);
    let color=textureSample(sky,sky_sampler,direction).rgb;
    return vec4<f32>(color*camera.tint.xyz,1.0);
}
