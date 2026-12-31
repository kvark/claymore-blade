//! C1/C4 world map, baked once on the CPU: an ink-and-parchment overworld
//! (hand-inked coast and sea ripples, hatched crags, clustered ink firs, dotted
//! trails), a gothic town icon atlas and the inked Claymore party marker.
//! No downloaded art: terrain is a noise field, everything else is bezier-free
//! polygons and strokes rasterised by crate::inkart::Canvas. Purely
//! presentational; pin positions are only read, never changed.
use crate::inkart::{ellipse, Canvas, Rgba, INK, P};

pub const MAP_KEY: &str = "map/world-ink";
pub const ICON_KEY: &str = "map/icons";
pub const MARKER_KEY: &str = "map/marker";
pub const BLOT_KEY: &str = "map/blot";
/// Ink-blot sprite size in px.
pub const BLOT_PX: u32 = 64;

pub const MAP_W: u32 = 1280;
pub const MAP_H: u32 = 720;
/// Icon cell size in px; the atlas is ICON_COLS wide, silhouettes first and
/// their paper halos (same shapes, fattened) in the rows below.
pub const ICON_PX: u32 = 128;
pub const ICON_COLS: u32 = 4;
pub const ICON_ROWS: u32 = 6;
/// Number of distinct icons (the halo block starts at this index).
pub const ICON_COUNT: usize = 12;
/// Marker frame size in design px (two frames side by side).
pub const MARKER_W: f32 = 160.0;
pub const MARKER_H: f32 = 240.0;

const BLOOD: Rgba = [0.50, 0.035, 0.045, 1.0];
const PAPER: [f32; 3] = [0.64, 0.58, 0.46];
const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];

// ---------------------------------------------------------------- noise ----

fn h2(x: i32, y: i32, seed: u32) -> f32 {
    let mut v = (x as u32).wrapping_mul(0x85EB_CA6B) ^ (y as u32).wrapping_mul(0xC2B2_AE35) ^ seed.wrapping_mul(0x27D4_EB2F);
    v ^= v >> 15;
    v = v.wrapping_mul(0x2C1B_3C6D);
    v ^= v >> 12;
    v = v.wrapping_mul(0x297A_2D39);
    v ^= v >> 15;
    (v & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let (xf, yf) = (x.floor(), y.floor());
    let (fx, fy) = (x - xf, y - yf);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (xf as i32, yf as i32);
    let (a, b) = (h2(xi, yi, seed), h2(xi + 1, yi, seed));
    let (c, d) = (h2(xi, yi + 1, seed), h2(xi + 1, yi + 1, seed));
    lerp(lerp(a, b, ux), lerp(c, d, ux), uy)
}

fn fbm(x: f32, y: f32, oct: u32, seed: u32) -> f32 {
    let (mut amp, mut freq, mut sum, mut norm) = (0.5, 1.0, 0.0, 0.0);
    for o in 0..oct {
        sum += amp * vnoise(x * freq, y * freq, seed + o * 31);
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

// ----------------------------------------------------------------- land ----

/// Island lobes: centre x, centre y, radius x, radius y (map space).
const LOBES: [[f32; 4]; 10] = [
    [0.50, 0.58, 0.30, 0.28],
    [0.22, 0.52, 0.17, 0.20],
    [0.20, 0.35, 0.12, 0.12],
    [0.50, 0.30, 0.22, 0.13],
    [0.50, 0.19, 0.12, 0.10],
    [0.77, 0.45, 0.12, 0.16],
    [0.45, 0.78, 0.24, 0.13],
    [0.30, 0.72, 0.12, 0.10],
    [0.68, 0.70, 0.12, 0.11],
    [0.35, 0.40, 0.12, 0.10],
];
/// Grid step (px) of the smooth layers.
const STEP: usize = 4;
/// Field level of the shoreline.
pub const SHORE: f32 = 0.58;
/// Bays carved out of the island: centre x, centre y, radius x, radius y.
const BAYS: [[f32; 4]; 4] = [[0.13, 0.68, 0.07, 0.08], [0.90, 0.64, 0.06, 0.09], [0.40, 0.93, 0.06, 0.05], [0.65, 0.20, 0.06, 0.06]];

/// Smooth part of the land field (lobes, bays, warp, broad noise).
fn land_low(nx: f32, ny: f32) -> f32 {
    let wx = nx + (fbm(nx * 3.0, ny * 1.7, 2, 71) - 0.5) * 0.10;
    let wy = ny + (fbm(nx * 3.0 + 9.0, ny * 1.7, 2, 72) - 0.5) * 0.12;
    let mut s = 0.0;
    for b in LOBES {
        let (dx, dy) = ((wx - b[0]) / b[2], (wy - b[1]) / b[3]);
        s += (-(dx * dx + dy * dy)).exp();
    }
    for b in BAYS {
        let (dx, dy) = ((wx - b[0]) / b[2], (wy - b[1]) / b[3]);
        s -= 0.9 * (-(dx * dx + dy * dy)).exp();
    }
    s + (fbm(nx * 7.0, ny * 4.0, 3, 11) - 0.5) * 0.52
}

/// Fine shore wobble added on top of the smooth field.
fn land_fine(nx: f32, ny: f32) -> f32 {
    (fbm(nx * 26.0, ny * 15.0, 2, 17) - 0.5) * 0.10
}

/// Land field in map space: >= SHORE is land.
pub fn land_field(nx: f32, ny: f32) -> f32 {
    land_low(nx, ny) + land_fine(nx, ny)
}

/// 0..1 how much of a spot is dark forest.
fn forest_w(nx: f32, ny: f32) -> f32 {
    const F: [[f32; 4]; 10] = [
        [0.30, 0.80, 0.07, 0.05],
        [0.70, 0.62, 0.06, 0.07],
        [0.62, 0.82, 0.08, 0.05],
        [0.19, 0.56, 0.04, 0.05],
        [0.38, 0.52, 0.10, 0.10],
        [0.55, 0.60, 0.12, 0.10],
        [0.44, 0.68, 0.10, 0.07],
        [0.62, 0.40, 0.07, 0.08],
        [0.28, 0.60, 0.05, 0.06],
        [0.66, 0.30, 0.06, 0.06],
    ];
    let mut s = 0.0;
    for b in F {
        let (dx, dy) = ((nx - b[0]) / b[2], (ny - b[1]) / b[3]);
        s += (-(dx * dx + dy * dy)).exp();
    }
    s * (0.55 + 0.9 * fbm(nx * 9.0, ny * 5.0, 3, 5))
}

/// Peaks: x, base y, height (design px), snow 0..1.
const PEAKS: [[f32; 4]; 22] = [
    [0.30, 0.150, 44.0, 1.0],
    [0.36, 0.125, 54.0, 1.0],
    [0.42, 0.150, 46.0, 1.0],
    [0.57, 0.140, 50.0, 1.0],
    [0.63, 0.120, 58.0, 1.0],
    [0.69, 0.155, 44.0, 1.0],
    [0.74, 0.185, 38.0, 0.9],
    [0.24, 0.215, 40.0, 0.8],
    [0.12, 0.360, 60.0, 0.0],
    [0.16, 0.345, 70.0, 0.0],
    [0.21, 0.330, 92.0, 0.1],
    [0.265, 0.360, 66.0, 0.0],
    [0.31, 0.335, 56.0, 0.0],
    [0.40, 0.300, 54.0, 0.3],
    [0.455, 0.325, 66.0, 0.4],
    [0.55, 0.330, 70.0, 0.4],
    [0.50, 0.345, 112.0, 0.35],
    [0.60, 0.355, 52.0, 0.2],
    [0.705, 0.385, 50.0, 0.0],
    [0.765, 0.355, 66.0, 0.0],
    [0.835, 0.385, 56.0, 0.0],
    [0.885, 0.440, 44.0, 0.0],
];

fn mountain(cv: &mut Canvas, x: f32, yb: f32, h: f32, snow: f32, seed: u32, paper: Rgba) {
    let hw = h * 0.70;
    let apex = [x + (h2(x as i32, yb as i32, seed) - 0.5) * hw * 0.35, yb - h];
    let n = 9usize;
    let jag = |t: f32, k: u32| h2((x * 3.0) as i32 + k as i32 * 17, (t * 64.0) as i32 + yb as i32, seed) - 0.5;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let fall = 1.0 - t;
        let up = h * t.powf(0.92);
        let (jl, jr) = (jag(t, 1), jag(t, 2));
        left.push([lerp(x - hw, apex[0], t) + jl * hw * 0.34 * fall, yb - up + jag(t, 3) * h * 0.12 * fall * t]);
        right.push([lerp(x + hw, apex[0], t) + jr * hw * 0.34 * fall, yb - up + jag(t, 4) * h * 0.12 * fall * t]);
    }
    left[n] = apex;
    right[n] = apex;
    // The ridge runs from the apex to a base point just off the centre.
    let rb = [apex[0] - hw * 0.08, yb];
    let ridge: Vec<P> = (0..=n)
        .map(|i| {
            let t = 1.0 - i as f32 / n as f32;
            [lerp(rb[0], apex[0], t) + jag(t, 5) * hw * 0.12 * (1.0 - t) * t * 3.0, yb - h * t.powf(0.92)]
        })
        .collect();
    let mut body = left.clone();
    body.extend(right.iter().rev());
    cv.fill(&body, paper);
    // Shadow face: ridge down to the base, then back up the right slope;
    // snowy peaks keep a blank cap.
    let cap = 1.0 - 0.5 * snow;
    let keep = |t: f32| t <= cap;
    let mut face: Vec<P> = ridge.iter().enumerate().filter(|(i, _)| keep(1.0 - *i as f32 / n as f32)).map(|(_, p)| *p).collect();
    face.extend(right.iter().enumerate().filter(|(i, _)| keep(*i as f32 / n as f32 * 1.0 - 0.0)).map(|(_, p)| *p));
    let ink = [INK[0], INK[1], INK[2], 0.82];
    if face.len() >= 3 {
        cv.hatch(&face, ink, 1.12, 3.1, 1.15);
        let low: Vec<P> = face.iter().copied().filter(|p| p[1] > yb - h * 0.5).collect();
        if low.len() >= 3 {
            cv.hatch(&low, ink, 0.38, 3.6, 1.0);
        }
    }
    for i in 0..9 {
        let bx = lerp(x - hw * 0.95, x + hw * 0.95, (i as f32 + h2(i, yb as i32, seed)) / 9.0);
        let tall = 3.0 + 5.0 * h2(i, x as i32, seed + 1);
        cv.stroke(&[[bx, yb + 1.0], [bx + 1.5, yb - tall]], 1.0, 1.2, 0.5, [INK[0], INK[1], INK[2], 0.75]);
    }
    cv.stroke(&left, 1.0, 2.0, 1.0, INK);
    cv.stroke(&ridge, 1.6, 1.8, 0.8, INK);
    cv.stroke(&right, 1.4, 1.6, 0.8, [INK[0], INK[1], INK[2], 0.9]);
}

fn fir(cv: &mut Canvas, x: f32, y: f32, h: f32, c: Rgba) {
    let w = h * 0.56;
    let pts: Vec<P> = [
        [0.0, -1.0],
        [0.28, -0.60],
        [0.14, -0.60],
        [0.40, -0.28],
        [0.22, -0.28],
        [0.50, 0.0],
        [0.07, 0.0],
        [0.07, 0.10],
        [-0.07, 0.10],
        [-0.07, 0.0],
        [-0.50, 0.0],
        [-0.22, -0.28],
        [-0.40, -0.28],
        [-0.14, -0.60],
        [-0.28, -0.60],
    ]
    .iter()
    .map(|p| [x + p[0] * w * 2.0, y + p[1] * h])
    .collect();
    cv.fill(&pts, c);
}

/// Quadratic wobble between two points (map px), as a polyline.
fn trail(a: P, b: P, seed: u32) -> Vec<P> {
    let n = 28;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let (nx, ny) = (-dy / len, dx / len);
    let bend = (h2(seed as i32, 3, seed) - 0.5) * len * 0.22;
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let w = (t * (1.0 - t)) * 4.0 * bend + (vnoise(t * 7.0, seed as f32, seed) - 0.5) * 6.0 * (t * (1.0 - t)) * 4.0;
            [a[0] + dx * t + nx * w, a[1] + dy * t + ny * w]
        })
        .collect()
}

