@group(0) @binding(0) var hdr:texture_2d<f32>;
@group(0) @binding(1) var<storage,read_write> exposure:vec4<f32>;
@group(0) @binding(2) var<uniform> params:vec4<f32>;
var<workgroup> log_luma:array<f32,64>;
var<workgroup> weights:array<f32,64>;
// 16 x 16 stratified samples, reduced by 64 lanes. A mild center weight
// prevents a small bright border from dominating exposure in interiors.
@compute @workgroup_size(64) fn adapt(@builtin(local_invocation_index) lane:u32){
    let size=textureDimensions(hdr,0);
    var total=0.0;var weight_sum=0.0;
    for(var k=0u;k<4u;k+=1u){
        let index=lane+k*64u;
        let cell=vec2<u32>(index%16u,index/16u);
        let uv=(vec2<f32>(cell)+vec2<f32>(0.5))/16.0;
        let p=vec2<i32>(min((cell*2u+vec2<u32>(1u))*size/32u,size-vec2<u32>(1u)));
        let c=textureLoad(hdr,p,0);
        let luminance=dot(max(c.rgb,vec3<f32>(0.0)),vec3<f32>(0.2126,0.7152,0.0722));
        if luminance>=0.0&&luminance<65536.0{
            let delta=uv-vec2<f32>(0.5);
            let w=1.0-0.65*dot(delta,delta);
            total+=log(clamp(luminance,0.001,32.0))*w;weight_sum+=w;
        }
    }
    log_luma[lane]=total;weights[lane]=weight_sum;
    workgroupBarrier();
    for(var stride=32u;stride>0u;stride/=2u){
        if lane<stride{log_luma[lane]+=log_luma[lane+stride];weights[lane]+=weights[lane+stride];}
        workgroupBarrier();
    }
    if lane==0u&&weights[0]>0.0{
        let desired=clamp(0.18/exp(log_luma[0]/weights[0]),0.35,3.0);
        let rate=select(0.8,2.0,desired<exposure.x);
        exposure.x=mix(exposure.x,desired,1.0-exp(-rate*params.x));
    }
}
