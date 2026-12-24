//! `/rtp` and its aliases: the command tree and the permissions.

mod admin;
mod player;
mod teleport;

use soulshale_plugin::{
    ArgType, Command, Concurrent, Invocation, Load, PermissionDefault, Player, Result, Sender,
    SuggestRequest, Uuid,
};

use crate::SoulRtp;
use crate::config::Settings;

pub type Node = Command<SoulRtp, Concurrent>;

/// The names of the command. None of them is one of SoulBasics'.
const NAMES: [&str; 5] = ["rtp", "wild", "randomtp", "wildtp", "betterrtp"];

const PERMISSIONS: [(&str, PermissionDefault); 17] = [
    ("use", PermissionDefault::True),
    ("world", PermissionDefault::True),
    ("world.*", PermissionDefault::True),
    ("biome", PermissionDefault::Op),
    ("location", PermissionDefault::True),
    ("location.*", PermissionDefault::Op),
    ("player", PermissionDefault::Op),
    ("player.override", PermissionDefault::Op),
    ("info", PermissionDefault::Op),
    ("reload", PermissionDefault::Op),
    ("resetlimit", PermissionDefault::Op),
    ("sign", PermissionDefault::Op),
    ("bypass.cooldown", PermissionDefault::Op),
    ("bypass.limit", PermissionDefault::Op),
    ("bypass.delay", PermissionDefault::Op),
    ("bypass.economy", PermissionDefault::Op),
    ("bypass.hunger", PermissionDefault::Op),
];

pub fn register(load: &mut Load<SoulRtp, Concurrent>, settings: &Settings) -> Result<()> {
    for (node, default) in PERMISSIONS {
        load.permission(&format!("soulrtp.{node}"), default)?;
    }
    // The nodes of configured groups and locations, so permission plugins know them.
    for group in settings.groups.keys() {
        load.permission(&format!("soulrtp.group.{group}"), PermissionDefault::False)?;
    }
    for name in settings.locations.keys() {
        load.permission(
            &format!("soulrtp.location.{name}"),
            PermissionDefault::False,
        )?;
    }
    for name in NAMES {
        load.command(tree(name))?;
    }
    Ok(())
}

fn tree(name: &str) -> Node {
    let root = Command::literal(name)
        .requires("soulrtp.use")
        .executes(teleport::plain);
    player::add(admin::add(teleport::add(root)))
}

pub fn literal(name: &str, permission: &str) -> Node {
    Command::literal(name).requires(&format!("soulrtp.{permission}"))
}

pub fn argument(name: &str, kind: ArgType) -> Node {
    Command::argument(name, kind)
}

/// The player who ran the command; `None` for the console and command blocks.
pub fn player_of(inv: &Invocation<'_>) -> Option<Uuid> {
    match inv.sender() {
        Sender::Player(player) | Sender::Entity(player) => Some(player),
        _ => None,
    }
}

/// The entries that begin with what was typed.
pub fn matching(
    all: impl IntoIterator<Item = String>,
    request: &SuggestRequest<'_>,
) -> Vec<String> {
    let typed = request.remaining().to_ascii_lowercase();
    all.into_iter()
        .filter(|entry| entry.to_ascii_lowercase().starts_with(&typed))
        .take(100)
        .collect()
}

pub fn online_names(request: &SuggestRequest<'_>) -> Result<Vec<String>> {
    let names = Player::online()?.into_iter().filter_map(|p| p.name().ok());
    Ok(matching(names, request))
}
