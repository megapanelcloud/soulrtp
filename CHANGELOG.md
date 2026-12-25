# Changelog

## 0.2.1

For this update, restart the server instead of reloading the plugin: a reload still turns off
the old version, which leaves open world menus behind.

- Reloading or turning off the plugin closes open world menus. Before, a menu stayed open with
  nothing guarding it, so its icons could be taken as real items.
- The Linux package also runs with glibc 2.28.

## 0.2.0

Changed, please check when updating:

- New configurations only open the default overworld, Nether and End. An existing
  `config.toml` is not touched: if yours still has `whitelist = false` under `[world-filter]`,
  players can teleport into every loaded world. To get the new default, set
  `whitelist = true` and
  `worlds = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"]`, and add the
  further worlds you want to open.
- Every option of `/rtp player`, also the flags such as `nodelay` or `ignoremoney`, needs
  `soulrtp.player.override`.
- After a teleport that was called off or did not happen, a player waits a few seconds
  (`cooldown.after-failure`, 10 by default).

Fixed:

- Moving and damage also call a teleport off while the place is still searched after the
  countdown.
- Places are only prepared for regions `/rtp` was used for. A place found for a teleport that was
  called off is kept for the next one.
- Open payments are paid back when the server stops or the plugin is unloaded, and at once when
  the player leaves or dies before arriving. The food is taken on arrival.
- `first-join.set-respawn` puts the player's UUID into the console command, not the name.
- `rtp-on-death` no longer teleports a player who returns from the End.

## 0.1.0

- First release: random teleport with a world menu, safe places in the overworld, the Nether
  and the End, warmup, cooldown, usage limit, price, signs, first-join teleport and placeholders.
