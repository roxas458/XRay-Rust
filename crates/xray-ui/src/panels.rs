use crate::{Language,Settings};
use egui::Color32;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Screen{Main,Game,Pause,Inventory,Dialogue,Settings,Pda,Save,Load,Difficulty,Loading}
#[derive(Clone,Debug)]
pub enum Action{Save(usize),SaveNamed(usize,String),ApplySettings,Load(usize),LoadLatest,Use(u32),Drop(u32),Equip(u32,u16),Unequip(u16),Exchange{item:u32,holder:u32,incoming:bool},Trade{item:u32,holder:u32,incoming:bool,price:u64},Service(xray_game::inventory::maintenance::ServiceQuote),RequestScriptService(xray_game::inventory::service::ServiceRequest),ConfirmScriptService,Choose(String),StartDialogue,Quit}
#[derive(Clone,Debug)]
pub struct PendingScriptService{pub quote:xray_game::inventory::service::ScriptQuote,pub npc:u32}
pub struct Row{pub id:u32,pub section:String,pub name:String,pub grams:u32,pub profile:xray_game::inventory::profile::Profile,pub can_drop:bool,pub slots:Vec<u16>,pub description:String,pub buy:Option<u64>,pub sell:Option<u64>,pub equipment_state:Option<xray_game::inventory::maintenance::EquipmentState>,pub remaining_uses:Option<u16>,pub repair:Option<xray_game::inventory::maintenance::ServiceQuote>,pub upgrade_nodes:usize,pub installed_upgrades:Vec<String>,pub script_requests:Vec<xray_game::inventory::service::ServiceRequest>}
pub struct Partner{pub id:u32,pub name:String,pub trader:bool,pub money:u64,pub weight:f32,pub capacity:f32,pub total_rows:usize,pub rows:Vec<Row>}
pub struct Model{pub tasks:Vec<crate::pda::Task>,pub level:String,pub position:[f32;3],pub yaw:f32,pub time:f32,pub save_labels:Vec<Option<String>>,pub equipped:Vec<(u16,u32)>,pub health:f32,pub stamina:f32,pub radiation:f32,pub quick_counts:[usize;4],pub total_rows:usize,pub weight:f32,pub capacity:f32,pub money:u64,pub npcs:usize,pub rows:Vec<Row>,pub line:String,pub speaker:String,pub dialogue_history:Vec<String>,pub choices:Vec<(String,String)>,pub can_talk:bool,pub markers:Vec<[f32;3]>,pub hint:String,pub notices:Vec<String>,pub partners:Vec<Partner>}
pub struct Panels{pub screen:Screen,pub inventory_query:String,pub partner_query:String,pub(crate) group_items:bool,pub(crate) bag_page:usize,pub(crate) partner_page:usize,pub(crate) trade_pending:Option<crate::inventory_ui::Pending>,pub script_pending:Option<PendingScriptService>,pub settings:Settings,pub status:String,back:Screen,pub(crate) selected:Option<u32>,pub slot:usize,pub(crate) drag:Option<u32>,pub(crate) drag_slot:Option<u16>,pub(crate) order:Vec<u32>,pub partner:Option<u32>,pub(crate) partner_selected:Option<u32>,pub difficulty:u8,pub menu_focus:Option<usize>,pub menu_page:String,pub menu_sound:bool,pub quick:crate::hud::QuickSlots,pub graphics:crate::preferences::Graphics,pub options_tab:u8,pub(crate) advanced_video:bool,pub save_name:String,pub overwrite:Option<usize>,pub thumbnails:std::collections::BTreeMap<usize,egui::TextureHandle>,pub saved_settings:Option<(Settings,crate::preferences::Graphics)>,pub(crate) pda_tab:u8,pub(crate) map_view:crate::pda::MapView,pub(crate) global_map:bool,pub(crate) task_filter:u8,pub(crate) task_selected:Option<String>,pub loading:(f32,String)}
impl Default for Panels{fn default()->Self{Self{screen:Screen::Main,inventory_query:String::new(),partner_query:String::new(),group_items:true,bag_page:0,partner_page:0,trade_pending:None,script_pending:None,settings:Settings::default(),status:String::new(),back:Screen::Main,selected:None,slot:0,drag:None,drag_slot:None,order:vec![],partner:None,partner_selected:None,difficulty:1,menu_focus:None,menu_page:String::new(),menu_sound:false,quick:Default::default(),graphics:Default::default(),options_tab:0,advanced_video:false,save_name:String::new(),overwrite:None,thumbnails:Default::default(),saved_settings:None,pda_tab:1,map_view:Default::default(),global_map:false,task_filter:0,task_selected:None,loading:(0.,String::new())}}}
impl Panels{
    pub fn selected_item(&self)->Option<u32>{self.selected}
    pub fn finish_transition(&mut self,previous:Screen){if previous==self.screen{return;}self.menu_focus=None;self.menu_page.clear();self.menu_sound=true;self.drag=None;self.drag_slot=None;self.trade_pending=None;self.script_pending=None;if previous==Screen::Inventory||self.screen!=Screen::Inventory{self.partner=None;self.partner_selected=None;}if !matches!(self.screen,Screen::Save|Screen::Load){self.overwrite=None;}}
    pub fn reset_session_ui(&mut self){self.reset_story_ui();self.drag=None;self.drag_slot=None;self.trade_pending=None;self.script_pending=None;self.inventory_query.clear();self.partner_query.clear();self.bag_page=0;self.partner_page=0;self.partner=None;self.partner_selected=None;self.selected=None;self.order.clear();self.overwrite=None;self.quick=Default::default();self.status.clear();}
    pub fn reset_story_ui(&mut self){self.map_view=Default::default();self.global_map=false;self.pda_tab=1;self.task_filter=0;self.task_selected=None;}
    pub fn select_quick(&mut self,slot:usize,items:impl Iterator<Item=(u32,String)>){let items=items.collect::<Vec<_>>();if let Some(id)=self.quick.resolve(slot,items.iter().map(|(id,s)|(*id,s.as_str()))){self.selected=Some(id);self.screen=Screen::Inventory;}}
    pub fn cancel_inventory_gesture(&mut self){self.drag=None;self.drag_slot=None;self.trade_pending=None;self.script_pending=None;}
    pub fn paused(&self)->bool{self.screen!=Screen::Game}
    pub fn escape(&mut self){let previous=self.screen;if self.screen==Screen::Settings{self.cancel_settings();}else{self.overwrite=None;self.screen=match self.screen{Screen::Loading=>Screen::Loading,Screen::Main=>Screen::Main,Screen::Game=>Screen::Pause,Screen::Settings|Screen::Save|Screen::Load|Screen::Difficulty=>self.back,_=>Screen::Game};}self.finish_transition(previous);}
    pub fn open_save(&mut self,load:bool){self.save_name.clear();self.overwrite=None;self.back=self.screen;self.screen=if load{Screen::Load}else{Screen::Save};}
    pub fn open_difficulty(&mut self){self.back=self.screen;self.screen=Screen::Difficulty;}
    pub fn open_settings(&mut self){self.advanced_video=false;self.saved_settings=Some((self.settings.clone(),self.graphics.clone()));self.back=self.screen;self.screen=Screen::Settings;}
    pub fn cancel_settings(&mut self){if let Some((s,g))=self.saved_settings.take(){self.settings=s;self.graphics=g;}self.screen=self.back;}
    pub fn accept_settings(&mut self){self.screen=self.back;}
    pub fn effective_settings(&self)->&Settings{self.saved_settings.as_ref().map_or(&self.settings,|(s,_)|s)}
    pub fn close_dialog(&mut self){self.overwrite=None;self.screen=self.back;}
    pub fn request_save(&mut self,occupied:bool)->Option<Action>{if self.slot>=crate::slots::SLOTS{self.overwrite=None;return None;}if occupied&&self.overwrite!=Some(self.slot){self.overwrite=Some(self.slot);return None;}self.overwrite=None;Some(Action::SaveNamed(self.slot,self.save_name.clone()))}
    pub fn show(&mut self,ctx:&egui::Context,m:&Model,background:Option<&egui::TextureHandle>,retail:Option<&crate::retail_gui::Skin>,strings:&std::collections::BTreeMap<String,String>)->Vec<Action>{
        if matches!(self.screen,Screen::Main|Screen::Pause|Screen::Difficulty){if let Some(actions)=retail.and_then(|r|r.menu(ctx,self,m,strings)){return actions;}}
        if matches!(self.screen,Screen::Settings|Screen::Save|Screen::Load){if let Some(actions)=retail.and_then(|r|r.dialog(ctx,self,m,strings)){return actions;}}
        if self.screen==Screen::Inventory{
            if self.partner.is_none() && self.trade_pending.is_none() && self.script_pending.is_none()
                && self.inventory_query.is_empty() && m.total_rows<=m.rows.len() {
                if let Some(actions)=retail.and_then(|r|r.inventory_dialog(ctx,self,m,strings)){return actions;}
            }
            return crate::inventory_ui::inventory(ctx,self,m,retail);
        }
        if matches!(self.screen,Screen::Pda|Screen::Dialogue){if let Some(actions)=retail.and_then(|r|r.story_dialog(ctx,self,m,strings)){return actions;}}
        let mut a=Vec::new();let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
        if self.screen==Screen::Main{
            // The six rows are measured in the supplied 1920x1080 capture.
            // Keep the game navigable even if a mod omits the menu page.
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx,|ui|{
                let screen=ui.max_rect();
                let scale=(screen.width()/1920.).min(screen.height()/1080.);
                let origin=screen.center()-egui::vec2(960.,540.)*scale;
                let rect=|x,y,w,h|egui::Rect::from_min_size(origin+egui::vec2(x,y)*scale,egui::vec2(w,h)*scale);
                if let Some(bg)=background{
                    ui.painter().image(bg.id(),rect(0.,0.,1920.,1080.),egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),Color32::WHITE);
                }
                if let Some(skin)=retail{skin.backgrounds(ui,"ui_mm_main",screen);}
                ui.painter().rect_filled(rect(275.,399.,390.,583.),0.,Color32::from_black_alpha(148));
                for (i,label) in [tr("New game","Новая игра"),tr("Load game","Загрузить игру"),tr("Multiplayer","Сетевая игра"),tr("Options","Опции"),tr("Credits","Титры"),tr("Exit to Windows","Выйти в Windows")].into_iter().enumerate(){
                    let r=rect(275.,460.+52.*i as f32,390.,44.);
                    let enabled=matches!(i,0|3|5)||i==1&&m.save_labels.iter().any(Option::is_some);
                    let hit=ui.interact(r,ui.id().with(("main_row",i)),egui::Sense::click());
                    if enabled&&(hit.hovered()||hit.has_focus()){ui.painter().rect_filled(r,0.,Color32::from_white_alpha(48));}
                    ui.painter().text(r.center(),egui::Align2::CENTER_CENTER,label,egui::FontId::proportional((26.*scale).max(10.)),if enabled{Color32::WHITE}else{Color32::GRAY});
                    if enabled&&hit.clicked(){match i{0=>self.open_difficulty(),1=>self.open_save(true),3=>self.open_settings(),5=>a.push(Action::Quit),_=>{}}}
                }
                if !self.status.is_empty(){ui.painter().text(screen.left_bottom(),egui::Align2::LEFT_BOTTOM,&self.status,egui::FontId::proportional(14.),Color32::WHITE);}
            });
            return a;
        }
        if self.screen==Screen::Loading{
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx,|ui|{
                if let Some(skin)=retail{
                    for name in ["ui_mm_loading","loading","load_screen"]{if skin.backgrounds(ui,name,ctx.screen_rect())>0{break;}}
                }
                let rect=ctx.screen_rect();let width=(rect.width()*0.65).max(1.);
                let bar=egui::Rect::from_center_size(egui::pos2(rect.center().x,rect.bottom()-50.),egui::vec2(width,12.));
                ui.painter().rect_filled(bar,1.,Color32::from_rgb(35,38,31));
                let progress=self.loading.0.clamp(0.,1.);
                ui.painter().rect_filled(egui::Rect::from_min_size(bar.min,egui::vec2(width*progress,12.)),1.,Color32::from_rgb(149,151,108));
                ui.painter().text(bar.center_top()-egui::vec2(0.,12.),egui::Align2::CENTER_BOTTOM,format!("{} · {:.0}% · {}",tr("Loading","Загрузка"),progress*100.,self.loading.1),egui::FontId::proportional(16.),Color32::LIGHT_GRAY);
            });
            return a;
        }
        if self.screen==Screen::Game{
            crate::inventory_ui::hud(ctx,m,&self.quick,lang,retail);
            return a;
        }
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_rgba_unmultiplied(17,21,19,238)).inner_margin(28.)).show(ctx,|ui|{
            if let Some(skin)=retail{skin.panel_art(ui,self.screen,ui.max_rect());}
            match self.screen{
                Screen::Main|Screen::Pause=>{
                    let main=self.screen==Screen::Main;
                    ui.heading(if main{tr("Main menu","Главное меню")}else{tr("Paused","Пауза")});ui.add_space(12.);
                    ui.set_max_width(320.);
                    ui.spacing_mut().button_padding=egui::vec2(18.,9.);
                    ui.spacing_mut().item_spacing.y=7.;
                    if ui.add_sized([240.,36.],egui::Button::new(if main{tr("New game","Новая игра")}else{tr("Resume","Продолжить")})).clicked(){if main{self.open_difficulty();}else{self.screen=Screen::Game;}}
                    if !main&&ui.button(tr("Save game","Сохранить игру")).clicked(){self.open_save(false);}
                    if ui.button(tr("Load save","Загрузить сохранение")).clicked(){self.open_save(true);}
                    if !main&&ui.button(tr("Inventory","Инвентарь")).clicked(){self.screen=Screen::Inventory;}
                    if !main&&ui.add_enabled(m.can_talk,egui::Button::new(tr("Dialogue","Диалог"))).clicked(){self.screen=Screen::Dialogue;a.push(Action::StartDialogue);}
                    if ui.button(tr("Settings","Настройки")).clicked(){self.open_settings();}
                    if ui.button(tr("Exit","Выход")).clicked(){a.push(Action::Quit);}
                },
                Screen::Settings=>{
                    self.settings_controls(ui);
                    ui.horizontal(|ui|{
                        if ui.button(tr("Apply","Применить")).clicked(){self.accept_settings();a.push(Action::ApplySettings);}
                        if ui.button(tr("Cancel","Отмена")).clicked(){self.cancel_settings();}
                    });
                },
                Screen::Inventory=>{},
                Screen::Dialogue=>{
                    ui.heading(tr("Dialogue","Диалог"));self.dialogue_log(ui,m,260.);
                    for (id,line) in &m.choices{if ui.button(line).clicked(){a.push(Action::Choose(id.clone()));}}
                    if m.choices.is_empty(){ui.label(tr("No supported choices","Нет доступных поддерживаемых реплик"));}
                    if ui.button(tr("Close","Закрыть")).clicked(){self.screen=Screen::Game;}
                },
                Screen::Pda=>{
                    ui.heading("PDA");ui.horizontal(|ui|{ui.selectable_value(&mut self.pda_tab,0,tr("Tasks","Задания"));ui.selectable_value(&mut self.pda_tab,1,tr("Map","Карта"));});if self.pda_tab==1{if let Some(skin)=retail{skin.pda_map(ui,m,self,egui::vec2(520.,380.));}}ui.label(format!("{} · {:02}:{:02}",m.level,(m.time/3600.) as u32%24,(m.time/60.) as u32%60));
                    if self.pda_tab==0{ui.separator();ui.heading(tr("Task journal","Журнал заданий"));
                    egui::ScrollArea::vertical().max_height(360.).show(ui,|ui|{
                        if m.tasks.is_empty(){ui.label(tr("No active or recorded tasks","Нет зарегистрированных заданий"));}
                        self.task_journal(ui,m);
                    });}
                    if ui.button(tr("Back to game","Вернуться в игру")).clicked(){self.screen=Screen::Game;}
                },
                Screen::Save|Screen::Load=>{
                    let load=self.screen==Screen::Load;
                    ui.heading(if load{tr("Load game","Загрузка игры")}else{tr("Save game","Сохранение игры")});
                    for (slot,label) in m.save_labels.iter().enumerate(){if ui.selectable_value(&mut self.slot,slot,format!("{} · {}",slot+1,label.as_deref().unwrap_or(tr("Empty slot","Пустой слот")))).changed(){self.overwrite=None;}}
                    let occupied=m.save_labels.get(self.slot).is_some_and(Option::is_some);
                    if load{if let Some(t)=self.thumbnails.get(&self.slot){ui.image((t.id(),egui::vec2(128.,128.)));}}
                    if !load{ui.add(egui::TextEdit::singleline(&mut self.save_name).char_limit(64));}
                    if ui.add_enabled(!load||occupied,egui::Button::new(if load{tr("Load","Загрузить")}else if self.overwrite==Some(self.slot){tr("Confirm overwrite","Подтвердить перезапись")}else{tr("Save","Сохранить")})).clicked(){if load{a.push(Action::Load(self.slot));}else if let Some(action)=self.request_save(occupied){a.push(action);}}
                    if ui.button(tr("Cancel","Отмена")).clicked(){self.screen=self.back;}
                },Screen::Difficulty=>{
                    ui.heading(tr("Difficulty","Сложность"));
                    for (id,en,ru) in [(0,"Novice","Новичок"),(1,"Stalker","Сталкер"),(2,"Veteran","Ветеран"),(3,"Master","Мастер")]{ui.radio_value(&mut self.difficulty,id,tr(en,ru));}
                    ui.label(tr("Preview: selection only; original gameplay rules not implemented.","Прототип: только выбор, оригинальные правила сложности ещё не реализованы."));
                    if ui.button(tr("Start preview","Начать прототип")).clicked(){self.screen=Screen::Game;}
                    if ui.button(tr("Back","Назад")).clicked(){self.screen=self.back;}
                },Screen::Game|Screen::Loading=>{}
            }
            ui.add_space(12.);ui.label(&self.status);
            ui.label(format!("{}: {}",tr("Simulated NPCs","NPC в симуляции"),m.npcs));
        });a
    }
}

