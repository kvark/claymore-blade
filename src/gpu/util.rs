use super::*;
use std::{mem, ptr};

pub(super) fn upload_slice<T: Copy>(context: &gpu::Context, name: &str, data: &[T]) -> gpu::Buffer {
    let bytes = (data.len() * mem::size_of::<T>()) as u64;
    let buf = context.create_buffer(gpu::BufferDesc {
        name,
        size: bytes,
        memory: gpu::Memory::Shared,
    });
    unsafe {
        ptr::copy_nonoverlapping(data.as_ptr(), buf.data() as *mut T, data.len());
    }
    context.sync_buffer(buf.into(), bytes, gpu::BufferTarget::Data);
    buf
}

pub(super) fn upload_rgba(context: &gpu::Context, name: &str, width: u32, height: u32, px: &[u8]) -> GpuTex {
    upload_rgba_as(context, name, width, height, px, gpu::TextureFormat::Rgba8Unorm)
}

/// Colour art authored as on-screen sRGB bytes (the world map): sampled
/// decoded, so the sRGB swapchain encodes it back to what was painted.
pub(super) fn upload_rgba_maybe_srgb(context: &gpu::Context, name: &str, width: u32, height: u32, px: &[u8]) -> GpuTex {
    upload_rgba_as(context, name, width, height, px, gpu::TextureFormat::Rgba8UnormSrgb)
}

fn upload_rgba_as(context: &gpu::Context, name: &str, width: u32, height: u32, px: &[u8], format: gpu::TextureFormat) -> GpuTex {
    let extent = gpu::Extent {
        width,
        height,
        depth: 1,
    };
    let texture = context.create_texture(gpu::TextureDesc {
        name,
        format,
        size: extent,
        dimension: gpu::TextureDimension::D2,
        array_layer_count: 1,
        mip_level_count: 1,
        usage: gpu::TextureUsage::RESOURCE | gpu::TextureUsage::COPY,
        sample_count: 1,
        external: None,
    });
    let view = context.create_texture_view(
        texture,
        gpu::TextureViewDesc {
            name,
            format,
            dimension: gpu::ViewDimension::D2,
            subresources: &Default::default(),
        },
    );
    let upload = context.create_buffer(gpu::BufferDesc {
        name: "staging",
        size: px.len() as u64,
        memory: gpu::Memory::Upload,
    });
    unsafe {
        ptr::copy_nonoverlapping(px.as_ptr(), upload.data(), px.len());
    }
    context.sync_buffer(upload.into(), px.len() as u64, gpu::BufferTarget::Data);
    let mut encoder = context.create_command_encoder(gpu::CommandEncoderDesc {
        name: "tex-upload",
        buffer_count: 1,
        manual_barriers: false,
    });
    encoder.start();
    encoder.init_texture(texture);
    if let mut transfer = encoder.transfer("tex") {
        transfer.copy_buffer_to_texture(upload.into(), width * 4, texture.into(), extent);
    }
    let sp = context.submit(&mut encoder);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = context.wait_for(&sp, !0);
    #[cfg(target_arch = "wasm32")]
    let _ = sp;
    context.destroy_command_encoder(&mut encoder);
    context.destroy_buffer(upload);
    GpuTex { texture, view, aspect: width as f32 / height.max(1) as f32 }
}

pub(super) fn make_depth(context: &gpu::Context, size: gpu::Extent) -> (gpu::Texture, gpu::TextureView) {
    let texture = context.create_texture(gpu::TextureDesc {
        name: "depth",
        size,
        format: gpu::TextureFormat::Depth32Float,
        array_layer_count: 1,
        mip_level_count: 1,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        usage: gpu::TextureUsage::TARGET,
        external: None,
    });
    let view = context.create_texture_view(
        texture,
        gpu::TextureViewDesc {
            name: "depth",
            format: gpu::TextureFormat::Depth32Float,
            dimension: gpu::ViewDimension::D2,
            subresources: &gpu::TextureSubresources::default(),
        },
    );
    (texture, view)
}
