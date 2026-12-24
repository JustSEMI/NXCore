# Changelog

## 0.1.0 (build 5) - 2026-12-24
- Added `NXAuth` (`nxauth:use`, `/nxauth`, `nxauth admin reload`) and `NXEssentials` (`nxessentials:use`, `/nxessentials`, `nxessentials admin reload`) to `/nxcore modules`, `/nxcore help`, and unified `/nxcore reload`.
- Updated descriptions and docs to cover the full 6-plugin NX suite.
- Kept package version at `0.1.0` and tracked this update as `build 5`.

## 0.1.0 (build 4) - 2026-12-24
- Fixed TOML string unescaping for `prefix` (handles `\\` and `\"` in a single pass) and added a roundtrip unit test.
- Hid `/nxcore reload` from `/nxcore help` output for non-OP/non-console senders to match the rest of the NX suite.
- Updated `Cargo.toml` description to include `NXTrade` and marked automated GitHub releases as full releases (`prerelease: false`, `make_latest: true`).

## 0.1.0 (build 3) - 2026-12-24
- Made `/nxcore` the primary command (`["nxcore", "nx"]`) to follow standard `/pluginname help` command patterns (Pumpkin Market Guideline 4.2.1), keeping `/nx` as a short alias.
- Added `/nxcore help` explicitly to help output and updated module entries to `/nxcore`, `/nxskills`, `/nxquests`, and `/nxtrade` (including reload dispatch).
- Kept package version at `0.1.0` and tracked this update as `build 3`.

## 0.1.0 (build 2) - 2026-12-23
- Added `NXTrade` (`nxtrade:use`, `/trade`, `trade admin reload`) to `/nx modules`, `/nx help`, and unified `/nx reload`.
- Kept package version at `0.1.0` and tracked this update as `build 2`.

## 0.1.0 (build 1) - 2026-12-23
- Initial release of `NXCore` as the required base plugin for `NXSkills` and `NXQuests`.
- Added `/nx modules`, `/nx version`, `/nx help`, and unified `/nx reload` dispatching reloads to installed NX modules.
- Added `config.toml` (`lang`, `prefix`, `join_welcome`) and WASI data folder permissions (`fs.read.data`, `fs.write.data`).
