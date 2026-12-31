use super::*;
use crate::skel::{archive_joint_palette, identity_palette, joint_palette, pose_fighter, PoseInput};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum UnitLayer {
    All,
    BehindInk,
    Heroes,
}

impl Renderer {
    /// One hunt pass: the nest + board cells (`units == false`), or the
    /// fighters (`units == true`). Fighters go in a second pass, after the
    /// flat move / threat hex overlays, so those never wash over a body.
    pub(super) fn draw_board(
        &self,
        pass: &mut gpu::RenderCommandEncoder,
        combat: &CombatState,
        game: &Game,
        w: f32,
        h: f32,
        units: bool,
    ) {
        self.draw_board_layer(pass, combat, game, w, h, units, UnitLayer::All);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_board_layer(
        &self,
        pass: &mut gpu::RenderCommandEncoder,
        combat: &CombatState,
        game: &Game,
        w: f32,
        h: f32,
        units: bool,
        layer: UnitLayer,
    ) {
        let size = board_size(combat.cols, combat.rows, w, h);
        let pan = Self::pan(game, w, h);
        let zoom = game.view_camera().1;
        let yaw = game.ui.yaw;
        let (ox, oy) = camera_origin(combat.cols, combat.rows, size, w, h, pan, zoom, yaw);
        let (lx, lz) = rotate_yaw(0.55, -0.15, yaw);
        let actor = current_unit(combat);
        let (lamp0, lamp0c, lamp1, lamp1c) = combat_lamps(combat, actor, size, yaw, game);
        let mut rc = pass.with(&self.hunt);
        rc.bind(
            0,
            &HuntFrame {
                globals: HuntGlobals {
                    origin_zoom: [ox, oy, zoom, 0.0],
                    screen: [w, h, game.fx.time, crate::terrain::biome_for(&combat.id).code()],
                    depth_origin_scale: board_depth_origin_scale(combat.cols, combat.rows, size, yaw),
                    light_dir: [lx, 0.72, lz, 0.0],
                    lamp0,
                    lamp0c,
                    lamp1,
                    lamp1c,
                    torch: {
                        let [x, z, r, s] = nest::torch(combat, size, yaw);
                        [x, z, r * nest::torch_flicker(game.fx.time), s]
                    },
                },
            },
        );
        rc.bind_vertex(0, self.prism.into());
        if units {
            self.draw_units(&mut rc, combat, game, size, yaw, layer);
            return;
        }
        self.draw_nest(&mut rc, combat, size, yaw);
        // Dark ground under the prism grid so gaps / lavapipe void do not read as pure black.
        // One plinth per terrain cell, placed exactly like the tiles, so the ground
        // follows the board's footprint at every yaw instead of a separately sized plate.
        let [px, py, pz] = BOARD_PRISM_POSE;
        for (hex, _) in &combat.terrain {
            rc.bind(
                1,
                &HuntDraw {
                    locals: HuntLocal {
                        world: board_ground_world(*hex, size, yaw),
                        color: [0.05, 0.045, 0.04, board_ground_height(size)],
                        pose: [px, py, pz, 0.04],
                        rim: NO_RIM,
                        mat: nest::material(nest::MAT_ROCK, size, combat, nest::PLINTH_SEED),
                        joints: identity_palette(),
                    },
                },
            );
            rc.draw(0, self.prism_count, 0, 1);
        }
        let preview = game.preview_zone();
        let threat = game.threat_zone();
        let skill_on = game.ui.selected_skill.is_some();
        for (hex, terrain) in &combat.terrain {
            let height = terrain_height(*terrain, size);
            let mut color = terrain_tint(*terrain);
            if preview.iter().any(|h| h.q == hex.q && h.r == hex.r) {
                color = if skill_on {
                    [0.26, 0.10, 0.09]
                } else {
                    [0.18, 0.22, 0.13]
                };
            }
            // Enemy claw tell — blood/danger, not gold (overrides move tint).
            if threat.iter().any(|h| h.q == hex.q && h.r == hex.r) {
                color = [0.36, 0.07, 0.09];
            }
            if game.ui.hover == Some(*hex) {
                color = [0.34, 0.32, 0.28]; // dust/ash, not gold
            }
            rc.bind(
                1,
                &HuntDraw {
                    locals: HuntLocal {
                        world: board_tile_world(*hex, size, yaw),
                        color: [color[0], color[1], color[2], height.max(0.04)],
                        // Unlit albedo lift so terrain hue survives Lavapipe + actor lamps.
                        pose: [px, py, pz, 0.07],
                        rim: NO_RIM,
                        mat: nest::terrain_tile_material(*terrain, *hex, size, combat),
                        joints: identity_palette(),
                    },
                },
            );
            rc.draw(0, self.prism_count, 0, 1);
        }
    }

    fn draw_units(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        combat: &CombatState,
        game: &Game,
        size: f32,
        yaw: u8,
        layer: UnitLayer,
    ) {
        let actor = current_unit(combat);
        let t = game.fx.visual_time();
        let hurt = game.fx.hitstop > 0.0 || game.fx.flash > 0.0;
        for u in &combat.units {
            if u.dead {
                continue;
            }
            let hero = u.side == Side::Player;
            if (layer == UnitLayer::Heroes && !hero) || (layer == UnitLayer::BehindInk && hero) {
                continue;
            }
            let cell = core_hex(u);
            let (mut x, mut z, glide_from) = glide_world(game, &u.id, cell, size, yaw);
            // Feet stay on the hex tops mid-glide (eased between the two heights).
            let ground_at = |c: crate::hex::Axial| {
                combat
                    .terrain
                    .iter()
                    .find(|(h, _)| *h == c)
                    .map(|(_, tr)| terrain_height(*tr, size).max(0.0))
                    .unwrap_or(0.0)
            };
            let ground = match glide_from {
                Some((from, k)) => ground_at(from) + (ground_at(cell) - ground_at(from)) * k,
                None => ground_at(cell),
            };
            let acting = actor.map(|a| a.id == u.id).unwrap_or(false);
            let (clip, clip_u) = game.fx.clip_of_visual(&u.id);
            // Render-only impact shudder during hit-stop on a recoiling unit.
            if game.fx.hitstop > 0.0 && clip == crate::fx::FightClip::Hurt {
                let jitter = if ((game.fx.wall * 90.0) as i32) % 2 == 0 { 1.0 } else { -1.0 };
                let amp = size * 0.045;
                x += jitter * amp;
                z -= jitter * amp * 0.6;
            }
            // Render-only directional flinch away from the attacker.
            if let Some((d, _)) = game.fx.flinch_of(&u.id) {
                let (dx, dz) = crate::iso::rotate_yaw(d[0], d[1], yaw);
                x += dx * size;
                z += dz * size;
            }
            let unit_size = size * figure_size(&u.template_id);
            let glow = ((u.trans as f32) / 100.0).clamp(0.0, 1.0) * 0.55
                + if acting { 0.25 } else { 0.0 };
            // Clare and the party: the procedural Claymore warrior (warrior.rs).
            if let Some(w) = warrior_for(self, &u.template_id, u.side) {
                let kind = warrior_kind(&u.template_id);
                let face = (u.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
                    + (yaw as f32) * std::f32::consts::FRAC_PI_2
                    + std::f32::consts::PI;
                let scale = unit_size * WARRIOR_SCALE;
                let body = archive_body(kind);
                let pose_in = PoseInput {
                    x,
                    z,
                    size: unit_size,
                    facing: u.facing,
                    cam_yaw: yaw,
                    time: t
                        + (u.id.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) as f32) * 0.07,
                    color: u.color,
                    side: u.side,
                    acting,
                    hurt: hurt && acting,
                    trans: u.trans,
                    clip,
                    clip_u,
                };
                let [cr, cg, cb] = WARRIOR_TINT;
                let yoki = if u.template_id == "clare" {
                    game.fx.yoki_release(&u.id, u.max_hp)
                } else {
                    0.0
                };
                let locals = HuntLocal {
                    world: [x, ground, z, scale * WARRIOR_WIDTH],
                    color: [cr, cg, cb, scale],
                    pose: [face.cos(), face.sin(), 0.0, if yoki > 0.001 { -yoki } else { 0.0 }],
                    rim: [body.rim[0], body.rim[1], body.rim[2], body.rim[3].min(WARRIOR_RIM_MAX)],
                    mat: [0.0, 0.0, WARRIOR_KEEP_ALBEDO, 0.0],
                    joints: crate::warrior::warrior_palette(&pose_in),
                };
                let (first, count) = if crate::warrior::blade_drawn(acting, clip) {
                    w.drawn
                } else {
                    w.sheathed
                };
                rc.bind_vertex(0, w.buf.into());
                let hull = nest::ink_hull_px(locals, nest::hull_px(&u.template_id, u.side));
                if yoki > 0.001 {
                    let flick = 0.85 + 0.15 * (game.fx.wall * 14.0).sin();
                    let mut aura = nest::ink_hull_px(locals, 1.3 + 4.8 * yoki * flick);
                    // Sit behind the body so only a faint rim survives.
                    aura.mat[2] = 0.02;
                    aura.mat[3] = 0.2;
                    aura.rim = [0.95, 0.68, 0.18, yoki];
                    rc.bind(1, &HuntDraw { locals: aura });
                    rc.draw(first, count, 0, 1);
                }
                for locals in [locals, hull] {
                    rc.bind(1, &HuntDraw { locals });
                    rc.draw(first, count, 0, 1);
                }
                rc.bind_vertex(0, self.prism.into());
                continue;
            }
            // Original procedural Yoma monster (yoma.rs) for common & Long Yoma.
            if let Some(y) = yoma_for(self, &u.template_id, u.side) {
                // Per-type look: Long Yoma stretch, common yoma hulk or skitter.
                let y = self
                    .warriors
                    .iter()
                    .find(|w| w.id == crate::yoma::variant_mesh(&u.template_id, &u.id))
                    .unwrap_or(y);
                let face = (u.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
                    + (yaw as f32) * std::f32::consts::FRAC_PI_2
                    + std::f32::consts::PI;
                let scale = unit_size * YOMA_PROC_SCALE * unit_tier_scale(&u.template_id, u.side);
                let body = archive_body(ArchiveKind::Valefor);
                let pose_in = PoseInput {
                    x,
                    z,
                    size: unit_size,
                    facing: u.facing,
                    cam_yaw: yaw,
                    time: t
                        + (u.id.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) as f32) * 0.07,
                    color: u.color,
                    side: u.side,
                    acting,
                    hurt: hurt && acting,
                    trans: u.trans,
                    clip,
                    clip_u,
                };
                let [cr, cg, cb] = WARRIOR_TINT;
                let locals = HuntLocal {
                    world: [x, ground, z, scale * YOMA_PROC_WIDTH],
                    color: [cr, cg, cb, scale],
                    pose: [face.cos(), face.sin(), 0.0, 0.05 + glow * 0.3],
                    rim: body.rim,
                    mat: [0.0, nest::YOMA_TOON, WARRIOR_KEEP_ALBEDO, 0.0],
                    joints: crate::yoma::yoma_palette(&pose_in),
                };
                let (first, count) = y.drawn;
                rc.bind_vertex(0, y.buf.into());
                let hull = nest::ink_hull_px(locals, nest::hull_px(&u.template_id, u.side));
                for locals in [locals, hull] {
                    rc.bind(1, &HuntDraw { locals });
                    rc.draw(first, count, 0, 1);
                }
                rc.bind_vertex(0, self.prism.into());
                continue;
            }
            // Original procedural bosses (boss.rs): Ophelia and the worm.
            if let Some(boss) = boss_for(self, &u.template_id, u.side) {
                let face = (u.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
                    + (yaw as f32) * std::f32::consts::FRAC_PI_2
                    + std::f32::consts::PI;
                let scale = unit_size * BOSS_PROC_SCALE * unit_tier_scale(&u.template_id, u.side);
                let body = archive_body(ArchiveKind::Valefor);
                let pose_in = PoseInput {
                    x,
                    z,
                    size: unit_size,
                    facing: u.facing,
                    cam_yaw: yaw,
                    time: t
                        + (u.id.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) as f32) * 0.07,
                    color: u.color,
                    side: u.side,
                    acting,
                    hurt: hurt && acting,
                    trans: u.trans,
                    clip,
                    clip_u,
                };
                let joints = if u.template_id == "worm" {
                    crate::boss::worm_palette(&pose_in)
                } else {
                    crate::boss::ophelia_palette(&pose_in)
                };
                let locals = HuntLocal {
                    world: [x, ground, z, scale * BOSS_PROC_WIDTH],
                    color: [1.0, 1.0, 1.0, scale],
                    pose: [face.cos(), face.sin(), 0.0, 0.04 + glow * 0.2],
                    rim: body.rim,
                    mat: [0.0, nest::YOMA_TOON, WARRIOR_KEEP_ALBEDO, 0.0],
                    joints,
                };
                let (first, count) = boss.drawn;
                rc.bind_vertex(0, boss.buf.into());
                let hull = nest::ink_hull_px(locals, nest::hull_px(&u.template_id, u.side));
                for locals in [locals, hull] {
                    rc.bind(1, &HuntDraw { locals });
                    rc.draw(first, count, 0, 1);
                }
                rc.bind_vertex(0, self.prism.into());
                continue;
            }
            // Remaining archive meshes (player fallbacks). Enemies no longer use valefor.
            let archive = archive_mesh_for(self, &u.template_id, u.side);
            if let Some((kind, buf, count)) = archive {
                let face = (u.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
                    + (yaw as f32) * std::f32::consts::FRAC_PI_2;
                // Models face +Z in Blender export; nudge so they look along hex facing.
                let face = face + std::f32::consts::PI;
                // Vika is a slim humanoid (XZ ~0.72); scale up so body reads at hex size.
                // Valefor (yoma) was 0.9 and read tiny at default zoom.
                let scale = unit_size * archive_scale_mul(kind) * unit_tier_scale(&u.template_id, u.side);
                let body = archive_body(kind);
                let [cr, cg, cb] = archive_tint(kind, u.color);
                let mesh_glow = glow + body.glow;
                // Drive archive skin with the same fight clips as procedural bones
                // (idle bob / Cut swing / hurt flinch) via hunt.wgsl's 8-joint palette.
                let pose_in = PoseInput {
                    x,
                    z,
                    size: unit_size,
                    facing: u.facing,
                    cam_yaw: yaw,
                    time: t
                        + (u.id.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) as f32) * 0.07,
                    color: u.color,
                    side: u.side,
                    acting,
                    hurt: hurt && acting,
                    trans: u.trans,
                    clip,
                    clip_u,
                };
                rc.bind_vertex(0, buf.into());
                let locals = HuntLocal {
                    world: [x, ground, z, scale * body.width],
                    color: [cr, cg, cb, scale],
                    pose: [face.cos(), face.sin(), 0.0, mesh_glow],
                    rim: body.rim,
                    mat: [0.0, if kind == ArchiveKind::Valefor { nest::YOMA_TOON } else { 0.0 }, 0.0, 0.0],
                    joints: archive_joint_palette(&pose_in),
                };
                let hull = nest::ink_hull_px(locals, nest::hull_px(&u.template_id, u.side));
                for locals in [locals, hull] {
                    rc.bind(1, &HuntDraw { locals });
                    rc.draw(0, count, 0, 1);
                }
            } else {
                let bones = pose_fighter(&PoseInput {
                    x,
                    z,
                    size: unit_size,
                    facing: u.facing,
                    cam_yaw: yaw,
                    time: t
                        + (u.id.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) as f32) * 0.07,
                    color: u.color,
                    side: u.side,
                    acting,
                    hurt: hurt && acting,
                    trans: u.trans,
                    clip,
                    clip_u,
                });
                let glow = bones[1].glow;
                rc.bind_vertex(0, self.fighter.into());
                let locals = HuntLocal {
                    world: [0.0, 0.0, 0.0, 1.0],
                    color: [u.color[0], u.color[1], u.color[2], 1.0],
                    pose: [1.0, 0.0, 0.0, glow],
                    rim: NO_RIM,
                    mat: [0.0; 4],
                    joints: joint_palette(&bones),
                };
                for locals in [locals, nest::ink_hull(locals)] {
                    rc.bind(1, &HuntDraw { locals });
                    rc.draw(0, self.fighter_count, 0, 1);
                }
            }
            rc.bind_vertex(0, self.prism.into());
        }
        // Render-only enemy deaths: stagger, split along the cut into two
        // halves, then an ink dissolve into the ground. The rules already
        // removed the unit; this only draws what is left of it.
        let corpses = if layer == UnitLayer::Heroes { &[][..] } else { &game.fx.corpses[..] };
        for corpse in corpses {
            let u = combat.units.iter().find(|u| u.id == corpse.id);
            let template_id = corpse.template_id.as_str();
            let mesh_id = crate::yoma::variant_mesh(template_id, &corpse.id);
            let mesh = self.warriors.iter().find(|w| w.id == mesh_id);
            let boss = match template_id {
                "ophelia" | "worm" => self.warriors.iter().find(|w| w.id == template_id),
                _ => None,
            };
            let Some(m) = mesh.or(boss) else { continue };
            let is_yoma = mesh.is_some() && matches!(template_id, "yoma" | "yoma_stretch");
            let dp = crate::fx::death_pose(game.fx.wall - corpse.t0);
            let (mut x, z) = axial_to_world_yaw(corpse.hex, size, yaw);
            // Stagger: recoil backward, away from where it faced.
            let face = (corpse.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
                + (yaw as f32) * std::f32::consts::FRAC_PI_2
                + std::f32::consts::PI;
            let back = dp.stagger * size * 0.18;
            x -= face.sin() * back;
            let z = z - face.cos() * back;
            let ground = combat
                .terrain
                .iter()
                .find(|(h, _)| *h == corpse.hex)
                .map(|(_, tr)| terrain_height(*tr, size).max(0.0))
                .unwrap_or(0.0);
            let unit_size = size * figure_size(template_id);
            let (scale, width) = if is_yoma {
                (unit_size * YOMA_PROC_SCALE * unit_tier_scale(template_id, Side::Enemy), YOMA_PROC_WIDTH)
            } else {
                (unit_size * BOSS_PROC_SCALE * unit_tier_scale(template_id, Side::Enemy), BOSS_PROC_WIDTH)
            };
            let pose_in = PoseInput {
                x,
                z,
                size: unit_size,
                facing: corpse.facing,
                cam_yaw: yaw,
                time: game.fx.visual_time(),
                color: u.map(|u| u.color).unwrap_or([0.5, 0.2, 0.2]),
                side: Side::Enemy,
                acting: false,
                hurt: true,
                trans: 0,
                clip: crate::fx::FightClip::Hurt,
                clip_u: (0.3 + 0.5 * dp.stagger).min(1.0),
            };
            let joints = if is_yoma {
                crate::yoma::yoma_palette(&pose_in)
            } else if template_id == "ophelia" {
                crate::boss::ophelia_palette(&pose_in)
            } else {
                crate::boss::worm_palette(&pose_in)
            };
            let body = archive_body(ArchiveKind::Valefor);
            let [cr, cg, cb] = WARRIOR_TINT;
            // Split halves carry their own fall; bosses keep their existing squash.
            let split = 0.0;
            let squash = if is_yoma { 1.0 } else { 1.0 - 0.65 * ((game.fx.wall - corpse.t0 - crate::fx::DEATH_STAGGER) / crate::fx::DEATH_SPLIT).clamp(0.0, 1.0) };
            let locals = HuntLocal {
                world: [x, ground, z, scale * width],
                color: [cr, cg, cb, scale * squash],
                pose: [face.cos(), face.sin(), split, -2.0 - dp.dissolve],
                rim: body.rim,
                mat: [0.0, nest::YOMA_TOON, WARRIOR_KEEP_ALBEDO, 0.0],
                joints,
            };
            let (first, count) = m.drawn;
            rc.bind_vertex(0, m.buf.into());
            let hull = nest::ink_hull_px(locals, nest::hull_px(template_id, Side::Enemy));
            if is_yoma && dp.apart > 0.0 {
                // Split along the cut plane of the final swing: two draws of
                // the same mesh, each keeping one side of the plane (shader
                // discard), sliding and tilting apart, then falling.
                let (cx, cz) = crate::iso::rotate_yaw(corpse.cut[0], corpse.cut[1], yaw);
                let aang = cx.atan2(cz).rem_euclid(std::f32::consts::TAU);
                let packed = aang + 8.0 * (dp.split * 4.0).min(3.999);
                for side_w in [-4.0, -6.0] {
                    let mut half = locals;
                    half.pose[2] = dp.apart;
                    half.pose[3] = side_w - dp.dissolve;
                    half.mat[3] = packed;
                    let t = corpse.cut_tangent;
                    let (tx, tz) = crate::iso::rotate_yaw(t[0], t[2], yaw);
                    half.rim = [tx, t[1], tz, -1.0];
                    let mut hull = nest::ink_hull_px(half, nest::hull_px(template_id, Side::Enemy));
                    // The hull helper resets mat.w and rim; carry the same cut over.
                    hull.mat[3] = packed;
                    hull.rim = half.rim;
                    for locals in [half, hull] {
                        rc.bind(1, &HuntDraw { locals });
                        rc.draw(first, count, 0, 1);
                    }
                }
            } else {
                for locals in [locals, hull] {
                    rc.bind(1, &HuntDraw { locals });
                    rc.draw(first, count, 0, 1);
                }
            }
            rc.bind_vertex(0, self.prism.into());
        }
    }
}

/// Board position of a unit mid-glide: eased between its old and new hex
/// (Fx::glide_of), plus the old hex and eased progress for ground height.
fn glide_world(game: &Game, id: &str, cell: crate::hex::Axial, size: f32, yaw: u8) -> (f32, f32, Option<(crate::hex::Axial, f32)>) {
    let (x, z) = axial_to_world_yaw(cell, size, yaw);
    let Some((from, _, k, _)) = game.fx.glide_of(id) else {
        return (x, z, None);
    };
    let (fx, fz) = axial_to_world_yaw(from, size, yaw);
    (fx + (x - fx) * k, fz + (z - fz) * k, Some((from, k)))
}

/// Raki stands at about this fraction of a hex (a boy next to Clare).
/// 0.72 was lost under the yoma at default zoom; still well under Clare
/// (`CLARE_SIZE`).
pub(super) const RAKI_SIZE: f32 = 0.95;
/// Clare is the lead: a tall Claymore at about common-yoma height on screen
/// at default zoom (yaw 1, zoom ~1.48; the valefor mesh is natively taller
/// than vika, so the scale numbers differ), still under the Long Yoma.
pub(super) const CLARE_SIZE: f32 = 1.6;
/// Clare stays slim as she grows: XZ relative to height.
pub(super) const CLARE_WIDTH: f32 = 0.88;
/// Pale silver cloak rim: Clare is the brightest silhouette on the board.
pub(super) const CLARE_RIM: [f32; 4] = [0.85, 0.90, 1.0, 1.6];
/// Unlit lift on Clare's albedo, same as other Claymores: the rim does the
/// brightening so her body keeps its shading instead of clipping to white.
pub(super) const CLARE_GLOW: f32 = 0.12;
/// Clare's cool steel albedo under the silver rim (lit, not flat white).
pub(super) const CLARE_STEEL: [f32; 3] = [0.70, 0.73, 0.78];

/// Per-template figure size as a fraction of the hex radius.
pub(super) fn figure_size(template_id: &str) -> f32 {
    match template_id {
        "raki" => RAKI_SIZE,
        "clare" => CLARE_SIZE,
        _ => 1.0,
    }
}
/// Raki's clothes: warm tan-brown travel cloak, lighter than the dark moss
/// yet nowhere near Claymore silver.
pub(super) const RAKI_TINT: [f32; 3] = [0.48, 0.29, 0.13];
/// Subtle amber rim (the ink outline read as a dark smudge on moss); far
/// weaker and warmer than Clare's silver.
pub(super) const KID_RIM: [f32; 4] = [1.0, 0.62, 0.22, 0.55];

/// Per-kind body shaping on top of the uniform archive scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ArchiveBody {
    /// XZ multiplier relative to height (> 1 = bulkier silhouette).
    pub width: f32,
    /// Unlit lift added to the unit glow.
    pub glow: f32,
    /// `HuntLocal::rim` (rgb, strength).
    pub rim: [f32; 4],
}

