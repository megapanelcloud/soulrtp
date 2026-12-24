# Configuration

`plugins/soulrtp/config.toml` is written on the first start. `/rtp reload` reads it again. A file
with a mistake is refused as a whole: the message names the line, and the settings in use stay.
If the file is already broken when the server starts, nobody is teleported until it is fixed.

Groups and locations register permission nodes; new ones are known to permission plugins after a
restart.

## `[search]`

| Key | Default | Meaning |
|---|---|---|
| `attempts` | `16` | Chunks looked at for one request before it gives up |
| `columns-per-chunk` | `12` | Columns looked at in each of those chunks |
| `concurrent` | `4` | Searches running at once over all players |
| `prepared` | `3` | Places found ahead of time per region `/rtp` was used for, while players are online; `0` turns it off |
| `blacklist` | water, leaves, bedrock, kelp, barrier | Blocks nobody lands on or in; `*` at the start or end matches any ending or beginning |

Lava, fire, cactus, magma, powder snow and other harmful blocks are always excluded.

## `[teleport]`

| Key | Default | Meaning |
|---|---|---|
| `warmup` | `5` | Seconds to stand still, `0` teleports at once |
| `cancel-on-move` | `true` | Leaving the block calls it off, during the warmup and the search after it |
| `cancel-on-damage` | `true` | Damage calls it off, during the warmup and the search after it |
| `protection-seconds` | `5` | Seconds without damage after arriving |
| `hunger` | `0` | Food points a teleport costs |
| `respect-protection` | `true` | Skip places a protection plugin guards |

## `[cooldown]` and `[limit]`

| Key | Default | Meaning |
|---|---|---|
| `cooldown.per-world` | `false` | A cooldown of its own in every world. Its length is the area key `cooldown` |
| `limit.uses` | `0` | Teleports per window, `0` is no limit |
| `limit.window-seconds` | `86400` | Length of the window, `0` makes it a limit for life |
| `limit.per-world` | `false` | Counted per world |
| `cooldown.after-failure` | `10` | Seconds to wait after a teleport was called off or did not happen, `0` is no wait |

Cooldown and limit count only for a teleport that happened. The short wait of `after-failure`
keeps players from making the server generate chunks again and again;
`soulrtp.bypass.cooldown` skips it.

## `[effects]` and `[style]`

`titles`, `action-bar`, `sounds` and `particles` switch the feedback off one by one.
`countdown-sound`, `arrival-sound`, `cancel-sound`, `fail-sound` take sound ids, `particle` a
particle id without options. `potions` are effects after arriving, as `"effect:seconds:level"`.

`[style]` has the colors `primary`, `text`, `value` and `error`, as a color name or `"#rrggbb"`.
The texts are in `plugins/soulrtp/lang/`.

## `[first-join]`, `[signs]`, `[menu]`

| Key | Default | Meaning |
|---|---|---|
| `first-join.enabled` | `false` | Teleport new players when they first join |
| `first-join.world` | `"world"` | Into which world |
| `first-join.set-respawn` | `false` | Make that place their respawn point |
| `signs.enabled` | `true` | `[RTP]` signs |
| `signs.title` | `"[RTP]"` | The first line that makes a sign; `[RTP]` always works |
| `signs.color` | `"#8a5300"` | Color of that line |
| `menu.open-on-rtp` | `false` | A plain `/rtp` opens the menu |
| `menu.icons.<world>` | grass, netherrack, end stone | The item of a world |

## `[world-filter]`

| Key | Default | Meaning |
|---|---|---|
| `whitelist` | `true` | `true`: only the listed worlds are on; `false`: every world except the listed ones |
| `worlds` | the default overworld, Nether and End | World names or dimension keys |

**Careful:** with `whitelist = false`, players can teleport into every loaded world that is not
listed, also creative, minigame or staff worlds. Version 0.1.0 wrote this setting; an existing
file is not changed by an update. If the whole table is missing, the default above counts.

## Areas: `[defaults]` and `[worlds.<world>]`

`[defaults]` counts in every world; a `[worlds.<world>]` table overrides single keys. Worlds are
named as in Bukkit: `world`, `world_nether`, `world_the_end`, further worlds by their folder.

| Key | Default | Meaning |
|---|---|---|
| `shape` | `"square"` | `square`, `circle` or `rectangle` |
| `center-x`, `center-z` | `0` | Middle of a square or circle |
| `min-radius`, `max-radius` | `100`, `3000` | Nearest and farthest distance from the middle |
| `min-x`, `max-x`, `min-z`, `max-z` | | The rectangle, when `shape = "rectangle"` |
| `min-y`, `max-y` | `-64`, `320` | Heights a player may land at |
| `world-border` | `false` | Center on the world border and stop at its edge. The border always limits the region |
| `search` | `"auto"` | `surface`, `cave` (under a ceiling) or `auto` (cave in the Nether) |
| `biomes` | `[]` | Only these biomes; a word matches every biome that contains it |
| `price` | `0.0` | Needs an economy plugin |
| `cooldown` | `600` | Seconds |
| `rtp-on-death` | `false` | Teleport players of this world after they respawn |

## `[redirects]`

`creative = "world"` sends a teleport asked for in `creative` to `world`.

## `[groups.<name>]`

Other rules for players with `soulrtp.group.<name>`. The lowest `priority` wins. A group has area
tables per world, laid over the world's own:

```toml
[groups.vip]
priority = 0
[groups.vip.worlds.world]
max-radius = 10000
cooldown = 60
```

## `[locations.<name>]` and `[location-settings]`

Named regions for `/rtp location <name>`:

```toml
[locations.plains]
world = "world"
[locations.plains.area]
center-x = 5000
center-z = 5000
max-radius = 500
```

| Key | Default | Meaning |
|---|---|---|
| `location-settings.use-on-rtp` | `false` | A plain `/rtp` picks a location of the player's world |
| `location-settings.require-permission` | `false` | Each location needs `soulrtp.location.<name>` |
