//! Inked character portraits for the HUD unit cards and the story scene
//! panels, baked on the CPU with the crate::inkart brush toolkit: bezier
//! outlines, tapered G-pen strokes, hatched cel shadow and screentone.
//! Every face is drawn from one head template (jaw, eyes, brows, mouth) plus
//! a per-character hairstyle and costume, so nothing is downloaded.
//!
//! Two crops share the drawing: a wide HUD bust (card, queue chip, codex) and
//! a tall story bust that breaks out of its ink panel. Story busts also bake
//! an idle and a speaking mood (open mouth, lifted brows).

use crate::inkart::{bez, ellipse, Canvas, Rgba, INK, P};

/// A horizontal band of a bust: ROWS pixel rows starting at pixel row Y0 of
/// the full FULL_H-row texture. Shapes are drawn shifted up by Y0, so only
/// the rows inside the band are rasterised: the wasm bake paints one band
/// per poll instead of a whole texture. Band rows come out identical to the
/// same rows of a full bake (same sample positions, same coverage).
#[derive(Clone, Copy)]
pub struct Band {
    pub y0: u32,
    pub rows: u32,
    pub full_h: u32,
}

impl Band {
    pub fn full(h: u32) -> Self {
        Self { y0: 0, rows: h, full_h: h }
    }
}

/// An inkart canvas that may hold only one band of the bust.
struct Surf {
    cv: Canvas,
    /// Design units the drawing is shifted up by.
    dy: f32,
    s: f32,
}

impl Surf {
    fn new(px_w: u32, design_w: f32, band: Band) -> Self {
        let s = px_w as f32 / design_w;
        Self { cv: Canvas::new(px_w, band.rows, design_w), dy: band.y0 as f32 / s, s }
    }
    fn sh(&self, p: &[P]) -> Vec<P> {
        if self.dy == 0.0 { p.to_vec() } else { p.iter().map(|q| [q[0], q[1] - self.dy]).collect() }
    }
    fn fill(&mut self, p: &[P], c: Rgba) {
        let q = self.sh(p);
        self.cv.fill(&q, c);
    }
    fn fill_with(&mut self, p: &[P], paint: impl Fn(f32, f32) -> Rgba + 'static) {
        let q = self.sh(p);
        let dy = self.dy;
        self.cv.fill_with(&q, move |x, y| paint(x, y + dy));
    }
    fn tone(&mut self, p: &[P], c: Rgba, pitch: f32, cover: impl Fn(f32, f32) -> f32 + 'static) {
        let q = self.sh(p);
        if self.dy == 0.0 {
            return self.cv.tone(&q, c, pitch, cover);
        }
        let (dy, s, pitch) = (self.dy, self.s, pitch.max(0.5));
        self.cv.fill_with(&q, move |x, y| {
            let y = y + dy;
            let (px, py) = (x * s, y * s);
            let g = [(px + py) * 0.7071 / pitch, (px - py) * 0.7071 / pitch];
            let f = [g[0] - g[0].floor() - 0.5, g[1] - g[1].floor() - 0.5];
            let d = (f[0] * f[0] + f[1] * f[1]).sqrt() * pitch;
            let r = 0.56 * cover(x, y).clamp(0.0, 1.0).sqrt() * pitch;
            [c[0], c[1], c[2], c[3] * (r - d + 0.5).clamp(0.0, 1.0)]
        });
    }
    fn hatch(&mut self, p: &[P], c: Rgba, angle: f32, gap: f32, w: f32) {
        let q = self.sh(p);
        if self.dy == 0.0 {
            return self.cv.hatch(&q, c, angle, gap, w);
        }
        let (ca, sa) = (angle.cos(), angle.sin());
        let (dy, s) = (self.dy, self.s);
        self.cv.fill_with(&q, move |x, y| {
            let v = (x * -sa + (y + dy) * ca) / gap;
            let d = (v - v.round()).abs() * gap * s;
            [c[0], c[1], c[2], c[3] * (w * s * 0.5 - d + 0.5).clamp(0.0, 1.0)]
        });
    }
    fn stroke(&mut self, p: &[P], w0: f32, wm: f32, w1: f32, c: Rgba) {
        let q = self.sh(p);
        self.cv.stroke(&q, w0, wm, w1, c);
    }
    fn outline(&mut self, p: &[P], w: f32) {
        let q = self.sh(p);
        self.cv.outline(&q, w);
    }
    fn ring(&mut self, p: &[P], w: f32, c: Rgba) {
        let q = self.sh(p);
        self.cv.ring(&q, w, c);
    }
}


/// HUD bust design size (1.2 : 1, the average of the card, chip and codex slots).
pub const HUD_W: f32 = 480.0;
pub const HUD_H: f32 = 400.0;
/// Story bust design size (4 : 5).
pub const SCENE_W: f32 = 400.0;
pub const SCENE_H: f32 = 500.0;

const BONE: Rgba = [0.96, 0.94, 0.88, 1.0];
const SILVER: Rgba = [0.74, 0.78, 0.86, 1.0];
const SUIT: Rgba = [0.07, 0.07, 0.09, 1.0];
const BLOOD: Rgba = [0.55, 0.05, 0.05, 1.0];
const HATCH: Rgba = [0.03, 0.025, 0.03, 0.78];

/// Everyone who gets a portrait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Clare,
    Miria,
    Helen,
    Deneve,
    Raki,
    Ophelia,
    Elder,
    Yoma,
    LongYoma,
    Worm,
}

pub const ALL: [Who; 10] = [
    Who::Clare,
    Who::Miria,
    Who::Helen,
    Who::Deneve,
    Who::Raki,
    Who::Ophelia,
    Who::Elder,
    Who::Yoma,
    Who::LongYoma,
    Who::Worm,
];

impl Who {
    /// Texture key of the HUD bust. It reuses the unit's catalog portrait key
    /// so cards, queue chips, the codex and saved games pick it up unchanged.
    pub fn hud_key(self) -> Option<&'static str> {
        Some(match self {
            Who::Clare => "art/clare.jpg",
            Who::Miria => "art/miria.jpg",
            Who::Helen => "art/helen.jpg",
            Who::Deneve => "art/deneve.jpg",
            Who::Raki => "art/raki.jpg",
            Who::Ophelia => "art/ophelia.jpg",
            Who::Yoma => "sprites/yoma.png",
            Who::LongYoma => LONG_YOMA_KEY,
            Who::Worm => "sprites/worm.png",
            Who::Elder => return None,
        })
    }

    /// Story-panel bust key; speaking picks the open-mouth mood.
    pub fn scene_key(self, speaking: bool) -> Option<&'static str> {
        self.scene_mouth_key(if speaking { Mouth::Open } else { Mouth::Closed })
    }

    /// Story-panel bust key for one pre-baked mouth frame.
    pub fn scene_mouth_key(self, mouth: Mouth) -> Option<&'static str> {
        let keys: [&'static str; 3] = match self {
            Who::Clare => ["portrait/scene/clare", "portrait/scene/clare-half", "portrait/scene/clare-talk"],
            Who::Miria => ["portrait/scene/miria", "portrait/scene/miria-half", "portrait/scene/miria-talk"],
            Who::Helen => ["portrait/scene/helen", "portrait/scene/helen-half", "portrait/scene/helen-talk"],
            Who::Deneve => ["portrait/scene/deneve", "portrait/scene/deneve-half", "portrait/scene/deneve-talk"],
            Who::Raki => ["portrait/scene/raki", "portrait/scene/raki-half", "portrait/scene/raki-talk"],
            Who::Ophelia => ["portrait/scene/ophelia", "portrait/scene/ophelia-half", "portrait/scene/ophelia-talk"],
            Who::Elder => ["portrait/scene/elder", "portrait/scene/elder-half", "portrait/scene/elder-talk"],
            _ => return None,
        };
        Some(keys[mouth as usize])
    }

    /// Dialog speaker label -> character (narration such as ASH has none).
    pub fn from_speaker(label: &str) -> Option<Who> {
        Some(match label {
            "CLARE" => Who::Clare,
            "MIRIA" => Who::Miria,
            "HELEN" => Who::Helen,
            "DENEVE" => Who::Deneve,
            "RAKI" => Who::Raki,
            "OPHELIA" => Who::Ophelia,
            "ELDER" => Who::Elder,
            _ => return None,
        })
    }

    fn enemy(self) -> bool {
        matches!(self, Who::Yoma | Who::LongYoma | Who::Worm)
    }
}

/// The Long Yoma used to share the plain yoma sprite as its portrait.
pub const LONG_YOMA_KEY: &str = "portrait/yoma-long";

/// Characters on stage in a scene, in order of first line.
pub fn cast(lines: &[crate::dialog::Line]) -> Vec<Who> {
    let mut out: Vec<Who> = Vec::new();
    for l in lines {
        if let Some(w) = Who::from_speaker(l.speaker) {
            if !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out
}

fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Smooth curve through the points (uniform Catmull-Rom), n samples per span.
fn smooth(pts: &[P], closed: bool, n: usize) -> Vec<P> {
    let len = pts.len();
    let at = |i: isize| -> P {
        if closed {
            pts[i.rem_euclid(len as isize) as usize]
        } else {
            pts[i.clamp(0, len as isize - 1) as usize]
        }
    };
    let spans = if closed { len } else { len - 1 };
    let mut out = Vec::with_capacity(spans * n + 1);
    for i in 0..spans as isize {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..n {
            let t = k as f32 / n as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |j: usize| 0.5 * (2.0 * p1[j] + (p2[j] - p0[j]) * t + (2.0 * p0[j] - 5.0 * p1[j] + 4.0 * p2[j] - p3[j]) * t2 + (3.0 * p1[j] - p0[j] - 3.0 * p2[j] + p3[j]) * t3);
            out.push([f(0), f(1)]);
        }
    }
    if !closed {
        out.push(at(len as isize - 1));
    }
    out
}

/// Left/right symmetric closed outline from its right half (top on the axis
/// to bottom on the axis).
fn mirrored(half: &[P], n: usize) -> Vec<P> {
    let mut full = half.to_vec();
    for p in half[1..half.len() - 1].iter().rev() {
        full.push([-p[0], p[1]]);
    }
    smooth(&full, true, n)
}


/// Pointed strands along an edge: tips (x, y) ordered along the edge, with a
/// valley between each pair pulled back by depth.
fn zigzag(tips: &[P], depth: f32) -> Vec<P> {
    let mut out = Vec::with_capacity(tips.len() * 2);
    for (i, t) in tips.iter().enumerate() {
        if i > 0 {
            let p = tips[i - 1];
            out.push([(p[0] + t[0]) * 0.5, p[1].min(t[1]) - depth]);
        }
        out.push(*t);
    }
    out
}

/// Draws in head-local coordinates (head centre at the origin, a head about
/// 190 units tall) onto a canvas through an offset and a scale.
struct Pen<'a> {
    cv: &'a mut Surf,
    o: P,
    s: f32,
}

impl Pen<'_> {
    fn m(&self, p: P) -> P {
        [self.o[0] + p[0] * self.s, self.o[1] + p[1] * self.s]
    }
    fn pts(&self, p: &[P]) -> Vec<P> {
        p.iter().map(|q| self.m(*q)).collect()
    }
    fn fill(&mut self, p: &[P], c: Rgba) {
        let q = self.pts(p);
        self.cv.fill(&q, c);
    }
    fn fill_with(&mut self, p: &[P], paint: impl Fn(f32, f32) -> Rgba + 'static) {
        let q = self.pts(p);
        let (o, s) = (self.o, self.s);
        self.cv.fill_with(&q, move |x, y| paint((x - o[0]) / s, (y - o[1]) / s));
    }
    fn outline(&mut self, p: &[P], w: f32) {
        let q = self.pts(p);
        self.cv.outline(&q, w * self.s);
    }
    fn stroke(&mut self, p: &[P], w0: f32, wm: f32, w1: f32, c: Rgba) {
        let q = self.pts(p);
        let s = self.s;
        self.cv.stroke(&q, w0 * s, wm * s, w1 * s, c);
    }
    fn hatch(&mut self, p: &[P], c: Rgba, angle: f32, gap: f32, w: f32) {
        let q = self.pts(p);
        let s = self.s;
        self.cv.hatch(&q, c, angle, gap * s, w * s);
    }
    fn tone(&mut self, p: &[P], c: Rgba, pitch: f32, cover: impl Fn(f32, f32) -> f32 + 'static) {
        let q = self.pts(p);
        let (o, s) = (self.o, self.s);
        self.cv.tone(&q, c, pitch, move |x, y| cover((x - o[0]) / s, (y - o[1]) / s));
    }
}

