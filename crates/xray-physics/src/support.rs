//! Local support-query result/cache. Character proxy colliders are excluded,
//! so the world identity and static_revision bound the cached result.
use super::{CollisionWorld, finite};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundSupport {
    /// Positive separation from the ray's raised origin, in world units.
    pub ray_distance: f32,
    pub normal: [f32;3],
    pub material: Option<u16>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportQueryStats {
    pub rays: u64,
    pub cache_hits: u64,
}

#[derive(Default)]
pub(crate) struct SupportCache {
    key: Option<([f32;3],u64,u64)>,
    result: Option<GroundSupport>,
    stats: SupportQueryStats,
}
impl SupportCache {
    pub(crate) fn clear(&mut self) {
        self.key=None;self.result=None;
    }
    pub(crate) fn stats(&self)->SupportQueryStats { self.stats }

    /// Cache hits and misses at exactly the same feet/revision. Do not reuse
    /// a contact across steps, an altered object collider or a teleport.
    pub(crate) fn query(&mut self,world:&CollisionWorld,feet:[f32;3])->Option<GroundSupport>{
        if !finite(feet){self.clear();return None;}
        let key=(feet,world.world_id,world.static_revision);
        if self.key==Some(key){
            self.stats.cache_hits=self.stats.cache_hits.saturating_add(1);
            return self.result;
        }
        let result=world.support_at(feet);
        self.stats.rays=self.stats.rays.saturating_add(1);
        self.key=Some(key);
        self.result=result;
        result
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn floor()->CollisionWorld{
        CollisionWorld::new_with_materials(
            vec![[-5.,0.,-5.],[-5.,0.,5.],[5.,0.,5.],[5.,0.,-5.]],
            vec![[0,1,2],[0,2,3]],vec![],vec![3,3]
        ).unwrap()
    }
    #[test]fn reuses_exact_support_and_invalidates_changed_pose(){
        let world=floor();let mut cache=SupportCache::default();
        let a=cache.query(&world,[0.3,0.05,0.2]).unwrap();
        assert_eq!(a.material,Some(3));
        assert_eq!(cache.query(&world,[0.3,0.05,0.2]),Some(a));
        assert_eq!(cache.stats(),SupportQueryStats{rays:1,cache_hits:1});
        assert!(cache.query(&world,[0.4,0.05,0.2]).is_some());
        assert_eq!(cache.stats().rays,2);
    }
    #[test]fn caches_miss_and_respects_geometry_revision(){
        let mut world=floor();let mut cache=SupportCache::default();
        let feet=[0.1,2.0,0.2];
        assert!(cache.query(&world,feet).is_none());
        assert!(cache.query(&world,feet).is_none());
        assert_eq!(cache.stats().cache_hits,1);
        let object=world.add_object_box([-1.,1.,-1.],[1.,1.98,1.]).unwrap();
        assert!(cache.query(&world,feet).is_some());
        assert_eq!(cache.stats().rays,2);
        assert!(world.set_object_enabled(object,false));
        assert!(cache.query(&world,feet).is_none());
        assert_eq!(cache.stats().rays,3);
    }
    #[test]fn support_normal_follows_synthetic_inclined_geometry(){
        let world=CollisionWorld::new(vec![[-2.,0.,-2.],[-2.,0.,2.],[2.,1.,2.],[2.,1.,-2.]],vec![[0,1,2],[0,2,3]]).unwrap();
        let support=world.support_at([0.0,0.55,0.1]).unwrap();
        assert!(support.normal[0]<0.0&&support.normal[1]>0.9&&support.normal[1]<1.0);
    }
    #[test]fn different_worlds_cannot_reuse_same_revision_contact(){
        let a=floor();
        let b=CollisionWorld::new(vec![[-5.,0.,-5.],[-5.,0.,5.],[5.,0.,5.],[5.,0.,-5.]],vec![[0,1,2],[0,2,3]]).unwrap();
        let mut cache=SupportCache::default();
        assert_eq!(cache.query(&a,[0.3,0.05,0.2]).unwrap().material,Some(3));
        assert_eq!(cache.query(&b,[0.3,0.05,0.2]).unwrap().material,None);
        assert_eq!(cache.stats().rays,2);
    }
    #[test]fn invalid_coordinate_never_enters_cache(){
        let world=floor();let mut cache=SupportCache::default();
        assert!(cache.query(&world,[f32::NAN,0.,0.]).is_none());
        assert_eq!(cache.stats(),SupportQueryStats::default());
    }
}
