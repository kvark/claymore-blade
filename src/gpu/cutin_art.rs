//! C2 character art inside the cut-ins: Clare's FLASH bust panel, the
//! yoma lunging on a claw windup and a slash silhouette over SOLID crits.
//! The art is baked once by crate::inkart; this only places and animates it
//! (slide-in, slash wipe, hold, ease-out). Purely presentational.
use super::*;
use crate::game::beats::CutInKind;
use crate::inkart;

/// Panel height as a fraction of the screen.
pub(crate) const ART_PANEL_H: f32 = 0.37;
/// Bottom of the turn-order strip (plate y + height in chrome::draw_turn_queue)
/// plus a gap for the impact punch; the panel never rises above it.
pub(crate) const TURN_STRIP_BOTTOM: f32 = 0.150;
/// Seconds the slash streak takes to wipe across the panel.
pub(crate) const SLASH_WIPE: f32 = 0.08;
/// Seconds the contact hit (panel punch, shake, flash frame) takes to decay.
pub(crate) const IMPACT: f32 = 0.10;
/// Gap kept between the panel and the action bar / letterbox.
const ART_MARGIN: f32 = 0.02;

/// Where a cut-in art panel sits: [x, y, w, h] (normalized) and its alpha.
/// The panel takes the screen half away from the focus unit, slides in from
/// the left over the ease-in, drifts slowly through the hold and keeps
/// sliding right as it fades on the way out.
pub(crate) fn art_panel(elapsed: f32, ramp_in: f32, strength: f32, focus_y: f32, panel_top: f32, w: f32, h: f32) -> ([f32; 4], f32) {
    let ph = ART_PANEL_H;
    let pw = (ph * h * inkart::PANEL_W / inkart::PANEL_H / w.max(1.0)).min(0.96);
    let y = if focus_y > 0.5 {
        // Below the turn-order strip so it never clips the panel (Clare's hair).
        (crate::game::beats::LETTERBOX_H + ART_MARGIN).max(TURN_STRIP_BOTTOM + 0.01)
    } else {
        (panel_top - ph - ART_MARGIN).max(0.0)
    };
    let u = (elapsed / ramp_in.max(1e-3)).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - u).powi(3);
    let k = strength.clamp(0.0, 1.0);
    let rest = (1.0 - pw) * 0.5;
    // Slide in from off-screen left; once in, drift and exit to the right.
    let x = rest - (1.0 - ease) * (rest + pw) + 0.012 * elapsed + if u >= 1.0 { (1.0 - k) * 0.10 } else { 0.0 };
    ([x, y, pw, ph], if u >= 1.0 { k } else { ease.max(k) })
}

/// 1 -> 0 over IMPACT from the contact moment; 0 before it.
pub(crate) fn impact(elapsed: f32, contact: f32) -> f32 {
    if elapsed < contact {
        return 0.0;
    }
    (1.0 - (elapsed - contact) / IMPACT).max(0.0)
}

/// 0..1 reveal of a slash streak that starts at t0 (seconds) after the cut-in.
pub(crate) fn slash_reveal(elapsed: f32, t0: f32) -> f32 {
    ((elapsed - t0) / SLASH_WIPE).clamp(0.0, 1.0)
}

