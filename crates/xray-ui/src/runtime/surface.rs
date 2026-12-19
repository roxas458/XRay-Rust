//! Independent egui viewport with pointer capture and explicit keyboard ownership.
use super::{Action,EditCommand,Input,Runtime,ScaleMode,assets::gui::Resources,egui_adapter::{self,Theme}};
use crate::retail::Rect;
use egui::{Event,Key,PointerButton,Sense,Vec2};

/// Events are snapshotted at dispatch time, before subsequent input mutates
/// selected keys or text. Hosts can route them into their bounded Lua queue.
#[derive(Default)]
pub struct FrameOutput{pub actions:Vec<Action>,pub events:Vec<xray_script::ui_events::UiEvent>}
impl FrameOutput{
    fn push(&mut self,runtime:&Runtime,action:Action){
        if let Some(event)=super::bindings::script_event(runtime,action){self.events.push(event);}
        self.actions.push(action);
    }
}
#[derive(Default)]
pub struct Surface{owned:bool}
impl Surface{
    pub fn show(&mut self,ui:&mut egui::Ui,runtime:&mut Runtime,size:Vec2,scale:ScaleMode,theme:&Theme,resources:Option<&mut Resources>)->FrameOutput{
        // Minimized or unbounded host layouts have no drawable viewport.
        // Do not feed invalid geometry or retain pointer/keyboard ownership.
        if !size.x.is_finite()||!size.y.is_finite()||size.x<=0.||size.y<=0.{
            runtime.clear_focus();self.owned=false;return FrameOutput::default();
        }
        let (r,response)=ui.allocate_exact_size(size,Sense::click_and_drag());
        runtime.resize(Rect{x:r.min.x,y:r.min.y,w:r.width(),h:r.height()},scale);
        let clip=r.intersect(ui.clip_rect());
        let mut own=response.has_focus();
        if self.owned&&!own{runtime.clear_focus();}
        let mut output=FrameOutput::default();
        let events=ui.input(|i|i.events.clone());
        for event in events{
            let mut caret=None;
            match &event{
                Event::WindowFocused(false)=>{
                    runtime.clear_focus();response.surrender_focus();own=false;continue;
                }
                Event::PointerButton{pos,button:PointerButton::Primary,pressed:true,modifiers}=>{
                    if !clip.contains(*pos)||!response.contains_pointer(){
                        runtime.clear_focus();response.surrender_focus();own=false;continue;
                    }
                    response.request_focus();own=true;
                    let old=runtime.focus();
                    let new=runtime.hit([pos.x,pos.y]);
                    caret=new.map(|id|(id,*pos,modifiers.shift&&old==new));
                }
                Event::PointerButton{button:PointerButton::Primary,pressed:false,..}=>{
                    if runtime.captured().is_none(){continue;}
                }
                Event::PointerMoved(pos)=>{
                    if let Some(id)=runtime.captured(){caret=Some((id,*pos,true));}
                    else if !clip.contains(*pos)||!response.contains_pointer(){runtime.input(Input::Cancel);continue;}
                }
                Event::PointerGone=>{},
                Event::Scroll(_)=>{
                    if !response.contains_pointer(){continue;}
                }
                Event::Copy|Event::Cut=>{
                    if own{
                        if let Some(text)=runtime.selected_text().filter(|s|!s.is_empty()).map(str::to_owned){
                            ui.output_mut(|o|o.copied_text=text);
                            if matches!(event,Event::Cut){if let Some(action)=runtime.edit_command(EditCommand::Cut){output.push(runtime,action);}}
                        }
                    }
                    continue;
                }
                Event::Key{key:Key::Escape,pressed:true,..} if own=>{
                    if !runtime.cancel_composition(){runtime.clear_focus();response.surrender_focus();own=false;}
                    continue;
                }
                Event::Key{..}|Event::Text(_)|Event::Paste(_)|Event::CompositionStart|Event::CompositionUpdate(_)|Event::CompositionEnd(_)=>{
                    if !own{continue;}
                }
                _=>continue,
            }
            if let Some(action)=egui_adapter::dispatch(runtime,&event){output.push(runtime,action);}
            if let Some((id,pos,extend))=caret{
                if let Some(byte)=egui_adapter::caret_at(ui,runtime,id,pos,resources.as_deref()){
                    runtime.place_caret_near(id,byte,extend);
                }
            }
        }
        if own{
            ui.memory_mut(|m|m.set_focus_lock_filter(response.id,egui::EventFilter{tab:true,horizontal_arrows:true,vertical_arrows:true,escape:true}));
        }
        self.owned=own;
        egui_adapter::paint_with_resources(ui,runtime,theme,resources);
        output
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::runtime::Layout;
    #[test]fn zero_viewport_clears_input_capture(){
        let mut runtime=Runtime::new(Layout::parse(r#"<ui width="100" height="100"><text_field id="note" width="100" height="30"/></ui>"#).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit);
        runtime.input(Input::Press([5.,5.]));assert!(runtime.captured().is_some());
        let mut surface=Surface::default();
        let ctx=egui::Context::default();
        let _=ctx.run(egui::RawInput::default(),|ctx|{
            egui::CentralPanel::default().show(ctx,|ui|{
                assert!(surface.show(ui,&mut runtime,Vec2::ZERO,ScaleMode::Fit,&Theme::default(),None).actions.is_empty());
            });
        });
        assert!(runtime.focus().is_none());assert!(runtime.captured().is_none());
    }
    #[test]fn unfocused_surface_does_not_consume_text(){
        let mut runtime=Runtime::new(Layout::parse(r#"<ui width="200" height="100"><text_field id="note" width="100" height="30"/></ui>"#).unwrap(),Rect{x:0.,y:0.,w:200.,h:100.},ScaleMode::Fit);
        let id=runtime.id("note").unwrap();
        let mut surface=Surface::default();
        let ctx=egui::Context::default();
        let _=ctx.run(egui::RawInput{events:vec![Event::Text("ignored".into())],..Default::default()},|ctx|{
            egui::CentralPanel::default().show(ctx,|ui|{
                assert!(surface.show(ui,&mut runtime,Vec2::new(200.,100.),ScaleMode::Fit,&Theme::default(),None).actions.is_empty());
            });
        });
        assert_eq!(runtime.text(id),Some(""));
    }
}
