#![forbid(unsafe_code)]
//! Static collision geometry and a fixed-step kinematic character.
use rapier3d::{prelude::*, control::{KinematicCharacterController, CharacterAutostep, CharacterLength}, parry::shape::Capsule};

use xray_core::time::{FixedStepClock, StepClockStats};

const PHYSICS_HZ:u32=60;
const MAX_FRAME_STEPS:u32=6;
pub const DT:f32=1.0/PHYSICS_HZ as f32;
const RADIUS:f32=0.28;
const STAND:f32=1.78;
const CROUCH:f32=1.15;
const CROUCH_EYE:f32=1.02;
const STAND_EYE:f32=1.62;
const GAP:f32=0.025;
const NPC_TAG:u128=0x5852524e5043;
const PLAYER_TAG:u128=0x585252504c52;
mod npc;
mod support;
pub mod controller;
pub mod material;
pub use npc::NpcContact;
pub use controller::{CharacterPose,ControllerConfig,MotionSample,PresentationSample};
pub use support::{GroundSupport,SupportQueryStats};
use controller::{PlanarMotion,PoseHistory,MAX_TICK_TRAVEL};
use support::SupportCache;

static NEXT_WORLD_ID:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);

pub struct CollisionWorld {
    bodies:RigidBodySet,
    colliders:ColliderSet,
    queries:QueryPipeline,
    static_mesh:ColliderHandle,face_sectors:Vec<u16>,face_materials:Vec<u16>,materials:material::Library,
    npc:npc::Registry,world_id:u64,static_revision:u64,
    min:[f32;3],
    max:[f32;3],
    pub triangles:usize,
    pub rejected:usize,
}
fn finite(p:[f32;3])->bool{p.iter().all(|v|v.is_finite()&&v.abs()<1.0e6)}
fn valid_box(min:[f32;3],max:[f32;3])->bool{finite(min)&&finite(max)&&(0..3).all(|i|min[i]<=max[i])}
impl CollisionWorld {
    pub fn new(vertices:Vec<[f32;3]>,faces:Vec<[u32;3]>)->Result<Self,String>{Self::new_with_sectors(vertices,faces,Vec::new())}
    pub fn new_with_sectors(vertices:Vec<[f32;3]>,faces:Vec<[u32;3]>,sectors:Vec<u16>)->Result<Self,String>{
        Self::new_with_materials(vertices,faces,sectors,Vec::new())
    }
    pub fn new_with_materials(vertices:Vec<[f32;3]>,faces:Vec<[u32;3]>,sectors:Vec<u16>,materials:Vec<u16>)->Result<Self,String>{
        if !sectors.is_empty()&&sectors.len()!=faces.len(){return Err("collision sector count mismatch".into());}
        if !materials.is_empty()&&materials.len()!=faces.len(){return Err("collision material count mismatch".into());}
        if vertices.is_empty()||faces.is_empty()||vertices.len()>4_000_000||faces.len()>6_000_000{return Err("collision mesh count outside budget".into());}
        if vertices.iter().any(|&v|!finite(v)){return Err("invalid collision coordinates".into());}
        let mut min=[f32::INFINITY;3];let mut max=[f32::NEG_INFINITY;3];
        let points:Vec<Point<Real>>=vertices.into_iter().map(|p|{
            for i in 0..3{min[i]=min[i].min(p[i]);max[i]=max[i].max(p[i]);}
            point![p[0],p[1],p[2]]
        }).collect();
        let count=faces.len();
        let mut valid=Vec::with_capacity(count);
        let mut face_sectors=Vec::new();let mut face_materials=Vec::new();
        for (index,f) in faces.into_iter().enumerate() {
            if f.iter().any(|&i|i as usize>=points.len()){return Err("collision index out of bounds".into());}
            let a=points[f[0] as usize];let b=points[f[1] as usize];let c=points[f[2] as usize];
            if (b-a).cross(&(c-a)).norm_squared()>1.0e-12{valid.push(f);if let Some(&sector)=sectors.get(index){face_sectors.push(sector);}if let Some(&m)=materials.get(index){face_materials.push(m);}}
        }
        let triangles=valid.len();if triangles==0{return Err("no nondegenerate collision faces".into());}
        let bodies=RigidBodySet::new();
        let mut colliders=ColliderSet::new();
        let static_mesh=colliders.insert(ColliderBuilder::trimesh(points,valid).build());
        let mut queries=QueryPipeline::new();queries.update(&colliders);
        let world_id=NEXT_WORLD_ID.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
        Ok(Self{bodies,colliders,queries,static_mesh,face_sectors,face_materials,materials:Default::default(),npc:Default::default(),world_id,static_revision:0,min,max,triangles,rejected:count-triangles})
    }
    pub fn install_materials(&mut self,library:material::Library){self.materials=library;}
    /// Local support surface; character proxies are excluded and non-static
    /// supports have no triangle material. The shape sweep remains the
    /// authority for grounded state.
    pub fn support_at(&self,feet:[f32;3])->Option<GroundSupport>{
        if !finite(feet){return None;}
        let ray=Ray::new(point![feet[0],feet[1]+0.15,feet[2]],vector![0.,-1.,0.]);
        let (handle,hit)=self.queries.cast_ray_and_get_normal(&self.bodies,&self.colliders,&ray,0.5,false,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG))?;
        let normal=[hit.normal.x,hit.normal.y,hit.normal.z];
        if normal.iter().any(|v|!v.is_finite())||normal[1]<0.65||!(0.0..=0.5).contains(&hit.time_of_impact){return None;}
        let material=if handle==self.static_mesh&&!self.face_materials.is_empty(){
            match hit.feature{
                rapier3d::parry::shape::FeatureId::Face(id)=>{
                    let n=self.face_materials.len();let id=id as usize;
                    if id<n.saturating_mul(2){self.face_materials.get(id%n).copied()}else{None}
                },
                _=>None,
            }
        }else{None};
        Some(GroundSupport{ray_distance:hit.time_of_impact,normal,material})
    }
    /// Short material query, maintaining the existing public API.
    pub fn ground_material(&self,feet:[f32;3])->Option<u16>{
        if self.face_materials.is_empty(){return None;}
        self.support_at(feet)?.material
    }
    pub fn ground_speed_factor(&self,feet:[f32;3])->f32{
        self.ground_material(feet).and_then(|id|self.materials.get(id)).map_or(1.,|m|m.flotation)
    }
    /// Authored CFORM sector at the nearest downward (then upward) hit.
    pub fn camera_sector(&self,origin:[f32;3])->Option<u16>{
        if !finite(origin)||self.face_sectors.is_empty(){return None;}
        let collider=self.colliders.get(self.static_mesh)?;
        for y in [-1.,1.]{
            let ray=Ray::new(point![origin[0],origin[1],origin[2]],vector![0.,y,0.]);
            if let Some(hit)=collider.shape().cast_ray_and_get_normal(collider.position(),&ray,50.,false){
                if let rapier3d::parry::shape::FeatureId::Face(id)=hit.feature{
                    let n=self.face_sectors.len();let id=id as usize;
                    if id<n.saturating_mul(2){return self.face_sectors.get(id%n).copied();}
                }
            }
        }None
    }
    /// Conservative portal seed: a distant floor or disagreeing nearby
    /// ceiling must not select an arbitrary sector and hide the scene.
    pub fn camera_sector_near(&self,origin:[f32;3])->Option<u16>{
        if !finite(origin)||self.face_sectors.is_empty(){return None;}
        let collider=self.colliders.get(self.static_mesh)?;
        let mut sector=None;
        for y in [-1.,1.]{
            let ray=Ray::new(point![origin[0],origin[1],origin[2]],vector![0.,y,0.]);
            if let Some(hit)=collider.shape().cast_ray_and_get_normal(collider.position(),&ray,6.,false){
                let rapier3d::parry::shape::FeatureId::Face(id)=hit.feature else{return None;};
                let n=self.face_sectors.len();let id=id as usize;
                if id>=n.saturating_mul(2){return None;}
                let next=self.face_sectors.get(id%n).copied()?;
                if sector.is_some_and(|s|s!=next){return None;}
                sector=Some(next);
            }
        }
        sector
    }
    fn clear(&self,feet:[f32;3],height:f32)->bool{
        if !finite(feet)||!(RADIUS*2.0..=3.0).contains(&height){return false;}
        self.queries.intersection_with_shape(&self.bodies,&self.colliders,&pose(feet,height),&capsule(height),QueryFilter::default().predicate(&|_,c|c.user_data!=PLAYER_TAG)).is_none()
    }
    fn clear_static(&self,feet:[f32;3],height:f32)->bool{
        if !finite(feet)||!(RADIUS*2.0..=3.0).contains(&height){return false;}
        self.queries.intersection_with_shape(&self.bodies,&self.colliders,&pose(feet,height),&capsule(height),QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG)).is_none()
    }
    /// Static world and enabled object occlusion; character proxies do not block their own interaction.
    pub fn interaction_clear(&self,from:[f32;3],to:[f32;3])->bool{
        if !finite(from)||!finite(to){return false;}
        let delta=vector![to[0]-from[0],to[1]-from[1],to[2]-from[2]];
        let length=delta.norm();if !length.is_finite()||length>8.{return false;}if length<0.001{return true;}
        let ray=Ray::new(point![from[0],from[1],from[2]],delta/length);
        self.queries.cast_ray_and_get_normal(&self.bodies,&self.colliders,&ray,length,true,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG)).is_none()
    }
    fn ground(&self,origin:[f32;3],distance:f32)->Option<[f32;3]>{
        if !finite(origin)||!distance.is_finite()||distance<=0.||distance>2_000_010.{return None;}
        let ray=Ray::new(point![origin[0],origin[1],origin[2]],vector![0.,-1.,0.]);
        let (_,hit)=self.queries.cast_ray_and_get_normal(&self.bodies,&self.colliders,&ray,distance,false,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG))?;
        if hit.normal.y<0.65{return None;}
        let feet=[origin[0],origin[1]-hit.time_of_impact+GAP*2.,origin[2]];
        self.clear_static(feet,STAND).then_some(feet)
    }
    /// Limit a graph edge by a capsule sweep. Keep navigation on the edge:
    /// no lateral sliding, no root-motion teleport or off-graph correction.
    pub fn npc_edge_fraction(&self,from:[f32;3],to:[f32;3])->f32{self.npc_edge_fraction_for(None,from,to)}
    pub fn npc_edge_fraction_for(&self,id:Option<u32>,from:[f32;3],to:[f32;3])->f32{
        if !finite(from)||!finite(to){return 0.;}
        let delta=vector![to[0]-from[0],to[1]-from[1],to[2]-from[2]];
        let len2=delta.norm_squared();
        if len2<=1.0e-8{return 1.;}if len2>36.{return 0.;}
        let mut feet=from;feet[1]+=id.and_then(|id|self.npc_contact(id)).map_or(GAP*2.,|p|(p.feet[1]-p.anchor[1]).clamp(-0.45,0.45));
        let grounded=id.and_then(|id|self.npc_contact(id)).is_some_and(|p|p.grounded);
        let controller=KinematicCharacterController{offset:CharacterLength::Absolute(GAP),slide:false,
            autostep:if grounded{Some(CharacterAutostep{max_height:CharacterLength::Absolute(0.22),min_width:CharacterLength::Absolute(0.2),include_dynamic_bodies:false})}else{None},
            snap_to_ground:None,max_slope_climb_angle:45f32.to_radians(),..Default::default()};
        // NPC crowd queries use current A-Life positions; registered NPC
        // colliders are for the player, not stale duplicate NPC obstacles.
        let moved=controller.move_shape(0.1,&self.bodies,&self.colliders,&self.queries,&capsule(STAND),&pose(feet,STAND),delta,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG),|_|{}).translation;
        let horizontal=vector![delta.x,0.,delta.z];let h2=horizontal.norm_squared();
        let fraction=if grounded&&h2>1.0e-8{moved.dot(&horizontal)/h2}else{moved.dot(&delta)/len2};
        if !fraction.is_finite(){return 0.;}
        let fraction=fraction.clamp(0.,1.);
        let error=moved-delta*fraction;
        if vector![error.x,0.,error.z].norm()>0.05||error.y.abs()>(if grounded{0.25}else{0.05}){return 0.;}
        fraction
    }
    /// Local foot contact ray without player capsule-clearance requirement.
    /// No long-range floor snapping or steep surface contacts.
    pub fn npc_foot_ground(&self,point:[f32;3])->Option<[f32;3]>{self.npc_foot_contact(point).map(|p|p.0)}
    pub fn npc_foot_contact(&self,point:[f32;3])->Option<([f32;3],[f32;3])>{
        if !finite(point){return None;}
        let origin=[point[0],point[1]+0.18,point[2]];
        let ray=Ray::new(point![origin[0],origin[1],origin[2]],vector![0.,-1.,0.]);
        let (_,hit)=self.queries.cast_ray_and_get_normal(&self.bodies,&self.colliders,&ray,0.36,false,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG))?;
        if hit.normal.y<0.7{return None;}
        Some(([point[0],origin[1]-hit.time_of_impact,point[2]],[hit.normal.x,hit.normal.y,hit.normal.z]))
    }
    /// Prefer authored level.game respawn candidates. These are not campaign start records.
    /// Fallback is a deterministic overhead survey of the collision bounds.
    pub fn spawn(&self,candidates:&[[f32;3]])->Result<[f32;3],String>{
        for &p in candidates.iter().take(4096){
            if finite(p){if let Some(feet)=self.ground([p[0],p[1]+0.5,p[2]],6.){return Ok(feet);}}
        }
        let span=self.max[1]-self.min[1]+4.;
        for (u,v) in [(0.5,0.5),(0.45,0.5),(0.55,0.5),(0.5,0.45),(0.5,0.55),(0.35,0.35),(0.65,0.35),(0.35,0.65),(0.65,0.65),(0.25,0.5),(0.75,0.5),(0.5,0.25),(0.5,0.75)]{
            let x=self.min[0]+(self.max[0]-self.min[0])*u;
            let z=self.min[2]+(self.max[2]-self.min[2])*v;
            if let Some(feet)=self.ground([x,self.max[1]+2.,z],span){return Ok(feet);}
        }
        Err("no clear standing position found in collision mesh".into())
    }
    pub fn below_world(&self,feet:[f32;3])->bool{!finite(feet)||feet[1]<self.min[1]-20.}
}
fn capsule(height:f32)->Capsule{Capsule::new_y(height*0.5-RADIUS,RADIUS)}
fn pose(feet:[f32;3],height:f32)->Isometry<Real>{Isometry::translation(feet[0],feet[1]+height*0.5,feet[2])}