pub(super) fn archive_body(kind: ArchiveKind) -> ArchiveBody {
    match kind {
        ArchiveKind::Vika => ArchiveBody { width: 1.0, glow: 0.12, rim: NO_RIM },
        ArchiveKind::Clare => ArchiveBody { width: CLARE_WIDTH, glow: CLARE_GLOW, rim: CLARE_RIM },
        // A kid's frame is stockier than an adult warrior's, and an ink outline
        // (negative rim) keeps the small dark figure from washing out under
        // the actor lamp next to Clare.
        ArchiveKind::Kid => ArchiveBody { width: 1.3, glow: 0.12, rim: KID_RIM },
        ArchiveKind::Valefor => yoma_body(),
    }
}

/// Yoma bulk at default zoom. Valefor is a thin winged frame that read as
/// wispy red strokes; side-by-side (see PR) a wider XZ stance + darker ink
/// albedo + blood rim read heaviest, ahead of rim-only, wide-only and the
/// T-posed ifrit mesh.
pub(super) const YOMA_WIDTH: f32 = 1.4;
/// Yoma flesh (C1 settei: dark grey-brown skin): the catalog colour keeps
/// this much of its chroma around its luminance, then darkens by `YOMA_DARK`,
/// so blood red is left to the rim.
pub(super) const YOMA_FLESH_SAT: f32 = 0.1;
pub(super) const YOMA_DARK: f32 = 0.5;
/// Blood rim on the yoma silhouette so the dark mass separates from the board.
pub(super) const YOMA_RIM: [f32; 4] = [0.90, 0.06, 0.05, 0.4];

