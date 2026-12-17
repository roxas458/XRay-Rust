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
impl Installation{
    /// Apply the same bounded gameplay include resolution for character
    /// definitions and dialogue binding. Do not silently drop malformed files.
    pub(super) fn character_document(&self,path:&str,data:&[u8])->Result<XmlDocument,String>{
        let source=XmlEngineSource::decode(data).map_err(err)?;
        if !source.lines().any(|l|l.trim_start().starts_with("#include")){return parse_xml(&source).map(|(d,_)|d);}
        let logical=path.replace('/',"\\").to_ascii_lowercase();
        let expanded=super::story::expand_dialog(&logical,&mut |p|{
            if p==logical{Ok(source.clone())}else{XmlEngineSource::decode(&self.read(p,8*1024*1024)?).map_err(err)}
        },&mut Default::default(),&mut 0,0)?;
        parse_xml(&expanded).map(|(d,_)|d)
    }
}
/// Profiles can refer to a specific-character ID instead of containing a
/// model themselves. Resolve exact authored IDs only, never invent a model.
impl Installation{
    pub(super) fn character_visuals(&self)->(BTreeMap<String,String>,BTreeMap<String,Vec<(String,String)>>,BTreeMap<String,String>,BTreeMap<String,xray_alife::character::Identity>,BTreeMap<String,xray_alife::character::Requirements>){
        let mut requirements=BTreeMap::new();let mut records=BTreeMap::new();let mut conflicting=std::collections::BTreeSet::new();
        let mut record_classes=BTreeMap::<String,Vec<String>>::new();
        let mut profile_records=BTreeMap::<String,(Vec<String>,xray_alife::character::Requirements,Option<String>)>::new();
        let mut conflicting_profiles=std::collections::BTreeSet::new();
        let mut visuals=BTreeMap::new();let mut profiles=BTreeMap::<String,String>::new();let mut classes=BTreeMap::<String,Vec<String>>::new();let mut profile_classes=BTreeMap::<String,Vec<String>>::new();let mut used=0usize;
        let mut paths=self.search.list_files().iter().map(|a|a.get_logical_path().as_str().to_owned()).filter(|p|{
            let p=p.replace('/',"\\").to_ascii_lowercase();
            p.starts_with("configs\\gameplay\\")&&p.ends_with(".xml")&&(p.contains("character_desc")||p.contains("npc_profile"))
        }).collect::<Vec<_>>();
        paths.sort();
        for path in paths.into_iter().take(128){
            let Ok(bytes)=self.read(&path,8*1024*1024) else{continue;};
            used+=bytes.len();if used>32*1024*1024{break;}
            let doc=match self.character_document(&path,&bytes){
                Ok(doc)=>doc,Err(e)=>{eprintln!("XRAY_CHARACTER_XML_SKIP: {path}: {e}");continue;}
            };
            println!("XRAY_CHARACTER_XML: {path}; specific={}; profiles={}",doc.elements_named("specific_character").count(),doc.elements_named("character").count());
            for c in doc.elements_named("specific_character"){
                let Some(id)=c.find_attribute("id").filter(|s|!s.trim().is_empty())else{continue;};
                if conflicting.contains(id){continue;}
                let field=|tag: &str|c.children_named(tag).next().map(|v|v.get_text().trim().to_owned()).filter(|v|!v.is_empty());
                let record=xray_alife::character::Identity{
                    specific_id:id.to_owned(),profile_id:String::new(),name_key:field("name"),
                    community:field("community"),rank:field("rank").and_then(|v|v.parse().ok()),
                    reputation:field("reputation").and_then(|v|v.parse().ok()),
                    no_random:c.find_attribute("no_random").is_some_and(|v|v.trim()=="1"),
                    team_default:c.find_attribute("team_default").is_some_and(|v|v.trim()=="1"),
                    visual:field("visual"),mechanic:field("mechanic_mode").is_some_and(|v|v=="1"),npc_config:field("npc_config"),
                };
                let mut names=c.children_named("class").flat_map(|c|class_names(c.get_text())).collect::<Vec<_>>();names.sort();names.dedup();
                if records.get(id).is_some_and(|old|old!=&record)||record_classes.get(id).is_some_and(|old|old!=&names){
                    records.remove(id);visuals.remove(id);record_classes.remove(id);conflicting.insert(id.to_owned());continue;
                }
                if let Some(v)=&record.visual{visuals.insert(id.to_owned(),v.clone());}
                record_classes.insert(id.to_owned(),names);
                records.insert(id.to_owned(),record);
            }
            for c in doc.elements_named("character"){
                let Some(id)=c.find_attribute("id").filter(|v|!v.trim().is_empty())else{continue;};
                if conflicting_profiles.contains(id){continue;}
                let mut names=c.children_named("class").flat_map(|c|class_names(c.get_text())).collect::<Vec<_>>();
                names.sort();names.dedup();
                let number=|tag: &str|c.children_named(tag).next().and_then(|v|v.get_text().trim().parse::<i32>().ok());
                let req=xray_alife::character::Requirements{rank:number("rank"),reputation:number("reputation")};
                let mut choices=c.children_named("specific_character");
                let alias=match choices.next(){
                    Some(v) if !v.get_text().trim().is_empty()&&choices.next().is_none()=>Some(v.get_text().trim().to_owned()),
                    Some(_)=>{profile_records.remove(id);conflicting_profiles.insert(id.to_owned());continue;},
                    None=>None,
                };
                insert_profile_record(&mut profile_records,&mut conflicting_profiles,id,(names,req,alias));
            }
        }
        for (id,names) in record_classes{
            if records.get(&id).is_some_and(|r|r.eligible_for_class()){
                for class in names{classes.entry(class).or_default().push(id.clone());}
            }
        }
        for (id,(names,req,alias)) in profile_records{
            requirements.insert(id.clone(),req);
            if let Some(specific)=alias{profiles.insert(id,specific);}else{profile_classes.insert(id,names);}
        }
        println!("XRAY_CHARACTER_CONFLICTS: specific={}; profiles={}",conflicting.len(),conflicting_profiles.len());
        let mut pools=BTreeMap::new();
        for (profile,names) in profile_classes{
            // Preserve explicit identities; match each declared class token.
            if visuals.contains_key(&profile)||profiles.contains_key(&profile){continue;}
            if names.is_empty(){eprintln!("XRAY_CHARACTER_PROFILE_SKIP: {profile}: no explicit specific ID or class");continue;}
            let mut pool=names.iter().filter_map(|class|classes.get(class)).flatten().filter_map(|id|visuals.get(id).map(|v|(id.clone(),v.clone()))).collect::<Vec<_>>();
            pool.sort();pool.dedup();
            if !pool.is_empty(){pools.insert(profile,pool);}
        }
        println!("XRAY_CHARACTER_PROFILES: visual_ids={}; class_pools={}; pool_visuals={}",visuals.len(),pools.len(),pools.values().map(Vec::len).sum::<usize>());(visuals,pools,profiles,records,requirements)
    }
}
fn insert_profile_record<T:PartialEq>(records:&mut BTreeMap<String,T>,conflicts:&mut std::collections::BTreeSet<String>,id:&str,record:T){
    if conflicts.contains(id){return;}
    if records.get(id).is_some_and(|old|old!=&record){records.remove(id);conflicts.insert(id.to_owned());}
    else{records.insert(id.to_owned(),record);}
}
fn class_names(value:&str)->std::vec::IntoIter<String>{
    value.split(|c:char|c==','||c.is_ascii_whitespace()).map(str::trim).filter(|s|!s.is_empty()).take(64).map(str::to_owned).collect::<Vec<_>>().into_iter()
}
/// Stable per-agent class selection, without replacing an explicit identity.
pub(super) fn select_character(exact:&BTreeMap<String,String>,pools:&BTreeMap<String,Vec<(String,String)>>,aliases:&BTreeMap<String,String>,profile:&str,id:u32)->Option<(String,String)>{
    let profile=profile.trim().trim_matches('"');
    let specific=aliases.get(profile).map_or(profile,String::as_str);
    exact.get(specific).map(|v|(specific.to_owned(),v.clone())).or_else(||{
        let pool=pools.get(profile)?;
        if pool.is_empty(){return None;}
        let mixed=id.wrapping_mul(0x9e3779b9);let mixed=mixed^(mixed>>16);
        pool.get((mixed as usize)%pool.len()).cloned()
    })
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn conflicting_profiles_never_reenter_catalog(){let mut m=BTreeMap::new();let mut c=std::collections::BTreeSet::new();insert_profile_record(&mut m,&mut c,"p",1);insert_profile_record(&mut m,&mut c,"p",1);assert_eq!(m.get("p"),Some(&1));insert_profile_record(&mut m,&mut c,"p",2);insert_profile_record(&mut m,&mut c,"p",1);assert!(!m.contains_key("p")&&c.contains("p"));}
    #[test]fn authored_class_list_keeps_each_token(){assert_eq!(class_names("stalker, veteran elite").collect::<Vec<_>>(),vec!["stalker","veteran","elite"]);}
    #[test]fn class_selection_is_stable_and_exact_wins(){
        let exact=BTreeMap::from([("named".into(),"unique.ogf".into())]);
        let pools=BTreeMap::from([("class".into(),vec![("a".into(),"a.ogf".into()),("b".into(),"b.ogf".into()),("c".into(),"c.ogf".into())]),("named".into(),vec![("wrong".into(),"wrong.ogf".into())])]);
        let aliases=BTreeMap::from([("profile".into(),"named".into())]);
        let select=|p:&str,id|select_character(&exact,&pools,&aliases,p,id);
        assert_eq!(select("named",1),Some(("named".into(),"unique.ogf".into())));
        assert_eq!(select("profile",1),select("named",1));
        let selected=(0..32).filter_map(|id|select("class",id)).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(selected.len(),3);assert_eq!(select("class",17),select("class",17));
        assert!(select("missing",0).is_none());
    }
    #[test]fn ampersands(){assert_eq!(repair_xml("A & B &amp; &#65; &#x41;"),("A &amp; B &amp; &#65; &#x41;".into(),1));}
    #[test]fn protected(){let s="<!-- & --> <![CDATA[A & B]]> <?x & ?>";assert_eq!(repair_xml(s),(s.into(),0));}
    #[test]fn xml_retry(){let (d,n)=parse_xml("<root><text>A & B</text></root>").unwrap();assert_eq!(n,1);assert_eq!(d.elements_named("text").next().unwrap().get_text(),"A & B");}
    #[test]fn no_structural_repair(){assert!(parse_xml("<root><broken></root>").is_err());}
}


