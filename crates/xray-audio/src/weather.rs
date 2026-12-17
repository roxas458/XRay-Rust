//! Bounded preview interpolation of authored environmental keyframes.
pub const DAY:f32=86400.;
#[derive(Clone,Debug)]
pub struct Keyframe{
    pub time:f32,pub sky_texture:String,pub clouds_texture:String,pub clouds:[f32;4],pub sky:[f32;3],pub fog:[f32;3],pub fog_density:f32,pub fog_distance:f32,
    pub ambient:[f32;3],pub hemi:[f32;3],pub sun:[f32;3],pub direction:[f32;3],pub rain:f32,pub sun_shafts:f32,pub sounds:Vec<String>,
}
#[derive(Clone,Copy,Debug)]
pub struct Sample{
    pub sky:[f32;3],pub fog:[f32;3],pub fog_density:f32,pub fog_distance:f32,
    pub ambient:[f32;3],pub hemi:[f32;3],pub sun:[f32;3],pub direction:[f32;3],pub rain:f32,pub sun_shafts:f32,pub key:usize,pub previous:usize,pub next:usize,pub blend:f32,pub clouds:[f32;4],
}
pub struct Cycle{pub name:String,keys:Vec<Keyframe>,channels:std::collections::BTreeMap<u32,Vec<crate::ambient::Channel>>}
fn lerp(a:f32,b:f32,t:f32)->f32{a+(b-a)*t}
fn vec_lerp(a:[f32;3],b:[f32;3],t:f32)->[f32;3]{std::array::from_fn(|i|lerp(a[i],b[i],t))}
impl Cycle{
    pub fn new(name:String,mut keys:Vec<Keyframe>)->Result<Self,String>{
        if keys.len()<2||keys.len()>1024||keys.iter().any(|k|!k.time.is_finite()||!(0.0..DAY).contains(&k.time)||
            k.sky.iter().chain(&k.clouds).chain(&k.fog).chain(&k.ambient).chain(&k.hemi).chain(&k.sun).chain(&k.direction).any(|x|!x.is_finite()||x.abs()>1000.)||
            !k.fog_density.is_finite()||!k.fog_distance.is_finite()||!k.rain.is_finite()||!k.sun_shafts.is_finite()||k.sounds.len()>64){return Err("invalid weather cycle".into());}
        keys.sort_by(|a,b|a.time.total_cmp(&b.time));
        if keys.windows(2).any(|w|w[0].time==w[1].time){return Err("duplicate weather time".into());}
        Ok(Self{name,keys,channels:Default::default()})
    }
    pub fn keys(&self)->&[Keyframe]{&self.keys}
    pub fn set_channels(&mut self,time:f32,channels:Vec<crate::ambient::Channel>){if self.keys.iter().any(|k|k.time==time){self.channels.insert(time.to_bits(),channels);}}
    pub fn channels(&self,key:usize)->&[crate::ambient::Channel]{self.keys.get(key).and_then(|k|self.channels.get(&k.time.to_bits())).map_or(&[],Vec::as_slice)}
    pub fn sample(&self,time:f32)->Sample{
        let t=if time.is_finite(){time.rem_euclid(DAY)}else{0.};
        let next=self.keys.partition_point(|k|k.time<=t)%self.keys.len();
        let prev=(next+self.keys.len()-1)%self.keys.len();
        let a=&self.keys[prev];let b=&self.keys[next];
        let f=(t-a.time).rem_euclid(DAY)/(b.time-a.time).rem_euclid(DAY);
        let mut direction=vec_lerp(a.direction,b.direction,f);
        let norm=direction.iter().map(|x|x*x).sum::<f32>().sqrt();
        if norm>0.0001{for x in &mut direction{*x/=norm;}}else{direction=[0.,-1.,0.];}
        let color=|a,b|vec_lerp(a,b,f).map(|x|x.clamp(0.,2.));
        Sample{sky:color(a.sky,b.sky),fog:color(a.fog,b.fog),ambient:color(a.ambient,b.ambient),hemi:color(a.hemi,b.hemi),sun:color(a.sun,b.sun),direction,
            fog_density:lerp(a.fog_density.clamp(0.,1.),b.fog_density.clamp(0.,1.),f),
            fog_distance:lerp(a.fog_distance.clamp(10.,10000.),b.fog_distance.clamp(10.,10000.),f),rain:lerp(a.rain.clamp(0.,1.),b.rain.clamp(0.,1.),f),sun_shafts:lerp(a.sun_shafts.clamp(0.,4.),b.sun_shafts.clamp(0.,4.),f),key:if f<0.5{prev}else{next},previous:prev,next,blend:f,clouds:std::array::from_fn(|i|lerp(a.clouds[i],b.clouds[i],f).clamp(0.,2.))}
    }
}
pub struct Clock{seconds:f32,rate:f32}
impl Clock{
    pub fn new(hour:f32,rate:f32)->Result<Self,String>{
        if !hour.is_finite()||!(0.0..24.).contains(&hour)||!rate.is_finite()||!(0.0..=3600.).contains(&rate){return Err("invalid game clock".into());}
        Ok(Self{seconds:hour*3600.,rate})
    }
    pub fn seconds(&self)->f32{self.seconds}
    pub fn advance(&mut self,dt:f32){if dt.is_finite()&&dt>=0.{self.seconds=(self.seconds+dt.min(0.25)*self.rate).rem_euclid(DAY);}}
    pub fn skip_hour(&mut self){self.seconds=(self.seconds+3600.).rem_euclid(DAY);}
}
#[cfg(test)]
mod tests{
    use super::*;
    fn key(time:f32,value:f32)->Keyframe{Keyframe{time,sky_texture:String::new(),clouds_texture:String::new(),clouds:[0.;4],sky:[value;3],fog:[value;3],fog_density:0.5,fog_distance:100.,ambient:[value;3],hemi:[value;3],sun:[value;3],direction:[0.,-1.,0.],rain:value,sun_shafts:value,sounds:vec![]}}
    #[test]fn sky_wrap(){let c=Cycle::new("x".into(),vec![key(3600.,0.),key(82800.,1.)]).unwrap();let s=c.sample(0.);assert_eq!((s.previous,s.next),(1,0));assert!((s.blend-0.5).abs()<0.0001);}
    #[test]fn hemi_interpolates_separately(){let mut a=key(0.,0.);let mut b=key(43200.,1.);a.hemi=[0.2;3];b.hemi=[0.4;3];let c=Cycle::new("x".into(),vec![a,b]).unwrap();let s=c.sample(21600.);assert_eq!(s.ambient,[0.5;3]);assert!((s.hemi[0]-0.3).abs()<0.0001);}
    #[test]fn authored_shafts_interpolate_and_wrap(){
        let mut a=key(3600.,0.);let mut b=key(82800.,1.);
        a.sun_shafts=0.;b.sun_shafts=2.;
        let c=Cycle::new("x".into(),vec![a,b]).unwrap();
        assert_eq!(c.sample(0.).sun_shafts,1.);
        assert_eq!(c.sample(3600.).sun_shafts,0.);
        let mut invalid=key(0.,0.);invalid.sun_shafts=f32::NAN;
        assert!(Cycle::new("x".into(),vec![invalid,key(3600.,1.)]).is_err());
    }
    #[test]fn extreme_finite_weather_inputs_do_not_overflow(){
        let mut a=key(0.,0.);let mut b=key(43200.,1.);
        a.fog_distance=-f32::MAX;b.fog_distance=f32::MAX;
        a.rain=-f32::MAX;b.rain=f32::MAX;
        let c=Cycle::new("x".into(),vec![a,b]).unwrap();
        assert_eq!(c.sample(0.).fog_distance,10.);
        assert_eq!(c.sample(21600.).fog_distance,5005.);
        assert_eq!(c.sample(21600.).rain,0.5);
    }
    #[test]fn midpoint(){let c=Cycle::new("x".into(),vec![key(0.,0.),key(43200.,1.)]).unwrap();assert_eq!(c.sample(21600.).sky,[0.5;3]);}
    #[test]fn midnight(){let c=Cycle::new("x".into(),vec![key(3600.,1.),key(82800.,0.)]).unwrap();assert_eq!(c.sample(0.).rain,0.5);}
    #[test]fn duplicate(){assert!(Cycle::new("x".into(),vec![key(0.,0.),key(0.,1.)]).is_err());}
    #[test]fn clock_wrap(){let mut c=Clock::new(23.99,60.).unwrap();c.skip_hour();assert!(c.seconds()<3600.);}
    #[test]fn bad_clock(){assert!(Clock::new(f32::NAN,60.).is_err());}
}


