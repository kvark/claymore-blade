//! C2 manga-ink cut-in art, baked once on the CPU: Clare's FLASH bust, a
//! lunging yoma for the claw tell and a slash silhouette for SOLID crits.
//! No downloaded art: every shape is a bezier outline, tapered brush stroke,
//! screentone or hatch fill, rasterised here with 4x vertical coverage.

/// A point in design units (the canvas maps design width to pixels).
pub type P = [f32; 2];
/// Straight-alpha colour, 0..1, stored as-is in the RGBA8 texture.
pub type Rgba = [f32; 4];

pub const INK: Rgba = [0.03, 0.025, 0.03, 1.0];
const PAPER: Rgba = [0.93, 0.91, 0.86, 1.0];
const BONE: Rgba = [0.96, 0.94, 0.88, 1.0];
const SKIN: Rgba = [0.95, 0.90, 0.85, 1.0];
const HAIR: Rgba = [0.94, 0.90, 0.74, 1.0];
const HAIR_SHADE: Rgba = [0.66, 0.62, 0.50, 1.0];
const SILVER: Rgba = [0.74, 0.78, 0.86, 1.0];
const STEEL: Rgba = [0.80, 0.83, 0.88, 1.0];
const ARMOR: Rgba = [0.20, 0.21, 0.24, 1.0];
const BLOOD: Rgba = [0.42, 0.02, 0.03, 1.0];
const YOMA_SKIN: Rgba = [0.36, 0.32, 0.29, 1.0];
const YOMA_EYE: Rgba = [0.95, 0.78, 0.18, 1.0];

/// RGBA canvas (premultiplied while painting).
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    s: f32,
    px: Vec<[f32; 4]>,
}

/// Coverage of one shape over its pixel bounding box.
struct Mask {
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    cov: Vec<f32>,
}

impl Canvas {
    pub fn new(w: u32, h: u32, design_w: f32) -> Self {
        Self { w, h, s: w as f32 / design_w, px: vec![[0.0; 4]; (w * h) as usize] }
    }

