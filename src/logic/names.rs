//! What worlds and biomes are called in commands and the config.

/// A world's name as Bukkit servers have it: `world`, `world_nether`, `world_the_end` for the
/// default world's dimensions (`level` is its name), the folder of an extra world.
pub fn world(level: &str, dimension: &str, folder: &str, extra: bool) -> String {
    let name = match dimension {
        _ if extra => folder,
        "minecraft:overworld" => level,
        "minecraft:the_nether" => return format!("{level}_nether"),
        "minecraft:the_end" => return format!("{level}_the_end"),
        _ => "",
    };
    if name.is_empty() {
        dimension.replace(' ', "_")
    } else {
        name.replace(' ', "_")
    }
}

/// Whether what someone typed means the world with this name and dimension.
pub fn means(typed: &str, name: &str, dimension: &str) -> bool {
    let typed = typed.replace(' ', "_");
    typed.eq_ignore_ascii_case(name) || typed.eq_ignore_ascii_case(dimension)
}

/// The server's biomes that the wanted words name: `forest` takes every biome with that word in
/// its id, as the original does. Words nothing matches come back separately.
pub fn biomes<'a>(all: &[String], wanted: &'a [String]) -> (Vec<String>, Vec<&'a str>) {
    let mut found: Vec<String> = Vec::new();
    let mut unknown = Vec::new();
    for word in wanted {
        let needle = word.to_ascii_lowercase();
        let needle = needle.strip_prefix("minecraft:").unwrap_or(&needle);
        let mut matched = false;
        for id in all {
            if !needle.is_empty() && id.strip_prefix("minecraft:").unwrap_or(id).contains(needle) {
                matched = true;
                if !found.contains(id) {
                    found.push(id.clone());
                }
            }
        }
        if !matched {
            unknown.push(word.as_str());
        }
    }
    (found, unknown)
}

/// A player's UUID as console commands take it. A name may not be used there: on an offline-mode
/// server `@a` is a valid one.
pub fn uuid(player: u128) -> String {
    let hex = format!("{player:032x}");
    let part = |range| hex.get(range).unwrap_or_default();
    let [a, b, c, d, e] = [0..8, 8..12, 12..16, 16..20, 20..32].map(part);
    format!("{a}-{b}-{c}-{d}-{e}")
}

/// `my_farm` as `My farm`, for menus.
pub fn pretty(name: &str) -> String {
    let spaced = name.replace(['_', '-'], " ");
    let mut letters = spaced.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_written_with_hyphens() {
        let id = 0x0001_2233_4455_6677_8899_aabb_ccdd_eeff;
        assert_eq!(uuid(id), "00012233-4455-6677-8899-aabbccddeeff");
    }

    #[test]
    fn worlds_have_their_bukkit_names() {
        let default = |dimension| world("world", dimension, "world", false);
        assert_eq!(default("minecraft:overworld"), "world");
        assert_eq!(default("minecraft:the_nether"), "world_nether");
        assert_eq!(default("minecraft:the_end"), "world_the_end");
        assert_eq!(default("pack:moon"), "pack:moon");
        assert_eq!(world("world", "minecraft:farm", "my farm", true), "my_farm");
    }

    #[test]
    fn menu_names_read_like_words() {
        assert_eq!(pretty("my_farm"), "My farm");
        assert_eq!(pretty("sky-block"), "Sky block");
        assert_eq!(pretty(""), "");
    }

    #[test]
    fn a_typed_world_is_found_by_name_or_key() {
        assert!(means(
            "World_Nether",
            "world_nether",
            "minecraft:the_nether"
        ));
        assert!(means(
            "minecraft:the_nether",
            "world_nether",
            "minecraft:the_nether"
        ));
        assert!(!means("world", "world_nether", "minecraft:the_nether"));
    }

    #[test]
    fn a_word_takes_every_biome_that_has_it() {
        let all = [
            "minecraft:forest",
            "minecraft:dark_forest",
            "minecraft:desert",
        ]
        .map(str::to_owned)
        .to_vec();
        let wanted = ["Forest".to_owned(), "moon".to_owned()];
        let (found, unknown) = biomes(&all, &wanted);
        assert_eq!(found, ["minecraft:forest", "minecraft:dark_forest"]);
        assert_eq!(unknown, ["moon"]);
        assert!(biomes(&all, &[String::new()]).0.is_empty());
    }
}
