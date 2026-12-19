//! Read-only layout and atlas interpretation for original UI assets.
use std::collections::{BTreeMap,BTreeSet};
use roxmltree::{Document,Node};
mod tree;

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Rect{pub x:f32,pub y:f32,pub w:f32,pub h:f32}
impl Rect{
    pub fn valid(self)->bool{[self.x,self.y,self.w,self.h].into_iter().all(|v|v.is_finite()&&v.abs()<=16384.)&&self.w>0.&&self.h>0.}
}
#[derive(Clone,Debug)]
pub struct Sprite{pub texture:String,pub rect:Option<Rect>}
#[derive(Clone,Debug)]
pub struct Picture{pub name:String,pub rect:Rect,pub reference:String,pub crop:Option<Rect>,pub animation:Option<Animation>,pub node:usize,pub opacity:u8}
#[derive(Clone,Debug)]
pub struct MenuEntry{pub name:String,pub caption:String}
#[derive(Clone,Debug,Default)]
pub struct MenuStyle{pub height:Option<f32>,pub font:Option<String>,pub color:Option<[u8;4]>,pub font_height:Option<f32>,pub spacing:Option<f32>}
#[derive(Clone,Debug)]
pub struct Layout{
    pub source:String,pub nodes:Vec<Widget>,pub pictures:Vec<Picture>,pub anchors:BTreeMap<String,Rect>,
    pub equipment:BTreeMap<u16,Rect>,pub grids:BTreeMap<String,GridSpec>,pub states:BTreeMap<String,BTreeMap<String,String>>,pub text_styles:BTreeMap<String,crate::retail_draw::TextStyle>,pub text_colors:BTreeMap<String,BTreeMap<String,[u8;4]>>,pub font:Option<String>,pub menu:Rect,pub selector_offset:Option<f32>,pub row_height:f32,pub row_gap:f32,pub pages:BTreeMap<String,Vec<MenuEntry>>,pub page_styles:BTreeMap<String,MenuStyle>,
}
#[derive(Default)]
pub struct Catalog{pub layouts:BTreeMap<String,Layout>,pub sprites:BTreeMap<String,Sprite>,pub menu_font:Option<BitmapFont>,pub map:Option<MapImage>,pub global_map:Option<String>,pub menu_sounds:Vec<String>,pub action_sounds:BTreeMap<String,String>,pub click_sound:Option<String>,pub sequences:BTreeMap<String,Sequence>,pub fonts:BTreeMap<String,BitmapFont>}
fn attr(n:Node<'_, '_>,key:&str)->Option<f32>{n.attribute(key)?.parse::<f32>().ok().filter(|v|v.is_finite())}
fn xml_color(n:Node<'_, '_>)->Option<[u8;4]>{
    if !["r","g","b","a"].iter().any(|key|n.attribute(*key).is_some()){return None;}
    Some(["r","g","b","a"].map(|key|attr(n,key).unwrap_or(255.).clamp(0.,255.) as u8))
}
fn position(n:Node<'_, '_>)->[f32;2]{
    [attr(n,"x").or_else(||attr(n,"left")).unwrap_or(0.),
     attr(n,"y").or_else(||attr(n,"top")).unwrap_or(0.)]
}
fn rectangle(n:Node<'_, '_>)->Option<Rect>{
    let [x,y]=position(n);
    let r=Rect{x,y,w:attr(n,"width").or_else(||attr(n,"w")).or_else(||attr(n,"right").map(|v|v-x))?,
        h:attr(n,"height").or_else(||attr(n,"h")).or_else(||attr(n,"bottom").map(|v|v-y))?};
    r.valid().then_some(r)
}
fn hidden(n:Node<'_, '_>)->bool{
    let off=|v:&str|matches!(v.trim().to_ascii_lowercase().as_str(),"0"|"false"|"no"|"off");
    let on=|v:&str|matches!(v.trim().to_ascii_lowercase().as_str(),"1"|"true"|"yes"|"on");
    n.attribute("visible").is_some_and(off)||n.attribute("shown").is_some_and(off)||n.attribute("hidden").is_some_and(on)
}
fn normalize(s:&str)->String{s.trim().replace('/',"\\").to_ascii_lowercase()}
pub fn texture_path(s:&str)->Option<String>{
    let mut p=normalize(s);
    if p.is_empty()||p.len()>256||p.contains(':')||p.split('\\').any(|s|s==".."||s=="."||s.is_empty()){return None;}
    if p.starts_with("ui_")&&!p.contains('\\'){p=format!("ui\\{p}");}
    if !p.starts_with("textures\\"){p=format!("textures\\{p}");}
    if !p.starts_with("textures\\ui\\")&&!p.starts_with("textures\\fonts\\"){return None;}
    for ext in [".tga",".bmp",".ogm",".png"]{if p.ends_with(ext){p.truncate(p.len()-ext.len());break;}}
    if !p.ends_with(".dds"){p.push_str(".dds");}Some(p)
}
fn wrapped(text:&str)->Result<String,String>{
    if text.len()>8*1024*1024||text.to_ascii_lowercase().contains("<!doctype"){return Err("UI XML exceeds limits or contains DTD".into());}
    let mut text=text.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with("<?xml"){text=text.split_once("?>").ok_or("invalid XML declaration")?.1;}
    let (cleaned,repaired)=strip_legacy_comments(text)?;
    if repaired>0{println!("XRAY_UI_XML_REPAIR: invalid_comments={repaired}");}
    Ok(format!("<xray_ui_root>{cleaned}</xray_ui_root>"))
}
// X-Ray accepts decorative dashes in comments that strict XML rejects.
 // Remove only complete comment tokens. Preserve CDATA and processing instructions.
