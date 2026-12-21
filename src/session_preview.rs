use xray_rust::{render::{Texture,gpu::{ui::UiConfig,PreparedSession,DeferredLoader},world::{shrink,Quality}},upstream::native::{Installation,decode_texture,MAX_RESOURCE}};
use std::path::PathBuf;
fn ui(install:&Installation,level:&str,save:PathBuf,background:Option<String>,dialog:Option<(String,String)>,sections:&[String],menu_only:bool)->Result<UiConfig,String>{
    let background=background.map(|p|->Result<Texture,String>{
        if !install.ui_paths().contains(&p){return Err("select an original UI DDS from list-ui".into());}
        let t=decode_texture(&install.read(&p,MAX_RESOURCE)?,0)?;
        shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},1024)
    }).transpose()?;
    let dialog=if menu_only{None}else{dialog.map(|(p,id)|install.dialogue(&p,&id)).transpose()?};
    let text_en=install.text_table("eng").unwrap_or_else(|e|{eprintln!("English text unavailable: {e}");Default::default()});
    let text_ru=install.text_table("rus").unwrap_or_else(|e|{eprintln!("Russian text unavailable: {e}");Default::default()});
    let retail=if std::env::var("XRAY_DISABLE_RETAIL_UI").as_deref()==Ok("1"){None}else{Some(crate::retail_ui::load(install,sections,level,menu_only))};
    Ok(UiConfig{level:level.into(),path:save,background,dialog,text_en,text_ru,grass:None,retail})
}
pub fn launch(root:PathBuf,install:Installation,level:String,quality:Quality,cycle:String,hour:f32,save:PathBuf,background:Option<String>,dialog:Option<(String,String)>)->Result<(),String>{
    // Only UI and text resources before a user selects new/load game.
    let config=ui(&install,&level,save.clone(),background.clone(),None,&[],true)?;
    drop(install);
    println!("XRAY_STARTUP: menu ready; world deferred");
    let prepare=std::sync::Arc::new(move |difficulty:u8,report:&mut dyn FnMut(f32,&str)->Result<(),String>|{
        report(0.03,"mounting game")?;
        let install=Installation::open(&root)?;
        let (mut scene,session)=crate::prepare_scene(&install,&level,quality,true,true,report)?;
        let mut session=session.ok_or("missing player physics")?;
        report(0.51,"spawn and inventory")?;
        let mut inv=crate::item_world::attach(&install,&level,&mut scene,session.player.feet)?;
        report(0.56,"A-Life graph and NPCs")?;
        let mut data=install.load_alife(&level)?;
        println!("XRAY_ALIFE_IMPORT: squads={}; generated={}; unresolved_squads={}; agents={}",data.squads,data.generated,data.unresolved_squads,data.simulation.agents.len());
        report(0.60,"campaign definitions")?;
        let mut campaign=install.campaign(&level,&data.game,data.level_id,data.actor_custom_data.as_deref()).unwrap_or_else(|e|{eprintln!("XRAY_CAMPAIGN_SKIP: {e}");Default::default()});
        campaign.difficulty=install.difficulty_profile(difficulty).map_err(|e|eprintln!("XRAY_DIFFICULTY_SKIP: {e}")).ok();
        if let Some(p)=&campaign.difficulty{println!("XRAY_DIFFICULTY: {}; factors={}; gameplay application pending",p.name,p.factors.len());}
        campaign.changers=data.changers;
        campaign.zones=data.zones;
        campaign.story_objects=data.story_objects;
        campaign.story_npcs=data.simulation.story_npcs.clone();
        campaign.npc_bindings=data.npc_bindings;
        campaign.actor_binding=data.actor_binding;
        inv.validate_object_catalog(&mut data.objects)?;
        report(0.63,"actor and dialogues")?;
        let mut surface_steps=Default::default();let mut actor_visual=None;
        if let Some(actor)=data.objects.unique_root_actor().and_then(|id|data.objects.record(id)){
            match crate::alife_preview::attach_actor(&install,&actor.section,&mut scene,session.player.feet){Ok(v)=>actor_visual=Some(v),Err(e)=>eprintln!("XRAY_ACTOR_VISUAL_SKIP: {e}")}
            match install.actor_step_sounds(&actor.section){Ok(rows)=>surface_steps=rows,Err(e)=>eprintln!("XRAY_SURFACE_STEPS_FALLBACK: {e}")}
            match install.actor_condition(&actor.section){
                Ok(profile)=>{session.player.set_condition_profile(profile);println!("XRAY_ACTOR_CONDITION: section={}; jump_speed={}; authored=true",actor.section,profile.jump_speed);},
                Err(e)=>eprintln!("XRAY_ACTOR_CONDITION_FALLBACK: {e}"),
            }
        }else{eprintln!("XRAY_ACTOR_CONDITION_FALLBACK: no unique root actor");}
        campaign.objects=std::sync::Arc::new(data.objects);
        campaign.npc_dialogues=install.npc_dialogue_bindings(&data.npc_profiles);
        println!("XRAY_NPC_DIALOGUES: bound_npcs={}; dialogs={}; story_objects={}",campaign.npc_dialogues.by_npc.len(),campaign.npc_dialogues.dialogs.len(),campaign.story_objects.len());
        let machines=std::mem::take(&mut campaign.machines);
        for machine in machines{
            match campaign.validate_references(&machine){
                Ok(())=>campaign.machines.push(machine),
                Err(e)=>eprintln!("XRAY_CAMPAIGN_SKIP: {}: {e}",machine.id),
            }
        }
        println!("XRAY_CAMPAIGN_ZONES: {}; executable_machines={}",campaign.zones.len(),campaign.machines.len());
        println!("XRAY_LEVEL_CHANGERS: authored={}; enabled={}; transfer pending",campaign.changers.len(),campaign.changers.iter().filter(|c|c.enabled).count());
        for (id,c) in data.simulation.characters.iter().filter(|(_,c)|c.no_random){
            println!("XRAY_STORY_NPC_AUDIT: npc={id}; specific={}; job={:?}; scheme={:?}; dialogs={}; mechanic={}; npc_config={:?}",c.specific_id,data.simulation.job(*id).map(|j|j.name.as_str()),data.simulation.active_scheme(*id),campaign.npc_dialogues.by_npc.get(id).map_or(0,Vec::len),c.mechanic,c.npc_config);
        }
        for module in ["xr_conditions","xr_effects"]{
            println!("XRAY_RETAIL_LUA_MODULE: {module}; mounted={}",install.script_module_present(module));
        }
        inv.set_campaign(campaign);
        match (std::env::var("XRAY_CAMPAIGN_MODULES"),std::env::var("XRAY_CAMPAIGN_ENTRY")){
            (Ok(modules),Ok(entry))=>match install.campaign_program(&modules,&entry){
                Ok(program)=>{println!("XRAY_LUA_PROGRAM: modules={}; entry={}",program.modules.len(),program.entry);inv.set_lua_program(program);if let Ok(path)=std::env::var("XRAY_CAMPAIGN_UPDATE"){inv.set_lua_update(path);}if let Ok(path)=std::env::var("XRAY_NPC_EVENT"){inv.set_npc_callback(path);}},
                Err(e)=>eprintln!("XRAY_LUA_PROGRAM_SKIP: {e}"),
            },
            (Err(_),Err(_))=>{},
            _=>eprintln!("XRAY_LUA_PROGRAM_SKIP: both XRAY_CAMPAIGN_MODULES and XRAY_CAMPAIGN_ENTRY are required"),
        }
        report(0.66,"NPC models and animations")?;
        let mut live=crate::alife_preview::attach_with_progress(&install,data.simulation,&mut scene,session.player.feet,None,report)?;live.player_visual=actor_visual;
        report(0.68,"placed objects and grass")?;
        let doors=crate::objects::populate_mode(&install,&level,&mut scene,&mut session,true)?;
        println!("XRAY_SESSION: scene_meshes={}; estimated_scene_bytes={}; remaining_scene_bytes={}; doors={}",scene.meshes.len(),scene.estimated_bytes(),scene.remaining_bytes(),doors.len());
        report(0.73,"vegetation assets")?;
        let grass=match crate::detail_preview::create(&install,&level,quality,scene.remaining_bytes()){Ok(g)=>Some(g),Err(e)=>{eprintln!("XRAY_DETAILS: unavailable: {e}");None}};
        report(0.78,"weather and audio")?;
        let mut environment=crate::environment_preview::prepare(&install,&level,&cycle,hour,[None,None,None])?;
        environment.install_surface_steps(surface_steps,|bank,key|install.cache_sound(bank,key));
        report(0.88,"game interface")?;
        let mut config=ui(&install,&level,save.clone(),background.clone(),dialog.clone(),&inv.item_sections(),false)?;
        config.grass=grass;
        install.texture_cache_report();
        let inventory=inv.into_prepared()?;let environment=environment.into_prepared()?;
        report(0.94,"finalizing session")?;
        Ok(PreparedSession{scene,session,doors,live,inventory,environment,config})
    });
    xray_rust::render::gpu::play_deferred(config,DeferredLoader{prepare})
}
