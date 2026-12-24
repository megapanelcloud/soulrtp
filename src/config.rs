//! The plugin's `config.toml`: typed settings with defaults, checked when read.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::logic::area::Area;
use crate::logic::records::Limit;
use crate::logic::select::{self, Group, Location};

pub const DEFAULTS: &str = include_str!("../config.toml");
const VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Settings {
    pub config_version: u32,
    pub search: SearchSettings,
    pub teleport: Teleport,
    pub cooldown: Cooldown,
    pub limit: LimitSettings,
    pub effects: Effects,
    pub style: Style,
    pub first_join: FirstJoin,
    pub signs: Signs,
    pub menu: MenuSettings,
    pub world_filter: WorldFilter,
    pub location_settings: LocationSettings,
    pub defaults: Area,
    pub worlds: BTreeMap<String, Area>,
    pub redirects: BTreeMap<String, String>,
    pub groups: BTreeMap<String, Group>,
    pub locations: BTreeMap<String, Location>,
    /// The file could not be read: nobody is teleported.
    #[serde(skip)]
    pub unreadable: bool,
}

/// A settings table with its keys and their defaults.
macro_rules! table {
    ($name:ident { $($field:ident: $type:ty = $default:expr),* $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Deserialize)]
        #[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
        pub struct $name {
            $(pub $field: $type,)*
        }

        impl Default for $name {
            fn default() -> $name {
                $name { $($field: $default,)* }
            }
        }
    };
}

table!(SearchSettings {
    attempts: u32 = 16,
    columns_per_chunk: u32 = 12,
    concurrent: usize = 4,
    prepared: usize = 3,
    blacklist: Vec<String> = ["water", "*_leaves", "bedrock", "kelp", "kelp_plant", "barrier"]
        .map(str::to_owned)
        .to_vec(),
});

table!(Teleport {
    warmup: u64 = 5,
    cancel_on_move: bool = true,
    cancel_on_damage: bool = true,
    protection_seconds: u64 = 5,
    hunger: i64 = 0,
    respect_protection: bool = true,
});

table!(Cooldown {
    per_world: bool = false,
    after_failure: u64 = 10,
});

table!(LimitSettings {
    uses: u64 = 0,
    window_seconds: u64 = 86_400,
    per_world: bool = false,
});

table!(Effects {
    titles: bool = true,
    action_bar: bool = true,
    sounds: bool = true,
    particles: bool = true,
    countdown_sound: String = "minecraft:block.note_block.hat".to_owned(),
    arrival_sound: String = "minecraft:entity.enderman.teleport".to_owned(),
    cancel_sound: String = "minecraft:block.note_block.bass".to_owned(),
    fail_sound: String = "minecraft:entity.villager.no".to_owned(),
    particle: String = "minecraft:portal".to_owned(),
    potions: Vec<String> = Vec::new(),
});

table!(Style {
    primary: String = "#f2b134".to_owned(),
    text: String = "gray".to_owned(),
    value: String = "white".to_owned(),
    error: String = "#ff6b6b".to_owned(),
});

table!(FirstJoin {
    enabled: bool = false,
    world: String = "world".to_owned(),
    set_respawn: bool = false,
});

table!(Signs {
    enabled: bool = true,
    title: String = "[RTP]".to_owned(),
    color: String = "#8a5300".to_owned(),
});

table!(MenuSettings {
    open_on_rtp: bool = false,
    icons: BTreeMap<String, String> = BTreeMap::new(),
});

table!(WorldFilter {
    whitelist: bool = true,
    // By dimension, so that the default worlds count under any level name.
    worlds: Vec<String> = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"]
        .map(str::to_owned)
        .to_vec(),
});

table!(LocationSettings {
    use_on_rtp: bool = false,
    require_permission: bool = false,
});

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            config_version: VERSION,
            search: SearchSettings::default(),
            teleport: Teleport::default(),
            cooldown: Cooldown::default(),
            limit: LimitSettings::default(),
            effects: Effects::default(),
            style: Style::default(),
            first_join: FirstJoin::default(),
            signs: Signs::default(),
            menu: MenuSettings::default(),
            world_filter: WorldFilter::default(),
            location_settings: LocationSettings::default(),
            defaults: Area::default(),
            worlds: BTreeMap::new(),
            redirects: BTreeMap::new(),
            groups: BTreeMap::new(),
            locations: BTreeMap::new(),
            unreadable: false,
        }
    }
}

/// An effect after arriving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Potion {
    pub effect: String,
    pub ticks: i32,
    pub amplifier: i32,
}

/// `effect:seconds:level`; seconds and level may be left out.
pub fn potion(text: &str) -> Option<Potion> {
    let mut parts = text
        .split(':')
        .filter(|p| !p.is_empty() && *p != "minecraft");
    let effect = parts.next()?.to_ascii_lowercase();
    let seconds: i32 = parts.next().map_or(Some(3), |s| s.parse().ok())?;
    let level: i32 = parts.next().map_or(Some(1), |s| s.parse().ok())?;
    let fits =
        (1..=3600).contains(&seconds) && (1..=255).contains(&level) && parts.next().is_none();
    fits.then(|| Potion {
        effect: format!("minecraft:{effect}"),
        ticks: seconds * 20,
        amplifier: level - 1,
    })
}

