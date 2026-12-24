//! The loaded worlds and their names.

use soulshale_plugin::abi::Str;
use soulshale_plugin::abi::worlds::{environment, world_flag};
use soulshale_plugin::{Result, World, WorldHandle};

use crate::core::{Core, lock};
use crate::logic::names;

#[derive(Clone, Debug)]
pub struct Known {
    pub world: World,
    /// As commands and the config name it.
    pub name: String,
    /// Its dimension key, such as `minecraft:the_nether`.
    pub dimension: String,
    pub nether: bool,
    pub min_y: i32,
}

impl Known {
    /// Whether a typed or configured name means this world.
    pub fn is(&self, typed: &str) -> bool {
        names::means(typed, &self.name, &self.dimension)
    }
}

struct Raw {
    world: World,
    dimension: String,
    folder: String,
    environment: u32,
    flags: u32,
    min_y: i32,
}

/// The SDK has no safe way to read the strings of a world's info.
#[expect(unsafe_code, reason = "borrowed ABI strings, copied during the call")]
fn copy(text: Str) -> String {
    // SAFETY: the host's string is valid memory of this length for the whole call, and this
    // runs inside it.
    unsafe { text.to_str() }.unwrap_or_default().to_owned()
}

fn raw(world: World) -> Result<Option<Raw>> {
    let mut found = None;
    world.info(|info| {
        found = Some(Raw {
            world,
            dimension: copy(info.dimension),
            folder: copy(info.folder),
            environment: info.environment,
            flags: info.flags,
            min_y: info.min_y,
        });
    })?;
    Ok(found)
}

/// Every loaded world. Also remembers their names for the placeholders.
pub fn all(core: &Core) -> Result<Vec<Known>> {
    let worlds: Vec<Raw> = World::all()?
        .into_iter()
        // A world that is being unloaded has no information any more.
        .filter_map(|world| raw(world).ok().flatten())
        .collect();
    let level = worlds
        .iter()
        .find(|w| w.dimension == "minecraft:overworld" && w.flags & world_flag::EXTRA == 0)
        .map_or_else(|| "world".to_owned(), |w| w.folder.clone());
    let known: Vec<Known> = worlds
        .into_iter()
        .map(|w| Known {
            name: names::world(
                &level,
                &w.dimension,
                &w.folder,
                w.flags & world_flag::EXTRA != 0,
            ),
            world: w.world,
            dimension: w.dimension,
            nether: w.environment == environment::NETHER,
            min_y: w.min_y,
        })
        .collect();
    let mut names = lock(&core.world_names);
    names.clear();
    names.extend(known.iter().map(|w| (cache_key(w.world.0), w.name.clone())));
    Ok(known)
}

/// What a world's name is remembered under.
pub fn cache_key(world: WorldHandle) -> (u32, u32) {
    (world.index, world.generation)
}

pub fn find(core: &Core, typed: &str) -> Result<Option<Known>> {
    Ok(all(core)?.into_iter().find(|w| w.is(typed)))
}
