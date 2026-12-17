//! Selected mounted namespaces, with recursive dependency loading and
//! cycle detection. Never read a host file or load a module outside Program.
use super::*;
#[derive(Default)]
pub(super) struct Modules{
    sources:BTreeMap<String,Rc<Vec<u8>>>,
    loading:BTreeSet<String>,
    loaded:BTreeSet<String>,
}
impl Modules{
    pub fn from_program(program:&Program)->Self{
        Self{sources:program.modules.iter().map(|s|(s.name.clone(),Rc::new(s.bytes.clone()))).collect(),..Default::default()}
    }
    pub fn initialized(&self)->bool{!self.sources.is_empty()}
    pub fn loaded(&self,id:&str)->bool{self.loaded.contains(id)}
}
pub(super) fn load<'lua>(lua:&'lua Lua,state:&Rc<RefCell<Modules>>,id:&str)->mlua::Result<Table<'lua>>{
    if state.borrow().loaded(id){
        return lua.globals().raw_get(id);
    }
    let bytes={
        let mut s=state.borrow_mut();
        let data=s.sources.get(id).cloned().ok_or_else(||runtime(format!("unselected module {id}")))?;
        if !s.loading.insert(id.to_owned()){return Err(runtime(format!("recursive module initialization: {id}")));}
        data
    };
    let result=(||->mlua::Result<Table<'lua>>{
        let env=lua.create_table()?;let mt=lua.create_table()?;
        mt.set("__index",lua.globals())?;env.set_metatable(Some(mt));
        let value=lua.load(bytes.as_slice()).set_name(id).set_mode(ChunkMode::Text).set_environment(env.clone()).eval::<Value>()?;
        let table=match value{Value::Nil=>env,Value::Table(t)=>t,_=>return Err(runtime("module must return a table or no value"))};
        lua.globals().raw_set(id,table.clone())?;
        Ok(table)
    })();
    let mut s=state.borrow_mut();s.loading.remove(id);if result.is_ok(){
        s.loaded.insert(id.to_owned());
        // Keep the selected namespace but release the VM's duplicate source bytes.
        if let Some(source)=s.sources.get_mut(id){*source=Rc::new(Vec::new());}
    }
    result
}
/// Lua 5.1 namespace lookup can request a selected module before its declared
/// position in Program. All selected sources are initialized during the
/// read-only startup phase, with the same instruction budget for nested loads.
pub(super) fn install(lua:&Lua,state:&Rc<RefCell<Modules>>)->mlua::Result<()>{
    let globals=lua.globals();
    for id in state.borrow().sources.keys(){
        if !matches!(globals.raw_get::<_,Value>(id.as_str())?,Value::Nil){return Err(runtime(format!("module shadows existing global: {id}")));}
    }
    let selected=state.clone();
    let mt=lua.create_table()?;
    mt.set("__index",lua.create_function(move |lua,(_,key):(Table,Value)|{
        let Value::String(key)=key else{return Ok(Value::Nil);};
        let Ok(id)=key.to_str() else{return Ok(Value::Nil);};
        if !selected.borrow().sources.contains_key(id){return Ok(Value::Nil);}
        load(lua,&selected,id).map(Value::Table)
    })?)?;
    globals.set_metatable(Some(mt));
    let selected=state.clone();
    globals.raw_set("require",lua.create_function(move |lua,id:String|load(lua,&selected,&id))?)?;
    Ok(())
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn loaded_module_releases_source_but_stays_resolvable(){
        let lua=vm().unwrap();let program=Program{modules:vec![Source{name:"fixture".into(),bytes:b"return {ok=true}".to_vec()}],entry:"fixture.start".into()};
        let state=Rc::new(RefCell::new(Modules::from_program(&program)));
        install(&lua,&state).unwrap();assert!(load(&lua,&state,"fixture").unwrap().get::<_,bool>("ok").unwrap());
        assert!(state.borrow().sources["fixture"].is_empty());assert!(state.borrow().loaded("fixture"));
        assert!(load(&lua,&state,"fixture").unwrap().get::<_,bool>("ok").unwrap());
    }
}
