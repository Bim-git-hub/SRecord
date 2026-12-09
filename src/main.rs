mod capture;
mod encode;
mod video;

fn main() -> windows::core::Result<()> {
    match encode::first_h264_hardware_encoder_name()? {
        Some(name) => println!("Encoder H.264 hardware: {name}"),
        None => println!("Tidak ada encoder H.264 hardware"),
    }

    let frames = capture::count_primary_monitor_frames(std::time::Duration::from_secs(3))?;
    println!("Frames captured in 3 seconds: {frames}");

    capture::convert_first_primary_monitor_frame_to_nv12_720p()?;
    println!("Converted BGRA -> NV12 720p on GPU: 1280x720 DXGI_FORMAT_NV12");

    let output_path = std::env::temp_dir().join("literec-t1.4.mp4");
    capture::record_primary_monitor_10s(&output_path)?;
    println!(
        "Recorded 10 seconds NV12 -> H.264 MP4: {}",
        output_path.display()
    );

    let audio = capture::audio::capture_system_audio(std::time::Duration::from_secs(3))?;
    println!(
        "System audio PCM16 stereo 48kHz: frames={} captured={} silent={} padded={} packets={} silent_packets={} bytes={}",
        audio.frames,
        audio.captured_frames,
        audio.silent_frames,
        audio.padded_frames,
        audio.packets,
        audio.silent_packets,
        audio.pcm.len(),
    );

    Ok(())
}