#[derive(Clone,Copy,Debug,Default)]
pub struct Input{pub move_x:f32,pub move_z:f32,pub sprint:bool,pub crouch:bool,pub jump:bool}
pub struct Player{
    pub vitals:xray_game::inventory::Vitals,pub feet:[f32;3],pub grounded:bool,pub crouched:bool,
    vertical:f32,spawn:[f32;3],condition:Option<xray_game::actor::ConditionProfile>,
    condition_flags:xray_game::actor::ConditionFlags,carried_ratio:f32,
    controller:ControllerConfig,planar:PlanarMotion,actual_velocity:[f32;3],motion_epoch:u64,support:SupportCache,
}
impl Player{
    pub fn new(feet:[f32;3])->Self{Self{
        vitals:Default::default(),feet,grounded:false,crouched:false,vertical:0.,spawn:feet,
        condition:None,condition_flags:Default::default(),carried_ratio:0.,
        controller:Default::default(),planar:Default::default(),actual_velocity:[0.;3],motion_epoch:0,support:Default::default(),
    }}
    pub fn reset(&mut self){
        let vitals=self.vitals;let condition=self.condition;let flags=self.condition_flags;let carried=self.carried_ratio;
        let controller=self.controller;let epoch=self.motion_epoch.wrapping_add(1);
        *self=Self::new(self.spawn);self.vitals=vitals;self.condition=condition;self.condition_flags=flags;
        self.carried_ratio=carried;self.controller=controller;self.motion_epoch=epoch;
    }
    fn reset_kinematics(&mut self){
        self.vertical=0.;self.grounded=false;self.planar.reset();self.actual_velocity=[0.;3];
        self.motion_epoch=self.motion_epoch.wrapping_add(1);self.support.clear();
    }
    pub fn controller_config(&self)->ControllerConfig{self.controller}
    pub fn set_controller_config(&mut self,config:ControllerConfig)->Result<(),String>{
        if !config.valid(){return Err("invalid character controller configuration".into());}
        self.controller=config;Ok(())
    }
    pub fn motion_sample(&self)->MotionSample{
        MotionSample{velocity:self.actual_velocity,grounded:self.grounded,crouched:self.crouched,epoch:self.motion_epoch}
    }
    pub fn pose(&self)->CharacterPose{CharacterPose{feet:self.feet,eye_height:if self.crouched{CROUCH_EYE}else{STAND_EYE}}}
    pub fn support_stats(&self)->SupportQueryStats{self.support.stats()}
    fn cached_ground_material(&mut self,world:&CollisionWorld)->Option<u16>{
        if world.face_materials.is_empty(){return None;}
        self.support.query(world,self.feet)?.material
    }
    pub fn set_condition_profile(&mut self,p:xray_game::actor::ConditionProfile){self.condition=Some(p);self.condition_flags=Default::default();self.condition_flags.update(p,self.vitals.stamina());}
    pub fn set_carried_weight(&mut self,grams:u64,capacity:u64){self.carried_ratio=if capacity>0{(grams as f32/capacity as f32).clamp(0.,100.)}else{0.};}
    pub fn eye(&self)->[f32;3]{self.pose().eye()}
    pub fn step(&mut self,world:&CollisionWorld,input:Input){
        if world.below_world(self.feet){self.reset();return;}
        if input.crouch{self.crouched=true;}
        else if self.crouched&&world.clear(self.feet,STAND){self.crouched=false;}
        let height=if self.crouched{CROUCH}else{STAND};
        let shape=capsule(height);let position=pose(self.feet,height);
        let mut horizontal=vector![input.move_x,0.,input.move_z];
        if !horizontal.iter().all(|v|v.is_finite()){horizontal=Vector::zeros();}
        let peak=horizontal.x.abs().max(horizontal.z.abs());
        if peak>1.{horizontal/=peak;}
        if horizontal.norm_squared()>1.{horizontal=horizontal.normalize();}
        if let Some(p)=self.condition{self.condition_flags.update(p,self.vitals.stamina());}
        let blocked=self.vitals.health()<=0.||self.condition.is_some()&&self.condition_flags.cant_walk;
        if blocked{horizontal=Vector::zeros();self.planar.reset();}
        let moving=horizontal.norm_squared()>0.01&&!blocked;
        let can_sprint=if self.condition.is_some(){self.vitals.health()>0.&&!self.condition_flags.cant_sprint}else{self.vitals.can_sprint()};
        let sprinting=!self.crouched&&self.grounded&&input.sprint&&moving&&can_sprint;
        if let Some(p)=self.condition{
            if self.vitals.health()>0.{self.vitals.change_power(p.delta(DT,self.carried_ratio,moving,sprinting,sprinting));}
        }else{self.vitals.step(DT,sprinting);}
        let speed=if self.vitals.health()<=0.{0.}else if self.crouched{1.5}else if sprinting{5.5}else{3.};
        if input.jump&&self.grounded&&!self.crouched{
            let jumped=if let Some(p)=self.condition{!self.condition_flags.cant_walk&&self.vitals.jump_with_cost(p.jump_cost(self.carried_ratio))}else{self.vitals.jump()};
            if jumped{self.vertical=self.condition.map_or(4.5,|p|p.jump_speed);self.grounded=false;}
        }
        self.vertical=(self.vertical-9.81*DT).max(-35.);
        let surface=if self.grounded&&moving{
            self.cached_ground_material(world).and_then(|id|world.materials.get(id)).map_or(1.,|m|m.flotation)
        }else{1.};
        self.planar.drive([horizontal.x*speed*surface,horizontal.z*speed*surface],self.grounded,DT,self.controller);
        let planar=self.planar.velocity();
        let desired=vector![planar[0]*DT,self.vertical*DT,planar[1]*DT];
        let controller=self.controller.traversal(self.grounded,planar[0].hypot(planar[1])>0.01,self.vertical<=0.,GAP);
        let movement=controller.move_shape(DT,&world.bodies,&world.colliders,&world.queries,&shape,&position,desired,QueryFilter::default().predicate(&|_,c|c.user_data!=PLAYER_TAG),|_|{});
        // Autostep may finish above the new support without reporting ground.
        // Recheck the final capsule with a bounded downward sweep, never a ray
        // or an unconditional position correction. Do not snap during jumps.
        let mut movement=movement;
        if self.grounded && self.vertical<=0. && !movement.grounded && self.controller.ground_snap>0. {
            let end=position.translation.vector+movement.translation;
            let mut probe_pose=position;
            probe_pose.translation.vector=end;
            let probe=self.controller.traversal(false,false,true,GAP);
            let contact=probe.move_shape(DT,&world.bodies,&world.colliders,&world.queries,&shape,&probe_pose,vector![0.,-self.controller.ground_snap,0.],QueryFilter::default().predicate(&|_,c|c.user_data!=PLAYER_TAG),|_|{});
            if contact.grounded && contact.translation.iter().all(|v|v.is_finite()) && contact.translation.y<=0. && contact.translation.norm()<=self.controller.ground_snap+GAP {
                movement.translation+=contact.translation;
                movement.grounded=true;
            }
        }
        let next=std::array::from_fn(|i|self.feet[i]+movement.translation[i]);
        if !finite(next)||!movement.translation.iter().all(|v|v.is_finite())||movement.translation.norm_squared()>MAX_TICK_TRAVEL*MAX_TICK_TRAVEL{
            self.reset_kinematics();return;
        }
        let measured=std::array::from_fn(|i|(next[i]-self.feet[i])/DT);
        self.feet=next;
        self.actual_velocity=measured;
        self.planar.resolve([measured[0],measured[2]]);
        self.grounded=movement.grounded&&self.vertical<=0.;
        if self.grounded || (self.vertical>0.&&movement.translation.y<desired.y*0.5){self.vertical=0.;}
    }
}
pub struct Session{pub world:CollisionWorld,pub player:Player,clock:FixedStepClock,pending_jump:bool,presentation:PoseHistory,presentation_epoch:u64}
impl Session{
    pub fn new(world:CollisionWorld,candidates:&[[f32;3]])->Result<Self,String>{
        let spawn=world.spawn(candidates)?;
        let clock=FixedStepClock::new(PHYSICS_HZ,MAX_FRAME_STEPS).expect("constant physics clock configuration");
        let player=Player::new(spawn);
        let presentation=PoseHistory::new(player.pose()).ok_or("invalid initial presentation pose")?;
        let presentation_epoch=player.motion_epoch;
        Ok(Self{world,player,clock,pending_jump:false,presentation,presentation_epoch})
    }
    pub fn reset(&mut self){
        self.player.reset();self.clock.reset();self.pending_jump=false;
        self.snap_presentation();self.world.clear_character_registry();
        self.world.sync_player(self.player.feet,self.player.crouched);
    }
    /// A pause or focus loss discards unconsumed fractional time and input
    /// edges without touching the simulated world or already completed steps.
    pub fn suspend_timing(&mut self){
        self.reconcile_external_pose();
        self.clock.discard_pending();
        self.pending_jump=false;
        self.snap_presentation();
    }
    fn snap_presentation(&mut self){
        self.presentation.snap(self.player.pose());self.presentation_epoch=self.player.motion_epoch;
    }
    fn reconcile_external_pose(&mut self){
        let current=self.player.pose();
        if !current.valid(){
            // Reject invalid public pose edits at the boundary, even when
            // no fixed step is due. Recover using the existing reset policy.
            let fallback=self.presentation.current();
            self.player.reset();
            // The public Player can itself be replaced by a caller. If its
            // stored origin is invalid too, retain the last valid history pose.
            if !self.player.pose().valid(){
                self.player.feet=fallback.feet;self.player.spawn=fallback.feet;
                self.player.crouched=fallback.eye_height==CROUCH_EYE;
            }
            self.snap_presentation();self.clock.discard_pending();self.pending_jump=false;
            self.world.sync_player(self.player.feet,self.player.crouched);
        }else if current!=self.presentation.current()||self.player.motion_epoch!=self.presentation_epoch{
            // A direct reset already cleared velocity. External writes to
            // the public feet/stance fields must also clear old kinematics.
            if self.player.motion_epoch==self.presentation_epoch{self.player.reset_kinematics();}
            self.snap_presentation();self.clock.discard_pending();self.pending_jump=false;
            self.world.sync_player(self.player.feet,self.player.crouched);
        }
    }
    pub fn timing_stats(&self)->StepClockStats{self.clock.stats()}
    /// Visual position is one fixed tick behind at most. Direct edits of
    /// the public authoritative pose never get blended across the world.
    pub fn presentation_pose(&self)->CharacterPose{self.presentation_sample().pose}
    /// Fetch pose and motion together, including between a public pose edit
    /// and the next physics step. The predicted discontinuity epoch matches
    /// reconciliation so animation resets at most once for that boundary.
    pub fn presentation_sample(&self)->PresentationSample{
        let current=self.player.pose();
        let motion=self.player.motion_sample();
        if !current.valid(){
            let pose=self.presentation.current();
            return PresentationSample{pose,motion:MotionSample{epoch:motion.epoch.wrapping_add(1),crouched:pose.eye_height==CROUCH_EYE,..Default::default()}};
        }
        if current!=self.presentation.current()||motion.epoch!=self.presentation_epoch{
            let epoch=if motion.epoch==self.presentation_epoch{motion.epoch.wrapping_add(1)}else{motion.epoch};
            return PresentationSample{pose:current,motion:MotionSample{epoch,crouched:motion.crouched,..Default::default()}};
        }
        PresentationSample{pose:self.presentation.sample(self.clock.stats().interpolation),motion}
    }
    /// Share a local support query with the physics controller.
    pub fn ground_material(&mut self)->Option<u16>{
        self.player.cached_ground_material(&self.world)
    }
    pub fn ground_support(&mut self)->Option<GroundSupport>{
        self.player.support.query(&self.world,self.player.feet)
    }
    /// Keep the existing f32 API for callers outside the renderer.
    pub fn advance(&mut self,elapsed:f32,input:Input){
        self.advance_precise(f64::from(elapsed),input);
    }
    /// Real frame delta from the shared monotonic frame clock.
    pub fn advance_precise(&mut self,elapsed:f64,mut input:Input){
        if !elapsed.is_finite()||elapsed<0.{return;}
        self.reconcile_external_pose();
        let Some(batch)=self.clock.advance(elapsed)else{return;};
        self.world.sync_player(self.player.feet,self.player.crouched);
        self.pending_jump|=input.jump;
        for _ in 0..batch.steps{
            input.jump=std::mem::take(&mut self.pending_jump);
            let epoch=self.player.motion_epoch;
            self.player.step(&self.world,input);
            self.presentation.push(self.player.pose(),self.player.motion_epoch!=epoch);
            self.presentation_epoch=self.player.motion_epoch;
        }
        self.world.sync_player(self.player.feet,self.player.crouched);
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn floor()->CollisionWorld{
        CollisionWorld::new(vec![[-20.,0.,-20.],[-20.,0.,20.],[20.,0.,20.],[20.,0.,-20.]],vec![[0,1,2],[0,2,3]]).unwrap()
    }
    fn settled(w:&CollisionWorld)->Player{
        let mut p=Player::new(w.spawn(&[[0.,1.,0.]]).unwrap());
        for _ in 0..120{p.step(w,Input::default());}p
    }
    #[test]fn face_material_survives_degenerate_filter(){
        let mut w=CollisionWorld::new_with_materials(vec![[0.,0.,0.],[0.,0.,2.],[2.,0.,0.]],vec![[0,0,0],[0,1,2]],vec![99,7],vec![123,5]).unwrap();
        let m=material::Surface{friction:1.,damping:1.,spring:1.,bounce:0.1,flotation:0.5,sound_transmission:0.};
        w.install_materials(material::Library::new([(5,m)]).unwrap());
        assert_eq!(w.ground_material([0.3,0.05,0.3]),Some(5));
        assert_eq!(w.ground_speed_factor([0.3,0.05,0.3]),0.5);
        assert_eq!(w.ground_speed_factor([100.,0.,100.]),1.);
    }
    #[test]fn rejects_bad_index(){assert!(CollisionWorld::new(vec![[0.;3]],vec![[0,1,0]]).is_err());}
    #[test]fn rejects_degenerate(){assert!(CollisionWorld::new(vec![[0.;3]],vec![[0,0,0]]).is_err());}
    #[test]fn rejects_nan(){assert!(CollisionWorld::new(vec![[f32::NAN,0.,0.]],vec![[0,0,0]]).is_err());}
    #[test]fn npc_edge_sweep_limits_wall(){
        let w=CollisionWorld::new(vec![[-20.,0.,-20.],[-20.,0.,20.],[20.,0.,20.],[20.,0.,-20.],[2.,0.,-5.],[2.,5.,-5.],[2.,5.,5.],[2.,0.,5.]],vec![[0,1,2],[0,2,3],[4,5,6],[4,6,7]]).unwrap();
        assert!(w.npc_edge_fraction([0.;3],[0.2,0.,0.])>0.99);
        assert!(w.npc_edge_fraction([1.5,0.,0.],[2.5,0.,0.])<0.5);
        assert_eq!(w.npc_edge_fraction([f32::NAN,0.,0.],[0.;3]),0.);
    }
    #[test]fn local_foot_contact_rejects_distant_and_invalid(){
        let w=floor();
        let (p,n)=w.npc_foot_contact([1.,0.08,1.]).unwrap();assert!(p[1].abs()<0.0001);assert!(n[1]>0.99);
        assert!(w.npc_foot_ground([0.,0.5,0.]).is_none());
        assert!(w.npc_foot_ground([f32::NAN,0.,0.]).is_none());
    }
    #[test]fn gravity_and_ground(){let w=floor();let p=settled(&w);assert!(p.grounded);assert!(p.feet[1].abs()<0.15);}
    #[test]fn walk(){let w=floor();let mut p=settled(&w);for _ in 0..60{p.step(&w,Input{move_x:1.,..Default::default()});}assert!(p.feet[0]>2.5&&p.feet[0]<3.2);}
    #[test]fn jump(){let w=floor();let mut p=settled(&w);p.step(&w,Input{jump:true,..Default::default()});for _ in 0..12{p.step(&w,Input::default());}assert!(p.feet[1]>0.3);for _ in 0..120{p.step(&w,Input::default());}assert!(p.grounded);}
    #[test]fn crouch_eye(){let w=floor();let mut p=settled(&w);let old=p.eye()[1];p.step(&w,Input{crouch:true,..Default::default()});assert!(p.crouched&&p.eye()[1]<old);}
    #[test]fn wall_stops_player(){
        let w=CollisionWorld::new(vec![[-20.,0.,-20.],[-20.,0.,20.],[20.,0.,20.],[20.,0.,-20.],[2.,0.,-5.],[2.,5.,-5.],[2.,5.,5.],[2.,0.,5.]],vec![[0,1,2],[0,2,3],[4,5,6],[4,6,7]]).unwrap();
        let mut p=settled(&w);for _ in 0..120{p.step(&w,Input{move_x:1.,..Default::default()});}assert!(p.feet[0]<1.9);
    }
    #[test]fn reset(){let w=floor();let mut p=settled(&w);p.feet[1]=-100.;p.step(&w,Input::default());assert!(p.feet[1]>-1.);}
}


