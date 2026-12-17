//! Read-only story data bridge. No automatic execution of original scripts.
use super::{Installation,err};
use std::collections::BTreeMap;
use xray_script::{Effect,dialogue::{Dialog,Gate,Phrase}};
use xrf_dialog::{DialogFile,DialogElement,DialogElementKind as K};
use xrf_vfs::XrayAssetType;
use xrf_ltx_project::{LtxProject,LtxProjectOptions};
use xrf_xml::XmlEngineSource;

#[derive(Default)]
pub struct Catalog{pub scripts:Vec<String>,pub dialogues:Vec<String>,pub tasks:Vec<String>,pub info:Vec<String>}
fn leaf(path:&str)->&str{path.rsplit(['\\','/']).next().unwrap_or(path)}
fn norm(path:&str)->String{path.replace('/',"\\").to_ascii_lowercase()}
fn fields(elements:&[DialogElement])->(Gate,Vec<Effect>){
    let mut gate=Gate::default();let mut effects=Vec::new();
    for e in elements{
        let value=e.get_value().trim().to_owned();
        match e.get_kind(){
            K::HasInfo=>gate.required.push(value),
            K::DontHasInfo=>gate.absent.push(value),
            K::GiveInfo=>effects.push(Effect::Give(value)),
            K::DisableInfo=>effects.push(Effect::Remove(value)),
            K::Text|K::Next|K::IsFinal=>{},
            _=>gate.unsupported.push(format!("{}: {}",e.get_name(),value)),
        }
    }(gate,effects)
}
impl Installation{
    pub fn story_catalog(&self)->Catalog{
        let mut c=Catalog::default();
        for a in self.search.list_assets(XrayAssetType::Script){c.scripts.push(a.get_logical_path().as_str().to_owned());}
        for a in self.search.list_files(){
            let p=a.get_logical_path().as_str();let n=norm(p);let file=leaf(&n);
            if n.starts_with("configs\\gameplay\\")&&file.starts_with("dialog")&&file.ends_with(".xml"){c.dialogues.push(p.into());}
            if n.starts_with("configs\\gameplay\\")&&file.starts_with("info_")&&file.ends_with(".xml"){c.info.push(p.into());}
            if n.starts_with("configs\\")&&file.ends_with(".ltx")&&(file.contains("task")||file.starts_with("tm_")||n.contains("\\task\\")){c.tasks.push(p.into());}
        }
        for v in [&mut c.scripts,&mut c.dialogues,&mut c.tasks,&mut c.info]{v.sort();v.dedup();}
        c
    }
    pub fn script_bytes(&self,reference:&str)->Result<(String,Vec<u8>),String>{
        let r=self.search.resolve(XrayAssetType::Script,reference).map_err(err)?;
        let p=r.get_asset().ok_or("script not found")?.get_logical_path().as_str().to_owned();
        let data=self.read(&p,2*1024*1024)?;Ok((p,data))
    }
    pub fn dialog_file(&self,path:&str)->Result<DialogFile,String>{
        let p=norm(path);if !p.starts_with("configs\\gameplay\\")||!p.ends_with(".xml"){return Err("expected gameplay dialog XML path".into());}
        let bytes=self.read(path,8*1024*1024)?;
        let text=XmlEngineSource::decode(&bytes).map_err(err)?;
        if !text.lines().any(|l|l.trim_start().starts_with("#include")){return DialogFile::read_from_bytes(&bytes).map_err(err);}
        let mut budget=0usize;
        let expanded=expand_dialog(&p,&mut |path|{
            XmlEngineSource::decode(&self.read(path,8*1024*1024)?).map_err(err)
        },&mut std::collections::BTreeSet::new(),&mut budget,0)?;
        DialogFile::read_from_bytes(expanded.as_bytes()).map_err(err)
    }
    pub fn dialogue(&self,path:&str,id:&str)->Result<Dialog,String>{
        let file=self.dialog_file(path)?;
        Self::dialog_from_file(&file,id)
    }
    fn dialog_from_file(file:&DialogFile,id:&str)->Result<Dialog,String>{
        let source=file.find_dialog(id).ok_or("dialog not found")?;
        let (gate,entry_effects)=fields(source.get_elements());
        let mut phrases=BTreeMap::new();
        for p in source.get_phrases(){
            let (gate,effects)=fields(p.get_elements());
            let phrase=Phrase{id:p.get_id().to_owned(),text:p.get_text().map(str::to_owned),next:p.list_next().into_iter().map(str::to_owned).collect(),gate,effects,final_line:p.is_final()};
            if phrases.insert(phrase.id.clone(),phrase).is_some(){return Err("duplicate phrase id".into());}
        }
        let d=Dialog{id:id.into(),gate,entry_effects,phrases};d.validate()?;Ok(d)
    }
    pub fn text_table(&self,language:&str)->Result<BTreeMap<String,String>,String>{
        if language.is_empty()||language.len()>24||!language.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid language".into());}
        let prefix=format!("configs\\text\\{}\\",language.to_ascii_lowercase());
        let mut table=BTreeMap::new();let mut total=0usize;
        let mut paths=self.search.list_files().iter().map(|a|a.get_logical_path().as_str().to_owned()).filter(|p|norm(p).starts_with(&prefix)&&norm(p).ends_with(".xml")).collect::<Vec<_>>();
        paths.sort();
        for p in paths.into_iter().take(1024){
            let data=self.read(&p,8*1024*1024)?;
            total=total.checked_add(data.len()).ok_or("text budget overflow")?;
            if total>64*1024*1024{return Err("translation input budget exceeded".into());}
            let text=XmlEngineSource::decode(&data).map_err(err)?;
            match super::retail_compat::translation_entries(&text){
                Ok((rows,n,skipped))=>{
                    if n>0||skipped>0{println!("XRAY_XML_RECOVERY: {p}; repaired={n}; skipped_entries={skipped}; recovered={}",rows.len());}
                    for (id,value) in rows{
                        if table.len()>=100_000&&!table.contains_key(&id){return Err("translation key budget exceeded".into());}
                        table.insert(id,value);
                    }
                },
                Err(e)=>eprintln!("translation XML skipped {p}: {e}"),
            }
        }
        Ok(table)
    }
    /// Read declarations, not starting flags. An XML declaration must not
    /// implicitly grant an info portion or execute its callbacks.
    pub fn info_portion_catalog(&self)->std::collections::BTreeSet<String>{
        let mut out=std::collections::BTreeSet::new();let mut total=0usize;
        for path in self.story_catalog().info.into_iter().take(256){
            let Ok(bytes)=self.read(&path,8*1024*1024)else{continue;};total+=bytes.len();if total>32*1024*1024{break;}
            let Ok(source)=XmlEngineSource::decode(&bytes)else{continue;};
            let Ok((doc,_))=super::retail_compat::parse_xml(&source)else{continue;};
            for id in doc.elements_named("info_portion").filter_map(|n|n.find_attribute("id")).filter(|id|character_id(id)){
                if out.len()>=32768{break;}out.insert(id.to_owned());
            }
        }out
    }
    pub fn task_sections(&self,path:&str)->Result<Vec<TaskConfig>,String>{
        let path=norm(path);let relative=path.strip_prefix("configs\\").ok_or("expected configs path")?;
        if !relative.ends_with(".ltx"){return Err("expected LTX".into());}
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let entry=project.config_path(relative).map_err(err)?;
        let config=project.read_resolution(&entry).map_err(err)?;
        let mut result=Vec::new();
        for section in config.ltx.sections().take(32768){
            let get=|key|config.ltx.get_from(section,key).map(str::to_owned);
            let title=get("title");let description=get("descr").or_else(||get("description"));
            let target=get("target");let status=get("status_functor");
            if title.is_none()&&description.is_none()&&status.is_none(){continue;}
            let rows=config.ltx.section(section).map(|s|s.iter().map(|(k,v)|(k.to_owned(),v.to_owned())).collect::<BTreeMap<String,String>>()).unwrap_or_default();
            result.push(TaskConfig{id:section.into(),title,description,target,status_functor:status,rows});
        }
        Ok(result)
    }
}
#[derive(Debug)]
pub struct TaskConfig{pub id:String,pub title:Option<String>,pub description:Option<String>,pub target:Option<String>,pub status_functor:Option<String>,pub rows:BTreeMap<String,String>}