/// What distinguishes one head from another.
#[derive(Clone, Copy)]
struct Look {
    skin: Rgba,
    hair: Rgba,
    hair_shade: Rgba,
    iris: Rgba,
    lip: Rgba,
    /// Face half width, jaw narrowing (1 = round, 0.6 = pointed), chin y.
    w: f32,
    jaw: f32,
    chin: f32,
    /// Eye centre offset from the axis, y, width, height, outer-corner lift.
    eye_x: f32,
    eye_y: f32,
    eye_w: f32,
    eye_h: f32,
    lift: f32,
    /// Brow height above the eye and its angle (positive = stern, inner end down).
    brow: f32,
    angry: f32,
    /// Mouth half width, y and corner curve (positive = smile).
    mouth_w: f32,
    mouth_y: f32,
    smile: f32,
    /// How far the upper lid drops over the iris, 0..1 (narrow, cool eyes).
    lid: f32,
    /// Cheek width factor (1 = the template; > 1 fuller, < 1 gaunt).
    cheek: f32,
    /// Chin width factor (1 = pointed anime chin; > 1 blunt).
    chin_w: f32,
    /// Brow stroke weight (1 = the template; > 1 heavy).
    brow_w: f32,
    /// Per-character mouth drawing.
    mouth: MouthKind,
    /// Mouth shifted sideways (a crooked smirk), head units.
    mouth_dx: f32,
}

/// Closed-mouth drawings that tell the four Claymores apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MouthKind {
    /// The shared template: a plain lip line (Raki, Ophelia, Elder).
    Plain,
    /// Clare: a straight, firmly set line with level corners.
    Set,
    /// Miria: a small closed mouth with a faint, cool smile.
    Faint,
    /// Helen: an open grin showing teeth.
    Grin,
    /// Deneve: a tight line, corners pulled down, slightly crooked.
    Tight,
}

/// How far a speaking mouth is open: pre-baked frames, never rebaked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouth {
    Closed = 0,
    Half = 1,
    Open = 2,
}

impl Mouth {
    pub const ALL: [Mouth; 3] = [Mouth::Closed, Mouth::Half, Mouth::Open];
}

const SKIN: Rgba = [0.96, 0.89, 0.83, 1.0];

fn look(who: Who) -> Look {
    let base = Look {
        skin: SKIN,
        hair: [0.94, 0.91, 0.78, 1.0],
        hair_shade: [0.62, 0.60, 0.50, 1.0],
        iris: [0.74, 0.80, 0.90, 1.0],
        lip: [0.62, 0.38, 0.38, 1.0],
        w: 64.0,
        jaw: 0.74,
        chin: 98.0,
        eye_x: 31.0,
        eye_y: 8.0,
        eye_w: 27.0,
        eye_h: 15.0,
        lift: 3.0,
        brow: 24.0,
        angry: 5.0,
        mouth_w: 13.0,
        mouth_y: 62.0,
        smile: -1.0,
        lid: 0.0,
        cheek: 1.0,
        chin_w: 1.0,
        brow_w: 1.0,
        mouth: MouthKind::Plain,
        mouth_dx: 0.0,
    };
    match who {
        // Stern, oval face, level heavy brows, a straight set mouth.
        Who::Clare => Look { angry: 0.0, eye_h: 14.0, eye_w: 26.0, lift: 2.0, lid: 0.18, smile: 0.0, brow: 23.0, brow_w: 1.7, mouth: MouthKind::Set, mouth_w: 14.0, ..base },
        // Cool and composed: long oval face, narrow eyes under a low lid,
        // thin level brows, a small calm mouth.
        Who::Miria => Look { hair: [0.96, 0.93, 0.80, 1.0], w: 59.0, jaw: 0.66, chin: 104.0, cheek: 0.96, eye_h: 8.5, eye_w: 31.0, lift: 2.0, angry: 1.5, brow: 20.0, brow_w: 0.7, lid: 0.5, smile: 0.5, mouth_w: 9.0, mouth: MouthKind::Faint, ..base },
        // Grinning and cocky: wider, rounder face with full cheeks, big open
        // eyes, brows raised and arched, a wide grin.
        Who::Helen => Look { hair: [0.93, 0.84, 0.60, 1.0], hair_shade: [0.62, 0.53, 0.34, 1.0], w: 71.0, jaw: 0.92, chin: 93.0, cheek: 1.06, chin_w: 1.5, eye_h: 21.0, eye_w: 28.0, lift: 0.0, angry: -7.0, brow: 33.0, brow_w: 0.9, mouth_w: 22.0, mouth_y: 62.0, smile: 8.0, mouth: MouthKind::Grin, ..base },
        // Stern and sharp: long angular face, high cheekbones, a square jaw
        // and blunt chin, narrow hard eyes, heavy brows angled down.
        Who::Deneve => Look { hair: [0.88, 0.84, 0.64, 1.0], hair_shade: [0.56, 0.52, 0.38, 1.0], w: 62.0, jaw: 0.92, chin: 106.0, cheek: 1.0, chin_w: 2.2, eye_h: 11.0, eye_w: 29.0, lift: -8.0, angry: 11.0, brow: 20.0, brow_w: 1.45, lid: 0.22, mouth_w: 14.0, mouth_y: 66.0, smile: -3.0, mouth: MouthKind::Tight, mouth_dx: 2.0, ..base },
        Who::Raki => Look { skin: [0.90, 0.78, 0.66, 1.0], hair: [0.12, 0.09, 0.08, 1.0], hair_shade: [0.04, 0.03, 0.03, 1.0], iris: [0.42, 0.26, 0.14, 1.0], w: 66.0, jaw: 0.9, chin: 92.0, eye_x: 29.0, eye_y: 14.0, eye_w: 28.0, eye_h: 19.0, lift: 0.0, brow: 30.0, angry: -2.0, mouth_w: 11.0, mouth_y: 62.0, smile: -2.0, ..base },
        Who::Ophelia => Look { skin: [0.97, 0.90, 0.88, 1.0], hair: [0.10, 0.07, 0.12, 1.0], hair_shade: [0.02, 0.01, 0.03, 1.0], iris: [0.95, 0.74, 0.22, 1.0], lip: [0.45, 0.07, 0.12, 1.0], w: 62.0, jaw: 0.66, chin: 100.0, eye_h: 14.0, lift: 6.0, angry: 2.0, mouth_w: 15.0, smile: 6.0, ..base },
        Who::Elder => Look { skin: [0.86, 0.74, 0.62, 1.0], hair: [0.88, 0.86, 0.80, 1.0], hair_shade: [0.50, 0.48, 0.44, 1.0], iris: [0.30, 0.22, 0.16, 1.0], lip: [0.5, 0.32, 0.28, 1.0], w: 64.0, jaw: 0.85, chin: 94.0, eye_h: 9.0, eye_w: 24.0, lift: -1.0, angry: -3.0, brow: 22.0, mouth_y: 66.0, ..base },
        _ => base,
    }
}

/// Head outline.
fn face_poly(l: &Look) -> Vec<P> {
    let w = l.w;
    let half = [[0.0, -94.0], [0.6 * w, -90.0], [0.95 * w, -58.0], [w, -14.0], [0.94 * l.cheek * w, 26.0], [0.72 * l.jaw * w, 62.0], [0.3 * l.jaw * l.chin_w * w, l.chin - 8.0], [0.0, l.chin]];
    mirrored(&half, 8)
}

/// Right half of the jaw contour from the cheekbone down (for shading).
fn right_cheek(l: &Look) -> Vec<P> {
    let w = l.w;
    smooth(&[[0.95 * w, -40.0], [w, -8.0], [0.94 * l.cheek * w, 26.0], [0.72 * l.jaw * w, 62.0], [0.3 * l.jaw * l.chin_w * w, l.chin - 8.0], [0.0, l.chin]], false, 8)
}

/// Manga cel shadow: a band down the shadow side of the cheek (light from the
/// upper left) filled with hatching and a fringe of screentone.
fn cheek_shadow(p: &mut Pen, l: &Look, depth: f32) {
    let edge = right_cheek(l);
    let mut band = edge.clone();
    for q in edge.iter().rev() {
        let t = ((q[1] + 40.0) / (l.chin + 40.0)).clamp(0.0, 1.0);
        band.push([q[0] - depth * (1.0 - 0.55 * t) - 4.0 * t, q[1] - 2.0 * t]);
    }
    p.fill(&band, [0.45, 0.30, 0.30, 0.22]);
    p.hatch(&band, HATCH, 1.05, 5.5, 1.5);
}

fn neck(p: &mut Pen, l: &Look, half_w: f32) {
    let top = l.chin - 30.0;
    let n = [[-half_w, top], [half_w, top], [half_w + 3.0, 150.0], [-half_w - 3.0, 150.0]];
    p.fill(&n, l.skin);
    // The shadow the jaw throws, hatched.
    let sh = smooth(&[[-half_w, top], [-half_w * 0.2, top + 6.0], [half_w, top + 2.0], [half_w + 1.0, top + 40.0], [half_w * 0.3, top + 56.0], [-half_w, top + 44.0]], true, 6);
    p.fill(&sh, [0.45, 0.30, 0.30, 0.25]);
    p.hatch(&sh, HATCH, 0.95, 4.5, 1.6);
    p.stroke(&[[-half_w, top + 10.0], [-half_w - 2.0, 150.0]], 2.0, 2.4, 2.4, INK);
    p.stroke(&[[half_w, top + 6.0], [half_w + 2.0, 150.0]], 2.0, 2.4, 2.4, INK);
}

/// One anime eye. sgn = +1 for the eye on the right of the picture.
fn eye(p: &mut Pen, l: &Look, sgn: f32, mood: f32, iris: Rgba, slit: bool) {
    let (cx, cy) = (sgn * l.eye_x, l.eye_y);
    let (hw, eh) = (l.eye_w * 0.5, l.eye_h);
    let round = l.mouth == MouthKind::Grin;
    let sharp = l.mouth == MouthKind::Tight;
    // Round eyes sit a touch lower at the inner corner; sharp eyes pinch
    // the outer corner to a point.
    let inner = [cx - sgn * hw, cy + if round { 0.0 } else { 2.0 }];
    let outer = [cx + sgn * hw, cy - l.lift];
    let drop = l.lid * eh;
    let upper = if round {
        [inner, [cx - sgn * hw * 0.75, cy - eh * 1.0 + drop], [cx + sgn * hw * 0.75, cy - eh * 1.0 + drop], outer]
    } else {
        [inner, [cx - sgn * hw * 0.35, cy - eh * 0.95 + drop], [cx + sgn * hw * 0.3, cy - eh * 1.05 + drop], outer]
    };
    let lower = if round {
        [outer, [cx + sgn * hw * 0.75, cy + eh * 0.95], [cx - sgn * hw * 0.75, cy + eh * 0.95], inner]
    } else if sharp {
        [outer, [cx + sgn * hw * 0.45, cy + eh * 0.22 - l.lift * 0.45], [cx - sgn * hw * 0.4, cy + eh * 0.5], inner]
    } else {
        [outer, [cx + sgn * hw * 0.2, cy + eh * 0.5], [cx - sgn * hw * 0.4, cy + eh * 0.5], inner]
    };
    let mut white = bez(&[upper[0], upper[1], upper[2], upper[3]], 10);
    white.extend(bez(&[lower[0], lower[1], lower[2], lower[3]], 8));
    p.fill(&white, BONE);
    let ix = cx + sgn * hw * 0.05;
    let ir = ellipse([ix, cy - 1.0], hw * if round { 0.62 } else { 0.52 }, eh * if round { 0.95 } else { 0.9 }, 0.0);
    let dark = [iris[0] * 0.45, iris[1] * 0.45, iris[2] * 0.5, 1.0];
    p.fill_with(&ir, move |_, y| {
        let t = ((y - (cy - eh)) / (eh * 1.8)).clamp(0.0, 1.0);
        [dark[0] + (iris[0] - dark[0]) * t, dark[1] + (iris[1] - dark[1]) * t, dark[2] + (iris[2] - dark[2]) * t, 1.0]
    });
    if slit {
        p.fill(&ellipse([ix, cy - 1.0], hw * 0.1, eh * 0.85, 0.0), [0.02, 0.02, 0.03, 1.0]);
    } else {
        p.fill(&ellipse([ix, cy - 0.5], hw * 0.2, eh * 0.45, 0.0), [0.03, 0.03, 0.05, 1.0]);
        p.fill(&ellipse([ix + sgn * hw * 0.16, cy - eh * 0.45], 2.6, 2.2, 0.0), [1.0, 1.0, 1.0, 1.0]);
    }
    p.outline(&ellipse([ix, cy - 1.0], hw * if round { 0.62 } else { 0.52 }, eh * if round { 0.95 } else { 0.9 }, 0.0), 1.2);
    // Thick tapered upper lash line with a flick past the outer corner.
    let lash = bez(&[[inner[0] - sgn * 2.0, inner[1] + 1.0], [cx - sgn * hw * 0.4, cy - eh * 1.25 + drop], [cx + sgn * hw * 0.35, cy - eh * 1.3 + drop], [outer[0] + sgn * 3.0, outer[1] + 1.0]], 12);
    p.stroke(&lash, 2.0, 5.5, 2.5, INK);
    p.stroke(&[[outer[0] + sgn * 2.0, outer[1]], [outer[0] + sgn * 9.0, outer[1] - 4.0]], 3.0, 2.0, 0.4, INK);
    p.stroke(&bez(&[lower[0], lower[1], lower[2], lower[3]], 8), 0.4, 1.5, 0.4, INK);
    // Brow: inner end pulled down for a stern look.
    let by = cy - l.brow - mood * 4.0;
    let brow = if l.mouth == MouthKind::Grin {
        // Raised and arched: high in the middle, ends curling down a little.
        [[cx - sgn * hw * 1.0, by + 2.0], [cx - sgn * hw * 0.1, by - 5.0], [cx + sgn * hw * 1.1, by + 1.0]]
    } else if l.mouth == MouthKind::Set {
        // Level and heavy.
        [[cx - sgn * hw * 1.05, by], [cx, by - 0.8], [cx + sgn * hw * 1.1, by - 0.5]]
    } else {
        [[cx - sgn * hw * 1.0, by + l.angry], [cx, by - 1.0], [cx + sgn * hw * 1.1, by - l.angry * 0.6]]
    };
    let bw = l.brow_w;
    p.stroke(&smooth(&brow, false, 6), 1.2 * bw, 4.2 * bw, 0.8 * bw, INK);
}

