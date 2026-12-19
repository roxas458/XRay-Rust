//! Opt-in offscreen rendering demonstration: independent layout, no wide
//! game dependencies at runtime and no installed game/assets required.
use xray_ui::{retail::Rect,runtime::{Layout,Runtime,ScaleMode,egui_adapter::Theme,surface::Surface,paint_batch::Viewport,native_gpu::NativeRenderer}};
fn main()->Result<(),String>{pollster::block_on(run())}
async fn run()->Result<(),String>{
    let instance=wgpu::Instance::default();
    let adapter=instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await.ok_or("no compatible GPU adapter")?;
    let (device,queue)=adapter.request_device(&wgpu::DeviceDescriptor{
        label:Some("independent UI demo"),required_features:wgpu::Features::empty(),
        required_limits:wgpu::Limits::downlevel_defaults(),
    },None).await.map_err(|e|e.to_string())?;
    let size=[640,360];let viewport=Viewport::new(size,1.)?;
    let format=wgpu::TextureFormat::Rgba8UnormSrgb;
    let target=device.create_texture(&wgpu::TextureDescriptor{
        label:Some("offscreen UI target"),size:wgpu::Extent3d{width:size[0],height:size[1],depth_or_array_layers:1},
        mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format,
        usage:wgpu::TextureUsages::RENDER_ATTACHMENT,view_formats:&[],
    });
    let view=target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut renderer=NativeRenderer::new(&device,format,64*1024*1024,32*1024*1024);
    let mut runtime=Runtime::new(Layout::parse(r#"<ui width="640" height="360">
        <panel id="panel" x="30" y="30" width="580" height="300">
            <label id="title" x="20" y="16" width="540" height="42" text="Display preferences"/>
            <text_field id="note" x="20" y="80" width="540" height="40" value="Unicode — Привет"/>
            <slider id="scale" x="20" y="140" width="540" height="40" text="Scale"/>
            <button id="apply" x="420" y="230" width="140" height="40" text="Apply"/>
        </panel>
    </ui>"#)?,Rect{x:0.,y:0.,w:640.,h:360.},ScaleMode::Fit);
    let ctx=egui::Context::default();
    let mut surface=Surface::default();
    for frame in 0..3{
        // Keep the same UI and GPU resources across frames.
        let output=ctx.run(egui::RawInput{screen_rect:Some(viewport.logical_rect()),..Default::default()},|ctx|{
            egui::CentralPanel::default().show(ctx,|ui|{
                let available=ui.available_size();
                surface.show(ui,&mut runtime,available,ScaleMode::Fit,&Theme::default(),None);
            });
        });
        let jobs=ctx.tessellate(output.shapes,output.pixels_per_point);
        let viewport=Viewport::new(size,output.pixels_per_point)?;
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let stats=renderer.render_frame(&device,&queue,&view,viewport,jobs,&output.textures_delta,Some(wgpu::Color::BLACK))?;
        let _=device.poll(wgpu::Maintain::Wait);
        if let Some(error)=device.pop_error_scope().await{return Err(error.to_string());}
        println!("Frame {frame}: {stats:?}");
        if stats.geometry.batches==0{return Err("no visible UI geometry".into());}
    }
    Ok(())
}
