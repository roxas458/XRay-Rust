//! Explicit, trusted-source preview. Not a security sandbox or a full X-Ray API.
use std::{cell::{Cell,RefCell},rc::Rc};
use mlua::{Lua,LuaOptions,StdLib,HookTriggers,ChunkMode,Error,Value};
use crate::{Story,TaskState};

const SOURCE_LIMIT:usize=2*1024*1024;
fn runtime(e:impl ToString)->Error{Error::RuntimeError(e.to_string())}
fn err(e:impl ToString)->String{e.to_string()}
fn text_only(bytes:&[u8])->Result<(),String>{
    if bytes.len()>SOURCE_LIMIT||bytes.starts_with(b"\x1b")||bytes.contains(&0){return Err("script must be bounded Lua source, not bytecode".into());}Ok(())
}
#[derive(Clone,Debug)]
pub struct Npc{pub id:u32,pub section:String,pub position:[f32;3],pub online:bool,pub identity:Option<xray_alife::character::Identity>,pub scheme:Option<String>,pub state_age:Option<f32>}
pub fn snapshot(sim:&xray_alife::Simulation)->Vec<Npc>{snapshot_for_npc(sim,None)}
/// Service callbacks prioritize their actual provider within the existing
/// snapshot budget; unrelated NPCs cannot crowd it out of the context.
pub fn snapshot_for_npc(sim:&xray_alife::Simulation,priority:Option<u32>)->Vec<Npc>{
    let selected=priority.and_then(|id|sim.agents.iter().find(|a|a.seed.id==id));
    selected.into_iter().chain(sim.agents.iter().filter(|a|Some(a.seed.id)!=priority)).take(128)
        .map(|a|Npc{id:a.seed.id,section:a.seed.section.clone(),position:a.position,online:a.online,identity:sim.characters.get(&a.seed.id).cloned(),scheme:sim.active_scheme(a.seed.id).map(str::to_owned),state_age:sim.state_age(a.seed.id)}).collect()
}
pub fn vm()->Result<Lua,String>{
    let lua=Lua::new_with(StdLib::TABLE|StdLib::STRING|StdLib::MATH|StdLib::JIT,LuaOptions::default()).map_err(err)?;
    // Turn JIT off before installing the interpreter instruction hook.
    lua.load("jit.off(); jit.flush()").exec().map_err(err)?;
    for name in ["jit","ffi","package","require","io","os","debug","coroutine","dofile","loadfile","load","loadstring","getfenv","setfenv","pcall","xpcall","collectgarbage","print"]{
        lua.globals().set(name,Value::Nil).map_err(err)?;
    }
    lua.set_memory_limit(32*1024*1024).map_err(err)?;
    Ok(lua)
}
pub fn compile(name:&str,bytes:&[u8])->Result<(),String>{
    text_only(bytes)?;
    let lua=vm()?;
    lua.load(bytes).set_name(name).set_mode(ChunkMode::Text).into_function().map_err(err)?;
    Ok(())
}
/// Execute an explicitly requested trusted script in a fresh VM. Script writes to
/// story state are committed only when execution returns successfully.
pub fn execute(name:&str,bytes:&[u8],story:&mut Story,npcs:&[Npc])->Result<(),String>{
    execute_with_inventory(name,bytes,story,npcs,None)
}
pub fn execute_with_inventory(name:&str,bytes:&[u8],story:&mut Story,npcs:&[Npc],inventory:Option<&xray_game::inventory::Inventory>)->Result<(),String>{
    execute_context(name,bytes,story,npcs,inventory,None)
}
/// Explicit trusted-source execution with a snapshot of the current campaign.
/// No script is automatically run and no unknown module is emulated.
pub fn execute_campaign(name:&str,bytes:&[u8],story:&mut Story,npcs:&[Npc],inventory:Option<&xray_game::inventory::Inventory>,campaign:&crate::campaign::Runtime)->Result<(),String>{
    execute_context(name,bytes,story,npcs,inventory,Some(campaign))
}
fn execute_context(name:&str,bytes:&[u8],story:&mut Story,npcs:&[Npc],inventory:Option<&xray_game::inventory::Inventory>,campaign:Option<&crate::campaign::Runtime>)->Result<(),String>{
    text_only(bytes)?;
    let lua=vm()?;
    let state=Rc::new(RefCell::new(story.clone()));
    let steps=Rc::new(Cell::new(0u32));
    let ticks=steps.clone();
    lua.set_hook(HookTriggers::new().every_nth_instruction(1000),move |_,_|{
        ticks.set(ticks.get().saturating_add(1));
        if ticks.get()>1000{Err(runtime("instruction budget exceeded"))}else{Ok(())}
    });
    let api=lua.create_table().map_err(err)?;
    let s=state.clone();api.set("has_info",lua.create_function(move |_,key:String|Ok(s.borrow().has(&key))).map_err(err)?).map_err(err)?;
    let s=state.clone();api.set("give_info",lua.create_function(move |_,key:String|s.borrow_mut().set_script_info(&key,true).map_err(runtime)).map_err(err)?).map_err(err)?;
    let s=state.clone();api.set("disable_info",lua.create_function(move |_,key:String|s.borrow_mut().set_script_info(&key,false).map_err(runtime)).map_err(err)?).map_err(err)?;
    let s=state.clone();api.set("signal",lua.create_function(move |_,key:String|s.borrow_mut().signal(&key).map_err(runtime)).map_err(err)?).map_err(err)?;
    let declared=campaign.map(|c|c.tasks.keys().cloned().collect::<std::collections::BTreeSet<_>>());
    let managed=campaign.map(|c|c.task_plans.keys().cloned().collect::<std::collections::BTreeSet<_>>());
    let s=state.clone();api.set("set_task",lua.create_function(move |_,(key,status):(String,String)|{
        let status=match status.as_str(){"active"=>TaskState::Active,"completed"=>TaskState::Completed,"failed"=>TaskState::Failed,_=>return Err(runtime("unknown task status"))};
        if declared.as_ref().is_some_and(|ids|!ids.contains(&key)){return Err(runtime("unresolved task"));}
        if status!=TaskState::Active&&managed.as_ref().is_some_and(|ids|ids.contains(&key)){return Err(runtime("native-managed task must finish through authored conditions"));}
        s.borrow_mut().set_task(&key,status).map_err(runtime)
    }).map_err(err)?).map_err(err)?;
    let s=state.clone();api.set("task_state",lua.create_function(move |_,key:String|Ok(s.borrow().task(&key).map(|v|match v{TaskState::Active=>"active",TaskState::Completed=>"completed",TaskState::Failed=>"failed"}))).map_err(err)?).map_err(err)?;
    if let Some(campaign)=campaign{
        let ids=campaign.tasks.keys().cloned().collect::<std::collections::BTreeSet<_>>();
        let s=state.clone();api.set("give_task",lua.create_function(move |_,key:String|{
            if !ids.contains(&key){return Err(runtime("unresolved task"));}
            let mut s=s.borrow_mut();if s.task(&key).is_none(){s.set_task(&key,TaskState::Active).map_err(runtime)?;}Ok(())
        }).map_err(err)?).map_err(err)?;
        let zones=campaign.zones.keys().filter_map(|name|campaign.zone_status(name).map(|inside|(name.clone(),inside))).collect::<std::collections::BTreeMap<_,_>>();
        api.set("actor_in_zone",lua.create_function(move |_,name:String|zones.get(&name).copied().ok_or_else(||runtime("unknown or unsampled zone"))).map_err(err)?).map_err(err)?;
    }
    let rows=lua.create_table().map_err(err)?;
    for (i,n) in npcs.iter().take(128).enumerate(){
        let t=lua.create_table().map_err(err)?;
        t.set("id",n.id).map_err(err)?;t.set("section",n.section.as_str()).map_err(err)?;t.set("online",n.online).map_err(err)?;
        t.set("x",n.position[0]).map_err(err)?;t.set("y",n.position[1]).map_err(err)?;t.set("z",n.position[2]).map_err(err)?;
        rows.set(i+1,t).map_err(err)?;
    }
    api.set("npcs",rows).map_err(err)?;
    if let Some(inventory)=inventory{
        use xray_game::inventory::Owner;
        let mut counts=std::collections::BTreeMap::<String,u32>::new();
        for i in inventory.items().filter(|i|i.owner==Owner::Player){*counts.entry(i.section.clone()).or_default()+=1;}
        let counts=Rc::new(counts);
        api.set("item_count",lua.create_function(move |_,key:String|Ok(counts.get(&key).copied().unwrap_or(0))).map_err(err)?).map_err(err)?;
        api.set("inventory_weight",inventory.mass(Owner::Player) as f64/1000.).map_err(err)?;
        api.set("money",inventory.money()).map_err(err)?;
    }
    lua.globals().set("xray",api).map_err(err)?;
    // Small actor-like compatibility surface. This is not a game object binding.
    lua.load("db = {actor = {has_info = function(self,k) return xray.has_info(k) end, give_info_portion = function(self,k) xray.give_info(k) end, disable_info_portion = function(self,k) xray.disable_info(k) end}}").exec().map_err(err)?;
    // Common X-Ray information aliases. Unknown engine API stays unresolved.
    lua.load("function has_alife_info(k) return xray.has_info(k) end; function dont_has_alife_info(k) return not xray.has_info(k) end; db.actor.has_info_portion = db.actor.has_info; db.actor.dont_has_info = function(self,k) return not xray.has_info(k) end; function give_info_portion(k) xray.give_info(k) end; function disable_info_portion(k) xray.disable_info(k) end").exec().map_err(err)?;
    lua.load(bytes).set_name(name).set_mode(ChunkMode::Text).exec().map_err(|e|format!("{name}: {e}"))?;
    *story=state.borrow().clone();Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn compile_only(){compile("demo",b"function test() return 1 end").unwrap();assert!(compile("bad",b"function (").is_err());}
    #[test]fn story_binding(){let mut s=Story::default();execute("demo",b"db.actor:give_info_portion('intro'); xray.set_task('t','active')",&mut s,&[]).unwrap();assert!(s.has("intro"));assert_eq!(s.task("t"),Some(TaskState::Active));}
    #[test]fn legacy_script_cannot_forge_native_markers(){
        let mut s=Story::default();
        assert!(execute("demo",b"xray.give_info('ready'); xray.give_info('xrr.task.init.a')",&mut s,&[]).is_err());
        assert!(!s.has("ready"));assert!(!s.has("xrr.task.init.a"));
    }
    #[test]fn failed_script_rolls_back(){let mut s=Story::default();assert!(execute("demo",b"xray.give_info('x'); error('fail')",&mut s,&[]).is_err());assert!(!s.has("x"));}
    #[test]fn host_libraries_removed(){let mut s=Story::default();execute("demo",b"assert(io==nil and os==nil and require==nil and jit==nil)",&mut s,&[]).unwrap();}
    #[test]fn instruction_limit(){let mut s=Story::default();assert!(execute("loop",b"while true do end",&mut s,&[]).is_err());}
    #[test]fn no_bytecode(){assert!(compile("bytecode",b"\x1bLua").is_err());}
}