    fn mask(&self, pts: &[P]) -> Option<Mask> {
        if pts.len() < 3 {
            return None;
        }
        let q: Vec<P> = pts.iter().map(|p| [p[0] * self.s, p[1] * self.s]).collect();
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in &q {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        let x0 = (lo[0].floor() as i32).max(0);
        let y0 = (lo[1].floor() as i32).max(0);
        let x1 = (hi[0].ceil() as i32 + 1).min(self.w as i32);
        let y1 = (hi[1].ceil() as i32 + 1).min(self.h as i32);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut cov = vec![0.0f32; (w * h) as usize];
        let mut xs: Vec<(f32, i32)> = Vec::new();
        const SUB: usize = 4;
        for row in 0..h {
            for s in 0..SUB {
                let y = (y0 + row) as f32 + (s as f32 + 0.5) / SUB as f32;
                xs.clear();
                for i in 0..q.len() {
                    let (a, b) = (q[i], q[(i + 1) % q.len()]);
                    if (a[1] <= y) != (b[1] <= y) {
                        let t = (y - a[1]) / (b[1] - a[1]);
                        xs.push((a[0] + (b[0] - a[0]) * t, if b[1] > a[1] { 1 } else { -1 }));
                    }
                }
                xs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let line = &mut cov[(row * w) as usize..((row + 1) * w) as usize];
                let mut wind = 0;
                let mut start = 0.0;
                for &(x, d) in &xs {
                    let before = wind;
                    wind += d;
                    if before == 0 && wind != 0 {
                        start = x;
                    } else if before != 0 && wind == 0 {
                        span(line, start - x0 as f32, x - x0 as f32, 1.0 / SUB as f32);
                    }
                }
            }
        }
        Some(Mask { x0, y0, w, h, cov })
    }

    /// Paint a shape with a colour picked per pixel from design coords.
    pub fn fill_with(&mut self, pts: &[P], paint: impl Fn(f32, f32) -> Rgba) {
        let Some(m) = self.mask(pts) else { return };
        for y in 0..m.h {
            for x in 0..m.w {
                let c = m.cov[(y * m.w + x) as usize].min(1.0);
                if c <= 0.0 {
                    continue;
                }
                let (px, py) = (m.x0 + x, m.y0 + y);
                let col = paint((px as f32 + 0.5) / self.s, (py as f32 + 0.5) / self.s);
                let a = col[3] * c;
                let d = &mut self.px[(py as u32 * self.w + px as u32) as usize];
                for i in 0..3 {
                    d[i] = col[i] * a + d[i] * (1.0 - a);
                }
                d[3] = a + d[3] * (1.0 - a);
            }
        }
    }

    pub fn fill(&mut self, pts: &[P], c: Rgba) {
        self.fill_with(pts, |_, _| c);
    }

    /// Screentone dots on a 45-degree pixel grid; cover is the ink area 0..1.
    pub fn tone(&mut self, pts: &[P], c: Rgba, pitch: f32, cover: impl Fn(f32, f32) -> f32) {
        let s = self.s;
        self.fill_with(pts, |x, y| {
            let (px, py) = (x * s, y * s);
            let g = [(px + py) * 0.7071 / pitch, (px - py) * 0.7071 / pitch];
            let f = [g[0] - g[0].floor() - 0.5, g[1] - g[1].floor() - 0.5];
            let d = (f[0] * f[0] + f[1] * f[1]).sqrt() * pitch;
            let r = 0.56 * cover(x, y).clamp(0.0, 1.0).sqrt() * pitch;
            [c[0], c[1], c[2], c[3] * (r - d + 0.5).clamp(0.0, 1.0)]
        });
    }

    /// Parallel ink hatching at an angle (rad), gap design units apart.
    pub fn hatch(&mut self, pts: &[P], c: Rgba, angle: f32, gap: f32, width: f32) {
        let (ca, sa) = (angle.cos(), angle.sin());
        let s = self.s;
        self.fill_with(pts, |x, y| {
            let v = (x * -sa + y * ca) / gap;
            let d = (v - v.round()).abs() * gap * s;
            [c[0], c[1], c[2], c[3] * (width * s * 0.5 - d + 0.5).clamp(0.0, 1.0)]
        });
    }

    /// Tapered brush stroke: width w0 at the start, wm mid-way, w1 at the
    /// end (a manga G-pen line).
    pub fn stroke(&mut self, pts: &[P], w0: f32, wm: f32, w1: f32, c: Rgba) {
        let n = pts.len();
        if n < 2 {
            return;
        }
        let mut l = Vec::with_capacity(n * 2);
        let mut r = Vec::with_capacity(n);
        for i in 0..n {
            let a = pts[i.saturating_sub(1)];
            let b = pts[(i + 1).min(n - 1)];
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = (dx * dx + dy * dy).sqrt().max(1e-5);
            let t = i as f32 / (n - 1) as f32;
            let wdt = if t < 0.5 { w0 + (wm - w0) * (t * 2.0) } else { wm + (w1 - wm) * (t * 2.0 - 1.0) };
            let (nx, ny) = (-dy / len * wdt * 0.5, dx / len * wdt * 0.5);
            l.push([pts[i][0] + nx, pts[i][1] + ny]);
            r.push([pts[i][0] - nx, pts[i][1] - ny]);
        }
        r.reverse();
        l.extend(r);
        self.fill(&l, c);
    }

    /// Ink outline of a closed shape.
    pub fn outline(&mut self, pts: &[P], wdt: f32) {
        self.ring(pts, wdt, INK);
    }

    /// Closed constant-width line around a shape.
    pub fn ring(&mut self, pts: &[P], wdt: f32, c: Rgba) {
        let mut p = pts.to_vec();
        p.push(pts[0]);
        p.push(pts[1 % pts.len()]);
        self.stroke(&p, wdt, wdt, wdt, c);
    }

    /// Keep only what lies inside a shape (alpha scaled by its coverage).
    pub fn clip(&mut self, pts: &[P]) {
        let m = self.mask(pts);
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                let c = m.as_ref().map_or(0.0, |m| {
                    let (lx, ly) = (x - m.x0, y - m.y0);
                    if lx < 0 || ly < 0 || lx >= m.w || ly >= m.h { 0.0 } else { m.cov[(ly * m.w + lx) as usize].min(1.0) }
                });
                let d = &mut self.px[(y as u32 * self.w + x as u32) as usize];
                for v in d.iter_mut() {
                    *v *= c;
                }
            }
        }
    }

    /// Straight-alpha RGBA8 for upload.
    pub fn rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            let a = p[3];
            for i in 0..3 {
                let v = if a > 1e-4 { p[i] / a } else { 0.0 };
                out.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
            out.push((a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
        out
    }

    /// Alpha at a pixel (tests).
    pub fn alpha(&self, x: u32, y: u32) -> f32 {
        self.px[(y * self.w + x) as usize][3]
    }
}

fn span(line: &mut [f32], xa: f32, xb: f32, wgt: f32) {
    let n = line.len() as i32;
    let (xa, xb) = (xa.max(0.0), xb.min(n as f32));
    if xb <= xa {
        return;
    }
    let (ia, ib) = (xa.floor() as i32, xb.floor() as i32);
    if ia == ib {
        line[ia.min(n - 1) as usize] += (xb - xa) * wgt;
        return;
    }
    line[ia as usize] += (ia as f32 + 1.0 - xa) * wgt;
    for i in ia + 1..ib.min(n) {
        line[i as usize] += wgt;
    }
    if ib < n {
        line[ib as usize] += (xb - ib as f32) * wgt;
    }
}

/// Cubic bezier chain: p0, then (c1, c2, p) triples; n samples per segment.
pub fn bez(pts: &[P], n: usize) -> Vec<P> {
    let mut out = vec![pts[0]];
    let mut i = 0;
    while i + 3 < pts.len() {
        let (a, b, c, d) = (pts[i], pts[i + 1], pts[i + 2], pts[i + 3]);
        for k in 1..=n {
            let t = k as f32 / n as f32;
            let u = 1.0 - t;
            let f = |j: usize| u * u * u * a[j] + 3.0 * u * u * t * b[j] + 3.0 * u * t * t * c[j] + t * t * t * d[j];
            out.push([f(0), f(1)]);
        }
        i += 3;
    }
    out
}

pub fn ellipse(c: P, rx: f32, ry: f32, rot: f32) -> Vec<P> {
    (0..40)
        .map(|i| {
            let a = i as f32 / 40.0 * std::f32::consts::TAU;
            let (x, y) = (a.cos() * rx, a.sin() * ry);
            [c[0] + x * rot.cos() - y * rot.sin(), c[1] + x * rot.sin() + y * rot.cos()]
        })
        .collect()
}

fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Manga focus lines: thin wedges converging on f, starting past radius r0.
fn focus_lines(cv: &mut Canvas, f: P, r0: f32, reach: f32, count: u32, c: Rgba, seed: u32) {
    for i in 0..count {
        let a = (i as f32 + hash(seed + i) * 0.8) / count as f32 * std::f32::consts::TAU;
        let wdt = 0.004 + 0.012 * hash(seed + i * 7 + 1);
        let r = r0 * (1.0 + 0.6 * hash(seed + i * 13 + 2));
        let (c0, s0) = ((a - wdt).cos(), (a - wdt).sin());
        let (c1, s1) = ((a + wdt).cos(), (a + wdt).sin());
        let (ca, sa) = (a.cos(), a.sin());
        cv.fill(&[[f[0] + ca * r, f[1] + sa * r], [f[0] + c0 * reach, f[1] + s0 * reach], [f[0] + c1 * reach, f[1] + s1 * reach]], c);
    }
}

/// Slanted manga panel (parallelogram) in a w x h design canvas.
fn panel(w: f32, h: f32, slant: f32) -> Vec<P> {
    vec![[slant + 6.0, 6.0], [w - 6.0, 6.0], [w - slant - 6.0, h - 6.0], [6.0, h - 6.0]]
}

/// Design size of the wide cut-in panels (FLASH and claw).
pub const PANEL_W: f32 = 1000.0;
pub const PANEL_H: f32 = 400.0;
const SLANT: f32 = 70.0;

/// FLASH: Clare in close-up, silver eyes over the high collar and pauldron,
/// the greatsword cutting across a paper panel full of focus lines.
pub fn clare_flash(px_w: u32) -> Canvas {
    let mut cv = Canvas::new(px_w, (px_w as f32 * PANEL_H / PANEL_W) as u32, PANEL_W);
    let frame = panel(PANEL_W, PANEL_H, SLANT);
    cv.fill(&frame, PAPER);
    cv.tone(&frame, [0.55, 0.58, 0.64, 1.0], 5.0, |x, _| ((x - 520.0) / 480.0).clamp(0.0, 1.0) * 0.55);
    focus_lines(&mut cv, [330.0, 190.0], 230.0, 900.0, 90, INK, 11);
    // Pauldrons and the body suit.
    let body = bez(&[[120.0, 420.0], [140.0, 360.0], [200.0, 330.0], [270.0, 318.0], [330.0, 312.0], [400.0, 320.0], [450.0, 340.0], [500.0, 360.0], [520.0, 400.0], [530.0, 420.0]], 10);
    cv.fill(&body, ARMOR);
    let suit = bez(&[[255.0, 420.0], [262.0, 370.0], [275.0, 340.0], [300.0, 330.0], [330.0, 330.0], [352.0, 345.0], [362.0, 420.0]], 8);
    cv.fill(&suit, [0.88, 0.87, 0.85, 1.0]);
    cv.tone(&suit, INK, 4.0, |x, _| ((x - 300.0) / 60.0).clamp(0.0, 1.0) * 0.5);
    let pl = bez(&[[95.0, 420.0], [100.0, 360.0], [150.0, 318.0], [230.0, 322.0], [275.0, 330.0], [282.0, 372.0], [262.0, 420.0]], 12);
    cv.fill(&pl, ARMOR);
    cv.hatch(&pl, [0.0, 0.0, 0.0, 0.7], 0.9, 7.0, 2.2);
    let pl_rim = bez(&[[110.0, 395.0], [120.0, 350.0], [165.0, 330.0], [228.0, 334.0], [255.0, 337.0], [268.0, 352.0], [270.0, 380.0]], 12);
    cv.stroke(&pl_rim, 1.0, 5.0, 1.5, SILVER);
    cv.outline(&pl, 3.5);
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let p = [128.0 + 125.0 * t, 352.0 - 18.0 * (1.0 - (2.0 * t - 1.0).powi(2))];
        cv.fill(&ellipse(p, 5.0, 5.0, 0.0), SILVER);
        cv.outline(&ellipse(p, 5.0, 5.0, 0.0), 1.6);
    }
    let pr = bez(&[[370.0, 330.0], [420.0, 318.0], [480.0, 330.0], [510.0, 365.0], [522.0, 395.0], [520.0, 420.0], [400.0, 420.0]], 10);
    cv.fill(&pr, ARMOR);
    cv.hatch(&pr, [0.0, 0.0, 0.0, 0.6], -0.9, 7.0, 2.0);
    cv.stroke(&bez(&[[380.0, 336.0], [430.0, 326.0], [480.0, 338.0], [505.0, 372.0]], 10), 1.0, 4.0, 1.0, SILVER);
    cv.outline(&pr, 3.5);
    // Neck and the high black collar.
    let neck = vec![[290.0, 250.0], [352.0, 262.0], [348.0, 320.0], [292.0, 316.0]];
    cv.fill(&neck, SKIN);
    cv.tone(&neck, INK, 4.0, |_, y| (1.0 - (y - 250.0) / 40.0).clamp(0.0, 1.0) * 0.7);
    let collar = bez(&[[280.0, 292.0], [310.0, 300.0], [340.0, 302.0], [362.0, 294.0], [366.0, 320.0], [368.0, 340.0], [364.0, 352.0], [330.0, 362.0], [300.0, 360.0], [276.0, 352.0], [274.0, 330.0], [276.0, 310.0], [280.0, 292.0]], 6);
    cv.fill(&collar, [0.05, 0.05, 0.06, 1.0]);
    cv.stroke(&bez(&[[282.0, 300.0], [310.0, 308.0], [340.0, 309.0], [362.0, 301.0]], 8), 1.0, 2.5, 1.0, [0.45, 0.46, 0.5, 1.0]);
    // Claymore cross on the collar.
    cv.fill(&[[326.0, 318.0], [332.0, 318.0], [331.0, 352.0], [327.0, 352.0]], SILVER);
    cv.fill(&[[316.0, 328.0], [342.0, 328.0], [342.0, 333.0], [316.0, 333.0]], SILVER);
    // Back hair mass (behind the face).
    let back = bez(&[[220.0, 270.0], [200.0, 200.0], [205.0, 110.0], [260.0, 60.0], [320.0, 20.0], [420.0, 40.0], [440.0, 120.0], [455.0, 180.0], [440.0, 250.0], [410.0, 270.0]], 12);
    cv.fill(&back, HAIR_SHADE);
    cv.hatch(&back, [0.25, 0.22, 0.16, 0.8], 1.2, 5.0, 1.5);
    // Face: three-quarter view looking right, pointed anime chin.
    let face = bez(&[[250.0, 120.0], [300.0, 100.0], [370.0, 100.0], [392.0, 140.0], [400.0, 170.0], [398.0, 205.0], [388.0, 228.0], [378.0, 252.0], [362.0, 272.0], [338.0, 286.0], [312.0, 280.0], [276.0, 262.0], [252.0, 240.0], [236.0, 205.0], [238.0, 160.0], [250.0, 120.0]], 10);
    cv.fill(&face, SKIN);
    // Cel shadow on the far cheek.
    let shade = bez(&[[244.0, 160.0], [262.0, 190.0], [268.0, 230.0], [300.0, 268.0], [280.0, 262.0], [252.0, 240.0], [238.0, 205.0], [238.0, 175.0], [244.0, 160.0]], 8);
    cv.tone(&shade, INK, 4.0, |_, _| 0.45);
    cv.outline(&face, 3.0);
    // Ear peeking out of the hair.
    let ear = bez(&[[240.0, 180.0], [222.0, 172.0], [218.0, 205.0], [242.0, 214.0]], 8);
    cv.fill(&ear, SKIN);
    cv.stroke(&ear, 1.0, 3.0, 1.0, INK);
    // Eyes: thick tapered upper lids, silver irises, cold glints.
    for (cx, cy, rw, tilt) in [(298.0f32, 182.0f32, 32.0f32, 0.08f32), (366.0, 180.0, 22.0, -0.05)] {
        let white = bez(&[[cx - rw, cy + 2.0], [cx - rw * 0.4, cy - 14.0], [cx + rw * 0.5, cy - 14.0], [cx + rw, cy - 4.0], [cx + rw * 0.4, cy + 10.0], [cx - rw * 0.4, cy + 11.0], [cx - rw, cy + 2.0]], 8);
        cv.fill(&white, BONE);
        let iris = ellipse([cx + rw * 0.15, cy - 1.0], rw * 0.48, 13.0, tilt);
        cv.fill_with(&iris, |_, y| {
            let t = ((y - (cy - 13.0)) / 26.0).clamp(0.0, 1.0);
            [SILVER[0] * (0.55 + 0.45 * t), SILVER[1] * (0.55 + 0.45 * t), SILVER[2] * (0.6 + 0.4 * t), 1.0]
        });
        cv.fill(&ellipse([cx + rw * 0.15, cy - 1.0], rw * 0.17, 5.0, 0.0), [0.1, 0.11, 0.14, 1.0]);
        cv.outline(&iris, 1.6);
        cv.fill(&ellipse([cx + rw * 0.28, cy - 5.0], 3.0, 2.4, 0.0), [1.0, 1.0, 1.0, 1.0]);
        let lid = bez(&[[cx - rw - 4.0, cy + 4.0], [cx - rw * 0.4, cy - 17.0], [cx + rw * 0.5, cy - 17.0], [cx + rw + 6.0, cy - 6.0]], 12);
        cv.stroke(&lid, 2.0, 7.0, 3.0, INK);
        cv.stroke(&[[cx + rw + 2.0, cy - 6.0], [cx + rw + 12.0, cy - 10.0]], 3.0, 2.0, 0.5, INK);
        cv.stroke(&bez(&[[cx - rw * 0.5, cy + 11.0], [cx, cy + 14.0], [cx + rw * 0.4, cy + 12.0], [cx + rw * 0.8, cy + 7.0]], 6), 0.4, 1.8, 0.4, INK);
        // Brow angled down toward the nose: a hard stare.
        let brow = [[cx - rw * 0.9, cy - 30.0 - 6.0 * tilt.signum()], [cx, cy - 28.0], [cx + rw * 0.9, cy - 22.0]];
        cv.stroke(&brow, 1.0, 4.5, 1.0, INK);
    }
    // Nose and a set mouth.
    cv.stroke(&[[352.0, 205.0], [360.0, 228.0], [352.0, 232.0]], 0.5, 2.5, 1.5, INK);
    cv.stroke(&bez(&[[322.0, 258.0], [334.0, 255.0], [346.0, 255.0], [356.0, 258.0]], 6), 0.5, 3.0, 0.5, INK);
    // Bangs: pointed strands falling over the brow, ink-lined.
    let bang = bez(&[[200.0, 210.0], [195.0, 120.0], [240.0, 40.0], [330.0, 30.0], [420.0, 24.0], [450.0, 90.0], [446.0, 180.0],
        [440.0, 200.0], [428.0, 150.0], [420.0, 128.0],
        [412.0, 150.0], [400.0, 172.0], [392.0, 190.0],
        [388.0, 160.0], [378.0, 130.0], [366.0, 118.0],
        [356.0, 140.0], [340.0, 160.0], [326.0, 176.0],
        [326.0, 150.0], [320.0, 128.0], [308.0, 116.0],
        [296.0, 136.0], [282.0, 156.0], [266.0, 168.0],
        [268.0, 140.0], [262.0, 124.0], [252.0, 118.0],
        [246.0, 160.0], [240.0, 200.0], [236.0, 250.0],
        [226.0, 245.0], [210.0, 232.0], [200.0, 210.0]], 8);
    cv.fill(&bang, HAIR);
    let crown = bez(&[[215.0, 150.0], [230.0, 80.0], [300.0, 50.0], [360.0, 50.0], [410.0, 52.0], [440.0, 100.0], [440.0, 140.0], [410.0, 100.0], [330.0, 80.0], [215.0, 150.0]], 8);
    cv.tone(&crown, [0.5, 0.45, 0.32, 1.0], 4.0, |_, _| 0.35);
    // Hair gloss band and strand lines.
    cv.stroke(&bez(&[[250.0, 70.0], [300.0, 52.0], [360.0, 50.0], [410.0, 62.0]], 10), 1.0, 9.0, 1.0, [1.0, 0.99, 0.94, 0.9]);
    for (a, b, c) in [([260.0, 60.0], [250.0, 100.0], [258.0, 118.0]), ([300.0, 40.0], [296.0, 90.0], [306.0, 114.0]), ([350.0, 36.0], [350.0, 90.0], [364.0, 116.0]), ([400.0, 40.0], [410.0, 100.0], [420.0, 126.0]), ([225.0, 90.0], [210.0, 150.0], [214.0, 220.0]), ([430.0, 70.0], [446.0, 120.0], [440.0, 190.0])] {
        cv.stroke(&bez(&[a, b, b, c], 10), 0.5, 2.2, 0.5, INK);
    }
    cv.outline(&bang, 3.2);
    // The greatsword cutting across: steel blade, fuller, ink edge.
    let (h0, tip) = ([600.0f32, 430.0f32], [1010.0f32, -30.0f32]);
    let dir = [tip[0] - h0[0], tip[1] - h0[1]];
    let len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
    let (ux, uy) = (dir[0] / len, dir[1] / len);
    let (nx, ny) = (-uy, ux);
    let at = |t: f32, o: f32| [h0[0] + ux * t + nx * o, h0[1] + uy * t + ny * o];
    let blade = vec![at(40.0, -24.0), at(len - 60.0, -20.0), at(len, 0.0), at(len - 60.0, 20.0), at(40.0, 24.0)];
    cv.fill_with(&blade, |x, y| {
        let o = (x - h0[0]) * nx + (y - h0[1]) * ny;
        let k = if o < 0.0 { 1.0 } else { 0.72 };
        [STEEL[0] * k, STEEL[1] * k, STEEL[2] * k, 1.0]
    });
    cv.hatch(&[at(40.0, 2.0), at(len - 60.0, 2.0), at(len - 20.0, 4.0), at(len - 60.0, 20.0), at(40.0, 24.0)], [0.2, 0.22, 0.26, 0.55], 0.3, 6.0, 1.5);
    cv.stroke(&[at(60.0, 0.0), at(len - 90.0, 0.0)], 2.0, 4.0, 1.0, [0.25, 0.27, 0.32, 1.0]);
    cv.stroke(&[at(50.0, -18.0), at(len - 70.0, -15.0)], 1.0, 3.0, 0.5, [1.0, 1.0, 1.0, 1.0]);
    cv.outline(&blade, 3.0);
    let guard = vec![at(28.0, -52.0), at(44.0, -52.0), at(44.0, 52.0), at(28.0, 52.0)];
    cv.fill(&guard, ARMOR);
    cv.outline(&guard, 2.5);
    cv.stroke(&[at(60.0, -40.0), at(len, -36.0)], 0.0, 6.0, 0.0, [1.0, 1.0, 1.0, 0.8]);
    cv.clip(&frame);
    cv.outline(&frame, 9.0);
    cv.stroke(&[frame[0], frame[1]], 3.0, 3.0, 3.0, SILVER);
    cv
}

