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

pub(super) struct PortraitArt<T = GpuTex> {
    bake: Option<portrait_art::Bake>,
    retired: Vec<(u32, T)>,
    hud_left: usize,
    /// Every HUD bust has landed: enemy cards stop applying the old
    /// flesh-toning pass meant for the painted portraits.
    pub(super) hud_inked: bool,
    /// Painted portrait keys whose file texture an inked HUD bust replaced
    /// (freed, or parked under painted/<key> while the Codex was open).
    replaced: Vec<&'static str>,
    /// Background loader and CPU cache of the painted portraits.
    painted: portrait_art::PaintedLoader,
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

impl<T> PortraitArt<T> {
    pub(super) fn new() -> Self {
        let hud_left = portrait_art::ALL.iter().filter(|w| w.hud_key().is_some()).count();
        Self {
            bake: Some(portrait_art::Bake::start()),
            retired: Vec::new(),
            hud_left,
            hud_inked: false,
            replaced: Vec::new(),
            painted: portrait_art::PaintedLoader::default(),
            codex_open: false,
            line: std::cell::Cell::new(None),
            line_t0: std::cell::Cell::new(0.0),
        }
    }

}

impl PortraitArt {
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

/// Texture operations used by the portrait upload and retirement path.
trait PortraitBackend {
    type Tex;
    fn upload(&self, name: &str, w: u32, h: u32, px: &[u8]) -> Self::Tex;
    fn free(&self, t: Self::Tex);
}

impl PortraitBackend for gpu::Context {
    type Tex = GpuTex;
    fn upload(&self, name: &str, w: u32, h: u32, px: &[u8]) -> GpuTex {
        super::util::upload_rgba(self, name, w, h, px)
    }
    fn free(&self, t: GpuTex) {
        self.destroy_texture_view(t.view);
        self.destroy_texture(t.texture);
    }
}

/// The part of the renderer that polls, uploads and frees portrait textures.
struct PortraitPoll<'a, T> {
    images: &'a mut HashMap<String, T>,
    portraits: &'a mut PortraitArt<T>,
}

impl<T> PortraitPoll<'_, T> {
    /// Upload any portraits the background bake finished (call once per
    /// frame before render; cheap when nothing is pending).
    fn poll_portraits<B: PortraitBackend<Tex = T>>(&mut self, context: &B, codex_open: bool) {
        for (_, age) in self.portraits.retired.iter_mut().map(|(a, t)| (t, a)) {
            *age += 1;
        }
        let (keep, old): (Vec<_>, Vec<_>) = std::mem::take(&mut self.portraits.retired).into_iter().partition(|(a, _)| *a < RETIRE_FRAMES);
        self.portraits.retired = keep;
        for (_, t) in old {
            context.free(t);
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

    fn upload_baked<B: PortraitBackend<Tex = T>>(&mut self, context: &B, finished: Vec<portrait_art::Baked>) {
        for (key, w, h, px) in finished {
            let tex = context.upload(key, w, h, &px);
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
    fn sync_painted<B: PortraitBackend<Tex = T>>(&mut self, context: &B, codex_open: bool) {
        self.portraits.painted.poll();
        if codex_open {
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
                    let tex = context.upload(&painted, *w, *h, px);
                    self.images.insert(painted, tex);
                    break;
                }
            }
        } else {
            // Also catches textures parked while the Codex was open, and a
            // Codex that closes in the same frame the bake lands.
            let parked: Vec<String> = Renderer::painted_keys_to_free(codex_open, self.images.keys()).into_iter().cloned().collect();
            for k in parked {
                if let Some(t) = self.images.remove(&k) {
                    self.portraits.retired.push((0, t));
                }
            }
        }
        self.portraits.codex_open = codex_open;
    }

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
        PortraitPoll { images: &mut self.images, portraits: &mut self.portraits }
            .poll_portraits(context, codex_open);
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
    fn queued_painted_loads_share_one_worker() {
        let mut l = portrait_art::PaintedLoader::default();
        assert!(!l.has_worker(), "worker starts on demand");
        let missing = "art/does-not-exist-queue-test.jpg";
        let keys = [missing, "art/clare.jpg", "art/miria.jpg", "art/helen.jpg"];
        for k in keys {
            l.request(k);
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let mut failed = Vec::new();
        loop {
            failed.extend(l.poll());
            if keys[1..].iter().all(|k| l.ready(k).is_some()) && l.failed(missing) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "queued loads finish after a failed one");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(failed, vec![missing]);
        assert!(l.has_worker());
        assert_eq!(l.worker_threads(), 1, "all queued portraits were decoded by one worker");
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
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct FakeGpu {
        next: RefCell<usize>,
        live: RefCell<BTreeMap<usize, String>>,
        freed: RefCell<Vec<usize>>,
    }

    impl PortraitBackend for FakeGpu {
        type Tex = usize;
        fn upload(&self, name: &str, w: u32, h: u32, px: &[u8]) -> usize {
            assert_eq!(px.len() as u32, w * h * 4);
            let mut next = self.next.borrow_mut();
            *next += 1;
            self.live.borrow_mut().insert(*next, name.to_string());
            *next
        }
        fn free(&self, t: usize) {
            assert!(self.live.borrow_mut().remove(&t).is_some(), "texture {t} freed twice or unknown");
            self.freed.borrow_mut().push(t);
        }
    }

    /// Replaces the background bake with a channel the test controls, and
    /// cancels the original bake by dropping its receiver.
    fn held_bake<T>(p: &mut PortraitArt<T>) -> std::sync::mpsc::Sender<portrait_art::Baked> {
        let (bake, tx) = portrait_art::Bake::held();
        p.bake = Some(bake);
        tx
    }

    fn run_closing_codex<B: PortraitBackend>(
        g: &B,
        images: &mut HashMap<String, B::Tex>,
        portraits: &mut PortraitArt<B::Tex>,
        mut check: impl FnMut(&str, &HashMap<String, B::Tex>, &PortraitArt<B::Tex>),
    ) {
        let tx = held_bake(portraits);
        portraits.codex_open = false;
        let mut r = PortraitPoll { images, portraits };

        r.poll_portraits(g, true);
        assert!(r.portraits.bake.is_some());
        check("opened", r.images, r.portraits);

        // The first baked bust lands while the Codex is open; the rest of
        // the bake is still pending.
        tx.send(("art/clare.jpg", 2, 2, vec![255; 16])).unwrap();
        r.poll_portraits(g, true);
        assert!(r.portraits.bake.is_some(), "bake is still unfinished");
        assert!(r.images.contains_key("painted/art/clare.jpg"), "painted texture parked");
        check("parked", r.images, r.portraits);

        // Close before the bake finishes, on the same poll that another
        // baked bust lands.
        tx.send(("art/miria.jpg", 2, 2, vec![255; 16])).unwrap();
        r.poll_portraits(g, false);
        assert!(r.portraits.bake.is_some());
        assert!(!r.images.keys().any(|k| k.starts_with(PAINTED_PREFIX)));
        check("closed", r.images, r.portraits);

        drop(tx);
        for _ in 0..8 {
            r.poll_portraits(g, false);
        }
        assert!(r.portraits.retired.is_empty(), "retired textures were destroyed");

        // Loads that finish after closing must not bring textures back.
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(1));
            r.poll_portraits(g, false);
        }
        assert!(!r.images.keys().any(|k| k.starts_with(PAINTED_PREFIX)));
        assert!(r.portraits.retired.is_empty());
        assert!(r.images.contains_key("art/clare.jpg"));
        assert!(r.images.contains_key("art/miria.jpg"));
        check("freed", r.images, r.portraits);

        // Reopening reloads the painted portraits; closing frees them again.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            r.poll_portraits(g, true);
            if ["painted/art/clare.jpg", "painted/art/miria.jpg"].iter().all(|k| r.images.contains_key(*k)) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "painted portraits reload on reopening");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        check("reopened", r.images, r.portraits);
        for _ in 0..8 {
            r.poll_portraits(g, false);
        }
        assert!(!r.images.keys().any(|k| k.starts_with(PAINTED_PREFIX)));
        assert!(r.portraits.retired.is_empty());
        check("closed again", r.images, r.portraits);
    }

    #[test]
    fn closing_the_codex_frees_painted_textures_parked_before_the_bake_finished() {
        let g = FakeGpu::default();
        let mut images = HashMap::new();
        let mut originals = Vec::new();
        for key in ["art/clare.jpg", "art/miria.jpg"] {
            let t = g.upload(key, 2, 2, &[0; 16]);
            originals.push(t);
            images.insert(key.to_string(), t);
        }
        let scene = g.upload("portrait/scene/clare", 2, 2, &[0; 16]);
        images.insert("portrait/scene/clare".into(), scene);
        let mut portraits = PortraitArt::<usize>::new();

        run_closing_codex(&g, &mut images, &mut portraits, |stage, images, portraits| {
            let live = g.live.borrow();
            let painted: Vec<usize> = live.iter().filter(|(_, n)| n.starts_with(PAINTED_PREFIX)).map(|(id, _)| *id).collect();
            match stage {
                "opened" | "parked" => {
                    // Parked textures keep their original diagnostic names.
                    assert!(!g.freed.borrow().contains(&originals[0]));
                    if stage == "parked" {
                        assert_eq!(images["painted/art/clare.jpg"], originals[0]);
                    }
                }
                "closed" => {
                    let retired: Vec<usize> = portraits.retired.iter().map(|(_, t)| *t).collect();
                    for id in &originals {
                        assert!(retired.contains(id), "original texture {id} queued for destruction");
                    }
                }
                "freed" | "closed again" => {
                    assert!(painted.is_empty(), "{stage}: painted textures still alive: {painted:?}");
                    for id in &originals {
                        assert!(!live.contains_key(id), "original texture {id} destroyed");
                    }
                    // Exactly the current image map remains on the GPU.
                    let mut mapped: Vec<usize> = images.values().copied().collect();
                    mapped.sort_unstable();
                    assert_eq!(live.keys().copied().collect::<Vec<_>>(), mapped);
                    assert!(live.contains_key(&scene));
                }
                "reopened" => assert_eq!(painted.len(), 2),
                _ => unreachable!(),
            }
        });
    }
}

#[cfg(all(test, target_os = "linux", not(gles)))]
mod gpu_leak_tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static GPU_MESSAGES: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    }

    struct CaptureLog;
    impl log::Log for CaptureLog {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.level() <= log::Level::Info && m.target().starts_with("blade_graphics")
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                let _ = GPU_MESSAGES.try_with(|m| {
                    if let Ok(mut m) = m.try_borrow_mut() {
                        if let Some(v) = m.as_mut() {
                            let msg = format!("{}", r.args());
                            if msg.starts_with("Destroying texture ") || msg.starts_with("Leaked GPU memory") {
                                v.push(msg);
                            }
                        }
                    }
                });
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: CaptureLog = CaptureLog;

    #[test]
    fn headless_renderer_frees_codex_textures_when_closed_before_bake_finishes() {
        let context = match unsafe {
            gpu::Context::init(gpu::ContextDesc { presentation: false, validation: false, ..Default::default() })
        } {
            Ok(c) => c,
            Err(e) => {
                eprintln!("skipping headless renderer test: no GPU context ({e:?})");
                return;
            }
        };
        let capturing = log::set_logger(&LOGGER).is_ok();
        if capturing {
            log::set_max_level(log::LevelFilter::Info);
        }
        GPU_MESSAGES.with(|m| *m.borrow_mut() = Some(Vec::new()));

        let mut r = Renderer::new(
            &context,
            gpu::Extent { width: 320, height: 200, depth: 1 },
            gpu::TextureFormat::Rgba8Unorm,
        );
        let (bake, tx) = portrait_art::Bake::held();
        r.portraits.bake = Some(bake);
        let originals: Vec<gpu::Texture> = ["art/clare.jpg", "art/miria.jpg"]
            .iter()
            .map(|k| r.images[*k].texture)
            .collect();

        r.poll_portraits(&context, true);
        tx.send(("art/clare.jpg", 2, 2, vec![255; 16])).unwrap();
        r.poll_portraits(&context, true);
        assert!(r.portraits.bake.is_some());
        assert_eq!(r.images["painted/art/clare.jpg"].texture, originals[0]);

        tx.send(("art/miria.jpg", 2, 2, vec![255; 16])).unwrap();
        r.poll_portraits(&context, false);
        assert!(r.portraits.bake.is_some(), "Codex closed before the bake finished");
        assert!(!r.images.keys().any(|k| k.starts_with(PAINTED_PREFIX)));
        drop(tx);
        super::super::util::finish_uploads(&context);
        for _ in 0..8 {
            r.poll_portraits(&context, false);
        }
        assert!(!r.images.keys().any(|k| k.starts_with(PAINTED_PREFIX)));
        assert!(r.portraits.retired.is_empty());
        assert!(r.images.contains_key("art/clare.jpg") && r.images.contains_key("art/miria.jpg"));

        if capturing {
            GPU_MESSAGES.with(|m| {
                let m = m.borrow();
                let m = m.as_ref().unwrap();
                for t in &originals {
                    let debug = format!("{:?}", t);
                    let raw = debug.split("raw: ").nth(1).unwrap().split(", memory_handle:").next().unwrap();
                    let prefix = format!("Destroying texture {raw},");
                    assert_eq!(m.iter().filter(|s| s.starts_with(&prefix)).count(), 1, "{prefix}");
                }
            });
        }
        r.destroy(&context);
        GPU_MESSAGES.with(|m| *m.borrow_mut() = None);
    }
}
