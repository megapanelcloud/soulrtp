//! `/rtp player <player> [world] [options and flags]`: send someone else.

use soulshale_plugin::{ArgType, Ctx, Invocation, Player, Result, Sender, SuggestRequest, Uuid};

use super::{Node, argument, literal, matching, online_names, player_of};
use crate::SoulRtp;
use crate::game::plan::{Wish, has};
use crate::game::request::{self, Request};
use crate::game::worlds;
use crate::logic::options::{self, FLAG_NAMES, Options};
use crate::messages::tell;

pub fn add(root: Node) -> Node {
    root.then(
        literal("player", "player").then(
            argument("player", ArgType::Word)
                .suggests(|_, _, request| online_names(request))
                .executes(send)
                .then(
                    argument("world", ArgType::Word)
                        .suggests(world_names)
                        .executes(send)
                        .then(
                            argument("options", ArgType::GreedyString)
                                .suggests(option_names)
                                .executes(send),
                        ),
                ),
        ),
    )
}

fn may_override(sender: Uuid) -> bool {
    has(sender, "soulrtp.player.override")
}

fn send(this: &SoulRtp, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let sender = player_of(inv);
    let name = inv.string("player").unwrap_or_default();
    let Ok(target) = Player::find(name) else {
        tell(&this.core, sender, "error.not-online", &[name]);
        return Ok(0);
    };
    let words = inv.string("options").unwrap_or_default().split_whitespace();
    let options: Options = match options::parse(words) {
        Ok(options) => options,
        Err(problem) => {
            tell(&this.core, sender, "error.options", &[&problem]);
            return Ok(0);
        }
    };
    if options.overrides() && sender.is_some_and(|p| !may_override(p)) {
        tell(&this.core, sender, "error.no-override-permission", &[]);
        return Ok(0);
    }
    let wish = Wish {
        world: inv.string("world").map(str::to_owned),
        custom: options.custom,
        ..Wish::default()
    };
    let request = Request {
        player: target.uuid(),
        sender: (sender.map(Uuid::to_u128) != Some(target.uuid().to_u128())).then_some(sender),
        wish,
        flags: options.flags,
        set_respawn: false,
    };
    request::submit(&this.core, request, 0)?;
    let shown = target.name()?;
    tell(&this.core, sender, "teleport.sending", &[&shown]);
    Ok(1)
}

fn world_names(this: &SoulRtp, _: &Ctx<'_>, request: &SuggestRequest<'_>) -> Result<Vec<String>> {
    let names = worlds::all(&this.core)?.into_iter().map(|w| w.name);
    Ok(matching(names, request))
}

fn option_names(_: &SoulRtp, _: &Ctx<'_>, request: &SuggestRequest<'_>) -> Result<Vec<String>> {
    if matches!(request.sender(), Sender::Player(player) if !may_override(player)) {
        return Ok(Vec::new());
    }
    let typed = request.remaining();
    let cut = typed.rfind(' ').map_or(0, |i| i + 1);
    let (before, last) = typed.split_at_checked(cut).unwrap_or(("", typed));
    let used = before.to_ascii_lowercase();
    Ok(
        ["rad=", "minrad=", "center=", "shape=circle", "shape=square"]
            .into_iter()
            .chain(FLAG_NAMES)
            .filter(|choice| {
                let key = choice.split('=').next().unwrap_or(choice);
                !used.contains(&key.to_ascii_lowercase())
                    && choice
                        .to_ascii_lowercase()
                        .starts_with(&last.to_ascii_lowercase())
            })
            .map(|choice| format!("{before}{choice}"))
            .collect(),
    )
}
