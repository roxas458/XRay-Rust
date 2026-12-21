//! Session-scoped Lua VM for explicitly selected, trusted mounted modules.
//! It is not a security sandbox and does not implement the complete X-Ray API.
use super::{vm,text_only,err,runtime,Npc};
use crate::{Story,TaskState,campaign::{Runtime,StoryObject}};
use std::{cell::{Cell,RefCell},rc::Rc,collections::{BTreeMap,BTreeSet}};
use mlua::{Lua,Value,Table,Function,HookTriggers,ChunkMode,UserData,UserDataMethods,RegistryKey};
mod binder;
mod modules;
mod services;

#[derive(Clone,Debug)]
pub struct Source{pub name:String,pub bytes:Vec<u8>}
#[derive(Clone,Debug)]
pub struct Program{pub modules:Vec<Source>,pub entry:String}
pub fn name(s:&str)->bool{
    !s.is_empty()&&s.len()<=96&&s.bytes().next().is_some_and(|b|b.is_ascii_alphabetic()||b==b'_')&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')
}
pub fn callback(s:&str)->Option<(&str,&str)>{
    let (a,b)=s.split_once('.')?;(name(a)&&name(b)).then_some((a,b))
}
impl Program{
    pub fn validate(&self)->Result<(),String>{
        if self.modules.is_empty()||self.modules.len()>32{return Err("module count outside budget".into());}
        let mut ids=BTreeSet::new();let mut size=0usize;
        for m in &self.modules{
            if !name(&m.name)||["xray","db","alife","level","_G","math","table","string","io","os","package","debug","jit","ffi","require","has_alife_info","dont_has_alife_info","give_info_portion","disable_info_portion"].contains(&m.name.as_str())||!ids.insert(m.name.as_str()){return Err("invalid or duplicate module name".into());}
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
    npcs:BTreeMap<u32,Npc>,story_npcs:BTreeMap<u32,u32>,catalog:std::sync::Arc<xray_game::objects::Catalog>,declared_info:std::sync::Arc<BTreeSet<String>>,feet:[f32;3],writable:bool,
    binding_target:Option<ObjectKey>,pending_binder:Option<RegistryKey>,native_tasks:BTreeSet<String>,
}
impl Context{
    fn new(story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],writable:bool)->Self{
        Self{story:story.clone(),tasks:campaign.tasks.keys().cloned().collect(),
            zones:campaign.zones.keys().filter_map(|n|campaign.zone_status(n).map(|v|(n.clone(),v))).collect(),
            objects:campaign.story_objects.clone(),story_npcs:campaign.story_npcs.clone(),catalog:campaign.objects.clone(),declared_info:campaign.declared_info.clone(),npcs:npcs.iter().take(128).map(|n|(n.id,n.clone())).collect(),feet,writable,binding_target:None,pending_binder:None,native_tasks:campaign.task_plans.keys().cloned().collect()}
    }
    fn write(&self)->mlua::Result<()>{
        if self.writable{Ok(())}else{Err(runtime("story writes are not permitted in this callback phase"))}
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum ObjectKey{Actor,Npc(u32),Story(u32)}
impl Context{
    fn canonical(&self,key:ObjectKey)->Option<xray_game::objects::ObjectId>{
        match key{ObjectKey::Actor=>self.catalog.unique_root_actor(),ObjectKey::Npc(id)=>self.catalog.npc(id),ObjectKey::Story(id)=>self.catalog.story(id)}
    }
    fn packet_id(&self,key:ObjectKey)->Option<u16>{
        let id=self.canonical(key)?;let packet=self.catalog.record(id)?.packet_id?;
        (self.catalog.packet(packet)==Some(id)).then_some(packet)
    }
    /// Retail lookup uses packet IDs, not generated simulation indices.
    /// Empty catalogs retain the existing synthetic diagnostic fixture API.
    fn packet_key(&self,id:u32,online:bool)->Option<ObjectKey>{
        if self.catalog.is_empty(){return self.npcs.get(&id).filter(|n|!online||n.online).map(|_|ObjectKey::Npc(id));}
        let canonical=self.catalog.packet(u16::try_from(id).ok()?)?;
        if self.catalog.unique_root_actor()==Some(canonical){return Some(ObjectKey::Actor);}
        self.npcs.values().find(|n|(!online||n.online)&&self.catalog.npc(n.id)==Some(canonical)).map(|n|ObjectKey::Npc(n.id))
    }
}
struct GameObject{key:ObjectKey,context:Rc<RefCell<Context>>}
impl UserData for GameObject{
    fn add_methods<'lua,M:UserDataMethods<'lua,Self>>(methods:&mut M){
        methods.add_method("id",|_,this,()|match this.key{
            ObjectKey::Actor=>this.context.borrow().packet_id(this.key).map(u32::from).ok_or_else(||runtime("actor packet ID unavailable")),
            ObjectKey::Npc(id)=>this.context.borrow().npcs.get(&id).map(|_|id).ok_or_else(||runtime("NPC no longer registered")),
            _=>Err(runtime("native object id unavailable")),
        });
        // Table-backed subset of CScriptGameObject::bind_object.
        // Only the active factory may attach one instance to its own NPC.
        methods.add_method("bind_object",|lua,this,instance:Table|{
            if matches!(this.key,ObjectKey::Story(_)){return Err(runtime("story record cannot attach a binder"));}
            let mut c=this.context.borrow_mut();
            if c.binding_target!=Some(this.key)||c.pending_binder.is_some(){return Err(runtime("binder attachment outside factory or duplicate binding"));}
            c.pending_binder=Some(lua.create_registry_value(instance)?);Ok(())
        });
        methods.add_method("canonical_id",|_,this,()|{
            let c=this.context.borrow();
            Ok(c.canonical(this.key).map(|v|v.encoded()))
        });
        methods.add_method("server_id",|_,this,()|Ok(this.context.borrow().packet_id(this.key)));
        methods.add_method("registered",|_,this,()|{
            let c=this.context.borrow();Ok(match this.key{ObjectKey::Actor=>true,ObjectKey::Npc(id)=>c.npcs.contains_key(&id),ObjectKey::Story(id)=>c.objects.contains_key(&id)})
        });
        methods.add_method("online",|_,this,()|{
            let c=this.context.borrow();match this.key{ObjectKey::Actor=>Ok(true),ObjectKey::Npc(id)=>Ok(c.npcs.get(&id).is_some_and(|n|n.online)),ObjectKey::Story(_)=>Err(runtime("story record online status unavailable"))}
        });
        methods.add_method("section",|_,this,()|match this.key{
            ObjectKey::Actor=>{let c=this.context.borrow();Ok(c.catalog.unique_root_actor().and_then(|id|c.catalog.record(id)).map(|r|r.section.clone()).unwrap_or_else(||"actor".to_owned()))},
            ObjectKey::Npc(id)=>this.context.borrow().npcs.get(&id).filter(|n|n.online).map(|n|n.section.clone()).ok_or_else(||runtime("NPC unavailable")),
            ObjectKey::Story(id)=>this.context.borrow().objects.get(&id).map(|o|o.section.clone()).ok_or_else(||runtime("story object unavailable")),
        });
        methods.add_method("character_name",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC identity unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.identity.as_ref()).and_then(|v|v.name_key.clone()))
        });
        methods.add_method("character_specific_id",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC identity unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.identity.as_ref()).map(|v|v.specific_id.clone()))
        });
        methods.add_method("is_mechanic",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC identity unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.identity.as_ref()).map(|v|v.mechanic))
        });
        methods.add_method("character_community",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC identity unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.identity.as_ref()).and_then(|v|v.community.clone()))
        });
        methods.add_method("character_rank",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC identity unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.identity.as_ref()).and_then(|v|v.rank))
        });
        methods.add_method("character_reputation",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC identity unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.identity.as_ref()).and_then(|v|v.reputation))
        });
        methods.add_method("active_scheme",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC state unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.scheme.clone()))
        });
        methods.add_method("scheme_age",|_,this,()|{
            let c=this.context.borrow();let ObjectKey::Npc(id)=this.key else{return Err(runtime("NPC state unavailable"));};
            Ok(c.npcs.get(&id).and_then(|n|n.state_age))
        });
        methods.add_method("position",|lua,this,()|{
            let c=this.context.borrow();
            let p=match this.key{ObjectKey::Actor=>c.feet,ObjectKey::Npc(id)=>c.npcs.get(&id).filter(|n|n.online).ok_or_else(||runtime("NPC offline or unavailable"))?.position,ObjectKey::Story(_)=>return Err(runtime("story object position unavailable"))};
            let t=lua.create_table()?;t.set("x",p[0])?;t.set("y",p[1])?;t.set("z",p[2])?;Ok(t)
        });
        for method in ["has_info","has_info_portion"]{
            methods.add_method(method,|_,this,key:String|{
                if !matches!(this.key,ObjectKey::Actor){return Err(runtime("actor-only operation"));}Ok(this.context.borrow().story.has(&key))
            });
        }
        for method in ["dont_has_info","dont_has_info_portion"]{
            methods.add_method(method,|_,this,key:String|{
                if !matches!(this.key,ObjectKey::Actor){return Err(runtime("actor-only operation"));}Ok(!this.context.borrow().story.has(&key))
            });
        }
        methods.add_method("give_info_portion",|_,this,key:String|{
            if !matches!(this.key,ObjectKey::Actor){return Err(runtime("actor-only operation"));}
            let mut c=this.context.borrow_mut();c.write()?;c.story.set_script_info(&key,true).map_err(runtime)
        });
        methods.add_method("disable_info_portion",|_,this,key:String|{
            if !matches!(this.key,ObjectKey::Actor){return Err(runtime("actor-only operation"));}
            let mut c=this.context.borrow_mut();c.write()?;c.story.set_script_info(&key,false).map_err(runtime)
        });
    }
}
struct AlifeView(Rc<RefCell<Context>>);
impl UserData for AlifeView{
    fn add_methods<'lua,M:UserDataMethods<'lua,Self>>(methods:&mut M){
        methods.add_method("object",|lua,this,id:u32|{
            let Some(key)=this.0.borrow().packet_key(id,false)else{return Ok(None);};
            Ok(Some(lua.create_userdata(GameObject{key,context:this.0.clone()})?))
        });
        methods.add_method("story_object",|lua,this,id:u32|{
            if !this.0.borrow().objects.contains_key(&id){return Ok(None);}
            Ok(Some(lua.create_userdata(GameObject{key:ObjectKey::Story(id),context:this.0.clone()})?))
        });
    }
}
type ItemStatus=(Option<xray_game::inventory::maintenance::EquipmentState>,Option<u16>,Vec<String>);
pub struct SessionVm{
    lua:Lua,context:Rc<RefCell<Context>>,steps:Rc<Cell<u32>>,modules:Rc<RefCell<modules::Modules>>,failed:bool,
    binders:binder::Binders,inventory_counts:Rc<RefCell<BTreeMap<String,u32>>>,inventory_owners:Rc<RefCell<(Option<u32>,BTreeMap<u64,xray_game::inventory::Owner>)>>,inventory_status:Rc<RefCell<BTreeMap<u64,ItemStatus>>>,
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
        let inventory_counts=Rc::new(RefCell::new(BTreeMap::<String,u32>::new()));
        let inventory_owners=Rc::new(RefCell::new((None,BTreeMap::<u64,xray_game::inventory::Owner>::new())));
        let inventory_status=Rc::new(RefCell::new(BTreeMap::<u64,ItemStatus>::new()));
        let counts=inventory_counts.clone();api.set("inventory_count",lua.create_function(move |_,section:String|Ok(counts.borrow().get(&section).copied().unwrap_or(0))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("has_info",lua.create_function(move |_,key:String|Ok(c.borrow().story.has(&key))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("info_declared",lua.create_function(move |_,key:String|Ok(c.borrow().declared_info.contains(&key))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("give_info",lua.create_function(move |_,key:String|{
            let mut c=c.borrow_mut();c.write()?;c.story.set_script_info(&key,true).map_err(runtime)
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("disable_info",lua.create_function(move |_,key:String|{
            let mut c=c.borrow_mut();c.write()?;c.story.set_script_info(&key,false).map_err(runtime)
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
            let c=c.borrow();let Some(n)=c.npcs.get(&id)else{return Ok(None);};
            let t=lua.create_table()?;t.set("id",n.id)?;t.set("section",n.section.as_str())?;t.set("online",n.online)?;
            t.set("x",n.position[0])?;t.set("y",n.position[1])?;t.set("z",n.position[2])?;Ok(Some(t))
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("actor_position",lua.create_function(move |_,()|{let p=c.borrow().feet;Ok((p[0],p[1],p[2]))}).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("story_npc",lua.create_function(move |lua,story_id:u32|{
            let id={let ctx=c.borrow();ctx.story_npcs.get(&story_id).copied().filter(|id|ctx.npcs.get(id).is_some_and(|n|n.online))};
            match id{Some(id)=>Ok(Some(lua.create_userdata(GameObject{key:ObjectKey::Npc(id),context:c.clone()})?)),None=>Ok(None)}
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("game_object",lua.create_function(move |lua,id:u32|{
            if !c.borrow().npcs.get(&id).is_some_and(|n|n.online){return Ok(None);}
            Ok(Some(lua.create_userdata(GameObject{key:ObjectKey::Npc(id),context:c.clone()})?))
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("object_id_for_npc",lua.create_function(move |_,id:u32|Ok(c.borrow().catalog.npc(id).map(|v|v.encoded()))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("object_id_for_packet",lua.create_function(move |_,id:u16|Ok(c.borrow().catalog.packet(id).map(|v|v.encoded()))).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("object_id_for_story",lua.create_function(move |_,id:u32|Ok(c.borrow().catalog.story(id).map(|v|v.encoded()))).map_err(err)?).map_err(err)?;
        let owners=inventory_owners.clone();
        let status=inventory_status.clone();
        let c=context.clone();api.set("object_record",lua.create_function(move |lua,id:u64|{
            use xray_game::objects::{ObjectId,Parent};
            let c=c.borrow();let Some(r)=ObjectId::decode(id).and_then(|id|c.catalog.record(id))else{return Ok(None);};
            let t=lua.create_table()?;t.set("id",id)?;t.set("class",r.class.name())?;t.set("section",r.section.as_str())?;t.set("name",r.name.as_str())?;
            t.set("packet_id",r.packet_id)?;t.set("spawn_id",r.spawn_id)?;t.set("origin",r.origin.map(|v|v.encoded()))?;
            let parent=match r.authored_parent{Parent::Root=>"root",Parent::Attached(p)=>{t.set("authored_parent",p.encoded())?;"attached"},Parent::Unresolved=>"unresolved"};
            t.set("parent_status",parent)?;
            let ownership=owners.borrow();
            if let Some(&owner)=ownership.1.get(&id){
                let current=c.catalog.owner_parent(owner,ownership.0);
                match current{
                    _ if owner==xray_game::inventory::Owner::Consumed=>t.set("runtime_parent_status","consumed")?,
                    Ok(Parent::Root)=>t.set("runtime_parent_status","root")?,
                    Ok(Parent::Attached(p))=>{t.set("runtime_parent_status","attached")?;t.set("runtime_parent",p.encoded())?;},
                    _=>t.set("runtime_parent_status","unresolved")?,
                }
            }
            if let Some((equipment,uses,installed))=status.borrow().get(&id){
                if let Some(state)=equipment{t.set("condition",state.fraction())?;t.set("legacy_reinforcement",u32::from(state.reinforcement))?;}
                if let Some(n)=uses{t.set("remaining_uses",u32::from(*n))?;}
                if !installed.is_empty(){let list=lua.create_table()?;for (i,node) in installed.iter().enumerate(){list.raw_set(i+1,node.as_str())?;}t.set("installed_upgrades",list)?;}
            }
            Ok(Some(t))
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("npc_signal",lua.create_function(move |_,(id,signal):(u32,String)|{
            let mut c=c.borrow_mut();c.write()?;if !c.npcs.contains_key(&id){return Err(runtime("NPC not registered"));}
            c.story.queue_npc_signal(id,&signal).map_err(runtime)
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("story_npc_signal",lua.create_function(move |_,(story_id,signal):(u32,String)|{
            let mut c=c.borrow_mut();c.write()?;
            let id=c.story_npcs.get(&story_id).copied().filter(|id|c.npcs.contains_key(id)).ok_or_else(||runtime("unresolved story NPC"))?;
            c.story.queue_npc_signal(id,&signal).map_err(runtime)
        }).map_err(err)?).map_err(err)?;
        let c=context.clone();api.set("set_task_state",lua.create_function(move |_,(id,status):(String,String)|{
            let mut c=c.borrow_mut();c.write()?;if !c.tasks.contains(&id){return Err(runtime("unresolved task"));}
            let state=match status.as_str(){"active"=>TaskState::Active,"completed"=>TaskState::Completed,"failed"=>TaskState::Failed,_=>return Err(runtime("invalid task state"))};
            if state!=TaskState::Active&&c.native_tasks.contains(&id){return Err(runtime("native-managed task must finish through authored conditions"));}
            c.story.set_task(&id,state).map_err(runtime)
        }).map_err(err)?).map_err(err)?;
        // Original packet lookup for the supported actor and NPC classes.
        // Generated simulation IDs remain accessible via xray.game_object.
        let level=lua.create_table().map_err(err)?;
        let c=context.clone();level.set("object_by_id",lua.create_function(move |lua,id:u32|{
            let Some(key)=c.borrow().packet_key(id,true)else{return Ok(None);};
            Ok(Some(lua.create_userdata(GameObject{key,context:c.clone()})?))
        }).map_err(err)?).map_err(err)?;
        lua.globals().set("level",level).map_err(err)?;
        lua.globals().set("xray",api).map_err(err)?;
        let db=lua.create_table().map_err(err)?;
        db.set("actor",lua.create_userdata(GameObject{key:ObjectKey::Actor,context:context.clone()}).map_err(err)?).map_err(err)?;
        lua.globals().set("db",db).map_err(err)?;
        let c=context.clone();lua.globals().set("alife",lua.create_function(move |lua,()|lua.create_userdata(AlifeView(c.clone()))).map_err(err)?).map_err(err)?;
        lua.load("function has_alife_info(k) return xray.has_info(k) end; function dont_has_alife_info(k) return not xray.has_info(k) end; function give_info_portion(k) xray.give_info(k) end; function disable_info_portion(k) xray.disable_info(k) end").exec().map_err(err)?;
        Ok(Self{lua,context,steps,modules:Default::default(),failed:false,binders:Default::default(),inventory_counts,inventory_owners,inventory_status})
    }
    // Release native registry roots immediately on a callback error. Do not
    // invoke any further user code while tearing down a failed VM.
    fn disable(&mut self){
        self.failed=true;
        self.binders=Default::default();
        {let mut c=self.context.borrow_mut();c.writable=false;c.binding_target=None;c.pending_binder=None;}
        self.lua.expire_registry_values();
    }
    fn prepare(&self,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],writable:bool)->Result<(),String>{
        if self.failed{return Err("Lua session disabled after callback failure".into());}
        if feet.iter().any(|v|!v.is_finite()){return Err("invalid actor position".into());}
        *self.context.borrow_mut()=Context::new(story,campaign,npcs,feet,writable);self.steps.set(0);Ok(())
    }
    fn function(&self,path:&str)->Result<Function<'_>,String>{
        let (module,fun)=callback(path).ok_or("invalid callback name")?;
        if !self.modules.borrow().loaded(module){return Err("module not loaded".into());}
        let table:Table=self.lua.globals().raw_get(module).map_err(err)?;
        table.raw_get::<_,Function>(fun).map_err(err)
    }
    /// Module initialization is read-only with respect to game story state.
    pub fn load_program(&mut self,program:&Program,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<(),String>{
        program.validate()?;self.prepare(story,campaign,npcs,feet,false)?;
        if self.modules.borrow().initialized(){return Err("program already initialized".into());}
        self.modules=Rc::new(RefCell::new(modules::Modules::from_program(program)));
        let result=(||->Result<(),String>{
            modules::install(&self.lua,&self.modules).map_err(err)?;
            for source in &program.modules{
                self.steps.set(0);
                modules::load(&self.lua,&self.modules,&source.name).map_err(err)?;
            }
            Ok(())
        })();
        if result.is_err(){self.disable();}
        result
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
        if result.is_err(){self.disable();}result
    }
    pub fn update(&mut self,path:&str,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],dt:f32)->Result<(),String>{
        if !dt.is_finite()||dt<=0.||dt>0.5{return Err("invalid Lua update delta".into());}
        self.prepare(story,campaign,npcs,feet,true)?;
        let result=self.function(path).and_then(|f|f.call::<_,()>(dt).map_err(err));
        self.context.borrow_mut().writable=false;
        if result.is_ok(){*story=self.context.borrow().story.clone();}else{self.disable();}result
    }
    /// Explicit event adapter, not an original NPC binder. Uses the latest
    /// native context and commits only successful callbacks.
    pub fn npc_event(&mut self,path:&str,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],id:u32,event:&str)->Result<(),String>{
        if !matches!(event,"registered"|"unregistered"|"online"|"offline"|"job_arrived"|"scheme_changed"){return Err("unknown NPC event".into());}
        self.prepare(story,campaign,npcs,feet,true)?;
        let result=self.function(path).and_then(|f|f.call::<_,()>((id,event)).map_err(err));
        self.context.borrow_mut().writable=false;
        if result.is_ok(){*story=self.context.borrow().story.clone();}else{self.disable();}result
    }
    /// Explicit authored NPC factories. The original C++ class/packet
    /// bindings are not emulated; unsupported callbacks disable this VM.
    pub fn set_inventory_snapshot(&self,inventory:&xray_game::inventory::Inventory){
        let mut counts=self.inventory_counts.borrow_mut();counts.clear();
        let mut owners=self.inventory_owners.borrow_mut();owners.0=inventory.actor_object();owners.1.clear();
        let mut status=self.inventory_status.borrow_mut();status.clear();
        for item in inventory.items(){
            let id=xray_game::objects::Catalog::inventory_id(item.id).encoded();
            owners.1.insert(id,item.owner);
            let state=inventory.equipment_state(item.id);let uses=inventory.remaining_uses(item.id);
            let installed=inventory.installed_upgrades(item.id);
            if state.is_some()||uses.is_some()||!installed.is_empty(){status.insert(id,(state,uses,installed.to_vec()));}
            if item.owner==xray_game::inventory::Owner::Player{*counts.entry(item.section.clone()).or_default()+=1;}
        }
    }
    pub fn binder_tick(&mut self,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],dt:f32)->Result<(),String>{
        if !dt.is_finite()||dt<=0.{return Ok(());}
        if self.failed{return Err("Lua session disabled".into());}
        let mut binders=std::mem::take(&mut self.binders);
        let result=binders.tick(self,story,campaign,npcs,feet,dt.min(0.25));
        self.binders=binders;
        if result.is_err(){self.disable();}else{self.lua.expire_registry_values();}
        result
    }
    pub fn has_callback(&self,path:&str)->bool{!self.failed&&self.function(path).is_ok()}
    pub fn dialogue_predicate(&mut self,path:&str,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],speaker:u32)->Result<bool,String>{
        if !npcs.iter().any(|n|n.id==speaker&&n.online){return Err("dialogue speaker unavailable".into());}
        self.prepare(story,campaign,npcs,feet,false)?;
        let result=(||->Result<bool,String>{
            let a=self.lua.create_userdata(GameObject{key:ObjectKey::Actor,context:self.context.clone()}).map_err(err)?;
            let n=self.lua.create_userdata(GameObject{key:ObjectKey::Npc(speaker),context:self.context.clone()}).map_err(err)?;
            match self.function(path)?.call::<_,Value>((a,n)).map_err(err)?{Value::Boolean(v)=>Ok(v),_=>Err("dialogue predicate must return boolean".into())}
        })();
        if result.is_err(){self.disable();}result
    }
    pub fn dialogue_action(&mut self,path:&str,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],speaker:u32)->Result<(),String>{
        if !npcs.iter().any(|n|n.id==speaker&&n.online){return Err("dialogue speaker unavailable".into());}
        self.prepare(story,campaign,npcs,feet,true)?;
        let result=(||->Result<(),String>{
            let a=self.lua.create_userdata(GameObject{key:ObjectKey::Actor,context:self.context.clone()}).map_err(err)?;
            let n=self.lua.create_userdata(GameObject{key:ObjectKey::Npc(speaker),context:self.context.clone()}).map_err(err)?;
            self.function(path)?.call::<_,()>((a,n)).map_err(err)
        })();
        self.context.borrow_mut().writable=false;
        if result.is_ok(){*story=self.context.borrow().story.clone();}else{self.disable();}result
    }
    /// Explicit Rust adapter contract for a selected status functor:
    /// task ID in, nil/active/complete/fail out. Not the complete retail
    /// task_manager.script calling convention. No native writes in this phase.
    pub fn task_status(&mut self,path:&str,id:&str,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<crate::campaign::tasks::StatusPoll,String>{
        use crate::campaign::tasks::StatusPoll;
        if !self.has_callback(path){return Ok(StatusPoll::Unavailable);}
        self.prepare(story,campaign,npcs,feet,false)?;
        let result=(||->Result<StatusPoll,String>{
            match self.function(path)?.call::<_,Value>(id).map_err(err)?{
                Value::Nil=>Ok(StatusPoll::Pending),
                Value::String(s)=>match s.to_str().map_err(err)?{
                    "active"|"pending"=>Ok(StatusPoll::Pending),"complete"|"completed"=>Ok(StatusPoll::Complete),"fail"|"failed"=>Ok(StatusPoll::Fail),
                    _=>Err("unsupported task status result".into()),
                },
                _=>Err("status functor must return nil or a supported status string".into()),
            }
        })();
        if result.is_err(){self.disable();}
        result
    }
    /// Predicate bridge for supported no-argument functions. Native story
    /// mutation is forbidden; Lua-side local mutations are not rolled back.
    pub fn predicate(&mut self,path:&str,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<bool,String>{
        self.prepare(story,campaign,npcs,feet,false)?;
        let result=(||->Result<bool,String>{match self.function(path)?.call::<_,Value>(()).map_err(err)?{
            Value::Boolean(v)=>Ok(v),_=>Err("predicate must return boolean".into())
        }})();
        if result.is_err(){self.disable();}result
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn program(code:&[u8])->Program{Program{modules:vec![Source{name:"intro".into(),bytes:code.to_vec()}],entry:"intro.start".into()}}
    #[test]fn persistent_aliases_and_marker_protection(){
        let p=program(b"function start() assert(db.actor:dont_has_info('ready')); db.actor:give_info_portion('ready'); assert(not db.actor:dont_has_info_portion('ready')) end; function tick(dt) db.actor:give_info_portion('xrr.task.init.a') end");
        let mut s=Story::default();let r=Runtime::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();v.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();assert!(s.has("ready"));
        assert!(v.update("intro.tick",&mut s,&r,&[],[0.;3],0.25).is_err());assert!(!s.has("xrr.task.init.a"));
    }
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
    #[test]fn canonical_record_lookup(){
        use xray_game::objects::{Catalog,SpawnRow,Class};
        let mut catalog=Catalog::from_rows([SpawnRow{index:2,packet_id:7,spawn_id:1,parent_packet:None,story_id:Some(42),section:"npc".into(),name:"named".into(),class:Class::Npc}]).unwrap();
        catalog.bind_npc(32,"npc",Some(2),None).unwrap();
        let p=program(b"function start() end; function allowed() local id=xray.object_id_for_npc(32); local o=xray.object_record(id); return id==2 and xray.object_id_for_packet(7)==id and xray.object_id_for_story(42)==id and o.section=='npc' and o.parent_status=='root' and xray.object_record(999)==nil end");
        let mut r=Runtime::default();r.objects=std::sync::Arc::new(catalog);let s=Story::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();assert!(v.predicate("intro.allowed",&s,&r,&[],[0.;3]).unwrap());
    }
    #[test]fn level_and_alife_lookup_contract(){
        let p=program(b"function start() end; function allowed() return level.object_by_id(7)~=nil and level.object_by_id(8)==nil and alife():object(8)~=nil and level.object_by_id(9)==nil end");
        let n=[Npc{id:7,section:"npc".into(),position:[0.;3],online:true,identity:None,scheme:None,state_age:None},Npc{id:8,section:"npc".into(),position:[0.;3],online:false,identity:None,scheme:None,state_age:None}];
        let r=Runtime::default();let s=Story::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&n,[0.;3]).unwrap();assert!(v.predicate("intro.allowed",&s,&r,&n,[0.;3]).unwrap());
    }
    #[test]fn ordered_modules_and_object_lookup(){
        let p=Program{modules:vec![Source{name:"helper".into(),bytes:b"return {ok=function() return true end}".to_vec()},Source{name:"intro".into(),bytes:b"function start() assert(helper.ok()); local o=xray.story_object(42); assert(o and o.name=='npc'); assert(xray.story_object(43)==nil); xray.give_task('first') end".to_vec()}],entry:"intro.start".into()};
        let mut s=Story::default();let mut r=Runtime::default();r.story_objects.insert(42,StoryObject{spawn_id:1,name:"npc".into(),section:"test".into()});r.tasks.insert("first".into(),crate::campaign::TaskMeta{title:"first".into(),description:String::new(),target:String::new()});
        let mut vm=SessionVm::new().unwrap();vm.load_program(&p,&s,&r,&[],[0.;3]).unwrap();vm.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();assert_eq!(s.task("first"),Some(TaskState::Active));
    }
    #[test]fn declared_info_and_story_signal(){
        let p=program(b"function start() assert(xray.info_declared('ready')); assert(not xray.has_info('ready')); xray.story_npc_signal(42,'arrived') end");
        let n=[Npc{id:7,section:"npc".into(),position:[0.;3],online:true,identity:None,scheme:None,state_age:None}];
        let mut r=Runtime::default();r.story_npcs.insert(42,7);std::sync::Arc::make_mut(&mut r.declared_info).insert("ready".into());let mut s=Story::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&n,[0.;3]).unwrap();v.initialize(&p,&mut s,&r,&n,[0.;3]).unwrap();assert_eq!(s.drain_npc_signals(),vec![(7,"arrived".into())]);assert!(!s.has("ready"));
    }
    #[test]fn story_npc_exact_link(){
        let p=program(b"function start() end; function allowed() local n=xray.story_npc(42); return n~=nil and n:id()==7 and xray.story_npc(7)==nil end");
        let n=[Npc{id:7,section:"npc".into(),position:[0.;3],online:true,identity:None,scheme:None,state_age:None}];
        let mut r=Runtime::default();r.story_npcs.insert(42,7);let s=Story::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&n,[0.;3]).unwrap();assert!(v.predicate("intro.allowed",&s,&r,&n,[0.;3]).unwrap());
    }
    #[test]fn npc_metadata_read_only(){
        let p=program(b"function start() end; function allowed(a,n) return n:character_name()=='name_key' and n:character_rank()==100 and n:character_community()=='stalker' and n:active_scheme()=='remark@wait' and n:scheme_age()==2 end");
        let n=[Npc{id:7,section:"npc".into(),position:[0.;3],online:true,identity:Some(xray_alife::character::Identity{name_key:Some("name_key".into()),rank:Some(100),community:Some("stalker".into()),..Default::default()}),scheme:Some("remark@wait".into()),state_age:Some(2.)}];
        let r=Runtime::default();let s=Story::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&n,[0.;3]).unwrap();assert!(v.dialogue_predicate("intro.allowed",&s,&r,&n,[0.;3],7).unwrap());
    }
    #[test]fn invalid_program(){let mut p=program(b"");p.modules.push(p.modules[0].clone());assert!(p.validate().is_err());}
}

// Narrow literal require discovery. No arbitrary host module access.
pub fn literal_dependencies(b:&[u8])->Vec<String>{
    // Scan ASCII identifiers directly: Cyrillic comments in retail scripts
    // are not necessarily UTF-8. Skip quoted and Lua long-bracket literals.
    fn long_end(b:&[u8],i:usize)->Option<usize>{
        if b.get(i)!=Some(&b'['){return None;}
        let mut j=i+1;while b.get(j)==Some(&b'='){j+=1;}
        if b.get(j)!=Some(&b'['){return None;}
        let eq=j-i-1;j+=1;
        while j<b.len(){
            if b[j]==b']'&&b.get(j+1..j+1+eq).is_some_and(|s|s.iter().all(|v|*v==b'='))&&b.get(j+1+eq)==Some(&b']'){return Some(j+eq+2);}
            j+=1;
        }Some(b.len())
    }
    let mut i=0;let mut out=Vec::new();
    while i<b.len(){
        if b[i..].starts_with(b"--"){
            if let Some(end)=long_end(b,i+2){i=end;}else{while i<b.len()&&b[i]!=b'\n'{i+=1;}}
            continue;
        }
        if let Some(end)=long_end(b,i){i=end;continue;}
        if b[i]==b'\''||b[i]==b'"'{let q=b[i];i+=1;while i<b.len(){let c=b[i];i+=1;if c==q{break;}if c==b'\\'{i=(i+1).min(b.len());}}continue;}
        if b[i].is_ascii_alphabetic()||b[i]==b'_'{
            let start=i;i+=1;while i<b.len()&&(b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}
            if &b[start..i]!=b"require"||start>0&&matches!(b[start-1],b'.'|b':'|b'0'..=b'9'){continue;}
            let mut j=i;while j<b.len()&&b[j].is_ascii_whitespace(){j+=1;}
            let paren=b.get(j)==Some(&b'(');if paren{j+=1;while j<b.len()&&b[j].is_ascii_whitespace(){j+=1;}}
            let Some(&q)=b.get(j)else{continue;};if q!=b'\''&&q!=b'"'{continue;}j+=1;let begin=j;
            while j<b.len()&&b[j]!=q&&b[j]!=b'\\'{j+=1;}
            if b.get(j)!=Some(&q){continue;}
            let Ok(id)=std::str::from_utf8(&b[begin..j])else{continue;};j+=1;while j<b.len()&&b[j].is_ascii_whitespace(){j+=1;}
            if paren&&b.get(j)!=Some(&b')'){continue;}
            if name(id)&&!out.iter().any(|v|v==id){out.push(id.to_owned());}
            continue;
        }i+=1;
    }out
}
#[cfg(test)]
mod integration_tests{
    use super::*;
    fn program(code:&[u8])->Program{Program{modules:vec![Source{name:"intro".into(),bytes:code.to_vec()}],entry:"intro.start".into()}}
    #[test]fn dependencies_survive_legacy_encoding_and_long_comments(){
        assert_eq!(literal_dependencies(b"--\xff\n--[=[ require('fake') ]=]\nlocal s=[[require('bad')]]; require('real')"),vec!["real"]);
    }
    #[test]fn literal_requires(){assert_eq!(literal_dependencies(b"-- require('fake')\nlocal x=require('one'); require \"two\"; local s=\"require('bad')\""),vec!["one","two"]);}
    #[test]fn lua_object_record_reports_live_owner_without_rewriting_origin(){
        use xray_game::{objects::{Catalog,SpawnRow,Class},inventory::{Inventory,ItemDef,Owner}};
        let mut catalog=Catalog::from_rows([SpawnRow{index:9,packet_id:42,spawn_id:7,parent_packet:None,story_id:None,section:"actor".into(),name:"player".into(),class:Class::Actor}]).unwrap();
        let mut inventory=Inventory::new(1000,0).unwrap();inventory.set_actor_object(9);
        inventory.define(ItemDef{section:"food".into(),name:"food".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        let id=inventory.insert_supply("food",Owner::Player,[0.;3]).unwrap();catalog.register_supplies(&inventory).unwrap();
        let key=Catalog::inventory_id(id).encoded();
        let source=format!("function start() end; function allowed() local o=xray.object_record({key}); return o.authored_parent==9 and o.runtime_parent_status=='root' and o.runtime_parent==nil end");
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:source.into_bytes()}],entry:"intro.start".into()};
        let mut r=Runtime::default();r.objects=std::sync::Arc::new(catalog);
        let s=Story::default();let mut v=SessionVm::new().unwrap();v.set_inventory_snapshot(&inventory);v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();
        assert!(!v.predicate("intro.allowed",&s,&r,&[],[0.;3]).unwrap());
        inventory.drop_item(id,[0.;3]).unwrap();v.set_inventory_snapshot(&inventory);
        assert!(v.predicate("intro.allowed",&s,&r,&[],[0.;3]).unwrap());
    }
    #[test]fn object_record_exposes_current_equipment_and_consumable_state(){
        use xray_game::{objects::{Catalog,SpawnRow,Class},inventory::{Inventory,ItemDef,Owner,Vitals,maintenance::MaintenanceProfile,profile::{Profile,UseEffect}}};
        let mut catalog=Catalog::from_rows([SpawnRow{index:9,packet_id:42,spawn_id:7,parent_packet:None,story_id:None,section:"actor".into(),name:"player".into(),class:Class::Actor}]).unwrap();
        let mut inventory=Inventory::new(1000,0).unwrap();inventory.set_actor_object(9);
        inventory.define(ItemDef{section:"gear".into(),name:"gear".into(),grams:1,price:None,slots:vec![1],visual:None}).unwrap();
        inventory.set_maintenance("gear",MaintenanceProfile::default()).unwrap();
        inventory.define(ItemDef{section:"supply".into(),name:"supply".into(),grams:1,price:None,slots:vec![],visual:None}).unwrap();
        inventory.set_profile("supply",Profile{effect:Some(UseEffect{health:0.1,..Default::default()}),..Default::default()});
        inventory.set_consumable_portions("supply",2).unwrap();
        let gear=inventory.insert_supply("gear",Owner::Player,[0.;3]).unwrap();let supply=inventory.insert_supply("supply",Owner::Player,[0.;3]).unwrap();catalog.register_supplies(&inventory).unwrap();
        let gear_key=Catalog::inventory_id(gear).encoded();let supply_key=Catalog::inventory_id(supply).encoded();
        let source=format!("function start() end; function allowed() local g=xray.object_record({gear_key}); local s=xray.object_record({supply_key}); return g.condition==0.5 and g.legacy_reinforcement==0 and g.reinforcement==nil and s.remaining_uses==1 end");
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:source.into_bytes()}],entry:"intro.start".into()};
        let mut r=Runtime::default();r.objects=std::sync::Arc::new(catalog);let story=Story::default();
        let mut vm=SessionVm::new().unwrap();vm.set_inventory_snapshot(&inventory);vm.load_program(&p,&story,&r,&[],[0.;3]).unwrap();
        assert!(!vm.predicate("intro.allowed",&story,&r,&[],[0.;3]).unwrap());
        inventory.apply_wear(gear,5000).unwrap();let mut v=Vitals::default();v.set_health(0.2).unwrap();inventory.use_item(supply,&mut v).unwrap();vm.set_inventory_snapshot(&inventory);
        assert!(vm.predicate("intro.allowed",&story,&r,&[],[0.;3]).unwrap());
    }
    #[test]fn actor_handle_uses_authored_packet_and_canonical_id(){
        use xray_game::objects::{Catalog,SpawnRow,Class};
        let mut r=Runtime::default();
        r.objects=std::sync::Arc::new(Catalog::from_rows([SpawnRow{index:9,packet_id:42,spawn_id:7,parent_packet:None,story_id:None,section:"actor".into(),name:"player".into(),class:Class::Actor}]).unwrap());
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:b"function start() assert(db.actor:id()==42); assert(db.actor:canonical_id()==9); assert(db.actor:section()=='actor') end".to_vec()}],entry:"intro.start".into()};
        let mut s=Story::default();let mut v=SessionVm::new().unwrap();v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();v.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();
    }
    #[test]fn object_methods_and_update(){
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:b"function start() end; function tick(dt) assert(dt>0); local p=db.actor:position(); assert(p.x==7); local o=alife():story_object(5); assert(o:section()=='test'); db.actor:give_info_portion('tick') end".to_vec()}],entry:"intro.start".into()};
        let mut r=Runtime::default();r.story_objects.insert(5,StoryObject{spawn_id:2,name:"test".into(),section:"test".into()});
        let mut s=Story::default();let mut v=SessionVm::new().unwrap();v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();v.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();
        v.update("intro.tick",&mut s,&r,&[],[7.,0.,0.],0.25).unwrap();assert!(s.has("tick"));
    }
    #[test]fn update_rolls_back(){
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:b"function start() end; function tick(dt) db.actor:give_info_portion('bad'); error('failed') end".to_vec()}],entry:"intro.start".into()};
        let r=Runtime::default();let mut s=Story::default();let mut v=SessionVm::new().unwrap();v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();
        assert!(v.update("intro.tick",&mut s,&r,&[],[0.;3],0.25).is_err());assert!(!s.has("bad"));
    }
    #[test]fn namespace_dependencies_load_before_declared_order(){
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:b"local a=helper; local b=require('helper'); assert(a==b); function start() assert(a.ok); xray.give_info('ready') end".to_vec()},Source{name:"helper".into(),bytes:b"return {ok=true}".to_vec()}],entry:"intro.start".into()};
        let mut s=Story::default();let r=Runtime::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();v.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();assert!(s.has("ready"));
    }
    #[test]fn cyclic_namespaces_and_unselected_require_fail(){
        for helper in [b"local a=intro; return {}".as_slice(),b"require('not_selected'); return {}".as_slice()]{
            let p=Program{modules:vec![Source{name:"intro".into(),bytes:b"local h=helper; function start() end".to_vec()},Source{name:"helper".into(),bytes:helper.to_vec()}],entry:"intro.start".into()};
            let mut v=SessionVm::new().unwrap();assert!(v.load_program(&p,&Story::default(),&Runtime::default(),&[],[0.;3]).is_err());assert!(v.failed);
        }
    }
    #[test]fn retail_packet_lookup_distinguishes_online_from_offline(){
        use xray_game::objects::{Catalog,SpawnRow,Class};
        let row=|index,packet_id,class|SpawnRow{index,packet_id,spawn_id:0,parent_packet:None,story_id:None,section:"npc".into(),name:"npc".into(),class};
        let mut c=Catalog::from_rows([row(0,42,Class::Actor),row(1,43,Class::Npc),row(2,44,Class::Npc)]).unwrap();
        c.bind_npc(16,"npc",Some(1),None).unwrap();c.bind_npc(32,"npc",Some(2),None).unwrap();
        let npc=|id,online|Npc{id,section:"npc".into(),position:[0.;3],online,identity:None,scheme:None,state_age:None};
        let npcs=[npc(16,true),npc(32,false)];let mut r=Runtime::default();r.objects=std::sync::Arc::new(c);
        let p=program(b"function start() end; function allowed() return level.object_by_id(42):canonical_id()==0 and level.object_by_id(43):server_id()==43 and level.object_by_id(44)==nil and alife():object(44):canonical_id()==2 and level.object_by_id(16)==nil end");
        let s=Story::default();let mut v=SessionVm::new().unwrap();v.load_program(&p,&s,&r,&npcs,[0.;3]).unwrap();assert!(v.predicate("intro.allowed",&s,&r,&npcs,[0.;3]).unwrap());
    }
    #[test]fn task_status_bridge_is_read_only(){
        use crate::campaign::tasks::StatusPoll;
        let p=program(b"function start() end; function status(id) assert(id=='first'); if xray.has_info('ready') then return 'complete' end end; function bad(id) xray.give_info('bad'); return 'fail' end");
        let mut s=Story::default();let r=Runtime::default();let mut v=SessionVm::new().unwrap();v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();
        assert_eq!(v.task_status("intro.status","first",&s,&r,&[],[0.;3]).unwrap(),StatusPoll::Pending);
        s.set_info("ready",true).unwrap();assert_eq!(v.task_status("intro.status","first",&s,&r,&[],[0.;3]).unwrap(),StatusPoll::Complete);
        assert!(v.task_status("intro.bad","first",&s,&r,&[],[0.;3]).is_err());assert!(!s.has("bad"));
    }
    #[test]fn require_selected_dependency(){
        let p=Program{modules:vec![Source{name:"helper".into(),bytes:b"return {ok=true}".to_vec()},Source{name:"intro".into(),bytes:b"local h=require('helper'); function start() assert(h.ok); db.actor:give_info_portion('ready') end".to_vec()}],entry:"intro.start".into()};
        let mut s=Story::default();let r=Runtime::default();let mut v=SessionVm::new().unwrap();v.load_program(&p,&s,&r,&[],[0.;3]).unwrap();v.initialize(&p,&mut s,&r,&[],[0.;3]).unwrap();assert!(s.has("ready"));
    }
}

