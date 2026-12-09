use windows::Win32::Foundation::{E_FAIL, RECT};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, D3D11_VIDEO_PROCESSOR_CONTENT_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
    D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device,
    ID3D11Multithread, ID3D11Resource, ID3D11Texture2D, ID3D11VideoContext, ID3D11VideoDevice,
    ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator, ID3D11VideoProcessorInputView,
    ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC,
};
use windows::core::Interface;

pub const OUTPUT_WIDTH: u32 = 1280;
pub const OUTPUT_HEIGHT: u32 = 720;

pub struct Nv12Converter {
    video_device: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    output_texture: ID3D11Texture2D,
    output_view: ID3D11VideoProcessorOutputView,
    input_width: u32,
    input_height: u32,
    frame_index: u32,
}

impl Nv12Converter {
    pub fn new(
        device: &ID3D11Device,
        input_width: u32,
        input_height: u32,
    ) -> windows::core::Result<Self> {
        if input_width == 0 || input_height == 0 {
            return Err(error("Input video punya ukuran tidak valid"));
        }

        let context = unsafe { device.GetImmediateContext()? };
        let video_device: ID3D11VideoDevice = device.cast()?;
        let video_context: ID3D11VideoContext = context.cast()?;
        let multithread: ID3D11Multithread = device.cast()?;
        // SAFETY: multithread protection can be enabled on any valid D3D11 device.
        let _ = unsafe { multithread.SetMultithreadProtected(true) };

        let frame_rate = DXGI_RATIONAL {
            Numerator: 30,
            Denominator: 1,
        };
        let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: frame_rate,
            InputWidth: input_width,
            InputHeight: input_height,
            OutputFrameRate: frame_rate,
            OutputWidth: OUTPUT_WIDTH,
            OutputHeight: OUTPUT_HEIGHT,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };

        // SAFETY: content_desc is valid for the duration of the call.
        let enumerator = unsafe { video_device.CreateVideoProcessorEnumerator(&content_desc)? };
        // SAFETY: enumerator was created by this video device; rate conversion index 0 is always available.
        let processor = unsafe { video_device.CreateVideoProcessor(&enumerator, 0)? };

        let output_desc = D3D11_TEXTURE2D_DESC {
            Width: OUTPUT_WIDTH,
            Height: OUTPUT_HEIGHT,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut output_texture = None::<ID3D11Texture2D>;
        // SAFETY: output_desc is valid; no initial data; output pointer is writable.
        unsafe { device.CreateTexture2D(&output_desc, None, Some(&mut output_texture as *mut _))? };
        let output_texture = match output_texture {
            Some(output_texture) => output_texture,
            None => return Err(error("CreateTexture2D tidak mengembalikan output NV12")),
        };
        let output_resource: ID3D11Resource = output_texture.cast()?;
        let mut output_view = None::<ID3D11VideoProcessorOutputView>;
        let output_view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };

        // SAFETY: output resource/desc are valid; output pointer is writable; output view was checked for render target.
        unsafe {
            video_device.CreateVideoProcessorOutputView(
                &output_resource,
                &enumerator,
                &output_view_desc,
                Some(&mut output_view as *mut _),
            )?;
        }
        let output_view = match output_view {
            Some(output_view) => output_view,
            None => {
                return Err(error(
                    "CreateVideoProcessorOutputView tidak mengembalikan view",
                ));
            }
        };

        let source_rect = RECT {
            left: 0,
            top: 0,
            right: i32::try_from(input_width).unwrap_or(i32::MAX),
            bottom: i32::try_from(input_height).unwrap_or(i32::MAX),
        };
        let destination_rect = fit_rect(input_width, input_height, OUTPUT_WIDTH, OUTPUT_HEIGHT);
        let output_rect = RECT {
            left: 0,
            top: 0,
            right: OUTPUT_WIDTH as i32,
            bottom: OUTPUT_HEIGHT as i32,
        };

        // SAFETY: processor/rectangles are valid; source and destination rectangles preserve aspect ratio.
        unsafe {
            video_context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            video_context.VideoProcessorSetStreamSourceRect(
                &processor,
                0,
                true,
                Some(std::ptr::from_ref(&source_rect)),
            );
            video_context.VideoProcessorSetStreamDestRect(
                &processor,
                0,
                true,
                Some(std::ptr::from_ref(&destination_rect)),
            );
            video_context.VideoProcessorSetOutputTargetRect(
                &processor,
                true,
                Some(std::ptr::from_ref(&output_rect)),
            );
        }

