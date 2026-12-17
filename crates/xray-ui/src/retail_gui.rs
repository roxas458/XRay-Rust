use crate::{retail::{Catalog,Layout,Rect,Picture,uv},panels::{Action,Panels,Screen,Model}};
use egui::{Color32,Pos2,Vec2,TextureHandle,Align2,FontId,Sense};
use std::collections::BTreeMap;
pub struct Skin{pub catalog:Catalog,pub images:BTreeMap<String,(TextureHandle,u32,u32)>,pub videos:BTreeMap<String,Video>,pub media_start:std::time::Instant}
pub struct Video{source:crate::video::MenuVideo,texture:TextureHandle,start:std::time::Instant,last:usize,next:std::time::Instant,failed:bool}
impl Video{
    pub fn new(ctx:&egui::Context,mut source:crate::video::MenuVideo)->Result<Self,String>{
        let (w,h,first)=match &mut source{
            crate::video::MenuVideo::Native(v)=>(v.width,v.height,v.next_frame()?),
            crate::video::MenuVideo::Preview(c)=>(c.width,c.height,c.frames.first().ok_or("empty preview")?.clone()),
        };
        let texture=ctx.load_texture("original menu video",egui::ColorImage::from_rgba_unmultiplied([w as usize,h as usize],&first),egui::TextureOptions::LINEAR);
        let now=std::time::Instant::now();
        Ok(Self{source,texture,start:now,last:0,next:now,failed:false})
    }
    fn advance(&mut self,elapsed:f64){
        if self.failed{return;}
        match &mut self.source{
            crate::video::MenuVideo::Native(v)=>{
                let target=(elapsed*v.fps).floor() as usize;
                if target<=self.last{return;}
                self.last+=1;
                match v.next_frame(){Ok(p)=>self.texture.set(egui::ColorImage::from_rgba_unmultiplied([v.width as usize,v.height as usize],&p),egui::TextureOptions::LINEAR),Err(e)=>{eprintln!("XRAY_MENU_VIDEO: {e}");self.failed=true;}}
            },
            crate::video::MenuVideo::Preview(c)=>{
                let index=crate::video::frame_index(elapsed,c.fps,c.frames.len());
                if index!=self.last{self.texture.set(egui::ColorImage::from_rgba_unmultiplied([c.width as usize,c.height as usize],&c.frames[index]),egui::TextureOptions::LINEAR);self.last=index;}
            }
        }
    }
}
fn place(canvas:egui::Rect,r:Rect)->egui::Rect{
    let scale=Vec2::new(canvas.width()/1024.,canvas.height()/768.);
    egui::Rect::from_min_size(canvas.min+Vec2::new(r.x*scale.x,r.y*scale.y),Vec2::new(r.w*scale.x,r.h*scale.y))
}
impl Skin{
    pub fn advance_video(&mut self){let elapsed=self.media_start.elapsed().as_secs_f64();for v in self.videos.values_mut(){v.advance(elapsed);}}
    fn picture(&self,p:&Picture)->Option<(&TextureHandle,egui::Rect)>{self.picture_at(p,0.)}
    fn picture_at(&self,p:&Picture,time:f64)->Option<(&TextureHandle,egui::Rect)>{
        if let Some(v)=self.videos.get(&p.reference).filter(|v|!v.failed){return Some((&v.texture,egui::Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.))));}
        let sprite=self.catalog.sprite(&p.reference,p.crop)?;
        let texture=self.catalog.sequences.get(&sprite.texture).and_then(|s|s.frames.get(s.index(time))).unwrap_or(&sprite.texture);
        let (tex,w,h)=self.images.get(texture).or_else(||self.images.get(&sprite.texture))?;
        let crop=p.animation.and_then(|a|a.crop(sprite.rect?,time,*w,*h)).or(sprite.rect);
        let u=uv(crop,*w,*h)?;
        Some((tex,egui::Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3]))))
    }
    fn layout(&self,name:&str,canvas:egui::Rect)->Option<&Layout>{self.catalog.layout(name,canvas.width()/canvas.height().max(1.)>1.45)}
    pub fn backgrounds(&self,ui:&egui::Ui,name:&str,canvas:egui::Rect)->usize{
        let Some(l)=self.layout(name,canvas)else{return 0;};let mut count=0;
        for p in &l.pictures{
            if let Some((tex,uv))=self.picture_at(p,self.media_start.elapsed().as_secs_f64()){
                if p.name.to_ascii_lowercase().contains("magnifire")||p.name.to_ascii_lowercase().contains("magnifier"){continue;}
                ui.painter().image(tex.id(),place(canvas,p.rect),uv,Color32::from_white_alpha(p.opacity));count+=1;
            }
        }count
    }
    pub fn bitmap_caption(&self,painter:&egui::Painter,pos:Pos2,text:&str,size:f32,color:Color32)->bool{
        let Some(font)=&self.catalog.menu_font else{return false;};let Some((tex,w,h))=self.images.get(&font.texture)else{return false;};
        if text.chars().any(|c|!c.is_whitespace()&&font.glyphs.get(&c).and_then(|r|uv(Some(*r),*w,*h)).is_none()){return false;}
        let scale=size/font.height;
        let width=text.chars().map(|c|if c.is_whitespace(){size*0.4}else{font.glyphs[&c].w*scale}).sum::<f32>();
        let mut x=pos.x-width*0.5;
        for c in text.chars(){if c.is_whitespace(){x+=size*0.4;continue;}let r=font.glyphs[&c];let u=uv(Some(r),*w,*h).unwrap();let target=egui::Rect::from_min_size(Pos2::new(x,pos.y-size*0.5),Vec2::new(r.w*scale,size));painter.image(tex.id(),target,egui::Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3])),color);x+=r.w*scale;}
        true
    }
    pub fn cursor(&self,ctx:&egui::Context)->bool{
        let Some(s)=self.catalog.sprites.get("retail_cursor")else{return false;};let Some((tex,w,h))=self.images.get(&s.texture)else{return false;};let crop=self.catalog.layouts.values().flat_map(|l|l.pictures.iter()).find(|p|p.reference.contains("ui_ani_cursor")).and_then(|p|p.animation).and_then(|a|a.crop(s.rect?,ctx.input(|i|i.time),*w,*h)).or(s.rect);
        let Some(u)=uv(crop,*w,*h)else{return false;};
        let Some(pos)=ctx.pointer_hover_pos()else{return false;};ctx.set_cursor_icon(egui::CursorIcon::None);
        ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip,egui::Id::new("retail_cursor"))).image(tex.id(),egui::Rect::from_min_size(pos,Vec2::splat(40.*ctx.screen_rect().height()/768.)),egui::Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3])),Color32::WHITE);true
    }
    pub fn map(&self,ui:&mut egui::Ui,m:&Model,size:Vec2)->bool{
        let Some(map)=&self.catalog.map else{return false;};let Some((tex,w,h))=self.images.get(&map.texture)else{return false;};let Some([u,v])=map.position(m.position)else{return false;};
        let size=Vec2::new(size.x,size.y.min(size.x*(*h as f32/ *w as f32)));let (rect,_)=ui.allocate_exact_size(size,Sense::hover());
        ui.painter().image(tex.id(),rect,egui::Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);let p=rect.min+Vec2::new(rect.width()*u,rect.height()*v);ui.painter().circle_filled(p,4.,Color32::from_rgb(220,210,120));true
    }
    pub fn radar(&self,ui:&mut egui::Ui,m:&Model,size:f32)->bool{
        let Some(map)=&self.catalog.map else{return false;};let Some((tex,_,_))=self.images.get(&map.texture)else{return false;};
        let radius=65.;let offsets=[[-radius,-radius],[radius,-radius],[radius,radius],[-radius,radius]];
        let Some(coords)=offsets.iter().map(|&o|crate::retail::radar_uv(map,m.position,m.yaw,o)).collect::<Option<Vec<_>>>() else{return false;};
        let (rect,_)=ui.allocate_exact_size(Vec2::splat(size),Sense::hover());
        let points=[rect.left_top(),rect.right_top(),rect.right_bottom(),rect.left_bottom()];
        let mut mesh=egui::Mesh::with_texture(tex.id());
        for (pos,uv) in points.into_iter().zip(coords){mesh.vertices.push(egui::epaint::Vertex{pos,uv:Pos2::new(uv[0],uv[1]),color:Color32::WHITE});}
        mesh.indices.extend_from_slice(&[0,1,2,0,2,3]);ui.painter().add(egui::Shape::mesh(mesh));
        let painter=ui.painter_at(rect);
        painter.rect_stroke(rect,0.,egui::Stroke::new(2.,Color32::from_rgb(128,133,106)));
        painter.circle_stroke(rect.center(),size*0.36,egui::Stroke::new(1.,Color32::from_white_alpha(100)));
        painter.add(egui::Shape::convex_polygon(vec![rect.center()+Vec2::new(0.,-7.),rect.center()+Vec2::new(-5.,5.),rect.center()+Vec2::new(5.,5.)],Color32::from_rgb(235,220,150),egui::Stroke::NONE));
        true
    }
    pub fn equipment_rects(&self,canvas:egui::Rect)->BTreeMap<u16,egui::Rect>{
        self.layout("actor_menu",canvas).or_else(||self.layout("ui_inventory",canvas)).map(|l|l.equipment.iter().map(|(&slot,&r)|(slot,place(canvas,r))).collect()).unwrap_or_default()
    }
    pub fn item_size(&self,section:&str)->(usize,usize){self.catalog.sprites.get(&format!("item:{}",section.to_ascii_lowercase())).and_then(|s|s.rect).map_or((1,1),|r|((r.w/50.).ceil() as usize,(r.h/50.).ceil() as usize))}
    pub fn paint_item(&self,ui:&egui::Ui,section:&str,rect:egui::Rect)->bool{
        let key=format!("item:{}",section.to_ascii_lowercase());let Some(s)=self.catalog.sprites.get(&key)else{return false;};let Some((t,w,h))=self.images.get(&s.texture)else{return false;};let Some(u)=uv(s.rect,*w,*h)else{return false;};
        ui.painter().image(t.id(),rect,egui::Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3])),Color32::WHITE);true
    }
    pub fn item_icon(&self,ui:&mut egui::Ui,section:&str){
        let key=format!("item:{}",section.to_ascii_lowercase());
        let Some(sprite)=self.catalog.sprites.get(&key) else{return;};
        let Some((tex,w,h))=self.images.get(&sprite.texture) else{return;};
        let Some(u)=uv(sprite.rect,*w,*h) else{return;};
        let Some(r)=sprite.rect else{return;};
        let scale=(72./r.w.max(r.h)).min(1.);
        let size=Vec2::new(r.w*scale,r.h*scale);
        let (rect,_)=ui.allocate_exact_size(size,Sense::hover());
        ui.painter().image(tex.id(),rect,egui::Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3])),Color32::WHITE);
    }
    pub fn panel_art(&self,ui:&egui::Ui,screen:Screen,canvas:egui::Rect){
        let candidates:&[&str]=match screen{
            Screen::Inventory=>&["actor_menu","ui_inventory"],
            Screen::Dialogue=>&["talk","ui_talk"],
            Screen::Difficulty=>&["ui_mm_main"],Screen::Settings=>&["ui_mm_opt"],Screen::Pda=>&["pda","pda_wnd"],Screen::Save=>&["ui_mm_save_dlg"],Screen::Load=>&["ui_mm_load_dlg"],
            _=>&[],
        };
        for name in candidates{
            if let Some(l)=self.layout(name,canvas){
                // Only large decorative backgrounds, not fake functional controls.
                for p in l.pictures.iter().filter(|p|p.rect.w>=220.&&p.rect.h>=100.){
                    if let Some((tex,uv))=self.picture(p){ui.painter().image(tex.id(),place(canvas,p.rect),uv,Color32::from_white_alpha(120));}
                }
                break;
            }
        }
    }
    pub fn menu(&self,ctx:&egui::Context,p:&mut Panels,m:&Model,strings:&BTreeMap<String,String>)->Option<Vec<Action>>{
        let canvas=ctx.screen_rect();
        let layout=self.layout("ui_mm_main",canvas)?;
        // Use the explicit page for this session state; fall back only to a page
        // with recognised controls, never execute embedded script callbacks.
        let main=p.screen==Screen::Main;
        let difficulty=p.screen==Screen::Difficulty;
        let entries=if difficulty{layout.pages.get("menu_new_game")}else if main{
            layout.pages.get("menu_main_logout").or_else(||layout.pages.get("menu_main"))
        }else{
            layout.pages.get("menu_main_single").or_else(||layout.pages.get("menu_main_login")).or_else(||layout.pages.get("menu_main"))
        }.or_else(||layout.pages.values().find(|v|v.iter().any(|e|kind(&e.name)==Some("load"))))?;
        let controls=entries.iter().filter_map(|e|if difficulty{difficulty_kind(&e.name).map(|k|(e,k))}else{kind(&e.name).map(|k|(e,k))}).collect::<Vec<_>>();
        if controls.is_empty()||!controls.iter().any(|(_,k)|if difficulty{matches!(*k,"novice"|"stalker"|"veteran"|"master")}else{*k==if main{"new"}else{"resume"}})||!layout.pictures.iter().any(|p|self.picture(p).is_some()){return None;}
        let language=p.settings.language;
        let tr=|en,ru|language.text(en,ru);
        let mut actions=Vec::new();
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_rgb(12,14,12))).show(ctx,|ui|{
            let _=self.backgrounds(ui,"ui_mm_main",canvas);
            let area=layout.menu;let h=layout.row_height.max(20.);
            for (index,(entry,k)) in controls.iter().enumerate(){
                let rect=place(canvas,Rect{x:area.x,y:area.y+h*index as f32,w:area.w,h});
                let enabled=match *k{"resume"|"save"=>!main,"new"=>main,"dialogue"=>!main&&m.can_talk,"inventory"=>!main,_=>true};
                let response=ui.interact(rect,ui.id().with((&entry.name,index)),Sense::click());
                let fallback=match *k{"novice"=>tr("Novice","Новичок"),"stalker"=>tr("Stalker","Сталкер"),"veteran"=>tr("Veteran","Ветеран"),"master"=>tr("Master","Мастер"),"back"=>tr("Back","Назад"),"new"=>tr("New game","Новая игра"),"resume"=>tr("Return to game","Вернуться в игру"),"load"=>tr("Load game","Загрузить игру"),"save"=>tr("Save game","Сохранить игру"),"settings"=>tr("Options","Опции"),"quit"=>tr("Exit","Выход"),"inventory"=>tr("Inventory","Инвентарь"),_=>tr("Dialogue","Диалог")};
                let caption=strings.get(&entry.caption).map(String::as_str).filter(|s|!s.trim().is_empty()).unwrap_or(fallback);
                let highlighted=enabled&&(response.hovered()||response.has_focus());
                let fade=ctx.animate_bool(response.id,highlighted);
                let color=if !enabled{Color32::GRAY}else{Color32::from_rgb((190.+32.*fade) as u8,(190.+8.*fade) as u8,(166.-22.*fade) as u8)};
                if fade>0.01{
                    if let Some(picture)=layout.pictures.iter().find(|p|p.name.to_ascii_lowercase().contains("magnifire")||p.name.to_ascii_lowercase().contains("magnifier")){
                        if let Some((tex,uv))=self.picture_at(picture,ctx.input(|i|i.time)){
                            let art=place(canvas,picture.rect);let target=egui::Rect::from_center_size(Pos2::new(art.center().x,rect.center().y),art.size());
                            ui.painter().image(tex.id(),target,uv,Color32::from_white_alpha((fade*255.) as u8));
                        }
                    }
                }
                let font=FontId::proportional((h*canvas.height()/768.*0.77).clamp(12.,34.));
                if !self.bitmap_caption(ui.painter(),rect.center(),caption,font.size,color){ui.painter().text(rect.center(),Align2::CENTER_CENTER,caption,font,color);}
                if enabled&&(response.clicked()||(response.has_focus()&&ui.input(|i|i.key_pressed(egui::Key::Enter)))){match *k{
                    "novice"|"stalker"|"veteran"|"master"=>{p.difficulty=match *k{"novice"=>0,"stalker"=>1,"veteran"=>2,_=>3};p.screen=Screen::Game;},"back"=>p.escape(),"new"=>p.open_difficulty(),"resume"=>p.screen=Screen::Game,"load"=>p.open_save(true),"save"=>p.open_save(false),
                    "settings"=>p.open_settings(),"quit"=>actions.push(Action::Quit),"inventory"=>p.screen=Screen::Inventory,
                    "dialogue"=>{p.screen=Screen::Dialogue;actions.push(Action::StartDialogue);},_=>{}
                }}
            }
            // Access the current preview's inventory and dialogue even where
            // the retail pause menu has no corresponding entries.
            if !main&&!difficulty{
                egui::Area::new(egui::Id::new("preview_tools")).anchor(Align2::RIGHT_BOTTOM,[-14.,-30.]).show(ctx,|ui|{
                    ui.horizontal(|ui|{
                        if ui.button(tr("Inventory","Инвентарь")).clicked(){p.screen=Screen::Inventory;}
                        if ui.add_enabled(m.can_talk,egui::Button::new(tr("Dialogue","Диалог"))).clicked(){p.screen=Screen::Dialogue;actions.push(Action::StartDialogue);}
                    });
                });
            }
            ui.painter().text(canvas.right_bottom()-Vec2::new(12.,8.),Align2::RIGHT_BOTTOM,concat!("XRay-Rust ",env!("CARGO_PKG_VERSION")," · preview"),FontId::proportional(11.),Color32::GRAY);
            if !p.status.is_empty(){ui.painter().text(canvas.left_bottom()+Vec2::new(12.,-8.),Align2::LEFT_BOTTOM,&p.status,FontId::proportional(12.),Color32::LIGHT_GRAY);}
        });
        Some(actions)
    }
    pub fn hud(&self,ctx:&egui::Context,m:&Model)->bool{
        let canvas=ctx.screen_rect();let Some(layout)=self.layout("maingame",canvas)else{return false;};
        let find=|names:&[&str]|names.iter().find_map(|name|layout.anchors.get(*name).copied());
        let Some(health)=find(&["health","health_bar","progress_bar_health","progress_health"])else{return false;};
        let Some(stamina)=find(&["stamina","power","power_bar","progress_bar_power","progress_power"])else{return false;};
        let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Background,egui::Id::new("retail_hud")));
        for p in &layout.pictures{
            // Only draw bars and their framing, no misleading empty radar/status icons.
            let name=p.name.to_ascii_lowercase();
            if !(name.contains("health")||name.contains("stamina")||name.contains("power")){continue;}
            if let Some((t,uv))=self.picture(p){painter.image(t.id(),place(canvas,p.rect),uv,Color32::WHITE);}
        }
        for (r,value,color) in [(health,m.health,Color32::from_rgb(148,68,51)),(stamina,m.stamina,Color32::from_rgb(131,148,83))]{
            let rect=place(canvas,r);painter.rect_filled(rect,1.,Color32::from_black_alpha(170));
            let filled=egui::Rect::from_min_size(rect.min,Vec2::new(rect.width()*value.clamp(0.,1.),rect.height()));
            painter.rect_filled(filled,1.,color);
        }
        let status=[(&["weight","weight_value","weight_text"][..],format!("{:.1}/{:.1}",m.weight,m.capacity)),(&["money","money_value","money_text"][..],format!("{}",m.money)),(&["clock","time","clock_value"][..],format!("{:02}:{:02}",(m.time/3600.) as u32%24,(m.time/60.) as u32%60))];
        for (names,value) in status{
            if let Some(r)=find(names){let rect=place(canvas,r);painter.text(rect.center(),Align2::CENTER_CENTER,value,FontId::proportional((rect.height()*0.72).clamp(10.,22.)),Color32::LIGHT_GRAY);}
        }
        true
    }
}
fn kind(name:&str)->Option<&'static str>{
    match name.to_ascii_lowercase().as_str(){
        "btn_new_game"|"btn_newgame"=>Some("new"),
        "btn_return"|"btn_resume"|"btn_back"|"btn_return_game"=>Some("resume"),
        "btn_load"|"btn_load_game"|"btn_loadgame"|"btn_last_save"=>Some("load"),
        "btn_save"|"btn_save_game"|"btn_savegame"=>Some("save"),
        "btn_options"|"btn_opt"|"btn_settings"=>Some("settings"),
        "btn_quit"|"btn_exit"|"btn_quit_game"=>Some("quit"),
        "btn_inventory"=>Some("inventory"),"btn_dialogue"=>Some("dialogue"),_=>None,
    }
}
#[cfg(test)]
mod tests{use super::*;#[test]fn callbacks_are_whitelisted(){assert_eq!(kind("btn_new_game"),Some("new"));assert_eq!(kind("btn_credits"),None);}}

fn difficulty_kind(name:&str)->Option<&'static str>{
    match name.to_ascii_lowercase().as_str(){
        "btn_novice"|"btn_new_game_novice"|"btn_game_novice"|"btn_game_0"=>Some("novice"),
        "btn_stalker"|"btn_new_game_stalker"|"btn_game_stalker"|"btn_game_1"=>Some("stalker"),
        "btn_veteran"|"btn_new_game_veteran"|"btn_game_veteran"|"btn_game_2"=>Some("veteran"),
        "btn_master"|"btn_new_game_master"|"btn_game_master"|"btn_game_3"=>Some("master"),
        "btn_back"|"btn_cancel"|"btn_return"=>Some("back"),_=>None,
    }
}
#[cfg(test)]
mod difficulty_tests{use super::*;#[test]fn known_buttons(){assert_eq!(difficulty_kind("btn_game_3"),Some("master"));assert_eq!(difficulty_kind("unknown"),None);}}