fn nose(p: &mut Pen, l: &Look) {
    let y = l.eye_y + 24.0;
    p.stroke(&[[3.0, y - 6.0], [6.0, y + 6.0], [1.0, y + 10.0]], 0.4, 2.0, 1.4, INK);
    p.stroke(&[[-5.0, y + 11.0], [0.0, y + 13.0]], 1.0, 1.4, 0.6, INK);
}

/// Mouth at opening m: the character's closed mouth, or a half / fully
/// open speaking mouth shaped for that character.
fn mouth(p: &mut Pen, l: &Look, m: Mouth) {
    let (w, y, k) = (l.mouth_w, l.mouth_y, l.smile);
    let dx = l.mouth_dx;
    let talk = m != Mouth::Closed;
    // Speaking opening: half is a narrow slit, open is the full mouth.
    let (half_w, depth, top) = match m {
        Mouth::Half => (0.62, 6.5, 2.0),
        _ => (1.0, 13.0, 4.0),
    };
    if talk && l.mouth == MouthKind::Grin {
        // Helen talks through her grin: teeth along the top, wide and curved.
        let hw = w * if m == Mouth::Half { 0.8 } else { 1.0 };
        let d = if m == Mouth::Half { 7.0 } else { 13.0 };
        let g = smooth(&[[-hw, y - k], [-hw * 0.4, y + 1.0], [hw * 0.4, y + 1.0], [hw, y - k], [hw * 0.7, y + d * 0.65], [0.0, y + d], [-hw * 0.7, y + d * 0.65]], true, 8);
        p.fill(&g, [0.14, 0.03, 0.04, 1.0]);
        p.fill(&[[-hw * 0.85, y - k * 0.55], [hw * 0.85, y - k * 0.55], [hw * 0.75, y + 2.0], [-hw * 0.75, y + 2.0]], BONE);
        if m == Mouth::Open {
            p.fill(&smooth(&[[-hw * 0.4, y + d * 0.75], [0.0, y + d * 0.35], [hw * 0.4, y + d * 0.75], [0.0, y + d * 0.95]], true, 5), l.lip);
        }
        p.outline(&g, 1.8);
        return;
    }
    if talk && l.mouth == MouthKind::Faint {
        // Miria: a small, neat oval, barely wider than her closed mouth.
        let hw = w * if m == Mouth::Half { 0.7 } else { 0.95 };
        let d = if m == Mouth::Half { 4.0 } else { 8.5 };
        let o = ellipse([0.0, y + d * 0.35], hw, d * 0.6, 0.0);
        p.fill(&o, [0.14, 0.03, 0.04, 1.0]);
        p.outline(&o, 1.5);
        return;
    }
    if talk && l.mouth == MouthKind::Tight {
        // Deneve: a narrow, tense opening, slightly off-centre.
        let hw = w * if m == Mouth::Half { 0.55 } else { 0.8 };
        let d = if m == Mouth::Half { 4.5 } else { 9.0 };
        let o = smooth(&[[dx - hw, y], [dx, y - 1.5], [dx + hw, y + 0.5], [dx + hw * 0.6, y + d * 0.8], [dx - hw * 0.1, y + d], [dx - hw * 0.7, y + d * 0.7]], true, 6);
        p.fill(&o, [0.14, 0.03, 0.04, 1.0]);
        if m == Mouth::Open {
            p.fill(&[[dx - hw * 0.7, y - 1.0], [dx + hw * 0.7, y - 0.5], [dx + hw * 0.6, y + 2.0], [dx - hw * 0.6, y + 1.5]], BONE);
        }
        p.outline(&o, 1.6);
        return;
    }
    if talk {
        // Clare and the others: an open mouth under a straight upper lip.
        let hw = w * half_w;
        let open = smooth(&[[-hw, y - k * 0.4], [-hw * 0.45, y - top], [hw * 0.45, y - top], [hw, y - k * 0.4], [hw * 0.6, y + depth * 0.77], [0.0, y + depth], [-hw * 0.6, y + depth * 0.77]], true, 8);
        p.fill(&open, [0.14, 0.03, 0.04, 1.0]);
        p.fill(&[[-hw * 0.5, y - top + 0.5], [hw * 0.5, y - top + 0.5], [hw * 0.4, y + 1.5], [-hw * 0.4, y + 1.5]], BONE);
        if m == Mouth::Open {
            p.fill(&smooth(&[[-w * 0.4, y + 9.0], [0.0, y + 4.0], [w * 0.4, y + 9.0], [0.0, y + 12.0]], true, 5), l.lip);
        }
        p.outline(&open, 1.6);
        return;
    }
    match l.mouth {
        MouthKind::Grin => {
            // Open grin: teeth between a curved upper lip and a round lower lip.
            let g = smooth(&[[-w, y - k], [-w * 0.4, y + 1.0], [w * 0.4, y + 1.0], [w, y - k], [w * 0.7, y + 8.0], [0.0, y + 12.0], [-w * 0.7, y + 8.0]], true, 8);
            p.fill(&g, BONE);
            p.stroke(&smooth(&[[-w * 0.9, y - k + 1.0], [0.0, y + 1.5], [w * 0.9, y - k + 1.0]], false, 6), 0.4, 1.0, 0.4, [0.3, 0.25, 0.25, 0.6]);
            p.outline(&g, 1.8);
            p.stroke(&[[-w - 3.0, y - k - 1.0], [-w + 2.0, y - k + 3.0]], 0.4, 1.6, 0.4, INK);
            p.stroke(&[[w + 3.0, y - k - 1.0], [w - 2.0, y - k + 3.0]], 0.4, 1.6, 0.4, INK);
        }
        MouthKind::Set => {
            // Straight, firmly set line, level corners, short ticks at the ends.
            p.stroke(&[[-w, y], [0.0, y + 0.4], [w, y]], 1.4, 3.2, 1.4, INK);
            p.stroke(&[[-w - 1.0, y - 2.5], [-w - 1.5, y + 2.5]], 0.6, 1.6, 0.4, INK);
            p.stroke(&[[w + 1.0, y - 2.5], [w + 1.5, y + 2.5]], 0.6, 1.6, 0.4, INK);
            p.stroke(&[[-w * 0.4, y + 5.5], [w * 0.4, y + 5.5]], 0.4, 1.4, 0.4, [l.lip[0], l.lip[1], l.lip[2], 0.7]);
        }
        MouthKind::Faint => {
            // Small closed mouth with a faint smile.
            let line = smooth(&[[-w, y - 1.6], [0.0, y + 1.2], [w, y - 1.6]], false, 8);
            p.stroke(&line, 0.4, 2.0, 0.4, INK);
        }
        MouthKind::Tight => {
            // Tight line, corners pulled down, slightly crooked.
            let line = smooth(&[[dx - w, y + 3.5], [dx - w * 0.3, y], [dx + w * 0.4, y - 0.6], [dx + w, y + 2.5]], false, 8);
            p.stroke(&line, 0.6, 3.0, 0.6, INK);
            p.stroke(&[[dx - w * 0.3, y + 5.5], [dx + w * 0.4, y + 5.0]], 0.4, 1.4, 0.4, [l.lip[0], l.lip[1], l.lip[2], 0.8]);
        }
        MouthKind::Plain => {
            let line = smooth(&[[-w, y - k], [-w * 0.4, y + 1.0], [w * 0.4, y + 1.0], [w, y - k]], false, 8);
            p.stroke(&line, 0.6, 3.0, 0.6, INK);
            p.stroke(&[[-w * 0.4, y + 5.0], [w * 0.4, y + 5.0]], 0.4, 1.6, 0.4, [l.lip[0], l.lip[1], l.lip[2], 0.8]);
        }
    }
}

/// Shoulders in the Claymore suit with the high collar and silver cross.
fn suit(p: &mut Pen, cloak: Option<Rgba>, pauldrons: u8) {
    let torso = mirrored(&[[0.0, 112.0], [30.0, 116.0], [74.0, 132.0], [128.0, 150.0], [166.0, 190.0], [176.0, 300.0], [176.0, 520.0], [0.0, 520.0]], 6);
    if let Some(c) = cloak {
        let cl = mirrored(&[[0.0, 118.0], [60.0, 120.0], [138.0, 138.0], [186.0, 190.0], [200.0, 330.0], [200.0, 520.0], [0.0, 520.0]], 6);
        p.fill(&cl, c);
        p.hatch(&cl, HATCH, 1.2, 7.0, 2.0);
        p.outline(&cl, 3.4);
    }
    p.fill(&torso, SUIT);
    p.hatch(&torso, [0.5, 0.52, 0.6, 0.2], 0.5, 9.0, 1.4);
    p.outline(&torso, 3.4);
    for sgn in [-1.0f32, 1.0] {
        if pauldrons == 0 || (pauldrons == 1 && sgn > 0.0) {
            continue;
        }
        let pd = smooth(&[[sgn * 60.0, 126.0], [sgn * 112.0, 124.0], [sgn * 160.0, 150.0], [sgn * 176.0, 208.0], [sgn * 150.0, 226.0], [sgn * 104.0, 190.0], [sgn * 66.0, 160.0]], true, 6);
        p.fill(&pd, [0.20, 0.21, 0.25, 1.0]);
        p.hatch(&pd, HATCH, if sgn < 0.0 { 0.9 } else { -0.9 }, 6.0, 1.8);
        let rim = smooth(&[[sgn * 70.0, 132.0], [sgn * 112.0, 130.0], [sgn * 154.0, 152.0], [sgn * 168.0, 200.0]], false, 6);
        p.stroke(&rim, 1.0, 4.5, 1.2, SILVER);
        p.outline(&pd, 3.0);
        for i in 0..3 {
            let t = i as f32 / 2.0;
            let c = [sgn * (96.0 + 52.0 * t), 150.0 + 40.0 * t];
            p.fill(&ellipse(c, 4.5, 4.5, 0.0), SILVER);
            p.outline(&ellipse(c, 4.5, 4.5, 0.0), 1.4);
        }
    }
    // High collar and the cross.
    let collar = mirrored(&[[0.0, 92.0], [30.0, 96.0], [40.0, 112.0], [42.0, 150.0], [24.0, 166.0], [0.0, 170.0]], 6);
    p.fill(&collar, [0.05, 0.05, 0.06, 1.0]);
    p.stroke(&[[-34.0, 106.0], [0.0, 112.0], [34.0, 106.0]], 0.8, 2.2, 0.8, [0.5, 0.52, 0.58, 1.0]);
    p.outline(&collar, 3.0);
    p.fill(&[[-2.6, 124.0], [2.6, 124.0], [2.0, 152.0], [-2.0, 152.0]], SILVER);
    p.fill(&[[-10.0, 133.0], [10.0, 133.0], [10.0, 138.0], [-10.0, 138.0]], SILVER);
}

