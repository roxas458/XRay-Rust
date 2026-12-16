//! Deterministic UI-only item placement; no change to inventory ownership.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Cell{pub id:u32,pub x:usize,pub y:usize,pub w:usize,pub h:usize}
pub fn pack(items:&[(u32,usize,usize)],columns:usize)->Vec<Cell>{
    let columns=columns.clamp(1,16);let mut used=vec![false;columns*1024];let mut out=Vec::new();
    for &(id,w,h) in items.iter().take(200){
        let w=w.clamp(1,columns);let h=h.clamp(1,16);
        'search:for y in 0..=1024-h{for x in 0..=columns-w{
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
    #[test]fn bounded(){let c=pack(&[(1,usize::MAX,0)],8);assert_eq!((c[0].w,c[0].h),(8,1));}
}
