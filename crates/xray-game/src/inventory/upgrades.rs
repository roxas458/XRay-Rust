//! Load configuration-defined modification graphs. Execution is separate
//! and requires an explicit service adapter and supported effect data.
use std::collections::{BTreeMap,BTreeSet,VecDeque};
use super::Inventory;

const MAX_GROUPS:usize=256;
const MAX_NODES:usize=1024;
const MAX_LIST:usize=128;
const MAX_TEXT:usize=4096;
const MAX_LAYOUT_BYTES:usize=512*1024;
const MAX_TOTAL_BYTES:usize=16*1024*1024;

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct UpgradeGroup{pub elements:Vec<String>}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct UpgradeNode{
    pub effect_section:String,
    pub next_groups:Vec<String>,
    /// Opaque authored identifiers and arguments, not executable scripts.
    pub callbacks:BTreeMap<String,String>,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct UpgradeLayout{
    pub roots:Vec<String>,
    pub groups:BTreeMap<String,UpgradeGroup>,
    pub nodes:BTreeMap<String,UpgradeNode>,
}
fn clean(s:&str)->&str{s.split(';').next().unwrap_or("").trim().trim_matches('"')}
fn id(s:&str)->Result<String,String>{
    let s=clean(s);
    if s.is_empty()||s.len()>256||!s.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'_'|b'-'|b'.')){
        return Err("invalid upgrade reference".into());
    }
    Ok(s.to_owned())
}
fn list(s:&str)->Result<Vec<String>,String>{
    let s=clean(s);if s.is_empty(){return Ok(Vec::new());}
    let mut result=Vec::new();let mut unique=BTreeSet::new();
    for token in s.split(','){
        let name=id(token)?;
        if result.len()>=MAX_LIST||!unique.insert(name.clone()){return Err("duplicate or oversized upgrade list".into());}
        result.push(name);
    }
    Ok(result)
}
impl UpgradeLayout{
    /// Resolve only references reachable from the supplied item definition.
    /// The caller provides its existing configuration resolver and section
    /// existence check. Malformed graphs fail without modifying inventory.
    pub fn from_config(
        roots:&str,
        mut read:impl FnMut(&str,&str)->Option<String>,
        mut exists:impl FnMut(&str)->bool,
    )->Result<Self,String>{
        let roots=list(roots)?;
        if roots.is_empty(){return Err("empty upgrade layout".into());}
        let mut layout=Self{roots:roots.clone(),groups:BTreeMap::new(),nodes:BTreeMap::new()};
        let mut pending=VecDeque::from(roots);
        let mut scheduled:BTreeSet<String>=pending.iter().cloned().collect();
        let mut membership=BTreeMap::<String,String>::new();let mut metadata_bytes=0usize;
        while let Some(group)=pending.pop_front(){
            if !exists(&group){return Err(format!("missing upgrade group {group}"));}
            let elements=list(&read(&group,"elements").ok_or_else(||format!("missing elements in {group}"))?)?;
            if elements.is_empty(){return Err(format!("empty upgrade group {group}"));}
            for node in &elements{
                if layout.nodes.len()>=MAX_NODES||membership.insert(node.clone(),group.clone()).is_some(){
                    return Err("duplicate or oversized upgrade nodes".into());
                }
                if !exists(node){return Err(format!("missing upgrade node {node}"));}
                let effect_section=id(&read(node,"section").ok_or_else(||format!("missing effect section in {node}"))?)?;
                if !exists(&effect_section){return Err(format!("missing upgrade effect section {effect_section}"));}
                let next_groups=list(&read(node,"effects").unwrap_or_default())?;
                for next in &next_groups{
                    if scheduled.insert(next.clone()){
                        if scheduled.len()>MAX_GROUPS{return Err("upgrade group budget exceeded".into());}
                        pending.push_back(next.clone());
                    }
                }
                let mut callbacks=BTreeMap::new();
                for key in ["precondition_functor","precondition_parameter","effect_functor","effect_parameter","prereq_functor","prereq_params","prereq_tooltip_functor"]{
                    if let Some(value)=read(node,key){
                        if value.len()>MAX_TEXT{return Err("upgrade callback metadata exceeds budget".into());}
                        metadata_bytes=metadata_bytes.saturating_add(key.len()+value.len());
                        if metadata_bytes>MAX_LAYOUT_BYTES{return Err("upgrade metadata budget exceeded".into());}
                        callbacks.insert(key.to_owned(),value);
                    }
                }
                layout.nodes.insert(node.clone(),UpgradeNode{effect_section,next_groups,callbacks});
            }
            layout.groups.insert(group,UpgradeGroup{elements});
        }
        layout.validate()?;
        Ok(layout)
    }
    /// Kahn traversal over group dependencies. No recursive descent or
    /// unbounded traversal of cyclic configurations.
    pub fn validate(&self)->Result<(),String>{
        if self.roots.is_empty()||self.roots.len()>MAX_LIST||self.groups.len()>MAX_GROUPS||self.nodes.len()>MAX_NODES||self.estimated_bytes()>MAX_LAYOUT_BYTES{
            return Err("upgrade layout budget exceeded".into());
        }
        let mut incoming:BTreeMap<&str,usize>=self.groups.keys().map(|g|(g.as_str(),0)).collect();
        let mut edges=BTreeMap::<&str,BTreeSet<&str>>::new();
        let mut members=BTreeSet::new();
        let mut roots=BTreeSet::new();
        for root in &self.roots{
            if !self.groups.contains_key(root)||!roots.insert(root.as_str()){return Err("invalid upgrade root".into());}
        }
        for (group,g) in &self.groups{
            if g.elements.is_empty()||g.elements.len()>MAX_LIST{return Err("invalid upgrade group".into());}
            let children=edges.entry(group.as_str()).or_default();
            for node in &g.elements{
                if !members.insert(node.as_str()){return Err("duplicate upgrade node membership".into());}
                let n=self.nodes.get(node).ok_or("missing upgrade node")?;
                if n.next_groups.len()>MAX_LIST||n.callbacks.len()>7||n.callbacks.values().any(|v|v.len()>MAX_TEXT){
                    return Err("invalid upgrade node metadata".into());
                }
                for child in &n.next_groups{
                    let degree=incoming.get_mut(child.as_str()).ok_or("missing dependent group")?;
                    if children.insert(child.as_str()){*degree+=1;}
                }
            }
        }
        if members.len()!=self.nodes.len(){return Err("orphan upgrade node".into());}
        let mut reachable=BTreeSet::new();let mut queue=VecDeque::new();
        queue.extend(roots.iter().copied());
        while let Some(group)=queue.pop_front(){
            if reachable.insert(group){queue.extend(edges[group].iter().copied());}
        }
        if reachable.len()!=self.groups.len(){return Err("unreachable upgrade group".into());}
        let mut queue:VecDeque<&str>=incoming.iter().filter_map(|(&g,&n)|(n==0).then_some(g)).collect();
        let mut visited=0;
        while let Some(group)=queue.pop_front(){
            visited+=1;
            for &child in &edges[group]{
                let degree=incoming.get_mut(child).ok_or("missing upgrade group")?;
                *degree-=1;if *degree==0{queue.push_back(child);}
            }
        }
        if visited!=self.groups.len(){return Err("cyclic upgrade layout".into());}
        Ok(())
    }
    // Approximate storage including bounded map and vector entry overhead.
    fn estimated_bytes(&self)->usize{
        let mut n=0usize;
        let mut add=|s:&str|{n=n.saturating_add(s.len()).saturating_add(96);};
        for r in &self.roots{add(r);}
        for (key,g) in &self.groups{add(key);for x in &g.elements{add(x);}}
        for (key,node) in &self.nodes{
            add(key);add(&node.effect_section);for x in &node.next_groups{add(x);}
            for (key,value) in &node.callbacks{add(key);add(value);}
        }
        n
    }
}
impl Inventory{
    pub fn install_upgrade_layout(&mut self,section:&str,layout:UpgradeLayout)->Result<(),String>{
        if self.definition(section).is_none(){return Err("unknown item definition".into());}
        layout.validate()?;
        if !self.installed_upgrades.is_empty()&&self.items.values().any(|i|i.section==section&&self.installed_upgrades.contains_key(&i.id)){return Err("cannot replace an installed modification layout".into());}
        if self.upgrade_rules.contains_key(section){return Err("cannot replace a layout with registered rules".into());}
        let used=self.upgrade_layouts.iter().filter(|(key,_)|key.as_str()!=section)
            .fold(0usize,|sum,(_,v)|sum.saturating_add(v.estimated_bytes()));
        if used.saturating_add(layout.estimated_bytes())>MAX_TOTAL_BYTES{return Err("inventory upgrade layout budget exceeded".into());}
        self.upgrade_layouts.insert(section.to_owned(),std::sync::Arc::new(layout));Ok(())
    }
    pub fn upgrade_layout(&self,section:&str)->Option<&UpgradeLayout>{self.upgrade_layouts.get(section).map(|v|v.as_ref())}
    pub fn upgrade_layout_count(&self)->usize{self.upgrade_layouts.len()}
}