impl Clock{
    pub fn restore_seconds(&mut self,value:f32)->Result<(),String>{
        if !value.is_finite()||!(0.0..DAY).contains(&value){return Err("invalid saved time".into());}
        self.seconds=value;Ok(())
    }
}


#[derive(Clone,Debug)]
pub struct LocalEnvironment{
    pub position:[f32;3],pub radius:f32,pub power:f32,pub distance:f32,pub fog:[f32;3],pub density:f32,
    pub ambient:[f32;3],pub sky:[f32;3],pub hemi:[f32;3],pub flags:u16,
}
impl LocalEnvironment{
    pub fn valid(&self)->bool{
        self.radius.is_finite()&&self.radius>0.&&self.radius<=10000.&&self.power.is_finite()&&self.power>=0.&&
        self.position.iter().chain(&self.fog).chain(&self.ambient).chain(&self.sky).chain(&self.hemi).all(|x|x.is_finite()&&x.abs()<1.0e6)&&self.distance.is_finite()&&self.density.is_finite()
    }
    pub fn weight(&self,p:[f32;3])->f32{
        if !self.valid()||p.iter().any(|x|!x.is_finite()){return 0.;}
        let d=self.position.iter().zip(p).map(|(a,b)|(a-b).powi(2)).sum::<f32>().sqrt();
        (1.-d/self.radius).clamp(0.,1.)*self.power.min(32.)
    }
}
/// Bounded weighted preview blend, not a byte-for-byte retail mixer.
pub fn local_sample(mut s:Sample,p:[f32;3],mods:&[LocalEnvironment])->Sample{
    // One weight calculation per authored volume, preserving independent
    // normalization for each flag and the existing weighted blend.
    let mut sums=[s.fog_distance,s.fog_density];let mut weights=[1f32;6];
    let mut colors=[s.fog,s.sky,s.ambient,s.hemi];
    for m in mods.iter().take(4096){
        let w=m.weight(p);if w<=0.{continue;}
        for (i,(flag,value)) in [(1,m.distance.clamp(10.,10000.)),(4,m.density.clamp(0.,1.))].into_iter().enumerate(){
            if m.flags&flag!=0{sums[i]+=value*w;weights[i]+=w;}
        }
        for (i,(flag,value)) in [(2,m.fog),(16,m.sky),(8,m.ambient),(32,m.hemi)].into_iter().enumerate(){
            if m.flags&flag!=0{for k in 0..3{colors[i][k]+=value[k]*w;}weights[i+2]+=w;}
        }
    }
    s.fog_distance=(sums[0]/weights[0]).clamp(10.,10000.);
    s.fog_density=(sums[1]/weights[1]).clamp(0.,1.);
    for (i,c) in colors.iter_mut().enumerate(){for v in c{*v=(*v/weights[i+2]).clamp(0.,2.);}}
    s.fog=colors[0];s.sky=colors[1];s.ambient=colors[2];s.hemi=colors[3];
    s
}
#[cfg(test)]
mod local_tests{
    use super::*;
    #[test]fn local_blend_respects_independent_flags(){
        let s=Sample{sky:[0.5;3],fog:[0.4;3],fog_density:0.2,fog_distance:200.,ambient:[0.2;3],hemi:[0.3;3],sun:[1.;3],direction:[0.,-1.,0.],rain:0.,sun_shafts:0.,key:0,previous:0,next:1,blend:0.,clouds:[1.;4]};
        let m=LocalEnvironment{position:[0.;3],radius:10.,power:1.,distance:100.,fog:[0.;3],density:0.8,ambient:[0.6;3],sky:[1.;3],hemi:[0.;3],flags:1|8};
        let r=local_sample(s,[0.;3],&[m]);
        assert_eq!(r.fog_distance,150.);assert_eq!(r.ambient,[0.4;3]);assert_eq!(r.fog,s.fog);assert_eq!(r.fog_density,s.fog_density);assert_eq!(r.hemi,s.hemi);assert_eq!(r.sky,s.sky);
    }
    #[test]fn distance_weight(){let m=LocalEnvironment{position:[0.;3],radius:10.,power:1.,distance:100.,fog:[0.;3],density:0.,ambient:[0.;3],sky:[0.;3],hemi:[0.;3],flags:1};assert_eq!(m.weight([5.,0.,0.]),0.5);assert_eq!(m.weight([11.,0.,0.]),0.);}
}
