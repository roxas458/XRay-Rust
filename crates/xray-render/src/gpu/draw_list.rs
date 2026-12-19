//! Reusable camera draw packets. Culling/LOD happens before pass recording.
use super::{GpuMesh,Vec3,visibility::Frustum};
use std::ops::Range;
struct Packet{mesh:usize,ranges:Range<usize>,distance:f32}
#[derive(Default)]
pub(super) struct DrawList{ranges:Vec<Range<u32>>,opaque:Vec<Packet>,transparent:Vec<Packet>,pub merged:usize}
impl DrawList{
    pub fn rebuild(&mut self,meshes:&[GpuMesh],frustum:&Frustum,eye:Vec3,visible:impl Fn(&GpuMesh)->bool){
        self.ranges.clear();self.opaque.clear();self.transparent.clear();self.merged=0;
        for (mesh,m) in meshes.iter().enumerate(){
            if !visible(m){continue;}
            let start=self.ranges.len();
            for range in m.ranges(frustum,Some(eye)){
                if crate::framegraph::append_range(&mut self.ranges,start,range){self.merged+=1;}
            }
            if self.ranges.len()==start{continue;}
            let p=Packet{mesh,ranges:start..self.ranges.len(),distance:m.center.distance_squared(eye)};
            if m.transparent{self.transparent.push(p);}else{self.opaque.push(p);}
        }
        self.transparent.sort_unstable_by(|a,b|b.distance.total_cmp(&a.distance).then(a.mesh.cmp(&b.mesh)));
    }
    fn encode<'a>(&self,pass:&mut wgpu::RenderPass<'a>,meshes:&'a [GpuMesh],packets:&[Packet])->(usize,u64){
        let mut draws=0;let mut triangles=0;
        for p in packets{
            let m=&meshes[p.mesh];
            pass.set_bind_group(1,&m.material,&[]);pass.set_vertex_buffer(0,m.vertices.slice(..));pass.set_index_buffer(m.indices.slice(..),wgpu::IndexFormat::Uint32);
            for range in &self.ranges[p.ranges.clone()]{triangles+=u64::from(range.end-range.start)/3;draws+=1;pass.draw_indexed(range.clone(),0,0..1);}
        }
        (draws,triangles)
    }
    pub fn opaque<'a>(&self,pass:&mut wgpu::RenderPass<'a>,meshes:&'a [GpuMesh])->(usize,u64){self.encode(pass,meshes,&self.opaque)}
    pub fn transparent<'a>(&self,pass:&mut wgpu::RenderPass<'a>,meshes:&'a [GpuMesh])->(usize,u64){self.encode(pass,meshes,&self.transparent)}
    pub fn counts(&self)->(usize,usize,usize){(self.opaque.len(),self.transparent.len(),self.ranges.len())}
}
