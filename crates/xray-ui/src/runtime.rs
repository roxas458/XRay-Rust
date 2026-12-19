//! Renderer-neutral XML widget runtime for independently authored layouts.
//! No asset names, game-specific screen logic, Lua execution or engine globals.
use crate::{core::intersect,retail::Rect};
use roxmltree::{Document,Node};
use std::collections::BTreeMap;
#[cfg(feature="gui")]
pub mod egui_adapter;
#[cfg(feature="gui")]
pub mod surface;
#[cfg(feature="gui")]
pub mod paint_batch;
#[cfg(feature="native-gpu")]
pub mod native_gpu;
mod choices;
pub use choices::ChoiceRow;
pub mod bindings;
pub mod assets;
mod animation;
pub use animation::{Visual,Easing};
mod text_edit;
pub use text_edit::{TextEdit,EditCommand};
pub mod diagnostics;

const MAX_XML_BYTES:usize=1024*1024;
const MAX_WIDGETS:usize=4096;
const MAX_DEPTH:usize=64;
const MAX_CHOICES:usize=4096;
const MAX_CHOICE_BYTES:usize=256*1024;

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Hash)]
pub struct WidgetId(usize);
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Kind{
    Panel,Label,Button,Checkbox,Slider{min:f32,max:f32,step:f32},Progress,
    List{row_height:f32},Tabs,Scroll{content_height:f32},Image,TextField{max_chars:usize},
}
impl Kind{
    fn interactive(self)->bool{matches!(self,Self::Button|Self::Checkbox|Self::Slider{..}|Self::List{..}|Self::Tabs|Self::TextField{..})}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Value{None,Checked(bool),Number(f32),Index(Option<usize>)}
#[derive(Clone,Debug)]
pub struct Widget{
    pub id:WidgetId,pub name:String,pub parent:Option<WidgetId>,
    pub rect:Rect,pub kind:Kind,pub caption:String,pub clip_children:bool,
    pub visible:bool,pub enabled:bool,pub value:Value,
    pub items:Vec<String>,pub sprite:Option<String>,pub font:Option<String>,pub font_size:Option<f32>,
    pub keys:Option<Vec<u64>>,pub edit:Option<TextEdit>,
    visual:Visual,scroll:f32,subtree_end:usize,
}
#[derive(Clone,Debug)]
pub struct Layout{
    size:[f32;2],widgets:Vec<Widget>,ids:BTreeMap<String,WidgetId>,
}
fn number(n:Node<'_,'_>,name:&str,default:Option<f32>)->Result<f32,String>{
    match n.attribute(name){
        Some(s)=>s.parse::<f32>().ok().filter(|v|v.is_finite()&&v.abs()<=16384.)
            .ok_or_else(||format!("invalid {name}")),
        None=>default.ok_or_else(||format!("missing {name}")),
    }
}
fn flag(n:Node<'_,'_>,name:&str,default:bool)->Result<bool,String>{
    match n.attribute(name){
        None=>Ok(default),Some("true"|"1")=>Ok(true),Some("false"|"0")=>Ok(false),
        _=>Err(format!("invalid {name}")),
    }
}
impl Layout{
    /// Child coordinates are relative to their parent. Declaration order is
    /// painting order (last widget is topmost). Only panels may own children.
    pub fn parse(xml:&str)->Result<Self,String>{
        if xml.len()>MAX_XML_BYTES{return Err("UI XML byte limit".into());}
        let doc=Document::parse(xml).map_err(|e|e.to_string())?;
        let root=doc.root_element();
        if !root.has_tag_name("ui"){return Err("expected ui root".into());}
        let size=[number(root,"width",None)?,number(root,"height",None)?];
        if size.iter().any(|v|*v<=0.){return Err("invalid UI dimensions".into());}
        let mut l=Self{size,widgets:Vec::new(),ids:BTreeMap::new()};
        for child in root.children().filter(Node::is_element){l.add(child,None,1)?;}
        if l.widgets.iter().map(|w|w.items.len()).sum::<usize>()>16384{return Err("layout choice limit".into());}
        Ok(l)
    }
    fn add(&mut self,n:Node<'_,'_>,parent:Option<WidgetId>,depth:usize)->Result<(),String>{
        if depth>MAX_DEPTH||self.widgets.len()>=MAX_WIDGETS{return Err("UI tree limit".into());}
        let name=n.attribute("id").filter(|s|!s.trim().is_empty()&&s.len()<=128)
            .ok_or("missing or invalid widget id")?.to_owned();
        if self.ids.contains_key(&name){return Err(format!("duplicate widget id {name}"));}
        let rect=Rect{x:number(n,"x",Some(0.))?,y:number(n,"y",Some(0.))?,
            w:number(n,"width",None)?,h:number(n,"height",None)?};
        if !rect.valid(){return Err(format!("invalid rectangle for {name}"));}
        let (kind,value)=match n.tag_name().name(){
            "panel"=>(Kind::Panel,Value::None),
            "label"=>(Kind::Label,Value::None),
            "button"=>(Kind::Button,Value::None),
            "image"=>(Kind::Image,Value::None),
            "text_field"=>{
                let max_chars=n.attribute("max_chars").unwrap_or("256").parse::<usize>().map_err(|_|"invalid text limit")?;
                if !(1..=4096).contains(&max_chars){return Err("invalid text limit".into());}
                (Kind::TextField{max_chars},Value::None)
            },
            "list"=>{
                let row_height=number(n,"row_height",Some(24.))?;
                if row_height<=0.{return Err("invalid row height".into());}
                (Kind::List{row_height},Value::Index(None))
            }
            "tabs"=>(Kind::Tabs,Value::Index(None)),
            "scroll"=>{
                let content_height=number(n,"content_height",None)?;
                if content_height<rect.h{return Err("scroll content smaller than viewport".into());}
                (Kind::Scroll{content_height},Value::None)
            },
            "checkbox"=>(Kind::Checkbox,Value::Checked(flag(n,"checked",false)?)),
            "progress"=>(Kind::Progress,Value::Number(number(n,"value",Some(0.))?.clamp(0.,1.))),
            "slider"=>{
                let min=number(n,"min",Some(0.))?;
                let max=number(n,"max",Some(1.))?;
                let step=number(n,"step",Some((max-min)/100.))?;
                if min>=max||step<=0.||step>max-min{return Err("invalid slider range".into());}
                let value=quantize(number(n,"value",Some(min))?,min,max,step);
                (Kind::Slider{min,max,step},Value::Number(value))
            }
            tag=>return Err(format!("unknown widget {tag}")),
        };
        let container=matches!(kind,Kind::Panel|Kind::Scroll{..});
        let choice=matches!(kind,Kind::List{..}|Kind::Tabs);
        let mut items=Vec::new();
        if choice{
            for c in n.children().filter(Node::is_element){
                if !c.has_tag_name("item")||c.children().any(|v|v.is_element()){return Err("expected choice item".into());}
                items.push(c.attribute("text").unwrap_or("").to_owned());
                if items.len()>MAX_CHOICES{return Err("choice item limit".into());}
            }
            if !choices::valid_items(kind,&items){return Err("invalid choice items".into());}
        }else if !container&&n.children().any(|c|c.is_element()){
            return Err("only a container may contain widgets".into());
        }
        let value=if matches!(kind,Kind::Tabs)&&!items.is_empty(){Value::Index(Some(0))}else{value};
        let sprite=n.attribute("sprite").filter(|s|!s.is_empty()&&s.len()<=128).map(str::to_owned);
        if matches!(kind,Kind::Image)&&sprite.is_none(){return Err("image requires sprite id".into());}
        let font_size=if n.attribute("font_size").is_some(){
            let size=number(n,"font_size",None)?;
            if !(1.0..=256.0).contains(&size){return Err("invalid font size".into());}Some(size)
        }else{None};
        let edit=if let Kind::TextField{max_chars}=kind{
            Some(TextEdit::new(n.attribute("value").unwrap_or(""),max_chars)?)
        }else{None};
        let id=WidgetId(self.widgets.len());
        self.ids.insert(name.clone(),id);
        self.widgets.push(Widget{id,name,parent,rect,kind,
            caption:n.attribute("text").unwrap_or("").to_owned(),
            clip_children:matches!(kind,Kind::Scroll{..})||flag(n,"clip",true)?,visible:flag(n,"visible",true)?,
            enabled:flag(n,"enabled",true)?,value,items,sprite,
            font:n.attribute("font").filter(|s|!s.is_empty()&&s.len()<=128).map(str::to_owned),
            font_size,keys:None,edit,visual:Visual::default(),scroll:0.,subtree_end:id.0+1});
        if container{
            for child in n.children().filter(Node::is_element){self.add(child,Some(id),depth+1)?;}
        }
        self.widgets[id.0].subtree_end=self.widgets.len();
        Ok(())
    }
    pub fn id(&self,name:&str)->Option<WidgetId>{self.ids.get(name).copied()}
    pub fn widgets(&self)->&[Widget]{&self.widgets}
}
fn quantize(v:f32,min:f32,max:f32,step:f32)->f32{
    let v=v.clamp(min,max);
    if v==min||v==max{return v;}
    // Work in f64 so very small valid steps cannot overflow the quotient.
    ((min as f64+(((v as f64-min as f64)/step as f64).round()*step as f64)) as f32).clamp(min,max)
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ScaleMode{Fit,Stretch}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Geometry{pub rect:Rect,pub clip:Rect,pub enabled:bool}
#[derive(Clone,Debug)]
pub struct DrawWidget<'a>{
    pub widget:&'a Widget,pub geometry:Geometry,pub focused:bool,pub pressed:bool,pub opacity:f32,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Input{
    Move([f32;2]),Press([f32;2]),Release([f32;2]),Cancel,
    FocusNext{reverse:bool},Activate,Nudge{increase:bool},Endpoint{maximum:bool},
    Scroll{position:[f32;2],delta:f32},
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Action{Activated(WidgetId),Changed(WidgetId,Value),TextChanged(WidgetId)}

/// Owns instance state and cached screen geometry. An application translates
/// input into Input and consumes typed actions; XML never executes commands.
pub struct Runtime{
    layout:Layout,viewport:Rect,scale:ScaleMode,geometry:Vec<Option<Geometry>>,
    focus:Option<WidgetId>,capture:Option<WidgetId>,modal:Option<WidgetId>,
    pressed_choice:Option<(WidgetId,usize)>,
    pointer:Option<[f32;2]>,revision:u64,
    origins:Vec<[f32;2]>,child_clips:Vec<Option<Rect>>,enabled:Vec<bool>,
    opacity:Vec<f32>,animations:BTreeMap<WidgetId,animation::Track>,
}
impl Runtime{
    pub fn new(layout:Layout,viewport:Rect,scale:ScaleMode)->Self{
        let mut r=Self{layout,viewport,scale,geometry:Vec::new(),focus:None,capture:None,modal:None,pressed_choice:None,
            pointer:None,revision:0,origins:Vec::new(),child_clips:Vec::new(),enabled:Vec::new(),opacity:Vec::new(),animations:BTreeMap::new()};
        r.reflow();r
    }
    pub fn id(&self,name:&str)->Option<WidgetId>{self.layout.id(name)}
    pub fn widget(&self,id:WidgetId)->Option<&Widget>{self.layout.widgets.get(id.0)}
    pub fn focus(&self)->Option<WidgetId>{self.focus}
    pub fn pointer(&self)->Option<[f32;2]>{self.pointer}
    pub fn clear_focus(&mut self){self.cancel_composition();self.focus=None;self.cancel_capture();}
    fn set_focus(&mut self,next:Option<WidgetId>){if self.focus!=next{self.cancel_composition();self.focus=next;}}
    fn cancel_capture(&mut self){self.capture=None;self.pressed_choice=None;}
    pub fn geometry_revision(&self)->u64{self.revision}
    pub fn set_visibility(&mut self,values:&[(WidgetId,bool)])->bool{
        if values.iter().any(|(id,_)|self.widget(*id).is_none()){return false;}
        let mut changed=false;
        for &(id,value) in values{
            let w=&mut self.layout.widgets[id.0];
            changed|=w.visible!=value;w.visible=value;
        }
        if changed{self.reflow();}
        true
    }
    pub fn captured(&self)->Option<WidgetId>{self.capture}
    pub fn modal(&self)->Option<WidgetId>{self.modal}
    pub fn geometry(&self,id:WidgetId)->Option<Geometry>{self.geometry.get(id.0).copied().flatten()}
    pub fn resize(&mut self,viewport:Rect,scale:ScaleMode){
        if viewport!=self.viewport||scale!=self.scale{
            self.viewport=viewport;self.scale=scale;self.cancel_capture();self.reflow();
        }
    }
    pub fn set_visible(&mut self,id:WidgetId,value:bool)->bool{
        let Some(w)=self.layout.widgets.get_mut(id.0)else{return false;};
        if w.visible!=value{w.visible=value;self.reflow();}true
    }
    pub fn set_enabled(&mut self,id:WidgetId,value:bool)->bool{
        let Some(w)=self.layout.widgets.get_mut(id.0)else{return false;};
        if w.enabled!=value{w.enabled=value;self.reflow();}true
    }
    pub fn set_modal(&mut self,id:Option<WidgetId>)->bool{
        if id.is_some_and(|id|self.effective_opacity(id)<=0.001||!self.geometry(id).is_some_and(|g|g.enabled)||!self.widget(id).is_some_and(|w|w.kind==Kind::Panel)){return false;}
        if id!=self.modal{self.modal=id;self.clear_focus();}
        true
    }
    /// Programmatic updates do not emit user actions.
    pub fn set_value(&mut self,id:WidgetId,value:Value)->bool{
        let Some(w)=self.layout.widgets.get_mut(id.0)else{return false;};
        let value=match (w.kind,value){
            (Kind::Checkbox,Value::Checked(v))=>Value::Checked(v),
            (Kind::Slider{min,max,step},Value::Number(v)) if v.is_finite()=>Value::Number(quantize(v,min,max,step)),
            (Kind::Progress,Value::Number(v)) if v.is_finite()=>Value::Number(v.clamp(0.,1.)),
            (Kind::List{..}|Kind::Tabs,Value::Index(v)) if v.is_none_or(|i|i<w.items.len())=>Value::Index(v),
            _=>return false,
        };
        w.value=value;
        if matches!(value,Value::Index(Some(_))){self.ensure_choice_visible(id);}
        true
    }
    pub fn set_caption(&mut self,id:WidgetId,caption:&str)->bool{
        if caption.len()>16384{return false;}
        let Some(w)=self.layout.widgets.get_mut(id.0)else{return false;};
        if w.caption!=caption{w.caption.clear();w.caption.push_str(caption);}true
    }
    fn reflow(&mut self){
        self.revision=self.revision.wrapping_add(1);
        self.refresh_opacity();
        let count=self.layout.widgets.len();
        self.geometry.resize(count,None);self.geometry.fill(None);
        // Keep the inherited clip independent from the visible rectangle.
        // A non-clipping panel can have visible children outside its bounds.
        self.origins.resize(count,[0.,0.]);self.origins.fill([0.,0.]);
        self.child_clips.resize(count,None);self.child_clips.fill(None);
        self.enabled.resize(count,false);self.enabled.fill(false);
        let [w,h]=self.layout.size;
        let root=self.viewport;
        let Some(root)=intersect(root,root)else{self.clear_focus();return;};
        let (mut sx,mut sy)=(root.w/w,root.h/h);
        if self.scale==ScaleMode::Fit{sx=sx.min(sy);sy=sx;}
        let canvas=Rect{x:root.x+(root.w-w*sx)*0.5,y:root.y+(root.h-h*sy)*0.5,w:w*sx,h:h*sy};
        let Some(canvas)=intersect(root,canvas)else{self.clear_focus();return;};
        for widget in &self.layout.widgets{
            let i=widget.id.0;
            let (origin,inherited,parent_enabled)=widget.parent.map_or(([canvas.x,canvas.y],Some(canvas),true),|p|
                (self.origins[p.0],self.child_clips[p.0],self.enabled[p.0]));
            let rect=Rect{x:origin[0]+(widget.rect.x+widget.visual.offset[0])*sx,y:origin[1]+(widget.rect.y+widget.visual.offset[1])*sy,w:widget.rect.w*sx,h:widget.rect.h*sy};
            self.origins[i]=[rect.x,rect.y-if matches!(widget.kind,Kind::Scroll{..}){widget.scroll*sy}else{0.}];
            self.enabled[i]=widget.enabled&&parent_enabled;
            if !widget.visible{continue;}
            let Some(inherited)=inherited else{continue;};
            if let Some(clip)=intersect(inherited,rect){
                self.geometry[i]=Some(Geometry{rect,clip,enabled:self.enabled[i]});
            }
            self.child_clips[i]=if widget.clip_children{intersect(inherited,rect)}else{Some(inherited)};
        }
        // A hidden modal must not trap input; a disabled/clipped capture cannot fire.
        self.validate_interaction();
    }
    fn in_modal(&self,id:WidgetId)->bool{
        let Some(modal)=self.modal else{return true;};
        self.widget(modal).is_some_and(|w|id.0>=modal.0&&id.0<w.subtree_end)
    }
    fn accepts(&self,id:WidgetId)->bool{
        self.in_modal(id)&&self.effective_opacity(id)>0.001&&self.widget(id).is_some_and(|w|w.kind.interactive())&&
            self.geometry(id).is_some_and(|g|g.enabled)
    }
    pub fn draw(&self)->impl Iterator<Item=DrawWidget<'_>>{
        // Draw non-modal content first, then the modal subtree above it.
        let passes=if self.modal.is_some(){2}else{1};
        (0..passes).flat_map(move |pass|{
            let modal_pass=pass==1;
            self.layout.widgets.iter().filter_map(move |widget|{
                if (self.modal.is_some()&&self.in_modal(widget.id))!=modal_pass{return None;}
                let mut geometry=self.geometry(widget.id)?;
                let opacity=self.effective_opacity(widget.id);
                if opacity<=0.001{return None;}
                geometry.enabled &= self.in_modal(widget.id);
                Some(DrawWidget{widget,geometry,focused:self.focus==Some(widget.id),pressed:self.capture==Some(widget.id),opacity})
            })
        })
    }
    pub fn hit(&self,p:[f32;2])->Option<WidgetId>{
        if !p.iter().all(|v|v.is_finite()){return None;}
        for widget in self.layout.widgets.iter().rev(){
            if !self.in_modal(widget.id)||self.effective_opacity(widget.id)<=0.001||!widget.kind.interactive(){continue;}
            if self.geometry(widget.id).is_some_and(|g|contains(g.clip,p)){
                return self.accepts(widget.id).then_some(widget.id);
            }
        }
        None
    }
    fn advance_focus(&mut self,reverse:bool){
        let len=self.layout.widgets.len();
        if len==0{self.set_focus(None);return;}
        let start=self.focus.map(|id|id.0);
        let next=(0..len).map(|step|{
            let i=if reverse{start.map_or(len-1-step,|i|(i+len-1-step)%len)}
                else{start.map_or(step,|i|(i+1+step)%len)};
            WidgetId(i)
        }).find(|id|self.accepts(*id));
        self.set_focus(next);
    }
    fn change(&mut self,id:WidgetId,value:Value)->Option<Action>{
        let old=self.widget(id)?.value;
        if !self.set_value(id,value){return None;}
        let value=self.widget(id)?.value;
        (old!=value).then_some(Action::Changed(id,value))
    }
    fn activate(&mut self,id:WidgetId)->Option<Action>{
        if !self.accepts(id){return None;}
        match (self.widget(id)?.kind,self.widget(id)?.value){
            (Kind::Button,_)=>Some(Action::Activated(id)),
            (Kind::Checkbox,Value::Checked(v))=>self.change(id,Value::Checked(!v)),
            (Kind::Tabs|Kind::List{..},Value::Index(None)) if !self.widget(id)?.items.is_empty()=>self.change(id,Value::Index(Some(0))),
            _=>None,
        }
    }
    fn slide(&mut self,id:WidgetId,p:[f32;2])->Option<Action>{
        if !p.iter().all(|v|v.is_finite())||!self.accepts(id){return None;}
        let Kind::Slider{min,max,..}=self.widget(id)?.kind else{return None;};
        let r=self.geometry(id)?.rect;
        let t=((p[0]-r.x)/r.w).clamp(0.,1.);
        self.change(id,Value::Number(min+(max-min)*t))
    }
    /// A release only activates the captured button/checkbox if the pointer
    /// is still over that same control. Sliders keep capture outside bounds.
    pub fn input(&mut self,input:Input)->Option<Action>{
        match input{
            Input::Cancel=>{self.cancel_capture();self.pointer=None;None}
            Input::FocusNext{reverse}=>{self.cancel_capture();self.advance_focus(reverse);None}
            Input::Press(p)=>{
                self.pointer=Some(p);self.cancel_composition();self.capture=self.hit(p);self.set_focus(self.capture);
                self.pressed_choice=self.capture.and_then(|id|self.choice_at(id,p).map(|row|(id,row)));
                self.slide(self.capture?,p)
            }
            Input::Move(p)=>{self.pointer=Some(p);self.slide(self.capture?,p)},
            Input::Release(p)=>{
                self.pointer=Some(p);
                let pressed_choice=self.pressed_choice.take();
                let id=self.capture.take()?;
                if matches!(self.widget(id)?.kind,Kind::Slider{..}){self.slide(id,p)}
                else if self.hit(p)==Some(id){
                    if matches!(self.widget(id)?.kind,Kind::List{..}|Kind::Tabs){
                        let index=self.choice_at(id,p)?;
                        if pressed_choice!=Some((id,index)){return None;}
                        self.change(id,Value::Index(Some(index)))
                    }else{self.activate(id)}
                }else{None}
            }
            Input::Activate=>self.activate(self.focus?),
            Input::Scroll{position,delta}=>{self.scroll_at(position,delta);None}
            Input::Nudge{increase}=>{
                let id=self.focus?;
                if !self.accepts(id){return None;}
                if matches!(self.widget(id)?.kind,Kind::List{..}|Kind::Tabs){return self.choice_step(id,increase);}
                let Kind::Slider{step,..}=self.widget(id)?.kind else{return None;};
                let Value::Number(v)=self.widget(id)?.value else{return None;};
                self.change(id,Value::Number(if increase{v+step}else{v-step}))
            }
            Input::Endpoint{maximum}=>{
                let id=self.focus?;
                if !self.accepts(id){return None;}
                if matches!(self.widget(id)?.kind,Kind::List{..}|Kind::Tabs){return self.choice_endpoint(id,maximum);}
                let Kind::Slider{min,max,..}=self.widget(id)?.kind else{return None;};
                self.change(id,Value::Number(if maximum{max}else{min}))
            }
        }
    }
}
fn contains(r:Rect,p:[f32;2])->bool{
    p[0]>=r.x&&p[0]<r.x+r.w&&p[1]>=r.y&&p[1]<r.y+r.h
}

#[cfg(test)]
mod tests{
    use super::*;
    fn rect(x:f32,y:f32,w:f32,h:f32)->Rect{Rect{x,y,w,h}}
    fn runtime(xml:&str)->Runtime{Runtime::new(Layout::parse(xml).unwrap(),rect(0.,0.,100.,100.),ScaleMode::Fit)}
    const SIMPLE:&str=r#"<ui width="100" height="100">
        <panel id="box" x="10" y="10" width="70" height="60">
            <button id="a" x="5" y="5" width="30" height="15" text="Apply"/>
            <checkbox id="b" x="5" y="25" width="30" height="15"/>
            <slider id="s" x="5" y="45" width="50" height="10" min="0" max="10" step="2"/>
        </panel>
        <panel id="modal" x="0" y="0" width="100" height="100" visible="false">
            <button id="close" x="15" y="15" width="30" height="15"/>
        </panel>
    </ui>"#;
    #[test]fn layout_and_fit(){
        let mut r=runtime(SIMPLE);
        let id=r.id("a").unwrap();
        assert_eq!(r.geometry(id).unwrap().rect,rect(15.,15.,30.,15.));
        r.resize(rect(10.,20.,200.,100.),ScaleMode::Fit);
        assert_eq!(r.geometry(id).unwrap().rect,rect(75.,35.,30.,15.));
        r.resize(rect(10.,20.,200.,100.),ScaleMode::Stretch);
        assert_eq!(r.geometry(id).unwrap().rect,rect(40.,35.,60.,15.));
    }
    #[test]fn duplicate_ids_and_invalid_numbers_rejected(){
        assert!(Layout::parse(r#"<ui width="100" height="100"><label id="x" width="10" height="10"/><button id="x" width="10" height="10"/></ui>"#).is_err());
        assert!(Layout::parse(r#"<ui width="NaN" height="100"/>"#).is_err());
        assert!(Layout::parse(r#"<ui width="100" height="100"><slider id="x" width="20" height="20" min="2" max="1"/></ui>"#).is_err());
    }
    #[test]fn depth_limit(){
        let mut xml=String::from(r#"<ui width="100" height="100">"#);
        for i in 0..65{xml.push_str(&format!(r#"<panel id="p{i}" width="10" height="10">"#));}
        xml.push_str(&"</panel>".repeat(65));xml.push_str("</ui>");
        assert!(Layout::parse(&xml).is_err());
    }
    #[test]fn release_does_not_activate_other_widget(){
        let mut r=runtime(SIMPLE);let a=r.id("a").unwrap();let b=r.id("b").unwrap();
        assert_eq!(r.input(Input::Press([16.,16.])),None);
        assert_eq!(r.captured(),Some(a));
        assert_eq!(r.input(Input::Release([16.,36.])),None);
        assert_eq!(r.widget(b).unwrap().value,Value::Checked(false));
        r.input(Input::Press([16.,16.]));
        assert_eq!(r.input(Input::Release([16.,16.])),Some(Action::Activated(a)));
    }
    #[test]fn slider_capture_and_quantization(){
        let mut r=runtime(SIMPLE);let s=r.id("s").unwrap();
        assert_eq!(r.input(Input::Press([40.,56.])),Some(Action::Changed(s,Value::Number(6.))));
        assert_eq!(r.input(Input::Move([90.,0.])),Some(Action::Changed(s,Value::Number(10.))));
        assert_eq!(r.input(Input::Release([-20.,0.])),Some(Action::Changed(s,Value::Number(0.))));
        assert_eq!(r.captured(),None);
        assert!(!r.set_value(s,Value::Number(f32::NAN)));
    }
    #[test]fn tab_order_disabled_parent_and_keyboard(){
        let mut r=runtime(SIMPLE);let a=r.id("a").unwrap();let b=r.id("b").unwrap();
        r.input(Input::FocusNext{reverse:false});assert_eq!(r.focus(),Some(a));
        r.input(Input::FocusNext{reverse:false});assert_eq!(r.focus(),Some(b));
        assert_eq!(r.input(Input::Activate),Some(Action::Changed(b,Value::Checked(true))));
        r.set_enabled(r.id("box").unwrap(),false);
        assert_eq!(r.focus(),None);
        assert_eq!(r.hit([16.,16.]),None);
    }
    #[test]fn modal_restricts_input_and_recovers(){
        let mut r=runtime(SIMPLE);let modal=r.id("modal").unwrap();let close=r.id("close").unwrap();
        assert!(!r.set_modal(Some(modal)));
        r.set_visible(modal,true);assert!(r.set_modal(Some(modal)));
        assert_eq!(r.hit([16.,16.]),Some(close));
        assert_eq!(r.hit([16.,36.]),None);
        r.input(Input::FocusNext{reverse:false});assert_eq!(r.focus(),Some(close));
        let order=r.draw().map(|d|d.widget.id).collect::<Vec<_>>();
        assert_eq!(order.last(),Some(&close));
        r.set_visible(modal,false);assert_eq!(r.modal(),None);
        assert_eq!(r.hit([16.,16.]),r.id("a"));
    }
    #[test]fn captured_button_cannot_fire_after_hide(){
        let mut r=runtime(SIMPLE);
        r.input(Input::Press([16.,16.]));
        r.set_visible(r.id("box").unwrap(),false);
        assert_eq!(r.captured(),None);assert_eq!(r.input(Input::Release([16.,16.])),None);
    }
    #[test]fn clipping_and_nonclipping_panels(){
        let xml=r#"<ui width="100" height="100"><panel id="p" x="10" y="10" width="20" height="20" clip="true"><button id="b" x="10" y="10" width="30" height="30"/></panel></ui>"#;
        let r=runtime(xml);let b=r.id("b").unwrap();
        assert_eq!(r.geometry(b).unwrap().clip,rect(20.,20.,10.,10.));
        assert_eq!(r.hit([35.,35.]),None);
        let r=runtime(&xml.replace("clip=\"true\"","clip=\"false\""));
        assert_eq!(r.hit([35.,35.]),r.id("b"));
    }
    #[test]fn disabled_top_control_blocks_underlying_hit(){
        let r=runtime(r#"<ui width="100" height="100"><button id="back" width="40" height="40"/><button id="front" width="40" height="40" enabled="false"/></ui>"#);
        assert_eq!(r.hit([10.,10.]),None);
    }
    #[test]fn programmatic_updates_are_typed(){
        let mut r=runtime(SIMPLE);let b=r.id("b").unwrap();let s=r.id("s").unwrap();
        assert!(!r.set_value(b,Value::Number(1.)));
        assert!(r.set_value(s,Value::Number(3.)));
        assert_eq!(r.widget(s).unwrap().value,Value::Number(4.));
        assert!(r.set_caption(b,"Display"));assert_eq!(r.widget(b).unwrap().caption,"Display");
    }
}