fn strip_legacy_comments(mut text:&str)->Result<(String,usize),String>{
    let mut out=String::with_capacity(text.len());let mut repaired=0;
    while let Some(at)=text.find('<'){
        out.push_str(&text[..at]);text=&text[at..];
        if let Some(body)=text.strip_prefix("<!--"){
            let end=body.find("-->").ok_or("unclosed UI XML comment")?;
            let comment=&body[..end];
            if comment.contains("--")||comment.ends_with('-'){repaired+=1;}
            // Keep a separator and original line count, not the comment body.
            out.push(' ');out.extend(comment.chars().filter(|&c|c=='\n'));
            text=&body[end+3..];
        }else if text.starts_with("<![CDATA[")||text.starts_with("<?"){
            let (prefix,end)=if text.starts_with("<![CDATA["){(9,"]]>")}else{(2,"?>")};
            let stop=text[prefix..].find(end).ok_or("unclosed UI XML token")?+prefix+end.len();
            out.push_str(&text[..stop]);text=&text[stop..];
        }else{
            out.push('<');text=&text[1..];
        }
    }
    out.push_str(text);Ok((out,repaired))
}
fn include_path(parent:&str,reference:&str)->Result<String,String>{
    let r=normalize(reference);
    if r.is_empty()||r.contains(':')||r.split('\\').any(|p|p==".."||p=="."||p.is_empty())||!r.ends_with(".xml"){return Err("invalid UI include".into());}
    if r.starts_with("configs\\ui\\"){return Ok(r);}
    if r.starts_with("ui\\"){return Ok(format!("configs\\{r}"));}
    let dir=parent.rsplit_once('\\').ok_or("invalid parent UI path")?.0;
    Ok(format!("{dir}\\{r}"))
}
/// Expand only local UI includes, with cycle/depth/aggregate-byte limits.
pub fn expand(path:&str,read:&mut dyn FnMut(&str)->Result<String,String>)->Result<String,String>{
    fn visit(path:&str,read:&mut dyn FnMut(&str)->Result<String,String>,stack:&mut BTreeSet<String>,budget:&mut usize,depth:usize)->Result<String,String>{
        if depth>16||!stack.insert(path.to_owned()){return Err("recursive UI include".into());}
        let source=read(path)?;
        *budget=budget.checked_add(source.len()).ok_or("UI include overflow")?;
        if *budget>8*1024*1024{return Err("UI include byte budget exceeded".into());}
        // Comments must be removed before include discovery, not afterward.
        let (source,_)=strip_legacy_comments(&source)?;
        let mut out=String::new();
        for line in source.lines(){
            let l=line.trim_start();
            if let Some(rest)=l.strip_prefix("#include"){
                let reference=rest.trim().strip_prefix('"').and_then(|s|s.split_once('"')).map(|(p,_)|p).ok_or("invalid UI include syntax")?;
                let child=include_path(path,reference)?;
                out.push_str(&visit(&child,read,stack,budget,depth+1)?);out.push('\n');
            }else if !l.starts_with("<?xml"){out.push_str(line);out.push('\n');}
        }
        stack.remove(path);Ok(out)
    }
    let mut budget=0;visit(&normalize(path),read,&mut BTreeSet::new(),&mut budget,0)
}
pub fn parse_atlas(text:&str)->Result<BTreeMap<String,Sprite>,String>{
    let wrapped=wrapped(text)?;let doc=Document::parse(&wrapped).map_err(|e|e.to_string())?;
    let mut out=BTreeMap::new();
    for n in doc.descendants().filter(|n|n.has_tag_name("texture")){
        let Some(id)=n.attribute("id").or_else(||n.attribute("name")) else{continue;};
        let Some(rect)=rectangle(n).or_else(||{
            let x=attr(n,"left")?;let y=attr(n,"top")?;
            let r=Rect{x,y,w:attr(n,"right")?-x,h:attr(n,"bottom")?-y};
            r.valid().then_some(r)
        }) else{continue;};
        // Retail descriptors use both <file name="..."> and file_name
        // children. Find the nearest enclosing texture sheet.
        let reference=n.ancestors().skip(1).filter(Node::is_element).find_map(|p|{
            p.children().find(|c|c.has_tag_name("file_name")).and_then(|c|c.text())
                .or_else(||if p.has_tag_name("file"){p.attribute("name").or_else(||p.attribute("file_name")).or_else(||p.attribute("texture"))}else{None})
        });
        let Some(path)=reference.and_then(texture_path) else{continue;};
        if out.len()>=65536{return Err("atlas sprite limit".into());}
        if rect.x<0.||rect.y<0.||id.trim().is_empty(){continue;}
        out.entry(normalize(id)).or_insert(Sprite{texture:path,rect:Some(rect)});
    }
    Ok(out)
}
pub fn parse_color_defs(text:&str)->Result<BTreeMap<String,[u8;4]>,String>{
    let source=wrapped(text)?;let doc=Document::parse(&source).map_err(|e|e.to_string())?;
    Ok(doc.descendants().filter(|n|n.has_tag_name("color")).take(1024).filter_map(|n|Some((n.attribute("name")?.to_owned(),xml_color(n)?))).collect())
}
pub fn parse_layout(source:&str,text:&str)->Result<Layout,String>{parse_layout_with_colors(source,text,&BTreeMap::new())}
pub fn parse_layout_with_colors(source:&str,text:&str,colors:&BTreeMap<String,[u8;4]>)->Result<Layout,String>{
    let color=|n:Node<'_,'_>|xml_color(n).or_else(||n.attribute("color").and_then(|k|colors.get(k)).copied());
    let wrapped=wrapped(text)?;let doc=Document::parse(&wrapped).map_err(|e|e.to_string())?;
    let mut l=Layout{source:source.into(),nodes:vec![],pictures:vec![],anchors:BTreeMap::new(),equipment:BTreeMap::new(),grids:BTreeMap::new(),states:BTreeMap::new(),text_styles:BTreeMap::new(),text_colors:BTreeMap::new(),font:None,menu:Rect{x:40.,y:320.,w:270.,h:380.},selector_offset:None,row_height:25.,row_gap:0.,pages:BTreeMap::new(),page_styles:BTreeMap::new()};
    let button_height=doc.descendants().find(|n|n.has_tag_name("button")&&n.attribute("h").is_some())
        .and_then(|n|attr(n,"h")).filter(|v|(10.0..=100.0).contains(v));
    for n in doc.descendants().filter(|n|n.has_tag_name("y_offset")){
        if n.parent().is_some_and(|p|p.has_tag_name("magnifire")||p.has_tag_name("magnifier")){
            l.selector_offset=n.text().and_then(|s|s.trim().parse::<f32>().ok()).filter(|v|v.is_finite()&&v.abs()<=768.);
            break;
        }
    }
    let mut ids=BTreeMap::new();
    for (count,n) in doc.descendants().filter(Node::is_element).enumerate(){
        if count>=20000{return Err("UI widget limit".into());}
        let tag=n.tag_name().name();
        let parent=n.ancestors().skip(1).find_map(|p|ids.get(&p.id().get()).copied());
        let index=l.nodes.len();
        let local=rectangle(n);
        let [x,y]=position(n);
        let (px,py,visible,opacity)=parent.map(|i:usize|{
            let p=&l.nodes[i];(p.origin[0],p.origin[1],p.visible,p.opacity)
        }).unwrap_or((0.,0.,true,255));
        let visible=visible&&!hidden(n);
        let alpha=attr(n,"a").or_else(||attr(n,"alpha")).unwrap_or(255.).clamp(0.,255.) as u8;
        let opacity=(u16::from(opacity)*u16::from(alpha)/255) as u8;
        let origin=[px+x,py+y];
        let name=n.attribute("name").or_else(||n.attribute("id")).unwrap_or(tag).to_owned();
        l.nodes.push(Widget{name,parent,origin,rect:local,visible,opacity});
        ids.insert(n.id().get(),index);
        if let Some(rect)=rectangle(n){
            // Authored child geometry is relative to its layout parents.
            let r=Rect{x:origin[0],y:origin[1],..rect};
            if !r.valid()||!visible{continue;}
            let name=n.attribute("name").or_else(||n.attribute("id")).unwrap_or(tag).to_owned();
            l.anchors.entry(name.clone()).or_insert(r);
            if let Some(t)=n.children().find(|c|c.has_tag_name("text")||c.has_tag_name("list_font")){
                use crate::retail_draw::{TextStyle,TextAlign};
                let font=t.attribute("font").map(str::to_owned);
                let align=match t.attribute("align"){Some("r"|"right")=>TextAlign::Right,Some("c"|"center")=>TextAlign::Center,_=>TextAlign::Left};
                let style=TextStyle{font,color:color(t),align,caption:t.text().map(str::trim).filter(|v|!v.is_empty()).map(str::to_owned)};
                l.text_styles.entry(name.clone()).or_insert(style);
            }
            if let Some(states)=n.children().find(|c|c.has_tag_name("text_color")){
                for c in states.children().filter(Node::is_element){if let Some(color)=color(c){l.text_colors.entry(name.clone()).or_default().insert(c.tag_name().name().to_owned(),color);}}
            }
            if tag.starts_with("dragdrop_")||n.attribute("cols_num").is_some(){let cols=attr(n,"cols_num").unwrap_or(8.).clamp(1.,16.) as usize;let rows=attr(n,"rows_num").unwrap_or(8.).clamp(1.,64.) as usize;l.grids.entry(name.clone()).or_insert(GridSpec{rect:r,cols,rows,cell:attr(n,"cell_width").zip(attr(n,"cell_height")).filter(|(w,h)|*w>=4.&&*w<=256.&&*h>=4.&&*h<=256.).map(|(w,h)|[w,h])});}
            if let Some(slot)=n.attribute("slot_id").or_else(||n.attribute("slot")).and_then(|v|v.parse::<u16>().ok()){
                l.equipment.entry(slot).or_insert(r);
            }
            if tag=="shniaga_wnd"{l.menu=r;}
            if tag=="buttons_region"{l.menu=r;l.row_gap=attr(n,"vert_interval").unwrap_or(0.).clamp(0.,40.);}
            for t in n.children().filter(|c|c.is_element()&&matches!(c.tag_name().name(),"texture_e"|"texture_d"|"texture_t"|"texture_h")){if let Some(reference)=t.text().or_else(||t.attribute("name")).map(normalize).filter(|v|!v.is_empty()){l.states.entry(name.clone()).or_default().insert(t.tag_name().name().into(),reference);}}
            if let Some(t)=n.children().find(|c|c.has_tag_name("texture")).or_else(||n.children().find(|c|c.has_tag_name("texture_e"))).or_else(||if tag.starts_with("progress_bar"){n.children().find(|c|c.has_tag_name("progress")).and_then(|p|p.children().find(|c|c.has_tag_name("texture")))}else{None}){
                if let Some(reference)=t.text().filter(|s|!s.trim().is_empty()).or_else(||t.attribute("name")).or_else(||t.attribute("id")).map(normalize).filter(|v|!v.is_empty()){
                    if l.pictures.len()<2048&&visible{l.pictures.push(Picture{name,rect:r,reference,crop:rectangle(t).or_else(||{let w=attr(n,"frame_width")?;let h=attr(n,"frame_height")?;let r=Rect{x:0.,y:0.,w,h};r.valid().then_some(r)}),animation:Animation::from_node(n).or_else(||Animation::from_node(t)),node:index,opacity:(u16::from(opacity)*u16::from(attr(t,"a").or_else(||attr(t,"alpha")).unwrap_or(255.).clamp(0.,255.) as u8)/255) as u8});}
                }
            }
        }
        if tag=="button"||tag=="text"||tag.starts_with("menu_"){if let Some(font)=n.attribute("font"){if l.font.is_none(){l.font=Some(font.to_owned());}}}
        if tag=="button"{if let Some(h)=attr(n,"h").filter(|h|*h>=10.&&*h<=100.){l.row_height=h;}}
        if tag=="menu_main"{if let Some(h)=attr(n,"btn_height").filter(|h|*h>=10.&&*h<=100.){l.row_height=h;}}
        if tag.starts_with("menu_"){
            let entries=n.children().filter(|c|c.has_tag_name("btn")).filter_map(|b|{
                Some(MenuEntry{name:b.attribute("name").or_else(||b.attribute("id"))?.to_owned(),caption:b.attribute("caption").or_else(||b.attribute("text")).or_else(||b.children().find(|n|n.has_tag_name("text")).and_then(|n|n.text()))?.to_owned()})
            }).take(40).collect::<Vec<_>>();
            if !entries.is_empty(){l.pages.insert(tag.to_owned(),entries);l.page_styles.insert(tag.to_owned(),MenuStyle{height:button_height.or_else(||attr(n,"btn_height").filter(|h|(10.0..=100.0).contains(h))),font:n.attribute("font").map(str::to_owned),color:color(n),font_height:attr(n,"font_size").or_else(||attr(n,"text_height")).filter(|v|(8.0..=64.).contains(v)),spacing:attr(n,"vert_interval").filter(|v|(0.0..=40.).contains(v))});}
        }
    }
    Ok(l)
}
impl Catalog{
    pub fn sprite(&self,reference:&str,crop:Option<Rect>)->Option<Sprite>{
        let key=normalize(reference);
        self.sprites.get(&key).or_else(||self.sprites.get(&format!("{key}_e"))).cloned().or_else(||Some(Sprite{texture:texture_path(reference)?,rect:crop}))
    }
    pub fn textures(&self)->BTreeSet<String>{
        let mut result=self.layouts.values().flat_map(|l|l.pictures.iter()).filter_map(|p|self.sprite(&p.reference,p.crop).map(|s|s.texture)).collect::<BTreeSet<_>>();
        for l in self.layouts.values(){for reference in l.states.values().flat_map(|s|s.values()){if let Some(sprite)=self.sprite(reference,None){result.insert(sprite.texture);}}for p in &l.pictures{for suffix in ["_e","_d","_t","_h"]{if let Some(sp)=self.sprites.get(&format!("{}{suffix}",p.reference)){result.insert(sp.texture.clone());}}}}
        for base in crate::retail_draw::CONTROL_SPRITES{for suffix in ["","_e","_d","_t","_h"]{if let Some(sp)=self.sprites.get(&format!("{base}{suffix}")){result.insert(sp.texture.clone());}}}
        for (key,sp) in &self.sprites{if crate::retail_draw::FRAME_PREFIXES.iter().any(|prefix|key.starts_with(*prefix)){result.insert(sp.texture.clone());}}
        result
    }
    pub fn layout(&self,name:&str,wide:bool)->Option<&Layout>{
        if wide{if let Some(l)=self.layouts.get(&format!("{name}_16")){return Some(l);}}
        self.layouts.get(name).or_else(||self.layouts.get(&format!("{name}_16")))
    }
}
pub fn uv(rect:Option<Rect>,w:u32,h:u32)->Option<[f32;4]>{
    if w==0||h==0{return None;}
    let Some(r)=rect else{return Some([0.,0.,1.,1.]);};
    if !r.valid()||r.x<0.||r.y<0.||r.x+r.w>w as f32||r.y+r.h>h as f32{return None;}
    Some([r.x/w as f32,r.y/h as f32,(r.x+r.w)/w as f32,(r.y+r.h)/h as f32])
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn atlas_crop(){let a=parse_atlas("<atlas><file_name>ui/test</file_name><texture id='sprite' x='10' y='20' width='30' height='40'/></atlas>").unwrap();assert_eq!(uv(a["sprite"].rect,100,100),Some([0.1,0.2,0.4,0.6]));}
    #[test]fn layout_and_page(){let l=parse_layout("test","<background width='1024' height='768'><auto_static x='10' y='20' width='50' height='60'><texture>ui/test</texture></auto_static></background><menu_main_logout><btn name='btn_new_game' caption='new'/></menu_main_logout>").unwrap();assert_eq!(l.pictures[0].rect.x,10.);assert_eq!(l.pages["menu_main_logout"][0].name,"btn_new_game");}
    #[test]fn include_cycle(){assert!(expand("configs/ui/test.xml",&mut |_|Ok("#include \"test.xml\"".into())).is_err());}
    #[test]fn traversal(){assert!(texture_path("ui/../test").is_none());assert!(expand("configs/ui/test.xml",&mut |_|Ok("#include \"../test.xml\"".into())).is_err());}
    #[test]fn invalid_crop(){assert!(uv(Some(Rect{x:90.,y:0.,w:20.,h:1.}),100,100).is_none());}
}


