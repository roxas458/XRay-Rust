//! Asset-independent character-controller tuning, motion response and
//! presentation interpolation. Physics remains the authoritative state.
use rapier3d::control::{CharacterAutostep, CharacterLength, KinematicCharacterController};

const MAX_COMMAND_SPEED: f32 = 100.0;
pub(crate) const MAX_TICK_TRAVEL: f32 = 2.0;

/// Configurable generic acceleration/braking and collision traversal limits.
/// Distances are in world units, rates in world units per second squared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControllerConfig {
    pub ground_acceleration: f32,
    pub ground_braking: f32,
    pub air_acceleration: f32,
    pub air_braking: f32,
    pub climb_degrees: f32,
    pub slide_degrees: f32,
    pub step_height: f32,
    pub step_width: f32,
    pub ground_snap: f32,
}
impl Default for ControllerConfig {
    fn default() -> Self {
        Self {
            ground_acceleration: 30.0, ground_braking: 42.0,
            air_acceleration: 8.0, air_braking: 2.0,
            climb_degrees: 45.0, slide_degrees: 50.0,
            step_height: 0.30, step_width: 0.20, ground_snap: 0.18,
        }
    }
}
impl ControllerConfig {
    pub fn valid(self) -> bool {
        [self.ground_acceleration,self.ground_braking].iter().all(|v|(0.1..=200.0).contains(v)) &&
        [self.air_acceleration,self.air_braking].iter().all(|v|(0.0..=200.0).contains(v)) &&
        (0.0..=85.0).contains(&self.climb_degrees) &&
        (self.climb_degrees..=89.0).contains(&self.slide_degrees) &&
        (0.0..=0.6).contains(&self.step_height) &&
        (0.05..=1.0).contains(&self.step_width) &&
        (0.0..=0.5).contains(&self.ground_snap)
    }

    /// Stair assist and ground snap are only enabled from a supported,
    /// nonascending pose. Airborne motion still uses the normal shape sweep.
    pub(crate) fn traversal(self, grounded: bool, moving: bool, descending: bool, gap: f32) -> KinematicCharacterController {
        let supported = grounded && descending;
        KinematicCharacterController {
            offset: CharacterLength::Absolute(gap),
            slide: true,
            autostep: (supported && moving && self.step_height > 0.0).then_some(
                CharacterAutostep {
                    max_height: CharacterLength::Absolute(self.step_height),
                    min_width: CharacterLength::Absolute(self.step_width),
                    include_dynamic_bodies: false,
                }
            ),
            max_slope_climb_angle: self.climb_degrees.to_radians(),
            min_slope_slide_angle: self.slide_degrees.to_radians(),
            snap_to_ground: (supported && self.ground_snap > 0.0).then_some(
                CharacterLength::Absolute(self.ground_snap)
            ),
            ..Default::default()
        }
    }
}

fn length(v: [f32;2]) -> f32 { v[0].hypot(v[1]) }
fn dot(a: [f32;2], b: [f32;2]) -> f32 { a[0]*b[0]+a[1]*b[1] }

/// Internal command velocity. Measured velocity is separate (contacts can
/// stop, slide or redirect the controller's requested displacement).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PlanarMotion {
    velocity: [f32;2],
}
impl PlanarMotion {
    pub(crate) fn reset(&mut self) { self.velocity = [0.0;2]; }
    pub(crate) fn velocity(&self) -> [f32;2] { self.velocity }

    pub(crate) fn drive(&mut self, wish: [f32;2], grounded: bool, dt: f32, config: ControllerConfig) -> [f32;2] {
        let wish_speed = length(wish);
        if !wish.iter().all(|v|v.is_finite()) || !wish_speed.is_finite() ||
            wish_speed > MAX_COMMAND_SPEED || !dt.is_finite() || !(0.0..=0.25).contains(&dt) || !config.valid() {
            return self.velocity;
        }
        let current_speed = length(self.velocity);
        let braking = wish_speed <= current_speed || dot(wish,self.velocity) < 0.0;
        let rate = match (grounded,braking) {
            (true,false)=>config.ground_acceleration, (true,true)=>config.ground_braking,
            (false,false)=>config.air_acceleration, (false,true)=>config.air_braking,
        };
        let delta = [wish[0]-self.velocity[0],wish[1]-self.velocity[1]];
        let distance = length(delta);
        let budget = rate * dt;
        if distance <= budget {
            self.velocity = wish;
        } else if distance > 0.0 && budget > 0.0 {
            let t = budget / distance;
            self.velocity = [self.velocity[0]+delta[0]*t,self.velocity[1]+delta[1]*t];
        }
        self.velocity
    }