/// Yoma rim falloff and light floor, mirrored from hunt.wgsl (the shader
/// does the work; these back the pure-logic test of the curve).
#[cfg(test)]
pub(super) const YOMA_RIM_POW: f32 = 4.0;
#[cfg(test)]
pub(super) const YOMA_RIM_LIGHT_FLOOR: f32 = 0.25;

/// Per-vertex yoma rim weight (times `YOMA_RIM` rgb), as hunt.wgsl's vertex
/// stage computes it: `edge` = 1 - |n . view|, `sun` = n . light (clamped).
/// Party rims keep the plain `w * edge^2`.
#[cfg(test)]
pub(super) fn yoma_rim_weight(edge: f32, sun: f32) -> f32 {
    let light = YOMA_RIM_LIGHT_FLOOR + (1.0 - YOMA_RIM_LIGHT_FLOOR) * sun.clamp(0.0, 1.0);
    YOMA_RIM[3] * light * edge.clamp(0.0, 1.0).powf(YOMA_RIM_POW)
}

/// Dark, desaturated yoma flesh from the catalog colour.
pub(super) fn yoma_flesh(color: [f32; 3]) -> [f32; 3] {
    let l = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2];
    color.map(|c| (l + (c - l) * YOMA_FLESH_SAT) * YOMA_DARK)
}

