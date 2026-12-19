//! Optional, bounded gameplay parameters. These are virtual item values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UseEffect {
    pub health: f32,
    pub stamina: f32,
    pub radiation: f32,
}
impl UseEffect {
    pub fn valid(self) -> bool {
        let values = [self.health, self.stamina, self.radiation];
        values.iter().all(|v| v.is_finite() && (-1.0..=1.0).contains(v))
            && values.iter().any(|v| *v != 0.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EquipmentStats {
    pub power: Option<f32>,
    pub spread: Option<f32>,
    pub capacity: Option<u32>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Profile {
    pub effect: Option<UseEffect>,
    pub stats: EquipmentStats,
}
impl Profile {
    /// Unknown or malformed fields are not replaced with invented stats.
    pub fn from_config(mut read: impl FnMut(&str) -> Option<String>) -> Self {
        let mut number = |key: &str, max: f32| {
            read(key)?.split(';').next()?.split(',').next()?.trim().trim_matches('"').parse::<f32>()
                .ok().filter(|v| v.is_finite() && v.abs() <= max)
        };
        let effect = UseEffect {
            health: number("eat_health", 1.).unwrap_or(0.),
            stamina: number("eat_power", 1.).unwrap_or(0.),
            radiation: number("eat_radiation", 1.).unwrap_or(0.),
        };
        let power = number("hit_power", 100.).filter(|v| *v >= 0.);
        let spread = number("fire_dispersion_base", 360.).filter(|v| *v >= 0.);
        let capacity = number("ammo_mag_size", 10000.)
            .filter(|v| *v > 0. && v.fract() == 0.).map(|v| v as u32);
        Self { effect: effect.valid().then_some(effect), stats: EquipmentStats{power, spread, capacity} }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_optional_game_parameters() {
        let p = Profile::from_config(|key| match key {
            "eat_health" => Some("0.3 ; comment".into()),
            "eat_radiation" => Some("-0.2".into()),
            "hit_power" => Some("0.4,0.5".into()),
            "ammo_mag_size" => Some("12".into()), _ => None,
        });
        assert_eq!(p.effect.unwrap().radiation, -0.2);
        assert_eq!(p.stats.power, Some(0.4));
        assert_eq!(p.stats.capacity, Some(12));
        assert_eq!(p.stats.spread, None);
    }
    #[test]
    fn empty_and_malformed_profiles_are_disabled() {
        let p = Profile::from_config(|_| Some("NaN".into()));
        assert_eq!(p, Profile::default());
        assert!(!UseEffect{health:2., ..Default::default()}.valid());
    }
}