    /// Remove velocity blocked by a shape sweep. Never accumulate hidden
    /// command momentum against a wall or gain speed from a correction.
    pub(crate) fn resolve(&mut self, measured: [f32;2]) {
        let speed = length(measured);
        let wanted = length(self.velocity);
        if !measured.iter().all(|v|v.is_finite()) || !speed.is_finite() ||
            speed < 0.0001 || wanted < 0.0001 || dot(measured,self.velocity) <= 0.0 {
            self.reset();
            return;
        }
        let scale = (wanted/speed).min(1.0);
        self.velocity = [measured[0]*scale,measured[1]*scale];
    }
}

/// Actual result of the last fixed physics tick, not frame-to-frame graphics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MotionSample {
    pub velocity: [f32;3],
    pub grounded: bool,
    pub crouched: bool,
    /// Changes at reset, restore or an invalid movement discontinuity.
    pub epoch: u64,
}
impl MotionSample {
    pub fn horizontal_speed(self) -> f32 {
        if self.velocity.iter().any(|v|!v.is_finite()) { return 0.0; }
        let speed = self.velocity[0].hypot(self.velocity[2]);
        if speed.is_finite() && speed <= 120.0 { speed } else { 0.0 }
    }
}

/// A read-only presentation pose. The capsule and gameplay queries never
/// consume this interpolated state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterPose {
    pub feet: [f32;3],
    pub eye_height: f32,
}
impl CharacterPose {
    pub fn eye(self) -> [f32;3] {
        [self.feet[0],self.feet[1]+self.eye_height,self.feet[2]]
    }
    pub(crate) fn valid(self) -> bool {
        self.feet.iter().all(|v|v.is_finite()&&v.abs()<1.0e6) &&
        (0.1..=4.0).contains(&self.eye_height)
    }
}

/// Consistent read-only handoff to presentation consumers. The pose may be
/// interpolated, while motion is the latest resolved physics tick. On a
/// discontinuity it is explicitly zeroed rather than reusing stale velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PresentationSample {
    pub pose: CharacterPose,
    pub motion: MotionSample,
}