fn fringe(p: &mut Pen, l: &Look, tips: &[P], depth: f32, top: f32, spread: f32) {
    let w = l.w;
    let mut outer = smooth(&[[w + spread, -4.0], [w + spread + 4.0, -60.0], [74.0, -118.0 + top], [0.0, -136.0 + top], [-74.0, -118.0 + top], [-w - spread - 4.0, -60.0], [-w - spread, -4.0]], false, 8);
    let mut z = zigzag(tips, depth);
    z.reverse();
    outer.extend(z);
    p.fill(&outer, l.hair);
    // Shaded underside and strand lines.
    let under = outer.clone();
    let hair = l.hair;
    p.fill_with(&under, move |x, y| {
        let t = ((y + 120.0) / 100.0).clamp(0.0, 1.0);
        let s = 0.06 * ((x + 60.0) / 120.0).clamp(0.0, 1.0);
        [hair[0] * (1.0 - 0.28 * t - s), hair[1] * (1.0 - 0.28 * t - s), hair[2] * (1.0 - 0.30 * t - s), 1.0]
    });
    let gloss = smooth(&[[-56.0, -104.0 + top], [-20.0, -122.0 + top], [24.0, -122.0 + top], [60.0, -104.0 + top]], false, 8);
    p.stroke(&gloss, 1.0, 8.0, 1.0, [1.0, 0.99, 0.95, 0.9]);
    for (i, t) in tips.iter().enumerate() {
        let top_p = [t[0] * 0.8, -112.0 + top + 8.0 * hash(i as u32)];
        p.stroke(&smooth(&[top_p, [t[0] * 0.95 + 4.0 * (hash(i as u32 + 3) - 0.5), (top_p[1] + t[1]) * 0.5], *t], false, 6), 0.4, 2.2, 0.3, INK);
    }
    p.outline(&outer, 3.2);
}


/// Hair drawn as one filled silhouette: outline points in order, then the
/// ink strand lines, gloss and outline.

