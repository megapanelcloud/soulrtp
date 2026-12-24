//! Taking the fee, teleporting, and what follows an arrival. Nothing is paid for a teleport
//! that did not happen.

use std::sync::Arc;
use std::time::{Duration, Instant};

use soulshale_plugin::services::Economy;
use soulshale_plugin::{
    Ctx, Key, Location, Owner, Player, Result, Uuid, Vec3, World, run_console, scheduler,
};

use super::session::{self, Plan, Spot};
use crate::config::potion;
use crate::core::{Core, lock, now};
use crate::feedback;
use crate::logic::records::Use;
use crate::logic::{names, time};
use crate::messages::tell;

/// How long a teleport is waited for, in ticks. Another plugin may have cancelled it.
const ARRIVAL: u64 = 100;

/// A price as the economy writes it.
pub fn money(amount: f64) -> String {
    Economy::format("", amount).unwrap_or_else(|_| time::amount(amount))
}

/// Tells the player, and whoever asked for them.
fn both(core: &Core, player: Uuid, plan: &Plan, key: &str, args: &[&str]) {
    tell(core, Some(player), key, args);
    if let Some(sender) = plan.sender {
        tell(core, sender, key, args);
    }
}

pub fn report_failure(core: &Core, player: Uuid, plan: &Plan) {
    feedback::failed(core, player, &plan.biomes);
    if plan.biomes.is_empty() {
        both(core, player, plan, "error.no-place", &[]);
    } else {
        both(core, player, plan, "error.no-biome-found", &[&plan.biomes]);
    }
}

