@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var<storage,read_write> exposure:vec4<f32>;
@group(0) @binding(2) var<uniform> params:vec4<f32>;
@compute @workgroup_size(1) fn adapt(){
    let size=textureDimensions(hdr,0);
    var total=0.0;var count=0.0;
    for(var y=0u;y<8u;y+=1u){
        for(var x=0u;x<8u;x+=1u){
            let p=vec2<i32>(min((vec2<u32>(x,y)*2u+vec2<u32>(1u))*size/16u,size-vec2<u32>(1u)));
            let c=textureLoad(hdr,p,0);
            if c.a>0.5 {
                total+=log(max(dot(max(c.rgb,vec3<f32>(0.0)),vec3<f32>(0.2126,0.7152,0.0722)),0.001));
                count+=1.0;
            }
        }
    }
    if count>0.0{
        let desired=clamp(0.18/exp(total/count),0.35,3.0);
        let rate=select(0.8,2.0,desired<exposure.x);
        exposure.x=mix(exposure.x,desired,1.0-exp(-rate*params.x));
    }
}
