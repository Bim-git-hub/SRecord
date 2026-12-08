# AGENTS.md

Panduan untuk agen AI yang mengerjakan LiteRec.

## Baca dulu
1. `PRD.md`: apa yang dibangun.
2. `ARCHITECTURE.md`: bagaimana membangunnya.
3. `TASKS.md`: urutan kerja.

## Ringkasan
Perekam layar Windows 10 (2004+) berbahasa Rust untuk laptop spek rendah (Intel HD Graphics 500). Prioritas: **stabil > ringan > fitur**.

## Perintah
```
cargo build
cargo run
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```
Toolchain: Rust stable, target `x86_64-pc-windows-msvc`, Visual Studio Build Tools (C++ dan Windows SDK).

## Aturan kerja
- Kerjakan **satu tugas** dari `TASKS.md` per sesi, lalu berhenti dan laporkan.
- Tambah dependensi dengan `cargo add`; jelaskan alasannya. Jangan mengarang nomor versi.
- Jika ragu soal API Windows, cek dokumentasi resmi. Jangan menebak.
- Jangan memperluas cakupan di luar `PRD.md` tanpa persetujuan.
- Jangan menyalin kode dari proyek berlisensi tidak kompatibel (misalnya GPL jika proyek ini MIT).

## Standar kode
- `unsafe` hanya di modul pembungkus API Windows, dengan komentar `// SAFETY:`.
- Dilarang `unwrap()`/`expect()` di jalur produksi.
- Frame video tetap di GPU; jangan salin ke CPU.
- Tidak ada alokasi besar berulang di hot path.
- Channel harus berkapasitas terbatas.
- Tanpa kode jaringan, tanpa telemetri.

## Profil release
```toml
[profile.release]
opt-level = 3
lto = true
codegen-units = 1
strip = true
panic = "abort"
```

## Definisi selesai
- [ ] `fmt`, `clippy`, `test`, dan `build --release` lolos
- [ ] Kriteria diterima di `PRD.md` terpenuhi
- [ ] Diuji manual: file MP4 bisa diputar
- [ ] Centang tugas di `TASKS.md`

## Format laporan
Sebutkan: apa yang diubah, hasil perintah di atas, apa yang **belum diuji**, dan langkah berikutnya. Jangan menyatakan berhasil tanpa menjalankan buktinya.
