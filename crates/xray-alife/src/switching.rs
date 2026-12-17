//! Server-side online/offline admission policy. World motion and renderer
//! allocation stay with Simulation and its clients.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct SwitchProfile{enter:f32,leave:f32}
impl Default for SwitchProfile{fn default()->Self{Self{enter:80.,leave:100.}}}
impl SwitchProfile{
    /// X-Ray uses distance*(1-factor) and distance*(1+factor).
    pub fn from_authored(distance:f32,factor:f32)->Result<Self,String>{
        if !distance.is_finite()||distance<=0.||distance>100_000.||!factor.is_finite()||!(0.0..1.0).contains(&factor){
            return Err("invalid ALife switch distance/factor".into());
        }
        Ok(Self{enter:distance*(1.-factor),leave:distance*(1.+factor)})
    }
    pub fn enter(self)->f32{self.enter}
    pub fn leave(self)->f32{self.leave}
}
#[derive(Clone,Copy,Debug)]
pub(super) struct Candidate{pub index:usize,pub id:u32,pub online:bool,pub distance:f32}
#[derive(Default,Debug)]
pub(super) struct Transitions{pub entering:Vec<usize>,pub leaving:Vec<usize>}
/// Make decisions from one coherent observation. Stable IDs break equal
/// distance ties; the admission cap is a local CPU/physics budget, not retail.
pub(super) fn plan(profile:SwitchProfile,rows:impl IntoIterator<Item=Candidate>,admissions:usize)->Transitions{
    let mut enter=Vec::new();let mut leave=Vec::new();
    for row in rows{
        if !row.distance.is_finite()||row.distance<0.{continue;}
        if row.online{
            if row.distance>profile.leave{leave.push((row.id,row.index));}
        }else if row.distance<=profile.enter{enter.push((row.distance,row.id,row.index));}
    }
    enter.sort_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    leave.sort_unstable();
    Transitions{entering:enter.into_iter().take(admissions).map(|(_,_,i)|i).collect(),leaving:leave.into_iter().map(|(_,i)|i).collect()}
}
#[cfg(test)]
mod tests{
    use super::*;
    fn row(index:usize,id:u32,online:bool,distance:f32)->Candidate{Candidate{index,id,online,distance}}
    #[test]fn authored_thresholds_and_boundaries(){
        let p=SwitchProfile::from_authored(100.,0.2).unwrap();
        assert!((p.enter()-80.).abs()<1e-4);assert!((p.leave()-120.).abs()<1e-4);
        let t=plan(p,[row(0,1,false,80.),row(1,2,false,81.),row(2,3,true,p.leave()),row(3,4,true,121.)],8);
        assert_eq!(t.entering,vec![0]);assert_eq!(t.leaving,vec![3]);
    }
    #[test]fn stable_admission_budget_and_invalid_distance(){
        let t=plan(SwitchProfile::default(),[row(0,9,false,10.),row(1,2,false,10.),row(2,1,false,5.),row(3,3,true,f32::NAN),row(4,4,true,101.)],2);
        assert_eq!(t.entering,vec![2,1]);assert_eq!(t.leaving,vec![4]);
        assert!(SwitchProfile::from_authored(0.,0.1).is_err());assert!(SwitchProfile::from_authored(100.,1.).is_err());
    }
}
