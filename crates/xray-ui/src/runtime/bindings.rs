//! Explicit model bindings. Widgets expose data and actions; applications
//! decide which state to modify. The runtime never executes XML strings.
use super::{Action,Kind,Runtime,Value,WidgetId};
use crate::{Language,Settings};
use xray_script::ui_events::{UiEvent,UiValue};

/// Convert an action to an owned, typed event for optional script handlers.
pub fn script_event(runtime:&Runtime,action:Action)->Option<UiEvent>{
    let id=match action{Action::Activated(id)|Action::Changed(id,_)|Action::TextChanged(id)=>id};
    let name=runtime.widget(id)?.name.clone();
    Some(match action{
        Action::Activated(_)=>UiEvent::Activated{name},
        Action::TextChanged(id)=>UiEvent::Changed{name,value:UiValue::Text(runtime.text(id)?.to_owned())},
        Action::Changed(_,value)=>UiEvent::Changed{name,value:match value{
            Value::None=>UiValue::None,Value::Checked(v)=>UiValue::Bool(v),
            Value::Number(v)=>UiValue::Number(v),
            Value::Index(v)=>runtime.selected_key(id).map(UiValue::Key).unwrap_or_else(||UiValue::Index(v.and_then(|i|u32::try_from(i).ok()))),
        }},
    })
}

/// A tab strip controls a disjoint set of panels. Changes are applied in a
/// single geometry rebuild. The strip stays outside the controlled subtrees.
pub struct TabGroup{strip:WidgetId,panels:Vec<WidgetId>}
impl TabGroup{
    pub fn new(runtime:&Runtime,strip:WidgetId,panels:Vec<WidgetId>)->Result<Self,String>{
        let w=runtime.widget(strip).ok_or("missing tab strip")?;
        if w.kind!=Kind::Tabs||w.items.len()!=panels.len()||panels.is_empty(){return Err("invalid tab group".into());}
        for (i,&id) in panels.iter().enumerate(){
            let panel=runtime.widget(id).ok_or("missing tab panel")?;
            if panel.kind!=Kind::Panel||strip.0>=id.0&&strip.0<panel.subtree_end{return Err("invalid tab panel".into());}
            for &other in &panels[..i]{
                let p=runtime.widget(other).ok_or("missing tab panel")?;
                if id.0<p.subtree_end&&other.0<panel.subtree_end{return Err("overlapping tab panels".into());}
            }
        }
        Ok(Self{strip,panels})
    }
    pub fn sync(&self,runtime:&mut Runtime)->bool{
        let Some(w)=runtime.widget(self.strip)else{return false;};
        let Value::Index(Some(index))=w.value else{return false;};
        if index>=self.panels.len()||w.items.len()!=self.panels.len(){return false;}
        let values=self.panels.iter().enumerate().map(|(i,&id)|(id,i==index)).collect::<Vec<_>>();
        runtime.set_visibility(&values)
    }
    pub fn handle(&self,runtime:&mut Runtime,action:Action)->bool{
        matches!(action,Action::Changed(id,Value::Index(_)) if id==self.strip)&&self.sync(runtime)
    }
}

