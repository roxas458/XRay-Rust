//! Session-scoped Lua VM for explicitly selected, trusted mounted modules.
//! It is not a security sandbox and does not implement the complete X-Ray API.
use super::{vm,text_only,err,runtime,Npc};
use crate::{Story,TaskState,campaign::{Runtime,StoryObject}};
use std::{cell::{Cell,RefCell},rc::Rc,collections::{BTreeMap,BTreeSet}};
use mlua::{Lua,Value,Table,Function,HookTriggers,ChunkMode};

#[derive(Clone,Debug)]
pub struct Source{pub name:String,pub bytes:Vec<u8>}
#[derive(Clone,Debug)]
pub struct Program{pub modules:Vec<Source>,pub entry:String}
fn name(s:&str)->bool{
    !s.is_empty()&&s.len()<=96&&s.bytes().next().is_some_and(|b|b.is_ascii_alphabetic()||b==b'_')&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')
}
fn callback(s:&str)->Option<(&str,&str)>{
    let (a,b)=s.split_once('.')?;(name(a)&&name(b)).then_some((a,b))
}
impl Program{
    pub fn validate(&self)->Result<(),String>{
        if self.modules.is_empty()||self.modules.len()>32{return Err("module count outside budget".into());}
        let mut ids=BTreeSet::new();let mut size=0usize;
        for m in &self.modules{
            if !name(&m.name)||["xray","db","_G","math","table","string","io","os","package","debug","jit","ffi","require","has_alife_info","dont_has_alife_info","give_info_portion","disable_info_portion"].contains(&m.name.as_str())||!ids.insert(m.name.as_str()){return Err("invalid or duplicate module name".into());}
            text_only(&m.bytes)?;size=size.checked_add(m.bytes.len()).ok_or("module size overflow")?;
        }
        if size>8*1024*1024{return Err("module source budget exceeded".into());}
        let (module,_)=callback(&self.entry).ok_or("expected module.function entry")?;
        if !ids.contains(module){return Err("entry module not selected".into());}
        Ok(())
    }
    fn marker(&self)->String{format!("xrr.lua.started.{}",self.entry)}
}

