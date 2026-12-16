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
            if n.starts_with("configs\\")&&file.ends_with(".ltx")&&(file.contains("task")||n.contains("\\task\\")){c.tasks.push(p.into());}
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
        // Includes need engine-relative expansion. Refuse rather than silently omit.
        let text=XmlEngineSource::decode(&bytes).map_err(err)?;
        if text.lines().any(|l|l.trim_start().starts_with("#include")){return Err("dialog XML includes require expanded project reader".into());}
        DialogFile::read_from_bytes(&bytes).map_err(err)
    }
    pub fn dialogue(&self,path:&str,id:&str)->Result<Dialog,String>{
        let file=self.dialog_file(path)?;
        let source=file.find_dialog(id).ok_or("dialog not found")?;
        let (mut gate,effects)=fields(source.get_elements());
        if !effects.is_empty(){gate.unsupported.push("dialog-level effects".into());}
        let mut phrases=BTreeMap::new();
        for p in source.get_phrases(){
            let (gate,effects)=fields(p.get_elements());
            let phrase=Phrase{id:p.get_id().to_owned(),text:p.get_text().map(str::to_owned),next:p.list_next().into_iter().map(str::to_owned).collect(),gate,effects,final_line:p.is_final()};
            if phrases.insert(phrase.id.clone(),phrase).is_some(){return Err("duplicate phrase id".into());}
        }
        let d=Dialog{id:id.into(),gate,phrases};d.validate()?;Ok(d)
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
            result.push(TaskConfig{id:section.into(),title,description,target,status_functor:status});
        }
        Ok(result)
    }
}
#[derive(Debug)]
pub struct TaskConfig{pub id:String,pub title:Option<String>,pub description:Option<String>,pub target:Option<String>,pub status_functor:Option<String>}
