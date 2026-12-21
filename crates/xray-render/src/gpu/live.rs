//! Bounded preview animation bridge with graph-constrained collision sweeps.
use super::{GpuMesh,Vec3};
use std::sync::Arc;
use xray_alife::Simulation;
use xray_game::Motion;
mod ik;
mod channels;
pub struct Clip{pub frames:Vec<Vec<Vec<[f32;3]>>>,pub bones:Option<xray_game::skeleton::BoneClip>,pub seconds:f32}
impl Clip{fn len(&self)->usize{self.bones.as_ref().map(|b|b.frames.len()).unwrap_or(self.frames.len())}fn valid(&self)->bool{self.len()>0&&self.seconds.is_finite()&&self.seconds>0.}}
pub struct Model{pub rest:Vec<Vec<[f32;3]>>,pub clips:[Option<Clip>;3],pub named:std::collections::BTreeMap<String,Clip>,pub rig:Option<xray_game::skeleton::Rig>,pub masks:std::collections::BTreeMap<String,Vec<f32>>,pub metadata:std::collections::BTreeMap<String,xray_game::skeleton::MotionMeta>}
#[derive(Clone,Debug,PartialEq,Eq)]
enum ClipKey{Rest,Motion(usize),Named(String,u64)}
#[derive(Clone,Debug)]
struct Sample{key:ClipKey,frame:f32,wrap:bool}
type Pose<'a>=(&'a [Vec<[f32;3]>],&'a [Vec<[f32;3]>],f32);
impl Model{
    fn bone_pose(&self,s:&Sample)->Option<Vec<xray_game::skeleton::Joint>>{
        let rig=self.rig.as_ref()?;
        let clip=match &s.key{ClipKey::Rest=>return Some(rig.bind_pose()),ClipKey::Motion(i)=>self.clips.get(*i).and_then(Option::as_ref),ClipKey::Named(n,_)=>self.named.get(n)}?;
        let bones=clip.bones.as_ref()?;let mut pose=bones.sample(s.frame,s.wrap)?;
        if matches!(&s.key,ClipKey::Motion(1)|ClipKey::Motion(2))&&self.meta(s).and_then(|m|m.root_speed).is_some(){rig.strip_root_drift(&mut pose,bones);}
        Some(pose)
    }
    fn meta(&self,s:&Sample)->Option<&xray_game::skeleton::MotionMeta>{
        let key=match &s.key{ClipKey::Named(n,_)=>n.as_str(),ClipKey::Motion(i)=>*["auto-idle","auto-walk","auto-run"].get(*i)?,ClipKey::Rest=>return None};self.metadata.get(key)
    }
    fn layered_pose(&self,s:&Sample,base:&Sample)->Option<Vec<xray_game::skeleton::Joint>>{
        let target=self.bone_pose(s)?;
        if let ClipKey::Named(name,_)=&s.key{
            if let Some(mask)=self.masks.get(name){
                let under=self.bone_pose(base).or_else(||self.rig.as_ref().map(|r|r.bind_pose()))?;
                return xray_game::skeleton::evaluate_layers(&under,&[xray_game::skeleton::PoseLayer{pose:&target,weight:1.,mask:Some(mask)}]);
            }
        }
        Some(target)
    }
    fn sample(&self,s:&Sample)->Pose<'_>{
        let clip=match &s.key{ClipKey::Rest=>None,ClipKey::Motion(i)=>self.clips.get(*i).and_then(Option::as_ref),ClipKey::Named(n,_)=>self.named.get(n)};
        let Some(c)=clip.filter(|c|!c.frames.is_empty())else{return (&self.rest,&self.rest,0.);};
        let Some((i,j,t))=xray_game::skeleton::sample_indices(c.frames.len(),s.frame,s.wrap)else{return (&self.rest,&self.rest,0.);};
        (&c.frames[i],&c.frames[j],t)
    }
}
/// Freeze the last sampled source pose, then blend in model space.
/// No extra baked frames or GPU resources are allocated.
#[derive(Default)]
pub struct Crossfade{last:Option<Sample>,source:Option<Sample>,age:f32,ik:ik::IkState,channels:channels::Mixer,marker:Option<(Sample,f32)>,base_clock:f32,last_distance:Option<f32>,clock_ready:bool,last_uploaded_yaw:Option<f32>}
impl Crossfade{
    fn reset(&mut self){*self=Self::default();}
    fn update(&mut self,next:&Sample,dt:f32)->f32{
        if self.last.as_ref().is_some_and(|s|s.key!=next.key){self.source=self.last.clone();self.age=0.;}
        self.last=Some(next.clone());
        if self.source.is_none(){return 1.;}
        self.age=(self.age+if dt.is_finite(){dt.clamp(0.,0.25)}else{0.}).min(0.2);
        let alpha=self.age/0.2;
        if alpha>=1.{self.source=None;}
        alpha*alpha*(3.-2.*alpha)
    }
}
pub struct ActorVisual{pub agent:usize,pub actor_id:u32,pub first:usize,pub model:Arc<Model>,pub key:String,pub elapsed:f32,pub motion:Motion,pub blend:Crossfade}
pub struct LivePreview{pub player_visual:Option<PlayerVisual>,pub sim:Simulation,pub visuals:Vec<ActorVisual>,pub agent_models:std::collections::BTreeMap<u32,String>,pub upload_clock:f32,pub playbacks:std::collections::BTreeMap<u32,xray_alife::animation::Playback>,pub pending_channels:std::collections::BTreeMap<u32,Vec<xray_ui::SavedChannel>>}
// Far stationary agents may retain their last pose between 10 Hz buckets.
// Moving agents and freshly assigned or transitioning visuals never use this shortcut.
fn fallback_slot(mode:usize,valid:[bool;3])->Option<usize>{
    let order=match mode{0=>[0,1,2],1=>[1,0,2],_=>[2,1,0]};
    order.into_iter().find(|&i|valid[i])
}
fn named_key_is_locomotion(s:&Sample)->bool{matches!(&s.key,ClipKey::Motion(0)|ClipKey::Motion(1)|ClipKey::Motion(2)|ClipKey::Rest)}
fn skip_far_pose(far:bool,idle:bool,stable:bool,clock:f32,dt:f32)->bool{skip_pose_at_rate(far,idle,stable,clock,dt,10.)}
fn skip_pose_at_rate(far:bool,idle:bool,stable:bool,clock:f32,dt:f32,hz:f32)->bool{
    far&&idle&&stable&&clock.is_finite()&&dt.is_finite()&&dt>0.&&clock>dt&&
        ((clock-dt)*hz).floor()==(clock*hz).floor()
}
fn same_yaw(last:Option<f32>,now:f32)->bool{last.is_some_and(|last|((last-now+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI).abs()<0.001)}
#[derive(Clone,Copy)]
struct DistanceOrder(f32);
impl PartialEq for DistanceOrder{fn eq(&self,o:&Self)->bool{self.0.total_cmp(&o.0).is_eq()}}
impl Eq for DistanceOrder{}
impl PartialOrd for DistanceOrder{fn partial_cmp(&self,o:&Self)->Option<std::cmp::Ordering>{Some(self.cmp(o))}}
impl Ord for DistanceOrder{fn cmp(&self,o:&Self)->std::cmp::Ordering{self.0.total_cmp(&o.0)}}
impl LivePreview{
    pub(super) fn reset_animations(&mut self){self.playbacks.clear();self.pending_channels.clear();for v in &mut self.visuals{v.elapsed=0.;v.blend.reset();}}
    // Do not display mesh transforms or shadows from the previous simulation
    // snapshot while the newly restored collision/animation state catches up.
    pub(super) fn invalidate_presentation(&mut self,meshes:&mut [GpuMesh]){
        self.upload_clock=0.;
        for visual in &self.visuals{
            for mesh in meshes.iter_mut().skip(visual.first).take(visual.model.rest.len()){mesh.hidden=true;mesh.actor_shadow_only=false;}
        }
        if let Some(player)=self.player_visual.as_mut(){
            player.invalidate();
            for mesh in meshes.iter_mut().skip(player.first).take(player.model.rest.len()){mesh.hidden=true;mesh.actor_shadow_only=false;}
        }
    }
    fn named_clip(&self,id:u32,name:&str)->Option<&Clip>{
        let key=self.agent_models.get(&id)?;
        self.visuals.iter().find(|v|&v.key==key)?.model.named.get(name).filter(|c|c.valid())
    }
    pub(super) fn animation_snapshot(&self)->Vec<xray_alife::animation::SavedPlayback>{
        self.playbacks.iter().filter_map(|(id,clock)|{
            if self.sim.exit_sample(*id).is_some(){return None;}
            let (base,epoch,looped)=self.sim.active_animation(*id)?;
            let clip=clock.current(*id,epoch)?;
            if if looped{xray_alife::animation::variant(base,clip).is_none()}else{base!=clip}{return None;}
            let state=self.sim.active_scheme(*id)?;let duration=self.named_clip(*id,clip)?.seconds;
            let (phase,done)=clock.phase(*id,clip,epoch,duration)?;
            Some((*id,state.to_owned(),clip.to_owned(),phase,done))
        }).collect()
    }
    pub(super) fn channel_snapshot(&self)->Vec<xray_ui::SavedChannel>{
        let current=self.animation_snapshot();
        let mut rows=self.pending_channels.values().flatten().filter(|r|self.sim.exit_sample(r.0).is_none()&&self.sim.agents.iter().any(|a|a.seed.id==r.0)).cloned().map(|mut r|{r.5=r.5&&current.iter().any(|c|c.0==r.0&&c.2==r.1);r}).collect::<Vec<_>>();
        for v in &self.visuals{
            if self.pending_channels.contains_key(&v.actor_id)||self.sim.exit_sample(v.actor_id).is_some()||!self.sim.agents.iter().any(|a|a.seed.id==v.actor_id){continue;}
            let key=v.blend.last.as_ref().map(|s|&s.key).filter(|k|matches!(k,ClipKey::Named(n,_) if current.iter().any(|r|r.0==v.actor_id&&r.2==*n)));
            rows.extend(v.blend.channels.snapshot(v.actor_id,&v.model,key));
        }
        rows.truncate(96);rows
    }
    pub(super) fn validate_channels(&self,rows:&[xray_ui::SavedChannel])->Result<(),String>{
        for (id,name,_,_,_,_) in rows{
            let key=self.agent_models.get(id).ok_or("channel NPC model unavailable")?;
            let model=&self.visuals.iter().find(|v|&v.key==key).ok_or("channel model unavailable")?.model;
            if !model.masks.contains_key(name)||!model.named.get(name).is_some_and(|c|c.valid()){return Err("channel clip unavailable".into());}
        }Ok(())
    }
    pub(super) fn restore_channels(&mut self,rows:&[xray_ui::SavedChannel]){
        self.pending_channels.clear();
        for row in rows{self.pending_channels.entry(row.0).or_default().push(row.clone());}
    }
    pub(super) fn graph_cycle_snapshot(&self)->Vec<(u32,u32)>{
        self.animation_snapshot().iter().filter_map(|r|self.playbacks.get(&r.0).map(|p|(r.0,p.cycles()))).collect()
    }
    pub(super) fn restore_graph_cycles(&mut self,rows:&[(u32,u32)]){
        for (id,cycles) in rows{if let Some(p)=self.playbacks.get_mut(id){p.set_cycles(*cycles);}}
    }
    pub(super) fn validate_animation_save(&self,rows:&[xray_alife::animation::SavedPlayback],logic:&xray_alife::logic::SavedLogic)->Result<(),String>{
        if rows.len()>128{return Err("animation save budget".into());}
        let mut ids=std::collections::BTreeSet::new();
        for (id,state,clip,phase,done) in rows{
            if !ids.insert(*id)||!logic.iter().any(|r|r.0==*id&&r.2==*state){return Err("animation state mismatch".into());}
            let (expected,looped)=self.sim.animation_for_state(*id,state).ok_or("animation state unavailable")?;
            let clip_loop=if looped{
                match xray_alife::animation::variant(expected,clip).ok_or("animation clip mismatch")?{
                    xray_alife::animation::Variant::Idle=>true,_=>false
                }
            }else{if expected!=clip.as_str(){return Err("animation clip mismatch".into());}false};
            let duration=self.named_clip(*id,clip).ok_or("saved clip unavailable")?.seconds;
            if !xray_alife::animation::Playback::default().restore(*id,clip,0,*phase,*done,duration,clip_loop){return Err("invalid animation phase".into());}
        }Ok(())
    }
    pub(super) fn restore_animations(&mut self,rows:&[xray_alife::animation::SavedPlayback])->Result<(),String>{
        self.validate_animation_save(rows,&self.sim.logic_snapshot())?;self.reset_animations();
        for (id,state,clip,phase,done) in rows{
            let (base,looped)=self.sim.animation_for_state(*id,state).ok_or("animation state unavailable")?;
            let clip_loop=if looped{xray_alife::animation::variant(base,clip)==Some(xray_alife::animation::Variant::Idle)}else{false};
            let duration=self.named_clip(*id,clip).ok_or("saved clip unavailable")?.seconds;
            let mut clock=xray_alife::animation::Playback::default();
            if !clock.restore(*id,clip,0,*phase,*done,duration,clip_loop){return Err("invalid animation phase".into());}
            self.playbacks.insert(*id,clock);
            if *done&&!looped{let _=self.sim.queue_signal(*id,"anim_end");}
        }Ok(())
    }
    pub(super) fn owns_mesh(&self,index:usize)->bool{self.player_visual.as_ref().is_some_and(|a|index>=a.first&&index-a.first<a.model.rest.len())||self.visuals.iter().any(|a|index>=a.first&&index-a.first<a.model.rest.len())}
    pub(super) fn advance(&mut self,dt:f32,observer:[f32;3],meshes:&mut [GpuMesh],queue:&wgpu::Queue,device:&wgpu::Device,skinning:Option<&super::skinning::Skinning>,world:&mut xray_physics::CollisionWorld){
        if !dt.is_finite()||dt<0.||observer.iter().any(|v|!v.is_finite()){return;}
        self.sim.advance_with_ids(dt,observer,|id,from,to|world.npc_edge_fraction_for(Some(id),from,to));
        world.sync_npcs(self.sim.agents.iter().filter(|a|a.online).map(|a|(a.seed.id,a.position)),dt);
        self.upload_clock+=dt;
        if self.upload_clock<1./20.{return;}
        let elapsed=self.upload_clock;self.upload_clock=0.;
        let mut encoder=None;
        let mut dispatched=false;let mut packed_palette=Vec::new();
        // Reassign compatible visual slots to nearest online agents, without
        // allocating or uploading a new model when the player moves.
        let mut candidates=(0..self.sim.agents.len()).filter(|&i|self.sim.agents[i].online).collect::<Vec<_>>();
        // Named authored characters keep precedence within a compatible
        // model quota. Stable IDs break equal-distance ties.
        candidates.sort_by_cached_key(|&i|{
            let a=&self.sim.agents[i];let named=self.sim.characters.get(&a.seed.id).is_some_and(|c|c.no_random);
            (!named,DistanceOrder(xray_alife::distance(a.position,observer)),a.seed.id)
        });
        self.pending_channels.retain(|id,_|self.agent_models.contains_key(id)&&self.sim.agents.iter().any(|a|a.seed.id==*id));
        self.playbacks.retain(|id,clock|{
            let Some((base,epoch,looped))=self.sim.active_animation(*id)else{return false;};
            clock.current(*id,epoch).is_some_and(|n|if looped{xray_alife::animation::variant(base,n).is_some()}else{base==n})
        });
        // Pick nearest eligible agents for each model, then preserve existing
        // slots whenever those agents are still selected. Avoid animation
        // resets merely because two NPCs exchange distance order.
        let mut quotas=std::collections::BTreeMap::<String,usize>::new();
        for v in &self.visuals{*quotas.entry(v.key.clone()).or_default()+=1;}
        let mut chosen=std::collections::BTreeSet::new();
        for i in candidates{
            let Some(key)=self.agent_models.get(&self.sim.agents[i].seed.id)else{continue;};
            if let Some(q)=quotas.get_mut(key){if *q>0{*q-=1;chosen.insert(i);}}
        }
        let mut targets=vec![None;self.visuals.len()];
        for (slot,v) in self.visuals.iter().enumerate(){
            if let Some(i)=chosen.iter().copied().find(|&i|self.sim.agents[i].seed.id==v.actor_id&&self.agent_models.get(&v.actor_id)==Some(&v.key)){
                targets[slot]=Some(i);chosen.remove(&i);
            }
        }
        for (slot,v) in self.visuals.iter().enumerate(){
            if targets[slot].is_some(){continue;}
            if let Some(i)=chosen.iter().copied().find(|&i|self.agent_models.get(&self.sim.agents[i].seed.id)==Some(&v.key)){
                targets[slot]=Some(i);chosen.remove(&i);
            }
        }
        let mut completed=Vec::new();let mut marked=Vec::new();
        for (visual,target) in self.visuals.iter_mut().zip(targets){
            let Some(target)=target else{
                visual.blend.reset();
                for j in 0..visual.model.rest.len(){if let Some(m)=meshes.get_mut(visual.first+j){m.hidden=true;}}
                continue;
            };
            if visual.agent!=target||visual.actor_id!=self.sim.agents[target].seed.id{visual.agent=target;visual.actor_id=self.sim.agents[target].seed.id;visual.elapsed=0.;visual.blend.reset();}
            let Some(a)=self.sim.agents.get(visual.agent) else{continue;};
            let feet=world.npc_contact(a.seed.id).map_or(a.position,|p|p.feet);
            if let Some(rows)=self.pending_channels.remove(&a.seed.id){visual.blend.channels.restore(&visual.model,&rows);}
            if a.motion!=visual.motion{visual.motion=a.motion;visual.elapsed=0.;visual.blend.clock_ready=false;}
            visual.elapsed+=elapsed;
            let mode=match a.motion{Motion::Idle=>0,Motion::Walk=>1,Motion::Run=>2};
            let mut phase=None;let mut looped=false;let mut named_key=None;
            let exiting=self.sim.exit_sample(a.seed.id);
            let named=if let Some((name,epoch,fraction))=exiting{
                visual.model.named.get(name).filter(|c|c.valid()).map(|clip|{
                    phase=Some(fraction);named_key=Some(ClipKey::Named(name.to_owned(),epoch));clip
                })
            }else{self.sim.active_animation(a.seed.id).and_then(|(name,epoch,is_loop)|{
                let clock=self.playbacks.entry(a.seed.id).or_default();
                if is_loop{
                    let (selected,fraction,wrap)=clock.advance_graph(a.seed.id,name,epoch,elapsed,|n|visual.model.named.get(n).filter(|c|c.valid()).map(|c|c.seconds))?;
                    let clip=visual.model.named.get(&selected)?;
                    phase=Some(fraction);looped=wrap;named_key=Some(ClipKey::Named(selected,epoch));Some(clip)
                }else{
                    let clip=visual.model.named.get(name).filter(|c|c.valid())?;
                    let (fraction,done)=clock.advance(a.seed.id,name,epoch,elapsed,clip.seconds)?;
                    phase=Some(fraction);named_key=Some(ClipKey::Named(name.to_owned(),epoch));if done{completed.push(a.seed.id);}Some(clip)
                }
            })};
            let fallback=fallback_slot(mode,visual.model.clips.each_ref().map(|c|c.as_ref().is_some_and(Clip::valid)));
            let hold=a.motion==Motion::Idle&&fallback.is_some_and(|i|i!=0);
            if !visual.blend.clock_ready{visual.blend.base_clock=fallback.and_then(|i|visual.model.clips[i].as_ref()).map_or(0.,|c|c.seconds*xray_alife::animation::individual_phase(a.seed.id));visual.blend.clock_ready=true;}
            let distance=visual.blend.last_distance.replace(a.distance_travelled).map(|last|(a.distance_travelled-last).max(0.)).unwrap_or(0.);
            let root_speed=fallback.and_then(|i|visual.model.metadata.get(["auto-idle","auto-walk","auto-run"][i])).and_then(|m|m.root_speed);
            let step=if a.motion==Motion::Idle||fallback==Some(0){elapsed}else if let Some(speed)=root_speed{
                (distance/speed).min(elapsed*3.)
            }else{elapsed};
            visual.blend.base_clock+=step;
            let mut curve_phase=None;
            if let (Some(i),Some(p))=(fallback,a.root_phase){
                let expected=match a.motion{Motion::Walk=>Some(1),Motion::Run=>Some(2),Motion::Idle=>None};
                if expected==Some(i)&&visual.model.metadata.get(["auto-idle","auto-walk","auto-run"][i]).is_some_and(|m|m.root_curve.is_some()){
                    if let Some(c)=visual.model.clips[i].as_ref(){visual.blend.base_clock=p*c.seconds;curve_phase=Some(p);}
                }
            }
            let clip=named.or_else(||fallback.and_then(|i|visual.model.clips[i].as_ref()));
            let sample=clip.filter(|c|c.valid()).map(|c|{
                let curve=if phase.is_none(){curve_phase}else{None};
                let frame=phase.map(|p|p*(if looped{c.len()}else{c.len()-1}) as f32)
                    .or_else(||curve.map(|p|p*c.len().saturating_sub(1) as f32))
                    .unwrap_or_else(||if hold{0.}else{(visual.blend.base_clock.rem_euclid(c.seconds)/c.seconds)*c.len() as f32});
                Sample{key:named_key.unwrap_or_else(||fallback.map(ClipKey::Motion).unwrap_or(ClipKey::Rest)),frame,wrap:curve.is_none()&&(phase.is_none()||looped)&&!(hold&&phase.is_none())}
            }).unwrap_or(Sample{key:ClipKey::Rest,frame:0.,wrap:false});
            // Markers are observational until retail script semantics are known.
            // Compare only successive samples of the same clip and epoch.
            if let Some(c)=clip.filter(|c|c.valid()){
                let seconds=sample.frame/(if sample.wrap{c.len()}else{c.len().saturating_sub(1).max(1)}) as f32*c.seconds;
                if let Some((previous,t))=&visual.blend.marker{
                    if previous.key==sample.key{
                        if let Some(meta)=visual.model.meta(&sample){
                            let wrapped=(sample.wrap||matches!(&sample.key,ClipKey::Motion(_)))&&seconds<*t;
                            for (mark,enter) in meta.mark_boundaries(*t,seconds,wrapped){
                                if std::env::var("XRAY_ANIMATION_MARKS").ok().as_deref()==Some("1"){println!("XRAY_ANIMATION_MARK: npc={}; name={mark}; enter={enter}",a.seed.id);}
                                if exiting.is_none(){if let ClipKey::Named(_,epoch)=&sample.key{marked.push((a.seed.id,*epoch,mark.to_owned(),enter));}}
                            }
                        }
                    }
                }
                visual.blend.marker=Some((sample.clone(),seconds));
            }else{visual.blend.marker=None;}
            let fresh=visual.blend.last.as_ref().is_none_or(|last|last.key!=sample.key);
            let alpha=visual.blend.update(&sample,elapsed);
            // Do not skip uploads during the short transition.
            let observer_distance=xray_alife::distance(a.position,observer);
            static FAST:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
            let fast=*FAST.get_or_init(||std::env::var("XRAY_FAST_RENDER").as_deref()==Ok("1"));
            let far=observer_distance>(if fast{35.}else{55.});
            let channel_transition=visual.blend.channels.active()||matches!(&sample.key,ClipKey::Named(n,_) if visual.model.masks.contains_key(n));
            // Never retain a hidden slot or outdated world transform on reassignment.
            let stable=!fresh&&alpha>=1.&&!channel_transition&&(named_key_is_locomotion(&sample)||sample.wrap)&&same_yaw(visual.blend.last_uploaded_yaw,a.yaw)&&meshes.get(visual.first).is_some_and(|m|!m.hidden&&(m.center-Vec3::from_array(feet)).length_squared()<0.0001);
            let idle=a.motion==Motion::Idle;
            let skip=if observer_distance>(if fast{80.}else{110.}){skip_pose_at_rate(true,idle,stable,visual.elapsed,elapsed,5.)}else{skip_far_pose(far,idle,stable,visual.elapsed,elapsed)};
            if skip{continue;}
            visual.blend.last_uploaded_yaw=Some(a.yaw);
            let underlying=fallback.and_then(|i|visual.model.clips[i].as_ref().filter(|c|c.valid()).map(|c|Sample{
                key:ClipKey::Motion(i),frame:curve_phase.map(|p|p*c.len().saturating_sub(1) as f32).unwrap_or_else(||if hold{0.}else{(visual.blend.base_clock.rem_euclid(c.seconds)/c.seconds)*c.len() as f32}),wrap:curve_phase.is_none()&&!hold
            })).unwrap_or(Sample{key:ClipKey::Rest,frame:0.,wrap:false});
            let palette=visual.model.rig.as_ref().and_then(|rig|{
                let partial=exiting.is_none()&&matches!(&sample.key,ClipKey::Named(n,_) if visual.model.masks.contains_key(n));
                let base_only=matches!(&sample.key,ClipKey::Motion(_)|ClipKey::Rest);
                let mut pose=if partial||base_only{
                    let had=visual.blend.channels.active();
                    visual.blend.channels.update(&visual.model,partial.then_some(&sample),elapsed);
                    if partial||had{
                        // The independent mixer owns these transitions, not
                        // the full-body crossfade. Avoid resurrecting a faded clip.
                        visual.blend.source=None;
                        visual.blend.channels.pose(&visual.model,&underlying)?
                    }else{
                        let target=visual.model.bone_pose(&sample)?;
                        if let Some(source)=visual.blend.source.as_ref(){let origin=visual.model.layered_pose(source,&underlying)?;xray_game::skeleton::blend(&origin,&target,alpha)?}else{target}
                    }
                }else{
                    visual.blend.channels.clear();
                    let target=visual.model.bone_pose(&sample)?;
                    if let Some(source)=visual.blend.source.as_ref(){let origin=visual.model.layered_pose(source,&underlying)?;xray_game::skeleton::blend(&origin,&target,alpha)?}else{target}
                };
                if named_key_is_locomotion(&sample)&&observer_distance<(if a.motion==Motion::Run{10.}else{18.}){
                    ik::apply(rig,&mut pose,feet,a.yaw,observer,world,a.motion,elapsed,&mut visual.blend.ik);
                }else{visual.blend.ik=Default::default();}
                rig.palette(&pose).filter(|p|p.iter().all(|m|m.is_finite()))
            }).or_else(||{
                let rig=visual.model.rig.as_ref()?;
                let pose=visual.model.bone_pose(&underlying)?;
                rig.palette(&pose).filter(|p|p.iter().all(|m|m.is_finite()))
            });
            packed_palette.clear();
            if skinning.is_some(){if let Some(palette)=palette.as_ref().filter(|p|p.iter().all(|m|m.is_finite())){packed_palette.extend(palette.iter().map(|m|m.to_cols_array()));}}
            let (positions,next,blend)=visual.model.sample(&sample);
            let source=visual.blend.source.as_ref().map(|s|visual.model.sample(s));
            let (s,c)=a.yaw.sin_cos();
            for (j,local) in positions.iter().enumerate(){
                let Some(mesh)=meshes.get_mut(visual.first+j) else{continue;};
                mesh.hidden=!a.online||mesh.base_vertices.len()!=local.len();
                if mesh.hidden{continue;}
                if let Some(skinning)=skinning.filter(|s|s.supports_part(visual.first+j,packed_palette.len())){
                    let encoder=encoder.get_or_insert_with(||device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("NPC skinning")}));
                    if skinning.encode(visual.first+j,&packed_palette,feet,s,c,queue,encoder){
                        mesh.center=Vec3::from_array(feet);dispatched=true;continue;
                    }
                }
                let other=next.get(j).filter(|p|p.len()==local.len()).unwrap_or(local);
                let from=source.and_then(|(a,b,t)|Some((a.get(j)?,b.get(j)?,t))).filter(|(a,b,_)|a.len()==local.len()&&b.len()==local.len());
                for (i,((v,p),q)) in mesh.base_vertices.iter_mut().zip(local).zip(other).enumerate(){
                    let p:[f32;3]=if let (Some(rig),Some(palette))=(&visual.model.rig,&palette){rig.skin_vertex(j,i,*p,palette)}else{std::array::from_fn(|k|{
                        let target=p[k]+(q[k]-p[k])*blend;
                        if let Some((a,b,t))=from{let origin=a[i][k]+(b[i][k]-a[i][k])*t;origin+(target-origin)*alpha}else{target}
                    })};
                    v.position=[feet[0]+c*p[0]+s*p[2],feet[1]+p[1],feet[2]-s*p[0]+c*p[2]];
                }
                mesh.center=Vec3::from_array(feet);
                queue.write_buffer(&mesh.vertices,0,bytemuck::cast_slice(&mesh.base_vertices));
            }
        }
        if dispatched{if let Some(encoder)=encoder{queue.submit(std::iter::once(encoder.finish()));}}
        for (id,epoch,mark,enter) in marked{let _=self.sim.queue_animation_boundary(id,epoch,&mark,enter);}
        for id in completed{let _=self.sim.queue_signal(id,"anim_end");}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn missing_idle_prefers_available_original_pose(){
        assert_eq!(fallback_slot(0,[false,true,true]),Some(1));
        assert_eq!(fallback_slot(0,[false,false,true]),Some(2));
        assert_eq!(fallback_slot(2,[true,true,false]),Some(1));
        assert_eq!(fallback_slot(0,[false;3]),None);
    }
    #[test]fn lod_preserves_first_pose_and_moving_agents(){
        assert!(skip_far_pose(true,true,true,0.16,0.04));
        assert!(!skip_far_pose(true,true,true,0.21,0.05));
        assert!(!skip_far_pose(true,true,false,0.16,0.04));
        assert!(!skip_far_pose(true,false,true,0.16,0.04));
        assert!(!skip_far_pose(false,true,true,0.16,0.04));
    }
    #[test]fn pose_lod_preserves_rotation_and_timing(){assert!(!same_yaw(None,0.));assert!(!same_yaw(Some(0.),0.2));assert!(same_yaw(Some(0.),0.0001));assert!(same_yaw(Some(std::f32::consts::TAU-0.0001),0.0001));assert!(skip_pose_at_rate(true,true,true,0.15,0.05,5.));assert!(!skip_pose_at_rate(true,true,true,0.21,0.05,5.));}
    #[test]fn player_visual_invalidation_discards_previous_pose_stamp(){
        let model=Arc::new(Model{rest:vec![],clips:[None,None,None],named:Default::default(),rig:None,masks:Default::default(),metadata:Default::default()});
        let mut visual=PlayerVisual::new(0,model);
        visual.elapsed=5.;
        visual.last_upload=Some(PlayerVisualStamp{feet:[1.,2.,3.],yaw:0.,visible:true,mode:0,epoch:1});
        visual.blend.update(&Sample{key:ClipKey::Rest,frame:0.,wrap:false},0.1);
        visual.invalidate();
        assert_eq!(visual.elapsed,0.);assert!(visual.last_upload.is_none());assert!(visual.blend.last.is_none());
    }
    #[test]fn crossfade_changes_clip_without_vertex_storage(){
        let mut b=Crossfade::default();
        let a=Sample{key:ClipKey::Motion(0),frame:0.,wrap:true};let c=Sample{key:ClipKey::Motion(1),frame:0.,wrap:true};
        assert_eq!(b.update(&a,0.05),1.);assert_eq!(b.update(&c,0.05),0.15625);
        assert!(b.source.is_some());assert_eq!(b.update(&c,0.2),1.);assert!(b.source.is_none());
    }
}

