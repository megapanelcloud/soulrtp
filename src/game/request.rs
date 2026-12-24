//! A teleport is asked for: checks everything, then starts the warmup and the search.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use soulshale_plugin::services::Economy;
use soulshale_plugin::{Ctx, Owner, Result, Uuid, scheduler};

use super::arrive::money;
use super::plan::{self, Refusal, Target, Wish, has, refuse};
use super::search;
use super::session::{self, Plan, Session};
use crate::core::{Core, lock, now};
use crate::logic::options::Flags;
use crate::logic::records::{EVERYWHERE, Limited, Usage};
use crate::logic::time;
use crate::messages::tell;

static TICKET: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
pub struct Request {
    pub player: Uuid,
    /// Who asked, when that is not the player: `Some(None)` is the console.
    pub sender: Option<Option<Uuid>>,
    pub wish: Wish,
    pub flags: Flags,
    pub set_respawn: bool,
}

impl Request {
    /// A player's own teleport.
    pub fn own(player: Uuid, mut wish: Wish) -> Request {
        wish.own = true;
        Request {
            player,
            sender: None,
            wish,
            flags: Flags::default(),
            set_respawn: false,
        }
    }

    /// One the server makes, after a death or the first join: at once and free.
    pub fn automatic(player: Uuid, world: Option<String>) -> Request {
        Request {
            player,
            sender: None,
            wish: Wish {
                world,
                ..Wish::default()
            },
            flags: Flags {
                no_delay: true,
                no_cooldown: true,
                ignore_cooldown: true,
                no_limit: true,
                ignore_limit: true,
                ignore_money: true,
                ignore_hunger: true,
            },
            set_respawn: false,
        }
    }
}

/// Starts a request on the player's own owner, from any context.
pub fn submit(core: &Arc<Core>, request: Request, delay: u64) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(request.player), delay, move |ctx| {
        start(&core, ctx, request)
    })?;
    Ok(())
}

fn answer(core: &Core, request: &Request, (key, args): Refusal) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match request.sender {
        Some(sender) => tell(core, sender, key, &args),
        None => tell(core, Some(request.player), key, &args),
    }
}

/// Refuses a player who still has to wait, as the cooldown or the pause says.
pub fn waiting(core: &Core, player: Uuid, world: &str) -> std::result::Result<(), Refusal> {
    let settings = core.settings();
    let scope = |per_world| if per_world { world } else { EVERYWHERE };
    let usage = |scope| -> Usage { lock(&core.records).get(player.to_u128(), scope) };
    let time = now();
    if !has(player, "soulrtp.bypass.cooldown") {
        let pause = lock(&core.pauses).left(player.to_u128(), time);
        let left = usage(scope(settings.cooldown.per_world))
            .cooldown_left(time)
            .max(pause);
        if left > 0 {
            return Err(refuse("error.cooldown", &[&time::duration(left)]));
        }
    }
    Ok(())
}

fn limited(core: &Core, player: Uuid, world: &str) -> std::result::Result<(), Refusal> {
    let settings = core.settings();
    if settings.limit.uses == 0 || has(player, "soulrtp.bypass.limit") {
        return Ok(());
    }
    let scope = if settings.limit.per_world {
        world
    } else {
        EVERYWHERE
    };
    let usage = lock(&core.records).get(player.to_u128(), scope);
    match usage.limited(settings.limit(), now()) {
        None => Ok(()),
        Some(Limited::ForEver) => Err(refuse("error.limit-used-up", &[])),
        Some(Limited::For(left)) => Err(refuse("error.limit", &[&time::duration(left)])),
    }
}

/// What the player pays; a refusal when they cannot.
fn price(core: &Core, ctx: &Ctx<'_>, request: &Request, target: &Target) -> Result<(f64, i64)> {
    let player = request.player;
    let free = request.flags.ignore_money || has(player, "soulrtp.bypass.economy");
    let price = if free { 0.0 } else { target.rules.price };
    let fed = request.flags.ignore_hunger || has(player, "soulrtp.bypass.hunger");
    let hunger = if fed {
        0
    } else {
        core.settings()
            .teleport
            .hunger
            .min(ctx.player(player).food()?.max(20))
    };
    Ok((price, hunger))
}