#[derive(Clone,Copy,Debug)]
pub struct ObjectCollider(ColliderHandle);
impl CollisionWorld{
    /// Conservative axis-aligned proxy for a placed object, not its authored bone shapes.
    pub fn add_object_box(&mut self,min:[f32;3],max:[f32;3])->Result<ObjectCollider,String>{
        if !finite(min)||!finite(max)||(0..3).any(|i|max[i]-min[i]<=0.01||max[i]-min[i]>30.){return Err("invalid proxy bounds".into());}
        let half:[f32;3]=std::array::from_fn(|i|(max[i]-min[i])*0.5);
        let center:[f32;3]=std::array::from_fn(|i|(max[i]+min[i])*0.5);
        let h=self.colliders.insert(ColliderBuilder::cuboid(half[0],half[1],half[2]).translation(vector![center[0],center[1],center[2]]).build());
        self.static_revision=self.static_revision.wrapping_add(1);self.queries.update(&self.colliders);Ok(ObjectCollider(h))
    }
    pub fn set_object_enabled(&mut self,h:ObjectCollider,enabled:bool)->bool{
        if let Some(c)=self.colliders.get_mut(h.0){
            if c.is_enabled()!=enabled{c.set_enabled(enabled);self.static_revision=self.static_revision.wrapping_add(1);self.queries.update(&self.colliders);}
            true
        }else{false}
    }
    /// Remove an obsolete object proxy and invalidate cached NPC support.
    pub fn remove_object(&mut self,h:ObjectCollider)->bool{
        let mut islands=IslandManager::new();
        if self.colliders.remove(h.0,&mut islands,&mut self.bodies,false).is_none(){return false;}
        self.static_revision=self.static_revision.wrapping_add(1);self.queries.update(&self.colliders);true
    }
    pub fn player_overlaps_box(&self,p:&Player,min:[f32;3],max:[f32;3])->bool{
        if !valid_box(min,max)||!finite(p.feet){return false;}
        let height=if p.crouched{CROUCH}else{STAND};
        let lo=[p.feet[0]-RADIUS-GAP,p.feet[1]-GAP,p.feet[2]-RADIUS-GAP];
        let hi=[p.feet[0]+RADIUS+GAP,p.feet[1]+height+GAP,p.feet[2]+RADIUS+GAP];
        (0..3).all(|i|lo[i]<=max[i]&&hi[i]>=min[i])
    }
}
#[cfg(test)]
mod object_tests{
    use super::*;
    #[test]fn interaction_tracks_enabled_door(){
        let mut w=CollisionWorld::new(vec![[-5.,0.,-5.],[5.,0.,-5.],[0.,0.,5.]],vec![[0,2,1]]).unwrap();
        let h=w.add_object_box([0.9,0.1,-0.5],[1.1,2.,0.5]).unwrap();
        assert!(!w.interaction_clear([0.,1.,0.],[2.,1.,0.]));
        assert!(w.set_object_enabled(h,false));
        assert!(w.interaction_clear([0.,1.,0.],[2.,1.,0.]));
        assert!(!w.interaction_clear([f32::NAN,1.,0.],[2.,1.,0.]));
    }
    #[test]fn invalid_box(){
        let mut w=CollisionWorld::new(vec![[0.,0.,0.],[0.,0.,1.],[1.,0.,0.]],vec![[0,1,2]]).unwrap();
        assert!(w.add_object_box([0.;3],[0.;3]).is_err());
    }
    #[test]fn removed_object_invalidates_queries_and_handle(){
        let mut w=CollisionWorld::new(vec![[0.,0.,0.],[0.,0.,1.],[1.,0.,0.]],vec![[0,1,2]]).unwrap();
        let h=w.add_object_box([0.,1.,0.],[1.,2.,1.]).unwrap();
        let rev=w.static_revision;assert!(w.remove_object(h));assert_ne!(w.static_revision,rev);
        assert!(!w.set_object_enabled(h,true));assert!(!w.remove_object(h));
    }
    #[test]fn reversed_overlap_bounds_are_rejected(){
        let w=CollisionWorld::new(vec![[0.,0.,0.],[0.,0.,1.],[1.,0.,0.]],vec![[0,1,2]]).unwrap();
        let p=Player::new([0.;3]);
        assert!(!w.player_overlaps_box(&p,[0.1,0.,0.],[-0.1,1.,0.]));
    }
    #[test]fn box_toggle(){
        let mut w=CollisionWorld::new(vec![[0.,0.,0.],[0.,0.,1.],[1.,0.,0.]],vec![[0,1,2]]).unwrap();
        let h=w.add_object_box([0.,1.,0.],[1.,2.,1.]).unwrap();
        assert!(w.set_object_enabled(h,false));assert!(w.set_object_enabled(h,true));
    }
}


