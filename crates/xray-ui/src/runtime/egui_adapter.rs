//! Optional paint-only adapter for the independent widget runtime.
//! Feed pointer/keyboard events to Runtime::input in the application, then
//! paint the current snapshot. This adapter does not read or consume events.
use super::{Action,Input,Kind,Runtime,Value,EditCommand,assets::gui::Resources};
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
/// The font system owns the galley cache. Use a color-independent layout
/// key so opacity/theme changes can reuse glyph geometry and atlas entries.
fn layout(painter:&egui::Painter,text:&str,font:FontId)->std::sync::Arc<egui::text::Galley>{
    painter.layout_no_wrap(text.to_owned(),font,Color32::PLACEHOLDER)
}
fn draw_text(painter:&egui::Painter,pos:Pos2,anchor:Align2,text:&str,font:FontId,color:Color32){
    let galley=layout(painter,text,font);
    painter.galley(anchor.anchor_size(pos,galley.size()).min,galley,color);
}
fn cursor_x(galley:&egui::text::Galley,text:&str,byte:usize)->f32{
    let index=text.get(..byte).map_or(0,|prefix|prefix.chars().count());
    galley.pos_from_ccursor(egui::text::CCursor{index,prefer_next_row:false}).min.x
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
        let alpha=|c:Color32|{
            let [r,g,b,a]=c.to_array().map(|v|(v as f32*d.opacity).round() as u8);
            Color32::from_rgba_premultiplied(r,g,b,a)
        };
        let text=alpha(if d.geometry.enabled{theme.text}else{theme.disabled});
        let fill=alpha(if d.pressed{theme.active}else{theme.control});
        let accent=alpha(if d.geometry.enabled{theme.accent}else{theme.disabled});
        let family=resources.as_deref().map(|a|a.font(w.font.as_deref())).unwrap_or(egui::FontFamily::Proportional);
        let scale=(r.height()/w.rect.h).min(r.width()/w.rect.w);
        let sizing=|fallback:f32|w.font_size.map_or(fallback,|v|v*scale).clamp(1.,256.);
        let font=FontId::new(sizing((r.height()*0.43).clamp(10.,24.)),family.clone());
        match w.kind{
            Kind::Panel|Kind::Scroll{..}=>{painter.rect_filled(r,6.,alpha(theme.panel));}
            Kind::Label=>{draw_text(&painter,r.left_center()+Vec2::new(4.,0.),Align2::LEFT_CENTER,&w.caption,font,text);}
            Kind::Button=>{
                painter.rect_filled(r,5.,fill);
                painter.rect_stroke(r,5.,Stroke::new(1_f32,alpha(theme.outline)));
                draw_text(&painter,r.center(),Align2::CENTER_CENTER,&w.caption,font,text);
            }
            Kind::Checkbox=>{
                painter.rect_filled(r,5.,fill);
                let dim=(r.height()*0.55).min(r.width()*0.35);
                let box_rect=egui::Rect::from_center_size(Pos2::new(r.left()+dim*0.75,r.center().y),Vec2::splat(dim));
                painter.rect_stroke(box_rect,3.,Stroke::new(1.5_f32,alpha(theme.outline)));
                if w.value==Value::Checked(true){painter.rect_filled(box_rect.shrink(dim*0.2),2.,accent);}
                draw_text(&painter,Pos2::new(r.left()+dim*1.6,r.center().y),Align2::LEFT_CENTER,&w.caption,font,text);
            }
            Kind::Slider{min,max,..}=>{
                let Value::Number(v)=w.value else{continue;};
                let fraction=((v-min)/(max-min)).clamp(0.,1.);
                let track=egui::Rect::from_center_size(r.center(),Vec2::new(r.width(),r.height()*0.18));
                painter.rect_filled(track,3.,alpha(theme.outline));
                fill_fraction(&painter,track,fraction,accent);
                let x=r.left()+r.width()*fraction;
                painter.circle_filled(Pos2::new(x,r.center().y),r.height().min(r.width())*0.22,accent);
                if !w.caption.is_empty(){draw_text(&painter,r.center_top(),Align2::CENTER_TOP,&w.caption,font,text);}
            }
            Kind::List{..}|Kind::Tabs=>{
                painter.rect_filled(r,4.,fill);
                for row in runtime.visible_choices(w.id){
                    let row_rect=egui_rect(row.rect);
                    if row.selected{painter.rect_filled(row_rect,3.,alpha(theme.active));}
                    let row_font=FontId::new(sizing((row_rect.height()*0.48).clamp(10.,24.)),family.clone());
                    let row_clip=row_rect.intersect(clip);
                    if row_clip.width()>0.&&row_clip.height()>0.{
                        draw_text(&painter.with_clip_rect(row_clip),row_rect.left_center()+Vec2::new(5.,0.),Align2::LEFT_CENTER,row.label,row_font,text);
                    }
                    if matches!(w.kind,Kind::Tabs){painter.rect_stroke(row_rect,3.,Stroke::new(1_f32,alpha(theme.outline)));}
                }
            }
            Kind::TextField{..}=>{
                let Some(edit)=w.edit.as_ref()else{continue;};
                painter.rect_filled(r,5.,fill);
                painter.rect_stroke(r,5.,Stroke::new(1_f32,alpha(theme.outline)));
                let inner=r.shrink(5.);
                if inner.width()<=0.||inner.height()<=0.{continue;}
                let painter=painter.with_clip_rect(inner.intersect(clip));
                let font=FontId::new(sizing((inner.height()*0.72).clamp(10.,24.)),family.clone());
                let display=edit.display();
                let content=display.as_ref();
                if content.is_empty()&&!d.focused{
                    draw_text(&painter,inner.left_center(),Align2::LEFT_CENTER,&w.caption,font,alpha(theme.disabled));
                }else{
                    let galley=layout(&painter,content,font);
                    let prefix_width=|byte:usize|cursor_x(&galley,content,byte);
                    let caret=if d.focused{prefix_width(edit.display_cursor())}else{0.};
                    let offset=(caret-inner.width()+2.).max(0.);
                    let start=Pos2::new(inner.left()-offset,inner.center().y-galley.size().y*0.5);
                    let selected=edit.selection();
                    if d.focused&&!edit.composing()&&!selected.is_empty(){
                        let a=start.x+prefix_width(selected.start);let b=start.x+prefix_width(selected.end);
                        let selection=egui::Rect::from_min_max(Pos2::new(a.min(b),inner.top()),Pos2::new(a.max(b),inner.bottom()));
                        painter.rect_filled(selection,0.,alpha(theme.active));
                    }
                    painter.galley(start,galley.clone(),text);
                    if let Some(range)=edit.composition_range(){
                        let y=inner.bottom()-2.;
                        painter.line_segment([Pos2::new(start.x+prefix_width(range.start),y),Pos2::new(start.x+prefix_width(range.end),y)],Stroke::new(1_f32,accent));
                    }
                    if d.focused{
                        let x=start.x+caret;
                        painter.line_segment([Pos2::new(x,inner.top()),Pos2::new(x,inner.bottom())],Stroke::new(1_f32,accent));
                    }
                }
            }
            Kind::Image=>{
                if let Some((tex,dst,uv))=w.sprite.as_deref().and_then(|id|resources.as_deref_mut()?.sprite(id,d.geometry.rect)){
                    painter.image(tex,egui_rect(dst),egui::Rect::from_min_max(Pos2::new(uv[0],uv[1]),Pos2::new(uv[2],uv[3])),alpha(Color32::WHITE));
                }else{painter.rect_stroke(r,3.,Stroke::new(1_f32,alpha(theme.outline)));}
            }
            Kind::Progress=>{
                let Value::Number(v)=w.value else{continue;};
                painter.rect_filled(r,4.,fill);
                fill_fraction(&painter,r,v,accent);
                if !w.caption.is_empty(){draw_text(&painter,r.center(),Align2::CENTER_CENTER,&w.caption,font,text);}
            }
        }
        if d.focused{painter.rect_stroke(r,4.,Stroke::new(2_f32,alpha(theme.accent)));}
    }
}

