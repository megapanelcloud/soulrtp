//! Which blocks a player may land on, and where in a column that is.

/// What a block means for a player who arrives on or in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Can be stood on.
    pub floor: bool,
    /// The body fits inside without harm.
    pub open: bool,
    /// Sets the player on fire from next to it.
    pub burns: bool,
}

/// Blocks that hurt whoever is inside or on them, whatever the block list says.
const HARMFUL: [&str; 15] = [
    "cactus",
    "campfire",
    "cobweb",
    "end_gateway",
    "end_portal",
    "fire",
    "lava",
    "magma_block",
    "nether_portal",
    "pointed_dripstone",
    "powder_snow",
    "soul_campfire",
    "soul_fire",
    "sweet_berry_bush",
    "wither_rose",
];
const BURNING: [&str; 3] = ["fire", "lava", "soul_fire"];
const WATERY: [&str; 6] = [
    "bubble_column",
    "kelp",
    "kelp_plant",
    "seagrass",
    "tall_seagrass",
    "water",
];
const AIR: [&str; 3] = ["air", "cave_air", "void_air"];

fn path(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

/// Whether a block list entry names the block: an id, or `*_leaves` or `infested_*` for all ids
/// with that ending or beginning.
pub fn listed(list: &[String], id: &str) -> bool {
    let id = path(id);
    list.iter().any(|entry| {
        let entry = path(entry);
        if let Some(end) = entry.strip_prefix('*') {
            id.ends_with(end)
        } else if let Some(start) = entry.strip_suffix('*') {
            id.starts_with(start)
        } else {
            entry == id
        }
    })
}

/// The facts of a block state: `top` is the highest point of its collision boxes inside the
/// block, `None` without any.
pub fn facts(id: &str, top: Option<f64>, waterlogged: bool, list: &[String]) -> Facts {
    let name = path(id);
    let harmful = HARMFUL.contains(&name);
    let wet = waterlogged || WATERY.contains(&name);
    let banned = listed(list, id);
    Facts {
        floor: top.is_some_and(|t| t <= 1.0) && !harmful && !wet && !banned,
        open: top.is_none() && !harmful && !wet && (AIR.contains(&name) || !banned),
        burns: BURNING.contains(&name),
    }
}

/// The blocks around one column; `dx` and `dz` are -1 to 1. `None`: unknown.
pub trait Column {
    fn at(&mut self, dx: i32, y: i32, dz: i32) -> Option<Facts>;
}

/// The height the feet would be at when a player stands on the block at `ground`.
fn stand(column: &mut impl Column, ground: i32) -> Option<i32> {
    let feet = ground + 1;
    if !column.at(0, ground, 0)?.floor
        || !column.at(0, feet, 0)?.open
        || !column.at(0, feet + 1, 0)?.open
        || column.at(0, feet + 2, 0).is_none_or(|b| b.burns)
    {
        return None;
    }
    for dx in -1..=1 {
        for dz in -1..=1 {
            for y in ground..=feet + 1 {
                if column.at(dx, y, dz).is_none_or(|b| b.burns) {
                    return None;
                }
            }
        }
    }
    Some(feet)
}

/// The place on a column's surface: `top` is its highest block that stops movement or holds a
/// fluid. `None` when the surface is outside the heights or not fit to stand on.
pub fn on_surface(column: &mut impl Column, top: i32, min_y: i32, max_y: i32) -> Option<i32> {
    if top < min_y || top > max_y {
        return None;
    }
    stand(column, top)
}

/// The lowest place inside a world with a ceiling: never on or above `roof`.
pub fn under_roof(column: &mut impl Column, min_y: i32, max_y: i32, roof: i32) -> Option<i32> {
    // Feet, head and the block above the head stay below the roof's own blocks.
    (min_y..=max_y.min(roof - 4)).find_map(|ground| stand(column, ground))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn list() -> Vec<String> {
        ["water", "*_leaves", "bedrock", "air", "infested_*"]
            .map(str::to_owned)
            .to_vec()
    }

    fn of(id: &str) -> Facts {
        let empty = [
            "air",
            "cave_air",
            "water",
            "lava",
            "fire",
            "short_grass",
            "cobweb",
        ];
        facts(id, (!empty.contains(&id)).then_some(1.0), false, &list())
    }

    /// Air everywhere but the given blocks.
    #[derive(Default)]
    struct Map(HashMap<(i32, i32, i32), &'static str>);

    impl Column for Map {
        fn at(&mut self, dx: i32, y: i32, dz: i32) -> Option<Facts> {
            Some(of(self.0.get(&(dx, y, dz)).copied().unwrap_or("air")))
        }
    }

    fn map(blocks: &[(i32, i32, i32, &'static str)]) -> Map {
        Map(blocks.iter().map(|&(x, y, z, b)| ((x, y, z), b)).collect())
    }

    #[test]
    fn a_block_list_takes_ids_and_endings() {
        assert!(listed(&list(), "minecraft:oak_leaves"));
        assert!(listed(&list(), "infested_stone"));
        assert!(listed(&list(), "bedrock"));
        assert!(!listed(&list(), "stone"));
    }

    #[test]
    fn grass_is_a_floor_and_open_air_stays_open_though_listed() {
        assert!(of("grass_block").floor);
        assert!(of("air").open && !of("air").floor);
        assert!(of("short_grass").open);
        assert!(!of("oak_leaves").floor);
        assert!(!of("water").open);
        assert!(!of("cobweb").open);
        assert!(!of("magma_block").floor);
        assert!(!facts("oak_fence", Some(1.5), false, &[]).floor);
        assert!(!facts("oak_slab", Some(0.5), true, &[]).floor);
    }

    #[test]
    fn a_surface_needs_a_floor_within_the_heights() {
        let mut grass = map(&[(0, 64, 0, "grass_block")]);
        assert_eq!(on_surface(&mut grass, 64, -64, 320), Some(65));
        assert_eq!(on_surface(&mut grass, 64, 70, 320), None);
        assert_eq!(on_surface(&mut grass, 64, -64, 60), None);
        for bad in ["water", "lava", "oak_leaves", "bedrock", "cactus"] {
            let mut column = map(&[(0, 64, 0, bad)]);
            assert_eq!(on_surface(&mut column, 64, -64, 320), None, "{bad}");
        }
    }

    #[test]
    fn lava_beside_the_place_rules_it_out() {
        let mut column = map(&[(0, 64, 0, "stone"), (1, 65, 1, "lava")]);
        assert_eq!(on_surface(&mut column, 64, -64, 320), None);
        let mut above = map(&[(0, 64, 0, "stone"), (0, 67, 0, "lava")]);
        assert_eq!(on_surface(&mut above, 64, -64, 320), None);
    }

    #[test]
    fn a_cave_search_takes_the_lowest_floor_and_never_the_roof() {
        let mut nether = map(&[
            (0, 31, 0, "lava"),
            (0, 40, 0, "netherrack"),
            (0, 90, 0, "netherrack"),
            (0, 127, 0, "bedrock"),
        ]);
        assert_eq!(under_roof(&mut nether, 1, 320, 127), Some(41));
        assert_eq!(under_roof(&mut nether, 50, 320, 127), Some(91));
        assert_eq!(under_roof(&mut nether, 91, 320, 127), None);
        // Netherrack right under the roof leaves no room.
        let mut top = map(&[(0, 124, 0, "netherrack"), (0, 127, 0, "bedrock")]);
        assert_eq!(under_roof(&mut top, 100, 320, 127), None);
    }

    #[test]
    fn the_void_has_no_place() {
        assert_eq!(on_surface(&mut Map::default(), -1, 0, 320), None);
        assert_eq!(under_roof(&mut Map::default(), 0, 100, 127), None);
    }
}