fn yoma_body() -> ArchiveBody {
    ArchiveBody { width: YOMA_WIDTH, glow: 0.0, rim: YOMA_RIM }
}

/// Albedo the hunt shader lights for an archive body.
pub(super) fn archive_tint(kind: ArchiveKind, color: [f32; 3]) -> [f32; 3] {
    match kind {
        // Pale Clare tint reads as ink-on-ink; lift luminance a bit for vika.
        ArchiveKind::Clare => CLARE_STEEL,
        ArchiveKind::Vika => [
            (color[0] * 1.12 + 0.06).min(1.0),
            (color[1] * 1.10 + 0.05).min(1.0),
            (color[2] * 1.08 + 0.04).min(1.0),
        ],
        ArchiveKind::Kid => RAKI_TINT,
        ArchiveKind::Valefor => yoma_flesh(color),
    }
}

/// Archive mesh scale per hex. Vika is slim; valefor is wide.
pub(super) const VIKA_SCALE: f32 = 1.35;
/// Yoma body scale (0.9, then 1.2, both read tiny at default zoom). A
/// common yoma now stands a little taller than Clare; tiers stack on top.
pub(super) const VALEFOR_SCALE: f32 = 1.5;
const VALEFOR_SCALE_BASE: f32 = 0.9;

pub(super) fn archive_scale_mul(kind: ArchiveKind) -> f32 {
    match kind {
        ArchiveKind::Vika | ArchiveKind::Clare | ArchiveKind::Kid => VIKA_SCALE,
        ArchiveKind::Valefor => VALEFOR_SCALE,
    }
}

/// Claymore reads as a lone slim warrior against looming yoma: enemy bodies
/// scale by tier on top of the common-yoma mesh scale. Players stay 1.0.
pub(crate) fn unit_tier_scale(template_id: &str, side: Side) -> f32 {
    if side != Side::Enemy {
        return 1.0;
    }
    match template_id {
        "yoma" => YOMA_TIER,
        "yoma_stretch" => LONG_YOMA_TIER,
        "ophelia" | "worm" => AWAKENED_TIER,
        _ => YOMA_TIER,
    }
}

/// Common yoma: one hex, already bumped via `VALEFOR_SCALE`.
pub(super) const YOMA_TIER: f32 = 1.0;
/// Long Yoma (stretch) towers over the pack.
pub(super) const LONG_YOMA_TIER: f32 = 1.3;
/// Awakened Beings occupy several cells; the body follows.
pub(super) const AWAKENED_TIER: f32 = 1.6;

