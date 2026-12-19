//! Bounded authored local lights, independent of GPU backend.
//! A forward consumer currently uses these records; they can also feed a
//! future deferred lighting pass without reinterpreting level assets.
pub const MAX_LEVEL_LIGHTS:usize=4096;
pub const ACTIVE_LIGHTS:usize=8;
#[derive(Clone,Copy,Debug)]
pub struct LocalLight{
    pub position:[f32;3],pub color:[f32;3],pub range:f32,
    pub direction:[f32;3],pub cone:Option<[f32;2]>,
    pub attenuation:[f32;3],
}
impl LocalLight{
    pub fn validated(mut self)->Option<Self>{
        if !self.valid(){return None;}
        self.color=self.color.map(|x|x.min(4.));
        if self.cone.is_some(){
            let len=self.direction.iter().map(|x|x*x).sum::<f32>().sqrt();
            self.direction=self.direction.map(|x|x/len);
        }else{self.direction=[0.,-1.,0.];}
        Some(self)
    }
    pub fn valid(&self)->bool{
        self.position.iter().all(|v|v.is_finite()&&v.abs()<1.0e6)&&
        self.color.iter().all(|v|v.is_finite()&&*v>=0.)&&self.color.iter().any(|v|*v>0.)&&
        self.range.is_finite()&&(0.1..=300.).contains(&self.range)&&
        self.attenuation.iter().all(|v|v.is_finite()&&(0.0..=10000.).contains(v))&&
        self.cone.is_none_or(|[inner,outer]|inner.is_finite()&&outer.is_finite()&&inner>=0.&&outer>=inner&&outer>0.001&&outer<=std::f32::consts::PI&&
            self.direction.iter().all(|v|v.is_finite()&&v.abs()<=10.)&&self.direction.iter().map(|v|v*v).sum::<f32>()>0.0001)
    }
    fn score(&self,eye:[f32;3])->f32{
        let d=self.position.iter().zip(eye).map(|(a,b)|(a-b).powi(2)).sum::<f32>().sqrt();
        let outside=(d-self.range).max(0.);
        if outside>35.{return -1.;}
        self.color.iter().copied().fold(0.,f32::max).min(4.)/(1.+d/self.range+outside*0.2)
    }
    fn packed(&self)->[[f32;4];4]{
        let [inner,outer]=self.cone.unwrap_or([0.,0.]);
        [[self.position[0],self.position[1],self.position[2],self.range],
        [self.color[0],self.color[1],self.color[2],if self.cone.is_some(){1.}else{0.}],
        [self.direction[0],self.direction[1],self.direction[2],(outer*0.5).cos()],
        [self.attenuation[0],self.attenuation[1],self.attenuation[2],(inner*0.5).cos()]]
    }
}
/// Fixed uniform layout; unused entries have zero range. Select only nearby
/// lights, with deterministic tie-breaking in original file order.
pub type PackedLights=[[[f32;4];4];ACTIVE_LIGHTS];
fn rank(lights:&[LocalLight],eye:[f32;3],previous:&[usize;ACTIVE_LIGHTS])->[usize;ACTIVE_LIGHTS]{
    let mut selected=[(-1.0_f32,usize::MAX);ACTIVE_LIGHTS];
    if eye.iter().all(|v|v.is_finite()){
        for (i,l) in lights.iter().take(MAX_LEVEL_LIGHTS).enumerate(){
            if !l.valid(){continue;}
            let mut score=l.score(eye);
            // Hysteresis only affects ranking, never emitted light power or
            // spatial eligibility. Stable level-light indices are retained
            // for the lifetime of this scene.
            if score>0.&&previous.contains(&i){score*=1.10;}
            if score<=selected[ACTIVE_LIGHTS-1].0{continue;}
            if let Some(j)=selected.iter().position(|v|score>v.0){
                for k in (j+1..ACTIVE_LIGHTS).rev(){selected[k]=selected[k-1];}
                selected[j]=(score,i);
            }
        }
    }
    selected.map(|v|v.1)
}
fn pack(lights:&[LocalLight],ids:[usize;ACTIVE_LIGHTS])->PackedLights{
    std::array::from_fn(|i|lights.get(ids[i]).and_then(|l|l.validated()).map_or([[0.;4];4],|l|l.packed()))
}
pub fn select(lights:&[LocalLight],eye:[f32;3])->PackedLights{pack(lights,rank(lights,eye,&[usize::MAX;ACTIVE_LIGHTS]))}
pub struct LightSelection{previous:[usize;ACTIVE_LIGHTS]}
impl Default for LightSelection{fn default()->Self{Self{previous:[usize::MAX;ACTIVE_LIGHTS]}}}
impl LightSelection{
    pub fn update(&mut self,lights:&[LocalLight],eye:[f32;3])->PackedLights{
        self.previous=rank(lights,eye,&self.previous);pack(lights,self.previous)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn light(x:f32)->LocalLight{LocalLight{position:[x,0.,0.],color:[1.;3],range:5.,direction:[0.,0.,1.],cone:None,attenuation:[1.,0.,0.]}}
    #[test]fn light_hysteresis_retains_near_tie_but_releases_ineligible_light(){
        let mut lights=vec![light(0.);9];
        for (i,l) in lights.iter_mut().enumerate(){l.color=[1.+i as f32*0.001;3];}
        let mut selected=LightSelection::default();selected.update(&lights,[0.;3]);
        assert!(!selected.previous.contains(&0));
        lights[0].color=[1.03;3];selected.update(&lights,[0.;3]);assert!(!selected.previous.contains(&0));
        lights[0].color=[1.5;3];selected.update(&lights,[0.;3]);assert!(selected.previous.contains(&0));
        lights[0].position=[1000.,0.,0.];selected.update(&lights,[0.;3]);assert!(!selected.previous.contains(&0));
        assert!(selected.update(&lights,[f32::NAN,0.,0.]).iter().all(|v|v[0][3]==0.));
    }
    #[test]fn nearby_light_selection_is_bounded(){
        let lights=(0..20).map(|i|light(i as f32*10.)).collect::<Vec<_>>();
        let p=select(&lights,[100.,0.,0.]);assert_eq!(p[0][0][0],100.);assert_eq!(p.len(),8);
        assert!(select(&lights,[1000.,0.,0.]).iter().all(|v|v[0][3]==0.));
    }
    #[test]fn selected_spot_direction_and_color_are_normalized(){
        let mut l=light(0.);l.cone=Some([0.3,1.]);l.direction=[0.,0.,2.];l.color=[9.,1.,1.];
        let p=select(&[l],[0.;3]);assert_eq!(p[0][2][2],1.);assert_eq!(p[0][1][0],4.);
    }
    #[test]fn light_ranking_uses_actual_packed_intensity(){
        let mut distant=light(20.);distant.color=[1000.;3];
        let mut near=light(0.);near.color=[4.;3];
        let p=select(&[distant,near],[0.;3]);
        assert_eq!(p[0][0][0],0.);assert_eq!(p[1][0][0],20.);
    }
    #[test]fn selection_ignores_invalid_inputs(){let mut invalid=light(0.);invalid.range=f32::NAN;let p=select(&[invalid,light(2.)],[0.;3]);assert_eq!(p[0][0][0],2.);assert_eq!(p[1][0][3],0.);}
    #[test]fn invalid_lights_and_cones_rejected(){
        let mut l=light(0.);l.range=f32::NAN;assert!(l.validated().is_none());
        let mut l=light(0.);l.cone=Some([1.,0.5]);assert!(l.validated().is_none());
        let mut l=light(0.);l.cone=Some([0.3,1.]);l.direction=[0.,0.,2.];
        assert_eq!(l.validated().unwrap().direction,[0.,0.,1.]);
    }
}

/// Bounded world-space fog ramp shared by the forward and deferred uniforms.
pub fn fog_range(density:f32,distance:f32)->[f32;2]{
    let density=if density.is_finite(){density.clamp(0.,1.)}else{0.};
    let distance=if distance.is_finite(){distance.clamp(10.,10_000.)}else{100.};
    let end=(distance*0.99).max(10.);
    let start=((1.-density)*0.85*distance).clamp(0.,end-1.);
    [start,end]
}
#[cfg(test)]
mod fog_range_tests{
    use super::*;
    #[test]fn density_moves_fog_onset_not_horizon(){
        let clear=fog_range(0.,100.);let dense=fog_range(1.,100.);
        assert_eq!(clear,[85.,99.]);assert_eq!(dense,[0.,99.]);
        assert!(fog_range(0.7,100.)[0]<fog_range(0.2,100.)[0]);
    }
    #[test]fn invalid_fog_inputs_have_finite_ordered_range(){
        for (d,r) in [(f32::NAN,f32::INFINITY),(-1.,0.),(2.,f32::MAX)]{
            let [a,b]=fog_range(d,r);assert!(a.is_finite()&&b.is_finite()&&a>=0.&&b>=a+1.);
        }
    }
}
