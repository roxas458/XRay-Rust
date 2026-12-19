//! Bounded single-line UTF-8 editor. Cursor and selection are byte offsets
//! at scalar-value boundaries. Grapheme navigation and IME are future work.
use super::{Action,Runtime,WidgetId};
use std::ops::Range;
#[derive(Clone,Debug)]
pub struct TextEdit{text:String,cursor:usize,anchor:usize,max_chars:usize}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum EditCommand{Left{extend:bool},Right{extend:bool},Home{extend:bool},End{extend:bool},SelectAll,Backspace,Delete}
impl TextEdit{
    pub(super) fn new(text:&str,max_chars:usize)->Result<Self,String>{
        if text.len()>max_chars.saturating_mul(4)||text.chars().count()>max_chars||text.chars().any(char::is_control){return Err("invalid initial text field value".into());}
        Ok(Self{text:text.to_owned(),cursor:text.len(),anchor:text.len(),max_chars})
    }
    pub fn text(&self)->&str{&self.text}
    pub fn cursor(&self)->usize{self.cursor}
    pub fn selection(&self)->Range<usize>{self.cursor.min(self.anchor)..self.cursor.max(self.anchor)}
    pub fn selected_text(&self)->&str{&self.text[self.selection()]}
    fn prev(&self)->usize{self.text[..self.cursor].char_indices().last().map_or(0,|(i,_)|i)}
    fn next(&self)->usize{self.cursor+self.text[self.cursor..].chars().next().map_or(0,char::len_utf8)}
    pub fn place(&mut self,byte:usize,extend:bool)->bool{
        if byte>self.text.len()||!self.text.is_char_boundary(byte){return false;}
        self.cursor=byte;if !extend{self.anchor=byte;}true
    }
    fn replace(&mut self,text:&str)->bool{
        if text.len()>self.max_chars.saturating_mul(4)||text.chars().any(char::is_control)||text.chars().count()>self.max_chars{return false;}
        if self.text!=text{self.text.clear();self.text.push_str(text);}
        self.place(self.text.len(),false)
    }
    fn insert(&mut self,input:&str)->bool{
        // Bound paste processing before allocating a replacement. Keep
        // single-line fields free of newlines, tabs and control characters.
        if input.len()>64*1024{return false;}
        let selection=self.selection();
        let kept=self.text.chars().count()-self.text[selection.clone()].chars().count();
        let room=self.max_chars.saturating_sub(kept);
        let incoming=input.chars().filter(|c|!c.is_control()).take(room).collect::<String>();
        if incoming.is_empty(){return false;}
        let changed=&self.text[selection.clone()]!=incoming.as_str();
        let end=selection.start+incoming.len();
        if changed{self.text.replace_range(selection,&incoming);}
        self.place(end,false);changed
    }
    fn command(&mut self,command:EditCommand)->bool{
        let selected=self.selection();
        match command{
            EditCommand::Left{extend}=>{
                let pos=if !extend&&!selected.is_empty(){selected.start}else{self.prev()};
                self.place(pos,extend);false
            }
            EditCommand::Right{extend}=>{
                let pos=if !extend&&!selected.is_empty(){selected.end}else{self.next()};
                self.place(pos,extend);false
            }
            EditCommand::Home{extend}=>{self.place(0,extend);false}
            EditCommand::End{extend}=>{self.place(self.text.len(),extend);false}
            EditCommand::SelectAll=>{self.anchor=0;self.cursor=self.text.len();false}
            EditCommand::Backspace|EditCommand::Delete=>{
                let range=if !selected.is_empty(){selected}else if command==EditCommand::Backspace{self.prev()..self.cursor}else{self.cursor..self.next()};
                if range.is_empty(){return false;}
                let start=range.start;self.text.replace_range(range,"");self.place(start,false);true
            }
        }
    }
}
impl Runtime{
    pub fn text(&self,id:WidgetId)->Option<&str>{Some(self.widget(id)?.edit.as_ref()?.text())}
    pub fn set_text(&mut self,id:WidgetId,value:&str)->bool{
        self.layout.widgets.get_mut(id.0).and_then(|w|w.edit.as_mut()).is_some_and(|e|e.replace(value))
    }
    pub fn place_caret(&mut self,id:WidgetId,byte:usize,extend:bool)->bool{
        if self.focus!=Some(id)||!self.accepts(id){return false;}
        self.layout.widgets.get_mut(id.0).and_then(|w|w.edit.as_mut()).is_some_and(|e|e.place(byte,extend))
    }
    pub fn insert_text(&mut self,input:&str)->Option<Action>{
        let id=self.focus?;if !self.accepts(id){return None;}
        self.layout.widgets.get_mut(id.0)?.edit.as_mut()?.insert(input).then_some(Action::TextChanged(id))
    }
    pub fn edit_command(&mut self,input:EditCommand)->Option<Action>{
        let id=self.focus?;if !self.accepts(id){return None;}
        self.layout.widgets.get_mut(id.0)?.edit.as_mut()?.command(input).then_some(Action::TextChanged(id))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{retail::Rect,runtime::{Layout,ScaleMode,Input}};
    fn runtime()->(Runtime,WidgetId){
        let mut r=Runtime::new(Layout::parse(r#"<ui width="100" height="100"><text_field id="t" width="100" height="20" max_chars="4" value="Aя猫"/></ui>"#).unwrap(),Rect{x:0.,y:0.,w:100.,h:100.},ScaleMode::Fit);
        let id=r.id("t").unwrap();r.input(Input::Press([6.,6.]));(r,id)
    }
    #[test]fn utf8_navigation_delete_and_limit(){
        let (mut r,id)=runtime();
        assert!(!r.place_caret(id,2,false));
        r.edit_command(EditCommand::Backspace);assert_eq!(r.text(id),Some("Aя"));
        assert_eq!(r.insert_text("🙂бв"),Some(Action::TextChanged(id)));
        assert_eq!(r.text(id),Some("Aя🙂б"));
        assert_eq!(r.insert_text("x"),None);
    }
    #[test]fn select_and_replace_preserve_boundaries(){
        let (mut r,id)=runtime();
        r.edit_command(EditCommand::Left{extend:true});
        assert_eq!(r.widget(id).unwrap().edit.as_ref().unwrap().selected_text(),"猫");
        assert_eq!(r.insert_text("\nZ\t"),Some(Action::TextChanged(id)));
        assert_eq!(r.text(id),Some("AяZ"));
        r.edit_command(EditCommand::SelectAll);
        assert_eq!(r.edit_command(EditCommand::Delete),Some(Action::TextChanged(id)));
        assert_eq!(r.text(id),Some(""));
    }
    #[test]fn disabled_and_hidden_fields_cannot_edit(){
        let (mut r,id)=runtime();
        r.set_enabled(id,false);assert_eq!(r.insert_text("X"),None);
        assert!(!r.set_text(id,"too long"));
        assert!(r.set_text(id,"ok"));assert_eq!(r.text(id),Some("ok"));
        r.set_enabled(id,true);r.input(Input::Press([6.,6.]));r.set_visible(id,false);
        assert_eq!(r.edit_command(EditCommand::Backspace),None);
    }
}