fn affordable(
    ctx: &Ctx<'_>,
    player: Uuid,
    (cost, hunger): (f64, i64),
) -> Result<std::result::Result<(), Refusal>> {
    if ctx.player(player).food()? < hunger {
        return Ok(Err(refuse("error.hungry", &[])));
    }
    if cost <= 0.0 {
        return Ok(Ok(()));
    }
    Ok(match Economy::balance(player, "") {
        Ok(balance) if balance >= cost => Ok(()),
        Ok(_) => Err(refuse("error.money", &[&money(cost)])),
        Err(e) => {
            soulshale_plugin::warn!("a teleport has a price but no economy answers: {e}");
            Err(refuse("error.no-economy", &[]))
        }
    })
}

/// Everything about waiting times and costs that stands against a request.
fn checks(
    core: &Core,
    ctx: &Ctx<'_>,
    request: &Request,
    target: &Target,
) -> Result<std::result::Result<(f64, i64), Refusal>> {
    let (player, world) = (request.player, target.world.name.as_str());
    if !request.flags.ignore_cooldown
        && let Err(refusal) = waiting(core, player, world)
    {
        return Ok(Err(refusal));
    }
    if !request.flags.ignore_limit
        && let Err(refusal) = limited(core, player, world)
    {
        return Ok(Err(refusal));
    }
    let costs = price(core, ctx, request, target)?;
    Ok(affordable(ctx, player, costs)?.map(|()| costs))
}

fn agreed(core: &Core, request: &Request, target: &Target, (price, hunger): (f64, i64)) -> Plan {
    let settings = core.settings();
    let (player, flags) = (request.player, request.flags);
    let scope = |per_world| {
        if per_world {
            target.world.name.clone()
        } else {
            EVERYWHERE.to_owned()
        }
    };
    let cooling = !flags.no_cooldown && !has(player, "soulrtp.bypass.cooldown");
    let counted =
        !flags.no_limit && settings.limit.uses > 0 && !has(player, "soulrtp.bypass.limit");
    Plan {
        sender: request.sender,
        dimension: target.world.dimension.clone(),
        price,
        hunger,
        cooldown_scope: scope(settings.cooldown.per_world),
        cooldown: if cooling { target.rules.cooldown } else { 0 },
        limit_scope: scope(settings.limit.per_world),
        counted: counted.then_some(settings.limit.window_seconds),
        set_respawn: request.set_respawn,
        biomes: request.wish.biomes.join(", "),
    }
}

/// Runs on the player's owner.
pub fn start(core: &Arc<Core>, ctx: &Ctx<'_>, request: Request) -> Result<()> {
    let player = request.player;
    let settings = core.settings();
    if settings.unreadable {
        answer(core, &request, refuse("error.disabled", &[]));
        return Ok(());
    }
    if lock(&core.sessions).contains_key(&player.to_u128()) {
        answer(core, &request, refuse("error.already", &[]));
        return Ok(());
    }
    let current = ctx.entity(player).location()?.world;
    let target = match plan::target(core, player, current, &request.wish)? {
        Ok(target) => target,
        Err(refusal) => {
            answer(core, &request, refusal);
            return Ok(());
        }
    };
    let costs = match checks(core, ctx, &request, &target)? {
        Ok(costs) => costs,
        Err(refusal) => {
            answer(core, &request, refusal);
            return Ok(());
        }
    };
    let task = match plan::task(core, ctx, &target)? {
        Ok(task) => task,
        Err(refusal) => {
            answer(core, &request, refusal);
            return Ok(());
        }
    };
    let skip = request.flags.no_delay || has(player, "soulrtp.bypass.delay");
    let warmup = if skip {
        0
    } else {
        settings.teleport.warmup * 20
    };
    let ticket = TICKET.fetch_add(1, Ordering::Relaxed);
    {
        let mut sessions = lock(&core.sessions);
        let plan = agreed(core, &request, &target, costs);
        let mut session = Session::new(ticket, plan, warmup);
        session.keep = (task.keep && task.biomes.is_empty()).then(|| task.key.clone());
        sessions.insert(player.to_u128(), session);
        session::count(core, &sessions);
    }
    // Titles and the action bar count down; without both, chat says to wait.
    let effects = &settings.effects;
    if warmup > 0 && !effects.titles && !effects.action_bar {
        let seconds = settings.teleport.warmup.to_string();
        tell(core, Some(player), "teleport.warmup", &[&seconds]);
    }
    if task.keep {
        lock(&core.prepared).want(&task.key);
    }
    search::submit(core, task, player, ticket);
    session::watch(Arc::clone(core), player, ticket, 0)
}
