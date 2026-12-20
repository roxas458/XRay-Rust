//! CPU skinning of original bind-space geometry. Bone transforms use XRF's
//! mirrored renderer space internally; public vertices are engine-space.
use glam::{Mat4,Quat,Vec3};
#[derive(Clone,Copy,Debug)]
pub struct Joint{rotation:Quat,translation:Vec3}
impl Joint{
    fn from_matrix(m:Mat4)->Option<Self>{
        if !m.is_finite()||!(0.5..=1.5).contains(&m.determinant()){return None;}
        // Reject shear and projective matrices before decomposing. XRF
        // motion keys are rigid transforms, not arbitrary affine matrices.
        let x=m.x_axis.truncate();let y=m.y_axis.truncate();let z=m.z_axis.truncate();
        if x.dot(y).abs()>0.02||x.dot(z).abs()>0.02||y.dot(z).abs()>0.02||
            m.x_axis.w.abs()>0.001||m.y_axis.w.abs()>0.001||m.z_axis.w.abs()>0.001||(m.w_axis.w-1.).abs()>0.001{return None;}
        let (scale,rotation,translation)=m.to_scale_rotation_translation();
        if !rotation.is_finite()||!translation.is_finite()||(scale-Vec3::ONE).abs().max_element()>0.02{return None;}
        let norm=rotation.length_squared();
        if !norm.is_finite()||norm<0.5{return None;}
        let joint=Self{rotation:rotation.normalize(),translation};
        joint.valid().then_some(joint)
    }
    fn valid(self)->bool{
        self.translation.is_finite()&&self.rotation.is_finite()&&
            self.rotation.is_normalized()
    }
    fn matrix(self)->Mat4{Mat4::from_rotation_translation(self.rotation,self.translation)}
    fn mix(self,b:Self,t:f32)->Option<Self>{
        if !self.valid()||!b.valid()||!t.is_finite()||!(0.0..=1.0).contains(&t){return None;}
        if t==0.{return Some(self);}
        if t==1.{return Some(b);}
        // Weighted endpoints avoid overflowing the subtraction of opposite
        // large finite translations before interpolation.
        let joint=Self{
            rotation:self.rotation.slerp(b.rotation,t).normalize(),
            translation:self.translation*(1.-t)+b.translation*t,
        };
        joint.valid().then_some(joint)
    }
}
#[derive(Clone,Copy,Debug)]
pub struct Influence{pub indices:[u16;4],pub weights:[f32;4]}
#[derive(Debug)]
pub struct Rig{parents:Vec<Option<usize>>,order:Vec<usize>,inverse_bind:Vec<Mat4>,bind:Vec<Joint>,skins:Vec<Option<Vec<Influence>>>,names:Vec<String>,bind_heights:Vec<f32>,physics:Vec<BonePhysics>}
/// Validated, bone-local collision metadata in original OGF coordinates.
/// Stored independently of render-space matrices. No physics activation.
#[derive(Clone,Debug)]
pub enum BoneShape{
    Box{center:[f32;3],axes:[[f32;3];3],half:[f32;3]},
    Sphere{center:[f32;3],radius:f32},
    Cylinder{center:[f32;3],axis:[f32;3],height:f32,radius:f32},
}
#[derive(Clone,Debug)]
pub struct BonePhysics{pub bone:usize,pub mass:f32,pub center_of_mass:[f32;3],pub shape:BoneShape}
impl BonePhysics{
    fn valid(&self,n:usize)->bool{
        let point=|p:[f32;3]|p.iter().all(|v|v.is_finite()&&v.abs()<=10.);
        let size=|v:f32|v.is_finite()&&(0.001..=5.).contains(&v);
        let unit=|p:[f32;3]|point(p)&&(Vec3::from_array(p).length()-1.).abs()<0.05;
        self.bone<n&&self.mass.is_finite()&&(0.001..=500.).contains(&self.mass)&&point(self.center_of_mass)&&match &self.shape{
            BoneShape::Box{center,axes,half}=>point(*center)&&axes.iter().copied().all(unit)&&half.iter().copied().all(size)&&
                (0..3).all(|i|(i+1..3).all(|j|Vec3::from_array(axes[i]).dot(Vec3::from_array(axes[j])).abs()<0.05)),
            BoneShape::Sphere{center,radius}=>point(*center)&&size(*radius),
            BoneShape::Cylinder{center,axis,height,radius}=>point(*center)&&unit(*axis)&&size(*height)&&size(*radius),
        }
    }
}
#[derive(Debug)]
pub struct BoneClip{pub frames:Vec<Vec<Joint>>}
impl BoneClip{
    pub fn bytes(&self)->usize{self.frames.iter().map(|f|f.len()*std::mem::size_of::<Joint>()).sum()}
    pub fn sample(&self,frame:f32,wrap:bool)->Option<Vec<Joint>>{
        let (i,j,t)=sample_indices(self.frames.len(),frame,wrap)?;
        blend(&self.frames[i],&self.frames[j],t)
    }
}
/// Common sampling semantics for bone and legacy vertex clips. A looping
/// clip's exact end is its first sample, not a frozen last frame.
pub fn sample_indices(count:usize,frame:f32,wrap:bool)->Option<(usize,usize,f32)>{
    if count==0||!frame.is_finite(){return None;}
    let x=if wrap{frame.max(0.).rem_euclid(count as f32)}else{frame.clamp(0.,(count-1) as f32)};
    let i=(x as usize).min(count-1);
    let j=if wrap{(i+1)%count}else{(i+1).min(count-1)};
    Some((i,j,x.fract()))
}
pub fn blend(a:&[Joint],b:&[Joint],t:f32)->Option<Vec<Joint>>{
    if a.len()!=b.len()||!t.is_finite(){return None;}
    let t=t.clamp(0.,1.);
    a.iter().zip(b).map(|(a,b)|a.mix(*b,t)).collect()
}
/// Ordered override layers in local joint space. Missing masks affect all
/// joints; a zero mask preserves the underlying pose.
pub struct PoseLayer<'a>{pub pose:&'a [Joint],pub weight:f32,pub mask:Option<&'a [f32]>}
pub fn evaluate_layers(base:&[Joint],layers:&[PoseLayer<'_>])->Option<Vec<Joint>>{
    if base.is_empty()||base.len()>256||layers.len()>8||base.iter().any(|j|!j.valid()){return None;}
    let mut result=base.to_vec();
    for layer in layers{mix_layer(&mut result,layer)?;}
    Some(result)
}
/// In-place validated override layer; useful when composing several channels.
pub fn mix_layer(result:&mut [Joint],layer:&PoseLayer<'_>)->Option<()>{
    if result.is_empty()||result.len()>256{return None;}
    if layer.pose.len()!=result.len()||!layer.weight.is_finite()||!(0.0..=1.0).contains(&layer.weight){return None;}
    if let Some(mask)=layer.mask{
        if mask.len()!=result.len()||mask.iter().any(|w|!w.is_finite()||!(0.0..=1.0).contains(w)){return None;}
    }
    // Stage at most 256 joints on the stack. A rejected layer must not
    // partially overwrite the caller's current pose (no heap allocation).
    let mut staged=[result[0];256];
    for (i,(joint,target)) in result.iter().zip(layer.pose).enumerate(){
        let w=layer.weight*layer.mask.map_or(1.,|m|m[i]);
        staged[i]=joint.mix(*target,w)?;
    }
    let len=result.len();
    result.copy_from_slice(&staged[..len]);
    Some(())
}
/// Metadata retained from the original OMF definition. Rates are engine
/// quantized blend coefficients; the preview uses them as bounded fade rates.
#[derive(Clone,Debug)]
pub struct MotionMark{pub name:String,pub start:f32,pub end:f32}
/// Monotonic projected root displacement sampled from original local poses.
#[derive(Clone,Debug)]
pub struct RootCurve{distances:Vec<f32>,seconds:f32}
impl RootCurve{
    pub fn new(distances:Vec<f32>,seconds:f32)->Option<Self>{
        if !(2..=90).contains(&distances.len())||!seconds.is_finite()||seconds<=0.||distances[0]!=0.||
            distances.iter().any(|d|!d.is_finite())||distances.windows(2).any(|p|p[1]-p[0]<0.00001){return None;}
        let speed=*distances.last()?/seconds;
        if !(0.1..=12.).contains(&speed){return None;}
        Some(Self{distances,seconds})
    }
    pub fn total(&self)->f32{*self.distances.last().unwrap()}
    pub fn speed(&self)->f32{self.total()/self.seconds}
    pub fn bytes(&self)->usize{self.distances.len()*std::mem::size_of::<f32>()}
    pub fn phase_at(&self,distance:f32)->f32{
        if !distance.is_finite(){return 0.;}
        let d=distance.rem_euclid(self.total());
        let i=self.distances.partition_point(|p|*p<=d).saturating_sub(1).min(self.distances.len()-2);
        let t=(d-self.distances[i])/(self.distances[i+1]-self.distances[i]);
        ((i as f32+t)/(self.distances.len()-1) as f32).clamp(0.,1.-f32::EPSILON)
    }
    fn at_cycles(&self,cycles:f32)->f32{
        let x=cycles.fract()*(self.distances.len()-1) as f32;
        let i=(x as usize).min(self.distances.len()-2);
        cycles.floor()*self.total()+self.distances[i]+(self.distances[i+1]-self.distances[i])*(x-i as f32)
    }
    pub fn travel(&self,distance:f32,dt:f32)->f32{
        if !distance.is_finite()||!dt.is_finite()||dt<=0.{return 0.;}
        let phase=self.phase_at(distance);
        (self.at_cycles(phase+dt.min(1.0)/self.seconds)-self.at_cycles(phase)).clamp(0.,12.*dt.min(1.))
    }
}
#[derive(Clone,Debug)]
pub struct MotionMeta{
    pub flags:u32,pub power:f32,pub accrue:f32,pub falloff:f32,
    pub marks:Vec<MotionMark>,pub root_speed:Option<f32>,pub root_curve:Option<std::sync::Arc<RootCurve>>,pub root_yaw:Option<f32>
}
impl Default for MotionMeta{
    fn default()->Self{Self{flags:0,power:1.,accrue:5.,falloff:5.,marks:Vec::new(),root_speed:None,root_curve:None,root_yaw:None}}
}
impl MotionMeta{
    pub fn fade_rate(&self,incoming:bool)->f32{
        let r=if incoming{self.accrue}else{self.falloff};
        if r.is_finite()&&r>0.{r.clamp(1.,25.)}else{5.}
    }
    pub fn weight(&self)->f32{if self.power.is_finite(){self.power.clamp(0.,1.)}else{1.}}
    /// Marker boundaries in chronological order across a single cycle wrap.
    /// true = entering, false = leaving the authored interval.
    pub fn mark_boundaries(&self,previous:f32,next:f32,wrapped:bool)->Vec<(&str,bool)>{
        if !previous.is_finite()||!next.is_finite()||previous<0.||next<0.||(!wrapped&&next<previous){return Vec::new();}
        let mut hits=Vec::new();
        for m in &self.marks{
            for (time,enter) in [(m.start,true),(m.end,false)]{
                let crossed=if wrapped{time>previous||time<=next}else{time>previous&&time<=next};
                if crossed{hits.push((u8::from(wrapped&&time<=next),time,m.name.as_str(),enter));}
            }
        }
        hits.sort_by(|a,b|a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(b.3.cmp(&a.3)).then(a.2.cmp(b.2)));
        hits.into_iter().map(|(_,_,name,enter)|(name,enter)).collect()
    }
    /// Marker entry boundaries in seconds; same-clip forward playback only.
    pub fn crossed_marks(&self,previous:f32,next:f32,wrapped:bool)->Vec<&str>{
        if !previous.is_finite()||!next.is_finite()||previous<0.||next<0.||(!wrapped&&next<previous){return Vec::new();}
        self.marks.iter().filter(|m|if wrapped{m.start>previous||m.start<=next}else{m.start>previous&&m.start<=next}).map(|m|m.name.as_str()).collect()
    }
}
/// Apply a local-space delta relative to an explicit reference pose, not an
/// absolute replacement. No assumption that arbitrary OMF FX is additive.
pub fn apply_additive(base:&[Joint],reference:&[Joint],pose:&[Joint],mask:&[f32],weight:f32)->Option<Vec<Joint>>{
    if base.is_empty()||base.len()>256||reference.len()!=base.len()||pose.len()!=base.len()||mask.len()!=base.len()||
        !weight.is_finite()||!(0.0..=1.0).contains(&weight)||mask.iter().any(|w|!w.is_finite()||!(0.0..=1.0).contains(w)){return None;}
    base.iter().zip(reference).zip(pose).zip(mask).map(|(((b,r),p),m)|{
        if !b.valid()||!r.valid()||!p.valid(){return None;}
        let w=weight* *m;
        if w==0.{return Some(*b);}
        let delta=(r.rotation.inverse()*p.rotation).normalize();
        let joint=Joint{
            rotation:(b.rotation*Quat::IDENTITY.slerp(delta,w)).normalize(),
            translation:b.translation+(p.translation-r.translation)*w,
        };
        joint.valid().then_some(joint)
    }).collect()
}
impl Rig{
    fn single_root(&self)->Option<usize>{
        let mut roots=self.parents.iter().enumerate().filter(|(_,p)|p.is_none());
        let (i,_)=roots.next()?;roots.next().is_none().then_some(i)
    }
    /// Raw net horizontal root speed for diagnostics, including in-place clips.
    /// No locomotion eligibility inferred from this number alone.
    pub fn measured_root_speed(&self,clip:&BoneClip,seconds:f32)->Option<f32>{
        if !seconds.is_finite()||seconds<=0.||clip.frames.len()<2{return None;}
        let i=self.single_root()?;
        let d=clip.frames.last()?.get(i)?.translation-clip.frames.first()?.get(i)?.translation;
        let speed=Vec3::new(d.x,0.,d.z).length()/seconds;
        speed.is_finite().then_some(speed)
    }
    pub fn root_speed(&self,clip:&BoneClip,seconds:f32)->Option<f32>{
        self.measured_root_speed(clip,seconds).filter(|s|(0.1..=12.).contains(s))
    }
    /// Measure cumulative yaw from sampled root orientations; reject nearly
    /// vertical forward axes. Diagnostic metadata, not world-space rotation.
    pub fn root_yaw(&self,clip:&BoneClip)->Option<f32>{
        let i=self.single_root()?;let mut previous:Option<f32>=None;let mut total=0.0_f32;
        for frame in &clip.frames{
            let forward=frame.get(i)?.rotation*Vec3::Z;
            if !forward.is_finite()||forward.x.hypot(forward.z)<0.2{return None;}
            let yaw=forward.x.atan2(forward.z);
            if let Some(p)=previous{total+=(yaw-p+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI;}
            previous=Some(yaw);
        }
        (clip.frames.len()>=2&&total.is_finite()).then_some(total)
    }
    pub fn root_curve(&self,clip:&BoneClip,seconds:f32)->Option<RootCurve>{
        let i=self.single_root()?;
        let first=clip.frames.first()?.get(i)?.translation;
        let net=clip.frames.last()?.get(i)?.translation-first;
        let direction=Vec3::new(net.x,0.,net.z).try_normalize()?;
        let mut distances=Vec::with_capacity(clip.frames.len());
        for frame in &clip.frames{
            let d=frame.get(i)?.translation-first;let d=Vec3::new(d.x,0.,d.z);
            let projected=d.dot(direction);
            if (d-direction*projected).length()>0.15{return None;}
            distances.push(projected);
        }
        RootCurve::new(distances,seconds)
    }
    /// Navigation owns world translation. Strip only horizontal root drift
    /// relative to the first authored sample on a validated RootMover clip.
    pub fn strip_root_drift(&self,pose:&mut [Joint],clip:&BoneClip)->bool{
        let Some(i)=self.single_root()else{return false;};
        let Some(first)=clip.frames.first().and_then(|f|f.get(i))else{return false;};
        let Some(p)=pose.get_mut(i)else{return false;};
        p.translation.x=first.translation.x;p.translation.z=first.translation.z;
        // Navigation already owns heading; remove only model-space yaw drift.
        let a=first.rotation*Vec3::Z;let b=p.rotation*Vec3::Z;
        if a.x.hypot(a.z)>0.2&&b.x.hypot(b.z)>0.2{
            let delta=b.x.atan2(b.z)-a.x.atan2(a.z);
            p.rotation=(Quat::from_rotation_y(-delta)*p.rotation).normalize();
        }
        true
    }
    pub fn with_physics(mut self,rows:Vec<BonePhysics>)->Self{
        let mut seen=std::collections::BTreeSet::new();
        self.physics=rows.into_iter().take(256).filter(|r|r.valid(self.joint_count())&&seen.insert(r.bone)).collect();self
    }
    pub fn physics_shapes(&self)->&[BonePhysics]{&self.physics}
    pub fn influences(&self,part:usize)->Option<&[Influence]>{self.skins.get(part)?.as_deref()}
    pub fn joint_count(&self)->usize{self.parents.len()}
    pub fn with_names(mut self,names:Vec<String>)->Self{
        if names.len()==self.joint_count()&&names.iter().all(|n|!n.is_empty()&&n.len()<=128){
            self.names=names.into_iter().map(|n|n.to_ascii_lowercase()).collect();
        }
        self
    }
    pub fn named_joint(&self,name:&str)->Option<usize>{
        let mut matches=self.names.iter().enumerate().filter(|(_,n)|n.eq_ignore_ascii_case(name));
        let (i,_)=matches.next()?;matches.next().is_none().then_some(i)
    }
    /// Map an authored partition by unique bone names, never by bank run indices.
    /// FX targets a skeleton bone and its descendants, not an OMF partition.
    pub fn fx_mask(&self,target:u16)->Option<Vec<f32>>{
        let root=if target==u16::MAX{self.single_root()?}else{target as usize};
        if root>=self.joint_count(){return None;}
        let mut mask=vec![0.;self.joint_count()];
        for &i in &self.order{
            if i==root||self.parents[i].is_some_and(|p|mask[p]>0.){mask[i]=1.;}
        }
        Some(mask)
    }
    pub fn partition_mask<'a>(&self,names:impl IntoIterator<Item=&'a str>)->Option<Vec<f32>>{
        let mut mask=vec![0.;self.joint_count()];let mut count=0;
        for name in names{
            let i=self.named_joint(name)?;
            if mask[i]!=0.{return None;}
            mask[i]=1.;count+=1;
        }
        (count>0&&count<self.joint_count()).then_some(mask)
    }
    pub fn bind_height(&self,i:usize)->Option<f32>{self.bind_heights.get(i).copied()}
    pub fn parent(&self,i:usize)->Option<usize>{self.parents.get(i).copied().flatten()}
    pub fn world_pose(&self,local:&[Joint])->Option<Vec<Mat4>>{
        if local.len()!=self.joint_count(){return None;}
        let mut world=vec![Mat4::IDENTITY;local.len()];
        for &i in &self.order{
            if !local[i].valid(){return None;}
            let matrix=self.parents[i].map(|p|world[p]).unwrap_or(Mat4::IDENTITY)*local[i].matrix();
            if !matrix.is_finite(){return None;}
            world[i]=matrix;
        }
        Some(world)
    }
    /// Offset a joint in skeleton space; conversion uses its parent's rotation.
    pub fn offset_joint(&self,local:&mut [Joint],i:usize,delta:Vec3)->bool{
        if i>=local.len()||!delta.is_finite()||delta.length()>0.15{return false;}
        let Some(world)=self.world_pose(local)else{return false;};
        let parent=self.parents[i].map(|p|world[p].to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY);
        let next=local[i].translation+parent.inverse()*delta;
        if !next.is_finite(){return false;}local[i].translation=next;true
    }
    /// Apply a small model-space tilt to the current authored foot rotation.
    pub fn tilt_joint(&self,local:&mut [Joint],i:usize,normal:Vec3,max_angle:f32)->bool{
        if i>=local.len()||!normal.is_finite()||normal.length_squared()<0.5||!max_angle.is_finite()||!(0.0..=0.4).contains(&max_angle){return false;}
        let n=normal.normalize();if n.y<0.7{return false;}
        let q=Quat::from_rotation_arc(Vec3::Y,n);
        let angle=2.*q.w.abs().clamp(0.,1.).acos();
        let delta=if angle>max_angle&&angle>0.{Quat::IDENTITY.slerp(q,max_angle/angle)}else{q};
        let Some(world)=self.world_pose(local)else{return false;};
        let parent=self.parents[i].map(|p|world[p].to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY);
        let next=(parent.inverse()*delta*parent*local[i].rotation).normalize();
        if !next.is_finite(){return false;}local[i].rotation=next;true
    }
    /// Rotate a joint around skeleton-space vertical, preserving translations.
    pub fn yaw_joint(&self,local:&mut [Joint],i:usize,angle:f32)->bool{
        if i>=local.len()||!angle.is_finite()||angle.abs()>0.8{return false;}
        let Some(world)=self.world_pose(local)else{return false;};
        let parent=self.parents[i].map(|p|world[p].to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY);
        let q=(parent.inverse()*Quat::from_rotation_y(angle)*parent*local[i].rotation).normalize();
        if !q.is_finite(){return false;}local[i].rotation=q;true
    }
    /// Bounded two-joint CCD for a direct upper/lower/tip chain. Never
    /// modifies translations; reject invalid or unrelated bone chains.
    pub fn solve_limb(&self,local:&mut [Joint],upper:usize,lower:usize,tip:usize,target:Vec3)->bool{
        if self.parent(tip)!=Some(lower)||self.parent(lower)!=Some(upper)||!target.is_finite(){return false;}
        let Some(world)=self.world_pose(local)else{return false;};
        if target.distance(world[tip].w_axis.truncate())>0.25{return false;}
        let mut changed=false;
        for _ in 0..2{
            changed|=self.aim_joint(local,lower,tip,target,0.12);
            changed|=self.aim_joint(local,upper,tip,target,0.12);
        }
        changed
    }
    /// One bounded CCD joint correction in skeleton space. Caller supplies an
    /// authored chain/target; no foot or hand bone names are guessed.
    pub fn aim_joint(&self,local:&mut [Joint],joint:usize,tip:usize,target:Vec3,max_angle:f32)->bool{
        if local.len()!=self.parents.len()||joint>=local.len()||tip>=local.len()||joint==tip||
            !target.is_finite()||!max_angle.is_finite()||!(0.0..=std::f32::consts::PI).contains(&max_angle){return false;}
        let mut parent=self.parents[tip];let mut descendant=false;
        while let Some(p)=parent{if p==joint{descendant=true;break;}parent=self.parents[p];}
        if !descendant{return false;}
        let Some(world)=self.world_pose(local)else{return false;};
        let pivot=world[joint].w_axis.truncate();
        let a=(world[tip].w_axis.truncate()-pivot).normalize_or_zero();
        let b=(target-pivot).normalize_or_zero();
        if a.length_squared()<0.5||b.length_squared()<0.5{return false;}
        let correction=Quat::from_rotation_arc(a,b);
        let angle=2.*correction.w.abs().clamp(0.,1.).acos();
        let q=if angle>max_angle&&angle>0.{Quat::IDENTITY.slerp(correction,max_angle/angle)}else{correction};
        let parent_rotation=self.parents[joint].map(|p|world[p].to_scale_rotation_translation().1).unwrap_or(Quat::IDENTITY);
        let next=(parent_rotation.inverse()*q*parent_rotation*local[joint].rotation).normalize();
        if !next.is_finite(){return false;}local[joint].rotation=next;true
    }
    pub fn new(parents:Vec<Option<usize>>,bind_world:&[[f32;16]],mut skins:Vec<Option<Vec<Influence>>>)->Result<Self,String>{
        let n=parents.len();
        if n==0||n>256||bind_world.len()!=n||parents.iter().enumerate().any(|(i,p)|p.is_some_and(|p|p>=n||p==i)){return Err("invalid skeleton parents".into());}
        let mut order=Vec::with_capacity(n);let mut visited=vec![false;n];
        while order.len()<n{
            let before=order.len();
            for i in 0..n{if !visited[i]&&parents[i].is_none_or(|p|visited[p]){visited[i]=true;order.push(i);}}
            if before==order.len(){return Err("cyclic skeleton".into());}
        }
        let world=bind_world.iter().map(Mat4::from_cols_array).collect::<Vec<_>>();
        if world.iter().any(|m|Joint::from_matrix(*m).is_none()){return Err("nonrigid bind transform".into());}
        for skin in skins.iter_mut().flatten(){for v in skin{
            let sum=v.weights.iter().sum::<f32>();
            if v.weights.iter().zip(v.indices).any(|(w,i)|!w.is_finite()||*w<0.||(*w>0.&&i as usize>=n))||!(sum==0.||(0.8..=1.2).contains(&sum)){return Err("invalid skin influences".into());}
            if sum>0.{for w in &mut v.weights{*w/=sum;}}
            for (index,w) in v.indices.iter_mut().zip(v.weights){if w==0.{*index=0;}}
        }}
        let inverse_bind=world.iter().map(|m|m.inverse()).collect::<Vec<_>>();
        if inverse_bind.iter().any(|m|!m.is_finite()){return Err("nonfinite inverse bind transform".into());}
        let bind=Self::localize(&parents,&world).ok_or("invalid local bind")?;
        let bind_heights=world.iter().map(|m|m.w_axis.y).collect();
        Ok(Self{parents,order,inverse_bind,bind,skins,names:Vec::new(),bind_heights,physics:Vec::new()})
    }
    fn localize(parents:&[Option<usize>],world:&[Mat4])->Option<Vec<Joint>>{
        if parents.len()!=world.len(){return None;}
        world.iter().enumerate().map(|(i,m)|{
            let local=parents[i].map(|p|world[p].inverse()* *m).unwrap_or(*m);
            Joint::from_matrix(local)
        }).collect()
    }
    pub fn local_pose(&self,world:&[[f32;16]])->Option<Vec<Joint>>{
        if world.len()!=self.joint_count(){return None;}
        let matrices=world.iter().map(Mat4::from_cols_array).collect::<Vec<_>>();
        if matrices.iter().any(|m|Joint::from_matrix(*m).is_none()){return None;}
        Self::localize(&self.parents,&matrices)
    }
    pub fn bind_pose(&self)->Vec<Joint>{self.bind.clone()}
    pub fn bytes(&self)->usize{
        self.skins.iter().flatten().map(|s|s.len()*std::mem::size_of::<Influence>()).sum::<usize>()+self.bind.len()*(std::mem::size_of::<Joint>()+std::mem::size_of::<Mat4>()+2*std::mem::size_of::<usize>())+self.names.iter().map(|n|n.len()+std::mem::size_of::<String>()).sum::<usize>()+self.bind_heights.len()*std::mem::size_of::<f32>()+self.physics.len()*std::mem::size_of::<BonePhysics>()
    }
    pub fn palette(&self,local:&[Joint])->Option<Vec<Mat4>>{
        // Model-space joints and deformation matrices have distinct meanings.
        // Validate the final products as well as the evaluated world pose.
        let mut palette=self.world_pose(local)?;
        for (matrix,inverse) in palette.iter_mut().zip(&self.inverse_bind){
            let next=*matrix* *inverse;
            if !next.is_finite(){return None;}
            *matrix=next;
        }
        Some(palette)
    }
    pub fn skin_vertex(&self,part:usize,index:usize,point:[f32;3],palette:&[Mat4])->[f32;3]{
        let Some(v)=self.skins.get(part).and_then(Option::as_ref).and_then(|v|v.get(index))else{return point;};
        let p=Vec3::new(point[0],point[1],-point[2]);let mut result=Vec3::ZERO;let mut total=0.;
        for (&i,&w) in v.indices.iter().zip(&v.weights){
            if w<=0.{continue;}let Some(m)=palette.get(i as usize)else{return point;};
            result+=m.transform_point3(p)*w;total+=w;
        }
        if total<=0.||!result.is_finite(){return point;}
        result/=total;
        if !result.is_finite(){return point;}
        [result.x,result.y,-result.z]
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn rig()->Rig{Rig::new(vec![None,Some(0)],&[Mat4::IDENTITY.to_cols_array(),Mat4::from_translation(Vec3::X).to_cols_array()],vec![Some(vec![Influence{indices:[1,0,0,0],weights:[1.,0.,0.,0.]}])]).unwrap()}
    #[test]fn normalizes_near_unit_skin_weights_and_unused_indices(){
        let r=Rig::new(vec![None],&[Mat4::IDENTITY.to_cols_array()],vec![Some(vec![Influence{indices:[0,999,999,999],weights:[0.9,0.,0.,0.]}])]).unwrap();
        let w=&r.influences(0).unwrap()[0];assert_eq!(w.indices,[0;4]);assert_eq!(w.weights,[1.,0.,0.,0.]);
        assert!(Rig::new(vec![None],&[Mat4::IDENTITY.to_cols_array()],vec![Some(vec![Influence{indices:[0;4],weights:[0.1,0.,0.,0.]}])]).is_err());
    }
    #[test]fn additive_reference_preserves_unmasked_bones(){
        let r=rig();let base=r.bind_pose();let mut target=base.clone();target[0].translation=Vec3::Y;
        let out=apply_additive(&base,&base,&target,&[0.5,0.],1.).unwrap();
        assert_eq!(out[0].translation,Vec3::Y*0.5);assert_eq!(out[1].translation,base[1].translation);
        assert!(apply_additive(&base,&base,&target,&[f32::NAN,0.],1.).is_none());
    }
    #[test]fn root_heading_correction_keeps_navigation_authority(){
        let r=rig();let start=r.bind_pose();let mut end=start.clone();end[0].rotation=Quat::from_rotation_y(0.3)*start[0].rotation;
        let clip=BoneClip{frames:vec![start.clone(),end.clone()]};
        assert!(r.strip_root_drift(&mut end,&clip));
        assert!(end[0].rotation.dot(start[0].rotation).abs()>0.9999);
    }
    #[test]fn collision_metadata_rejects_bad_shapes(){
        let row=BonePhysics{bone:0,mass:2.,center_of_mass:[0.;3],shape:BoneShape::Sphere{center:[0.;3],radius:0.1}};
        let mut bad=row.clone();bad.bone=99;let mut bad_size=row.clone();bad_size.shape=BoneShape::Sphere{center:[0.;3],radius:f32::NAN};
        let rig=rig().with_physics(vec![bad,bad_size,row.clone(),row]);assert_eq!(rig.physics_shapes().len(),1);
    }
    #[test]fn in_place_root_speed_is_diagnostic_not_locomotion(){
        let r=rig();let pose=r.bind_pose();let clip=BoneClip{frames:vec![pose.clone(),pose]};
        assert_eq!(r.measured_root_speed(&clip,1.),Some(0.));
        assert_eq!(r.root_speed(&clip,1.),None);
        assert!(r.root_curve(&clip,1.).is_none());
    }
    #[test]fn root_yaw_measures_short_turn(){
        let r=rig();let start=r.bind_pose();let mut end=start.clone();
        end[0].rotation=Quat::from_rotation_y(0.4)*start[0].rotation;
        assert!((r.root_yaw(&BoneClip{frames:vec![start,end]}).unwrap()-0.4).abs()<0.0001);
    }
    #[test]fn root_curve_tracks_nonuniform_frames_and_wrap(){
        let c=RootCurve::new(vec![0.,0.25,2.],1.).unwrap();
        assert!((c.travel(0.,0.5)-0.25).abs()<0.0001);
        assert!((c.phase_at(0.25)-0.5).abs()<0.0001);
        assert!((c.travel(0.25,0.5)-1.75).abs()<0.0001);
        assert!((c.travel(1.125,0.5)-1.).abs()<0.0001);
        assert!(RootCurve::new(vec![0.,1.,0.9],1.).is_none());
    }
    #[test]fn root_drift_is_measured_and_removed(){
        let r=rig();let base=r.bind_pose();let mut end=base.clone();end[0].translation=Vec3::new(0.,0.2,2.);
        let clip=BoneClip{frames:vec![base,end.clone()]};
        assert_eq!(r.root_speed(&clip,1.),Some(2.));assert!(r.strip_root_drift(&mut end,&clip));
        assert_eq!(end[0].translation,Vec3::Y*0.2);
    }
    #[test]fn marker_boundaries_follow_time_across_wrap(){
        let m=MotionMeta{marks:vec![MotionMark{name:"early".into(),start:0.1,end:0.2},MotionMark{name:"late".into(),start:0.9,end:0.99}],..Default::default()};
        assert_eq!(m.mark_boundaries(0.8,0.15,true),vec![("late",true),("late",false),("early",true)]);
        assert_eq!(m.mark_boundaries(0.15,0.3,false),vec![("early",false)]);
    }
    #[test]fn marker_entries_include_wrap_without_repeating(){
        let m=MotionMeta{marks:vec![MotionMark{name:"early".into(),start:0.1,end:0.2},MotionMark{name:"late".into(),start:0.9,end:1.}],..Default::default()};
        assert_eq!(m.crossed_marks(0.8,0.15,true),vec!["early","late"]);
        assert!(m.crossed_marks(0.15,0.18,false).is_empty());
        assert!(m.crossed_marks(0.8,0.1,false).is_empty());
    }
    #[test]fn pelvis_offset_and_foot_tilt_are_bounded(){
        let r=rig();let mut pose=r.bind_pose();
        assert!(r.offset_joint(&mut pose,0,-Vec3::Y*0.05));
        let p=r.world_pose(&pose).unwrap();assert!((p[1].w_axis.y+0.05).abs()<0.0001);
        assert!(!r.offset_joint(&mut pose,0,Vec3::Y));
        assert!(r.tilt_joint(&mut pose,1,Vec3::new(0.2,1.,0.),0.1));
        let q=r.world_pose(&pose).unwrap();assert!(q[1].w_axis.truncate().distance(p[1].w_axis.truncate())<0.0001);
        assert!(!r.tilt_joint(&mut pose,1,-Vec3::Y,0.1));
    }
    #[test]fn fx_target_selects_descendants_only(){
        let r=Rig::new(vec![None,Some(0),Some(1),Some(0)],&[Mat4::IDENTITY.to_cols_array();4],vec![]).unwrap();
        assert_eq!(r.fx_mask(1),Some(vec![0.,1.,1.,0.]));
        assert_eq!(r.fx_mask(u16::MAX),Some(vec![1.;4]));
        assert!(r.fx_mask(4).is_none());
    }
    #[test]fn partition_names_map_to_bones_not_run_order(){
        let r=rig().with_names(vec!["root".into(),"head".into()]);
        assert_eq!(r.partition_mask(["HEAD"]),Some(vec![0.,1.]));
        assert!(r.partition_mask(["head","head"]).is_none());
        assert!(r.partition_mask(["missing"]).is_none());
        assert!(r.partition_mask(["root","head"]).is_none());
    }
    #[test]fn named_joint_and_yaw(){
        let r=rig().with_names(vec!["Bip01".into(),"Bip01_Head".into()]);
        assert_eq!(r.named_joint("bip01_head"),Some(1));assert_eq!(r.parent(1),Some(0));
        let mut pose=r.bind_pose();assert!(r.yaw_joint(&mut pose,0,0.5));
        assert!((r.world_pose(&pose).unwrap()[1].w_axis.truncate().length()-1.).abs()<0.0001);
        assert!(!r.yaw_joint(&mut pose,0,2.));
    }
    #[test]fn limb_correction_is_bounded(){
        let r=Rig::new(vec![None,Some(0),Some(1)],&[Mat4::IDENTITY.to_cols_array(),Mat4::from_translation(Vec3::Y).to_cols_array(),Mat4::from_translation(Vec3::Y*2.).to_cols_array()],vec![]).unwrap();
        let mut pose=r.bind_pose();let target=Vec3::new(0.1,1.98,0.);
        let before=r.world_pose(&pose).unwrap()[2].w_axis.truncate().distance(target);
        assert!(r.solve_limb(&mut pose,0,1,2,target));
        let world=r.world_pose(&pose).unwrap();
        assert!(world[2].w_axis.truncate().distance(target)<before);
        assert!((world[2].w_axis.truncate().distance(world[1].w_axis.truncate())-1.).abs()<0.0001);
        assert!(!r.solve_limb(&mut pose,0,2,1,target));
    }
    #[test]fn bounded_joint_aim(){
        let r=rig();let mut pose=r.bind_pose();
        assert!(r.aim_joint(&mut pose,0,1,Vec3::Y,std::f32::consts::FRAC_PI_2));
        let p=r.palette(&pose).unwrap();let v=Vec3::from_array(r.skin_vertex(0,0,[1.,0.,0.],&p));
        assert!(v.distance(Vec3::Y)<0.0001);
        assert!(!r.aim_joint(&mut pose,1,0,Vec3::X,1.));
        assert!(!r.aim_joint(&mut pose,0,1,Vec3::splat(f32::NAN),1.));
    }
    #[test]fn masked_layers_preserve_unselected_joints(){
        let r=rig();let base=r.bind_pose();
        let target=r.local_pose(&[Mat4::from_translation(Vec3::Y).to_cols_array(),Mat4::from_translation(Vec3::X+Vec3::Y).to_cols_array()]).unwrap();
        let result=evaluate_layers(&base,&[PoseLayer{pose:&target,weight:0.5,mask:Some(&[1.,0.])}]).unwrap();
        let p=r.palette(&result).unwrap();
        assert_eq!(r.skin_vertex(0,0,[1.,0.,0.],&p),[1.,0.5,0.]);
        assert!(evaluate_layers(&base,&[PoseLayer{pose:&target,weight:1.,mask:Some(&[f32::NAN,0.])}]).is_none());
    }
    #[test]fn ordered_layers_and_validation(){
        let r=rig();let base=r.bind_pose();
        let target=r.local_pose(&[Mat4::from_translation(Vec3::Y).to_cols_array(),Mat4::from_translation(Vec3::X+Vec3::Y).to_cols_array()]).unwrap();
        let layers=[PoseLayer{pose:&target,weight:1.,mask:None},PoseLayer{pose:&base,weight:0.5,mask:None}];
        let p=r.palette(&evaluate_layers(&base,&layers).unwrap()).unwrap();
        assert_eq!(r.skin_vertex(0,0,[1.,0.,0.],&p),[1.,0.5,0.]);
        assert!(evaluate_layers(&base,&[PoseLayer{pose:&target[..1],weight:1.,mask:None}]).is_none());
    }
    #[test]fn bind_pose_is_identity_skin(){let r=rig();let p=r.palette(&r.bind_pose()).unwrap();assert_eq!(r.skin_vertex(0,0,[1.,2.,3.],&p),[1.,2.,3.]);}
    #[test]fn parent_rotation_preserves_child_distance(){
        let r=rig();let rotation=Mat4::from_quat(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        let target=r.local_pose(&[rotation.to_cols_array(),(rotation*Mat4::from_translation(Vec3::X)).to_cols_array()]).unwrap();
        let mixed=blend(&r.bind_pose(),&target,0.5).unwrap();
        let p=r.palette(&mixed).unwrap();let pos=Vec3::from_array(r.skin_vertex(0,0,[1.,0.,0.],&p));
        assert!((pos.length()-1.).abs()<0.0001);assert!((pos.x-pos.y).abs()<0.0001);
    }
    #[test]fn weighted_skin_and_unlinked_vertex(){
        let r=Rig::new(vec![None,None],&[Mat4::IDENTITY.to_cols_array();2],vec![Some(vec![
            Influence{indices:[0,1,0,0],weights:[0.25,0.75,0.,0.]},
            Influence{indices:[0;4],weights:[0.;4]}
        ])]).unwrap();
        let pose=r.local_pose(&[Mat4::from_translation(Vec3::X).to_cols_array(),Mat4::from_translation(Vec3::Y).to_cols_array()]).unwrap();
        let p=r.palette(&pose).unwrap();
        assert_eq!(r.skin_vertex(0,0,[0.;3],&p),[0.25,0.75,0.]);
        assert_eq!(r.skin_vertex(0,1,[1.,2.,3.],&p),[1.,2.,3.]);
    }
    #[test]fn cyclic_and_bad_weights_rejected(){
        let m=[Mat4::IDENTITY.to_cols_array();2];assert!(Rig::new(vec![Some(1),Some(0)],&m,vec![]).is_err());
        assert!(Rig::new(vec![None,Some(0)],&m,vec![Some(vec![Influence{indices:[2,0,0,0],weights:[1.,0.,0.,0.]}])]).is_err());
    }
}

