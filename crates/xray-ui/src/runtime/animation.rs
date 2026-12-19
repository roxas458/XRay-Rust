//! Time-driven logical translation and opacity, independent of the renderer.
use super::{Runtime,WidgetId};
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Visual{pub offset:[f32;2],pub opacity:f32}
impl Default for Visual{fn default()->Self{Self{offset:[0.,0.],opacity:1.}}}
impl Visual{
    fn valid(self)->bool{
        self.opacity.is_finite()&&(0. ..=1.).contains(&self.opacity)&&self.offset.iter().all(|v|v.is_finite()&&v.abs()<=16384.)
    }
    fn lerp(self,to:Self,t:f32)->Self{
        Self{offset:std::array::from_fn(|i|self.offset[i]+(to.offset[i]-self.offset[i])*t),
            opacity:(self.opacity+(to.opacity-self.opacity)*t).clamp(0.,1.)}
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Easing{Linear,Smoothstep,EaseOut}
impl Easing{
    fn sample(self,t:f32)->f32{
        let t=t.clamp(0.,1.);
        match self{Self::Linear=>t,Self::Smoothstep=>t*t*(3.-2.*t),Self::EaseOut=>1.-(1.-t)*(1.-t)}
    }
}
pub(super) struct Track{from:Visual,to:Visual,duration:f32,elapsed:f32,easing:Easing}
impl Runtime{
    pub fn visual(&self,id:WidgetId)->Option<Visual>{Some(self.widget(id)?.visual)}
    pub fn effective_opacity(&self,id:WidgetId)->f32{self.opacity.get(id.0).copied().unwrap_or(0.)}
    pub fn animating(&self)->bool{!self.animations.is_empty()}
    pub fn set_visual(&mut self,id:WidgetId,visual:Visual)->bool{
        if !visual.valid(){return false;}
        let Some(w)=self.layout.widgets.get_mut(id.0)else{return false;};
        let previous=w.visual;w.visual=visual;
        self.animations.remove(&id);
        if previous.offset!=visual.offset{self.reflow();}
        else if previous.opacity!=visual.opacity{self.refresh_opacity();self.validate_interaction();}
        true
    }
    /// Retarget from the current visual state. Duration is seconds, and a
    /// zero duration applies immediately. Hosts drive time through tick().
    pub fn animate(&mut self,id:WidgetId,target:Visual,duration:f32,easing:Easing)->bool{
        if !target.valid()||!duration.is_finite()||!(0. ..=60.).contains(&duration){return false;}
        let Some(from)=self.visual(id)else{return false;};
        if duration==0.||from==target{return self.set_visual(id,target);}
        self.animations.insert(id,Track{from,to:target,duration,elapsed:0.,easing});true
    }
    /// No allocations per tick. Translation reflows once for the entire
    /// batch; opacity-only animation avoids changing the geometry revision.
    pub fn tick(&mut self,delta:f32)->bool{
        if !delta.is_finite()||delta<=0.||self.animations.is_empty(){return false;}
        let mut moved=false;let mut faded=false;
        let widgets=&mut self.layout.widgets;
        self.animations.retain(|id,track|{
            let Some(w)=widgets.get_mut(id.0)else{return false;};
            track.elapsed=(track.elapsed+delta.min(60.)).min(track.duration);
            let finished=track.elapsed>=track.duration;
            let next=if finished{track.to}else{track.from.lerp(track.to,track.easing.sample(track.elapsed/track.duration))};
            moved|=w.visual.offset!=next.offset;faded|=w.visual.opacity!=next.opacity;
            w.visual=next;!finished
        });
        if moved{self.reflow();}
        else if faded{self.refresh_opacity();self.validate_interaction();}
        moved||faded
    }
    pub(super) fn refresh_opacity(&mut self){
        self.opacity.resize(self.layout.widgets.len(),0.);
        for w in &self.layout.widgets{
            let parent=w.parent.map_or(1.,|p|self.opacity[p.0]);
            self.opacity[w.id.0]=if w.visible{parent*w.visual.opacity}else{0.};
        }
    }
    pub(super) fn validate_interaction(&mut self){
        if self.modal.is_some_and(|id|self.effective_opacity(id)<=0.001||!self.geometry(id).is_some_and(|g|g.enabled)){self.modal=None;}
        if self.focus.is_some_and(|id|!self.accepts(id)){self.set_focus(None);}
        if self.capture.is_some_and(|id|!self.accepts(id)){self.cancel_capture();}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{retail::Rect,runtime::{Layout,ScaleMode,Input}};
    fn runtime()->Runtime{
        Runtime::new(Layout::parse(r#"<ui width="100" height="100"><panel id="p" width="70" height="70"><button id="b" x="5" y="5" width="20" height="20"/></panel></ui>"#).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit)
    }
    #[test]fn fade_inherits_opacity_without_reflow(){
        let mut r=runtime();let p=r.id("p").unwrap();let b=r.id("b").unwrap();let rev=r.geometry_revision();
        assert!(r.animate(p,Visual{offset:[0.,0.],opacity:0.},1.,Easing::Linear));
        assert!(r.tick(0.5));assert_eq!(r.effective_opacity(b),0.5);assert_eq!(r.geometry_revision(),rev);
        r.input(Input::Press([6.,6.]));assert_eq!(r.captured(),Some(b));
        assert!(r.tick(0.5));assert!(r.hit([6.,6.]).is_none());assert_eq!(r.captured(),None);assert!(!r.animating());
    }
    #[test]fn translation_and_retarget_use_current_position(){
        let mut r=runtime();let p=r.id("p").unwrap();let b=r.id("b").unwrap();
        r.animate(p,Visual{offset:[20.,0.],opacity:1.},2.,Easing::Linear);r.tick(1.);
        assert_eq!(r.geometry(b).unwrap().rect.x,15.);
        r.animate(p,Visual::default(),1.,Easing::Smoothstep);r.tick(0.5);
        assert_eq!(r.geometry(b).unwrap().rect.x,10.);
        r.tick(0.5);assert_eq!(r.geometry(b).unwrap().rect.x,5.);
    }
    #[test]fn modal_fade_releases_input_and_invalid_animation_rejected(){
        let mut r=runtime();let p=r.id("p").unwrap();
        assert!(r.set_modal(Some(p)));
        assert!(!r.animate(p,Visual{offset:[f32::NAN,0.],opacity:1.},1.,Easing::Linear));
        assert!(!r.tick(f32::NAN));
        assert!(r.set_visual(p,Visual{offset:[0.,0.],opacity:0.}));
        assert_eq!(r.modal(),None);assert!(!r.set_modal(Some(p)));
    }
}
