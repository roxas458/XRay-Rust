//! Experimental interaction with a bounded set of rendered world items.
use super::{GpuMesh,Vec3};
use xray_game::inventory::{Inventory,Id,Owner,nearby};
use xray_script::Story;
use xray_core::event_queue::{EventQueue,QueueStats};

pub struct ItemMesh{pub id:Id,pub meshes:Vec<usize>,pub position:[f32;3]}
pub struct InventoryView{pub(super) inventory:Inventory,visuals:Vec<ItemMesh>,pub(super) story:Story,pub(super) campaign:xray_script::campaign::Runtime,last:Option<Id>,lua_program:Option<xray_script::lua::persistent::Program>,lua_vm:Option<xray_script::lua::persistent::SessionVm>,lua_attempted:bool,lua_update:Option<String>,lua_elapsed:f32,npc_callback:Option<String>,npc_state:xray_game::lifecycle::Tracker,npc_events:EventQueue<xray_game::lifecycle::Event>,task_elapsed:f32,task_paused:bool}
/// Sendable startup state; Lua VM and event trackers are created on the
/// window thread. Only use this conversion before any gameplay ticks.
pub struct PreparedInventory{
    inventory:Inventory,visuals:Vec<ItemMesh>,story:Story,campaign:xray_script::campaign::Runtime,
    lua_program:Option<xray_script::lua::persistent::Program>,lua_update:Option<String>,npc_callback:Option<String>,
}
impl PreparedInventory{
    pub fn activate(self)->InventoryView{
        let mut view=InventoryView::new(self.inventory,self.visuals);
        view.story=self.story;view.campaign=self.campaign;view.lua_program=self.lua_program;
        view.lua_update=self.lua_update;view.npc_callback=self.npc_callback;view
    }
}
impl InventoryView{
    pub fn into_prepared(self)->Result<PreparedInventory,String>{
        if self.lua_attempted||self.lua_vm.is_some(){return Err("cannot transfer active Lua session".into());}
        Ok(PreparedInventory{inventory:self.inventory,visuals:self.visuals,story:self.story,campaign:self.campaign,lua_program:self.lua_program,lua_update:self.lua_update,npc_callback:self.npc_callback})
    }
    pub fn new(inventory:Inventory,visuals:Vec<ItemMesh>)->Self{Self{inventory,visuals,story:Story::default(),campaign:Default::default(),last:None,lua_program:None,lua_vm:None,lua_attempted:false,lua_update:None,lua_elapsed:0.,npc_callback:None,npc_state:Default::default(),npc_events:EventQueue::new(xray_game::lifecycle::MAX_PENDING),task_elapsed:0.,task_paused:false}}
    pub fn validate_object_catalog(&self,catalog:&mut xray_game::objects::Catalog)->Result<(),String>{catalog.register_supplies(&self.inventory)?;catalog.validate_inventory(&self.inventory)}
    pub fn set_campaign(&mut self,mut campaign:xray_script::campaign::Runtime){campaign.validate_task_plans();let skipped=campaign.npc_dialogues.prune_invalid();if skipped>0{eprintln!("XRAY_DIALOGUE_SKIP: invalid_graphs={skipped}");}self.story.install_info_disables(campaign.info_disables.clone());self.campaign=campaign;}
    pub fn set_lua_program(&mut self,program:xray_script::lua::persistent::Program){self.lua_program=Some(program);self.reset_lua();}
    pub fn set_lua_update(&mut self,path:String){self.lua_update=Some(path);}
    pub fn set_npc_callback(&mut self,path:String){self.npc_callback=Some(path);}
    pub(super) fn reset_lua(&mut self){self.lua_vm=None;self.lua_attempted=false;self.lua_elapsed=0.;self.npc_state.clear();self.npc_events.reset();self.task_elapsed=0.;self.task_paused=false;}
    pub(super) fn event_queue_stats(&self)->QueueStats{self.npc_events.stats()}
    pub(super) fn gate_candidate(&self,gate:&xray_script::dialogue::Gate)->bool{
        gate.permits_callbacks(&self.story,|path|self.lua_vm.as_ref().is_some_and(|v|v.has_callback(path)))
    }
    pub(super) fn dialogue_apply(&mut self,gates:&[&xray_script::dialogue::Gate],effects:&[xray_script::Effect],speaker:u32,npcs:&[xray_script::lua::Npc],feet:[f32;3])->Result<(),String>{
        let mut next=self.story.clone();
        if let Some(vm)=self.lua_vm.as_ref(){vm.set_inventory_snapshot(&self.inventory);}
        for gate in gates{
            if !gate.permits_callbacks(&next,|path|self.lua_vm.as_ref().is_some_and(|v|v.has_callback(path))){return Err("dialogue conditions unavailable".into());}
            for callback in &gate.unsupported{
                if let Some(path)=callback.strip_prefix("precondition: "){
                    let vm=self.lua_vm.as_mut().ok_or("Lua session unavailable")?;
                    if !vm.dialogue_predicate(path,&next,&self.campaign,npcs,feet,speaker)?{return Err("dialogue predicate denied".into());}
                }
            }
        }
        for effect in effects{
            self.campaign.apply_authored_effect(&mut next,effect)?;
        }
        for gate in gates{for callback in &gate.unsupported{
            if let Some(path)=callback.strip_prefix("action: "){
                self.lua_vm.as_mut().ok_or("Lua session unavailable")?.dialogue_action(path,&mut next,&self.campaign,npcs,feet,speaker)?;
            }
        }}
        self.story=next;Ok(())
    }
    pub(super) fn campaign_tick(&mut self,dt:f32,feet:[f32;3],sim:Option<&xray_alife::Simulation>){
        if let Err(e)=self.campaign.sample_actor(&mut self.story,feet).and_then(|_|self.campaign.update(&mut self.story,dt)){
            eprintln!("XRAY_CAMPAIGN_PAUSED: {e}");self.campaign.machines.clear();
        }
        if !self.lua_attempted{
            self.lua_attempted=true;
            if let Some(program)=self.lua_program.as_ref(){
                let npcs=sim.map(xray_script::lua::snapshot).unwrap_or_default();
                let result=(||->Result<xray_script::lua::persistent::SessionVm,String>{
                    let mut vm=xray_script::lua::persistent::SessionVm::new()?;
                    vm.set_inventory_snapshot(&self.inventory);
                    vm.load_program(program,&self.story,&self.campaign,&npcs,feet)?;
                    vm.initialize(program,&mut self.story,&self.campaign,&npcs,feet)?;
                    Ok(vm)
                })();
                match result{
                    Ok(vm)=>{self.lua_vm=Some(vm);println!("XRAY_LUA_SESSION: initialized {}",program.entry);},
                    Err(e)=>eprintln!("XRAY_LUA_SESSION_SKIP: {e}"),
                }
            }
        }
        if let Some(vm)=self.lua_vm.as_ref(){vm.set_inventory_snapshot(&self.inventory);}
        if let (Some(path),Some(vm))=(self.lua_update.as_ref(),self.lua_vm.as_mut()){
            if dt.is_finite()&&dt>0.{self.lua_elapsed=(self.lua_elapsed+dt.min(0.25)).min(0.5);}
            if self.lua_elapsed>=0.25{
                let elapsed=std::mem::take(&mut self.lua_elapsed);
                let npcs=sim.map(xray_script::lua::snapshot).unwrap_or_default();
                if let Err(e)=vm.update(path,&mut self.story,&self.campaign,&npcs,feet,elapsed){
                    eprintln!("XRAY_LUA_UPDATE_STOP: {e}");self.lua_vm=None;self.npc_events.clear();
                }
            }
        }
        // Actor bindings are independent of whether an A-Life simulation exists.
        {
            if let Some(vm)=self.lua_vm.as_mut(){
                let npcs=sim.map(xray_script::lua::snapshot).unwrap_or_default();
                if let Err(e)=vm.binder_tick(&mut self.story,&self.campaign,&npcs,feet,dt){
                    eprintln!("XRAY_SCRIPT_BINDER_STOP: {e}");self.lua_vm=None;self.npc_events.clear();
                }
            }
        }
        if let Some(sim)=sim{
            match self.npc_state.observe(sim.lifecycle_observations()){
                Ok(events)=>{
                    // A snapshot's transition batch is admitted as a whole,
                    // or the script consumer stops. Native projection continues.
                    if self.npc_callback.is_some()&&self.lua_vm.is_some()&&!self.npc_events.try_extend(&events){
                        eprintln!("XRAY_NPC_CALLBACK_STOP: lifecycle queue overflow; pending={}; batch={}",self.npc_events.len(),events.len());
                        self.npc_events.clear();self.lua_vm=None;
                    }
                    for e in events{
                        // Simulation owns the live NPC roster. Retire the server
                        // binding only after its actual unregister edge.
                        if e.kind==xray_game::lifecycle::EventKind::Unregistered&&self.campaign.objects.npc(e.id).is_some(){
                            if std::sync::Arc::make_mut(&mut self.campaign.objects).unregister_npc(e.id){
                                self.campaign.story_npcs.retain(|_,id|*id!=e.id);
                                self.campaign.npc_bindings.remove(&e.id);self.campaign.npc_dialogues.by_npc.remove(&e.id);
                                println!("XRAY_SERVER_UNREGISTER: npc={}",e.id);
                            }else{eprintln!("XRAY_SERVER_UNREGISTER_BLOCKED: npc={}",e.id);}
                        }
                        if let Err(err)=self.story.signal(&format!("npc_{}:{}",e.kind.as_str(),e.id)){eprintln!("XRAY_NPC_EVENT_SKIP: {err}");}
                    }
                },
                Err(e)=>{eprintln!("XRAY_LIFECYCLE_REJECT: {e}");self.npc_events.clear();self.lua_vm=None;},
            }
            if let (Some(path),Some(vm))=(self.npc_callback.as_ref(),self.lua_vm.as_mut()){
                if !self.npc_events.is_empty(){
                    let npcs=xray_script::lua::snapshot(sim);
                    for _ in 0..8{
                        let Some(event)=self.npc_events.pop()else{break;};
                        if let Err(e)=vm.npc_event(path,&mut self.story,&self.campaign,&npcs,feet,event.id,event.kind.as_str()){
                            eprintln!("XRAY_NPC_CALLBACK_STOP: {e}");self.npc_events.clear();self.lua_vm=None;break;
                        }
                    }
                }
            }
        }
        if !self.task_paused&&dt.is_finite()&&dt>0.{
            self.task_elapsed+=dt.min(0.25);
            if self.task_elapsed>=0.25{
                self.task_elapsed=0.;
                let npcs=sim.map(xray_script::lua::snapshot).unwrap_or_default();
                let campaign=&self.campaign;let vm=&mut self.lua_vm;
                if let Some(v)=vm.as_ref(){v.set_inventory_snapshot(&self.inventory);}
                let result=campaign.tick_tasks_with(&mut self.story,&mut self.inventory,|path,id,story|{
                    use xray_script::campaign::tasks::StatusPoll;
                    let Some(v)=vm.as_mut()else{return Ok(StatusPoll::Unavailable);};
                    match v.task_status(path,id,story,campaign,&npcs,feet){
                        Ok(status)=>Ok(status),
                        Err(e)=>{eprintln!("XRAY_TASK_FUNCTOR_STOP: {id}: {path}: {e}");Ok(StatusPoll::Unavailable)}
                    }
                });
                match result{Ok(n) if n>0=>println!("XRAY_TASK_TRANSITIONS: {n}"),Ok(_)=>{},Err(e)=>{eprintln!("XRAY_TASK_MANAGER_PAUSED: {e}");self.task_paused=true;}}
            }
        }
        // Do not let state-machine events fill the bounded queue during normal play.
        for e in self.story.drain(){println!("XRAY_STORY: {e:?}");}
    }
    pub(super) fn owns_mesh(&self,index:usize)->bool{self.visuals.iter().any(|v|v.meshes.contains(&index))}
    pub(super) fn pick_candidate(&self,feet:[f32;3])->Option<&xray_game::inventory::Item>{
        self.visuals.iter().filter_map(|v|self.inventory.item(v.id)).filter(|i|i.owner==Owner::Ground&&nearby(i.position,feet))
            .min_by(|a,b|Vec3::from_array(a.position).distance_squared(Vec3::from_array(feet)).total_cmp(&Vec3::from_array(b.position).distance_squared(Vec3::from_array(feet))))
    }
    pub(super) fn pick(&mut self,feet:[f32;3])->Result<(),String>{
        let id=self.pick_candidate(feet).map(|i|i.id).ok_or("no rendered item within reach")?;
        self.inventory.pickup(id,feet)?;self.last=Some(id);self.events()
    }
    pub(super) fn drop_last(&mut self,feet:[f32;3])->Result<(),String>{
        let id=self.last.ok_or("no recently picked-up item")?;
        self.inventory.drop_item(id,feet)?;self.last=None;self.events()
    }
    fn events(&mut self)->Result<(),String>{
        let changes=self.inventory.drain();
        xray_script::inventory_events(&mut self.story,&changes)?;
        for e in self.story.drain(){println!("XRAY_STORY: {e:?}");}
        Ok(())
    }
    pub(super) fn refresh(&mut self,meshes:&mut [GpuMesh],queue:&wgpu::Queue){
        for v in &mut self.visuals{
            let Some(item)=self.inventory.item(v.id) else{continue;};
            let delta=Vec3::from_array(item.position)-Vec3::from_array(v.position);
            for &index in &v.meshes{
                let Some(m)=meshes.get_mut(index) else{continue;};
                m.hidden=item.owner!=Owner::Ground;
                if delta!=Vec3::ZERO{
                    for vertex in &mut m.base_vertices{vertex.position=(Vec3::from_array(vertex.position)+delta).to_array();}
                    m.center+=delta;
                    queue.write_buffer(&m.vertices,0,bytemuck::cast_slice(&m.base_vertices));
                }
            }
            v.position=item.position;
        }
    }
    pub(super) fn print(&self){
        println!("Inventory: {:.2}/{:.2} kg; {} credits",self.inventory.mass(Owner::Player) as f32/1000.,self.inventory.capacity() as f32/1000.,self.inventory.money());
        for i in self.inventory.items().filter(|i|i.owner==Owner::Player).take(100){
            println!("{}: {}",i.id,i.section);
        }
    }
    pub(super) fn title(&self,health:f32,stamina:f32)->String{
        let count=self.inventory.items().filter(|i|i.owner==Owner::Player).count();
        format!("XRay-Rust {} | Items {} | {:.1}/{:.1} kg | Health {:.0}% | Stamina {:.0}% | F pick / G drop / I bag",env!("CARGO_PKG_VERSION"),count,self.inventory.mass(Owner::Player) as f32/1000.,self.inventory.capacity() as f32/1000.,health*100.,stamina*100.)
    }
}