/// Translate a single event after the host has assigned input ownership to
/// this runtime. Forward releases even if the pointer leaves its viewport.
/// The host must stop forwarding keyboard events when its UI loses focus.
pub fn dispatch(runtime:&mut Runtime,event:&egui::Event)->Option<Action>{
    use egui::{Event,Key,PointerButton};
    let editing=runtime.focus().and_then(|id|runtime.widget(id)).is_some_and(|w|matches!(w.kind,Kind::TextField{..}));
    if editing{
        match event{
            Event::CompositionStart=>{runtime.composition_start();return None;},
            Event::CompositionUpdate(text)=>{runtime.composition_update(text);return None;},
            Event::CompositionEnd(text)=>return runtime.composition_end(text),
            Event::Paste(text)=>{runtime.cancel_composition();return runtime.insert_text(text);},
            Event::Text(text)=>{
                if runtime.focus().and_then(|id|runtime.widget(id)).and_then(|w|w.edit.as_ref()).is_some_and(|e|e.composing()){return None;}
                return runtime.insert_text(text);
            },
            Event::Key{key,pressed:true,modifiers,..}=>{
                if *key==Key::Escape&&runtime.cancel_composition(){return None;}
                let extend=modifiers.shift;
                let command=match key{
                    Key::ArrowLeft=>Some(EditCommand::Left{extend}),Key::ArrowRight=>Some(EditCommand::Right{extend}),
                    Key::Home=>Some(EditCommand::Home{extend}),Key::End=>Some(EditCommand::End{extend}),
                    Key::Backspace=>Some(EditCommand::Backspace),Key::Delete=>Some(EditCommand::Delete),
                    Key::A if modifiers.command=>Some(EditCommand::SelectAll),_=>None,
                };
                if let Some(command)=command{return runtime.edit_command(command);}
            }
            _=>{}
        }
    }
    let input=match event{
        Event::PointerMoved(p)=>Input::Move([p.x,p.y]),
        Event::PointerButton{pos,button:PointerButton::Primary,pressed,..}=>{
            if *pressed{Input::Press([pos.x,pos.y])}else{Input::Release([pos.x,pos.y])}
        }
        Event::PointerGone=>Input::Cancel,
        Event::WindowFocused(false)=>{runtime.clear_focus();return None;},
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

/// Map a screen position to a byte in the committed text, using the same
/// font and horizontal caret following as the painter.
pub(super) fn caret_at(ui:&egui::Ui,runtime:&Runtime,id:super::WidgetId,pos:Pos2,resources:Option<&Resources>)->Option<usize>{
    let w=runtime.widget(id)?;
    let edit=w.edit.as_ref()?;
    let r=egui_rect(runtime.geometry(id)?.rect);
    let inner=r.shrink(5.);
    if inner.width()<=0.||inner.height()<=0.{return None;}
    let family=resources.map(|a|a.font(w.font.as_deref())).unwrap_or(egui::FontFamily::Proportional);
    let scale=(r.height()/w.rect.h).min(r.width()/w.rect.w);
    let size=w.font_size.map_or((inner.height()*0.72).clamp(10.,24.),|v|v*scale).clamp(1.,256.);
    let font=FontId::new(size,family);
    let content=edit.text();
    let painter=ui.painter();
    let galley=layout(painter,content,font);
    let caret=cursor_x(&galley,content,edit.cursor());
    let offset=(caret-inner.width()+2.).max(0.);
    let start=Pos2::new(inner.left()-offset,inner.center().y-galley.size().y*0.5);
    let index=galley.cursor_from_pos(pos-start).ccursor.index;
    Some(content.char_indices().nth(index).map_or(content.len(),|(i,_)|i))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn shaped_cursor_uses_full_galley_and_unicode_boundaries(){
        let ctx=egui::Context::default();
        let _=ctx.run(egui::RawInput::default(),|ctx|{
            egui::CentralPanel::default().show(ctx,|ui|{
                let text="AVя";
                let font=FontId::proportional(16.);
                let galley=layout(ui.painter(),text,font.clone());
                let again=layout(ui.painter(),text,font);
                assert!(std::sync::Arc::ptr_eq(&galley,&again));
                assert!(cursor_x(&galley,text,0).abs()<=1.);
                assert!(cursor_x(&galley,text,1)>0.);
                assert!(cursor_x(&galley,text,text.len())>cursor_x(&galley,text,2));
                assert!(cursor_x(&galley,text,text.len())<=galley.size().x+1.);
            });
        });
    }
}