/// Small marks that set the faces apart: freckles on Helen, a faint scar
/// across Deneve's cheek.
fn markings(p: &mut Pen, l: &Look, who: Who) {
    match who {
        Who::Helen => {
            for (x, y) in [(-46.0, 34.0), (-38.0, 40.0), (-30.0, 33.0), (-41.0, 46.0), (44.0, 35.0), (36.0, 41.0), (30.0, 34.0)] {
                p.fill(&ellipse([x, y], 1.8, 1.5, 0.0), [0.55, 0.36, 0.24, 0.75]);
            }
        }
        Who::Deneve => {
            // A healed slash across the lit (left) cheek, from under the eye
            // down toward the jaw: dark red core, pale ridge beside it, and
            // stitch marks, so it reads even at queue-chip size.
            let a = [-l.w * 0.78, 20.0];
            let b = [-l.w * 0.40, 58.0];
            let mid = [(a[0] + b[0]) * 0.5 + 1.5, (a[1] + b[1]) * 0.5];
            p.stroke(&smooth(&[[a[0] + 2.5, a[1] - 1.0], [mid[0] + 2.5, mid[1]], [b[0] + 2.5, b[1] - 1.0]], false, 6), 0.8, 2.6, 0.6, [1.0, 0.95, 0.90, 0.85]);
            p.stroke(&smooth(&[a, mid, b], false, 6), 1.2, 4.2, 0.8, [0.50, 0.16, 0.16, 1.0]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = (dx * dx + dy * dy).sqrt();
            let (nx, ny) = (-dy / len, dx / len);
            for t in [0.25f32, 0.5, 0.75] {
                let c = [a[0] + dx * t + 0.75, a[1] + dy * t];
                p.stroke(&[[c[0] - nx * 5.0, c[1] - ny * 5.0], [c[0] + nx * 5.0, c[1] + ny * 5.0]], 0.6, 1.8, 0.6, [0.42, 0.14, 0.14, 0.95]);
            }
        }
        _ => {}
    }
}

fn hair_shape(p: &mut Pen, l: &Look, outline: &[P], strands: &[(P, P, P)], gloss: Option<[P; 4]>, shade: f32) {
    let shape = smooth(outline, true, 5);
    let hair = l.hair;
    p.fill(&shape, hair);
    p.fill_with(&shape, move |x, y| {
        let t = ((y + 120.0) / 110.0).clamp(0.0, 1.0);
        let k = shade * t + 0.05 * ((x + 60.0) / 120.0).clamp(0.0, 1.0);
        [hair[0] * (1.0 - k), hair[1] * (1.0 - k), hair[2] * (1.0 - k * 1.1), 1.0]
    });
    if let Some(g) = gloss {
        p.stroke(&smooth(&g, false, 8), 1.0, 8.0, 1.0, [1.0, 0.99, 0.95, 0.9]);
    }
    for (a, b, c) in strands {
        p.stroke(&smooth(&[*a, *b, *c], false, 6), 0.4, 2.2, 0.3, INK);
    }
    p.outline(&shape, 3.2);
}

fn back_mass(p: &mut Pen, l: &Look, half: &[P], hatch_angle: f32) {
    let back = mirrored(half, 6);
    p.fill(&back, l.hair_shade);
    p.hatch(&back, [0.15, 0.13, 0.08, 0.7], hatch_angle, 5.0, 1.5);
    p.outline(&back, 3.0);
}

/// Clare: short bob cut at the jaw, blunt straight bangs across the brow,
/// straight side locks framing the cheeks.
fn hair_clare(p: &mut Pen, l: &Look) {
    let w = l.w;
    let outline = [
        [-w - 16.0, 66.0], [-w - 20.0, -30.0], [-w - 14.0, -92.0], [-58.0, -130.0], [0.0, -140.0], [58.0, -130.0], [w + 14.0, -92.0], [w + 20.0, -30.0], [w + 16.0, 66.0],
        [w - 2.0, 72.0], [w - 6.0, 20.0], [w - 10.0, -16.0],
        [50.0, -19.0], [24.0, -21.0], [0.0, -21.0], [-24.0, -21.0], [-50.0, -19.0],
        [-w + 10.0, -16.0], [-w + 6.0, 20.0], [-w + 2.0, 72.0],
    ];
    let strands = [
        ([-40.0, -118.0], [-42.0, -70.0], [-44.0, -22.0]),
        ([-14.0, -124.0], [-15.0, -72.0], [-16.0, -22.0]),
        ([14.0, -124.0], [15.0, -72.0], [16.0, -22.0]),
        ([40.0, -118.0], [42.0, -70.0], [44.0, -22.0]),
        ([-w - 6.0, -70.0], [-w - 8.0, 0.0], [-w - 6.0, 60.0]),
        ([w + 6.0, -70.0], [w + 8.0, 0.0], [w + 6.0, 60.0]),
    ];
    hair_shape(p, l, &outline, &strands, Some([[-56.0, -104.0], [-20.0, -122.0], [24.0, -122.0], [60.0, -104.0]]), 0.22);
    // Blunt edge shadow line under the bangs.
    p.stroke(&[[-50.0, -15.0], [0.0, -17.0], [50.0, -15.0]], 0.6, 1.6, 0.6, [0.2, 0.18, 0.12, 0.55]);
}

/// Helen: short tousled hair, choppy uneven bangs swept up off the brow,
/// flicked-out ends at the jaw, a cowlick at the crown.
fn hair_helen(p: &mut Pen, l: &Look) {
    let w = l.w;
    let outline = [
        [-w - 18.0, 30.0], [-w - 24.0, -40.0], [-w - 10.0, -100.0], [-50.0, -134.0], [-6.0, -142.0], [12.0, -160.0], [26.0, -140.0], [60.0, -128.0], [w + 12.0, -96.0], [w + 24.0, -36.0], [w + 18.0, 34.0],
        [w + 2.0, 10.0], [w - 4.0, -22.0],
        [58.0, -30.0], [46.0, -44.0], [30.0, -28.0], [14.0, -46.0], [-4.0, -30.0], [-20.0, -48.0], [-38.0, -32.0], [-52.0, -42.0],
        [-w + 4.0, -20.0], [-w + 2.0, 12.0],
    ];
    let strands = [
        ([-44.0, -120.0], [-50.0, -80.0], [-46.0, -44.0]),
        ([-16.0, -128.0], [-18.0, -86.0], [-14.0, -48.0]),
        ([20.0, -130.0], [24.0, -86.0], [22.0, -46.0]),
        ([48.0, -114.0], [56.0, -76.0], [52.0, -34.0]),
        ([-w - 8.0, -60.0], [-w - 14.0, -10.0], [-w - 6.0, 24.0]),
        ([w + 8.0, -60.0], [w + 14.0, -10.0], [w + 6.0, 28.0]),
    ];
    hair_shape(p, l, &outline, &strands, Some([[-50.0, -108.0], [-16.0, -124.0], [22.0, -124.0], [54.0, -106.0]]), 0.2);
}

/// Miria: long straight hair falling past the shoulders, parted to the
/// side; a long sweep of bangs crosses the brow from the part.
fn hair_miria(p: &mut Pen, l: &Look) {
    let w = l.w;
    // Front: side locks down past the jaw; bangs from a part left of centre
    // sweeping right, the short side on the left.
    let outline = [
        [-w - 14.0, 120.0], [-w - 22.0, 20.0], [-w - 16.0, -80.0], [-60.0, -128.0], [0.0, -140.0], [60.0, -128.0], [w + 16.0, -80.0], [w + 22.0, 20.0], [w + 14.0, 120.0],
        [w - 4.0, 126.0], [w - 8.0, 30.0], [w - 12.0, -14.0],
        [56.0, -10.0], [30.0, -16.0], [6.0, -30.0], [-14.0, -48.0], [-22.0, -62.0],
        [-34.0, -40.0], [-50.0, -26.0], [-w + 10.0, -12.0],
        [-w + 8.0, 30.0], [-w + 4.0, 126.0],
    ];
    let strands = [
        ([-22.0, -64.0], [14.0, -44.0], [52.0, -14.0]),
        ([-20.0, -80.0], [24.0, -70.0], [60.0, -40.0]),
        ([-24.0, -70.0], [-40.0, -50.0], [-54.0, -28.0]),
        ([-w - 4.0, -60.0], [-w - 8.0, 30.0], [-w - 4.0, 116.0]),
        ([w + 4.0, -60.0], [w + 8.0, 30.0], [w + 4.0, 116.0]),
        ([-10.0, -130.0], [-18.0, -100.0], [-22.0, -66.0]),
    ];
    hair_shape(p, l, &outline, &strands, Some([[-50.0, -108.0], [-16.0, -126.0], [22.0, -126.0], [54.0, -108.0]]), 0.2);
}

/// Deneve: long straight hair to the chest, a centre part with the hair
/// falling in two curtains that frame the face, no bangs over the brow.
fn hair_deneve(p: &mut Pen, l: &Look) {
    let w = l.w;
    let outline = [
        [-w - 16.0, 170.0], [-w - 24.0, 40.0], [-w - 18.0, -70.0], [-62.0, -126.0], [0.0, -140.0], [62.0, -126.0], [w + 18.0, -70.0], [w + 24.0, 40.0], [w + 16.0, 170.0],
        [w - 2.0, 176.0], [w - 8.0, 60.0], [w - 14.0, -10.0],
        [44.0, -40.0], [20.0, -76.0], [2.0, -112.0], [0.0, -118.0], [-2.0, -112.0], [-20.0, -76.0], [-44.0, -40.0],
        [-w + 14.0, -10.0], [-w + 8.0, 60.0], [-w + 2.0, 176.0],
    ];
    let strands = [
        ([0.0, -118.0], [22.0, -70.0], [46.0, -36.0]),
        ([2.0, -130.0], [36.0, -96.0], [60.0, -50.0]),
        ([0.0, -118.0], [-22.0, -70.0], [-46.0, -36.0]),
        ([-2.0, -130.0], [-36.0, -96.0], [-60.0, -50.0]),
        ([-w - 6.0, -40.0], [-w - 10.0, 60.0], [-w - 6.0, 166.0]),
        ([w + 6.0, -40.0], [w + 10.0, 60.0], [w + 6.0, 166.0]),
    ];
    hair_shape(p, l, &outline, &strands, Some([[-54.0, -104.0], [-24.0, -124.0], [24.0, -124.0], [54.0, -104.0]]), 0.22);
}

fn draw_clare_like(p: &mut Pen, l: &Look, who: Who, m: Mouth) {
    let cloak = match who {
        Who::Miria => Some([0.80, 0.80, 0.78, 1.0]),
        Who::Deneve => Some([0.22, 0.26, 0.24, 1.0]),
        Who::Helen => Some([0.40, 0.33, 0.27, 1.0]),
        _ => None,
    };
    // Back hair by character.
    match who {
        Who::Deneve => {
            let w = l.w;
            back_mass(p, l, &[[0.0, -142.0], [70.0, -130.0], [w + 26.0, -60.0], [w + 36.0, 40.0], [w + 46.0, 150.0], [w + 34.0, 240.0], [w * 0.5, 250.0], [0.0, 220.0]], 1.45);
        }
        Who::Miria => {
            let w = l.w;
            back_mass(p, l, &[[0.0, -142.0], [70.0, -130.0], [w + 26.0, -60.0], [w + 34.0, 40.0], [w + 40.0, 150.0], [w + 30.0, 240.0], [w * 0.5, 250.0], [0.0, 220.0]], 1.5);
        }
        Who::Helen => {
            let w = l.w;
            let back = smooth(&[[-w - 30.0, -40.0], [-w - 44.0, 10.0], [-w - 30.0, 40.0], [-w - 50.0, 70.0], [-w - 18.0, 96.0], [-w * 0.5, 80.0], [0.0, 76.0], [w * 0.5, 84.0], [w + 22.0, 100.0], [w + 50.0, 66.0], [w + 32.0, 36.0], [w + 48.0, 4.0], [w + 30.0, -44.0], [w + 10.0, -110.0], [40.0, -140.0], [22.0, -158.0], [4.0, -142.0], [-40.0, -140.0], [-w - 12.0, -108.0]], true, 5);
            p.fill(&back, l.hair_shade);
            p.hatch(&back, [0.15, 0.13, 0.08, 0.7], 1.25, 5.0, 1.5);
            p.outline(&back, 3.0);
        }
        _ => {
            let w = l.w;
            back_mass(p, l, &[[0.0, -140.0], [66.0, -128.0], [w + 24.0, -64.0], [w + 28.0, 4.0], [w + 24.0, 62.0], [w + 6.0, 76.0], [w * 0.45, 60.0], [0.0, 50.0]], 1.25);
        }
    }
    suit(p, cloak, if who == Who::Miria { 1 } else { 2 });
    neck(p, l, 25.0);
    let face = face_poly(l);
    p.fill(&face, l.skin);
    cheek_shadow(p, l, 24.0);
    p.outline(&face, 3.2);
    let mood = if m != Mouth::Closed { 1.0 } else { 0.0 };
    for sgn in [-1.0, 1.0] {
        eye(p, l, sgn, mood, l.iris, false);
    }
    nose(p, l);
    mouth(p, l, m);
    markings(p, l, who);
    // Front hair by character.
    match who {
        Who::Miria => hair_miria(p, l),
        Who::Helen => hair_helen(p, l),
        Who::Deneve => hair_deneve(p, l),
        _ => hair_clare(p, l),
    }
}

fn draw_raki(p: &mut Pen, l: &Look, m: Mouth) {
    let hood = [0.30, 0.22, 0.15, 1.0];
    let back = mirrored(&[[0.0, -150.0], [84.0, -136.0], [l.w + 48.0, -60.0], [l.w + 60.0, 40.0], [l.w + 50.0, 120.0], [0.0, 130.0]], 6);
    p.fill(&back, [0.17, 0.12, 0.08, 1.0]);
    p.hatch(&back, HATCH, 1.3, 5.0, 1.8);
    p.outline(&back, 3.4);
    // Patched travelling cloak and a knotted scarf.
    let cloak = mirrored(&[[0.0, 112.0], [34.0, 116.0], [90.0, 134.0], [150.0, 160.0], [176.0, 230.0], [180.0, 520.0], [0.0, 520.0]], 6);
    p.fill(&cloak, hood);
    p.hatch(&cloak, HATCH, 1.1, 6.0, 1.9);
    p.outline(&cloak, 3.4);
    p.fill(&[[-70.0, 170.0], [-30.0, 168.0], [-34.0, 214.0], [-74.0, 210.0]], [0.40, 0.31, 0.20, 1.0]);
    p.outline(&[[-70.0, 170.0], [-30.0, 168.0], [-34.0, 214.0], [-74.0, 210.0]], 2.0);
    let scarf = mirrored(&[[0.0, 104.0], [34.0, 108.0], [50.0, 128.0], [40.0, 152.0], [0.0, 160.0]], 6);
    p.fill(&scarf, [0.52, 0.46, 0.38, 1.0]);
    p.hatch(&scarf, HATCH, 0.4, 6.0, 1.4);
    p.outline(&scarf, 3.0);
    neck(p, l, 24.0);
    p.fill(&scarf, [0.52, 0.46, 0.38, 1.0]);
    p.hatch(&scarf, HATCH, 0.4, 6.0, 1.4);
    p.outline(&scarf, 3.0);
    let face = face_poly(l);
    p.fill(&face, l.skin);
    cheek_shadow(p, l, 22.0);
    p.outline(&face, 3.2);
    // Soot on the cheek.
    p.tone(&ellipse([-30.0, 46.0], 16.0, 9.0, 0.3), INK, 3.0, move |_, _| 0.8);
    for sgn in [-1.0, 1.0] {
        eye(p, l, sgn, if m != Mouth::Closed { 1.0 } else { 0.0 }, l.iris, false);
    }
    nose(p, l);
    mouth(p, l, m);
    // Messy dark hair: wide spiky fringe.
    let tips = [[78.0, 20.0], [62.0, -14.0], [44.0, -34.0], [24.0, -18.0], [8.0, -40.0], [-12.0, -20.0], [-30.0, -38.0], [-50.0, -16.0], [-66.0, -30.0], [-80.0, 22.0]];
    fringe(p, l, &tips, 20.0, -6.0, 12.0);
    for i in 0..5 {
        let x = -40.0 + 22.0 * i as f32;
        p.stroke(&[[x, -126.0], [x + 6.0, -100.0], [x + 2.0, -80.0]], 0.4, 2.0, 0.3, [0.45, 0.45, 0.5, 0.7]);
    }
}

fn draw_ophelia(p: &mut Pen, l: &Look, m: Mouth) {
    // Long wave of black hair behind.
    let back = mirrored(&[[0.0, -142.0], [74.0, -130.0], [l.w + 30.0, -60.0], [l.w + 46.0, 40.0], [l.w + 60.0, 150.0], [l.w + 40.0, 250.0], [l.w * 0.3, 300.0], [0.0, 250.0]], 6);
    p.fill(&back, l.hair);
    p.hatch(&back, [0.5, 0.5, 0.6, 0.25], 1.5, 8.0, 1.6);
    p.outline(&back, 3.2);
    for sgn in [-1.0f32, 1.0] {
        p.stroke(&smooth(&[[sgn * (l.w + 20.0), 30.0], [sgn * (l.w + 36.0), 110.0], [sgn * (l.w + 20.0), 190.0]], false, 6), 0.5, 3.0, 0.5, [0.7, 0.72, 0.85, 0.7]);
    }
    suit(p, None, 1);
    neck(p, l, 24.0);
    let face = face_poly(l);
    p.fill(&face, l.skin);
    cheek_shadow(p, l, 24.0);
    p.outline(&face, 3.2);
    // Awakened veins creeping up the cheek.
    for (a, b, c) in [([40.0, 60.0], [48.0, 30.0], [38.0, 0.0]), ([30.0, 70.0], [40.0, 50.0], [52.0, 38.0]), ([-44.0, 56.0], [-50.0, 26.0], [-42.0, -2.0])] {
        p.stroke(&smooth(&[a, b, c], false, 6), 0.4, 1.8, 0.3, [0.30, 0.05, 0.12, 0.85]);
    }
    for sgn in [-1.0, 1.0] {
        eye(p, l, sgn, if m != Mouth::Closed { 1.0 } else { 0.0 }, l.iris, true);
    }
    nose(p, l);
    mouth(p, l, m);
    // Dark lips.
    p.stroke(&smooth(&[[-l.mouth_w, l.mouth_y - 1.0], [0.0, l.mouth_y + 2.0], [l.mouth_w, l.mouth_y - 1.0]], false, 6), 1.0, 4.0, 1.0, l.lip);
    // Side-swept fringe over one eye.
    let tips = [[80.0, 40.0], [60.0, 0.0], [40.0, -22.0], [14.0, -14.0], [-14.0, 0.0], [-36.0, 24.0], [-56.0, 60.0], [-80.0, 80.0]];
    fringe(p, l, &tips, 24.0, 0.0, 16.0);
}

fn draw_elder(p: &mut Pen, l: &Look, m: Mouth) {
    // Rough wool coat and a tied cord.
    let coat = mirrored(&[[0.0, 112.0], [34.0, 116.0], [100.0, 134.0], [156.0, 164.0], [178.0, 240.0], [180.0, 520.0], [0.0, 520.0]], 6);
    p.fill(&coat, [0.24, 0.20, 0.15, 1.0]);
    p.hatch(&coat, HATCH, 1.0, 6.0, 1.9);
    p.hatch(&coat, [0.9, 0.85, 0.7, 0.10], -0.6, 12.0, 1.4);
    p.outline(&coat, 3.4);
    p.stroke(&[[-34.0, 130.0], [-20.0, 220.0], [-26.0, 300.0]], 1.0, 3.0, 2.0, [0.55, 0.4, 0.22, 1.0]);
    neck(p, l, 24.0);
    let face = face_poly(l);
    p.fill(&face, l.skin);
    cheek_shadow(p, l, 28.0);
    p.outline(&face, 3.2);
    // Bald dome with a fringe of white hair over the ears.
    for sgn in [-1.0f32, 1.0] {
        let tuft = smooth(&[[sgn * (l.w - 2.0), -40.0], [sgn * (l.w + 10.0), -30.0], [sgn * (l.w + 16.0), -4.0], [sgn * (l.w + 8.0), 22.0], [sgn * (l.w - 4.0), 6.0]], true, 5);
        p.fill(&tuft, l.hair);
        p.hatch(&tuft, HATCH, 1.2, 5.0, 1.4);
        p.outline(&tuft, 2.6);
    }
    let dome = smooth(&[[-l.w + 4.0, -50.0], [-50.0, -86.0], [0.0, -96.0], [50.0, -86.0], [l.w - 4.0, -50.0]], false, 6);
    p.stroke(&dome, 1.0, 3.5, 1.0, INK);
    p.fill(&smooth(&[[-40.0, -86.0], [-10.0, -94.0], [10.0, -92.0], [30.0, -84.0], [0.0, -78.0]], true, 4), [1.0, 0.97, 0.9, 0.5]);
    // Forehead wrinkles, crow's feet, sunken eyes.
    for (i, y) in [-62.0f32, -50.0, -38.0].iter().enumerate() {
        let k = 36.0 - 6.0 * i as f32;
        p.stroke(&smooth(&[[-k, *y], [0.0, *y - 4.0], [k, *y]], false, 6), 0.3, 1.8, 0.3, [0.2, 0.12, 0.08, 0.8]);
    }
    for sgn in [-1.0f32, 1.0] {
        eye(p, l, sgn, if m != Mouth::Closed { 1.0 } else { 0.0 }, l.iris, false);
        p.stroke(&[[sgn * (l.eye_x + 18.0), l.eye_y + 6.0], [sgn * (l.eye_x + 30.0), l.eye_y + 12.0]], 0.3, 1.6, 0.3, INK);
        p.stroke(&[[sgn * (l.eye_x + 18.0), l.eye_y + 14.0], [sgn * (l.eye_x + 28.0), l.eye_y + 24.0]], 0.3, 1.6, 0.3, INK);
        let bush = [[sgn * 4.0, l.eye_y - 30.0], [sgn * (l.eye_x + 10.0), l.eye_y - 36.0], [sgn * (l.eye_x + 26.0), l.eye_y - 22.0], [sgn * (l.eye_x + 12.0), l.eye_y - 26.0]];
        p.fill(&bush, l.hair);
        p.outline(&bush, 2.2);
    }
    nose(p, l);
    // Long white beard over the jaw and the mouth.
    let beard = smooth(&[[-l.w + 6.0, 20.0], [-34.0, 48.0], [-14.0, 52.0], [0.0, 48.0], [14.0, 52.0], [34.0, 48.0], [l.w - 6.0, 20.0], [l.w - 2.0, 80.0], [30.0, 136.0], [0.0, 168.0], [-30.0, 136.0], [-l.w + 2.0, 80.0]], true, 6);
    p.fill(&beard, l.hair);
    p.hatch(&beard, HATCH, 1.45, 5.5, 1.3);
    p.outline(&beard, 3.2);
    let (mw, mh) = match m {
        Mouth::Closed => (6.0, 2.5),
        Mouth::Half => (8.0, 5.0),
        Mouth::Open => (10.0, 8.0),
    };
    p.fill(&ellipse([0.0, 62.0], mw, mh, 0.0), [0.12, 0.03, 0.03, 1.0]);
    let stache = smooth(&[[-34.0, 52.0], [-14.0, 40.0], [0.0, 46.0], [14.0, 40.0], [34.0, 52.0], [14.0, 58.0], [0.0, 52.0], [-14.0, 58.0]], true, 5);
    p.fill(&stache, l.hair);
    p.outline(&stache, 2.4);
}

/// Yoma: gaunt flesh-eater, pointed ears, wild hair, a mouth full of teeth.
fn draw_yoma(p: &mut Pen, who: Who) {
    let long = who == Who::LongYoma;
    let mut l = Look {
        skin: [0.62, 0.56, 0.50, 1.0],
        hair: [0.17, 0.13, 0.11, 1.0],
        hair_shade: [0.06, 0.04, 0.04, 1.0],
        iris: [0.98, 0.80, 0.16, 1.0],
        lip: [0.30, 0.04, 0.05, 1.0],
        w: 60.0,
        jaw: 0.92,
        chin: 102.0,
        eye_x: 29.0,
        eye_y: 4.0,
        eye_w: 28.0,
        eye_h: 11.0,
        lift: -3.0,
        brow: 20.0,
        angry: 13.0,
        mouth_w: 30.0,
        mouth_y: 66.0,
        smile: 0.0, lid: 0.0, cheek: 1.0, chin_w: 1.0, brow_w: 1.0, mouth: MouthKind::Plain, mouth_dx: 0.0,
    };
    if long {
        l = Look { w: 46.0, jaw: 0.6, chin: 150.0, eye_x: 22.0, eye_y: 14.0, eye_w: 22.0, eye_h: 9.0, mouth_w: 16.0, mouth_y: 112.0, angry: 10.0, ..l };
    }
    // Wild hair: a ring of spikes behind the head.
    let n = 26;
    let mut spikes: Vec<P> = Vec::new();
    for i in 0..n {
        let a = std::f32::consts::PI * (0.88 + 1.24 * i as f32 / (n - 1) as f32);
        let r = if i % 2 == 0 { 118.0 + 46.0 * hash(i as u32 + 40) } else { 86.0 };
        let y0 = if long { -20.0 } else { -24.0 };
        spikes.push([a.cos() * r * 1.05, y0 + a.sin() * r * 1.1]);
    }
    spikes.insert(0, [-l.w * 0.8, 96.0]);
    spikes.push([l.w * 0.8, 96.0]);
    p.fill(&spikes, l.hair);
    p.hatch(&spikes, [0.55, 0.5, 0.45, 0.28], 1.2, 7.0, 1.2);
    p.outline(&spikes, 3.2);
    // Hunched, bony shoulders (lower for the long one).
    let dy = if long { 78.0 } else { 0.0 };
    let body = mirrored(&[[0.0, 122.0 + dy], [34.0, 126.0 + dy], [90.0, 146.0 + dy], [150.0, 178.0 + dy], [176.0, 260.0 + dy], [180.0, 540.0], [0.0, 540.0]], 6);
    p.fill(&body, l.skin);
    p.hatch(&body, HATCH, 1.0, 5.0, 2.0);
    p.outline(&body, 3.6);
    for sgn in [-1.0f32, 1.0] {
        p.stroke(&smooth(&[[sgn * 20.0, 134.0 + dy], [sgn * 62.0, 146.0 + dy], [sgn * 104.0, 168.0 + dy]], false, 6), 0.8, 3.2, 0.8, INK);
        p.stroke(&smooth(&[[sgn * 10.0, 160.0 + dy], [sgn * 70.0, 186.0 + dy], [sgn * 120.0, 214.0 + dy]], false, 6), 0.8, 2.6, 0.8, INK);
    }
    // Neck with tendons.
    let nk = if long { 26.0 } else { 28.0 };
    neck(p, &l, nk);
    for x in [-9.0f32, 9.0] {
        p.stroke(&[[x, l.chin - 6.0], [x * 1.2, 126.0 + dy]], 0.5, 2.2, 1.0, INK);
    }
    // Pointed ears.
    for sgn in [-1.0f32, 1.0] {
        let ear = [[sgn * (l.w - 6.0), -30.0], [sgn * (l.w + 52.0), -70.0], [sgn * (l.w + 12.0), 10.0]];
        p.fill(&ear, l.skin);
        p.hatch(&ear, HATCH, 0.9, 5.0, 1.6);
        p.outline(&ear, 3.0);
    }
    let face = face_poly(&l);
    p.fill(&face, l.skin);
    cheek_shadow(p, &l, 40.0);
    // Left cheek hollow, hatched both ways.
    let hollow = smooth(&[[-l.w + 8.0, 0.0], [-24.0, 20.0], [-26.0, 50.0], [-l.w * 0.5, 62.0]], true, 6);
    p.hatch(&hollow, HATCH, -0.9, 4.5, 1.4);
    p.outline(&face, 3.6);
    for sgn in [-1.0, 1.0] {
        // Glowing eye: a halo under the ink lid.
        p.fill(&ellipse([sgn * l.eye_x, l.eye_y], 26.0, 18.0, 0.0), [0.95, 0.75, 0.12, 0.18]);
        eye(p, &l, sgn, 0.0, l.iris, true);
    }
    // Heavy brow ridge.
    p.stroke(&smooth(&[[-l.eye_x - 20.0, l.eye_y - 20.0], [0.0, l.eye_y - 8.0], [l.eye_x + 20.0, l.eye_y - 20.0]], false, 6), 2.0, 5.0, 2.0, INK);
    // Flat nose slits.
    p.stroke(&[[-7.0, l.eye_y + 30.0], [-4.0, l.eye_y + 38.0]], 0.5, 2.4, 0.5, INK);
    p.stroke(&[[7.0, l.eye_y + 30.0], [4.0, l.eye_y + 38.0]], 0.5, 2.4, 0.5, INK);
    // The maw: black gape, a row of fangs above and below, blood on the chin.
    let (mw, my) = (l.mouth_w, l.mouth_y);
    let gape = smooth(&[[-mw, my - 4.0], [-mw * 0.5, my - 10.0], [mw * 0.5, my - 10.0], [mw, my - 4.0], [mw * 0.8, my + 14.0], [0.0, my + 22.0], [-mw * 0.8, my + 14.0]], true, 8);
    p.fill(&gape, [0.10, 0.01, 0.02, 1.0]);
    let count = if long { 5 } else { 7 };
    for i in 0..count {
        let t = (i as f32 + 0.5) / count as f32 * 2.0 - 1.0;
        let x = t * mw * 0.82;
        let len = (if long { 20.0 } else { 12.0 }) * (1.0 + 0.35 * hash(i as u32 + 9));
        p.fill(&[[x - 3.4, my - 9.0], [x + 3.4, my - 9.0], [x, my - 9.0 + len]], BONE);
        p.outline(&[[x - 3.4, my - 9.0], [x + 3.4, my - 9.0], [x, my - 9.0 + len]], 1.0);
        if i % 2 == 0 {
            let up = 8.0 + 6.0 * hash(i as u32 + 21);
            p.fill(&[[x - 3.0, my + 19.0 - 1.0], [x + 3.0, my + 19.0 - 1.0], [x, my + 19.0 - up]], BONE);
        }
    }
    p.outline(&gape, 2.4);
    p.stroke(&smooth(&[[mw * 0.6, my + 14.0], [mw * 0.7, my + 40.0], [mw * 0.6, my + 62.0]], false, 5), 1.0, 3.4, 0.6, BLOOD);
    // Scruffy fringe falling over the brow.
    let tips = [[70.0, -6.0], [50.0, -30.0], [28.0, -44.0], [6.0, -34.0], [-16.0, -48.0], [-38.0, -34.0], [-58.0, -22.0], [-72.0, 0.0]];
    fringe_dark(p, &l, &tips);
}

fn fringe_dark(p: &mut Pen, l: &Look, tips: &[P]) {
    let w = l.w;
    let mut outer = smooth(&[[w + 10.0, -10.0], [w + 12.0, -64.0], [70.0, -116.0], [0.0, -132.0], [-70.0, -116.0], [-w - 12.0, -64.0], [-w - 10.0, -10.0]], false, 8);
    let mut z = zigzag(tips, 20.0);
    z.reverse();
    outer.extend(z);
    p.fill(&outer, l.hair);
    p.hatch(&outer, [0.6, 0.55, 0.5, 0.25], 1.2, 6.0, 1.2);
    p.outline(&outer, 3.2);
}

/// Awakened worm: a bone-white dome over a ringed maw, a row of cold eyes.
fn draw_worm(p: &mut Pen) {
    let bone = [0.80, 0.77, 0.68, 1.0];
    // Ribbed neck below.
    let neck = mirrored(&[[0.0, 70.0], [60.0, 76.0], [80.0, 150.0], [100.0, 300.0], [0.0, 400.0]], 6);
    p.fill(&neck, [0.62, 0.58, 0.50, 1.0]);
    p.hatch(&neck, HATCH, 1.0, 6.0, 2.0);
    for i in 0..7 {
        let y = 120.0 + 38.0 * i as f32;
        let k = 78.0 + 8.0 * i as f32;
        p.stroke(&smooth(&[[-k, y], [0.0, y + 14.0], [k, y]], false, 8), 1.0, 4.0, 1.0, INK);
    }
    p.outline(&neck, 3.6);
    // Skull dome.
    let dome = mirrored(&[[0.0, -116.0], [70.0, -104.0], [112.0, -40.0], [116.0, 30.0], [92.0, 92.0], [48.0, 126.0], [0.0, 134.0]], 8);
    p.fill_with(&dome, move |x, y| {
        let t = ((x + 90.0) / 180.0).clamp(0.0, 1.0);
        let k = 1.0 - 0.38 * t - 0.1 * ((y + 100.0) / 240.0).clamp(0.0, 1.0);
        [bone[0] * k, bone[1] * k, bone[2] * k, 1.0]
    });
    let shade = smooth(&[[60.0, -90.0], [106.0, -30.0], [108.0, 40.0], [84.0, 92.0], [44.0, 120.0], [30.0, 60.0], [50.0, -10.0]], true, 6);
    p.hatch(&shade, HATCH, 1.0, 5.0, 1.8);
    // Plate seams and horn ridges.
    for (a, b, c) in [([0.0, -114.0], [-8.0, -60.0], [0.0, -20.0]), ([-60.0, -96.0], [-76.0, -50.0], [-86.0, -4.0]), ([60.0, -96.0], [76.0, -50.0], [86.0, -4.0])] {
        p.stroke(&smooth(&[a, b, c], false, 6), 0.8, 3.0, 0.8, INK);
    }
    p.outline(&dome, 3.8);
    // Small cold eyes in a row.
    for (x, y, r) in [(-70.0f32, -28.0f32, 9.0f32), (-40.0, -44.0, 7.0), (40.0, -44.0, 7.0), (70.0, -28.0, 9.0)] {
        p.fill(&ellipse([x, y], r + 5.0, r + 3.0, 0.0), [0.1, 0.02, 0.03, 1.0]);
        p.fill(&ellipse([x, y], r, r * 0.8, 0.0), [0.98, 0.78, 0.2, 1.0]);
        p.fill(&ellipse([x, y], r * 0.2, r * 0.7, 0.0), [0.02, 0.02, 0.03, 1.0]);
        p.outline(&ellipse([x, y], r + 5.0, r + 3.0, 0.0), 1.8);
    }
    // The ringed maw.
    let c = [0.0, 52.0];
    p.fill(&ellipse(c, 62.0, 52.0, 0.0), [0.12, 0.01, 0.02, 1.0]);
    for (ring, (rx, ry, n)) in [(62.0f32, 52.0f32, 18u32), (44.0, 36.0, 14), (26.0, 20.0, 10)].into_iter().enumerate() {
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU + 0.2 * ring as f32;
            let (ca, sa) = (a.cos(), a.sin());
            let (bx, by) = (c[0] + ca * rx, c[1] + sa * ry);
            let (tx, ty) = (c[0] + ca * rx * 0.62, c[1] + sa * ry * 0.62);
            let (px, py) = (-sa * 3.6, ca * 3.6);
            p.fill(&[[bx + px, by + py], [bx - px, by - py], [tx, ty]], BONE);
        }
    }
    p.fill(&ellipse(c, 10.0, 8.0, 0.0), BLOOD);
    p.outline(&ellipse(c, 62.0, 52.0, 0.0), 3.4);
}

