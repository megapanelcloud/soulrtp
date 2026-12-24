//! Titles, the action bar, sounds and particles of a teleport.

use soulshale_plugin::abi::players::sound_source;
use soulshale_plugin::{Component, Player, Text, TextColor, Uuid, Vec3};

use crate::core::Core;
use crate::messages::{Colors, plain, text};

struct Show {
    player: Player,
    at: Option<Vec3>,
}

fn show(player: Uuid) -> Show {
    let player = Player::new(player);
    let at = player.position().ok().map(|p| p.pos);
    Show { player, at }
}

impl Show {
    fn sound(&self, core: &Core, name: &str, pitch: f32) {
        if let Some(at) = self.at
            && core.settings().effects.sounds
            && !name.is_empty()
        {
            let _ = self
                .player
                .sound(name, sound_source::MASTER, at, 0.8, pitch);
        }
    }

    /// Particles in a ring around the player, `turn` moving it along.
    fn ring(&self, core: &Core, turn: u64, count: u32) {
        let settings = core.settings();
        let Some(at) = self.at.filter(|_| settings.effects.particles) else {
            return;
        };
        let still = Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        for step in 0..count {
            let angle = (f64::from(step) / f64::from(count) + (turn % 20) as f64 / 20.0)
                * std::f64::consts::TAU;
            let place = Vec3 {
                x: at.x + angle.cos() * 0.9,
                y: at.y + 0.2 + (turn % 8) as f64 * 0.2,
                z: at.z + angle.sin() * 0.9,
            };
            let _ = self
                .player
                .particles(&settings.effects.particle, place, still, 0.0, 1);
        }
    }

    fn action_bar(&self, core: &Core, message: Component) {
        if core.settings().effects.action_bar {
            let _ = self.player.action_bar(message);
        }
    }

    /// The action bar stands in for titles that are turned off; both at once would repeat it.
    fn instead_of_title(&self, core: &Core, message: Component) {
        if !core.settings().effects.titles {
            self.action_bar(core, message);
        }
    }

    fn title(&self, core: &Core, title: Component, subtitle: Component, stay: i32) {
        if core.settings().effects.titles {
            let _ = self
                .player
                .title(&Text::from(title), &Text::from(subtitle), 0, stay, 10);
        }
    }
}

/// A message with arguments as finished words. Not every client fills them in outside chat.
fn words(core: &Core, player: Uuid, key: &str, args: &[&str], color: TextColor) -> Component {
    Component::text(plain(core, Some(player), key, args)).color(color)
}

/// Once a second while the player stands still.
pub fn countdown(core: &Core, player: Uuid, seconds: u64) {
    let colors = Colors::of(&core.settings().style);
    let show = show(player);
    let left = seconds.to_string();
    let title = Component::text(left.clone()).color(colors.primary).bold();
    let subtitle = text("teleport.stand-still", &[], colors.text, colors.value);
    show.title(core, title, subtitle, 25);
    let bar = words(core, player, "teleport.countdown", &[&left], colors.text);
    show.instead_of_title(core, bar);
    let sound = core.settings().effects.countdown_sound.clone();
    // Higher towards the end.
    let pitch = 2.0 - 0.2 * f32::from(u8::try_from(seconds.min(5)).unwrap_or(5));
    show.sound(core, &sound, pitch);
}

/// While a place is searched; `step` counts the frames.
pub fn searching(core: &Core, player: Uuid, step: u64, waiting: bool, still: bool) {
    let colors = Colors::of(&core.settings().style);
    let show = show(player);
    let key = match (waiting, still) {
        (true, _) => "teleport.queued",
        (false, true) => "teleport.searching-still",
        (false, false) => "teleport.searching",
    };
    let dots = ["·  ", "·· ", "···"];
    let dot = dots
        .get(usize::try_from(step % 3).unwrap_or(0))
        .copied()
        .unwrap_or_default();
    let message = Component::text(format!("{dot} "))
        .color(colors.primary)
        .append(text(key, &[], colors.text, colors.value));
    show.action_bar(core, message);
}

pub fn turning(core: &Core, player: Uuid, turn: u64) {
    show(player).ring(core, turn, 3);
}

/// After arriving: the title, the coordinates, a sound and a burst of particles.
pub fn arrived(core: &Core, player: Uuid, at: [i64; 3]) {
    let colors = Colors::of(&core.settings().style);
    let show = show(player);
    let title = text("teleport.title", &[], colors.primary, colors.value);
    let [x, y, z] = at.map(|v| v.to_string());
    let coordinates = || {
        words(
            core,
            player,
            "teleport.coordinates",
            &[&x, &y, &z],
            colors.text,
        )
    };
    show.title(core, title, coordinates(), 50);
    show.instead_of_title(core, coordinates());
    let sound = core.settings().effects.arrival_sound.clone();
    show.sound(core, &sound, 1.0);
    show.ring(core, 0, 16);
}

/// The warmup was called off.
pub fn cancelled(core: &Core, player: Uuid, key: &str) {
    let colors = Colors::of(&core.settings().style);
    let show = show(player);
    let title = text("teleport.cancelled", &[], colors.error, colors.value);
    // The title says it is off; the line below only needs the reason.
    let reason = match key {
        "error.moved" => "teleport.moved",
        "error.hurt" => "teleport.hurt",
        other => other,
    };
    let subtitle = text(reason, &[], colors.text, colors.value);
    show.title(core, title, subtitle, 40);
    let sound = core.settings().effects.cancel_sound.clone();
    show.sound(core, &sound, 0.8);
}

pub fn failed(core: &Core, player: Uuid, biomes: &str) {
    let show = show(player);
    let sound = core.settings().effects.fail_sound.clone();
    show.sound(core, &sound, 1.0);
    let colors = Colors::of(&core.settings().style);
    let message = if biomes.is_empty() {
        words(core, player, "error.no-place", &[], colors.error)
    } else {
        words(
            core,
            player,
            "error.no-biome-found",
            &[biomes],
            colors.error,
        )
    };
    show.action_bar(core, message);
}
