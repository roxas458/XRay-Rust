struct SkyCamera { right:vec4<f32>, up:vec4<f32>, forward:vec4<f32>, tint:vec4<f32>, clouds:vec4<f32>, clock:vec4<f32>, }
@group(0) @binding(0) var<uniform> camera:SkyCamera;
@group(0) @binding(1) var sky:texture_cube<f32>;
@group(0) @binding(2) var sky_sampler:sampler;
@group(1) @binding(1) var next_sky:texture_cube<f32>;
@group(2) @binding(0) var clouds:texture_2d<f32>;
@group(2) @binding(1) var cloud_sampler:sampler;
struct Output { @builtin(position) position:vec4<f32>, @location(0) plane:vec2<f32>, }
@vertex fn vs_main(@builtin(vertex_index) i:u32)->Output{
    var o:Output;
    let p=vec2<f32>(f32((i<<1u)&2u),f32(i&2u))*2.0-vec2<f32>(1.0);
    o.position=vec4<f32>(p,0.99999,1.0);o.plane=p;return o;
}
@fragment fn fs_main(v:Output)->@location(0) vec4<f32>{
    let direction=normalize(camera.forward.xyz+camera.right.xyz*v.plane.x*camera.right.w+camera.up.xyz*v.plane.y*camera.up.w);
    let color=mix(textureSample(sky,sky_sampler,direction).rgb,textureSample(next_sky,sky_sampler,direction).rgb,camera.forward.w)*camera.tint.xyz;
    let uv=direction.xz/max(direction.y,0.12)*0.18+vec2<f32>(camera.clock.x*0.003, camera.clock.x*0.0015);
    let cloud=textureSample(clouds,cloud_sampler,uv);
    let alpha=clamp(cloud.a*camera.clouds.a,0.0,1.0)*smoothstep(0.03,0.22,direction.y);
    return vec4<f32>(mix(color,cloud.rgb*camera.clouds.rgb,alpha),1.0);
}
