pub mod audio;

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{E_FAIL, HMODULE, POINT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11CreateDevice, ID3D11Device, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFDXGIDeviceManager, IMFMediaType, IMFSinkWriter, IMFTransform,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
    MF_SINK_WRITER_D3D_MANAGER, MF_TRANSCODE_CONTAINERTYPE, MF_TRANSFORM_ASYNC, MF_VERSION,
    MFCreateAttributes, MFCreateDXGIDeviceManager, MFCreateDXGISurfaceBuffer, MFCreateMediaType,
    MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Video, MFSTARTUP_FULL, MFShutdown,
    MFStartup, MFT_ENUM_HARDWARE_URL_Attribute, MFT_FRIENDLY_NAME_Attribute,
    MFTranscodeContainerType_FMPEG4, MFVideoFormat_H264, MFVideoFormat_NV12,
    MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{GUID, HSTRING, IInspectable, Interface, PCWSTR, PWSTR, factory};

use crate::video::convert::{Nv12Converter, OUTPUT_HEIGHT, OUTPUT_WIDTH};

pub fn count_primary_monitor_frames(duration: Duration) -> windows::core::Result<u64> {
    // SAFETY: WinRT is initialized and uninitialized on this thread when initialization succeeds.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };

    let result = count_primary_monitor_frames_initialized(duration);
    // SAFETY: RoInitialize succeeded; no WinRT calls remain after this point.
    unsafe { RoUninitialize() };
    result
}

fn count_primary_monitor_frames_initialized(duration: Duration) -> windows::core::Result<u64> {
    let frames = Arc::new(AtomicU64::new(0));
    let item = primary_monitor_capture_item()?;
    let size = item.Size()?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err(error("Monitor utama punya ukuran tidak valid"));
    }

    let device = create_d3d11_device()?;
    let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        size,
    )?;

    let session = match frame_pool.CreateCaptureSession(&item) {
        Ok(session) => session,
        Err(error) => {
            let _ = frame_pool.Close();
            return Err(error);
        }
    };

    let handler_frames = Arc::clone(&frames);
    let handler =
        TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(move |sender, _args| {
            if let Some(frame_pool) = sender.as_ref()
                && let Ok(frame) = frame_pool.TryGetNextFrame()
            {
                handler_frames.fetch_add(1, Ordering::Relaxed);
                let _ = frame.Close();
            }
            Ok(())
        });

    let token = match frame_pool.FrameArrived(&handler) {
        Ok(token) => token,
        Err(error) => {
            let _ = session.Close();
            let _ = frame_pool.Close();
            return Err(error);
        }
    };

    let result = (|| {
        session.StartCapture()?;
        std::thread::sleep(duration);
        Ok(frames.load(Ordering::Relaxed))
    })();

    let _ = frame_pool.RemoveFrameArrived(token);
    let _ = session.Close();
    let _ = frame_pool.Close();
    result
}

fn primary_monitor_capture_item() -> windows::core::Result<GraphicsCaptureItem> {
    // SAFETY: MonitorFromPoint reads only by-value coordinates; MONITOR_DEFAULTTOPRIMARY returns primary monitor.
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    // SAFETY: monitor comes from MonitorFromPoint; CreateForMonitor returns an owned GraphicsCaptureItem.
    unsafe { interop.CreateForMonitor(monitor) }
}

fn create_d3d11_device() -> windows::core::Result<IDirect3DDevice> {
    Ok(create_d3d11_device_pair()?.1)
}

fn create_d3d11_device_pair() -> windows::core::Result<(ID3D11Device, IDirect3DDevice)> {
    let mut device = None::<ID3D11Device>;

    // SAFETY: output pointer is valid; no adapter/software rasterizer is requested; BGRA support is required.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device as *mut _),
            None,
            None,
        )?;
    }

    let device = match device {
        Some(device) => device,
        None => return Err(error("D3D11CreateDevice tidak mengembalikan device")),
    };
    let dxgi_device: IDXGIDevice = device.cast()?;
    // SAFETY: dxgi_device is a valid DXGI device; returned IInspectable owns a WinRT D3D11 device.
    let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device)? };
    let capture_device = inspectable.cast()?;
    Ok((device, capture_device))
}