/// Fallback (no-mesh) enemy portraits grow with the yoma body bump.
pub(crate) fn enemy_portrait_scale() -> f32 {
    VALEFOR_SCALE / VALEFOR_SCALE_BASE
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArchiveKind {
    Vika,
    /// Clare: vika mesh, lead size (`CLARE_SIZE`) and a pale silver rim.
    Clare,
    /// Raki: vika mesh, kid scale (see `RAKI_SIZE`) and his own tint.
    Kid,
    Valefor,
}

/// Which archive GLB (if any) is bound for this unit template.
pub(super) fn archive_mesh_for<'a>(
    r: &'a Renderer,
    template_id: &str,
    side: Side,
) -> Option<(ArchiveKind, gpu::Buffer, u32)> {
    let pick = |kind: ArchiveKind, slot: Option<(gpu::Buffer, u32)>| {
        slot.map(|(buf, count)| (kind, buf, count))
    };
    match template_id {
        "clare" => pick(ArchiveKind::Clare, r.vika),
        "miria" | "helen" | "deneve" => pick(ArchiveKind::Vika, r.vika),
        "yoma" | "yoma_stretch" => None,
        // Raki: the same archive human at kid scale, in warm dark travel clothes.
        "raki" => pick(ArchiveKind::Kid, r.vika),
        "ophelia" | "worm" => None,
        _ => match side {
            Side::Player => pick(ArchiveKind::Vika, r.vika),
            Side::Enemy => None,
        },
    }
}

/// True when the unit draws a 3D body (so the floating 2D portrait should step aside).
pub(super) fn unit_has_archive_mesh(r: &Renderer, template_id: &str, side: Side) -> bool {
    warrior_for(r, template_id, side).is_some() || yoma_for(r, template_id, side).is_some() || boss_for(r, template_id, side).is_some() || archive_mesh_for(r, template_id, side).is_some()
}

/// Warrior mesh height per hex radius times \`figure_size\`: the procedural
/// body is one unit tall like the height-normalized vika it replaces.
/// At the vika's 1.35 Clare read small at board scale; 1.6 makes her a
/// tall lead (~2.6 hex radii) that still fits the 3-radius fighter
/// headroom the zoom cap reserves.
pub(super) const WARRIOR_SCALE: f32 = 1.6;
/// Warrior XZ relative to height (already slim; no extra squeeze).
pub(super) const WARRIOR_WIDTH: f32 = 1.0;
/// Per-draw tint: the per-vertex albedo carries the palette.
pub(super) const WARRIOR_TINT: [f32; 3] = [1.0, 1.0, 1.0];
/// hunt.wgsl fighter mat.z: keep the painted albedo under Clare's silver rim
/// (the vika-era steel roll-off washed the whole body to one grey).
pub(super) const WARRIOR_KEEP_ALBEDO: f32 = 1.0;
/// Rim strength cap: the slim tubes are mostly grazing normals, so Clare's
/// full 1.6 silver rim painted the whole body white.
pub(super) const WARRIOR_RIM_MAX: f32 = 0.45;

/// Rim / body params of a warrior by template (Clare silver, Raki amber).
pub(super) fn warrior_kind(template_id: &str) -> ArchiveKind {
    match template_id {
        "clare" => ArchiveKind::Clare,
        "raki" => ArchiveKind::Kid,
        _ => ArchiveKind::Vika,
    }
}

/// Procedural Yoma scale (matches Valefor's looming height over Clare).
pub(super) const YOMA_PROC_SCALE: f32 = 2.35;
/// Procedural Yoma XZ width relative to height (already sculpted gaunt & wide-stanced).
pub(super) const YOMA_PROC_WIDTH: f32 = 1.05;

/// The procedural warrior for a party unit.
pub(super) fn warrior_for<'a>(r: &'a Renderer, template_id: &str, side: Side) -> Option<&'a WarriorGpu> {
    if side != Side::Player {
        return None;
    }
    if !matches!(template_id, "clare" | "miria" | "helen" | "deneve" | "raki") {
        // Any other player-side unit keeps its archive mesh.
        return None;
    }
    r.warriors.iter().find(|w| w.id == template_id)
}

/// Boss scale: awakened tier already multiplies this, matching the old valefor height.
pub(super) const BOSS_PROC_SCALE: f32 = 1.85;
pub(super) const BOSS_PROC_WIDTH: f32 = 1.15;

/// Procedural Ophelia / worm, and any other enemy that used to fall back to valefor.
pub(super) fn boss_for<'a>(r: &'a Renderer, template_id: &str, side: Side) -> Option<&'a WarriorGpu> {
    if side != Side::Enemy {
        return None;
    }
    let id = match template_id {
        "ophelia" => "ophelia",
        "worm" => "worm",
        "yoma" | "yoma_stretch" => return None,
        _ => "worm",
    };
    r.warriors.iter().find(|w| w.id == id)
}

/// The procedural Yoma for common and Long Yoma enemies.
pub(super) fn yoma_for<'a>(r: &'a Renderer, template_id: &str, side: Side) -> Option<&'a WarriorGpu> {
    if side != Side::Enemy {
        return None;
    }
    if !matches!(template_id, "yoma" | "yoma_stretch") {
        return None;
    }
    r.warriors.iter().find(|w| w.id == template_id)
}

/// One projected 2D ribbon segment along a swinging unit's blade or claw arc.
pub(super) struct RibbonSeg {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub width: f32,
    pub alpha: f32,
    pub enemy: bool,
}

