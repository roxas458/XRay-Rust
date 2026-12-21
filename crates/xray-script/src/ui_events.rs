//! Explicit event bridge for trusted, application-provided Lua handlers.
//! No XML-driven execution, mutable game references or filesystem access.
use mlua::{Lua,RegistryKey,Function,HookTriggers,ChunkMode,Value};
use std::{cell::Cell,rc::Rc};
use xray_core::event_queue::{EventQueue as BoundedQueue,QueueStats};
#[derive(Clone,Debug,PartialEq)]
pub enum UiValue{None,Bool(bool),Number(f32),Index(Option<u32>),Text(String),Key(u64)}
#[derive(Clone,Debug,PartialEq)]
pub enum UiEvent{Activated{name:String},Changed{name:String,value:UiValue}}
impl UiEvent{
    fn validate(&self)->Result<(),String>{
        let (name,value)=match self{Self::Activated{name}=>(name,None),Self::Changed{name,value}=>(name,Some(value))};
        if name.trim().is_empty()||name.len()>128{return Err("invalid UI event name".into());}
        match value{
            Some(UiValue::Number(n)) if !n.is_finite()=>Err("non-finite UI value".into()),
            Some(UiValue::Text(v)) if v.len()>16384||v.chars().any(char::is_control)=>Err("invalid UI text payload".into()),
            _=>Ok(()),
        }
    }
}
/// Bounded FIFO. Only adjacent compatible changes to the same widget are
/// coalesced; activation events form ordering boundaries.
pub struct EventQueue{events:BoundedQueue<UiEvent>}
impl EventQueue{
    pub fn new(limit:usize)->Self{Self{events:BoundedQueue::new(limit.clamp(1,128))}}
    pub fn len(&self)->usize{self.events.len()}
    pub fn is_empty(&self)->bool{self.events.is_empty()}
    pub fn stats(&self)->QueueStats{self.events.stats()}
    pub fn reset(&mut self){self.events.reset();}
    pub fn push(&mut self,event:UiEvent)->Result<(),String>{
        event.validate()?;
        let merge=self.events.back().is_some_and(|last|match (last,&event){
            (UiEvent::Changed{name:a,value:x},UiEvent::Changed{name:b,value:y})=>
                a==b&&std::mem::discriminant(x)==std::mem::discriminant(y),
            _=>false,
        });
        if merge{if let Some(last)=self.events.back_mut(){*last=event;}return Ok(());}
        self.events.try_push(event).map_err(|_|"UI event queue full".into())
    }
    pub fn pop(&mut self)->Option<UiEvent>{self.events.pop()}
    /// Host-defined frame budget, capped at 16 handler invocations per call.
    /// Errors are reported with the original event, not silently discarded.
    pub fn dispatch(&mut self,handler:&Handler,budget:usize)->Vec<(UiEvent,Result<bool,String>)>{
        let mut out=Vec::with_capacity(budget.min(16).min(self.len()));
        for _ in 0..budget.min(16){
            let Some(event)=self.pop()else{break;};
            let decision=handler.handle(&event);out.push((event,decision));
        }
        out
    }
}
pub struct Handler{code:RegistryKey,lua:Lua,ticks:Rc<Cell<u32>>}
impl Handler{
    /// Source is selected by the host. A chunk receives one event table as
    /// its vararg and must return an explicit boolean decision.
    pub fn new(source:&str)->Result<Self,String>{
        if source.len()>64*1024||source.as_bytes().contains(&0)||source.as_bytes().starts_with(b"\x1b"){return Err("invalid UI handler source".into());}
        let lua=crate::lua::vm()?;
        let ticks=Rc::new(Cell::new(0u32));let counter=ticks.clone();
        lua.set_hook(HookTriggers::new().every_nth_instruction(1000),move |_,_|{
            counter.set(counter.get().saturating_add(1));
            if counter.get()>100{Err(mlua::Error::RuntimeError("UI instruction budget exceeded".into()))}else{Ok(())}
        });
        let code={
            let f=lua.load(source).set_mode(ChunkMode::Text).into_function().map_err(|e|e.to_string())?;
            lua.create_registry_value(f).map_err(|e|e.to_string())?
        };
        Ok(Self{lua,code,ticks})
    }
    pub fn handle(&self,event:&UiEvent)->Result<bool,String>{
        let (kind,name,value)=match event{
            UiEvent::Activated{name}=>("activated",name,None),
            UiEvent::Changed{name,value}=>("changed",name,Some(value)),
        };
        event.validate()?;
        let table=self.lua.create_table().map_err(|e|e.to_string())?;
        table.set("kind",kind).map_err(|e|e.to_string())?;
        table.set("id",name.as_str()).map_err(|e|e.to_string())?;
        if let Some(value)=value{
            let tag=match value{
                UiValue::None=>"none",
                UiValue::Bool(v)=>{table.set("value",*v).map_err(|e|e.to_string())?;"bool"},
                UiValue::Number(v)=>{table.set("value",*v).map_err(|e|e.to_string())?;"number"},
                UiValue::Index(v)=>{table.set("value",*v).map_err(|e|e.to_string())?;"index"},
                UiValue::Text(v)=>{table.set("value",v.as_str()).map_err(|e|e.to_string())?;"text"},
                // Decimal string avoids loss of 64-bit identity in Lua numbers.
                UiValue::Key(v)=>{table.set("value",v.to_string()).map_err(|e|e.to_string())?;"key"},
            };
            table.set("value_type",tag).map_err(|e|e.to_string())?;
        }
        self.ticks.set(0);
        let f:Function<'_>=self.lua.registry_value(&self.code).map_err(|e|e.to_string())?;
        match f.call::<_,Value<'_>>(table).map_err(|e|e.to_string())?{
            Value::Boolean(v)=>Ok(v),_=>Err("UI handler must return a boolean".into()),
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn typed_event_and_repeat_calls(){
        let h=Handler::new("local e=...; return e.kind=='changed' and e.id=='value' and e.value_type=='number' and e.value==0.5").unwrap();
        let e=UiEvent::Changed{name:"value".into(),value:UiValue::Number(0.5)};
        assert_eq!(h.handle(&e),Ok(true));assert_eq!(h.handle(&e),Ok(true));
        assert_eq!(h.handle(&UiEvent::Activated{name:"value".into()}),Ok(false));
    }
    #[test]fn nonfinite_and_wrong_return_rejected(){
        let h=Handler::new("return 3").unwrap();
        assert!(h.handle(&UiEvent::Activated{name:"x".into()}).is_err());
        assert!(h.handle(&UiEvent::Changed{name:"x".into(),value:UiValue::Number(f32::NAN)}).is_err());
    }
    #[test]fn instruction_budget_limits_runaway_handler(){
        let h=Handler::new("while true do end").unwrap();
        assert!(h.handle(&UiEvent::Activated{name:"x".into()}).is_err());
    }
}

