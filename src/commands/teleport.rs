//! `/rtp`, `/rtp world`, `/rtp biome`, `/rtp location` and `/rtp menu`.

use soulshale_plugin::{ArgType, Ctx, Invocation, Result, SuggestRequest};

use super::{Node, argument, literal, matching, player_of};
use crate::SoulRtp;
use crate::game::plan::{Wish, has, may_location};
use crate::game::request::{self, Request};
use crate::game::worlds;
use crate::menus;
use crate::messages::tell;

pub fn add(root: Node) -> Node {
    root.then(
        literal("world", "world").executes(open_menu).then(
            argument("world", ArgType::Word)
                .suggests(world_names)
                .executes(to_world)
                .then(
                    argument("biomes", ArgType::GreedyString)
                        .suggests(biome_names)
                        .executes(to_world),
                ),
        ),
    )
    .then(literal("menu", "world").executes(open_menu))
    .then(
        literal("biome", "biome").then(
            argument("biomes", ArgType::GreedyString)
                .suggests(biome_names)
                .executes(in_biome),
        ),
    )
    .then(
        literal("location", "location").then(
            argument("name", ArgType::Word)
                .suggests(location_names)
                .executes(to_location),
        ),
    )
}

/// The words of a list of biomes, separated by spaces or commas.
pub fn words(text: &str) -> Vec<String> {
    text.split([' ', ','])
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Starts the player's own teleport from a command.
fn go(this: &SoulRtp, ctx: &Ctx<'_>, inv: &Invocation<'_>, wish: Wish) -> Result<i32> {
    let Some(player) = player_of(inv) else {
        tell(&this.core, None, "error.players-only", &[]);
        return Ok(0);
    };
    request::start(&this.core, ctx, Request::own(player, wish))?;
    Ok(1)
}

pub fn plain(this: &SoulRtp, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    if this.core.settings().menu.open_on_rtp
        && player_of(inv).is_some_and(|p| has(p, "soulrtp.world"))
    {
        return open_menu(this, ctx, inv);
    }
    go(this, ctx, inv, Wish::default())
}

fn open_menu(this: &SoulRtp, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let Some(player) = player_of(inv) else {
        tell(&this.core, None, "error.players-only", &[]);
        return Ok(0);
    };
    menus::worlds::open(&this.core, player, 0)?;
    Ok(1)
}

/// Biomes a player typed, when they may choose biomes.
fn biomes(this: &SoulRtp, inv: &Invocation<'_>) -> Option<Vec<String>> {
    let typed = inv.string("biomes").map(words).unwrap_or_default();
    if !typed.is_empty() && player_of(inv).is_some_and(|p| !has(p, "soulrtp.biome")) {
        tell(&this.core, player_of(inv), "error.no-biome-permission", &[]);
        return None;
    }
    Some(typed)
}

fn to_world(this: &SoulRtp, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let Some(biomes) = biomes(this, inv) else {
        return Ok(0);
    };
    let wish = Wish {
        world: inv.string("world").map(str::to_owned),
        biomes,
        ..Wish::default()
    };
    go(this, ctx, inv, wish)
}

fn in_biome(this: &SoulRtp, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let wish = Wish {
        biomes: inv.string("biomes").map(words).unwrap_or_default(),
        ..Wish::default()
    };
    go(this, ctx, inv, wish)
}

fn to_location(this: &SoulRtp, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let wish = Wish {
        location: inv.string("name").map(str::to_owned),
        ..Wish::default()
    };
    go(this, ctx, inv, wish)
}

fn world_names(this: &SoulRtp, _: &Ctx<'_>, request: &SuggestRequest<'_>) -> Result<Vec<String>> {
    let filter = this.core.settings().world_filter.clone();
    let names = worlds::all(&this.core)?
        .into_iter()
        .filter(|w| crate::logic::select::enabled(filter.whitelist, &filter.worlds, &|n| w.is(n)))
        .map(|w| w.name);
    Ok(matching(names, request))
}

fn biome_names(_: &SoulRtp, _: &Ctx<'_>, request: &SuggestRequest<'_>) -> Result<Vec<String>> {
    let all = soulshale_plugin::registry_entries("minecraft:worldgen/biome")?;
    // Completes the last word of the list.
    let typed = request.remaining();
    let cut = typed.rfind([' ', ',']).map_or(0, |i| i + 1);
    let (before, last) = typed.split_at_checked(cut).unwrap_or(("", typed));
    Ok(all
        .iter()
        .map(|id| id.strip_prefix("minecraft:").unwrap_or(id))
        .filter(|name| name.starts_with(&last.to_ascii_lowercase()))
        .take(100)
        .map(|name| format!("{before}{name}"))
        .collect())
}

fn location_names(
    this: &SoulRtp,
    _: &Ctx<'_>,
    request: &SuggestRequest<'_>,
) -> Result<Vec<String>> {
    let settings = this.core.settings();
    let player = match request.sender() {
        soulshale_plugin::Sender::Player(player) => Some(player),
        _ => None,
    };
    let names = settings
        .locations
        .keys()
        .filter(|name| player.is_none_or(|p| may_location(&settings, p, name)))
        .cloned();
    Ok(matching(names, request))
}
