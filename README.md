# NXCore

English | [Bahasa Indonesia](README.id.md)

Core dependency for the NX plugin suite on Pumpkin `0.3.1+`, by **JustSEMI**.

- License: MIT | Target: `wasm32-wasip3`
- Permissions: `nxcore:command` (allow), `nxcore:command.help` (allow), `nxcore:command.modules` (allow), `nxcore:command.vars` (allow), `nxcore:command.vars.parsefor` (OP level 2), `nxcore:command.reload` (OP level 2)

## Commands

Aliases: `/nxcore`, `/nx`

- `/nxcore` or `/nxcore help`: show commands and active NX shortcuts
- `/nxcore modules` or `/nxcore list`: list loaded NX plugins
- `/nxcore version` or `/nxcore ver`: show version and author
- `/nxcore vars list|info <namespace>|parse <text>`: inspect and test variables
- `/nxcore vars parsefor <player> <text>`: parse variables for a specific online player (OP or console)
- `/nxcore reload`: reload `NXCore` and connected NX modules (OP or console)

## Config

Generated at `plugins/data/nxcore/config.toml` (auto-migrates with `config_version`).

- `[general]`: `lang` (`"en"` or `"id"`), `prefix`, `join_welcome`
- `[vars]`: `enabled`, `refresh_ticks` (`10..200`), `timezone_offset_hours` (`-12..14`), `timezone_label`
- `[custom_vars]`: static key-value pairs exposed as `%nx_<key>%` across connected NX plugins

## Install

```sh
cargo build --release --target wasm32-wasip3
```

Place `nxcore.wasm` in `<server>/plugins/` alongside any NX suite plugins, then restart Pumpkin.

## Contributing

Contributions, bug reports, and forks are welcome. Open an issue or pull request if you want to improve or extend this plugin.