#[derive(Default)]
struct Context{
    story:Story,tasks:BTreeSet<String>,zones:BTreeMap<String,bool>,objects:BTreeMap<u32,StoryObject>,
    npcs:Vec<Npc>,feet:[f32;3],writable:bool,
}
impl Context{
    fn new(story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],writable:bool)->Self{
        Self{story:story.clone(),tasks:campaign.tasks.keys().cloned().collect(),
            zones:campaign.zones.keys().filter_map(|n|campaign.zone_status(n).map(|v|(n.clone(),v))).collect(),
            objects:campaign.story_objects.clone(),npcs:npcs.iter().take(128).cloned().collect(),feet,writable}
    }
    fn write(&self)->mlua::Result<()>{
        if self.writable{Ok(())}else{Err(runtime("story writes are not permitted in this callback phase"))}
    }
}
pub struct SessionVm{
    lua:Lua,context:Rc<RefCell<Context>>,steps:Rc<Cell<u32>>,loaded:BTreeSet<String>,failed:bool,
}
impl SessionVm{
    pub fn new()->Result<Self,String>{
        let lua=vm()?;
        let context=Rc::new(RefCell::new(Context::default()));
        let steps=Rc::new(Cell::new(0u32));let ticks=steps.clone();
        lua.set_hook(HookTriggers::new().every_nth_instruction(1000),move |_,_|{
            ticks.set(ticks.get().saturating_add(1));
            if ticks.get()>1000{Err(runtime("instruction budget exceeded"))}else{Ok(())}
        });
        let api=lua.create_table().map_err(err)?;
        let c=context.clone();api.set("has_info",lua.create_function(move |_,key:String|Ok(c.borrow().story.has(&key))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("give_info",lua.create_function(move |_,key:String|{
            let mut c=c.borrow_mut();c.write()?;c.story.set_info(&key,true).map_err(runtime)
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("disable_info",lua.create_function(move |_,key:String|{
            let mut c=c.borrow_mut();c.write()?;c.story.set_info(&key,false).map_err(runtime)
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("give_task",lua.create_function(move |_,key:String|{
            let mut c=c.borrow_mut();c.write()?;if !c.tasks.contains(&key){return Err(runtime("unresolved task"));}
            if c.story.task(&key).is_none(){c.story.set_task(&key,TaskState::Active).map_err(runtime)?;}Ok(())
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("task_state",lua.create_function(move |_,key:String|Ok(c.borrow().story.task(&key).map(|s|match s{TaskState::Active=>"active",TaskState::Completed=>"completed",TaskState::Failed=>"failed"}))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("actor_in_zone",lua.create_function(move |_,key:String|c.borrow().zones.get(&key).copied().ok_or_else(||runtime("unknown or unsampled zone"))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("story_object",lua.create_function(move |lua,id:u32|{
            let c=c.borrow();let Some(o)=c.objects.get(&id)else{return Ok(None);};
            let t=lua.create_table()?;t.set("story_id",id)?;t.set("spawn_id",o.spawn_id)?;t.set("name",o.name.as_str())?;t.set("section",o.section.as_str())?;Ok(Some(t))
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("npc",lua.create_function(move |lua,id:u32|{
            let c=c.borrow();let Some(n)=c.npcs.iter().find(|n|n.id==id)else{return Ok(None);};
            let t=lua.create_table()?;t.set("id",n.id)?;t.set("section",n.section.as_str())?;t.set("online",n.online)?;
            t.set("x",n.position[0])?;t.set("y",n.position[1])?;t.set("z",n.position[2])?;Ok(Some(t))
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("actor_position",lua.create_function(move |_,()|{let p=c.borrow().feet;Ok((p[0],p[1],p[2]))}).map_err(err)?).map_err(err)?;
        lua.globals().set("xray",api).map_err(err)?;
        lua.load("db = {actor = {has_info = function(self,k) return xray.has_info(k) end, give_info_portion = function(self,k) xray.give_info(k) end, disable_info_portion = function(self,k) xray.disable_info(k) end}}; db.actor.has_info_portion = db.actor.has_info; function has_alife_info(k) return xray.has_info(k) end; function dont_has_alife_info(k) return not xray.has_info(k) end; function give_info_portion(k) xray.give_info(k) end; function disable_info_portion(k) xray.disable_info(k) end").exec().map_err(err)?;
        Ok(Self{lua,context,steps,loaded:BTreeSet::new(),failed:false})
    }
    fn prepare(&self,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],writable:bool)->Result<(),String>{
        if self.failed{return Err("Lua session disabled after callback failure".into());}
        if feet.iter().any(|v|!v.is_finite()){return Err("invalid actor position".into());}
        *self.context.borrow_mut()=Context::new(story,campaign,npcs,feet,writable);self.steps.set(0);Ok(())
    }
    fn load_one(&mut self,source:&Source)->Result<(),String>{
        if self.loaded.contains(&source.name){return Err("module already loaded".into());}
        self.steps.set(0);
        let result=(||->Result<(),String>{
            let env=self.lua.create_table().map_err(err)?;
            let mt=self.lua.create_table().map_err(err)?;
            mt.set("__index",self.lua.globals()).map_err(err)?;env.set_metatable(Some(mt));
            // Namespace declarations and module-local state persist in this environment.
            let value=self.lua.load(&source.bytes).set_name(&source.name).set_mode(ChunkMode::Text).set_environment(env.clone()).eval::<Value>().map_err(err)?;
            let table=match value{Value::Nil=>env,Value::Table(t)=>t,_=>return Err("module must return a table or no value".into())};
            self.lua.globals().set(source.name.as_str(),table).map_err(err)?;
            Ok(())
        })();
        if result.is_err(){self.failed=true;}else{self.loaded.insert(source.name.clone());}
        result
    }
    fn function(&self,path:&str)->Result<Function<'_>,String>{
        let (module,fun)=callback(path).ok_or("invalid callback name")?;
        if !self.loaded.contains(module){return Err("module not loaded".into());}
        let table:Table=self.lua.globals().raw_get(module).map_err(err)?;
        table.raw_get::<_,Function>(fun).map_err(err)
    }
    /// Module initialization is read-only with respect to game story state.
    pub fn load_program(&mut self,program:&Program,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<(),String>{
        program.validate()?;self.prepare(story,campaign,npcs,feet,false)?;
        for source in &program.modules{self.load_one(source)?;}
        Ok(())
    }
    /// Call an explicitly named initializer once per saved campaign. Failed
    /// calls discard native story writes and disable this VM (Lua locals cannot roll back).
    pub fn initialize(&mut self,program:&Program,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<(),String>{
        let marker=program.marker();
        if story.has(&marker){return Ok(());}
        self.prepare(story,campaign,npcs,feet,true)?;
        let result=(||->Result<(),String>{
            self.function(&program.entry)?.call::<_,()>(()).map_err(err)?;
            let mut next=self.context.borrow().story.clone();next.set_info(&marker,true)?;*story=next;Ok(())
        })();
        self.context.borrow_mut().writable=false;
        if result.is_err(){self.failed=true;}result
    }
    /// Predicate bridge for supported no-argument functions. Native story
    /// mutation is forbidden; Lua-side local mutations are not rolled back.
    pub fn predicate(&mut self,path:&str,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<bool,String>{
        self.prepare(story,campaign,npcs,feet,false)?;
        let result=(||->Result<bool,String>{match self.function(path)?.call::<_,Value>(()).map_err(err)?{
            Value::Boolean(v)=>Ok(v),_=>Err("predicate must return boolean".into())
        }})();
        if result.is_err(){self.failed=true;}result
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn program(code:&[u8])->Program{Program{modules:vec![Source{name:"intro".into(),bytes:code.to_vec()}],entry:"intro.start".into()}}
    #[test]fn persistent_module_and_once_marker(){
        let p=program(b"local n=0; function start() n=n+1; xray.give_info('started') end; function once() return n==1 end");
        let mut s=Story::default();let r=Runtime::default();let mut vm=SessionVm::new().unwrap();
        vm.load_program(&p,&s,&r,&[],[0.;3]).unwrap();vm.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();vm.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();
        assert!(s.has("started"));assert!(vm.predicate("intro.once",&s,&r,&[],[0.;3]).unwrap());
    }
    #[test]fn failed_initializer_rolls_back(){
        let p=program(b"function start() xray.give_info('temporary'); error('fail') end");
        let mut s=Story::default();let r=Runtime::default();let mut vm=SessionVm::new().unwrap();vm.load_program(&p,&s,&r,&[],[0.;3]).unwrap();
        assert!(vm.initialize(&p,&mut s,&r,&[],[0.;3]).is_err());assert!(!s.has("temporary"));assert!(!s.has(&p.marker()));
    }
    #[test]fn read_only_module_and_predicate(){
        let r=Runtime::default();let s=Story::default();let mut vm=SessionVm::new().unwrap();
        assert!(vm.load_program(&program(b"xray.give_info('bad')"),&s,&r,&[],[0.;3]).is_err());
        let p=program(b"function start() end; function bad() xray.give_info('bad'); return true end");let mut vm=SessionVm::new().unwrap();
        vm.load_program(&p,&s,&r,&[],[0.;3]).unwrap();assert!(vm.predicate("intro.bad",&s,&r,&[],[0.;3]).is_err());assert!(!s.has("bad"));
    }
    #[test]fn ordered_modules_and_object_lookup(){
        let p=Program{modules:vec![Source{name:"helper".into(),bytes:b"return {ok=function() return true end}".to_vec()},Source{name:"intro".into(),bytes:b"function start() assert(helper.ok()); local o=xray.story_object(42); assert(o and o.name=='npc'); assert(xray.story_object(43)==nil); xray.give_task('first') end".to_vec()}],entry:"intro.start".into()};
        let mut s=Story::default();let mut r=Runtime::default();r.story_objects.insert(42,StoryObject{spawn_id:1,name:"npc".into(),section:"test".into()});r.tasks.insert("first".into(),crate::campaign::TaskMeta{title:"first".into(),description:String::new(),target:String::new()});
        let mut vm=SessionVm::new().unwrap();vm.load_program(&p,&s,&r,&[],[0.;3]).unwrap();vm.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();assert_eq!(s.task("first"),Some(TaskState::Active));
    }
    #[test]fn invalid_program(){let mut p=program(b"");p.modules.push(p.modules[0].clone());assert!(p.validate().is_err());}
}
