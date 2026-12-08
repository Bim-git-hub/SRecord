# PRD: LiteRec (nama kerja)

Perekam layar ringan untuk Windows 10, ditulis dengan Rust.

## 1. Masalah
Software perekam yang lengkap sering terasa berat di laptop spek rendah. Dibutuhkan aplikasi kecil yang merekam layar dengan lancar memakai encoder bawaan GPU.

## 2. Pengguna dan perangkat target
- Pengguna: pelajar, mahasiswa, pembuat tutorial, peserta rapat online.
- Perangkat acuan: Intel Celeron dengan Intel HD Graphics 500, Windows 10 64-bit.
- RAM perangkat acuan: **belum diketahui** (asumsi sementara 4 GB).
- OS minimum: Windows 10 versi 2004 (build 19041).

## 3. Tujuan
1. Rekam 720p 30 fps dengan lancar di perangkat acuan.
2. Video jernih untuk teks dan presentasi.
3. Pakai cukup satu tombol pintas.
4. Satu file `.exe`, tanpa FFmpeg dan tanpa runtime tambahan.

## 4. Di luar cakupan (v1)
Streaming, webcam, overlay/scene, editor video, instant replay, cloud, akun, telemetri, Linux/macOS.

## 5. Fitur

### MVP (v0.1)
| ID | Fitur | Kriteria diterima |
|----|-------|-------------------|
| F1 | Rekam monitor utama | Menghasilkan MP4 yang bisa diputar |
| F2 | Hotkey mulai/berhenti (`Ctrl+Alt+R`) | Bekerja saat aplikasi di latar belakang |
| F3 | Encoding H.264 via Media Foundation | Memakai encoder hardware jika tersedia |
| F4 | Preset 720p30 | Rasio aspek terjaga, dimensi genap |
| F5 | Suara sistem | Sinkron dengan video |
| F6 | Ikon tray | Mulai, berhenti, buka folder, keluar |
| F7 | File konfigurasi TOML | Nilai tidak valid diganti nilai bawaan |

### v0.2
| ID | Fitur |
|----|-------|
| F8 | Mikrofon, dicampur dengan suara sistem |
| F9 | Jendela pengaturan sederhana |
| F10 | Fallback encoder software dengan peringatan |
| F11 | Pause/resume |

### Nanti
Rekam jendela tertentu, rekam area, preset 1080p, HEVC.

## 6. Kebutuhan non-fungsional
Angka berikut adalah **target**, belum hasil pengukuran. Revisi setelah tes di perangkat acuan.

| Metrik | Target (720p30, perangkat acuan) |
|--------|----------------------------------|
| CPU rata-rata proses saat merekam | di bawah 25% |
| RAM saat merekam | di bawah 150 MB |
| CPU saat diam di tray | mendekati 0% |
| Frame terbuang | di bawah 1% |
| Selisih audio-video setelah 30 menit | di bawah 100 ms |
| Ukuran `.exe` | di bawah 10 MB |

- Keandalan: file tetap bisa diputar sebagian jika aplikasi tertutup paksa.
- Privasi: tidak ada koneksi jaringan sama sekali.
- Penyimpanan bawaan: `Videos\LiteRec`, nama `LiteRec YYYY-MM-DD HH-MM-SS.mp4`.
- Bitrate bawaan: video 4 Mbps, audio AAC 128 kbps.

## 7. Penanganan error
| Kondisi | Perilaku |
|---------|----------|
| Encoder hardware tidak ada | v0.1: tampilkan pesan jelas. v0.2: fallback software |
| Disk hampir penuh (< 500 MB) | Hentikan rekaman dengan aman, beri tahu pengguna |
| Hotkey dipakai aplikasi lain | Beri tahu, rekam tetap bisa dari tray |
| Perangkat audio berganti/hilang | Video lanjut, audio disambung ulang atau diisi hening |
| Resolusi layar berubah | Sesuaikan skala, ukuran output tetap |

## 8. Batasan yang diketahui
Di Windows 10, Windows.Graphics.Capture menampilkan **bingkai kuning** di sekitar layar yang direkam dan umumnya tidak bisa dimatikan. Jika ini tidak bisa diterima, evaluasi DXGI Desktop Duplication (kursor harus digambar sendiri).

## 9. Keputusan terbuka
- Nama final aplikasi.
- Lisensi (usulan: MIT).
- RAM dan versi Windows perangkat acuan.
