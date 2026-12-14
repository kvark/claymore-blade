//! Uploads the baked inked portraits and draws the story-scene busts.
//! The HUD busts replace the textures under the catalog portrait keys, so the
//! unit card, queue chips, codex and old saves pick them up with no change.
use super::*;
use crate::dialog::SceneState;
use crate::portrait_art::{self, Who};

/// Prefix of the parked painted portrait textures (Codex).
pub(super) const PAINTED_PREFIX: &str = "painted/";

/// Story bust height as a fraction of the screen, and its width / height.
const BUST_H: f32 = 0.62;
const BUST_ASPECT: f32 = portrait_art::SCENE_W / portrait_art::SCENE_H;
/// Widest a bust may get (portrait phones), as a fraction of the screen width.
const BUST_MAX_W: f32 = 0.46;
/// Frames a replaced texture is kept alive before it is destroyed.
const RETIRE_FRAMES: u32 = 4;

pub(super) struct PortraitArt {
    bake: Option<portrait_art::Bake>,
    retired: Vec<(u32, GpuTex)>,
    hud_left: usize,
    /// Every HUD bust has landed: enemy cards stop applying the old
    /// flesh-toning pass meant for the painted portraits.
    pub(super) hud_inked: bool,
}

impl PortraitArt {
    pub(super) fn new() -> Self {
        let hud_left = portrait_art::ALL.iter().filter(|w| w.hud_key().is_some()).count();
        Self { bake: Some(portrait_art::Bake::start()), retired: Vec::new(), hud_left, hud_inked: false }
    }

    pub(super) fn destroy(&mut self, context: &gpu::Context) {
        for (_, t) in self.retired.drain(..) {
            context.destroy_texture_view(t.view);
            context.destroy_texture(t.texture);
        }
    }
}

/// Where the story busts go: ([x, y, w, h] of the speaker, scale of the others).
pub(crate) fn bust_rect(w: f32, h: f32, scale: f32) -> [f32; 4] {
    let mut bh = BUST_H * scale;
    let mut bw = bh * BUST_ASPECT * h / w.max(1.0);
    if bw > BUST_MAX_W * scale {
        bw = BUST_MAX_W * scale;
        bh = bw * w / (BUST_ASPECT * h.max(1.0));
    }
    [0.985 - bw, 1.0 - bh, bw, bh]
}

impl Renderer {
    /// The painted portrait a unit shipped with, if it was parked when the
    /// inked bust replaced it; otherwise whatever the portrait key holds now.
    pub(super) fn painted_portrait(&self, rel: &str) -> gpu::TextureView {
        let painted = format!("{PAINTED_PREFIX}{rel}");
        self.images.get(&painted).map(|t| t.view).unwrap_or_else(|| self.tex(rel))
    }

    /// Upload any portraits the background bake finished (call once per
    /// frame before render; cheap when nothing is pending).
    pub fn poll_portraits(&mut self, context: &gpu::Context) {
        for (_, age) in self.portraits.retired.iter_mut().map(|(a, t)| (t, a)) {
            *age += 1;
        }
        let (keep, old): (Vec<_>, Vec<_>) = std::mem::take(&mut self.portraits.retired).into_iter().partition(|(a, _)| *a < RETIRE_FRAMES);
        self.portraits.retired = keep;
        for (_, t) in old {
            context.destroy_texture_view(t.view);
            context.destroy_texture(t.texture);
        }
        let Some(bake) = self.portraits.bake.as_mut() else {
            return;
        };
        for (key, w, h, px) in bake.poll() {
            let tex = super::util::upload_rgba(context, key, w, h, &px);
            if let Some(prev) = self.images.insert(key.into(), tex) {
                // The Codex keeps the painted portraits: park the replaced
                // file texture under painted/<key> instead of dropping it.
                if key.starts_with("art/") || key.starts_with("sprites/") {
                    let painted = format!("{PAINTED_PREFIX}{key}");
                    if let Some(old) = self.images.insert(painted, prev) {
                        self.portraits.retired.push((0, old));
                    }
                } else {
                    self.portraits.retired.push((0, prev));
                }
            }
            if !key.starts_with("portrait/scene/") && self.portraits.hud_left > 0 {
                self.portraits.hud_left -= 1;
                self.portraits.hud_inked = self.portraits.hud_left == 0;
            }
        }
        if bake.done() {
            self.portraits.bake = None;
        }
    }

    /// Scene busts. Back pass (under the text plate): the other people on
    /// stage, idle and dimmed. Front pass (over the plate, so the hair and
    /// shoulders overlap its frame): the speaker, speaking mood, a slow breath.
    pub(super) fn draw_scene_busts(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        scene: &SceneState,
        time: f32,
        front_pass: bool,
        w: f32,
        h: f32,
    ) {
        let speaker = scene.current().and_then(|l| Who::from_speaker(l.speaker));
        let cast = portrait_art::cast(scene.lines());
        let front = bust_rect(w, h, 1.0);
        let back = bust_rect(w, h, 0.8);
        let mut slot = 0.0;
        for who in cast.iter().copied().filter(|x| !front_pass && Some(*x) != speaker) {
            let Some(key) = who.scene_key(false) else { continue };
            if !self.images.contains_key(key) {
                continue;
            }
            let r = [back[0] - back[2] * 0.55 * (1.0 + slot), back[1], back[2], back[3]];
            self.blit(rc, self.tex(key), r, [0.5, 0.5, 0.56, 1.0]);
            slot += 1.0;
        }
        if let (true, Some(who)) = (front_pass, speaker) {
            if let Some(key) = who.scene_key(true).filter(|k| self.images.contains_key(*k)) {
                let breath = 0.003 * (time * 2.2).sin();
                self.blit(rc, self.tex(key), [front[0], front[1] + breath, front[2], front[3]], [1.0; 4]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busts_fit_the_screen_and_keep_their_aspect() {
        for (w, h) in [(390.0, 844.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            for scale in [1.0, 0.8] {
                let r = bust_rect(w, h, scale);
                assert!(r[0] >= 0.0 && r[0] + r[2] <= 1.0 + 1e-4, "{w}x{h} {r:?}");
                assert!(r[1] >= 0.0 && r[1] + r[3] <= 1.0 + 1e-4, "{w}x{h} {r:?}");
                let px_aspect = r[2] * w / (r[3] * h);
                assert!((px_aspect - BUST_ASPECT).abs() < 1e-3, "{w}x{h} aspect {px_aspect}");
            }
        }
    }

    #[test]
    fn busts_stay_clear_of_the_scene_buttons() {
        let front = bust_rect(1280.0, 800.0, 1.0);
        let back = bust_rect(1280.0, 800.0, 0.8);
        for b in [crate::hud::scene_yes(), crate::hud::scene_no()] {
            assert!(b.x + b.w < back[0] - back[2] * 0.55 * 2.0 || b.y + b.h < front[1], "button under a bust");
        }
    }
}
