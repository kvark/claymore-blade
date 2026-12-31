use super::*;
use crate::mapart;

thread_local! {
    /// Party marker follow state: drawn x, y and the time it was last drawn
    /// (NaN until the first map frame). Presentation only; kept here rather
    /// than in the renderer so the renderer's constructor stays untouched.
    static MAP_GLIDE: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([f32::NAN; 3]) };
    /// Pending background bake of the world-map art (None once uploaded).
    static MAP_BAKE: std::cell::RefCell<Option<mapart::Bake>> = const { std::cell::RefCell::new(None) };
    /// Map art uploaded, kept apart from the renderer's images so the renderer needs no new field.
    static MAP_READY: std::cell::RefCell<Vec<(&'static str, GpuTex)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Set once the bake has handed out every texture.
    static MAP_DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Bake the world-map art off the startup path and upload what is ready.
/// Called once per frame from the app loop, which is the only place that
/// holds the GPU context; cheap when nothing is pending.
pub(crate) fn poll_map_art(context: &gpu::Context) {
    if MAP_DONE.get() {
        return;
    }
    MAP_BAKE.with(|b| {
        let mut b = b.borrow_mut();
        let bake = b.get_or_insert_with(mapart::Bake::start);
        for (key, w, h, px) in bake.poll() {
            let tex = super::util::upload_rgba_maybe_srgb(context, key, w, h, &px);
            MAP_READY.with(|r| r.borrow_mut().push((key, tex)));
        }
        if bake.done() {
            *b = None;
            MAP_DONE.set(true);
        }
    });
}

/// Glide rate (1/s) of the party marker toward the true position: tight for
/// the small gaps of walking, softer for a jump so it eases across the map.
const GLIDE_NEAR: f32 = 16.0;
const GLIDE_FAR: f32 = 6.5;

/// One step of the marker's eased follow, frame-rate independent. The party's
/// true position (rules, interaction radius) is never touched; only where the
/// marker is drawn trails it.
pub(crate) fn glide_toward(cur: [f32; 2], target: [f32; 2], dt: f32) -> [f32; 2] {
    let (dx, dy) = (target[0] - cur[0], target[1] - cur[1]);
    let d = (dx * dx + dy * dy).sqrt();
    if d < 4e-4 {
        return target;
    }
    let t = ((d - 0.015) / (0.12 - 0.015)).clamp(0.0, 1.0);
    let rate = GLIDE_NEAR + (GLIDE_FAR - GLIDE_NEAR) * t * t * (3.0 - 2.0 * t);
    let k = 1.0 - (-rate * dt.max(0.0)).exp();
    [cur[0] + dx * k, cur[1] + dy * k]
}

/// On-screen sRGB colour to the linear tint the flat shader multiplies (the
/// swapchain is sRGB, so raw values would wash out).
fn lin(c: [f32; 4]) -> [f32; 4] {
    [c[0].powf(2.2), c[1].powf(2.2), c[2].powf(2.2), c[3]]
}

/// Ink and plate colours for a pin: (glyph, halo) by status.
fn pin_colors(st: Option<crate::world::WorldStatus>, pulse: f32) -> ([f32; 4], [f32; 4]) {
    use crate::world::WorldStatus as S;
    match st {
        // The one red accent: a beating blood-red glow behind a black pin.
        Some(S::Beacon) => ([0.07, 0.06, 0.07, 1.0], [0.72, 0.10, 0.10, 0.60 + 0.28 * pulse]),
        Some(S::Cleared) => ([0.40, 0.40, 0.37, 0.92], [0.70, 0.66, 0.55, 0.50]),
        Some(S::Locked) => ([0.22, 0.21, 0.22, 0.45], [0.66, 0.62, 0.52, 0.22]),
        Some(S::Dead) => ([0.42, 0.06, 0.07, 1.0], [0.20, 0.17, 0.16, 0.55]),
        _ => ([0.09, 0.08, 0.09, 1.0], [0.74, 0.68, 0.54, 0.80]),
    }
}

/// Pin height as a fraction of the screen, by kind.
fn pin_height(kind: &str) -> f32 {
    match kind {
        "city" | "keep" | "office" => 0.135,
        "wild" => 0.10,
        _ => 0.115,
    }
}

impl Renderer {
    /// A world-map texture, or None until the background bake uploaded it.
    fn map_tex(&self, key: &str) -> Option<gpu::TextureView> {
        MAP_READY.with(|r| r.borrow().iter().find(|(k, _)| *k == key).map(|(_, t)| t.view))
    }

    pub(super) fn draw_world(&self, pass: &mut gpu::RenderCommandEncoder, game: &Game, w: f32, h: f32) {
        let mut rc = pass.with(&self.flat);
        // Until the bake lands, the map is bare ink.
        let Some(map) = self.map_tex(mapart::MAP_KEY) else {
            self.rect(&mut rc, [0.0, 0.0, 1.0, 1.0], lin([0.06, 0.05, 0.06, 1.0]));
            return;
        };
        self.blit(&mut rc, map, [0.0, 0.0, 1.0, 1.0], [1.0; 4]);
        // Fog of war: deep ink on unexplored; softer ash rim at the vision edge.
        {
            use crate::world::{is_explored, is_explored_rim, EXPLORED_H, EXPLORED_W};
            let deep = lin([0.07, 0.06, 0.075, 0.95]);
            let rim = deep;
            let blot = self.map_tex(mapart::BLOT_KEY);
            for row in 0..EXPLORED_H {
                let mut col = 0usize;
                while col < EXPLORED_W {
                    if is_explored(&game.world, col, row) {
                        col += 1;
                        continue;
                    }
                    let rim_cell = is_explored_rim(&game.world, col, row);
                    let start = col;
                    while col < EXPLORED_W
                        && !is_explored(&game.world, col, row)
                        && is_explored_rim(&game.world, col, row) == rim_cell
                    {
                        col += 1;
                    }
                    let x0 = start as f32 / EXPLORED_W as f32;
                    let x1 = col as f32 / EXPLORED_W as f32;
                    let y0 = row as f32 / EXPLORED_H as f32;
                    let y1 = (row + 1) as f32 / EXPLORED_H as f32;
                    if rim_cell && blot.is_none() {
                        // Blot sprite not baked yet: plain cells for now.
                        self.rect(&mut rc, [x0, y0, x1 - x0, y1 - y0], rim);
                    } else if rim_cell {
                        let blot = blot.unwrap();
                        // Ragged ink blots instead of stair-stepped squares.
                        for c in start..col {
                            let (cx, cy) = ((c as f32 + 0.5) / EXPLORED_W as f32, (row as f32 + 0.5) / EXPLORED_H as f32);
                            let (bw, bh) = (2.7 / EXPLORED_W as f32, 2.7 / EXPLORED_H as f32);
                            self.blit_uv(&mut rc, blot, self.sampler, [cx - bw * 0.5, cy - bh * 0.5, bw, bh], [0.0, 0.0, 1.0, 1.0], rim);
                        }
                    } else {
                        self.rect(&mut rc, [x0, y0, x1 - x0, y1 - y0], deep);
                    }
                }
            }
        }
        let t = game.fx.time;
        let aspect = h / w.max(1.0);
        let pulse = (t * 2.4).sin() * 0.5 + 0.5;
        let icons = self.map_tex(mapart::ICON_KEY);
        if let Some(icons) = icons {
            for loc in crate::catalog::LOCATIONS {
                // Hide pins under the shroud until their cell is explored.
                if !crate::world::map_explored_at(&game.world, loc.x, loc.y) {
                    continue;
                }
                let ls = game.world.locations.get(loc.id);
                let st = ls.map(|s| s.status);
                let dead = st == Some(crate::world::WorldStatus::Dead);
                let cell = if dead { mapart::RUINS_CELL } else { mapart::icon_cell(loc.id, loc.kind) };
                let (ink, plate) = pin_colors(st, pulse);
                let (ink, plate) = (lin(ink), lin(plate));
                let ph = pin_height(loc.kind);
                let pw = ph * aspect;
                // The icon's ground line sits at 108/128 of its cell.
                let rect = [loc.x - pw * 0.5, loc.y - ph * (108.0 / 128.0), pw, ph];
                self.blit_uv(&mut rc, icons, self.sampler, rect, mapart::icon_uv(cell, true), plate);
                self.blit_uv(&mut rc, icons, self.sampler, rect, mapart::icon_uv(cell, false), ink);
                // Name plate under the pin; a beacon also shows its hours left.
                let gh = 0.016;
                let mut label = loc.name.to_uppercase();
                if st == Some(crate::world::WorldStatus::Locked) {
                    label = "???".into();
                }
                let hours = match (st, ls) {
                    (Some(crate::world::WorldStatus::Beacon), Some(ls)) if ls.hours_left > 0.0 => Some(format!(" {:.0}H", ls.hours_left)),
                    (Some(crate::world::WorldStatus::Dead), _) => Some(" DARK".to_string()),
                    _ => None,
                };
                let gw = crate::font::glyph_w(gh);
                let n = label.chars().count() + hours.as_ref().map_or(0, |s| s.chars().count());
                let tw = gw * n as f32;
                let (tx, ty) = (loc.x - tw * 0.5, loc.y + 0.012);
                self.rect(&mut rc, [tx - 0.006, ty - 0.004, tw + 0.012, gh + 0.008], lin([0.07, 0.065, 0.07, 0.74]));
                let name_tint = if st == Some(crate::world::WorldStatus::Locked) { lin([0.62, 0.58, 0.50, 0.7]) } else { lin([0.92, 0.88, 0.76, 1.0]) };
                self.text_tint(&mut rc, &label, tx, ty, gh, name_tint);
                if let Some(extra) = hours {
                    self.text_tint(&mut rc, &extra, tx + gw * label.chars().count() as f32, ty, gh, lin([0.92, 0.25, 0.22, 1.0]));
                }
            }
        }
        // Clare party marker: the inked Claymore, eased toward the true spot.
        let facing = if game.facing >= 0.0 { 1.0 } else { -1.0 };
        let (_, lean_x, lean_y, squash, stretch) = party_bob_lean(game, facing);
        let target = [game.world.party_x + lean_x, game.world.party_y + lean_y];
        let prev = MAP_GLIDE.get();
        // Snap on a first draw or after time away (town, hunt): glide is for
        // movement seen on the map, not for returning to it.
        let cur = if prev[2].is_nan() || t < prev[2] || t - prev[2] > 0.25 {
            target
        } else {
            glide_toward([prev[0], prev[1]], target, t - prev[2])
        };
        MAP_GLIDE.set([cur[0], cur[1], t]);
        let lift = if game.walking {
            (game.step_acc / crate::game::WORLD_STEP_PERIOD * std::f32::consts::TAU).sin().abs() * 0.010
        } else {
            ((t * 2.4).sin() * 0.5 + 0.5) * 0.004
        };
        let frame = if game.walking {
            (game.step_acc / crate::game::WORLD_STEP_PERIOD * 2.0) as usize % 2
        } else {
            (t * 1.1) as usize % 2
        };
        let mh = 0.135 * stretch;
        let mw = 0.135 * (mapart::MARKER_W / mapart::MARKER_H) * aspect * squash;
        // The ring sits at 217/240 of the frame; that is where she stands.
        let rect = [cur[0] - mw * 0.5, cur[1] - mh * (217.0 / 240.0) - lift, mw, mh];
        if let Some(marker) = self.map_tex(mapart::MARKER_KEY) {
        self.blit_uv(
            &mut rc,
            marker,
            self.sampler,
            rect,
            mapart::marker_uv(frame, facing < 0.0),
            [1.0; 4],
        );
        }
    }

    /// Island HUD chips / prompts — drawn after the party mesh so they stay readable.
    pub(super) fn draw_world_hud(
        &self,
        pass: &mut gpu::RenderCommandEncoder,
        game: &Game,
        _w: f32,
        _h: f32,
    ) {
        let mut rc = pass.with(&self.flat);
        // Ink strip with a blood-red hairline, in place of the brown panel.
        self.rect(&mut rc, [0.0, 0.0, 1.0, 0.08], lin([0.08, 0.07, 0.08, 0.94]));
        self.rect(&mut rc, [0.0, 0.078, 1.0, 0.003], lin([0.62, 0.08, 0.09, 1.0]));
        self.text(
            &mut rc,
            &format!(
                "CLARE  NO.{}   {}   KARMA {}{}",
                game.world.rank,
                clock_label(game.world.hours),
                game.world.karma,
                if game.world.raki { "   RAKI" } else { "" }
            ),
            0.03,
            0.025,
            0.014,
        );
        self.prompt(&mut rc, "kenney/prompt/w.png", 0.03, 0.90, 0.04);
        self.prompt(&mut rc, "kenney/prompt/a.png", 0.075, 0.945, 0.04);
        self.prompt(&mut rc, "kenney/prompt/s.png", 0.12, 0.90, 0.04);
        self.prompt(&mut rc, "kenney/prompt/d.png", 0.165, 0.945, 0.04);
        self.text(&mut rc, "WALK", 0.22, 0.95, 0.012);
        self.kenney_btn(
            &mut rc,
            "kenney/ui/button-brown.png",
            hud::world_codex(),
            "CODEX",
            false,
        );
        self.draw_fx(&mut rc, game);
    }

    pub(super) fn draw_town(&self, pass: &mut gpu::RenderCommandEncoder, game: &Game, _w: f32, _h: f32) {
        let mut rc = pass.with(&self.flat);
        let id = game
            .world
            .last_town
            .clone()
            .unwrap_or_else(|| "doga".into());
        let loc = crate::catalog::location(&id);
        let art = loc.map(|l| l.art).unwrap_or("art/tavern.jpg");
        self.blit(&mut rc, self.tex(art), [0.0, 0.0, 1.0, 1.0], [1.0; 4]);
        self.rect(&mut rc, [0.0, 0.0, 1.0, 1.0], [0.04, 0.03, 0.02, 0.42]);
        self.blit_px(
            &mut rc,
            self.tex("kenney/ui/panel-brown.png"),
            [0.05, 0.07, 0.55, 0.28],
            [0.48, 0.38, 0.28, 0.78],
        );
        if let Some(loc) = loc {
            self.text(&mut rc, loc.name, 0.08, 0.10, 0.024);
            self.text(&mut rc, loc.region, 0.08, 0.16, 0.014);
            let dead = game
                .world
                .locations
                .get(loc.id)
                .map(|s| s.status == crate::world::WorldStatus::Dead)
                .unwrap_or(false);
            let blurb = if dead {
                crate::dialog::RESULT_LATE
            } else {
                loc.blurb
            };
            self.text(&mut rc, blurb, 0.08, 0.24, 0.012);
        }
        let nest = game
            .world
            .last_town
            .as_deref()
            .and_then(|id| game.world.locations.get(id))
            .map(|s| s.status == crate::world::WorldStatus::Dead)
            .unwrap_or(false);
        self.kenney_btn(
            &mut rc,
            if nest { "kenney/ui/button-red.png" } else { "kenney/ui/button.png" },
            hud::town_hunt(),
            if nest { "NEST" } else { "HUNT" },
            false,
        );
        self.kenney_btn(&mut rc, "kenney/ui/button-grey.png", hud::town_rest(), "REST", false);
        self.kenney_btn(&mut rc, "kenney/ui/button-brown.png", hud::town_leave(), "LEAVE", false);
        self.draw_fx(&mut rc, game);
    }
}

/// Shared step bob / lean with the 2D portrait path (normalized map space).
fn party_bob_lean(game: &Game, facing: f32) -> (f32, f32, f32, f32, f32) {
    let step = if game.walking {
        (game.step_acc / crate::game::WORLD_STEP_PERIOD * std::f32::consts::TAU).sin()
    } else {
        (game.fx.time * 2.2).sin()
    };
    let bob = if game.walking {
        step.abs() * 0.014 + step * 0.003
    } else {
        (game.fx.time * 3.4).sin() * 0.004
    };
    let lean_x = if game.walking { facing * 0.007 } else { 0.0 };
    let lean_y = if game.walking { game.facing_y * 0.006 } else { 0.0 };
    let squash = if game.walking {
        1.0 + step.abs() * 0.09
    } else {
        1.0
    };
    let stretch = if game.walking {
        1.0 - step.abs() * 0.07
    } else {
        1.0
    };
    (bob, lean_x, lean_y, squash, stretch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WorldStatus as S;

    #[test]
    fn glide_converges_without_overshoot() {
        let target = [0.7, 0.4];
        let mut p = [0.2, 0.8];
        let mut last = f32::MAX;
        for _ in 0..240 {
            p = glide_toward(p, target, 1.0 / 60.0);
            let d = ((p[0] - target[0]).powi(2) + (p[1] - target[1]).powi(2)).sqrt();
            assert!(d <= last + 1e-6, "marker moved away from the target");
            assert!(p[0] <= target[0] + 1e-6 && p[1] >= target[1] - 1e-6, "overshoot");
            last = d;
        }
        assert_eq!(p, target, "settles exactly on the true position");
    }

    #[test]
    fn glide_is_frame_rate_independent() {
        let (a, b) = ([0.30, 0.50], [0.34, 0.52]);
        let one = glide_toward(a, b, 1.0 / 30.0);
        let half = glide_toward(glide_toward(a, b, 1.0 / 60.0), b, 1.0 / 60.0);
        assert!((one[0] - half[0]).abs() < 1e-3 && (one[1] - half[1]).abs() < 1e-3);
    }

    #[test]
    fn walking_barely_trails_the_party_but_jumps_ease() {
        // At walking speed the drawn marker stays within ~half a percent of
        // the true spot, well inside the town-entry radius.
        let speed = crate::game::WORLD_WALK_SPEED;
        let (mut truth, mut drawn) = (0.2f32, 0.2f32);
        for _ in 0..600 {
            truth += speed / 60.0;
            drawn = glide_toward([drawn, 0.5], [truth, 0.5], 1.0 / 60.0)[0];
        }
        assert!(truth - drawn < 0.006, "lag {}", truth - drawn);
        assert!(truth - drawn < crate::world::TOWN_ENTER_RADIUS * 0.2);
        // A jump across the map does not teleport in one frame.
        let p = glide_toward([0.1, 0.5], [0.8, 0.5], 1.0 / 60.0);
        assert!(p[0] > 0.1 && p[0] < 0.2, "first frame step {}", p[0]);
    }

    #[test]
    fn zero_dt_holds_still() {
        assert_eq!(glide_toward([0.3, 0.3], [0.6, 0.6], 0.0), [0.3, 0.3]);
    }

    #[test]
    fn only_beacons_glow_red() {
        let red = |p: [f32; 4]| p[0] > 2.0 * p[1].max(p[2]);
        for st in [None, Some(S::Quiet), Some(S::Cleared), Some(S::Locked), Some(S::Dead)] {
            assert!(!red(pin_colors(st, 1.0).1), "{st:?} plate must stay paper");
        }
        let (ink, plate) = pin_colors(Some(S::Beacon), 0.5);
        assert!(red(plate), "beacon glow is the blood-red accent");
        assert!(ink[0] < 0.2 && ink[1] < 0.2, "the beacon pin itself stays black");
        assert!(pin_colors(Some(S::Beacon), 1.0).1[3] > pin_colors(Some(S::Beacon), 0.0).1[3], "it pulses");
    }

    #[test]
    fn lin_darkens_and_keeps_alpha() {
        let c = lin([0.5, 1.0, 0.0, 0.3]);
        assert!(c[0] < 0.25 && (c[1] - 1.0).abs() < 1e-6 && c[2] == 0.0 && c[3] == 0.3);
    }
}
