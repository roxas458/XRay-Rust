//! Optional native wgpu backend for independent UI surfaces.
//! One renderer per egui context and device. No windowing or scene dependency.
use super::paint_batch::{self,BatchStats,TextureLedger,TextureStats,Viewport};
use egui::epaint::ClippedPrimitive;
use egui_wgpu::{Renderer,ScreenDescriptor};

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct FrameStats{pub geometry:BatchStats,pub textures:TextureStats}
pub struct NativeRenderer{renderer:Renderer,textures:TextureLedger,max_side:u32,max_buffer_size:u64,format:wgpu::TextureFormat}
impl NativeRenderer{
    /// The caller owns a single-sampled, renderable color target in this format.
    /// The resident and per-frame upload budgets include egui's font atlas.
    pub fn new(device:&wgpu::Device,format:wgpu::TextureFormat,resident_budget:usize,upload_budget:usize)->Self{
        let limits=device.limits();
        Self{renderer:Renderer::new(device,format,None,1),
            textures:TextureLedger::new(resident_budget,upload_budget,limits.max_texture_dimension_2d),
            max_side:limits.max_texture_dimension_2d,max_buffer_size:limits.max_buffer_size,format}
    }
    pub fn format(&self)->wgpu::TextureFormat{self.format}
    /// Upload ordered texture deltas, draw prepared batches and retire freed
    /// textures only after submission. On a preflight error no GPU mutation
    /// occurs: the host must retain the rejected delta for recovery or recreate
    /// both its egui context and renderer. Platform output remains host-owned.
    pub fn render_frame(&mut self,device:&wgpu::Device,queue:&wgpu::Queue,target:&wgpu::TextureView,
        viewport:Viewport,jobs:Vec<ClippedPrimitive>,delta:&egui::TexturesDelta,clear:Option<wgpu::Color>)->Result<FrameStats,&'static str>{
        if viewport.size().iter().any(|&v|v>self.max_side){return Err("UI framebuffer exceeds device limits");}
        let batches=paint_batch::prepare(viewport,jobs)?;
        let stats=batches.stats;
        // egui-wgpu grows retained buffers geometrically; leave headroom for
        // its doubling policy as well as bounding the submitted geometry.
        if stats.vertex_bytes() as u64>self.max_buffer_size/2||stats.index_bytes() as u64>self.max_buffer_size/2{
            return Err("UI geometry exceeds device buffer limit");
        }
        if delta.free.len()>4096{return Err("UI texture release count exceeded");}
        // No texture uploads is the common case for static UI. Avoid
        // cloning the texture ledger on such frames.
        let staged=if delta.set.is_empty(){None}else{Some(self.textures.staged(delta)?)};
        let (ledger,mut textures)=staged.as_ref().map_or((&self.textures,TextureStats::default()),|(ledger,stats)|(ledger,*stats));
        ledger.validate_jobs(&batches)?;
        for (id,update) in &delta.set{self.renderer.update_texture(device,queue,*id,update);}
        let screen=ScreenDescriptor{size_in_pixels:viewport.size(),pixels_per_point:viewport.pixels_per_point()};
        let mut encoder=device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("independent UI")});
        let commands=self.renderer.update_buffers(device,queue,&mut encoder,batches.jobs(),&screen);
        {
            let attachments=[Some(wgpu::RenderPassColorAttachment{
                view:target,resolve_target:None,
                ops:wgpu::Operations{load:clear.map_or(wgpu::LoadOp::Load,wgpu::LoadOp::Clear),store:wgpu::StoreOp::Store},
            })];
            let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{
                label:Some("independent UI pass"),color_attachments:&attachments,depth_stencil_attachment:None,
                timestamp_writes:None,occlusion_query_set:None,
            });
            self.renderer.render(&mut pass,batches.jobs(),&screen);
        }
        queue.submit(commands.into_iter().chain(std::iter::once(encoder.finish())));
        for id in &delta.free{self.renderer.free_texture(id);}
        if let Some((next,_))=staged{self.textures=next;}
        self.textures.free(&delta.free);
        let (count,bytes)=self.textures.resident();
        textures.resident_textures=count;textures.resident_bytes=bytes;
        Ok(FrameStats{geometry:stats,textures})
    }
}