/// Claw: a yoma face lunging out of a blood panel, fangs bared, a taloned
/// hand reaching across the frame.
pub fn yoma_claw(px_w: u32) -> Canvas {
    let mut cv = Canvas::new(px_w, (px_w as f32 * PANEL_H / PANEL_W) as u32, PANEL_W);
    let frame = panel(PANEL_W, PANEL_H, SLANT);
    cv.fill_with(&frame, |x, _| {
        let t = (x / PANEL_W).clamp(0.0, 1.0);
        [BLOOD[0] * (0.5 + 0.7 * t), BLOOD[1], BLOOD[2], 1.0]
    });
    cv.tone(&frame, INK, 5.0, |x, _| ((620.0 - x) / 620.0).clamp(0.0, 1.0) * 0.6);
    focus_lines(&mut cv, [700.0, 190.0], 210.0, 1000.0, 80, [0.98, 0.92, 0.85, 0.9], 29);
    // Head: gaunt, pointed ears, lowered brow, lunging toward the viewer.
    let head = bez(&[[560.0, 120.0], [580.0, 40.0], [690.0, 10.0], [790.0, 50.0], [850.0, 90.0], [860.0, 180.0], [840.0, 250.0], [810.0, 320.0], [740.0, 380.0], [690.0, 380.0], [630.0, 370.0], [580.0, 320.0], [560.0, 250.0], [548.0, 180.0], [560.0, 120.0]], 10);
    for ear in [vec![[565.0, 150.0], [500.0, 105.0], [568.0, 200.0]], vec![[848.0, 140.0], [920.0, 92.0], [846.0, 200.0]]] {
        cv.fill(&ear, YOMA_SKIN);
        cv.outline(&ear, 3.0);
    }
    cv.fill(&head, YOMA_SKIN);
    cv.hatch(&head, [0.08, 0.05, 0.05, 0.7], 0.7, 6.0, 1.6);
    let lit = bez(&[[640.0, 60.0], [700.0, 40.0], [770.0, 50.0], [800.0, 90.0], [760.0, 120.0], [700.0, 110.0], [640.0, 60.0]], 8);
    cv.fill(&lit, [0.5, 0.45, 0.4, 0.7]);
    cv.outline(&head, 4.0);
    // Shaggy hair tufts.
    let hair = bez(&[[555.0, 140.0], [560.0, 30.0], [700.0, -10.0], [820.0, 30.0], [870.0, 60.0], [870.0, 120.0], [855.0, 150.0], [840.0, 110.0], [820.0, 100.0], [800.0, 120.0], [780.0, 90.0], [760.0, 80.0], [740.0, 110.0], [720.0, 80.0], [700.0, 80.0], [680.0, 112.0], [660.0, 84.0], [640.0, 84.0], [620.0, 118.0], [600.0, 96.0], [580.0, 110.0], [555.0, 140.0]], 6);
    cv.fill(&hair, [0.30, 0.20, 0.12, 1.0]);
    cv.hatch(&hair, [0.05, 0.03, 0.02, 0.8], 1.3, 5.0, 1.8);
    cv.outline(&hair, 3.0);
    // Furrowed brow ridges and burning slit eyes.
    for (cx, s) in [(650.0f32, 1.0f32), (770.0, -1.0)] {
        let socket = ellipse([cx, 168.0], 44.0, 24.0, 0.25 * s);
        cv.fill(&socket, [0.08, 0.04, 0.04, 1.0]);
        let eye = bez(&[[cx - 36.0, 160.0 + 10.0 * s], [cx - 10.0, 150.0], [cx + 14.0, 152.0], [cx + 36.0, 164.0 - 10.0 * s], [cx + 10.0, 186.0], [cx - 14.0, 186.0], [cx - 36.0, 160.0 + 10.0 * s]], 8);
        cv.fill_with(&eye, |x, y| {
            let d = (((x - cx) / 30.0).powi(2) + ((y - 170.0) / 14.0).powi(2)).sqrt();
            let k = (1.2 - d).clamp(0.4, 1.0);
            [YOMA_EYE[0] * k + 0.05, YOMA_EYE[1] * k, YOMA_EYE[2] * k, 1.0]
        });
        cv.fill(&ellipse([cx + 2.0 * s, 169.0], 3.5, 14.0, 0.0), INK);
        cv.outline(&eye, 2.5);
        cv.stroke(&[[cx - 50.0 * s, 122.0], [cx - 10.0 * s, 136.0], [cx + 30.0 * s, 152.0]], 2.0, 9.0, 3.0, INK);
        for k in 0..3 {
            let y = 200.0 + k as f32 * 14.0;
            cv.stroke(&[[cx - 30.0 * s, y], [cx + 10.0 * s, y + 8.0]], 0.5, 2.5, 0.5, [0.1, 0.05, 0.05, 0.9]);
        }
    }
    // Wrinkled snout and the gaping maw.
    cv.stroke(&bez(&[[690.0, 150.0], [700.0, 190.0], [712.0, 220.0], [726.0, 232.0]], 8), 1.0, 4.0, 2.0, INK);
    cv.stroke(&[[690.0, 238.0], [710.0, 244.0], [730.0, 238.0]], 1.0, 3.0, 1.0, INK);
    let maw = bez(&[[600.0, 265.0], [650.0, 250.0], [770.0, 250.0], [815.0, 262.0], [800.0, 320.0], [760.0, 365.0], [700.0, 368.0], [640.0, 362.0], [610.0, 320.0], [600.0, 265.0]], 10);
    cv.fill(&maw, [0.10, 0.0, 0.01, 1.0]);
    cv.fill(&bez(&[[640.0, 330.0], [670.0, 310.0], [740.0, 310.0], [775.0, 330.0], [740.0, 355.0], [680.0, 356.0], [640.0, 330.0]], 8), [0.45, 0.06, 0.08, 1.0]);
    for i in 0..9u32 {
        let t = i as f32 / 8.0;
        let x = 610.0 + 200.0 * t;
        let top = 256.0 + 10.0 * (2.0 * t - 1.0).powi(2);
        let l = 34.0 - 14.0 * (2.0 * t - 1.0).abs() + 8.0 * hash(i);
        let fang = vec![[x - 8.0, top], [x + 8.0, top], [x + 1.0, top + l]];
        cv.fill(&fang, BONE);
        cv.outline(&fang, 1.5);
        let bot = 360.0 - 6.0 * (2.0 * t - 1.0).powi(2);
        let fang = vec![[x + 6.0, bot], [x + 18.0, bot], [x + 12.0, bot - l * 0.7]];
        cv.fill(&fang, BONE);
        cv.outline(&fang, 1.5);
    }
    cv.outline(&maw, 3.5);
    // Taloned hand reaching across the left of the panel.
    let arm = bez(&[[560.0, 420.0], [520.0, 360.0], [460.0, 320.0], [400.0, 300.0], [390.0, 260.0], [430.0, 240.0], [470.0, 250.0], [520.0, 270.0], [590.0, 330.0], [640.0, 420.0]], 10);
    cv.fill(&arm, YOMA_SKIN);
    cv.hatch(&arm, [0.06, 0.03, 0.03, 0.8], -0.5, 6.0, 1.8);
    cv.outline(&arm, 3.5);
    for (i, (bx, by, tx, ty)) in [(400.0f32, 262.0f32, 150.0f32, 120.0f32), (392.0, 280.0, 120.0, 230.0), (400.0, 298.0, 150.0, 330.0), (420.0, 306.0, 240.0, 390.0), (440.0, 246.0, 300.0, 60.0)].into_iter().enumerate() {
        let mid = [(bx + tx) * 0.5 + 10.0, (by + ty) * 0.5 - 30.0];
        let finger = bez(&[[bx, by], mid, mid, [tx, ty]], 12);
        cv.stroke(&finger, 26.0 - i as f32, 18.0, 6.0, YOMA_SKIN);
        let k = finger.len() - 4;
        let nail = bez(&[finger[k], [tx + (tx - bx) * 0.08, ty + (ty - by) * 0.08 - 6.0], [tx + (tx - bx) * 0.14, ty + (ty - by) * 0.14], [tx + (tx - bx) * 0.22, ty + (ty - by) * 0.22 + 4.0]], 10);
        cv.stroke(&nail, 9.0, 6.0, 0.5, [0.12, 0.10, 0.10, 1.0]);
        cv.stroke(&finger, 0.5, 3.0, 1.0, INK);
        for j in [0.45f32, 0.7] {
            let p = finger[(j * finger.len() as f32) as usize];
            cv.stroke(&[[p[0] - 6.0, p[1] - 5.0], [p[0] + 6.0, p[1] + 5.0]], 0.5, 2.0, 0.5, INK);
        }
    }
    cv.clip(&frame);
    cv.outline(&frame, 9.0);
    cv.stroke(&[frame[0], frame[1]], 3.0, 3.0, 3.0, [0.8, 0.1, 0.1, 1.0]);
    cv
}