impl Session{
    pub fn validate_restore(&self,feet:[f32;3],health:f32,stamina:f32)->Result<(),String>{
        self.validate_pose(feet,health,stamina,false)
    }
    pub fn restore(&mut self,feet:[f32;3],health:f32,stamina:f32)->Result<(),String>{
        self.restore_pose(feet,health,stamina,false)
    }
}


impl Session{
    pub fn validate_pose(&self,feet:[f32;3],health:f32,stamina:f32,crouched:bool)->Result<(),String>{
        let mut v=self.player.vitals;v.restore(health,stamina)?;
        if self.world.below_world(feet)||!self.world.clear_static(feet,if crouched{CROUCH}else{STAND}){return Err("saved capsule is obstructed or invalid".into());}
        Ok(())
    }
    pub fn restore_pose(&mut self,feet:[f32;3],health:f32,stamina:f32,crouched:bool)->Result<(),String>{
        self.validate_pose(feet,health,stamina,crouched)?;
        self.player.feet=feet;self.player.vitals.restore(health,stamina)?;
        self.player.crouched=crouched;self.player.reset_kinematics();
        self.player.condition_flags=Default::default();if let Some(p)=self.player.condition{self.player.condition_flags.update(p,stamina);}
        self.snap_presentation();
        self.clock.reset();self.pending_jump=false;self.world.sync_player(feet,crouched);Ok(())
    }
}
#[cfg(test)]
mod runtime_tests{
    use super::*;
    #[test]fn reset_preserves_vitals(){
        let mut p=Player::new([0.;3]);p.vitals.restore(0.5,0.2).unwrap();p.reset();assert_eq!(p.vitals.health(),0.5);assert_eq!(p.vitals.stamina(),0.2);
    }
}


