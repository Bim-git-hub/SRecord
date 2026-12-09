# Rencana kerja

Kerjakan berurutan. Setiap tahap harus bisa dibuktikan sebelum lanjut.

## Tahap 0: Persiapan
- [x] T0.1 `cargo new literec`, struktur folder, profil release. **Bukti:** build lolos.
- [x] T0.2 CI GitHub Actions di `windows-latest`: fmt, clippy, test, build. **Bukti:** CI hijau.

## Tahap 1: Uji kelayakan (paling berisiko)
- [x] T1.1 Deteksi encoder H.264 hardware dan tampilkan namanya. **Bukti:** dijalankan di laptop acuan.
- [x] T1.2 Ambil frame monitor utama dengan Windows.Graphics.Capture. **Bukti:** log jumlah frame.
- [x] T1.3 Konversi BGRA ke NV12 720p di GPU.
- [x] T1.4 Rekam 10 detik ke MP4 tanpa audio. **Bukti:** video bisa diputar, warna dan durasi benar.

> Jika T1.1 gagal di laptop acuan, berhenti dan evaluasi ulang sebelum lanjut.

## Tahap 2: Audio
- [x] T2.1 Tangkap suara sistem (WASAPI loopback), isi hening.
- [ ] T2.2 Gabungkan AAC ke MP4. **Bukti:** rekaman 30 menit tetap sinkron.

## Tahap 3: Aplikasi (MVP)
- [ ] T3.1 State machine dan thread dengan channel terbatas.
- [ ] T3.2 Hotkey global.
- [ ] T3.3 Ikon tray.
- [ ] T3.4 Konfigurasi TOML dan unit test.
- [ ] T3.5 Penanganan error sesuai PRD bagian 7.

## Tahap 4: Uji performa
- [ ] T4.1 Ukur CPU, RAM, frame terbuang di laptop acuan (1, 10, 30 menit).
- [ ] T4.2 Uji tutup paksa: file masih bisa diputar.
- [ ] T4.3 Rilis v0.1 beserta SHA-256.

## Tahap 5: v0.2
- [ ] Mikrofon
- [ ] Jendela pengaturan
- [ ] Fallback encoder software
- [ ] Pause/resume
