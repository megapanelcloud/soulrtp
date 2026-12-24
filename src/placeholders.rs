//! `%soulrtp_…%`. Answered from the plugin's own memory: no world is read.

use std::sync::Arc;

use soulshale_plugin::services::{self, ServicePriority};
use soulshale_plugin::{ErrorCode, Player, Result, Uuid};

use crate::core::{Core, lock, now};
use crate::game::worlds;
use crate::logic::records::{EVERYWHERE, Limited, Usage};
use crate::logic::select;
use crate::logic::{names, time};

/// The scope a per-world value reads: the named world, else the one the player is in.
fn scope(core: &Core, per_world: bool, player: Uuid, world: &str) -> Option<String> {
    if !per_world {
        return Some(EVERYWHERE.to_owned());
    }
    if !world.is_empty() {
        return Some(world.to_owned());
    }
    let at = Player::new(player).position().ok()?.world;
    lock(&core.world_names).get(&worlds::cache_key(at)).cloned()
}

fn usage(core: &Core, player: Uuid, scope: &str) -> Usage {
    lock(&core.records).get(player.to_u128(), scope)
}

/// The price in a world by the config, without groups.
fn price(core: &Core, world: &str) -> String {
    let settings = core.settings();
    let is = |name: &str| names::means(name, world, world);
    let own = select::of_world(&settings.worlds, &is);
    time::amount(select::rules(&settings.defaults, [own]).price)
}

/// `cooldown`, `uses`, `left`, `status`, `total`, `price`, the first and `status` and `price`
/// optionally followed by `_<world>`.
fn answer(core: &Core, player: Option<Uuid>, params: &str) -> Option<String> {
    let (name, world) = params.split_once('_').unwrap_or((params, ""));
    if name == "total" && world.is_empty() {
        return Some(lock(&core.records).total().to_string());
    }
    if name == "price" && !world.is_empty() {
        return Some(price(core, world));
    }
    let player = player?;
    let settings = core.settings();
    let cooldown = || {
        let scope = scope(core, settings.cooldown.per_world, player, world)?;
        let pause = lock(&core.pauses).left(player.to_u128(), now());
        Some(usage(core, player, &scope).cooldown_left(now()).max(pause))
    };
    let limit = || {
        let scope = scope(core, settings.limit.per_world, player, world)?;
        Some(usage(core, player, &scope))
    };
    match name {
        "uses" if world.is_empty() => Some(lock(&core.records).uses(player.to_u128()).to_string()),
        // Without a world: the one the player is in.
        "price" => Some(price(core, &scope(core, true, player, "")?)),
        "cooldown" => Some(match cooldown()? {
            0 => "ready".to_owned(),
            left => time::duration(left),
        }),
        "left" => Some(
            limit()?
                .left(settings.limit(), now())
                .map_or_else(|| "unlimited".to_owned(), |left| left.to_string()),
        ),
        "status" => Some(
            match (cooldown()?, limit()?.limited(settings.limit(), now())) {
                (_, Some(Limited::ForEver)) => "used up",
                (_, Some(Limited::For(_))) => "limit",
                (1.., None) => "cooldown",
                (0, None) => "ready",
            }
            .to_owned(),
        ),
        _ => None,
    }
}

pub fn register(core: &Arc<Core>) -> Result<()> {
    let core = Arc::clone(core);
    let registered = services::register_placeholders(
        "soulrtp",
        ServicePriority::Normal,
        move |player, params| answer(&core, player, params),
    );
    match registered {
        Err(e) if e.code() != ErrorCode::NotFound => Err(e),
        _ => Ok(()),
    }
}
