//! Places found ahead of time, one at a time and only while players are online and nobody
//! waits. Only regions `/rtp` was used for are filled.

use std::sync::Arc;

use soulshale_plugin::{Owner, Player, Result, scheduler};

use super::search;
use super::worlds;
use crate::core::{Core, lock};

const FIRST: u64 = 100;
const PERIOD: u64 = 40;

pub fn start(core: &Arc<Core>) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::every(Owner::Global, FIRST, PERIOD, move |_| fill(&core))?;
    Ok(())
}

fn fill(core: &Arc<Core>) -> Result<()> {
    let settings = core.settings();
    let limit = settings.search.prepared;
    if limit == 0 || settings.unreadable || Player::online()?.is_empty() {
        return Ok(());
    }
    let Some(key) = lock(&core.prepared).short(limit) else {
        return Ok(());
    };
    let world = worlds::all(core)?.into_iter().find(|w| w.name == key.world);
    let Some(world) = world else {
        lock(&core.prepared).give_up(&key);
        return Ok(());
    };
    // The region was worked out when it was asked for; only its blocks are looked at now.
    search::ahead(
        core,
        search::Task {
            world,
            key,
            biomes: Vec::new(),
            attempts: settings.search.attempts,
            keep: true,
        },
    );
    Ok(())
}