impl Panels{
    pub fn settings_controls(&mut self,ui:&mut egui::Ui){
        let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
        ui.horizontal_wrapped(|ui|{for (id,en,ru) in [(0,"Video","Видео"),(1,"Sound","Звук"),(2,"Game","Игра"),(3,"Controls","Управление")]{ui.selectable_value(&mut self.options_tab,id,tr(en,ru));}});
        self.settings_tab(ui);
    }
    pub fn settings_tab(&mut self,ui:&mut egui::Ui){
        let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
        match self.options_tab{
            0=>{
                ui.checkbox(&mut self.settings.vsync,tr("VSync","Вертикальная синхронизация"));
                egui::ComboBox::from_id_source("resolution").selected_text(self.graphics.resolution.label()).show_ui(ui,|ui|{for r in crate::preferences::Resolution::ALL{ui.selectable_value(&mut self.graphics.resolution,r,r.label());}});
                ui.checkbox(&mut self.graphics.fullscreen,tr("Borderless fullscreen","Полноэкранный режим"));
                egui::ComboBox::from_id_source("renderer").selected_text(self.graphics.renderer.label()).show_ui(ui,|ui|{for r in crate::preferences::Renderer::ALL{ui.selectable_value(&mut self.graphics.renderer,r,r.label());}});
                if self.graphics.renderer==crate::preferences::Renderer::Forward{ui.label(tr("Experimental effects require Deferred.","Для экспериментальных эффектов выберите Deferred."));}
                else{for (i,(_,en,ru)) in crate::preferences::EFFECTS.iter().enumerate(){ui.checkbox(&mut self.graphics.effects[i],tr(en,ru));}}
                ui.label(tr("Renderer changes apply on next scene creation or restart.","Графический режим применяется при следующем запуске сцены или перезапуске."));
            },
            1=>{ui.add(egui::Slider::new(&mut self.settings.volume,0.0..=1.).text(tr("Sound volume","Громкость звука")));},
            2=>{ui.horizontal(|ui|{ui.selectable_value(&mut self.settings.language,Language::Russian,"Русский");ui.selectable_value(&mut self.settings.language,Language::English,"English");});},
            _=>{ui.add(egui::Slider::new(&mut self.settings.sensitivity,0.2..=3.).text(tr("Mouse sensitivity","Чувствительность мыши")));ui.label(tr("WASD / Shift / Ctrl / Space · RMB look · E door · F pickup · G drop · I inventory · Escape pause","WASD / Shift / Ctrl / Space · ПКМ обзор · E дверь · F подобрать · G бросить · I инвентарь · Esc пауза"));}
        }
    }
}

