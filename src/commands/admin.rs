//! `/rtp help`, `info`, `reload` and `resetlimit`.

use soulshale_plugin::{
    ArgType, ClickEvent, Component, Ctx, Invocation, OfflinePlayer, Player, Result, Uuid, World,
};

use super::{Node, argument, literal, online_names, player_of};
use crate::SoulRtp;
use crate::core::{Core, lock};
use crate::game::{arrive, plan, refill, worlds};
use crate::logic::area::Search;
use crate::logic::region::Shape;
use crate::logic::time;
use crate::messages::{Colors, detail, plain, tell, text};
use crate::storage;

pub fn add(root: Node) -> Node {
    root.then(literal("help", "use").executes(help))
        .then(
            literal("info", "info").executes(info).then(
                argument("world", ArgType::Word)
                    .suggests(|this: &SoulRtp, _, request| {
                        let names = worlds::all(&this.core)?.into_iter().map(|w| w.name);
                        Ok(super::matching(names, request))
                    })
                    .executes(info),
            ),
        )
        .then(literal("reload", "reload").executes(reload))
        .then(
            literal("resetlimit", "resetlimit").then(
                argument("player", ArgType::Word)
                    .suggests(|_, _, request| online_names(request))
                    .executes(reset)
                    .then(argument("world", ArgType::Word).executes(reset)),
            ),
        )
}

/// The commands the help lists: the permission each needs, the command and its arguments.
const HELP: [(&str, &str, &str, &str); 9] = [
    ("rtp", "use", "/rtp", ""),
    ("world", "world", "/rtp world", "<world> [biomes]"),
    ("menu", "world", "/rtp menu", ""),
    ("biome", "biome", "/rtp biome", "<biomes>"),
    ("location", "location", "/rtp location", "<name>"),
    ("player", "player", "/rtp player", "<player> [world]"),
    ("info", "info", "/rtp info", "[world]"),
    (
        "resetlimit",
        "resetlimit",
        "/rtp resetlimit",
        "<player> [world]",
    ),
    ("reload", "reload", "/rtp reload", ""),
];

fn help(this: &SoulRtp, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let sender = player_of(inv);
    let colors = Colors::of(&this.core.settings().style);
    tell(
        &this.core,
        sender,
        "help.header",
        &[env!("CARGO_PKG_VERSION")],
    );
    for (key, permission, command, arguments) in HELP {
        let key = format!("help.{key}");
        let usage = format!("{command} {arguments}");
        let usage = usage.trim_end();
        let Some(player) = sender else {
            let words = plain(&this.core, None, &key, &[]);
            soulshale_plugin::info!("  {usage}: {words}");
            continue;
        };
        if !plan::has(player, &format!("soulrtp.{permission}")) {
            continue;
        }
        // A click types the command, ready for its first argument.
        let typed = if arguments.is_empty() {
            command.to_owned()
        } else {
            format!("{command} ")
        };
        let line = Component::text(format!("  {usage}"))
            .color(colors.primary)
            .append(Component::text("  "))
            .append(text(&key, &[], colors.text, colors.value))
            .click(ClickEvent::SuggestCommand(typed));
        Player::new(player).send(line)?;
    }
    Ok(1)
}

fn info(this: &SoulRtp, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let sender = player_of(inv);
    let typed = inv.string("world");
    let here = inv.world();
    let known = worlds::all(&this.core)?;
    let world = match typed {
        Some(typed) => known.iter().find(|w| w.is(typed)),
        None => known
            .iter()
            .find(|w| here.is_some_and(|h| World(h) == w.world)),
    }
    .or_else(|| typed.is_none().then(|| known.first()).flatten());
    let Some(world) = world else {
        tell(
            &this.core,
            sender,
            "error.no-world",
            &[typed.unwrap_or_default()],
        );
        return Ok(0);
    };
    describe(&this.core, ctx, sender, world)?;
    Ok(1)
}

