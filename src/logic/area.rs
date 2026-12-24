//! The settings of a place to teleport into, and how the tables of the config add up.

use serde::Deserialize;

use super::region::{LIMIT, Rect, Region, Shape};

/// How a place is looked for in a world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Search {
    /// On the surface, or under the roof in Nether worlds.
    #[default]
    Auto,
    Surface,
    Cave,
}

/// One table of the config; what it leaves out comes from the table below it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Area {
    pub shape: Option<Shape>,
    pub center_x: Option<i64>,
    pub center_z: Option<i64>,
    pub min_radius: Option<i64>,
    pub max_radius: Option<i64>,
    pub min_x: Option<i64>,
    pub max_x: Option<i64>,
    pub min_z: Option<i64>,
    pub max_z: Option<i64>,
    pub min_y: Option<i32>,
    pub max_y: Option<i32>,
    pub world_border: Option<bool>,
    pub search: Option<Search>,
    pub biomes: Option<Vec<String>>,
    pub price: Option<f64>,
    pub cooldown: Option<u64>,
    pub rtp_on_death: Option<bool>,
}

/// The settings that count for one teleport.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub shape: Shape,
    pub center_x: i64,
    pub center_z: i64,
    pub min_radius: i64,
    pub max_radius: i64,
    /// The rectangle of the `rectangle` shape.
    pub rect: Rect,
    pub min_y: i32,
    pub max_y: i32,
    pub world_border: bool,
    pub search: Search,
    pub biomes: Vec<String>,
    pub price: f64,
    pub cooldown: u64,
    pub rtp_on_death: bool,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            shape: Shape::Square,
            center_x: 0,
            center_z: 0,
            min_radius: 100,
            max_radius: 3000,
            rect: Rect {
                min_x: -3000,
                max_x: 3000,
                min_z: -3000,
                max_z: 3000,
            },
            min_y: -64,
            max_y: 320,
            world_border: false,
            search: Search::Auto,
            biomes: Vec::new(),
            price: 0.0,
            cooldown: 600,
            rtp_on_death: false,
        }
    }
}

impl Rules {
    /// These rules with a table's own settings on top.
    #[must_use]
    pub fn with(mut self, area: &Area) -> Rules {
        let set = |target: &mut i64, value: Option<i64>| {
            if let Some(value) = value {
                *target = value;
            }
        };
        set(&mut self.center_x, area.center_x);
        set(&mut self.center_z, area.center_z);
        set(&mut self.min_radius, area.min_radius);
        set(&mut self.max_radius, area.max_radius);
        set(&mut self.rect.min_x, area.min_x);
        set(&mut self.rect.max_x, area.max_x);
        set(&mut self.rect.min_z, area.min_z);
        set(&mut self.rect.max_z, area.max_z);
        self.shape = area.shape.unwrap_or(self.shape);
        self.min_y = area.min_y.unwrap_or(self.min_y);
        self.max_y = area.max_y.unwrap_or(self.max_y);
        self.world_border = area.world_border.unwrap_or(self.world_border);
        self.search = area.search.unwrap_or(self.search);
        if let Some(biomes) = &area.biomes {
            self.biomes.clone_from(biomes);
        }
        self.price = area.price.unwrap_or(self.price);
        self.cooldown = area.cooldown.unwrap_or(self.cooldown);
        self.rtp_on_death = area.rtp_on_death.unwrap_or(self.rtp_on_death);
        self
    }

    /// What makes these rules find nothing, in words for the console.
    pub fn problem(&self) -> Option<String> {
        if !(self.price.is_finite() && self.price >= 0.0) {
            return Some("price must not be negative".to_owned());
        }
        if self.min_y > self.max_y {
            return Some("min-y is above max-y".to_owned());
        }
        if self.shape == Shape::Rectangle {
            return self
                .rect
                .is_empty()
                .then(|| "min-x/min-z are above max-x/max-z".to_owned());
        }
        if self.min_radius < 0 || self.min_radius >= self.max_radius {
            return Some("min-radius must be 0 or more and below max-radius".to_owned());
        }
        let far = |v: i64| !(-LIMIT..=LIMIT).contains(&v);
        (far(self.center_x) || far(self.center_z) || far(self.max_radius))
            .then(|| "center and max-radius must stay within the world".to_owned())
    }

    /// Where places may be, inside a world border of `size` blocks around `center`. With
    /// `world-border` the region sits around the border's centre and reaches at most to it.
    #[expect(clippy::cast_possible_truncation, reason = "clamped to the world")]
    pub fn region(&self, border_x: f64, border_z: f64, size: f64) -> Region {
        let border = Rect::inside_border(border_x, border_z, size);
        let mut region = Region {
            shape: self.shape,
            center_x: self.center_x,
            center_z: self.center_z,
            min_radius: self.min_radius,
            max_radius: self.max_radius,
            bounds: border,
        };
        if self.shape == Shape::Rectangle {
            region.bounds = border.overlap(self.rect);
        } else if self.world_border {
            region.center_x = border_x.clamp(-3.0e7, 3.0e7).floor() as i64;
            region.center_z = border_z.clamp(-3.0e7, 3.0e7).floor() as i64;
            region.max_radius = self.max_radius.min((size / 2.0).clamp(0.0, 3.0e7) as i64);
        }
        region
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUGE: f64 = 5.999_996_8e7;

    #[test]
    fn a_table_changes_only_what_it_names() {
        let area = Area {
            max_radius: Some(500),
            price: Some(2.5),
            biomes: Some(vec!["desert".to_owned()]),
            ..Area::default()
        };
        let rules = Rules::default().with(&area);
        assert_eq!((rules.min_radius, rules.max_radius), (100, 500));
        assert!((rules.price - 2.5).abs() < f64::EPSILON);
        assert_eq!(rules.biomes, ["desert"]);
        assert_eq!(rules.cooldown, 600);
    }

    #[test]
    fn impossible_rules_are_named() {
        assert_eq!(Rules::default().problem(), None);
        for area in [
            Area {
                min_radius: Some(5000),
                ..Area::default()
            },
            Area {
                price: Some(-1.0),
                ..Area::default()
            },
            Area {
                min_y: Some(10),
                max_y: Some(0),
                ..Area::default()
            },
            Area {
                shape: Some(Shape::Rectangle),
                min_x: Some(10),
                max_x: Some(0),
                ..Area::default()
            },
        ] {
            assert!(Rules::default().with(&area).problem().is_some(), "{area:?}");
        }
    }

    #[test]
    fn the_world_border_moves_and_shrinks_the_region() {
        let rules = Rules {
            world_border: true,
            ..Rules::default()
        };
        let region = rules.region(1000.0, -1000.0, 800.0);
        assert_eq!((region.center_x, region.center_z), (1000, -1000));
        assert_eq!(region.max_radius, 400);
        let free = Rules::default().region(0.0, 0.0, HUGE);
        assert_eq!((free.center_x, free.max_radius), (0, 3000));
    }
}