pub(super) fn expand_dialog(path:&str,read:&mut dyn FnMut(&str)->Result<String,String>,stack:&mut std::collections::BTreeSet<String>,budget:&mut usize,depth:usize)->Result<String,String>{
    if depth>16||!stack.insert(path.to_owned()){return Err("recursive dialogue include".into());}
    let source=read(path)?;*budget=budget.checked_add(source.len()).ok_or("dialogue include overflow")?;
    if *budget>8*1024*1024{return Err("dialogue include budget".into());}
    let mut out=String::new();
    for line in source.lines(){
        let l=line.trim_start();
        if let Some(rest)=l.strip_prefix("#include"){
            let name=rest.trim().strip_prefix('"').and_then(|v|v.split_once('"')).map(|(v,_)|norm(v)).ok_or("invalid dialogue include")?;
            if !name.ends_with(".xml")||name.contains(':')||name.split('\\').any(|v|v.is_empty()||v=="."||v==".."){return Err("invalid dialogue include path".into());}
            let child=if name.starts_with("gameplay\\"){format!("configs\\{name}")}else if name.starts_with("configs\\gameplay\\"){name}else{format!("{}\\{name}",path.rsplit_once('\\').ok_or("invalid parent")?.0)};
            out.push_str(&expand_dialog(&child,read,stack,budget,depth+1)?);out.push('\n');
        }else if depth==0||!l.starts_with("<?xml"){out.push_str(line);out.push('\n');}
    }
    stack.remove(path);Ok(out)
}
#[cfg(test)]
mod dialogue_include_tests{
    use super::*;
    #[test]fn local_include(){let mut n=0;let s=expand_dialog("configs\\gameplay\\a.xml",&mut |p|Ok(if p.ends_with("a.xml"){"<root>\n#include \"b.xml\"\n</root>"}else{"<dialog/>"}.into()),&mut Default::default(),&mut n,0).unwrap();assert!(s.contains("<dialog/>"));}
    #[test]fn cycle(){assert!(expand_dialog("configs\\gameplay\\a.xml",&mut |_|Ok("#include \"a.xml\"".into()),&mut Default::default(),&mut 0,0).is_err());}
}

