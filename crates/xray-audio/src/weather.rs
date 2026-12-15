//! Bounded preview interpolation of authored environmental keyframes.
pub const DAY:f32=86400.;
#[derive(Clone,Debug)]
pub struct Keyframe{
    pub time:f32,pub sky:[f32;3],pub fog:[f32;3],pub fog_density:f32,pub fog_distance:f32,
    pub ambient:[f32;3],pub sun:[f32;3],pub direction:[f32;3],pub rain:f32,pub sounds:Vec<String>,
}
#[derive(Clone,Copy,Debug)]
pub struct Sample{
    pub sky:[f32;3],pub fog:[f32;3],pub fog_density:f32,pub fog_distance:f32,
    pub ambient:[f32;3],pub sun:[f32;3],pub direction:[f32;3],pub rain:f32,pub key:usize,
}
pub struct Cycle{pub name:String,keys:Vec<Keyframe>}
fn lerp(a:f32,b:f32,t:f32)->f32{a+(b-a)*t}
fn vec_lerp(a:[f32;3],b:[f32;3],t:f32)->[f32;3]{std::array::from_fn(|i|lerp(a[i],b[i],t))}
impl Cycle{
    pub fn new(name:String,mut keys:Vec<Keyframe>)->Result<Self,String>{
        if keys.len()<2||keys.len()>1024||keys.iter().any(|k|!k.time.is_finite()||!(0.0..DAY).contains(&k.time)||
            k.sky.iter().chain(&k.fog).chain(&k.ambient).chain(&k.sun).chain(&k.direction).any(|x|!x.is_finite()||x.abs()>1000.)||
            !k.fog_density.is_finite()||!k.fog_distance.is_finite()||!k.rain.is_finite()||k.sounds.len()>64){return Err("invalid weather cycle".into());}
        keys.sort_by(|a,b|a.time.total_cmp(&b.time));
        if keys.windows(2).any(|w|w[0].time==w[1].time){return Err("duplicate weather time".into());}
        Ok(Self{name,keys})
    }
    pub fn keys(&self)->&[Keyframe]{&self.keys}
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
        Sample{sky:color(a.sky,b.sky),fog:color(a.fog,b.fog),ambient:color(a.ambient,b.ambient),sun:color(a.sun,b.sun),direction,
            fog_density:lerp(a.fog_density,b.fog_density,f).clamp(0.,1.),
            fog_distance:lerp(a.fog_distance,b.fog_distance,f).clamp(10.,10000.),rain:lerp(a.rain,b.rain,f).clamp(0.,1.),key:if f<0.5{prev}else{next}}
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
    fn key(time:f32,value:f32)->Keyframe{Keyframe{time,sky:[value;3],fog:[value;3],fog_density:0.5,fog_distance:100.,ambient:[value;3],sun:[value;3],direction:[0.,-1.,0.],rain:value,sounds:vec![]}}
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