/// Translation-only recovery: retry complete authored string entries independently
/// if the enclosing XML is malformed. Do not repair structural profile/dialog XML.
pub(super) fn translation_entries(text:&str)->Result<(Vec<(String,String)>,usize,usize),String>{
    let extract=|doc:&XmlDocument|doc.elements_named("string").filter_map(|s|{
        Some((s.find_attribute("id")?.to_owned(),s.children_named("text").next()?.get_text().to_owned()))
    }).collect::<Vec<_>>();
    if let Ok((doc,repaired))=parse_xml(text){return Ok((extract(&doc),repaired,0));}
    let mut result=Vec::new();let mut repaired=0;let mut skipped=0;let mut rest=text;
    while let Some(at)=rest.find("<string"){
        rest=&rest[at..];
        if !rest.as_bytes().get(7).is_some_and(|b|b.is_ascii_whitespace()){rest=&rest[7..];continue;}
        let Some(end)=rest.find("</string>") else{break;};
        let piece=&rest[..end+9];rest=&rest[end+9..];
        if piece.len()>256*1024{skipped+=1;continue;}
        let wrapped=format!("<string_table>{piece}</string_table>");
        match parse_xml(&wrapped){
            Ok((doc,n))=>{let rows=extract(&doc);if rows.len()==1{result.extend(rows);repaired+=n;}else{skipped+=1;}},
            Err(_)=>skipped+=1,
        }
        if result.len()+skipped>=100_000{break;}
    }
    if result.is_empty(){return Err("no recoverable translation entries".into());}
    Ok((result,repaired,skipped))
}
#[cfg(test)]
mod translation_tests{
    use super::*;
    #[test]fn retains_valid_entries(){let (v,_,skipped)=translation_entries("<string_table><string id=\"a\"><text>OK</text></string><string id=\"b\"><text>< 5</text></string><string id=\"c\"><text>Fine</text></string></string_table>").unwrap();assert_eq!(v.len(),2);assert_eq!(skipped,1);}
}