#[derive(Clone,Debug)]
pub struct BitmapFont{pub texture:String,pub height:f32,pub glyphs:BTreeMap<char,Rect>}
#[derive(Clone,Debug)]
pub struct MapImage{pub texture:String,pub bounds:[f32;4]}
impl MapImage{
    pub fn position(&self,p:[f32;3])->Option<[f32;2]>{
        let [x0,z0,x1,z1]=self.bounds;
        if !self.bounds.iter().chain(p.iter()).all(|v|v.is_finite())||x1<=x0||z1<=z0{return None;}
        let u=(p[0]-x0)/(x1-x0);let v=1.-(p[2]-z0)/(z1-z0);
        ((0.0..=1.).contains(&u)&&(0.0..=1.).contains(&v)).then_some([u,v])
    }
}
/// Interpret authored multibyte and legacy symbol coordinates. Legacy fonts
/// use Windows-1251 for Cyrillic; ASCII is shared across both variants.
pub fn bitmap_font(texture:String,source:&str)->Result<BitmapFont,String>{
    if source.len()>2*1024*1024{return Err("font metadata exceeds limit".into());}
    let source=source.trim_start_matches('\u{feff}');
    let mut group=String::new();let mut rows=BTreeMap::<u32,[f32;3]>::new();let mut height=0.;let mut unicode=false;
    let mut widths=BTreeMap::<u32,f32>::new();let mut fixed=[0f32;3];
    for line in source.lines(){
        let line=line.split(';').next().unwrap_or("").trim();
        if line.starts_with('[')&&line.ends_with(']'){group=line[1..line.len()-1].trim().to_ascii_lowercase();continue;}
        let Some((k,v))=line.split_once('=')else{continue;};
        let k=k.trim().trim_matches('"');let v=v.trim().trim_matches('"');
        if group=="char widths"{
            if k=="height"{height=v.parse().unwrap_or(0.);}else if let (Ok(id),Ok(w))=(k.parse::<u32>(),v.parse::<f32>()){if id<256{widths.insert(id,w);}}
            continue;
        }
        if group=="font_size"{
            match k{"width"=>fixed[0]=v.parse().unwrap_or(0.),"height"=>fixed[1]=v.parse().unwrap_or(0.),"cpl"=>fixed[2]=v.parse().unwrap_or(0.),_=>{}}
            continue;
        }
        if group!="symbol_coords"&&group!="mb_symbol_coords"{continue;}
        if group=="mb_symbol_coords"{unicode=true;}
        if k.trim()=="height"{height=v.trim().parse::<f32>().unwrap_or(0.);continue;}
        let Ok(id)=k.trim().parse::<u32>()else{continue;};
        let values=v.split(|c:char|c==','||c.is_ascii_whitespace()).map(|s|s.trim_matches('"')).filter(|s|!s.is_empty()).map(str::parse::<f32>).collect::<Result<Vec<_>,_>>().unwrap_or_default();
        // Retail INI uses both three- and four-component coordinate rows.
        // The original font reader uses x, y and right; height is section-wide.
        if matches!(values.len(),3|4)&&values.iter().all(|v|v.is_finite())&&rows.len()<65536{rows.insert(id,[values[0],values[1],values[2]]);}
    }
    if rows.is_empty()&&!widths.is_empty(){
        for (id,w) in widths{let x=(id%16) as f32*height;let y=(id/16) as f32*height;rows.insert(id,[x,y,x+w]);}
    }else if rows.is_empty()&&fixed.iter().all(|v|v.is_finite()&&*v>=1.&&*v<=256.)&&fixed[2].fract()==0.{
        height=fixed[1];let cpl=fixed[2] as u32;
        for id in 0..256{let x=(id%cpl) as f32*fixed[0];let y=(id/cpl) as f32*height;rows.insert(id,[x,y,x+fixed[0]]);}
    }
    if !height.is_finite()||!(1.0..=256.).contains(&height){return Err("invalid bitmap font height".into());}
    let mut glyphs=BTreeMap::new();
    for (id,[x,y,right]) in rows{
        let code=if unicode||id<128{id}else if (192..=255).contains(&id){0x410+id-192}else if id==168{0x401}else if id==184{0x451}else{continue;};
        let r=Rect{x,y,w:right-x+if unicode{1.}else{0.},h:height};
        if r.valid()&&x>=0.&&y>=0.{if let Some(ch)=char::from_u32(code){glyphs.insert(ch,r);}}
    }
    if glyphs.is_empty(){return Err(format!("no valid glyphs (height={height}, unicode={unicode})"));}
    Ok(BitmapFont{texture,height,glyphs})
}
pub fn menu_audio(text:&str)->Result<(Vec<String>,Option<String>),String>{
    let s=wrapped(text)?;let doc=Document::parse(&s).map_err(|e|e.to_string())?;
    let Some(n)=doc.descendants().find(|n|n.has_tag_name("menu_sound"))else{return Ok((vec![],None));};
    let read=|n:Node<'_, '_>|n.text().or_else(||n.attribute("name")).or_else(||n.attribute("file")).map(str::trim).filter(|s|!s.is_empty()&&s.len()<256&&!s.contains(':')&&!s.contains("..")).map(str::to_owned);
    Ok((n.children().filter(|n|n.has_tag_name("menu_music")).filter_map(read).take(16).collect(),n.children().find(|n|matches!(n.tag_name().name(),"whell_click"|"wheel_click"|"menu_click")).and_then(read)))
}
#[cfg(test)]
mod fidelity_tests{
    use super::*;
    #[test]fn retail_four_value_coordinates(){let f=bitmap_font("f".into(),"[symbol_coords]\nheight=19\n065=12, 4, 22, 23\n193=24, 4, 35, 23").unwrap();assert_eq!(f.glyphs[&'A'].w,10.);assert_eq!(f.glyphs[&'Б'].w,11.);}
    #[test]fn font_coordinates_accept_legacy_spacing(){let f=bitmap_font("f".into(),"[ MB_SYMBOL_COORDS ]\nheight=16\n01041=\"2 4 9\"").unwrap();assert_eq!(f.glyphs[&'Б'].w,8.);}
    #[test]fn font_coordinates(){let f=bitmap_font("f".into(),"[mb_symbol_coords]\nheight=16\n01041=2,4,9").unwrap();assert_eq!(f.glyphs[&'Б'].w,8.);}
    #[test]fn map_axis(){let m=MapImage{texture:"map".into(),bounds:[0.,0.,100.,200.]};assert_eq!(m.position([25.,9.,150.]),Some([0.25,0.25]));assert!(m.position([-1.,0.,0.]).is_none());}
    #[test]fn sound_tags(){let (m,c)=menu_audio("<menu_sound><menu_music>music/test</menu_music><whell_click>ui/click</whell_click></menu_sound>").unwrap();assert_eq!(m,vec!["music/test"]);assert_eq!(c.as_deref(),Some("ui/click"));}
}


