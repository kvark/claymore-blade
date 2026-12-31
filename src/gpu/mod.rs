//! Blade-graphics hunt view. Same path on Vulkan/Metal/GLES and WebGL2.

#![allow(irrefutable_let_patterns)]

use crate::catalog::{ENCOUNTERS, ENEMIES, LOCATIONS, WARRIORS};
use crate::combat::{core_hex, current_unit, CombatState, Side, Terrain};
use crate::font;
use crate::game::{Game, Mode};
use crate::hud;
use crate::io::{load_rgba, shader_source};
use crate::iso::{
    axial_to_world_yaw, board_depth_origin_scale, board_ground_height, board_ground_world, board_size,
    board_tile_world, BOARD_PRISM_POSE, camera_origin,
    rotate_yaw, terrain_height, world_to_iso,
};
use crate::prism::unit_hex_prism;
use crate::world::clock_label;
use blade_graphics as gpu;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;


/// Dark metal plate tint for Kenney UI buttons (ink #0b0a09 family).
const INK_PLATE: [f32; 4] = [0.08, 0.06, 0.05, 1.0];
/// Ash type #ebe4d6 for button labels.
const ASH_TYPE: [f32; 4] = [0.922, 0.894, 0.839, 1.0];
/// Steel #c8ccd4 for hot/selected overlays (never gold).
const STEEL: [f32; 4] = [0.784, 0.800, 0.831, 1.0];
const BLOOD: [f32; 4] = [0.72, 0.18, 0.14, 1.0];

const KENNEY: &[&str] = &[
    "kenney/ui/button.png",
    "kenney/ui/button-line.png",
    "kenney/ui/button-red.png",
    "kenney/ui/button-brown.png",
    "kenney/ui/button-grey.png",
    "kenney/ui/bar.png",
    "kenney/ui/bar-fill.png",
    "kenney/ui/panel.png",
    "kenney/ui/panel-brown.png",
    "kenney/ui/banner.png",
    "kenney/ui/hex.png",
    "kenney/ui/hex-move.png",
    "kenney/ui/hex-hit.png",
    "kenney/ui/divider.png",
    "kenney/fx/slash.png",
    "kenney/fx/slash2.png",
    "kenney/fx/spark.png",
    "kenney/fx/smoke.png",
    "kenney/fx/magic.png",
    "kenney/fx/circle.png",
    "kenney/fx/star.png",
    "kenney/fx/dust.png",
    "kenney/fx/flame.png",
    "kenney/fx/light.png",
    "kenney/fx/twirl.png",
    "kenney/fx/scorch.png",
    "kenney/prop/house.png",
    "kenney/prop/ruins.png",
    "kenney/prop/church.png",
    "kenney/prop/castle.png",
    "kenney/prop/tower.png",
    "kenney/prop/farm.png",
    "kenney/prop/pine.png",
    "kenney/prop/pine-small.png",
    "kenney/prop/banner.png",
    "kenney/prop/well.png",
    "kenney/prop/brick.png",
    "kenney/prop/rock.png",
    "kenney/prop/tent.png",
    "kenney/prop/roof.png",
    "kenney/iso/chest.png",
    "kenney/iso/barrel.png",
    "kenney/iso/ruin-floor.png",
    "kenney/iso/column.png",
    "kenney/iso/planks.png",
    "kenney/prompt/w.png",
    "kenney/prompt/a.png",
    "kenney/prompt/s.png",
    "kenney/prompt/d.png",
    "kenney/prompt/space.png",
    "kenney/prompt/esc.png",
    "kenney/prompt/1.png",
    "kenney/prompt/2.png",
    "kenney/prompt/3.png",
    "kenney/prompt/mouse.png",
    "kenney/rune/mark.png",
    "kenney/rune/brand.png",
    "kenney/cursor/target.png",
];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HuntGlobals {
    origin_zoom: [f32; 4],
    screen: [f32; 4],
    depth_origin_scale: [f32; 4],
    light_dir: [f32; 4],
    lamp0: [f32; 4],
    lamp0c: [f32; 4],
    lamp1: [f32; 4],
    lamp1c: [f32; 4],
    /// C4 torch pool: world x, z, radius, strength (0 = off: no torch, no vignette).
    torch: [f32; 4],
}

