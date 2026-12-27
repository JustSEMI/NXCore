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
- `/nxcore reload`: reload `NXCore` and connected NX modules (OP or console)

## Config

Generated at `plugins/data/nxcore/config.toml`. Defaults to `lang = "en"` (set `"id"` for Indonesian), with `prefix` and `join_welcome`.

## Install

```sh
cargo build --release --target wasm32-wasip3
```

Place `nxcore.wasm` in `<server>/plugins/` alongside any NX suite plugins, then restart Pumpkin.

## Contributing

Contributions, bug reports, and forks are welcome. Open an issue or pull request if you want to improve or extend this plugin.
