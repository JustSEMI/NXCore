# NXCore

[English](README.md) | Bahasa Indonesia

Plugin inti (dependency wajib) untuk suite plugin NX (`NXSkills`, `NXQuests`, `NXTrade`, `NXAuth`, `NXEssentials`) di Pumpkin `0.3.0+`, dibuat oleh **JustSEMI**.

- Lisensi: MIT | Target: `wasm32-wasip3`
- Izin: `nxcore:command` (default allow), `nxcore:command.help` (allow), `nxcore:command.modules` (allow), `nxcore:command.vars` (allow), `nxcore:command.vars.parsefor` (OP level 2), `nxcore:command.reload` (OP level 2)

## Perintah

Alias: `/nxcore`, `/nx`

- `/nxcore` atau `/nxcore help`: menampilkan daftar perintah dan pintasan NX yang aktif
- `/nxcore modules` atau `/nxcore list`: melihat plugin NX yang sedang dimuat
- `/nxcore version` atau `/nxcore ver`: menampilkan versi dan pembuat
- `/nxcore reload`: memuat ulang `NXCore` dan modul NX yang terhubung (OP atau konsol)

## Config

Dibuat otomatis di `plugins/data/nxcore/config.toml`. Bahasa default adalah `lang = "en"` (ubah ke `"id"` untuk Bahasa Indonesia), lengkap dengan opsi `prefix` dan `join_welcome`.

## Instalasi

```sh
cargo build --release --target wasm32-wasip3
```

Taruh `nxcore.wasm` di folder `<server>/plugins/` bersama `nxskills.wasm`, `nxquests.wasm`, `nxtrade.wasm`, `nxauth.wasm`, atau `nxessentials.wasm`, lalu restart Pumpkin.

## Kontribusi

Kontribusi, laporan bug, dan fork sangat terbuka. Silakan buka issue atau pull request jika ingin memperbaiki atau mengembangkan plugin ini.
