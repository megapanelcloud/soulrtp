//! Places found ahead of time, one at a time and only while players are online and nobody
//! waits.

use std::sync::Arc;

use soulshale_plugin::{Ctx, Owner, Player, Result, scheduler};

use super::plan::{self, Target};
use super::search;
use super::worlds;
use crate::core::{Core, lock};
use crate::logic::select;

const FIRST: u64 = 100;
const PERIOD: u64 = 40;

pub fn start(core: &Arc<Core>) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::every(Owner::Global, FIRST, PERIOD, move |_| fill(&core))?;
    Ok(())
}

/// Lines up the default region of every enabled world, so the first teleport is quick too. Each
/// world is asked in a task of its own: only its owner can always read its border.
pub fn want_all(core: &Arc<Core>, delay: u64) -> Result<()> {
    let settings = core.settings();
    if settings.unreadable {
        return Ok(());
    }
    let filter = &settings.world_filter;
    for world in worlds::all(core)? {
        if !select::enabled(filter.whitelist, &filter.worlds, &|name| world.is(name)) {
            continue;
        }
        let core = Arc::clone(core);
        let owner = Owner::World(world.world.0);
        scheduler::run_on(owner, delay, move |ctx| line_up(&core, ctx, world.clone()))?;
    }
    Ok(())
}

fn line_up(core: &Core, ctx: &Ctx<'_>, world: worlds::Known) -> Result<()> {
    let settings = core.settings();
    let rules = plan::rules(&settings, None, &world, None);
    let target = Target {
        world,
        rules,
        special: false,
    };
    if let Ok(task) = plan::task(core, ctx, &target)?
        && task.biomes.is_empty()
    {
        lock(&core.prepared).want(&task.key);
    }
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
