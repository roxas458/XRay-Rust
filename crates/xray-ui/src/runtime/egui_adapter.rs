//! Optional paint-only adapter for the independent widget runtime.
//! Feed pointer/keyboard events to Runtime::input in the application, then
//! paint the current snapshot. This adapter does not read or consume events.
use super::{Action,Input,Kind,Runtime,Value,assets::gui::Resources};
use crate::retail::Rect;
use egui::{Align2,Color32,FontId,Pos2,Stroke,Vec2};

#[derive(Clone,Copy,Debug)]
pub struct Theme{
    pub panel:Color32,pub control:Color32,pub active:Color32,pub accent:Color32,
    pub text:Color32,pub disabled:Color32,pub outline:Color32,
}
impl Default for Theme{
    fn default()->Self{
        Self{
            panel:Color32::from_rgb(27,34,44),control:Color32::from_rgb(40,52,66),
            active:Color32::from_rgb(54,73,94),accent:Color32::from_rgb(91,192,190),
            text:Color32::from_rgb(235,240,246),disabled:Color32::from_rgb(135,148,160),
            outline:Color32::from_rgb(76,92,111),
        }
    }
}
fn egui_rect(r:Rect)->egui::Rect{
    egui::Rect::from_min_size(Pos2::new(r.x,r.y),Vec2::new(r.w,r.h))
}
fn fill_fraction(painter:&egui::Painter,r:egui::Rect,value:f32,color:Color32){
    let w=r.width()*value.clamp(0.,1.);
    if w>0.&&r.height()>0.{
        painter.rect_filled(egui::Rect::from_min_size(r.min,Vec2::new(w,r.height())),3.,color);
    }
}
pub fn paint(ui:&egui::Ui,runtime:&Runtime,theme:&Theme){
    paint_with_resources(ui,runtime,theme,None);
}
pub fn paint_with_resources(ui:&egui::Ui,runtime:&Runtime,theme:&Theme,mut resources:Option<&mut Resources>){
    for d in runtime.draw(){
        let w=d.widget;
        let r=egui_rect(d.geometry.rect);
        let clip=egui_rect(d.geometry.clip).intersect(ui.clip_rect());
        if clip.width()<=0.||clip.height()<=0.{continue;}
        let painter=ui.painter().with_clip_rect(clip);
        let text=if d.geometry.enabled{theme.text}else{theme.disabled};
        let fill=if d.pressed{theme.active}else{theme.control};
        let accent=if d.geometry.enabled{theme.accent}else{theme.disabled};
        let family=resources.as_deref().map(|a|a.font(w.font.as_deref())).unwrap_or(egui::FontFamily::Proportional);
        let scale=r.height()/w.rect.h;
        let sizing=|fallback:f32|w.font_size.map_or(fallback,|v|v*scale).clamp(1.,256.);
        let font=FontId::new(sizing((r.height()*0.43).clamp(10.,24.)),family.clone());
        match w.kind{
            Kind::Panel|Kind::Scroll{..}=>{painter.rect_filled(r,6.,theme.panel);}
            Kind::Label=>{painter.text(r.left_center()+Vec2::new(4.,0.),Align2::LEFT_CENTER,&w.caption,font,text);}
            Kind::Button=>{
                painter.rect_filled(r,5.,fill);
                painter.rect_stroke(r,5.,Stroke::new(1.,theme.outline));
                painter.text(r.center(),Align2::CENTER_CENTER,&w.caption,font,text);
            }
            Kind::Checkbox=>{
                painter.rect_filled(r,5.,fill);
                let dim=(r.height()*0.55).min(r.width()*0.35);
                let box_rect=egui::Rect::from_center_size(Pos2::new(r.left()+dim*0.75,r.center().y),Vec2::splat(dim));
                painter.rect_stroke(box_rect,3.,Stroke::new(1.5,theme.outline));
                if w.value==Value::Checked(true){painter.rect_filled(box_rect.shrink(dim*0.2),2.,accent);}
                painter.text(Pos2::new(r.left()+dim*1.6,r.center().y),Align2::LEFT_CENTER,&w.caption,font,text);
            }
            Kind::Slider{min,max,..}=>{
                let Value::Number(v)=w.value else{continue;};
                let fraction=((v-min)/(max-min)).clamp(0.,1.);
                let track=egui::Rect::from_center_size(r.center(),Vec2::new(r.width(),r.height()*0.18));
                painter.rect_filled(track,3.,theme.outline);
                fill_fraction(&painter,track,fraction,accent);
                let x=r.left()+r.width()*fraction;
                painter.circle_filled(Pos2::new(x,r.center().y),r.height().min(r.width())*0.22,accent);
                if !w.caption.is_empty(){painter.text(r.center_top(),Align2::CENTER_TOP,&w.caption,font,text);}
            }
            Kind::List{..}|Kind::Tabs=>{
                painter.rect_filled(r,4.,fill);
                for row in runtime.visible_choices(w.id){
                    let row_rect=egui_rect(row.rect);
                    if row.selected{painter.rect_filled(row_rect,3.,theme.active);}
                    let row_font=FontId::new(sizing((row_rect.height()*0.48).clamp(10.,24.)),family.clone());
                    let row_clip=row_rect.intersect(clip);
                    if row_clip.width()>0.&&row_clip.height()>0.{
                        painter.with_clip_rect(row_clip).text(row_rect.left_center()+Vec2::new(5.,0.),Align2::LEFT_CENTER,row.label,row_font,text);
                    }
                    if matches!(w.kind,Kind::Tabs){painter.rect_stroke(row_rect,3.,Stroke::new(1.,theme.outline));}
                }
            }
            Kind::Image=>{
                if let Some((tex,dst,uv))=w.sprite.as_deref().and_then(|id|resources.as_deref_mut()?.sprite(id,d.geometry.rect)){
                    painter.image(tex,egui_rect(dst),egui::Rect::from_min_max(Pos2::new(uv[0],uv[1]),Pos2::new(uv[2],uv[3])),Color32::WHITE);
                }else{painter.rect_stroke(r,3.,Stroke::new(1.,theme.outline));}
            }
            Kind::Progress=>{
                let Value::Number(v)=w.value else{continue;};
                painter.rect_filled(r,4.,fill);
                fill_fraction(&painter,r,v,accent);
                if !w.caption.is_empty(){painter.text(r.center(),Align2::CENTER_CENTER,&w.caption,font,text);}
            }
        }
        if d.focused{painter.rect_stroke(r,4.,Stroke::new(2.,theme.accent));}
    }
}

