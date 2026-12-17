use xray_audio::{Bank,Footsteps,weather::{Cycle,Clock,Sample},playback::Audio};
pub struct EnvironmentView{
    cycle:Cycle,clock:Clock,bank:Bank,audio:Option<Audio>,steps:Footsteps,
    surface_bank:Bank,surface_steps:xray_audio::surface_steps::SurfaceSteps,
    step:Option<String>,interaction:Option<String>,voice:Option<String>,timer:f32,index:usize,ambient:xray_audio::ambient::Scheduler,volume:f32,modifiers:Vec<xray_audio::weather::LocalEnvironment>,observer:[f32;3],sky:Option<super::sky::SkyAssets>,
}
/// CPU-only decoded environment; no thread-affine audio device.
pub struct PreparedEnvironment{
    cycle:Cycle,clock:Clock,bank:Bank,surface_bank:Bank,surface_steps:xray_audio::surface_steps::SurfaceSteps,
    step:Option<String>,interaction:Option<String>,voice:Option<String>,modifiers:Vec<xray_audio::weather::LocalEnvironment>,sky:Option<super::sky::SkyAssets>,
}
impl PreparedEnvironment{
    pub fn activate(self)->EnvironmentView{
        let mut view=EnvironmentView::new(self.cycle,self.clock,self.bank,self.step,self.interaction,self.voice);
        view.surface_bank=self.surface_bank;view.surface_steps=self.surface_steps;view.modifiers=self.modifiers;view.sky=self.sky;view
    }
}
impl EnvironmentView{
    pub fn into_prepared(self)->Result<PreparedEnvironment,String>{
        if self.audio.is_some(){return Err("cannot transfer active audio device".into());}
        Ok(PreparedEnvironment{cycle:self.cycle,clock:self.clock,bank:self.bank,surface_bank:self.surface_bank,surface_steps:self.surface_steps,step:self.step,interaction:self.interaction,voice:self.voice,modifiers:self.modifiers,sky:self.sky})
    }
    pub fn enable_audio(&mut self){
        if self.audio.is_none(){self.audio=match Audio::new(){Ok(a)=>Some(a),Err(e)=>{eprintln!("Audio unavailable: {e}; continuing silently");None}};}
    }
    pub fn new(cycle:Cycle,clock:Clock,bank:Bank,step:Option<String>,interaction:Option<String>,voice:Option<String>)->Self{
        let mut view=Self::new_silent(cycle,clock,bank,step,interaction,voice);view.enable_audio();view
    }
    pub fn new_silent(cycle:Cycle,clock:Clock,bank:Bank,step:Option<String>,interaction:Option<String>,voice:Option<String>)->Self{
        Self{cycle,clock,bank,audio:None,steps:Footsteps::default(),surface_bank:Bank::new(8*1024*1024),surface_steps:Default::default(),step,interaction,voice,timer:0.,index:0,ambient:Default::default(),volume:0.65,modifiers:Vec::new(),observer:[0.;3],sky:None}
    }
    pub fn weather_keys(&self)->&[xray_audio::weather::Keyframe]{self.cycle.keys()}
    pub fn sample(&self)->Sample{xray_audio::weather::local_sample(self.cycle.sample(self.clock.seconds()),self.observer,&self.modifiers)}
    pub(super) fn global_ambient(&self)->[f32;3]{self.cycle.sample(self.clock.seconds()).ambient}
    pub(super) fn ambient_probes(&self,p:[f32;3])->[[[f32;4];2];8]{
        crate::gi::select_probes(&self.modifiers,p)
    }
    pub fn set_sky(&mut self,assets:super::sky::SkyAssets){self.sky=Some(assets);}
    pub(super) fn take_sky(&mut self)->Option<super::sky::SkyAssets>{self.sky.take()}
    pub fn set_modifiers(&mut self,mods:Vec<xray_audio::weather::LocalEnvironment>){self.modifiers=mods;}
    pub fn set_observer(&mut self,p:[f32;3]){self.observer=p;}
    pub fn install_surface_steps(&mut self,mut rows:std::collections::BTreeMap<u16,Vec<String>>,mut cache:impl FnMut(&mut Bank,&str)->Result<(),String>){
        let mut bank=Bank::new(8*1024*1024);let mut attempted=std::collections::BTreeSet::new();
        for clips in rows.values_mut(){
            clips.retain(|key|{
                if attempted.insert(key.clone()){let _=cache(&mut bank,key);}
                bank.get(key).is_some()
            });
        }
        rows.retain(|_,clips|!clips.is_empty());
        self.surface_steps=xray_audio::surface_steps::SurfaceSteps::new(rows);self.surface_bank=bank;
        println!("XRAY_SURFACE_STEPS: materials={}; clips={}; bytes={}",self.surface_steps.len(),self.surface_bank.len(),self.surface_bank.bytes());
    }
    pub fn advance(&mut self,dt:f32,eye:[f32;3],yaw:f32,feet:[f32;3],grounded:bool){
        self.advance_with_surface(dt,eye,yaw,feet,grounded,||None);
    }
    pub fn advance_with_surface(&mut self,dt:f32,eye:[f32;3],yaw:f32,feet:[f32;3],grounded:bool,material:impl FnOnce()->Option<u16>){
        if !dt.is_finite()||dt<0.||eye.iter().any(|v|!v.is_finite())||!yaw.is_finite(){return;}
        let dt=dt.min(0.25);
        self.observer=eye;self.clock.advance(dt);
        let sample=self.sample();
        if let Some(audio)=self.audio.as_mut(){
            audio.listener(eye,yaw);
            if self.steps.update(feet,grounded){
                if let Some(key)=self.step.as_deref(){let _=audio.play(&self.bank,key,None,0.25*f64::from(self.volume));}
                else if let Some(key)=self.surface_steps.next(material()){let _=audio.play(&self.surface_bank,key,None,0.25*f64::from(self.volume));}
            }
            let channels=self.cycle.channels(sample.key);
            let events=self.ambient.advance(dt,eye,channels,|key|self.bank.get(key).is_some());
            for event in events{let _=audio.play_ranged(&self.bank,&event.sound,Some(event.position),0.25*f64::from(self.volume),event.max_distance);}
            if !channels.is_empty(){self.timer=0.;return;}
            self.timer-=dt;
            if self.timer<=0.{
                self.timer=8.;
                let sounds=&self.cycle.keys()[sample.key].sounds;
                if !sounds.is_empty(){
                    let key=&sounds[self.index%sounds.len()];self.index=self.index.wrapping_add(1);
                    if self.bank.get(key).is_none(){self.timer=0.25;return;}
                    let angle=self.index as f32*2.399963;
                    let p=[eye[0]+angle.cos()*12.,eye[1]+1.,eye[2]+angle.sin()*12.];
                    let _=audio.play(&self.bank,key,Some(p),0.25*f64::from(self.volume));
                }
            }
        }
    }
    pub fn action(&mut self,voice:bool,position:[f32;3]){
        if let (Some(a),Some(key))=(self.audio.as_mut(),if voice{self.voice.as_deref()}else{self.interaction.as_deref()}){
            let _=a.play(&self.bank,key,Some(position),0.35*f64::from(self.volume));
        }
    }
    pub fn skip_hour(&mut self){self.clock.skip_hour();}
    pub fn title(&self)->String{
        let seconds=self.clock.seconds() as u32;
        format!("XRay-Rust {} | {} | {:02}:{:02} | rain {:.0}% | T +1h / J sound / K voice",env!("CARGO_PKG_VERSION"),self.cycle.name,seconds/3600,seconds%3600/60,self.sample().rain*100.)
    }
}


impl EnvironmentView{
    pub(super) fn seconds(&self)->f32{self.clock.seconds()}
    pub(super) fn cycle_name(&self)->&str{&self.cycle.name}
    pub(super) fn restore_time(&mut self,time:f32)->Result<(),String>{self.clock.restore_seconds(time)?;self.ambient.reset();self.steps=Footsteps::default();self.surface_steps.reset();self.timer=0.;Ok(())}
    pub(super) fn set_volume(&mut self,volume:f32){if volume.is_finite(){self.volume=volume.clamp(0.,1.);}}
}

impl EnvironmentView{
    pub(super) fn ui_sound(&mut self,bank:&Bank,key:&str){if let Some(a)=self.audio.as_mut(){let _=a.play(bank,key,None,0.45*f64::from(self.volume));}}
    pub(super) fn menu_audio(&mut self,bank:&Bank,music:Option<&str>,click:Option<&str>,active:bool,changed:bool){
        if let Some(a)=self.audio.as_mut(){a.menu(bank,music,click,active,changed,f64::from(self.volume)*0.45);}
    }
}