/// Adapter for the engine's existing validated settings model. Changes remain
/// in the UI until the host accepts an explicit Apply action.
pub struct SettingsBinding{vsync:WidgetId,volume:WidgetId,sensitivity:WidgetId,language:WidgetId,apply:WidgetId}
impl SettingsBinding{
    pub fn new(runtime:&Runtime)->Result<Self,String>{
        let id=|name|runtime.id(name).ok_or_else(||format!("missing setting widget {name}"));
        let binding=Self{vsync:id("vsync")?,volume:id("volume")?,sensitivity:id("sensitivity")?,language:id("language")?,apply:id("apply")?};
        let kind=|id|runtime.widget(id).map(|w|w.kind);
        if kind(binding.vsync)!=Some(Kind::Checkbox)
            ||!matches!(kind(binding.volume),Some(Kind::Slider{min,max,..}) if min==0.&&max==1.)
            ||!matches!(kind(binding.sensitivity),Some(Kind::Slider{min,max,..}) if min==0.2&&max==3.)
            ||!matches!(kind(binding.language),Some(Kind::Tabs|Kind::List{..}))
            ||runtime.widget(binding.language).map_or(true,|w|w.items.len()!=2)
            ||kind(binding.apply)!=Some(Kind::Button){return Err("incorrect settings widget types".into());}
        Ok(binding)
    }
    pub fn refresh(&self,runtime:&mut Runtime,settings:&Settings)->Result<(),String>{
        settings.validate()?;
        let values=[
            (self.vsync,Value::Checked(settings.vsync)),
            (self.volume,Value::Number(settings.volume)),
            (self.sensitivity,Value::Number(settings.sensitivity)),
            (self.language,Value::Index(Some(if settings.language==Language::English{0}else{1}))),
        ];
        for (id,value) in values{if !runtime.set_value(id,value){return Err("settings binding changed".into());}}
        Ok(())
    }
    pub fn handle(&self,runtime:&Runtime,action:Action)->Result<Option<Settings>,String>{
        if action!=Action::Activated(self.apply){return Ok(None);}
        let value=|id|runtime.widget(id).map(|w|w.value).ok_or("missing settings widget");
        let (Value::Checked(vsync),Value::Number(volume),Value::Number(sensitivity),Value::Index(Some(lang)))=
            (value(self.vsync)?,value(self.volume)?,value(self.sensitivity)?,value(self.language)?)else{return Err("incorrect setting values".into());};
        let language=match lang{0=>Language::English,1=>Language::Russian,_=>return Err("invalid language".into())};
        let settings=Settings{language,vsync,sensitivity,volume};settings.validate()?;
        Ok(Some(settings))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{retail::Rect,runtime::{Input,Layout,ScaleMode}};
    fn runtime(xml:&str)->Runtime{Runtime::new(Layout::parse(xml).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit)}
    #[test]fn tab_binding_updates_only_one_panel(){
        let mut r=runtime(r#"<ui width="100" height="100"><tabs id="t" width="100" height="20"><item text="A"/><item text="B"/></tabs><panel id="a" y="20" width="100" height="80"/><panel id="b" y="20" width="100" height="80"/></ui>"#);
        let t=r.id("t").unwrap();let a=r.id("a").unwrap();let b=r.id("b").unwrap();
        let group=TabGroup::new(&r,t,vec![a,b]).unwrap();
        assert!(group.sync(&mut r));assert!(r.geometry(b).is_none());
        r.input(Input::Press([75.,5.]));let event=r.input(Input::Release([75.,5.])).unwrap();
        assert!(group.handle(&mut r,event));assert!(r.geometry(a).is_none());assert!(r.geometry(b).is_some());
        assert_eq!(script_event(&r,event),Some(UiEvent::Changed{name:"t".into(),value:UiValue::Index(Some(1))}));
    }
    #[test]fn settings_changes_are_staged_until_apply(){
        let mut r=runtime(r#"<ui width="100" height="100"><checkbox id="vsync" width="10" height="10"/><slider id="volume" y="10" width="100" height="10" step="0.05"/><slider id="sensitivity" y="20" width="100" height="10" min="0.2" max="3" step="0.1"/><tabs id="language" y="30" width="100" height="10"><item text="English"/><item text="Russian"/></tabs><button id="apply" y="40" width="20" height="10"/></ui>"#);
        let binding=SettingsBinding::new(&r).unwrap();let original=Settings::default();binding.refresh(&mut r,&original).unwrap();
        let volume=r.id("volume").unwrap();let apply=r.id("apply").unwrap();
        r.set_value(volume,Value::Number(0.5));
        assert!(binding.handle(&r,Action::Changed(volume,Value::Number(0.5))).unwrap().is_none());
        assert_eq!(original.volume,0.65);
        assert_eq!(binding.handle(&r,Action::Activated(apply)).unwrap().unwrap().volume,0.5);
    }
}

#[cfg(test)]
mod event_snapshot_tests{
    use super::*;
    use crate::{retail::Rect,runtime::{Input,Layout,ScaleMode}};
    #[test]fn queued_text_event_owns_snapshot(){
        let mut r=Runtime::new(Layout::parse(r#"<ui width="100" height="100"><text_field id="note" width="100" height="24"/></ui>"#).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit);
        let id=r.id("note").unwrap();
        r.input(Input::Press([5.,5.]));let action=r.insert_text("first").unwrap();
        let event=script_event(&r,action).unwrap();
        r.set_text(id,"second");
        assert_eq!(event,UiEvent::Changed{name:"note".into(),value:UiValue::Text("first".into())});
    }
}
