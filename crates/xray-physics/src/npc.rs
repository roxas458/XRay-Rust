//! Persistent kinematic query colliders, keyed by stable NPC ID.
//! A-Life owns graph X/Z; a bounded vertical controller settles visual/contact feet.
use super::*;
use std::collections::{BTreeMap,BTreeSet};
#[derive(Clone,Copy,Debug)]
pub struct NpcContact{pub anchor:[f32;3],pub feet:[f32;3],pub vertical:f32,pub grounded:bool}
struct Body{body:RigidBodyHandle,handle:ColliderHandle,state:NpcContact,static_revision:u64}
#[derive(Default)]
pub(super) struct Registry{actors:BTreeMap<u32,Body>,player:Option<(ColliderHandle,[f32;3],bool)>}
impl CollisionWorld{
    pub fn npc_contact(&self,id:u32)->Option<NpcContact>{self.npc.actors.get(&id).map(|b|b.state)}
    pub fn npc_count(&self)->usize{self.npc.actors.len()}
    pub fn npc_body_count(&self)->usize{self.npc.actors.values().filter(|b|self.bodies.get(b.body).is_some_and(|r|r.is_kinematic())).count()}
    pub fn npc_overlaps_box(&self,min:[f32;3],max:[f32;3])->bool{
        if !valid_box(min,max){return false;}
        self.npc.actors.values().any(|b|{
            let p=b.state.feet;let lo=[p[0]-RADIUS-GAP,p[1]-GAP,p[2]-RADIUS-GAP];
            let hi=[p[0]+RADIUS+GAP,p[1]+STAND+GAP,p[2]+RADIUS+GAP];
            (0..3).all(|i|lo[i]<=max[i]&&hi[i]>=min[i])
        })
    }
    pub fn clear_character_registry(&mut self){
        let mut islands=IslandManager::new();
        let mut joints=ImpulseJointSet::new();let mut multibody=MultibodyJointSet::new();
        for (_,b) in std::mem::take(&mut self.npc.actors){self.bodies.remove(b.body,&mut islands,&mut self.colliders,&mut joints,&mut multibody,true);}
        if let Some((h,_,_))=self.npc.player.take(){self.colliders.remove(h,&mut islands,&mut self.bodies,false);}
        self.queries.update(&self.colliders);
    }
    pub fn sync_player(&mut self,feet:[f32;3],crouched:bool){
        if !finite(feet){return;}
        let height=if crouched{CROUCH}else{STAND};
        if let Some((h,old,was))=self.npc.player{
            if old==feet&&was==crouched{return;}
            if let Some(c)=self.colliders.get_mut(h){
                c.set_position(pose(feet,height));
                if was!=crouched{c.set_shape(SharedShape::capsule_y(height*0.5-RADIUS,RADIUS));}
                self.npc.player=Some((h,feet,crouched));self.queries.update(&self.colliders);return;
            }
        }
        let h=self.colliders.insert(ColliderBuilder::capsule_y(height*0.5-RADIUS,RADIUS).position(pose(feet,height)).user_data(PLAYER_TAG).build());
        self.npc.player=Some((h,feet,crouched));self.queries.update(&self.colliders);
    }
    pub fn sync_npcs(&mut self,rows:impl IntoIterator<Item=(u32,[f32;3])>,dt:f32){
        let dt=if dt.is_finite(){dt.clamp(0.,0.1)}else{0.};
        let mut seen=BTreeSet::new();let mut dirty=false;
        for (id,anchor) in rows.into_iter().take(128){
            if !finite(anchor)||!seen.insert(id){continue;}
            // Reuse a stationary grounded contact until non-character geometry changes.
            if self.npc.actors.get(&id).is_some_and(|b|b.static_revision==self.static_revision&&b.state.grounded&&b.state.vertical==0.&&b.state.anchor==anchor){continue;}
            let previous=self.npc_contact(id);
            let mut state=previous.unwrap_or(NpcContact{anchor,feet:[anchor[0],anchor[1]+GAP*2.,anchor[2]],vertical:0.,grounded:false});
            if (state.anchor[1]-anchor[1]).abs()>0.35||(state.anchor[0]-anchor[0]).hypot(state.anchor[2]-anchor[2])>2.{
                state.feet=anchor;state.feet[1]+=GAP*2.;state.vertical=0.;state.grounded=false;
            }
            state.anchor=anchor;state.feet[0]=anchor[0];state.feet[2]=anchor[2];
            // Locally settle on the graph's surface; never fall onto another level.
            let origin=[anchor[0],anchor[1]+0.45,anchor[2]];
            let ray=Ray::new(point![origin[0],origin[1],origin[2]],vector![0.,-1.,0.]);
            let support=self.queries.cast_ray_and_get_normal(&self.bodies,&self.colliders,&ray,0.95,false,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG))
                .filter(|(_,hit)|hit.normal.y>=0.65).map(|(_,hit)|origin[1]-hit.time_of_impact+GAP*2.);
            state.vertical=(state.vertical-9.81*dt).max(-4.);
            let mut next=state.feet[1]+state.vertical*dt;
            state.grounded=false;
            if let Some(y)=support{
                if next<=y && (y-state.feet[1])<=0.25{next=y;state.vertical=0.;state.grounded=true;}
            }
            if next<anchor[1]-0.45||next>anchor[1]+0.45{next=next.clamp(anchor[1]-0.45,anchor[1]+0.45);state.vertical=0.;}
            // Sweep vertical movement against level geometry before accepting it.
            if dt>0.&& (next-state.feet[1]).abs()>0.0001{
                let desired=vector![0.,next-state.feet[1],0.];
                let ctl=KinematicCharacterController{offset:CharacterLength::Absolute(GAP),slide:false,autostep:None,snap_to_ground:None,..Default::default()};
                let movement=ctl.move_shape(dt,&self.bodies,&self.colliders,&self.queries,&capsule(STAND),&pose(state.feet,STAND),desired,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG),|_|{});
                let moved=movement.translation.y.clamp(desired.y.min(0.),desired.y.max(0.));
                if (moved-desired.y).abs()>0.001{state.vertical=0.;state.grounded=desired.y<0.&&movement.grounded;}
                next=state.feet[1]+moved;
            }
            let candidate=[anchor[0],next,anchor[2]];
            if self.clear_static(candidate,STAND){state.feet[1]=next;}else if let Some(old)=previous.filter(|p|self.clear_static(p.feet,STAND)){
                // Keep the last collision-free contact; retry the graph anchor next sync.
                state.feet=old.feet;state.vertical=0.;state.grounded=false;
            }else{
                // Do not register a capsule embedded in solid geometry.
                seen.remove(&id);continue;
            }
            if let Some(body)=self.npc.actors.get_mut(&id){
                if body.state.feet!=state.feet{if let Some(rb)=self.bodies.get_mut(body.body){rb.set_position(pose(state.feet,STAND),false);dirty=true;}}
                body.state=state;body.static_revision=self.static_revision;
            }else{
                let body=self.bodies.insert(RigidBodyBuilder::kinematic_position_based().position(pose(state.feet,STAND)).build());
                let handle=self.colliders.insert_with_parent(ColliderBuilder::capsule_y(STAND*0.5-RADIUS,RADIUS).user_data(NPC_TAG).build(),body,&mut self.bodies);
                self.npc.actors.insert(id,Body{body,handle,state,static_revision:self.static_revision});dirty=true;
            }
        }
        let removed=self.npc.actors.keys().filter(|id|!seen.contains(id)).copied().collect::<Vec<_>>();
        let mut islands=IslandManager::new();
        let mut joints=ImpulseJointSet::new();let mut multibody=MultibodyJointSet::new();
        for id in removed{if let Some(b)=self.npc.actors.remove(&id){self.bodies.remove(b.body,&mut islands,&mut self.colliders,&mut joints,&mut multibody,true);dirty=true;}}
        if dirty{self.bodies.propagate_modified_body_positions_to_colliders(&mut self.colliders);self.queries.update(&self.colliders);}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn floor()->CollisionWorld{CollisionWorld::new(vec![[-20.,0.,-20.],[-20.,0.,20.],[20.,0.,20.],[20.,0.,-20.]],vec![[0,1,2],[0,2,3]]).unwrap()}
    #[test]fn stationary_contacts_invalidated_by_object_change(){
        let mut w=floor();
        for _ in 0..5{w.sync_npcs([(7,[1.,0.,0.])],0.1);}
        let before=w.npc_contact(7).unwrap();assert!(before.grounded);
        let rev=w.static_revision;
        let h=w.add_object_box([10.,0.,10.],[11.,1.,11.]).unwrap();
        assert_ne!(w.static_revision,rev);
        w.sync_npcs([(7,[1.,0.,0.])],0.1);
        assert_eq!(w.npc.actors[&7].static_revision,w.static_revision);
        let rev=w.static_revision;assert!(w.set_object_enabled(h,true));assert_eq!(w.static_revision,rev);
        assert!(w.set_object_enabled(h,false));assert_ne!(w.static_revision,rev);
    }
    #[test]fn obstructed_anchor_keeps_clear_contact_and_rejects_new_capsule(){
        let mut w=floor();w.sync_npcs([(7,[0.,0.,0.])],0.1);
        let before=w.npc_contact(7).unwrap().feet;
        w.add_object_box([1.,0.,-1.],[3.,3.,1.]).unwrap();
        w.sync_npcs([(7,[2.,0.,0.]),(8,[2.,0.,0.])],0.1);
        assert_eq!(w.npc_contact(7).unwrap().feet,before);
        assert!(w.npc_contact(8).is_none());assert_eq!(w.npc_body_count(),1);
    }
    #[test]fn restored_player_proxy_is_available_immediately(){
        let mut s=Session::new(floor(),&[[0.,0.,0.]]).unwrap();
        s.restore_pose([2.,0.05,0.],1.,1.,false).unwrap();
        assert!(s.world.npc_edge_fraction([1.,0.,0.],[2.,0.,0.])<0.6);
    }
    #[test]fn registry_keeps_handle_and_removes_offline(){
        let mut w=floor();w.sync_npcs([(7,[1.,0.,0.])],0.1);
        let h=w.npc.actors[&7].handle;let rb=w.npc.actors[&7].body;assert_eq!(w.npc_body_count(),1);assert_eq!(w.colliders[h].parent(),Some(rb));
        w.sync_npcs([(7,[1.1,0.,0.])],0.1);
        assert_eq!(w.npc.actors[&7].handle,h);assert_eq!(w.npc.actors[&7].body,rb);assert_eq!(w.npc_count(),1);assert!(w.npc_contact(7).unwrap().grounded);
        w.sync_npcs([],0.1);assert_eq!(w.npc_count(),0);assert!(w.colliders.get(h).is_none());assert!(w.bodies.get(rb).is_none());
    }
    #[test]fn clear_registry_removes_attached_bodies(){
        let mut w=floor();w.sync_npcs([(7,[1.,0.,0.]),(8,[3.,0.,0.])],0.1);
        let rb=w.npc.actors[&7].body;let h=w.npc.actors[&7].handle;
        w.clear_character_registry();
        assert_eq!(w.npc_count(),0);assert!(w.bodies.get(rb).is_none());assert!(w.colliders.get(h).is_none());
    }
    #[test]fn door_proxy_detects_registered_npc(){
        let mut w=floor();w.sync_npcs([(7,[1.,0.,0.])],0.1);
        assert!(w.npc_overlaps_box([0.9,0.,-0.1],[1.1,2.,0.1]));
        assert!(!w.npc_overlaps_box([3.,0.,0.],[4.,2.,1.]));
        w.sync_npcs([],0.1);assert!(!w.npc_overlaps_box([0.9,0.,-0.1],[1.1,2.,0.1]));
    }
    #[test]fn player_and_npc_capsules_limit_motion(){
        let mut w=floor();w.sync_npcs([(7,[1.,0.,0.])],0.1);
        let mut p=Player::new([0.,0.05,0.]);for _ in 0..60{p.step(&w,Input{move_x:1.,..Default::default()});}
        assert!(p.feet[0]<0.6);
        w.sync_player([1.,0.05,0.],false);
        assert!(w.npc_edge_fraction([0.;3],[1.,0.,0.])<0.6);
    }
}
