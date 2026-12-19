//! Single-line UTF-8 editor with extended grapheme-cluster navigation and
//! bounded IME preview. Committed text and preedit are separate.
use super::{Action,Runtime,WidgetId};
use std::{borrow::Cow,ops::Range};
use unicode_segmentation::UnicodeSegmentation;
const MAX_BYTES:usize=16*1024;
const MAX_INPUT:usize=64*1024;
#[derive(Clone,Debug)]
pub struct TextEdit{text:String,cursor:usize,anchor:usize,max_chars:usize,preedit:Option<String>}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum EditCommand{Left{extend:bool},Right{extend:bool},Home{extend:bool},End{extend:bool},SelectAll,Backspace,Delete,Cut}
fn boundary(text:&str,byte:usize)->bool{
    byte==text.len()||text.grapheme_indices(true).any(|(i,_)|i==byte)
}
fn next_boundary(text:&str,byte:usize)->usize{
    text.grapheme_indices(true).find(|(i,_)|*i>=byte).map_or(text.len(),|(i,_)|i)
}
fn nearest_boundary(text:&str,byte:usize)->usize{
    let next=next_boundary(text,byte);
    let prev=text.grapheme_indices(true).take_while(|(i,_)|*i<=byte).last().map_or(0,|(i,_)|i);
    if byte.saturating_sub(prev)<=next.saturating_sub(byte){prev}else{next}
}
impl TextEdit{
    pub(super) fn new(text:&str,max_chars:usize)->Result<Self,String>{
        if text.len()>MAX_BYTES||text.graphemes(true).count()>max_chars||text.chars().any(char::is_control){return Err("invalid initial text field value".into());}
        Ok(Self{text:text.to_owned(),cursor:text.len(),anchor:text.len(),max_chars,preedit:None})
    }
    pub fn text(&self)->&str{&self.text}
    pub fn cursor(&self)->usize{self.cursor}
    pub fn selection(&self)->Range<usize>{self.cursor.min(self.anchor)..self.cursor.max(self.anchor)}
    pub fn selected_text(&self)->&str{&self.text[self.selection()]}
    pub fn composing(&self)->bool{self.preedit.is_some()}
    pub fn display(&self)->Cow<'_,str>{
        let Some(preedit)=&self.preedit else{return Cow::Borrowed(&self.text);};
        let sel=self.selection();
        let mut text=String::with_capacity(self.text.len()-sel.len()+preedit.len());
        text.push_str(&self.text[..sel.start]);text.push_str(preedit);text.push_str(&self.text[sel.end..]);Cow::Owned(text)
    }
    pub fn display_cursor(&self)->usize{
        self.preedit.as_ref().map_or(self.cursor,|s|self.selection().start+s.len())
    }
    pub fn composition_range(&self)->Option<Range<usize>>{
        let start=self.selection().start;self.preedit.as_ref().map(|s|start..start+s.len())
    }
    fn prev(&self)->usize{self.text.grapheme_indices(true).take_while(|(i,_)|*i<self.cursor).last().map_or(0,|(i,_)|i)}
    fn next(&self)->usize{self.text.grapheme_indices(true).find(|(i,_)|*i>self.cursor).map_or(self.text.len(),|(i,_)|i)}
    pub fn place(&mut self,byte:usize,extend:bool)->bool{
        if byte>self.text.len()||!boundary(&self.text,byte){return false;}
        self.preedit=None;self.cursor=byte;if !extend{self.anchor=byte;}true
    }
    fn place_near(&mut self,byte:usize,extend:bool)->bool{
        self.place(nearest_boundary(&self.text,byte.min(self.text.len())),extend)
    }
    fn replace(&mut self,text:&str)->bool{
        if text.len()>MAX_BYTES||text.chars().any(char::is_control)||text.graphemes(true).count()>self.max_chars{return false;}
        if self.text!=text{self.text.clear();self.text.push_str(text);}
        self.place(self.text.len(),false)
    }
    /// Return a complete-grapheme prefix that fits the final committed text.
    /// The two extra candidate clusters allow merging at the insertion edges.
    fn fitting(&self,input:&str)->Option<String>{
        if input.len()>MAX_INPUT{return None;}
        let sel=self.selection();
        let prefix=&self.text[..sel.start];let suffix=&self.text[sel.end..];
        let room=self.max_chars.saturating_sub(prefix.graphemes(true).count()+suffix.graphemes(true).count());
        let bytes=MAX_BYTES.saturating_sub(prefix.len()+suffix.len());
        let filtered=input.chars().filter(|c|!c.is_control()).collect::<String>();
        let mut end=0;
        for g in filtered.graphemes(true).take(room.saturating_add(2)){
            if end+g.len()>bytes{break;}end+=g.len();
        }
        let mut result=String::with_capacity(prefix.len()+end+suffix.len());
        // Usually one pass; at most three candidate sizes before falling
        // back to the conservative room-limited prefix.
        for _ in 0..3{
            result.clear();result.push_str(prefix);result.push_str(&filtered[..end]);result.push_str(suffix);
            if result.graphemes(true).count()<=self.max_chars{return Some(filtered[..end].to_owned());}
            end=filtered[..end].grapheme_indices(true).last().map_or(0,|(i,_)|i);
        }
        end=filtered[..end].graphemes(true).take(room).map(str::len).sum();
        result.clear();result.push_str(prefix);result.push_str(&filtered[..end]);result.push_str(suffix);
        (result.graphemes(true).count()<=self.max_chars).then(||filtered[..end].to_owned())
    }
    fn insert(&mut self,input:&str)->bool{
        self.preedit=None;
        let selection=self.selection();
        let Some(incoming)=self.fitting(input)else{return false;};
        if incoming.is_empty(){return false;}
        let changed=&self.text[selection.clone()]!=incoming.as_str();
        let end=selection.start+incoming.len();
        if changed{self.text.replace_range(selection,&incoming);}
        self.place(next_boundary(&self.text,end),false);changed
    }
    fn begin(&mut self){self.preedit=Some(String::new());}
    fn update(&mut self,value:&str)->bool{
        let Some(value)=self.fitting(value)else{return false;};
        self.preedit=Some(value);true
    }
    fn cancel(&mut self)->bool{self.preedit.take().is_some()}
    fn commit(&mut self,value:&str)->bool{
        if !self.cancel(){return false;}
        self.insert(value)
    }
    fn command(&mut self,command:EditCommand)->bool{
        self.cancel();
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
            EditCommand::Backspace|EditCommand::Delete|EditCommand::Cut=>{
                let range=if !selected.is_empty(){selected}else if command==EditCommand::Cut{return false;}else if command==EditCommand::Backspace{self.prev()..self.cursor}else{self.cursor..self.next()};
                if range.is_empty(){return false;}
                let start=range.start;self.text.replace_range(range,"");
                self.place(next_boundary(&self.text,start),false);true
            }
        }
    }
}
impl Runtime{
    pub fn text(&self,id:WidgetId)->Option<&str>{Some(self.widget(id)?.edit.as_ref()?.text())}
    pub fn set_text(&mut self,id:WidgetId,value:&str)->bool{
        self.layout.widgets.get_mut(id.0).and_then(|w|w.edit.as_mut()).is_some_and(|e|e.replace(value))
    }
    fn focused_edit(&mut self)->Option<(WidgetId,&mut TextEdit)>{
        let id=self.focus?;if !self.accepts(id){return None;}
        Some((id,self.layout.widgets.get_mut(id.0)?.edit.as_mut()?))
    }
    pub fn place_caret(&mut self,id:WidgetId,byte:usize,extend:bool)->bool{
        self.focused_edit().is_some_and(|(focused,e)|focused==id&&e.place(byte,extend))
    }
    pub fn place_caret_near(&mut self,id:WidgetId,byte:usize,extend:bool)->bool{
        self.focused_edit().is_some_and(|(focused,e)|focused==id&&e.place_near(byte,extend))
    }
    pub fn insert_text(&mut self,input:&str)->Option<Action>{
        let (id,edit)=self.focused_edit()?;
        edit.insert(input).then_some(Action::TextChanged(id))
    }
    pub fn edit_command(&mut self,input:EditCommand)->Option<Action>{
        let (id,edit)=self.focused_edit()?;
        edit.command(input).then_some(Action::TextChanged(id))
    }
    pub fn selected_text(&self)->Option<&str>{
        let id=self.focus?;if !self.accepts(id){return None;}Some(self.widget(id)?.edit.as_ref()?.selected_text())
    }
    pub fn composition_start(&mut self)->bool{
        self.focused_edit().is_some_and(|(_,edit)|{edit.begin();true})
    }
    pub fn composition_update(&mut self,value:&str)->bool{
        self.focused_edit().is_some_and(|(_,edit)|edit.update(value))
    }
    pub fn composition_end(&mut self,value:&str)->Option<Action>{
        let (id,edit)=self.focused_edit()?;
        edit.commit(value).then_some(Action::TextChanged(id))
    }
    pub fn cancel_composition(&mut self)->bool{
        let Some(id)=self.focus else{return false;};
        self.layout.widgets.get_mut(id.0).and_then(|w|w.edit.as_mut()).is_some_and(TextEdit::cancel)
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
    #[test]fn focus_loss_discards_preedit_without_event(){
        let (mut r,id)=runtime();
        assert!(r.composition_start());assert!(r.composition_update("新"));
        r.clear_focus();assert_eq!(r.text(id),Some("Aя猫"));
        assert!(!r.widget(id).unwrap().edit.as_ref().unwrap().composing());
        assert_eq!(r.composition_end("新"),None);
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

#[cfg(test)]
mod grapheme_tests{
    use super::*;
    #[test]fn emoji_and_combining_sequences_are_single_units(){
        let mut e=TextEdit::new("e\u{301}👩‍💻",2).unwrap();
        assert!(!e.place(1,false));
        assert!(e.command(EditCommand::Backspace));assert_eq!(e.text(),"e\u{301}");
        assert!(e.command(EditCommand::Backspace));assert_eq!(e.text(),"");
    }
    #[test]fn combining_insert_can_merge_at_limit(){
        let mut e=TextEdit::new("e",1).unwrap();
        assert!(e.insert("\u{301}"));assert_eq!(e.text(),"e\u{301}");
        assert!(!e.insert("x"));assert!(boundary(e.text(),e.cursor()));
    }
    #[test]fn composition_is_preview_until_commit(){
        let mut e=TextEdit::new("old",4).unwrap();e.command(EditCommand::SelectAll);e.begin();
        assert!(e.update("新"));assert_eq!(e.text(),"old");assert_eq!(e.display().as_ref(),"新");
        assert!(e.commit("新"));assert_eq!(e.text(),"新");assert!(!e.composing());
        assert!(!e.commit("重复"));
    }
}
