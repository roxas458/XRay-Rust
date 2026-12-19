//! Asset-independent settings and tab integration example.
use xray_ui::{Settings,retail::Rect,runtime::{Action,Input,Layout,Runtime,ScaleMode,Value,bindings::{SettingsBinding,TabGroup,script_event}}};
use xray_script::ui_events::Handler;
fn main()->Result<(),String>{
    let layout=Layout::parse(r#"<ui width="640" height="360">
        <tabs id="tabs" x="80" y="12" width="480" height="36"><item text="Preferences"/><item text="Diagnostics"/></tabs>
        <panel id="prefs" x="80" y="48" width="480" height="300">
            <checkbox id="vsync" x="24" y="12" width="430" height="32" text="Vertical sync"/>
            <slider id="volume" x="24" y="64" width="430" height="32" step="0.05" text="Volume"/>
            <slider id="sensitivity" x="24" y="120" width="430" height="32" min="0.2" max="3" step="0.1" text="Input sensitivity"/>
            <tabs id="language" x="24" y="176" width="430" height="32"><item text="English"/><item text="Russian"/></tabs>
            <button id="apply" x="300" y="236" width="140" height="40" text="Apply"/>
        </panel>
        <panel id="diagnostics" x="80" y="48" width="480" height="300">
            <list id="events" x="24" y="12" width="430" height="260" row_height="24"/>
        </panel>
    </ui>"#)?;
    let mut runtime=Runtime::new(layout,Rect{x:0.,y:0.,w:1280.,h:720.},ScaleMode::Fit);
    let id=|name:&str|runtime.id(name).ok_or_else(||format!("missing {name}"));
    let (tab,prefs,diagnostics,events,volume,apply)=(id("tabs")?,id("prefs")?,id("diagnostics")?,id("events")?,id("volume")?,id("apply")?);
    let tabs=TabGroup::new(&runtime,tab,vec![prefs,diagnostics])?;
    let binding=SettingsBinding::new(&runtime)?;
    let mut settings=Settings::default();binding.refresh(&mut runtime,&settings)?;
    assert!(runtime.set_items(events,(0..1000).map(|i|format!("Diagnostic event {i}")).collect()));
    assert!(tabs.sync(&mut runtime));
    let handler=Handler::new("local event=...; return event.kind=='activated' and event.id=='apply'")?;
    assert!(runtime.set_value(volume,Value::Number(0.5)));
    runtime.input(Input::Press([800.,600.]));
    let action=runtime.input(Input::Release([800.,600.])).ok_or("missing click")?;
    assert_eq!(action,Action::Activated(apply));
    if handler.handle(&script_event(&runtime,action).ok_or("missing event")?)?{
        if let Some(next)=binding.handle(&runtime,action)?{settings=next;}
    }
    assert_eq!(settings.volume,0.5);
    runtime.input(Input::Press([900.,50.]));
    let action=runtime.input(Input::Release([900.,50.])).ok_or("missing tab action")?;
    assert!(tabs.handle(&mut runtime,action));
    runtime.input(Input::Scroll{position:[300.,200.],delta:-80.});
    println!("Applied volume: {}; visible diagnostic rows: {}",settings.volume,runtime.visible_choices(events).count());
    Ok(())
}