const TRAILS: [(&str, &str); 10] = [
    ("doga", "stora"),
    ("doga", "hanel"),
    ("hanel", "maw"),
    ("hanel", "paburo"),
    ("paburo", "shire"),
    ("shire", "pieta"),
    ("paburo", "lacroa"),
    ("lacroa", "sutafu"),
    ("stora", "gonal"),
    ("gonal", "lacroa"),
];

// ------------------------------------------------------------------ map ----

/// The whole overworld as straight RGBA8 (opaque). towns = (id, x, y) in map
/// space; used for trails and to keep trees and crags off the pins.
pub fn bake_map(towns: &[(&str, f32, f32)]) -> Vec<u8> {
    let mut b = MapBuild::new(towns);
    loop {
        if let Some(px) = b.step(usize::MAX) {
            return px;
        }
    }
}

/// Rows of the 1280x720 map one wasm poll paints at most.
pub const ROWS_PER_STEP: usize = 24;

/// The map bake as a state machine, so wasm can spread it over many polls.
/// Each step does a bounded slice of rows (or one whole vector layer) and the
/// result is identical to baking in one go.
pub struct MapBuild {
    towns: Vec<(String, f32, f32)>,
    /// 0 low grid, 1 land field, 2 pixels, 3 ink vectors, 4 ink composite,
    /// 5 vignette, 6 frame vectors, 7 output rows, 8 finished.
    stage: u8,
    row: usize,
    low: Vec<[f32; 4]>,
    field: Vec<f32>,
    img: Vec<[f32; 3]>,
    cv: Option<Canvas>,
    ink: Vec<u8>,
    fr: Option<Canvas>,
    fi: Vec<u8>,
    out: Vec<u8>,
}

impl MapBuild {
    pub fn new(towns: &[(&str, f32, f32)]) -> Self {
        let (w, h) = (MAP_W as usize, MAP_H as usize);
        let (gw, gh) = (w / STEP + 2, h / STEP + 2);
        Self {
            towns: towns.iter().map(|t| (t.0.to_string(), t.1, t.2)).collect(),
            stage: 0,
            row: 0,
            low: vec![[0.0f32; 4]; gw * gh],
            field: vec![0.0f32; w * h],
            img: vec![[0.0f32; 3]; w * h],
            cv: Some(Canvas::new(MAP_W, MAP_H, MAP_W as f32)),
            ink: Vec::new(),
            fr: Some(Canvas::new(MAP_W, MAP_H, MAP_W as f32)),
            fi: Vec::new(),
            out: Vec::new(),
        }
    }