/// Design size of the crit silhouette (square).
pub const CRIT_W: f32 = 600.0;

/// SOLID crit: a Claymore in ink silhouette at the end of a cut, cape
/// flaring, greatsword swept out, bone rim light along the edges.
pub fn crit_slash(px_w: u32) -> Canvas {
    let mut cv = Canvas::new(px_w, px_w, CRIT_W);
    let figure: Vec<Vec<P>> = vec![
        bez(&[[300.0, 200.0], [220.0, 260.0], [120.0, 300.0], [40.0, 330.0], [120.0, 360.0], [150.0, 400.0], [200.0, 470.0], [240.0, 420.0], [280.0, 360.0], [320.0, 260.0]], 10),
        bez(&[[300.0, 120.0], [320.0, 90.0], [350.0, 90.0], [360.0, 120.0], [366.0, 150.0], [350.0, 170.0], [345.0, 180.0], [390.0, 190.0], [400.0, 220.0], [390.0, 300.0], [380.0, 330.0], [450.0, 400.0], [500.0, 520.0], [470.0, 530.0], [420.0, 430.0], [370.0, 390.0], [340.0, 380.0], [300.0, 440.0], [240.0, 540.0], [210.0, 530.0], [260.0, 420.0], [300.0, 350.0], [300.0, 300.0], [290.0, 220.0], [300.0, 180.0], [310.0, 170.0], [296.0, 150.0], [300.0, 120.0]], 8),
        bez(&[[296.0, 130.0], [290.0, 80.0], [330.0, 70.0], [360.0, 80.0], [376.0, 100.0], [372.0, 150.0], [360.0, 160.0], [350.0, 120.0], [320.0, 110.0], [296.0, 130.0]], 8),
        bez(&[[330.0, 185.0], [360.0, 170.0], [410.0, 175.0], [420.0, 210.0], [400.0, 222.0], [370.0, 210.0], [330.0, 200.0]], 8),
        vec![[390.0, 200.0], [470.0, 230.0], [480.0, 250.0], [400.0, 232.0]],
        vec![[470.0, 228.0], [600.0, 150.0], [606.0, 158.0], [482.0, 252.0]],
        vec![[455.0, 215.0], [470.0, 210.0], [500.0, 262.0], [486.0, 268.0]],
    ];
    for f in &figure {
        cv.ring(f, 12.0, [0.0, 0.0, 0.0, 0.8]);
    }
    for f in &figure {
        cv.ring(f, 6.0, BONE);
    }
    for f in &figure {
        cv.fill(f, [0.02, 0.0, 0.0, 1.0]);
    }
    cv.stroke(&[[480.0, 236.0], [598.0, 158.0]], 1.0, 4.0, 0.5, [1.0, 1.0, 1.0, 1.0]);
    cv
}

