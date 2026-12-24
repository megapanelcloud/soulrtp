# Agent guide for this plugin

This repository is a plugin for [Soulshale](https://github.com/hthoene/soulshale), a Minecraft
Java server. Before you change anything, read the guide
[Building plugins with an AI agent](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md).
It explains owners and threads, where to look up events and functions, and the rules below
with examples.

## This plugin

- Kind: native (Rust), a rebuild of [BetterRTP](https://github.com/RonanPlugins/BetterRTP) (MIT)
- Oldest Soulshale release supported: `v0.1.0-beta.38+mc26.4.1` (the SDK is pinned to it in
  `Cargo.toml`)
- Build: `cargo build --release`; `scripts/package.sh` writes the `.soul` package
- Test: `cargo test` for the logic; on a local server with
  [soulshale-bots](https://github.com/hthoene/soulshale-bots): players in overworld, Nether and
  End, many `/rtp` at once, `/soulshale lag` before and after
- Licences: after every change of `Cargo.lock` or `rust-toolchain.toml` run
  `scripts/third-party-licenses.py` (Python 3) and commit `THIRD_PARTY_LICENSES`;
  `scripts/package.sh` packs it.

## Layout

| Where | What |
|---|---|
| `src/lib.rs` | Start and registration, nothing else |
| `src/config.rs` | Typed settings with defaults and `config-version` |
| `src/logic/` | Rules without SDK calls, unit-tested; knows none of the other parts |
| `src/game/` | The teleport: searching places, warmup, paying, arriving |
| `src/commands/`, `src/events/`, `src/menus/` | `/rtp`, signs, joins and the world menu |
| `src/messages.rs`, `src/feedback.rs` | Texts, titles, sounds and particles |
| `src/storage.rs` | The only module that reads and writes files |
| `src/placeholders.rs` | The placeholder API |

A new feature gets a file of its own.

## Code rules

- Everything in the repository is in English: code, names, comments, logs, docs, commit messages.
  Translations in `lang/` are the only exception, and English is always one of them.
- Rust edition 2024; `rust-toolchain.toml` and the SDK tag follow the supported Soulshale release.
- At most 400 lines per file and 80 per function, tests not counted.
- Before handing over: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`.
- No `unwrap`, `expect` or `panic` outside tests. Return errors and log them so that they can be
  understood.
- Never block the server: files, databases and the internet belong in the background. Hold no lock
  of your own across a call into the server.
- No dupes: take items or money first, check that it worked, then give.
- Unit tests for all logic, and a run on a test server with bots and two worlds.
- Dependencies only when really needed, with a fitting licence, a fixed version and `Cargo.lock` in
  the repository.
- Never: credentials in the code, dead code, copied blocks.

## Rules of this plugin

- **The search must not cause lag.** Chunks are only asked for with `World::request_chunk`; the
  number of attempts and of searches running at once is limited.
- **Never an unsafe place.** No liquids, leaves or listed blocks; under the roof in the Nether;
  never over the void. When in doubt, search on.
- **Money and limits only for a teleport that happened.** A refused or failed teleport refunds.

## Rules of the platform

- **Look it up, don't guess.** Check every API in the SDK source or `cargo doc --open`; do not
  assume a Paper API exists.
- **No main thread.** Callbacks run on the owner of their subject with a context valid only
  during the call. Never block in a callback; files go to `scheduler::run_async`, and back to the
  game with `scheduler::run_on`.
- **No panics on input.** Check lengths and ranges of everything from players, commands, configs
  and files.
- **Texts in the player's language.** `lang/<locale>.json` and `Component::translatable`.
- **Least rights.** Permission nodes with safe defaults; register only `soulrtp.*` nodes.
- **Compatibility.** SemVer for the plugin, a changelog entry per release; keep the SDK pinned to
  the oldest supported Soulshale release. Keep the commands, permissions, placeholders and config
  keys.
- **Keep the docs true.** README and `docs/CONFIGURATION.md`: commands, permissions, config keys,
  placeholders, supported Soulshale versions.

## Before a release

Run the checklist in
[Before publishing](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md#10-before-publishing).
To list the plugin on [soulshale.org/plugins](https://soulshale.org/plugins): public GitHub
repository, topic `soulshale-plugin`, a short description.
