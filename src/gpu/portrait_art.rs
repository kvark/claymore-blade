//! Uploads the baked inked portraits and draws the story-scene busts.
//! The HUD busts replace the textures under the catalog portrait keys, so the
//! unit card, queue chips, codex and old saves pick them up with no change.
use super::*;
use crate::dialog::SceneState;
use crate::portrait_art::{self, Mouth, Who};

/// Prefix of the parked painted portrait textures (Codex).
pub(super) const PAINTED_PREFIX: &str = "painted/";

/// Story bust height as a fraction of the screen, and its width / height.
const BUST_H: f32 = 0.62;
const BUST_ASPECT: f32 = portrait_art::SCENE_W / portrait_art::SCENE_H;
/// Widest a bust may get (portrait phones), as a fraction of the screen width.
const BUST_MAX_W: f32 = 0.46;
/// Cards the Codex draws (crate::gpu::panels).
const CODEX_CARDS: usize = 8;
/// Frames a replaced texture is kept alive before it is destroyed.
const RETIRE_FRAMES: u32 = 4;

pub(super) struct PortraitArt {
    bake: Option<portrait_art::Bake>,
    retired: Vec<(u32, GpuTex)>,
    hud_left: usize,
    /// Every HUD bust has landed: enemy cards stop applying the old
    /// flesh-toning pass meant for the painted portraits.
    pub(super) hud_inked: bool,
    /// Painted portrait keys whose file texture an inked HUD bust replaced
    /// (freed, or parked under painted/<key> while the Codex was open).
    replaced: Vec<&'static str>,
    /// Background loader and CPU cache of the painted portraits.
    painted: portrait_art::PaintedLoader,
    /// Painted textures uploaded this Codex visit, at most one per poll.
    uploaded_this_visit: usize,
    /// The Codex was open on the previous poll.
    codex_open: bool,
    /// Speaker line on screen, its length, and the fx time it appeared, for
    /// the speaking mouth cycle.
    line: std::cell::Cell<Option<(crate::dialog::SceneId, usize)>>,
    line_t0: std::cell::Cell<f32>,
}

/// Seconds per mouth frame while a line is being "spoken".
const MOUTH_STEP: f32 = 0.11;
/// Speaking time per character of the line (the scene text is not typed
/// out, so the mouth talks for about as long as typing it would take).
const SPEAK_PER_CHAR: f32 = 0.045;
/// Story busts keep at least this width (fraction of the screen) before the
/// dialogue text gives up width instead.
const MIN_SPEAKER_W: f32 = 0.20;
/// Gap between the end of the dialogue and the speaker bust, screen fraction.
const TEXT_GAP: f32 = 0.012;
/// Left edge of the story dialogue text.
pub(crate) const SCENE_TEXT_X: f32 = 0.12;

/// Mouth frame cycle: closed, half, open, half, ...
fn mouth_cycle(step: u32) -> Mouth {
    // Starts on half open, so a line never begins on a closed mouth.
    match step % 4 {
        0 | 2 => Mouth::Half,
        1 => Mouth::Open,
        _ => Mouth::Closed,
    }
}

/// How long the speaker keeps talking for a line of n characters.
fn speak_time(n: usize) -> f32 {
    (n as f32 * SPEAK_PER_CHAR).clamp(1.0, 4.0)
}