/// Crescent sword-slash streak (white, tapered), aspect 2:1.
pub fn slash_streak(px_w: u32) -> Canvas {
    let mut cv = Canvas::new(px_w, px_w / 2, 1000.0);
    let arc = bez(&[[20.0, 470.0], [300.0, 340.0], [650.0, 150.0], [990.0, 20.0]], 40);
    cv.stroke(&arc, 0.0, 70.0, 0.0, [0.75, 0.80, 0.90, 0.35]);
    cv.stroke(&arc, 0.0, 34.0, 0.0, [1.0, 1.0, 1.0, 0.95]);
    cv
}

pub const FLASH_ART: &str = "inkart/flash";
pub const CLAW_ART: &str = "inkart/claw";
pub const CRIT_ART: &str = "inkart/crit";
pub const SLASH_ART: &str = "inkart/slash";
/// Plain white panel shape for the contact flash frame.
pub const PANEL_FLASH: &str = "inkart/panel-flash";

/// The cut-in panel silhouette in white (tinted per hit at draw time).
pub fn panel_flash(px_w: u32) -> Canvas {
    let mut cv = Canvas::new(px_w, (px_w as f32 * PANEL_H / PANEL_W) as u32, PANEL_W);
    cv.fill(&panel(PANEL_W, PANEL_H, SLANT), [1.0, 1.0, 1.0, 1.0]);
    cv
}

/// Every cut-in texture: (key, width, height, RGBA8).
pub fn bake_all() -> Vec<(&'static str, u32, u32, Vec<u8>)> {
    [
        (FLASH_ART, clare_flash(960)),
        (CLAW_ART, yoma_claw(960)),
        (CRIT_ART, crit_slash(480)),
        (SLASH_ART, slash_streak(800)),
        (PANEL_FLASH, panel_flash(250)),
    ]
    .into_iter()
    .map(|(key, cv)| {
        let px = cv.rgba8();
        (key, cv.w, cv.h, px)
    })
    .collect()
}