impl CollisionWorld{
    pub fn detail_ground(&self,base:[f32;3],height:f32)->Option<[f32;3]>{
        if base.iter().any(|v|!v.is_finite())||!height.is_finite()||!(0.0..=30.).contains(&height){return None;}
        let origin=[base[0],base[1]+height+0.5,base[2]];
        let p=self.ground(origin,height+1.)?;
        (p[1]>=base[1]-0.5&&p[1]<=origin[1]).then_some(p)
    }
}

#[cfg(test)]mod sector_tests{
    use super::*;
    #[test]fn portal_seed_rejects_distant_or_conflicting_surfaces(){
        let vertices=vec![[0.,0.,0.],[0.,0.,2.],[2.,0.,0.],[0.,3.,0.],[0.,3.,2.],[2.,3.,0.]];
        let world=CollisionWorld::new_with_sectors(vertices,vec![[0,1,2],[3,5,4]],vec![7,9]).unwrap();
        assert_eq!(world.camera_sector_near([0.3,1.,0.3]),None);
        assert_eq!(world.camera_sector_near([0.3,30.,0.3]),None);
        assert_eq!(world.camera_sector_near([0.3,4.,0.3]),Some(9));
    }
    #[test]fn sector_ids_follow_valid_faces(){
        let vertices=vec![[0.,0.,0.],[0.,0.,2.],[2.,0.,0.],[4.,0.,0.],[4.,0.,2.],[6.,0.,0.]];
        let world=CollisionWorld::new_with_sectors(vertices,vec![[0,0,0],[0,1,2],[3,4,5]],vec![99,7,9]).unwrap();
        assert_eq!(world.camera_sector([0.3,1.,0.3]),Some(7));assert_eq!(world.camera_sector([4.3,1.,0.3]),Some(9));assert_eq!(world.camera_sector([100.,1.,100.]),None);
    }
}

