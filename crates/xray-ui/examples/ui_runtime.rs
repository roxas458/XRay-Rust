//! Asset-independent settings and tab integration example.
use xray_ui::{Settings,retail::Rect,runtime::{Action,Input,Layout,Runtime,ScaleMode,Value,bindings::{SettingsBinding,TabGroup,script_event}}};
use xray_script::ui_events::{Handler,EventQueue};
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
            <text_field id="note" x="24" y="12" width="430" height="32" max_chars="64" text="Diagnostic note"/>
            <list id="events" x="24" y="54" width="430" height="218" row_height="24"/>
        </panel>
    </ui>"#)?;
    let mut runtime=Runtime::new(layout,Rect{x:0.,y:0.,w:1280.,h:720.},ScaleMode::Fit);
    let id=|name:&str|runtime.id(name).ok_or_else(||format!("missing {name}"));
    let (tab,prefs,diagnostics,events,volume,apply)=(id("tabs")?,id("prefs")?,id("diagnostics")?,id("events")?,id("volume")?,id("apply")?);
    let tabs=TabGroup::new(&runtime,tab,vec![prefs,diagnostics])?;
    let binding=SettingsBinding::new(&runtime)?;
    let mut settings=Settings::default();binding.refresh(&mut runtime,&settings)?;
    assert!(runtime.set_keyed_items(events,(0..1000).map(|i|(i,format!("Diagnostic event {i}"))).collect()));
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
    runtime.input(Input::Press([300.,150.]));runtime.input(Input::Release([300.,150.]));
    let action=runtime.insert_text("GPU").ok_or("missing text action")?;
    let mut queue=EventQueue::new(8);
    queue.push(script_event(&runtime,action).ok_or("missing text event")?)?;
    let text_handler=Handler::new("local e=...; return e.value_type=='text' and e.value=='GPU'")?;
    assert_eq!(queue.dispatch(&text_handler,1)[0].1,Ok(true));
    runtime.input(Input::Scroll{position:[300.,260.],delta:-80.});
    #[cfg(feature="gui")]
    {
        use xray_ui::runtime::{surface::Surface,egui_adapter::Theme,paint_batch::{self,Viewport}};
        let ctx=egui::Context::default();
        let mut surface=Surface::default();
        let output=ctx.run(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::Vec2::new(700.,420.))),..Default::default()},|ctx|{
            egui::CentralPanel::default().show(ctx,|ui|{
                surface.show(ui,&mut runtime,egui::Vec2::new(640.,360.),ScaleMode::Fit,&Theme::default(),None);
            });
        });
        let jobs=ctx.tessellate(output.shapes,output.pixels_per_point);
        let batch=paint_batch::prepare(Viewport::new([700,420],output.pixels_per_point)?,jobs)?;
        assert!(batch.stats.batches>0);
        println!("UI batches: {}; vertices: {}; indices: {}",batch.stats.batches,batch.stats.vertices,batch.stats.indices);
    }
    println!("Applied volume: {}; visible diagnostic rows: {}",settings.volume,runtime.visible_choices(events).count());
    Ok(())
}