/// Takes the price; the reason when the teleport cannot be paid. The food is taken on arrival,
/// so it never has to be given back.
fn charge(ctx: &Ctx<'_>, player: Uuid, plan: &Plan) -> Result<Option<&'static str>> {
    if ctx.player(player).food()? < plan.hunger {
        return Ok(Some("error.hungry"));
    }
    if plan.price > 0.0 {
        match Economy::withdraw(player, "", plan.price) {
            Ok(outcome) if outcome.is_done() => {}
            Ok(_) => return Ok(Some("error.money-taken")),
            Err(e) => {
                soulshale_plugin::warn!("the price of a teleport could not be taken: {e}");
                return Ok(Some("error.no-economy"));
            }
        }
    }
    Ok(None)
}

fn refund(core: &Core, player: Uuid, plan: &Plan) {
    if plan.price <= 0.0 {
        return;
    }
    match Economy::deposit(player, "", plan.price) {
        Ok(outcome) if outcome.is_done() => {
            let price = money(plan.price);
            tell(core, Some(player), "teleport.refunded", &[&price]);
        }
        other => soulshale_plugin::error!(
            "{} was taken from {} for a teleport that did not happen and could not be paid \
             back: {other:?}",
            plan.price,
            names::uuid(player.to_u128())
        ),
    }
}

/// A teleport the server was asked for and has not done yet.
pub struct Journey {
    player: Uuid,
    plan: Plan,
    spot: Spot,
}

/// Runs on the player's owner once the warmup is over and a place is found.
pub fn depart(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    ticket: u64,
    plan: Plan,
    spot: Spot,
) -> Result<()> {
    let entity = ctx.entity(player);
    if entity.health()? <= 0.0 {
        session::abandon(core, player);
        return Ok(());
    }
    if let Some(reason) = charge(ctx, player, &plan)? {
        session::abandon(core, player);
        both(core, player, &plan, reason, &[&money(plan.price)]);
        return Ok(());
    }
    let journey = Journey { player, plan, spot };
    if let Err(e) = leave(ctx, &journey) {
        soulshale_plugin::warn!("a teleport failed: {e}");
        fail(core, &journey);
        return Ok(());
    }
    lock(&core.journeys).insert(player.to_u128(), ticket, journey);
    confirm(Arc::clone(core), player, ticket, ARRIVAL)
}

/// The teleport did not happen: pays the price back and says so.
fn fail(core: &Core, journey: &Journey) {
    let (player, plan) = (journey.player, &journey.plan);
    session::abandon(core, player);
    refund(core, player, plan);
    both(core, player, plan, "error.failed", &[]);
}

/// Whether the player stands at the place; `None` when they cannot be asked.
fn there(journey: &Journey) -> Option<bool> {
    let want = target(journey.spot);
    let now = Player::new(journey.player).position().ok()?;
    Some(
        World(now.world) == World(journey.spot.world.0)
            && (now.pos.x - want.x).abs() < 1.5
            && (now.pos.z - want.z).abs() < 1.5
            && (now.pos.y - want.y).abs() < 8.0,
    )
}

/// Closes a journey that is not watched to its end: booked when it arrived, else paid back.
fn settle(core: &Arc<Core>, journey: &Journey) {
    if there(journey) == Some(true) {
        book(core, journey);
    } else {
        refund(core, journey.player, &journey.plan);
    }
}

/// The player left or died: whatever was running for them ends here.
pub fn interrupt(core: &Arc<Core>, player: Uuid) {
    let journey = lock(&core.journeys).take_player(player.to_u128());
    match journey {
        Some(journey) if there(&journey) == Some(true) => {
            book(core, &journey);
            session::end(core, player);
        }
        Some(journey) => {
            session::abandon(core, player);
            refund(core, player, &journey.plan);
        }
        None => session::abandon(core, player),
    }
}

/// The server stops or the plugin is unloaded: no task runs any more, so every open teleport
/// is closed now.
pub fn settle_all(core: &Arc<Core>) {
    let journeys = lock(&core.journeys).drain();
    for journey in journeys {
        settle(core, &journey);
    }
}

#[expect(clippy::cast_precision_loss, reason = "within the world")]
fn target(spot: Spot) -> Vec3 {
    Vec3 {
        x: spot.x as f64 + 0.5,
        y: f64::from(spot.y),
        z: spot.z as f64 + 0.5,
    }
}

fn leave(ctx: &Ctx<'_>, journey: &Journey) -> Result<()> {
    let entity = ctx.entity(journey.player);
    let from = entity.location()?;
    if entity.vehicle()?.is_some() {
        entity.dismount()?;
    }
    Player::new(journey.player).move_to(&Location {
        world: journey.spot.world.0,
        pos: target(journey.spot),
        yaw: from.yaw,
        pitch: from.pitch,
    })
}

/// Waits until the player stands at the place; `move_to` only queues the teleport.
fn confirm(core: Arc<Core>, player: Uuid, ticket: u64, left: u64) -> Result<()> {
    scheduler::run_on(Owner::Global, 1, move |_| {
        // Taken out while the server is asked; gone when the player left or died meanwhile.
        let Some(journey) = lock(&core.journeys).take(player.to_u128(), ticket) else {
            return Ok(());
        };
        match there(&journey) {
            Some(true) => arrived(&core, &journey),
            Some(false) if left > 1 => {
                lock(&core.journeys).insert(player.to_u128(), ticket, journey);
                return confirm(core, player, ticket, left - 1);
            }
            _ => fail(&core, &journey),
        }
        Ok(())
    })?;
    Ok(())
}

/// Counts a teleport that happened: the cooldown and the usage limit.
fn book(core: &Arc<Core>, journey: &Journey) {
    let plan = &journey.plan;
    lock(&core.records).record(
        journey.player.to_u128(),
        &plan.cooldown_scope,
        &plan.limit_scope,
        Use {
            now: now(),
            cooldown: plan.cooldown,
            counted: plan.counted,
        },
    );
    Core::save(core);
}

/// What follows only a teleport that happened.
fn arrived(core: &Arc<Core>, journey: &Journey) {
    let (player, plan, spot) = (journey.player, &journey.plan, journey.spot);
    book(core, journey);
    let settings = core.settings();
    if settings.teleport.protection_seconds > 0 {
        let protection = Duration::from_secs(settings.teleport.protection_seconds);
        core.shield(player, Instant::now() + protection);
    }
    session::end(core, player);
    let place = [spot.x, i64::from(spot.y), spot.z];
    feedback::arrived(core, player, place);
    let [x, y, z] = place.map(|v| v.to_string());
    if plan.price > 0.0 {
        let price = money(plan.price);
        tell(
            core,
            Some(player),
            "teleport.done-paid",
            &[&x, &y, &z, &price],
        );
    } else {
        tell(core, Some(player), "teleport.done", &[&x, &y, &z]);
    }
    if let Some(sender) = plan.sender {
        let name = Player::new(player).name().unwrap_or_default();
        tell(core, sender, "teleport.other", &[&name, &x, &y, &z]);
    }
    after(core, journey);
}

/// Food, potions and the respawn point need the player's own owner.
fn after(core: &Arc<Core>, journey: &Journey) {
    let (player, spot) = (journey.player, journey.spot);
    let settings = core.settings();
    let dimension = journey.plan.dimension.clone();
    let (set_respawn, hunger) = (journey.plan.set_respawn, journey.plan.hunger);
    let done = scheduler::run_on(Owner::of_entity(player), 1, move |ctx| {
        if hunger > 0 {
            let food = ctx.player(player).food()?;
            ctx.player(player).set_food((food - hunger).max(0))?;
        }
        for effect in settings.effects.potions.iter().filter_map(|p| potion(p)) {
            let key = Key::of(&effect.effect)?;
            ctx.entity(player)
                .add_effect(key, effect.ticks, effect.amplifier, 0)?;
        }
        if set_respawn {
            let id = names::uuid(player.to_u128());
            // The command takes no UUID for its player, but `@s` of an entity run as one.
            run_console(&format!(
                "execute as {id} in {dimension} run minecraft:spawnpoint @s {} {} {}",
                spot.x, spot.y, spot.z
            ))?;
        }
        Ok(())
    });
    if let Err(e) = done {
        soulshale_plugin::warn!("what follows a teleport was not done: {e}");
    }
}