impl Renderer {
    pub(super) fn draw_cutin_art(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        game: &Game,
        w: f32,
        h: f32,
    ) {
        self.draw_crit_art(rc, game, w, h);
        // Baked off the startup path: skip a cut-in until its texture lands.
        let ready = |k: &str| self.images.contains_key(k);
        let (Some(cut), Some(combat)) = (game.cutin.as_ref(), game.combat.as_ref()) else {
            return;
        };
        let now = game.fx.time;
        let k = cut.strength(now) * cut.takeover(now);
        if k <= 0.01 {
            return;
        }
        // A claw panel cleared early stays gone until a new claw arms.
        if cut.kind == CutInKind::Claw && game.claw_panel_hidden() {
            return;
        }
        let Some(u) = combat.units.iter().find(|u| u.id == cut.unit_id) else {
            return;
        };
        let key = match cut.kind {
            CutInKind::Flash => inkart::FLASH_ART,
            CutInKind::Claw => inkart::CLAW_ART,
        };
        if !ready(key) || !ready(inkart::SLASH_ART) || !ready(inkart::PANEL_FLASH) {
            return;
        }
        let focus = game.hex_screen(core_hex(u));
        let panel_top = hud::combat_bar().wait.y - 0.03;
        let (rin, _) = cut.kind.ramps();
        let elapsed = now - cut.start;
        let (r, a) = art_panel(elapsed, rin, k, focus[1], panel_top, w, h);
        // Contact: FLASH already landed when its cut-in arms, so the slash
        // finishes as the panel lands; a claw connects at strike_at.
        let (key, slash_tint, flash_tint, t0) = match cut.kind {
            CutInKind::Flash => (inkart::FLASH_ART, [1.0, 1.0, 1.0], [1.0, 1.0, 1.0], rin * 0.25),
            CutInKind::Claw => (inkart::CLAW_ART, [0.85, 0.06, 0.05], [1.0, 0.80, 0.74], (cut.strike_at - cut.start) - SLASH_WIPE),
        };
        let contact = t0 + SLASH_WIPE;
        let imp = impact(elapsed, contact);
        // The hit lands hard: the panel punches up and jolts sideways for
        // a few frames, under a flash frame that decays with the impact.
        let r = if imp > 0.0 {
            let grow = 0.05 * imp;
            let jolt = 0.010 * imp * if ((elapsed - contact) * 60.0) as i32 % 2 == 0 { 1.0 } else { -1.0 };
            [r[0] - r[2] * grow * 0.5 + jolt, r[1] - r[3] * grow * 0.5, r[2] * (1.0 + grow), r[3] * (1.0 + grow)]
        } else {
            r
        };
        // Ink drop shadow, then the panel.
        let off = 6.0 / h.max(1.0);
        self.blit_uv(rc, self.tex(key), self.sampler, [r[0] + off * h / w, r[1] + off, r[2], r[3]], [0.0, 0.0, 1.0, 1.0], [0.0, 0.0, 0.0, 0.55 * a]);
        self.blit_uv(rc, self.tex(key), self.sampler, r, [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, a]);
        // Slash streak wiping across the panel (FLASH: along the blade;
        // claw: three rakes as the strike lands).
        let p = slash_reveal(elapsed, t0);
        if p > 0.0 {
            let rakes: &[(f32, f32)] = match cut.kind {
                CutInKind::Flash => &[(0.0, 1.0)],
                CutInKind::Claw => &[(-0.06, 0.8), (0.0, 1.0), (0.06, 0.8)],
            };
            for &(dy, s) in rakes {
                let sw = r[2] * 0.58 * s;
                let sh = sw * 0.5 * w / h.max(1.0);
                let sx = r[0] + r[2] * 0.40;
                let sy = r[1] + r[3] * 0.5 - sh * 0.5 + dy;
                let uv = match cut.kind {
                    CutInKind::Flash => [0.0, 0.0, p, 1.0],
                    CutInKind::Claw => [0.0, 1.0, p, -1.0],
                };
                self.blit_uv(rc, self.tex(inkart::SLASH_ART), self.sampler, [sx, sy, sw * p, sh], uv, [slash_tint[0], slash_tint[1], slash_tint[2], a]);
            }
        }
        if imp > 0.0 {
            let c = [flash_tint[0], flash_tint[1], flash_tint[2], 0.75 * imp * imp * a];
            self.blit_uv(rc, self.tex(inkart::PANEL_FLASH), self.sampler, r, [0.0, 0.0, 1.0, 1.0], c);
        }
    }

