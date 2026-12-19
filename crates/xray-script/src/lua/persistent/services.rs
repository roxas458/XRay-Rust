//! Explicit selected Lua adapter for independent inventory services.
//! This is not the calling convention of any proprietary game script.
use super::{SessionVm,Npc,Story,Runtime,Value,err};
use xray_game::{inventory::service::{ServiceInput,ServiceAction,Terms},objects::{Catalog,ObjectId}};

fn integer(v:Value<'_>,max:u64)->Result<u64,String>{
    match v{
        Value::Integer(n) if n>=0&&(n as u64)<=max=>Ok(n as u64),
        Value::Number(n) if n.is_finite()&&n>=0.&&n<=max as f64&&n.fract()==0.=>Ok(n as u64),
        _=>Err("service callback must return bounded integer values".into()),
    }
}
impl SessionVm{
    /// The caller refreshes the inventory snapshot before every explicit
    /// request. Callback writes to native story/task state are forbidden.
    pub fn inventory_service_terms(&mut self,input:&ServiceInput,provider_npc:u32,story:&Story,campaign:&Runtime,npcs:&[Npc],feet:[f32;3])->Result<Option<Terms>,String>{
        if !npcs.iter().any(|n|n.id==provider_npc&&n.online){return Err("service NPC is offline or unavailable".into());}
        // Placed holder IDs and simulation NPC IDs inhabit different spaces.
        let catalog=&campaign.objects;
        let item_id=Catalog::inventory_id(input.request.item);
        let provider_id=ObjectId::Placed(input.request.provider);
        if !catalog.is_empty()&&(catalog.npc(provider_npc)!=Some(provider_id)||catalog.record(item_id).is_none()){
            return Err("unresolved service object identity".into());
        }
        if !self.has_callback(&input.callback){return Err("explicit service callback unavailable".into());}
        self.prepare(story,campaign,npcs,feet,false)?;
        let result=(||->Result<Option<Terms>,String>{
            let request=self.lua.create_table().map_err(err)?;
            request.set("item_id",item_id.encoded()).map_err(err)?;
            request.set("provider_id",provider_id.encoded()).map_err(err)?;
            request.set("npc_id",provider_npc).map_err(err)?;
            request.set("section",input.section.as_str()).map_err(err)?;
            request.set("mass_grams",input.grams).map_err(err)?;
            request.set("condition",input.before.map(|v|v.condition)).map_err(err)?;
            let installed=self.lua.create_table().map_err(err)?;
            for (i,node) in input.installed.iter().enumerate(){installed.raw_set(i+1,node.as_str()).map_err(err)?;}
            request.set("installed",installed).map_err(err)?;
            match &input.request.action{
                ServiceAction::Repair=>request.set("action","repair").map_err(err)?,
                ServiceAction::Upgrade(node)=>{
                    request.set("action","upgrade").map_err(err)?;
                    request.set("node",node.as_str()).map_err(err)?;
                    request.set("effect_section",input.effect_section.as_deref()).map_err(err)?;
                    let metadata=self.lua.create_table().map_err(err)?;
                    for (key,value) in &input.authored_callbacks{metadata.raw_set(key.as_str(),value.as_str()).map_err(err)?;}
                    request.set("authored_callbacks",metadata).map_err(err)?;
                    if let Some(effect)=&input.effect{
                        request.set("configured_mass_grams",effect.mass_grams).map_err(err)?;
                        request.set("configured_condition",effect.condition_target).map_err(err)?;
                    }
                },
            }
            match self.function(&input.callback)?.call::<_,Value>(request).map_err(err)?{
                Value::Nil|Value::Boolean(false)=>Ok(None),
                Value::Table(t)=>{
                    let price=integer(t.raw_get::<_,Value>("price").map_err(err)?,1_000_000_000)?;
                    let condition_target=match t.raw_get::<_,Value>("condition_target").map_err(err)?{
                        Value::Nil=>None,v=>Some(integer(v,10_000)? as u16),
                    };
                    Ok(Some(Terms{price,condition_target}))
                },
                _=>Err("service callback must deny with nil/false or return a terms table".into()),
            }
        })();
        // Native context is read-only. Lua local mutations are not reversible;
        // use deterministic adapters and recompute terms at confirmation.
        if result.is_err(){self.failed=true;}
        result
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use super::super::{Program,Source};
    use xray_game::inventory::{service::ServiceRequest,maintenance::EquipmentState};
    fn program(source:&str)->Program{Program{modules:vec![Source{name:"service".into(),bytes:source.as_bytes().to_vec()}],entry:"service.start".into()}}
    fn npc(online:bool)->Npc{Npc{id:7,section:"provider".into(),position:[0.;3],online,identity:None,scheme:None,state_age:None}}
    fn input()->ServiceInput{ServiceInput{request:ServiceRequest{item:1,provider:5,action:ServiceAction::Repair},section:"part".into(),callback:"service.quote".into(),before:Some(EquipmentState{condition:5000,reinforcement:0}),installed:vec![],grams:100,effect:None,effect_section:None,authored_callbacks:Default::default()}}
    #[test]fn lua_terms_are_typed_and_can_be_denied(){
        let s=Story::default();let r=Runtime::default();let n=[npc(true)];let p=program("function start() end; function quote(q) if q.condition == 5000 and q.npc_id == 7 then return {price=25,condition_target=8000} end return false end");
        let mut vm=SessionVm::new().unwrap();vm.load_program(&p,&s,&r,&n,[0.;3]).unwrap();
        assert_eq!(vm.inventory_service_terms(&input(),7,&s,&r,&n,[0.;3]).unwrap(),Some(Terms{price:25,condition_target:Some(8000)}));
        let mut modified=input();modified.before.as_mut().unwrap().condition=6000;
        assert_eq!(vm.inventory_service_terms(&modified,7,&s,&r,&n,[0.;3]).unwrap(),None);
        assert!(vm.inventory_service_terms(&input(),7,&s,&r,&[npc(false)],[0.;3]).is_err());
    }
    #[test]fn configured_lua_modification_commits_native_mass_and_save(){
        use xray_game::inventory::{Inventory,Item,ItemDef,Owner,Holder,HolderKind,upgrades::UpgradeLayout,service::{ProviderPolicy,UpgradeRule}};
        let mut i=Inventory::new(500,100).unwrap();
        i.define(ItemDef{section:"part".into(),name:"Part".into(),grams:100,price:Some(50),slots:vec![],visual:None}).unwrap();
        i.insert(Item{id:1,section:"part".into(),owner:Owner::Player,position:[0.;3]}).unwrap();
        i.add_holder(Holder{id:5,name:"provider".into(),kind:HolderKind::Trader,position:[0.;3],capacity:500,money:50}).unwrap();
        let layout=UpgradeLayout::from_config("group",|s,k|match (s,k){("group","elements")=>Some("node".into()),("node","section")=>Some("effect".into()),_=>None},|_|true).unwrap();
        i.install_upgrade_layout("part",layout).unwrap();
        i.install_upgrade_rule("part","node",UpgradeRule::from_config(Some("service.quote"),|k|(k=="xrr_mass_grams").then(||"80".into())).unwrap().unwrap()).unwrap();
        i.install_provider_policy(5,ProviderPolicy{repair_callback:None,upgrades:true}).unwrap();
        let s=Story::default();let r=Runtime::default();let n=[npc(true)];
        let p=program("function start() end; function quote(q) if q.effect_section == 'effect' and q.configured_mass_grams == 80 then return {price=20} end return false end");
        let mut vm=SessionVm::new().unwrap();vm.load_program(&p,&s,&r,&n,[0.;3]).unwrap();
        let request=ServiceRequest{item:1,provider:5,action:ServiceAction::Upgrade("node".into())};
        let input=i.service_input(&request).unwrap();vm.set_inventory_snapshot(&i);
        let terms=vm.inventory_service_terms(&input,7,&s,&r,&n,[0.;3]).unwrap().unwrap();
        let q=i.script_quote(input,terms).unwrap();
        let fresh_input=i.service_input(&request).unwrap();
        let fresh_terms=vm.inventory_service_terms(&fresh_input,7,&s,&r,&n,[0.;3]).unwrap().unwrap();
        let fresh=i.script_quote(fresh_input,fresh_terms).unwrap();i.perform_script_service(&q,&fresh,[0.;3]).unwrap();
        assert_eq!(i.item_mass(1),Some(80));assert_eq!(i.money(),80);assert_eq!(i.snapshot().installed_upgrades,vec![(1,vec!["node".to_owned()])]);
    }
    #[test]fn callback_cannot_write_native_story_or_return_fractional_price(){
        let s=Story::default();let r=Runtime::default();let n=[npc(true)];
        for source in ["function start() end; function quote(q) xray.give_info('changed'); return {price=1,condition_target=8000} end",
                       "function start() end; function quote(q) return {price=0.25,condition_target=8000} end"]{
            let mut vm=SessionVm::new().unwrap();vm.load_program(&program(source),&s,&r,&n,[0.;3]).unwrap();
            assert!(vm.inventory_service_terms(&input(),7,&s,&r,&n,[0.;3]).is_err());assert!(!s.has("changed"));
        }
    }
}
