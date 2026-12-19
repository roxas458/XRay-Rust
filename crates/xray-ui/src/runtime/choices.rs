//! Choice rows and scrolling for the generic interface runtime.
use super::{contains,Action,Kind,Runtime,Value,WidgetId,MAX_CHOICES,MAX_CHOICE_BYTES};
use crate::{core::intersect,retail::Rect};

pub(super) fn valid_items(kind:Kind,items:&[String])->bool{
    let limit=match kind{Kind::Tabs=>64,Kind::List{..}=>MAX_CHOICES,_=>return false};
    items.len()<=limit&&items.iter().all(|s|s.len()<=4096)&&
        items.iter().map(|s|s.len()).sum::<usize>()<=MAX_CHOICE_BYTES
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct ChoiceRow<'a>{pub index:usize,pub key:Option<u64>,pub label:&'a str,pub rect:Rect,pub selected:bool}

impl Runtime{
    /// Replace the data as one transaction. When identities are unavailable,
    /// clear an old index on replacement to prevent selecting a different row.
    pub fn set_items(&mut self,id:WidgetId,items:Vec<String>)->bool{
        let Some(w)=self.widget(id)else{return false;};
        if !valid_items(w.kind,&items){return false;}
        if w.items==items&&w.keys.is_none(){return true;}
        let other_bytes=self.layout.widgets.iter().filter(|w|w.id!=id)
            .flat_map(|w|w.items.iter()).map(|s|s.len()).sum::<usize>();
        let other_count=self.layout.widgets.iter().filter(|w|w.id!=id).map(|w|w.items.len()).sum::<usize>();
        if other_bytes.saturating_add(items.iter().map(|s|s.len()).sum::<usize>())>4*1024*1024||
            other_count.saturating_add(items.len())>16384{return false;}
        let w=&mut self.layout.widgets[id.0];
        w.value=Value::Index(if w.kind==Kind::Tabs&&!items.is_empty(){Some(0)}else{None});
        w.items=items;w.keys=None;w.scroll=0.;
        if self.capture==Some(id){self.cancel_capture();}
        true
    }
    /// Replace list data while retaining the selected item by stable host ID.
    /// No row key is interpreted as a game object or script command.
    pub fn set_keyed_items(&mut self,id:WidgetId,items:Vec<(u64,String)>)->bool{
        let Some(w)=self.widget(id)else{return false;};
        if !matches!(w.kind,Kind::List{..})||items.len()>MAX_CHOICES{return false;}
        let mut seen=std::collections::BTreeSet::new();
        if items.iter().any(|(key,_)|!seen.insert(*key)){return false;}
        let (keys,labels):(Vec<_>,Vec<_>)=items.into_iter().unzip();
        if w.keys.as_ref()==Some(&keys)&&w.items==labels{return true;}
        let selected=self.selected_key(id);
        if !self.set_items(id,labels){return false;}
        let index=selected.and_then(|key|keys.iter().position(|v|*v==key));
        self.layout.widgets[id.0].keys=Some(keys);
        self.layout.widgets[id.0].scroll=0.;
        if self.capture==Some(id){self.cancel_capture();}
        self.set_value(id,Value::Index(index))
    }
    pub fn selected_key(&self,id:WidgetId)->Option<u64>{
        let w=self.widget(id)?;let Value::Index(Some(index))=w.value else{return None;};
        w.keys.as_ref()?.get(index).copied()
    }
    fn max_scroll(&self,id:WidgetId)->Option<f32>{
        let w=self.widget(id)?;
        let h=match w.kind{
            Kind::List{row_height}=>row_height*w.items.len() as f32,
            Kind::Scroll{content_height}=>content_height,
            _=>return None,
        };
        Some((h-w.rect.h).max(0.))
    }
    pub fn scroll_offset(&self,id:WidgetId)->Option<f32>{self.max_scroll(id)?;Some(self.widget(id)?.scroll)}
    pub fn set_scroll(&mut self,id:WidgetId,offset:f32)->bool{
        if !offset.is_finite(){return false;}
        let Some(max)=self.max_scroll(id)else{return false;};
        let w=&mut self.layout.widgets[id.0];
        let offset=offset.clamp(0.,max);
        if w.scroll==offset{return true;}
        w.scroll=offset;
        if matches!(w.kind,Kind::Scroll{..}){self.reflow();}
        true
    }
    pub(super) fn scroll_at(&mut self,position:[f32;2],delta:f32){
        if !delta.is_finite()||delta==0.||!position.iter().all(|v|v.is_finite()){return;}
        // Bubble from the deepest visible scrolling widget to its ancestors.
        let candidate=self.layout.widgets.iter().rev().find(|w|
            self.in_modal(w.id)&&self.effective_opacity(w.id)>0.001&&self.geometry(w.id).is_some_and(|g|contains(g.clip,position)));
        let mut at=candidate.map(|w|w.id);
        while let Some(id)=at{
            let Some(w)=self.widget(id)else{break;};
            at=w.parent;
            if !self.in_modal(id){break;}
            let Some(g)=self.geometry(id)else{continue;};
            if !g.enabled||self.effective_opacity(id)<=0.001{continue;}
            if let Some(max)=self.max_scroll(id){
                let next=(w.scroll-delta/(g.rect.h/w.rect.h)).clamp(0.,max);
                if next!=w.scroll{self.set_scroll(id,next);break;}
            }
        }
    }
    pub(super) fn ensure_choice_visible(&mut self,id:WidgetId){
        let Some(w)=self.widget(id)else{return;};
        let (Kind::List{row_height},Value::Index(Some(index)))=(w.kind,w.value)else{return;};
        let top=index as f32*row_height;let bottom=top+row_height;
        let next=if top<w.scroll||row_height>w.rect.h{top}
            else if bottom>w.scroll+w.rect.h{bottom-w.rect.h}else{return;};
        self.set_scroll(id,next);
    }
    fn choice_row(&self,id:WidgetId,index:usize)->Option<ChoiceRow<'_>>{
        let w=self.widget(id)?;
        let g=self.geometry(id)?;
        let label=w.items.get(index)?;
        let rect=match w.kind{
            Kind::List{row_height}=>{
                let sy=g.rect.h/w.rect.h;
                Rect{x:g.rect.x,y:g.rect.y+(index as f32*row_height-w.scroll)*sy,w:g.rect.w,h:row_height*sy}
            }
            Kind::Tabs=>{
                let width=g.rect.w/w.items.len() as f32;
                Rect{x:g.rect.x+index as f32*width,y:g.rect.y,w:width,h:g.rect.h}
            }
            _=>return None,
        };
        intersect(rect,g.clip)?;
        Some(ChoiceRow{index,key:w.keys.as_ref().and_then(|keys|keys.get(index).copied()),label,rect,selected:w.value==Value::Index(Some(index))})
    }
    /// Iterate only rows intersecting the clipped viewport. No row vector or
    /// per-row widget tree is allocated.
    pub fn visible_choices(&self,id:WidgetId)->impl Iterator<Item=ChoiceRow<'_>>{
        let range=self.widget(id).zip(self.geometry(id)).map_or(0..0,|(w,g)|match w.kind{
            Kind::List{row_height}=>{
                let sy=g.rect.h/w.rect.h;
                let top=(w.scroll+(g.clip.y-g.rect.y)/sy)/row_height;
                let bottom=(w.scroll+(g.clip.y+g.clip.h-g.rect.y)/sy)/row_height;
                (top.floor().max(0.) as usize).min(w.items.len())..(bottom.ceil().max(0.) as usize).min(w.items.len())
            }
            Kind::Tabs=>0..w.items.len(),
            _=>0..0,
        });
        range.filter_map(move |index|self.choice_row(id,index))
    }
    pub(super) fn choice_at(&self,id:WidgetId,p:[f32;2])->Option<usize>{
        if !p.iter().all(|x|x.is_finite())||!self.accepts(id){return None;}
        let w=self.widget(id)?;let g=self.geometry(id)?;
        if !contains(g.clip,p){return None;}
        let index=match w.kind{
            Kind::List{row_height}=>((w.scroll+(p[1]-g.rect.y)/(g.rect.h/w.rect.h))/row_height).floor() as usize,
            Kind::Tabs=>(((p[0]-g.rect.x)/g.rect.w)*w.items.len() as f32).floor() as usize,
            _=>return None,
        };
        (index<w.items.len()).then_some(index)
    }
    pub(super) fn choice_step(&mut self,id:WidgetId,increase:bool)->Option<Action>{
        let w=self.widget(id)?;let len=w.items.len();if len==0{return None;}
        let Value::Index(v)=w.value else{return None;};
        let index=match v{
            None=>if increase{0}else{len-1},
            Some(i)=>if increase{(i+1).min(len-1)}else{i.saturating_sub(1)},
        };
        self.change(id,Value::Index(Some(index)))
    }
    pub(super) fn choice_endpoint(&mut self,id:WidgetId,maximum:bool)->Option<Action>{
        let len=self.widget(id)?.items.len();if len==0{return None;}
        self.change(id,Value::Index(Some(if maximum{len-1}else{0})))
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::runtime::{Input,Layout,ScaleMode};
    fn runtime(xml:&str)->Runtime{Runtime::new(Layout::parse(xml).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit)}
    #[test]fn list_scroll_and_virtual_rows(){
        let mut r=runtime(r#"<ui width="100" height="100"><list id="l" width="100" height="100" row_height="10"/></ui>"#);
        let id=r.id("l").unwrap();
        assert!(r.set_items(id,(0..4096).map(|i|i.to_string()).collect()));
        assert_eq!(r.visible_choices(id).count(),10);
        r.input(Input::Scroll{position:[50.,50.],delta:-25.});
        assert_eq!(r.visible_choices(id).next().unwrap().index,2);
        r.input(Input::Press([50.,5.]));
        assert_eq!(r.input(Input::Release([50.,5.])),Some(Action::Changed(id,Value::Index(Some(3)))));
        r.input(Input::Endpoint{maximum:true});
        assert_eq!(r.widget(id).unwrap().value,Value::Index(Some(4095)));
        assert_eq!(r.visible_choices(id).last().unwrap().index,4095);
    }
    #[test]fn scroll_panel_moves_children_and_clips_hit(){
        let mut r=runtime(r#"<ui width="100" height="100"><scroll id="s" width="100" height="80" content_height="200"><button id="b" y="100" width="40" height="20"/></scroll></ui>"#);
        let s=r.id("s").unwrap();let b=r.id("b").unwrap();
        assert!(r.geometry(b).is_none());
        r.input(Input::Scroll{position:[5.,5.],delta:-80.});
        assert_eq!(r.scroll_offset(s),Some(80.));
        assert_eq!(r.hit([5.,25.]),Some(b));
        assert_eq!(r.hit([5.,95.]),None);
    }
    #[test]fn tabs_and_dynamic_data(){
        let mut r=runtime(r#"<ui width="100" height="100"><tabs id="t" width="100" height="20"><item text="A"/><item text="B"/></tabs></ui>"#);
        let t=r.id("t").unwrap();
        r.input(Input::Press([75.,5.]));
        assert_eq!(r.input(Input::Release([75.,5.])),Some(Action::Changed(t,Value::Index(Some(1)))));
        assert!(r.set_items(t,vec!["C".into()]));
        assert_eq!(r.widget(t).unwrap().value,Value::Index(Some(0)));
        assert!(!r.set_value(t,Value::Index(Some(1))));
    }
    #[test]fn scroll_respects_modal_and_disabled(){
        let mut r=runtime(r#"<ui width="100" height="100"><scroll id="s" width="100" height="100" content_height="200"/><panel id="m" x="30" y="30" width="40" height="40"/></ui>"#);
        let s=r.id("s").unwrap();let m=r.id("m").unwrap();
        r.set_modal(Some(m));r.input(Input::Scroll{position:[5.,5.],delta:-50.});
        assert_eq!(r.scroll_offset(s),Some(0.));
        r.set_modal(None);r.set_enabled(s,false);r.input(Input::Scroll{position:[5.,5.],delta:-50.});
        assert_eq!(r.scroll_offset(s),Some(0.));
    }
    #[test]fn geometry_revision_changes_only_when_required(){
        let mut r=runtime(r#"<ui width="100" height="100"><panel id="p" width="100" height="100"/><label id="l" width="20" height="20"/></ui>"#);
        let p=r.id("p").unwrap();let l=r.id("l").unwrap();
        let rev=r.geometry_revision();r.set_caption(l,"new");r.set_visible(p,true);assert_eq!(r.geometry_revision(),rev);
        assert!(r.set_visibility(&[(p,false),(l,false)]));assert_eq!(r.geometry_revision(),rev+1);
    }
}

