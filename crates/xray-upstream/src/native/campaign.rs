//! Import only explicit actor logic, task metadata and difficulty configuration.
use super::{Installation,err};
use xrf_ltx_project::{LtxProject,LtxProjectOptions};
use xray_script::campaign::{Runtime,Machine,Rule,TaskMeta,Difficulty,parse_branches};
use std::collections::BTreeMap;
impl Installation{
    pub fn campaign(&self,level:&str,graph:&xray_alife::GameGraph,level_id:u8,actor_custom_data:Option<&str>)->Result<Runtime,String>{
        let mut out=Runtime::default();
        out.exits=xray_script::campaign::exits(graph,level_id);
        let (info,disables)=self.info_portion_definitions();out.declared_info=std::sync::Arc::new(info);out.info_disables=std::sync::Arc::new(disables);
        let configs=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let mut blocked=0usize;
        // Exact actor logic names only. Do not execute arbitrary NPC logic as actor logic.
        let short=match level{"zaton"=>"zat","jupiter"=>"jup","pripyat"=>"pri",v=>v};
        let candidates=match actor_custom_data.map(actor_reference).transpose(){
            Ok(Some(Some(path)))=>vec![path],
            Ok(Some(None))|Ok(None)=>vec![format!("scripts\\{level}\\{short}_actor.ltx"),format!("scripts\\{level}\\actor.ltx"),format!("scripts\\{level}\\{short}_actor_logic.ltx")],
            Err(e)=>{eprintln!("XRAY_ACTOR_LOGIC_SKIP: {e}");vec![]}
        };
        for relative in candidates{
            let Ok(c)=configs.config_path(&relative).and_then(|p|configs.read_resolution(&p))else{continue;};
            let Some(initial)=c.ltx.get_from("logic","active").map(str::trim).filter(|s|!s.is_empty())else{continue;};
            let mut states=BTreeMap::new();let blocked_before=blocked;
            for section in c.ltx.sections().filter(|s|s.contains('@')){
                if states.len()>=128{blocked+=1;break;}
                let mut rules=Vec::new();
                if let Some(rows)=c.ltx.section(section){
                    for (key,value) in rows.iter(){
                        if rules.len()>=64{blocked+=1;break;}
                        let mut zone_gate=None;
                        let (after,text)=if key.starts_with("on_info"){(None,value)}else if key.starts_with("on_actor_in_zone")||key.starts_with("on_actor_not_in_zone"){
                            let Some((zone,rest))=value.split_once('|')else{blocked+=1;continue;};
                            let zone=zone.trim();
                            if zone.is_empty()||zone.len()>240||!zone.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'@'||b==b'.'){blocked+=1;continue;}
                            zone_gate=Some((zone.to_owned(),key.starts_with("on_actor_in_zone")));(None,rest)
                        }else if key.starts_with("on_timer"){
                            let Some((ms,rest))=value.split_once('|')else{blocked+=1;continue;};
                            let Ok(ms)=ms.trim().parse::<f32>()else{blocked+=1;continue;};(Some(ms/1000.),rest)
                        }else{if key.starts_with("on_"){blocked+=1;}continue;};
                        match parse_branches(text){
                            Ok(branches) if rules.len()+branches.len()<=64=>{
                                rules.extend(branches.into_iter().map(|mut branch|{
                                    if let Some(zone)=&zone_gate{branch.zones.push(zone.clone());}
                                    Rule{branch,after}
                                }));
                            },
                            _=>blocked+=1,
                        }
                    }
                }
                states.insert(section.to_owned(),rules);
            }
            let machine=Machine{id:format!("{short}_actor"),initial:initial.to_owned(),states};
            if blocked==blocked_before&&machine.validate().is_ok(){println!("XRAY_ACTOR_LOGIC: {relative}");out.machines.push(machine);break;}else{blocked+=1;}
        }
        let mut task_rows=BTreeMap::<String,BTreeMap<String,String>>::new();let mut conflicts=std::collections::BTreeSet::new();
        for path in self.story_catalog().tasks.into_iter().filter(|p|{let p=p.to_ascii_lowercase();p.contains(short)||p.contains(level)||p.ends_with("\\task_manager.ltx")}).take(32){
            if let Ok(rows)=self.task_sections(&path){for t in rows.into_iter().take(1024){
                if out.tasks.len()>=8192{break;}
                if task_rows.get(&t.id).is_some_and(|old|old!=&t.rows){conflicts.insert(t.id.clone());}else{task_rows.insert(t.id.clone(),t.rows.clone());}
                if let Some(callback)=t.status_functor.as_ref().filter(|v|!v.trim().is_empty()){out.task_status_callbacks.entry(t.id.clone()).or_insert_with(||callback.clone());}
                out.tasks.entry(t.id.clone()).or_insert(TaskMeta{title:t.title.unwrap_or(t.id),description:t.description.unwrap_or_default(),target:t.target.unwrap_or_default()});
            }}
        }
        for (id,rows) in task_rows{
            if conflicts.contains(&id){out.task_status_callbacks.remove(&id);eprintln!("XRAY_TASK_PLAN_SKIP: {id}: ambiguous definitions");continue;}
            match xray_script::campaign::tasks::TaskPlan::parse(&rows){Ok(Some(plan))=>{out.task_plans.insert(id,plan);},Ok(None)=>{},Err(e)=>eprintln!("XRAY_TASK_PLAN_SKIP: {id}: {e}")}
        }
        println!("XRAY_NATIVE_TASK_PLANS: {}",out.task_plans.len());
        println!("XRAY_CAMPAIGN: actor_machines={}; task_metadata={}; graph_exits={}; unsupported_rules={blocked}",out.machines.len(),out.tasks.len(),out.exits.len());
        println!("XRAY_QUEST_CATALOG: declared_info={}; status_functors={} (selected Lua bridge only)",out.declared_info.len(),out.task_status_callbacks.len());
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


/// Only accept an explicit [logic] cfg reference to a mounted script LTX.
/// Inline state logic needs the full LTX project reader, so do not substitute
/// an unrelated guessed file when such a declaration is present.
fn actor_reference(data:&str)->Result<Option<String>,String>{
    if data.len()>128*1024{return Err("actor custom data too large".into());}
    let mut group="";let mut inline=false;let mut result=None;
    for line in data.lines(){
        let l=line.split(';').next().unwrap_or("").trim();
        if l.starts_with('[')&&l.ends_with(']'){group=&l[1..l.len()-1];continue;}
        if group!="logic"{continue;}
        let Some((key,value))=l.split_once('=')else{continue;};
        match key.trim(){
            "active"=>inline=true,
            "cfg"=>{
                let p=value.trim().trim_matches('"').replace('/',"\\").to_ascii_lowercase();
                let p=p.strip_prefix("configs\\").unwrap_or(&p);
                if !p.starts_with("scripts\\")||!p.ends_with(".ltx")||p.contains(':')||p.split('\\').any(|s|s.is_empty()||s=="."||s==".."){return Err("invalid actor logic reference".into());}
                if result.replace(p.to_owned()).is_some(){return Err("multiple actor cfg references".into());}
            },_=>{}
        }
    }
    if inline&&result.is_none(){return Err("inline actor logic not yet supported".into());}
    Ok(result)
}
#[cfg(test)]
mod actor_ref_tests{
    use super::*;
    #[test]fn authored_reference(){assert_eq!(actor_reference("[logic]\ncfg = scripts/zaton/intro.ltx").unwrap().as_deref(),Some("scripts\\zaton\\intro.ltx"));}
    #[test]fn invalid_reference(){assert!(actor_reference("[logic]\ncfg = scripts/../a.ltx").is_err());assert!(actor_reference("[logic]\nactive=sr_idle@intro").is_err());}
}
