use super::State;
use std::{path::PathBuf,collections::BTreeMap};
use xray_ui::{Save,FORMAT,panels::{Panels,Model,Row,Action}};
use xray_script::dialogue::Dialog;
use winit::{window::Window,event::WindowEvent};
pub struct RetailAssets{pub catalog:xray_ui::retail::Catalog,pub images:BTreeMap<String,crate::Texture>,pub audio:xray_audio::Bank,pub music:Option<String>,pub click:Option<String>,pub videos:BTreeMap<String,xray_ui::video::MenuVideo>}
pub struct UiConfig{
    pub retail:Option<RetailAssets>,
    pub level:String,pub path:PathBuf,pub background:Option<crate::Texture>,
    pub grass:Option<super::grass::GrassStream>,
    pub dialog:Option<Dialog>,pub text_en:BTreeMap<String,String>,pub text_ru:BTreeMap<String,String>,
}
pub(super) struct GameUi{
    pub panels:Panels,config:UiConfig,context:egui::Context,input:egui_winit::State,renderer:egui_wgpu::Renderer,
    retail:Option<xray_ui::retail_gui::Skin>,bg:Option<egui::TextureHandle>,current:Option<String>,active_dialog:Option<Dialog>,speaker:Option<u32>,dialogue_history:Vec<String>,finished:bool,pub quit:bool,save_labels:Vec<Option<String>>,menu_audio:Option<MenuAudio>,startup:Option<StartRequest>,menu_output:Option<xray_audio::playback::Audio>,menu_audio_attempted:bool,pub(super) capture_slot:Option<usize>,notices:std::collections::VecDeque<(std::time::Instant,String)>,task_states:BTreeMap<String,xray_script::TaskState>,last_screen:xray_ui::panels::Screen,
    diagnostics:Option<xray_ui::runtime::diagnostics::Inspector>,
    diagnostic_image_stats:(usize,u64),
}
pub(super) struct StartRequest{pub slot:Option<usize>,pub difficulty:u8}
struct MenuAudio{bank:xray_audio::Bank,music:Option<String>,click:Option<String>,effects:BTreeMap<String,String>}
impl GameUi{
    pub fn new(window:&Window,device:&wgpu::Device,format:wgpu::TextureFormat,mut config:UiConfig)->Self{
        config.text_ru.retain(|_,v|!v.trim().is_empty());config.text_en.retain(|_,v|!v.trim().is_empty());
        for (k,v) in &config.text_en{config.text_ru.entry(k.clone()).or_insert_with(||v.clone());}
        for (k,v) in &config.text_ru{config.text_en.entry(k.clone()).or_insert_with(||v.clone());}
        let context=egui::Context::default();let mut style=(*context.style()).clone();
        style.visuals=egui::Visuals::dark();style.visuals.widgets.active.bg_fill=egui::Color32::from_rgb(100,109,74);
        style.spacing.button_padding=egui::vec2(16.,8.);context.set_style(style);
        let bg=config.background.take().and_then(|t|{
            if t.validate().is_err(){return None;}
            Some(context.load_texture("retail UI preview",egui::ColorImage::from_rgba_unmultiplied([t.width as usize,t.height as usize],&t.rgba),egui::TextureOptions::LINEAR))
        });
        let mut menu_audio=None;
        let retail=config.retail.take().map(|assets|{
            menu_audio=Some(MenuAudio{bank:assets.audio,music:assets.music,click:assets.click,effects:assets.catalog.action_sounds.clone()});
            let images:BTreeMap<_,_>=assets.images.into_iter().filter(|(_,t)|t.validate().is_ok()&&t.width.max(t.height)<=device.limits().max_texture_dimension_2d).map(|(path,t)|{
                let size=[t.width as usize,t.height as usize];
                let tex=context.load_texture(path.clone(),egui::ColorImage::from_rgba_unmultiplied(size,&t.rgba),egui::TextureOptions::LINEAR);
                (path,(tex,t.width,t.height))
            }).collect();
            let map_ready=assets.catalog.map.as_ref().is_some_and(|m|images.contains_key(&m.texture));
            let icon_count=assets.catalog.sprites.iter().filter(|(k,sp)|k.starts_with("item:")&&images.get(&sp.texture).is_some_and(|(_,w,h)|xray_ui::retail::uv(sp.rect,*w,*h).is_some())).count();
            println!("XRAY_UI_RUNTIME: gameplay_grid=true; map_ready={map_ready}; uploaded_item_icons={icon_count}");
            let videos=assets.videos.into_iter().filter_map(|(name,clip)|match xray_ui::retail_gui::Video::new(&context,clip){Ok(v)=>Some((name,v)),Err(e)=>{println!("XRAY_MENU_VIDEO_SKIP: {name}: {e}");None}}).collect();
            xray_ui::retail_gui::Skin{catalog:assets.catalog,images,videos,media_start:std::time::Instant::now()}
        });
        let input=egui_winit::State::new(context.clone(),egui::ViewportId::ROOT,window,Some(window.scale_factor() as f32),Some(device.limits().max_texture_dimension_2d as usize));
        let save_labels=slot_summaries(&config.path);
        let mut panels=Panels::default();panels.graphics=xray_ui::preferences::Graphics::from_environment();
        match xray_ui::preferences::read(&config.path){Ok(p)=>{panels.settings=p.settings;panels.graphics=p.graphics;},Err(e)=>{if xray_ui::preferences::path(&config.path).exists(){eprintln!("XRAY_UI_PREFS: {e}");panels.status=format!("Settings profile unavailable: {e}");}}}
        for slot in 0..xray_ui::slots::SLOTS{if save_labels[slot].is_some(){if let Some(b)=xray_ui::slots::thumbnail(&config.path,slot){panels.thumbnails.insert(slot,context.load_texture(format!("save thumbnail {slot}"),egui::ColorImage::from_rgba_unmultiplied([128,128],&b),egui::TextureOptions::LINEAR));}}}
        let diagnostics=if std::env::var("XRAY_UI_DIAGNOSTICS").as_deref()==Ok("1"){
            match xray_ui::runtime::diagnostics::Inspector::new(){
                Ok(inspector)=>Some(inspector),Err(e)=>{eprintln!("XRAY_UI_DIAGNOSTICS: {e}");None}
            }
        }else{None};
        let diagnostic_image_stats=if diagnostics.is_some(){
            retail.as_ref().map_or((0,0u64),|skin|{
                (skin.images.len(),skin.images.values().fold(0u64,|sum,(_,w,h)|sum.saturating_add(u64::from(*w).saturating_mul(u64::from(*h)).saturating_mul(4))))
            })
        }else{(0,0)};
        Self{panels,config,context,input,renderer:egui_wgpu::Renderer::new(device,format,None,1),retail,bg,current:None,active_dialog:None,speaker:None,dialogue_history:vec![],finished:false,quit:false,save_labels,menu_audio,startup:None,menu_output:None,menu_audio_attempted:false,capture_slot:None,notices:Default::default(),task_states:BTreeMap::new(),last_screen:xray_ui::panels::Screen::Main,diagnostics,diagnostic_image_stats}
    }
    pub(super) fn has_preferences(&self)->bool{xray_ui::preferences::read(&self.config.path).is_ok()}
    pub(super) fn wants_keyboard(&self)->bool{self.context.wants_keyboard_input()}
    pub(super) fn quick_action(&mut self,slot:usize,p:&mut xray_physics::Session,i:&mut super::inventory::InventoryView)->bool{
        let id=self.panels.quick.resolve(slot,i.inventory.items().filter(|v|v.owner==xray_game::inventory::Owner::Player).map(|v|(v.id,v.section.as_str())));
        let Some(id)=id else{return false;};
        if i.inventory.use_effect(id).is_none(){
            self.panels.inventory_query.clear();self.panels.select_quick(slot,i.inventory.items().filter(|v|v.owner==xray_game::inventory::Owner::Player).map(|v|(v.id,v.section.clone())));
            return false;
        }
        let result=i.use_id(id,&mut p.player.vitals);
        let lang=self.panels.settings.language;
        self.notice(match &result{Ok(())=>lang.text("Item used","Предмет использован").into(),Err(e)=>e.clone()});
        result.is_ok()
    }
    pub fn event(&mut self,window:&Window,event:&WindowEvent){let _=self.input.on_window_event(window,event);}
    pub(super) fn store_thumbnail(&mut self,slot:usize,b:&[u8]){if xray_ui::slots::set_thumbnail(&self.config.path,slot,b).is_ok(){self.panels.thumbnails.insert(slot,self.context.load_texture(format!("save thumbnail {slot}"),egui::ColorImage::from_rgba_unmultiplied([128,128],b),egui::TextureOptions::LINEAR));}}
    fn save(&self,s:&State,slot:usize)->Result<(),String>{
        let p=s.player.as_ref().ok_or("no player")?;let i=s.inventory.as_ref().ok_or("no inventory")?;
        let live=s.live.as_ref().ok_or("no A-Life")?;let e=s.environment.as_ref().ok_or("no weather")?;
        Save{format:FORMAT,level:self.config.level.clone(),cycle:e.cycle_name().into(),feet:p.player.feet,yaw:s.yaw,pitch:s.pitch,
            health:p.player.vitals.health(),stamina:p.player.vitals.stamina(),radiation:p.player.vitals.radiation(),time:e.seconds(),inventory:i.inventory.snapshot(),story:i.story.snapshot(),campaign_timers:i.campaign.timer_snapshot(&i.story),
            npc_nodes:live.sim.saved_nodes(),npc_logic:live.sim.logic_snapshot(),npc_game_timers:live.sim.game_timer_snapshot(),npc_animations:live.animation_snapshot(),npc_graph_cycles:live.graph_cycle_snapshot(),npc_exits:live.sim.exit_snapshot(),npc_channels:live.channel_snapshot(),npc_motion:live.sim.motion_snapshot(),settings:self.panels.settings.clone(),crouched:p.player.crouched,doors:s.doors.iter().map(|d|(d.id,d.open)).collect()}.write(&xray_ui::slots::path(&self.config.path,slot)?)
    }
    fn refresh_saved_slot(&mut self,slot:usize,name:&str)->Result<(),String>{
        self.panels.thumbnails.remove(&slot);self.capture_slot=Some(slot);
        let result=xray_ui::slots::clear_metadata(&self.config.path,slot).and_then(|_|xray_ui::slots::set_name(&self.config.path,slot,name));
        self.save_labels=slot_summaries(&self.config.path);
        result
    }
    pub(super) fn load(&mut self,s:&mut State,slot:usize)->Result<(),String>{
        let data=Save::read(&xray_ui::slots::path(&self.config.path,slot)?)?;
        if data.level!=self.config.level||s.environment.as_ref().is_none_or(|e|e.cycle_name()!=data.cycle){return Err("save level or weather does not match this session".into());}
        let p=s.player.as_ref().ok_or("no player")?;
        let _=p;
        if data.doors.len()!=s.doors.len()||s.doors.iter().any(|d|!data.doors.iter().any(|r|r.0==d.id)){return Err("saved door roster differs from session".into());}
        let i=s.inventory.as_ref().ok_or("no inventory")?;
        let mut inventory=i.inventory.clone();inventory.restore(&data.inventory)?;
        if !i.campaign.objects.is_empty(){i.campaign.objects.validate_inventory(&inventory)?;}
        let mut story=i.story.clone();story.restore(&data.story)?;i.campaign.validate_timers(&story,&data.campaign_timers)?;i.campaign.validate_actor_sample(data.feet)?;
        let sim=&s.live.as_ref().ok_or("no A-Life")?.sim;sim.validate_nodes(&data.npc_nodes)?;sim.validate_motion_save(&data.npc_motion,&data.npc_nodes)?;sim.validate_logic_save(&data.npc_logic)?;sim.validate_game_timers(&data.npc_game_timers,&data.npc_logic)?;sim.validate_exit_save(&data.npc_exits,&data.npc_logic,&data.npc_nodes)?;s.live.as_ref().unwrap().validate_animation_save(&data.npc_animations,&data.npc_logic)?;s.live.as_ref().unwrap().validate_channels(&data.npc_channels)?;
        // Validate the target pose with target door colliders, rolling back if invalid.
        let previous=s.doors.iter().map(|d|d.open).collect::<Vec<_>>();
        let player=s.player.as_mut().unwrap();
        let change=(||->Result<(),String>{
            for d in &s.doors{
                let open=data.doors.iter().find(|r|r.0==d.id).unwrap().1;
                if !player.world.set_object_enabled(d.collider,!open){return Err("saved door collider missing".into());}
            }
            player.restore_pose(data.feet,data.health,data.stamina,data.crouched)?;
            player.player.vitals.set_radiation(data.radiation)
        })();
        if let Err(e)=change{
            for (d,open) in s.doors.iter().zip(previous){let _=player.world.set_object_enabled(d.collider,!open);}
            return Err(e);
        }
        for d in &mut s.doors{d.open=data.doors.iter().find(|r|r.0==d.id).unwrap().1;}
        s.apply_door_visuals();
        let i=s.inventory.as_mut().unwrap();i.inventory=inventory;i.story=story;i.campaign.restore_timers(&i.story,&data.campaign_timers)?;i.campaign.rebase_actor(data.feet)?;i.reset_lua();i.clear_last();i.refresh(&mut s.meshes,&s.queue);
        let live=s.live.as_mut().unwrap();live.sim.restore_nodes(&data.npc_nodes)?;live.sim.restore_logic(&data.npc_logic)?;live.sim.restore_game_timers(&data.npc_game_timers)?;live.restore_animations(&data.npc_animations)?;live.restore_graph_cycles(&data.npc_graph_cycles);live.sim.restore_exits(&data.npc_exits)?;live.sim.restore_motion(&data.npc_motion)?;live.restore_channels(&data.npc_channels);
        if let Some(p)=s.player.as_mut(){p.world.clear_character_registry();p.world.sync_player(p.player.feet,p.player.crouched);}
        s.environment.as_mut().unwrap().restore_time(data.time)?;
        s.yaw=data.yaw.rem_euclid(std::f32::consts::TAU);s.pitch=data.pitch;s.eye=super::Vec3::from_array(s.player.as_ref().unwrap().player.eye());
        self.current=None;self.active_dialog=None;self.speaker=None;self.dialogue_history.clear();self.finished=false;self.panels.reset_session_ui();self.notices.clear();self.capture_slot=None;self.task_states=s.inventory.as_ref().map(|i|i.story.tasks().map(|(key,state)|(key.to_owned(),state)).collect()).unwrap_or_default();self.panels.screen=xray_ui::panels::Screen::Game;
        // A restored session starts with fresh presentation clocks and no old input edges.
        s.suspend_simulation();Ok(())
    }
    fn start_dialogue(&mut self,s:&mut State)->Result<(),String>{
        let (speaker,first)=self.dialogue_candidate(s).ok_or("no available authored dialogue with nearby NPC")?;
        let mut candidates=vec![first.clone()];
        // A false predicate does not block the other authored dialogs of
        // this speaker. Do not retry after an execution or action error.
        if self.config.dialog.is_none(){
            if let Some(i)=s.inventory.as_ref(){
                if let Some(ids)=i.campaign.npc_dialogues.by_npc.get(&speaker){
                    for key in ids.iter().take(64){
                        if key==&first.id||candidates.iter().any(|d|&d.id==key){continue;}
                        if let Some(d)=i.campaign.npc_dialogues.dialogs.get(key){
                            if i.gate_candidate(&d.gate)&&d.phrases.get("0").is_some_and(|p|i.gate_candidate(&p.gate)){candidates.push(d.clone());}
                        }
                    }
                }
            }
        }
        let feet=s.player.as_ref().ok_or("no player")?.player.feet;
        let npcs=s.live.as_ref().map(|l|xray_script::lua::snapshot(&l.sim)).unwrap_or_default();
        for d in candidates{
            d.validate()?;
            let p=d.phrases.get("0").ok_or("missing entry phrase")?;
            let effects=d.entry_effects.iter().chain(&p.effects).cloned().collect::<Vec<_>>();
            match s.inventory.as_mut().ok_or("no story")?.dialogue_apply(&[&d.gate,&p.gate],&effects,speaker,&npcs,feet){
                Ok(())=>{},
                Err(e) if e=="dialogue predicate denied"=>continue,
                Err(e)=>return Err(e),
            }
            self.current=Some(p.id.clone());self.finished=p.final_line||p.next.is_empty();
            self.active_dialog=Some(d);self.speaker=Some(speaker);self.dialogue_history.clear();self.record_phrase();return Ok(());
        }
        Err("no authored dialogue passed its conditions".into())
    }
    fn choose(&mut self,s:&mut State,id:&str)->Result<(),String>{
        if self.finished{return Err("dialogue finished".into());}
        let speaker=self.speaker.ok_or("no dialogue speaker")?;
        if !nearby_npcs(s).contains(&speaker){self.finished=true;return Err("dialogue speaker is no longer reachable".into());}
        let d=self.active_dialog.as_ref().ok_or("no dialogue")?;
        let p=d.phrases.get(self.current.as_deref().ok_or("dialogue not started")?).ok_or("unknown phrase")?;
        let next=d.phrases.get(id).filter(|_|p.next.iter().any(|x|x==id)).ok_or("choice unavailable")?;
        let feet=s.player.as_ref().ok_or("no player")?.player.feet;
        let npcs=s.live.as_ref().map(|l|xray_script::lua::snapshot(&l.sim)).unwrap_or_default();
        s.inventory.as_mut().ok_or("no story")?.dialogue_apply(&[&next.gate],&next.effects,speaker,&npcs,feet)?;
        self.current=Some(id.into());self.finished=next.final_line||next.next.is_empty();self.record_phrase();Ok(())
    }
    fn record_phrase(&mut self){if let Some(text)=self.current.as_ref().and_then(|id|self.active_dialog.as_ref()?.phrases.get(id)) .and_then(|p|p.text.as_ref()){if self.dialogue_history.len()>=64{self.dialogue_history.remove(0);}self.dialogue_history.push(text.clone());}}
    fn dialogue_candidate<'a>(&'a self,s:&'a State)->Option<(u32,&'a Dialog)>{
        let i=s.inventory.as_ref()?;
        let near=nearby_npcs(s);
        for id in near{
            if let Some(d)=self.config.dialog.as_ref(){
                // Existing explicit diagnostic override, not an authored binding.
                if d.validate().is_ok()&&i.gate_candidate(&d.gate)&&d.phrases.get("0").is_some_and(|p|i.gate_candidate(&p.gate)){return Some((id,d));}
            }else if let Some(ids)=i.campaign.npc_dialogues.by_npc.get(&id){
                for key in ids{if let Some(d)=i.campaign.npc_dialogues.dialogs.get(key){
                    // Installed graphs are already validated. Only dynamic conditions change.
                    if i.gate_candidate(&d.gate)&&d.phrases.get("0").is_some_and(|p|i.gate_candidate(&p.gate)){return Some((id,d));}
                }}
            }
        }
        None
    }
    pub(super) fn notice(&mut self,message:String){if message.is_empty(){return;}while self.notices.len()>=4{self.notices.pop_front();}self.notices.push_back((std::time::Instant::now(),message.chars().take(160).collect()));}
    fn model(&self,s:&State)->Model{
        use xray_game::inventory::Owner;
        let (Some(p),Some(i))=(s.player.as_ref(),s.inventory.as_ref())else{return Model{tasks:vec![],level:self.config.level.clone(),position:[0.;3],yaw:0.,time:0.,save_labels:self.save_labels.clone(),equipped:vec![],health:1.,stamina:1.,radiation:0.,total_rows:0,quick_counts:[0;4],weight:0.,capacity:0.,money:0,npcs:0,rows:vec![],line:String::new(),speaker:String::new(),dialogue_history:vec![],choices:vec![],can_talk:false,markers:vec![],hint:String::new(),notices:vec![],partners:vec![]};};
        let table=if self.panels.settings.language==xray_ui::Language::Russian{&self.config.text_ru}else{&self.config.text_en};
        let text=|key:&str|table.get(key).cloned().unwrap_or_else(||key.to_owned());
        let row=|v:&xray_game::inventory::Item,partner:Option<u32>|{let d=i.inventory.definition(&v.section)?;Some(Row{id:v.id,section:v.section.clone(),name:text(&d.name),grams:i.inventory.item_mass(v.id)?,slots:d.slots.clone(),profile:i.inventory.profile(&v.section),can_drop:i.can_drop(v.id),description:i.inventory.description(&v.section).map(text).unwrap_or_default(),buy:match partner{Some(id)=>i.inventory.quote_for_with_relation(v.id,id,true,s.live.as_ref().and_then(|l|l.sim.trade_relation(id))),None=>i.inventory.quote(v.id,true)},sell:match partner{Some(id)=>i.inventory.quote_for_with_relation(v.id,id,false,s.live.as_ref().and_then(|l|l.sim.trade_relation(id))),None=>i.inventory.quote(v.id,false)},equipment_state:i.inventory.equipment_state(v.id),remaining_uses:i.inventory.remaining_uses(v.id),repair:partner.and_then(|id|i.inventory.service_quote(v.id,id,xray_game::inventory::maintenance::ServiceKind::Repair)),upgrade_nodes:i.inventory.upgrade_layout(&v.section).map_or(0,|g|g.nodes.len()),installed_upgrades:i.inventory.installed_upgrades(v.id).to_vec(),script_requests:if self.panels.selected_item()==Some(v.id){partner.filter(|&id|s.live.as_ref().and_then(|l|l.sim.online_trader(id)).is_some()&&i.inventory.holder(id).and_then(|h|reachable_holder(s,h)).is_some()).map(|id|i.script_requests(v.id,id)).unwrap_or_default()}else{vec![]}})};
        let mut quick_counts=[0usize;4];
        let mut total_rows=0;
        let mut rows=Vec::new();
        let equipped=i.inventory.equipped().map(|(_,id)|id).collect::<std::collections::BTreeSet<_>>();
        let query=self.panels.inventory_query.to_lowercase();
        for v in i.inventory.items().filter(|v|v.owner==Owner::Player){
            let mut quick=false;
            for (slot,section) in self.panels.quick.0.iter().enumerate(){if section.as_deref()==Some(v.section.as_str()){quick_counts[slot]+=1;quick=true;}}
            let visible=self.panels.screen==xray_ui::panels::Screen::Inventory&&(query.is_empty()||v.section.to_lowercase().contains(&query)||i.inventory.definition(&v.section).is_some_and(|d|text(&d.name).to_lowercase().contains(&query)));
            if visible{total_rows+=1;}
            if (visible&&rows.len()<2048)||equipped.contains(&v.id)||(quick&&self.panels.screen==xray_ui::panels::Screen::Game&&!rows.iter().any(|r:&Row|r.section==v.section)){
                if let Some(r)=row(v,self.panels.partner){rows.push(r);}
            }
        }
        let partners=if self.panels.screen==xray_ui::panels::Screen::Inventory{ i.inventory.holders().filter(|h|reachable_holder(s,h).is_some()).take(16).map(|h|{
            let trader=h.kind==xray_game::inventory::HolderKind::Trader;
            let owner=if trader{Owner::Trader(h.id)}else{Owner::Container(h.id)};
            let mut partner_rows=Vec::new();let mut total=0;
            if self.panels.partner==Some(h.id){
                let query=self.panels.partner_query.to_lowercase();
                for v in i.inventory.items().filter(|v|v.owner==owner){
                    if !query.is_empty()&&!v.section.to_lowercase().contains(&query)&&!i.inventory.definition(&v.section).is_some_and(|d|text(&d.name).to_lowercase().contains(&query)){continue;}
                    total+=1;if partner_rows.len()<2048{if let Some(r)=row(v,Some(h.id)){partner_rows.push(r);}}
                }
            }
            xray_ui::panels::Partner{id:h.id,name:s.live.as_ref().and_then(|l|l.sim.trader_npcs.get(&h.id).and_then(|id|l.sim.characters.get(id))).filter(|_|trader).map(|c|c.display_name(table).to_owned()).unwrap_or_else(||text(&h.name)),trader,money:h.money,weight:i.inventory.mass(owner) as f32/1000.,capacity:h.capacity as f32/1000.,total_rows:total,rows:partner_rows}
        }).collect()}else{vec![]};
        let phrase=self.current.as_ref().and_then(|id|self.active_dialog.as_ref()?.phrases.get(id));
        let line=phrase.and_then(|p|p.text.as_deref()).map(text).unwrap_or_default();
        let choices=if self.finished||!self.speaker.is_some_and(|id|nearby_npcs(s).contains(&id)){Vec::new()}else{phrase.into_iter().flat_map(|p|&p.next).filter_map(|id|{
            let p=self.active_dialog.as_ref()?.phrases.get(id)?;
            i.gate_candidate(&p.gate).then(|| (id.clone(),p.text.as_deref().map(text).unwrap_or_else(||id.clone())))
        }).collect()};
        let tasks=i.story.tasks().take(256).map(|(key,state)|{
            let meta=i.campaign.tasks.get(key);
            let target=meta.and_then(|t|i.campaign.task_zone_target(&t.target).or_else(||{
                let mut ids=i.campaign.story_objects.iter().filter(|(_,o)|o.name==t.target).filter_map(|(id,_)|i.campaign.story_npcs.get(id));
                let id=*ids.next()?;if ids.next().is_some(){return None;}
                s.live.as_ref()?.sim.agents.iter().find(|a|a.seed.id==id&&a.online).map(|a|a.position)
            }));
            xray_ui::pda::Task{id:key.to_owned(),title:text(meta.map(|t|t.title.as_str()).unwrap_or(key)),description:meta.filter(|t|!t.description.is_empty()).map(|t|text(&t.description)).unwrap_or_default(),state:match state{xray_script::TaskState::Active=>xray_ui::pda::TaskState::Active,xray_script::TaskState::Completed=>xray_ui::pda::TaskState::Completed,xray_script::TaskState::Failed=>xray_ui::pda::TaskState::Failed},target}
        }).collect();
        let speaker=self.speaker.map(|id|s.live.as_ref().and_then(|l|l.sim.characters.get(&id)).map(|c|c.display_name(table).to_owned()).filter(|n|!n.is_empty()).or_else(||s.live.as_ref().and_then(|l|l.sim.agents.iter().find(|a|a.seed.id==id)).map(|a|text(&a.seed.section))).unwrap_or_else(||format!("NPC {id}"))).unwrap_or_default();
        let dialogue_history=self.dialogue_history.iter().map(|key|text(key)).collect();
        let lang=self.panels.settings.language;
        let hint=if let Some(item)=i.pick_candidate(p.player.feet){let name=i.inventory.definition(&item.section).map(|d|text(&d.name)).unwrap_or_else(||item.section.clone());format!("[F] {} {name}",lang.text("Pick up","Подобрать"))}else if s.doors.iter().any(|d|super::Vec3::from_array(p.player.feet).distance_squared(super::Vec3::from_array(d.center()))<=6.25){format!("[E] {}",lang.text("Door","Дверь"))}else{String::new()};
        let markers=i.inventory.holders().filter_map(|h|holder_position(s,h)).filter(|&pos|xray_ui::hud::marker_offset(p.player.feet,pos,s.yaw,65.).is_some()).take(32).collect();
        let notices=self.notices.iter().filter(|(at,_)|at.elapsed().as_secs_f32()<5.).map(|(_,n)|n.clone()).collect();
        Model{tasks,level:self.config.level.clone(),position:p.player.feet,yaw:s.yaw,time:s.environment.as_ref().map_or(0.,|e|e.seconds()),save_labels:self.save_labels.clone(),equipped:i.inventory.equipped().collect(),health:p.player.vitals.health(),stamina:p.player.vitals.stamina(),radiation:p.player.vitals.radiation(),total_rows,quick_counts,weight:i.inventory.mass(Owner::Player) as f32/1000.,capacity:i.inventory.capacity() as f32/1000.,
            money:i.inventory.money(),npcs:s.live.as_ref().map_or(0,|l|l.sim.agents.len()),rows,line,speaker,dialogue_history,choices,can_talk:self.dialogue_candidate(s).is_some(),markers,hint,notices,partners}
    }
    pub(super) fn take_start(&mut self)->Option<StartRequest>{self.startup.take()}
    pub(super) fn set_loading(&mut self,fraction:f32,label:&str){self.panels.screen=xray_ui::panels::Screen::Loading;self.panels.loading=(fraction,label.to_owned());}
    pub(super) fn fail_start(&mut self,e:String){self.panels.status=e;self.panels.screen=xray_ui::panels::Screen::Main;}
    pub fn frame(&mut self,s:&mut State,window:&Window,view:&wgpu::TextureView,encoder:&mut wgpu::CommandEncoder)->Vec<wgpu::CommandBuffer>{
        let model=self.model(s);
        let raw=self.input.take_egui_input(window);
        let mut actions=Vec::new();
        let table=if self.panels.settings.language==xray_ui::Language::Russian{&self.config.text_ru}else{&self.config.text_en};
        let before=self.panels.screen;
        if matches!(before,xray_ui::panels::Screen::Main|xray_ui::panels::Screen::Pause|xray_ui::panels::Screen::Difficulty|xray_ui::panels::Screen::Settings|xray_ui::panels::Screen::Load|xray_ui::panels::Screen::Save){if let Some(skin)=self.retail.as_mut(){skin.advance_video();}}
        let diagnostics_metrics=self.diagnostics.as_ref().map(|_|{
            let size=window.inner_size();
            let (texture_count,rgba_payload_bytes)=self.diagnostic_image_stats;
            xray_ui::runtime::diagnostics::Metrics{viewport:[size.width,size.height],texture_count,rgba_payload_bytes}
        });
        let out=self.context.run(raw,|ctx|{
            actions=self.panels.show(ctx,&model,self.bg.as_ref(),self.retail.as_ref(),table);
            if self.panels.paused()&&self.panels.screen!=xray_ui::panels::Screen::Inventory{if let Some(skin)=&self.retail{skin.cursor(ctx);}}
            if let (Some(inspector),Some(metrics))=(&mut self.diagnostics,diagnostics_metrics){
                let dt=ctx.input(|i|i.stable_dt);
                inspector.show(ctx,metrics,dt);
            }
        });
        self.panels.finish_transition(before);
        if s.player.is_none()&&self.panels.screen==xray_ui::panels::Screen::Game{
            self.startup=Some(StartRequest{slot:None,difficulty:self.panels.difficulty});self.set_loading(0.,"starting");
        }
        if let Some(menu)=&self.menu_audio{
            let active=self.panels.paused()&&self.panels.screen!=xray_ui::panels::Screen::Loading;
            let changed=self.last_screen!=self.panels.screen||before!=self.panels.screen||!actions.is_empty()||self.panels.menu_sound;
            let inventory_sound=if self.last_screen!=self.panels.screen&&self.panels.screen==xray_ui::panels::Screen::Inventory{menu.effects.get("snd_open")}else if self.last_screen!=self.panels.screen&&self.last_screen==xray_ui::panels::Screen::Inventory{menu.effects.get("snd_close")}else{None};
            if let Some(env)=s.environment.as_mut(){env.menu_audio(&menu.bank,menu.music.as_deref(),menu.click.as_deref(),active,changed&&inventory_sound.is_none());if let Some(key)=inventory_sound{env.ui_sound(&menu.bank,key);}}
            else{
                if !self.menu_audio_attempted&&active&&(menu.music.is_some()||menu.click.is_some()){self.menu_audio_attempted=true;self.menu_output=xray_audio::playback::Audio::new().ok();}
                if let Some(a)=self.menu_output.as_mut(){a.menu(&menu.bank,menu.music.as_deref(),menu.click.as_deref(),active,changed,f64::from(self.panels.effective_settings().volume)*0.45);}
            }
        }
        let previous_screen=self.last_screen;
        self.last_screen=self.panels.screen;
        self.panels.menu_sound=false;
        self.input.handle_platform_output(window,out.platform_output);
        for action in actions{
            let effect=match &action{Action::Equip(..)=>Some("snd_item_to_slot"),Action::Unequip(..)|Action::Exchange{..}|Action::Trade{..}=>Some("snd_item_to_ruck"),Action::Drop(..)=>Some("snd_drop_item"),_=>None};
            let result=match action{
                Action::Save(slot)=>self.save(s,slot).and_then(|_|self.refresh_saved_slot(slot,"")),Action::Load(slot)=>{if s.player.is_none(){self.startup=Some(StartRequest{slot:Some(slot),difficulty:self.panels.difficulty});self.set_loading(0.,"loading save");Ok(())}else{self.load(s,slot)}},
                Action::ApplySettings=>{
                    let preferences=xray_ui::preferences::Preferences{settings:self.panels.settings.clone(),graphics:self.panels.graphics.clone()};
                    let result=xray_ui::preferences::write(&self.config.path,&preferences);
                    if result.is_ok(){self.panels.saved_settings=None;super::apply_window_preferences(window,&preferences.graphics);}else{self.panels.cancel_settings();}
                    result
                },
                Action::SaveNamed(slot,name)=>{
                    let name=name.trim();
                    if !name.is_empty()&&!xray_ui::slots::valid_name(name){Err("Invalid save name (1–64 characters)".into())}
                    else{self.save(s,slot).and_then(|_|{
                        let result=self.refresh_saved_slot(slot,name);
                        if let Err(e)=&result{eprintln!("XRAY_SAVE_METADATA: saved game but name write failed: {e}");}
                        result
                    })}
                },
                Action::LoadLatest=>{
                    match xray_ui::slots::latest(&self.config.path,|slot|self.save_labels.get(slot).is_some_and(Option::is_some)){
                        Some(slot)=>if s.player.is_none(){self.startup=Some(StartRequest{slot:Some(slot),difficulty:self.panels.difficulty});self.set_loading(0.,"loading save");Ok(())}else{self.load(s,slot)},
                        None=>Err("No valid XRay-Rust save".into()),
                    }
                },
                Action::Use(id)=>match (s.player.as_mut(),s.inventory.as_mut()){
                    (Some(p),Some(i))=>{let r=i.use_id(id,&mut p.player.vitals);if r.is_ok(){i.refresh(&mut s.meshes,&s.queue);}r},
                    _=>Err("no inventory session".into())
                },
                Action::Drop(id)=>{match (s.player.as_ref(),s.inventory.as_mut()){(Some(p),Some(i))=>{let r=i.drop_id(id,p.player.feet);i.refresh(&mut s.meshes,&s.queue);r},_=>Err("no inventory session".into())}},
                Action::Equip(id,slot)=>match s.inventory.as_mut(){Some(i)=>i.inventory.equip_replace(id,slot),None=>Err("no inventory session".into())},
                Action::Unequip(slot)=>{s.inventory.as_mut().ok_or_else(||"no inventory".to_owned()).map(|i|{i.inventory.unequip(slot);})},
                Action::Trade{item,holder,incoming,price}=>{
                    let pos=s.inventory.as_ref().and_then(|i|i.inventory.holder(holder)).and_then(|h|reachable_holder(s,h));
                    let relation=s.live.as_ref().and_then(|l|l.sim.trade_relation(holder));
                    match (s.player.as_ref(),s.inventory.as_mut(),pos){
                        (Some(p),Some(i),Some(pos))=>{
                            let r=i.inventory.update_holder_position(holder,pos).and_then(|_|i.trade_confirmed(item,holder,incoming,p.player.feet,relation,price));
                            if r.is_ok(){i.refresh(&mut s.meshes,&s.queue);}r
                        },
                        _=>Err("trade changed or holder unavailable".into())
                    }
                },
                Action::Service(quote)=>{
                    let pos=s.inventory.as_ref().and_then(|i|i.inventory.holder(quote.trader)).and_then(|h|reachable_holder(s,h));
                    match (s.player.as_ref(),s.inventory.as_mut(),pos){
                        (Some(p),Some(i),Some(pos)) if i.inventory.service_quote(quote.item,quote.trader,quote.kind)==Some(quote)=>{
                            i.inventory.update_holder_position(quote.trader,pos).and_then(|_|i.inventory.perform_service(quote,p.player.feet))
                        },
                        _=>Err("service quote changed or provider unavailable".into())
                    }
                },
                Action::RequestScriptService(request)=>{
                    self.panels.script_pending=None;
                    (||->Result<(),String>{
                        if self.panels.screen!=xray_ui::panels::Screen::Inventory||self.panels.partner!=Some(request.provider)||self.panels.selected_item()!=Some(request.item){return Err("service selection changed".into());}
                        let (npc,npcs,_,feet)=script_service_context(s,request.provider)?;
                        let quote=s.inventory.as_mut().ok_or("no inventory")?.script_quote(&request,npc,&npcs,feet)?;
                        self.panels.script_pending=Some(xray_ui::panels::PendingScriptService{quote,npc});
                        Ok(())
                    })()
                },
                Action::ConfirmScriptService=>{
                    (||->Result<(),String>{
                        let pending=self.panels.script_pending.take().ok_or("no pending service quote")?;
                        let request=&pending.quote.input.request;
                        if self.panels.screen!=xray_ui::panels::Screen::Inventory||self.panels.partner!=Some(request.provider)||self.panels.selected_item()!=Some(request.item){return Err("service selection changed".into());}
                        let (npc,npcs,pos,feet)=script_service_context(s,request.provider)?;
                        if npc!=pending.npc{return Err("service NPC changed".into());}
                        let i=s.inventory.as_mut().ok_or("no inventory")?;
                        i.inventory.update_holder_position(request.provider,pos)?;
                        i.apply_script_quote(&pending.quote,npc,&npcs,feet)
                    })()
                },
                Action::Exchange{item,holder,incoming}=>{
                    // Only containers can bypass the explicit trade quote.
                    let pos=s.inventory.as_ref().and_then(|i|i.inventory.holder(holder)).filter(|h|h.kind==xray_game::inventory::HolderKind::Container).and_then(|h|reachable_holder(s,h));
                    match (s.player.as_ref(),s.inventory.as_mut(),pos){
                        (Some(p),Some(i),Some(pos))=>{let r=i.inventory.update_holder_position(holder,pos).and_then(|_|i.exchange(item,holder,incoming,p.player.feet));i.refresh(&mut s.meshes,&s.queue);r.map(|_|())},
                        _=>Err("holder unavailable or offline".into())
                    }
                },
                Action::StartDialogue=>{self.current=None;self.active_dialog=None;self.speaker=None;self.dialogue_history.clear();self.finished=false;self.start_dialogue(s)},Action::Choose(id)=>self.choose(s,&id),
                Action::Quit=>{self.quit=true;Ok(())}
            };
            if result.is_ok(){if let (Some(key),Some(menu),Some(env))=(effect,self.menu_audio.as_ref(),s.environment.as_mut()){if let Some(sound)=menu.effects.get(key){env.ui_sound(&menu.bank,sound);}}}
            self.panels.status=match result{Ok(())=>self.panels.settings.language.text("Done","Готово").into(),Err(e)=>e};
        }
        if let Some(i)=s.inventory.as_mut(){
            for e in i.story.drain(){println!("XRAY_STORY: {e:?}");}
            // Story events may already have been drained by the simulation. The
            // authoritative task snapshot is independent of that event queue.
            let next=i.story.tasks().map(|(key,state)|(key.to_owned(),state)).collect::<BTreeMap<_,_>>();
            let lang=self.panels.settings.language;
            let table=if lang==xray_ui::Language::Russian{&self.config.text_ru}else{&self.config.text_en};
            let messages=next.iter().filter(|(key,state)|self.task_states.get(*key)!=Some(*state)).take(32).map(|(key,state)|{
                let title=i.campaign.tasks.get(key).map(|t|t.title.as_str()).unwrap_or(key);
                let label=table.get(title).map(String::as_str).unwrap_or(title);
                let verb=match state{xray_script::TaskState::Active=>lang.text("New task","Новое задание"),xray_script::TaskState::Completed=>lang.text("Task completed","Задание выполнено"),xray_script::TaskState::Failed=>lang.text("Task failed","Задание провалено")};
                format!("{verb}: {label}")
            }).collect::<Vec<_>>();
            self.task_states=next;
            for message in messages{self.notice(message);}
        }
        self.notices.retain(|(at,_)|at.elapsed().as_secs_f32()<5.);
        if (before==xray_ui::panels::Screen::Dialogue||previous_screen==xray_ui::panels::Screen::Dialogue)&&self.panels.screen!=xray_ui::panels::Screen::Dialogue{self.current=None;self.active_dialog=None;self.speaker=None;self.dialogue_history.clear();self.finished=false;}
        self.panels.finish_transition(self.last_screen);
        if self.panels.paused(){s.held.clear();s.looking=false;s.jump=false;}
        if let Some(e)=s.environment.as_mut(){e.set_volume(self.panels.effective_settings().volume);}
        let mode=if self.panels.effective_settings().vsync{wgpu::PresentMode::AutoVsync}else{wgpu::PresentMode::AutoNoVsync};
        // Surface changes are applied after presentation by the event loop, not while a frame is acquired.
        s.pending_present=Some(mode);
        for (id,delta) in &out.textures_delta.set{self.renderer.update_texture(&s.device,&s.queue,*id,delta);}
        let jobs=self.context.tessellate(out.shapes,out.pixels_per_point);
        let screen=egui_wgpu::ScreenDescriptor{size_in_pixels:[s.config.width,s.config.height],pixels_per_point:out.pixels_per_point};
        let commands=self.renderer.update_buffers(&s.device,&s.queue,encoder,&jobs,&screen);
        {let mut pass=encoder.begin_render_pass(&wgpu::RenderPassDescriptor{label:Some("HUD and menu"),color_attachments:&[Some(wgpu::RenderPassColorAttachment{view,resolve_target:None,ops:wgpu::Operations{load:wgpu::LoadOp::Load,store:wgpu::StoreOp::Store}})],depth_stencil_attachment:None,occlusion_query_set:None,timestamp_writes:None});self.renderer.render(&mut pass,&jobs,&screen);}
        for id in &out.textures_delta.free{self.renderer.free_texture(id);}
        commands
    }
}
fn holder_position(s:&State,h:&xray_game::inventory::Holder)->Option<[f32;3]>{
    if h.kind!=xray_game::inventory::HolderKind::Trader{return Some(h.position);}
    // Standalone inventory preview retains static holders. In a live session
    // a trader must correspond to an imported, online NPC.
    let Some(live)=s.live.as_ref()else{return Some(h.position);};
    let id=live.sim.online_trader(h.id)?;
    if let Some(i)=s.inventory.as_ref(){
        let catalog=&i.campaign.objects;
        if !catalog.is_empty()&&catalog.npc(id)!=Some(xray_game::objects::ObjectId::Placed(h.id)){return None;}
    }
    live.sim.agents.iter().find(|a|a.seed.id==id&&a.online).map(|a|a.position)
}
fn interaction_reachable(p:&xray_physics::Session,pos:[f32;3])->bool{
    let feet=p.player.feet;
    xray_game::inventory::nearby(pos,feet)&&p.world.interaction_clear([feet[0],feet[1]+1.,feet[2]],[pos[0],pos[1]+1.,pos[2]])
}
fn reachable_holder(s:&State,h:&xray_game::inventory::Holder)->Option<[f32;3]>{
    let pos=holder_position(s,h)?;
    let p=s.player.as_ref()?;
    interaction_reachable(p,pos).then_some(pos)
}
fn script_service_context(s:&State,holder:u32)->Result<(u32,Vec<xray_script::lua::Npc>,[f32;3],[f32;3]),String>{
    let live=s.live.as_ref().ok_or("script service requires live A-Life")?;
    let npc=live.sim.online_trader(holder).ok_or("service NPC offline")?;
    let h=s.inventory.as_ref().and_then(|i|i.inventory.holder(holder)).ok_or("unknown provider")?;
    let pos=reachable_holder(s,h).ok_or("provider out of reach or obstructed")?;
    let feet=s.player.as_ref().ok_or("no player")?.player.feet;
    Ok((npc,xray_script::lua::snapshot_for_npc(&live.sim,Some(npc)),pos,feet))
}
fn nearby_npcs(s:&State)->Vec<u32>{
    let (Some(p),Some(l))=(s.player.as_ref(),s.live.as_ref())else{return Vec::new();};
    let mut agents=l.sim.agents.iter().filter(|a|a.online&&interaction_reachable(p,a.position)).collect::<Vec<_>>();
    agents.sort_by(|a,b|xray_alife::distance(a.position,p.player.feet).total_cmp(&xray_alife::distance(b.position,p.player.feet)).then(a.seed.id.cmp(&b.seed.id)));
    agents.into_iter().map(|a|a.seed.id).collect()
}

fn save_summary(path:&std::path::Path)->Option<String>{
    let s=Save::read(path).ok()?;
    Some(format!("{} · {:02}:{:02} · {}%",s.level,(s.time/3600.) as u32,(s.time/60.) as u32%60,(s.health*100.).round() as u32))
}

fn slot_summaries(base:&std::path::Path)->Vec<Option<String>>{(0..xray_ui::slots::SLOTS).map(|i|xray_ui::slots::path(base,i).ok().and_then(|p|save_summary(&p)).map(|summary|xray_ui::slots::name(base,i).map_or(summary.clone(),|n|format!("{n} · {summary}")))).collect()}