fn draw_who(p: &mut Pen, who: Who, m: Mouth) {
    match who {
        Who::Clare | Who::Miria | Who::Helen | Who::Deneve => draw_clare_like(p, &look(who), who, m),
        Who::Raki => draw_raki(p, &look(who), m),
        Who::Ophelia => draw_ophelia(p, &look(who), m),
        Who::Elder => draw_elder(p, &look(who), m),
        Who::Yoma | Who::LongYoma => draw_yoma(p, who),
        Who::Worm => draw_worm(p),
    }
}

fn rect(w: f32, h: f32, inset: f32) -> Vec<P> {
    vec![[inset, inset], [w - inset, inset], [w - inset, h - inset], [inset, h - inset]]
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 1.0]
}

/// Manga speed lines radiating from c, thin light wedges.
fn rays(cv: &mut Surf, c: P, r0: f32, reach: f32, count: u32, col: Rgba, seed: u32) {
    for i in 0..count {
        let a = (i as f32 + hash(seed + i) * 0.8) / count as f32 * std::f32::consts::TAU;
        let wd = 0.006 + 0.014 * hash(seed + i * 7 + 1);
        let r = r0 * (1.0 + 0.5 * hash(seed + i * 13 + 2));
        let pt = |ang: f32, rad: f32| [c[0] + ang.cos() * rad, c[1] + ang.sin() * rad];
        cv.fill(&[pt(a, r), pt(a - wd, reach), pt(a + wd, reach)], col);
    }
}

