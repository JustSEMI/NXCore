# NXCore

English | [Bahasa Indonesia](README.id.md)

Core dependency for the NX plugin suite (`NXSkills`, `NXQuests`, `NXTrade`) on Pumpkin `0.3.0+`, by **JustSEMI**.

- Version: `v0.1.0` (build `2`) | License: MIT | Target: `wasm32-wasip3`
- Permissions: `nxcore:use` (allow), `nxcore:admin` (OP level 2)

## Commands

Aliases: `/nx`, `/nxcore`

- `/nx` or `/nx help`: show commands and active NX shortcuts
- `/nx modules` or `/nx list`: list loaded NX plugins
- `/nx version` or `/nx ver`: show version and author
- `/nx reload`: reload `NXCore` and connected NX modules (OP or console)

## Config

Generated at `plugins/data/nxcore/config.toml`. Defaults to `lang = "en"` (set `"id"` for Indonesian), with `prefix` and `join_welcome`.

## Install

```sh
cargo build --release
```

Place `nxcore.wasm` in `<server>/plugins/` alongside `nxskills.wasm`, `nxquests.wasm`, or `nxtrade.wasm`, then restart Pumpkin.

## Contributing

Contributions, bug reports, and forks are welcome. Open an issue or pull request if you want to improve or extend this plugin.
