//! Reusable camera draw packets. Culling/LOD happens before pass recording.
use super::{GpuMesh,Vec3,TransparentPipelines,visibility::Frustum};
use crate::material_runtime::{Variant,MaterialPass};
use std::ops::Range;
struct Packet{mesh:usize,ranges:Range<usize>,distance:f32}
#[derive(Default)]
pub(super) struct DrawList{ranges:Vec<Range<u32>>,opaque:Vec<Packet>,transparent:Vec<Packet>,pub merged:usize}
impl DrawList{
    pub fn rebuild(&mut self,meshes:&[GpuMesh],frustum:&Frustum,eye:Vec3,visible:&[super::visibility_prep::Decision]){
        self.ranges.clear();self.opaque.clear();self.transparent.clear();self.merged=0;
        for (mesh,m) in meshes.iter().enumerate(){
            if !visible.get(mesh).is_some_and(|d|d.camera){continue;}
            let start=self.ranges.len();
            for range in m.ranges(frustum,Some(eye)){
                if crate::framegraph::append_range(&mut self.ranges,start,range){self.merged+=1;}
            }
            if self.ranges.len()==start{continue;}
            let p=Packet{mesh,ranges:start..self.ranges.len(),distance:m.center.distance_squared(eye)};
            if m.material_plan.participates(MaterialPass::ForwardTransparent){self.transparent.push(p);}else{self.opaque.push(p);}
        }
        self.transparent.sort_unstable_by(|a,b|b.distance.total_cmp(&a.distance).then(a.mesh.cmp(&b.mesh)));
    }
    fn packet<'a>(&self,pass:&mut wgpu::RenderPass<'a>,m:&'a GpuMesh,p:&Packet)->(usize,u64){
        let mut draws=0;let mut triangles=0;
        pass.set_bind_group(1,&m.material,&[]);pass.set_vertex_buffer(0,m.vertices.slice(..));pass.set_index_buffer(m.indices.slice(..),wgpu::IndexFormat::Uint32);
        for range in &self.ranges[p.ranges.clone()]{triangles+=u64::from(range.end-range.start)/3;draws+=1;pass.draw_indexed(range.clone(),0,0..1);}
        (draws,triangles)
    }
    pub fn opaque<'a>(&self,pass:&mut wgpu::RenderPass<'a>,meshes:&'a [GpuMesh])->(usize,u64){
        let mut result=(0,0);
        for p in &self.opaque{let (d,t)=self.packet(pass,&meshes[p.mesh],p);result.0+=d;result.1+=t;}
        result
    }
    /// Preserve the original back-to-front order across different blend families.
    /// Bind the water snapshot only for water; never group by blend at the
    /// expense of depth ordering.
    pub fn transparent<'a>(&self,pass:&mut wgpu::RenderPass<'a>,meshes:&'a [GpuMesh],pipelines:&'a TransparentPipelines,water:Option<(&'a wgpu::RenderPipeline,&'a wgpu::BindGroup)>,camera:&'a wgpu::BindGroup,shadow:&'a wgpu::BindGroup)->(usize,u64){
        let mut result=(0,0);let mut current=None;
        for p in &self.transparent{
            let m=&meshes[p.mesh];
            let class=m.material_plan.variant(water.is_some());
            if current!=Some(class){
                if let Some((pipeline,group))=water.filter(|_|class==Variant::WaterSnapshot){
                    pass.set_pipeline(pipeline);pass.set_bind_group(3,group,&[]);
                }else{pass.set_pipeline(pipelines.pipeline(class));}
                pass.set_bind_group(0,camera,&[]);pass.set_bind_group(2,shadow,&[]);
                current=Some(class);
            }
            let (d,t)=self.packet(pass,m,p);result.0+=d;result.1+=t;
        }result
    }
    pub fn counts(&self)->(usize,usize,usize){(self.opaque.len(),self.transparent.len(),self.ranges.len())}
}