pub fn convert_first_primary_monitor_frame_to_nv12_720p() -> windows::core::Result<()> {
    // SAFETY: WinRT is initialized and uninitialized on this thread when initialization succeeds.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };

    let result = convert_first_primary_monitor_frame_to_nv12_720p_initialized();
    // SAFETY: RoInitialize succeeded; no WinRT calls remain after this point.
    unsafe { RoUninitialize() };
    result
}

fn convert_first_primary_monitor_frame_to_nv12_720p_initialized() -> windows::core::Result<()> {
    let item = primary_monitor_capture_item()?;
    let size = item.Size()?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err(error("Monitor utama punya ukuran tidak valid"));
    }

    let (raw_device, capture_device) = create_d3d11_device_pair()?;
    let input_width = u32::try_from(size.Width).map_err(|_| error("Width monitor tidak valid"))?;
    let input_height =
        u32::try_from(size.Height).map_err(|_| error("Height monitor tidak valid"))?;
    let mut converter = Nv12Converter::new(&raw_device, input_width, input_height)?;

    let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &capture_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )?;
    let session = match frame_pool.CreateCaptureSession(&item) {
        Ok(session) => session,
        Err(error) => {
            let _ = frame_pool.Close();
            return Err(error);
        }
    };

    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let handler_sender = sender.clone();
    let handler = TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
        move |frame_pool, _args| {
            if let Some(frame_pool) = frame_pool.as_ref()
                && let Ok(frame) = frame_pool.TryGetNextFrame()
            {
                let result = (|| -> windows::core::Result<ID3D11Texture2D> {
                    let surface = frame.Surface()?;
                    let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
                    // SAFETY: surface comes from Direct3D11CaptureFrame; requested interface is ID3D11Texture2D on GPU.
                    let texture = unsafe { access.GetInterface::<ID3D11Texture2D>()? };
                    Ok(texture)
                })();
                let _ = handler_sender.try_send(result);
                let _ = frame.Close();
            }
            Ok(())
        },
    );

    let token = match frame_pool.FrameArrived(&handler) {
        Ok(token) => token,
        Err(error) => {
            let _ = session.Close();
            let _ = frame_pool.Close();
            return Err(error);
        }
    };

    let result = (|| {
        session.StartCapture()?;
        match receiver.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(input_texture)) => {
                let output_texture = converter.convert_bgra(&input_texture)?;
                let mut output_desc = D3D11_TEXTURE2D_DESC::default();
                // SAFETY: output_desc is writable; output_texture is valid and GPU-resident.
                unsafe { output_texture.GetDesc(&mut output_desc) };

                if output_desc.Format != DXGI_FORMAT_NV12 {
                    return Err(error("Output bukan DXGI_FORMAT_NV12"));
                }
                if output_desc.Width != OUTPUT_WIDTH || output_desc.Height != OUTPUT_HEIGHT {
                    return Err(error("Output bukan 720p"));
                }
                Ok(())
            }
            Ok(Err(error)) => Err(error),
            Err(_) => Err(error("Tidak ada frame BGRA dalam 3 detik")),
        }
    })();

    let _ = frame_pool.RemoveFrameArrived(token);
    let _ = session.Close();
    let _ = frame_pool.Close();
    result
}

pub fn record_primary_monitor_10s(output_path: &std::path::Path) -> windows::core::Result<()> {
    if output_path.exists() {
        return Err(error("Output file sudah ada; tidak menimpa"));
    }
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|io_error| windows::core::Error::new(E_FAIL, io_error.to_string()))?;
    }

    // SAFETY: WinRT is initialized and uninitialized on this thread when initialization succeeds.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };

    let result = record_primary_monitor_10s_with_media_foundation(output_path);
    // SAFETY: RoInitialize succeeded; no WinRT calls remain after this point.
    unsafe { RoUninitialize() };
    result
}

fn record_primary_monitor_10s_with_media_foundation(
    output_path: &std::path::Path,
) -> windows::core::Result<()> {
    // SAFETY: Media Foundation startup and shutdown are paired on this thread.
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL)? };

    let result = record_primary_monitor_10s_started(output_path);
    // SAFETY: MFStartup succeeded; recording has released its capture and sink resources.
    let shutdown_result = unsafe { MFShutdown() };

    match result {
        Err(error) => Err(error),
        Ok(()) => {
            shutdown_result?;
            Ok(())
        }
    }
}