#[cfg(test)]
mod settings_051_tests{
    use super::*;
    #[test]fn cancel_restores_preferences(){let mut p=Panels::default();p.open_settings();p.settings.volume=0.1;p.graphics.fullscreen=true;assert_eq!(p.effective_settings().volume,0.65);p.cancel_settings();assert_eq!(p.settings.volume,0.65);assert!(!p.graphics.fullscreen);assert_eq!(p.screen,Screen::Main);}
    #[test]fn invalid_slot_never_emits_save_action(){let mut p=Panels::default();p.slot=crate::slots::SLOTS;assert!(p.request_save(false).is_none());assert!(p.request_save(true).is_none());}
    #[test]fn occupied_slot_requires_confirmation(){let mut p=Panels::default();p.open_save(false);p.save_name="Zaton".into();assert!(p.request_save(true).is_none());assert!(matches!(p.request_save(true),Some(Action::SaveNamed(0,n)) if n=="Zaton"));}
}

impl Panels{
    pub(crate) fn partner_controls(&mut self,ui:&mut egui::Ui,m:&Model,actions:&mut Vec<Action>){
        let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
        if self.partner.is_some_and(|id|!m.partners.iter().any(|v|v.id==id)){self.partner=None;self.partner_selected=None;self.drag=None;self.drag_slot=None;}
        let old=self.partner;
        egui::ComboBox::from_id_source("nearby_inventory_holder").selected_text(self.partner.and_then(|id|m.partners.iter().find(|p|p.id==id)).map(|p|p.name.as_str()).unwrap_or(tr("Inventory only","Только инвентарь"))).show_ui(ui,|ui|{
            ui.selectable_value(&mut self.partner,None,tr("Inventory only","Только инвентарь"));
            for p in &m.partners{ui.selectable_value(&mut self.partner,Some(p.id),format!("{} · {}",if p.trader{tr("Trade","Торговля")}else{tr("Container","Контейнер")},p.name));}
        });
        if old!=self.partner{self.partner_selected=None;self.drag=None;self.drag_slot=None;}
        if let Some(p)=m.partners.iter().find(|p|Some(p.id)==self.partner){
            ui.label(format!("{:.2}/{:.2} kg · {} RU",p.weight,p.capacity,p.money));
            if let Some(row)=m.rows.iter().find(|r|Some(r.id)==self.selected){
                let label=if p.trader{format!("{} · {} RU",tr("Sell","Продать"),row.sell.unwrap_or(0))}else{tr("Store","Переложить").into()};
                if ui.add_enabled(!p.trader||row.sell.is_some_and(|v|v<=p.money),egui::Button::new(label)).clicked(){actions.push(Action::Exchange{item:row.id,holder:p.id,incoming:false});}
            }
        }
    }
    pub(crate) fn partner_list(&mut self,ui:&mut egui::Ui,m:&Model,actions:&mut Vec<Action>){
        let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
        if let Some(p)=m.partners.iter().find(|p|Some(p.id)==self.partner){
            egui::ScrollArea::vertical().id_source("partner_list").max_height(160.).show(ui,|ui|{for row in &p.rows{
                let label=if p.trader{format!("{} · {} RU",row.name,row.buy.map_or("—".into(),|v|v.to_string()))}else{row.name.clone()};
                if ui.selectable_label(self.partner_selected==Some(row.id),label).clicked(){self.partner_selected=Some(row.id);}
            }});
            if let Some(row)=p.rows.iter().find(|r|Some(r.id)==self.partner_selected){
                if ui.add_enabled(!p.trader||row.buy.is_some_and(|v|v<=m.money),egui::Button::new(if p.trader{tr("Buy","Купить")}else{tr("Take","Забрать")})).clicked(){actions.push(Action::Exchange{item:row.id,holder:p.id,incoming:true});}
            }
        }
    }
}

