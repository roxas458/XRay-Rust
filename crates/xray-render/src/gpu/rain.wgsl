struct Rain { vp:mat4x4<f32>, eye_time:vec4<f32>, settings:vec4<f32>, }
@group(0) @binding(0) var<uniform> rain:Rain;
fn random(n:f32)->f32{return fract(sin(n*12.9898+78.233)*43758.5453);}
@vertex fn vs_main(@builtin(vertex_index) v:u32,@builtin(instance_index) i:u32)->@builtin(position) vec4<f32>{
    let id=f32(i);
    let cell=floor(rain.eye_time.xyz/24.0)*24.0;
    let x=cell.x+random(id+1.0)*48.0-12.0;
    let z=cell.z+random(id+823.0)*48.0-12.0;
    let y=rain.eye_time.y-5.0+fract(random(id+20.0)-rain.eye_time.w*0.85)*18.0;
    let wind=vec2<f32>(0.035,0.015)*(1.0+rain.settings.x*1.5);
    let p=vec3<f32>(x,y,z)+f32(v)*vec3<f32>(wind.x,-0.32,wind.y);
    return rain.vp*vec4<f32>(p,1.0);
}
@fragment fn fs_main()->@location(0) vec4<f32>{return vec4<f32>(0.66,0.73,0.81,rain.settings.x*0.32);}