#[derive(blade_macros::ShaderData)]
struct HuntFrame {
    globals: HuntGlobals,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HuntLocal {
    world: [f32; 4],
    color: [f32; 4],
    pose: [f32; 4],
    /// Rim light: rgb tint, w = strength (0 = off). Grazing normals on the
    /// silhouette pick it up so yoma read as heavy, wet mass on dark boards.
    rim: [f32; 4],
    /// Material kind, seed, clearing radius (tiles), tile size (world units).
    mat: [f32; 4],
    joints: [[f32; 12]; 8],
}

/// `HuntLocal::rim` for every draw that does not want a silhouette rim.
pub(super) const NO_RIM: [f32; 4] = [0.0; 4];

#[derive(blade_macros::ShaderData)]
struct HuntDraw {
    locals: HuntLocal,
}

#[derive(Clone, Copy, blade_macros::Vertex)]
struct MeshVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    joints: u32,
    weights: u32,
    /// Packed albedo multiplier (rgb) + metal (a); see warrior::PLAIN.
    color: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FlatGlobals {
    pad: [f32; 4],
}

#[derive(blade_macros::ShaderData)]
struct FlatFrame {
    globals: FlatGlobals,
    sprite_texture: gpu::TextureView,
    sprite_sampler: gpu::Sampler,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FlatLocal {
    pos_size: [f32; 4],
    uv_rect: [f32; 4],
    tint: [f32; 4],
    /// C2 screentone (pitch px, strength, edge band, aspect); zero = plain.
    tone: [f32; 4],
}

#[derive(blade_macros::ShaderData)]
struct FlatDraw {
    locals: FlatLocal,
}

#[derive(Clone, Copy, blade_macros::Vertex)]
struct QuadVertex {
    pos: [f32; 2],
}

struct GpuTex {
    texture: gpu::Texture,
    view: gpu::TextureView,
    aspect: f32,
}

/// One uploaded warrior look: buffer + sheathed / drawn vertex ranges.
#[derive(Clone, Copy)]
pub(super) struct WarriorGpu {
    pub id: &'static str,
    pub buf: gpu::Buffer,
    pub sheathed: (u32, u32),
    pub drawn: (u32, u32),
}

pub struct Renderer {
    hunt: gpu::RenderPipeline,
    flat: gpu::RenderPipeline,
    prism: gpu::Buffer,
    prism_count: u32,
    fighter: gpu::Buffer,
    fighter_count: u32,
    /// Archive hero (vika) — Clare / player fighters. Falls back to procedural fighter.
    vika: Option<(gpu::Buffer, u32)>,
    /// Archive monster (valefor) — yoma / enemies.
    valefor: Option<(gpu::Buffer, u32)>,
    /// Procedural Claymore warriors (Clare and the party), see warrior.rs.
    warriors: Vec<WarriorGpu>,
    quad: gpu::Buffer,
    sampler: gpu::Sampler,
    pixel: gpu::Sampler,
    white: GpuTex,
    font: GpuTex,
    images: HashMap<String, GpuTex>,
    /// Pending background bake of the cut-in art (None once uploaded).
    ink_bake: Option<crate::inkart::Bake>,
    depth: gpu::Texture,
    depth_view: gpu::TextureView,
    screen: gpu::Extent,
    format: gpu::TextureFormat,
    /// Terrain kit props (crate::terrain): one buffer, per-prop ranges.
    kit: gpu::Buffer,
    kit_ranges: [(u32, u32); crate::terrain::PROPS.len()],
    /// Inked portraits baking in the background (crate::portrait_art).
    portraits: portrait_art::PortraitArt,
}

mod util;
mod create;
mod frame;
mod board;
mod nest;
mod chrome;
mod title_intro;
mod world_town;
pub(crate) use world_town::poll_map_art;
mod combat_ui;
pub(crate) use combat_ui::unit_card;
#[cfg(test)]
pub(crate) use combat_ui::queue_ids;
mod panels;
mod portrait_art;
mod blit;
mod backdrop;
mod cutin_art;