fn record_primary_monitor_10s_started(output_path: &std::path::Path) -> windows::core::Result<()> {
    const FPS: u32 = 30;
    const DURATION_SECONDS: u32 = 10;
    const TOTAL_FRAMES: u32 = FPS * DURATION_SECONDS;
    const SAMPLE_DURATION: i64 = 10_000_000_i64 / FPS as i64;
    const BITRATE: u32 = 4_000_000;

    let item = primary_monitor_capture_item()?;
    let size = item.Size()?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err(error("Monitor utama punya ukuran tidak valid"));
    }
    let source_width = u32::try_from(size.Width).map_err(|_| error("Width monitor tidak valid"))?;
    let source_height =
        u32::try_from(size.Height).map_err(|_| error("Height monitor tidak valid"))?;

    let (raw_device, capture_device) = create_d3d11_device_pair()?;
    let mut converter = Nv12Converter::new(&raw_device, source_width, source_height)?;

    let mut reset_token = 0_u32;
    let mut device_manager = None::<IMFDXGIDeviceManager>;
    // SAFETY: reset_token/device_manager are writable; returned manager owns its D3D11 registration.
    unsafe { MFCreateDXGIDeviceManager(&mut reset_token, &mut device_manager as *mut _)? };
    let device_manager = match device_manager {
        Some(device_manager) => device_manager,
        None => {
            return Err(error(
                "MFCreateDXGIDeviceManager tidak mengembalikan manager",
            ));
        }
    };
    // SAFETY: raw_device is valid; reset_token comes from MFCreateDXGIDeviceManager.
    unsafe { device_manager.ResetDevice(&raw_device, reset_token)? };

    let output_type = create_h264_output_type(BITRATE)?;
    let input_type = create_nv12_input_type()?;

    let mut attributes = None::<IMFAttributes>;
    // SAFETY: attributes output pointer is writable; initial capacity covers hardware + D3D attributes.
    unsafe { MFCreateAttributes(&mut attributes as *mut _, 4)? };
    let attributes = match attributes {
        Some(attributes) => attributes,
        None => return Err(error("MFCreateAttributes tidak mengembalikan attributes")),
    };
    // SAFETY: keys are valid Media Foundation attribute GUIDs; values match required types.
    unsafe {
        attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        attributes.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &device_manager)?;
        attributes.SetGUID(
            &MF_TRANSCODE_CONTAINERTYPE,
            &MFTranscodeContainerType_FMPEG4,
        )?;
    }

    let output_path_string = HSTRING::from(output_path.to_string_lossy().as_ref());
    // SAFETY: output_path_string outlives the call; no byte stream is supplied; attributes are valid.
    let sink_writer = unsafe {
        MFCreateSinkWriterFromURL(
            PCWSTR::from_raw(output_path_string.as_ptr()),
            None,
            Some(&attributes),
        )?
    };
    // SAFETY: output_type is a valid H.264 media type; returned stream index is used for matching calls.
    let stream_index = unsafe { sink_writer.AddStream(&output_type)? };
    // SAFETY: stream_index came from AddStream; input type matches NV12 720p30; no encoding parameters override defaults.
    unsafe { sink_writer.SetInputMediaType(stream_index, &input_type, None)? };
    // SAFETY: stream/output/input types are configured; writing can begin.
    unsafe { sink_writer.BeginWriting()? };
    print_actual_encoder(&sink_writer, stream_index);

    let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &capture_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        size,
    )?;
    let session = match frame_pool.CreateCaptureSession(&item) {
        Ok(session) => session,
        Err(error) => {
            let _ = frame_pool.Close();
            // SAFETY: sink writer is valid; best-effort cleanup on early return.
            let _ = unsafe { sink_writer.Finalize() };
            return Err(error);
        }
    };

    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let handler_sender = sender.clone();
    let handler = TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
        move |frame_pool, _args| {
            if let Some(frame_pool) = frame_pool.as_ref()
                && let Ok(frame) = frame_pool.TryGetNextFrame()
            {
                let result = (|| -> windows::core::Result<ID3D11Texture2D> {
                    let surface = frame.Surface()?;
                    let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
                    // SAFETY: surface comes from Direct3D11CaptureFrame; requested interface is ID3D11Texture2D on GPU.
                    let texture = unsafe { access.GetInterface::<ID3D11Texture2D>()? };
                    Ok(texture)
                })();
                let _ = handler_sender.try_send(result);
                let _ = frame.Close();
            }
            Ok(())
        },
    );

    let token = match frame_pool.FrameArrived(&handler) {
        Ok(token) => token,
        Err(error) => {
            let _ = session.Close();
            let _ = frame_pool.Close();
            // SAFETY: sink writer is valid; best-effort cleanup on early return.
            let _ = unsafe { sink_writer.Finalize() };
            return Err(error);
        }
    };

    let result = (|| {
        session.StartCapture()?;
        let first_input = match receiver.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(texture)) => texture,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Err(error("Tidak ada frame BGRA dalam 3 detik")),
        };

        let output_buffer = {
            let output_texture = converter.convert_bgra(&first_input)?;
            // SAFETY: output_texture is a valid GPU NV12 texture; buffer references subresource 0; no bottom-up conversion.
            unsafe { MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, output_texture, 0, false)? }
        };
        let max_length = unsafe { output_buffer.GetMaxLength()? };
        // SAFETY: max_length was reported by the buffer; NV12 frame occupies the full subresource.
        unsafe { output_buffer.SetCurrentLength(max_length)? };
        let sample = match unsafe { MFCreateSample() } {
            Ok(sample) => sample,
            Err(error) => return Err(error),
        };
        // SAFETY: output_buffer owns an NV12 DXGI buffer; sample accepts one media buffer.
        unsafe { sample.AddBuffer(&output_buffer)? };

        let frame_interval = Duration::from_nanos(1_000_000_000 / u64::from(FPS));
        let started_at = std::time::Instant::now();

        for frame_index in 0..TOTAL_FRAMES {
            while let Ok(Ok(input_texture)) = receiver.try_recv() {
                converter.convert_bgra(&input_texture)?;
            }

            let sample_time = i64::from(frame_index) * SAMPLE_DURATION;
            // SAFETY: sample timestamps/duration are nonnegative 100ns units; output frame remains GPU NV12.
            unsafe {
                sample.SetSampleTime(sample_time)?;
                sample.SetSampleDuration(SAMPLE_DURATION)?;
                sink_writer.WriteSample(stream_index, &sample)?;
            }

            let target = started_at + frame_interval * frame_index;
            let now = std::time::Instant::now();
            if target > now {
                std::thread::sleep(target - now);
            }
        }

        Ok(())
    })();

    let _ = frame_pool.RemoveFrameArrived(token);
    let _ = session.Close();
    let _ = frame_pool.Close();

    let finalize_result = unsafe { sink_writer.Finalize() };
    match result {
        Err(error) => Err(error),
        Ok(()) => {
            finalize_result?;
            Ok(())
        }
    }
}

