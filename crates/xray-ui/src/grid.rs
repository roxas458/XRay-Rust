//! Deterministic UI-only item placement; no change to inventory ownership.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Cell{pub id:u32,pub x:usize,pub y:usize,pub w:usize,pub h:usize}
pub fn pack(items:&[(u32,usize,usize)],columns:usize)->Vec<Cell>{
    let columns=columns.clamp(1,16);let rows=items.iter().take(200).map(|v|v.2.clamp(1,16)).sum::<usize>().clamp(1,1024);let mut used=vec![false;columns*rows];let mut out=Vec::new();let mut seen=std::collections::BTreeSet::new();
    for &(id,w,h) in items.iter().take(200){
        if !seen.insert(id){continue;}
        let w=w.clamp(1,columns);let h=h.clamp(1,16);
        if h>rows{continue;}
        'search:for y in 0..=rows-h{for x in 0..=columns-w{
            if (y..y+h).any(|yy|(x..x+w).any(|xx|used[yy*columns+xx])){continue;}
            for yy in y..y+h{for xx in x..x+w{used[yy*columns+xx]=true;}}
            out.push(Cell{id,x,y,w,h});break 'search;
        }}
    }out
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn no_overlap(){let c=pack(&[(1,2,2),(2,1,1),(3,2,1)],3);assert_eq!(c[0],Cell{id:1,x:0,y:0,w:2,h:2});assert_eq!(c[1].x,2);assert_eq!(c[2].y,2);}
    #[test]fn duplicate_ids_do_not_create_duplicate_cells(){let c=pack(&[(1,1,1),(1,2,2),(2,1,1)],3);assert_eq!(c.len(),2);assert_eq!(c[1].x,1);}
    #[test]fn bounded(){let c=pack(&[(1,usize::MAX,0)],8);assert_eq!((c[0].w,c[0].h),(8,1));}
}

pub fn move_before(order:&mut Vec<u32>,id:u32,target:u32){
    if id==target||!order.contains(&target){return;}
    if let Some(i)=order.iter().position(|v|*v==id){order.remove(i);if let Some(j)=order.iter().position(|v|*v==target){order.insert(j,id);}}
}
#[cfg(test)]
mod reorder_tests{use super::*;#[test]fn stable_reorder(){let mut v=vec![1,2,3];move_before(&mut v,3,1);assert_eq!(v,vec![3,1,2]);move_before(&mut v,3,99);assert_eq!(v,vec![3,1,2]);}}

 
/// Responsive inventory geometry, measured in egui logical points.
pub fn columns_for_width(width:f32)->usize{
    if !width.is_finite()||width<=0. {return 1;}
    ((width/92.).floor() as usize).clamp(1,8)
}
#[cfg(test)]
mod responsive_tests{
    use super::*;
    #[test]fn narrow_and_wide_grids_are_bounded(){
        assert_eq!(columns_for_width(80.),1);
        assert_eq!(columns_for_width(400.),4);
        assert_eq!(columns_for_width(2000.),8);
        assert_eq!(columns_for_width(f32::NAN),1);
    }
    #[test]fn multi_cell_items_fit_narrow_view(){
        let cells=pack(&[(1,3,2),(2,1,1)],1);
        assert_eq!(cells[0].w,1);
        assert_eq!(cells[1].y,2);
    }
}

/// Group only identities with equal presentation keys. None denotes a unique
/// item, and input order determines group order and the default representative.
pub fn display_groups<K:Ord>(items:impl IntoIterator<Item=(u32,Option<K>)>)->Vec<Vec<u32>>{
    let mut groups:Vec<Vec<u32>>=Vec::new();
    let mut by_key=std::collections::BTreeMap::<K,usize>::new();
    let mut seen=std::collections::BTreeSet::new();
    for (id,key) in items{
        if !seen.insert(id){continue;}
        if let Some(key)=key{
            if let Some(&index)=by_key.get(&key){groups[index].push(id);continue;}
            by_key.insert(key,groups.len());
        }
        groups.push(vec![id]);
    }
    groups
}
pub fn representative(group:&[u32],selected:Option<u32>)->Option<u32>{
    selected.filter(|id|group.contains(id)).or_else(||group.first().copied())
}
#[cfg(test)]
mod grouping_tests{
    use super::*;
    #[test]fn stable_groups_keep_unique_identities(){
        assert_eq!(display_groups([(3,Some("a")),(2,None),(1,Some("a")),(3,Some("b")),(4,None)]),vec![vec![3,1],vec![2],vec![4]]);
    }
    #[test]fn selection_stays_within_stack(){
        assert_eq!(representative(&[5,7],Some(7)),Some(7));
        assert_eq!(representative(&[5,7],Some(9)),Some(5));
        assert_eq!(representative(&[],None),None);
    }
}