/// Two consecutive fixed-step poses, bounded to one tick of interpolation.
/// An external teleport/restore must snap history rather than blend through
/// the intervening world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PoseHistory {
    previous: CharacterPose,
    current: CharacterPose,
}
impl PoseHistory {
    pub(crate) fn new(pose: CharacterPose) -> Option<Self> {
        pose.valid().then_some(Self { previous:pose,current:pose })
    }
    pub(crate) fn current(&self) -> CharacterPose { self.current }
    pub(crate) fn snap(&mut self,pose:CharacterPose) {
        if pose.valid() { self.previous=pose;self.current=pose; }
    }
    pub(crate) fn push(&mut self,pose:CharacterPose,discontinuity:bool) {
        if !pose.valid() { return; }
        let d2 = pose.feet.iter().zip(self.current.feet).map(|(a,b)|(*a-b).powi(2)).sum::<f32>();
        if discontinuity || d2 > MAX_TICK_TRAVEL*MAX_TICK_TRAVEL {
            self.snap(pose);
        } else {
            self.previous=self.current;
            self.current=pose;
        }
    }
    pub(crate) fn sample(&self,alpha:f64) -> CharacterPose {
        if !alpha.is_finite() { return self.current; }
        let t=alpha.clamp(0.0,1.0) as f32;
        CharacterPose{
            feet:std::array::from_fn(|i|self.previous.feet[i]+(self.current.feet[i]-self.previous.feet[i])*t),
            eye_height:self.previous.eye_height+(self.current.eye_height-self.previous.eye_height)*t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a:f32,b:f32){assert!((a-b).abs()<0.0001,"{a} != {b}");}
    fn pose(x:f32,height:f32)->CharacterPose{CharacterPose{feet:[x,0.0,0.0],eye_height:height}}

    #[test]fn config_rejects_nonfinite_inverted_and_out_of_budget_limits(){
        let d=ControllerConfig::default();assert!(d.valid());
        assert!(!ControllerConfig{ground_acceleration:f32::NAN,..d}.valid());
        assert!(!ControllerConfig{climb_degrees:60.0,slide_degrees:40.0,..d}.valid());
        assert!(!ControllerConfig{step_height:2.0,..d}.valid());
        assert!(!ControllerConfig{air_braking:-1.0,..d}.valid());
    }
    #[test]fn acceleration_reaches_target_without_overshoot(){
        let mut motion=PlanarMotion::default();
        let config=ControllerConfig::default();
        let first=motion.drive([3.0,0.0],true,1.0/60.0,config);
        near(first[0],0.5);
        for _ in 0..60{motion.drive([3.0,0.0],true,1.0/60.0,config);}
        near(motion.velocity()[0],3.0);
    }
    #[test]fn braking_and_reversal_are_bounded(){
        let mut motion=PlanarMotion::default();let config=ControllerConfig::default();
        motion.drive([3.0,0.0],true,0.2,config);
        let next=motion.drive([-3.0,0.0],true,1.0/60.0,config);
        assert!(next[0]>0.0&&next[0]<3.0);
        for _ in 0..60{motion.drive([0.0,0.0],true,1.0/60.0,config);}
        assert_eq!(motion.velocity(),[0.0,0.0]);
    }
    #[test]fn airborne_acceleration_and_braking_are_weaker(){
        let config=ControllerConfig::default();
        let mut ground=PlanarMotion::default();let mut air=PlanarMotion::default();
        let a=ground.drive([3.0,0.0],true,0.05,config);
        let b=air.drive([3.0,0.0],false,0.05,config);
        assert!(a[0]>b[0]&&b[0]>0.0);
        air=ground;
        let a=ground.drive([0.0,0.0],true,0.05,config);
        let b=air.drive([0.0,0.0],false,0.05,config);
        assert!(b[0]>a[0]);
    }
    #[test]fn wall_resolution_does_not_store_blocked_momentum(){
        let mut motion=PlanarMotion::default();let config=ControllerConfig::default();
        motion.drive([3.0,0.0],true,0.2,config);
        motion.resolve([0.0,0.0]);assert_eq!(motion.velocity(),[0.0;2]);
        near(motion.drive([3.0,0.0],true,1.0/60.0,config)[0],0.5);
    }
    #[test]fn slide_resolution_cannot_increase_intended_speed(){
        let mut motion=PlanarMotion::default();let config=ControllerConfig::default();
        motion.drive([3.0,0.0],true,0.2,config);
        motion.resolve([3.0,4.0]);near(length(motion.velocity()),3.0);
        motion.resolve([-5.0,-5.0]);assert_eq!(motion.velocity(),[0.0;2]);
    }
    #[test]fn malformed_motion_input_is_transactional(){
        let mut motion=PlanarMotion::default();let config=ControllerConfig::default();
        let before=motion.drive([3.0,0.0],true,0.05,config);
        assert_eq!(motion.drive([f32::NAN,0.0],true,0.02,config),before);
        assert_eq!(motion.drive([0.0,0.0],true,-1.0,config),before);
        motion.resolve([f32::INFINITY,0.0]);assert_eq!(motion.velocity(),[0.0;2]);
    }
    #[test]fn stair_and_snap_support_require_grounded_nonascending_motion(){
        let config=ControllerConfig::default();
        let ground=config.traversal(true,true,true,0.025);
        assert!(ground.autostep.is_some()&&ground.snap_to_ground.is_some());
        assert!(config.traversal(true,false,true,0.025).autostep.is_none());
        for ctx in [config.traversal(false,true,true,0.025),config.traversal(true,true,false,0.025)] {
            assert!(ctx.autostep.is_none()&&ctx.snap_to_ground.is_none());
        }
        let disabled=ControllerConfig{step_height:0.0,ground_snap:0.0,..config}.traversal(true,true,true,0.025);
        assert!(disabled.autostep.is_none()&&disabled.snap_to_ground.is_none());
    }
    #[test]fn presentation_interpolates_but_never_extrapolates(){
        let mut history=PoseHistory::new(pose(0.0,1.6)).unwrap();
        history.push(pose(1.0,1.0),false);
        near(history.sample(0.5).feet[0],0.5);near(history.sample(0.5).eye_height,1.3);
        assert_eq!(history.sample(-1.0),pose(0.0,1.6));
        assert_eq!(history.sample(2.0),pose(1.0,1.0));
        assert_eq!(history.sample(f64::NAN),pose(1.0,1.0));
    }
    #[test]fn explicit_and_large_discontinuities_snap_history(){
        let mut history=PoseHistory::new(pose(0.0,1.6)).unwrap();
        history.push(pose(1.0,1.6),true);
        assert_eq!(history.sample(0.0),pose(1.0,1.6));
        history.push(pose(10.0,1.0),false);
        assert_eq!(history.sample(0.0),pose(10.0,1.0));
    }
    #[test]fn invalid_presentation_state_is_not_published(){
        let mut history=PoseHistory::new(pose(0.0,1.6)).unwrap();
        history.push(pose(f32::NAN,1.6),true);
        assert_eq!(history.sample(0.5),pose(0.0,1.6));
        assert!(PoseHistory::new(pose(0.0,f32::INFINITY)).is_none());
    }
    #[test]fn measured_speed_ignores_vertical_velocity_and_invalid_data(){
        let s=MotionSample{velocity:[3.0,50.0,4.0],..Default::default()};
        near(s.horizontal_speed(),5.0);
        assert_eq!(MotionSample{velocity:[f32::NAN,0.0,0.0],..s}.horizontal_speed(),0.0);
    }
}
