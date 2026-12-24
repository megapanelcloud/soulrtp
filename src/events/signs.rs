//! Teleport signs: created by those who may, used with a right click. The command is kept on
//! the sign itself, so a look-alike sign does nothing.

use soulshale_plugin::abi::events::interact;
use soulshale_plugin::event::{InteractEvent, SignChangeEvent};
use soulshale_plugin::{
    BlockPos, BlockState, Concurrent, Ctx, DataHolder, Event, Load, Owner, Result, SignSide, Text,
    WorldHandle, event, scheduler,
};

use crate::SoulRtp;
use crate::core::Core;
use crate::game::plan::{Wish, has};
use crate::game::request::{self, Request};
use crate::logic::sign::{self, SignCommand};
use crate::messages::tell;

/// The key of the command in the sign's data.
const DATA: &str = "command";
/// The main hand.
const MAIN_HAND: u32 = 0;

fn wish(command: SignCommand) -> Wish {
    let mut wish = Wish::default();
    match command {
        SignCommand::Here => {}
        SignCommand::World { world, biomes } => {
            wish.world = Some(world);
            wish.biomes = biomes;
        }
        SignCommand::Biomes(biomes) => wish.biomes = biomes,
        SignCommand::Location(name) => wish.location = Some(name),
    }
    wish
}

/// Writes the title in colour. The event takes plain words only, so it is done right after.
fn style(
    core: &Core,
    world: WorldHandle,
    pos: BlockPos,
    front: bool,
    lines: [&str; 3],
) -> Result<()> {
    let settings = core.settings();
    let title = Text::json(format!(
        "{{\"text\":{},\"color\":{},\"bold\":true}}",
        sign::json_string(&settings.signs.title),
        sign::json_string(&settings.signs.color),
    ));
    let [a, b, c] = lines.map(Text::plain);
    let side = SignSide {
        lines: [title, a, b, c],
        ..SignSide::default()
    };
    scheduler::run_on(Owner::World(world), 1, move |ctx| {
        ctx.world(world)
            .block_entity_at(pos)
            .set_sign_side(front, &side)
    })?;
    Ok(())
}

fn change(core: &Core, ctx: &Ctx<'_>, e: &mut SignChangeEvent<'_>) -> Result<()> {
    let settings = core.settings();
    let lines = e.lines();
    let mut lines = lines.into_iter();
    let first = lines.next().unwrap_or_default().trim();
    let wanted = settings.signs.title.trim();
    if !settings.signs.enabled
        || !(first.eq_ignore_ascii_case(wanted) || first.eq_ignore_ascii_case("[RTP]"))
    {
        return Ok(());
    }
    let player = e.player();
    if !has(player, "soulrtp.sign") {
        tell(core, Some(player), "error.no-sign-permission", &[]);
        return Ok(());
    }
    let rest: Vec<&str> = lines.chain(std::iter::repeat("")).take(3).collect();
    let text = rest.join(" ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if sign::parse(&text).is_none() {
        tell(core, Some(player), "sign.unknown", &[&text]);
        return Ok(());
    }
    ctx.world(e.world())
        .block_entity_at(e.pos())
        .put_data(DATA, text.clone())?;
    let mut kept = rest.into_iter();
    let shown = [(); 3].map(|()| kept.next().unwrap_or_default());
    style(core, e.world(), e.pos(), e.front(), shown)?;
    let command = format!("/rtp {text}");
    tell(core, Some(player), "sign.created", &[command.trim()]);
    Ok(())
}

fn click(core: &std::sync::Arc<Core>, ctx: &Ctx<'_>, e: &mut InteractEvent<'_>) -> Result<()> {
    if e.action() != interact::USE_ON_BLOCK || !core.settings().signs.enabled {
        return Ok(());
    }
    if !BlockState(e.state()).kind()?.name()?.ends_with("_sign") {
        return Ok(());
    }
    let sign = ctx.world(e.world()).block_entity_at(e.pos());
    let Some(text) = sign.get_data::<String>(DATA)? else {
        return Ok(());
    };
    // Neither the editor nor an item in the hand acts on a teleport sign.
    e.cancel();
    if e.hand() != MAIN_HAND {
        return Ok(());
    }
    let player = e.player();
    if !has(player, "soulrtp.use") {
        tell(core, Some(player), "error.no-use-permission", &[]);
        return Ok(());
    }
    match sign::parse(&text) {
        Some(command) => request::start(core, ctx, Request::own(player, wish(command))),
        None => Ok(()),
    }
}

pub fn register(load: &mut Load<SoulRtp, Concurrent>) -> Result<()> {
    load.on::<event::SignChange>()
        .ignore_cancelled()
        .handle(|this, ctx, e| change(&this.core, ctx, e))?;
    load.on::<event::PlayerInteract>()
        .ignore_cancelled()
        .handle(|this, ctx, e| click(&this.core, ctx, e))?;
    Ok(())
}
