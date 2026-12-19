//! Explicit event bridge for trusted, application-provided Lua handlers.
//! No XML-driven execution, mutable game references or filesystem access.
use mlua::{Lua,RegistryKey,Function,HookTriggers,ChunkMode,Value};
use std::{cell::Cell,rc::Rc};
#[derive(Clone,Debug,PartialEq)]
pub enum UiValue{None,Bool(bool),Number(f32),Index(Option<u32>)}
#[derive(Clone,Debug,PartialEq)]
pub enum UiEvent{Activated{name:String},Changed{name:String,value:UiValue}}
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
        if name.trim().is_empty()||name.len()>128{return Err("invalid UI event name".into());}
        if value.is_some_and(|v|matches!(v,UiValue::Number(n) if !n.is_finite())){return Err("non-finite UI value".into());}
        let table=self.lua.create_table().map_err(|e|e.to_string())?;
        table.set("kind",kind).map_err(|e|e.to_string())?;
        table.set("id",name.as_str()).map_err(|e|e.to_string())?;
        if let Some(value)=value{
            let tag=match value{
                UiValue::None=>"none",
                UiValue::Bool(v)=>{table.set("value",*v).map_err(|e|e.to_string())?;"bool"},
                UiValue::Number(v)=>{table.set("value",*v).map_err(|e|e.to_string())?;"number"},
                UiValue::Index(v)=>{table.set("value",*v).map_err(|e|e.to_string())?;"index"},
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