fn create_h264_output_type(bitrate: u32) -> windows::core::Result<IMFMediaType> {
    let media_type = unsafe { MFCreateMediaType()? };
    // SAFETY: media_type is valid; keys/values match Media Foundation H.264 video type requirements.
    unsafe {
        media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        media_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
        media_type.SetUINT32(
            &MF_MT_INTERLACE_MODE,
            u32::try_from(MFVideoInterlace_Progressive.0).unwrap_or(2),
        )?;
        media_type.SetUINT64(&MF_MT_FRAME_SIZE, mf_pair_u32(OUTPUT_WIDTH, OUTPUT_HEIGHT))?;
        media_type.SetUINT64(&MF_MT_FRAME_RATE, mf_pair_u32(FPS_FOR_MEDIA_TYPE, 1))?;
        media_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, mf_pair_u32(1, 1))?;
    }
    Ok(media_type)
}

fn create_nv12_input_type() -> windows::core::Result<IMFMediaType> {
    let media_type = unsafe { MFCreateMediaType()? };
    // SAFETY: media_type is valid; keys/values match NV12 720p30 input.
    unsafe {
        media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        media_type.SetUINT32(
            &MF_MT_INTERLACE_MODE,
            u32::try_from(MFVideoInterlace_Progressive.0).unwrap_or(2),
        )?;
        media_type.SetUINT64(&MF_MT_FRAME_SIZE, mf_pair_u32(OUTPUT_WIDTH, OUTPUT_HEIGHT))?;
        media_type.SetUINT64(&MF_MT_FRAME_RATE, mf_pair_u32(FPS_FOR_MEDIA_TYPE, 1))?;
        media_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, mf_pair_u32(1, 1))?;
    }
    Ok(media_type)
}

