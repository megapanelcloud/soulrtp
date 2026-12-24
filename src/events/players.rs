//! Joining, leaving, dying and the client's language.

use soulshale_plugin::abi::events::respawn_reason;
use soulshale_plugin::{Concurrent, Load, OfflinePlayer, Priority, Result, Uuid, World, event};

use crate::SoulRtp;
use crate::core::{Core, lock};
use crate::game::arrive;
use crate::game::plan;
use crate::game::request::{self, Request};
use crate::game::worlds;

/// A moment for the client to load before it is sent on.
const AFTER_JOIN: u64 = 20;
const AFTER_RESPAWN: u64 = 5;

fn join(core: &std::sync::Arc<Core>, player: Uuid) -> Result<()> {
    let settings = core.settings();
    if !settings.first_join.enabled {
        return Ok(());
    }
    let seen = OfflinePlayer::of(player)
        .play_times()?
        .is_some_and(|t| t.played_before);
    if seen {
        return Ok(());
    }
    let mut request = Request::automatic(player, Some(settings.first_join.world.clone()));
    request.set_respawn = settings.first_join.set_respawn;
    request::submit(core, request, AFTER_JOIN)
}

fn respawn(
    core: &std::sync::Arc<Core>,
    player: Uuid,
    world: soulshale_plugin::WorldHandle,
) -> Result<()> {
    let settings = core.settings();
    let dies_somewhere = settings.defaults.rtp_on_death.is_some()
        || settings.worlds.values().any(|a| a.rtp_on_death.is_some())
        || !settings.groups.is_empty();
    if !dies_somewhere {
        return Ok(());
    }
    let Some(known) = worlds::all(core)?
        .into_iter()
        .find(|w| w.world == World(world))
    else {
        return Ok(());
    };
    if plan::rules(&settings, Some(player), &known, None).rtp_on_death {
        let request = Request::automatic(player, Some(known.name));
        request::submit(core, request, AFTER_RESPAWN)?;
    }
    Ok(())
}

fn language(core: &Core, player: Uuid, locale: &str) {
    lock(&core.locales).insert(player.to_u128(), locale.to_ascii_lowercase());
}

pub fn register(load: &mut Load<SoulRtp, Concurrent>) -> Result<()> {
    load.on::<event::PlayerJoin>()
        .handle(|this, _, e| join(&this.core, e.player()))?;
    load.on::<event::PlayerLeave>()
        .priority(Priority::MONITOR)
        .handle(|this, _, e| {
            let player = e.player().to_u128();
            arrive::interrupt(&this.core, e.player());
            lock(&this.core.shields).remove(&player);
            lock(&this.core.locales).remove(&player);
            lock(&this.core.menus).remove(&player);
            Ok(())
        })?;
    load.on::<event::PlayerDeath>().handle(|this, _, e| {
        arrive::interrupt(&this.core, e.player());
        Ok(())
    })?;
    // Coming back from the End is a respawn too, but nobody died.
    load.on::<event::PlayerRespawnLocation>()
        .handle(|this, _, e| {
            let mut returning = lock(&this.core.returning);
            let player = e.player().to_u128();
            if e.reason() == respawn_reason::END_PORTAL {
                returning.insert(player);
            } else {
                returning.remove(&player);
            }
            Ok(())
        })?;
    load.on::<event::PlayerRespawn>().handle(|this, _, e| {
        if lock(&this.core.returning).remove(&e.player().to_u128()) {
            return Ok(());
        }
        respawn(&this.core, e.player(), e.to().world)
    })?;
    load.on::<event::PlayerClientOptions>()
        .handle(|this, _, e| {
            language(&this.core, e.player(), e.locale());
            Ok(())
        })?;
    load.on::<event::PlayerLocaleChange>()
        .handle(|this, _, e| {
            language(&this.core, e.player(), e.locale());
            Ok(())
        })?;
    Ok(())
}
