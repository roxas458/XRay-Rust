@group(0) @binding(0) var source:texture_2d<f32>;
@vertex fn vs_main(@builtin(vertex_index) i:u32)->@builtin(position) vec4<f32>{
    let p=vec2<f32>(f32((i<<1u)&2u),f32(i&2u));
    return vec4<f32>(p*2.0-vec2<f32>(1.0),0.0,1.0);
}

@fragment fn fs_main(@builtin(position) p:vec4<f32>)->@location(0) vec4<f32>{
    let q=vec2<i32>(p.xy)*2;
    let last=vec2<i32>(textureDimensions(source,0))-vec2<i32>(1);
    var c=vec4<f32>(0.0);
    for(var y=0;y<2;y+=1){for(var x=0;x<2;x+=1){c+=textureLoad(source,min(q+vec2<i32>(x,y),last),0);}}
    return c*0.25;
}
