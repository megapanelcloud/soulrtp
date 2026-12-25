//! The world selection: a framed chest with a page of seven worlds, what each costs and when
//! the player may go.

use std::collections::HashMap;
use std::sync::Arc;

use soulshale_plugin::abi::events::menu_flag;
use soulshale_plugin::{
    Component, Concurrent, Ctx, Decoration, ItemMeta, ItemStack, Load, LockedSlots, Menu, Owner,
    Result, TextColor, Uuid, event, scheduler,
};

use crate::SoulRtp;
use crate::core::{Core, lock};
use crate::game::plan::{self, Wish, has};
use crate::game::request::{self, Request};
use crate::game::{arrive, worlds};
use crate::logic::region::Shape;
use crate::logic::{names, select, time};
use crate::messages::{Colors, plain, text};

const TYPE: &str = "minecraft:generic_9x3";
const BUTTONS: LockedSlots = LockedSlots::top(27);
const PER_PAGE: usize = 7;
const FIRST_SLOT: u32 = 10;
const BACK: u32 = 18;
const INFO: u32 = 4;
const CLOSE: u32 = 22;
const NEXT: u32 = 26;

#[derive(Clone, Debug)]
enum Button {
    World(String),
    Page(usize),
    Close,
}

/// The menu a player has open.
#[derive(Debug, Default)]
pub struct Opened {
    buttons: HashMap<u32, Button>,
}

struct Line {
    words: String,
    color: TextColor,
}

/// An item with a name and lore in the player's language; neither is italic.
fn item(kind: &str, name: Line, lore: Vec<Line>) -> Result<ItemStack> {
    let component = |line: Line| {
        Component::text(line.words)
            .color(line.color)
            .decoration(Decoration::Italic, false)
    };
    let meta = ItemMeta::new()
        .name(component(name))
        .lore(lore.into_iter().map(component));
    ItemStack::of(kind, 1)?.with(&meta)
}

struct Words<'a> {
    core: &'a Core,
    player: Uuid,
    colors: Colors,
}

impl Words<'_> {
    fn line(&self, key: &str, args: &[&str], color: TextColor) -> Line {
        Line {
            words: plain(self.core, Some(self.player), key, args),
            color,
        }
    }
}

fn icon(core: &Core, world: &worlds::Known) -> String {
    let settings = core.settings();
    let own = select::of_world(&settings.menu.icons, &|name| world.is(name));
    own.cloned().unwrap_or_else(|| {
        let kind = match world.dimension.as_str() {
            _ if world.nether => "minecraft:netherrack",
            "minecraft:the_end" => "minecraft:end_stone",
            _ => "minecraft:grass_block",
        };
        kind.to_owned()
    })
}

/// The three default worlds by their usual names in the player's language.
fn title_of(words: &Words<'_>, world: &worlds::Known) -> String {
    let key = match world.name.as_str() {
        "world" => "menu.overworld",
        "world_nether" => "menu.nether",
        "world_the_end" => "menu.end",
        name => return names::pretty(name),
    };
    plain(words.core, Some(words.player), key, &[])
}

/// A world's button: where it leads, what it costs, and whether the player may go.
fn world_item(words: &Words<'_>, world: &worlds::Known) -> Result<ItemStack> {
    let Words {
        core,
        player,
        colors,
    } = *words;
    let settings = core.settings();
    let rules = plan::rules(&settings, Some(player), world, None);
    let name = Line {
        words: title_of(words, world),
        color: colors.primary,
    };
    let mut lore = Vec::new();
    if rules.shape != Shape::Rectangle {
        let [near, far] = [rules.min_radius, rules.max_radius].map(|v| v.to_string());
        lore.push(words.line("menu.distance", &[&near, &far], colors.text));
    }
    let free = rules.price <= 0.0 || has(player, "soulrtp.bypass.economy");
    lore.push(if free {
        words.line("menu.free", &[], colors.text)
    } else {
        words.line("menu.price", &[&arrive::money(rules.price)], colors.text)
    });
    if rules.cooldown > 0 && !has(player, "soulrtp.bypass.cooldown") {
        let cooldown = time::duration(rules.cooldown);
        lore.push(words.line("menu.cooldown", &[&cooldown], colors.text));
    }
    lore.push(Line {
        words: String::new(),
        color: colors.text,
    });
    let allowed =
        has(player, "soulrtp.world.*") || has(player, &format!("soulrtp.world.{}", world.name));
    lore.push(if !allowed {
        words.line("menu.locked", &[], colors.error)
    } else if let Err((_, args)) = request::waiting(core, player, &world.name) {
        let left = args.first().cloned().unwrap_or_default();
        words.line("menu.wait", &[&left], colors.error)
    } else {
        words.line("menu.click", &[], colors.value)
    });
    let kind = if allowed {
        icon(core, world)
    } else {
        "minecraft:gray_dye".to_owned()
    };
    item(&kind, name, lore).or_else(|_| {
        soulshale_plugin::warn!("menu.icons: {kind} is not an item");
        item(
            "minecraft:grass_block",
            words.line("menu.title", &[], colors.text),
            Vec::new(),
        )
    })
}

fn pane() -> Result<ItemStack> {
    let meta = ItemMeta::new().hide_tooltip();
    ItemStack::of("minecraft:gray_stained_glass_pane", 1)?.with(&meta)
}

