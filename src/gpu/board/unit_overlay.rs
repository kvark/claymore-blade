//! Screen-space yoki eye effects and damage-banner placement. Render-only.

use super::*;
use crate::combat::Unit;
use crate::fx::Floater;
use std::sync::OnceLock;

/// Upper envelope of a mesh: for a ring of horizontal directions, keep the
/// vertex that reaches highest on screen. Avoids scanning whole meshes per frame.
fn envelope(mesh: &crate::warrior::WarriorMesh) -> Vec<[f32; 3]> {
    let mut out: Vec<[f32; 3]> = Vec::new();
    for j in 0..3 {
        let slope = j as f32 * 0.75;
        for i in 0..32 {
            let a = i as f32 * std::f32::consts::TAU / 32.0;
            let (s, c) = a.sin_cos();
            let score = |p: &[f32; 3]| p[1] + slope * (p[0] * c + p[2] * s);
            if let Some(v) = mesh
                .verts
                .iter()
                .map(|v| v.0)
                .max_by(|a, b| score(a).total_cmp(&score(b)))
            {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
        }
    }
    out
}

struct Envelopes {
    common: Vec<[f32; 3]>,
    stretch: Vec<[f32; 3]>,
    skitter: Vec<[f32; 3]>,
    ophelia: Vec<[f32; 3]>,
    worm: Vec<[f32; 3]>,
    warrior: Vec<[f32; 3]>,
}

fn envelopes() -> &'static Envelopes {
    static E: OnceLock<Envelopes> = OnceLock::new();
    E.get_or_init(|| {
        let y = |id: &str| envelope(&crate::yoma::build(&crate::yoma::look_for_mesh(id)));
        Envelopes {
            common: y("yoma"),
            stretch: y("yoma_stretch"),
            skitter: y("yoma_skitter"),
            ophelia: envelope(&crate::boss::build_ophelia()),
            worm: envelope(&crate::boss::build_worm()),
            warrior: envelope(&crate::warrior::build(&crate::warrior::CLARE)),
        }
    })
}

fn skin(m: &[f32; 12], p: [f32; 3]) -> [f32; 3] {
    [
        m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
        m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
        m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
    ]
}

struct Placement {
    x: f32,
    z: f32,
    ground: f32,
    face: f32,
    unit_size: f32,
}

struct View {
    size: f32,
    w: f32,
    h: f32,
    ox: f32,
    oy: f32,
    zoom: f32,
    yaw: u8,
}

impl View {
    fn new(game: &Game, combat: &CombatState) -> Self {
        let [w, h] = game.ui.screen;
        let w = w.max(1.0);
        let h = h.max(1.0);
        let size = board_size(combat.cols, combat.rows, w, h);
        let pan = Renderer::pan(game, w, h);
        let zoom = game.view_camera().1;
        let yaw = game.ui.yaw;
        let (ox, oy) = camera_origin(combat.cols, combat.rows, size, w, h, pan, zoom, yaw);
        Self {
            size,
            w,
            h,
            ox,
            oy,
            zoom,
            yaw,
        }
    }

    fn project(&self, p: &Placement, local: [f32; 3], scale: f32, width: f32) -> [f32; 2] {
        let (s, c) = p.face.sin_cos();
        let rx = local[0] * c - local[2] * s;
        let rz = local[0] * s + local[2] * c;
        let (sx, sy) = world_to_iso(
            p.x + rx * scale * width,
            p.ground + local[1] * scale,
            p.z + rz * scale * width,
        );
        [
            (self.ox + sx * self.zoom) / self.w,
            (self.oy + sy * self.zoom) / self.h,
        ]
    }

    fn place(&self, game: &Game, combat: &CombatState, u: &Unit) -> Placement {
        let cell = core_hex(u);
        let (mut x, mut z, glide_from) = glide_world(game, &u.id, cell, self.size, self.yaw);
        let ground_at = |c: crate::hex::Axial| {
            combat
                .terrain
                .iter()
                .find(|(h, _)| *h == c)
                .map(|(_, tr)| terrain_height(*tr, self.size).max(0.0))
                .unwrap_or(0.0)
        };
        let ground = match glide_from {
            Some((from, k)) => ground_at(from) + (ground_at(cell) - ground_at(from)) * k,
            None => ground_at(cell),
        };
        let (clip, _) = game.fx.clip_of_visual(&u.id);
        if game.fx.hitstop > 0.0 && clip == crate::fx::FightClip::Hurt {
            let jitter = if ((game.fx.wall * 90.0) as i32) % 2 == 0 {
                1.0
            } else {
                -1.0
            };
            let amp = self.size * 0.045;
            x += jitter * amp;
            z -= jitter * amp * 0.6;
        }
        if let Some((d, _)) = game.fx.flinch_of(&u.id) {
            let (dx, dz) = crate::iso::rotate_yaw(d[0], d[1], self.yaw);
            x += dx * self.size;
            z += dz * self.size;
        }
        let face = (u.facing.rem_euclid(6) as f32) * std::f32::consts::FRAC_PI_3
            + (self.yaw as f32) * std::f32::consts::FRAC_PI_2
            + std::f32::consts::PI;
        Placement {
            x,
            z,
            ground,
            face,
            unit_size: self.size * figure_size(&u.template_id),
        }
    }

