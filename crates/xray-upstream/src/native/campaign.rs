//! Import only explicit actor logic, task metadata and difficulty configuration.
use super::{Installation,err};
use xrf_ltx_project::{LtxProject,LtxProjectOptions};
use xray_script::campaign::{Runtime,Machine,Rule,TaskMeta,Difficulty,parse_branch};
use std::collections::BTreeMap;
impl Installation{
    pub fn campaign(&self,level:&str,graph:&xray_alife::GameGraph,level_id:u8)->Result<Runtime,String>{
        let mut out=Runtime::default();
        out.exits=xray_script::campaign::exits(graph,level_id);
        let configs=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let mut blocked=0usize;
        // Exact actor logic names only. Do not execute arbitrary NPC logic as actor logic.
        let short=match level{"zaton"=>"zat","jupiter"=>"jup","pripyat"=>"pri",v=>v};
        for relative in [format!("scripts\\{level}\\{short}_actor.ltx"),format!("scripts\\{level}\\actor.ltx"),format!("scripts\\{level}\\{short}_actor_logic.ltx")]{
            let Ok(c)=configs.config_path(&relative).and_then(|p|configs.read_resolution(&p))else{continue;};
            let Some(initial)=c.ltx.get_from("logic","active").map(str::trim).filter(|s|!s.is_empty())else{continue;};
            let mut states=BTreeMap::new();let blocked_before=blocked;
            for section in c.ltx.sections().filter(|s|s.contains('@')).take(128){
                let mut rules=Vec::new();
                if let Some(rows)=c.ltx.section(section){
                    for (key,value) in rows.iter(){
                        if rules.len()>=64{break;}
                        let (after,text)=if key.starts_with("on_info"){(None,value)}else if key.starts_with("on_timer"){
                            let Some((ms,rest))=value.split_once('|')else{blocked+=1;continue;};
                            let Ok(ms)=ms.trim().parse::<f32>()else{blocked+=1;continue;};(Some(ms/1000.),rest)
                        }else{if key.starts_with("on_"){blocked+=1;}continue;};
                        match parse_branch(text){Ok(branch)=>rules.push(Rule{branch,after}),Err(_)=>blocked+=1}
                    }
                }
                states.insert(section.to_owned(),rules);
            }
            let machine=Machine{id:format!("{short}_actor"),initial:initial.to_owned(),states};
            if blocked==blocked_before&&machine.validate().is_ok(){out.machines.push(machine);break;}else{blocked+=1;}
        }
        for path in self.story_catalog().tasks.into_iter().filter(|p|p.to_ascii_lowercase().contains(short)||p.to_ascii_lowercase().contains(level)).take(32){
            if let Ok(rows)=self.task_sections(&path){for t in rows.into_iter().take(1024){
                if out.tasks.len()>=8192{break;}
                out.tasks.entry(t.id.clone()).or_insert(TaskMeta{title:t.title.unwrap_or(t.id),description:t.description.unwrap_or_default(),target:t.target.unwrap_or_default()});
            }}
        }
        println!("XRAY_CAMPAIGN: actor_machines={}; task_metadata={}; graph_exits={}; unsupported_rules={blocked}",out.machines.len(),out.tasks.len(),out.exits.len());
        Ok(out)
    }
    pub fn difficulty_profile(&self,selection:u8)->Result<Difficulty,String>{
        let name=["novice","stalker","veteran","master"].get(selection as usize).ok_or("invalid difficulty")?;
        let config=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let config=config.system_ltx().map_err(err)?;
        let section=format!("actor_immunities_gd_{name}");
        let rows=config.ltx.section(&section).ok_or("original difficulty section unavailable")?;
        let mut factors=BTreeMap::new();
        for (key,value) in rows.iter().take(64){
            if let Ok(v)=value.trim().parse::<f32>(){if v.is_finite()&&(0.0..=100.).contains(&v){factors.insert(key.to_owned(),v);}}
        }
        if factors.is_empty(){return Err("no original difficulty factors".into());}
        Ok(Difficulty{name:(*name).into(),factors})
    }
}
