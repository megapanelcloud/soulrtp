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
use crate::logic::time;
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

/// Takes the price and the food; the reason when it cannot.
fn charge(ctx: &Ctx<'_>, player: Uuid, plan: &Plan) -> Result<Option<&'static str>> {
    let food = ctx.player(player).food()?;
    if food < plan.hunger {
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
    if plan.hunger > 0 {
        ctx.player(player).set_food(food - plan.hunger)?;
    }
    Ok(None)
}

fn refund(core: &Core, player: Uuid, plan: &Plan) {
    if plan.price > 0.0 {
        match Economy::deposit(player, "", plan.price) {
            Ok(outcome) if outcome.is_done() => {
                tell(
                    core,
                    Some(player),
                    "teleport.refunded",
                    &[&money(plan.price)],
                );
            }
            other => soulshale_plugin::error!(
                "{} was taken from {player:?} for a teleport that failed and could not be \
                 paid back: {other:?}",
                plan.price
            ),
        }
    }
    let hunger = plan.hunger;
    if hunger > 0 {
        let restored = scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
            let food = ctx.player(player).food()?;
            ctx.player(player).set_food((food + hunger).min(20))
        });
        if let Err(e) = restored {
            soulshale_plugin::debug!("food not given back: {e}");
        }
    }
}

/// A teleport the server was asked for and has not done yet.
struct Journey {
    player: Uuid,
    plan: Plan,
    spot: Spot,
}

/// Runs on the player's owner once the warmup is over and a place is found.
pub fn depart(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, plan: Plan, spot: Spot) -> Result<()> {
    let entity = ctx.entity(player);
    if entity.health()? <= 0.0 {
        session::end(core, player);
        return Ok(());
    }
    if let Some(reason) = charge(ctx, player, &plan)? {
        session::end(core, player);
        both(core, player, &plan, reason, &[&money(plan.price)]);
        return Ok(());
    }
    let journey = Journey { player, plan, spot };
    if let Err(e) = leave(ctx, &journey) {
        soulshale_plugin::warn!("a teleport failed: {e}");
        session::end(core, player);
        refund(core, player, &journey.plan);
        both(core, player, &journey.plan, "error.failed", &[]);
        return Ok(());
    }
    confirm(Arc::clone(core), journey, ARRIVAL)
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
fn confirm(core: Arc<Core>, journey: Journey, left: u64) -> Result<()> {
    scheduler::run_on(Owner::Global, 1, move |_| {
        let want = target(journey.spot);
        let position = Player::new(journey.player).position();
        let there = position.as_ref().is_ok_and(|now| {
            World(now.world) == World(journey.spot.world.0)
                && (now.pos.x - want.x).abs() < 1.5
                && (now.pos.z - want.z).abs() < 1.5
                && (now.pos.y - want.y).abs() < 8.0
        });
        if there {
            arrived(&core, &journey);
        } else if position.is_ok() && left > 1 {
            return confirm(core, journey, left - 1);
        } else {
            session::end(&core, journey.player);
            refund(&core, journey.player, &journey.plan);
            both(&core, journey.player, &journey.plan, "error.failed", &[]);
        }
        Ok(())
    })?;
    Ok(())
}

/// What follows only a teleport that happened.
fn arrived(core: &Arc<Core>, journey: &Journey) {
    let (player, plan, spot) = (journey.player, &journey.plan, journey.spot);
    lock(&core.records).record(
        player.to_u128(),
        &plan.cooldown_scope,
        &plan.limit_scope,
        Use {
            now: now(),
            cooldown: plan.cooldown,
            counted: plan.counted,
        },
    );
    Core::save(core);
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

/// Potions and the respawn point need the player's own owner.
fn after(core: &Arc<Core>, journey: &Journey) {
    let (player, spot) = (journey.player, journey.spot);
    let settings = core.settings();
    let dimension = journey.plan.dimension.clone();
    let set_respawn = journey.plan.set_respawn;
    let done = scheduler::run_on(Owner::of_entity(player), 1, move |ctx| {
        for effect in settings.effects.potions.iter().filter_map(|p| potion(p)) {
            let key = Key::of(&effect.effect)?;
            ctx.entity(player)
                .add_effect(key, effect.ticks, effect.amplifier, 0)?;
        }
        if set_respawn {
            let name = Player::new(player).name()?;
            run_console(&format!(
                "execute in {dimension} run minecraft:spawnpoint {name} {} {} {}",
                spot.x, spot.y, spot.z
            ))?;
        }
        Ok(())
    });
    if let Err(e) = done {
        soulshale_plugin::warn!("what follows a teleport was not done: {e}");
    }
}