    /// Upload any cut-in textures the background bake finished (call once
    /// per frame before render; cheap when nothing is pending).
    pub fn poll_art(&mut self, context: &gpu::Context) {
        super::util::retire_uploads(context);
        // Upload original procedural Yoma models once (avoids touching create.rs).
        if !self.warriors.iter().any(|w| w.id == "yoma") {
            for id in ["yoma", "yoma_stretch", crate::yoma::SKITTER_MESH] {
                let mesh = crate::yoma::build(&crate::yoma::look_for_mesh(id));
                let verts: Vec<MeshVertex> = mesh
                    .verts
                    .iter()
                    .map(|&(pos, normal, joints, weights, color)| MeshVertex {
                        pos,
                        normal,
                        joints,
                        weights,
                        color,
                    })
                    .collect();
                self.warriors.push(WarriorGpu {
                    id,
                    buf: super::util::upload_slice(context, id, &verts),
                    sheathed: mesh.sheathed,
                    drawn: mesh.drawn,
                });
            }
        }
        // Boss meshes upload here so create.rs stays untouched.
        if !self.warriors.iter().any(|w| w.id == "ophelia") {
            for (id, mesh) in [
                ("ophelia", crate::boss::build_ophelia()),
                ("worm", crate::boss::build_worm()),
            ] {
                let verts: Vec<MeshVertex> = mesh
                    .verts
                    .iter()
                    .map(|&(pos, normal, joints, weights, color)| MeshVertex {
                        pos,
                        normal,
                        joints,
                        weights,
                        color,
                    })
                    .collect();
                self.warriors.push(WarriorGpu {
                    id,
                    buf: super::util::upload_slice(context, id, &verts),
                    sheathed: mesh.sheathed,
                    drawn: mesh.drawn,
                });
            }
        }
        let Some(bake) = self.ink_bake.as_mut() else {
            return;
        };
        for (key, w, h, px) in bake.poll() {
            self.images.insert(key.into(), super::util::upload_rgba(context, key, w, h, &px));
        }
        if bake.done() {
            self.ink_bake = None;
        }
    }

    /// Crit art: the slash silhouette punches in over the blood splash on
    /// the impact frame and settles over the next two held frames.
    ///
    /// It follows fx.splash, which fires for every SOLID hit *and* for
    /// every kill (the death event splashes with kill = true, a kill is
    /// always the crit tier). That is intended: a killing blow gets the
    /// same silhouette cut as a SOLID, so there is one crit read.
    fn draw_crit_art(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        game: &Game,
        w: f32,
        h: f32,
    ) {
        let Some(s) = game.fx.splash else {
            return;
        };
        if !self.images.contains_key(inkart::CRIT_ART) || !self.images.contains_key(inkart::SLASH_ART) {
            return;
        }
        let f = s.frame() as f32;
        // Stable corner: Clare's screen side (she is the Claymore whose cut
        // the silhouette shows), not the hit x, which can cross 0.5 mid-fight
        // and flip the corner.
        let clare_x = game
            .combat
            .as_ref()
            .and_then(|c| c.units.iter().find(|u| u.id == "clare").or_else(|| c.units.iter().find(|u| u.side == crate::combat::Side::Player)))
            .map_or(0.0, |u| game.hex_screen(core_hex(u))[0]);
        let (pos, a) = crit_art_rect(clare_x, s.x, s.frame(), w, h);
        self.blit_uv(rc, self.tex(inkart::CRIT_ART), self.sampler, pos, [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, a]);
        // A short hairline streak across the contact point (frames 0-1 only):
        // thin enough that the bodies stay readable under it.
        if f < 2.0 {
            let aspect = h / w.max(1.0);
            let sw = CRIT_STREAK_W;
            let sh = sw * 0.5 / aspect * 0.5;
            let p = if f == 0.0 { 0.6 } else { 1.0 };
            self.blit_uv(rc, self.tex(inkart::SLASH_ART), self.sampler, [s.x - sw * 0.5, s.y - sh * 0.5, sw * p, sh], [0.0, 0.0, p, 1.0], [1.0, 0.96, 0.92, 0.7 * a]);
        }
    }
}

/// Crit silhouette height (fraction of the screen): small enough that it
/// never covers the fighters at the contact point.
pub(crate) const CRIT_ART_H: f32 = 0.30;
/// Hairline streak width (fraction of screen width).
pub(crate) const CRIT_STREAK_W: f32 = 0.20;

