//! PDA state is independent of the authoritative quest and dialogue runtime.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum TaskState{Active,Completed,Failed}
impl TaskState{pub fn label(self,l:crate::Language)->&'static str{match self{Self::Active=>l.text("Active","Активно"),Self::Completed=>l.text("Completed","Выполнено"),Self::Failed=>l.text("Failed","Провалено")}}}
pub struct Task{pub id:String,pub title:String,pub description:String,pub state:TaskState,pub target:Option<[f32;3]>}
#[derive(Clone,Debug)]
pub struct MapView{pub center:[f32;2],pub zoom:f32,pub pending:Option<[f32;3]>}
impl Default for MapView{fn default()->Self{Self{center:[0.5;2],zoom:1.,pending:None}}}
impl MapView{
    pub fn normalize(&mut self){if !self.zoom.is_finite(){self.zoom=1.;}self.zoom=self.zoom.clamp(1.,8.);let half=0.5/self.zoom;for c in &mut self.center{*c=if c.is_finite(){c.clamp(half,1.-half)}else{0.5};}}
    pub fn pan(&mut self,delta:[f32;2]){self.normalize();for (c,d) in self.center.iter_mut().zip(delta){if d.is_finite(){*c-=d/self.zoom;}}self.normalize();}
    pub fn zoom_at(&mut self,factor:f32,cursor:[f32;2]){
        self.normalize();if !factor.is_finite()||factor<=0.||cursor.iter().any(|v|!v.is_finite()){return;}
        let old=self.zoom;self.zoom=(old*factor).clamp(1.,8.);
        for (c,p) in self.center.iter_mut().zip(cursor){*c+=(p.clamp(0.,1.)-0.5)*(1./old-1./self.zoom);}self.normalize();
    }
    pub fn bounds(&self)->[f32;4]{let h=0.5/self.zoom;[self.center[0]-h,self.center[1]-h,self.center[0]+h,self.center[1]+h]}
    pub fn project(&self,uv:[f32;2])->Option<[f32;2]>{if !self.zoom.is_finite()||!(1.0..=8.0).contains(&self.zoom)||self.center.iter().any(|v|!v.is_finite()){return None;}let b=self.bounds();let p=[(uv[0]-b[0])*self.zoom,(uv[1]-b[1])*self.zoom];p.iter().all(|v|v.is_finite()&&(0.0..=1.0).contains(v)).then_some(p)}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn invalid_map_state_recovers_before_pan(){
        let mut m=MapView{center:[f32::NAN,0.5],zoom:0.,pending:None};
        assert!(m.project([0.5;2]).is_none());m.pan([0.1,0.1]);
        assert_eq!(m.zoom,1.);assert_eq!(m.center,[0.5;2]);assert_eq!(m.project([0.5;2]),Some([0.5;2]));
    }
    #[test]fn zoom_and_pan_bounded(){let mut m=MapView::default();m.zoom_at(100.,[0.5;2]);m.pan([100.,-100.]);assert_eq!(m.zoom,8.);let b=m.bounds();assert!(b.iter().all(|v|(0.0..=1.0).contains(v)));assert!(m.project([0.5;2]).is_none());}
    #[test]fn cursor_zoom_preserves_anchor(){let mut m=MapView::default();m.zoom_at(2.,[0.75,0.25]);let p=m.project([0.75,0.25]).unwrap();assert_eq!(p,[0.75,0.25]);}
}