#[cfg(test)]
mod keyed_tests{
    use super::*;
    use crate::runtime::{Layout,ScaleMode};
    #[test]fn stable_selection_follows_key_and_duplicate_update_is_atomic(){
        let mut r=Runtime::new(Layout::parse(r#"<ui width="100" height="100"><list id="l" width="100" height="100"/></ui>"#).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit);
        let id=r.id("l").unwrap();
        assert!(r.set_keyed_items(id,vec![(11,"first".into()),(22,"second".into())]));
        r.set_value(id,Value::Index(Some(1)));assert_eq!(r.selected_key(id),Some(22));
        assert!(r.set_keyed_items(id,vec![(22,"renamed".into()),(11,"first".into())]));
        assert_eq!(r.widget(id).unwrap().value,Value::Index(Some(0)));
        assert_eq!(r.visible_choices(id).next().unwrap().key,Some(22));
        assert!(!r.set_keyed_items(id,vec![(22,"bad".into()),(22,"duplicate".into())]));
        assert_eq!(r.selected_key(id),Some(22));
        assert!(r.set_keyed_items(id,vec![(11,"first".into())]));assert_eq!(r.selected_key(id),None);
    }
}

#[cfg(test)]
mod capture_tests{
    use super::*;
    use crate::runtime::{Input,Layout,ScaleMode};
    #[test]fn scrolling_between_press_and_release_does_not_select_another_row(){
        let mut r=Runtime::new(Layout::parse(r#"<ui width="100" height="100"><list id="l" width="100" height="20" row_height="10"><item text="A"/><item text="B"/><item text="C"/></list></ui>"#).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit);
        let id=r.id("l").unwrap();
        r.input(Input::Press([5.,5.]));
        r.input(Input::Scroll{position:[5.,5.],delta:-10.});
        assert_eq!(r.input(Input::Release([5.,5.])),None);
        assert_eq!(r.widget(id).unwrap().value,Value::Index(None));
    }
}