/// The settings that count in a world, and what the search is doing.
fn describe(core: &Core, ctx: &Ctx<'_>, to: Option<Uuid>, world: &worlds::Known) -> Result<()> {
    let settings = core.settings();
    let rules = plan::rules(&settings, None, world, None);
    let border = ctx.world(world.world.0).border()?;
    let region = rules.region(border.center_x, border.center_z, border.diameter);
    let filter = &settings.world_filter;
    let on = crate::logic::select::enabled(filter.whitelist, &filter.worlds, &|n| world.is(n));
    let state = if on { "info.on" } else { "info.off" };
    tell(core, to, state, &[&world.name]);
    if region.shape == Shape::Rectangle {
        let b = region.bounds;
        let [x1, x2, z1, z2] = [b.min_x, b.max_x, b.min_z, b.max_z].map(|v| v.to_string());
        detail(core, to, "info.rectangle", &[&x1, &z1, &x2, &z2]);
    } else {
        let [x, z, near, far] = [
            region.center_x,
            region.center_z,
            region.min_radius,
            region.max_radius,
        ]
        .map(|v| v.to_string());
        detail(
            core,
            to,
            "info.ring",
            &[region.shape.name(), &x, &z, &near, &far],
        );
    }
    let cave = match rules.search {
        Search::Auto => world.nether,
        Search::Surface => false,
        Search::Cave => true,
    };
    let how = if cave { "info.cave" } else { "info.surface" };
    let [low, high] = [rules.min_y, rules.max_y].map(|v| v.to_string());
    detail(core, to, how, &[&low, &high]);
    if !rules.biomes.is_empty() {
        detail(core, to, "info.biomes", &[&rules.biomes.join(", ")]);
    }
    if rules.price > 0.0 {
        detail(core, to, "menu.price", &[&arrive::money(rules.price)]);
    } else {
        detail(core, to, "menu.free", &[]);
    }
    if rules.cooldown > 0 {
        detail(
            core,
            to,
            "menu.cooldown",
            &[&time::duration(rules.cooldown)],
        );
    }
    let ready: usize = {
        let prepared = lock(&core.prepared);
        let key = crate::logic::prepared::Key {
            world: world.name.clone(),
            region,
            min_y: rules.min_y,
            max_y: rules.max_y,
            cave,
        };
        prepared.count(&key)
    };
    let (running, waiting) = {
        let slots = lock(&core.slots);
        (slots.running(), slots.waiting())
    };
    let [ready, running, waiting] = [ready, running, waiting].map(|v| v.to_string());
    detail(core, to, "info.search", &[&ready, &running, &waiting]);
    Ok(())
}

fn reload(this: &SoulRtp, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let sender = player_of(inv);
    match storage::read_config() {
        Ok(settings) => {
            this.core.set_settings(settings);
            refill::want_all(&this.core, 1)?;
            tell(&this.core, sender, "admin.reloaded", &[]);
            Ok(1)
        }
        Err(problem) => {
            soulshale_plugin::error!("config.toml was not reloaded: {problem}");
            let short = problem.lines().collect::<Vec<_>>().join(" ");
            tell(&this.core, sender, "error.config", &[&short]);
            Ok(0)
        }
    }
}

/// An online player, else one the server has data of.
fn find_player(name: &str) -> Result<Option<Uuid>> {
    if let Ok(online) = Player::find(name) {
        return Ok(Some(online.uuid()));
    }
    Ok(OfflinePlayer::all()?
        .into_iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(name))
        .map(|(player, _)| player.uuid))
}

fn reset(this: &SoulRtp, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let sender = player_of(inv);
    let name = inv.string("player").unwrap_or_default();
    let Some(player) = find_player(name)? else {
        tell(&this.core, sender, "error.unknown-player", &[name]);
        return Ok(0);
    };
    let scope = match inv.string("world") {
        Some(_) if !this.core.settings().limit.per_world => {
            tell(&this.core, sender, "error.limit-global", &[]);
            return Ok(0);
        }
        Some(typed) => match worlds::find(&this.core, typed)? {
            Some(world) => Some(world.name),
            None => {
                tell(&this.core, sender, "error.no-world", &[typed]);
                return Ok(0);
            }
        },
        None => None,
    };
    let found = lock(&this.core.records).reset_limit(player.to_u128(), scope.as_deref());
    Core::save(&this.core);
    let key = if found {
        "admin.limit-reset"
    } else {
        "admin.nothing-to-reset"
    };
    tell(&this.core, sender, key, &[name]);
    Ok(1)
}