    fn bil(&self, x: f32, y: f32, k: usize) -> f32 {
        let (w, h) = (MAP_W as usize, MAP_H as usize);
        let (gw, gh) = (w / STEP + 2, h / STEP + 2);
        let (fx, fy) = ((x / STEP as f32).min((gw - 2) as f32), (y / STEP as f32).min((gh - 2) as f32));
        let (i, j) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - i as f32, fy - j as f32);
        let g = |a: usize, b: usize| self.low[(j + b) * gw + i + a][k];
        lerp(lerp(g(0, 0), g(1, 0), tx), lerp(g(0, 1), g(1, 1), tx), ty)
    }

    fn advance(&mut self, end: usize, total: usize) {
        if end >= total {
            self.stage += 1;
            self.row = 0;
        } else {
            self.row = end;
        }
    }

    /// Do at most `rows` rows of work (a vector stage counts as one step).
    /// Returns the finished RGBA8 once, then None.
    pub fn step(&mut self, rows: usize) -> Option<Vec<u8>> {
        let (w, h) = (MAP_W as usize, MAP_H as usize);
        let (fw, fh) = (MAP_W as f32, MAP_H as f32);
        let rows = rows.max(1);
        match self.stage {
            0 => {
                let (gw, gh) = (w / STEP + 2, h / STEP + 2);
                let end = (self.row + rows).min(gh);
                for j in self.row..end {
                    for i in 0..gw {
                        let (nx, ny) = ((i * STEP) as f32 / fw, (j * STEP) as f32 / fh);
                        let snow = smooth(0.34, 0.22, ny + (fbm(nx * 8.0, ny * 5.0, 3, 41) - 0.5) * 0.10);
                        self.low[j * gw + i] = [land_low(nx, ny), fbm(nx * 5.0, ny * 3.0, 4, 3), snow, smooth(0.42, 0.95, forest_w(nx, ny))];
                    }
                }
                self.advance(end, gh);
            }
            1 => {
                let end = (self.row + rows).min(h);
                for y in self.row..end {
                    for x in 0..w {
                        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                        self.field[y * w + x] = self.bil(cx, cy, 0) + land_fine(cx / fw, cy / fh);
                    }
                }
                self.advance(end, h);
            }
            2 => {
                let end = (self.row + rows).min(h);
                for y in self.row..end {
                    for x in 0..w {
                        self.img[y * w + x] = self.pixel(x, y);
                    }
                }
                self.advance(end, h);
            }
            3 => {
                let mut cv = self.cv.take().unwrap();
                self.ink_layer(&mut cv);
                self.ink = cv.rgba8();
                self.stage = 4;
            }
            4 => {
                let end = (self.row + rows).min(h);
                for i in self.row * w..end * w {
                    let a = self.ink[i * 4 + 3] as f32 / 255.0;
                    if a > 0.0 {
                        let p = &mut self.img[i];
                        for k in 0..3 {
                            p[k] = p[k] * (1.0 - a) + self.ink[i * 4 + k] as f32 / 255.0 * a;
                        }
                    }
                }
                if end == h {
                    self.ink = Vec::new();
                }
                self.advance(end, h);
            }
            5 => {
                let end = (self.row + rows).min(h);
                for y in self.row..end {
                    for x in 0..w {
                        let (nx, ny) = ((x as f32 + 0.5) / fw, (y as f32 + 0.5) / fh);
                        let r = (((nx - 0.5) * 1.05).powi(2) + ((ny - 0.5) * 1.0).powi(2)).sqrt();
                        let v = 1.0 - 0.80 * smooth(0.30, 0.78, r);
                        let p = &mut self.img[y * w + x];
                        for c in p.iter_mut() {
                            *c *= v;
                        }
                    }
                }
                self.advance(end, h);
            }
            6 => {
                let mut fr = self.fr.take().unwrap();
                let bone = [0.62, 0.57, 0.46, 0.9];
                let rect = |i: f32| -> Vec<P> { vec![[i, i], [fw - i, i], [fw - i, fh - i], [i, fh - i]] };
                fr.ring(&rect(10.0), 2.6, bone);
                fr.ring(&rect(17.0), 1.0, bone);
                for (cx, cy) in [(10.0, 10.0), (fw - 10.0, 10.0), (fw - 10.0, fh - 10.0), (10.0, fh - 10.0)] {
                    fr.fill(&ellipse([cx, cy], 5.0, 5.0, 0.0), bone);
                }
                compass(&mut fr, [fw * 0.915, fh * 0.80], 38.0);
                self.fi = fr.rgba8();
                self.out = Vec::with_capacity(w * h * 4);
                self.stage = 7;
            }
            7 => {
                let end = (self.row + rows).min(h);
                for i in self.row * w..end * w {
                    let a = self.fi[i * 4 + 3] as f32 / 255.0;
                    let p = self.img[i];
                    for k in 0..3 {
                        let v = p[k] * (1.0 - a) + self.fi[i * 4 + k] as f32 / 255.0 * a;
                        self.out.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                    }
                    self.out.push(255);
                }
                self.advance(end, h);
                if self.stage == 8 {
                    return Some(std::mem::take(&mut self.out));
                }
            }
            _ => {}
        }
        None
    }

    /// One pixel of the parchment, sea, coast and stipple layer.
    fn pixel(&self, x: usize, y: usize) -> [f32; 3] {
        let w = MAP_W as usize;
        let (fw, fh) = (MAP_W as f32, MAP_H as f32);
        let field = &self.field;
        let h = MAP_H as usize;
        let at = |x: i32, y: i32| field[(y.clamp(0, h as i32 - 1) as usize) * w + x.clamp(0, w as i32 - 1) as usize];
        let bil = |x: f32, y: f32, k: usize| self.bil(x, y, k);
        let (nx, ny) = ((x as f32 + 0.5) / fw, (y as f32 + 0.5) / fh);
        let (xi, yi) = (x as i32, y as i32);
        let f = field[y * w + x];
        let gx = (at(xi + 1, yi) - at(xi - 1, yi)) * 0.5;
        let gy = (at(xi, yi + 1) - at(xi, yi - 1)) * 0.5;
        // Signed distance to the shore in px (+ land), wobbled like a pen.
        let wob = (vnoise(nx * 90.0, ny * 52.0, 23) - 0.5) * 2.6;
        let d = (f - SHORE) / (gx * gx + gy * gy).sqrt().max(0.004) + wob;
        let stain = bil(x as f32 + 0.5, y as f32 + 0.5, 1);
        let grain = (h2(xi, yi, 91) - 0.5) * 0.05;
        let fibre = (vnoise(nx * 420.0, ny * 60.0, 8) - 0.5) * 0.04;
        let mut c;
        if d > 0.0 {
            // Land: parchment wash, snow in the north, dark wood, grey crags.
            let snow = bil(x as f32 + 0.5, y as f32 + 0.5, 2);
            let wood = bil(x as f32 + 0.5, y as f32 + 0.5, 3);
            let k = 0.80 + 0.30 * stain;
            c = [PAPER[0] * k, PAPER[1] * k, PAPER[2] * k];
            c = mix(c, [0.46, 0.47, 0.38], wood * 0.55);
            c = mix(c, [0.82, 0.82, 0.78], snow * 0.9);
            // Ink wash pooled just inside the shore.
            c = mul(c, 1.0 - 0.28 * (1.0 - smooth(0.0, 9.0, d)));
            // Speckled ink stipple, thicker toward the shore and in the wood.
            let dens = 0.018 + 0.05 * (1.0 - smooth(0.0, 40.0, d)) + 0.03 * wood + 0.02 * (1.0 - stain);
            if h2(xi, yi, 63) < dens {
                c = mul(c, 0.55);
            }
        } else {
            // Sea: cold grey wash, deeper away from land, hatched ripples.
            let depth = smooth(0.0, 170.0, -d);
            let k = 0.80 + 0.20 * stain;
            c = mix([0.50, 0.51, 0.49], [0.30, 0.31, 0.32], depth);
            c = mul(c, k);
            let r = -d;
            let mut line = 0.0f32;
            for (i, ring) in [7.0f32, 15.0, 26.0, 40.0, 58.0, 82.0].iter().enumerate().filter(|(_, r)| **r > -d - 14.0 && **r < -d + 14.0) {
                let ring = &*ring;
                let jitter = (vnoise(nx * 30.0 + i as f32 * 7.0, ny * 18.0, 77 + i as u32) - 0.5) * 7.0;
                let dist = (r - ring - jitter).abs();
                let dash = smooth(0.40 + 0.04 * i as f32, 0.55 + 0.04 * i as f32, vnoise(nx * 70.0 + i as f32 * 3.1, ny * 40.0 + i as f32, 55 + i as u32));
                line = line.max((1.0 - smooth(0.2, 1.1, dist)) * dash * (1.0 - 0.10 * i as f32));
            }
            c = mix(c, [0.10, 0.10, 0.11], line * 0.75);
        }
        // The hand-inked coastline.
        let shore = 1.0 - smooth(0.7, 2.0, d.abs());
        c = mix(c, [0.04, 0.035, 0.04], shore * 0.95);
        let tone = 1.0 + grain + fibre;
        [c[0] * tone, c[1] * tone, c[2] * tone]
    }

    /// Ink layer: trails, crags, firs (vector drawing, one step).
    fn ink_layer(&self, mut cv: &mut Canvas) {
        let (fw, fh) = (MAP_W as f32, MAP_H as f32);
        let towns = &self.towns;
let pos = |id: &str| towns.iter().find(|t| t.0 == id).map(|t| [t.1 * fw, t.2 * fh]);
let mut dots: Vec<P> = Vec::new();
for (i, (a, b)) in TRAILS.iter().enumerate() {
    let (Some(pa), Some(pb)) = (pos(a), pos(b)) else { continue };
    let pts = trail(pa, pb, 101 + i as u32 * 13);
    let mut run = 0.0f32;
    for k in 1..pts.len() {
        let (p, q) = (pts[k - 1], pts[k]);
        let seg = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        run += seg;
        dots.push(q);
        if (run % 10.0) < 5.0 {
            cv.stroke(&[p, q], 1.5, 1.7, 1.5, [INK[0], INK[1], INK[2], 0.62]);
        }
    }
}
let paper_land = [PAPER[0] * 0.92, PAPER[1] * 0.92, PAPER[2] * 0.92, 1.0];
let paper_snow = [0.80, 0.80, 0.76, 1.0];
let mut feet: Vec<[f32; 3]> = Vec::new(); // x, y, radius of crag footprints
let mut peaks: Vec<[f32; 4]> = PEAKS.to_vec();
peaks.sort_by(|a, b| a[1].total_cmp(&b[1]));
for (i, p) in peaks.iter().enumerate() {
    let (x, yb) = (p[0] * fw, p[1] * fh);
    if land_field(p[0], p[1]) < SHORE + 0.05 {
        continue;
    }
    let paper = if p[3] > 0.6 { paper_snow } else { paper_land };
    let hw = p[2] * 0.70;
    for (side, k) in [(-1.0f32, 0.62f32), (1.0, 0.54)] {
        let cx = x + side * hw * (1.0 + 0.2 * h2(i as i32, 9, 7));
        if land_field(cx / fw, (yb + 6.0) / fh) > SHORE + 0.05 {
            mountain(&mut cv, cx, yb + 4.0, p[2] * k, p[3], 400 + i as u32 * 3 + (side > 0.0) as u32, paper);
        }
    }
    mountain(&mut cv, x, yb, p[2], p[3], 200 + i as u32 * 5, paper);
    feet.push([x, yb - p[2] * 0.35, p[2] * 0.85]);
}
let mut row = 0;
let (gx, gy) = (13.0f32, 11.0f32);
let mut yy = 0.25 * fh;
while yy < 0.95 * fh {
    let mut xx = 0.05 * fw + (row % 2) as f32 * gx * 0.5;
    while xx < 0.95 * fw {
        let (ci, cj) = ((xx / gx) as i32, (yy / gy) as i32);
        let (px, py) = (xx + (h2(ci, cj, 301) - 0.5) * gx * 0.9, yy + (h2(ci, cj, 302) - 0.5) * gy * 0.9);
        let (nx, ny) = (px / fw, py / fh);
        xx += gx;
        let dens = forest_w(nx, ny) * (0.55 + 0.9 * h2(ci, cj, 303));
        let lone = h2(ci, cj, 306) > 0.955 && forest_w(nx, ny) < 0.3;
        if (dens < 0.62 && !lone) || land_field(nx, ny) < SHORE + 0.10 {
            continue;
        }
        if towns.iter().any(|t| ((t.1 * fw - px).powi(2) + (t.2 * fh - py).powi(2)).sqrt() < 34.0) {
            continue;
        }
        if feet.iter().any(|f| ((f[0] - px).powi(2) + ((f[1] - py) * 1.3).powi(2)).sqrt() < f[2]) {
            continue;
        }
        if dots.iter().any(|d| (d[0] - px).abs() < 7.0 && (d[1] - py).abs() < 6.0) {
            continue;
        }
        let hh = 9.0 + 7.0 * h2(ci, cj, 304);
        let shade = 0.06 + 0.07 * h2(ci, cj, 305);
        fir(&mut cv, px, py, hh, [shade, shade * 1.1, shade * 0.9, 0.93]);
    }
    yy += gy;
    row += 1;
}
for k in 0..90 {
    let (nx, ny) = (0.08 + 0.84 * h2(k, 1, 501), 0.30 + 0.62 * h2(k, 2, 502));
    let (px, py) = (nx * fw, ny * fh);
    if land_field(nx, ny) < SHORE + 0.12 || forest_w(nx, ny) > 0.35 || towns.iter().any(|t| ((t.1 * fw - px).powi(2) + (t.2 * fh - py).powi(2)).sqrt() < 40.0) {
        continue;
    }
    let w = 12.0 + 12.0 * h2(k, 3, 503);
    let c = [INK[0], INK[1], INK[2], 0.70];
    cv.stroke(&[[px - w, py], [px - w * 0.4, py - w * 0.45], [px + w * 0.2, py - w * 0.42], [px + w, py]], 1.0, 1.5, 0.6, c);
    cv.stroke(&[[px + w * 0.15, py - w * 0.3], [px + w * 0.5, py - w * 0.12], [px + w * 0.7, py - w * 0.02]], 0.6, 1.0, 0.4, c);
}
    }
}


fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn mul(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// Compass rose: eight ink points, the north point and an N in blood red.
fn compass(cv: &mut Canvas, c: P, r: f32) {
    let bone = [0.66, 0.61, 0.50, 0.95];
    cv.ring(&ellipse(c, r * 0.62, r * 0.62, 0.0), 1.4, bone);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_2;
        let (len, wd) = if i % 2 == 0 { (r, 0.16) } else { (r * 0.62, 0.12) };
        let (ca, sa) = (a.cos(), a.sin());
        let (cl, sl) = ((a - std::f32::consts::FRAC_PI_2).cos(), (a - std::f32::consts::FRAC_PI_2).sin());
        let tip = [c[0] + ca * len, c[1] + sa * len];
        let (b1, b2) = ([c[0] + cl * len * wd, c[1] + sl * len * wd], [c[0] - cl * len * wd, c[1] - sl * len * wd]);
        cv.fill(&[tip, b1, b2], if i == 0 { BLOOD } else { bone });
    }
    // N above the rose.
    let (nx, ny) = (c[0], c[1] - r - 14.0);
    let col = [0.62, 0.07, 0.07, 1.0];
    cv.stroke(&[[nx - 5.0, ny + 7.0], [nx - 5.0, ny - 7.0]], 2.4, 2.4, 2.4, col);
    cv.stroke(&[[nx - 5.0, ny - 7.0], [nx + 5.0, ny + 7.0]], 2.4, 2.4, 2.4, col);
    cv.stroke(&[[nx + 5.0, ny + 7.0], [nx + 5.0, ny - 7.0]], 2.4, 2.4, 2.4, col);
}

// ---------------------------------------------------------------- icons ----

/// Atlas cell of a pin by location id (kind is the fallback).
pub fn icon_cell(id: &str, kind: &str) -> usize {
    match id {
        "doga" => 0,
        "stora" => 1,
        "hanel" => 2,
        "shire" => 3,
        "paburo" => 4,
        "lacroa" => 5,
        "gonal" => 6,
        "pieta" => 7,
        "maw" => 8,
        "sutafu" => 9,
        _ => match kind {
            "city" => 2,
            "shrine" => 3,
            "wild" => 4,
            "keep" => 8,
            "office" => 9,
            _ => 11,
        },
    }
}

/// Cell of the shattered pin shown for Dead locations.
pub const RUINS_CELL: usize = 10;

