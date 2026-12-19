//! Small standalone, asset-free example of the renderer-neutral runtime.
use xray_ui::{retail::Rect,runtime::{Action,Input,Layout,Runtime,ScaleMode,Value}};
fn main()->Result<(),String>{
    let layout=Layout::parse(r#"<ui width="640" height="360">
        <panel id="settings" x="80" y="40" width="480" height="280">
            <label id="title" x="24" y="16" width="430" height="40" text="Display preferences"/>
            <checkbox id="contrast" x="24" y="64" width="430" height="40" text="High contrast"/>
            <slider id="scale" x="24" y="124" width="430" height="40" min="1" max="2" step="0.25"/>
            <button id="apply" x="300" y="214" width="140" height="40" text="Apply"/>
        </panel>
    </ui>"#)?;
    let mut runtime=Runtime::new(layout,Rect{x:0.,y:0.,w:1280.,h:720.},ScaleMode::Fit);
    let id=runtime.id("scale").ok_or("missing scale")?;
    assert!(runtime.set_value(id,Value::Number(1.5)));
    let apply=runtime.id("apply").ok_or("missing apply")?;
    runtime.input(Input::Press([800.,540.]));
    assert_eq!(runtime.input(Input::Release([800.,540.])),Some(Action::Activated(apply)));
    for d in runtime.draw(){println!("{}: {:?}, {:?}",d.widget.name,d.geometry.rect,d.widget.value);}
    Ok(())
}
