//! Which rules, region and world count for a teleport of a player.

use soulshale_plugin::{Ctx, Player, Result, Uuid, World, WorldHandle, registry_entries};

use super::search::Task;
use super::worlds::{self, Known};
use crate::config::Settings;
use crate::core::{Core, lock};
use crate::logic::area::{Area, Rules, Search};
use crate::logic::names;
use crate::logic::options::Custom;
use crate::logic::prepared::Key;
use crate::logic::select::{self, Location};

/// A message key and its arguments, when a teleport cannot be done.
pub type Refusal = (&'static str, Vec<String>);

pub fn refuse(key: &'static str, args: &[&str]) -> Refusal {
    (key, args.iter().map(|a| (*a).to_owned()).collect())
}

/// What was asked for.
#[derive(Clone, Debug, Default)]
pub struct Wish {
    pub world: Option<String>,
    pub location: Option<String>,
    pub biomes: Vec<String>,
    pub custom: Custom,
    /// Asked by the player, so their world permissions count.
    pub own: bool,
}

/// The world to go to and what counts there.
pub struct Target {
    pub world: Known,
    pub rules: Rules,
    /// Something about this request is its own: its place is not kept for later.
    pub special: bool,
}

pub fn has(player: Uuid, node: &str) -> bool {
    Player::new(player).has_permission(node).unwrap_or(false)
}

fn may_world(player: Uuid, name: &str) -> bool {
    has(player, "soulrtp.world.*") || has(player, &format!("soulrtp.world.{name}"))
}

pub fn may_location(settings: &Settings, player: Uuid, name: &str) -> bool {
    !settings.location_settings.require_permission
        || has(player, "soulrtp.location.*")
        || has(player, &format!("soulrtp.location.{name}"))
}

/// The world teleports into `world` go to, when the config sends them elsewhere.
fn redirected(settings: &Settings, known: &[Known], world: Known) -> Known {
    let other = select::of_world(&settings.redirects, &|name| world.is(name));
    other
        .and_then(|other| known.iter().find(|w| w.is(other)))
        .cloned()
        .unwrap_or(world)
}

/// The location a request names, or one of the world's when a plain teleport takes one.
fn location<'a>(
    core: &Core,
    settings: &'a Settings,
    player: Uuid,
    wish: &Wish,
    world: &Known,
) -> std::result::Result<Option<&'a Location>, Refusal> {
    if let Some(wanted) = &wish.location {
        let found = settings
            .locations
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(wanted));
        return match found {
            Some((name, _)) if wish.own && !may_location(settings, player, name) => {
                Err(refuse("error.no-location-permission", &[name]))
            }
            Some((_, location)) => Ok(Some(location)),
            None => Err(refuse("error.no-location", &[wanted])),
        };
    }
    if !settings.location_settings.use_on_rtp || !wish.custom.is_empty() {
        return Ok(None);
    }
    let usable: Vec<&Location> = settings
        .locations
        .iter()
        .filter(|(name, l)| world.is(&l.world) && may_location(settings, player, name))
        .map(|(_, l)| l)
        .collect();
    let index = lock(&core.random).below(usable.len() as u64);
    Ok(usable.get(usize::try_from(index).unwrap_or(0)).copied())
}

/// The rules of a world for a player, with their group's and the location's tables.
pub fn rules(
    settings: &Settings,
    player: Option<Uuid>,
    world: &Known,
    location: Option<&Area>,
) -> Rules {
    let is = |name: &str| world.is(name);
    let own = select::of_world(&settings.worlds, &is);
    let group = player.and_then(|player| {
        let member = |group: &str| has(player, &format!("soulrtp.group.{group}"));
        select::group(&settings.groups, member, &is)
    });
    select::rules(&settings.defaults, [own, group, location])
}

/// Where a player who stands in `current` goes to for this wish.
pub fn target(
    core: &Core,
    player: Uuid,
    current: WorldHandle,
    wish: &Wish,
) -> Result<std::result::Result<Target, Refusal>> {
    let settings = core.settings();
    let known = worlds::all(core)?;
    let here = known.iter().find(|w| w.world == World(current));
    let world = match &wish.world {
        Some(typed) => known.iter().find(|w| w.is(typed)),
        None => here,
    };
    let Some(world) = world.cloned() else {
        let typed = wish.world.clone().unwrap_or_default();
        return Ok(Err(refuse("error.no-world", &[&typed])));
    };
    let location = match location(core, &settings, player, wish, &world) {
        Ok(location) => location,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let world = match location {
        Some(location) => match known.iter().find(|w| w.is(&location.world)) {
            Some(world) => world.clone(),
            None => return Ok(Err(refuse("error.no-world", &[&location.world]))),
        },
        None => redirected(&settings, &known, world),
    };
    if wish.own && !may_world(player, &world.name) {
        return Ok(Err(refuse("error.no-world-permission", &[&world.name])));
    }
    let filter = &settings.world_filter;
    if !select::enabled(filter.whitelist, &filter.worlds, &|name| world.is(name)) {
        return Ok(Err(refuse("error.world-disabled", &[&world.name])));
    }
    let base = rules(&settings, Some(player), &world, location.map(|l| &l.area));
    let mut rules = match wish.custom.apply(&base) {
        Ok(rules) => rules,
        Err(problem) => return Ok(Err(refuse("error.options", &[&problem]))),
    };
    if !wish.biomes.is_empty() {
        rules.biomes.clone_from(&wish.biomes);
    }
    let special = !wish.custom.is_empty() || !wish.biomes.is_empty();
    Ok(Ok(Target {
        world,
        rules,
        special,
    }))
}

/// Every biome of the server.
fn all_biomes(core: &Core) -> Result<&[String]> {
    if let Some(biomes) = core.biomes.get() {
        return Ok(biomes);
    }
    let listed = registry_entries("minecraft:worldgen/biome")?;
    Ok(core.biomes.get_or_init(|| listed))
}

/// The search for a target; a refusal when the region or the biomes leave nothing.
pub fn task(
    core: &Core,
    ctx: &Ctx<'_>,
    target: &Target,
) -> Result<std::result::Result<Task, Refusal>> {
    let rules = &target.rules;
    let (biomes, unknown) = if rules.biomes.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        names::biomes(all_biomes(core)?, &rules.biomes)
    };
    if biomes.is_empty() && !rules.biomes.is_empty() {
        return Ok(Err(refuse("error.no-biome", &[&unknown.join(", ")])));
    }
    let border = ctx.world(target.world.world.0).border()?;
    let region = rules.region(border.center_x, border.center_z, border.diameter);
    if region.pick(&mut lock(&core.random)).is_none() {
        return Ok(Err(refuse("error.no-room", &[&target.world.name])));
    }
    let cave = match rules.search {
        Search::Auto => target.world.nether,
        Search::Surface => false,
        Search::Cave => true,
    };
    Ok(Ok(Task {
        key: Key {
            world: target.world.name.clone(),
            region,
            min_y: rules.min_y,
            max_y: rules.max_y,
            cave,
        },
        world: target.world.clone(),
        biomes,
        attempts: core.settings().search.attempts,
        keep: !target.special,
    }))
}
