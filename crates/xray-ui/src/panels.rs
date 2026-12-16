use crate::{Language,Settings};
use egui::{Color32,RichText};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Screen{Main,Game,Pause,Inventory,Dialogue,Settings}
#[derive(Clone,Debug)]
pub enum Action{Save,Load,Drop(u32),Equip(u32,u16),Choose(String),StartDialogue,Quit}
pub struct Row{pub id:u32,pub section:String,pub name:String,pub grams:u32,pub slots:Vec<u16>}
pub struct Model{pub health:f32,pub stamina:f32,pub weight:f32,pub capacity:f32,pub money:u64,pub npcs:usize,pub rows:Vec<Row>,pub line:String,pub choices:Vec<(String,String)>,pub can_talk:bool}
pub struct Panels{pub screen:Screen,pub settings:Settings,pub status:String,back:Screen}
impl Default for Panels{fn default()->Self{Self{screen:Screen::Main,settings:Settings::default(),status:String::new(),back:Screen::Main}}}
impl Panels{
    pub fn paused(&self)->bool{self.screen!=Screen::Game}
    pub fn escape(&mut self){self.screen=match self.screen{Screen::Main=>Screen::Main,Screen::Game=>Screen::Pause,Screen::Settings=>self.back,_=>Screen::Game};}
    pub fn open_settings(&mut self){self.back=self.screen;self.screen=Screen::Settings;}
    pub fn show(&mut self,ctx:&egui::Context,m:&Model,background:Option<&egui::TextureHandle>,retail:Option<&crate::retail_gui::Skin>,strings:&std::collections::BTreeMap<String,String>)->Vec<Action>{
        if matches!(self.screen,Screen::Main|Screen::Pause){if let Some(actions)=retail.and_then(|r|r.menu(ctx,self,m,strings)){return actions;}}
        let mut a=Vec::new();let lang=self.settings.language;let tr=|en,ru|lang.text(en,ru);
        if self.screen==Screen::Game{
            if !retail.is_some_and(|r|r.hud(ctx,m)) {egui::Area::new(egui::Id::new("hud")).anchor(egui::Align2::LEFT_BOTTOM,[18.,-18.]).interactable(false).show(ctx,|ui|{
                egui::Frame::none().fill(Color32::from_rgba_unmultiplied(20,24,21,220)).inner_margin(12.).show(ui,|ui|{
                    ui.set_width(220.);ui.label(tr("HEALTH","ЗДОРОВЬЕ"));ui.add(egui::ProgressBar::new(m.health).fill(Color32::from_rgb(146,76,58)).show_percentage());
                    ui.label(tr("STAMINA","ВЫНОСЛИВОСТЬ"));ui.add(egui::ProgressBar::new(m.stamina).fill(Color32::from_rgb(125,145,86)).show_percentage());
                    ui.label(format!("{:.1}/{:.1} kg · {} RU",m.weight,m.capacity,m.money));
                });
            });}
            let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground,egui::Id::new("crosshair")));
            let p=ctx.screen_rect().center();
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
            ui.label(RichText::new(tr("ENGINE PREVIEW  •  0.18.0","ПРОТОТИП ДВИЖКА  •  0.18.0")).color(Color32::GRAY));
            ui.separator();ui.add_space(16.);
            match self.screen{
                Screen::Main|Screen::Pause=>{
                    let main=self.screen==Screen::Main;
                    ui.heading(if main{tr("Main menu","Главное меню")}else{tr("Paused","Пауза")});ui.add_space(12.);
                    ui.set_max_width(320.);
                    ui.spacing_mut().button_padding=egui::vec2(18.,9.);
                    ui.spacing_mut().item_spacing.y=7.;
                    if ui.add_sized([240.,36.],egui::Button::new(if main{tr("New game (preview)","Новая игра (прототип)")}else{tr("Resume","Продолжить")})).clicked(){self.screen=Screen::Game;}
                    if !main&&ui.button(tr("Save game","Сохранить игру")).clicked(){a.push(Action::Save);}
                    if ui.button(tr("Load save","Загрузить сохранение")).clicked(){a.push(Action::Load);}
                    if !main&&ui.button(tr("Inventory","Инвентарь")).clicked(){self.screen=Screen::Inventory;}
                    if !main&&ui.add_enabled(m.can_talk,egui::Button::new(tr("Dialogue preview","Диалог (прототип)"))).clicked(){self.screen=Screen::Dialogue;a.push(Action::StartDialogue);}
                    if ui.button(tr("Settings","Настройки")).clicked(){self.back=self.screen;self.screen=Screen::Settings;}
                    if ui.button(tr("Exit","Выход")).clicked(){a.push(Action::Quit);}
                },
                Screen::Settings=>{
                    ui.heading(tr("Settings","Настройки"));
                    ui.horizontal(|ui|{ui.selectable_value(&mut self.settings.language,Language::Russian,"Русский");ui.selectable_value(&mut self.settings.language,Language::English,"English");});
                    ui.checkbox(&mut self.settings.vsync,tr("Vertical synchronization","Вертикальная синхронизация"));
                    ui.add(egui::Slider::new(&mut self.settings.volume,0.0..=1.).text(tr("Sound volume","Громкость звука")));
                    ui.add(egui::Slider::new(&mut self.settings.sensitivity,0.2..=3.).text(tr("Mouse sensitivity","Чувствительность мыши")));
                    ui.label(tr("WASD / Shift / Ctrl / Space · RMB look · E door · F pickup · G drop · I inventory · Escape pause","WASD / Shift / Ctrl / Space · ПКМ обзор · E дверь · F подобрать · G бросить · I инвентарь · Esc пауза"));
                    if ui.button(tr("Back","Назад")).clicked(){self.screen=self.back;}
                },
                Screen::Inventory=>{
                    ui.heading(tr("Inventory","Инвентарь"));ui.label(format!("{:.2}/{:.2} kg · {} RU",m.weight,m.capacity,m.money));
                    egui::ScrollArea::vertical().max_height(380.).show(ui,|ui|{
                        for row in &m.rows{ui.push_id(row.id,|ui|{ui.horizontal_wrapped(|ui|{
                            if let Some(skin)=retail{skin.item_icon(ui,&row.section);}
                            ui.label(format!("{}  ·  {:.2} kg",row.name,row.grams as f32/1000.));
                            if ui.button(tr("Drop","Выбросить")).clicked(){a.push(Action::Drop(row.id));}
                            if let Some(&slot)=row.slots.first(){if ui.button(tr("Equip","Экипировать")).clicked(){a.push(Action::Equip(row.id,slot));}}
                        });ui.separator();});}
                    });
                    if ui.button(tr("Back to game","Вернуться в игру")).clicked(){self.screen=Screen::Game;}
                },
                Screen::Dialogue=>{
                    ui.heading(tr("Dialogue preview","Диалог — прототип"));ui.label(&m.line);
                    for (id,line) in &m.choices{if ui.button(line).clicked(){a.push(Action::Choose(id.clone()));}}
                    if m.choices.is_empty(){ui.label(tr("No supported choices","Нет доступных поддерживаемых реплик"));}
                    if ui.button(tr("Close","Закрыть")).clicked(){self.screen=Screen::Game;}
                },Screen::Game=>{}
            }
            ui.add_space(12.);ui.label(&self.status);
            ui.label(format!("{}: {}",tr("Simulated NPCs","NPC в симуляции"),m.npcs));
        });a
    }
}