#[cfg(test)]
mod tests{
    use super::*;
    fn layout(cycle:bool,missing:bool)->Result<UpgradeLayout,String>{
        let data=BTreeMap::from([
            (("root","elements"),"choice_a, choice_b"),
            (("choice_a","section"),"effect_a"),
            (("choice_a","effects"),"next"),
            (("choice_a","effect_functor"),"custom.callback"),
            (("choice_b","section"),"effect_b"),
            (("next","elements"),"choice_c"),
            (("choice_c","section"),"effect_c"),
            (("choice_c","effects"),if cycle{"root"}else{""}),
        ]);
        UpgradeLayout::from_config("root",|s,k|data.get(&(s,k)).map(|v|v.to_string()),|s|!missing||s!="effect_c")
    }
    #[test]fn authored_links_and_callback_metadata_are_preserved(){
        let g=layout(false,false).unwrap();
        assert_eq!(g.groups.len(),2);assert_eq!(g.nodes.len(),3);
        assert_eq!(g.nodes["choice_a"].next_groups,vec!["next".to_owned()]);
        assert_eq!(g.nodes["choice_a"].callbacks["effect_functor"],"custom.callback");
        assert!(!g.nodes["choice_b"].callbacks.contains_key("effect_functor"));
    }
    #[test]fn cyclic_and_missing_references_fail(){assert!(layout(true,false).is_err());assert!(layout(false,true).is_err());}
    #[test]fn duplicate_list_entries_fail(){assert!(UpgradeLayout::from_config("g,g",|_,_|None,|_|true).is_err());}
}