fn character_id(s:&str)->bool{!s.is_empty()&&s.len()<=256&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'.'||b==b'@')}
fn insert_unique<T:PartialEq>(map:&mut BTreeMap<String,T>,ambiguous:&mut std::collections::BTreeSet<String>,id:&str,value:T){
    if !character_id(id)||ambiguous.contains(id){return;}
    // Identical declarations can occur in mounted/expanded resources.
    // Only conflicting authored values are ambiguous.
    if let Some(old)=map.get(id){
        if old!=&value{map.remove(id);ambiguous.insert(id.to_owned());}
    }else{map.insert(id.to_owned(),value);}
}
impl Installation{
    /// Resolve explicit or previously selected authored character IDs.
    /// Import start_dialog then actor_dialog, never guessed dialogue names.
    pub fn npc_dialogue_bindings(&self,profiles:&BTreeMap<u32,(String,String)>)->xray_script::dialogue::Bindings{
        use std::collections::BTreeSet;
        let mut characters=BTreeMap::<String,Vec<String>>::new();let mut aliases=BTreeMap::<String,String>::new();
        let mut ambiguous_chars=BTreeSet::new();let mut ambiguous_profiles=BTreeSet::new();let mut bytes=0usize;
        let mut paths=self.mounted_paths().into_iter().filter(|p|{let n=norm(p);n.starts_with("configs\\gameplay\\")&&n.ends_with(".xml")&&(leaf(&n).starts_with("character_desc")||leaf(&n).starts_with("npc_profile"))}).collect::<Vec<_>>();
        paths.sort();paths.dedup();
        for path in paths.into_iter().take(128){
            let Ok(data)=self.read(&path,8*1024*1024)else{continue;};
            bytes+=data.len();if bytes>32*1024*1024{break;}
            let doc=match self.character_document(&path,&data){Ok(v)=>v,Err(e)=>{eprintln!("XRAY_NPC_DIALOGUE_XML_SKIP: {path}: {e}");continue;}};
            for c in doc.elements_named("specific_character"){
                let Some(id)=c.find_attribute("id")else{continue;};
                let mut seen=BTreeSet::new();
                let ids=c.children_named("start_dialog").chain(c.children_named("actor_dialog")).map(|v|v.get_text().trim()).filter(|v|character_id(v)&&seen.insert((*v).to_owned())).take(64).map(str::to_owned).collect();
                insert_unique(&mut characters,&mut ambiguous_chars,id,ids);
            }
            for c in doc.elements_named("character"){
                let Some(id)=c.find_attribute("id")else{continue;};
                let choices=c.children_named("specific_character").map(|v|v.get_text().trim()).collect::<Vec<_>>();
                if choices.len()==1&&character_id(choices[0]){insert_unique(&mut aliases,&mut ambiguous_profiles,id,choices[0].to_owned());}
            }
        }
        let mut out=xray_script::dialogue::Bindings::default();let mut needed=BTreeSet::new();
        let mut missing=0;let mut empty=0;let mut alias_hits=0;
        for (npc,(specific,profile)) in profiles.iter().take(128){
            let specific=specific.trim().trim_matches('"');let profile=profile.trim().trim_matches('"');
            let ids=characters.get(specific).or_else(||{
                if !specific.is_empty(){return None;}
                // Only fall back to an exact authored profile alias when the
                // specific identifier is absent, never when it has no dialogs.
                let ids=aliases.get(profile).and_then(|id|characters.get(id)).or_else(||characters.get(profile));
                if ids.is_some(){alias_hits+=1;}ids
            });
            let Some(ids)=ids else{missing+=1;continue;};
            if ids.is_empty(){empty+=1;continue;}
            needed.extend(ids.iter().cloned());out.by_npc.insert(*npc,ids.clone());
        }
        println!("XRAY_NPC_DIALOGUE_ID_AUDIT: unmatched={missing}; empty={empty}; exact_profile_fallbacks={alias_hits}; ambiguous={}",ambiguous_chars.len());
        println!("XRAY_NPC_DIALOGUE_RESOLUTION: profiles={}; matched_npcs={}; requested_dialogs={}; character_records={}",profiles.len(),out.by_npc.len(),needed.len(),characters.len());
        if needed.is_empty(){return out;}
        // Parse each candidate once; retain only required IDs. Conflicting
        // definitions from different files are removed rather than selected.
        let mut ambiguous=BTreeSet::new();let mut inspected=0usize;
        for path in self.story_catalog().dialogues.into_iter().take(128){
            let Some(size)=self.search.read_size(&path)else{continue;};
            inspected=inspected.saturating_add(size as usize);if inspected>64*1024*1024{break;}
            let file=match self.dialog_file(&path){Ok(v)=>v,Err(e)=>{eprintln!("XRAY_DIALOG_XML_SKIP: {path}: {e}");continue;}};
            for id in needed.iter().take(512){
                if file.find_dialog(id).is_none()||ambiguous.contains(id){continue;}
                if let Ok(dialog)=Self::dialog_from_file(&file,id){
                    if let Some(old)=out.dialogs.get(id){
                        // Expanded include files can contain the same authored definition.
                        if format!("{old:?}")!=format!("{dialog:?}"){out.dialogs.remove(id);ambiguous.insert(id.clone());}
                    }else{out.dialogs.insert(id.clone(),dialog);}
                }
            }
        }
        out.by_npc.retain(|_,ids|{ids.retain(|id|out.dialogs.contains_key(id));!ids.is_empty()});
        out
    }
}
#[cfg(test)]
mod binding_import_tests{
    use super::*;
    #[test]fn identical_character_records_keep_binding(){
        let mut m=BTreeMap::new();let mut a=std::collections::BTreeSet::new();
        insert_unique(&mut m,&mut a,"npc",vec!["intro","trade"]);
        insert_unique(&mut m,&mut a,"npc",vec!["intro","trade"]);
        assert_eq!(m.get("npc"),Some(&vec!["intro","trade"]));assert!(a.is_empty());
    }
    #[test]fn ambiguous_character_is_removed(){
        let mut m=BTreeMap::new();let mut a=std::collections::BTreeSet::new();
        insert_unique(&mut m,&mut a,"npc","first");insert_unique(&mut m,&mut a,"npc","second");insert_unique(&mut m,&mut a,"npc","third");
        assert!(!m.contains_key("npc"));
    }
}

