//! Small, read-only compatibility helpers for original game resources.
use super::{Installation,err};
use std::collections::BTreeMap;
use xrf_xml::{XmlDocument,XmlEngineSource,XmlParseOptions};

fn xml_char(n:u32)->bool{matches!(n,9|10|13|0x20..=0xd7ff|0xe000..=0xfffd|0x10000..=0x10ffff)}
fn entity(s:&str)->bool{
    let Some(end)=s.find(';').filter(|&n|n<=12) else{return false;};
    let name=&s[1..end];
    if matches!(name,"amp"|"lt"|"gt"|"apos"|"quot"){return true;}
    if let Some(n)=name.strip_prefix("#x"){return u32::from_str_radix(n,16).is_ok_and(xml_char);}
    name.strip_prefix('#').is_some_and(|n|n.parse::<u32>().is_ok_and(xml_char))
}
/// Retail string tables may contain literal ampersands. Preserve predefined
/// and numeric XML entities, comments, CDATA and processing instructions.
pub(super) fn repair_xml(input:&str)->(String,usize){
    let mut out=String::with_capacity(input.len());let mut i=0;let mut fixed=0;
    while i<input.len(){
        let rest=&input[i..];
        let protected=[("<!--","-->"),("<![CDATA[","]]>"),("<?","?>")].into_iter().find(|(a,_)|rest.starts_with(a));
        if let Some((a,b))=protected{
            let end=rest[a.len()..].find(b).map(|p|a.len()+p+b.len()).unwrap_or(rest.len());
            out.push_str(&rest[..end]);i+=end;continue;
        }
        let ch=rest.chars().next().unwrap();
        if ch=='&'&&!entity(rest){out.push_str("&amp;");fixed+=1;}else{out.push(ch);}
        i+=ch.len_utf8();
    }(out,fixed)
}
pub(super) fn parse_xml(text:&str)->Result<(XmlDocument,usize),String>{
    match XmlDocument::parse(text,XmlParseOptions::default()){
        Ok(d)=>Ok((d,0)),
        Err(original)=>{
            let (fixed,n)=repair_xml(text);
            if n==0{return Err(err(original));}
            XmlDocument::parse(&fixed,XmlParseOptions::default()).map(|d|(d,n)).map_err(err)
        }
    }
}
/// Profiles can refer to a specific-character ID instead of containing a
/// model themselves. Resolve exact authored IDs only, never invent a model.
impl Installation{
    pub(super) fn character_visuals(&self)->BTreeMap<String,String>{
        let mut visuals=BTreeMap::new();let mut profiles=BTreeMap::new();let mut classes=BTreeMap::<String,Vec<String>>::new();let mut profile_classes=BTreeMap::new();let mut used=0usize;
        let mut paths=self.search.list_files().iter().map(|a|a.get_logical_path().as_str().to_owned()).filter(|p|{
            let p=p.replace('/',"\\").to_ascii_lowercase();
            p.starts_with("configs\\gameplay\\")&&p.ends_with(".xml")&&(p.contains("character_desc")||p.contains("npc_profile"))
        }).collect::<Vec<_>>();
        paths.sort();
        for path in paths.into_iter().take(128){
            let Ok(bytes)=self.read(&path,8*1024*1024) else{continue;};
            used+=bytes.len();if used>32*1024*1024{break;}
            let Ok(text)=XmlEngineSource::decode(&bytes) else{continue;};
            let Ok((doc,_))=parse_xml(&text) else{continue;};
            for c in doc.elements_named("specific_character"){
                if let (Some(id),Some(v))=(c.find_attribute("id"),c.children_named("visual").next()){
                    let v=v.get_text().trim();if !v.is_empty(){visuals.insert(id.to_owned(),v.to_owned());for class in c.children_named("class"){classes.entry(class.get_text().trim().to_owned()).or_default().push(id.to_owned());}}
                }
            }
            for c in doc.elements_named("character"){
                if let (Some(id),Some(class))=(c.find_attribute("id"),c.children_named("class").next()){profile_classes.insert(id.to_owned(),class.get_text().trim().to_owned());}
                if let (Some(id),Some(v))=(c.find_attribute("id"),c.children_named("specific_character").next()){
                    let v=v.get_text().trim();if !v.is_empty(){profiles.insert(id.to_owned(),v.to_owned());}
                }
            }
        }
        for (profile,id) in profiles{if let Some(v)=visuals.get(&id).cloned(){visuals.entry(profile).or_insert(v);}}
        for (profile,class) in profile_classes{
            if visuals.contains_key(&profile){continue;}
            if let Some(ids)=classes.get_mut(&class){ids.sort();ids.dedup();if let Some(v)=ids.iter().find_map(|id|visuals.get(id).cloned()){visuals.insert(profile,v);}}
        }
        println!("XRAY_CHARACTER_PROFILES: visual_ids={}",visuals.len());visuals
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn ampersands(){assert_eq!(repair_xml("A & B &amp; &#65; &#x41;"),("A &amp; B &amp; &#65; &#x41;".into(),1));}
    #[test]fn protected(){let s="<!-- & --> <![CDATA[A & B]]> <?x & ?>";assert_eq!(repair_xml(s),(s.into(),0));}
    #[test]fn xml_retry(){let (d,n)=parse_xml("<root><text>A & B</text></root>").unwrap();assert_eq!(n,1);assert_eq!(d.elements_named("text").next().unwrap().get_text(),"A & B");}
    #[test]fn no_structural_repair(){assert!(parse_xml("<root><broken></root>").is_err());}
}
