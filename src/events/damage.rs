//! Damage calls off a teleport that waits, and there is none right after arriving.

use soulshale_plugin::{Concurrent, Event, Load, Result, event};
use std::sync::atomic::Ordering;

use crate::SoulRtp;
use crate::game::session;

pub fn register(load: &mut Load<SoulRtp, Concurrent>) -> Result<()> {
    load.on::<event::EntityDamage>()
        .ignore_cancelled()
        .handle(|this, _, e| {
            let core = &this.core;
            if core.is_shielded(e.entity()) {
                e.cancel();
            } else if core.still.load(Ordering::Relaxed) > 0
                && core.settings().teleport.cancel_on_damage
            {
                session::call_off(core, e.entity(), "error.hurt");
            }
            Ok(())
        })?;
    Ok(())
}
