# NXCore

[English](README.md) | Bahasa Indonesia

Plugin inti (dependency wajib) untuk suite plugin NX di Pumpkin `0.3.1+`, dibuat oleh **JustSEMI**.

- Lisensi: MIT | Target: `wasm32-wasip3`
- Izin: `nxcore:command` (default allow), `nxcore:command.help` (allow), `nxcore:command.modules` (allow), `nxcore:command.vars` (allow), `nxcore:command.vars.parsefor` (OP level 2), `nxcore:command.reload` (OP level 2)

## Perintah

Alias: `/nxcore`, `/nx`

- `/nxcore` atau `/nxcore help`: menampilkan daftar perintah dan pintasan NX yang aktif
- `/nxcore modules` atau `/nxcore list`: melihat plugin NX yang sedang dimuat
- `/nxcore version` atau `/nxcore ver`: menampilkan versi dan pembuat
- `/nxcore vars list|info <namespace>|parse <teks>`: memeriksa dan menguji variabel
- `/nxcore vars parsefor <player> <teks>`: parse variabel untuk player tertentu yang sedang online (OP atau konsol)
- `/nxcore reload`: memuat ulang `NXCore` dan modul NX yang terhubung (OP atau konsol)

## Config

Dibuat otomatis di `plugins/data/nxcore/config.toml` (migrasi otomatis lewat `config_version`).

- `[general]`: `lang` (`"en"` atau `"id"`), `prefix`, `join_welcome`
- `[vars]`: `enabled`, `refresh_ticks` (`10..200`), `timezone_offset_hours` (`-12..14`), `timezone_label`
- `[custom_vars]`: pasangan key-value statis yang diekspos sebagai `%nx_<key>%` ke semua plugin NX yang terhubung

## Instalasi

```sh
cargo build --release --target wasm32-wasip3
```

Taruh `nxcore.wasm` di folder `<server>/plugins/` bersama plugin suite NX lainnya, lalu restart Pumpkin.

## Kontribusi

Kontribusi, laporan bug, dan fork sangat terbuka. Silakan buka issue atau pull request jika ingin memperbaiki atau mengembangkan plugin ini.