#[derive(Clone,Copy,Debug)]
pub struct Animation{pub frames:u32,pub columns:u32,pub duration:f64}
impl Animation{
    fn from_node(n:Node<'_, '_>)->Option<Self>{
        let frames=n.attribute("frames_count").or_else(||n.attribute("frame_count")).or_else(||n.attribute("frames"))?.parse::<u32>().ok()?;
        let columns=n.attribute("columns")?.parse::<u32>().ok()?;
        // Retail animated statics store duration in milliseconds.
        let duration=n.attribute("duration_seconds").and_then(|v|v.parse::<f64>().ok()).or_else(||n.attribute("duration").and_then(|v|v.parse::<f64>().ok()).map(|v|v/1000.))?;
        if !(2..=256).contains(&frames)||columns==0||columns>frames||!duration.is_finite()||!(0.05..=120.).contains(&duration){return None;}
        Some(Self{frames,columns,duration})
    }
    pub fn crop(self,base:Rect,time:f64,width:u32,height:u32)->Option<Rect>{
        if !time.is_finite()||self.frames==0||self.columns==0||self.duration<=0.{return None;}
        let index=((time.rem_euclid(self.duration)/self.duration)*f64::from(self.frames)).floor() as u32;
        let r=Rect{x:base.x+(index%self.columns) as f32*base.w,y:base.y+(index/self.columns) as f32*base.h,..base};
        uv(Some(r),width,height).map(|_|r)
    }
}
/// Map-local player-relative square in metres, rotating with the camera.
pub fn radar_uv(map:&MapImage,p:[f32;3],yaw:f32,offset:[f32;2])->Option<[f32;2]>{
    if !yaw.is_finite()||offset.iter().any(|v|!v.is_finite()){return None;}
    let (s,c)=yaw.sin_cos();
    // Screen right follows the left-handed camera: (-cos(yaw), +sin(yaw)).
    let x=p[0]-c*offset[0]+s*offset[1];
    let z=p[2]+s*offset[0]+c*offset[1];
    let [x0,z0,x1,z1]=map.bounds;
    if !map.bounds.iter().chain(p.iter()).all(|v|v.is_finite())||x1<=x0||z1<=z0{return None;}
    Some([(x-x0)/(x1-x0),1.-(z-z0)/(z1-z0)])
}
#[cfg(test)]
mod fidelity_0200_tests{
    use super::*;
    #[test]fn animation_bounds(){let a=Animation{frames:4,columns:2,duration:1.};let r=Rect{x:0.,y:0.,w:40.,h:40.};assert_eq!(a.crop(r,0.75,80,80).unwrap().x,40.);assert!(a.crop(r,0.75,40,40).is_none());}
    #[test]fn radar_heading(){let m=MapImage{texture:"map".into(),bounds:[0.,0.,100.,100.]};assert_eq!(radar_uv(&m,[50.,0.,50.],0.,[0.,-10.]),Some([0.5,0.6]));}
    #[test]fn radar_right_matches_retail_camera(){
        let m=MapImage{texture:"map".into(),bounds:[0.,0.,100.,100.]};
        assert_eq!(radar_uv(&m,[50.,0.,50.],0.,[10.,0.]),Some([0.4,0.5]));
        let p=radar_uv(&m,[50.,0.,50.],std::f32::consts::FRAC_PI_2,[10.,0.]).unwrap();
        assert!((p[0]-0.5).abs()<0.0001&&(p[1]-0.4).abs()<0.0001);
    }
    #[test]fn equipment_anchor(){let l=parse_layout("x","<slot slot_id='3' x='10' y='20' width='40' height='80'/>").unwrap();assert_eq!(l.equipment[&3].h,80.);}
}

