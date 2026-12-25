//! SoulRTP: random teleport into the wilderness, rebuilt after BetterRTP.
//!
//! * [`logic`] holds the rules without server calls and [`config`] the settings;
//! * [`game`] is the teleport itself: searching, the warmup, arriving;
//! * [`commands`], [`events`], [`menus`] and [`placeholders`] connect it to the game.
//!
//! Chunks are only ever asked for, never loaded on a world's tick. No lock is held during a call
//! into the server.

mod commands;
mod config;
mod core;
mod events;
mod feedback;
mod game;
mod logic;
mod menus;
mod messages;
mod placeholders;
mod storage;

use std::sync::Arc;

use soulshale_plugin::{Concurrent, ConcurrentPlugin, Ctx, Load, Result};

use crate::config::Settings;
use crate::core::Core;

pub struct SoulRtp {
    core: Arc<Core>,
}

impl ConcurrentPlugin for SoulRtp {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        // Writes the default file on the first start. A file the server cannot parse must not
        // keep the plugin from loading, or `/rtp reload` could not read the fixed one.
        if let Err(e) = load.config(config::DEFAULTS) {
            soulshale_plugin::debug!("config: {e}");
        }
        let settings = storage::read_config().unwrap_or_else(|problem| {
            soulshale_plugin::error!(
                "config.toml is rejected, nobody is teleported until it is fixed and /rtp \
                 reload is run: {problem}"
            );
            Settings::disabled()
        });
        // Without the records the plugin does not start: they would be overwritten.
        let (records, damaged) = storage::read_records().map_err(soulshale_plugin::Error::msg)?;
        if let Some(first) = damaged.first() {
            soulshale_plugin::warn!(
                "{} damaged lines of players.txt were left out (the first is line {first}); a \
                 copy is kept beside it",
                damaged.len()
            );
        }
        commands::register(load, &settings)?;
        events::register(load)?;
        let core = Arc::new(Core::new(settings, records));
        placeholders::register(&core)?;
        Ok(SoulRtp { core })
    }

    fn enable(&self, _: &Ctx<'_>) -> Result<()> {
        game::refill::start(&self.core)
    }

    fn disable(&self, ctx: &Ctx<'_>) -> Result<()> {
        menus::worlds::close_all(&self.core, ctx);
        game::arrive::settle_all(&self.core);
        self.core.write_now();
        Ok(())
    }
}

soulshale_plugin::export_plugin!(concurrent SoulRtp);
