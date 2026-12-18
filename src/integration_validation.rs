//! Cross-subsystem synthetic gate. No retail data or GPU/audio device needed.
use std::{collections::BTreeMap,sync::Arc};
use xray_rust::{game::{objects::{Catalog,Class,ObjectId,Parent,SpawnRow},inventory::{Inventory,ItemDef,Owner}},script::{Story,TaskState,campaign::{Runtime,TaskMeta,tasks::TaskPlan},lua::persistent::{Program,Source,SessionVm}}};

pub fn check()->Result<(),String>{
    let mut catalog=Catalog::from_rows([SpawnRow{index:3,packet_id:42,spawn_id:1,parent_packet:None,story_id:None,section:"actor".into(),name:"actor".into(),class:Class::Actor}])?;
    let mut inventory=Inventory::new(1000,10)?;
    inventory.set_actor_object(3);
    inventory.define(ItemDef{section:"sample".into(),name:"Sample".into(),grams:10,price:None,slots:vec![],visual:None})?;
    let item=inventory.insert_supply("sample",Owner::Player,[0.;3])?;
    catalog.register_supplies(&inventory)?;
    catalog.validate_inventory(&inventory)?;
    let mut campaign=Runtime::default();
    campaign.objects=Arc::new(catalog);
    campaign.tasks.insert("sample_task".into(),TaskMeta{title:"Sample".into(),description:String::new(),target:String::new()});
    campaign.task_plans.insert("sample_task".into(),TaskPlan::parse(&BTreeMap::from([("status_functor".into(),"intro.status".into()),("reward_money".into(),"25".into())]))?.ok_or("missing synthetic task plan")?);
    campaign.info_disables=Arc::new(BTreeMap::from([("ready".into(),vec!["waiting".into()])]));
    campaign.validate_task_plans();
    let mut story=Story::default();story.install_info_disables(campaign.info_disables.clone());story.set_info("waiting",true)?;
    let program=Program{modules:vec![
        Source{name:"intro".into(),bytes:b"local h=helper; function start() assert(h.ok and db.actor:id()==42 and db.actor:canonical_id()==3); xray.give_info('ready') end; function status(id) if id=='sample_task' and xray.has_info('ready') and xray.inventory_count('sample')==1 then return 'complete' end end".to_vec()},
        Source{name:"helper".into(),bytes:b"return {ok=true}".to_vec()}
    ],entry:"intro.start".into()};
    let mut vm=SessionVm::new()?;vm.set_inventory_snapshot(&inventory);
    vm.load_program(&program,&story,&campaign,&[],[0.;3])?;
    vm.initialize(&program,&mut story,&campaign,&[],[0.;3])?;
    if story.has("waiting")||!story.has("ready"){return Err("info exclusion integration mismatch".into());}
    campaign.grant_task(&mut story,"sample_task")?;
    if campaign.apply_authored_effect(&mut story,&xray_rust::script::Effect::Task("sample_task".into(),TaskState::Completed)).is_ok(){
        return Err("authored effect bypassed native task authority".into());
    }
    if xray_rust::script::lua::execute_campaign("integration",b"xray.set_task('sample_task','completed')",&mut story,&[],Some(&inventory),&campaign).is_ok()||story.task("sample_task")!=Some(TaskState::Active){
        return Err("one-shot Lua bypassed native task authority".into());
    }
    let transitions=campaign.tick_tasks_with(&mut story,&mut inventory,|path,id,st|vm.task_status(path,id,st,&campaign,&[],[0.;3]))?;
    if transitions!=1||story.task("sample_task")!=Some(TaskState::Completed)||inventory.money()!=35{return Err("task status/reward integration mismatch".into());}
    // Exercise the same native format and validation path as the session UI.
    // No original game data or user save is touched.
    let save=xray_rust::ui::Save{
        format:xray_rust::ui::FORMAT,level:"zaton".into(),cycle:"clear".into(),feet:[0.;3],yaw:0.,pitch:0.,
        health:1.,stamina:1.,radiation:0.,time:0.,inventory:inventory.snapshot(),story:story.snapshot(),
        campaign_timers:campaign.timer_snapshot(&story),npc_nodes:vec![],npc_logic:vec![],npc_game_timers:vec![],
        npc_animations:vec![],npc_graph_cycles:vec![],npc_exits:vec![],npc_channels:vec![],npc_motion:vec![],
        settings:Default::default(),crouched:false,doors:vec![],
    };
    let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let dir=std::env::temp_dir().join(format!("xray-runtime-{}-{nonce}",std::process::id()));
    std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
    let path=dir.join("integration.xrsave");
    let result=save.write(&path).and_then(|_|xray_rust::ui::Save::read(&path));
    let cleanup=std::fs::remove_dir_all(&dir);
    let restored=result?;
    cleanup.map_err(|e|e.to_string())?;
    let saved_story=restored.story;let saved_inventory=restored.inventory;
    inventory.drop_item(item,[0.;3])?;
    if campaign.objects.inventory_parent(&inventory,item)?!=Parent::Root{return Err("runtime owner mismatch".into());}
    inventory.restore(&saved_inventory)?;story.restore(&saved_story)?;
    campaign.objects.validate_inventory(&inventory)?;
    if !story.has("ready")||story.has("waiting")||!story.has("xrr.lua.started.intro.start"){return Err("saved story marker mismatch".into());}
    if campaign.objects.inventory_parent(&inventory,item)?!=Parent::Attached(ObjectId::Placed(3)){return Err("restored owner mismatch".into());}
    if campaign.tick_tasks(&mut story,&mut inventory)?!=0||inventory.money()!=35{return Err("reward replay on restore".into());}
    println!("XRAY_INTEGRATION: canonical actor, inventory, Lua namespaces, info exclusions, task status, rewards and native save round trip passed");
    Ok(())
}
#[cfg(test)]
mod tests{
    #[test]fn synthetic_cross_subsystem_gate(){super::check().unwrap();}
}
