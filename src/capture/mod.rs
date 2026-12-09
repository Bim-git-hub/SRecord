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
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11CreateDevice,
    ID3D11Device, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_NV12;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{IInspectable, Interface, factory};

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
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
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

fn error(message: &str) -> windows::core::Error {
    windows::core::Error::new(E_FAIL, message)
}
