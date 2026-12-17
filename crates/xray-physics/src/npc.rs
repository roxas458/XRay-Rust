//! Persistent kinematic query colliders, keyed by stable NPC ID.
//! A-Life owns graph X/Z; a bounded vertical controller settles visual/contact feet.
use super::*;
use std::collections::{BTreeMap,BTreeSet};
#[derive(Clone,Copy,Debug)]
pub struct NpcContact{pub anchor:[f32;3],pub feet:[f32;3],pub vertical:f32,pub grounded:bool}
struct Body{handle:ColliderHandle,state:NpcContact}
#[derive(Default)]
pub(super) struct Registry{actors:BTreeMap<u32,Body>,player:Option<(ColliderHandle,[f32;3],bool)>}
impl CollisionWorld{
    pub fn npc_contact(&self,id:u32)->Option<NpcContact>{self.npc.actors.get(&id).map(|b|b.state)}
    pub fn npc_count(&self)->usize{self.npc.actors.len()}
    pub fn npc_overlaps_box(&self,min:[f32;3],max:[f32;3])->bool{
        if !finite(min)||!finite(max){return false;}
        self.npc.actors.values().any(|b|{
            let p=b.state.feet;let lo=[p[0]-RADIUS-GAP,p[1]-GAP,p[2]-RADIUS-GAP];
            let hi=[p[0]+RADIUS+GAP,p[1]+STAND+GAP,p[2]+RADIUS+GAP];
            (0..3).all(|i|lo[i]<=max[i]&&hi[i]>=min[i])
        })
    }
    pub fn clear_character_registry(&mut self){
        let mut islands=IslandManager::new();
        for (_,b) in std::mem::take(&mut self.npc.actors){self.colliders.remove(b.handle,&mut islands,&mut self.bodies,false);}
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
            let mut state=self.npc_contact(id).unwrap_or(NpcContact{anchor,feet:[anchor[0],anchor[1]+GAP*2.,anchor[2]],vertical:0.,grounded:false});
            if (state.anchor[1]-anchor[1]).abs()>0.35||(state.anchor[0]-anchor[0]).hypot(state.anchor[2]-anchor[2])>2.{
                state.feet=anchor;state.feet[1]+=GAP*2.;state.vertical=0.;state.grounded=false;
            }
            state.anchor=anchor;state.feet[0]=anchor[0];state.feet[2]=anchor[2];
            // Locally settle on the graph's surface; never fall onto another level.
            let origin=[anchor[0],anchor[1]+0.4,anchor[2]];
            let ray=Ray::new(point![origin[0],origin[1],origin[2]],vector![0.,-1.,0.]);
            let support=self.queries.cast_ray_and_get_normal(&self.bodies,&self.colliders,&ray,0.75,false,QueryFilter::default().predicate(&|_,c|c.user_data!=NPC_TAG&&c.user_data!=PLAYER_TAG))
                .filter(|(_,hit)|hit.normal.y>=0.65).map(|(_,hit)|origin[1]-hit.time_of_impact+GAP*2.);
            state.vertical=(state.vertical-9.81*dt).max(-3.);
            let mut next=state.feet[1]+state.vertical*dt;
            state.grounded=false;
            if let Some(y)=support{
                if next<=y && (y-state.feet[1])<=0.25{next=y;state.vertical=0.;state.grounded=true;}
            }
            if next<anchor[1]-0.3||next>anchor[1]+0.3{next=next.clamp(anchor[1]-0.3,anchor[1]+0.3);state.vertical=0.;}
            let candidate=[anchor[0],next,anchor[2]];
            if self.clear_static(candidate,STAND){state.feet[1]=next;}else{state.vertical=0.;state.grounded=false;}
            if let Some(body)=self.npc.actors.get_mut(&id){
                if body.state.feet!=state.feet{if let Some(c)=self.colliders.get_mut(body.handle){c.set_position(pose(state.feet,STAND));dirty=true;}}
                body.state=state;
            }else{
                let handle=self.colliders.insert(ColliderBuilder::capsule_y(STAND*0.5-RADIUS,RADIUS).position(pose(state.feet,STAND)).user_data(NPC_TAG).build());
                self.npc.actors.insert(id,Body{handle,state});dirty=true;
            }
        }
        let removed=self.npc.actors.keys().filter(|id|!seen.contains(id)).copied().collect::<Vec<_>>();
        let mut islands=IslandManager::new();
        for id in removed{if let Some(b)=self.npc.actors.remove(&id){self.colliders.remove(b.handle,&mut islands,&mut self.bodies,false);dirty=true;}}
        if dirty{self.queries.update(&self.colliders);}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn floor()->CollisionWorld{CollisionWorld::new(vec![[-20.,0.,-20.],[-20.,0.,20.],[20.,0.,20.],[20.,0.,-20.]],vec![[0,1,2],[0,2,3]]).unwrap()}
    #[test]fn registry_keeps_handle_and_removes_offline(){
        let mut w=floor();w.sync_npcs([(7,[1.,0.,0.])],0.1);
        let h=w.npc.actors[&7].handle;
        w.sync_npcs([(7,[1.1,0.,0.])],0.1);
        assert_eq!(w.npc.actors[&7].handle,h);assert_eq!(w.npc_count(),1);assert!(w.npc_contact(7).unwrap().grounded);
        w.sync_npcs([],0.1);assert_eq!(w.npc_count(),0);assert!(w.colliders.get(h).is_none());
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
