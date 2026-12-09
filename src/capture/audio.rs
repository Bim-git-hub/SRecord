use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
    IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX, eConsole,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
pub const BITS_PER_SAMPLE: u16 = 16;
pub const BYTES_PER_FRAME: usize = (CHANNELS * (BITS_PER_SAMPLE / 8)) as usize;

#[derive(Debug, Default)]
pub struct PcmCaptureReport {
    pub pcm: Vec<u8>,
    pub frames: u64,
    pub captured_frames: u64,
    pub silent_frames: u64,
    pub padded_frames: u64,
    pub packets: u64,
    pub silent_packets: u64,
}

pub fn capture_system_audio(duration: Duration) -> windows::core::Result<PcmCaptureReport> {
    // SAFETY: COM initialization/uninitialization are paired when initialization succeeds.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };

    let result = capture_system_audio_initialized(duration);
    // SAFETY: CoInitializeEx succeeded; no COM calls remain after this point.
    unsafe { CoUninitialize() };
    result
}

fn capture_system_audio_initialized(duration: Duration) -> windows::core::Result<PcmCaptureReport> {
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * BYTES_PER_FRAME as u32,
        nBlockAlign: BYTES_PER_FRAME as u16,
        wBitsPerSample: BITS_PER_SAMPLE,
        cbSize: 0,
    };

    // SAFETY: MMDeviceEnumerator is a system COM class; no aggregation is requested.
    let enumerator: IMMDeviceEnumerator = unsafe {
        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?
    };
    // SAFETY: request the default rendering endpoint for system loopback capture.
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole)? };
    // SAFETY: device is valid; activate IAudioClient without activation parameters.
    let audio_client: IAudioClient = unsafe { device.Activate::<IAudioClient>(CLSCTX_ALL, None)? };

    let stream_flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: format outlives initialization; shared-mode loopback requests PCM16 48kHz stereo conversion.
    unsafe {
        audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            stream_flags,
            1_000_000,
            0,
            &format,
            None,
        )?
    };

    // SAFETY: audio_client is initialized; returned capture client shares its lifetime safely.
    let capture_client = unsafe { audio_client.GetService::<IAudioCaptureClient>()? };
    let target_frames = (duration.as_secs_f64() * f64::from(SAMPLE_RATE)).round() as usize;
    let target_bytes = target_frames * BYTES_PER_FRAME;
    let mut output = Vec::with_capacity(target_bytes);
    let mut report = PcmCaptureReport::default();

    let result: windows::core::Result<()> = (|| {
        // SAFETY: audio_client was initialized; Start/Stop are paired.
        unsafe { audio_client.Start()? };

        let started_at = Instant::now();
        while output.len() / BYTES_PER_FRAME < target_frames {
            read_available_packets(&capture_client, &mut output, &mut report)?;
            if started_at.elapsed() >= duration + Duration::from_secs(1) {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }

        read_available_packets(&capture_client, &mut output, &mut report)?;
        Ok(())
    })();

    // SAFETY: audio_client was started; Stop is called regardless of capture result.
    let stop_result = unsafe { audio_client.Stop() };
    result?;
    stop_result?;

    let output_frames = output.len() / BYTES_PER_FRAME;
    if output.len() > target_bytes {
        output.truncate(target_bytes);
    } else if output_frames < target_frames {
        let missing_frames = target_frames - output_frames;
        append_silence(&mut output, missing_frames);
        report.padded_frames += missing_frames as u64;
    }

    report.frames = (output.len() / BYTES_PER_FRAME) as u64;
    report.pcm = output;
    Ok(report)
}

fn read_available_packets(
    capture_client: &IAudioCaptureClient,
    output: &mut Vec<u8>,
    report: &mut PcmCaptureReport,
) -> windows::core::Result<()> {
    // SAFETY: capture_client is started; querying next packet size does not mutate buffers.
    while unsafe { capture_client.GetNextPacketSize()? } > 0 {
        let mut data = std::ptr::null_mut();
        let mut frames = 0_u32;
        let mut flags = 0_u32;

        // SAFETY: data/frames/flags are writable; on success ReleaseBuffer is called with frames read.
        unsafe {
            capture_client.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
        }

        let frame_count = frames as usize;
        let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
        report.packets += 1;

        if silent {
            report.silent_packets += 1;
            report.silent_frames += u64::from(frames);
            append_silence(output, frame_count);
        } else if data.is_null() {
            append_silence(output, frame_count);
            report.padded_frames += u64::from(frames);
        } else {
            let byte_count = frame_count * BYTES_PER_FRAME;
            // SAFETY: WASAPI guarantees data points to byte_count readable bytes until ReleaseBuffer.
            let packet = unsafe { std::slice::from_raw_parts(data, byte_count) };
            output.extend_from_slice(packet);
            report.captured_frames += u64::from(frames);
        }

        // SAFETY: GetBuffer succeeded; frames is exactly the number returned; no reads occur after release.
        unsafe { capture_client.ReleaseBuffer(frames)? };
    }

    Ok(())
}

fn append_silence(output: &mut Vec<u8>, frames: usize) {
    output.resize(output.len() + frames * BYTES_PER_FRAME, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_silence_adds_zeroed_stereo_frames() {
        let mut output = vec![1_u8, 2, 3, 4];
        append_silence(&mut output, 2);
        assert_eq!(output, vec![1, 2, 3, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(output.len() / BYTES_PER_FRAME, 3);
    }
}