impl Renderer {
    /// Clare's yoki eye flare and halo, drawn as unlit screen-space sprites.
    pub(super) fn draw_yoki_eyes(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, game: &Game) {
        let Some(combat) = game.combat.as_ref().filter(|_| game.mode == Mode::Combat) else { return };
        let [w, h] = game.ui.screen;
        let (w, h) = (w.max(1.0), h.max(1.0));
        for u in &combat.units {
            if u.dead || u.template_id != "clare" || warrior_for(self, &u.template_id, u.side).is_none() {
                continue;
            }
            let Some((flare, glow)) = game.fx.yoki_eyes(&u.id, u.max_hp) else { continue };
            let size = board_size(combat.cols, combat.rows, w, h);
            let zoom = game.view_camera().1;
            let yaw = game.ui.yaw;
            let (ox, oy) = camera_origin(combat.cols, combat.rows, size, w, h, Self::pan(game, w, h), zoom, yaw);
            let cell = core_hex(u);
            let (mut x, mut z, glide) = glide_world(game, &u.id, cell, size, yaw);
            let ground_at = |c| combat.terrain.iter().find(|(hx, _)| *hx == c)
                .map(|(_, tr)| terrain_height(*tr, size).max(0.0)).unwrap_or(0.0);
            let ground = match glide {
                Some((from, k)) => ground_at(from) + (ground_at(cell) - ground_at(from)) * k,
                None => ground_at(cell),
            };
            let (clip, clip_u) = game.fx.clip_of_visual(&u.id);
            if game.fx.hitstop > 0.0 && clip == crate::fx::FightClip::Hurt {
                let amp = size * 0.045 * if ((game.fx.wall * 90.0) as i32) % 2 == 0 { 1.0 } else { -1.0 };
                x += amp;
                z -= amp * 0.6;
            }
            if let Some((d, _)) = game.fx.flinch_of(&u.id) {
                let (dx, dz) = crate::iso::rotate_yaw(d[0], d[1], yaw);
                x += dx * size;
                z += dz * size;
            }
            let unit_size = size * figure_size(&u.template_id);
            let acting = current_unit(combat).map(|a| a.id == u.id).unwrap_or(false);
            let m = crate::warrior::warrior_palette(&PoseInput {
                x, z, size: unit_size, facing: u.facing, cam_yaw: yaw,
                time: game.fx.visual_time() + (u.id.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) as f32) * 0.07,
                color: u.color, side: u.side, acting,
                hurt: (game.fx.hitstop > 0.0 || game.fx.flash > 0.0) && acting,
                trans: u.trans, clip, clip_u,
            })[2];
            let (s, c) = ((u.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
                + (yaw as f32) * std::f32::consts::FRAC_PI_2 + std::f32::consts::PI).sin_cos();
            let rot = |lx: f32, lz: f32| (lx * c - lz * s, lx * s + lz * c);
            let scale = unit_size * WARRIOR_SCALE;
            // Camera looks from +X/+Z; hide the glints behind her head.
            let (fx, fz) = rot(-m[0], -m[8]);
            let visible = (((fx + fz) / (m[0] * m[0] + m[8] * m[8]).sqrt().max(1e-5) + 0.65) / 0.30).clamp(0.0, 1.0);
            if visible <= 0.0 {
                continue;
            }
            // Eyes in warrior.rs: body [±0.016, HEAD + 0.004, 0.045].
            let eyes = [-0.016_f32, 0.016].map(|side| {
                let p = [-0.045, 0.939, side];
                let q = [0, 1, 2].map(|i| m[i * 4] * p[0] + m[i * 4 + 1] * p[1] + m[i * 4 + 2] * p[2] + m[i * 4 + 3]);
                let (rx, rz) = rot(q[0], q[2]);
                let (sx, sy) = world_to_iso(x + rx * scale * WARRIOR_WIDTH, ground + q[1] * scale, z + rz * scale * WARRIOR_WIDTH);
                [(ox + sx * zoom) / w, (oy + sy * zoom) / h]
            });
            let mid = [(eyes[0][0] + eyes[1][0]) * 0.5, (eyes[0][1] + eyes[1][1]) * 0.5];
            let e = 0.014 * scale * zoom;
            let fl = flare.sqrt() * visible;
            let star = "kenney/fx/star.png";
            let circle = "kenney/fx/circle.png";
            // Divisors compensate for transparent padding in the sprite textures.
            let sprites = [
                (circle, eyes[0], 2.6 + flare, 0.50, [0.20, 0.09, 0.01, 0.55 * glow * visible]),
                (circle, eyes[1], 2.6 + flare, 0.50, [0.20, 0.09, 0.01, 0.55 * glow * visible]),
                (star, mid, 2.0 + 4.0 * flare, 0.36, [0.35, 0.15, 0.01, 0.75 * fl]),
                (circle, eyes[0], 2.0 + 1.4 * flare, 0.50, [1.0, 0.72, 0.12, glow * visible]),
                (circle, eyes[1], 2.0 + 1.4 * flare, 0.50, [1.0, 0.72, 0.12, glow * visible]),
                (circle, eyes[0], 1.0, 0.50, [1.0, 0.88, 0.38, glow * visible]),
                (circle, eyes[1], 1.0, 0.50, [1.0, 0.88, 0.38, glow * visible]),
                (star, eyes[0], 2.0 + 4.0 * flare, 0.44, [1.0, 0.78, 0.16, fl]),
                (star, eyes[1], 2.0 + 4.0 * flare, 0.44, [1.0, 0.78, 0.16, fl]),
                (star, mid, 2.0 + 4.0 * flare, 0.44, [1.0, 0.86, 0.30, fl]),
            ];
            for (tex, at, mul, pad, color) in sprites {
                if color[3] <= 0.0 {
                    continue;
                }
                let d = e * mul / pad;
                self.blit_toned(rc, self.tex(tex), self.sampler,
                    [at[0] - d / w * 0.5, at[1] - d / h * 0.5, d / w, d / h],
                    [0.0, 0.0, 1.0, 1.0], color, [0.0, 0.0, -1.0, 0.0]);
            }
        }
    }
}