impl Settings {
    /// Settings that teleport nobody, for a file that cannot be read.
    pub fn disabled() -> Settings {
        Settings {
            unreadable: true,
            ..Settings::default()
        }
    }

    pub fn parse(text: &str) -> Result<Settings, String> {
        let settings: Settings = toml::from_str(text).map_err(|e| e.to_string())?;
        settings.check()?;
        Ok(settings)
    }

    fn check(&self) -> Result<(), String> {
        if self.config_version != VERSION {
            return Err(format!("config-version must be {VERSION}"));
        }
        let search = &self.search;
        if !(1..=200).contains(&search.attempts) || !(1..=64).contains(&search.columns_per_chunk) {
            return Err("search: attempts is 1 to 200, columns-per-chunk 1 to 64".to_owned());
        }
        if !(1..=32).contains(&search.concurrent) || search.prepared > 16 {
            return Err("search: concurrent is 1 to 32, prepared 0 to 16".to_owned());
        }
        if self.cooldown.after_failure > 3600 {
            return Err("cooldown: after-failure is at most 3600".to_owned());
        }
        if self.teleport.warmup > 600 || !(0..=20).contains(&self.teleport.hunger) {
            return Err("teleport: warmup is at most 600, hunger 0 to 20".to_owned());
        }
        if let Some(bad) = self.effects.potions.iter().find(|p| potion(p).is_none()) {
            return Err(format!("effects: {bad:?} is not effect:seconds:level"));
        }
        self.check_areas()
    }

    /// Every table must give rules that can find a place, alone on top of the defaults.
    fn check_areas(&self) -> Result<(), String> {
        let check = |name: &str, table: Option<&Area>| {
            let rules = select::rules(&self.defaults, [table]);
            match rules.problem() {
                Some(problem) => Err(format!("{name}: {problem}")),
                None => Ok(()),
            }
        };
        check("defaults", None)?;
        for (world, area) in &self.worlds {
            check(&format!("worlds.{world}"), Some(area))?;
        }
        for (group, rules) in &self.groups {
            for (world, area) in &rules.worlds {
                check(&format!("groups.{group}.worlds.{world}"), Some(area))?;
            }
        }
        for (name, location) in &self.locations {
            let simple = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
            if name.is_empty() || !name.chars().all(simple) {
                return Err(format!("locations.{name}: use letters, digits, _ and -"));
            }
            if location.world.is_empty() {
                return Err(format!("locations.{name}: world is missing"));
            }
            check(&format!("locations.{name}"), Some(&location.area))?;
        }
        Ok(())
    }

    pub fn limit(&self) -> Limit {
        Limit {
            uses: self.limit.uses,
            window: self.limit.window_seconds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_is_the_default() {
        let shipped = Settings::parse(DEFAULTS).unwrap();
        let built_in = Settings::default();
        assert_eq!(shipped.search, built_in.search);
        assert_eq!(shipped.teleport, built_in.teleport);
        assert_eq!(shipped.cooldown, built_in.cooldown);
        assert_eq!(shipped.limit, built_in.limit);
        assert_eq!(shipped.effects, built_in.effects);
        assert_eq!(shipped.style, built_in.style);
        assert_eq!(shipped.first_join, built_in.first_join);
        assert_eq!(shipped.signs, built_in.signs);
        assert_eq!(shipped.world_filter, built_in.world_filter);
        assert_eq!(shipped.menu.icons.len(), 3);
        assert_eq!(shipped.worlds.len(), 1);
    }

    #[test]
    fn the_commented_examples_are_valid() {
        let examples = DEFAULTS
            .lines()
            .filter_map(|line| line.strip_prefix("# "))
            .filter(|line| {
                line.starts_with('[')
                    || line
                        .split_once(" = ")
                        .is_some_and(|(k, _)| !k.contains(' '))
            })
            .collect::<Vec<_>>()
            .join("\n");
        let text = DEFAULTS.replace("[redirects]\n", &format!("[redirects]\n{examples}\n"));
        let settings = Settings::parse(&text).unwrap();
        assert_eq!(settings.redirects.len(), 1);
        assert!(settings.groups.contains_key("vip"));
        assert!(settings.locations.contains_key("plains"));
    }

    #[test]
    fn mistakes_are_refused_with_their_place() {
        for (text, part) in [
            ("[worlds.world]\nmin-radius = 9000", "worlds.world"),
            ("[search]\nconcurrent = 0", "search"),
            ("[locations.a]\n", "world is missing"),
            ("[effects]\npotions = [\"x:y\"]", "effect:seconds:level"),
            ("config-version = 2", "config-version"),
            ("[teleport]\nwarmpu = 1", "warmpu"),
        ] {
            let problem = Settings::parse(text).unwrap_err();
            assert!(problem.contains(part), "{text}: {problem}");
        }
    }

    #[test]
    fn potions_are_read() {
        assert_eq!(
            potion("minecraft:blindness:2:2"),
            Some(Potion {
                effect: "minecraft:blindness".to_owned(),
                ticks: 40,
                amplifier: 1
            })
        );
        assert_eq!(potion("speed").map(|p| p.ticks), Some(60));
        assert_eq!(potion("speed:0"), None);
        assert_eq!(potion(""), None);
    }
}
