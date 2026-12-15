use kira::{manager::{AudioManager,AudioManagerSettings,backend::DefaultBackend},spatial::{scene::{SpatialSceneHandle,SpatialSceneSettings},emitter::{EmitterHandle,EmitterSettings},listener::{ListenerHandle,ListenerSettings}},sound::{PlaybackState,static_sound::StaticSoundHandle},tween::Tween};
use crate::Bank;

pub struct Audio{manager:AudioManager<DefaultBackend>,scene:SpatialSceneHandle,listener:ListenerHandle,voices:Vec<(StaticSoundHandle,Option<EmitterHandle>)>}
fn vector(p:[f32;3])->mint::Vector3<f32>{mint::Vector3{x:p[0],y:p[1],z:-p[2]}}
impl Audio{
    pub fn new()->Result<Self,String>{
        let mut manager=AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()).map_err(|e|format!("{e:?}"))?;
        let mut scene=manager.add_spatial_scene(SpatialSceneSettings::default()).map_err(|e|format!("{e:?}"))?;
        let listener=scene.add_listener(vector([0.;3]),mint::Quaternion{v:mint::Vector3{x:0.,y:0.,z:0.},s:1.},ListenerSettings::default()).map_err(|e|format!("{e:?}"))?;
        Ok(Self{manager,scene,listener,voices:Vec::new()})
    }
    pub fn listener(&mut self,p:[f32;3],yaw:f32){
        self.listener.set_position(vector(p),Tween::default());
        let (s,c)=(yaw*0.5).sin_cos();
        self.listener.set_orientation(mint::Quaternion{v:mint::Vector3{x:0.,y:s,z:0.},s:c},Tween::default());
        self.voices.retain(|(v,_)|v.state()!=PlaybackState::Stopped);
    }
    pub fn play(&mut self,bank:&Bank,key:&str,position:Option<[f32;3]>,volume:f64)->Result<(),String>{
        self.voices.retain(|(v,_)|v.state()!=PlaybackState::Stopped);
        if self.voices.len()>=24{return Err("preview voice limit reached".into());}
        let sound=bank.get(key).ok_or("sound not cached")?;
        let emitter=if let Some(p)=position{Some(self.scene.add_emitter(vector(p),EmitterSettings::default().distances((1.,60.))).map_err(|e|format!("{e:?}"))?)}else{None};
        let mut data=sound.volume(volume.clamp(0.,0.5));
        if let Some(e)=&emitter{data=data.output_destination(e);}
        let handle=self.manager.play(data).map_err(|e|format!("{e:?}"))?;
        self.voices.push((handle,emitter));Ok(())
    }
}
