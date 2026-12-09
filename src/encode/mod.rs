use std::ffi::c_void;

use windows::Win32::Media::MediaFoundation::{
    IMFActivate, MF_VERSION, MFMediaType_Video, MFSTARTUP_FULL, MFShutdown, MFStartup,
    MFT_CATEGORY_VIDEO_ENCODER, MFT_ENUM_FLAG_HARDWARE, MFT_ENUM_FLAG_SORTANDFILTER,
    MFT_FRIENDLY_NAME_Attribute, MFT_REGISTER_TYPE_INFO, MFTEnumEx, MFVideoFormat_H264,
};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::PWSTR;

pub fn first_h264_hardware_encoder_name() -> windows::core::Result<Option<String>> {
    // SAFETY: The process has not initialized COM; initializing and uninitializing are paired.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };

    let result = with_media_foundation();
    // SAFETY: CoInitializeEx succeeded on this thread; no COM calls remain after this point.
    unsafe { CoUninitialize() };
    result
}

fn with_media_foundation() -> windows::core::Result<Option<String>> {
    // SAFETY: Media Foundation startup and shutdown are paired on this thread.
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL)? };

    let result = enumerate_h264_hardware();
    // SAFETY: MFStartup succeeded; shutdown is called after enumeration has released its resources.
    let shutdown_result = unsafe { MFShutdown() };

    match result {
        Err(error) => Err(error),
        Ok(name) => {
            shutdown_result?;
            Ok(name)
        }
    }
}

fn enumerate_h264_hardware() -> windows::core::Result<Option<String>> {
    let output_type = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let mut activations: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0_u32;

    // SAFETY: output_type outlives the call; activations/count are writable; output matching uses H.264 video.
    let enum_result = unsafe {
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            None,
            Some(&output_type as *const MFT_REGISTER_TYPE_INFO),
            &mut activations,
            &mut count,
        )
    };

    let mut name = None;

    if enum_result.is_ok() && !activations.is_null() {
        for index in 0..count as usize {
            // SAFETY: MFTEnumEx returned count readable activation slots; taking moves ownership for release.
            let activation = unsafe { (*activations.add(index)).take() };

            if name.is_none()
                && let Some(activation) = &activation
            {
                name = read_friendly_name(activation)
                    .ok()
                    .filter(|value| !value.is_empty());
            }
        }
    }

    if !activations.is_null() {
        // SAFETY: MFTEnumEx allocated the array with CoTaskMem; all entries were taken and are released.
        unsafe { CoTaskMemFree(Some(activations.cast::<c_void>())) };
    }

    enum_result?;
    Ok(name)
}

fn read_friendly_name(activation: &IMFActivate) -> windows::core::Result<String> {
    let mut value = PWSTR::null();
    let mut length = 0_u32;

    // SAFETY: activation is valid; value/length are writable; success returns CoTaskMem string to free.
    unsafe {
        activation.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut value, &mut length)?
    };

    if value.is_null() {
        return Ok(String::new());
    }

    // SAFETY: GetAllocatedString returned a NUL-terminated string valid until CoTaskMemFree.
    let name = unsafe { value.to_string() }.unwrap_or_default();

    // SAFETY: value was allocated by GetAllocatedString; free it exactly once.
    unsafe { CoTaskMemFree(Some(value.as_ptr().cast::<c_void>())) };
    Ok(name)
}