#[cfg(test)]
mod compatibility_tests{
    use super::*;
    #[test]fn info_aliases(){let mut s=Story::default();execute("compat",b"assert(dont_has_alife_info('a')); db.actor:give_info_portion('a'); assert(has_alife_info('a') and db.actor:has_info_portion('a'))",&mut s,&[]).unwrap();}
}

#[cfg(test)]
mod campaign_api_tests{
    use super::*;
    #[test]fn unknown_task_write_rolls_back(){
        let r=crate::campaign::Runtime::default();let mut s=Story::default();
        assert!(execute_campaign("quest",b"xray.give_info('temp'); xray.set_task('missing','active')",&mut s,&[],None,&r).is_err());assert!(!s.has("temp"));
    }
    #[test]fn authored_task_and_zone_snapshot(){
        use crate::campaign::{Runtime,TaskMeta,Zone,Volume};
        let mut r=Runtime::default();r.tasks.insert("intro".into(),TaskMeta{title:"test".into(),description:String::new(),target:String::new()});
        r.zones.insert("start".into(),Zone{volumes:vec![Volume::Sphere{center:[0.;3],radius:2.}]});
        let mut s=Story::default();r.sample_actor(&mut s,[0.;3]).unwrap();
        execute_campaign("test",b"assert(xray.actor_in_zone('start')); xray.give_task('intro'); assert(xray.task_state('intro')=='active')",&mut s,&[],None,&r).unwrap();
        assert_eq!(s.task("intro"),Some(TaskState::Active));
        assert!(execute_campaign("test",b"xray.give_info('temporary'); xray.give_task('unknown')",&mut s,&[],None,&r).is_err());assert!(!s.has("temporary"));
    }
}

/// Persistent trusted campaign VM; separate from the one-shot diagnostic API.
pub mod persistent;
