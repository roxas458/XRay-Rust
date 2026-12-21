//! Bounded background work with a latest-progress mailbox and a single
//! terminal result. Worker code cooperates with cancellation at checkpoints.
//! Dropping the owner never joins or blocks the presentation thread.
use std::{
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

const MAX_LABEL_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub fraction: f32,
    pub label: String,
}

#[derive(Default)]
struct Mailbox {
    latest: Option<Progress>,
    last_fraction: f32,
}

#[derive(Default)]
struct Shared {
    cancelled: AtomicBool,
    progress: Mutex<Mailbox>,
}

pub struct Reporter {
    shared: Arc<Shared>,
}

impl Reporter {
    pub fn cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::Acquire)
    }

    pub fn checkpoint(&self) -> Result<(), String> {
        if self.cancelled() { Err("background work cancelled".into()) } else { Ok(()) }
    }

    /// Keep only the most recent progress report. Fraction never goes
    /// backwards, including after the consumer has taken a report.
    pub fn publish(&self, fraction: f32, label: &str) -> Result<(), String> {
        self.checkpoint()?;
        if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
            return Err("invalid background progress fraction".into());
        }
        let mut end=label.len().min(MAX_LABEL_BYTES);
        while !label.is_char_boundary(end) { end-=1; }
        let mut mailbox=self.shared.progress.lock().map_err(|_|"background progress mailbox unavailable")?;
        self.checkpoint()?;
        mailbox.last_fraction=mailbox.last_fraction.max(fraction);
        let fraction=mailbox.last_fraction;
        mailbox.latest=Some(Progress{fraction,label:label[..end].to_owned()});
        Ok(())
    }
}

pub struct Task<T> {
    shared: Arc<Shared>,
    result: Option<Receiver<Result<T,String>>>,
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(
        name: &str,
        stack_size: usize,
        work: impl FnOnce(&Reporter) -> Result<T,String> + Send + 'static,
    ) -> io::Result<Self> {
        let shared=Arc::new(Shared::default());
        let reporter=Reporter{shared:shared.clone()};
        let (sender,result)=mpsc::sync_channel(1);
        let _worker=std::thread::Builder::new().name(name.to_owned()).stack_size(stack_size).spawn(move||{
            let outcome=reporter.checkpoint().and_then(|_|work(&reporter));
            // If cancellation raced with completion, discard the payload
            // rather than keeping a completed world alive in the channel.
            if !reporter.cancelled() { let _=sender.send(outcome); }
        })?;
        Ok(Self{shared,result:Some(result)})
    }

    pub fn take_progress(&self) -> Option<Progress> {
        self.shared.progress.lock().ok()?.latest.take()
    }

    /// A result or disconnection is observed exactly once.
    pub fn poll(&mut self) -> Option<Result<T,String>> {
        match self.result.as_ref()?.try_recv() {
            Ok(outcome)=>{self.result=None;Some(outcome)}
            Err(TryRecvError::Disconnected)=>{
                self.result=None;Some(Err("background worker stopped before publishing a result".into()))
            }
            Err(TryRecvError::Empty)=>None,
        }
    }

    pub fn pending(&self) -> bool { self.result.is_some() }

    pub fn cancel(&mut self) {
        self.shared.cancelled.store(true,Ordering::Release);
        drop(self.result.take());
        if let Ok(mut mailbox)=self.shared.progress.lock() { mailbox.latest=None; }
    }
}

impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.shared.cancelled.store(true,Ordering::Release);
        // Receiver and last progress are dropped with the owner. The worker
        // must check cancellation before expensive subsequent stages.
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::{sync::mpsc,time::{Duration,Instant}};
    const STACK:usize=1024*1024;
    fn await_result<T:Send+'static>(task:&mut Task<T>)->Result<T,String>{
        let until=Instant::now()+Duration::from_secs(3);
        loop{
            if let Some(outcome)=task.poll(){return outcome;}
            assert!(Instant::now()<until,"worker did not finish");
            std::thread::yield_now();
        }
    }

    #[test]
    fn frequent_progress_is_coalesced_without_losing_terminal_result(){
        let mut task=Task::spawn("test-progress",STACK,|p|{
            for n in 0..10000{p.publish(n as f32/10000.,"working")?;}
            p.publish(1.,"done")?;Ok(41)
        }).unwrap();
        assert_eq!(await_result(&mut task),Ok(41));
        assert_eq!(task.take_progress(),Some(Progress{fraction:1.,label:"done".into()}));
        assert!(task.take_progress().is_none());
        assert!(task.poll().is_none());assert!(!task.pending());
    }

    #[test]
    fn progress_validates_fraction_preserves_utf8_and_never_regresses(){
        let shared=Arc::new(Shared::default());
        let reporter=Reporter{shared:shared.clone()};
        reporter.publish(0.7,&"界".repeat(200)).unwrap();
        let first=shared.progress.lock().unwrap().latest.take().unwrap();
        assert!(first.label.len()<=MAX_LABEL_BYTES);
        assert!(first.label.chars().all(|c|c=='界'));
        reporter.publish(0.2,"later").unwrap();
        assert_eq!(shared.progress.lock().unwrap().latest.as_ref().unwrap().fraction,0.7);
        assert!(reporter.publish(f32::NAN,"invalid").is_err());
        assert!(reporter.publish(1.1,"invalid").is_err());
        assert_eq!(shared.progress.lock().unwrap().latest.as_ref().unwrap().label,"later");
    }

    #[test]
    fn cancellation_closes_result_and_is_observed_at_checkpoint(){
        let (started,ready)=mpsc::channel();
        let (resume,go)=mpsc::channel();
        let (observed,done)=mpsc::channel();
        let mut task=Task::spawn("test-cancel",STACK,move|p|{
            started.send(()).unwrap();
            go.recv().unwrap();
            let stopped=p.checkpoint().is_err();
            observed.send(stopped).unwrap();
            p.checkpoint()?;Ok(5)
        }).unwrap();
        ready.recv_timeout(Duration::from_secs(3)).unwrap();
        task.cancel();resume.send(()).unwrap();
        assert!(done.recv_timeout(Duration::from_secs(3)).unwrap());
        assert!(task.take_progress().is_none());assert!(task.poll().is_none());assert!(!task.pending());
    }

    #[test]
    fn dropped_owner_signals_cancel_without_waiting_for_worker(){
        let (started,ready)=mpsc::channel();
        let (resume,go)=mpsc::channel();
        let (observed,done)=mpsc::channel();
        let task=Task::spawn("test-drop",STACK,move|p|{
            started.send(()).unwrap();go.recv().unwrap();
            observed.send(p.cancelled()).unwrap();
            p.checkpoint()?;Ok(())
        }).unwrap();
        ready.recv_timeout(Duration::from_secs(3)).unwrap();
        drop(task);resume.send(()).unwrap();
        assert!(done.recv_timeout(Duration::from_secs(3)).unwrap());
    }

    #[test]
    fn panic_or_error_is_reported_once(){
        let mut failed=Task::<()>::spawn("test-failure",STACK,|_|Err("synthetic failure".into())).unwrap();
        assert_eq!(await_result(&mut failed),Err("synthetic failure".into()));
        assert!(failed.poll().is_none());
        let mut panicked=Task::<()>::spawn("test-panic",STACK,|_|panic!("synthetic panic")).unwrap();
        assert!(await_result(&mut panicked).is_err());assert!(panicked.poll().is_none());
    }
}
