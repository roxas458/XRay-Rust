//! Authored character metadata, separate from mutable simulation state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub specific_id: String,
    pub profile_id: String,
    pub name_key: Option<String>,
    pub community: Option<String>,
    pub rank: Option<i32>,
    pub reputation: Option<i32>,
    pub no_random: bool,
    pub team_default: bool,
    pub visual: Option<String>,
    pub mechanic: bool,
    pub npc_config: Option<String>,
}
impl Identity {
    /// A named non-random character must never enter a generic class pool.
    pub fn eligible_for_class(&self) -> bool {
        !self.no_random && self.visual.as_ref().is_some_and(|v| !v.is_empty())
    }
    pub fn display_name<'a>(&'a self, texts: &'a std::collections::BTreeMap<String,String>) -> &'a str {
        self.name_key.as_deref().map(|key| texts.get(key).map(String::as_str).unwrap_or(key))
            .unwrap_or(&self.specific_id)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn named_characters_not_random() {
        let mut c = Identity { visual: Some("named.ogf".into()), no_random: true, ..Default::default() };
        assert!(!c.eligible_for_class());
        c.no_random = false;
        assert!(c.eligible_for_class());
        c.visual = None;
        assert!(!c.eligible_for_class());
    }
    #[test]
    fn localized_name_and_missing_translation() {
        let c = Identity { specific_id: "npc".into(), name_key: Some("name_key".into()), ..Default::default() };
        assert_eq!(c.display_name(&Default::default()), "name_key");
        let text = std::collections::BTreeMap::from([("name_key".into(),"Example".into())]);
        assert_eq!(c.display_name(&text), "Example");
    }
}

/// Profile constraints from the original character XML. Missing values are
/// unconstrained; missing candidate attributes cannot satisfy a constraint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Requirements {
    pub rank: Option<i32>,
    pub reputation: Option<i32>,
}
impl Requirements {
    pub fn matches(self, candidate: &Identity) -> bool {
        fn within(wanted: Option<i32>, actual: Option<i32>) -> bool {
            wanted.is_none_or(|w| actual.is_some_and(|a| a.abs_diff(w) < 10))
        }
        within(self.rank, candidate.rank) && within(self.reputation, candidate.reputation)
    }
}
/// Prefer matching unused candidates, then authored community defaults.
/// The hash is a reproducible preview choice, not the retail RNG.
pub fn pick<'a>(candidates: impl IntoIterator<Item=&'a Identity>, req: Requirements,
    used: &std::collections::BTreeSet<String>, seed: u32) -> Option<&'a Identity> {
    let mut matching = Vec::new();
    let mut defaults = Vec::new();
    for c in candidates {
        if !c.eligible_for_class() { continue; }
        if c.team_default { defaults.push(c); }
        if req.matches(c) && !used.contains(&c.specific_id) { matching.push(c); }
    }
    let mut pool = if matching.is_empty() { defaults } else { matching };
    pool.sort_by(|a,b| a.specific_id.cmp(&b.specific_id));
    pool.dedup_by(|a,b| a.specific_id == b.specific_id);
    if pool.is_empty() { return None; }
    let mixed = seed.wrapping_mul(0x9e3779b9);
    pool.get(((mixed ^ (mixed >> 16)) as usize) % pool.len()).copied()
}
#[cfg(test)]
mod profile_tests {
    use super::*;
    fn c(id:&str, rank:i32, default:bool)->Identity {
        Identity{specific_id:id.into(),visual:Some("model".into()),rank:Some(rank),reputation:Some(0),team_default:default,..Default::default()}
    }
    #[test]fn bounds_and_missing_values(){
        let req=Requirements{rank:Some(100),reputation:Some(0)};
        assert!(req.matches(&c("a",109,false)));assert!(!req.matches(&c("a",110,false)));
        assert!(!req.matches(&Identity::default()));
    }
    #[test]fn unused_then_default(){
        let a=c("a",100,false);let b=c("b",200,true);let req=Requirements{rank:Some(100),reputation:None};
        assert_eq!(pick([&a,&b],req,&Default::default(),0),Some(&a));
        assert_eq!(pick([&a,&b],req,&std::collections::BTreeSet::from(["a".into()]),0),Some(&b));
    }
    #[test]fn no_random_not_even_default(){
        let mut a=c("a",100,true);a.no_random=true;
        assert!(pick([&a],Default::default(),&Default::default(),0).is_none());
    }
}
