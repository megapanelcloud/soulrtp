//! Which tables of the config count for a teleport.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::area::{Area, Rules};

/// `[locations.<name>]`: a region of its own in one world.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Location {
    pub world: String,
    pub area: Area,
}

/// `[groups.<name>]`: other rules for players with `soulrtp.group.<name>`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Group {
    /// The lowest number wins.
    pub priority: i32,
    pub worlds: BTreeMap<String, Area>,
}

/// The table of a world among tables by world name; `is` says whether a name means the world.
pub fn of_world<'a, T>(
    tables: &'a BTreeMap<String, T>,
    is: &impl Fn(&str) -> bool,
) -> Option<&'a T> {
    tables
        .iter()
        .find(|(name, _)| is(name))
        .map(|(_, table)| table)
}

/// The group table for a player in a world: of the groups it `has`, the one with the lowest
/// priority number that says something about this world.
pub fn group<'a>(
    groups: &'a BTreeMap<String, Group>,
    has: impl Fn(&str) -> bool,
    is: &impl Fn(&str) -> bool,
) -> Option<&'a Area> {
    groups
        .iter()
        .filter_map(|(name, group)| {
            let area = of_world(&group.worlds, is)?;
            has(name).then_some((group.priority, area))
        })
        .min_by_key(|(priority, _)| *priority)
        .map(|(_, area)| area)
}

/// The defaults with each given table on top, in order.
pub fn rules<'a>(defaults: &Area, tables: impl IntoIterator<Item = Option<&'a Area>>) -> Rules {
    tables
        .into_iter()
        .flatten()
        .fold(Rules::default().with(defaults), Rules::with)
}

/// Whether teleporting into a world is allowed by the world filter.
pub fn enabled(whitelist: bool, listed: &[String], is: &impl Fn(&str) -> bool) -> bool {
    listed.iter().any(|name| is(name)) == whitelist
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(max: i64) -> Area {
        Area {
            max_radius: Some(max),
            ..Area::default()
        }
    }

    fn groups() -> BTreeMap<String, Group> {
        let group = |priority, max| Group {
            priority,
            worlds: BTreeMap::from([("world".to_owned(), area(max))]),
        };
        BTreeMap::from([
            ("vip".to_owned(), group(5, 500)),
            ("mvp".to_owned(), group(1, 100)),
        ])
    }

    #[test]
    fn the_lowest_priority_number_of_the_players_groups_wins() {
        let is = |name: &str| name == "world";
        let groups = groups();
        let all = group(&groups, |_| true, &is).unwrap();
        assert_eq!(all.max_radius, Some(100));
        let vip = group(&groups, |name| name == "vip", &is).unwrap();
        assert_eq!(vip.max_radius, Some(500));
        assert!(group(&groups, |_| false, &is).is_none());
        assert!(group(&groups, |_| true, &|_| false).is_none());
    }

    #[test]
    fn later_tables_lie_on_top() {
        let defaults = Area {
            price: Some(1.0),
            ..area(1000)
        };
        let world = area(2000);
        let rules = rules(&defaults, [Some(&world), None]);
        assert_eq!(rules.max_radius, 2000);
        assert!((rules.price - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_world_filter_works_both_ways() {
        let listed = ["creative".to_owned()];
        let is = |name: &str| name == "creative";
        let other = |name: &str| name == "world";
        assert!(!enabled(false, &listed, &is));
        assert!(enabled(false, &listed, &other));
        assert!(enabled(true, &listed, &is));
        assert!(!enabled(true, &listed, &other));
    }
}
