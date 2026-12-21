//! One bounded decode/preparation worker per scene. No archive I/O or mip
//! generation for promotions on the GPU thread. At most one outstanding job.
use crate::{Texture,texture_prepare::{MipPolicy,PreparedTexture}};
use std::{collections::BTreeMap,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{self,Receiver,SyncSender,TryRecvError}}};
pub struct Request{pub mesh:usize,pub path:String,pub side:u32}
enum Source{Archive{path:String,side:u32},Memory(Arc<Texture>)}
struct Job{mesh:usize,id:u64,source:Source,budget:usize}
pub struct Response{pub mesh:usize,pub id:u64,pub archive:bool,pub prepared:Result<PreparedTexture,String>}
pub struct Client{paths:BTreeMap<String,String>,tx:Option<SyncSender<Job>>,rx:Option<Receiver<Response>>,pending:Option<u64>,sequence:u64,closed:bool,cancelled:Arc<AtomicBool>}
impl Client{
    pub fn path(&self,material:&str)->Option<&str>{self.paths.get(material).map(String::as_str)}
    fn enqueue(&mut self,mesh:usize,source:Source,budget:usize)->Option<u64>{
        if self.pending.is_some()||self.closed||budget==0{return None;}
        let id=self.sequence.wrapping_add(1);self.sequence=id;
        match self.tx.as_ref()?.try_send(Job{mesh,id,source,budget}){
            Ok(())=>{self.pending=Some(id);Some(id)},
            Err(mpsc::TrySendError::Disconnected(_))=>{self.close();None},
            Err(mpsc::TrySendError::Full(_))=>None,
        }
    }
    pub fn submit(&mut self,req:Request,budget:usize)->Option<u64>{
        self.enqueue(req.mesh,Source::Archive{path:req.path,side:req.side},budget)
    }
    pub fn submit_memory(&mut self,mesh:usize,source:Arc<Texture>,budget:usize)->Option<u64>{
        self.enqueue(mesh,Source::Memory(source),budget)
    }
    pub fn poll(&mut self)->Option<Response>{
        let result=self.rx.as_ref()?.try_recv();
        match result{
            Ok(r)=>{self.pending=None;Some(r)},
            Err(TryRecvError::Disconnected)=>{self.close();None},
            Err(TryRecvError::Empty)=>None
        }
    }
    /// Close both channels and discard pending results without blocking the
    /// presentation thread. An in-progress source read may finish; it will
    /// not proceed to mip preparation after cancellation is observed.
    pub fn close(&mut self){
        self.cancelled.store(true,Ordering::Release);
        self.closed=true;
        self.pending=None;
        drop(self.tx.take());
        drop(self.rx.take());
    }
    pub fn closed(&self)->bool{self.closed}
    pub fn ready(&self)->bool{self.pending.is_none()&&!self.closed}
    pub fn pending(&self)->bool{self.pending.is_some()}
}
impl Drop for Client{fn drop(&mut self){self.close();}}
pub fn spawn<F,L>(paths:BTreeMap<String,String>,factory:F)->Client
where F:FnOnce()->L+Send+'static,L:FnMut(&str,u32)->Result<Texture,String>+'static{
    let (tx,requests)=mpsc::sync_channel::<Job>(1);
    let (responses,rx)=mpsc::sync_channel::<Response>(1);
    let cancelled=Arc::new(AtomicBool::new(false));
    let worker_cancelled=cancelled.clone();
    // If thread creation fails, channel disconnect is handled without
    // discarding the scene's coarse fallback textures.
    let _=std::thread::Builder::new().name("xray-texture-prepare".into()).spawn(move||{
        if worker_cancelled.load(Ordering::Acquire){return;}
        let mut load=factory();
        while let Ok(req)=requests.recv(){
            if worker_cancelled.load(Ordering::Acquire){break;}
            let archive=matches!(&req.source,Source::Archive{..});
            let base=match req.source{Source::Archive{path,side}=>load(&path,side).map(Arc::new),Source::Memory(t)=>Ok(t)};
            if worker_cancelled.load(Ordering::Acquire){break;}
            let prepared=base.and_then(|t|PreparedTexture::new(t,MipPolicy::Color,req.budget));
            if worker_cancelled.load(Ordering::Acquire){break;}
            if responses.send(Response{mesh:req.mesh,id:req.id,archive,prepared}).is_err(){break;}
        }
    });
    Client{paths,tx:Some(tx),rx:Some(rx),pending:None,sequence:0,closed:false,cancelled}
}
pub fn memory_client()->Client{spawn(BTreeMap::new(),|| |_:&str,_|Err("no archive source".into()))}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn worker_one_inflight_and_response(){
        let mut c=spawn(BTreeMap::new(),|| |_:&str,_|Ok(Texture::white()));
        let id=c.submit(Request{mesh:7,path:"test".into(),side:64},1024).unwrap();
        assert!(c.submit(Request{mesh:8,path:"test".into(),side:64},1024).is_none());
        let r=c.rx.as_ref().unwrap().recv_timeout(std::time::Duration::from_secs(2)).unwrap();assert_eq!(r.mesh,7);assert_eq!(r.id,id);assert!(r.archive);assert_eq!(r.prepared.unwrap().key().width,1);
    }
    #[test]fn memory_request_prepares_mips_without_archive_read(){
        let mut c=spawn(BTreeMap::new(),|| |_:&str,_|panic!("memory job called archive loader"));
        let t=Arc::new(Texture{width:4,height:4,rgba:vec![255;64]});
        let id=c.submit_memory(3,t,84).unwrap();
        let r=c.rx.as_ref().unwrap().recv_timeout(std::time::Duration::from_secs(2)).unwrap();assert_eq!(r.id,id);assert!(!r.archive);assert_eq!(r.prepared.unwrap().bytes(),84);
    }
    #[test]fn worker_reports_budget_failure(){
        let mut c=memory_client();let id=c.submit_memory(1,Arc::new(Texture::white()),3).unwrap();
        let r=c.rx.as_ref().unwrap().recv_timeout(std::time::Duration::from_secs(2)).unwrap();assert_eq!(r.id,id);assert!(r.prepared.is_err());
    }
}

#[cfg(test)]
mod close_tests{
    use super::*;
    #[test]
    fn closing_discards_queued_results_and_blocks_future_jobs(){
        let mut c=memory_client();
        assert!(c.submit_memory(0,Arc::new(Texture::white()),4).is_some());
        c.close();c.close();
        assert!(c.closed());assert!(!c.ready());assert!(!c.pending());
        assert!(c.poll().is_none());
        assert!(c.submit_memory(1,Arc::new(Texture::white()),4).is_none());
        assert!(c.tx.is_none());assert!(c.rx.is_none());
    }
    #[test]
    fn drop_signals_worker_cancellation(){
        let c=memory_client();
        let signal=c.cancelled.clone();
        assert!(!signal.load(Ordering::Acquire));
        drop(c);
        assert!(signal.load(Ordering::Acquire));
    }
}
