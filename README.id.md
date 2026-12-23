# NXCore

[English](README.md) | Bahasa Indonesia

Plugin inti (dependency wajib) untuk suite plugin NX (`NXSkills`, `NXQuests`, `NXTrade`) di Pumpkin `0.3.0+`, dibuat oleh **JustSEMI**.

- Versi: `v0.1.0` (build `2`) | Lisensi: MIT | Target: `wasm32-wasip3`
- Izin: `nxcore:use` (default allow), `nxcore:admin` (OP level 2)

## Perintah

Alias: `/nx`, `/nxcore`

- `/nx` atau `/nx help`: menampilkan daftar perintah dan pintasan NX yang aktif
- `/nx modules` atau `/nx list`: melihat plugin NX yang sedang dimuat
- `/nx version` atau `/nx ver`: menampilkan versi dan pembuat
- `/nx reload`: memuat ulang `NXCore` dan modul NX yang terhubung (OP atau konsol)

## Config

Dibuat otomatis di `plugins/data/nxcore/config.toml`. Bahasa default adalah `lang = "en"` (ubah ke `"id"` untuk Bahasa Indonesia), lengkap dengan opsi `prefix` dan `join_welcome`.

## Instalasi

```sh
cargo build --release
```

Taruh `nxcore.wasm` di folder `<server>/plugins/` bersama `nxskills.wasm`, `nxquests.wasm`, atau `nxtrade.wasm`, lalu restart Pumpkin.

## Kontribusi

Kontribusi, laporan bug, dan fork sangat terbuka. Silakan buka issue atau pull request jika ingin memperbaiki atau mengembangkan plugin ini.