/// UV rect [u, v, du, dv] of an atlas cell; halo cells sit below the glyphs.
pub fn icon_uv(cell: usize, halo: bool) -> [f32; 4] {
    let idx = cell + if halo { ICON_COUNT } else { 0 };
    let (col, row) = ((idx as u32 % ICON_COLS) as f32, (idx as u32 / ICON_COLS) as f32);
    [col / ICON_COLS as f32, row / ICON_ROWS as f32, 1.0 / ICON_COLS as f32, 1.0 / ICON_ROWS as f32]
}

/// One icon under construction: solid shapes and cut-outs (windows, snow).
struct Glyph {
    solid: Canvas,
    cut: Canvas,
    halo: bool,
}

impl Glyph {
    fn fill(&mut self, pts: &[P]) {
        self.solid.fill(pts, WHITE);
        if self.halo {
            self.solid.ring(pts, 9.0, WHITE);
        }
    }

    fn cut(&mut self, pts: &[P]) {
        if !self.halo {
            self.cut.fill(pts, WHITE);
        }
    }

    fn line(&mut self, pts: &[P], w: f32) {
        self.solid.stroke(pts, w, w, w, WHITE);
        if self.halo {
            self.solid.stroke(pts, w + 9.0, w + 9.0, w + 9.0, WHITE);
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.fill(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h]]);
    }

    /// Pointed gothic window cut-out centred on x, sill at y.
    fn lancet(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.cut(&[[x - w * 0.5, y], [x - w * 0.5, y - h * 0.6], [x, y - h], [x + w * 0.5, y - h * 0.6], [x + w * 0.5, y]]);
    }

    /// Cottage: body and gable roof, one window.
    fn hut(&mut self, x: f32, base: f32, w: f32, h: f32, roof: f32) {
        self.rect(x - w * 0.5, base - h, w, h);
        self.fill(&[[x - w * 0.5 - 3.0, base - h], [x, base - h - roof], [x + w * 0.5 + 3.0, base - h]]);
        self.cut(&[[x - 2.0, base - h * 0.35], [x + 2.0, base - h * 0.35], [x + 2.0, base - h * 0.7], [x - 2.0, base - h * 0.7]]);
    }

    /// Slender gothic spire over a base width.
    fn spire(&mut self, x: f32, base: f32, bw: f32, h: f32) {
        self.fill(&[[x - bw * 0.5, base], [x - bw * 0.2, base - h * 0.62], [x, base - h], [x + bw * 0.2, base - h * 0.62], [x + bw * 0.5, base]]);
    }

    /// Tower: shaft, spire and a lancet.
    fn tower(&mut self, x: f32, base: f32, w: f32, shaft: f32, spire: f32) {
        self.rect(x - w * 0.5, base - shaft, w, shaft);
        self.spire(x, base - shaft, w + 4.0, spire);
        self.lancet(x, base - shaft * 0.3, w * 0.28, shaft * 0.5);
    }

    fn ground(&mut self, x0: f32, x1: f32, y: f32) {
        self.fill(&[[x0, y], [x1, y], [x1 - 6.0, y + 6.0], [x0 + 6.0, y + 6.0]]);
    }
}

fn icon_glyph(cell: usize, halo: bool) -> Glyph {
    let mk = || Canvas::new(ICON_PX, ICON_PX, ICON_PX as f32);
    let mut g = Glyph { solid: mk(), cut: mk(), halo };
    let b = 108.0;
    match cell {
        0 => {
            // Doga: mud huts around a well.
            g.hut(36.0, b, 30.0, 24.0, 20.0);
            g.hut(92.0, b, 34.0, 28.0, 22.0);
            g.hut(64.0, b - 8.0, 24.0, 18.0, 16.0);
            g.rect(58.0, b - 4.0, 12.0, 6.0);
            g.line(&[[56.0, b - 4.0], [56.0, b - 22.0], [72.0, b - 22.0], [72.0, b - 4.0]], 2.0);
            g.ground(20.0, 108.0, b);
        }
        1 => {
            // Stora: market tent, huts and a watch tower.
            g.hut(30.0, b, 28.0, 22.0, 18.0);
            g.tower(98.0, b, 18.0, 44.0, 26.0);
            g.fill(&[[52.0, b], [64.0, b - 34.0], [76.0, b]]);
            g.cut(&[[58.0, b], [64.0, b - 18.0], [70.0, b]]);
            g.line(&[[64.0, b - 34.0], [64.0, b - 46.0]], 2.0);
            g.ground(16.0, 112.0, b);
        }
        2 => {
            // Hanel: city of Teresa's statues; a pillared saint over gothic roofs.
            g.hut(26.0, b, 26.0, 28.0, 22.0);
            g.hut(102.0, b, 26.0, 26.0, 22.0);
            g.rect(48.0, b - 40.0, 32.0, 40.0);
            g.spire(64.0, b - 40.0, 36.0, 44.0);
            g.lancet(64.0, b - 8.0, 8.0, 26.0);
            g.rect(60.0, b - 78.0, 8.0, 18.0);
            g.fill(&[[58.0, b - 70.0], [64.0, b - 88.0], [70.0, b - 70.0], [66.0, b - 60.0], [62.0, b - 60.0]]);
            g.fill(&ellipse([64.0, b - 92.0], 5.0, 6.0, 0.0));
            g.ground(14.0, 114.0, b);
        }
        3 => {
            // Mount Shire: a wind shrine with two streaming flags.
            g.fill(&[[24.0, b], [44.0, b - 20.0], [84.0, b - 20.0], [104.0, b]]);
            g.rect(48.0, b - 44.0, 32.0, 24.0);
            g.fill(&[[38.0, b - 44.0], [64.0, b - 70.0], [90.0, b - 44.0], [64.0, b - 50.0]]);
            g.cut(&[[60.0, b - 20.0], [60.0, b - 36.0], [68.0, b - 36.0], [68.0, b - 20.0]]);
            g.line(&[[30.0, b - 14.0], [30.0, b - 66.0]], 2.0);
            g.fill(&[[30.0, b - 66.0], [50.0, b - 60.0], [30.0, b - 52.0]]);
            g.line(&[[98.0, b - 14.0], [98.0, b - 60.0]], 2.0);
            g.fill(&[[98.0, b - 60.0], [80.0, b - 54.0], [98.0, b - 46.0]]);
        }
        4 => {
            // Paburo: dead trees reaching over a nest.
            for (x, lean) in [(34.0f32, -6.0f32), (62.0, 3.0), (94.0, 8.0)] {
                g.line(&[[x, b], [x + lean * 0.4, b - 30.0], [x + lean, b - 58.0]], 4.0);
                g.line(&[[x + lean * 0.5, b - 36.0], [x + lean * 0.5 - 14.0, b - 52.0]], 2.4);
                g.line(&[[x + lean * 0.7, b - 46.0], [x + lean * 0.7 + 13.0, b - 64.0]], 2.4);
                g.line(&[[x + lean * 0.6, b - 22.0], [x + lean * 0.6 + 11.0, b - 34.0]], 2.0);
            }
            g.fill(&ellipse([62.0, b - 2.0], 28.0, 9.0, 0.0));
            g.cut(&ellipse([62.0, b - 3.0], 12.0, 3.5, 0.0));
        }
        5 => {
            // Lacroa: a farm with a windmill.
            g.hut(34.0, b, 34.0, 24.0, 20.0);
            g.fill(&[[84.0, b], [92.0, b - 56.0], [100.0, b]]);
            for a in [0.6f32, 2.2, 3.8, 5.4] {
                let (ca, sa) = (a.cos(), a.sin());
                g.line(&[[92.0, b - 56.0], [92.0 + ca * 30.0, b - 56.0 + sa * 30.0]], 3.0);
            }
            g.cut(&[[90.0, b], [90.0, b - 12.0], [94.0, b - 12.0], [94.0, b]]);
            g.ground(18.0, 112.0, b);
        }
        6 => {
            // Gonal: huts at the end of a stone bridge.
            g.hut(36.0, b - 10.0, 28.0, 22.0, 18.0);
            g.hut(92.0, b - 10.0, 30.0, 26.0, 20.0);
            g.fill(&[[10.0, b], [118.0, b], [118.0, b - 8.0], [10.0, b - 8.0]]);
            g.cut(&[[28.0, b], [34.0, b - 7.0], [48.0, b - 7.0], [54.0, b]]);
            g.cut(&[[72.0, b], [78.0, b - 7.0], [92.0, b - 7.0], [98.0, b]]);
        }
        7 => {
            // Pieta: snowbound cathedral, domed, spires and snow-capped roofs.
            g.hut(20.0, b, 22.0, 20.0, 18.0);
            g.hut(108.0, b, 22.0, 20.0, 18.0);
            g.rect(44.0, b - 36.0, 40.0, 36.0);
            g.fill(&ellipse([64.0, b - 38.0], 20.0, 22.0, 0.0));
            g.rect(60.0, b - 66.0, 8.0, 8.0);
            g.spire(64.0, b - 66.0, 10.0, 22.0);
            g.tower(40.0, b, 12.0, 52.0, 24.0);
            g.tower(88.0, b, 12.0, 52.0, 24.0);
            g.lancet(64.0, b, 10.0, 24.0);
            g.cut(&[[52.0, b - 30.0], [56.0, b - 30.0], [56.0, b - 22.0], [52.0, b - 22.0]]);
            // Snow caps.
            g.cut(&[[14.0, b - 20.0], [20.0, b - 38.0], [26.0, b - 20.0], [20.0, b - 24.0]]);
            g.cut(&[[102.0, b - 20.0], [108.0, b - 38.0], [114.0, b - 20.0], [108.0, b - 24.0]]);
            g.cut(&[[46.0, b - 54.0], [52.0, b - 62.0], [58.0, b - 54.0]]);
            g.ground(10.0, 118.0, b);
        }
        8 => {
            // Maw: a broken keep with a black banner.
            g.rect(28.0, b - 60.0, 72.0, 60.0);
            for i in 0..5 {
                g.rect(28.0 + i as f32 * 16.0, b - 70.0, 10.0, 12.0);
            }
            g.tower(22.0, b, 22.0, 80.0, 22.0);
            g.tower(106.0, b, 22.0, 66.0, 0.1);
            g.cut(&[[56.0, b], [56.0, b - 20.0], [64.0, b - 28.0], [72.0, b - 20.0], [72.0, b]]);
            g.cut(&[[40.0, b - 44.0], [46.0, b - 44.0], [46.0, b - 32.0], [40.0, b - 32.0]]);
            g.cut(&[[82.0, b - 44.0], [88.0, b - 44.0], [88.0, b - 32.0], [82.0, b - 32.0]]);
            g.line(&[[64.0, b - 70.0], [64.0, b - 98.0]], 2.0);
            g.fill(&[[64.0, b - 98.0], [86.0, b - 92.0], [64.0, b - 84.0]]);
        }
        9 => {
            // Sutafu: the Organization's hall, twin spires and a rose window.
            g.rect(28.0, b - 46.0, 72.0, 46.0);
            g.fill(&[[24.0, b - 46.0], [64.0, b - 74.0], [104.0, b - 46.0]]);
            g.tower(26.0, b, 16.0, 70.0, 30.0);
            g.tower(102.0, b, 16.0, 70.0, 30.0);
            g.cut(&ellipse([64.0, b - 50.0], 9.0, 9.0, 0.0));
            g.lancet(64.0, b, 14.0, 30.0);
            g.lancet(46.0, b - 6.0, 7.0, 22.0);
            g.lancet(82.0, b - 6.0, 7.0, 22.0);
            g.ground(14.0, 114.0, b);
        }
        10 => {
            // Ruins: broken walls and a fallen column.
            g.fill(&[[20.0, b], [20.0, b - 46.0], [34.0, b - 38.0], [40.0, b - 56.0], [48.0, b - 30.0], [48.0, b]]);
            g.fill(&[[70.0, b], [70.0, b - 34.0], [82.0, b - 44.0], [92.0, b - 28.0], [100.0, b - 36.0], [104.0, b]]);
            g.fill(&[[50.0, b], [54.0, b - 10.0], [68.0, b - 12.0], [66.0, b]]);
            g.cut(&[[27.0, b - 20.0], [32.0, b - 20.0], [32.0, b - 32.0], [27.0, b - 32.0]]);
            g.ground(14.0, 114.0, b);
        }
        _ => {
            g.hut(34.0, b, 30.0, 24.0, 20.0);
            g.hut(80.0, b, 34.0, 28.0, 22.0);
            g.ground(16.0, 104.0, b);
        }
    }
    g
}