/// Explicit module list, exact local mounted scripts only. This does not
/// guess the original startup module or execute scripts during asset loading.
impl Installation{
    /// Inspect exact mounted original module names without executing them.
    pub fn script_module_present(&self,module:&str)->bool{
        if !xray_script::lua::persistent::name(module){return false;}
        let logical=format!("scripts\\{module}.script");
        self.story_catalog().scripts.iter().filter(|p|norm(p)==norm(&logical)).count()==1
    }
    pub fn campaign_program(&self,modules:&str,entry:&str)->Result<xray_script::lua::persistent::Program,String>{
        use xray_script::lua::persistent::{Program,Source};
        let catalog=self.story_catalog();
        let mut sources=Vec::new();let mut visiting=std::collections::BTreeSet::new();let mut done=std::collections::BTreeSet::new();let mut total=0usize;
        fn visit(install:&Installation,catalog:&Catalog,module:&str,sources:&mut Vec<Source>,visiting:&mut std::collections::BTreeSet<String>,done:&mut std::collections::BTreeSet<String>,total:&mut usize)->Result<(),String>{
            use xray_script::lua::persistent::{name,literal_dependencies};
            if !name(module){return Err("invalid campaign module name".into());}
            if done.contains(module){return Ok(());}
            if visiting.len()+done.len()>=32||!visiting.insert(module.to_owned()){return Err("module dependency cycle or budget".into());}
            let logical=format!("scripts\\{module}.script");
            let mut matches=catalog.scripts.iter().filter(|p|norm(p)==norm(&logical));
            let path=matches.next().ok_or_else(||format!("mounted module not found: {module}"))?;
            if matches.next().is_some(){return Err("ambiguous mounted module".into());}
            let bytes=install.read(path,2*1024*1024)?;*total+=bytes.len();if *total>8*1024*1024{return Err("campaign module budget exceeded".into());}
            for dependency in literal_dependencies(&bytes){visit(install,catalog,&dependency,sources,visiting,done,total)?;}
            visiting.remove(module);done.insert(module.to_owned());sources.push(Source{name:module.to_owned(),bytes});Ok(())
        }
        for module in modules.split(',').map(str::trim){visit(self,&catalog,module,&mut sources,&mut visiting,&mut done,&mut total)?;}
        let program=Program{modules:sources,entry:entry.trim().to_owned()};program.validate()?;Ok(program)
    }
}
