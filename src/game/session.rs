//! One player's running teleport: the warmup, the wait for a place, and calling it off. All of
//! it runs on the player's owner.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use soulshale_plugin::{Ctx, Owner, Result, Uuid, World, scheduler};

use super::arrive;
use crate::core::{Core, lock};
use crate::feedback;
use crate::messages::tell;

/// The session is looked at this often, in ticks.
const STEP: u64 = 2;
/// A search that takes this long has been lost.
const PATIENCE: u64 = 20 * 120;

/// A place found for a player: the block the feet go into.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub world: World,
    pub x: i64,
    pub y: i32,
    pub z: i64,
}

/// What was agreed when the teleport was asked for.
#[derive(Clone, Debug)]
pub struct Plan {
    /// Who asked, when that is not the player.
    pub sender: Option<Option<Uuid>>,
    pub dimension: String,
    pub price: f64,
    pub hunger: i64,
    pub cooldown_scope: String,
    /// Seconds of cooldown that start on arrival.
    pub cooldown: u64,
    pub limit_scope: String,
    /// The limit's window when the teleport counts for it.
    pub counted: Option<u64>,
    pub set_respawn: bool,
    /// The biomes asked for, to say what was not found.
    pub biomes: String,
}

#[derive(Debug)]
pub struct Session {
    /// Tells this session apart from an earlier one of the player.
    pub ticket: u64,
    pub plan: Plan,
    pub spot: Option<Spot>,
    /// The search found nothing.
    pub failed: bool,
    /// Waiting for a free search slot.
    pub queued: bool,
    /// Ticks of warmup left.
    pub warmup: u64,
    /// The block the player stood on when the warmup began.
    pub stood: Option<[i64; 3]>,
    pub age: u64,
    /// The teleport is asked for; only its arrival ends the session.
    pub departing: bool,
}

impl Session {
    pub fn new(ticket: u64, plan: Plan, warmup: u64) -> Session {
        Session {
            ticket,
            plan,
            spot: None,
            failed: false,
            queued: false,
            warmup,
            stood: None,
            age: 0,
            departing: false,
        }
    }
}

/// Keeps the count of players in their warmup right.
pub fn count(core: &Core, sessions: &HashMap<u128, Session>) {
    let warming = sessions.values().filter(|s| s.warmup > 0).count();
    core.warming.store(warming, Ordering::Relaxed);
}

pub fn end(core: &Core, player: Uuid) -> Option<Session> {
    let mut sessions = lock(&core.sessions);
    let session = sessions.remove(&player.to_u128());
    count(core, &sessions);
    session
}

/// Calls off a warmup, telling why; `key` names the reason.
pub fn call_off(core: &Core, player: Uuid, key: &str) {
    let mut sessions = lock(&core.sessions);
    let warming = sessions
        .get(&player.to_u128())
        .is_some_and(|s| s.warmup > 0);
    if !warming {
        return;
    }
    sessions.remove(&player.to_u128());
    count(core, &sessions);
    drop(sessions);
    feedback::cancelled(core, player, key);
    // The title already says why.
    if !core.settings().effects.titles {
        tell(core, Some(player), key, &[]);
    }
}

pub fn watch(core: Arc<Core>, player: Uuid, ticket: u64, delay: u64) -> Result<()> {
    scheduler::run_on(Owner::of_entity(player), delay, move |ctx| {
        step(&core, ctx, player, ticket)
    })?;
    Ok(())
}

enum Next {
    /// Show the countdown of this many seconds.
    Count(u64),
    Turn(u64),
    Search(u64, bool),
    Wait,
    Fail,
    Depart(Box<Plan>, Spot),
}

fn block_of(ctx: &Ctx<'_>, player: Uuid) -> Result<[i64; 3]> {
    let at = ctx.entity(player).location()?.pos;
    #[expect(clippy::cast_possible_truncation, reason = "block positions")]
    let block = [at.x, at.y, at.z].map(|v| v.floor() as i64);
    Ok(block)
}

/// Moves the session on by one step; `None` when it is over or another one took its place.
fn advance(core: &Core, player: Uuid, ticket: u64, here: [i64; 3]) -> Option<Next> {
    let settings = core.settings();
    let mut sessions = lock(&core.sessions);
    let session = sessions.get_mut(&player.to_u128())?;
    if session.ticket != ticket || session.departing {
        return None;
    }
    let age = session.age;
    session.age += STEP;
    let next = if session.warmup > 0 {
        let moved = *session.stood.get_or_insert(here) != here;
        if moved && settings.teleport.cancel_on_move {
            drop(sessions);
            call_off(core, player, "error.moved");
            return None;
        }
        let left = session.warmup;
        session.warmup = left.saturating_sub(STEP);
        if left.is_multiple_of(20) {
            Next::Count(left / 20)
        } else {
            Next::Turn(left / STEP)
        }
    } else if let Some(spot) = session.spot {
        session.departing = true;
        Next::Depart(Box::new(session.plan.clone()), spot)
    } else if session.failed || age > PATIENCE {
        Next::Fail
    } else if age.is_multiple_of(8) {
        Next::Search(age / 8, session.queued)
    } else {
        Next::Wait
    };
    count(core, &sessions);
    Some(next)
}

fn step(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, ticket: u64) -> Result<()> {
    let here = block_of(ctx, player)?;
    let Some(next) = advance(core, player, ticket, here) else {
        return Ok(());
    };
    match next {
        Next::Count(seconds) => feedback::countdown(core, player, seconds),
        Next::Turn(turn) => feedback::turning(core, player, turn),
        Next::Search(frame, queued) => feedback::searching(core, player, frame, queued),
        Next::Wait => {}
        Next::Fail => {
            if let Some(session) = end(core, player) {
                arrive::report_failure(core, player, &session.plan);
            }
            return Ok(());
        }
        Next::Depart(plan, spot) => return arrive::depart(core, ctx, player, *plan, spot),
    }
    watch(Arc::clone(core), player, ticket, STEP)
}
