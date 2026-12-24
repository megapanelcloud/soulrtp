//! Finds a safe place without ever loading a chunk on a world's tick: a chunk is asked for, and
//! its columns are looked at when it arrives. Only a few searches run at once.

use std::sync::Arc;

use soulshale_plugin::abi::blocks::heightmap;
use soulshale_plugin::abi::worlds::BiomeSearch;
use soulshale_plugin::abi::{Str, size_of};
use soulshale_plugin::services::{self, Action};
use soulshale_plugin::{BlockPos, Ctx, Owner, Result, Uuid, raw, scheduler};

use super::column::Reader;
use super::session::Spot;
use super::worlds::Known;
use crate::core::{Core, lock};
use crate::logic::prepared::Key;
use crate::logic::safety;

/// How far around a random point a wanted biome is looked for, and the sampling distance.
const BIOME_REACH: i32 = 384;
const BIOME_STEP: i32 = 64;
/// The bedrock ceiling of the Nether above the world's lowest block.
const NETHER_CEILING: i32 = 127;

/// What to look for.
#[derive(Clone, Debug)]
pub struct Task {
    pub world: Known,
    pub key: Key,
    /// Ids of the biomes wanted; empty takes all.
    pub biomes: Vec<String>,
    pub attempts: u32,
    /// The place may be kept for later: nothing about it is special to this request.
    pub keep: bool,
}

/// One search, for a player or ahead of time.
pub struct Job {
    task: Task,
    player: Option<(Uuid, u64)>,
    slot: Option<Slot>,
}

/// Held while a job runs. Dropping the job, also one that got lost, frees it.
struct Slot(Arc<Core>);

impl Drop for Slot {
    fn drop(&mut self) {
        let limit = self.0.settings().search.concurrent;
        let next = lock(&self.0.slots).leave(limit);
        if let Some(mut job) = next {
            job.slot = Some(Slot(Arc::clone(&self.0)));
            later(Arc::clone(&self.0), job);
        }
    }
}

/// Goes on with a job in a tick of its own.
fn later(core: Arc<Core>, job: Job) {
    let scheduled = scheduler::run_on(Owner::Global, 1, move |ctx| step(&core, ctx, job));
    if let Err(e) = scheduled {
        soulshale_plugin::debug!("a search was not continued: {e}");
    }
}

/// Starts a search for a player, or lines it up.
pub fn submit(core: &Arc<Core>, task: Task, player: Uuid, ticket: u64) {
    let job = Job {
        task,
        player: Some((player, ticket)),
        slot: None,
    };
    let limit = core.settings().search.concurrent;
    let ready = lock(&core.slots).enter(job, limit);
    match ready {
        Some(mut job) => {
            job.slot = Some(Slot(Arc::clone(core)));
            later(Arc::clone(core), job);
        }
        None => mark(core, player, ticket, |session| session.queued = true),
    }
}

/// Fills a place ahead of time, only when no other search runs.
pub fn ahead(core: &Arc<Core>, task: Task) {
    let limit = core.settings().search.concurrent;
    let free = {
        let mut slots = lock(&core.slots);
        slots.running() == 0 && slots.enter_idle(limit)
    };
    if free {
        let job = Job {
            task,
            player: None,
            slot: Some(Slot(Arc::clone(core))),
        };
        later(Arc::clone(core), job);
    }
}

fn mark(core: &Core, player: Uuid, ticket: u64, change: impl FnOnce(&mut super::session::Session)) {
    if let Some(session) = lock(&core.sessions).get_mut(&player.to_u128())
        && session.ticket == ticket
    {
        change(session);
    }
}

/// Whether anyone still waits for this job.
fn wanted(core: &Core, job: &Job) -> bool {
    job.player.is_none_or(|(player, ticket)| {
        lock(&core.sessions)
            .get(&player.to_u128())
            .is_some_and(|s| s.ticket == ticket)
    })
}