/// Translate a single event after the host has assigned input ownership to
/// this runtime. Forward releases even if the pointer leaves its viewport.
/// The host must stop forwarding keyboard events when its UI loses focus.
pub fn dispatch(runtime:&mut Runtime,event:&egui::Event)->Option<Action>{
    use egui::{Event,Key,PointerButton};
    let input=match event{
        Event::PointerMoved(p)=>Input::Move([p.x,p.y]),
        Event::PointerButton{pos,button:PointerButton::Primary,pressed,..}=>{
            if *pressed{Input::Press([pos.x,pos.y])}else{Input::Release([pos.x,pos.y])}
        }
        Event::PointerGone=>Input::Cancel,
        Event::Scroll(delta)=>Input::Scroll{position:runtime.pointer()?,delta:delta.y},
        Event::Key{key,pressed:true,modifiers,..}=>match key{
            Key::Tab=>Input::FocusNext{reverse:modifiers.shift},
            Key::Enter|Key::Space=>Input::Activate,
            Key::ArrowLeft|Key::ArrowDown=>Input::Nudge{increase:false},
            Key::ArrowRight|Key::ArrowUp=>Input::Nudge{increase:true},
            Key::Home=>Input::Endpoint{maximum:false},
            Key::End=>Input::Endpoint{maximum:true},
            Key::Escape=>Input::Cancel,
            _=>return None,
        },
        _=>return None,
    };
    runtime.input(input)
}