impl Panels{
    pub(crate) fn task_journal(&mut self,ui:&mut egui::Ui,m:&Model){
        let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
        ui.horizontal_wrapped(|ui|{for (id,en,ru) in [(0,"All","Все"),(1,"Active","Активные"),(2,"Completed","Выполненные"),(3,"Failed","Проваленные")]{ui.selectable_value(&mut self.task_filter,id,tr(en,ru));}});
        if self.task_selected.as_ref().is_some_and(|id|!m.tasks.iter().any(|t|&t.id==id&&(self.task_filter==0||self.task_filter==t.state as u8+1))){self.task_selected=None;}
        for task in m.tasks.iter().filter(|t|self.task_filter==0||self.task_filter==t.state as u8+1){
            if ui.selectable_label(self.task_selected.as_deref()==Some(task.id.as_str()),format!("{} · {}",task.title,task.state.label(lang))).clicked(){self.task_selected=Some(task.id.clone());}
        }
        if let Some(task)=m.tasks.iter().find(|t|self.task_selected.as_deref()==Some(t.id.as_str())){
            ui.separator();ui.heading(&task.title);ui.label(&task.description);
            if task.state==crate::pda::TaskState::Active&&task.target.is_some()&&ui.button(tr("Show on map","Показать на карте")).clicked(){self.pda_tab=1;self.global_map=false;self.map_view.pending=task.target;}
        }
    }
    pub(crate) fn dialogue_log(&self,ui:&mut egui::Ui,m:&Model,height:f32){
        egui::ScrollArea::vertical().id_source("dialogue_history").max_height(height.max(1.)).stick_to_bottom(true).show(ui,|ui|{
            if !m.speaker.is_empty(){ui.heading(&m.speaker);}
            for line in &m.dialogue_history{ui.label(line);ui.separator();}
            if !m.line.is_empty()&&m.dialogue_history.last()!=Some(&m.line){ui.label(&m.line);}
            if m.dialogue_history.is_empty()&&m.line.is_empty(){ui.label(self.settings.language.text("No dialogue yet","Диалог ещё не начался"));}
        });
    }
}

#[cfg(test)]
mod integration_055_tests{
    use super::*;
    #[test]fn inventory_exit_clears_transient_state(){let mut p=Panels::default();p.screen=Screen::Inventory;p.partner=Some(7);p.partner_selected=Some(8);p.drag=Some(9);p.drag_slot=Some(2);p.escape();assert_eq!(p.screen,Screen::Game);assert_eq!((p.partner,p.partner_selected,p.drag,p.drag_slot),(None,None,None,None));}
    #[test]fn loading_escape_cannot_enter_game(){let mut p=Panels::default();p.screen=Screen::Loading;p.escape();assert_eq!(p.screen,Screen::Loading);}
    #[test]fn reset_session_clears_item_selection(){let mut p=Panels::default();p.quick.assign(0,"bandage");p.selected=Some(42);p.order.push(42);p.reset_session_ui();assert!(p.quick.0[0].is_none()&&p.selected.is_none()&&p.order.is_empty());}
}