fn button(words: &Words<'_>, kind: &str, key: &str) -> Result<ItemStack> {
    let name = words.line(key, &[], words.colors.primary);
    item(kind, name, Vec::new())
}

fn build(core: &Core, player: Uuid, page: usize) -> Result<(Menu, Opened)> {
    let settings = core.settings();
    let colors = Colors::of(&settings.style);
    let words = Words {
        core,
        player,
        colors,
    };
    let filter = &settings.world_filter;
    let listed: Vec<worlds::Known> = worlds::all(core)?
        .into_iter()
        .filter(|w| select::enabled(filter.whitelist, &filter.worlds, &|name| w.is(name)))
        .collect();
    let pages = listed.len().div_ceil(PER_PAGE).max(1);
    let page = page.min(pages - 1);
    let title = text("menu.title", &[], colors.primary, colors.value);
    let mut menu = Menu::chest(3, title.into());
    for slot in (0..10).chain(17..27) {
        menu = menu.set(slot, pane()?);
    }
    let mut opened = Opened::default();
    let info = words.line("menu.choose", &[], colors.primary);
    let hint = vec![words.line("menu.hint", &[], colors.text)];
    menu = menu.set(INFO, item("minecraft:compass", info, hint)?);
    if listed.is_empty() {
        let none = words.line("menu.no-worlds", &[], colors.error);
        menu = menu.set(13, item("minecraft:barrier", none, Vec::new())?);
    }
    // A short page is centred.
    let shown = listed.len().saturating_sub(page * PER_PAGE).min(PER_PAGE);
    let start = FIRST_SLOT + u32::try_from((PER_PAGE - shown) / 2).unwrap_or(0);
    let worlds = listed.iter().skip(page * PER_PAGE).take(PER_PAGE);
    for (slot, world) in (start..).zip(worlds) {
        menu = menu.set(slot, world_item(&words, world)?);
        opened
            .buttons
            .insert(slot, Button::World(world.name.clone()));
    }
    if page > 0 {
        menu = menu.set(BACK, button(&words, "minecraft:arrow", "menu.back")?);
        opened.buttons.insert(BACK, Button::Page(page - 1));
    }
    if page + 1 < pages {
        menu = menu.set(NEXT, button(&words, "minecraft:arrow", "menu.next")?);
        opened.buttons.insert(NEXT, Button::Page(page + 1));
    }
    menu = menu.set(CLOSE, button(&words, "minecraft:barrier", "menu.close")?);
    opened.buttons.insert(CLOSE, Button::Close);
    Ok((menu, opened))
}

/// Opens the menu in a task of the player: a command may not open one itself.
pub fn open(core: &Arc<Core>, player: Uuid, page: usize) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        let (menu, opened) = build(&core, player, page)?;
        // Opening closes a page already open, which forgets it: remember the new one after that.
        ctx.player(player).open(&menu)?;
        lock(&core.menus).insert(player.to_u128(), opened);
        Ok(())
    })?;
    Ok(())
}

fn press(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, pressed: Button) -> Result<()> {
    match pressed {
        Button::Page(page) => open(core, player, page),
        Button::Close => {
            lock(&core.menus).remove(&player.to_u128());
            ctx.player(player).close_menu()
        }
        Button::World(name) => {
            lock(&core.menus).remove(&player.to_u128());
            ctx.player(player).close_menu()?;
            let wish = Wish {
                world: Some(name),
                ..Wish::default()
            };
            request::start(core, ctx, Request::own(player, wish))
        }
    }
}

/// Closes every menu still open, before nothing guards them any more: their items would be free
/// to take.
pub fn close_all(core: &Core, ctx: &Ctx<'_>) {
    // No lock is held while the server is called.
    let viewers: Vec<u128> = lock(&core.menus).drain().map(|(id, _)| id).collect();
    for id in viewers {
        if let Err(e) = ctx.player(Uuid::from_u128(id)).close_menu() {
            soulshale_plugin::warn!("could not close a world menu: {e}");
        }
    }
}

pub fn register(load: &mut Load<SoulRtp, Concurrent>) -> Result<()> {
    load.on::<event::InventoryClick>().handle(|this, ctx, e| {
        let player = e.player();
        if e.flags() & menu_flag::PLUGIN == 0 || e.menu_type() != TYPE {
            return Ok(());
        }
        let pressed = {
            let menus = lock(&this.core.menus);
            let Some(menu) = menus.get(&player.to_u128()) else {
                return Ok(());
            };
            u32::try_from(e.slot())
                .ok()
                .and_then(|slot| menu.buttons.get(&slot).cloned())
        };
        BUTTONS.guard_click(e);
        match pressed {
            Some(pressed) => press(&this.core, ctx, player, pressed),
            None => Ok(()),
        }
    })?;
    load.on::<event::InventoryDrag>().handle(|this, _, e| {
        if lock(&this.core.menus).contains_key(&e.player().to_u128()) {
            BUTTONS.guard_drag(e);
        }
        Ok(())
    })?;
    // Turning a page and `close_all` close a menu from inside this plugin's own call.
    load.on::<event::InventoryClose>()
        .nested()
        .handle(|this, _, e| {
            lock(&this.core.menus).remove(&e.player().to_u128());
            Ok(())
        })?;
    Ok(())
}
