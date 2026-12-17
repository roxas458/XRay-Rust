//! One bounded archive decode worker per scene. No archive I/O on the GPU thread.
use crate::Texture;
use std::{collections::BTreeMap,sync::mpsc::{self,Receiver,SyncSender,TryRecvError}};
pub struct Request{pub mesh:usize,pub path:String,pub side:u32}
pub struct Response{pub mesh:usize,pub texture:Result<Texture,String>}
pub struct Client{paths:BTreeMap<String,String>,tx:SyncSender<Request>,rx:Receiver<Response>,pending:bool,closed:bool}
impl Client{
    pub fn path(&self,material:&str)->Option<&str>{self.paths.get(material).map(String::as_str)}
    pub fn submit(&mut self,req:Request)->bool{
        if self.pending||self.closed{return false;}
        match self.tx.try_send(req){Ok(())=>{self.pending=true;true},Err(mpsc::TrySendError::Disconnected(_))=>{self.closed=true;false},Err(mpsc::TrySendError::Full(_))=>false}
    }
    pub fn poll(&mut self)->Option<Response>{match self.rx.try_recv(){Ok(r)=>{self.pending=false;Some(r)},Err(TryRecvError::Disconnected)=>{self.closed=true;self.pending=false;None},Err(TryRecvError::Empty)=>None}}
    pub fn closed(&self)->bool{self.closed}
    pub fn ready(&self)->bool{!self.pending&&!self.closed}
}
pub fn spawn<F,L>(paths:BTreeMap<String,String>,factory:F)->Client
where F:FnOnce()->L+Send+'static,L:FnMut(&str,u32)->Result<Texture,String>+'static{
    let (tx,requests)=mpsc::sync_channel::<Request>(1);
    let (responses,rx)=mpsc::sync_channel::<Response>(1);
    std::thread::spawn(move||{
        let mut load=factory();
        while let Ok(req)=requests.recv(){
            let texture=load(&req.path,req.side).and_then(|t|{t.validate()?;Ok(t)});
            if responses.send(Response{mesh:req.mesh,texture}).is_err(){break;}
        }
    });
    Client{paths,tx,rx,pending:false,closed:false}
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn worker_one_inflight_and_response(){
        let mut c=spawn(BTreeMap::new(),|| |_:&str,_|Ok(Texture::white()));
        assert!(c.submit(Request{mesh:7,path:"test".into(),side:64}));
        assert!(!c.submit(Request{mesh:8,path:"test".into(),side:64}));
        let r=c.rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap();assert_eq!(r.mesh,7);assert_eq!(r.texture.unwrap().width,1);
    }
}