#[cfg(test)]
mod legacy_comment_tests{
    use super::*;
    #[test]fn decorative_comments(){
        let l=parse_layout("actor_menu","<!-- -------- layout -------- --><slot slot_id='3' x='10' y='20' width='40' height='80'/>").unwrap();
        assert_eq!(l.equipment[&3].h,80.);
    }
    #[test]fn preserve_cdata(){let s="<![CDATA[<!-- a--b -->]]>";assert_eq!(strip_legacy_comments(s).unwrap(),(s.into(),0));}
    #[test]fn incomplete_comment(){assert!(strip_legacy_comments("<!-- unfinished").is_err());}
}


/// Case-folded, mount-relative index. Never choose an ambiguous basename.
pub struct ResourceIndex{paths:BTreeMap<String,String>,leaves:BTreeMap<String,Option<String>>}
impl ResourceIndex{
    pub fn new(paths:&[String])->Self{
        let mut out=Self{paths:BTreeMap::new(),leaves:BTreeMap::new()};
        for path in paths{
            let key=normalize(path);
            if out.paths.contains_key(&key){continue;}
            out.paths.insert(key.clone(),path.clone());
            if key.starts_with("textures\\ui\\")||key.starts_with("textures\\fonts\\"){
                let leaf=key.rsplit('\\').next().unwrap_or(&key).to_owned();
                out.leaves.entry(leaf).and_modify(|v|*v=None).or_insert_with(||Some(path.clone()));
            }
        }
        out
    }
    pub fn exact(&self,path:&str)->Option<&str>{self.paths.get(&normalize(path)).map(String::as_str)}
    pub fn font_candidates(&self,font:&str,alias:&str)->Vec<String>{
        let leaf=|s:&str|normalize(s).rsplit('\\').next().unwrap_or("").trim_end_matches(".dds").to_owned();
        let aliases=[leaf(alias),leaf(font)];let canonical=|s:&str|{
            let stem=s.trim_start_matches("ui_").trim_start_matches("font_");
            let stem=stem.replace("graffiti","graff").replace("letterica","letter");
            // Retail sheets use graff_19 / letter_16 while layouts use graffiti19 / letterica16.
            let mut out=String::new();let mut chars=stem.chars().peekable();
            while let Some(c)=chars.next(){if c=='_'&&out.ends_with(|v:char|v.is_ascii_alphabetic())&&chars.peek().is_some_and(|v|v.is_ascii_digit())&&
                (out=="graff"||out=="letter"){continue;}out.push(c);}
            out
        };
        let mut candidates=self.paths.iter().filter_map(|(key,path)|{
            if !key.starts_with("textures\\")||!key.ends_with(".ini"){return None;}
            let stem=key.rsplit('\\').next()?.trim_end_matches(".ini");let stem=canonical(stem);
            let mut rank=None;
            for (i,a) in aliases.iter().enumerate(){let a=canonical(a);if a.is_empty(){continue;}if stem==a{rank=Some(rank.map_or(i,|r:usize|r.min(i)));}else if let Some(suffix)=stem.strip_prefix(a.as_str()).and_then(|v|v.strip_prefix('_')){if !suffix.is_empty()&&suffix.split('_').all(|v|matches!(v,"rus"|"ru"|"eng"|"en"|"cyr"|"cent"|"west"|"800"|"1024"|"1600"|"1920")){let r=2+i;rank=Some(rank.map_or(r,|v|v.min(r)));}}}
            let rank=rank?;let dds=key.trim_end_matches(".ini").to_owned()+".dds";self.exact(&dds)?;Some((rank,path.clone()))
        }).collect::<Vec<_>>();candidates.sort();candidates.into_iter().take(24).map(|(_,p)|p).collect()
    }
    pub fn ui_texture(&self,path:&str)->Option<&str>{
        let key=normalize(path);
        if let Some(p)=self.exact(&key){return Some(p);}
        if !key.starts_with("textures\\ui\\")&&!key.starts_with("textures\\fonts\\"){return None;}
        self.leaves.get(key.rsplit('\\').next()?).and_then(Option::as_deref)
    }
}
#[cfg(test)]
mod resource_tests{
    use super::*;
    #[test]fn file_attribute_atlas(){
        let a=parse_atlas("<atlas><file name='ui/ui_mainmenu'><texture id='menu_background' x='0' y='0' width='1024' height='768'/></file><file name='ui/ui_hud'><texture id='health' left='8' top='10' right='18' bottom='12'/></file></atlas>").unwrap();
        assert_eq!(a["menu_background"].texture,"textures\\ui\\ui_mainmenu.dds");
        assert_eq!(a["health"].rect.unwrap().w,10.);
    }
    #[test]fn source_extensions(){assert_eq!(texture_path("UI/menu.TGA").unwrap(),"textures\\ui\\menu.dds");assert_eq!(texture_path("ui_icon_equipment").unwrap(),"textures\\ui\\ui_icon_equipment.dds");}
    #[test]fn exact_and_unique(){let i=ResourceIndex::new(&["Textures\\UI\\a\\sheet.dds".into(),"textures\\ui\\b\\sheet.dds".into(),"textures\\ui\\sub\\cursor.dds".into()]);assert!(i.ui_texture("textures/ui/sheet.dds").is_none());assert_eq!(i.ui_texture("textures/ui/cursor.dds"),Some("textures\\ui\\sub\\cursor.dds"));assert_eq!(i.exact("textures/ui/a/sheet.dds"),Some("Textures\\UI\\a\\sheet.dds"));}
    #[test]fn retail_font_aliases_match_actual_sheets(){
        let i=ResourceIndex::new(&["textures\\ui\\ui_font_graff_19_1024.ini".into(),"textures\\ui\\ui_font_graff_19_1024.dds".into(),"textures\\ui\\ui_font_letter_16.ini".into(),"textures\\ui\\ui_font_letter_16.dds".into()]);
        assert_eq!(i.font_candidates("graffiti19","graffiti19"),vec!["textures\\ui\\ui_font_graff_19_1024.ini".to_owned()]);
        assert_eq!(i.font_candidates("letterica16","letterica16"),vec!["textures\\ui\\ui_font_letter_16.ini".to_owned()]);
    }
    #[test]fn authored_menu_region(){let l=parse_layout("menu","<shniaga_wnd x='20' y='30' width='400' height='500'><buttons_region x='10' y='40' width='280' height='200'/></shniaga_wnd>").unwrap();assert_eq!(l.menu.x,30.);assert_eq!(l.menu.y,70.);}
}

#[cfg(test)]
mod font_grid_tests{
    use super::*;
    #[test]fn proportional_cells(){let f=bitmap_font("f".into(),"[char widths]\nheight=16\n65=9").unwrap();assert_eq!(f.glyphs[&'A'],Rect{x:16.,y:64.,w:9.,h:16.});}
    #[test]fn fixed_cells(){let f=bitmap_font("f".into(),"[font_size]\nheight=16\nwidth=8\ncpl=16").unwrap();assert_eq!(f.glyphs[&'A'],Rect{x:8.,y:64.,w:8.,h:16.});}
}


