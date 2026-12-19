//! GPU-independent frame resource budget and ordered render graph.
//! Only screen-sized internal attachments are counted, not swapchain,
//! shadow maps, resident scene assets, or driver allocation overhead.
pub const MIB:u64=1024*1024;
pub const DEFAULT_BUDGET:u64=128*MIB;
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Request{pub deferred:bool,pub hdr:bool,pub snapshot:bool,pub bloom_blur:bool,pub fxaa:bool}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Layout{pub deferred:bool,pub hdr:bool,pub snapshot:bool,pub bloom_blur:bool,pub fxaa:bool}
impl Layout{
    pub const FORWARD:Self=Self{deferred:false,hdr:false,snapshot:false,bloom_blur:false,fxaa:false};
    pub fn valid(self)->bool{(!self.hdr||self.deferred)&&(!(self.snapshot||self.bloom_blur||self.fxaa)||self.hdr)}
    pub fn target_bytes(self,w:u32,h:u32)->u64{
        let pixels=pixels(w,h);
        let mut bytes=pixels.saturating_mul(4); // Depth32Float
        if self.deferred{bytes=bytes.saturating_add(gbuffer_bytes(w,h));}
        if self.hdr{bytes=bytes.saturating_add(post_bytes(w,h,self.bloom_blur));}
        if self.snapshot{bytes=bytes.saturating_add(snapshot_bytes(w,h));}
        bytes
    }
    pub fn name(self)->&'static str{if self.hdr{"deferred + HDR"}else if self.deferred{"deferred experimental"}else{"forward"}}
}
fn pixels(w:u32,h:u32)->u64{u64::from(w).saturating_mul(u64::from(h))}
pub fn gbuffer_bytes(w:u32,h:u32)->u64{pixels(w,h).saturating_mul(16)}
pub fn post_bytes(w:u32,h:u32,blur:bool)->u64{
    let quarter=pixels(w.div_ceil(4),h.div_ceil(4)).saturating_mul(if blur{16}else{8});
    pixels(w,h).saturating_mul(8).saturating_add(quarter)
}
pub fn snapshot_bytes(w:u32,h:u32)->u64{pixels(w.div_ceil(2),h.div_ceil(2)).saturating_mul(8)}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct TargetPlan{pub width:u32,pub height:u32,pub layout:Layout,pub bytes:u64,pub budget:u64}
impl TargetPlan{
    pub fn choose(width:u32,height:u32,limit:u32,budget:u64,request:Request)->Option<Self>{
        if width==0||height==0||width>limit||height>limit{return None;}
        let hdr=request.hdr||request.snapshot||request.bloom_blur||request.fxaa;
        let mut layout=Layout{deferred:request.deferred||hdr,hdr,snapshot:request.snapshot,bloom_blur:request.bloom_blur,fxaa:request.fxaa};
        // Lose the additional blur first, then snapshot-dependent effects,
        // then HDR, then deferred. Retry the full request on a smaller size.
        loop{
            if let Some(plan)=Self::exact(width,height,budget,layout){return Some(plan);}
            if layout.bloom_blur{layout.bloom_blur=false;}
            else if layout.snapshot{layout.snapshot=false;}
            else if layout.hdr{layout.hdr=false;layout.fxaa=false;}
            else if layout.deferred{layout=Layout::FORWARD;}
            else{return None;}
        }
    }
    pub fn exact(width:u32,height:u32,budget:u64,layout:Layout)->Option<Self>{
        if width==0||height==0||!layout.valid(){return None;}
        let bytes=layout.target_bytes(width,height);
        (bytes<=budget).then_some(Self{width,height,layout,bytes,budget})
    }
}
/// World stages and presentation tail. The graph deliberately describes
/// logical resources; wgpu remains responsible for barriers and transitions.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Pass{Shadows,Geometry,Background,Lighting,Snapshot,ScreenEffects,Compose,Exposure,Bloom,BlurHorizontal,BlurVertical,Tone,Capture,Ui,Present}
const SHADOW:u16=1<<0;
const DEPTH:u16=1<<1;
const GBUFFER:u16=1<<2;
const HDR:u16=1<<3;
const SNAPSHOT:u16=1<<4;
const EXPOSURE:u16=1<<5;
const BLOOM:u16=1<<6;
const BLUR:u16=1<<7;
const SURFACE:u16=1<<8;
#[derive(Clone,Copy)]
struct Access{sample:u16,load:u16,write:u16,discard:u16}
impl Pass{
    fn access(self,layout:Layout)->Access{
        let color=if layout.hdr{HDR}else{SURFACE};
        let (sample,load,write,discard)=match self{
            Self::Shadows=>(0,0,SHADOW,0),
            Self::Geometry=>(0,0,GBUFFER|DEPTH,0),
            Self::Background=>(0,DEPTH,color,0),
            Self::Lighting=>(GBUFFER|DEPTH|SHADOW,color,color,0),
            Self::Snapshot=>(color|DEPTH,0,SNAPSHOT,0),
            Self::ScreenEffects=>(SNAPSHOT|GBUFFER|DEPTH|SHADOW,color,color,0),
            Self::Compose=>(SHADOW|(if layout.snapshot{SNAPSHOT}else{0}),if layout.deferred{DEPTH|color}else{0},DEPTH|color,DEPTH),
            Self::Exposure=>(HDR,0,EXPOSURE,0),
            Self::Bloom=>(HDR|EXPOSURE,0,BLOOM,0),
            Self::BlurHorizontal=>(BLOOM,0,BLUR,0),
            Self::BlurVertical=>(BLUR,0,BLOOM,0),
            Self::Tone=>(HDR|BLOOM|EXPOSURE,0,SURFACE,0),
            Self::Capture=>(SURFACE,0,0,0),
            Self::Ui=>(0,SURFACE,SURFACE,0),
            Self::Present=>(SURFACE,0,0,0),
        };
        Access{sample,load,write,discard}
    }
}
#[derive(Clone,Debug)]
pub struct Schedule{layout:Layout,passes:Vec<Pass>,world_count:usize}
impl Schedule{
    pub fn new(layout:Layout)->Self{
        let mut passes=vec![Pass::Shadows];
        if layout.deferred{
            passes.extend([Pass::Geometry,Pass::Background,Pass::Lighting]);
            if layout.snapshot{passes.extend([Pass::Snapshot,Pass::ScreenEffects]);}
        }
        passes.push(Pass::Compose);
        if layout.hdr{
            passes.extend([Pass::Exposure,Pass::Bloom]);
            if layout.bloom_blur{passes.extend([Pass::BlurHorizontal,Pass::BlurVertical]);}
            passes.push(Pass::Tone);
        }
        let world_count=passes.len();
        passes.extend([Pass::Capture,Pass::Ui,Pass::Present]);
        let result=Self{layout,passes,world_count};
        debug_assert!(result.validate().is_ok());
        result
    }
    pub fn world(&self)->&[Pass]{&self.passes[..self.world_count]}
    pub fn passes(&self)->&[Pass]{&self.passes}
    pub fn validate(&self)->Result<(),&'static str>{
        if !self.layout.valid(){return Err("invalid resource layout");}
        let mut initialized=0u16;
        for &pass in &self.passes{
            let a=pass.access(self.layout);
            if a.sample&a.write!=0{return Err("sampled attachment also written");}
            if (a.sample|a.load)&!initialized!=0{return Err("read before resource initialization");}
            initialized=(initialized|a.write)&!a.discard;
        }
        if self.passes.last()!=Some(&Pass::Present)||initialized&SURFACE==0{return Err("missing presentable output");}
        Ok(())
    }
}
/// Merge only immediately adjacent indexed triangle ranges. No sort or
/// deduplication: alpha order and repeated authored draws remain unchanged.
pub fn append_range(out:&mut Vec<std::ops::Range<u32>>,start:usize,range:std::ops::Range<u32>)->bool{
    if range.start>=range.end{return false;}
    if out.len()>start{
        let last=out.last_mut().expect("nonempty range list");
        if last.end==range.start&&(last.end-last.start)%3==0&&(range.end-range.start)%3==0{
            last.end=range.end;return true;
        }
    }
    out.push(range);false
}
#[cfg(test)]
mod tests{
    use super::*;
    fn full()->Request{Request{deferred:true,hdr:true,snapshot:true,bloom_blur:true,fxaa:true}}
    #[test]fn combined_budget_includes_depth_and_odd_sizes(){
        let p=TargetPlan::choose(1920,1080,8192,DEFAULT_BUDGET,full()).unwrap();
        assert!(p.layout.snapshot&&p.layout.bloom_blur&&p.layout.fxaa);
        assert_eq!(p.bytes,gbuffer_bytes(1920,1080)+1920*1080*4+post_bytes(1920,1080,true)+snapshot_bytes(1920,1080));
        assert_eq!(snapshot_bytes(5,9),120);assert_eq!(post_bytes(5,9,true),456);
    }
    #[test]fn budget_fallback_and_recovery(){
        let p=TargetPlan::choose(3840,2160,8192,DEFAULT_BUDGET,full()).unwrap();
        assert_eq!(p.layout,Layout::FORWARD);
        let recovered=TargetPlan::choose(2560,1440,8192,DEFAULT_BUDGET,full()).unwrap();
        assert!(recovered.layout.snapshot&&recovered.layout.bloom_blur);
        assert!(TargetPlan::choose(0,720,8192,DEFAULT_BUDGET,full()).is_none());
        assert!(TargetPlan::choose(8193,720,8192,DEFAULT_BUDGET,full()).is_none());
    }
    #[test]fn degradation_preserves_hdr_when_optional_targets_do_not_fit(){
        let bytes=Layout{deferred:true,hdr:true,fxaa:true,..Layout::FORWARD}.target_bytes(1280,720);
        let p=TargetPlan::choose(1280,720,8192,bytes,full()).unwrap();
        assert!(p.layout.hdr&&p.layout.fxaa&&!p.layout.snapshot&&!p.layout.bloom_blur);
    }
    #[test]fn graph_orders_world_and_presentation(){
        for layout in [Layout::FORWARD,Layout{deferred:true,..Layout::FORWARD},Layout{deferred:true,hdr:true,snapshot:true,bloom_blur:true,fxaa:true}]{
            let schedule=Schedule::new(layout);assert!(schedule.validate().is_ok());assert_eq!(schedule.passes().last(),Some(&Pass::Present));
        }
        let mut broken=Schedule::new(Layout{deferred:true,..Layout::FORWARD});broken.passes.swap(1,2);
        assert!(broken.validate().is_err());
    }
    #[test]fn exact_budget_and_dependency_constraints(){
        assert!(!(Layout{snapshot:true,..Layout::FORWARD}).valid());
        let minimum=Layout::FORWARD.target_bytes(1024,768);
        assert!(TargetPlan::choose(1024,768,4096,minimum-1,full()).is_none());
        assert_eq!(TargetPlan::choose(1024,768,4096,minimum,full()).unwrap().layout,Layout::FORWARD);
        let full_layout=Layout{deferred:true,hdr:true,snapshot:true,bloom_blur:true,fxaa:true};
        let n=full_layout.target_bytes(1024,768);
        assert_eq!(TargetPlan::choose(1024,768,4096,n,full()).unwrap().layout,full_layout);
        assert!(!TargetPlan::choose(1024,768,4096,n-1,full()).unwrap().layout.bloom_blur);
    }
    #[test]fn post_reads_are_ordered_and_blur_is_optional(){
        let layout=Layout{deferred:true,hdr:true,snapshot:true,bloom_blur:true,fxaa:true};
        let mut schedule=Schedule::new(layout);
        let h=schedule.passes.iter().position(|&p|p==Pass::BlurHorizontal).unwrap();
        schedule.passes.swap(h,h+1);assert!(schedule.validate().is_err());
        let plain=Schedule::new(Layout{bloom_blur:false,..layout});
        assert!(!plain.world().contains(&Pass::BlurHorizontal));assert!(plain.world().contains(&Pass::Tone));
    }
    #[test]fn batching_preserves_gaps_repetitions_and_mesh_boundaries(){
        let mut out=vec![];assert!(!append_range(&mut out,0,0..3));assert!(append_range(&mut out,0,3..9));
        assert!(!append_range(&mut out,0,12..15));assert!(!append_range(&mut out,0,12..15));
        let next=out.len();assert!(!append_range(&mut out,next,15..18));assert_eq!(out,vec![0..9,12..15,12..15,15..18]);
        assert!(!append_range(&mut out,next,18..18));assert_eq!(out.len(),4);
    }
}
