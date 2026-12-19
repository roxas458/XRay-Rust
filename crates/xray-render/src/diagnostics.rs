//! CPU-side presentation timing and known resource payload accounting.
#[derive(Default)]
pub struct FrameStats{frames:u64,seconds:f64,longest:f64}
#[derive(Debug)]
pub struct Report{pub frames:u64,pub fps:f64,pub average_ms:f64,pub max_ms:f64}
impl FrameStats{
    pub fn record(&mut self,seconds:f64){
        if !seconds.is_finite()||seconds<=0.{return;}
        self.frames+=1;self.seconds+=seconds;self.longest=self.longest.max(seconds);
    }
    pub fn report(&self)->Option<Report>{
        if self.frames==0||self.seconds<=0.{return None;}
        Some(Report{frames:self.frames,fps:self.frames as f64/self.seconds,average_ms:1000.*self.seconds/self.frames as f64,max_ms:1000.*self.longest})
    }
    pub fn reset(&mut self){*self=Self::default();}
}
#[derive(Default)]
pub struct GpuPayload{pub vertices:u64,pub indices:u64,pub textures:u64,pub uniforms:u64}
impl GpuPayload{
    pub fn total(&self)->u64{self.vertices.saturating_add(self.indices).saturating_add(self.textures).saturating_add(self.uniforms)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn timing(){let mut s=FrameStats::default();s.record(0.01);s.record(0.03);let r=s.report().unwrap();assert!((r.fps-50.).abs()<1e-8);assert!((r.average_ms-20.).abs()<1e-8);assert_eq!(r.max_ms,30.);s.reset();assert!(s.report().is_none());}
    #[test]fn invalid_samples(){let mut s=FrameStats::default();for v in [0.,-1.,f64::NAN,f64::INFINITY]{s.record(v);}assert!(s.report().is_none());}
    #[test]fn payload(){let p=GpuPayload{vertices:100,indices:40,textures:80,uniforms:16};assert_eq!(p.total(),236);}
}

/// Logical payload estimates, not driver-reported process RAM or VRAM.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct StreamingMemory { pub retained_cpu:usize,pub prepared_cpu:usize,pub resident_gpu:usize,pub pending_gpu:usize }
impl StreamingMemory {
    pub fn cpu_bytes(self)->usize{self.retained_cpu.saturating_add(self.prepared_cpu)}
    pub fn gpu_bytes(self)->usize{self.resident_gpu.saturating_add(self.pending_gpu)}
}
#[cfg(test)]mod streaming_memory_tests{use super::*;
#[test]fn separate_payloads(){let m=StreamingMemory{retained_cpu:100,prepared_cpu:20,resident_gpu:80,pending_gpu:20};assert_eq!(m.cpu_bytes(),120);assert_eq!(m.gpu_bytes(),100);}
#[test]fn saturating_payloads(){let m=StreamingMemory{retained_cpu:usize::MAX,prepared_cpu:1,resident_gpu:usize::MAX,pending_gpu:1};assert_eq!(m.cpu_bytes(),usize::MAX);assert_eq!(m.gpu_bytes(),usize::MAX);}}
