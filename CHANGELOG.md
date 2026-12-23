# Changelog

## 0.1.0 (build 2) - 2026-12-23
- Added `NXTrade` (`nxtrade:use`, `/trade`, `trade admin reload`) to `/nx modules`, `/nx help`, and unified `/nx reload`.
- Kept package version at `0.1.0` and tracked this update as `build 2`.

## 0.1.0 (build 1) - 2026-12-23
- Initial release of `NXCore` as the required base plugin for `NXSkills` and `NXQuests`.
- Added `/nx modules`, `/nx version`, `/nx help`, and unified `/nx reload` dispatching reloads to installed NX modules.
- Added `config.toml` (`lang`, `prefix`, `join_welcome`) and WASI data folder permissions (`fs.read.data`, `fs.write.data`).