#[cfg(test)]
mod queue_tests{
    use super::*;
    fn change(n:f32)->UiEvent{UiEvent::Changed{name:"volume".into(),value:UiValue::Number(n)}}
    #[test]fn changes_coalesce_without_crossing_activation(){
        let mut q=EventQueue::new(3);
        q.push(change(0.1)).unwrap();q.push(change(0.2)).unwrap();
        q.push(UiEvent::Activated{name:"apply".into()}).unwrap();
        q.push(change(0.3)).unwrap();q.push(change(0.4)).unwrap();
        assert_eq!(q.len(),3);assert!(q.push(UiEvent::Activated{name:"other".into()}).is_err());
        assert_eq!(q.pop(),Some(change(0.2)));assert!(matches!(q.pop(),Some(UiEvent::Activated{..})));assert_eq!(q.pop(),Some(change(0.4)));
    }
    #[test]fn text_and_full_width_keys_arrive_as_strings(){
        let h=Handler::new("local e=...; return (e.value_type=='text' and e.value=='猫') or (e.value_type=='key' and e.value=='18446744073709551615')").unwrap();
        let mut q=EventQueue::new(3);
        q.push(UiEvent::Changed{name:"t".into(),value:UiValue::Text("猫".into())}).unwrap();
        q.push(UiEvent::Changed{name:"l".into(),value:UiValue::Key(u64::MAX)}).unwrap();
        assert!(q.push(UiEvent::Changed{name:"t".into(),value:UiValue::Text("a\n".into())}).is_err());
        assert_eq!(q.dispatch(&h,1)[0].1,Ok(true));assert_eq!(q.len(),1);
        assert_eq!(q.dispatch(&h,1)[0].1,Ok(true));assert!(q.is_empty());
    }
}

#[cfg(test)]
#[test]
fn ui_queue_reset_discards_old_session_work(){
    let mut q=EventQueue::new(1);
    q.push(UiEvent::Activated{name:"old".into()}).unwrap();
    assert!(q.push(UiEvent::Activated{name:"overflow".into()}).is_err());
    assert_eq!(q.stats().rejected,1);
    q.reset();
    assert_eq!(q.stats(),QueueStats::default());
    q.push(UiEvent::Activated{name:"new".into()}).unwrap();
    let handler=Handler::new("local event=...; return event.id=='new'").unwrap();
    assert_eq!(q.dispatch(&handler,16)[0].1,Ok(true));
    assert_eq!(q.stats().delivered,1);
}