/// The icon atlas: ICON_COUNT silhouettes then their halos. RGB is white; all
/// shape lives in alpha so the draw tint is the ink colour.
pub fn bake_icons() -> Vec<u8> {
    let (aw, ah) = (ICON_PX * ICON_COLS, ICON_PX * ICON_ROWS);
    let mut out = vec![255u8; (aw * ah * 4) as usize];
    for i in 0..ICON_COUNT * 2 {
        let (cell, halo) = (i % ICON_COUNT, i >= ICON_COUNT);
        let g = icon_glyph(cell, halo);
        let (col, row) = (i as u32 % ICON_COLS, i as u32 / ICON_COLS);
        for y in 0..ICON_PX {
            for x in 0..ICON_PX {
                let a = (g.solid.alpha(x, y) * (1.0 - g.cut.alpha(x, y))).clamp(0.0, 1.0);
                let o = (((row * ICON_PX + y) * aw) + col * ICON_PX + x) as usize * 4;
                out[o + 3] = (a * 255.0 + 0.5) as u8;
            }
        }
    }
    out
}

// --------------------------------------------------------------- marker ----

/// Two frames of the inked Claymore (cloak and hair in different phases),
/// side by side at 2x. Faces right; flip with the UVs.
pub fn bake_marker() -> Canvas {
    let s = 2.0;
    let mut cv = Canvas::new((MARKER_W * 2.0 * s) as u32, (MARKER_H * s) as u32, MARKER_W * 2.0);
    for f in 0..2 {
        marker_frame(&mut cv, f as f32 * MARKER_W, f);
    }
    cv
}

