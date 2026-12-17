//! Bounded independent partial-pose channels. The base locomotion clock
//! lives separately; each outgoing channel retains its own sample and fade.
use super::{Model,Sample,ClipKey};
use xray_game::skeleton::{Joint,PoseLayer,mix_layer};
#[derive(Clone)]
struct Channel{sample:Sample,weight:f32}
#[derive(Default)]
pub(super) struct Mixer{channels:Vec<Channel>}
fn fx_weight(power:f32,accrue:f32,falloff:f32,time:f32,duration:f32)->f32{
    if !time.is_finite()||!duration.is_finite()||duration<=0.{return 0.;}
    power*(time.max(0.)*accrue).min((duration-time).max(0.)*falloff).clamp(0.,1.)
}
fn desired_weight(model:&Model,s:&Sample)->f32{
    let Some(meta)=model.meta(s)else{return 1.;};
    if meta.flags&1==0{return meta.weight();}
    let ClipKey::Named(n,_)=&s.key else{return 0.;};
    let Some(clip)=model.named.get(n).filter(|c|c.valid())else{return 0.;};
    if s.wrap{return 0.;}
    let t=s.frame/clip.len().saturating_sub(1).max(1) as f32*clip.seconds;
    fx_weight(meta.weight(),meta.fade_rate(true),meta.fade_rate(false),t,clip.seconds)
}
fn approach(value:f32,target:f32,rate:f32,dt:f32)->f32{
    let step=rate*dt.clamp(0.,0.25);
    if value<target{(value+step).min(target)}else{(value-step).max(target)}
}
impl Mixer{
    pub(super) fn snapshot(&self,id:u32,model:&Model,current:Option<&ClipKey>)->Vec<xray_ui::SavedChannel>{
        self.channels.iter().filter_map(|c|{
            let ClipKey::Named(n,_)=&c.sample.key else{return None;};
            let clip=model.named.get(n).filter(|c|c.valid())?;
            let span=if c.sample.wrap{clip.len()}else{clip.len().saturating_sub(1).max(1)} as f32;
            let phase=(c.sample.frame/span).clamp(0.,if c.sample.wrap{1.-f32::EPSILON}else{1.});
            Some((id,n.clone(),phase,c.sample.wrap,c.weight,current==Some(&c.sample.key)))
        }).collect()
    }
    pub(super) fn restore(&mut self,model:&Model,rows:&[xray_ui::SavedChannel]){
        self.clear();
        for (index,(_,name,phase,wrap,weight,current)) in rows.iter().enumerate().take(4){
            let Some(clip)=model.named.get(name).filter(|c|c.valid())else{continue;};
            if !model.masks.contains_key(name){continue;}
            let span=if *wrap{clip.len()}else{clip.len().saturating_sub(1)} as f32;
            let epoch=if *current{0}else{u64::MAX-index as u64};
            self.channels.push(Channel{sample:Sample{key:ClipKey::Named(name.clone(),epoch),frame:phase*span,wrap:*wrap},weight:*weight});
        }
    }
    pub(super) fn active(&self)->bool{!self.channels.is_empty()}
    pub(super) fn clear(&mut self){self.channels.clear();}
    pub(super) fn update(&mut self,model:&Model,desired:Option<&Sample>,dt:f32){
        if !dt.is_finite()||dt<0.{return;}
        for c in &mut self.channels{
            let incoming=desired.is_some_and(|s|s.key==c.sample.key);
            let meta=model.meta(&c.sample);
            let target=desired.filter(|s|s.key==c.sample.key).map_or(0.,|s|desired_weight(model,s));
            // FX can already be in its falling envelope while still selected.
            let rate=meta.map_or(5.,|m|m.fade_rate(incoming&&target>=c.weight));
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
            let weight=approach(0.,desired_weight(model,s),meta.map_or(5.,|m|m.fade_rate(true)),dt);
            if weight>0.{self.channels.push(Channel{sample:s.clone(),weight});}
        }
    }
    pub(super) fn pose(&self,model:&Model,base:&Sample)->Option<Vec<Joint>>{
        let mut pose=model.bone_pose(base).or_else(||model.rig.as_ref().map(|r|r.bind_pose()))?;
        for c in &self.channels{
            let ClipKey::Named(name,_)=&c.sample.key else{continue;};
            let Some(mask)=model.masks.get(name)else{continue;};
            let Some(target)=model.bone_pose(&c.sample)else{continue;};
            let _=mix_layer(&mut pose,&PoseLayer{pose:&target,weight:c.weight,mask:Some(mask)});
        }Some(pose)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn channels_overlap_and_retire_independently(){
        use xray_game::skeleton::{BoneClip,Rig,MotionMeta};
        use glam::{Mat4,Vec3};
        let rig=Rig::new(vec![None,Some(0)],&[Mat4::IDENTITY.to_cols_array(),Mat4::from_translation(Vec3::Y).to_cols_array()],vec![]).unwrap();
        let base=rig.bind_pose();
        let make_clip=||super::super::Clip{frames:vec![],bones:Some(BoneClip{frames:vec![base.clone(),base.clone()]}),seconds:1.};
        let model=Model{rest:vec![],clips:[None,None,None],named:[("a".into(),make_clip()),("b".into(),make_clip())].into_iter().collect(),rig:Some(rig),
            masks:[("a".into(),vec![1.,0.]),("b".into(),vec![0.,1.])].into_iter().collect(),
            metadata:[("a".into(),MotionMeta{accrue:2.,falloff:1.,..Default::default()}),("b".into(),MotionMeta{accrue:4.,falloff:8.,..Default::default()})].into_iter().collect()};
        let a=Sample{key:ClipKey::Named("a".into(),0),frame:0.,wrap:true};let b=Sample{key:ClipKey::Named("b".into(),1),frame:0.,wrap:true};
        let mut mixer=Mixer::default();mixer.update(&model,Some(&a),0.25);
        mixer.update(&model,Some(&b),0.1);
        assert_eq!(mixer.channels.len(),2);
        assert!((mixer.channels[0].weight-0.4).abs()<0.0001);
        assert!((mixer.channels[1].weight-0.4).abs()<0.0001);
        assert!(mixer.channels[0].sample.frame>0.);
        let rows=mixer.snapshot(7,&model,Some(&b.key));let mut restored=Mixer::default();restored.restore(&model,&rows);
        assert_eq!(restored.channels.len(),2);assert_eq!(restored.channels[1].sample.key,ClipKey::Named("b".into(),0));assert!((restored.channels[0].weight-0.4).abs()<0.0001);
        mixer.update(&model,None,0.25);assert_eq!(mixer.channels.len(),1);
        mixer.update(&model,None,0.25);assert!(!mixer.active());
    }
    #[test]fn fx_envelope_is_zero_at_clip_ends(){
        assert_eq!(fx_weight(0.8,4.,4.,0.,1.),0.);
        assert!((fx_weight(0.8,4.,4.,0.5,1.)-0.8).abs()<0.0001);
        assert_eq!(fx_weight(0.8,4.,4.,1.,1.),0.);
    }
    #[test]fn independent_fade_rates_are_bounded(){
        assert_eq!(approach(0.,1.,2.,0.1),0.2);
        assert_eq!(approach(0.8,0.,4.,0.25),0.);
        assert_eq!(approach(0.8,1.,25.,0.25),1.);
    }
}