        Ok(Self {
            video_device,
            video_context,
            enumerator,
            processor,
            output_texture,
            output_view,
            input_width,
            input_height,
            frame_index: 0,
        })
    }

    pub fn convert_bgra(
        &mut self,
        input_texture: &ID3D11Texture2D,
    ) -> windows::core::Result<&ID3D11Texture2D> {
        let mut input_desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: input_desc is writable; input_texture is a valid D3D11 texture.
        unsafe { input_texture.GetDesc(&mut input_desc) };

        if input_desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Err(error("Input harus DXGI_FORMAT_B8G8R8A8_UNORM (BGRA)"));
        }
        if input_desc.Width != self.input_width || input_desc.Height != self.input_height {
            return Err(error("Ukuran input berubah; recreate converter"));
        }
        if input_desc.SampleDesc.Count != 1 {
            return Err(error("Input multisample tidak didukung"));
        }

        let input_resource: ID3D11Resource = input_texture.cast()?;
        let input_view_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let mut input_view = None::<ID3D11VideoProcessorInputView>;
        // SAFETY: input resource/desc are valid; output pointer is writable; no CPU access is requested.
        unsafe {
            self.video_device.CreateVideoProcessorInputView(
                &input_resource,
                &self.enumerator,
                &input_view_desc,
                Some(&mut input_view as *mut _),
            )?;
        }
        let input_view = match input_view {
            Some(input_view) => input_view,
            None => {
                return Err(error(
                    "CreateVideoProcessorInputView tidak mengembalikan view",
                ));
            }
        };

        let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: std::mem::ManuallyDrop::new(Some(input_view.clone())),
            ..Default::default()
        };

        // SAFETY: stream holds a live input view; output view/processor are valid; rectangles were configured.
        let result = unsafe {
            self.video_context.VideoProcessorBlt(
                &self.processor,
                &self.output_view,
                self.frame_index,
                std::slice::from_ref(&stream),
            )
        };
        // SAFETY: stream.pInputSurface owns one cloned COM reference inserted above; release it after VideoProcessorBlt.
        unsafe { std::mem::ManuallyDrop::drop(&mut stream.pInputSurface) };

        result?;
        self.frame_index = self.frame_index.wrapping_add(1);
        Ok(&self.output_texture)
    }
}

pub fn fit_rect(
    source_width: u32,
    source_height: u32,
    output_width: u32,
    output_height: u32,
) -> RECT {
    let source_width = source_width.max(1);
    let source_height = source_height.max(1);
    let output_width = output_width.max(1);
    let output_height = output_height.max(1);

    let scale = (output_width as f64 / source_width as f64)
        .min(output_height as f64 / source_height as f64);
    let fit_width = ((source_width as f64 * scale).round() as i32).clamp(1, output_width as i32);
    let fit_height = ((source_height as f64 * scale).round() as i32).clamp(1, output_height as i32);
    let output_width = output_width as i32;
    let output_height = output_height as i32;
    let left = (output_width - fit_width) / 2;
    let top = (output_height - fit_height) / 2;

    RECT {
        left,
        top,
        right: left + fit_width,
        bottom: top + fit_height,
    }
}

fn error(message: &str) -> windows::core::Error {
    windows::core::Error::new(E_FAIL, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_rect_preserves_aspect_ratio_and_centers() {
        let rect = fit_rect(1024, 768, OUTPUT_WIDTH, OUTPUT_HEIGHT);
        assert_eq!(rect.left, 160);
        assert_eq!(rect.top, 0);
        assert_eq!(rect.right, 1120);
        assert_eq!(rect.bottom, 720);
    }

    #[test]
    fn fit_rect_letterboxes_and_pillarboxes() {
        let widescreen = fit_rect(1920, 1080, OUTPUT_WIDTH, OUTPUT_HEIGHT);
        assert_eq!((widescreen.left, widescreen.top), (0, 0));
        assert_eq!((widescreen.right, widescreen.bottom), (1280, 720));

        let square = fit_rect(800, 800, OUTPUT_WIDTH, OUTPUT_HEIGHT);
        assert_eq!((square.left, square.top), (280, 0));
        assert_eq!((square.right, square.bottom), (1000, 720));
    }
}