fn marker_frame(cv: &mut Canvas, ox: f32, frame: i32) {
    let p = |x: f32, y: f32| -> P { [ox + x, y] };
    let sway = if frame == 0 { 0.0 } else { 1.0 };
    let steel: Rgba = [0.80, 0.82, 0.86, 1.0];
    let hair: Rgba = [0.92, 0.90, 0.82, 1.0];
    let skin: Rgba = [0.90, 0.85, 0.78, 1.0];
    let cloak: Rgba = [0.07, 0.065, 0.075, 1.0];
    let armor: Rgba = [0.16, 0.16, 0.19, 1.0];
    // Ground: soft shadow and the blood-red ring that marks the party.
    cv.fill(&ellipse(p(80.0, 217.0), 46.0, 11.0, 0.0), [0.0, 0.0, 0.0, 0.35]);
    cv.ring(&ellipse(p(80.0, 217.0), 46.0, 11.0, 0.0), 3.4, BLOOD);
    // Greatsword held out in front, tip up and leaning forward.
    let blade: Vec<P> = vec![p(97.0, 128.0), p(103.0, 124.0), p(120.0, 12.0), p(112.0, 6.0), p(106.0, 14.0), p(91.0, 124.0)];
    cv.fill(&blade, steel);
    cv.outline(&blade, 1.8);
    cv.stroke(&[p(100.0, 122.0), p(112.0, 20.0)], 1.2, 1.2, 0.6, [0.35, 0.37, 0.42, 1.0]);
    cv.fill(&[p(84.0, 130.0), p(112.0, 122.0), p(114.0, 128.0), p(86.0, 137.0)], armor);
    cv.outline(&[p(84.0, 130.0), p(112.0, 122.0), p(114.0, 128.0), p(86.0, 137.0)], 1.4);
    cv.stroke(&[p(96.0, 134.0), p(92.0, 152.0)], 5.0, 5.0, 5.0, cloak);
    cv.fill(&ellipse(p(91.5, 154.0), 4.0, 4.0, 0.0), armor);
    // Cloak: long, torn at the hem, streaming away from the way she faces.
    let hem = [
        (58.0, 150.0 + sway * 4.0),
        (36.0 - sway * 8.0, 206.0),
        (50.0 - sway * 4.0, 194.0),
        (56.0 - sway * 8.0, 214.0),
        (68.0 - sway * 3.0, 198.0),
        (76.0 - sway * 6.0, 216.0),
        (88.0, 200.0),
        (94.0, 210.0),
        (98.0, 150.0),
    ];
    let mut body: Vec<P> = vec![p(70.0, 74.0), p(92.0, 76.0), p(97.0, 100.0)];
    body.extend(hem.iter().rev().map(|h| p(h.0, h.1)));
    body.push(p(60.0, 100.0));
    cv.fill(&body, cloak);
    cv.outline(&body, 1.6);
    for (a, b) in [(0.0f32, 8.0f32), (14.0, -6.0), (28.0, 4.0)] {
        cv.stroke(&[p(72.0 + a, 96.0), p(62.0 + a * 0.6 - sway * 4.0, 150.0), p(56.0 + a * 0.4 + b - sway * 6.0, 204.0)], 0.8, 1.4, 0.5, [0.46, 0.46, 0.50, 0.8]);
    }
    // Legs and boots peeking under the hem.
    cv.stroke(&[p(80.0, 170.0), p(78.0, 205.0)], 6.0, 5.0, 5.0, armor);
    cv.stroke(&[p(90.0, 170.0), p(96.0, 205.0)], 6.0, 5.0, 5.0, armor);
    cv.fill(&[p(72.0, 205.0), p(84.0, 205.0), p(86.0, 213.0), p(70.0, 213.0)], cloak);
    cv.fill(&[p(92.0, 205.0), p(104.0, 205.0), p(108.0, 213.0), p(92.0, 213.0)], cloak);
    // Torso, pauldron and the sword arm.
    let torso = [p(72.0, 74.0), p(92.0, 74.0), p(90.0, 112.0), p(76.0, 114.0)];
    cv.fill(&torso, armor);
    cv.outline(&torso, 1.4);
    let paul = vec![p(66.0, 78.0), p(76.0, 70.0), p(90.0, 72.0), p(94.0, 84.0), p(84.0, 88.0), p(70.0, 90.0)];
    cv.fill(&paul, [0.20, 0.21, 0.24, 1.0]);
    cv.outline(&paul, 1.6);
    cv.stroke(&[p(70.0, 80.0), p(82.0, 76.0), p(92.0, 80.0)], 1.0, 1.4, 0.8, [0.70, 0.72, 0.78, 0.9]);
    cv.stroke(&[p(90.0, 82.0), p(98.0, 106.0), p(96.0, 130.0)], 7.0, 6.0, 5.0, armor);
    // Blood-red sash at the waist, the single accent on the figure.
    cv.stroke(&[p(72.0, 112.0), p(88.0, 108.0)], 4.0, 4.0, 4.0, BLOOD);
    cv.stroke(&[p(76.0, 112.0), p(72.0, 130.0 + sway * 3.0)], 3.0, 2.4, 1.0, BLOOD);
    // Head: pale face and long silver hair blown back.
    let hairs = vec![
        p(88.0, 52.0),
        p(78.0, 40.0),
        p(66.0, 46.0),
        p(54.0 - sway * 4.0, 66.0),
        p(40.0 - sway * 6.0, 96.0 + sway * 4.0),
        p(52.0 - sway * 3.0, 90.0),
        p(46.0 - sway * 5.0, 112.0),
        p(62.0 - sway * 2.0, 94.0),
        p(70.0, 84.0),
        p(78.0, 72.0),
    ];
    cv.fill(&hairs, hair);
    cv.outline(&hairs, 1.5);
    cv.fill(&ellipse(p(81.0, 58.0), 9.0, 11.0, 0.15), skin);
    cv.outline(&ellipse(p(81.0, 58.0), 9.0, 11.0, 0.15), 1.2);
    cv.fill(&[p(72.0, 50.0), p(84.0, 44.0), p(91.0, 52.0), p(86.0, 49.0), p(78.0, 54.0)], hair);
    cv.stroke(&[p(82.0, 57.0), p(88.0, 56.0)], 1.8, 1.8, 0.8, INK);
    cv.fill(&ellipse(p(85.5, 57.5), 1.6, 1.2, 0.0), [0.76, 0.80, 0.9, 1.0]);
}

/// Marker UV rect for a frame (0 or 1), mirrored when facing left.
pub fn marker_uv(frame: usize, left: bool) -> [f32; 4] {
    let u0 = frame as f32 * 0.5;
    if left {
        [u0 + 0.5, 0.0, -0.5, 1.0]
    } else {
        [u0, 0.0, 0.5, 1.0]
    }
}

/// A soft, ragged ink blot (white, alpha only) that rounds the stair-stepped
/// edge of the fog of war.
pub fn bake_blot() -> Vec<u8> {
    let n = BLOT_PX as usize;
    let mut out = vec![255u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = ((x as f32 + 0.5) / n as f32 * 2.0 - 1.0, (y as f32 + 0.5) / n as f32 * 2.0 - 1.0);
            let r = (u * u + v * v).sqrt() + (fbm(u * 3.0 + 5.0, v * 3.0 + 5.0, 3, 61) - 0.5) * 0.45;
            out[(y * n + x) * 4 + 3] = ((1.0 - smooth(0.45, 0.95, r)) * 255.0 + 0.5) as u8;
        }
    }
    out
}

