use kira::{manager::{AudioManager,AudioManagerSettings,backend::DefaultBackend},spatial::{scene::{SpatialSceneHandle,SpatialSceneSettings},emitter::{EmitterHandle,EmitterSettings},listener::{ListenerHandle,ListenerSettings}},sound::{PlaybackState,static_sound::StaticSoundHandle},tween::Tween};
use crate::Bank;

pub struct Audio{manager:AudioManager<DefaultBackend>,scene:SpatialSceneHandle,listener:ListenerHandle,listener_position:Option<[f32;3]>,voices:Vec<(StaticSoundHandle,Option<EmitterHandle>)>,menu:Option<StaticSoundHandle>,menu_key:Option<String>}
fn vector(p:[f32;3])->mint::Vector3<f32>{mint::Vector3{x:p[0],y:p[1],z:-p[2]}}
impl Audio{
    pub fn new()->Result<Self,String>{
        let mut manager=AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()).map_err(|e|format!("{e:?}"))?;
        let mut scene=manager.add_spatial_scene(SpatialSceneSettings::default()).map_err(|e|format!("{e:?}"))?;
        let listener=scene.add_listener(vector([0.;3]),mint::Quaternion{v:mint::Vector3{x:0.,y:0.,z:0.},s:1.},ListenerSettings::default()).map_err(|e|format!("{e:?}"))?;
        Ok(Self{manager,scene,listener,listener_position:None,voices:Vec::new(),menu:None,menu_key:None})
    }
    pub fn listener(&mut self,p:[f32;3],yaw:f32){
        if !yaw.is_finite()||p.iter().any(|v|!v.is_finite()){return;}
        self.listener_position=Some(p);
        self.listener.set_position(vector(p),Tween::default());
        // Reflect retail Z into the audio scene. Kira's identity listener faces -Z;
        // retail yaw zero faces -Z before reflection, hence PI - yaw here.
        let (s,c)=((std::f32::consts::PI-yaw)*0.5).sin_cos();
        self.listener.set_orientation(mint::Quaternion{v:mint::Vector3{x:0.,y:s,z:0.},s:c},Tween::default());
        self.voices.retain(|(v,_)|v.state()!=PlaybackState::Stopped);
    }
    pub fn play(&mut self,bank:&Bank,key:&str,position:Option<[f32;3]>,volume:f64)->Result<(),String>{
        self.play_ranged(bank,key,position,volume,60.)
    }
    pub fn play_ranged(&mut self,bank:&Bank,key:&str,position:Option<[f32;3]>,volume:f64,range:f32)->Result<(),String>{
        if !volume.is_finite()||!range.is_finite()||!(2.0..=600.).contains(&range)||position.is_some_and(|p|p.iter().any(|v|!v.is_finite())){return Err("invalid sound parameters".into());}
        if volume<=0.||position.is_some_and(|p|!crate::in_listener_range(self.listener_position,p,range)){return Ok(());}
        self.voices.retain(|(v,_)|v.state()!=PlaybackState::Stopped);
        if self.voices.len()>=24{return Err("preview voice limit reached".into());}
        let sound=bank.get(key).ok_or("sound not cached")?;
        let emitter=if let Some(p)=position{Some(self.scene.add_emitter(vector(p),EmitterSettings::default().distances((1.,range))).map_err(|e|format!("{e:?}"))?)}else{None};
        let mut data=sound.volume(volume.clamp(0.,0.5));
        if let Some(e)=&emitter{data=data.output_destination(e);}
        let handle=self.manager.play(data).map_err(|e|format!("{e:?}"))?;
        self.voices.push((handle,emitter));Ok(())
    }
}

impl Audio{
    pub fn menu(&mut self,bank:&Bank,music:Option<&str>,click:Option<&str>,active:bool,changed:bool,volume:f64){
        if !active||self.menu_key.as_deref()!=music{if let Some(mut h)=self.menu.take(){h.stop(Tween::default());}self.menu_key=None;}
        if !active||!volume.is_finite(){return;}
        self.menu_key=music.map(str::to_owned);
        if self.menu.as_ref().is_none_or(|h|h.state()==PlaybackState::Stopped){
            self.menu=music.and_then(|k|bank.get(k)).and_then(|d|self.manager.play(d.volume(volume.clamp(0.,0.5))).ok());
        }
        if let Some(h)=self.menu.as_mut(){h.set_volume(volume.clamp(0.,0.5),Tween::default());}
        if changed{if let Some(k)=click{let _=self.play(bank,k,None,volume);}}
    }
}