fn give_up(core: &Core, job: &Job) {
    match job.player {
        Some((player, ticket)) => mark(core, player, ticket, |session| session.failed = true),
        // Nothing to be found: do not try this region again until it is asked for.
        None => lock(&core.prepared).give_up(&job.task.key),
    }
}

/// One attempt: picks a column and asks for its chunk.
fn step(core: &Arc<Core>, ctx: &Ctx<'_>, mut job: Job) -> Result<()> {
    if !wanted(core, &job) {
        return Ok(());
    }
    if let Some((player, ticket)) = job.player {
        mark(core, player, ticket, |session| session.queued = false);
    }
    if job.task.attempts == 0 {
        give_up(core, &job);
        return Ok(());
    }
    job.task.attempts -= 1;
    let ahead = job.task.keep && job.player.is_some() && job.task.biomes.is_empty();
    let kept = if ahead {
        lock(&core.prepared).take(&job.task.key)
    } else {
        None
    };
    let column = match kept {
        Some(column) => Some(column),
        None => pick(core, ctx, &job.task),
    };
    let Some((x, z)) = column else {
        later(Arc::clone(core), job);
        return Ok(());
    };
    let (chunk_x, chunk_z) = (chunk(x), chunk(z));
    let world = job.task.world.world;
    let core = Arc::clone(core);
    world.request_chunk(chunk_x, chunk_z, true, move |ctx| {
        look(&core, ctx, job, (x, z))
    })
}

#[expect(clippy::cast_possible_truncation, reason = "within the world")]
fn chunk(block: i64) -> i32 {
    (block >> 4) as i32
}

/// A random column of the region; with wanted biomes, one near such a biome.
fn pick(core: &Core, ctx: &Ctx<'_>, task: &Task) -> Option<(i64, i64)> {
    let region = task.key.region;
    let column = region.pick(&mut lock(&core.random))?;
    if task.biomes.is_empty() {
        return Some(column);
    }
    let biomes = task.biomes.join(" ");
    let search = BiomeSearch {
        size: size_of::<BiomeSearch>(),
        from: BlockPos {
            x: i32::try_from(column.0).ok()?,
            y: 64,
            z: i32::try_from(column.1).ok()?,
        },
        biomes: Str::new(&biomes),
        radius: BIOME_REACH,
        horizontal_step: BIOME_STEP,
        vertical_step: BIOME_STEP,
    };
    match raw::worlds::locate_biome(ctx, task.world.world.0, &search) {
        Ok(hit) => {
            let found = (i64::from(hit.pos.x), i64::from(hit.pos.z));
            region.contains(found.0, found.1).then_some(found)
        }
        // A world without a generator has only the chunks themselves to ask.
        Err(e) if e.code() != soulshale_plugin::ErrorCode::NotFound => Some(column),
        Err(_) => None,
    }
}

/// The columns to look at in the chunk: the picked one, then others of the region, away from
/// the chunk's edge so their neighbours are loaded too.
fn columns(core: &Core, task: &Task, first: (i64, i64), count: u32) -> Vec<(i64, i64)> {
    let inner = |v: i64| (v & !15) + (v & 15).clamp(1, 14);
    let mut found = Vec::new();
    let start = (inner(first.0), inner(first.1));
    if task.key.region.contains(start.0, start.1) {
        found.push(start);
    }
    let mut random = lock(&core.random);
    for _ in 1..count {
        let column = (
            (first.0 & !15) + random.between(1, 14),
            (first.1 & !15) + random.between(1, 14),
        );
        if task.key.region.contains(column.0, column.1) && !found.contains(&column) {
            found.push(column);
        }
    }
    found
}

