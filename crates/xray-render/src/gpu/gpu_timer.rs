//! Sample GPU scene commands without waiting for readback on the render thread.
use std::sync::mpsc::{self,Receiver,TryRecvError};
const INTERVAL:u32=30;
pub(super) struct Timer{
    query:wgpu::QuerySet,resolve:wgpu::Buffer,readback:wgpu::Buffer,
    pending:Option<Receiver<Result<(),wgpu::BufferAsyncError>>>,period:f64,
    frames:u32,count:u64,last:Option<f64>,sum:f64,
}
fn elapsed_ms(start:u64,end:u64,period:f64)->Option<f64>{
    if !period.is_finite()||period<=0.{return None;}
    let dt=end.checked_sub(start)? as f64*period/1_000_000.;
    dt.is_finite().then_some(dt)
}
impl Timer{
    pub fn new(device:&wgpu::Device,queue:&wgpu::Queue)->Self{
        let query=device.create_query_set(&wgpu::QuerySetDescriptor{label:Some("scene timing"),ty:wgpu::QueryType::Timestamp,count:2});
        let resolve=device.create_buffer(&wgpu::BufferDescriptor{label:Some("timestamp resolve"),size:16,usage:wgpu::BufferUsages::QUERY_RESOLVE|wgpu::BufferUsages::COPY_SRC,mapped_at_creation:false});
        let readback=device.create_buffer(&wgpu::BufferDescriptor{label:Some("timestamp readback"),size:16,usage:wgpu::BufferUsages::MAP_READ|wgpu::BufferUsages::COPY_DST,mapped_at_creation:false});
        Self{query,resolve,readback,pending:None,period:f64::from(queue.get_timestamp_period()),frames:0,count:0,last:None,sum:0.}
    }
    fn poll(&mut self,device:&wgpu::Device){
        if self.pending.is_none(){return;}
        device.poll(wgpu::Maintain::Poll);
        let result=self.pending.as_ref().unwrap().try_recv();
        match result{
            Ok(Ok(()))=>{
                {let data=self.readback.slice(..).get_mapped_range();
                if let (Ok(a),Ok(b))=(<&[u8;8]>::try_from(&data[..8]),<&[u8;8]>::try_from(&data[8..16])){
                    if let Some(ms)=elapsed_ms(u64::from_ne_bytes(*a),u64::from_ne_bytes(*b),self.period){self.last=Some(ms);self.sum+=ms;self.count+=1;}
                }}
                self.readback.unmap();self.pending=None;
            }
            Ok(Err(_))|Err(TryRecvError::Disconnected)=>{self.pending=None;}
            Err(TryRecvError::Empty)=>{}
        }
    }
    pub fn begin(&mut self,device:&wgpu::Device,encoder:&mut wgpu::CommandEncoder)->bool{
        self.poll(device);
        self.frames=self.frames.saturating_add(1);
        if self.pending.is_some()||self.frames<INTERVAL{return false;}
        self.frames=0;encoder.write_timestamp(&self.query,0);true
    }
    pub fn end(&self,encoder:&mut wgpu::CommandEncoder){
        encoder.write_timestamp(&self.query,1);
        encoder.resolve_query_set(&self.query,0..2,&self.resolve,0);
        encoder.copy_buffer_to_buffer(&self.resolve,0,&self.readback,0,16);
    }
    pub fn submitted(&mut self){
        let (tx,rx)=mpsc::channel();
        self.readback.slice(..).map_async(wgpu::MapMode::Read,move |r|{let _=tx.send(r);});
        self.pending=Some(rx);
    }
    pub fn samples(&self)->u64{self.count}
    pub fn last_ms(&self)->Option<f64>{self.last}
    pub fn mean_ms(&self)->Option<f64>{(self.count>0).then(||self.sum/self.count as f64)}
}
#[cfg(test)]mod tests{use super::*;#[test]fn tick_conversion_and_invalid_samples(){assert_eq!(elapsed_ms(100,1100,1000.),Some(1.));assert_eq!(elapsed_ms(2,1,1.),None);assert_eq!(elapsed_ms(0,1,0.),None);}}
