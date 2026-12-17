//! Bounded independent partial-pose channels. The base locomotion clock
//! lives separately; each outgoing channel retains its own sample and fade.
use super::{Model,Sample,ClipKey};
use xray_game::skeleton::{Joint,PoseLayer,evaluate_layers};
#[derive(Clone)]
struct Channel{sample:Sample,weight:f32}
#[derive(Default)]
pub(super) struct Mixer{channels:Vec<Channel>}
fn approach(value:f32,target:f32,rate:f32,dt:f32)->f32{
    let step=rate*dt.clamp(0.,0.25);
    if value<target{(value+step).min(target)}else{(value-step).max(target)}
}
impl Mixer{
    pub(super) fn active(&self)->bool{!self.channels.is_empty()}
    pub(super) fn clear(&mut self){self.channels.clear();}
    pub(super) fn update(&mut self,model:&Model,desired:Option<&Sample>,dt:f32){
        if !dt.is_finite()||dt<0.{return;}
        for c in &mut self.channels{
            let incoming=desired.is_some_and(|s|s.key==c.sample.key);
            let meta=model.meta(&c.sample);
            let rate=meta.map_or(5.,|m|m.fade_rate(incoming));
            let target=if incoming{meta.map_or(1.,|m|m.weight())}else{0.};
            c.weight=approach(c.weight,target,rate,dt);
            if let Some(s)=desired.filter(|s|s.key==c.sample.key){c.sample=s.clone();}
            else if let ClipKey::Named(n,_)=&c.sample.key{
                if let Some(clip)=model.named.get(n).filter(|c|c.valid()){
                    let span=if c.sample.wrap{clip.len()}else{clip.len().saturating_sub(1)} as f32;
                    let next=c.sample.frame+dt*span/clip.seconds;
                    c.sample.frame=if c.sample.wrap&&span>0.{next.rem_euclid(span)}else{next.min(span)};
                }
            }
        }
        self.channels.retain(|c|c.weight>0.);
        if let Some(s)=desired.filter(|s|!self.channels.iter().any(|c|c.sample.key==s.key)){
            if self.channels.len()>=4{self.channels.remove(0);}
            let meta=model.meta(s);
            let weight=approach(0.,meta.map_or(1.,|m|m.weight()),meta.map_or(5.,|m|m.fade_rate(true)),dt);
            if weight>0.{self.channels.push(Channel{sample:s.clone(),weight});}
        }
    }
    pub(super) fn pose(&self,model:&Model,base:&Sample)->Option<Vec<Joint>>{
        let mut pose=model.bone_pose(base).or_else(||model.rig.as_ref().map(|r|r.bind_pose()))?;
        for c in &self.channels{
            let ClipKey::Named(name,_)=&c.sample.key else{continue;};
            let Some(mask)=model.masks.get(name)else{continue;};
            let Some(target)=model.bone_pose(&c.sample)else{continue;};
            pose=evaluate_layers(&pose,&[PoseLayer{pose:&target,weight:c.weight,mask:Some(mask)}])?;
        }Some(pose)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn independent_fade_rates_are_bounded(){
        assert_eq!(approach(0.,1.,2.,0.1),0.2);
        assert_eq!(approach(0.8,0.,4.,0.25),0.);
        assert_eq!(approach(0.8,1.,25.,0.25),1.);
    }
}