/// Screen-space sword-trail / claw-rake ribbon segments for any fighter
/// currently sweeping through a Slash or Flash attack clip.
pub(super) fn swing_ribbons(game: &Game, w: f32, h: f32) -> Vec<RibbonSeg> {
    let mut out = Vec::new();
    let Some(combat) = game.combat.as_ref().filter(|_| game.mode == Mode::Combat) else {
        return out;
    };
    let size = board_size(combat.cols, combat.rows, w, h);
    let pan = Renderer::pan(game, w, h);
    let zoom = game.view_camera().1;
    let yaw = game.ui.yaw;
    let (ox, oy) = camera_origin(combat.cols, combat.rows, size, w, h, pan, zoom, yaw);

    for u in &combat.units {
        if u.dead {
            continue;
        }
        let (clip, u_raw) = game.fx.clip_of_visual(&u.id);
        let (head, tail, fade) = match clip {
            crate::fx::FightClip::Slash => {
                // Enemy claw ribbon fires on the strike, not the early telegraph coil.
                let (s0, s1) = crate::fx::slash_trail_window(u.side == Side::Enemy);
                if u_raw < s0 || u_raw > s1 {
                    continue;
                }
                let p = ((u_raw - s0) / (s1 - s0)).clamp(0.0, 1.0);
                let head = crate::fx::ease_out((p * 1.55).min(1.0));
                let tail = (p * 1.25 - 0.25).max(0.0);
                let fade = if p < 0.72 { 1.0 } else { (1.0 - (p - 0.72) / 0.28).clamp(0.0, 1.0) };
                (head, tail, fade)
            }
            crate::fx::FightClip::Flash => {
                if u_raw > 0.75 {
                    continue;
                }
                let p = (u_raw / 0.75).clamp(0.0, 1.0);
                let head = crate::fx::ease_out((p * 1.8).min(1.0));
                let tail = (p * 1.3 - 0.3).max(0.0);
                let fade = (1.0 - p * 0.85).clamp(0.0, 1.0);
                (head, tail, fade)
            }
            _ => continue,
        };
        if head <= tail + 0.02 || fade <= 0.02 {
            continue;
        }
        let cell = core_hex(u);
        let (wx, wz, _) = glide_world(game, &u.id, cell, size, yaw);
        let ground = combat
            .terrain
            .iter()
            .find(|(hx, _)| *hx == cell)
            .map(|(_, tr)| terrain_height(*tr, size).max(0.0))
            .unwrap_or(0.0);
        // Match draw_units facing convention so the arc sweeps forward across the target.
        let face = (u.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
            + (yaw as f32) * std::f32::consts::FRAC_PI_2
            + std::f32::consts::PI;
        let (fwd_x, fwd_z) = (face.cos(), face.sin());
        let (right_x, right_z) = (-fwd_z, fwd_x);
        let enemy = u.side == Side::Enemy;
        let unit_size = size * figure_size(&u.template_id);
        let reach = unit_size * crate::fx::trail_reach(enemy);
        let base_y = ground + unit_size * if enemy { 1.05 } else { 1.10 };

        let project = |s: f32, radial_mul: f32, y_off: f32| -> [f32; 2] {
            let [fwd, _, side] = crate::fx::trail_point(s, reach * radial_mul);
            let lift = crate::fx::trail_point(s, reach * radial_mul)[1] * unit_size + y_off;
            let px = wx + fwd_x * fwd + right_x * side;
            let pz = wz + fwd_z * fwd + right_z * side;
            let (sx, sy) = world_to_iso(px, base_y + lift, pz);
            [(ox + sx * zoom) / w, (oy + sy * zoom) / h]
        };

        let steps = 12usize;
        let lanes: &[(f32, f32)] = if enemy {
            &[(0.88, -0.14 * unit_size), (1.0, 0.0), (0.92, 0.14 * unit_size)]
        } else {
            &[(1.0, 0.0)]
        };
        for &(rmul, yoff) in lanes {
            for i in 0..steps {
                let f0 = i as f32 / steps as f32;
                let f1 = (i + 1) as f32 / steps as f32;
                let s0 = tail + (head - tail) * f0;
                let s1 = tail + (head - tail) * f1;
                let taper = (f1 * 0.85 + 0.15).powf(0.8);
                let width = (if enemy { 0.008 } else { 0.022 }) * taper * (zoom / 1.4).clamp(0.7, 1.5);
                out.push(RibbonSeg {
                    p0: project(s0, rmul, yoff),
                    p1: project(s1, rmul, yoff),
                    width,
                    alpha: fade * taper,
                    enemy,
                });
            }
        }
    }
    out
}

/// Base albedo per terrain. Tuned so Lavapipe (software Vulkan) can tell types apart
/// at a glance while staying in DESIGN.md Ink / Ash / Steel / Blood — no gold/purple.
pub(super) fn terrain_tint(terrain: Terrain) -> [f32; 3] {
    match terrain {
        Terrain::Water => [0.015, 0.04, 0.085], // darker, bluer
        Terrain::Mud => [0.16, 0.085, 0.045],   // browner earth
        Terrain::Ruin => [0.22, 0.21, 0.23],  // cooler steel grey
        Terrain::Grass => [0.06, 0.12, 0.04], // greener moss
    }
}

#[cfg(test)]
mod archive_scale_tests {
    use super::{archive_scale_mul, enemy_portrait_scale, ArchiveKind};

    #[test]
    fn vika_reads_at_hex_size() {
        // Vika is slim, so it still needs a lift; yoma now loom over it
        // (see `tier_scale_tests`).
        assert!(archive_scale_mul(ArchiveKind::Vika) >= 1.2);
    }

    #[test]
    fn yoma_reads_bigger_and_fallback_portraits_follow() {
        let v = archive_scale_mul(ArchiveKind::Valefor);
        assert!(v > 0.9 && v <= 1.6, "yoma body {v}");
        // Fallback portrait grows by the same ratio as the mesh.
        assert!((enemy_portrait_scale() - v / 0.9).abs() < 1e-6);
    }
}

#[cfg(test)]
mod archive_look_tests {
    use super::*;

    fn luma(c: [f32; 3]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn raki_is_a_small_warm_figure_next_to_clare() {
        let clare = archive_tint(ArchiveKind::Vika, [0.78, 0.80, 0.83]);
        let raki = archive_tint(ArchiveKind::Kid, [0.62, 0.48, 0.36]);
        // Warm clothing (red > green > blue), far darker than Claymore silver.
        assert!(raki[0] > raki[1] && raki[1] > raki[2], "{raki:?}");
        assert!(luma(raki) < luma(clare) * 0.35, "raki {raki:?} vs clare {clare:?}");
        // Same human mesh scale as Clare, at kid size.
        assert_eq!(archive_scale_mul(ArchiveKind::Kid), archive_scale_mul(ArchiveKind::Vika));
        assert!(RAKI_SIZE > 0.85 && RAKI_SIZE < 1.0);
        assert!(RAKI_SIZE < CLARE_SIZE * 0.75, "Raki stays a boy next to Clare");
        let kid = archive_body(ArchiveKind::Kid);
        assert!(kid.width >= 1.0 && kid.width <= 1.4);
        // Subtle amber rim: warm (r > g > b), much weaker than Clare's silver.
        assert!(kid.rim[3] > 0.0 && kid.rim[0] > kid.rim[1] && kid.rim[1] > kid.rim[2], "{:?}", kid.rim);
        assert!(kid.rim[3] < CLARE_RIM[3] * 0.5);
        // Lighter than the moss he stands on, so he is findable at a glance.
        assert!(luma(raki) > luma(terrain_tint(crate::combat::Terrain::Grass)) * 2.5);
    }

    #[test]
    fn yoma_read_as_heavy_dark_mass() {
        let body = archive_body(ArchiveKind::Valefor);
        assert!(body.width > 1.2 && body.width <= 1.6, "bulk {}", body.width);
        let cat = [0.54, 0.23, 0.20];
        let ink = archive_tint(ArchiveKind::Valefor, cat);
        assert!(YOMA_DARK <= 0.5 && (luma(ink) - luma(cat) * YOMA_DARK).abs() < 1e-5);
        // Dark grey-brown flesh (settei), a trace warm, not salmon: blood red
        // is reserved for the rim.
        let chroma = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
        assert!(ink[0] >= ink[1] && ink[1] >= ink[2] - 1e-6, "{ink:?}");
        assert!(chroma(ink) < chroma(cat) * YOMA_DARK * 0.3, "{ink:?}");
        // Far darker than Clare's steel, so she stays the brightest figure.
        assert!(luma(ink) < luma(archive_tint(ArchiveKind::Clare, cat)) * 0.25);
        // Blood rim, not gold or white.
        assert!(body.rim[3] > 0.0 && body.rim[0] > body.rim[1] * 4.0);
        // Players keep a plain silhouette.
        assert_eq!(archive_body(ArchiveKind::Vika).rim, NO_RIM);
    }

    #[test]
    fn yoma_rim_only_catches_the_lit_outer_edge() {
        let old = |edge: f32| 0.6 * edge * edge; // #35: w 0.6, edge^2, any light
        // A thin limb is mostly grazing (edge ~0.5..0.8): far less red there.
        let limb: f32 = (5..=8).map(|i| yoma_rim_weight(i as f32 / 10.0, 0.5)).sum();
        let limb_old: f32 = (5..=8).map(|i| old(i as f32 / 10.0)).sum();
        assert!(limb < limb_old * 0.25, "{limb} vs {limb_old}");
        // The true silhouette edge on the lit side still catches blood.
        assert!(yoma_rim_weight(1.0, 1.0) > 0.35);
        assert!(yoma_rim_weight(1.0, 1.0) > yoma_rim_weight(0.7, 1.0) * 3.0);
        // Turned from the light: a quarter at most.
        assert!((yoma_rim_weight(1.0, 0.0) - yoma_rim_weight(1.0, 1.0) * YOMA_RIM_LIGHT_FLOOR).abs() < 1e-6);
        // Monotone in edge and light, zero facing the camera.
        assert_eq!(yoma_rim_weight(0.0, 1.0), 0.0);
        assert!((0..10).all(|i| yoma_rim_weight(i as f32 / 10.0, 0.6) <= yoma_rim_weight((i + 1) as f32 / 10.0, 0.6)));
        assert!(YOMA_RIM[3] <= 0.4 + 1e-6);
        // Constants mirrored in the shader; Raki / Clare rims untouched.
        let hunt = include_str!("../../assets/hunt.wgsl");
        assert!(hunt.contains(&format!("const YOMA_RIM_POW: f32 = {YOMA_RIM_POW:.1};")));
        assert!(hunt.contains(&format!("const YOMA_RIM_LIGHT_FLOOR: f32 = {YOMA_RIM_LIGHT_FLOOR};")));
        assert_eq!(KID_RIM, [1.0, 0.62, 0.22, 0.55]);
        assert_eq!(CLARE_RIM, [0.85, 0.90, 1.0, 1.6]);
    }

    #[test]
    fn hunt_shader_rim_field_matches_hunt_local_layout() {
        let src = include_str!("../../assets/hunt.wgsl")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(src.contains(
            "world: vec4<f32>, color: vec4<f32>, pose: vec4<f32>, rim: vec4<f32>, mat: vec4<f32>, joints: array<mat3x4<f32>, 8>,"
        ));
        assert_eq!(std::mem::size_of::<HuntLocal>(), 5 * 16 + 8 * 48);
        assert!(src.contains("var rim_k = edge * edge;"));
        assert!(src.contains("lit += rim.xyz * (rim.w * rim_k);"));
    }
}

#[cfg(test)]
mod clare_read_tests {
    use super::*;

    fn luma(c: [f32; 3]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn clare_is_the_brightest_lead_figure() {
        let clare = archive_body(ArchiveKind::Clare);
        let yoma = archive_body(ArchiveKind::Valefor);
        // Pale silver rim (cool, near-white), stronger than the yoma's blood rim.
        assert!(clare.rim[3] > yoma.rim[3]);
        assert!(clare.rim[2] >= clare.rim[1] && clare.rim[1] >= clare.rim[0] && clare.rim[0] > 0.7);
        assert!(luma([clare.rim[0], clare.rim[1], clare.rim[2]]) * clare.rim[3]
            > luma([yoma.rim[0], yoma.rim[1], yoma.rim[2]]) * yoma.rim[3] * 3.0);
        assert!(clare.glow <= archive_body(ArchiveKind::Vika).glow, "rim, not a flat white lift");
        let steel = archive_tint(ArchiveKind::Clare, [0.78, 0.80, 0.83]);
        assert!(steel[2] > steel[0] && luma(steel) > 0.5, "cool pale steel {steel:?}");
        // Larger than other Claymores and Raki, inside her hex (vika XZ ~0.72
        // of its height), and still under the Long Yoma.
        let h = |id: &str, kind| figure_size(id) * archive_scale_mul(kind) * unit_tier_scale(id, Side::Player);
        let clare_h = h("clare", ArchiveKind::Clare);
        assert!(clare_h > h("miria", ArchiveKind::Vika) * 1.15);
        assert!(clare_h > h("raki", ArchiveKind::Kid) * 1.3);
        // Vika's XZ extent is ~0.72 of a unit: half of it scaled stays inside the hex radius.
        assert!(clare_h * clare.width * 0.72 * 0.5 <= 0.75, "Clare's stance stays in her hex: {clare_h}");
        // Tall but well inside the 3-tile fighter headroom the zoom cap reserves.
        assert!(clare_h <= 2.2, "Clare {clare_h}");
        assert!(clare.width < 1.0, "stays slim as she grows");
        assert_eq!(figure_size("yoma"), 1.0);
    }
}

#[cfg(test)]
mod warrior_scale_tests {
    use super::*;

    #[test]
    fn clare_reads_tall_inside_the_fighter_headroom() {
        let clare = figure_size("clare") * WARRIOR_SCALE;
        assert!(clare >= 2.4, "Clare {clare}");
        // board_zoom_max frames fighters up to 3 hex radii tall.
        assert!(clare <= 2.75, "Clare {clare}");
        let miria = figure_size("miria") * WARRIOR_SCALE;
        let raki = figure_size("raki") * WARRIOR_SCALE;
        assert!(clare > miria * 1.15 && raki < clare * 0.75);
        // A Long Yoma still looms over a Claymore warrior.
        assert!(VALEFOR_SCALE * LONG_YOMA_TIER >= miria);
    }
}

#[cfg(test)]
mod tier_scale_tests {
    use super::*;

    #[test]
    fn yoma_tiers_grow_and_players_stay_put() {
        let y = unit_tier_scale("yoma", Side::Enemy);
        let long = unit_tier_scale("yoma_stretch", Side::Enemy);
        let awake = unit_tier_scale("ophelia", Side::Enemy);
        assert!((y - 1.0).abs() < 1e-6);
        assert!(long > y && awake > long);
        assert_eq!(unit_tier_scale("worm", Side::Enemy), awake);
        assert_eq!(unit_tier_scale("clare", Side::Player), 1.0);
        assert_eq!(unit_tier_scale("yoma", Side::Player), 1.0);
        // A Long Yoma may loom but should stay around two tiles tall.
        assert!(VALEFOR_SCALE * long <= 2.0, "long yoma {}", VALEFOR_SCALE * long);
        // Common yoma now stand at least as tall as the slim Claymore mesh.
        assert!(VALEFOR_SCALE * y >= VIKA_SCALE);
    }
}

#[cfg(test)]
mod terrain_tint_tests {
    use super::terrain_tint;
    use crate::combat::Terrain;

    fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
        let dr = a[0] - b[0];
        let dg = a[1] - b[1];
        let db = a[2] - b[2];
        (dr * dr + dg * dg + db * db).sqrt()
    }

    #[test]
    fn terrain_types_are_visibly_separated() {
        let w = terrain_tint(Terrain::Water);
        let m = terrain_tint(Terrain::Mud);
        let r = terrain_tint(Terrain::Ruin);
        let g = terrain_tint(Terrain::Grass);
        // Pairwise RGB distance must clear Lavapipe wash-out (~0.08 was
        // indistinguishable). The shader's moss / mud / stone / water textures
        // separate kinds further, so base hues stay earthy, not candy.
        for (a, b, label) in [
            (w, m, "water-mud"),
            (w, r, "water-ruin"),
            (w, g, "water-grass"),
            (m, r, "mud-ruin"),
            (m, g, "mud-grass"),
            (r, g, "ruin-grass"),
        ] {
            assert!(dist(a, b) >= 0.09, "{label} too close: {}", dist(a, b));
        }
        for c in [w, m, r, g] {
            let spread = c.iter().cloned().fold(0.0, f32::max) - c.iter().cloned().fold(1.0, f32::min);
            assert!(spread <= 0.15, "candy-saturated base {c:?}");
            assert!(c.iter().all(|v| *v <= 0.3), "too bright for a dim nest {c:?}");
        }
        assert!(g[1] > g[0] && g[1] > g[2], "grass should be greener");
        assert!(m[0] > m[1] && m[0] > m[2], "mud should be browner (red-led)");
        assert!((r[0] - r[1]).abs() < 0.04 && (r[1] - r[2]).abs() < 0.04, "ruin should be grey");
        assert!(w[2] > w[0] && w[2] > w[1], "water should be bluer");
        assert!(w[0] + w[1] + w[2] < g[0] + g[1] + g[2], "water darker than grass");
    }
}

fn combat_lamps(
    combat: &CombatState,
    actor: Option<&crate::combat::Unit>,
    size: f32,
    yaw: u8,
    game: &Game,
) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
    let place = |hex: crate::hex::Axial, y: f32| {
        let (x, z) = axial_to_world_yaw(hex, size, yaw);
        [x, y, z, 0.42]
    };
    let (lamp0, lamp0c) = if let Some(u) = actor {
        let p = place(core_hex(u), size * 0.55);
        // Ash/Steel lift — gold washed terrain types together on Lavapipe.
        let ash = [0.62, 0.68, 0.72, size * 2.2];
        (p, ash)
    } else {
        ([0.0, size, 0.0, 0.0], [0.0, 0.0, 0.0, size])
    };
    let (lamp1, lamp1c) = if let Some(hex) = game.ui.hover {
        let p = place(hex, size * 0.35);
        let tint = if game.ui.selected_skill.is_some() {
            [0.95, 0.28, 0.18, size * 2.4]
        } else {
            [0.45, 0.75, 0.35, size * 2.2]
        };
        (p, tint)
    } else if let Some(e) = combat.units.iter().find(|u| !u.dead && u.side == Side::Enemy) {
        let p = place(core_hex(e), size * 0.5);
        ([p[0], p[1], p[2], 0.30 + e.trans as f32 * 0.003], [0.85, 0.18, 0.14, size * 2.8])
    } else {
        ([0.0, size, 0.0, 0.0], [0.0, 0.0, 0.0, size])
    };
    (lamp0, lamp0c, lamp1, lamp1c)
}