    fn pose(&self, game: &Game, combat: &CombatState, u: &Unit, p: &Placement) -> PoseInput {
        let acting = current_unit(combat).map(|a| a.id == u.id).unwrap_or(false);
        let hurt = game.fx.hitstop > 0.0 || game.fx.flash > 0.0;
        let (clip, clip_u) = game.fx.clip_of_visual(&u.id);
        PoseInput {
            x: p.x,
            z: p.z,
            size: p.unit_size,
            facing: u.facing,
            cam_yaw: self.yaw,
            time: game.fx.visual_time()
                + (u.id.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32)) as f32) * 0.07,
            color: u.color,
            side: u.side,
            acting,
            hurt: hurt && acting,
            trans: u.trans,
            clip,
            clip_u,
        }
    }
}

/// Move a banner upward until its lower edge clears the figure's top.
pub(crate) fn above_figure(f: &Floater, center_x: f32, top: f32, h: f32) -> Floater {
    let mut out = f.clone();
    let rise = (f.vy * (f.max - f.life).max(0.0)).min(0.0);
    let pad = 8.0 / h.max(1.0);
    let rect = out.plate_rect();
    let below_text = rect[1] + rect[3] - out.y;
    out.y = top + rise - pad - below_text;
    let text_w = crate::font::text_w(&out.text, out.glyph_h());
    out.x = center_x - text_w * 0.5;
    out
}

impl Renderer {
    fn figure_top(&self, game: &Game, combat: &CombatState, view: &View, u: &Unit) -> [f32; 2] {
        let p = view.place(game, combat, u);
        let env = envelopes();
        let points: &[[f32; 3]];
        let scale;
        let width;
        let mut warrior = false;
        if warrior_for(self, &u.template_id, u.side).is_some() {
            points = &env.warrior;
            scale = p.unit_size * WARRIOR_SCALE;
            width = WARRIOR_WIDTH;
            warrior = true;
        } else if yoma_for(self, &u.template_id, u.side).is_some() {
            points = match crate::yoma::variant_mesh(&u.template_id, &u.id) {
                "yoma_stretch" => &env.stretch,
                crate::yoma::SKITTER_MESH => &env.skitter,
                _ => &env.common,
            };
            scale = p.unit_size * YOMA_PROC_SCALE * unit_tier_scale(&u.template_id, u.side);
            width = YOMA_PROC_WIDTH;
        } else if boss_for(self, &u.template_id, u.side).is_some() {
            points = if u.template_id == "ophelia" {
                &env.ophelia
            } else {
                &env.worm
            };
            scale = p.unit_size * BOSS_PROC_SCALE * unit_tier_scale(&u.template_id, u.side);
            width = BOSS_PROC_WIDTH;
        } else if let Some((kind, _, _)) = archive_mesh_for(self, &u.template_id, u.side) {
            points = &env.warrior;
            scale = p.unit_size * archive_scale_mul(kind) * unit_tier_scale(&u.template_id, u.side);
            width = archive_body(kind).width;
        } else {
            points = &env.warrior;
            scale = p.unit_size * WARRIOR_SCALE;
            width = 1.0;
        }
        let base = view.project(&p, [0.0; 3], scale, width);
        let mut top = base[1] - 0.5 * scale * view.zoom / view.h;
        for &q in points {
            top = top.min(view.project(&p, q, scale, width)[1]);
        }
        if warrior {
            let joints = crate::warrior::warrior_palette(&view.pose(game, combat, u, &p));
            let crown = crate::warrior::HEAD_CROWN;
            for d in [
                [0.0, 0.0, 0.0],
                [0.06, 0.0, 0.0],
                [-0.06, 0.0, 0.0],
                [0.0, 0.0, 0.06],
                [0.0, 0.0, -0.06],
            ] {
                let q = skin(
                    &joints[2],
                    [crown[0] + d[0], crown[1] + d[1], crown[2] + d[2]],
                );
                top = top.min(view.project(&p, q, scale, width)[1]);
            }
            // Head position keeps the banner centered when she leans.
            let eye = skin(
                &joints[2],
                [crate::warrior::EYE_FORWARD, crate::warrior::EYE_HEIGHT, 0.0],
            );
            let e = view.project(&p, eye, scale, width);
            return [e[0], top];
        }
        // Raised claws and stretched attacks can rise above the bind pose.
        let (clip, _) = game.fx.clip_of_visual(&u.id);
        let animated = !matches!(clip, crate::fx::FightClip::Idle);
        if animated {
            top -= 0.06 * scale * view.zoom / view.h;
        } else {
            top -= 0.025 * scale * view.zoom / view.h;
        }
        [base[0], top]
    }