#[derive(Clone,Debug)]
pub struct Widget{
    pub name:String,pub parent:Option<usize>,pub origin:[f32;2],pub rect:Option<Rect>,pub visible:bool,pub opacity:u8,
}
/// X-Ray SEQ: optional 'cycled' marker, frame rate, then texture references.
/// The ordinary sequence repeats forward; cycled traverses back and forth.
#[derive(Clone,Debug)]
pub struct Sequence{pub fps:u32,pub ping_pong:bool,pub frames:Vec<String>}
impl Sequence{
    pub fn parse(source:&str)->Result<Self,String>{
        if source.len()>128*1024{return Err("SEQ input too large".into());}
        let mut lines=source.lines().map(|s|s.trim().trim_start_matches('\u{feff}')).filter(|s|!s.is_empty()&&!s.starts_with(';')&&!s.starts_with("//"));
        let first=lines.next().ok_or("empty SEQ")?;
        let ping_pong=first.eq_ignore_ascii_case("cycled");
        let rate=if ping_pong{lines.next().ok_or("missing SEQ rate")?}else{first};
        let fps=rate.parse::<u32>().map_err(|_|"invalid SEQ rate")?;
        if !(1..=120).contains(&fps){return Err("SEQ fps outside budget".into());}
        let mut frames=Vec::new();
        for line in lines{
            if frames.len()>=256{return Err("SEQ frame limit".into());}
            let path=texture_path(line.trim_matches('"')).ok_or("invalid UI SEQ texture")?;
            frames.push(path);
        }
        if frames.is_empty(){return Err("empty SEQ frames".into());}
        Ok(Self{fps,ping_pong,frames})
    }
    pub fn index(&self,seconds:f64)->usize{
        let n=self.frames.len();
        if n<2||!seconds.is_finite()||seconds<0.{return 0;}
        let period=if self.ping_pong{2*n-2}else{n};
        let i=(seconds*f64::from(self.fps)).floor().rem_euclid(period as f64) as usize;
        if i<n{i}else{period-i}
    }
}
#[cfg(test)]
mod startup_ui_tests{
    use super::*;
    #[test]fn inherited_widget_origin(){let l=parse_layout("x","<panel x='10' y='20'><group x='7' y='9' alpha='128'><image x='3' y='4' width='12' height='13'><texture>ui/test</texture></image></group></panel>").unwrap();assert_eq!((l.pictures[0].rect.x,l.pictures[0].rect.y),(20.,33.));assert_eq!(l.pictures[0].opacity,128);}
    #[test]fn hidden_subtree(){let l=parse_layout("x","<panel visible='0'><image width='12' height='13'><texture>ui/test</texture></image></panel>").unwrap();assert!(l.pictures.is_empty());}
    #[test]fn seq_forward(){let s=Sequence::parse("10\nui/a\nui/b\nui/c").unwrap();assert_eq!(s.index(0.4),1);}
    #[test]fn seq_ping_pong(){let s=Sequence::parse("cycled\n10\nui/a\nui/b\nui/c").unwrap();assert_eq!(s.index(0.3),1);assert_eq!(s.index(0.4),0);}
    #[test]fn seq_reject(){assert!(Sequence::parse("0\nui/a").is_err());assert!(Sequence::parse("10\nui/../x").is_err());}
}

impl Layout{
    pub fn page(&self,main:bool,difficulty:bool,has_save:bool,dead:bool)->Option<(&str,&[MenuEntry])>{
        let candidates:&[&str]=if difficulty{&["menu_new_game"]}else if main&&has_save{&["menu_main_last_save","menu_main","menu_main_logout"]}else if main{&["menu_main","menu_main_logout","menu_main_last_save"]}else if dead{&["menu_main_single_dead","menu_main_single","menu_main_login"]}else{&["menu_main_single","menu_main_login","menu_main_mm"]};
        candidates.iter().find_map(|k|self.pages.get_key_value(*k).map(|(key,entries)|(key.as_str(),entries.as_slice())))
    }
    pub fn menu_rows(&self,page:&str,count:usize)->Vec<Rect>{
        if count==0{return vec![];}
        if let Some(rows)=self.explicit_menu_rows(page).filter(|r|r.len()==count){return rows;}
        let h=self.page_styles.get(page).and_then(|s|s.height).unwrap_or(self.row_height).max(10.);
        let gap=self.page_styles.get(page).and_then(|s|s.spacing).unwrap_or(self.row_gap);
        let need=h*count as f32+gap*count.saturating_sub(1) as f32;
        let scale=(self.menu.h/need).min(1.);
        (0..count).map(|i|Rect{x:self.menu.x,y:self.menu.y+i as f32*(h+gap)*scale,w:self.menu.w,h:h*scale}).collect()
    }
    pub fn menu_caption_height(&self,page:&str,row:Rect)->f32{
        let style=self.page_styles.get(page);
        let name=style.and_then(|s|s.font.as_deref()).or(self.font.as_deref());
        let nominal=name.and_then(|n|{let digits=n.trim_end_matches(|c:char|c.is_ascii_digit());n[digits.len()..].parse::<f32>().ok()}).filter(|v|(8.0..=64.).contains(v));
        style.and_then(|s|s.font_height).or(nominal).unwrap_or(19.).min(row.h*0.9)
    }
    pub fn moving_art(&self,p:&Picture)->bool{
        let mut node=Some(p.node);
        while let Some(i)=node{let Some(n)=self.nodes.get(i)else{break;};
            if n.name.eq_ignore_ascii_case("shniaga")||n.name.eq_ignore_ascii_case("magnifire")||n.name.eq_ignore_ascii_case("magnifier"){return true;}
            node=n.parent;
        }false
    }
}
#[cfg(test)]
mod menu_050_tests{
    use super::*;
    #[test]fn page_selection_and_spacing(){
        let l=parse_layout("ui_mm_main","<shniaga_wnd x='10' y='100' width='300' height='300'><buttons_region x='15' y='5' width='200' height='90' vert_interval='10'/></shniaga_wnd><menu_main btn_height='30'><btn name='a' caption='A'/><btn name='b' caption='B'/></menu_main><menu_main_last_save><btn name='c' caption='C'/></menu_main_last_save>").unwrap();
        assert_eq!(l.page(true,false,false,false).unwrap().0,"menu_main");
        assert_eq!(l.page(true,false,true,false).unwrap().0,"menu_main_last_save");
        let rows=l.menu_rows("menu_main",2);assert_eq!((rows[0].x,rows[0].y,rows[1].y,rows[1].h),(25.,105.,145.,30.));
        assert!(l.page(false,false,false,false).is_none());
    }
    #[test]fn authored_caption_and_gap(){let l=parse_layout("menu","<menu_main font='graffiti19' btn_height='30' vert_interval='3'><btn name='a' caption='A'/><btn name='b' caption='B'/></menu_main>").unwrap();let r=l.menu_rows("menu_main",2);assert_eq!(r[1].y-r[0].y,33.);assert_eq!(l.menu_caption_height("menu_main",r[0]),19.);}
    #[test]fn moving_art_keeps_child_group(){
        let l=parse_layout("test","<shniaga_wnd width='300' height='300'><shniaga width='100' height='40'><texture>ui/a</texture><auto_static width='20' height='20'><texture>ui/b</texture></auto_static></shniaga></shniaga_wnd>").unwrap();
        assert_eq!(l.pictures.len(),2);assert!(l.pictures.iter().all(|p|l.moving_art(p)));
    }
}

#[cfg(test)]
mod menu_layout_regression{
    use super::*;
    #[test]fn selector_and_global_row_height(){
        let l=parse_layout("ui_mm_main","<shniaga><magnifire><y_offset> -3 </y_offset></magnifire></shniaga><menu_main btn_height='22'><btn name='a' caption='A'/></menu_main><button h='36'/>").unwrap();
        assert_eq!(l.selector_offset,Some(-3.));
        assert_eq!(l.menu_rows("menu_main",1)[0].h,36.);
    }
    #[test]fn invalid_offset_and_zero_height_fall_back(){
        let l=parse_layout("ui_mm_main","<magnifire><y_offset>NaN</y_offset></magnifire><button h='0'/><menu_main btn_height='24'><btn name='a' caption='A'/></menu_main>").unwrap();
        assert_eq!(l.selector_offset,None);
        assert_eq!(l.menu_rows("menu_main",1)[0].h,24.);
    }
    #[test]fn wide_layout_and_fallback(){
        let mut c=Catalog::default();
        c.layouts.insert("ui_mm_main".into(),parse_layout("standard","<background width='1024' height='768'/>").unwrap());
        assert_eq!(c.layout("ui_mm_main",true).unwrap().source,"standard");
        c.layouts.insert("ui_mm_main_16".into(),parse_layout("wide","<background width='1024' height='768'/>").unwrap());
        assert_eq!(c.layout("ui_mm_main",true).unwrap().source,"wide");
        assert_eq!(c.layout("ui_mm_main",false).unwrap().source,"standard");
    }
    #[test]fn texture_opacity_is_applied(){
        let l=parse_layout("test","<background width='1024' height='768' a='128'><static width='20' height='20'><texture a='128'>ui/test</texture></static></background>").unwrap();
        assert_eq!(l.pictures[0].opacity,64);
    }
}