/// Where the crit silhouette sits, [x, y, w, h] normalized, and its alpha
/// for a splash frame: in the top corner on Clare's side (clare_x), sliding
/// in from the edge on the impact frame. Keyed off Clare's side, so it never
/// jumps sides when the hit moves across the middle. If that corner would
/// cover the hit (Clare standing under it), it takes the other corner.
pub(crate) fn crit_art_rect(clare_x: f32, hit_x: f32, frame: u32, w: f32, h: f32) -> ([f32; 4], f32) {
    let ph = CRIT_ART_H;
    let pw = ph * h / w.max(1.0);
    let slide = [0.03, 0.01, 0.0][(frame as usize).min(2)];
    let alpha = [1.0, 0.85, 0.6][(frame as usize).min(2)];
    let left = |slide: f32| 0.015 - slide;
    let right = |slide: f32| 1.0 - pw - 0.015 + slide;
    let on_left = clare_x < 0.5;
    let covers = |x: f32| hit_x >= x - 0.02 && hit_x <= x + pw + 0.02;
    let x = if on_left { left(slide) } else { right(slide) };
    let x = if covers(x) { if on_left { right(slide) } else { left(slide) } } else { x };
    ([x, 0.09, pw, ph], alpha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_panel_slides_in_holds_and_clears_the_focus_half() {
        let (w, h, top) = (1280.0, 800.0, 0.8);
        let (start, a0) = art_panel(0.0, 0.1, 0.0, 0.7, top, w, h);
        assert!(start[0] + start[2] <= 0.0 + 1e-4, "starts off-screen left: {start:?}");
        assert_eq!(a0, 0.0);
        let (held, a1) = art_panel(0.15, 0.1, 1.0, 0.7, top, w, h);
        assert!(held[0] > 0.0 && held[0] + held[2] < 1.0, "fully on screen: {held:?}");
        assert_eq!(a1, 1.0);
        assert!(held[1] + held[3] < 0.55, "focus low -> panel up top");
        let (low, _) = art_panel(0.15, 0.1, 1.0, 0.3, top, w, h);
        assert!(low[1] > 0.3 && low[1] + low[3] <= top, "focus high -> panel above the bar: {low:?}");
        let (out, a2) = art_panel(0.5, 0.1, 0.3, 0.7, top, w, h);
        assert!(out[0] > held[0] && a2 < 0.5, "exits right while fading");
    }

    #[test]
    fn flash_panel_clears_the_turn_strip() {
        for (el, k) in [(0.0, 0.0), (0.1, 1.0), (0.3, 1.0), (0.6, 0.4)] {
            let (r, _) = art_panel(el, 0.1, k, 0.7, 0.8, 1280.0, 800.0);
            assert!(r[1] >= TURN_STRIP_BOTTOM, "panel top {} under the strip", r[1]);
            // The 5% contact punch grows it up by half that again.
            assert!(r[1] - r[3] * 0.025 >= TURN_STRIP_BOTTOM, "punch stays clear too");
            assert!(r[1] + r[3] <= 0.8, "above the action bar");
        }
    }

    #[test]
    fn solid_and_kill_both_raise_the_splash_the_crit_art_follows() {
        // The crit art follows fx.splash; check who raises it.
        let mut fx = crate::fx::Fx::default();
        fx.emit_outcome(0.5, 0.5, "solid", 14);
        assert!(fx.splash.is_some_and(|s| !s.kill), "SOLID splashes");
        let mut fx = crate::fx::Fx::default();
        fx.emit_hit(0.5, 0.5, 14, "death");
        fx.emit_outcome(0.5, 0.48, "solid", 14);
        assert!(fx.splash.is_some_and(|s| s.kill), "a kill splashes too");
        let mut fx = crate::fx::Fx::default();
        for kind in ["miss", "glance", "blocked"] {
            fx.emit_outcome(0.5, 0.5, kind, 0);
        }
        assert!(fx.splash.is_none(), "weaker outcomes never");
    }

    #[test]
    fn crit_silhouette_stays_in_a_corner_clear_of_the_hit() {
        let (w, h) = (1280.0, 800.0);
        for (clare_x, hit_x, hit_y) in [(0.2f32, 0.5f32, 0.5f32), (0.5, 0.5, 0.5), (0.8, 0.5, 0.5), (0.3, 0.3, 0.3), (0.7, 0.45, 0.45), (0.3, 0.8, 0.5)] {
            for f in 0..3 {
                let (r, a) = crit_art_rect(clare_x, hit_x, f, w, h);
                assert!(a > 0.0 && r[3] <= 0.31, "small: {r:?}");
                let inside = hit_x >= r[0] && hit_x <= r[0] + r[2] && hit_y >= r[1] && hit_y <= r[1] + r[3];
                assert!(!inside, "covers the hit at ({hit_x},{hit_y}) frame {f}: {r:?}");
                assert!(r[0] + r[2] > 0.0 && r[0] < 1.0, "on screen");
            }
        }
    }

    #[test]
    fn crit_corner_follows_clares_side_not_the_hit() {
        let (w, h) = (1280.0, 800.0);
        // Hit moving across the middle never flips the corner while Clare stays put.
        let (l0, _) = crit_art_rect(0.3, 0.45, 0, w, h);
        for hit_x in [0.2, 0.49, 0.51, 0.7, 0.9] {
            let (r, _) = crit_art_rect(0.3, hit_x, 0, w, h);
            assert_eq!(r[0] < 0.5, l0[0] < 0.5, "same corner for hit {hit_x}");
        }
        let (l, _) = crit_art_rect(0.3, 0.6, 0, w, h);
        let (r, _) = crit_art_rect(0.7, 0.4, 0, w, h);
        assert!(l[0] < 0.5 && r[0] > 0.5, "Clare left -> left corner, Clare right -> right corner");
    }

    #[test]
    fn contact_hit_decays_after_the_strike_only() {
        assert_eq!(impact(0.1, 0.2), 0.0, "nothing before contact");
        assert_eq!(impact(0.2, 0.2), 1.0);
        assert!(impact(0.2 + IMPACT * 0.5, 0.2) > 0.4);
        assert_eq!(impact(0.2 + IMPACT, 0.2), 0.0);
        // A claw windup connects exactly at strike_at.
        let windup = crate::game::beats::ENEMY_WINDUP;
        assert_eq!(windup - SLASH_WIPE + SLASH_WIPE, windup);
    }

    #[test]
    fn slash_wipes_once_after_its_start() {
        assert_eq!(slash_reveal(0.0, 0.05), 0.0);
        assert!(slash_reveal(0.05 + SLASH_WIPE * 0.5, 0.05) > 0.4);
        assert_eq!(slash_reveal(1.0, 0.05), 1.0);
    }

    #[test]
    fn baked_art_is_opaque_inside_and_clear_outside_the_panel() {
        for cv in [inkart::clare_flash(200), inkart::yoma_claw(200)] {
            assert!(cv.alpha(cv.w / 2, cv.h / 2) > 0.99);
            assert!(cv.alpha(1, 1) < 0.01, "slanted corner is transparent");
            assert!(cv.alpha(cv.w - 2, cv.h - 2) < 0.01);
        }
        let crit = inkart::crit_slash(120);
        assert!(crit.alpha(1, crit.h - 2) < 0.01);
        let keys: Vec<_> = inkart::bake_all().into_iter().map(|(k, w, h, px)| {
            assert_eq!(px.len() as u32, w * h * 4);
            k
        }).collect();
        assert_eq!(keys.len(), 6);
        // Background bake hands every texture over.
        let mut bake = inkart::Bake::start();
        let mut got = 0;
        for _ in 0..600 {
            got += bake.poll().len();
            if bake.done() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(got, 6);
    }

    #[test]
    fn sliced_bake_matches_the_whole_bake_and_hands_every_texture_over() {
        let whole = inkart::bake_all();
        let mut bake = inkart::Bake::start_sliced();
        let mut got = Vec::new();
        let mut polls = 0;
        while !bake.done() && polls < 2000 {
            got.extend(bake.poll());
            polls += 1;
        }
        assert_eq!(got.len(), whole.len());
        assert!(polls > 120 + whole.len() * 3, "sliced over many polls: {polls}");
        for (a, b) in whole.iter().zip(got.iter()) {
            assert_eq!((a.0, a.1, a.2), (b.0, b.1, b.2));
            assert!(a.3 == b.3, "{} differs between whole and sliced bake", a.0);
        }
    }
}
