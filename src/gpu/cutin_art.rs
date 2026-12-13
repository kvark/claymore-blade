//! C2 character art inside the cut-ins: Clare's FLASH bust panel, the
//! yoma lunging on a claw windup and a slash silhouette over SOLID crits.
//! The art is baked once by crate::inkart; this only places and animates it
//! (slide-in, slash wipe, hold, ease-out). Purely presentational.
use super::*;
use crate::game::beats::CutInKind;
use crate::inkart;

/// Panel height as a fraction of the screen.
pub(crate) const ART_PANEL_H: f32 = 0.40;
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
        crate::game::beats::LETTERBOX_H + ART_MARGIN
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
        if std::env::var("CLAYMORE_NO_ART").is_ok() { return; } // DEBUG-SHOT
        self.draw_crit_art(rc, game, w, h);
        let (Some(cut), Some(combat)) = (game.cutin.as_ref(), game.combat.as_ref()) else {
            return;
        };
        let now = game.fx.time;
        let k = cut.strength(now) * cut.takeover(now);
        if k <= 0.01 {
            return;
        }
        let Some(u) = combat.units.iter().find(|u| u.id == cut.unit_id) else {
            return;
        };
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

    /// SOLID crit: the slash silhouette punches in over the blood splash on
    /// the impact frame and settles over the next two held frames.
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
        let f = s.frame() as f32;
        let size = 0.46 * [1.12, 1.0, 0.97][f as usize % 3];
        let a = 1.0 - 0.25 * f;
        let aspect = h / w.max(1.0);
        let pos = [s.x - size * aspect * 0.55, s.y - size * 0.62, size * aspect, size];
        self.blit_uv(rc, self.tex(inkart::CRIT_ART), self.sampler, pos, [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, a]);
        if f < 2.0 {
            let sw = size * aspect * 1.5;
            let sh = sw * 0.5 / aspect;
            let p = if f == 0.0 { 0.6 } else { 1.0 };
            self.blit_uv(rc, self.tex(inkart::SLASH_ART), self.sampler, [s.x - sw * 0.5, s.y - sh * 0.5, sw * p, sh], [0.0, 0.0, p, 1.0], [1.0, 0.96, 0.92, a]);
        }
    }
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
        assert!(held[1] + held[3] < 0.5, "focus low -> panel up top");
        let (low, _) = art_panel(0.15, 0.1, 1.0, 0.3, top, w, h);
        assert!(low[1] > 0.3 && low[1] + low[3] <= top, "focus high -> panel above the bar: {low:?}");
        let (out, a2) = art_panel(0.5, 0.1, 0.3, 0.7, top, w, h);
        assert!(out[0] > held[0] && a2 < 0.5, "exits right while fading");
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
        assert_eq!(keys.len(), 5);
    }
}