impl PortraitArt {
    pub(super) fn new() -> Self {
        let hud_left = portrait_art::ALL.iter().filter(|w| w.hud_key().is_some()).count();
        Self {
            bake: Some(portrait_art::Bake::start()),
            retired: Vec::new(),
            hud_left,
            hud_inked: false,
            replaced: Vec::new(),
            painted: portrait_art::PaintedLoader::default(),
            uploaded_this_visit: 0,
            codex_open: false,
            line: std::cell::Cell::new(None),
            line_t0: std::cell::Cell::new(0.0),
        }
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

/// Story-scene layout for a line of dialogue: (speaker bust rect, widest
/// the dialogue text may be). The speaker is scaled down and kept at the
/// right edge until it clears the text; only if that would shrink it below
/// MIN_SPEAKER_W does the text get a narrower width instead.
pub(crate) fn scene_layout(line: Option<&crate::dialog::Line>, w: f32, h: f32) -> ([f32; 4], f32) {
    let plate = super::chrome::SCENE_PLATE;
    let plate_w = plate[0] + plate[2] - 0.02 - SCENE_TEXT_X;
    let full = bust_rect(w, h, 1.0);
    let Some(line) = line.filter(|l| Who::from_speaker(l.speaker).is_some()) else {
        return (full, plate_w);
    };
    let g = super::chrome::plate_text_h(line.text, 0.014, plate, SCENE_TEXT_X);
    let text_right = SCENE_TEXT_X + crate::font::text_w(line.text, g);
    if full[0] >= text_right + TEXT_GAP {
        return (full, plate_w);
    }
    let avail = 0.985 - (text_right + TEXT_GAP);
    let bw = avail.max(MIN_SPEAKER_W).min(full[2]);
    let k = bw / full[2];
    let bh = full[3] * k;
    let rect = [0.985 - bw, 1.0 - bh, bw, bh];
    let text_w = plate_w.min(rect[0] - TEXT_GAP - SCENE_TEXT_X);
    (rect, text_w.max(0.05))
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
    pub fn poll_portraits(&mut self, context: &gpu::Context, codex_open: bool) {
        for (_, age) in self.portraits.retired.iter_mut().map(|(a, t)| (t, a)) {
            *age += 1;
        }
        let (keep, old): (Vec<_>, Vec<_>) = std::mem::take(&mut self.portraits.retired).into_iter().partition(|(a, _)| *a < RETIRE_FRAMES);
        self.portraits.retired = keep;
        for (_, t) in old {
            context.destroy_texture_view(t.view);
            context.destroy_texture(t.texture);
        }
        if let Some(bake) = self.portraits.bake.as_mut() {
            let finished = bake.poll();
            if bake.done() {
                self.portraits.bake = None;
            }
            self.upload_baked(context, finished);
        }
        self.sync_painted(context, codex_open);
    }

    fn upload_baked(&mut self, context: &gpu::Context, finished: Vec<portrait_art::Baked>) {
        for (key, w, h, px) in finished {
            let tex = super::util::upload_rgba(context, key, w, h, &px);
            if let Some(prev) = self.images.insert(key.into(), tex) {
                // The Codex keeps the painted portraits, but only while it
                // is open: otherwise the replaced file texture is freed and
                // its key remembered so the Codex can reload it on demand.
                let painted_file = key.starts_with("art/") || key.starts_with("sprites/");
                if painted_file && self.portraits.codex_open {
                    if let Some(k) = portrait_art::ALL.iter().filter_map(|w| w.hud_key()).find(|k| *k == key) {
                        if !self.portraits.replaced.contains(&k) {
                            self.portraits.replaced.push(k);
                        }
                    }
                    let painted = format!("{PAINTED_PREFIX}{key}");
                    if let Some(old) = self.images.insert(painted, prev) {
                        self.portraits.retired.push((0, old));
                    }
                } else {
                    if painted_file {
                        if let Some(k) = portrait_art::ALL.iter().filter_map(|w| w.hud_key()).find(|k| *k == key) {
                            if !self.portraits.replaced.contains(&k) {
                                self.portraits.replaced.push(k);
                            }
                        }
                    }
                    self.portraits.retired.push((0, prev));
                }
            }
            if !key.starts_with("portrait/scene/") && self.portraits.hud_left > 0 {
                self.portraits.hud_left -= 1;
                self.portraits.hud_inked = self.portraits.hud_left == 0;
            }
        }
    }

    /// Painted portrait keys the Codex draws (its cards), if an inked bust
    /// has replaced them.
    fn codex_painted_keys(&self) -> Vec<&'static str> {
        crate::catalog::WARRIORS
            .iter()
            .take(CODEX_CARDS)
            .filter_map(|wr| portrait_art::ALL.iter().filter_map(|w| w.hud_key()).find(|k| *k == wr.portrait))
            .filter(|k| self.portraits.replaced.contains(k))
            .collect()
    }

    /// While the Codex is open: ask the background loader for the painted
    /// portraits its cards show, and upload at most one decoded image per
    /// poll. Until a painted portrait is up, the card draws the inked bust.
    /// When the Codex closes, every parked painted texture is freed,
    /// whether it was parked or uploaded, and whatever state the bake is in.
    fn sync_painted(&mut self, context: &gpu::Context, codex_open: bool) {
        self.portraits.painted.poll();
        if codex_open {
            if !self.portraits.codex_open {
                self.portraits.uploaded_this_visit = 0;
            }
            let keys = self.codex_painted_keys();
            for key in &keys {
                self.portraits.painted.request(key);
            }
            // One upload per poll keeps each frame's share small.
            for key in keys {
                let painted = format!("{PAINTED_PREFIX}{key}");
                if self.images.contains_key(&painted) {
                    continue;
                }
                if let Some((w, h, px)) = self.portraits.painted.ready(key) {
                    let tex = super::util::upload_rgba(context, &painted, *w, *h, px);
                    self.images.insert(painted, tex);
                    self.portraits.uploaded_this_visit += 1;
                    break;
                }
            }
        } else {
            // Also catches textures parked while the Codex was open, and a
            // Codex that closes in the same frame the bake lands.
            let parked: Vec<String> = Self::painted_keys_to_free(codex_open, self.images.keys()).into_iter().cloned().collect();
            for k in parked {
                if let Some(t) = self.images.remove(&k) {
                    self.portraits.retired.push((0, t));
                }
            }
        }
        self.portraits.codex_open = codex_open;
    }

    /// Painted textures to drop now: all of them while the Codex is closed.
    fn painted_keys_to_free<'a>(codex_open: bool, keys: impl Iterator<Item = &'a String>) -> Vec<&'a String> {
        if codex_open {
            Vec::new()
        } else {
            keys.filter(|k| k.starts_with(PAINTED_PREFIX)).collect()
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
        let (front, _) = scene_layout(scene.current(), w, h);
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
            // Speaking mouth: cycle pre-baked closed / half / open frames
            // from when the line appeared until it would have finished
            // typing, then rest closed. Nothing is rebaked per frame.
            let line = scene.current().map(|l| l.text).unwrap_or("");
            let id = (scene.id, scene.step);
            if self.portraits.line.get() != Some(id) || time < self.portraits.line_t0.get() {
                self.portraits.line.set(Some(id));
                self.portraits.line_t0.set(time);
            }
            let elapsed = (time - self.portraits.line_t0.get()).max(0.0);
            let mouth = if elapsed < speak_time(line.chars().count()) { mouth_cycle((elapsed / MOUTH_STEP) as u32) } else { Mouth::Closed };
            let key = who
                .scene_mouth_key(mouth)
                .filter(|k| self.images.contains_key(*k))
                .or_else(|| who.scene_key(true).filter(|k| self.images.contains_key(*k)))
                .or_else(|| who.scene_key(false).filter(|k| self.images.contains_key(*k)));
            if let Some(key) = key {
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

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::dialog::{SceneId, SceneState};

    #[test]
    fn speaker_bust_never_covers_dialogue() {
        for (w, h) in [(1280.0, 800.0), (900.0, 700.0), (1024.0, 768.0), (700.0, 900.0), (390.0, 844.0), (1920.0, 1080.0), (640.0, 480.0)] {
            crate::font::set_screen(w, h);
            for id in [SceneId::RakiJoin, SceneId::RecruitPaburo, SceneId::RecruitPieta, SceneId::OpheliaIntro, SceneId::TownDoga, SceneId::TownDogaLate] {
                let s = SceneState::new(id);
                for line in s.lines() {
                    let (bust, max_w) = scene_layout(Some(line), w, h);
                    let speaker = Who::from_speaker(line.speaker).is_some();
                    let g = super::super::chrome::plate_text_h(line.text, 0.014, super::super::chrome::SCENE_PLATE, SCENE_TEXT_X);
                    let g = crate::font::fit(line.text, g, max_w);
                    let right = SCENE_TEXT_X + crate::font::text_w(line.text, g);
                    if speaker {
                        assert!(right <= bust[0] + 1e-4, "{w}x{h} {:?}: text ends {right}, bust starts {}", line.text, bust[0]);
                    }
                    assert!(bust[0] >= 0.0 && bust[0] + bust[2] <= 1.0 + 1e-4);
                }
            }
        }
        crate::font::set_screen(1280.0, 800.0);
    }

    #[test]
    fn mouth_cycle_visits_all_three_frames_and_speech_is_bounded() {
        let seen: Vec<Mouth> = (0..4).map(mouth_cycle).collect();
        assert!(seen.contains(&Mouth::Closed) && seen.contains(&Mouth::Half) && seen.contains(&Mouth::Open));
        assert!(speak_time(5) >= 1.0 && speak_time(500) <= 4.0);
    }
}

#[cfg(test)]
mod painted_tests {
    use super::*;

    #[test]
    fn failed_painted_load_is_tried_once_and_remembered() {
        let mut l = portrait_art::PaintedLoader::default();
        let key = "art/does-not-exist-painted-test.jpg";
        l.request(key);
        assert!(l.requested(key));
        let mut failed_reports = 0;
        for _ in 0..2000 {
            failed_reports += l.poll().len();
            // Re-requesting (as every Codex frame does) must not retry.
            l.request(key);
            if l.failed(key) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        for _ in 0..10 {
            l.request(key);
            failed_reports += l.poll().len();
        }
        assert!(l.failed(key), "missing file is remembered as failed");
        assert_eq!(failed_reports, 1, "failure reported once");
        assert!(l.ready(key).is_none());
    }

    #[test]
    fn painted_loads_decode_in_the_background_and_stay_cached() {
        let mut l = portrait_art::PaintedLoader::default();
        l.request("art/clare.jpg");
        for _ in 0..60000 {
            l.poll();
            if l.ready("art/clare.jpg").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let (w, h, px) = l.ready("art/clare.jpg").expect("clare painted portrait loads");
        assert_eq!(px.len() as u32, w * h * 4);
        l.request("art/clare.jpg");
        assert!(l.ready("art/clare.jpg").is_some(), "cache survives re-requests");
    }
}

#[cfg(test)]
mod leak_tests {
    use super::*;

    #[test]
    fn closing_the_codex_frees_painted_textures_parked_before_the_bake_finished() {
        // Codex opened before the inked bake landed: the bake then parked
        // the painted file textures under painted/<key>.
        let keys: Vec<String> = ["art/clare.jpg", "painted/art/clare.jpg", "painted/art/raki.jpg", "portrait/scene/clare"].iter().map(|s| s.to_string()).collect();
        assert!(Renderer::painted_keys_to_free(true, keys.iter()).is_empty(), "kept while the Codex is open");
        let freed = Renderer::painted_keys_to_free(false, keys.iter());
        assert_eq!(freed, vec![&keys[1], &keys[2]], "every parked painted texture goes when it closes");
    }
}
