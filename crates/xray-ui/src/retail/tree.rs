//! Scoped authored window geometry, independent of the renderer.
//! The XML tree is immutable; only explicitly supported panels are drawn.
use super::{Layout,Picture,Rect};

impl Layout{
    /// Resolve a unique visible descendant of a named window. Identically
    /// named controls in other windows cannot shadow the desired control.
    pub fn scoped_anchor(&self,scope:&str,name:&str)->Option<Rect>{
        let parent=crate::core::unique_visible(&self.nodes,scope,None)?;
        let mut rows=self.nodes.iter().enumerate().filter(|(i,n)|n.name==name&&crate::core::within(&self.nodes,*i,parent)&&*i!=parent&&crate::core::absolute(&self.nodes,*i).is_some());
        let (id,_)=rows.next()?;if rows.next().is_some(){return None;}
        crate::core::absolute(&self.nodes,id)
    }
    pub fn scoped_picture(&self,scope:&str,name:&str)->Option<&Picture>{
        let parent=crate::core::unique_visible(&self.nodes,scope,None)?;
        let mut rows=self.pictures.iter().filter(|p|p.name==name&&crate::core::within(&self.nodes,p.node,parent));
        let p=rows.next()?;if rows.next().is_some(){return None;}Some(p)
    }
    /// For controls attached in engine code, first prefer a genuine child.
    /// A unique sibling can be attached by applying the parent origin once.
    pub(super) fn attached_geometry(&self,name:&str,parent:&str)->Option<Rect>{
        if self.nodes.iter().enumerate().any(|(i,n)|n.name==name&&n.visible&&n.rect.is_some()&&self.node_within(i,parent)){
            return self.scoped_anchor(parent,name);
        }
        let mut rows=self.nodes.iter().filter(|n|n.name==name&&n.visible&&n.rect.is_some());
        let n=rows.next()?;if rows.next().is_some(){return None;}
        let mut parents=self.nodes.iter().filter(|n|n.name==parent&&n.visible&&n.rect.is_some());
        let p=parents.next()?;if parents.next().is_some(){return None;}
        // XML siblings normally share a wrapper origin; use the local
        // child offset, not the already accumulated global offset.
        let local=n.rect?;
        let mut ancestors=Vec::new();let mut at=p.parent;
        while let Some(i)=at{ancestors.push(i);at=self.nodes.get(i)?.parent;}
        let mut at=n.parent;let mut shared=[0.;2];
        while let Some(i)=at{let a=self.nodes.get(i)?;if ancestors.contains(&i){shared=a.origin;break;}at=a.parent;}
        let r=Rect{x:p.origin[0]+n.origin[0]-shared[0],y:p.origin[1]+n.origin[1]-shared[1],..local};
        r.valid().then_some(r)
    }
    pub fn explicit_menu_rows(&self,page:&str)->Option<Vec<Rect>>{
        let entries=self.pages.get(page)?;
        entries.iter().map(|e|self.scoped_anchor(page,&e.name)).collect()
    }
    /// Determine whether a large static background belongs to a mode that
    /// should currently be shown. Unsupported upgrade windows stay hidden.
    pub fn inventory_art_visible(&self,p:&Picture,trade:bool,container:bool)->bool{
        let mut at=Some(p.node);
        while let Some(i)=at{
            let Some(n)=self.nodes.get(i)else{return false;};
            let key=n.name.to_ascii_lowercase();
            if key.contains("hint")||key.contains("upgrade")||
                key.contains("trade")&&!trade||
                (key.contains("deadbody")||key.contains("loot"))&&!container{return false;}
            at=n.parent;
        }
        true
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::retail::parse_layout;
    #[test]fn scoped_geometry_excludes_prototypes_and_hidden_rows(){
        let l=parse_layout("hud","<prototype><clock x='5' y='6' width='10' height='10'/></prototype><minimap x='20' y='30' width='200' height='200'><clock x='8' y='9' width='40' height='10'/><clock visible='0' x='1' y='2' width='3' height='4'/></minimap>").unwrap();
        assert_eq!(l.scoped_anchor("minimap","clock"),Some(Rect{x:28.,y:39.,w:40.,h:10.}));
    }
    #[test]fn ambiguous_scope_cannot_select_another_window(){
        let l=parse_layout("hud","<minimap><clock width='10' height='10'/></minimap><minimap><clock width='20' height='20'/></minimap>").unwrap();
        assert!(l.scoped_anchor("minimap","clock").is_none());assert!(l.anchor("clock").is_none());
    }
    #[test]fn attached_sibling_does_not_double_count_wrapper(){
        let l=parse_layout("talk","<root x='10' y='20'><frame x='30' y='40' width='100' height='100'/><list x='5' y='6' width='20' height='20'/></root>").unwrap();
        assert_eq!(l.attached_anchor("list","frame"),Some(Rect{x:45.,y:66.,w:20.,h:20.}));
    }
    #[test]fn explicit_menu_buttons_use_page_geometry(){
        let l=parse_layout("menu","<menu_main x='30' y='40'><btn name='a' caption='A' x='4' y='6' width='50' height='20'/><btn name='b' caption='B' x='5' y='30' width='50' height='20'/></menu_main>").unwrap();
        let rows=l.menu_rows("menu_main",2);assert_eq!((rows[0].x,rows[0].y,rows[1].y),(34.,46.,70.));
    }
    #[test]fn mode_specific_backgrounds(){
        let l=parse_layout("actor_menu","<trade_mode><bg width='100' height='100'><texture>ui/test</texture></bg></trade_mode><upgrade_mode><bg width='100' height='100'><texture>ui/test</texture></bg></upgrade_mode>").unwrap();
        assert!(!l.inventory_art_visible(&l.pictures[0],false,false));
        assert!(l.inventory_art_visible(&l.pictures[0],true,false));
        assert!(!l.inventory_art_visible(&l.pictures[1],true,true));
    }
}