/// Player body is independent of the NPC slot allocator and A-Life IDs.
#[derive(Clone,Copy,Debug,PartialEq)]
struct PlayerVisualStamp{feet:[f32;3],yaw:f32,visible:bool,mode:usize,epoch:u64}
pub struct PlayerVisual{pub(super) first:usize,pub(super) model:Arc<Model>,elapsed:f32,last_upload:Option<PlayerVisualStamp>,blend:Crossfade}
impl PlayerVisual{
    pub fn new(first:usize,model:Arc<Model>)->Self{Self{first,model,elapsed:0.,last_upload:None,blend:Default::default()}}
    fn invalidate(&mut self){self.elapsed=0.;self.last_upload=None;self.blend.reset();}
    pub(super) fn update(&mut self,dt:f32,feet:[f32;3],motion:xray_physics::MotionSample,yaw:f32,visible:bool,meshes:&mut [GpuMesh],queue:&wgpu::Queue,device:&wgpu::Device,skinning:Option<&super::skinning::Skinning>){
        if !yaw.is_finite()||feet.iter().any(|v|!v.is_finite()){return;}
        let dt=if dt.is_finite(){dt.clamp(0.,0.1)}else{0.};
        // Use the last resolved physics tick, not frame-to-frame graphics
        // distances (which alternate between zero and a full step at high FPS).
        let mode=player_motion(motion.horizontal_speed());
        let stamp=PlayerVisualStamp{feet,yaw,visible,mode,epoch:motion.epoch};
        if dt==0.&&self.last_upload==Some(stamp){return;}
        if self.last_upload.is_some_and(|last|last.epoch!=stamp.epoch){
            self.elapsed=0.;self.blend.reset();
        }
        self.last_upload=Some(stamp);
        self.elapsed=(self.elapsed+dt).rem_euclid(3600.);
        let sample=fallback_slot(mode,std::array::from_fn(|i|self.model.clips[i].as_ref().is_some_and(Clip::valid))).map_or(Sample{key:ClipKey::Rest,frame:0.,wrap:false},|i|{
            let c=self.model.clips[i].as_ref().unwrap();Sample{key:ClipKey::Motion(i),frame:self.elapsed.rem_euclid(c.seconds)/c.seconds*c.len() as f32,wrap:true}
        });
        let alpha=self.blend.update(&sample,dt);
        let palette=self.model.rig.as_ref().and_then(|rig|{
            let target=self.model.bone_pose(&sample)?;
            let pose=self.blend.source.as_ref().and_then(|s|self.model.bone_pose(s)).and_then(|source|xray_game::skeleton::blend(&source,&target,alpha)).unwrap_or(target);
            rig.palette(&pose).filter(|p|p.iter().all(|m|m.is_finite()))
        });
        let packed=palette.as_ref().map(|p|p.iter().map(|m|m.to_cols_array()).collect::<Vec<_>>()).unwrap_or_default();
        let mut encoder=None;let mut dispatched=false;
        let(s,c)=yaw.sin_cos();
        for(j,rest)in self.model.rest.iter().enumerate(){
            let Some(mesh)=meshes.get_mut(self.first+j)else{continue;};
            let valid=mesh.base_vertices.len()==rest.len();
            mesh.hidden=!visible||!valid;
            mesh.actor_shadow_only=!visible&&valid;
            if !valid{continue;}
            if let Some(gpu)=skinning.filter(|g|g.supports_part(self.first+j,packed.len())){
                let enc=encoder.get_or_insert_with(||device.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("actor skinning")}));
                if gpu.encode(self.first+j,&packed,feet,s,c,queue,enc){mesh.center=Vec3::from_array(feet);dispatched=true;continue;}
            }
            for(i,(v,p))in mesh.base_vertices.iter_mut().zip(rest).enumerate(){
                let p=match(&self.model.rig,&palette){(Some(r),Some(m))=>r.skin_vertex(j,i,*p,m),_=>*p};
                v.position=[feet[0]+c*p[0]+s*p[2],feet[1]+p[1],feet[2]-s*p[0]+c*p[2]];
            }
            mesh.center=Vec3::from_array(feet);queue.write_buffer(&mesh.vertices,0,bytemuck::cast_slice(&mesh.base_vertices));
        }
        if dispatched{if let Some(enc)=encoder{queue.submit(std::iter::once(enc.finish()));}}
    }
}
fn player_motion(speed:f32)->usize{
    if !speed.is_finite()||!(0.0..=120.).contains(&speed){return 0;}
    if speed>3.5{2}else if speed>0.15{1}else{0}
}
#[cfg(test)]
#[test]fn player_motion_is_selected_from_measured_speed(){
    assert_eq!(player_motion(f32::NAN),0);assert_eq!(player_motion(-1.),0);assert_eq!(player_motion(1000.),0);
    assert_eq!(player_motion(0.),0);assert_eq!(player_motion(2.),1);assert_eq!(player_motion(6.),2);
}
