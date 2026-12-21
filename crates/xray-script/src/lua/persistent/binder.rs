//! Bounded table-backed NPC binder adapter. The live NPC snapshot is the
//! authority; this does not provide original luabind class inheritance.
use super::*;

struct Bound{key:RegistryKey,elapsed:f32,path:String}
#[derive(Default)]
pub(super) struct Binders{
    live:BTreeMap<u32,Bound>,
    actor:Option<(xray_game::objects::ObjectId,String,Bound)>,
    actor_declined:Option<(xray_game::objects::ObjectId,String)>,
    declined:BTreeMap<u32,String>,
    cursor:Option<u32>,
}
fn method<'lua>(table:&Table<'lua>,name:&str)->Result<Option<Function<'lua>>,String>{
    match table.get::<_,Value>(name).map_err(err)?{
        Value::Nil=>Ok(None),Value::Function(f)=>Ok(Some(f)),_=>Err(format!("binder method {name} is not callable")),
    }
}
impl SessionVm{
    fn binder_factory(&mut self,path:&str,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],key:ObjectKey,canonical:xray_game::objects::ObjectId,section:&str,legacy_id:Option<u32>)->Result<Option<RegistryKey>,String>{
        self.prepare(story,campaign,npcs,feet,true)?;
        let result=(||->Result<Option<RegistryKey>,String>{
            self.context.borrow_mut().binding_target=Some(key);
            let owner=self.lua.create_userdata(GameObject{key,context:self.context.clone()}).map_err(err)?;
            let returned=self.function(path)?.call::<_,Value>(owner).map_err(err)?;
            let packet_id=self.context.borrow().packet_id(key);
            let attached=self.context.borrow_mut().pending_binder.take();
            self.context.borrow_mut().binding_target=None;
            let key=match (attached,returned){
                (Some(key),Value::Nil)=>key,
                (None,Value::Table(t))=>self.lua.create_registry_value(t).map_err(err)?,
                (None,Value::Nil)=>return Ok(None),
                _=>return Err("factory must attach or return exactly one binder table".into()),
            };
            let instance:Table=self.lua.registry_value(&key).map_err(err)?;
            if let Some(f)=method(&instance,"reload")?{f.call::<_,()>((instance.clone(),section)).map_err(err)?;}
            if let Some(f)=method(&instance,"reinit")?{f.call::<_,()>(instance.clone()).map_err(err)?;}
            if let Some(f)=method(&instance,"net_spawn")?{
                // Read-only by convention: detached metadata, not a CSE_Abstract.
                let spawn=self.lua.create_table().map_err(err)?;
                spawn.set("id",legacy_id).map_err(err)?;spawn.set("canonical_id",canonical.encoded()).map_err(err)?;
                spawn.set("packet_id",packet_id).map_err(err)?;
                spawn.set("section",section).map_err(err)?;
                match f.call::<_,Value>((instance.clone(),spawn)).map_err(err)?{
                    Value::Boolean(true)=>{},Value::Boolean(false)=>return Ok(None),
                    _=>return Err("net_spawn must return a boolean".into()),
                }
            }
            Ok(Some(key))
        })();
        {let mut c=self.context.borrow_mut();c.binding_target=None;c.pending_binder=None;c.writable=false;}
        // Declined spawn: no native story writes. The simulation owns the
        // NPC, so this adapter does not pretend to veto native registration.
        if matches!(&result,Ok(Some(_))){*story=self.context.borrow().story.clone();}
        result
    }
    fn binder_call(&mut self,key:&RegistryKey,name:&str,ms:Option<u32>,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<(),String>{
        self.prepare(story,campaign,npcs,feet,true)?;
        let result=(||->Result<(),String>{
            let instance:Table=self.lua.registry_value(key).map_err(err)?;
            if let Some(f)=method(&instance,name)?{
                match ms{Some(ms)=>f.call::<_,()>((instance,ms)),None=>f.call::<_,()>(instance)}.map_err(err)?;
            }
            Ok(())
        })();
        self.context.borrow_mut().writable=false;
        if result.is_ok(){*story=self.context.borrow().story.clone();}
        result
    }
}
impl Binders{
    pub(super) fn tick(&mut self,vm:&mut SessionVm,story:&mut Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3],dt:f32)->Result<(),String>{
        // Actor is not an A-Life NPC and must not consume NPC admission slots.
        let desired_actor=campaign.actor_binding.as_ref().and_then(|path|{
            let id=campaign.objects.unique_root_actor()?;let record=campaign.objects.record(id)?;
            Some((id,path.as_str(),record))
        });
        if self.actor.as_ref().is_some_and(|(id,path,_)|!desired_actor.is_some_and(|(next,p,_)|*id==next&&path.as_str()==p)){
            let (_,_,b)=self.actor.take().unwrap();let result=vm.binder_call(&b.key,"net_destroy",None,story,campaign,npcs,feet);vm.lua.remove_registry_value(b.key).map_err(err)?;result?;
        }
        if self.actor_declined.as_ref().is_some_and(|(id,path)|!desired_actor.is_some_and(|(next,p,_)|*id==next&&path.as_str()==p)){self.actor_declined=None;}
        if let Some((id,path,record))=desired_actor{
            if self.actor.is_none()&&self.actor_declined.is_none(){
                let packet=record.packet_id.filter(|p|campaign.objects.packet(*p)==Some(id)).map(u32::from);
                if vm.has_callback(path){
                    match vm.binder_factory(path,story,campaign,npcs,feet,ObjectKey::Actor,id,&record.section,packet)?{
                        Some(key)=>{self.actor=Some((id,path.to_owned(),Bound{key,elapsed:0.,path:path.to_owned()}));println!("XRAY_ACTOR_BINDER: net_spawn; factory={path}");},
                        None=>{self.actor_declined=Some((id,path.to_owned()));eprintln!("XRAY_ACTOR_BINDER_SKIP: declined {path}");}
                    }
                }else{self.actor_declined=Some((id,path.to_owned()));eprintln!("XRAY_ACTOR_BINDER_SKIP: unloaded callback {path}");}
            }
        }
        if let Some((_,_,b))=self.actor.as_mut(){
            b.elapsed=(b.elapsed+dt).min(1.);
            if b.elapsed>=0.1{let ms=(b.elapsed*1000.).round() as u32;b.elapsed=0.;vm.binder_call(&b.key,"update",Some(ms),story,campaign,npcs,feet)?;}
        }
        // Snapshot reconciliation: offline release precedes new admissions.
        let desired=npcs.iter().filter(|n|n.online&&campaign.objects.npc(n.id).is_some()&&campaign.npc_bindings.contains_key(&n.id)).map(|n|(n.id,n)).collect::<BTreeMap<_,_>>();
        self.declined.retain(|id,path|desired.contains_key(id)&&campaign.npc_bindings.get(id).map(String::as_str)==Some(path.as_str()));
        let remove=self.live.iter().filter(|(id,b)|!desired.contains_key(*id)||campaign.npc_bindings.get(*id)!=Some(&b.path)).map(|(&id,_)|id).take(8).collect::<Vec<_>>();
        for id in remove{
            let b=self.live.remove(&id).unwrap();
            let result=vm.binder_call(&b.key,"net_destroy",None,story,campaign,npcs,feet);
            vm.lua.remove_registry_value(b.key).map_err(err)?;result?;
            println!("XRAY_SCRIPT_BINDER: npc={id}; net_destroy");
        }
        // Do not admit additional instances until pending removals drain.
        if self.live.iter().any(|(id,b)|!desired.contains_key(id)||campaign.npc_bindings.get(id)!=Some(&b.path)){return Ok(());}
        let add=desired.iter().filter(|(id,_)|!self.live.contains_key(*id)&&!self.declined.contains_key(*id)).map(|(&id,n)|(id,*n)).take(4).collect::<Vec<_>>();
        for (id,npc) in add{
            let path=&campaign.npc_bindings[&id];
            if !vm.has_callback(path){
                self.declined.insert(id,path.clone());eprintln!("XRAY_SCRIPT_BINDER_SKIP: npc={id}; unloaded callback {path}");continue;
            }
            let canonical=campaign.objects.npc(id).ok_or("NPC has no canonical identity")?;
            match vm.binder_factory(path,story,campaign,npcs,feet,ObjectKey::Npc(id),canonical,&npc.section,Some(id))?{
                Some(key)=>{self.live.insert(id,Bound{key,elapsed:0.,path:path.clone()});println!("XRAY_SCRIPT_BINDER: npc={id}; net_spawn; factory={path}");},
                None=>{self.declined.insert(id,path.clone());eprintln!("XRAY_SCRIPT_BINDER_SKIP: npc={id}; no instance or spawn declined");}
            }
        }
        for (&id,b) in &mut self.live{if desired.contains_key(&id){b.elapsed=(b.elapsed+dt).min(1.);}}
        // Fair, bounded round robin, milliseconds as in CScriptBinder.
        let mut ids=self.live.iter().filter(|(id,b)|desired.contains_key(*id)&&b.elapsed>=0.1).map(|(&id,_)|id).collect::<Vec<_>>();
        if let Some(last)=self.cursor{let split=ids.partition_point(|id|*id<=last);ids.rotate_left(split);}
        for id in ids.into_iter().take(8){
            let b=self.live.get_mut(&id).unwrap();let ms=(b.elapsed*1000.).round() as u32;b.elapsed=0.;
            vm.binder_call(&b.key,"update",Some(ms),story,campaign,npcs,feet)?;
            self.cursor=Some(id);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use xray_game::objects::Catalog;
    fn setup(code:&[u8])->(SessionVm,Program,Runtime,Story,Npc){
        let program=Program{modules:vec![Source{name:"intro".into(),bytes:code.to_vec()}],entry:"intro.start".into()};
        let mut campaign=Runtime::default();let mut catalog=Catalog::default();catalog.bind_npc(7,"npc",None,None).unwrap();
        campaign.objects=std::sync::Arc::new(catalog);campaign.npc_bindings.insert(7,"intro.bind".into());
        let npc=Npc{id:7,section:"npc".into(),position:[0.;3],online:true,identity:None,scheme:None,state_age:None};
        let story=Story::default();let mut vm=SessionVm::new().unwrap();
        vm.load_program(&program,&story,&campaign,std::slice::from_ref(&npc),[0.;3]).unwrap();
        (vm,program,campaign,story,npc)
    }
    #[test]fn changed_factory_rebinds_online_npc(){
        let code=b"function start() end; function bind(o) return {net_destroy=function(self) xray.give_info('old_destroyed') end} end; function other(o) return {net_spawn=function(self,p) xray.give_info('new_spawned'); return true end} end";
        let (mut vm,_,mut campaign,mut story,npc)=setup(code);
        vm.binder_tick(&mut story,&campaign,std::slice::from_ref(&npc),[0.;3],0.1).unwrap();
        campaign.npc_bindings.insert(7,"intro.other".into());
        vm.binder_tick(&mut story,&campaign,&[npc],[0.;3],0.1).unwrap();
        assert!(story.has("old_destroyed")&&story.has("new_spawned"));
        assert_eq!(vm.binders.live[&7].path,"intro.other");
    }
    #[test]fn authored_factory_lifetime_and_ms(){
        let code=br#"function start() end
            function bind(o)
                assert(o:canonical_id()~=nil)
                o:bind_object({
                    reload=function(self,s) assert(s=='npc'); self.ready=true end,
                    reinit=function(self) assert(self.ready) end,
                    net_spawn=function(self,p) assert(p.id==7); xray.give_info('spawned'); return true end,
                    update=function(self,ms) assert(ms>=100 and ms<=1000); xray.give_info('updated') end,
                    net_destroy=function(self) xray.give_info('destroyed') end
                })
            end"#;
        let (mut vm,_,campaign,mut story,mut npc)=setup(code);
        vm.binder_tick(&mut story,&campaign,std::slice::from_ref(&npc),[0.;3],0.1).unwrap();
        assert!(story.has("spawned")&&story.has("updated"));assert_eq!(vm.binders.live.len(),1);
        npc.online=false;vm.binder_tick(&mut story,&campaign,&[npc.clone()],[0.;3],0.1).unwrap();
        assert!(story.has("destroyed"));assert!(vm.binders.live.is_empty());
        npc.online=true;vm.binder_tick(&mut story,&campaign,&[npc],[0.;3],0.1).unwrap();assert_eq!(vm.binders.live.len(),1);
    }
    #[test]fn actor_binder_runs_without_npcs_and_destroys_on_unbind(){
        use xray_game::objects::{SpawnRow,Class};
        let code=br#"function start() end
            function bind(o)
                assert(o:server_id()==42)
                o:bind_object({reload=function(self,s) assert(s=='actor') end,
                  net_spawn=function(self,p) assert(p.id==42 and p.canonical_id==3); xray.give_info('actor_spawn'); return true end,
                  update=function(self,ms) xray.give_info('actor_update') end,
                  net_destroy=function(self) xray.give_info('actor_destroy') end})
            end"#;
        let p=Program{modules:vec![Source{name:"intro".into(),bytes:code.to_vec()}],entry:"intro.start".into()};
        let mut campaign=Runtime::default();campaign.actor_binding=Some("intro.bind".into());
        campaign.objects=std::sync::Arc::new(Catalog::from_rows([SpawnRow{index:3,packet_id:42,spawn_id:1,parent_packet:None,story_id:None,section:"actor".into(),name:"actor".into(),class:Class::Actor}]).unwrap());
        let mut s=Story::default();let mut vm=SessionVm::new().unwrap();vm.load_program(&p,&s,&campaign,&[],[0.;3]).unwrap();
        vm.binder_tick(&mut s,&campaign,&[],[0.;3],0.1).unwrap();assert!(s.has("actor_spawn")&&s.has("actor_update"));
        campaign.actor_binding=None;vm.binder_tick(&mut s,&campaign,&[],[0.;3],0.1).unwrap();assert!(s.has("actor_destroy"));assert!(vm.binders.actor.is_none());
    }
    #[test]fn declined_spawn_does_not_commit(){
        let code=b"function start() end; function bind(o) return {net_spawn=function(self,p) xray.give_info('bad'); return false end} end";
        let (mut vm,_,campaign,mut story,npc)=setup(code);
        vm.binder_tick(&mut story,&campaign,&[npc],[0.;3],0.1).unwrap();
        assert!(!story.has("bad"));assert!(vm.binders.live.is_empty());assert!(vm.binders.declined.contains_key(&7));
    }
    #[test]fn declined_binder_registry_root_is_released(){
        let code=br#"local weak=setmetatable({}, {__mode='v'})
            function start() end
            function bind(o)
                local t={net_spawn=function() return false end}
                weak[1]=t
                return t
            end
            function released() return weak[1]==nil end"#;
        let (mut vm,_,campaign,mut story,npc)=setup(code);
        vm.binder_tick(&mut story,&campaign,std::slice::from_ref(&npc),[0.;3],0.1).unwrap();
        vm.lua.gc_collect().unwrap();vm.lua.gc_collect().unwrap();
        assert!(vm.predicate("intro.released",&story,&campaign,&[npc],[0.;3]).unwrap());
        assert!(vm.binders.live.is_empty());
    }
    #[test]fn failed_update_releases_all_live_binders(){
        let code=br#"function start() end
            function bind(o)
                return {update=function() xray.give_info('uncommitted'); error('fixture') end,
                        net_destroy=function() xray.give_info('unexpected_destroy') end}
            end"#;
        let (mut vm,_,campaign,mut story,npc)=setup(code);
        vm.binder_tick(&mut story,&campaign,std::slice::from_ref(&npc),[0.;3],0.05).unwrap();
        assert_eq!(vm.binders.live.len(),1);
        assert!(vm.binder_tick(&mut story,&campaign,&[npc],[0.;3],0.1).is_err());
        assert!(vm.failed&&vm.binders.live.is_empty());
        assert!(!vm.has_callback("intro.bind"));
        assert!(!story.has("uncommitted")&&!story.has("unexpected_destroy"));
    }
    #[test]fn failing_callback_rolls_back_and_disables(){
        let code=b"function start() end; function bind(o) return {net_spawn=function(self,p) xray.give_info('bad'); error('fail') end} end";
        let (mut vm,_,campaign,mut story,npc)=setup(code);
        assert!(vm.binder_tick(&mut story,&campaign,&[npc],[0.;3],0.1).is_err());
        assert!(!story.has("bad"));assert!(vm.failed);
    }
}
