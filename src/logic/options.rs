//! The extra words of `/rtp player <player> <world> ...`: a one-off region and flags.

use super::area::Rules;
use super::region::{LIMIT, Shape};

/// What a forced teleport skips.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub no_delay: bool,
    pub no_cooldown: bool,
    pub ignore_cooldown: bool,
    pub no_limit: bool,
    pub ignore_limit: bool,
    pub ignore_money: bool,
    pub ignore_hunger: bool,
}

pub const FLAG_NAMES: [&str; 7] = [
    "nodelay",
    "nocooldown",
    "ignorecooldown",
    "nolimit",
    "ignorelimit",
    "ignoremoney",
    "ignorehunger",
];

/// A region given on the command line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Custom {
    pub radius: Option<i64>,
    pub min_radius: Option<i64>,
    pub center: Option<(i64, i64)>,
    pub shape: Option<Shape>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub flags: Flags,
    pub custom: Custom,
}

impl Options {
    /// Whether any option is given: each needs `soulrtp.player.override`.
    pub fn overrides(&self) -> bool {
        !self.custom.is_empty() || self.flags != Flags::default()
    }
}

fn number(value: &str, low: i64, name: &str) -> Result<i64, String> {
    value
        .parse()
        .ok()
        .filter(|n| (low..=LIMIT).contains(n))
        .ok_or_else(|| format!("{name} must be a whole number from {low} to {LIMIT}"))
}

fn flag(flags: &mut Flags, word: &str) -> bool {
    let target = match word.to_ascii_lowercase().as_str() {
        "nodelay" => &mut flags.no_delay,
        "nocooldown" => &mut flags.no_cooldown,
        "ignorecooldown" => &mut flags.ignore_cooldown,
        "nolimit" => &mut flags.no_limit,
        "ignorelimit" => &mut flags.ignore_limit,
        "ignoremoney" => &mut flags.ignore_money,
        "ignorehunger" => &mut flags.ignore_hunger,
        _ => return false,
    };
    *target = true;
    true
}

impl Custom {
    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let twice = || format!("{key} is given twice");
        match key {
            "rad" | "radius" => {
                if self.radius.replace(number(value, 1, "rad")?).is_some() {
                    return Err(twice());
                }
            }
            "minrad" | "minradius" => {
                let min = number(value, 0, "minrad")?;
                if self.min_radius.replace(min).is_some() {
                    return Err(twice());
                }
            }
            "center" => {
                let (x, z) = value
                    .split_once(',')
                    .ok_or("center is two numbers, for example center=500,-50")?;
                let pair = (
                    number(x, -LIMIT, "center x")?,
                    number(z, -LIMIT, "center z")?,
                );
                if self.center.replace(pair).is_some() {
                    return Err(twice());
                }
            }
            "shape" => {
                let shape = match value.to_ascii_lowercase().as_str() {
                    "square" => Shape::Square,
                    "circle" => Shape::Circle,
                    _ => return Err("shape is square or circle".to_owned()),
                };
                if self.shape.replace(shape).is_some() {
                    return Err(twice());
                }
            }
            _ => {
                return Err(format!(
                    "unknown option {key}: use rad, minrad, center or shape"
                ));
            }
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        *self == Custom::default()
    }

    /// These options on top of the rules of the world.
    pub fn apply(&self, rules: &Rules) -> Result<Rules, String> {
        let mut rules = rules.clone();
        if self.is_empty() {
            return Ok(rules);
        }
        if rules.shape == Shape::Rectangle {
            if self.radius.is_none() {
                return Err("this world uses a rectangle: give rad for a region".to_owned());
            }
            rules.shape = Shape::Circle;
            rules.center_x = i64::midpoint(rules.rect.min_x, rules.rect.max_x);
            rules.center_z = i64::midpoint(rules.rect.min_z, rules.rect.max_z);
            rules.min_radius = 0;
        }
        if let Some(radius) = self.radius {
            rules.max_radius = radius;
            rules.shape = Shape::Circle;
            rules.min_radius = 0;
        }
        rules.shape = self.shape.unwrap_or(rules.shape);
        rules.min_radius = self.min_radius.unwrap_or(rules.min_radius);
        if let Some((x, z)) = self.center {
            (rules.center_x, rules.center_z) = (x, z);
        }
        // An explicit region is not moved to the border's centre; the border still cuts it.
        rules.world_border = false;
        match rules.problem() {
            Some(problem) => Err(problem),
            None => Ok(rules),
        }
    }
}

pub fn parse<'a>(words: impl IntoIterator<Item = &'a str>) -> Result<Options, String> {
    let mut options = Options::default();
    for word in words {
        if let Some((key, value)) = word.split_once('=') {
            options.custom.set(&key.to_ascii_lowercase(), value)?;
        } else if !flag(&mut options.flags, word) {
            return Err(format!("unknown option or flag: {word}"));
        }
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_needs_the_override_permission() {
        assert!(!Options::default().overrides());
        for word in FLAG_NAMES.into_iter().chain(["rad=500", "shape=circle"]) {
            assert!(parse([word].into_iter()).unwrap().overrides(), "{word}");
        }
    }

    #[test]
    fn options_and_flags_mix() {
        let options = parse(["rad=500", "nodelay", "center=10,-20", "IGNOREMONEY"]).unwrap();
        assert!(options.flags.no_delay && options.flags.ignore_money);
        assert!(!options.flags.no_cooldown);
        assert_eq!(options.custom.radius, Some(500));
        assert_eq!(options.custom.center, Some((10, -20)));
    }

    #[test]
    fn mistakes_are_said() {
        for words in [
            vec!["rad=0"],
            vec!["rad=abc"],
            vec!["rad=5", "radius=6"],
            vec!["center=5"],
            vec!["shape=star"],
            vec!["size=3"],
            vec!["FAST"],
        ] {
            assert!(parse(words.iter().copied()).is_err(), "{words:?}");
        }
    }

    #[test]
    fn a_radius_makes_a_circle_around_the_center() {
        let custom = parse(["rad=500", "center=7,8"]).unwrap().custom;
        let rules = custom.apply(&Rules::default()).unwrap();
        assert_eq!(rules.shape, Shape::Circle);
        assert_eq!((rules.min_radius, rules.max_radius), (0, 500));
        assert_eq!((rules.center_x, rules.center_z), (7, 8));
        assert!(
            parse(["minrad=4000"])
                .unwrap()
                .custom
                .apply(&rules)
                .is_err()
        );
        let rectangle = Rules {
            shape: Shape::Rectangle,
            ..Rules::default()
        };
        assert!(
            parse(["minrad=1"])
                .unwrap()
                .custom
                .apply(&rectangle)
                .is_err()
        );
    }
}
