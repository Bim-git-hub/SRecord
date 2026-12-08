# LiteRec

Perekam layar ringan untuk Windows 10, ditulis dengan Rust.

**Status:** tahap perencanaan. Belum ada aplikasi yang bisa dipakai.

## Rencana fitur v0.1
- Rekam layar 720p 30 fps ke MP4 (H.264)
- Suara sistem
- Hotkey `Ctrl+Alt+R` dan ikon tray
- Tanpa FFmpeg, tanpa telemetri

## Kebutuhan
- Windows 10 versi 2004 atau lebih baru (64-bit)
- GPU dengan encoder H.264 hardware

## Build (setelah kode tersedia)
```
cargo build --release
```
Memerlukan Rust stable (MSVC) dan Visual Studio Build Tools.

## Dokumen
- [PRD.md](PRD.md)
- [ARCHITECTURE.md](ARCHITECTURE.md)
- [TASKS.md](TASKS.md)
- [AGENTS.md](AGENTS.md)

## Lisensi
Belum ditentukan (usulan: MIT).