/// HUD bust: dark ink ground with a pale halo behind the head (so silver
/// hair reads), speed lines, the bust, then a double paper/ink frame with a
/// cut corner. Enemies sit on dried blood instead of steel.
pub fn hud_bust(who: Who, px_w: u32) -> Canvas {
    hud_bust_band(who, px_w, Band::full(hud_rows(px_w)))
}

pub fn hud_rows(px_w: u32) -> u32 {
    (px_w as f32 * HUD_H / HUD_W) as u32
}

pub fn scene_rows(px_w: u32) -> u32 {
    (px_w as f32 * SCENE_H / SCENE_W) as u32
}

/// One band of a HUD bust (see Band).
pub fn hud_bust_band(who: Who, px_w: u32, band: Band) -> Canvas {
    let mut cv = Surf::new(px_w, HUD_W, band);
    let enemy = who.enemy();
    let (inner, outer) = if enemy { ([0.40, 0.08, 0.07, 1.0], [0.07, 0.01, 0.02, 1.0]) } else { ([0.36, 0.38, 0.44, 1.0], [0.05, 0.05, 0.07, 1.0]) };
    let bg = rect(HUD_W, HUD_H, 0.0);
    let dist = |x: f32, y: f32| (((x - 240.0) / 300.0).powi(2) + ((y - 170.0) / 250.0).powi(2)).sqrt().min(1.0);
    cv.fill_with(&bg, move |x, y| mix(inner, outer, dist(x, y).powf(0.8)));
    rays(&mut cv, [240.0, 170.0], 150.0, 520.0, 46, if enemy { [0.95, 0.55, 0.45, 0.20] } else { [0.88, 0.9, 0.96, 0.16] }, who as u32 * 31 + 5);
    cv.tone(&bg, INK, 3.6, move |x, y| ((dist(x, y) - 0.5) / 0.5).clamp(0.0, 1.0) * 0.85);
    let (o, s) = match who {
        Who::LongYoma => ([240.0, 168.0], 0.98),
        Who::Yoma => ([240.0, 190.0], 1.16),
        Who::Worm => ([240.0, 176.0], 1.0),
        _ => ([240.0, 176.0], 1.2),
    };
    draw_who(&mut Pen { cv: &mut cv, o, s }, who, Mouth::Closed);
    // Paper/ink frame.
    cv.ring(&rect(HUD_W, HUD_H, 8.0), 16.0, INK);
    cv.ring(&rect(HUD_W, HUD_H, 21.0), 3.4, [BONE[0], BONE[1], BONE[2], 0.85]);
    cv.fill(&[[HUD_W - 64.0, 0.0], [HUD_W, 0.0], [HUD_W, 56.0]], INK);
    cv.stroke(&[[HUD_W - 62.0, 22.0], [HUD_W - 22.0, 62.0]], 3.4, 3.4, 3.4, [BONE[0], BONE[1], BONE[2], 0.85]);
    cv.cv
}

/// Story bust: a slanted ink panel the head and hair break out of the top of.
/// Transparent outside the panel, so it stands on the scene art.
pub fn scene_bust(who: Who, talk: bool, px_w: u32) -> Canvas {
    scene_bust_mouth(who, if talk { Mouth::Open } else { Mouth::Closed }, px_w)
}

/// Story bust with one pre-baked mouth frame.
pub fn scene_bust_mouth(who: Who, m: Mouth, px_w: u32) -> Canvas {
    scene_bust_band(who, m, px_w, Band::full(scene_rows(px_w)))
}

/// One band of a story bust (see Band).
pub fn scene_bust_band(who: Who, m: Mouth, px_w: u32, band: Band) -> Canvas {
    let mut cv = Surf::new(px_w, SCENE_W, band);
    let panel = vec![[44.0, 124.0], [390.0, 100.0], [380.0, SCENE_H], [10.0, SCENE_H]];
    cv.fill_with(&panel, move |x, y| {
        let d = (((x - 200.0) / 220.0).powi(2) + ((y - 260.0) / 260.0).powi(2)).sqrt().min(1.0);
        mix([0.30, 0.31, 0.36, 1.0], [0.05, 0.05, 0.07, 1.0], d.powf(0.9))
    });
    rays(&mut cv, [200.0, 240.0], 130.0, 460.0, 40, [0.88, 0.9, 0.96, 0.15], who as u32 * 17 + 3);
    cv.tone(&panel, INK, 3.2, move |x, y| {
        let d = (((x - 200.0) / 220.0).powi(2) + ((y - 260.0) / 260.0).powi(2)).sqrt();
        ((d - 0.6) / 0.5).clamp(0.0, 1.0) * 0.8
    });
    cv.ring(&panel, 7.0, INK);
    cv.ring(&[[52.0, 134.0], [382.0, 112.0], [372.0, SCENE_H - 8.0], [22.0, SCENE_H - 8.0]], 2.4, [BONE[0], BONE[1], BONE[2], 0.8]);
    draw_who(&mut Pen { cv: &mut cv, o: [200.0, 232.0], s: 1.28 }, who, m);
    cv.cv
}

/// Pixel widths of the baked busts.
pub const HUD_PX: u32 = 240;
pub const SCENE_PX: u32 = 360;

/// One baked texture: (key, width, height, RGBA8).
pub type Baked = (&'static str, u32, u32, Vec<u8>);

#[derive(Clone, Copy)]
struct Job {
    key: &'static str,
    who: Who,
    /// None = HUD bust; Some(mouth) = story bust frame.
    scene: Option<Mouth>,
}

/// HUD busts first (combat opens with them), story busts after.
fn jobs() -> Vec<Job> {
    let mut v = Vec::new();
    for who in ALL {
        if let Some(key) = who.hud_key() {
            v.push(Job { key, who, scene: None });
        }
    }
    for who in ALL {
        for m in Mouth::ALL {
            if let Some(key) = who.scene_mouth_key(m) {
                v.push(Job { key, who, scene: Some(m) });
            }
        }
    }
    v
}

fn bake_job(j: &Job, hud_px: u32, scene_px: u32) -> Baked {
    let cv = match j.scene {
        None => hud_bust(j.who, hud_px),
        Some(m) => scene_bust_mouth(j.who, m, scene_px),
    };
    let px = cv.rgba8();
    (j.key, cv.w, cv.h, px)
}

/// Every portrait on the calling thread at the given sizes (tests, tools).
pub fn bake_all(hud_px: u32, scene_px: u32) -> Vec<Baked> {
    jobs().iter().map(|j| bake_job(j, hud_px, scene_px)).collect()
}

/// Number of textures a full bake yields.
pub fn bake_count() -> usize {
    jobs().len()
}

#[cfg(target_arch = "wasm32")]
fn bake_band(j: &Job, hud_px: u32, scene_px: u32, band: Band) -> Canvas {
    match j.scene {
        None => hud_bust_band(j.who, hud_px, band),
        Some(m) => scene_bust_band(j.who, m, scene_px, band),
    }
}

#[cfg(target_arch = "wasm32")]
fn job_size(j: &Job, hud_px: u32, scene_px: u32) -> (u32, u32) {
    match j.scene {
        None => (hud_px, hud_rows(hud_px)),
        Some(_) => (scene_px, scene_rows(scene_px)),
    }
}

/// Off-the-startup-path bake. Native: a background thread sends each texture
/// as it finishes. Wasm has no threads, so after a short warm-up it paints
/// one band of WASM_BAND_ROWS rows per poll and hands a texture out once its
/// last band is done, keeping each frame's share small.
pub struct Bake {
    #[cfg(not(target_arch = "wasm32"))]
    rx: std::sync::mpsc::Receiver<Baked>,
    #[cfg(target_arch = "wasm32")]
    next: usize,
    #[cfg(target_arch = "wasm32")]
    warmup: u32,
    #[cfg(target_arch = "wasm32")]
    jobs: Vec<Job>,
    #[cfg(target_arch = "wasm32")]
    band_y: u32,
    #[cfg(target_arch = "wasm32")]
    partial: Vec<u8>,
    done: bool,
}

/// Frames the wasm build waits before it starts baking.
#[cfg(target_arch = "wasm32")]
const WASM_WARMUP: u32 = 180;
/// Rows of a bust the wasm build paints per poll.
#[cfg(target_arch = "wasm32")]
const WASM_BAND_ROWS: u32 = 48;

impl Bake {
    /// Start baking; returns immediately.
    pub fn start() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            // No thread (spawn failure) just keeps the old portraits.
            let _ = std::thread::Builder::new().name("portrait-bake".into()).spawn(move || {
                for j in jobs() {
                    if tx.send(bake_job(&j, HUD_PX, SCENE_PX)).is_err() {
                        break;
                    }
                }
            });
            Self { rx, done: false }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self { next: 0, warmup: WASM_WARMUP, jobs: jobs(), band_y: 0, partial: Vec::new(), done: false }
        }
    }

    /// Textures that finished since the last poll.
    pub fn poll(&mut self) -> Vec<Baked> {
        let mut out = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        loop {
            match self.rx.try_recv() {
                Ok(b) => out.push(b),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.done = true;
                    break;
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if self.warmup > 0 {
                self.warmup -= 1;
            } else if self.next < self.jobs.len() {
                let j = self.jobs[self.next];
                let (w, h) = job_size(&j, HUD_PX, SCENE_PX);
                let rows = WASM_BAND_ROWS.min(h - self.band_y);
                let band = bake_band(&j, HUD_PX, SCENE_PX, Band { y0: self.band_y, rows, full_h: h });
                self.partial.extend(band.rgba8());
                self.band_y += rows;
                if self.band_y >= h {
                    out.push((j.key, w, h, std::mem::take(&mut self.partial)));
                    self.next += 1;
                    self.band_y = 0;
                }
            }
            self.done = self.next >= self.jobs.len();
        }
        out
    }

    pub fn done(&self) -> bool {
        self.done
    }

    /// A bake that only delivers what the test sends.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn held() -> (Self, std::sync::mpsc::Sender<Baked>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (Self { rx, done: false }, tx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ENEMIES, WARRIORS};
    use crate::dialog::{SceneId, SceneState};

    #[test]
    fn every_unit_template_has_its_own_inked_portrait_key() {
        let keys: Vec<&str> = ALL.iter().filter_map(|w| w.hud_key()).collect();
        let mut seen = std::collections::HashSet::new();
        for k in &keys {
            assert!(seen.insert(*k), "duplicate key {k}");
        }
        for u in WARRIORS.iter().chain(ENEMIES.iter()) {
            assert!(keys.contains(&u.portrait), "{} portrait {} has no inked bust", u.id, u.portrait);
        }
        // The two yoma types no longer share a portrait.
        let yoma = ENEMIES.iter().find(|u| u.id == "yoma").unwrap();
        let long = ENEMIES.iter().find(|u| u.id == "yoma_stretch").unwrap();
        assert_ne!(yoma.portrait, long.portrait);
    }

    #[test]
    fn every_speaker_in_the_story_scenes_is_cast_or_narration() {
        for id in [SceneId::RakiJoin, SceneId::RecruitPaburo, SceneId::RecruitPieta, SceneId::OpheliaIntro, SceneId::TownDoga, SceneId::TownDogaLate] {
            let s = SceneState::new(id);
            for l in s.lines() {
                if l.speaker != "ASH" {
                    let who = Who::from_speaker(l.speaker).unwrap_or_else(|| panic!("{:?}: no portrait for {}", id, l.speaker));
                    assert!(who.scene_key(false).is_some() && who.scene_key(true).is_some());
                }
            }
        }
        let cast = cast(SceneState::new(SceneId::OpheliaIntro).lines());
        assert_eq!(cast, vec![Who::Ophelia, Who::Clare]);
        assert!(cast_of_narration().is_empty());
    }

    fn cast_of_narration() -> Vec<Who> {
        cast(SceneState::new(SceneId::TownDogaLate).lines())
    }

    #[test]
    fn hud_busts_are_framed_opaque_and_distinct() {
        let mut sums = Vec::new();
        for who in ALL {
            let cv = hud_bust(who, 96);
            assert_eq!((cv.w, cv.h), (96, 80));
            assert!(cv.alpha(cv.w / 2, cv.h / 2) > 0.99, "{who:?} centre is opaque");
            assert!(cv.alpha(2, cv.h / 2) > 0.9, "{who:?} has an ink frame");
            let px = cv.rgba8();
            sums.push(px.iter().enumerate().fold(0u64, |a, (i, b)| a.wrapping_mul(31).wrapping_add(*b as u64 ^ i as u64)));
        }
        let mut u = sums.clone();
        u.sort_unstable();
        u.dedup();
        assert_eq!(u.len(), sums.len(), "every portrait differs");
    }

    #[test]
    fn story_busts_break_out_of_their_panel_and_speaking_changes_the_mouth() {
        for who in ALL.into_iter().filter(|w| w.scene_key(false).is_some()) {
            let idle = scene_bust(who, false, 120);
            let talk = scene_bust(who, true, 120);
            assert_eq!((idle.w, idle.h), (120, 150));
            assert!(idle.alpha(2, 2) < 0.01, "{who:?} corner is clear");
            assert!(idle.alpha(60, 140) > 0.99, "{who:?} body is opaque");
            // Hair stands above the panel's top edge (the bald elder stays inside).
            if who != Who::Elder {
                assert!(idle.alpha(60, 20) > 0.5, "{who:?} hair breaks out of the panel");
            }
            assert_ne!(idle.rgba8(), talk.rgba8(), "{who:?} speaking differs");
        }
    }

    #[test]
    fn baked_set_covers_hud_then_story_with_sized_buffers() {
        let all = bake_all(48, 60);
        assert_eq!(all.len(), bake_count());
        assert_eq!(bake_count(), 9 + 21);
        for (i, (key, w, h, px)) in all.iter().enumerate() {
            assert_eq!(px.len() as u32, w * h * 4, "{key}");
            assert_eq!(key.starts_with("portrait/scene/"), i >= 9, "{key} order: HUD busts first");
        }
    }
}

    #[test]
    fn bands_match_the_full_bake_row_for_row() {
        for who in [Who::Clare, Who::Ophelia, Who::Elder, Who::Yoma, Who::Worm] {
            for scene in [false, true] {
                if scene && who.scene_key(true).is_none() {
                    continue;
                }
                let full = if scene { scene_bust(who, true, SCENE_PX) } else { hud_bust(who, HUD_PX) };
                let (w, h) = (full.w, full.h);
                let mut rows = Vec::new();
                let mut y0 = 0;
                while y0 < h {
                    let n = 37.min(h - y0);
                    let band = if scene { scene_bust_band(who, Mouth::Open, SCENE_PX, Band { y0, rows: n, full_h: h }) } else { hud_bust_band(who, HUD_PX, Band { y0, rows: n, full_h: h }) };
                    assert_eq!((band.w, band.h), (w, n));
                    rows.extend(band.rgba8());
                    y0 += n;
                }
                let full = full.rgba8();
                assert_eq!(rows.len(), full.len());
                let worst = rows.iter().zip(&full).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
                let off = rows.iter().zip(&full).filter(|(a, b)| a != b).count();
                // Band edges clip shapes exactly like the full canvas; only
                // float rounding of the shifted coordinates can move a
                // channel by one level, on a handful of pixels.
                assert!(worst <= 1 && off * 500 <= full.len(), "{who:?} scene={scene}: banded bake differs (worst {worst}, {off} channels)");
            }
        }
    }