const FPS_FOR_MEDIA_TYPE: u32 = 30;

fn mf_pair_u32(left: u32, right: u32) -> u64 {
    (u64::from(left) << 32) | u64::from(right)
}

fn print_actual_encoder(sink_writer: &IMFSinkWriter, stream_index: u32) {
    let mut raw = std::ptr::null_mut();
    let query_result = unsafe {
        // SAFETY: raw is a writable output slot; null service GUID requests QueryInterface; stream index is valid.
        sink_writer.GetServiceForStream(
            stream_index,
            &GUID::default(),
            &IMFTransform::IID,
            &mut raw,
        )
    };

    if query_result.is_err() || raw.is_null() {
        println!("Encoder MFT actual: tidak tersedia");
        return;
    }

    // SAFETY: GetServiceForStream returned an owned COM pointer on success; convert it for RAII release.
    let encoder = unsafe { IMFTransform::from_raw(raw) };
    // SAFETY: encoder is valid; returned attribute store is owned by this scope.
    let attributes = match unsafe { encoder.GetAttributes() } {
        Ok(attributes) => attributes,
        Err(_) => {
            println!("Encoder MFT actual: namanya tidak tersedia");
            return;
        }
    };
    let name = read_allocated_string(&attributes, &MFT_FRIENDLY_NAME_Attribute);
    // SAFETY: attributes is valid; key is a valid BOOL attribute; value is copied out.
    let async_ok = match unsafe { attributes.GetUINT32(&MF_TRANSFORM_ASYNC) } {
        Ok(value) => value != 0,
        Err(_) => false,
    };
    let hardware_url = read_allocated_string(&attributes, &MFT_ENUM_HARDWARE_URL_Attribute);
    let hardware = hardware_url.is_some();

    match name {
        Some(name) => println!("Encoder MFT actual: {name}; hardware={hardware}; async={async_ok}"),
        None => {
            println!("Encoder MFT actual name not exposed; hardware={hardware}; async={async_ok}")
        }
    }

    if let Ok(input_type) = unsafe { encoder.GetInputCurrentType(0) } {
        let subtype_ok = match unsafe { input_type.GetGUID(&MF_MT_SUBTYPE) } {
            Ok(subtype) => subtype == MFVideoFormat_NV12,
            Err(_) => false,
        };
        let size = match unsafe { input_type.GetUINT64(&MF_MT_FRAME_SIZE) } {
            Ok(size) => format!("{}x{}", size >> 32, size & 0xffff_ffff),
            Err(_) => "unknown".to_string(),
        };
        let rate = match unsafe { input_type.GetUINT64(&MF_MT_FRAME_RATE) } {
            Ok(rate) => format!("{}/{}", rate >> 32, rate & 0xffff_ffff),
            Err(_) => "unknown".to_string(),
        };
        println!("Encoder input current: nv12={subtype_ok} size={size} rate={rate}");
    }
    if let Ok(output_type) = unsafe { encoder.GetOutputCurrentType(0) } {
        let subtype_ok = match unsafe { output_type.GetGUID(&MF_MT_SUBTYPE) } {
            Ok(subtype) => subtype == MFVideoFormat_H264,
            Err(_) => false,
        };
        println!("Encoder output current: h264={subtype_ok}");
    }
}

fn read_allocated_string(attributes: &IMFAttributes, key: &GUID) -> Option<String> {
    let mut value = PWSTR::null();
    let mut length = 0_u32;
    // SAFETY: value/length are writable; on success string is CoTaskMem allocated and NUL terminated.
    let result = unsafe { attributes.GetAllocatedString(key, &mut value, &mut length) };
    if result.is_err() || value.is_null() {
        return None;
    }

    // SAFETY: GetAllocatedString returned a valid NUL-terminated string.
    let string = unsafe { value.to_string() }.unwrap_or_default();
    // SAFETY: value was allocated by GetAllocatedString; free it once.
    unsafe { CoTaskMemFree(Some(value.as_ptr().cast::<std::ffi::c_void>())) };

    if string.is_empty() {
        None
    } else {
        Some(string)
    }
}

fn error(message: &str) -> windows::core::Error {
    windows::core::Error::new(E_FAIL, message)
}