impl InventoryView{
    pub(super) fn drop_id(&mut self,id:Id,feet:[f32;3])->Result<(),String>{
        // Only rendered item slots can reappear in this preview.
        if !self.visuals.iter().any(|v|v.id==id){return Err("item has no allocated world visual".into());}
        self.inventory.drop_item(id,feet)?;if self.last==Some(id){self.last=None;}self.events()
    }
    pub(super) fn can_drop(&self,id:Id)->bool{self.visuals.iter().any(|v|v.id==id)}
    pub(super) fn use_id(&mut self,id:Id,vitals:&mut xray_game::inventory::Vitals)->Result<(),String>{
        let mut inventory=self.inventory.clone();let mut story=self.story.clone();let mut next=*vitals;
        inventory.use_item(id,&mut next)?;
        xray_script::inventory_events(&mut story,&inventory.drain())?;
        self.inventory=inventory;self.story=story;*vitals=next;
        if self.last==Some(id)&&self.inventory.item(id).is_some_and(|item|item.owner==Owner::Consumed){self.last=None;}
        Ok(())
    }
    pub(super) fn trade_confirmed(&mut self,id:Id,holder:Id,incoming:bool,feet:[f32;3],relation:Option<xray_game::inventory::retail::TradeRelation>,price:u64)->Result<(),String>{
        let mut inventory=self.inventory.clone();let mut story=self.story.clone();
        inventory.trade_with_relation(id,holder,incoming,feet,relation,Some(price))?;
        xray_script::inventory_events(&mut story,&inventory.drain())?;
        self.inventory=inventory;self.story=story;
        if !incoming&&self.last==Some(id){self.last=None;}
        Ok(())
    }
    pub(super) fn script_requests(&self,item:Id,provider:Id)->Vec<xray_game::inventory::service::ServiceRequest>{
        let Some(vm)=self.lua_vm.as_ref()else{return vec![];};
        self.inventory.service_requests(item,provider).into_iter().filter(|r|self.inventory.service_callback(r).is_some_and(|v|vm.has_callback(v))).collect()
    }
    pub(super) fn script_quote(&mut self,request:&xray_game::inventory::service::ServiceRequest,npc:u32,npcs:&[xray_script::lua::Npc],feet:[f32;3])->Result<xray_game::inventory::service::ScriptQuote,String>{
        let input=self.inventory.service_input(request)?;
        let vm=self.lua_vm.as_mut().ok_or("Lua service session unavailable")?;
        vm.set_inventory_snapshot(&self.inventory);
        let terms=vm.inventory_service_terms(&input,npc,&self.story,&self.campaign,npcs,feet)?.ok_or("service denied by configured Lua adapter")?;
        self.inventory.script_quote(input,terms)
    }
    pub(super) fn apply_script_quote(&mut self,confirmed:&xray_game::inventory::service::ScriptQuote,npc:u32,npcs:&[xray_script::lua::Npc],feet:[f32;3])->Result<(),String>{
        let fresh=self.script_quote(&confirmed.input.request,npc,npcs,feet)?;
        self.inventory.perform_script_service(confirmed,&fresh,feet)?;
        if let Some(vm)=self.lua_vm.as_ref(){vm.set_inventory_snapshot(&self.inventory);}
        Ok(())
    }
    pub(super) fn exchange(&mut self,id:Id,holder:Id,incoming:bool,feet:[f32;3])->Result<Option<u64>,String>{
        let mut inventory=self.inventory.clone();let mut story=self.story.clone();
        let price=inventory.exchange(id,holder,incoming,feet)?;
        let changes=inventory.drain();xray_script::inventory_events(&mut story,&changes)?;
        self.inventory=inventory;self.story=story;
        if !incoming&&self.last==Some(id){self.last=None;}
        Ok(price)
    }
    pub(super) fn clear_last(&mut self){self.last=None;}
}

impl InventoryView{
    pub fn item_sections(&self)->Vec<String>{
        self.inventory.items().map(|i|i.section.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
    }
}
