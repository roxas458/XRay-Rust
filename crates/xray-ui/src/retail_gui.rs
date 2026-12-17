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
                let now=std::time::Instant::now();
                if now<self.next{return;}
                let period=std::time::Duration::from_secs_f64(1./v.fps.clamp(1.,120.));
                self.next=now+period;
                self.last=self.last.saturating_add(1);
                match v.next_frame(){Ok(p)=>self.texture.set(egui::ColorImage::from_rgba_unmultiplied([v.width as usize,v.height as usize],&p),egui::TextureOptions::LINEAR),Err(e)=>{eprintln!("XRAY_MENU_VIDEO: {e}");self.failed=true;}}
            },
            crate::video::MenuVideo::Preview(c)=>{
                let index=crate::video::frame_index(elapsed,c.fps,c.frames.len());
                if index!=self.last{self.texture.set(egui::ColorImage::from_rgba_unmultiplied([c.width as usize,c.height as usize],&c.frames[index]),egui::TextureOptions::LINEAR);self.last=index;}
            }
        }
    }
}
fn fitted_canvas(canvas:egui::Rect,layout:&Layout)->egui::Rect{
    let wide=layout.source.to_ascii_lowercase().contains("_16.xml");
    let [w,h]=crate::retail::canvas_size(canvas.width(),canvas.height(),wide);
    egui::Rect::from_center_size(canvas.center(),Vec2::new(w,h))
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
                if l.moving_art(p){continue;}
                ui.painter().image(tex.id(),place(canvas,p.rect),uv,Color32::from_white_alpha(p.opacity));count+=1;
            }
        }count
    }
    pub fn bitmap_caption(&self,painter:&egui::Painter,pos:Pos2,text:&str,size:f32,color:Color32)->bool{
        self.bitmap_caption_for(painter,pos,text,size,color,None)
    }
    fn bitmap_caption_for(&self,painter:&egui::Painter,pos:Pos2,text:&str,size:f32,color:Color32,font_name:Option<&str>)->bool{
        let eligible=|font:&&crate::retail::BitmapFont|self.images.get(&font.texture).is_some_and(|(_,w,h)|font.height.is_finite()&&font.height>0.&&text.chars().all(|c|c.is_whitespace()||font.glyphs.get(&c).and_then(|r|uv(Some(*r),*w,*h)).is_some()));
        let Some(font)=font_name.and_then(|n|self.catalog.fonts.get(n)).into_iter().chain(self.catalog.menu_font.as_ref()).chain(self.catalog.fonts.values()).find(eligible)else{return false;};let Some((tex,w,h))=self.images.get(&font.texture)else{return false;};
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
    fn sprite_image(&self,reference:&str)->Option<(&TextureHandle,egui::Rect)>{
        let sprite=self.catalog.sprite(reference,None)?;
        let (tex,w,h)=self.images.get(&sprite.texture)?;
        let u=uv(sprite.rect,*w,*h)?;
        Some((tex,egui::Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3]))))
    }
    fn button_image(&self,l:&Layout,name:&str,state:&str)->Option<(&TextureHandle,egui::Rect)>{
        if let Some((tex,uv))=l.states.get(name).and_then(|s|s.get(state)).and_then(|r|self.sprite_image(r)){return Some((tex,uv));}
        let p=l.pictures.iter().find(|p|p.name==name)?;
        let suffix=state.strip_prefix("texture").unwrap_or("");
        let key=format!("{}{suffix}",p.reference);
        if self.catalog.sprites.contains_key(&key){if let Some(v)=self.sprite_image(&key){return Some(v);}}
        self.picture(p)
    }
    fn dialog_button(&self,ui:&mut egui::Ui,l:&Layout,name:&str,rect:egui::Rect,caption:&str,enabled:bool,selected:bool)->bool{
        let response=ui.interact(rect,ui.id().with(("retail_dialog",name)),Sense::click());
        let hot=enabled&&(response.hovered()||selected||response.has_focus());
        let state=if !enabled{"texture_d"}else if response.is_pointer_button_down_on()||selected{"texture_t"}else if hot{"texture_h"}else{"texture_e"};
        if let Some((tex,uv))=self.button_image(l,name,state){ui.painter().image(tex.id(),rect,uv,Color32::WHITE);}
        else{ui.painter().rect_filled(rect,1.,if hot{Color32::from_rgb(63,66,50)}else{Color32::from_rgb(36,39,33)});ui.painter().rect_stroke(rect,1.,egui::Stroke::new(1.,Color32::from_gray(90)));}
        let color=if enabled{Color32::LIGHT_GRAY}else{Color32::GRAY};
        let size=(rect.height()*0.68).min(rect.width()/(caption.chars().count().max(1) as f32*0.52)).clamp(8.,28.);
        if !self.bitmap_caption_for(ui.painter(),rect.center(),caption,size,color,Some("letterica18")){ui.painter().text(rect.center(),Align2::CENTER_CENTER,caption,FontId::proportional(size),color);}
        enabled&&response.clicked()
    }
    // egui provides input/scrolling, while a resolved retail atlas supplies the visual.
    fn retail_toggle(&self,ui:&mut egui::Ui,id:&str,label:&str,value:&mut bool){
        let size=ui.available_width().max(32.);
        let h=ui.text_style_height(&egui::TextStyle::Body).max(22.)+5.;
        let (rect,response)=ui.allocate_exact_size(Vec2::new(size,h),Sense::click());
        if response.clicked(){*value=!*value;}
        let key=if *value{"ui_checker_t"}else if response.hovered(){"ui_checker_h"}else{"ui_checker_e"};
        let icon=egui::Rect::from_center_size(rect.left_center()+Vec2::new(h*0.5,0.),Vec2::splat(h*0.72));
        if let Some((tex,uv))=self.sprite_image(key){ui.painter().image(tex.id(),icon,uv,Color32::WHITE);}
        else{ui.painter().rect_stroke(icon,1.,egui::Stroke::new(1.,Color32::from_gray(145)));if *value{ui.painter().text(icon.center(),Align2::CENTER_CENTER,"✓",FontId::proportional(h*0.7),Color32::WHITE);}}
        ui.painter().text(rect.left_center()+Vec2::new(h+5.,0.),Align2::LEFT_CENTER,label,FontId::proportional(h*0.63),if response.hovered(){Color32::WHITE}else{Color32::from_rgb(211,210,194)});
        let _=id;
    }
    fn retail_video_options(&self,ui:&mut egui::Ui,p:&mut Panels){
        use crate::preferences::{Resolution,Renderer,EFFECTS};
        let lang=p.settings.language;let tr=|en,ru|lang.text(en,ru);
        self.retail_toggle(ui,"vsync",tr("Vertical synchronization","Вертикальная синхронизация"),&mut p.settings.vsync);
        ui.horizontal(|ui|{
            ui.label(tr("Resolution","Разрешение"));
            egui::ComboBox::from_id_source("retail_resolution").selected_text(p.graphics.resolution.label()).show_ui(ui,|ui|{for r in Resolution::ALL{ui.selectable_value(&mut p.graphics.resolution,r,r.label());}});
        });
        self.retail_toggle(ui,"fullscreen",tr("Fullscreen","Полноэкранный режим"),&mut p.graphics.fullscreen);
        ui.horizontal(|ui|{
            ui.label(tr("Renderer","Режим рендера"));
            egui::ComboBox::from_id_source("retail_renderer").selected_text(p.graphics.renderer.label()).show_ui(ui,|ui|{for r in Renderer::ALL{ui.selectable_value(&mut p.graphics.renderer,r,r.label());}});
        });
        if p.graphics.renderer==Renderer::Forward{ui.label(tr("Additional effects require Deferred.","Для дополнительных эффектов выберите Deferred."));}
        else{for (i,(_,en,ru)) in EFFECTS.iter().enumerate(){self.retail_toggle(ui,en,tr(en,ru),&mut p.graphics.effects[i]);}}
        ui.separator();ui.label(tr("Renderer changes apply after restart or next scene.","Графический режим применяется при перезапуске или загрузке сцены."));
    }
    pub fn dialog(&self,ctx:&egui::Context,p:&mut Panels,m:&Model,strings:&BTreeMap<String,String>)->Option<Vec<Action>>{
        let screen=p.screen;
        let name=match screen{Screen::Settings=>"ui_mm_opt",Screen::Save=>"ui_mm_save_dlg",Screen::Load=>"ui_mm_load_dlg",_=>return None};
        let canvas=ctx.screen_rect();let l=self.layout(name,canvas)?;
        let is_settings=screen==Screen::Settings;
        let is_load=screen==Screen::Load;
        if !l.pictures.iter().any(|pic|l.within(pic,"background")&&self.picture(pic).is_some()){return None;}
        if is_settings{l.anchor("dialog")?;l.dialog_anchor("btn_accept")?;l.dialog_anchor("btn_cancel")?;l.dialog_anchor("tab_size")?;}else{l.anchor("form")?;l.anchor("list")?;l.anchor("btn_cancel")?;l.anchor(if is_load{"btn_load"}else{"btn_save"})?;}
        let canvas=fitted_canvas(canvas,l);
        let lang=p.settings.language;let tr=|en,ru|lang.text(en,ru);
        let mut actions=Vec::new();
        let loc=|id:&str,default:&str|strings.get(id).cloned().unwrap_or_else(||default.to_owned());
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx,|ui|{
            for pic in l.pictures.iter().filter(|pic|l.within(pic,"background")||if is_settings{l.within(pic,"dialog")}else{l.within(pic,"form")&&!pic.name.starts_with("btn_")}){
                if let Some((tex,uv))=self.picture_at(pic,self.media_start.elapsed().as_secs_f64()){ui.painter().image(tex.id(),place(canvas,pic.rect),uv,Color32::from_white_alpha(pic.opacity));}
            }
            if is_settings{
                for (id,key,en,ru,translation) in [(0,"video","Video","Видео","ui_mm_video"),(1,"sound","Sound","Звук","ui_mm_sound"),(2,"gameplay","Game","Игра","ui_mm_gameplay"),(3,"controls","Controls","Управление","ui_mm_controls")]{
                    if let Some(r)=l.dialog_anchor(key){if self.dialog_button(ui,l,key,place(canvas,r),&loc(translation,tr(en,ru)),true,p.options_tab==id){p.options_tab=id;}}
                }
                let area=place(canvas,l.dialog_anchor("tab_size").unwrap());
                ui.allocate_ui_at_rect(area,|ui|{
                    ui.set_clip_rect(area);
                    egui::ScrollArea::vertical().max_height(area.height()).show(ui,|ui|{ui.set_width((area.width()-16.).max(1.));let mut style=ui.style().as_ref().clone();style.text_styles.insert(egui::TextStyle::Body,FontId::proportional((canvas.height()/768.*16.).clamp(12.,24.)));style.visuals.override_text_color=Some(Color32::from_rgb(218,216,199));ui.set_style(style);if p.options_tab==0{self.retail_video_options(ui,p);}else{p.settings_tab(ui);}});
                });
                if self.dialog_button(ui,l,"btn_accept",place(canvas,l.dialog_anchor("btn_accept").unwrap()),&loc("ui_mm_apply",tr("Apply","Применить")),true,false){p.accept_settings();actions.push(Action::ApplySettings);}
                if self.dialog_button(ui,l,"btn_cancel",place(canvas,l.dialog_anchor("btn_cancel").unwrap()),&loc("ui_mm_cancel",tr("Cancel","Отмена")),true,false){p.cancel_settings();}
            }else{
                if let Some(r)=l.anchor("caption"){let rect=place(canvas,r);let title=loc(if is_load{"ui_mm_load_game"}else{"ui_mm_save_game"},if is_load{tr("Load game","Загрузка игры")}else{tr("Save game","Сохранение игры")});if !self.bitmap_caption_for(ui.painter(),rect.center(),&title,rect.height()*0.85,Color32::LIGHT_GRAY,Some("graffiti32")){ui.painter().text(rect.center(),Align2::CENTER_CENTER,title,FontId::proportional(rect.height()*0.8),Color32::LIGHT_GRAY);}}
                if !is_load{if let Some(r)=l.anchor("edit"){let area=place(canvas,r);ui.put(area,egui::TextEdit::singleline(&mut p.save_name).char_limit(64).hint_text(tr("Save name","Имя сохранения")));}}
                if is_load{
                    if let Some(r)=l.anchor("picture"){let rect=place(canvas,r);if let Some(t)=p.thumbnails.get(&p.slot){ui.painter().image(t.id(),rect,egui::Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);}}
                    if let Some(r)=l.anchor("file_caption"){let rect=place(canvas,r);ui.painter().text(rect.left_center(),Align2::LEFT_CENTER,m.save_labels.get(p.slot).and_then(|s|s.as_deref()).unwrap_or(tr("Empty slot","Пустой слот")),FontId::proportional((rect.height()*0.8).clamp(10.,24.)),Color32::LIGHT_GRAY);}
                }
                let area=place(canvas,l.anchor("list").unwrap());let h=(area.height()/m.save_labels.len().max(1) as f32).min(24.);
                for (slot,label) in m.save_labels.iter().enumerate(){let rect=egui::Rect::from_min_size(area.min+Vec2::new(0.,slot as f32*h),Vec2::new(area.width(),h));
                    let response=ui.interact(rect,ui.id().with(("save_slot",slot)),Sense::click());
                    if p.slot==slot||response.hovered(){ui.painter().rect_filled(rect,0.,Color32::from_rgba_unmultiplied(110,115,78,100));}
                    ui.painter().text(rect.left_center()+Vec2::new(5.,0.),Align2::LEFT_CENTER,format!("{} · {}",slot+1,label.as_deref().unwrap_or(tr("Empty slot","Пустой слот"))),FontId::proportional((h*0.72).clamp(10.,22.)),Color32::LIGHT_GRAY);
                    if response.clicked(){p.slot=slot;p.overwrite=None;}
                }
                let occupied=m.save_labels.get(p.slot).is_some_and(Option::is_some);
                let key=if is_load{"btn_load"}else{"btn_save"};
                let caption=if is_load{loc("ui_mm_load",tr("Load","Загрузить"))}else if p.overwrite==Some(p.slot){tr("Confirm overwrite","Подтвердить").to_owned()}else{loc("ui_mm_save",tr("Save","Сохранить"))};
                if self.dialog_button(ui,l,key,place(canvas,l.anchor(key).unwrap()),&caption,!is_load||occupied,false){if is_load{actions.push(Action::Load(p.slot));}else if let Some(a)=p.request_save(occupied){actions.push(a);}}
                if let Some(r)=l.anchor("btn_delete"){self.dialog_button(ui,l,"btn_delete",place(canvas,r),&loc("ui_mm_delete",tr("Delete","Удалить")),false,false);}
                if self.dialog_button(ui,l,"btn_cancel",place(canvas,l.anchor("btn_cancel").unwrap()),&loc("ui_mm_cancel",tr("Cancel","Отмена")),true,false){p.close_dialog();}
            }
            if !p.status.is_empty(){ui.painter().text(canvas.left_bottom()+Vec2::new(12.,-8.),Align2::LEFT_BOTTOM,&p.status,FontId::proportional(12.),Color32::LIGHT_GRAY);}
        });
        Some(actions)
    }
    pub fn menu(&self,ctx:&egui::Context,p:&mut Panels,m:&Model,strings:&BTreeMap<String,String>)->Option<Vec<Action>>{
        let canvas=ctx.screen_rect();
        let layout=self.layout("ui_mm_main",canvas)?;
        let canvas=fitted_canvas(canvas,layout);
        let main=p.screen==Screen::Main;
        let difficulty=p.screen==Screen::Difficulty;
        let has_save=m.save_labels.iter().any(Option::is_some);
        let (page,entries)=layout.page(main,difficulty,has_save,m.health<=0.)?;
        let controls=entries.iter().map(|e|(e,if difficulty{difficulty_kind(&e.name)}else{kind(&e.name)})).collect::<Vec<_>>();
        let has_art=layout.pictures.iter().any(|p|!layout.moving_art(p)&&self.picture(p).is_some());
        if controls.is_empty()||!has_art{return None;}
        let enabled=|k:Option<&str>|match k{
            Some("resume"|"save")=>!main&&!difficulty,
            Some("new")=>main,
            Some("load"|"lastsave")=>has_save,
            Some("dialogue")=>!main&&m.can_talk,
            Some("inventory")=>!main,
            Some("credits"|"network"|"disconnect"|"logout")|None=>false,
            _=>true,
        };
        let selectable=controls.iter().enumerate().filter(|(_,(_,k))|enabled(*k)).map(|(i,_)|i).collect::<Vec<_>>();
        if p.menu_page!=page{
            p.menu_page=page.to_owned();p.menu_focus=selectable.first().copied();
        }
        let old_focus=p.menu_focus;
        let movement=ctx.input(|i|if i.key_pressed(egui::Key::ArrowDown){1}else if i.key_pressed(egui::Key::ArrowUp){-1}else{0});
        if movement!=0&&!selectable.is_empty(){
            let at=p.menu_focus.and_then(|f|selectable.iter().position(|&i|i==f)).unwrap_or(0);
            p.menu_focus=Some(selectable[(at as isize+movement).rem_euclid(selectable.len() as isize) as usize]);
        }
        let keyboard=ctx.input(|i|i.key_pressed(egui::Key::Enter)||i.key_pressed(egui::Key::Space));
        let language=p.settings.language;
        let tr=|en,ru|language.text(en,ru);
        let rows=layout.menu_rows(page,controls.len());
        let font_name=layout.page_styles.get(page).and_then(|s|s.font.as_deref());
        let mut actions=Vec::new();
        let mut activate=None;
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx,|ui|{
            for pic in layout.pictures.iter().filter(|pic|!layout.moving_art(pic)){
                if let Some((tex,uv))=self.picture_at(pic,self.media_start.elapsed().as_secs_f64()){ui.painter().image(tex.id(),place(canvas,pic.rect),uv,Color32::from_white_alpha(pic.opacity));}
            }
            let mut responses=Vec::new();
            for (index,((entry,k),row)) in controls.iter().zip(&rows).enumerate(){
                let rect=place(canvas,*row);
                let response=ui.interact(rect,ui.id().with((page,&entry.name,index)),Sense::click());
                if enabled(*k)&&response.hovered()&&ui.input(|i|i.pointer.delta().length_sq()>0.){p.menu_focus=Some(index);}
                if enabled(*k)&&response.clicked(){activate=Some(index);}
                responses.push((rect,response));
            }
            if keyboard&&activate.is_none(){activate=p.menu_focus.filter(|i|selectable.contains(i));}
            if let Some(i)=p.menu_focus.filter(|i|selectable.contains(i)){
                let rect=responses[i].0;
                let anchor=layout.pictures.iter().find(|pic|pic.name.eq_ignore_ascii_case("magnifire")||pic.name.eq_ignore_ascii_case("magnifier")).or_else(||layout.pictures.iter().find(|pic|layout.moving_art(pic)));
                if let Some(anchor)=anchor{
                    let dy=rect.center().y-place(canvas,anchor.rect).center().y;
                    for pic in layout.pictures.iter().filter(|pic|layout.moving_art(pic)){
                        if let Some((tex,uv))=self.picture_at(pic,self.media_start.elapsed().as_secs_f64()){
                            ui.painter().image(tex.id(),place(canvas,pic.rect).translate(Vec2::new(0.,dy)),uv,Color32::from_white_alpha(pic.opacity));
                        }
                    }
                }
            }
            for (index,((entry,k),(rect,response))) in controls.iter().zip(responses).enumerate(){
                let k=k.unwrap_or("");
                let fallback=match k{
                    "novice"=>tr("Novice","Новичок"),"stalker"=>tr("Stalker","Сталкер"),"veteran"=>tr("Veteran","Ветеран"),"master"=>tr("Master","Мастер"),"back"=>tr("Back","Назад"),"new"=>tr("New game","Новая игра"),"resume"=>tr("Return to game","Вернуться в игру"),"load"=>tr("Load game","Загрузить игру"),"lastsave"=>tr("Last save","Последнее сохранение"),"save"=>tr("Save game","Сохранить игру"),"settings"=>tr("Options","Опции"),"quit"=>tr("Exit","Выход"),"credits"=>tr("Credits","Авторы"),"network"=>tr("Multiplayer","Сетевая игра"),"disconnect"=>tr("Exit to menu","Выйти в меню"),"logout"=>tr("Log out","Выйти"),"inventory"=>tr("Inventory","Инвентарь"),"dialogue"=>tr("Dialogue","Диалог"),_=>entry.caption.as_str(),
                };
                let caption=strings.get(&entry.caption).map(String::as_str).filter(|s|!s.trim().is_empty()).unwrap_or(fallback);
                let active=enabled(controls[index].1);
                let fade=ctx.animate_bool(response.id,active&&p.menu_focus==Some(index));
                let color=if !active{Color32::from_gray(110)}else if response.is_pointer_button_down_on(){Color32::from_rgb(240,213,147)}else{Color32::from_rgb((190.+32.*fade) as u8,(190.+8.*fade) as u8,(166.-22.*fade) as u8)};
                let size=(rect.height()*0.77).clamp(10.,48.);
                if !self.bitmap_caption_for(ui.painter(),rect.center(),caption,size,color,font_name){ui.painter().text(rect.center(),Align2::CENTER_CENTER,caption,FontId::proportional(size),color);}
                if !active&&response.hovered(){response.on_hover_text(tr("Unavailable in this engine build","Недоступно в этой версии движка"));}
            }
            if !p.status.is_empty(){ui.painter().text(canvas.left_bottom()+Vec2::new(12.,-8.),Align2::LEFT_BOTTOM,&p.status,FontId::proportional(12.),Color32::LIGHT_GRAY);}
        });
        if old_focus!=p.menu_focus{p.menu_sound=true;}
        if let Some(index)=activate.filter(|i|selectable.contains(i)){
            p.menu_sound=true;
            match controls[index].1.unwrap_or(""){
                "novice"|"stalker"|"veteran"|"master"=>{p.difficulty=match controls[index].1{Some("novice")=>0,Some("stalker")=>1,Some("veteran")=>2,_=>3};p.screen=Screen::Game;},
                "back"=>p.escape(),"new"=>p.open_difficulty(),"resume"=>p.screen=Screen::Game,"load"=>p.open_save(true),"lastsave"=>actions.push(Action::LoadLatest),"save"=>p.open_save(false),
                "settings"=>p.open_settings(),"quit"=>actions.push(Action::Quit),"inventory"=>p.screen=Screen::Inventory,"dialogue"=>{p.screen=Screen::Dialogue;actions.push(Action::StartDialogue);},_=>{}
            }
        }
        Some(actions)
    }
    fn hud_text(&self,painter:&egui::Painter,rect:egui::Rect,text:&str,color:Color32,font:&str){
        let size=(rect.height()*0.72).clamp(10.,28.);
        if !self.bitmap_caption_for(painter,rect.center(),text,size,color,Some(font)){painter.text(rect.center(),Align2::CENTER_CENTER,text,FontId::proportional(size),color);}
    }
    fn hud_radar(&self,painter:&egui::Painter,rect:egui::Rect,m:&Model,language:crate::Language)->bool{
        let Some(map)=&self.catalog.map else{return false;};
        let Some((tex,_,_))=self.images.get(&map.texture)else{return false;};
        if map.position(m.position).is_none(){return false;}
        let radius=65.;let c=rect.center();let half=rect.size()*0.5;
        let mut mesh=egui::Mesh::with_texture(tex.id());
        let Some(center)=crate::retail::radar_uv(map,m.position,m.yaw,[0.,0.])else{return false;};
        mesh.vertices.push(egui::epaint::Vertex{pos:c,uv:Pos2::new(center[0],center[1]),color:Color32::WHITE});
        const N:u32=64;
        for i in 0..=N{
            let angle=i as f32*std::f32::consts::TAU/N as f32;
            let (s,co)=angle.sin_cos();
            let Some(uv)=crate::retail::radar_uv(map,m.position,m.yaw,[co*radius,-s*radius])else{return false;};
            mesh.vertices.push(egui::epaint::Vertex{pos:c+Vec2::new(co*half.x,s*half.y),uv:Pos2::new(uv[0].clamp(0.,1.),uv[1].clamp(0.,1.)),color:Color32::WHITE});
            if i<N{mesh.indices.extend_from_slice(&[0,i+1,i+2]);}
        }
        painter.add(egui::Shape::mesh(mesh));
        for position in &m.markers{
            if let Some([x,y])=crate::hud::marker_offset(m.position,*position,m.yaw,radius){
                painter.circle_filled(c+Vec2::new(x*half.x,y*half.y),3.,Color32::from_rgb(219,201,125));
            }
        }
        painter.add(egui::Shape::convex_polygon(vec![c+Vec2::new(0.,-7.),c+Vec2::new(-5.,5.),c+Vec2::new(5.,5.)],Color32::from_rgb(235,220,150),egui::Stroke::NONE));
        for (dx,dz,label) in [(0.,1.,language.text("N","С")),(1.,0.,language.text("E","В")),(0.,-1.,language.text("S","Ю")),(-1.,0.,language.text("W","З"))]{
            let target=[m.position[0]+dx*radius*0.82,m.position[1],m.position[2]+dz*radius*0.82];
            if let Some([x,y])=crate::hud::marker_offset(m.position,target,m.yaw,radius){
                painter.text(c+Vec2::new(x*half.x,y*half.y),Align2::CENTER_CENTER,label,FontId::proportional(11.),Color32::LIGHT_GRAY);
            }
        }
        true
    }
    pub fn hud(&self,ctx:&egui::Context,m:&Model,quick:&crate::hud::QuickSlots,language:crate::Language)->bool{
        let canvas=ctx.screen_rect();let Some(layout)=self.layout("maingame",canvas)else{return false;};
        let canvas=fitted_canvas(canvas,layout);
        let find=|names:&[&str]|layout.hud_anchor(names);
        let hn=&["progress_bar_health","health_bar","progress_health","health"][..];
        let sn=&["progress_bar_stamina","progress_bar_power","stamina","power_bar","progress_power","power"][..];
        let Some(health)=find(hn)else{return false;};
        let Some(stamina)=find(sn)else{return false;};
        let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Background,egui::Id::new("retail_hud")));
        // Only known decorative elements. Do not display unimplemented warning states.
        for pic in layout.pictures.iter().filter(|p|layout.within(p,"hud_states")&&matches!(p.name.as_str(),"back"|"back_v"|"back_over_arrow"|"static_health"|"auto_static")){
            if let Some((t,uv))=self.picture(pic){painter.image(t.id(),place(canvas,pic.rect),uv,Color32::from_white_alpha(pic.opacity));}
        }
        for (names,r,value,color) in [(hn,health,m.health,Color32::from_rgb(148,68,51)),(sn,stamina,m.stamina,Color32::from_rgb(131,148,83))]{
            let rect=place(canvas,r);painter.rect_filled(rect,1.,Color32::from_black_alpha(140));
            let amount=crate::hud::fraction(value);
            let filled=egui::Rect::from_min_size(rect.min,Vec2::new(rect.width()*amount,rect.height()));
            if amount>0.{
                if let Some((t,uv))=layout.hud_picture(names).and_then(|p|self.picture(p)){painter.with_clip_rect(filled).image(t.id(),rect,uv,Color32::WHITE);}
                else{painter.rect_filled(filled,1.,color);}
            }
        }
        let zone=self.layout("zone_map",ctx.screen_rect());
        let radar=zone.and_then(|z|z.anchor("level_frame")).filter(|r|r.w>=16.&&r.h>=16.).or_else(||layout.hud_anchor(&["minimap","minimap_rect","map_area","map_frame","zone_map"]));
        let radar_rect=radar.map(|r|place(canvas,r)).unwrap_or_else(||place(canvas,Rect{x:18.,y:18.,w:150.,h:150.}));
        let radar_size=radar_rect.width().min(radar_rect.height());
        let radar_rect=egui::Rect::from_center_size(radar_rect.center(),Vec2::splat(radar_size));
        let radar_ready=self.hud_radar(&painter,radar_rect,m,language);
        if radar_ready{
            if let Some(z)=zone{
                if let Some(pic)=z.hud_picture(&["background"]).filter(|p|p.rect.w>=16.&&p.rect.h>=16.){
                    if let Some((t,uv))=self.picture(pic){painter.image(t.id(),place(canvas,pic.rect),uv,Color32::from_white_alpha(pic.opacity));}
                }
                if let Some(pic)=z.hud_picture(&["compass"]).filter(|p|p.rect.w>=8.&&p.rect.h>=8.){
                    if let Some((t,uv))=self.picture(pic){
                        let r=place(canvas,pic.rect);let center=r.center();let (s,c)=(-m.yaw).sin_cos();
                        let mut mesh=egui::Mesh::with_texture(t.id());
                        for (pos,uv) in [(r.left_top(),uv.left_top()),(r.right_top(),uv.right_top()),(r.right_bottom(),uv.right_bottom()),(r.left_bottom(),uv.left_bottom())]{
                            let d=pos-center;mesh.vertices.push(egui::epaint::Vertex{pos:center+Vec2::new(c*d.x-s*d.y,s*d.x+c*d.y),uv,color:Color32::from_white_alpha(pic.opacity)});
                        }
                        mesh.indices.extend_from_slice(&[0,1,2,0,2,3]);painter.add(egui::Shape::mesh(mesh));
                    }
                }
                if let Some(pic)=z.hud_picture(&["center"]){if let Some((t,uv))=self.picture(pic){
                    let r=egui::Rect::from_center_size(radar_rect.center(),place(canvas,pic.rect).size());
                    painter.image(t.id(),r,uv,Color32::WHITE);
                }}
                if let Some(r)=z.anchor("clock_wnd"){let r=z.anchor("background").map_or(r,|b|Rect{x:r.x+b.x,y:r.y+b.y,..r});self.hud_text(&painter,place(canvas,r),&format!("{:02}:{:02}",(m.time/3600.) as u32%24,(m.time/60.) as u32%60),Color32::LIGHT_GRAY,"letterica16");}
            }else if let Some((t,uv))=layout.hud_picture(&["map_frame","minimap_frame"]).and_then(|p|self.picture(p)){painter.image(t.id(),radar_rect,uv,Color32::WHITE);}
        }
        for (names,value) in [(&["clock","time","clock_value","static_clock"][..],format!("{:02}:{:02}",(m.time/3600.) as u32%24,(m.time/60.) as u32%60)),(&["weight","weight_value","weight_text"][..],format!("{:.1}/{:.1}",m.weight,m.capacity))]{
            if let Some(r)=find(names){self.hud_text(&painter,place(canvas,r),&value,Color32::LIGHT_GRAY,"letterica16");}
        }
        if m.weight>m.capacity&&m.capacity>0.{
            let r=find(&["overweight","overweight_static","overload_static"]).unwrap_or(Rect{x:830.,y:590.,w:160.,h:24.});
            self.hud_text(&painter,place(canvas,r),language.text("Overweight","Перегруз"),Color32::from_rgb(225,172,90),"letterica16");
        }
        if m.stamina<0.15{
            let r=find(&["fatigue_static","fatigue"]).unwrap_or(Rect{x:830.,y:565.,w:160.,h:24.});
            self.hud_text(&painter,place(canvas,r),language.text("Low stamina","Мало выносливости"),Color32::from_rgb(225,172,90),"letterica16");
        }
        for slot in 0..crate::hud::QUICK_SLOTS{
            let name=format!("quick_slot{slot}");
            let Some(r)=layout.hud_anchor(&[&name])else{continue;};
            let rect=place(canvas,r);
            if let Some((t,uv))=layout.hud_picture(&[&name]).and_then(|p|self.picture(p)){painter.image(t.id(),rect,uv,Color32::WHITE);}
            else if let Some(pic)=layout.pictures.iter().find(|pic|layout.within(pic,&name)&&pic.name!="counter").and_then(|pic|self.picture(pic)){painter.image(pic.0.id(),rect,pic.1,Color32::WHITE);}
            if let Some(section)=quick.0[slot].as_deref(){
                let count=m.rows.iter().filter(|r|r.section==section).count();
                if count>0{if let Some(sprite)=self.catalog.sprites.get(&format!("item:{}",section.to_ascii_lowercase())){if let Some((t,w,h))=self.images.get(&sprite.texture){if let Some(u)=uv(sprite.rect,*w,*h){painter.image(t.id(),rect.shrink(2.),egui::Rect::from_min_max(Pos2::new(u[0],u[1]),Pos2::new(u[2],u[3])),Color32::WHITE);}}}}
                painter.text(rect.right_bottom(),Align2::RIGHT_BOTTOM,count.to_string(),FontId::proportional(12.),Color32::WHITE);
            }
            let label=format!("F{}",slot+1);let label_name=format!("quick_slot{slot}_text");
            if let Some(r)=find(&[&label_name]){self.hud_text(&painter,place(canvas,r),&label,Color32::LIGHT_GRAY,"letterica16");}
            else{painter.text(rect.left_top(),Align2::LEFT_TOP,label,FontId::proportional(11.),Color32::LIGHT_GRAY);}
        }
        if !m.hint.is_empty(){let r=find(&["quick_info","pick_up_item"]).unwrap_or(Rect{x:250.,y:430.,w:524.,h:32.});self.hud_text(&painter,place(canvas,r),&m.hint,Color32::LIGHT_GRAY,"graffiti22");}
        let notice=find(&["messages","messages_wnd","message_log"]).unwrap_or(Rect{x:18.,y:195.,w:360.,h:24.});
        for (i,n) in m.notices.iter().enumerate(){let r=Rect{y:notice.y+24.*i as f32,h:24.,..notice};self.hud_text(&painter,place(canvas,r),n,Color32::from_rgb(216,210,177),"letterica16");}
        true
    }

}
fn kind(name:&str)->Option<&'static str>{
    match name.to_ascii_lowercase().as_str(){
        "btn_new_game"|"btn_newgame"=>Some("new"),
        "btn_return"|"btn_resume"|"btn_back"|"btn_return_game"|"btn_ret"=>Some("resume"),
        "btn_load"|"btn_load_game"|"btn_loadgame"=>Some("load"),
        "btn_last_save"|"btn_lastsave"=>Some("lastsave"),
        "btn_credits"=>Some("credits"),"btn_net_game"|"btn_multiplayer"|"btn_network_game"=>Some("network"),"btn_quit_to_mm"=>Some("disconnect"),"btn_logout"=>Some("logout"),
        "btn_save"|"btn_save_game"|"btn_savegame"=>Some("save"),
        "btn_options"|"btn_opt"|"btn_settings"=>Some("settings"),
        "btn_quit"|"btn_exit"|"btn_quit_game"=>Some("quit"),
        "btn_inventory"=>Some("inventory"),"btn_dialogue"=>Some("dialogue"),_=>None,
    }
}
#[cfg(test)]
mod tests{use super::*;#[test]fn callbacks_are_whitelisted(){assert_eq!(kind("btn_new_game"),Some("new"));assert_eq!(kind("btn_credits"),Some("credits"));assert_eq!(kind("btn_ret"),Some("resume"));assert_eq!(kind("btn_lastsave"),Some("lastsave"));assert_eq!(kind("unknown"),None);}}

fn difficulty_kind(name:&str)->Option<&'static str>{
    match name.to_ascii_lowercase().as_str(){
        "btn_novice"|"btn_new_game_novice"|"btn_game_novice"|"btn_game_0"=>Some("novice"),
        "btn_stalker"|"btn_new_game_stalker"|"btn_game_stalker"|"btn_game_1"=>Some("stalker"),
        "btn_veteran"|"btn_new_game_veteran"|"btn_game_veteran"|"btn_game_2"=>Some("veteran"),
        "btn_master"|"btn_new_game_master"|"btn_game_master"|"btn_game_3"=>Some("master"),
        "btn_back"|"btn_cancel"|"btn_return"|"btn_new_back"=>Some("back"),_=>None,
    }
}
#[cfg(test)]
mod difficulty_tests{use super::*;#[test]fn known_buttons(){assert_eq!(difficulty_kind("btn_game_3"),Some("master"));assert_eq!(difficulty_kind("unknown"),None);assert_eq!(difficulty_kind("btn_new_back"),Some("back"));}}

impl Skin{
    fn inventory_cells(&self,ui:&mut egui::Ui,area:egui::Rect,spec:crate::retail::GridSpec,rows:&[crate::panels::Row],order:&[u32],selected:&mut Option<u32>,drag:&mut Option<u32>,side:&str)->bool{
        let released=ui.input(|i|i.pointer.any_released()&&i.pointer.interact_pos().is_some_and(|p|area.contains(p)));
        let dimensions=order.iter().filter_map(|id|rows.iter().find(|r|r.id==*id)).map(|r|{let(w,h)=self.item_size(&r.section);(r.id,w,h)}).collect::<Vec<_>>();
        let cells=crate::grid::pack(&dimensions,spec.cols);
        let height=cells.iter().map(|c|c.y+c.h).max().unwrap_or(1).max(spec.rows);
        ui.allocate_ui_at_rect(area,|ui|{
            ui.set_clip_rect(area);
            egui::ScrollArea::vertical().id_source(("retail_inventory",side)).max_height(area.height()).show(ui,|ui|{
                let cell=((area.width()-15.)/spec.cols as f32).max(4.);
                let cell_h=(area.height()/spec.rows as f32).max(4.);
                let (grid,_)=ui.allocate_exact_size(Vec2::new(cell*spec.cols as f32,cell_h*height as f32),Sense::hover());
                let painter=ui.painter();
                let first=((area.top()-grid.top())/cell_h).floor().max(0.) as usize;
                let end=(((area.bottom()-grid.top())/cell_h).ceil().max(0.) as usize).min(height);
                for y in first.min(height)..end{for x in 0..spec.cols{
                    let r=egui::Rect::from_min_size(grid.min+Vec2::new(x as f32*cell,y as f32*cell_h),Vec2::new(cell,cell_h));
                    if painter.clip_rect().intersects(r){painter.rect_filled(r.shrink(1.),0.,Color32::from_rgba_unmultiplied(35,38,32,220));painter.rect_stroke(r,0.,egui::Stroke::new(1.,Color32::from_gray(75)));}
                }}
                for c in &cells{
                    let Some(row)=rows.iter().find(|r|r.id==c.id)else{continue;};
                    let rect=egui::Rect::from_min_size(grid.min+Vec2::new(c.x as f32*cell,c.y as f32*cell_h),Vec2::new(c.w as f32*cell,c.h as f32*cell_h)).shrink(1.);
                    if !area.intersects(rect){continue;}
                    let response=ui.interact(rect,ui.id().with((side,c.id)),Sense::click_and_drag());
                    ui.painter().rect_filled(rect,1.,Color32::from_rgb(58,62,47));
                    if !self.paint_item(ui,&row.section,rect){ui.painter().text(rect.center(),Align2::CENTER_CENTER,"?",FontId::proportional(14.),Color32::LIGHT_GRAY);}
                    if *selected==Some(row.id)||response.hovered(){ui.painter().rect_stroke(rect,1.,egui::Stroke::new(2.,Color32::from_rgb(203,185,120)));}
                    if response.clicked()||response.drag_started(){*selected=Some(row.id);}
                    if response.drag_started(){*drag=Some(row.id);}
                    if released&&ui.input(|i|i.pointer.interact_pos().is_some_and(|v|rect.contains(v))){*selected=Some(row.id);}
                    response.on_hover_text(format!("{}\n{:.2} kg{}",row.name,row.grams as f32/1000.,if row.description.is_empty(){String::new()}else{format!("\n{}",row.description.chars().take(240).collect::<String>())}));
                }
            });
        });released
    }
    pub fn inventory_dialog(&self,ctx:&egui::Context,p:&mut Panels,m:&Model,strings:&BTreeMap<String,String>)->Option<Vec<Action>>{
        let screen=ctx.screen_rect();let l=self.layout("actor_menu",screen).or_else(||self.layout("ui_inventory",screen))?;
        let bag=l.inventory_grid(&["dragdrop_bag","dragdrop_actor_bag","bag_list"])?;
        let canvas=fitted_canvas(screen,l);
        if !l.pictures.iter().any(|pic|pic.rect.w>200.&&pic.rect.h>100.&&self.picture(pic).is_some()){return None;}
        let lang=p.settings.language;let tr=|en,ru|lang.text(en,ru);
        let mut actions=Vec::new();
        p.order.retain(|id|m.rows.iter().any(|r|r.id==*id));for r in &m.rows{if !p.order.contains(&r.id){p.order.push(r.id);}}
        if p.partner.is_some_and(|id|!m.partners.iter().any(|v|v.id==id)){p.partner=None;p.partner_selected=None;p.drag=None;}
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_rgb(22,25,20))).show(ctx,|ui|{
            for pic in l.pictures.iter().filter(|pic|pic.rect.w>=220.&&pic.rect.h>=100.&&!pic.name.contains("hint")&&!pic.name.contains("trade")&&!pic.name.contains("upgrade")&&!pic.name.contains("deadbody")){
                if let Some((t,uv))=self.picture(pic){ui.painter().image(t.id(),place(canvas,pic.rect),uv,Color32::from_white_alpha(pic.opacity));}
            }
            let top=place(canvas,Rect{x:12.,y:18.,w:312.,h:98.});
            ui.allocate_ui_at_rect(top,|ui|{ui.set_clip_rect(top);p.partner_controls(ui,m,&mut actions);});
            let partner=m.partners.iter().find(|v|Some(v.id)==p.partner);
            let player_spec=if partner.is_some_and(|v|v.trader){l.inventory_grid(&["dragdrop_actor_trade_bag"]).unwrap_or(bag)}else{bag};
            let player_area=place(canvas,player_spec.rect);
            let released_player=self.inventory_cells(ui,player_area,player_spec,&m.rows,&p.order,&mut p.selected,&mut p.drag,"player");
            if let Some(other)=partner{
                let spec=l.inventory_grid(if other.trader{&["dragdrop_partner_bag","dragdrop_deadbody_bag"]}else{&["dragdrop_deadbody_bag","dragdrop_partner_bag"]}).unwrap_or(crate::retail::GridSpec{rect:Rect{x:12.,y:140.,w:310.,h:560.},cols:7,rows:14});
                let ids=other.rows.iter().map(|r|r.id).collect::<Vec<_>>();
                let released_partner=self.inventory_cells(ui,place(canvas,spec.rect),spec,&other.rows,&ids,&mut p.partner_selected,&mut p.drag,"partner");
                if released_player{if let Some(id)=p.drag.filter(|id|other.rows.iter().any(|r|r.id==*id)){p.partner_selected=Some(id);p.drag=None;if !other.trader{actions.push(Action::Exchange{item:id,holder:other.id,incoming:true});}}}
                if released_partner{if let Some(id)=p.drag.filter(|id|m.rows.iter().any(|r|r.id==*id)){p.selected=Some(id);p.drag=None;if !other.trader{actions.push(Action::Exchange{item:id,holder:other.id,incoming:false});}}}
            }
            let mut equip=l.equipment.clone();
            // The common original named slot anchors are used only when a matching
            // logical slot exists in the parsed item definitions.
            for (slot,name) in [(2,"dragdrop_pistol"),(3,"dragdrop_automatic"),(7,"dragdrop_outfit"),(9,"dragdrop_detector"),(12,"dragdrop_helmet")]{
                if let Some(rect)=l.anchor(name){equip.entry(slot).or_insert(rect);}
            }
            if partner.is_none(){for (slot,r) in equip{
                if !m.rows.iter().any(|r|r.slots.contains(&slot))&&!m.equipped.iter().any(|v|v.0==slot){continue;}
                let rect=place(canvas,r);let hit=ui.interact(rect,ui.id().with(("equipment",slot)),Sense::click());
                ui.painter().rect_stroke(rect,1.,egui::Stroke::new(1.,Color32::from_gray(110)));
                if let Some(row)=m.equipped.iter().find(|v|v.0==slot).and_then(|v|m.rows.iter().find(|r|r.id==v.1)){self.paint_item(ui,&row.section,rect.shrink(2.));if hit.double_clicked(){actions.push(Action::Unequip(slot));}}
                if ui.input(|i|i.pointer.any_released()&&i.pointer.interact_pos().is_some_and(|v|rect.contains(v))){if let Some(id)=p.drag.take().filter(|id|m.rows.iter().any(|r|r.id==*id&&r.slots.contains(&slot))){actions.push(Action::Equip(id,slot));}}
            }}
            let details=if partner.is_none(){Rect{x:14.,y:140.,w:300.,h:560.}}else{Rect{x:340.,y:140.,w:340.,h:560.}};
            let details=place(canvas,details);
            ui.allocate_ui_at_rect(details,|ui|{
                ui.set_clip_rect(details);egui::ScrollArea::vertical().id_source("inventory_details").max_height(details.height()).show(ui,|ui|{
                    ui.set_width((details.width()-15.).max(1.));
                    ui.label(format!("{:.2}/{:.2} kg · {} RU",m.weight,m.capacity,m.money));
                    if let Some(row)=m.rows.iter().find(|r|Some(r.id)==p.selected){
                        ui.heading(&row.name);self.item_icon(ui,&row.section);ui.label(format!("{:.2} kg",row.grams as f32/1000.));ui.label(&row.description);
                        if let Some(price)=row.buy{ui.label(format!("{} RU",price));}
                        if let Some(other)=partner{let caption=if other.trader{format!("{} · {} RU",tr("Sell","Продать"),row.sell.map_or("—".into(),|v|v.to_string()))}else{tr("Store","Переложить").into()};if ui.add_enabled(!other.trader||row.sell.is_some_and(|v|v<=other.money),egui::Button::new(caption)).clicked(){actions.push(Action::Exchange{item:row.id,holder:other.id,incoming:false});}}
                        if ui.button(tr("Drop","Выбросить")).clicked(){actions.push(Action::Drop(row.id));}
                        for &slot in &row.slots{if ui.button(format!("{} {slot}",tr("Equip","Экипировать"))).clicked(){actions.push(Action::Equip(row.id,slot));}}
                        for &(slot,id) in &m.equipped{if id==row.id&&ui.button(tr("Unequip","Снять")).clicked(){actions.push(Action::Unequip(slot));}}
                        ui.horizontal_wrapped(|ui|{for slot in 0..crate::hud::QUICK_SLOTS{let active=p.quick.0[slot].as_deref()==Some(row.section.as_str());if ui.selectable_label(active,format!("F{}",slot+1)).clicked(){if active{p.quick.clear(slot);}else{p.quick.assign(slot,&row.section);}}}});
                    }
                    if let Some(other)=partner{if let Some(row)=other.rows.iter().find(|r|Some(r.id)==p.partner_selected){
                        ui.separator();ui.heading(&row.name);self.item_icon(ui,&row.section);ui.label(&row.description);ui.label(format!("{:.2} kg",row.grams as f32/1000.));
                        let caption=if other.trader{format!("{} · {} RU",tr("Buy","Купить"),row.buy.map_or("—".into(),|v|v.to_string()))}else{tr("Take","Забрать").into()};
                        if ui.add_enabled(!other.trader||row.buy.is_some_and(|v|v<=m.money),egui::Button::new(caption)).clicked(){actions.push(Action::Exchange{item:row.id,holder:other.id,incoming:true});}
                    }}
                    ui.label(&p.status);
                });
            });
            if released_player{if let Some(id)=p.drag.take(){if m.rows.iter().any(|r|r.id==id){if let Some(target)=p.selected{crate::grid::move_before(&mut p.order,id,target);}}}}
            if ui.input(|i|i.pointer.any_released()){p.drag=None;}
            let exit=place(canvas,l.anchor("exit_button").unwrap_or(Rect{x:430.,y:720.,w:160.,h:40.}));
            let caption=strings.get("ui_inv_exit").map(String::as_str).unwrap_or(tr("Exit","Выход"));
            if self.dialog_button(ui,l,"exit_button",exit,caption,true,false){p.screen=Screen::Game;p.partner=None;p.drag=None;}
        });
        Some(actions)
    }
}

