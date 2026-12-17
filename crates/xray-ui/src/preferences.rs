//! Independent, bounded user preferences; no changes to retail user.ltx.
use crate::Settings;
use serde::{Serialize,Deserialize};
use std::{path::{Path,PathBuf},io::{Read,Write}};
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize,Default)]
pub enum Renderer{#[default] Forward,Deferred,Hdr}
impl Renderer{
    pub const ALL:[Self;3]=[Self::Forward,Self::Deferred,Self::Hdr];
    pub fn label(self)->&'static str{match self{Self::Forward=>"Forward",Self::Deferred=>"Deferred (experimental)",Self::Hdr=>"Deferred + HDR (experimental)"}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize,Default)]
pub enum Resolution{#[default] Default,R1280x720,R1366x768,R1600x900,R1920x1080,R2560x1440}
impl Resolution{
    pub const ALL:[Self;6]=[Self::Default,Self::R1280x720,Self::R1366x768,Self::R1600x900,Self::R1920x1080,Self::R2560x1440];
    pub fn size(self)->Option<(u32,u32)>{match self{Self::Default=>None,Self::R1280x720=>Some((1280,720)),Self::R1366x768=>Some((1366,768)),Self::R1600x900=>Some((1600,900)),Self::R1920x1080=>Some((1920,1080)),Self::R2560x1440=>Some((2560,1440))}}
    pub fn label(self)->&'static str{match self{Self::Default=>"Default / Auto",Self::R1280x720=>"1280 × 720",Self::R1366x768=>"1366 × 768",Self::R1600x900=>"1600 × 900",Self::R1920x1080=>"1920 × 1080",Self::R2560x1440=>"2560 × 1440"}}
}
pub const EFFECTS:[(&str,&str,&str);16]=[
    ("XRAY_PARALLAX","Parallax mapping","Параллакс"),("XRAY_CSM","Sun cascades","Каскады солнца"),("XRAY_LOCAL_SHADOWS","Local shadows","Локальные тени"),("XRAY_ATMOSPHERE","Atmosphere","Атмосфера"),("XRAY_SSAO","SSAO","SSAO"),("XRAY_SSAO_HIGH","High SSAO","Улучшенный SSAO"),("XRAY_SSR","SSR","Отражения SSR"),("XRAY_WATER_SSR","Water SSR","Отражения воды"),("XRAY_WATER_REFRACTION","Water refraction","Преломление воды"),("XRAY_WET_SURFACES","Wet surfaces","Мокрые поверхности"),("XRAY_PUDDLES","Puddles","Лужи"),("XRAY_RAIN_OCCLUSION","Rain occlusion","Защита от дождя"),("XRAY_PBR","PBR","PBR"),("XRAY_IBL","IBL","IBL"),("XRAY_SSGI","SSGI","SSGI"),("XRAY_LIGHT_PROBES","Light probes","Локальное освещение")];
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq,Default)]
#[serde(default,deny_unknown_fields)]
pub struct Graphics{pub renderer:Renderer,pub resolution:Resolution,pub fullscreen:bool,pub effects:[bool;16]}
impl Graphics{
    pub fn from_environment()->Self{
        let enabled=|k:&str|std::env::var(k).as_deref()==Ok("1");
        Self{renderer:if enabled("XRAY_HDR")||enabled("XRAY_SSR")||enabled("XRAY_WATER_SSR")||enabled("XRAY_WATER_REFRACTION")||enabled("XRAY_SSGI"){Renderer::Hdr}else if enabled("XRAY_DEFERRED")||enabled("XRAY_SSAO")||enabled("XRAY_SSAO_HIGH"){Renderer::Deferred}else{Renderer::Forward},effects:std::array::from_fn(|i|enabled(EFFECTS[i].0)),..Default::default()}
    }
    pub fn environment(&self)->Vec<(&'static str,bool)>{
        let deferred=self.renderer!=Renderer::Forward;
        let mut flags=vec![("XRAY_DEFERRED",deferred),("XRAY_HDR",self.renderer==Renderer::Hdr)];
        for (i,(key,_,_)) in EFFECTS.iter().enumerate(){flags.push((*key,deferred&&self.effects[i]));}
        flags
    }
}
#[derive(Clone,Debug,Serialize,Deserialize,Default)]
#[serde(default,deny_unknown_fields)]
pub struct Preferences{pub settings:Settings,pub graphics:Graphics}
pub fn path(base:&Path)->PathBuf{base.with_extension("xrsettings.json")}
pub fn read(base:&Path)->Result<Preferences,String>{
    let mut bytes=Vec::new();std::fs::File::open(path(base)).map_err(|e|e.to_string())?.take(16385).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()>16384{return Err("settings exceed byte budget".into());}
    let p:Preferences=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;p.settings.validate()?;Ok(p)
}
pub fn write(base:&Path,p:&Preferences)->Result<(),String>{p.settings.validate()?;write_bytes(&path(base),&serde_json::to_vec_pretty(p).map_err(|e|e.to_string())?)}
pub(crate) fn write_bytes(path:&Path,bytes:&[u8])->Result<(),String>{
    static SEQUENCE:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
    let id=SEQUENCE.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
    let mut tmp=path.as_os_str().to_os_string();tmp.push(format!(".tmp-{}-{id}",std::process::id()));let tmp=PathBuf::from(tmp);
    let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e|e.to_string())?;
    let result=(||{f.write_all(bytes)?;f.sync_all()?;drop(f);std::fs::rename(&tmp,path)})();
    if result.is_err(){let _=std::fs::remove_file(&tmp);}result.map_err(|e|e.to_string())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn replacement_and_stale_temp_do_not_block_write(){let dir=std::env::temp_dir().join(format!("xray-prefs-055-{}-{:?}",std::process::id(),std::thread::current().id()));std::fs::create_dir_all(&dir).unwrap();let path=dir.join("profile.json");std::fs::write(dir.join("profile.json.tmp"),b"old").unwrap();write_bytes(&path,b"first").unwrap();write_bytes(&path,b"second").unwrap();assert_eq!(std::fs::read(&path).unwrap(),b"second");std::fs::remove_dir_all(dir).unwrap();}
    #[test]fn forward_disables_deferred_effects(){let mut g=Graphics::default();g.effects.fill(true);assert!(g.environment().iter().all(|(_,v)|!*v));}
    #[test]fn preferences_roundtrip(){let mut p=Preferences::default();p.graphics.renderer=Renderer::Hdr;p.graphics.resolution=Resolution::R1920x1080;let q:Preferences=serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();assert_eq!(p.graphics,q.graphics);assert!(q.settings.validate().is_ok());}
}