#[cfg(test)]
mod session_clock_tests{
    use super::*;
    fn session()->Session{
        let floor=CollisionWorld::new(
            vec![[-10.,0.,-10.],[-10.,0.,10.],[10.,0.,10.],[10.,0.,-10.]],
            vec![[0,1,2],[0,2,3]]
        ).unwrap();
        Session::new(floor,&[[0.,1.,0.]]).unwrap()
    }
    #[test]fn fractional_time_and_edge_survive_until_next_step(){
        let mut s=session();
        s.advance_precise(0.5/60.,Input{jump:true,..Default::default()});
        assert_eq!(s.timing_stats().total_steps,0);
        assert!(s.pending_jump);
        s.advance_precise(0.5/60.,Input::default());
        assert_eq!(s.timing_stats().total_steps,1);
        assert!(!s.pending_jump);
    }
    #[test]fn suspend_discards_unconsumed_time_and_edges(){
        let mut s=session();
        s.advance_precise(1.5/60.,Input::default());
        s.advance_precise(0.1/60.,Input{jump:true,..Default::default()});
        assert!(s.pending_jump);
        let feet=s.player.feet;
        s.suspend_timing();
        assert_eq!(s.player.feet,feet);
        assert_eq!(s.timing_stats().total_steps,1);
        assert_eq!(s.timing_stats().interpolation,0.);
        assert!(!s.pending_jump);
        s.advance_precise(0.5/60.,Input::default());
        assert_eq!(s.timing_stats().total_steps,1);
    }
    #[test]fn stall_is_capped_and_reset_starts_new_timeline(){
        let mut s=session();
        s.advance_precise(5.,Input::default());
        assert_eq!(s.timing_stats().total_steps,6);
        assert!(s.timing_stats().dropped_seconds>4.8);
        s.reset();
        assert_eq!(s.timing_stats(),StepClockStats::default());
        assert!(!s.pending_jump);
    }
    #[test]fn invalid_delta_does_not_latch_input_or_change_pose(){
        let mut s=session();
        let feet=s.player.feet;
        let before=s.timing_stats();
        s.advance(f32::NAN,Input{jump:true,..Default::default()});
        assert!(!s.pending_jump);
        assert_eq!(s.player.feet,feet);
        assert_eq!(s.timing_stats(),before);
    }
    #[test]fn successful_restore_discards_old_timeline(){
        let mut s=session();
        let spawn=s.player.feet;
        s.advance_precise(1.5/60.,Input::default());
        s.advance_precise(0.,Input{jump:true,..Default::default()});
        s.restore_pose(spawn,1.,1.,false).unwrap();
        assert_eq!(s.timing_stats(),StepClockStats::default());
        assert!(!s.pending_jump);
        assert_eq!(s.player.feet,spawn);
    }
}

