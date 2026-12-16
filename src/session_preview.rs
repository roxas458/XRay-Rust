use xray_rust::{render::{Scene,Texture,gpu::ui::UiConfig,world::shrink},physics::Session,upstream::native::{Installation,decode_texture,MAX_RESOURCE}};
use std::path::PathBuf;
pub fn run(install:&Installation,level:&str,scene:&mut Scene,mut session:Session,quality:xray_rust::render::world::Quality,cycle:&str,hour:f32,save:PathBuf,background:Option<String>,dialog:Option<(String,String)>)->Result<(),String>{
    let inv=crate::item_world::attach(install,level,scene,session.player.feet)?;
    let data=install.load_alife(level)?;
    println!("XRAY_ALIFE_IMPORT: squads={}; generated={}; unresolved_squads={}; agents={}",data.squads,data.generated,data.unresolved_squads,data.simulation.agents.len());
    let live=crate::alife_preview::attach(install,data.simulation,scene,session.player.feet,None)?;
    let doors=crate::objects::populate_mode(install,level,scene,&mut session,true)?;
    println!("XRAY_SESSION: scene_meshes={}; estimated_scene_bytes={}; remaining_scene_bytes={}; doors={}",scene.meshes.len(),scene.estimated_bytes(),scene.remaining_bytes(),doors.len());
    let grass=match crate::detail_preview::create(install,level,quality,scene.remaining_bytes()){
        Ok(g)=>Some(g),Err(e)=>{eprintln!("XRAY_DETAILS: unavailable: {e}");None}
    };
    let env=crate::environment_preview::attach(install,level,cycle,hour,[None,None,None])?;
    let background=background.map(|p|->Result<Texture,String>{
        if !install.ui_paths().contains(&p){return Err("select an original UI DDS from list-ui".into());}
        let t=decode_texture(&install.read(&p,MAX_RESOURCE)?,0)?;
        shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},1024)
    }).transpose()?;
    let dialog=dialog.map(|(p,id)|install.dialogue(&p,&id)).transpose()?;
    let text_en=install.text_table("eng").unwrap_or_else(|e|{eprintln!("English text unavailable: {e}");Default::default()});
    let text_ru=install.text_table("rus").unwrap_or_else(|e|{eprintln!("Russian text unavailable: {e}");Default::default()});
    let retail=if std::env::var("XRAY_DISABLE_RETAIL_UI").as_deref()==Ok("1"){
        println!("XRAY_UI_STAGE: native fallback requested");None
    }else{
        Some(crate::retail_ui::load(install,&inv.item_sections(),level))
    };
    println!("XRAY_UI_STAGE: assets_ready; entering renderer");
    let config=UiConfig{level:level.into(),path:save,background,dialog,text_en,text_ru,grass,retail};
    let scene=std::mem::replace(scene,Scene{meshes:Vec::new()});
    xray_rust::render::gpu::play_session(scene,session,doors,live,inv,env,config)
}