impl Layout{
    pub fn within(&self,p:&Picture,name:&str)->bool{
        let mut node=Some(p.node);
        while let Some(i)=node{let Some(n)=self.nodes.get(i)else{break;};if n.name==name{return true;}node=n.parent;}false
    }
    pub fn anchor(&self,name:&str)->Option<Rect>{
        let mut ids=self.nodes.iter().enumerate().filter(|(i,n)|n.name==name&&crate::core::absolute(&self.nodes,*i).is_some());
        let (id,_)=ids.next()?;if ids.next().is_some(){return None;}
        crate::core::absolute(&self.nodes,id)
    }
    // Main-dialog controls are attached to the dialog by retail scripts, not
    // necessarily nested in its XML node.
    pub fn dialog_anchor(&self,name:&str)->Option<Rect>{
        self.attached_geometry(name,"dialog")
    }
}
#[cfg(test)]
mod dialog_tests{
    use super::*;
    #[test]fn dialog_relative_coordinates(){
        let l=parse_layout("opt","<main_dialog><dialog x='478' y='274' width='487' height='462'/><tab x='14' y='27' width='461' height='38'><button id='video' x='2' y='2' width='131' height='25'/></tab><btn_accept x='105' y='431' width='135' height='26'/></main_dialog>").unwrap();
        assert_eq!(l.dialog_anchor("video").unwrap().x,494.);
        assert_eq!(l.dialog_anchor("btn_accept").unwrap().y,705.);
    }
}

impl Layout{
    /// Prefer the live HUD state group over obsolete top-level prototypes.
    pub fn hud_anchor(&self,names:&[&str])->Option<Rect>{
        for name in names{
            for (i,n) in self.nodes.iter().enumerate(){
                if n.name!=*name||!n.visible||!self.node_within(i,"hud_states"){continue;}
                if let Some(r)=n.rect{let r=Rect{x:n.origin[0],y:n.origin[1],..r};if r.valid(){return Some(r);}}
            }
        }
        // The global anchor table includes hidden templates. A HUD fallback must not.
        names.iter().find_map(|name|self.nodes.iter().filter(|n|n.name==*name&&n.visible).filter_map(|n|n.rect.map(|r|Rect{x:n.origin[0],y:n.origin[1],..r})).find(|r|r.valid()))
    }
    pub fn node_within(&self,index:usize,name:&str)->bool{
        let mut next=Some(index);
        while let Some(i)=next{let Some(n)=self.nodes.get(i)else{return false;};if n.name==name{return true;}next=n.parent;}false
    }
    pub fn hud_picture(&self,names:&[&str])->Option<&Picture>{
        for name in names{
            if let Some(p)=self.pictures.iter().find(|p|p.name==*name&&self.node_within(p.node,"hud_states")){return Some(p);}
        }
        names.iter().find_map(|name|self.pictures.iter().find(|p|p.name==*name))
    }
}
#[cfg(test)]
mod hud_052_tests{
    use super::*;
    #[test]fn hud_fallback_ignores_hidden_templates(){
        let l=parse_layout("hud","<template visible='0'><clock x='1' y='2' width='3' height='4'/></template><clock x='20' y='30' width='40' height='10'/>").unwrap();
        assert_eq!(l.hud_anchor(&["clock"]),Some(Rect{x:20.,y:30.,w:40.,h:10.}));
        let hidden=parse_layout("hud","<clock visible='0' width='10' height='10'/>").unwrap();
        assert_eq!(hidden.hud_anchor(&["clock"]),None);
    }
    #[test]fn nested_bar_uses_real_coordinates_and_texture(){
        let l=parse_layout("maingame","<progress_bar_health x='1' y='2' width='3' height='4'/><hud_states x='758' y='647' width='266' height='121'><progress_bar_health x='35' y='56' width='114' height='9'><progress><texture>ui_hud_shk_health</texture></progress></progress_bar_health></hud_states>").unwrap();
        assert_eq!(l.hud_anchor(&["progress_bar_health"]),Some(Rect{x:793.,y:703.,w:114.,h:9.}));
        assert_eq!(l.hud_picture(&["progress_bar_health"]).unwrap().reference,"ui_hud_shk_health");
    }
}

#[derive(Clone,Copy,Debug)]
pub struct GridSpec{pub rect:Rect,pub cols:usize,pub rows:usize,pub cell:Option<[f32;2]>}
impl Layout{
    pub fn inventory_grid(&self,names:&[&str])->Option<GridSpec>{names.iter().find_map(|name|{let grid=self.grids.get(*name).copied()?;let rect=self.anchor(name)?;(grid.rect==rect).then_some(grid)})}
}
#[cfg(test)]
mod inventory_053_tests{
    use super::*;
    #[test]fn ambiguous_inventory_grid_does_not_select_first_window(){
        let l=parse_layout("actor_menu","<dragdrop_bag width='100' height='100'/><dragdrop_bag width='200' height='200'/>").unwrap();
        assert!(l.inventory_grid(&["dragdrop_bag"]).is_none());
    }
    #[test]fn authored_grid_bounds(){
        let l=parse_layout("actor_menu","<main x='10' y='20' width='1024' height='768'><dragdrop_bag x='100' y='200' width='300' height='400' cols_num='7' rows_num='14'/></main>").unwrap();
        let g=l.inventory_grid(&["dragdrop_bag"]).unwrap();assert_eq!((g.rect.x,g.rect.y,g.cols,g.rows),(110.,220.,7,14));
    }
}

impl Layout{
    /// Some retail C++ dialogs attach sibling XML anchors to a parent window.
    /// Apply its offset only when the child is not already nested in that window.
    pub fn map_viewport(&self)->Option<Rect>{
        let map=crate::core::unique_visible(&self.nodes,"map_wnd",None)?;
        let index=crate::core::unique_visible(&self.nodes,"level_frame",Some(map))?;
        let n=&self.nodes[index];let local=n.rect?;
        let r=Rect{x:n.origin[0],y:n.origin[1],..local};
        let main=crate::core::unique_visible(&self.nodes,"main_wnd",Some(map));
        if let Some(main)=main{if !crate::core::within(&self.nodes,index,main){let parent=&self.nodes[main];return Some(Rect{x:r.x+parent.rect?.x,y:r.y+parent.rect?.y,..r});}}
        Some(r)
    }
    pub fn attached_anchor(&self,name:&str,parent:&str)->Option<Rect>{
        self.attached_geometry(name,parent)
    }
}
#[cfg(test)]
mod story_layout_tests{
    use super::*;
    #[test]fn map_viewport_uses_nested_authored_origin(){
        let l=parse_layout("pda_tasks","<main_wnd x='0' y='0' width='1024' height='768'/><map_wnd><main_wnd x='35' y='190' width='955' height='520'/><level_frame x='6' y='5' width='922' height='488'/></map_wnd>").unwrap();
        let r=l.map_viewport().unwrap();assert_eq!((r.x,r.y,r.w,r.h),(41.,195.,922.,488.));
    }
    #[test]fn attached_dialog_list_offset_once(){
        let l=parse_layout("talk","<frame_top x='198' y='10' width='630' height='543'/><answers_list x='44' y='60' width='544' height='444'/><frame_bottom x='198' y='543' width='630' height='193'><questions_list x='44' y='45' width='544' height='139'/></frame_bottom>").unwrap();
        assert_eq!(l.attached_anchor("answers_list","frame_top").unwrap().x,242.);
        assert_eq!(l.attached_anchor("questions_list","frame_bottom").unwrap().y,588.);
    }
}