    pub(in crate::gpu) fn outcome_above_unit(&self, game: &Game, f: &Floater) -> Option<Floater> {
        if !f.outcome || !matches!(game.mode, Mode::Combat | Mode::Result) {
            return None;
        }
        let combat = game.combat.as_ref()?;
        let age = (f.max - f.life).max(0.0);
        let lift = if f.kill {
            crate::fx::KILL_PLATE_LIFT
        } else {
            0.0
        };
        let origin = [f.x + 0.03, f.y - f.vy * age + 0.07 + lift];
        let view = View::new(game, combat);

        let cached = f.anchor.borrow().clone();
        let unit = match cached
            .as_ref()
            .and_then(|id| combat.units.iter().find(|u| &u.id == id))
        {
            Some(u) => Some(u),
            None => {
                let damage = f
                    .text
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<i32>().ok());
                let mut best: Option<(&Unit, f32)> = None;
                for u in &combat.units {
                    let cell = core_hex(u);
                    let now = game.hex_screen(cell);
                    let base = crate::iso::hex_to_screen(
                        cell,
                        view.w,
                        view.h,
                        combat.cols,
                        combat.rows,
                        game.ui.pan,
                        game.ui.zoom,
                        8.0,
                        game.ui.yaw,
                    );
                    let dist = |q: [f32; 2]| {
                        (((q[0] - origin[0]) * view.w).powi(2)
                            + ((q[1] - origin[1]) * view.h).powi(2))
                        .sqrt()
                    };
                    let d = dist(now).min(dist(base));
                    let recorded = damage.is_some_and(|n| game.fx.recent_hit_matches(&u.id, n));
                    // Prefer the unit whose recorded damage matches this banner.
                    let score = if recorded { d * 0.25 } else { d };
                    let limit = (view.size * view.zoom * 1.8).max(24.0);
                    if d <= limit || (recorded && d <= limit * 2.0) {
                        if best.map_or(true, |(_, b)| score < b) {
                            best = Some((u, score));
                        }
                    }
                }
                if let Some((u, _)) = best {
                    *f.anchor.borrow_mut() = Some(u.id.clone());
                }
                best.map(|(u, _)| u)
            }
        }?;
        let [x, top] = self.figure_top(game, combat, &view, unit);
        Some(above_figure(f, x, top, view.h))
    }

    pub(in crate::gpu) fn draw_yoki_eyes(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        game: &Game,
    ) {
        if game.mode != Mode::Combat {
            return;
        }
        let Some(combat) = game.combat.as_ref() else {
            return;
        };
        for u in &combat.units {
            if u.dead
                || u.template_id != "clare"
                || warrior_for(self, &u.template_id, u.side).is_none()
            {
                continue;
            }
            let Some(fx) = game.fx.yoki_eyes(&u.id, u.max_hp) else {
                continue;
            };
            let view = View::new(game, combat);
            let p = view.place(game, combat, u);
            let joints = crate::warrior::warrior_palette(&view.pose(game, combat, u, &p));
            let eyes = crate::warrior::clare_eye_centers();
            let scale = p.unit_size * WARRIOR_SCALE;
            let f = skin(
                &joints[2],
                [crate::warrior::EYE_FORWARD, crate::warrior::EYE_HEIGHT, 0.0],
            );
            let mid = skin(&joints[2], [0.0, crate::warrior::EYE_HEIGHT, 0.0]);
            let (s, c) = p.face.sin_cos();
            let dx = f[0] - mid[0];
            let dz = f[2] - mid[2];
            let facing = (dx * c - dz * s) + (dx * s + dz * c);
            let facing = facing / (dx * dx + dz * dz).sqrt().max(1e-5);
            // The camera looks from +X/+Z. Hide the glints behind her head.
            let visible = ((facing + 0.65) / 0.30).clamp(0.0, 1.0);
            if visible <= 0.0 {
                continue;
            }
            let eye_px = crate::warrior::EYE_WIDTH * scale * view.zoom;
            let circle = self.tex("kenney/fx/circle.png");
            let star = self.tex("kenney/fx/star.png");
            let mut draw = |view_tex, center: [f32; 2], diameter: f32, color: [f32; 4]| {
                let sw = diameter / view.w;
                let sh = diameter / view.h;
                self.blit_toned(
                    rc,
                    view_tex,
                    self.sampler,
                    [center[0] - sw * 0.5, center[1] - sh * 0.5, sw, sh],
                    [0.0, 0.0, 1.0, 1.0],
                    color,
                    [0.0, 0.0, -1.0, 0.0],
                );
            };
            let mut centers = [[0.0; 2]; 2];
            // A narrow warm-dark edge separates the gold from her pale hair.
            for eye in eyes.iter() {
                let center = view.project(&p, skin(&joints[2], *eye), scale, WARRIOR_WIDTH);
                let backing = eye_px * (2.6 + 1.0 * fx.flare) / 0.50;
                draw(circle, center, backing, [0.20, 0.09, 0.01, 0.55 * fx.glow * visible]);
            }
            if fx.flare > 0.0 {
                let e0 = view.project(&p, skin(&joints[2], eyes[0]), scale, WARRIOR_WIDTH);
                let e1 = view.project(&p, skin(&joints[2], eyes[1]), scale, WARRIOR_WIDTH);
                let center = [(e0[0] + e1[0]) * 0.5, (e0[1] + e1[1]) * 0.5];
                draw(
                    star,
                    center,
                    eye_px * (2.0 + 4.0 * fx.flare) / 0.36,
                    [0.35, 0.15, 0.01, 0.75 * fx.flare.sqrt() * visible],
                );
            }
            for (i, eye) in eyes.iter().enumerate() {
                let center = view.project(&p, skin(&joints[2], *eye), scale, WARRIOR_WIDTH);
                centers[i] = center;
                // Compensate for the transparent padding in the existing sprites.
                let halo = 2.0 * eye_px / 0.50;
                draw(
                    circle,
                    center,
                    halo * (1.0 + 0.7 * fx.flare),
                    [1.0, 0.72, 0.12, (fx.glow * visible).clamp(0.0, 1.0)],
                );
                draw(
                    circle,
                    center,
                    eye_px * 2.0,
                    [1.0, 0.88, 0.38, (fx.glow * visible).clamp(0.0, 1.0)],
                );
                if fx.flare > 0.0 {
                    let diameter = eye_px * (2.0 + 4.0 * fx.flare) / 0.44;
                    draw(
                        star,
                        center,
                        diameter,
                        [1.0, 0.78, 0.16, fx.flare.sqrt() * visible],
                    );
                }
            }
            if fx.flare > 0.0 {
                let center = [
                    (centers[0][0] + centers[1][0]) * 0.5,
                    (centers[0][1] + centers[1][1]) * 0.5,
                ];
                let diameter = eye_px * (2.0 + 4.0 * fx.flare) / 0.44;
                draw(
                    star,
                    center,
                    diameter,
                    [1.0, 0.86, 0.30, fx.flare.sqrt() * visible],
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_banner_bottom_stays_above_figure() {
        let mut fx = crate::fx::Fx::default();
        for kill in [false, true] {
            fx.emit_outcome(0.5, 0.5, "solid", 32);
            let mut f = fx.floaters.last().unwrap().clone();
            f.kill = kill;
            for top in [0.15, 0.4, 0.7] {
                for elapsed in [0.0, 0.3, 1.0] {
                    f.life = f.max - elapsed;
                    let out = above_figure(&f, 0.5, top, 800.0);
                    let r = out.plate_rect();
                    assert!(r[1] + r[3] < top);
                    assert!((r[0] + r[2] * 0.5 - 0.5).abs() < 1e-4);
                }
            }
        }
    }

    #[test]
    fn only_outcomes_are_marked_for_overhead_placement() {
        let mut fx = crate::fx::Fx::default();
        fx.emit_outcome(0.5, 0.5, "miss", 0);
        fx.emit_hint(0.5, 0.5, "FLASH READY".to_string());
        fx.emit_heal(0.5, 0.5, 4);
        assert_eq!(
            fx.floaters.iter().map(|f| f.outcome).collect::<Vec<_>>(),
            vec![true, false, false]
        );
    }

    #[test]
    fn clare_eye_centers_come_from_the_emissive_eyes() {
        let eyes = crate::warrior::clare_eye_centers();
        assert!((eyes[0][2] + 0.016).abs() < 0.002, "{eyes:?}");
        assert!((eyes[1][2] - 0.016).abs() < 0.002, "{eyes:?}");
        for eye in eyes {
            assert!((eye[1] - crate::warrior::EYE_HEIGHT).abs() < 0.002);
            assert!((eye[0] - crate::warrior::EYE_FORWARD).abs() < 0.002);
        }
    }
}