/// One baked texture: (key, width, height, RGBA8).
pub type Baked = (&'static str, u32, u32, Vec<u8>);

/// Number of map textures (map, icons, marker, blot).
pub const JOBS: usize = 4;

fn towns() -> Vec<(&'static str, f32, f32)> {
    crate::catalog::LOCATIONS.iter().map(|l| (l.id, l.x, l.y)).collect()
}

fn bake_job(i: usize) -> Baked {
    match i {
        0 => (MAP_KEY, MAP_W, MAP_H, bake_map(&towns())),
        1 => (ICON_KEY, ICON_PX * ICON_COLS, ICON_PX * ICON_ROWS, bake_icons()),
        2 => {
            let marker = bake_marker();
            let px = marker.rgba8();
            (MARKER_KEY, marker.w, marker.h, px)
        }
        _ => (BLOT_KEY, BLOT_PX, BLOT_PX, bake_blot()),
    }
}

/// Off-the-startup-path bake of the world-map art, the same shape as the
/// cut-in art bake: native runs it on a background thread that sends each
/// texture as it finishes; wasm has no threads, so it bakes one texture per
/// poll after a short warm-up, spreading the cost over later frames. Draws
/// skip map art that has not landed yet.
pub struct Bake {
    #[cfg(not(target_arch = "wasm32"))]
    rx: std::sync::mpsc::Receiver<Baked>,
    #[cfg(target_arch = "wasm32")]
    next: usize,
    #[cfg(target_arch = "wasm32")]
    warmup: u32,
    /// The map itself is painted ROWS_PER_STEP rows at a time on wasm.
    #[cfg(target_arch = "wasm32")]
    map: Option<MapBuild>,
    done: bool,
}

/// Frames the wasm build waits before it starts baking.
#[cfg(target_arch = "wasm32")]
const WASM_WARMUP: u32 = 120;

impl Bake {
    /// Start baking; returns immediately.
    pub fn start() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            // No thread (spawn failure) just means no art: draws skip missing keys.
            let _ = std::thread::Builder::new().name("mapart-bake".into()).spawn(move || {
                for i in 0..JOBS {
                    if tx.send(bake_job(i)).is_err() {
                        break;
                    }
                }
            });
            Self { rx, done: false }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self { next: 0, warmup: WASM_WARMUP, map: None, done: false }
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
            } else if self.next == 0 {
                // One slice of rows per poll, so no poll hitches on the 1280x720 map.
                let map = self.map.get_or_insert_with(|| MapBuild::new(&towns()));
                if let Some(px) = map.step(ROWS_PER_STEP) {
                    out.push((MAP_KEY, MAP_W, MAP_H, px));
                    self.map = None;
                    self.next = 1;
                }
            } else if self.next < JOBS {
                out.push(bake_job(self.next));
                self.next += 1;
            }
            self.done = self.next >= JOBS;
        }
        out
    }

    /// Every texture has been handed out.
    pub fn done(&self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn towns() -> Vec<(&'static str, f32, f32)> {
        crate::catalog::LOCATIONS.iter().map(|l| (l.id, l.x, l.y)).collect()
    }

    #[test]
    fn background_bake_hands_every_texture_over() {
        let mut bake = Bake::start();
        let mut keys = Vec::new();
        for _ in 0..600 {
            keys.extend(bake.poll().into_iter().map(|b| b.0));
            if bake.done() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(bake.done(), "bake finished");
        keys.sort_unstable();
        let mut want = vec![MAP_KEY, ICON_KEY, MARKER_KEY, BLOT_KEY];
        want.sort_unstable();
        assert_eq!(keys, want);
    }

    #[test]
    fn row_sliced_map_matches_the_whole_bake() {
        let t = towns();
        let whole = bake_map(&t);
        let mut b = MapBuild::new(&t);
        let mut steps = 0;
        let sliced = loop {
            steps += 1;
            if let Some(px) = b.step(ROWS_PER_STEP) {
                break px;
            }
            assert!(steps < 10_000, "sliced bake did not finish");
        };
        assert!(steps > 100, "only {steps} steps: not actually sliced");
        assert_eq!(sliced.len(), whole.len());
        assert!(sliced == whole, "row-sliced map differs from the one-go bake");
        // Odd slice sizes land on the same pixels too.
        let mut b = MapBuild::new(&t);
        let odd = loop {
            if let Some(px) = b.step(7) {
                break px;
            }
        };
        assert!(odd == whole);
    }

    #[test]
    fn every_pin_stands_on_land() {
        for l in crate::catalog::LOCATIONS {
            assert!(land_field(l.x, l.y) > SHORE + 0.10, "{} is at the shore or in the sea", l.id);
        }
        // The party spawn and the walkable core are land too.
        assert!(land_field(0.26, 0.56) > SHORE + 0.10);
    }

    #[test]
    fn sea_surrounds_the_island() {
        for (x, y) in [(0.02, 0.5), (0.98, 0.5), (0.5, 0.02), (0.5, 0.98), (0.03, 0.03)] {
            assert!(land_field(x, y) < SHORE, "({x}, {y}) should be open sea");
        }
    }

    #[test]
    fn icon_cells_are_distinct_and_in_range() {
        let ids = ["doga", "stora", "hanel", "shire", "paburo", "lacroa", "gonal", "pieta", "maw", "sutafu"];
        let cells: Vec<usize> = ids.iter().map(|id| icon_cell(id, "village")).collect();
        for (i, a) in cells.iter().enumerate() {
            assert!(*a < ICON_COUNT);
            assert_ne!(*a, RUINS_CELL, "{} must not share the ruins glyph", ids[i]);
            assert!(!cells[..i].contains(a), "{} reuses a glyph", ids[i]);
        }
        // Unknown ids fall back by kind and stay in the atlas.
        for kind in ["village", "city", "shrine", "wild", "keep", "office", "other"] {
            assert!(icon_cell("new-place", kind) < ICON_COUNT);
        }
    }

    #[test]
    fn icon_uvs_stay_inside_the_atlas() {
        for cell in 0..ICON_COUNT {
            for halo in [false, true] {
                let [u, v, du, dv] = icon_uv(cell, halo);
                assert!(u >= 0.0 && v >= 0.0 && u + du <= 1.0001 && v + dv <= 1.0001, "cell {cell} halo {halo}");
            }
            assert!(icon_uv(cell, true)[1] > icon_uv(cell, false)[1], "halos live below the glyphs");
        }
        assert!(ICON_COUNT * 2 <= (ICON_COLS * ICON_ROWS) as usize);
    }

    #[test]
    fn icons_are_inked_and_halos_are_fatter() {
        let px = bake_icons();
        assert_eq!(px.len(), (ICON_PX * ICON_COLS * ICON_PX * ICON_ROWS * 4) as usize);
        let aw = ICON_PX * ICON_COLS;
        let cover = |cell: usize, halo: bool| -> u32 {
            let idx = cell + if halo { ICON_COUNT } else { 0 };
            let (cx, cy) = (idx as u32 % ICON_COLS * ICON_PX, idx as u32 / ICON_COLS * ICON_PX);
            let mut n = 0;
            for y in 0..ICON_PX {
                for x in 0..ICON_PX {
                    n += (px[(((cy + y) * aw + cx + x) * 4 + 3) as usize] > 128) as u32;
                }
            }
            n
        };
        for cell in 0..ICON_COUNT {
            let (solid, halo) = (cover(cell, false), cover(cell, true));
            assert!(solid > 400, "icon {cell} is blank ({solid} px)");
            assert!(halo > solid, "icon {cell}: the halo must reach past the glyph");
        }
    }

    #[test]
    fn blot_is_solid_in_the_middle_and_clear_at_the_corners() {
        let px = bake_blot();
        let a = |x: u32, y: u32| px[((y * BLOT_PX + x) * 4 + 3) as usize];
        assert!(a(BLOT_PX / 2, BLOT_PX / 2) > 250);
        for (x, y) in [(0, 0), (BLOT_PX - 1, 0), (0, BLOT_PX - 1), (BLOT_PX - 1, BLOT_PX - 1)] {
            assert_eq!(a(x, y), 0);
        }
    }

    #[test]
    fn marker_has_two_frames_and_flips() {
        let cv = bake_marker();
        assert_eq!((cv.w, cv.h), ((MARKER_W * 4.0) as u32, (MARKER_H * 2.0) as u32));
        assert_eq!(marker_uv(0, false), [0.0, 0.0, 0.5, 1.0]);
        assert_eq!(marker_uv(1, false), [0.5, 0.0, 0.5, 1.0]);
        let flip = marker_uv(1, true);
        assert!(flip[2] < 0.0, "left-facing frames mirror u");
        assert!((flip[0] + flip[2] - 0.5).abs() < 1e-6, "the flip still reads frame 1");
        // The figure fills the middle of each frame; the corners stay empty.
        for f in 0..2u32 {
            let ox = f * (cv.w / 2);
            assert!(cv.alpha(ox + cv.w / 4, cv.h / 3) > 0.5, "frame {f} has no figure");
            assert!(cv.alpha(ox + 2, 2) < 0.01, "frame {f} corner should be clear");
        }
    }

    #[test]
    fn map_is_opaque_vignetted_and_inked() {
        let px = bake_map(&towns());
        assert_eq!(px.len(), (MAP_W * MAP_H * 4) as usize);
        assert!(px.chunks(4).all(|p| p[3] == 255));
        let lum = |x: u32, y: u32| {
            let o = ((y * MAP_W + x) * 4) as usize;
            px[o] as f32 + px[o + 1] as f32 + px[o + 2] as f32
        };
        // Land in the middle is lighter than the burnt corner.
        let mid = lum(MAP_W * 26 / 100, MAP_H * 62 / 100);
        let corner = lum(40, MAP_H - 40);
        assert!(mid > corner * 1.8, "mid {mid} corner {corner}");
        // Ink exists: dark pixels inside the island (crags, firs, coast).
        let dark = (0..MAP_H / 2).flat_map(|y| (MAP_W / 4..MAP_W * 3 / 4).map(move |x| (x, y))).filter(|&(x, y)| lum(x, y) < 90.0).count();
        assert!(dark > 2000, "only {dark} inked pixels");
    }
}
