# Arsitektur LiteRec

## Alur data
```
Windows.Graphics.Capture (BGRA, tekstur D3D11)
        |
D3D11 Video Processor (skala + konversi ke NV12)
        |
        +--> Media Foundation Sink Writer --> H.264 + AAC --> MP4 (fragmented)
        |
WASAPI loopback (+ mikrofon di v0.2) --> PCM 16-bit 48 kHz stereo
```

## Pilihan teknis
| Bagian | Pilihan | Alasan |
|--------|---------|--------|
| API Windows | crate `windows` | Binding resmi Microsoft |
| Capture | Windows.Graphics.Capture | Frame tetap di GPU |
| Encode + mux | `IMFSinkWriter` | Lebih sederhana daripada mengelola MFT dan muxer sendiri |
| Container | `MFTranscodeContainerType_FMPEG4` | Lebih tahan jika proses mati mendadak |
| Audio | WASAPI | Bawaan Windows |
| Tray / hotkey | `tray-icon`, `global-hotkey` | Kecil, tanpa web view |
| Konfigurasi | `serde`, `toml` | Standar |
| Error / log | `anyhow`, `thiserror`, `tracing` | Standar |

## Struktur folder
```
src/
  main.rs          # inisialisasi, message loop
  app.rs           # state machine
  config.rs
  hotkey.rs
  tray.rs
  capture/
    mod.rs
    screen.rs      # Windows.Graphics.Capture
    audio.rs       # WASAPI
  video/
    convert.rs     # D3D11 video processor
  encode/
    sink.rs        # Media Foundation sink writer
  util/
    clock.rs       # timestamp bersama (QPC)
```

## State
`Idle -> Starting -> Recording -> Stopping -> Idle`
Error di state mana pun: tutup file dengan aman, kembali ke `Idle`.

## Thread
1. **UI**: tray dan hotkey. Tidak boleh terblokir.
2. **Capture video**: callback frame, hanya meneruskan tekstur.
3. **Audio**: membaca WASAPI.
4. **Encoder**: satu-satunya yang menulis ke sink writer.

Komunikasi memakai channel berkapasitas terbatas. Jika antrean video penuh, buang frame dan catat jumlahnya. Jangan biarkan memori tumbuh.

## Hal yang mudah salah
- Timestamp video dan audio harus dari jam yang sama (satuan 100 ns).
- WASAPI loopback bisa tidak mengirim data saat tidak ada suara: isi dengan hening.
- Capture hanya mengirim frame saat layar berubah: atur durasi frame dengan benar.
- Lebar dan tinggi output harus genap.
- Panggil `Finalize` pada sink writer saat berhenti.
- Pakai satu device D3D11 untuk capture, konversi, dan encoder (`IMFDXGIDeviceManager`), aktifkan multithread protection.
- Aktifkan `MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS`, lalu **verifikasi** encoder yang benar-benar dipakai dan catat di log.