pub fn action_sounds(text:&str)->Result<BTreeMap<String,String>,String>{
    let s=wrapped(text)?;let doc=Document::parse(&s).map_err(|e|e.to_string())?;
    let mut out=BTreeMap::new();
    if let Some(n)=doc.descendants().find(|n|n.has_tag_name("action_sounds")){
        for child in n.children().filter(Node::is_element).take(32){
            let name=child.tag_name().name();
            if !matches!(name,"snd_open"|"snd_close"|"snd_item_to_slot"|"snd_item_to_ruck"|"snd_drop_item"){continue;}
            if let Some(key)=child.text().map(str::trim).filter(|s|!s.is_empty()&&s.len()<256&&!s.contains(':')&&!s.contains("..")){
                out.insert(name.to_owned(),key.to_owned());
            }
        }
    }
    Ok(out)
}
pub fn canvas_size(width:f32,height:f32,wide:bool)->[f32;2]{
    if !width.is_finite()||!height.is_finite()||width<=0.||height<=0.{return [0.;2];}
    // Wide authored layouts use the actual aspect between 16:10 and 16:9.
    // Outside that range, retain a bounded fitted canvas.
    let aspect=if wide{(width/height).clamp(16./10.,16./9.)}else{4./3.};
    [width.min(height*aspect),height.min(width/aspect)]
}
#[cfg(test)]
mod stability_055_tests{
    use super::*;
    #[test]fn legacy_animation_milliseconds_and_crop(){
        let l=parse_layout("pda","<anim_static x='0' y='0' width='32' height='32' frames='16' duration='1000' columns='8' frame_width='32' frame_height='32'><texture>ui/test</texture></anim_static>").unwrap();
        let p=&l.pictures[0];let a=p.animation.unwrap();assert_eq!(a.duration,1.);assert_eq!(a.crop(p.crop.unwrap(),0.5,256,64).unwrap().y,32.);
    }
    #[test]fn aspect_fit_16_10_uses_full_viewport(){assert_eq!(canvas_size(1600.,1000.,true),[1600.,1000.]);}
    #[test]fn aspect_fit_does_not_stretch_ultrawide(){assert_eq!(canvas_size(2560.,1080.,true),[1920.,1080.]);assert_eq!(canvas_size(1920.,1080.,false),[1440.,1080.]);assert_eq!(canvas_size(800.,1200.,false),[800.,600.]);}
    #[test]fn sound_whitelist(){let a=action_sounds("<action_sounds><snd_open>interface/inv_open</snd_open><snd_close>../bad</snd_close><unknown>other</unknown></action_sounds>").unwrap();assert_eq!(a.len(),1);}
}

#[cfg(test)]
mod resource_0551_tests{
    use super::*;
    #[test]fn font_pairs_include_authored_prefix_and_suffix(){
        let idx=ResourceIndex::new(&["textures/font/ui_font_graffiti32_cyr.ini".into(),"textures/font/ui_font_graffiti32_cyr.dds".into(),"textures/ui/ui_graffiti320.ini".into(),"textures/ui/ui_graffiti32_eng.ini".into()]);
        assert_eq!(idx.font_candidates("graffiti32","ui_font_graffiti32"),vec!["textures/font/ui_font_graffiti32_cyr.ini"]);
    }
}

#[cfg(test)]
mod state_0551_tests{
    use super::*;
    #[test]fn explicit_button_states(){let l=parse_layout("opt","<btn x='0' y='0' width='20' height='20'><texture_e>normal</texture_e><texture_t>pressed</texture_t></btn>").unwrap();assert_eq!(l.states["btn"]["texture_t"],"pressed");}
    #[test]fn atlas_base_resolves_enabled_state(){let mut c=Catalog::default();c.sprites.insert("ui_button_e".into(),Sprite{texture:"textures\\ui\\sheet.dds".into(),rect:None});assert_eq!(c.sprite("ui_button",None).unwrap().texture,"textures\\ui\\sheet.dds");}
}

impl Layout{
    /// Resolve a child relative to its own authored group, even when another
    /// tab contains a control of the same name.
    pub fn scoped_rect(&self,group:&str,name:&str)->Option<Rect>{
        let parent=crate::core::unique_visible(&self.nodes,group,None)?;
        let p=&self.nodes[parent];
        let id=crate::core::unique_visible(&self.nodes,name,Some(parent))?;
        let r=crate::core::absolute(&self.nodes,id)?;
        Some(Rect{x:r.x-p.origin[0],y:r.y-p.origin[1],..r})
    }
}
#[cfg(test)]
mod draw_0552_tests{
    use super::*;
    #[test]fn authored_text_and_state_colors(){let l=parse_layout("opt","<button id='b' width='40' height='20'><text font='letterica16' r='170' g='171' b='172' align='r'>caption</text><text_color><h r='210' g='211' b='212'/></text_color></button>").unwrap();assert_eq!(l.text_styles["b"].color,Some([170,171,172,255]));assert_eq!(l.text_styles["b"].align,crate::retail_draw::TextAlign::Right);assert_eq!(l.text_colors["b"]["h"],[210,211,212,255]);}
    #[test]fn scope_uses_own_tab(){let l=parse_layout("opt","<tab_video x='10' y='20'><list width='40' height='20' x='15' y='6'/></tab_video><tab_sound x='30' y='40'><list width='50' height='16' x='4' y='8'/></tab_sound>").unwrap();assert_eq!(l.scoped_rect("tab_sound","list"),Some(Rect{x:4.,y:8.,w:50.,h:16.}));}
}

#[cfg(test)]
mod grid_0552_tests{
    use super::*;
    #[test]fn hidden_controls_do_not_shadow_visible_inventory(){
        let l=parse_layout("actor_menu","<prototype visible='0'><dragdrop_bag x='1' width='10' height='10' cols_num='2'/></prototype><dragdrop_bag x='30' width='300' height='400' cols_num='7'/>").unwrap();
        assert_eq!(l.anchor("dragdrop_bag").unwrap().x,30.);assert_eq!(l.grids["dragdrop_bag"].cols,7);
    }
    #[test]fn commented_include_is_not_loaded(){
        let result=expand("configs/ui/test.xml",&mut |path|{
            assert_eq!(path,"configs\\ui\\test.xml");
            Ok("<!-- ----\n#include \"missing.xml\"\n---- -->\n<root/>".into())
        }).unwrap();assert!(result.contains("<root/>"));assert!(!result.contains("missing.xml"));
    }
    #[test]fn authored_cell_dimensions(){let l=parse_layout("actor_menu","<dragdrop_bag width='308' height='590' cols_num='7' rows_num='14' cell_width='41' cell_height='41'/>").unwrap();assert_eq!(l.grids["dragdrop_bag"].cell,Some([41.,41.]));}
}

#[cfg(test)]
mod color_0552_tests{
    use super::*;
    #[test]fn named_menu_color(){let colors=parse_color_defs("<colors><color name='menu' r='11' g='22' b='33'/></colors>").unwrap();let l=parse_layout_with_colors("menu","<menu_main color='menu'><btn name='btn_new_game' caption='new'/></menu_main>",&colors).unwrap();assert_eq!(l.page_styles["menu_main"].color,Some([11,22,33,255]));}
}

#[cfg(test)]
mod resource_083_tests{
    use super::*;
    #[test]fn edge_based_widget_geometry_and_hidden_parent(){
        let l=parse_layout("custom","<panel left='10' top='20' width='200' height='100'><child left='4' top='8' right='24' bottom='18'/><hidden hidden='TRUE'><child name='ghost' width='20' height='20'/></hidden></panel>").unwrap();
        assert_eq!(l.anchor("child"),Some(Rect{x:14.,y:28.,w:20.,h:10.}));
        assert!(l.anchor("ghost").is_none());
    }
    #[test]fn atlas_keeps_first_non_negative_crop(){
        let a=parse_atlas("<file name='ui/sample'><texture id='x' x='-1' y='0' w='3' h='3'/><texture id='x' left='1' top='2' right='5' bottom='6'/><texture id='x' x='7' y='8' w='3' h='3'/></file>").unwrap();
        assert_eq!(a["x"].rect,Some(Rect{x:1.,y:2.,w:4.,h:4.}));
    }
}