#[cfg(test)]
mod controller_integration_tests{
    use super::*;
    fn floor()->CollisionWorld{
        CollisionWorld::new(vec![[-20.,0.,-20.],[-20.,0.,20.],[20.,0.,20.],[20.,0.,-20.]],vec![[0,1,2],[0,2,3]]).unwrap()
    }
    fn settled()->Session{
        let mut s=Session::new(floor(),&[[0.,1.,0.]]).unwrap();
        for _ in 0..120{s.advance_precise(1./60.,Input::default());}
        assert!(s.player.grounded);
        s
    }
    fn walk()->Input{Input{move_x:1.,..Default::default()}}
    #[test]fn controller_tuning_is_validated_and_survives_reset(){
        let mut s=settled();let d=s.player.controller_config();
        assert!(s.player.set_controller_config(ControllerConfig{step_height:f32::NAN,..d}).is_err());
        assert_eq!(s.player.controller_config(),d);
        let custom=ControllerConfig{ground_acceleration:20.,..d};
        s.player.set_controller_config(custom).unwrap();
        s.reset();assert_eq!(s.player.controller_config(),custom);
    }
    #[test]fn movement_accelerates_and_brakes_using_fixed_tick_result(){
        let mut s=settled();
        s.advance_precise(1./60.,walk());
        let initial=s.player.motion_sample().horizontal_speed();
        for _ in 0..30{s.advance_precise(1./60.,walk());}
        let cruising=s.player.motion_sample().horizontal_speed();
        assert!(initial>0.&&initial<cruising&&cruising>2.5);
        s.advance_precise(1./60.,Input::default());
        let slowing=s.player.motion_sample().horizontal_speed();
        assert!(slowing>0.&&slowing<cruising);
        for _ in 0..30{s.advance_precise(1./60.,Input::default());}
        assert!(s.player.motion_sample().horizontal_speed()<0.05);
    }
    #[test]fn same_fixed_steps_give_same_motion_at_different_frame_rates(){
        let mut a=settled();let mut b=settled();
        for _ in 0..60{a.advance_precise(1./60.,walk());}
        for _ in 0..120{b.advance_precise(1./120.,walk());}
        assert_eq!(a.timing_stats().total_steps,b.timing_stats().total_steps);
        for (u,v) in a.player.feet.iter().zip(b.player.feet){assert!((*u-v).abs()<0.0001);}
    }
    #[test]fn camera_pose_interpolates_without_changing_physics_state(){
        let mut s=settled();
        let before=s.player.feet;
        s.advance_precise(1./60.,walk());
        let after=s.player.feet;
        assert!(after[0]>before[0]);
        assert!((s.presentation_pose().feet[0]-before[0]).abs()<0.0001);
        s.advance_precise(0.5/60.,walk());
        let halfway=s.presentation_pose().feet[0];
        assert!((halfway-(before[0]+after[0])*0.5).abs()<0.0001);
        assert_eq!(s.player.feet,after);
        assert!(s.player.motion_sample().horizontal_speed()>0.);
    }
    #[test]fn suspend_snaps_presentation_but_preserves_motion_state(){
        let mut s=settled();s.advance_precise(1./60.,walk());
        let motion=s.player.motion_sample();
        s.suspend_timing();
        assert_eq!(s.presentation_pose(),s.player.pose());
        assert_eq!(s.player.motion_sample(),motion);
    }
    #[test]fn restore_and_external_position_change_do_not_blend_or_carry_velocity(){
        let mut s=settled();let initial=s.player.feet;
        for _ in 0..20{s.advance_precise(1./60.,walk());}
        let epoch=s.player.motion_sample().epoch;
        s.restore_pose(initial,1.,1.,false).unwrap();
        assert_eq!(s.presentation_pose(),s.player.pose());
        assert_eq!(s.player.motion_sample().velocity,[0.;3]);
        assert_ne!(s.player.motion_sample().epoch,epoch);
        s.player.feet[0]+=2.;
        assert_eq!(s.presentation_pose(),s.player.pose());
        s.advance_precise(0.,Input::default());
        assert_eq!(s.presentation_pose(),s.player.pose());
        assert_eq!(s.player.motion_sample().velocity,[0.;3]);
    }
    #[test]fn pause_after_external_position_edit_clears_stale_kinematics(){
        let mut s=settled();
        s.advance_precise(1./60.,walk());
        assert!(s.player.motion_sample().horizontal_speed()>0.);
        s.player.feet[0]+=2.;
        s.suspend_timing();
        assert_eq!(s.presentation_pose(),s.player.pose());
        assert_eq!(s.player.motion_sample().velocity,[0.;3]);
    }
    #[test]fn presentation_handoff_zeroes_motion_before_external_edit_is_reconciled(){
        let mut s=settled();s.advance_precise(1./60.,walk());
        let old=s.presentation_sample();assert!(old.motion.horizontal_speed()>0.);
        s.player.feet[0]+=2.;
        let pending=s.presentation_sample();
        assert_eq!(pending.pose,s.player.pose());assert_eq!(pending.motion.velocity,[0.;3]);
        assert_ne!(pending.motion.epoch,old.motion.epoch);
        s.advance_precise(0.,Input::default());
        let reconciled=s.presentation_sample();
        assert_eq!(pending,reconciled);
    }
    #[test]fn invalid_public_pose_recovers_even_while_paused(){
        let mut s=settled();s.advance_precise(1./60.,walk());
        let previous=s.presentation_sample().motion.epoch;
        s.player.feet[0]=f32::NAN;
        let pending=s.presentation_sample();
        assert!(pending.pose.valid());assert_eq!(pending.motion.velocity,[0.;3]);
        assert_ne!(pending.motion.epoch,previous);
        s.suspend_timing();
        let restored=s.presentation_sample();assert!(s.player.pose().valid());
        assert_eq!(restored.pose,s.player.pose());assert_eq!(restored.motion.epoch,pending.motion.epoch);
        assert_eq!(restored.motion.velocity,[0.;3]);
        s.suspend_timing();assert_eq!(s.presentation_sample(),restored);
    }
    #[test]fn invalid_replacement_player_origin_falls_back_to_last_valid_pose(){
        let mut s=settled();let previous=s.presentation.current();
        s.player=Player::new([f32::NAN,0.,0.]);
        s.suspend_timing();
        assert_eq!(s.player.pose(),previous);
        assert!(s.player.pose().valid());
        s.suspend_timing();assert_eq!(s.player.pose(),previous);
    }
    #[test]fn legacy_and_explicit_standing_restore_use_same_boundary(){
        let mut a=settled();let mut b=settled();let feet=a.player.feet;
        a.advance_precise(1./60.,walk());b.advance_precise(1./60.,walk());
        a.restore(feet,0.8,0.7).unwrap();b.restore_pose(feet,0.8,0.7,false).unwrap();
        assert_eq!(a.presentation_sample(),b.presentation_sample());
        assert_eq!(a.timing_stats(),b.timing_stats());
        assert_eq!(a.player.vitals.stamina(),b.player.vitals.stamina());
    }
    #[test]fn rejected_restore_retains_presentation_and_clock(){
        let mut s=settled();s.advance_precise(1./60.,walk());
        let before=s.presentation_sample();let stats=s.timing_stats();
        assert!(s.restore_pose([f32::NAN,0.,0.],1.,1.,false).is_err());
        assert_eq!(s.presentation_sample(),before);assert_eq!(s.timing_stats(),stats);
    }
    #[test]fn blocked_motion_reports_resolved_speed_not_input_speed(){
        let mut s=settled();
        s.world.add_object_box([1.5,0.,-2.],[2.,3.,2.]).unwrap();
        for _ in 0..120{s.advance_precise(1./60.,walk());}
        assert!(s.player.feet[0]<1.4);
        assert!(s.player.motion_sample().horizontal_speed()<0.25);
    }
    #[test]fn low_step_is_traversable_on_synthetic_floor(){
        let mut s=settled();
        s.world.add_object_box([1.,0.,-2.],[3.,0.20,2.]).unwrap();
        for _ in 0..50{s.advance_precise(1./60.,walk());}
        // The controller should be on the low platform rather than blocked at its face.
        assert!(s.player.feet[0]>1.1&&s.player.feet[1]>0.15);
        assert!(s.player.feet[1]<0.5&&s.player.grounded,"step result: feet={:?}, grounded={}",s.player.feet,s.player.grounded);
    }
    #[test]fn gentle_incline_preserves_bounded_authoritative_motion(){
        let world=CollisionWorld::new(
            vec![[-5.,0.,-5.],[-5.,0.,5.],[5.,2.5,5.],[5.,2.5,-5.]],vec![[0,1,2],[0,2,3]]
        ).unwrap();
        let mut s=Session::new(world,&[[-2.,2.,0.]]).unwrap();
        for _ in 0..120{s.advance_precise(1./60.,Input::default());}
        let before=s.player.feet;
        assert!(s.player.grounded);
        for _ in 0..60{s.advance_precise(1./60.,walk());}
        assert!(s.player.feet[0]>before[0]+1.0&&s.player.feet[1]>before[1]+0.2);
        assert!(s.player.feet.iter().all(|v|v.is_finite()));
        assert!(s.player.motion_sample().horizontal_speed()<=5.0);
    }
    #[test]fn support_query_is_shared_at_the_same_authoritative_pose(){
        let floor=CollisionWorld::new_with_materials(
            vec![[-5.,0.,-5.],[-5.,0.,5.],[5.,0.,5.],[5.,0.,-5.]],
            vec![[0,1,2],[0,2,3]],vec![],vec![3,3]
        ).unwrap();
        let mut s=Session::new(floor,&[[0.,1.,0.]]).unwrap();
        assert!(s.ground_support().is_some());
        assert_eq!(s.ground_material(),Some(3));
        assert_eq!(s.player.support_stats(),SupportQueryStats{rays:1,cache_hits:1});
    }
}
