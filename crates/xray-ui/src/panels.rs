use crate::{Language,Settings};
use egui::{Color32,RichText};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Screen{Main,Game,Pause,Inventory,Dialogue,Settings,Pda,Save,Load,Difficulty,Loading}
#[derive(Clone,Debug)]
pub enum Action{Save(usize),SaveNamed(usize,String),ApplySettings,Load(usize),LoadLatest,Drop(u32),Equip(u32,u16),Unequip(u16),Exchange{item:u32,holder:u32,incoming:bool},Choose(String),StartDialogue,Quit}
pub struct Row{pub id:u32,pub section:String,pub name:String,pub grams:u32,pub slots:Vec<u16>,pub description:String,pub buy:Option<u64>,pub sell:Option<u64>}
pub struct Partner{pub id:u32,pub name:String,pub trader:bool,pub money:u64,pub weight:f32,pub capacity:f32,pub rows:Vec<Row>}
pub struct Model{pub tasks:Vec<crate::pda::Task>,pub level:String,pub position:[f32;3],pub yaw:f32,pub time:f32,pub save_labels:Vec<Option<String>>,pub equipped:Vec<(u16,u32)>,pub health:f32,pub stamina:f32,pub weight:f32,pub capacity:f32,pub money:u64,pub npcs:usize,pub rows:Vec<Row>,pub line:String,pub speaker:String,pub dialogue_history:Vec<String>,pub choices:Vec<(String,String)>,pub can_talk:bool,pub markers:Vec<[f32;3]>,pub hint:String,pub notices:Vec<String>,pub partners:Vec<Partner>}
pub struct Panels{pub screen:Screen,pub settings:Settings,pub status:String,back:Screen,pub(crate) selected:Option<u32>,pub slot:usize,pub(crate) drag:Option<u32>,pub(crate) order:Vec<u32>,pub partner:Option<u32>,pub(crate) partner_selected:Option<u32>,pub difficulty:u8,pub menu_focus:Option<usize>,pub menu_page:String,pub menu_sound:bool,pub quick:crate::hud::QuickSlots,pub graphics:crate::preferences::Graphics,pub options_tab:u8,pub(crate) advanced_video:bool,pub save_name:String,pub overwrite:Option<usize>,pub thumbnails:std::collections::BTreeMap<usize,egui::TextureHandle>,pub saved_settings:Option<(Settings,crate::preferences::Graphics)>,pub(crate) pda_tab:u8,pub(crate) map_view:crate::pda::MapView,pub(crate) global_map:bool,pub(crate) task_filter:u8,pub(crate) task_selected:Option<String>,pub loading:(f32,String)}
impl Default for Panels{fn default()->Self{Self{screen:Screen::Main,settings:Settings::default(),status:String::new(),back:Screen::Main,selected:None,slot:0,drag:None,order:vec![],partner:None,partner_selected:None,difficulty:1,menu_focus:None,menu_page:String::new(),menu_sound:false,quick:Default::default(),graphics:Default::default(),options_tab:0,advanced_video:false,save_name:String::new(),overwrite:None,thumbnails:Default::default(),saved_settings:None,pda_tab:1,map_view:Default::default(),global_map:false,task_filter:0,task_selected:None,loading:(0.,String::new())}}}
impl Panels{
    pub fn finish_transition(&mut self,previous:Screen){if previous==self.screen{return;}self.menu_focus=None;self.menu_page.clear();self.menu_sound=true;self.drag=None;if previous==Screen::Inventory||self.screen!=Screen::Inventory{self.partner=None;self.partner_selected=None;}if !matches!(self.screen,Screen::Save|Screen::Load){self.overwrite=None;}}
    pub fn reset_session_ui(&mut self){self.reset_story_ui();self.drag=None;self.partner=None;self.partner_selected=None;self.selected=None;self.order.clear();self.overwrite=None;self.quick=Default::default();self.status.clear();}
    pub fn reset_story_ui(&mut self){self.map_view=Default::default();self.global_map=false;self.pda_tab=1;self.task_filter=0;self.task_selected=None;}
    pub fn select_quick(&mut self,slot:usize,items:impl Iterator<Item=(u32,String)>){let items=items.collect::<Vec<_>>();if let Some(id)=self.quick.resolve(slot,items.iter().map(|(id,s)|(*id,s.as_str()))){self.selected=Some(id);self.screen=Screen::Inventory;}}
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
        if self.screen==Screen::Inventory{if let Some(actions)=retail.and_then(|r|r.inventory_dialog(ctx,self,m,strings)){return actions;}}
        if matches!(self.screen,Screen::Pda|Screen::Dialogue){if let Some(actions)=retail.and_then(|r|r.story_dialog(ctx,self,m,strings)){return actions;}}
        let mut a=Vec::new();let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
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
            let retail_hud=retail.is_some_and(|r|r.hud(ctx,m,&self.quick,lang));
            if !retail_hud {egui::Area::new(egui::Id::new("hud")).anchor(egui::Align2::LEFT_BOTTOM,[18.,-18.]).interactable(false).show(ctx,|ui|{
                egui::Frame::none().fill(Color32::from_rgba_unmultiplied(20,24,21,220)).inner_margin(12.).show(ui,|ui|{
                    ui.set_width(220.);ui.label(tr("HEALTH","ЗДОРОВЬЕ"));ui.add(egui::ProgressBar::new(m.health).fill(Color32::from_rgb(146,76,58)).show_percentage());
                    ui.label(tr("STAMINA","ВЫНОСЛИВОСТЬ"));ui.add(egui::ProgressBar::new(m.stamina).fill(Color32::from_rgb(125,145,86)).show_percentage());
                    ui.label(format!("{:.1}/{:.1} kg · {} RU",m.weight,m.capacity,m.money));
                });
            });}
            if !retail_hud{if let Some(skin)=retail{egui::Area::new(egui::Id::new("map_preview")).anchor(egui::Align2::LEFT_TOP,[14.,14.]).interactable(false).show(ctx,|ui|{skin.radar(ui,m,150.);});}}
            let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground,egui::Id::new("crosshair")));
            let p=ctx.screen_rect().center();
            if !retail_hud{if !m.hint.is_empty(){painter.text(p+egui::vec2(0.,36.),egui::Align2::CENTER_CENTER,&m.hint,egui::FontId::proportional(16.),Color32::LIGHT_GRAY);}for (i,n) in m.notices.iter().enumerate(){painter.text(ctx.screen_rect().left_top()+egui::vec2(18.,180.+20.*i as f32),egui::Align2::LEFT_TOP,n,egui::FontId::proportional(14.),Color32::LIGHT_GRAY);}}
            for (x,y) in [(egui::vec2(-7.,0.),egui::vec2(-2.,0.)),(egui::vec2(2.,0.),egui::vec2(7.,0.)),(egui::vec2(0.,-7.),egui::vec2(0.,-2.)),(egui::vec2(0.,2.),egui::vec2(0.,7.))]{painter.line_segment([p+x,p+y],egui::Stroke::new(1.5,Color32::LIGHT_GRAY));}
            return a;
        }
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_rgba_unmultiplied(17,21,19,238)).inner_margin(28.)).show(ctx,|ui|{
            if self.screen==Screen::Main{if let Some(bg)=background{
                ui.painter().image(bg.id(),ui.max_rect(),egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),Color32::from_white_alpha(90));
            }}
            if let Some(skin)=retail{skin.panel_art(ui,self.screen,ui.max_rect());}
            ui.add_space(12.);
            ui.label(RichText::new("X R A Y  /  R U S T").size(36.).strong().color(Color32::from_rgb(204,208,174)));
            ui.label(RichText::new(format!("{}  •  {}",tr("ENGINE PREVIEW","ПРОТОТИП ДВИЖКА"),env!("CARGO_PKG_VERSION"))).color(Color32::GRAY));
            ui.separator();ui.add_space(16.);
            match self.screen{
                Screen::Main|Screen::Pause=>{
                    let main=self.screen==Screen::Main;
                    ui.heading(if main{tr("Main menu","Главное меню")}else{tr("Paused","Пауза")});ui.add_space(12.);
                    ui.set_max_width(320.);
                    ui.spacing_mut().button_padding=egui::vec2(18.,9.);
                    ui.spacing_mut().item_spacing.y=7.;
                    if ui.add_sized([240.,36.],egui::Button::new(if main{tr("New game (preview)","Новая игра (прототип)")}else{tr("Resume","Продолжить")})).clicked(){if main{self.open_difficulty();}else{self.screen=Screen::Game;}}
                    if !main&&ui.button(tr("Save game","Сохранить игру")).clicked(){self.open_save(false);}
                    if ui.button(tr("Load save","Загрузить сохранение")).clicked(){self.open_save(true);}
                    if !main&&ui.button(tr("Inventory","Инвентарь")).clicked(){self.screen=Screen::Inventory;}
                    if !main&&ui.add_enabled(m.can_talk,egui::Button::new(tr("Dialogue preview","Диалог (прототип)"))).clicked(){self.screen=Screen::Dialogue;a.push(Action::StartDialogue);}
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
                Screen::Inventory=>{
                    ui.heading(tr("Inventory","Инвентарь"));ui.label(format!("{:.2}/{:.2} kg · {} RU",m.weight,m.capacity,m.money));
                    self.partner_controls(ui,m,&mut a);self.partner_list(ui,m,&mut a);
                    self.order.retain(|id|m.rows.iter().any(|r|r.id==*id));
                    for row in &m.rows{if !self.order.contains(&row.id){self.order.push(row.id);}}
                    let dimensions=self.order.iter().filter_map(|id|m.rows.iter().find(|r|r.id==*id)).map(|row|{
                        let (w,h)=retail.map_or((1,1),|s|s.item_size(&row.section));
                        (row.id,w,h)
                    }).collect::<Vec<_>>();
                    let cells=crate::grid::pack(&dimensions,8);
                    let height=cells.iter().map(|c|c.y+c.h).max().unwrap_or(1);
                    ui.horizontal_top(|ui|{
                        egui::ScrollArea::vertical().max_height(360.).show(ui,|ui|{
                            let cell=(ui.available_width()/8.).clamp(24.,48.);
                            let (area,_)=ui.allocate_exact_size(egui::vec2(cell*8.,cell*height as f32),egui::Sense::hover());
                            for y in 0..height{for x in 0..8{
                                let r=egui::Rect::from_min_size(area.min+egui::vec2(x as f32*cell,y as f32*cell),egui::vec2(cell,cell));
                                ui.painter().rect_filled(r.shrink(1.),0.,Color32::from_rgb(35,38,32));
                                ui.painter().rect_stroke(r,0.,egui::Stroke::new(1.,Color32::from_gray(75)));
                            }}
                            for c in &cells{
                                let Some(row)=m.rows.iter().find(|r|r.id==c.id)else{continue;};
                                let r=egui::Rect::from_min_size(area.min+egui::vec2(c.x as f32*cell,c.y as f32*cell),egui::vec2(c.w as f32*cell,c.h as f32*cell)).shrink(2.);
                                let response=ui.interact(r,ui.id().with(c.id),egui::Sense::click_and_drag());
                                ui.painter().rect_filled(r,1.,Color32::from_rgb(58,62,47));
                                if !retail.is_some_and(|s|s.paint_item(ui,&row.section,r)){ui.painter().text(r.center(),egui::Align2::CENTER_CENTER,"?",egui::FontId::proportional(16.),Color32::LIGHT_GRAY);}
                                if self.selected==Some(c.id)||response.hovered(){ui.painter().rect_stroke(r,1.,egui::Stroke::new(2.,Color32::from_rgb(203,185,120)));}
                                if response.clicked()||response.drag_started(){self.selected=Some(c.id);}
                                if response.drag_started(){self.drag=Some(c.id);}
                                if ui.input(|i|i.pointer.any_released()&&i.pointer.interact_pos().is_some_and(|p|r.contains(p))){
                                    if let Some(id)=self.drag.take(){crate::grid::move_before(&mut self.order,id,c.id);}
                                }
                                response.on_hover_text(&row.name);
                            }
                        });
                        ui.vertical(|ui|{
                            if let Some(row)=m.rows.iter().find(|r|Some(r.id)==self.selected){
                                ui.heading(&row.name);ui.label(format!("{:.2} kg",row.grams as f32/1000.));if !row.description.is_empty(){ui.label(&row.description);}if let Some(price)=row.buy{ui.label(format!("{} RU",price));}
                                if let Some(skin)=retail{skin.item_icon(ui,&row.section);}
                                if ui.button(tr("Drop","Выбросить")).clicked(){a.push(Action::Drop(row.id));self.selected=None;}
                                ui.horizontal_wrapped(|ui|{ui.label(tr("Quick selection","Быстрый выбор"));for slot in 0..crate::hud::QUICK_SLOTS{let active=self.quick.0[slot].as_deref()==Some(row.section.as_str());if ui.selectable_label(active,format!("F{}",slot+1)).clicked(){if active{self.quick.clear(slot);}else{self.quick.assign(slot,&row.section);}}}});
                                for &slot in &row.slots{if ui.button(format!("{} {slot}",tr("Equip slot","Экипировать в слот"))).clicked(){a.push(Action::Equip(row.id,slot));}}
                            }
                            ui.separator();ui.label(tr("Equipment","Экипировка"));
                            let slots=m.rows.iter().flat_map(|r|r.slots.iter().copied()).chain(m.equipped.iter().map(|r|r.0)).collect::<std::collections::BTreeSet<_>>();
                            for slot in slots{
                                let (rect,response)=ui.allocate_exact_size(egui::vec2(100.,50.),egui::Sense::hover());
                                ui.painter().rect_filled(rect,1.,Color32::from_rgb(35,38,32));
                                if let Some(row)=m.equipped.iter().find(|r|r.0==slot).and_then(|r|m.rows.iter().find(|v|v.id==r.1)){
                                    if !retail.is_some_and(|s|s.paint_item(ui,&row.section,rect.shrink(2.))){ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,&row.name,egui::FontId::proportional(11.),Color32::WHITE);}
                                }else{ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,format!("Slot {slot}"),egui::FontId::proportional(12.),Color32::GRAY);}
                                if ui.input(|i|i.pointer.any_released()&&i.pointer.interact_pos().is_some_and(|p|rect.contains(p))){
                                    if let Some(id)=self.drag.take(){if m.rows.iter().any(|r|r.id==id&&r.slots.contains(&slot)){a.push(Action::Equip(id,slot));}}
                                }
                            }
                        });
                    });
                    if let Some(skin)=retail{
                        let rects=skin.equipment_rects(ui.max_rect());
                        for (slot,rect) in rects{
                            if !m.rows.iter().any(|r|r.slots.contains(&slot)){continue;}
                            let hit=ui.interact(rect,ui.id().with(("authored_slot",slot)),egui::Sense::hover());
                            ui.painter().rect_stroke(rect,1.,egui::Stroke::new(1.,Color32::from_gray(115)));
                            if let Some(row)=m.equipped.iter().find(|v|v.0==slot).and_then(|v|m.rows.iter().find(|r|r.id==v.1)){skin.paint_item(ui,&row.section,rect.shrink(2.));}
                            if ui.input(|i|i.pointer.any_released()&&i.pointer.interact_pos().is_some_and(|p|rect.contains(p))){if let Some(id)=self.drag.take(){if m.rows.iter().any(|r|r.id==id&&r.slots.contains(&slot)){a.push(Action::Equip(id,slot));}}}
                        }
                    }
                    if ui.input(|i|i.pointer.any_released()){self.drag=None;}
                    if ui.button(tr("Back to game","Вернуться в игру")).clicked(){self.screen=Screen::Game;}
                },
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
        if self.partner.is_some_and(|id|!m.partners.iter().any(|v|v.id==id)){self.partner=None;self.partner_selected=None;self.drag=None;}
        let old=self.partner;
        egui::ComboBox::from_id_source("nearby_inventory_holder").selected_text(self.partner.and_then(|id|m.partners.iter().find(|p|p.id==id)).map(|p|p.name.as_str()).unwrap_or(tr("Inventory only","Только инвентарь"))).show_ui(ui,|ui|{
            ui.selectable_value(&mut self.partner,None,tr("Inventory only","Только инвентарь"));
            for p in &m.partners{ui.selectable_value(&mut self.partner,Some(p.id),format!("{} · {}",if p.trader{tr("Trade","Торговля")}else{tr("Container","Контейнер")},p.name));}
        });
        if old!=self.partner{self.partner_selected=None;self.drag=None;}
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
            if m.dialogue_history.is_empty(){ui.label(&m.line);}
        });
    }
}

#[cfg(test)]
mod integration_055_tests{
    use super::*;
    #[test]fn inventory_exit_clears_transient_state(){let mut p=Panels::default();p.screen=Screen::Inventory;p.partner=Some(7);p.partner_selected=Some(8);p.drag=Some(9);p.escape();assert_eq!(p.screen,Screen::Game);assert_eq!((p.partner,p.partner_selected,p.drag),(None,None,None));}
    #[test]fn loading_escape_cannot_enter_game(){let mut p=Panels::default();p.screen=Screen::Loading;p.escape();assert_eq!(p.screen,Screen::Loading);}
    #[test]fn reset_session_clears_item_selection(){let mut p=Panels::default();p.quick.assign(0,"bandage");p.selected=Some(42);p.order.push(42);p.reset_session_ui();assert!(p.quick.0[0].is_none()&&p.selected.is_none()&&p.order.is_empty());}
}
