//! Independent, read-only inspector for host-provided renderer metrics.
//! The application opts in to displaying this panel. It owns no input.
use super::{Easing,Layout,Runtime,ScaleMode,Value,Visual,WidgetId};
use crate::retail::Rect;

const XML:&str=r#"<ui width="320" height="128">
    <panel id="panel" width="320" height="128">
        <label id="heading" x="12" y="6" width="296" height="24" font_size="15" text="UI runtime"/>
        <label id="frame" x="12" y="32" width="296" height="23" font_size="12"/>
        <label id="viewport" x="12" y="56" width="296" height="20" font_size="12"/>
        <label id="textures" x="12" y="77" width="296" height="20" font_size="12"/>
        <progress id="load" x="12" y="103" width="296" height="8"/>
    </panel>
</ui>"#;
#[derive(Clone,Copy,Debug,Default)]
pub struct Metrics{
    pub viewport:[u32;2],pub texture_count:usize,pub rgba_payload_bytes:u64,
}
pub struct Inspector{
    runtime:Runtime,frame:WidgetId,viewport:WidgetId,textures:WidgetId,load:WidgetId,
    elapsed:f32,smoothed_ms:Option<f32>,
}
impl Inspector{
    pub fn new()->Result<Self,String>{
        let layout=Layout::parse(XML)?;
        let id=|name|layout.id(name).ok_or_else(||format!("missing inspector widget {name}"));
        let (panel,frame,viewport,textures,load)=(id("panel")?,id("frame")?,id("viewport")?,id("textures")?,id("load")?);
        let mut runtime=Runtime::new(layout,Rect{x:0.,y:0.,w:320.,h:128.},ScaleMode::Fit);
        runtime.set_visual(panel,Visual{offset:[0.,0.],opacity:0.});
        runtime.animate(panel,Visual::default(),0.25,Easing::EaseOut);
        Ok(Self{runtime,frame,viewport,textures,load,elapsed:0.25,smoothed_ms:None})
    }
    pub fn runtime(&self)->&Runtime{&self.runtime}
    pub fn resize(&mut self,rect:Rect){self.runtime.resize(rect,ScaleMode::Fit);}
    /// Throttle string formatting to 4 Hz, independently of animations.
    /// Frame interval is host data, not a measured UI CPU cost.
    pub fn update(&mut self,metrics:Metrics,dt:f32){
        if dt.is_finite()&&dt>0.{
            let dt=dt.min(1.);
            self.runtime.tick(dt);
            let ms=dt*1000.;
            self.smoothed_ms=Some(self.smoothed_ms.map_or(ms,|old|old+(ms-old)*(dt*5.).clamp(0.,1.)));
            self.elapsed+=dt;
        }
        if self.elapsed<0.25{return;}
        self.elapsed=0.;
        let ms=self.smoothed_ms.unwrap_or(0.);
        self.runtime.set_caption(self.frame,&format!("Frame interval: {ms:.1} ms"));
        self.runtime.set_caption(self.viewport,&format!("Surface: {} × {}",metrics.viewport[0],metrics.viewport[1]));
        self.runtime.set_caption(self.textures,&format!("UI images: {} / {:.1} MiB est.",metrics.texture_count,metrics.rgba_payload_bytes as f64/(1024.*1024.)));
        self.runtime.set_value(self.load,Value::Number((ms/33.333).clamp(0.,1.)));
    }
    #[cfg(feature="gui")]
    pub fn show(&mut self,ctx:&egui::Context,metrics:Metrics,dt:f32){
        self.update(metrics,dt);
        let screen=ctx.screen_rect();
        let width=(screen.width()-24.).min(320.);
        if width<120.||screen.height()<80.{return;}
        let size=egui::vec2(width,width*128./320.);
        let pos=egui::pos2(screen.right()-size.x-12.,screen.top()+12.);
        egui::Area::new(egui::Id::new("independent_runtime_inspector")).fixed_pos(pos)
            .interactable(false).show(ctx,|ui|{
            let (rect,_)=ui.allocate_exact_size(size,egui::Sense::hover());
            self.resize(Rect{x:rect.left(),y:rect.top(),w:rect.width(),h:rect.height()});
            super::egui_adapter::paint(ui,&self.runtime,&super::egui_adapter::Theme::default());
        });
        if self.runtime.animating(){ctx.request_repaint();}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn updates_labels_without_rebuilding_geometry(){
        let mut i=Inspector::new().unwrap();let rev=i.runtime().geometry_revision();
        i.update(Metrics{viewport:[1280,720],texture_count:3,rgba_payload_bytes:1048576},0.25);
        assert!(i.runtime().widget(i.frame).unwrap().caption.contains("250.0"));
        assert!(i.runtime().widget(i.textures).unwrap().caption.contains("1.0 MiB"));
        assert_eq!(i.runtime().geometry_revision(),rev);
        i.update(Metrics::default(),0.01);
        assert!(i.runtime().widget(i.viewport).unwrap().caption.contains("1280"));
    }
}
