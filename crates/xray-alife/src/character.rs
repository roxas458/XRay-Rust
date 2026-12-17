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