/// Runs on the owner of the chunk that was asked for.
fn look(core: &Arc<Core>, ctx: &Ctx<'_>, job: Job, first: (i64, i64)) -> Result<()> {
    let task = &job.task;
    // A chunk that was asked for is looked at even when nobody waits any more: a place in it
    // is kept for the next player.
    if !wanted(core, &job) && !(task.keep && task.biomes.is_empty()) {
        return Ok(());
    }
    let settings = core.settings();
    let world = ctx.world(task.world.world.0);
    let (chunk_x, chunk_z) = (chunk(first.0), chunk(first.1));
    if !world.is_chunk_loaded(chunk_x, chunk_z)? {
        later(Arc::clone(core), job);
        return Ok(());
    }
    let mut tops = [0_i32; 256];
    if !task.key.cave {
        raw::blocks::heights(
            ctx,
            task.world.world.0,
            chunk_x,
            chunk_z,
            heightmap::MOTION_BLOCKING,
            &mut tops,
        )?;
    }
    let player = job.player.map(|(player, _)| player);
    for (x, z) in columns(core, task, first, settings.search.columns_per_chunk) {
        let (Ok(bx), Ok(bz)) = (i32::try_from(x), i32::try_from(z)) else {
            continue;
        };
        let mut reader = Reader {
            core,
            world: ctx.world(task.world.world.0),
            blacklist: &settings.search.blacklist,
            x: bx,
            z: bz,
        };
        let feet = if task.key.cave {
            let roof = if task.world.nether {
                task.world.min_y + NETHER_CEILING
            } else {
                task.key.max_y.saturating_add(4)
            };
            let low = task.key.min_y.max(task.world.min_y + 1);
            safety::under_roof(&mut reader, low, task.key.max_y, roof)
        } else {
            let index = usize::try_from((bx & 15) + (bz & 15) * 16).unwrap_or(0);
            let top = tops.get(index).copied().unwrap_or(task.world.min_y) - 1;
            safety::on_surface(&mut reader, top, task.key.min_y, task.key.max_y)
        };
        let Some(y) = feet else {
            continue;
        };
        let spot = Spot {
            world: task.world.world,
            x,
            y,
            z,
        };
        // For a player who no longer waits, protection is asked when the place is used.
        let asks = settings.teleport.respect_protection && wanted(core, &job);
        if has_biome(ctx, task, spot)? && (!asks || free(player, spot)) {
            deliver(core, &job, spot);
            return Ok(());
        }
    }
    later(Arc::clone(core), job);
    Ok(())
}

fn block(spot: Spot, below: i32) -> Option<BlockPos> {
    Some(BlockPos {
        x: i32::try_from(spot.x).ok()?,
        y: spot.y - below,
        z: i32::try_from(spot.z).ok()?,
    })
}

fn has_biome(ctx: &Ctx<'_>, task: &Task, spot: Spot) -> Result<bool> {
    if task.biomes.is_empty() {
        return Ok(true);
    }
    let Some(pos) = block(spot, 0) else {
        return Ok(false);
    };
    let biome = ctx.world(spot.world.0).biome(pos)?.name()?;
    Ok(task.biomes.contains(&biome))
}

/// Whether protection plugins let the player be there and build there.
fn free(player: Option<Uuid>, spot: Spot) -> bool {
    let (Some(player), Some(feet), Some(ground)) = (player, block(spot, 0), block(spot, 1)) else {
        // Nobody to ask for yet; it is asked when the place is used.
        return player.is_none();
    };
    let may = |action, pos| {
        services::may(Some(player), action, spot.world, pos)
            .unwrap_or_else(|e| e.code() == soulshale_plugin::ErrorCode::NotFound)
    };
    may(Action::Enter, feet) && may(Action::Break, ground)
}

fn deliver(core: &Core, job: &Job, spot: Spot) {
    let mut taken = false;
    if let Some((player, ticket)) = job.player {
        mark(core, player, ticket, |session| {
            session.spot = Some(spot);
            taken = true;
        });
    }
    // Ahead of time, or the player no longer waits: keep it for the next one.
    if !taken && job.task.keep && job.task.biomes.is_empty() {
        let limit = core.settings().search.prepared;
        lock(&core.prepared).put(&job.task.key, (spot.x, spot.z), limit);
    }
}