/// Decoded painted portrait: (width, height, RGBA8).
pub type PaintedImage = (u32, u32, Vec<u8>);

enum Slot {
    Loading,
    Ready(PaintedImage),
    Failed,
}

type LoadResult = (&'static str, Result<PaintedImage, String>);

/// Wasm: one in-flight request. Its callbacks stay alive until the main loop
/// collects the completion, which happens outside of either callback.
#[cfg(target_arch = "wasm32")]
struct PendingFetch {
    xhr: web_sys::XmlHttpRequest,
    completed: std::rc::Rc<std::cell::Cell<bool>>,
    _onload: wasm_bindgen::closure::Closure<dyn FnMut()>,
    _onerror: wasm_bindgen::closure::Closure<dyn FnMut()>,
}

#[cfg(target_arch = "wasm32")]
impl Drop for PendingFetch {
    fn drop(&mut self) {
        self.xhr.set_onload(None);
        self.xhr.set_onerror(None);
        if !self.completed.get() {
            let _ = self.xhr.abort();
        }
    }
}

/// Loads painted portrait files off the frame's critical path and keeps the
/// decoded pixels in CPU memory, so reopening the Codex only re-uploads them.
/// Native: one background worker reads and decodes queued jobs in order.
/// Wasm: an asynchronous XHR delivers the bytes, and each image is decoded on
/// a later poll, one per poll. Each key is tried at most once per session; a
/// failure is logged once and remembered.
#[derive(Default)]
pub struct PaintedLoader {
    slots: std::collections::HashMap<&'static str, Slot>,
    #[cfg(not(target_arch = "wasm32"))]
    rx: Option<std::sync::mpsc::Receiver<LoadResult>>,
    /// Job queue of the single native worker. Dropping the sender ends it.
    #[cfg(not(target_arch = "wasm32"))]
    jobs: Option<std::sync::mpsc::Sender<&'static str>>,
    #[cfg(all(test, not(target_arch = "wasm32")))]
    worker_ids: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<std::thread::ThreadId>>>,
    /// Wasm: fetched file bytes waiting to be decoded.
    #[cfg(target_arch = "wasm32")]
    fetched: std::rc::Rc<std::cell::RefCell<Vec<LoadResult>>>,
    #[cfg(target_arch = "wasm32")]
    pending: Vec<PendingFetch>,
}

impl PaintedLoader {
    /// Start loading a key unless it was already requested this session.
    pub fn request(&mut self, key: &'static str) {
        if self.slots.contains_key(key) {
            return;
        }
        self.slots.insert(key, Slot::Loading);
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.jobs.is_none() {
                let (tx, rx) = std::sync::mpsc::channel::<LoadResult>();
                let (jobs, queue) = std::sync::mpsc::channel::<&'static str>();
                #[cfg(test)]
                let worker_ids = self.worker_ids.clone();
                let spawned = std::thread::Builder::new().name("painted-portrait".into()).spawn(move || {
                    for key in queue {
                        #[cfg(test)]
                        worker_ids.lock().unwrap().insert(std::thread::current().id());
                        if tx.send((key, crate::io::load_rgba(key))).is_err() {
                            break;
                        }
                    }
                });
                if spawned.is_ok() {
                    self.jobs = Some(jobs);
                    self.rx = Some(rx);
                }
            }
            let queued = self.jobs.as_ref().is_some_and(|jobs| jobs.send(key).is_ok());
            if !queued {
                // No thread: fall back to loading here, still only once.
                self.jobs = None;
                let r = crate::io::load_rgba(key);
                self.finish(key, r);
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if key.starts_with("portrait/") {
                let r = crate::io::load_rgba(key);
                self.finish(key, r);
            } else {
                match fetch_async(key, self.fetched.clone()) {
                    Ok(p) => self.pending.push(p),
                    Err(e) => self.finish(key, Err(e)),
                }
            }
        }
    }

    /// Collect finished loads. Returns the keys that failed just now.
    pub fn poll(&mut self) -> Vec<&'static str> {
        let mut results: Vec<LoadResult> = Vec::new();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(r) => results.push(r),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        // The worker died (a panic while decoding). Remember
                        // every unfinished load as failed so none is stuck.
                        for (key, slot) in &self.slots {
                            if matches!(slot, Slot::Loading) && !results.iter().any(|(k, _)| k == key) {
                                results.push((*key, Err("painted portrait worker stopped".into())));
                            }
                        }
                        self.rx = None;
                        self.jobs = None;
                        break;
                    }
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.pending.retain(|p| !p.completed.get());
            // Decode at most one fetched file per poll.
            let next = self.fetched.borrow_mut().pop();
            if let Some((key, bytes)) = next {
                let decoded = bytes.and_then(|(_, _, b)| crate::io::decode_rgba(key, &b));
                results.push((key, decoded));
            }
        }
        let mut failed = Vec::new();
        for (key, r) in results {
            if r.is_err() {
                failed.push(key);
            }
            self.finish(key, r);
        }
        failed
    }

    fn finish(&mut self, key: &'static str, r: Result<PaintedImage, String>) {
        let slot = match r {
            Ok(img) => Slot::Ready(img),
            Err(e) => {
                log::warn!("painted portrait {key}: {e} (not retried)");
                Slot::Failed
            }
        };
        self.slots.insert(key, slot);
    }

    /// The decoded image, if it has loaded.
    pub fn ready(&self, key: &str) -> Option<&PaintedImage> {
        match self.slots.get(key) {
            Some(Slot::Ready(img)) => Some(img),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn failed(&self, key: &str) -> bool {
        matches!(self.slots.get(key), Some(Slot::Failed))
    }

    #[cfg(test)]
    pub fn requested(&self, key: &str) -> bool {
        self.slots.contains_key(key)
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn has_worker(&self) -> bool {
        self.jobs.is_some()
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn worker_threads(&self) -> usize {
        self.worker_ids.lock().unwrap().len()
    }
}

/// Wasm: start an asynchronous GET; the bytes (or an error) land in out.
#[cfg(target_arch = "wasm32")]
fn fetch_async(key: &'static str, out: std::rc::Rc<std::cell::RefCell<Vec<LoadResult>>>) -> Result<PendingFetch, String> {
    use wasm_bindgen::JsCast;
    let xhr = web_sys::XmlHttpRequest::new().map_err(|e| format!("{e:?}"))?;
    xhr.override_mime_type("text/plain; charset=x-user-defined").map_err(|e| format!("{e:?}"))?;
    xhr.open_with_async("GET", key, true).map_err(|e| format!("{e:?}"))?;
    let completed = std::rc::Rc::new(std::cell::Cell::new(false));
    let x = xhr.clone();
    let done = out.clone();
    let loaded = completed.clone();
    let onload = wasm_bindgen::closure::Closure::once(move || {
        let status = x.status().unwrap_or(0);
        let r = if status != 200 {
            Err(format!("GET {key} -> {status}"))
        } else {
            let text = x.response_text().ok().flatten().unwrap_or_default();
            Ok((0, 0, text.chars().map(|c| { let u = c as u32; if u < 256 { u as u8 } else { (u & 0xff) as u8 } }).collect()))
        };
        if !loaded.replace(true) {
            done.borrow_mut().push((key, r));
        }
    });
    let failed = completed.clone();
    let onerror = wasm_bindgen::closure::Closure::once(move || {
        if !failed.replace(true) {
            out.borrow_mut().push((key, Err(format!("GET {key} failed"))));
        }
    });
    xhr.set_onload(Some(onload.as_ref().unchecked_ref()));
    xhr.set_onerror(Some(onerror.as_ref().unchecked_ref()));
    // On a send error, dropping the pending request detaches both callbacks.
    let pending = PendingFetch { xhr, completed, _onload: onload, _onerror: onerror };
    pending.xhr.send().map_err(|e| format!("{e:?}"))?;
    Ok(pending)
}
