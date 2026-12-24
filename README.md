<p align="center"><img src="docs/images/icon.png" alt="SoulRTP icon" width="128"></p>

# SoulRTP

Random teleport into the wilderness for [Soulshale](https://github.com/hthoene/soulshale)
servers: `/rtp` sends a player to a safe random place, in the overworld, the Nether or the End.

SoulRTP is a native rebuild of [BetterRTP](https://github.com/RonanPlugins/BetterRTP) by
**SuperRonanCraft** (MIT). It is not affiliated with or endorsed by its authors.

![The countdown and the arrival](docs/images/arrived.png)

> [!TIP]
> **Need a Minecraft server?** Host your Soulshale server at [MegaPanel](https://megapanel.cloud/): free Soulshale package, plugins, console and backups in one panel.

## Features

- **Safe places only.** Never water, lava, leaves or other listed blocks, never the Nether roof,
  never over the void of the End.
- **World menu** (`/rtp world`): what each world costs, how far it goes and when you may go again.
- **Clear feedback:** countdown, arrival title, sounds and particles; moving or damage calls the
  teleport off until the player is sent, also while the place is still searched.
- **Gentle on the server:** chunks are loaded in the background, the number of searches at once is
  limited, a called off teleport has a short pause, and places are prepared ahead of time for the
  regions in use.
- Per world: center, minimum and maximum distance, square, circle or rectangle, heights, world
  border, biomes, price and cooldown. Groups, named locations and world redirects.
- Cooldown, usage limit, price through the server's economy (refunded if a teleport does not
  happen), `[RTP]` signs, first-join and respawn teleport, placeholders.
- English and German.

| World menu | Countdown |
|---|---|
| ![World menu](docs/images/menu.png) | ![Countdown](docs/images/countdown.png) |

| Called off | Help |
|---|---|
| ![Called off](docs/images/cancelled.png) | ![Help](docs/images/help.png) |

<sub>Screenshots of the plugin on a test server, taken with
[minecraft-web-client](https://github.com/zardoy/minecraft-web-client), a rebuild of the Minecraft
client; the original client can look slightly different.</sub>

## Installation

Needs Soulshale `v0.1.0-beta.38+mc26.4.1` or newer.

1. Download `soulrtp-<version>.soul` from the release and check it with `SHA256SUMS`.
2. Put it into the server's `plugins/` folder and restart.
3. `plugins/soulrtp/config.toml` is written on the first start. Change it and run `/rtp reload`.

The package holds a library for x86_64 Linux. For other systems build it yourself (see below).

## Commands

Aliases of `/rtp`: `/wild`, `/randomtp`, `/wildtp`, `/betterrtp`.

| Command | What it does | Permission | Default |
|---|---|---|---|
| `/rtp` | Teleport to a random place in your world | `soulrtp.use` | everyone |
| `/rtp world` or `/rtp menu` | Choose a world from the menu | `soulrtp.world` | everyone |
| `/rtp world <world> [biomes]` | Teleport into another [open world](#worlds) | `soulrtp.world`, `soulrtp.world.<world>` | everyone |
| `/rtp biome <biomes>` | Land in one of these biomes | `soulrtp.biome` | op |
| `/rtp location <name>` | Land in a named region | `soulrtp.location` | everyone |
| `/rtp player <player> [world] [options]` | Send someone else | `soulrtp.player` | op |
| `/rtp info [world]` | The settings of a world | `soulrtp.info` | op |
| `/rtp resetlimit <player> [world]` | Reset the usage limit | `soulrtp.resetlimit` | op |
| `/rtp reload` | Read the configuration again | `soulrtp.reload` | op |
| `/rtp help` | Clickable list of the commands | `soulrtp.use` | everyone |

Options of `/rtp player` (each needs `soulrtp.player.override`): `rad=<blocks>`, `minrad=<blocks>`,
`center=<x>,<z>`, `shape=circle|square`, and the flags `nodelay`, `nocooldown`,
`ignorecooldown`, `nolimit`, `ignorelimit`, `ignoremoney`, `ignorehunger`.

Further permissions:

| Permission | Effect | Default |
|---|---|---|
| `soulrtp.world.*` | Every [open world](#worlds). Revoke it and grant `soulrtp.world.<world>` to restrict | everyone |
| `soulrtp.location.*` | Every location, when locations need permission | op |
| `soulrtp.sign` | Create `[RTP]` signs | op |
| `soulrtp.bypass.cooldown`, `.limit`, `.delay`, `.economy`, `.hunger` | Skip the rule | op |
| `soulrtp.group.<name>` | The rules of a configured group | nobody |

## Configuration

The defaults work out of the box: a square of 100 to 3000 blocks around 0, 0 (1000 to 3000 in the
End), five seconds of warmup, ten minutes of cooldown, no price.
All keys: [docs/CONFIGURATION.md](docs/CONFIGURATION.md).

### Worlds

Only the default overworld, Nether and End are open. To open a further world, add its name:

```toml
[world-filter]
whitelist = true
worlds = ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end", "farm"]
```

> [!WARNING]
> With `whitelist = false`, every loaded world that is not listed is open, and by default every
> player may use it: also creative, minigame or staff worlds. Configurations written by version
> 0.1.0 have this setting; an update does not change it.

### Money

The price is taken when the player is sent. If the teleport does not happen, because it fails,
the player leaves or dies, or the server stops, it is paid back. A hard crash of the server or a
killed process in the moment between payment and arrival can lose it.
At shutdown the refund needs the economy plugin to still run: SoulBasics is stopped after SoulRTP,
for another economy plugin that order is not set.

## Teleport signs

Write `[RTP]` on the first line of a sign. The lines below say what `/rtp` does: empty for the
player's own world, `world <world> [biomes]`, `biome <biomes>` or `location <name>`. Right click
to use it. Only signs created through the plugin teleport.

## Placeholders

With [soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders):

| Placeholder | Value | Example |
|---|---|---|
| `%soulrtp_status%` | `ready`, `cooldown`, `limit` or `used up` | `ready` |
| `%soulrtp_cooldown%` | Time left until the next teleport | `9 min 49 s` |
| `%soulrtp_left%` | Teleports left in the limit window | `unlimited` |
| `%soulrtp_uses%` | Teleports the player has made | `7` |
| `%soulrtp_total%` | Teleports of all players | `19` |
| `%soulrtp_price%` | Price in the player's world | `50` |

`status`, `cooldown`, `left` and `price` also take a world: `%soulrtp_price_world_nether%`.

## Working with other plugins

- **Economy:** any provider of Soulshale's economy interface, for example SoulBasics. A price
  without an economy refuses the teleport.
- **Protection:** places where Soulshale's protection interface denies the player entering them or
  breaking the ground are skipped (`respect-protection`). Plugins that do not offer that interface are not
  asked.
- **SoulBasics:** the command names do not overlap, and both teleport protections work side by
  side. `/back` does not return to where a random teleport started.

## Differences to BetterRTP

- New: the world menu for players.
- Not ported: the in-game settings menus and web editor, the logger, the `queue`, `test` and
  `developer` commands, hooks for single protection plugins, `/back` through Essentials, metrics
  and the update checker.
- Configuration is one `config.toml` with other key names; a BetterRTP configuration is not read.
- Prepared places are kept in memory, not in a database, and are checked again before use.
- A cooldown that is running keeps its length when the setting changes.

## Performance

Measured on a local test server with a flat overworld, 20 bot players, 13 of them teleporting at
the same moment into the overworld, the Nether and the End: the plugin used 0.3 to 2.1 ms per tick
averaged over ten seconds (`/soulshale lag`), and the server stayed at 19.9 TPS or more. The rest
of the tick time of those rounds went into generating and sending the new chunks.

## Building

```sh
cargo build --release
scripts/package.sh   # dist/soulrtp-<version>.soul and SHA256SUMS
```

Tests: `cargo test`.

## License

MIT, see [LICENSE](LICENSE) and [NOTICE](NOTICE). The licences of the libraries built into the
plugin are in [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES). The MegaPanel name and logo are not
covered by the MIT license.

---
Made by [MegaPanel](https://megapanel.cloud/) · Host your Soulshale server now at [megapanel.cloud](https://megapanel.cloud/)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
