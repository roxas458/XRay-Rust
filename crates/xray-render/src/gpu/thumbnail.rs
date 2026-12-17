//! One-shot pre-UI surface readback after an explicit save. No continuous capture.
pub(super) struct Capture{buffer:wgpu::Buffer,w:u32,h:u32,stride:u32,bgra:bool}
pub(super) fn encode(device:&wgpu::Device,encoder:&mut wgpu::CommandEncoder,texture:&wgpu::Texture,c:&wgpu::SurfaceConfiguration)->Option<Capture>{
    use wgpu::TextureFormat::*;
    let bgra=matches!(c.format,Bgra8Unorm|Bgra8UnormSrgb);
    if !bgra&&!matches!(c.format,Rgba8Unorm|Rgba8UnormSrgb){return None;}
    if !c.usage.contains(wgpu::TextureUsages::COPY_SRC)||c.width==0||c.height==0||c.width>3840||c.height>2160{return None;}
    let stride=(c.width*4).div_ceil(256)*256;
    let buffer=device.create_buffer(&wgpu::BufferDescriptor{label:Some("save thumbnail readback"),size:u64::from(stride)*u64::from(c.height),usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
    encoder.copy_texture_to_buffer(wgpu::ImageCopyTexture{texture,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All},wgpu::ImageCopyBuffer{buffer:&buffer,layout:wgpu::ImageDataLayout{offset:0,bytes_per_row:Some(stride),rows_per_image:Some(c.height)}},wgpu::Extent3d{width:c.width,height:c.height,depth_or_array_layers:1});
    Some(Capture{buffer,w:c.width,h:c.height,stride,bgra})
}
pub(super) fn read(device:&wgpu::Device,c:Capture)->Option<Vec<u8>>{
    let slice=c.buffer.slice(..);let (tx,rx)=std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read,move|r|{let _=tx.send(r);});
    device.poll(wgpu::Maintain::Wait);rx.recv().ok()?.ok()?;
    let data=slice.get_mapped_range();let mut out=Vec::with_capacity(128*128*4);
    let side=c.w.min(c.h);let ox=(c.w-side)/2;let oy=(c.h-side)/2;
    for y in 0..128{for x in 0..128{
        let at=((oy+y*side/128)*c.stride+(ox+x*side/128)*4) as usize;
        let p=&data[at..at+4];if c.bgra{out.extend_from_slice(&[p[2],p[1],p[0],255]);}else{out.extend_from_slice(&[p[0],p[1],p[2],255]);}
    }}
    drop(data);c.buffer.unmap();Some(out)
}
