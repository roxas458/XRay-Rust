struct SkyCamera { right:vec4<f32>, up:vec4<f32>, forward:vec4<f32>, tint:vec4<f32>, clouds:vec4<f32>, clock:vec4<f32>, sun_dir:vec4<f32>, sun_color:vec4<f32>, fog:vec4<f32>, }
@group(0) @binding(0) var<uniform> camera:SkyCamera;
@group(0) @binding(1) var sky:texture_cube<f32>;
@group(0) @binding(2) var sky_sampler:sampler;
@group(1) @binding(1) var next_sky:texture_cube<f32>;
@group(2) @binding(0) var clouds:texture_2d<f32>;
@group(2) @binding(1) var cloud_sampler:sampler;
@group(3) @binding(0) var next_clouds:texture_2d<f32>;
struct Output { @builtin(position) position:vec4<f32>, @location(0) plane:vec2<f32>, }
@vertex fn vs_main(@builtin(vertex_index) i:u32)->Output{
    var o:Output;
    let p=vec2<f32>(f32((i<<1u)&2u),f32(i&2u))*2.0-vec2<f32>(1.0);
    o.position=vec4<f32>(p,1.0,1.0);o.plane=p;return o;
}
@fragment fn fs_main(v:Output)->@location(0) vec4<f32>{
    let direction=normalize(camera.forward.xyz+camera.right.xyz*v.plane.x*camera.right.w+camera.up.xyz*v.plane.y*camera.up.w);
    var sky_sample=textureSample(sky,sky_sampler,direction).rgb;
    if camera.tint.w<0.5{sky_sample=mix(sky_sample,textureSample(next_sky,sky_sampler,direction).rgb,clamp(camera.forward.w,0.0,1.0));}
    let color=sky_sample*camera.tint.xyz;
    let rain=clamp(camera.clock.z,0.0,1.0);
    let drift=1.0+rain*0.7;
    let uv=direction.xz/max(direction.y,0.12)*0.18+vec2<f32>(camera.clock.x*0.003*drift, camera.clock.x*0.0015*drift);
    let a=textureSample(clouds,cloud_sampler,uv);
    var cloud=vec4<f32>(a.rgb*a.a,a.a);
    if camera.sun_dir.w<0.5{let b=textureSample(next_clouds,cloud_sampler,uv);cloud=mix(cloud,vec4<f32>(b.rgb*b.a,b.a),clamp(camera.clock.y,0.0,1.0));}
    let alpha=clamp(cloud.a*camera.clouds.a,0.0,1.0)*smoothstep(0.03,0.22,direction.y);
    var sky_color=color;
    if camera.clock.w>0.5{
        let horizon=exp(-max(direction.y,0.0)*7.0);
        let haze=clamp(camera.fog.w*(0.45+rain*0.15)*horizon,0.0,0.6);
        sky_color=mix(sky_color,camera.fog.rgb,haze);
    }
    if camera.clock.w>0.5&&camera.sun_dir.y< -0.02{
        let facing=max(dot(direction,-normalize(camera.sun_dir.xyz)),0.0);
        let halo=pow(facing,32.0)*0.16;
        let disk=smoothstep(0.9996,0.9999,facing)*2.0;
        sky_color+=camera.sun_color.rgb*(halo+disk)*(1.0-rain*0.8);
    }
    let cloud_color=cloud.rgb/max(cloud.a,0.0001)*camera.clouds.rgb;
    return vec4<f32>(max(mix(sky_color,cloud_color,alpha),vec3<f32>(0.0)),1.0);
}