impl Skin{
    pub fn pda_map(&self,ui:&mut egui::Ui,m:&Model,p:&mut Panels,size:Vec2)->bool{
        let lang=p.settings.language;let tr=|en,ru|lang.text(en,ru);
        let before=p.global_map;
        ui.horizontal_wrapped(|ui|{
            ui.selectable_value(&mut p.global_map,false,tr("Local map","Карта локации"));
            ui.add_enabled_ui(self.catalog.global_map.as_ref().is_some_and(|t|self.images.contains_key(t)),|ui|{ui.selectable_value(&mut p.global_map,true,tr("Zone map","Карта Зоны"));});
            if ui.button("−").clicked(){p.map_view.zoom_at(0.8,[0.5;2]);}
            if ui.button("+").clicked(){p.map_view.zoom_at(1.25,[0.5;2]);}
            if ui.button(tr("Reset","Сброс")).clicked(){p.map_view=Default::default();}
            if !p.global_map&&ui.button(tr("Player","Игрок")).clicked(){p.map_view.pending=Some(m.position);}
        });
        if before!=p.global_map{p.map_view=Default::default();}
        let local=self.catalog.map.as_ref();
        let texture=if p.global_map{self.catalog.global_map.as_ref()}else{local.map(|v|&v.texture)};
        let Some((tex,w,h))=texture.and_then(|t|self.images.get(t))else{ui.label(tr("Map texture unavailable","Текстура карты недоступна"));return false;};
        if let Some(target)=p.map_view.pending.take(){if !p.global_map{if let Some(uv)=local.and_then(|map|map.position(target)){p.map_view.center=uv;p.map_view.zoom=p.map_view.zoom.max(2.);}}}
        p.map_view.normalize();
        let available=Vec2::new(size.x.min(ui.available_width()).max(1.),size.y.min(ui.available_height()).max(1.));
        let aspect=*w as f32/(*h).max(1) as f32;
        let fit=Vec2::new(available.x.min(available.y*aspect),available.y.min(available.x/aspect));
        let (outer,_)=ui.allocate_exact_size(available,Sense::hover());
        let rect=egui::Rect::from_center_size(outer.center(),fit);
        let response=ui.interact(rect,ui.id().with("pda_map_view"),Sense::click_and_drag());
        if response.dragged(){let delta=ui.input(|i|i.pointer.delta());p.map_view.pan([delta.x/rect.width().max(1.),delta.y/rect.height().max(1.)]);}
        if response.hovered(){
            let scroll=ui.input(|i|i.smooth_scroll_delta.y);
            if scroll!=0.{let pos=response.hover_pos().unwrap_or(rect.center());p.map_view.zoom_at((scroll*0.005).exp(),[(pos.x-rect.left())/rect.width().max(1.),(pos.y-rect.top())/rect.height().max(1.)]);}
        }
        let b=p.map_view.bounds();
        let painter=ui.painter().with_clip_rect(rect);
        painter.image(tex.id(),rect,egui::Rect::from_min_max(Pos2::new(b[0],b[1]),Pos2::new(b[2],b[3])),Color32::WHITE);
        if !p.global_map{if let Some(map)=local{
            let project=|v:[f32;3]|map.position(v).and_then(|uv|p.map_view.project(uv)).map(|uv|rect.min+Vec2::new(uv[0]*rect.width(),uv[1]*rect.height()));
            if let Some(pos)=project(m.position){painter.circle_filled(pos,5.,Color32::from_rgb(180,220,150));}
            for task in m.tasks.iter().filter(|t|t.state==crate::pda::TaskState::Active){
                if let Some(pos)=task.target.and_then(project){
                    let selected=p.task_selected.as_deref()==Some(task.id.as_str());
                    painter.circle_stroke(pos,if selected{7.}else{5.},egui::Stroke::new(2.,Color32::from_rgb(235,195,82)));
                    if response.hover_pos().is_some_and(|v|v.distance(pos)<12.){painter.text(pos+Vec2::new(8.,-8.),Align2::LEFT_BOTTOM,&task.title,FontId::proportional(13.),Color32::WHITE);}
                }
            }
        }}
        true
    }
    pub fn story_dialog(&self,ctx:&egui::Context,p:&mut Panels,m:&Model,strings:&BTreeMap<String,String>)->Option<Vec<Action>>{
        let screen=ctx.screen_rect();let dialogue=p.screen==Screen::Dialogue;
        let l=if dialogue{self.layout("talk",screen).or_else(||self.layout("ui_talk",screen))?}else{self.layout("pda",screen).or_else(||self.layout("pda_wnd",screen))?};
        let canvas=fitted_canvas(screen,l);
        if !l.pictures.iter().any(|pic|pic.rect.w>200.&&pic.rect.h>100.&&self.picture(pic).is_some()){return None;}
        let lang=p.settings.language;let tr=|en,ru|lang.text(en,ru);
        let loc=|key:&str,fallback:&str|strings.get(key).cloned().unwrap_or_else(||fallback.to_owned());
        let mut actions=Vec::new();
        if dialogue{
            let history=l.attached_anchor("answers_list","frame_top").or_else(||l.anchor("answers_list"))?;
            let choices=l.attached_anchor("questions_list","frame_bottom").or_else(||l.anchor("questions_list"))?;
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_black_alpha(120))).show(ctx,|ui|{
                for pic in l.pictures.iter().filter(|pic|l.within(pic,"frame_top")||l.within(pic,"frame_bottom")||matches!(pic.name.as_str(),"bottom_background"|"left_character_icon"|"right_character_icon")){
                    if let Some((t,uv))=self.picture(pic){ui.painter().image(t.id(),place(canvas,pic.rect),uv,Color32::from_white_alpha(pic.opacity));}
                }
                let area=place(canvas,history);
                ui.allocate_ui_at_rect(area,|ui|{ui.set_clip_rect(area);ui.set_width(area.width().max(1.));p.dialogue_log(ui,m,area.height());});
                let area=place(canvas,choices);
                ui.allocate_ui_at_rect(area,|ui|{ui.set_clip_rect(area);egui::ScrollArea::vertical().id_source("retail_questions").max_height(area.height()).show(ui,|ui|{
                    for (id,line) in &m.choices{if ui.add(egui::Button::new(line).wrap(true)).clicked(){actions.push(Action::Choose(id.clone()));}}
                    if m.choices.is_empty(){ui.label(tr("No available replies","Нет доступных реплик"));}
                    if !p.status.is_empty(){ui.label(&p.status);}
                });});
                let r=l.anchor("button_exit").unwrap_or(Rect{x:514.,y:726.,w:157.,h:42.});
                if self.dialog_button(ui,l,"button_exit",place(canvas,r),&loc("ui_inv_exit",tr("Exit","Выход")),true,false){p.screen=Screen::Game;}
            });
        }else{
            let task_layout=self.layout("pda_tasks",screen).or_else(||self.layout("pda_map",screen));
            egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_rgb(19,24,19))).show(ctx,|ui|{
                for pic in l.pictures.iter().filter(|pic|matches!(pic.name.as_str(),"background_static"|"noice_static"|"caption_static"|"anim_static")){
                    if let Some((t,uv))=self.picture_at(pic,self.media_start.elapsed().as_secs_f64()){ui.painter().image(t.id(),place(canvas,pic.rect),uv,Color32::from_white_alpha(pic.opacity));}
                }
                if let Some(r)=l.anchor("eptTasks"){if self.dialog_button(ui,l,"eptTasks",place(canvas,r),&loc("pda_btn_quests",tr("Tasks","Задания")),true,p.pda_tab==0){p.pda_tab=0;}}
                if let Some(r)=l.anchor("eptMap"){if self.dialog_button(ui,l,"eptMap",place(canvas,r),&loc("pda_btn_map",tr("Map","Карта")),true,p.pda_tab==1){p.pda_tab=1;}}
                let tabs=place(canvas,Rect{x:55.,y:49.,w:790.,h:36.});
                ui.allocate_ui_at_rect(tabs,|ui|{ui.horizontal_wrapped(|ui|{
                    if l.anchor("eptTasks").is_none(){ui.selectable_value(&mut p.pda_tab,0,loc("pda_btn_quests",tr("Tasks","Задания")));}
                    if l.anchor("eptMap").is_none(){ui.selectable_value(&mut p.pda_tab,1,loc("pda_btn_map",tr("Map","Карта")));}
                    ui.label(format!("{} · {:02}:{:02}",m.level,(m.time/3600.) as u32%24,(m.time/60.) as u32%60));
                });});
                let area=if p.pda_tab==1{
                    if let Some(t)=task_layout{
                        // The map frame is a sibling of the authored subwindow.
                        if let Some(viewport)=t.map_viewport(){
                            if let Some(pic)=t.hud_picture(&["main_map_frame"]){if let Some((tex,uv))=self.picture(pic){let r=Rect{x:viewport.x-6.,y:viewport.y-5.,..pic.rect};ui.painter().image(tex.id(),place(canvas,r),uv,Color32::from_white_alpha(pic.opacity));}}
                            viewport
                        }else{t.anchor("level_frame").unwrap_or(Rect{x:45.,y:105.,w:930.,h:595.})}
                    }else{Rect{x:45.,y:105.,w:930.,h:595.}}
                }else{Rect{x:45.,y:105.,w:930.,h:595.}};
                let area=place(canvas,area);
                ui.allocate_ui_at_rect(area,|ui|{ui.set_clip_rect(area);ui.set_width(area.width().max(1.));
                    if p.pda_tab==1{self.pda_map(ui,m,p,Vec2::new(area.width(),(area.height()-36.).max(1.)));}else{egui::ScrollArea::vertical().id_source("pda_tasks").max_height(area.height()).show(ui,|ui|{p.task_journal(ui,m);});}
                });
                let r=l.anchor("close_button").unwrap_or(Rect{x:940.,y:720.,w:65.,h:30.});
                if self.dialog_button(ui,l,"close_button",place(canvas,r),tr("Close","Закрыть"),true,false){p.screen=Screen::Game;}
            });
        }
        Some(actions)
    }
}