#[cfg(test)]
mod dialog_callback_tests{
    use super::*;
    #[test]fn speaker_predicate_and_action(){
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:b"function start() end; function allowed(a,n) return n:id()==7 end; function act(a,n) a:give_info_portion('talked') end".to_vec()}],entry:"intro.start".into()};
        let r=Runtime::default();let mut s=Story::default();let mut v=SessionVm::new().unwrap();let n=[Npc{id:7,section:"npc".into(),position:[0.;3],online:true,identity:None,scheme:None,state_age:None}];
        v.load_program(&p,&s,&r,&n,[0.;3]).unwrap();assert!(v.dialogue_predicate("intro.allowed",&s,&r,&n,[0.;3],7).unwrap());
        v.dialogue_action("intro.act",&mut s,&r,&n,[0.;3],7).unwrap();assert!(s.has("talked"));
    }
}

#[cfg(test)]
mod registry_tests{
    use super::*;
    #[test]fn offline_handle_and_signal_transaction(){
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:b"local handle; function start() handle=alife():object(7); assert(handle:registered() and not handle:online()); xray.npc_signal(7,'ready') end; function missing() return not handle:registered() end; function bad(dt) xray.npc_signal(7,'bad'); error('rollback') end".to_vec()}],entry:"intro.start".into()};
        let n=[Npc{id:7,section:"npc".into(),position:[0.;3],online:false,identity:None,scheme:None,state_age:None}];let r=Runtime::default();let mut s=Story::default();let mut v=SessionVm::new().unwrap();
        v.load_program(&p,&s,&r,&n,[0.;3]).unwrap();v.initialize(&p,&mut s,&r,&n,[0.;3]).unwrap();
        assert_eq!(s.drain_npc_signals(),vec![(7,"ready".into())]);
        assert!(v.predicate("intro.missing",&s,&r,&[],[0.;3]).unwrap());
        assert!(v.update("intro.bad",&mut s,&r,&n,[0.;3],0.25).is_err());assert!(s.drain_npc_signals().is_empty());
    }
}
