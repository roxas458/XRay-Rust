#![forbid(unsafe_code)]
use serde::{Serialize,Deserialize};
use std::{fs,path::Path};
use xray_core::bounded_io::{BoundedBytes,read_bounded};
use xray_game::inventory::InventorySave;
use xray_script::StorySave;
#[cfg(feature="gui")]
pub mod panels;
pub const FORMAT:u32=2;
pub const MAX_SAVE:usize=24*1024*1024;
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum Language{English,Russian}
impl Language{pub fn text<'a>(self,en:&'a str,ru:&'a str)->&'a str{if self==Self::Russian{ru}else{en}}}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings{pub language:Language,pub vsync:bool,pub sensitivity:f32,pub volume:f32}
impl Default for Settings{fn default()->Self{Self{language:Language::Russian,vsync:true,sensitivity:1.,volume:0.65}}}
impl Settings{pub fn validate(&self)->Result<(),String>{
    if !self.sensitivity.is_finite()||!(0.2..=3.).contains(&self.sensitivity)||!self.volume.is_finite()||!(0.0..=1.).contains(&self.volume){return Err("invalid settings".into());}Ok(())
}}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Save{
    pub format:u32,pub level:String,pub cycle:String,pub feet:[f32;3],pub yaw:f32,pub pitch:f32,pub health:f32,pub stamina:f32,pub time:f32,
    #[serde(default)]
    pub radiation:f32,
    pub inventory:InventorySave,pub story:StorySave,
    #[serde(default)]
    pub campaign_timers:xray_script::campaign::TimerSave,
    pub npc_nodes:Vec<(u32,u32,f32)>,
    #[serde(default)]
    pub npc_logic:Vec<(u32,String,String,f32)>,
    #[serde(default)]
    pub npc_game_timers:Vec<(u32,f32)>,
    #[serde(default)]
    pub npc_animations:Vec<(u32,String,String,f32,bool)>,
    #[serde(default)]
    pub npc_graph_cycles:Vec<(u32,u32)>,
    #[serde(default)]
    pub npc_exits:Vec<(u32,String,String,String,f32)>,
    #[serde(default)]
    pub npc_channels:Vec<SavedChannel>,
    #[serde(default)]
    pub npc_motion:Vec<(u32,u32,u32,f32,Option<(bool,f32)>)>,pub settings:Settings,
    pub crouched:bool,pub doors:Vec<(u32,bool)>,
}
/// NPC, clip, normalized phase, loop, weight, current vs outgoing.
pub type SavedChannel=(u32,String,f32,bool,f32,bool);
impl Save{
    pub fn validate(&self)->Result<(),String>{
        if self.format!=FORMAT||self.level.is_empty()||self.level.len()>80||!self.level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')||self.cycle.len()>256||
        self.feet.iter().any(|v|!v.is_finite()||v.abs()>1.0e6)||!self.yaw.is_finite()||!self.pitch.is_finite()||self.pitch.abs()>1.45||
        !self.health.is_finite()||!(0.0..=1.).contains(&self.health)||!self.stamina.is_finite()||!(0.0..=1.).contains(&self.stamina)||
        !self.radiation.is_finite()||!(0.0..=1.).contains(&self.radiation)||
        !self.time.is_finite()||!(0.0..86400.).contains(&self.time)||self.npc_nodes.len()>128{return Err("unsupported or invalid save".into());}
        if !self.campaign_timers.elapsed.is_finite()||!(0.0..0.25).contains(&self.campaign_timers.elapsed)||self.campaign_timers.states.len()>128||self.campaign_timers.states.iter().any(|(id,state,age)|id.is_empty()||state.is_empty()||id.len()>256||state.len()>256||!age.is_finite()||*age<0.||*age>1.0e9){return Err("invalid campaign timer data".into());}
        self.inventory.validate_metadata()?;
        // Reject corrupt story payloads before advertising a slot as loadable.
        xray_script::Story::default().restore(&self.story)?;
        let mut campaign_ids=std::collections::BTreeSet::new();
        if self.campaign_timers.states.iter().any(|(id,_,_)|!campaign_ids.insert(id)){return Err("duplicate campaign timer".into());}
        let mut roster=std::collections::BTreeSet::new();
        if self.npc_nodes.iter().any(|(id,_,yaw)|!roster.insert(*id)||!yaw.is_finite()){return Err("invalid or duplicate NPC anchor".into());}
        let mut logic_ids=std::collections::BTreeSet::new();
        if self.npc_logic.len()>128||self.npc_logic.iter().any(|(id,job,state,age)|!logic_ids.insert(*id)||!roster.contains(id)||job.is_empty()||job.len()>240||state.is_empty()||state.len()>128||!age.is_finite()||!(0.0..=1.0e9).contains(age)){return Err("invalid NPC logic save".into());}
        let mut timer_ids=std::collections::BTreeSet::new();
        if self.npc_game_timers.len()>128||self.npc_game_timers.iter().any(|(id,age)|!timer_ids.insert(*id)||!age.is_finite()||!(0.0..=1.0e9).contains(age)||!logic_ids.contains(id)){return Err("invalid NPC game timers".into());}
        let mut ids=std::collections::BTreeSet::new();
        if self.npc_animations.len()>128||self.npc_animations.iter().any(|(id,state,clip,phase,done)|!ids.insert(*id)||!logic_ids.contains(id)||!self.npc_logic.iter().any(|r|r.0==*id&&r.2==*state)||state.is_empty()||state.len()>128||clip.is_empty()||clip.len()>128||!phase.is_finite()||!(0.0..=1.).contains(phase)||(*done&&*phase!=1.)){return Err("invalid NPC animation save".into());}
        let mut cycle_ids=std::collections::BTreeSet::new();
        if self.npc_graph_cycles.len()>128||self.npc_graph_cycles.iter().any(|(id,_)|!cycle_ids.insert(*id)||!ids.contains(id)){return Err("invalid animation cycle save".into());}
        let mut exit_ids=std::collections::BTreeSet::new();
        if self.npc_exits.len()>128||self.npc_exits.iter().any(|(id,source,target,clip,p)|!exit_ids.insert(*id)||!logic_ids.contains(id)||!self.npc_logic.iter().any(|r|r.0==*id&&r.2==*source)||ids.contains(id)||[source,target,clip].iter().any(|s|s.is_empty()||s.len()>128)||!p.is_finite()||!(0.0..=1.0).contains(p)){return Err("invalid NPC exit save".into());}
        let mut channel_counts=std::collections::BTreeMap::<u32,usize>::new();let mut incoming=std::collections::BTreeSet::new();
        if self.npc_channels.len()>96||self.npc_channels.iter().any(|(id,name,p,wrap,w,current)|{
            let count=channel_counts.entry(*id).or_default();*count+=1;
            *count>4||!roster.contains(id)||exit_ids.contains(id)||name.is_empty()||name.len()>128||
            !p.is_finite()||!(0.0..=1.0).contains(p)||(*wrap&&*p>=1.)||!w.is_finite()||*w<=0.||*w>1.||
            (*current&&(!incoming.insert(*id)||!self.npc_animations.iter().any(|r|r.0==*id&&r.2==*name)))
        }){return Err("invalid animation channel save".into());}
        let mut motion_ids=std::collections::BTreeSet::new();
        if self.npc_motion.len()>128||self.npc_motion.iter().any(|(id,_,_,progress,root)|!motion_ids.insert(*id)||exit_ids.contains(id)||!roster.contains(id)||!progress.is_finite()||!(0.0..1.0).contains(progress)||root.is_some_and(|(_,d)|!d.is_finite()||d<0.)){
            return Err("invalid NPC motion save".into());
        }
        validate_doors(&self.doors)?;
        self.settings.validate()
    }
    pub fn read(path:&Path)->Result<Self,String>{
        let file=fs::File::open(path).map_err(|e|e.to_string())?;
        let bytes=read_bounded(file,MAX_SAVE).map_err(|e|format!("save read: {e}"))?;
        let s:Self=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;s.validate()?;Ok(s)
    }
    /// Write to a new file in the same directory, sync it, then replace the named slot.
    /// No original game save file is read or written by this format.
    pub fn write(&self,path:&Path)->Result<(),String>{
        self.validate()?;
        let mut bytes=BoundedBytes::new(MAX_SAVE);
        serde_json::to_writer(&mut bytes,self).map_err(|e|e.to_string())?;
        preferences::write_bytes(path,bytes.as_slice())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn legacy_inventory_metadata_defaults_and_empty_fields_are_omitted(){
        let old=r#"{"items":[],"equipped":[],"money":0,"balances":[]}"#;
        let save:InventorySave=serde_json::from_str(old).unwrap();
        assert!(save.equipment_states.is_empty()&&save.remaining_uses.is_empty()&&save.installed_upgrades.is_empty());
        let serialized=serde_json::to_string(&save).unwrap();
        assert!(!serialized.contains("equipment_states")&&!serialized.contains("remaining_uses")&&!serialized.contains("installed_upgrades"));
    }
    fn sample()->Save{Save{format:FORMAT,level:"zaton".into(),cycle:"clear".into(),feet:[0.;3],yaw:0.,pitch:0.,health:1.,stamina:1.,radiation:0.,time:0.,
        inventory:InventorySave{items:vec![],equipped:vec![],money:0,balances:vec![],equipment_states:vec![],remaining_uses:vec![],installed_upgrades:vec![]},story:StorySave{info:vec![],tasks:vec![]},campaign_timers:Default::default(),npc_nodes:vec![],npc_logic:vec![],npc_game_timers:vec![],npc_animations:vec![],npc_graph_cycles:vec![],npc_exits:vec![],npc_channels:vec![],npc_motion:vec![],settings:Settings::default(),crouched:false,doors:vec![]}}
    #[test]fn duplicate_or_unknown_npc_records_rejected(){
        let mut s=sample();s.npc_nodes=vec![(7,0,0.),(7,1,0.)];assert!(s.validate().is_err());
        s.npc_nodes.pop();s.npc_logic=vec![(8,"job".into(),"state".into(),0.)];assert!(s.validate().is_err());
        s.npc_logic[0].0=7;assert!(s.validate().is_ok());
        s.npc_logic.push(s.npc_logic[0].clone());assert!(s.validate().is_err());
    }
    #[test]fn legacy_game_timer_field(){let mut value=serde_json::to_value(sample()).unwrap();value.as_object_mut().unwrap().remove("npc_game_timers");let s:Save=serde_json::from_value(value).unwrap();assert!(s.npc_game_timers.is_empty()&&s.validate().is_ok());}
    #[test]fn saved_radiation_roundtrip_and_legacy_default(){
        let mut s=sample();s.radiation=0.33;
        let mut value=serde_json::to_value(&s).unwrap();
        let round:Save=serde_json::from_value(value.clone()).unwrap();assert_eq!(round.radiation,0.33);
        value.as_object_mut().unwrap().remove("radiation");
        let legacy:Save=serde_json::from_value(value).unwrap();assert_eq!(legacy.radiation,0.);assert!(legacy.validate().is_ok());
        s.radiation=1.1;assert!(s.validate().is_err());s.radiation=f32::NAN;assert!(s.validate().is_err());
    }
    #[test]fn json_roundtrip(){let s=sample();let r:Save=serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();assert!(r.validate().is_ok());assert_eq!(r.level,s.level);}
    #[test]fn disk_roundtrip(){
        let path=std::env::temp_dir().join(format!("xray-save-test-{}-{}.xrsave",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let mut s=sample();s.doors=vec![(17,true)];s.write(&path).unwrap();
        let r=Save::read(&path).unwrap();assert_eq!(r.doors,vec![(17,true)]);
        s.time=123.;s.write(&path).unwrap();assert_eq!(Save::read(&path).unwrap().time,123.);
        std::fs::remove_file(path).unwrap();
    }
    #[test]fn rejected_snapshot_does_not_replace_valid_slot(){
        let dir=std::env::temp_dir().join(format!("xray-save-atomic-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        let path=dir.join("state.xrsave");
        let mut s=sample();s.level="fixture".into();s.time=123.;
        s.write(&path).unwrap();let before=fs::read(&path).unwrap();
        s.time=f32::NAN;assert!(s.write(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(),before);
        assert_eq!(Save::read(&path).unwrap().time,123.);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn bounded_save_serialization_matches_existing_wire_format(){
        let mut s=sample();s.level="fixture".into();
        let expected=serde_json::to_vec(&s).unwrap();
        let mut bytes=BoundedBytes::new(expected.len());
        serde_json::to_writer(&mut bytes,&s).unwrap();
        assert_eq!(bytes.as_slice(),expected.as_slice());
        let mut too_small=BoundedBytes::new(expected.len()-1);
        assert!(serde_json::to_writer(&mut too_small,&s).is_err());
        assert!(too_small.as_slice().len()<expected.len());
    }
    #[test]fn all_eight_slots_roundtrip(){
        let dir=std::env::temp_dir().join(format!("xray-eight-slots-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        let base=dir.join("session.xrsave");
        for i in 0..slots::SLOTS{
            let mut s=sample();s.time=100.+i as f32;
            s.write(&slots::path(&base,i).unwrap()).unwrap();
        }
        let mut s=sample();s.time=900.;s.write(&slots::path(&base,3).unwrap()).unwrap();
        for i in 0..slots::SLOTS{
            let s=Save::read(&slots::path(&base,i).unwrap()).unwrap();
            assert_eq!(s.time,if i==3{900.}else{100.+i as f32});
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]fn legacy_save_without_timers(){
        let mut data=serde_json::to_value(sample()).unwrap();data.as_object_mut().unwrap().remove("campaign_timers");
        let s:Save=serde_json::from_value(data).unwrap();assert!(s.validate().is_ok());assert!(s.campaign_timers.states.is_empty());
    }
    #[test]fn motion_rows_are_optional_and_bounded(){
        let mut s=sample();s.npc_nodes=vec![(7,0,0.)];s.npc_motion=vec![(7,1,2,0.4,Some((false,0.2)))];
        assert!(s.validate().is_ok());s.npc_motion[0].3=1.;assert!(s.validate().is_err());s.npc_motion[0].3=0.4;
        let mut data=serde_json::to_value(s).unwrap();data.as_object_mut().unwrap().remove("npc_motion");
        let s:Save=serde_json::from_value(data).unwrap();assert!(s.npc_motion.is_empty());
    }
    #[test]fn channel_rows_validate_and_default(){
        let mut s=sample();s.npc_nodes=vec![(7,0,0.)];
        s.npc_channels=vec![(7,"clip".into(),0.5,true,0.4,false)];assert!(s.validate().is_ok());
        s.npc_channels[0].4=f32::NAN;assert!(s.validate().is_err());s.npc_channels[0].4=0.4;
        s.npc_channels[0].5=true;assert!(s.validate().is_err());s.npc_channels[0].5=false;
        let mut data=serde_json::to_value(s).unwrap();data.as_object_mut().unwrap().remove("npc_channels");
        let s:Save=serde_json::from_value(data).unwrap();assert!(s.npc_channels.is_empty());
    }
    #[test]fn exit_rows_are_optional_and_bounded(){
        let mut s=sample();s.npc_nodes=vec![(7,0,0.)];s.npc_logic=vec![(7,"job".into(),"animpoint@a".into(),0.)];s.npc_exits=vec![(7,"animpoint@a".into(),"walker@b".into(),"sit_out_0".into(),0.5)];
        assert!(s.validate().is_ok());
        s.npc_exits[0].4=1.5;assert!(s.validate().is_err());s.npc_exits[0].4=0.5;
        let mut data=serde_json::to_value(s).unwrap();data.as_object_mut().unwrap().remove("npc_exits");
        let s:Save=serde_json::from_value(data).unwrap();assert!(s.npc_exits.is_empty());
    }
    #[test]fn graph_cycles_validate_and_legacy_default(){
        let mut s=sample();s.npc_graph_cycles=vec![(7,3)];assert!(s.validate().is_err());
        s.npc_nodes=vec![(7,0,0.)];s.npc_logic=vec![(7,"job".into(),"animpoint@a".into(),0.)];
        s.npc_animations=vec![(7,"animpoint@a".into(),"idle_0_idle_1".into(),0.5,false)];
        assert!(s.validate().is_ok());
        let mut data=serde_json::to_value(s).unwrap();data.as_object_mut().unwrap().remove("npc_graph_cycles");
        let s:Save=serde_json::from_value(data).unwrap();assert!(s.npc_graph_cycles.is_empty());assert!(s.validate().is_ok());
    }
    #[test]fn legacy_save_without_npc_animations(){let mut data=serde_json::to_value(sample()).unwrap();data.as_object_mut().unwrap().remove("npc_animations");let s:Save=serde_json::from_value(data).unwrap();assert!(s.validate().is_ok());assert!(s.npc_animations.is_empty());}
    #[test]fn legacy_save_without_npc_logic(){
        let mut data=serde_json::to_value(sample()).unwrap();data.as_object_mut().unwrap().remove("npc_logic");
        let s:Save=serde_json::from_value(data).unwrap();assert!(s.validate().is_ok());assert!(s.npc_logic.is_empty());
    }
    #[test]fn invalid_story_and_duplicate_campaign_timers_rejected(){
        let mut s=sample();s.story.info=vec!["ready".into(),"ready".into()];assert!(s.validate().is_err());
        s.story.info.pop();s.campaign_timers.states=vec![("a".into(),"start".into(),0.),("a".into(),"end".into(),0.)];assert!(s.validate().is_err());
    }
    #[test]fn animation_and_exit_require_saved_logic_identity(){
        let mut s=sample();s.npc_nodes=vec![(7,0,0.)];
        s.npc_animations=vec![(7,"idle".into(),"clip".into(),0.5,false)];assert!(s.validate().is_err());
        s.npc_logic=vec![(7,"job".into(),"other".into(),0.)];assert!(s.validate().is_err());
        s.npc_logic[0].2="idle".into();assert!(s.validate().is_ok());
        s.npc_animations.clear();s.npc_exits=vec![(8,"idle".into(),"next".into(),"clip".into(),0.5)];assert!(s.validate().is_err());
    }
    #[test]fn format_mismatch(){let mut s=sample();s.format=1;assert!(s.validate().is_err());}
    #[test]fn invalid_position(){let mut s=sample();s.feet[0]=f32::NAN;assert!(s.validate().is_err());}
    #[test]fn bad_settings(){let mut s=Settings::default();s.volume=2.;assert!(s.validate().is_err());}
    #[test]fn language(){assert_eq!(Language::Russian.text("New game","Новая игра"),"Новая игра");}
}


pub fn validate_doors(doors:&[(u32,bool)])->Result<(),String>{
    if doors.len()>4096{return Err("door state budget exceeded".into());}
    let mut ids=std::collections::BTreeSet::new();
    if doors.iter().any(|(id,_)|!ids.insert(*id)){return Err("duplicate saved door id".into());}Ok(())
}
#[cfg(test)]
mod door_tests{
    use super::*;
    #[test]fn duplicate_door_rejected(){assert!(validate_doors(&[(7,true),(7,false)]).is_err());}
}

pub mod retail;
pub mod retail_draw;
pub mod core;
pub mod runtime;
pub mod hud;
pub mod pda;
pub mod preferences;

#[cfg(feature="gui")]
pub mod retail_gui;

pub mod grid;

pub mod video;

pub mod slots;

#[cfg(feature="gui")]
mod inventory_ui;
