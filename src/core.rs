//! What every part of the plugin works with.
//!
//! No lock here is held while the server is called.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use soulshale_plugin::{BlockState, Uuid, scheduler};

use crate::config::Settings;
use crate::game::arrive::Journey;
use crate::game::search::Job;
use crate::game::session::Session;
use crate::logic::open::Open;
use crate::logic::pause::Pauses;
use crate::logic::prepared::Prepared;
use crate::logic::random::Random;
use crate::logic::records::Records;
use crate::logic::safety::Facts;
use crate::logic::slots::Slots;
use crate::menus::worlds::Opened;
use crate::storage;

#[derive(Default)]
pub struct Core {
    settings: Mutex<Arc<Settings>>,
    pub records: Mutex<Records>,
    /// A write of the records is already on its way.
    saving: AtomicBool,
    pub sessions: Mutex<HashMap<u128, Session>>,
    /// How many sessions want their player to stand still: lets the damage handler return early.
    pub still: AtomicUsize,
    /// Teleports that are paid for and asked for, and have not arrived yet.
    pub journeys: Mutex<Open<Journey>>,
    pub pauses: Mutex<Pauses>,
    /// Players whose respawn is the way back from the End.
    pub returning: Mutex<HashSet<u128>>,
    pub slots: Mutex<Slots<Job>>,
    pub prepared: Mutex<Prepared>,
    /// Until when a player takes no damage after arriving.
    pub shields: Mutex<HashMap<u128, Instant>>,
    pub shielded: AtomicUsize,
    pub locales: Mutex<HashMap<u128, String>>,
    pub menus: Mutex<HashMap<u128, Opened>>,
    pub blocks: Mutex<HashMap<BlockState, Facts>>,
    pub random: Mutex<Random>,
    /// World names by handle, for places that must not read worlds.
    pub world_names: Mutex<HashMap<(u32, u32), String>>,
    /// Every biome of the server, listed when it is first needed.
    pub biomes: OnceLock<Vec<String>>,
}

/// A lock that a panic elsewhere does not make unusable.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Unix seconds.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Core {
    pub fn new(settings: Settings, records: Records) -> Core {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() ^ u64::from(d.subsec_nanos()) << 32);
        Core {
            settings: Mutex::new(Arc::new(settings)),
            records: Mutex::new(records),
            random: Mutex::new(Random::new(seed)),
            ..Core::default()
        }
    }

    pub fn settings(&self) -> Arc<Settings> {
        Arc::clone(&lock(&self.settings))
    }

    /// Takes new settings; what was found or read under the old ones is dropped.
    pub fn set_settings(&self, settings: Settings) {
        *lock(&self.settings) = Arc::new(settings);
        lock(&self.prepared).clear();
        lock(&self.blocks).clear();
    }

    pub fn is_shielded(&self, player: Uuid) -> bool {
        if self.shielded.load(Ordering::Relaxed) == 0 {
            return false;
        }
        let mut shields = lock(&self.shields);
        let now = Instant::now();
        shields.retain(|_, until| *until > now);
        self.shielded.store(shields.len(), Ordering::Relaxed);
        shields.contains_key(&player.to_u128())
    }

    pub fn shield(&self, player: Uuid, until: Instant) {
        let mut shields = lock(&self.shields);
        shields.insert(player.to_u128(), until);
        self.shielded.store(shields.len(), Ordering::Relaxed);
    }

    /// Writes the records in the background; changes made meanwhile go with the same write.
    pub fn save(core: &Arc<Core>) {
        if core.saving.swap(true, Ordering::AcqRel) {
            return;
        }
        let writer = Arc::clone(core);
        let scheduled = scheduler::run_async(move || writer.write_now());
        if let Err(e) = scheduled {
            soulshale_plugin::warn!("the records are written at shutdown: {e}");
            core.saving.store(false, Ordering::Release);
        }
    }

    pub fn write_now(&self) {
        self.saving.store(false, Ordering::Release);
        let text = lock(&self.records).write();
        if let Err(e) = storage::write_records(&text) {
            soulshale_plugin::error!("cooldowns and limits are not saved: {e}");
        }
    }
}
