use super::*;
use std::{mem, ptr};

pub(super) fn loc_prop(id: &str, kind: &str) -> &'static str {
    match id {
        "doga" => "kenney/prop/well.png",
        "stora" => "kenney/prop/house.png",
        "hanel" => "kenney/prop/church.png",
        "shire" => "kenney/prop/tower.png",
        "paburo" => "kenney/prop/pine.png",
        "lacroa" => "kenney/prop/farm.png",
        "gonal" => "kenney/prop/tent.png",
        "pieta" => "kenney/prop/castle.png",
        "maw" => "kenney/prop/ruins.png",
        "sutafu" => "kenney/prop/tower.png",
        _ => match kind {
            "village" => "kenney/prop/house.png",
            "city" => "kenney/prop/church.png",
            "shrine" => "kenney/prop/tower.png",
            "wild" => "kenney/prop/pine.png",
            "keep" => "kenney/prop/castle.png",
            _ => "kenney/prop/house.png",
        },
    }
}

pub(super) fn prop_size(kind: &str) -> (f32, f32) {
    match kind {
        "city" | "keep" | "office" => (0.055, 0.07),
        "wild" => (0.04, 0.06),
        _ => (0.045, 0.055),
    }
}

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
    let extent = gpu::Extent {
        width,
        height,
        depth: 1,
    };
    let texture = context.create_texture(gpu::TextureDesc {
        name,
        format: gpu::TextureFormat::Rgba8Unorm,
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
            format: gpu::TextureFormat::Rgba8Unorm,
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
    // No CPU wait: the copy is submitted on the same queue before any frame
    // that can sample the texture, so queue order keeps it correct. The
    // staging buffer and encoder stay alive until the copy has finished
    // (retire_uploads), then they are freed.
    PENDING_UPLOADS.with(|p| p.borrow_mut().push(PendingUpload { encoder, buffer: upload, sync: sp, #[cfg(target_arch = "wasm32")] age: 0 }));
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

struct PendingUpload {
    encoder: gpu::CommandEncoder,
    buffer: gpu::Buffer,
    sync: gpu::SyncPoint,
    /// Frames this upload has waited in the pending list (wasm only).
    #[cfg(target_arch = "wasm32")]
    age: u32,
}

thread_local! {
    static PENDING_UPLOADS: std::cell::RefCell<Vec<PendingUpload>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Free staging buffers of uploads whose copy the GPU has finished.
/// Native polls with a zero timeout (never blocks). Wasm has no fences, and
/// Blade's GLES backend deletes the GL buffer immediately in destroy_buffer
/// without tracking submitted work, so wasm keeps each upload's staging
/// buffer and encoder for WASM_UPLOAD_KEEP_FRAMES frames after submit
/// before freeing them. Call once per frame.
/// Frames a wasm upload's staging buffer and encoder stay alive after submit.
#[cfg(target_arch = "wasm32")]
const WASM_UPLOAD_KEEP_FRAMES: u32 = 3;

pub(super) fn retire_uploads(context: &gpu::Context) {
    PENDING_UPLOADS.with(|p| {
        let mut p = p.borrow_mut();
        let mut keep = Vec::new();
        for mut u in p.drain(..) {
            #[cfg(not(target_arch = "wasm32"))]
            let done = matches!(context.wait_for(&u.sync, 0), Ok(true));
            #[cfg(target_arch = "wasm32")]
            let done = {
                let _ = (&context, &u.sync);
                u.age += 1;
                u.age >= WASM_UPLOAD_KEEP_FRAMES
            };
            if done {
                context.destroy_command_encoder(&mut u.encoder);
                context.destroy_buffer(u.buffer);
            } else {
                keep.push(u);
            }
        }
        *p = keep;
    });
}

/// Wait for and free every pending upload (shutdown).
pub(super) fn finish_uploads(context: &gpu::Context) {
    PENDING_UPLOADS.with(|p| {
        for mut u in p.borrow_mut().drain(..) {
            #[cfg(not(target_arch = "wasm32"))]
            let _ = context.wait_for(&u.sync, !0);
            #[cfg(target_arch = "wasm32")]
            let _ = &context;
            context.destroy_command_encoder(&mut u.encoder);
            context.destroy_buffer(u.buffer);
        }
    });
}