#[cfg(test)]mod sample_boundary_tests{
    use super::*;
    #[test]fn loop_end_matches_first_frame_and_nonloop_clamps(){
        assert_eq!(sample_indices(4,4.,true),Some((0,1,0.)));
        assert_eq!(sample_indices(4,3.5,true),Some((3,0,0.5)));
        assert_eq!(sample_indices(4,4.,false),Some((3,3,0.)));
        assert_eq!(sample_indices(1,8.,true),Some((0,0,0.)));
        assert!(sample_indices(0,0.,true).is_none());assert!(sample_indices(4,f32::NAN,true).is_none());
    }
}

#[cfg(test)]
mod finite_pose_tests{
    use super::*;
    fn rig()->Rig{
        Rig::new(vec![None,Some(0)],&[
            Mat4::IDENTITY.to_cols_array(),
            Mat4::from_translation(Vec3::X).to_cols_array(),
        ],vec![]).unwrap()
    }
    #[test]
    fn rejects_nonfinite_and_nonunit_pose_at_blend_endpoints(){
        let base=rig().bind_pose();
        let mut invalid=base.clone();
        invalid[0].translation.x=f32::NAN;
        assert!(blend(&base,&invalid,0.).is_none());
        assert!(blend(&invalid,&base,1.).is_none());
        invalid=base.clone();
        invalid[1].rotation=Quat::from_xyzw(0.,0.,0.,0.);
        assert!(blend(&base,&invalid,0.5).is_none());
        assert!(evaluate_layers(&invalid,&[]).is_none());
    }
    #[test]
    fn large_opposite_translations_can_be_interpolated(){
        let mut a=rig().bind_pose();
        let mut b=a.clone();
        a[0].translation.x=f32::MAX;
        b[0].translation.x=-f32::MAX;
        let result=blend(&a,&b,0.5).unwrap();
        assert_eq!(result[0].translation.x,0.);
    }
    #[test]
    fn rejected_layer_leaves_entire_pose_unchanged(){
        let mut current=rig().bind_pose();
        let before=current.clone();
        let mut target=before.clone();
        target[0].translation=Vec3::Y;
        target[1].translation.z=f32::INFINITY;
        assert!(mix_layer(&mut current,&PoseLayer{pose:&target,weight:1.,mask:None}).is_none());
        for (a,b) in current.iter().zip(&before){
            assert_eq!(a.translation,b.translation);
            assert_eq!(a.rotation,b.rotation);
        }
    }
    #[test]
    fn additive_translation_overflow_is_rejected(){
        let mut base=rig().bind_pose();
        let reference=base.clone();
        let mut target=base.clone();
        base[0].translation.x=f32::MAX;
        target[0].translation.x=f32::MAX;
        assert!(apply_additive(&base,&reference,&target,&[1.,0.],1.).is_none());
    }
    #[test]
    fn hierarchy_cannot_publish_overflowed_world_matrices(){
        let r=rig();
        let mut pose=r.bind_pose();
        pose[0].translation.x=f32::MAX;
        pose[1].translation.x=f32::MAX;
        assert!(r.world_pose(&pose).is_none());
        assert!(r.palette(&pose).is_none());
    }
    #[test]
    fn palette_rejects_overflow_after_finite_world_pose(){
        let mut r=rig();
        let mut pose=r.bind_pose();
        pose[0].translation.x=f32::MAX*0.75;
        r.inverse_bind[0]=Mat4::from_translation(Vec3::new(f32::MAX*0.75,0.,0.));
        assert!(r.world_pose(&pose).is_some());
        assert!(r.palette(&pose).is_none());
    }
    #[test]
    fn mismatched_world_input_is_rejected(){
        let r=rig();
        assert!(r.local_pose(&[]).is_none());
        assert!(r.local_pose(&[Mat4::IDENTITY.to_cols_array();3]).is_none());
    }
    #[test]
    fn child_before_parent_order_remains_supported(){
        let r=Rig::new(vec![Some(1),None],&[
            Mat4::from_translation(Vec3::X).to_cols_array(),
            Mat4::IDENTITY.to_cols_array(),
        ],vec![]).unwrap();
        let mut pose=r.bind_pose();
        pose[1].translation=Vec3::Y;
        let world=r.world_pose(&pose).unwrap();
        assert_eq!(world[0].w_axis.truncate(),Vec3::X+Vec3::Y);
        assert!(r.palette(&pose).is_some());
    }
}
