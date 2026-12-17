//! Native UI geometry and scoped window identity, independent of egui.
//! A bounded subset of CUIWindow/CUIStatic/CUIDialogWnd, not a full port.
use crate::retail::{Rect,Widget};

/// A window identity is its tree index, never just its XML tag/name.
pub type WindowId=usize;
pub fn within(nodes:&[Widget],mut child:WindowId,parent:WindowId)->bool{
    for _ in 0..nodes.len(){
        let Some(n)=nodes.get(child)else{return false;};
        if child==parent{return true;}
        let Some(next)=n.parent else{return false;};
        if next>=child{return false;}child=next;
    }
    false
}
pub fn unique_visible(nodes:&[Widget],name:&str,parent:Option<WindowId>)->Option<WindowId>{
    let mut matches=nodes.iter().enumerate().filter(|(i,n)|n.visible&&n.name==name&&parent.is_none_or(|p|*i!=p&&within(nodes,*i,p)));
    let (id,_)=matches.next()?;if matches.next().is_some(){None}else{Some(id)}
}
pub fn absolute(nodes:&[Widget],id:WindowId)->Option<Rect>{
    let n=nodes.get(id)?;if !n.visible{return None;}
    let r=Rect{x:n.origin[0],y:n.origin[1],..n.rect?};r.valid().then_some(r)
}
fn positive(r:Rect)->bool{[r.x,r.y,r.w,r.h,r.x+r.w,r.y+r.h].into_iter().all(f32::is_finite)&&r.w>0.&&r.h>0.}
pub fn intersect(a:Rect,b:Rect)->Option<Rect>{
    if !positive(a)||!positive(b){return None;}
    let x=a.x.max(b.x);let y=a.y.max(b.y);
    let r=Rect{x,y,w:(a.x+a.w).min(b.x+b.w)-x,h:(a.y+a.h).min(b.y+b.h)-y};
    positive(r).then_some(r)
}
/// Static image content retains its intrinsic aspect within an authored frame.
pub fn fit(rect:Rect,aspect:f32)->Option<Rect>{
    if !positive(rect)||!aspect.is_finite()||aspect<=0.{return None;}
    let w=rect.w.min(rect.h*aspect);let h=rect.h.min(rect.w/aspect);
    let r=Rect{x:rect.x+(rect.w-w)*0.5,y:rect.y+(rect.h-h)*0.5,w,h};
    positive(r).then_some(r)
}
/// Logical 1024x768 coordinates are intentionally nonuniform for wide retail
/// layouts. Static images that need physical aspect use fit() after projection.
#[derive(Clone,Copy,Debug)]
pub struct Canvas{pub screen:Rect}
impl Canvas{
    pub fn fitted(view:Rect,wide:bool)->Option<Self>{
        if !positive(view){return None;}
        let [w,h]=crate::retail::canvas_size(view.w,view.h,wide);
        let screen=Rect{x:view.x+(view.w-w)*0.5,y:view.y+(view.h-h)*0.5,w,h};
        positive(screen).then_some(Self{screen})
    }
    pub fn project(self,r:Rect)->Rect{
        let sx=self.screen.w/1024.;let sy=self.screen.h/768.;
        Rect{x:self.screen.x+r.x*sx,y:self.screen.y+r.y*sy,w:r.w*sx,h:r.h*sy}
    }
    pub fn hit(self,r:Rect,point:[f32;2])->bool{
        if !point.into_iter().all(f32::is_finite){return false;}
        intersect(self.screen,self.project(r)).is_some_and(|r|point[0]>=r.x&&point[0]<r.x+r.w&&point[1]>=r.y&&point[1]<r.y+r.h)
    }
}
/// Modal input region: drawing and interaction must use the same clipping.
pub fn dialog_region(canvas:Rect,child:Rect)->Option<Rect>{intersect(canvas,child)}
#[cfg(test)]
mod tests{
    use super::*;
    fn r(x:f32,y:f32,w:f32,h:f32)->Rect{Rect{x,y,w,h}}
    #[test]fn wide_projection_and_physical_square(){
        let c=Canvas::fitted(r(0.,0.,1920.,1080.),true).unwrap();
        let dst=c.project(r(0.,0.,150.,150.));let square=fit(dst,1.).unwrap();
        assert_eq!(square.w,square.h);assert!((square.x+square.w/2.-dst.w/2.).abs()<1e-4);
    }
    #[test]fn hit_is_clipped_to_dialog(){
        let c=Canvas::fitted(r(100.,50.,1024.,768.),false).unwrap();
        assert!(c.hit(r(-10.,10.,30.,20.),[105.,65.]));
        assert!(!c.hit(r(-10.,10.,30.,20.),[95.,65.]));
        assert!(!c.hit(r(0.,0.,30.,30.),[f32::NAN,0.]));
        assert!(dialog_region(c.screen,r(0.,0.,5.,5.)).is_none());
    }
    #[test]fn fit_never_exceeds_either_axis(){
        assert_eq!(fit(r(0.,0.,200.,60.),2.),Some(r(40.,0.,120.,60.)));
        assert_eq!(fit(r(0.,0.,50.,100.),2.),Some(r(0.,37.5,50.,25.)));
        assert!(fit(r(0.,0.,50.,100.),0.).is_none());
    }
}
