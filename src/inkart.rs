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

thread_local! {
    /// Set while a sliced bake records a job's drawing calls.
    static RECORDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// RGBA canvas (premultiplied while painting).
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    s: f32,
    px: Vec<[f32; 4]>,
    /// Rows [y0, y1) this canvas rasterises (a band of a sliced bake).
    rows: (i32, i32),
    /// Some: drawing calls are recorded here instead of rasterised.
    ops: Option<Vec<Op>>,
}

type Paint = Box<dyn Fn(f32, f32) -> Rgba>;

/// One recorded drawing call (see Canvas::recorder).
enum Op {
    Fill(Vec<P>, Paint),
    Clip(Vec<P>),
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
        Self { w, h, s: w as f32 / design_w, px: vec![[0.0; 4]; (w * h) as usize], rows: (0, h as i32), ops: None }
    }

    /// Canvas::new, or a recorder while a sliced bake records a job.
    fn make(w: u32, h: u32, design_w: f32) -> Self {
        if RECORDING.with(|r| r.get()) {
            Self::recorder(w, h, design_w)
        } else {
            Self::new(w, h, design_w)
        }
    }

    /// A canvas that records its drawing calls instead of rasterising, so
    /// the picture can be replayed a band of rows at a time (wasm bake).
    fn recorder(w: u32, h: u32, design_w: f32) -> Self {
        let mut c = Self::new(w, h, design_w);
        c.px = Vec::new();
        c.ops = Some(Vec::new());
        c
    }

    /// Replay the recorded calls of rec into rows [y0, y1) of this canvas.
    fn replay(&mut self, rec: &Canvas, y0: i32, y1: i32) {
        self.rows = (y0.max(0), y1.min(self.h as i32));
        for op in rec.ops.iter().flatten() {
            match op {
                Op::Fill(pts, paint) => self.raster_fill(pts, paint.as_ref()),
                Op::Clip(pts) => self.clip(pts),
            }
        }
        self.rows = (0, self.h as i32);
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
        let y0 = (lo[1].floor() as i32).max(self.rows.0);
        let x1 = (hi[0].ceil() as i32 + 1).min(self.w as i32);
        let y1 = (hi[1].ceil() as i32 + 1).min(self.rows.1);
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
    pub fn fill_with(&mut self, pts: &[P], paint: impl Fn(f32, f32) -> Rgba + 'static) {
        if let Some(ops) = self.ops.as_mut() {
            if pts.len() >= 3 {
                ops.push(Op::Fill(pts.to_vec(), Box::new(paint)));
            }
            return;
        }
        self.raster_fill(pts, &paint);
    }

    fn raster_fill(&mut self, pts: &[P], paint: &dyn Fn(f32, f32) -> Rgba) {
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
        self.fill_with(pts, move |_, _| c);
    }

    /// Screentone dots on a 45-degree pixel grid; cover is the ink area 0..1.
    pub fn tone(&mut self, pts: &[P], c: Rgba, pitch: f32, cover: impl Fn(f32, f32) -> f32 + 'static) {
        let s = self.s;
        self.fill_with(pts, move |x, y| {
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
        self.fill_with(pts, move |x, y| {
            let v = (x * -sa + y * ca) / gap;
            let d = (v - v.round()).abs() * gap * s;
            [c[0], c[1], c[2], c[3] * (width * s * 0.5 - d + 0.5).clamp(0.0, 1.0)]
        });
    }

    /// Tapered brush stroke: width w0 at the start, wm mid-way, w1 at the
    /// end (a manga G-pen line).
    pub fn stroke(&mut self, pts: &[P], w0: f32, wm: f32, w1: f32, c: Rgba) {
        let poly = stroke_poly(pts, w0, wm, w1);
        if poly.len() >= 3 {
            self.fill(&poly, c);
        }
    }

    /// Fill a shape, but only inside another shape (eyes: iris in the lids).
    pub fn fill_in(&mut self, pts: &[P], clipper: &[P], paint: impl Fn(f32, f32) -> Rgba + 'static) {
        let Some(m) = self.mask(clipper) else { return };
        let s = self.s;
        self.fill_with(pts, move |x, y| {
            let (lx, ly) = ((x * s) as i32 - m.x0, (y * s) as i32 - m.y0);
            let k = if lx < 0 || ly < 0 || lx >= m.w || ly >= m.h { 0.0 } else { m.cov[(ly * m.w + lx) as usize].min(1.0) };
            let c = paint(x, y);
            [c[0], c[1], c[2], c[3] * k]
        });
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
        if let Some(ops) = self.ops.as_mut() {
            ops.push(Op::Clip(pts.to_vec()));
            return;
        }
        let m = self.mask(pts);
        for y in self.rows.0..self.rows.1 {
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

/// Outline polygon of a tapered stroke: width w0 at the start, wm mid-way
/// and w1 at the end.
pub fn stroke_poly(pts: &[P], w0: f32, wm: f32, w1: f32) -> Vec<P> {
    let n = pts.len();
    if n < 2 {
        return Vec::new();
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
    l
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
    let mut cv = Canvas::make(px_w, (px_w as f32 * PANEL_H / PANEL_W) as u32, PANEL_W);
    let frame = panel(PANEL_W, PANEL_H, SLANT);
    cv.fill(&frame, PAPER);
    cv.tone(&frame, [0.55, 0.58, 0.64, 1.0], 5.0, move |x, _| ((x - 520.0) / 480.0).clamp(0.0, 1.0) * 0.55);
    focus_lines(&mut cv, [330.0, 190.0], 230.0, 900.0, 90, INK, 11);
    // Pauldrons and the body suit.
    let body = bez(&[[120.0, 420.0], [140.0, 360.0], [200.0, 330.0], [270.0, 318.0], [330.0, 312.0], [400.0, 320.0], [450.0, 340.0], [500.0, 360.0], [520.0, 400.0], [530.0, 420.0]], 10);
    cv.fill(&body, ARMOR);
    let suit = bez(&[[255.0, 420.0], [262.0, 370.0], [275.0, 340.0], [300.0, 330.0], [330.0, 330.0], [352.0, 345.0], [362.0, 420.0]], 8);
    cv.fill(&suit, [0.88, 0.87, 0.85, 1.0]);
    cv.tone(&suit, INK, 4.0, move |x, _| ((x - 300.0) / 60.0).clamp(0.0, 1.0) * 0.5);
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
    cv.tone(&neck, INK, 4.0, move |_, y| (1.0 - (y - 250.0) / 40.0).clamp(0.0, 1.0) * 0.7);
    let collar = bez(&[[280.0, 292.0], [310.0, 300.0], [340.0, 302.0], [362.0, 294.0], [366.0, 320.0], [368.0, 340.0], [364.0, 352.0], [330.0, 362.0], [300.0, 360.0], [276.0, 352.0], [274.0, 330.0], [276.0, 310.0], [280.0, 292.0]], 6);
    cv.fill(&collar, [0.05, 0.05, 0.06, 1.0]);
    cv.stroke(&bez(&[[282.0, 300.0], [310.0, 308.0], [340.0, 309.0], [362.0, 301.0]], 8), 1.0, 2.5, 1.0, [0.45, 0.46, 0.5, 1.0]);
    // Claymore cross on the collar.
    cv.fill(&[[326.0, 318.0], [332.0, 318.0], [331.0, 352.0], [327.0, 352.0]], SILVER);
    cv.fill(&[[316.0, 328.0], [342.0, 328.0], [342.0, 333.0], [316.0, 333.0]], SILVER);
    // Back hair mass (behind the face).
    let back = bez(&[[220.0, 270.0], [200.0, 200.0], [205.0, 110.0], [260.0, 60.0], [320.0, 20.0], [420.0, 40.0], [440.0, 120.0], [455.0, 170.0], [436.0, 214.0], [404.0, 226.0]], 12);
    cv.fill(&back, HAIR_SHADE);
    cv.hatch(&back, [0.25, 0.22, 0.16, 0.8], 1.2, 5.0, 1.5);
    // Face: three-quarter view looking right; angular jaw, sharp chin.
    let mut face = bez(&[[250.0, 120.0], [300.0, 100.0], [370.0, 100.0], [392.0, 140.0], [402.0, 172.0], [398.0, 210.0], [386.0, 236.0]], 10);
    face.extend([[376.0, 262.0], [358.0, 282.0], [346.0, 298.0], [326.0, 292.0], [296.0, 280.0], [270.0, 262.0], [252.0, 240.0], [238.0, 205.0], [238.0, 160.0]]);
    cv.fill(&face, SKIN);
    // Cel shadow on the far cheek and a hard shadow under the jaw.
    let shade = bez(&[[244.0, 160.0], [262.0, 190.0], [268.0, 230.0], [300.0, 268.0], [280.0, 262.0], [252.0, 240.0], [238.0, 205.0], [238.0, 175.0], [244.0, 160.0]], 8);
    cv.tone(&shade, INK, 4.0, move |_, _| 0.45);
    cv.tone(&[[300.0, 276.0], [346.0, 298.0], [372.0, 268.0], [330.0, 282.0]], INK, 4.0, move |_, _| 0.6);
    cv.outline(&face, 3.0);
    // Cheekbone crease and the jaw line, inked sharper.
    cv.stroke(&[[392.0, 232.0], [376.0, 262.0], [358.0, 282.0], [346.0, 298.0]], 1.0, 4.5, 2.0, INK);
    cv.stroke(&[[286.0, 238.0], [318.0, 270.0], [346.0, 298.0]], 0.5, 3.0, 2.5, INK);
    // Ear peeking out of the hair.
    let ear = bez(&[[240.0, 180.0], [222.0, 172.0], [218.0, 205.0], [242.0, 214.0]], 8);
    cv.fill(&ear, SKIN);
    cv.stroke(&ear, 1.0, 3.0, 1.0, INK);
    // Eyes: narrow slits under a heavy flat upper lid, silver iris with a
    // small pupil, brows low and angled down toward the nose.
    for (cx, cy, rw) in [(298.0f32, 184.0f32, 33.0f32), (367.0, 183.0, 22.0)] {
        let white = bez(&[[cx - rw, cy + 3.0], [cx - rw * 0.4, cy - 8.0], [cx + rw * 0.5, cy - 9.0], [cx + rw, cy - 5.0], [cx + rw * 0.5, cy + 6.0], [cx - rw * 0.3, cy + 7.0], [cx - rw, cy + 3.0]], 8);
        cv.fill(&white, BONE);
        let iris = ellipse([cx + rw * 0.22, cy - 1.0], rw * 0.36, 9.5, 0.0);
        cv.fill_in(&iris, &white, move |_, y| {
            let t = ((y - (cy - 10.0)) / 19.0).clamp(0.0, 1.0);
            [SILVER[0] * (0.42 + 0.58 * t), SILVER[1] * (0.42 + 0.58 * t), SILVER[2] * (0.5 + 0.5 * t), 1.0]
        });
        cv.fill_in(&ellipse([cx + rw * 0.22, cy - 1.0], 2.8, 5.2, 0.0), &white, move |_, _| [0.06, 0.07, 0.1, 1.0]);
        let ring = ellipse([cx + rw * 0.22, cy - 1.0], rw * 0.36, 9.5, 0.0);
        cv.fill_in(&stroke_ring(&ring, 1.6), &white, move |_, _| INK);
        cv.fill(&ellipse([cx + rw * 0.3, cy - 4.0], 2.0, 1.7, 0.0), [1.0, 1.0, 1.0, 1.0]);
        // Heavy flat upper lid ending in a sharp outer flick; thin lower lid.
        let lid = bez(&[[cx - rw - 3.0, cy + 4.0], [cx - rw * 0.4, cy - 11.0], [cx + rw * 0.5, cy - 12.0], [cx + rw + 3.0, cy - 6.0]], 12);
        cv.stroke(&lid, 2.0, 8.5, 3.0, INK);
        cv.stroke(&[[cx + rw, cy - 6.0], [cx + rw + 14.0, cy - 12.0]], 3.5, 2.0, 0.4, INK);
        cv.stroke(&bez(&[[cx - rw * 0.7, cy + 8.0], [cx - rw * 0.2, cy + 9.0], [cx + rw * 0.4, cy + 8.0], [cx + rw * 0.9, cy + 4.0]], 6), 0.3, 1.6, 0.4, INK);
        // Brow: low, thick at the outer end, driving down toward the nose.
        cv.stroke(&[[cx - rw * 1.05, cy - 25.0], [cx - rw * 0.1, cy - 20.0], [cx + rw * 0.95, cy - 13.0]], 1.5, 7.0, 3.0, INK);
    }
    // Nose and a set, flat mouth.
    cv.stroke(&[[354.0, 210.0], [364.0, 234.0], [352.0, 238.0]], 0.5, 2.5, 1.5, INK);
    cv.stroke(&bez(&[[322.0, 268.0], [334.0, 265.0], [348.0, 265.0], [360.0, 269.0]], 6), 0.5, 3.2, 0.5, INK);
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
    cv.tone(&crown, [0.5, 0.45, 0.32, 1.0], 4.0, move |_, _| 0.35);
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
    cv.fill_with(&blade, move |x, y| {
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

/// Point at an angle (radians, y down) and distance from a base.
fn along(p: P, a: f32, d: f32) -> P {
    [p[0] + a.cos() * d, p[1] + a.sin() * d]
}

/// One gaunt, knuckled finger: three bones with joints, ending in a hooked
/// talon. angle in radians (pi = pointing left), curl bends it each joint.
fn clawed_finger(cv: &mut Canvas, base: P, angle: f32, lens: [f32; 3], curl: f32, wdt: f32) {
    let mut pts = vec![base];
    let mut a = angle;
    for l in lens {
        let p = along(*pts.last().unwrap(), a, l);
        pts.push(p);
        a += curl;
    }
    let outer = stroke_poly(&pts, wdt + 7.0, wdt * 0.8 + 7.0, wdt * 0.45 + 7.0);
    cv.fill(&outer, INK);
    let bone = stroke_poly(&pts, wdt, wdt * 0.8, wdt * 0.45);
    cv.fill(&bone, YOMA_SKIN);
    cv.hatch(&bone, [0.06, 0.03, 0.03, 0.75], -0.4, 5.0, 1.5);
    // Knuckles: bony knobs at the joints with a crease.
    for (i, p) in pts.iter().enumerate().skip(1).take(2) {
        let r = wdt * (0.62 - 0.12 * i as f32);
        let knob = ellipse(*p, r, r * 0.9, 0.0);
        cv.fill(&knob, [0.44, 0.39, 0.35, 1.0]);
        cv.outline(&knob, 2.4);
        cv.stroke(&[along(*p, a - 1.9, r * 0.9), along(*p, a + 1.2, r * 0.9)], 0.4, 2.0, 0.4, INK);
    }
    // Hooked talon: keeps turning toward the palm.
    let tip = pts[3];
    let mut q = vec![tip];
    let mut ta = a;
    let mut cur = tip;
    for _ in 0..12 {
        cur = along(cur, ta, 4.6 + 0.0);
        ta += 0.14;
        q.push(cur);
    }
    cv.fill(&stroke_poly(&q, wdt * 0.55 + 5.0, wdt * 0.38 + 5.0, 3.0), INK);
    cv.fill(&stroke_poly(&q, wdt * 0.5, wdt * 0.3, 0.8), [0.86, 0.82, 0.72, 1.0]);
    cv.stroke(&q[1..8], 0.4, 1.8, 0.3, [0.3, 0.26, 0.22, 1.0]);
}

/// Claw: a gaunt yoma face lunging out of a blood panel, hair wild, skin
/// stretched over the skull, a heavy knuckled hand with hooked talons
/// reaching across the frame.
pub fn yoma_claw(px_w: u32) -> Canvas {
    let mut cv = Canvas::make(px_w, (px_w as f32 * PANEL_H / PANEL_W) as u32, PANEL_W);
    let frame = panel(PANEL_W, PANEL_H, SLANT);
    cv.fill_with(&frame, move |x, _| {
        let t = (x / PANEL_W).clamp(0.0, 1.0);
        [BLOOD[0] * (0.5 + 0.7 * t), BLOOD[1], BLOOD[2], 1.0]
    });
    cv.tone(&frame, INK, 5.0, move |x, _| ((620.0 - x) / 620.0).clamp(0.0, 1.0) * 0.6);
    focus_lines(&mut cv, [704.0, 190.0], 210.0, 1000.0, 80, [0.98, 0.92, 0.85, 0.9], 29);
    let hair_col: Rgba = [0.17, 0.13, 0.10, 1.0];
    // Wild ragged hair flying out behind the skull: long jagged strands.
    for i in 0..30u32 {
        let t = i as f32 / 29.0;
        let a = std::f32::consts::PI * (0.92 + 1.16 * t) + (hash(i + 90) - 0.5) * 0.25;
        let root = [704.0 + a.cos() * 96.0, 125.0 + a.sin() * 104.0];
        let len = 90.0 + 120.0 * hash(i + 3);
        let bend = (hash(i + 40) - 0.5) * 70.0;
        let d = [a.cos(), a.sin()];
        let nrm = [-d[1], d[0]];
        let path = bez(&[root, [root[0] + d[0] * len * 0.35 + nrm[0] * bend * 0.4, root[1] + d[1] * len * 0.35 + nrm[1] * bend * 0.4], [root[0] + d[0] * len * 0.7 + nrm[0] * bend, root[1] + d[1] * len * 0.7 + nrm[1] * bend], [root[0] + d[0] * len + nrm[0] * bend * 1.6, root[1] + d[1] * len + nrm[1] * bend * 1.6]], 10);
        let wdt = 24.0 + 12.0 * hash(i + 7);
        cv.fill(&stroke_poly(&path, wdt + 6.0, wdt * 0.6 + 6.0, 3.0), INK);
        cv.fill(&stroke_poly(&path, wdt, wdt * 0.55, 1.0), hair_col);
        cv.stroke(&path[1..8], 0.5, 2.0, 0.4, [0.5, 0.42, 0.34, 0.8]);
    }
    // Neck: cords and hollows.
    let neck = vec![[660.0, 360.0], [748.0, 360.0], [770.0, 440.0], [640.0, 440.0]];
    cv.fill(&neck, YOMA_SKIN);
    cv.hatch(&neck, [0.06, 0.03, 0.03, 0.8], 1.2, 5.0, 1.8);
    cv.stroke(&[[672.0, 372.0], [664.0, 420.0], [652.0, 440.0]], 3.0, 5.0, 2.0, INK);
    cv.stroke(&[[736.0, 372.0], [744.0, 420.0], [758.0, 440.0]], 3.0, 5.0, 2.0, INK);
    cv.outline(&neck, 3.5);
    // Ears: long, torn points.
    for ear in [vec![[596.0, 120.0], [524.0, 66.0], [530.0, 112.0], [600.0, 210.0]], vec![[812.0, 120.0], [888.0, 62.0], [880.0, 112.0], [808.0, 210.0]]] {
        cv.fill(&ear, YOMA_SKIN);
        cv.outline(&ear, 3.0);
    }
    // Skull: high brow, hard cheekbones, sunken cheeks, narrow jaw.
    let head = bez(&[[592.0, 110.0], [596.0, 50.0], [650.0, 10.0], [706.0, 10.0], [762.0, 10.0], [808.0, 50.0], [814.0, 115.0], [822.0, 160.0], [812.0, 200.0], [790.0, 240.0], [776.0, 270.0], [784.0, 320.0], [748.0, 372.0], [736.0, 388.0], [722.0, 394.0], [704.0, 394.0], [684.0, 394.0], [670.0, 388.0], [658.0, 372.0], [626.0, 320.0], [634.0, 270.0], [620.0, 240.0], [598.0, 200.0], [588.0, 160.0], [592.0, 110.0]], 10);
    cv.fill(&head, YOMA_SKIN);
    cv.hatch(&head, [0.08, 0.05, 0.05, 0.6], 0.7, 7.0, 1.5);
    // Sunken cheeks and temples (dark hollows), cheekbones catching light.
    for (cx, rot) in [(646.0f32, 0.18f32), (762.0, -0.18)] {
        let hollow = ellipse([cx, 270.0], 22.0, 52.0, rot);
        cv.fill(&hollow, [0.05, 0.03, 0.03, 0.62]);
        cv.hatch(&hollow, [0.0, 0.0, 0.0, 0.8], 0.4, 4.0, 1.4);
        cv.fill(&ellipse([cx + 4.0 * rot.signum() * -1.0 + 0.0, 205.0], 24.0, 9.0, -rot), [0.56, 0.5, 0.45, 0.65]);
        cv.stroke(&[[cx - 30.0 * rot.signum(), 218.0], [cx + 4.0, 236.0], [cx + 12.0 * rot.signum(), 300.0]], 1.0, 3.5, 0.8, INK);
    }
    cv.fill(&bez(&[[690.0, 28.0], [718.0, 22.0], [740.0, 30.0], [716.0, 52.0], [690.0, 28.0]], 6), [0.52, 0.47, 0.42, 0.55]);
    // Veins pulled tight across the forehead.
    cv.stroke(&bez(&[[640.0, 96.0], [668.0, 78.0], [700.0, 76.0], [720.0, 86.0]], 8), 0.5, 2.0, 0.4, [0.12, 0.05, 0.08, 0.9]);
    cv.stroke(&bez(&[[784.0, 100.0], [756.0, 80.0], [736.0, 80.0], [724.0, 90.0]], 8), 0.5, 2.0, 0.4, [0.12, 0.05, 0.08, 0.9]);
    cv.outline(&head, 4.0);
    // Deep sockets and burning slit eyes under hard brow ridges.
    for (cx, s) in [(652.0f32, 1.0f32), (756.0, -1.0)] {
        let socket = ellipse([cx, 172.0], 40.0, 22.0, 0.32 * s);
        cv.fill(&socket, [0.06, 0.03, 0.03, 1.0]);
        let eye = bez(&[[cx - 32.0, 168.0 + 8.0 * s], [cx - 8.0, 158.0], [cx + 12.0, 160.0], [cx + 32.0, 170.0 - 8.0 * s], [cx + 8.0, 182.0], [cx - 12.0, 182.0], [cx - 32.0, 168.0 + 8.0 * s]], 8);
        cv.fill_with(&eye, move |x, y| {
            let d = (((x - cx) / 28.0).powi(2) + ((y - 171.0) / 11.0).powi(2)).sqrt();
            let k = (1.25 - d).clamp(0.45, 1.0);
            [YOMA_EYE[0] * k + 0.05, YOMA_EYE[1] * k, YOMA_EYE[2] * k, 1.0]
        });
        cv.fill(&ellipse([cx + 2.0 * s, 171.0], 2.6, 11.0, 0.0), INK);
        cv.outline(&eye, 2.4);
        cv.stroke(&[[cx - 48.0 * s, 126.0], [cx - 10.0 * s, 142.0], [cx + 34.0 * s, 160.0]], 2.0, 11.0, 3.0, INK);
        for k in 0..3 {
            let y = 196.0 + k as f32 * 12.0;
            cv.stroke(&[[cx - 26.0 * s, y], [cx + 14.0 * s, y + 7.0]], 0.4, 2.2, 0.4, [0.1, 0.05, 0.05, 0.9]);
        }
    }
    // Skeletal nose.
    cv.stroke(&[[706.0, 160.0], [700.0, 214.0], [696.0, 238.0]], 1.0, 4.0, 2.5, INK);
    cv.fill(&ellipse([690.0, 250.0], 6.0, 3.0, 0.3), INK);
    cv.fill(&ellipse([720.0, 250.0], 6.0, 3.0, -0.3), INK);
    // Stretched grin: skin drawn tight toward the ears, jagged fangs.
    for (x0, x1, y0, y1) in [(625.0f32, 598.0f32, 290.0f32, 258.0f32), (785.0, 812.0, 290.0, 258.0), (630.0, 604.0, 298.0, 286.0), (780.0, 806.0, 298.0, 286.0)] {
        cv.stroke(&[[x0, y0], [(x0 + x1) * 0.5, (y0 + y1) * 0.5 + 6.0], [x1, y1]], 0.5, 3.0, 0.5, INK);
    }
    let maw = bez(&[[625.0, 290.0], [660.0, 274.0], [750.0, 274.0], [785.0, 290.0], [775.0, 340.0], [740.0, 374.0], [704.0, 376.0], [668.0, 374.0], [634.0, 340.0], [625.0, 290.0]], 10);
    cv.fill(&maw, [0.09, 0.0, 0.01, 1.0]);
    cv.fill(&bez(&[[650.0, 346.0], [676.0, 328.0], [736.0, 328.0], [762.0, 346.0], [738.0, 366.0], [684.0, 366.0], [650.0, 346.0]], 8), [0.42, 0.05, 0.07, 1.0]);
    for i in 0..9u32 {
        let t = i as f32 / 8.0;
        let x = 636.0 + 140.0 * t;
        let lip = 281.0 - 6.0 * (1.0 - (2.0 * t - 1.0).powi(2));
        let l = 22.0 + 26.0 * hash(i + 200) + if i % 4 == 2 { 12.0 } else { 0.0 };
        let lean = (hash(i + 220) - 0.5) * 12.0;
        let fang = vec![[x - 6.0, lip - 2.0], [x + 6.0, lip - 2.0], [x + lean, lip + l]];
        cv.fill(&fang, BONE);
        cv.outline(&fang, 1.5);
        if i < 8 {
            let bx = x + 8.0 + 140.0 / 16.0;
            let bl = 14.0 + 18.0 * hash(i + 240);
            let by = 372.0 - 8.0 * (2.0 * t - 1.0).powi(2);
            let low = vec![[bx - 5.0, by], [bx + 5.0, by], [bx + (hash(i + 260) - 0.5) * 8.0, by - bl]];
            cv.fill(&low, [0.88, 0.84, 0.74, 1.0]);
            cv.outline(&low, 1.4);
        }
    }
    cv.outline(&maw, 3.5);
    // Fringe: ragged strands hanging over the brow.
    for i in 0..11u32 {
        let t = i as f32 / 10.0;
        let x = 604.0 + 200.0 * t;
        let root = [x, 40.0 + 30.0 * (2.0 * t - 1.0).powi(2) + 14.0];
        let len = 54.0 + 70.0 * hash(i + 300);
        let sway = (hash(i + 320) - 0.5) * 60.0;
        let path = bez(&[root, [root[0] + sway * 0.2, root[1] + len * 0.35], [root[0] + sway * 0.7, root[1] + len * 0.7], [root[0] + sway, root[1] + len]], 8);
        let wdt = 24.0 + 8.0 * hash(i + 340);
        cv.fill(&stroke_poly(&path, wdt + 5.0, wdt * 0.55 + 5.0, 2.0), INK);
        cv.fill(&stroke_poly(&path, wdt, wdt * 0.5, 0.8), hair_col);
        cv.stroke(&path[1..7], 0.4, 1.8, 0.3, [0.5, 0.42, 0.34, 0.8]);
    }
    // Heavy forearm and palm, wrist bones standing out.
    let arm = stroke_poly(&[[640.0, 450.0], [580.0, 392.0], [510.0, 330.0], [452.0, 282.0]], 130.0, 112.0, 86.0);
    cv.fill(&arm, YOMA_SKIN);
    cv.hatch(&arm, [0.06, 0.03, 0.03, 0.8], -0.5, 6.0, 1.8);
    for off in [-26.0f32, 4.0, 30.0] {
        cv.stroke(&[[610.0 + off * 0.7, 425.0 + off * 0.7], [540.0 + off * 0.5, 360.0 - off * 0.2], [478.0, 304.0 + off * 0.3]], 1.0, 3.0, 1.0, INK);
    }
    cv.outline(&arm, 3.5);
    let palm = ellipse([430.0, 252.0], 76.0, 66.0, -0.55);
    cv.fill(&palm, YOMA_SKIN);
    cv.hatch(&palm, [0.06, 0.03, 0.03, 0.7], 0.5, 6.0, 1.6);
    cv.outline(&palm, 3.5);
    let deg = std::f32::consts::PI / 180.0;
    // Thumb (short), then the four long fingers back to front.
    clawed_finger(&mut cv, [440.0, 300.0], 118.0 * deg, [40.0, 32.0, 26.0], -0.30, 34.0);
    for (base, ang, sc, w) in [([392.0f32, 214.0f32], 212.0f32, 1.0f32, 38.0f32), ([380.0, 246.0], 190.0, 1.12, 41.0), ([386.0, 278.0], 168.0, 1.04, 40.0), ([404.0, 304.0], 146.0, 0.86, 35.0)] {
        clawed_finger(&mut cv, base, ang * deg, [66.0 * sc, 54.0 * sc, 44.0 * sc], -0.30, w);
    }
    cv.clip(&frame);
    cv.outline(&frame, 9.0);
    cv.stroke(&[frame[0], frame[1]], 3.0, 3.0, 3.0, [0.8, 0.1, 0.1, 1.0]);
    cv
}

/// Design size of the crit silhouette (square).
pub const CRIT_W: f32 = 600.0;

/// SOLID crit: a Claymore in ink silhouette lunging along a diagonal, weight
/// on the front leg, greatsword swept up-right at the end of a cut, a
/// tattered cape streaming back behind her, bone rim light on every edge.
pub fn crit_slash(px_w: u32) -> Canvas {
    let mut cv = Canvas::make(px_w, px_w, CRIT_W);
    let limb = |pts: &[P], a: f32, b: f32, c: f32| stroke_poly(pts, a, b, c);
    // Cape: flows back along the diagonal, ragged hem, two torn tails.
    let mut cape = bez(&[[338.0, 188.0], [290.0, 166.0], [200.0, 188.0], [110.0, 236.0]], 12);
    cape.extend([[92.0, 262.0], [120.0, 286.0], [80.0, 314.0], [130.0, 336.0], [100.0, 372.0], [160.0, 368.0], [146.0, 424.0], [198.0, 380.0], [214.0, 436.0], [240.0, 372.0], [276.0, 352.0], [290.0, 300.0], [304.0, 248.0], [322.0, 222.0]]);
    let mut figure: Vec<Vec<P>> = vec![cape];
    // Torso leaning into the lunge, pauldron over the sword shoulder.
    figure.push(vec![[322.0, 178.0], [378.0, 186.0], [374.0, 228.0], [332.0, 292.0], [272.0, 308.0], [262.0, 262.0], [296.0, 214.0]]);
    figure.push(ellipse([356.0, 192.0], 40.0, 20.0, 0.38));
    // Head thrust forward, bob blown back.
    figure.push(ellipse([360.0, 148.0], 26.0, 31.0, -0.32));
    figure.push(vec![[334.0, 134.0], [338.0, 108.0], [372.0, 102.0], [394.0, 122.0], [396.0, 154.0], [386.0, 170.0], [376.0, 146.0], [350.0, 140.0]]);
    figure.push(vec![[336.0, 120.0], [300.0, 126.0], [280.0, 154.0], [310.0, 146.0], [338.0, 152.0]]);
    // Front leg: deep bend, knee forward, weight on the planted foot.
    figure.push(limb(&[[286.0, 300.0], [344.0, 324.0], [394.0, 366.0]], 48.0, 44.0, 36.0));
    figure.push(limb(&[[394.0, 366.0], [392.0, 420.0], [404.0, 462.0]], 38.0, 28.0, 20.0));
    figure.push(vec![[394.0, 454.0], [446.0, 468.0], [450.0, 486.0], [386.0, 486.0]]);
    // Back leg: driving off, trailing low and straight.
    figure.push(limb(&[[264.0, 304.0], [206.0, 352.0], [150.0, 398.0]], 44.0, 34.0, 28.0));
    figure.push(limb(&[[150.0, 398.0], [100.0, 430.0], [50.0, 452.0]], 28.0, 20.0, 15.0));
    figure.push(vec![[56.0, 440.0], [22.0, 448.0], [26.0, 468.0], [66.0, 462.0]]);
    // Off arm trailing for balance; sword arm driving up the diagonal.
    figure.push(limb(&[[322.0, 208.0], [272.0, 238.0], [236.0, 290.0]], 24.0, 20.0, 14.0));
    figure.push(limb(&[[366.0, 198.0], [424.0, 180.0], [464.0, 132.0]], 30.0, 24.0, 18.0));
    figure.push(ellipse([468.0, 128.0], 15.0, 15.0, 0.0));
    // Greatsword up the diagonal: long tapering blade, cross guard, grip.
    let d = [0.7071f32, -0.7071];
    let n = [0.7071f32, 0.7071];
    let at = |t: f32, o: f32| -> P { [470.0 + d[0] * t + n[0] * o, 124.0 + d[1] * t + n[1] * o] };
    figure.push(vec![at(8.0, -8.0), at(150.0, -6.0), at(190.0, 0.0), at(150.0, 6.0), at(8.0, 8.0)]);
    figure.push(vec![at(4.0, -30.0), at(14.0, -30.0), at(14.0, 30.0), at(4.0, 30.0)]);
    figure.push(vec![at(-34.0, -5.0), at(4.0, -5.0), at(4.0, 5.0), at(-34.0, 5.0)]);
    for f in &figure {
        cv.ring(f, 12.0, [0.0, 0.0, 0.0, 0.8]);
    }
    for f in &figure {
        cv.ring(f, 5.0, BONE);
    }
    for f in &figure {
        cv.fill(f, [0.02, 0.0, 0.0, 1.0]);
    }
    // Cape folds: rim-lit creases streaming back from the shoulders.
    for (i, f) in [
        [[332.0, 200.0], [262.0, 226.0], [196.0, 286.0], [126.0, 346.0]],
        [[322.0, 212.0], [268.0, 262.0], [226.0, 330.0], [204.0, 410.0]],
        [[316.0, 228.0], [286.0, 280.0], [262.0, 330.0], [242.0, 372.0]],
        [[336.0, 192.0], [250.0, 196.0], [170.0, 226.0], [110.0, 262.0]],
    ]
    .into_iter()
    .enumerate()
    {
        cv.stroke(&bez(&f, 12), 0.2, 2.4 - 0.2 * i as f32, 0.2, [0.96, 0.94, 0.88, 0.75]);
    }
    // Edge light on the blade, a glint at the guard.
    cv.stroke(&[at(14.0, -2.0), at(180.0, 0.0)], 1.0, 3.0, 0.4, [1.0, 1.0, 1.0, 1.0]);
    cv
}

/// Crescent sword-slash streak (white, tapered), aspect 2:1.
pub fn slash_streak(px_w: u32) -> Canvas {
    let mut cv = Canvas::make(px_w, px_w / 2, 1000.0);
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
    let mut cv = Canvas::make(px_w, (px_w as f32 * PANEL_H / PANEL_W) as u32, PANEL_W);
    cv.fill(&panel(PANEL_W, PANEL_H, SLANT), [1.0, 1.0, 1.0, 1.0]);
    cv
}

type Job = (&'static str, fn() -> Canvas);
/// Cut-in textures in the order they are needed (FLASH first).
const JOBS: [Job; 6] = [
    (FLASH_ART, || clare_flash(960)),
    (CLAW_ART, || yoma_claw(960)),
    (CRIT_ART, || crit_slash(480)),
    (BRUSH_ART, || crit_brush(BRUSH_TEX_W)),
    (SLASH_ART, || slash_streak(800)),
    (PANEL_FLASH, || panel_flash(250)),
];

/// One baked texture: (key, width, height, RGBA8).
pub type Baked = (&'static str, u32, u32, Vec<u8>);

fn bake_job(job: &Job) -> Baked {
    let cv = (job.1)();
    let px = cv.rgba8();
    (job.0, cv.w, cv.h, px)
}

/// Every cut-in texture, baked on the calling thread (tests, tools).
pub fn bake_all() -> Vec<Baked> {
    JOBS.iter().map(bake_job).collect()
}

/// Rows of a sliced bake done per poll. A 960x384 panel is ~10 slices of
/// this, so each poll stays a few ms instead of one 0.1-0.15 s hitch.
const SLICE_ROWS: i32 = 40;

/// A job recorded once, then rasterised a band of rows per step.
struct Sliced {
    rec: Canvas,
    out: Canvas,
    row: i32,
}

impl Sliced {
    fn start(job: &Job) -> Self {
        RECORDING.with(|r| r.set(true));
        let rec = (job.1)();
        RECORDING.with(|r| r.set(false));
        let out = Canvas::new(rec.w, rec.h, rec.w as f32 / rec.s);
        Self { rec, out, row: 0 }
    }

    /// Rasterise the next band; Some when the texture is complete.
    fn step(&mut self, key: &'static str) -> Option<Baked> {
        let end = (self.row + SLICE_ROWS).min(self.out.h as i32);
        self.out.replay(&self.rec, self.row, end);
        self.row = end;
        if self.row >= self.out.h as i32 {
            Some((key, self.out.w, self.out.h, self.out.rgba8()))
        } else {
            None
        }
    }
}

/// Off-the-startup-path bake. Native: a background thread sends each
/// texture as it finishes. Wasm has no threads, so after a short warm-up it
/// records one job per poll and then rasterises it SLICE_ROWS rows per
/// poll, spreading each texture's cost over several frames.
pub struct Bake {
    #[cfg(not(target_arch = "wasm32"))]
    rx: std::sync::mpsc::Receiver<Baked>,
    next: usize,
    warmup: u32,
    sliced: Option<Sliced>,
    /// Slice the bake by rows on this (native) build too: tests only.
    force_sliced: bool,
    done: bool,
}

/// Frames the wasm build waits before it starts baking.
#[cfg(any(target_arch = "wasm32", test))]
const WASM_WARMUP: u32 = 120;

impl Bake {
    /// Start baking; returns immediately.
    pub fn start() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            // No thread (spawn failure) just means no art: draws skip missing keys.
            let _ = std::thread::Builder::new().name("inkart-bake".into()).spawn(move || {
                for job in JOBS.iter() {
                    if tx.send(bake_job(job)).is_err() {
                        break;
                    }
                }
            });
            Self { rx, next: 0, warmup: 0, sliced: None, force_sliced: false, done: false }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self { next: 0, warmup: WASM_WARMUP, sliced: None, force_sliced: true, done: false }
        }
    }

    /// The wasm slicing path, for native tests.
    #[cfg(test)]
    pub fn start_sliced() -> Self {
        // No background thread: the sliced path never reads the channel.
        let (_tx, rx) = std::sync::mpsc::channel();
        Self { rx, next: 0, warmup: WASM_WARMUP, sliced: None, force_sliced: true, done: false }
    }

    fn slicing(&self) -> bool {
        cfg!(target_arch = "wasm32") || self.force_sliced
    }

    /// Textures that finished since the last poll.
    pub fn poll(&mut self) -> Vec<Baked> {
        let mut out = Vec::new();
        if self.slicing() {
            if self.warmup > 0 {
                self.warmup -= 1;
            } else if let Some(sl) = self.sliced.as_mut() {
                if let Some(b) = sl.step(JOBS[self.next].0) {
                    out.push(b);
                    self.sliced = None;
                    self.next += 1;
                }
            } else if self.next < JOBS.len() {
                // Recording (geometry + call list) is cheap next to rasterising.
                self.sliced = Some(Sliced::start(&JOBS[self.next]));
            }
            self.done = self.next >= JOBS.len();
            return out;
        }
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
        out
    }

    /// Every texture has been handed out.
    pub fn done(&self) -> bool {
        self.done
    }
}

/// Ring outline polygon (constant width) for fill_in.
fn stroke_ring(pts: &[P], wdt: f32) -> Vec<P> {
    let mut p = pts.to_vec();
    p.push(pts[0]);
    p.push(pts[1 % pts.len()]);
    stroke_poly(&p, wdt, wdt, wdt)
}

/// Baked crit brush crescent (replaces the axis-aligned square stamps of
/// chrome::brush_arc, whose ragged edge stair-stepped at 1280x800).
pub const BRUSH_ART: &str = "inkart/brush";
/// Texture width in pixels.
pub const BRUSH_TEX_W: u32 = 768;
/// Texture box around the hit, in screen heights: [x0, y0, x1, y1] with the
/// hit at (0, 0). chrome.rs places the blit from these.
pub const BRUSH_BOX: [f32; 4] = [-0.56, -0.34, 0.18, 0.10];
const BRUSH_R: f32 = 0.21;
const BRUSH_T: f32 = 0.044;
const BRUSH_A0: f32 = 2.7;
const BRUSH_A1: f32 = 0.30;
const BRUSH_RED: Rgba = [0.82, 0.06, 0.05, 1.0];

fn brush_taper(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u.powf(1.5) * (1.0 - u).powf(0.3) / 0.4438
}

/// Smooth 1-D value noise in -1..1.
fn vnoise(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let f = f * f * (3.0 - 2.0 * f);
    let h = |k: f32| hash((k as i32 as u32).wrapping_mul(374761393).wrapping_add(seed.wrapping_mul(668265263))) * 2.0 - 1.0;
    h(i) * (1.0 - f) + h(i + 1.0) * f
}

/// Centre line point and outward radial normal at u along the crescent,
/// in screen-height units with the hit at the origin.
fn brush_at(u: f32, lane: f32) -> (P, P) {
    let c = [-BRUSH_R * BRUSH_A1.cos(), BRUSH_R * BRUSH_A1.sin()];
    let a = BRUSH_A0 + (BRUSH_A1 - BRUSH_A0) * u;
    let n = [a.cos(), -a.sin()];
    let rr = BRUSH_R + lane;
    ([c[0] + rr * n[0], c[1] + rr * n[1]], n)
}

/// Outline of a brush ribbon: half-width scale * taper, ragged edges from
/// smooth noise (outer edge rougher), offset lane from the centre line.
fn brush_ribbon(scale: f32, lane: f32, rough: f32, seed: u32, n: usize) -> Vec<P> {
    let mut outer = Vec::with_capacity(n + 1);
    let mut inner = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let t = BRUSH_T * 0.5 * scale * brush_taper(u);
        let (p, nm) = brush_at(u, lane);
        // Raggedness grows toward the tail (dry brush) and fades at the head.
        let dry = 0.35 + 0.65 * (1.0 - u);
        let ro = rough * dry * (0.6 * vnoise(u * 9.0, seed) + 0.4 * vnoise(u * 23.0, seed + 7));
        let ri = rough * dry * 0.7 * (0.6 * vnoise(u * 11.0, seed + 3) + 0.4 * vnoise(u * 29.0, seed + 11));
        let ho = (t * (1.0 + ro)).max(0.0);
        let hi = (t * (1.0 + ri)).max(0.0);
        outer.push([p[0] + nm[0] * ho, p[1] + nm[1] * ho]);
        inner.push([p[0] - nm[0] * hi, p[1] - nm[1] * hi]);
    }
    inner.reverse();
    outer.extend(inner);
    outer
}

/// Crit crescent as ink: soft anti-aliased edges, ink halo with a ragged
/// dry edge, loaded red body, dark dried core, bristle streaks and a few
/// thin flyaway hairs off the tail. Drawn for a normal crit; kills scale
/// the blit by 1.3.
pub fn crit_brush(px_w: u32) -> Canvas {
    let [x0, y0, x1, y1] = BRUSH_BOX;
    let dw = (x1 - x0) * 1000.0;
    let px_h = (px_w as f32 * (y1 - y0) / (x1 - x0)).round() as u32;
    let mut cv = Canvas::make(px_w, px_h, dw);
    let d = |p: P| [(p[0] - x0) * 1000.0, (p[1] - y0) * 1000.0];
    let ribbon = |scale, lane, rough, seed| -> Vec<P> { brush_ribbon(scale, lane, rough, seed, 160).into_iter().map(d).collect() };
    let ink = |a: f32| [0.0, 0.0, 0.0, a];
    let red = |a: f32| [BRUSH_RED[0], BRUSH_RED[1], BRUSH_RED[2], a];
    // Ink halo, ragged.
    cv.fill(&ribbon(1.55, 0.0, 0.30, 1), ink(0.7));
    // Loaded red body.
    cv.fill(&ribbon(1.0, 0.0, 0.16, 5), red(0.96));
    // Bristle streaks: thin lanes, broken into runs, lighter toward the tail.
    for (li, lane) in [-1.05f32, -0.75, -0.45, 0.4, 0.7, 1.0, 1.25].into_iter().enumerate() {
        let n = 120;
        let mut top: Vec<P> = Vec::new();
        let mut bot: Vec<P> = Vec::new();
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let hsh = hash((li as u32) * 131 + (i as u32 / 6) * 17 + 9);
            let gap = hsh < 0.30 + 0.45 * (1.0 - u) || i == n;
            if !gap {
                let t = BRUSH_T * 0.065 * brush_taper(u) * (0.8 + 0.4 * vnoise(u * 15.0, li as u32));
                let (p, nm) = brush_at(u, lane * BRUSH_T);
                top.push(d([p[0] + nm[0] * t, p[1] + nm[1] * t]));
                bot.push(d([p[0] - nm[0] * t, p[1] - nm[1] * t]));
            }
            if gap && !top.is_empty() {
                let mut poly = top.clone();
                bot.reverse();
                poly.append(&mut bot);
                if poly.len() >= 3 {
                    cv.fill(&poly, red(0.85));
                }
                top.clear();
                bot.clear();
            }
        }
    }
    // Dark dried core, slightly toward the inner edge.
    cv.fill(&ribbon(0.30, -BRUSH_T * 0.12, 0.08, 9), [0.30, 0.0, 0.004, 0.6]);
    // Flyaway hairs: thin tapered strokes lifting off the outer edge of the
    // tail half, following the stroke.
    for k in 0..7u32 {
        let u0 = 0.08 + 0.07 * k as f32 + 0.03 * hash(k * 3 + 1);
        let len = 0.10 + 0.08 * hash(k * 5 + 2);
        let lift = 0.010 + 0.012 * hash(k * 7 + 3);
        let side = if k % 3 == 2 { -1.0 } else { 1.0 };
        let mut pts = Vec::new();
        for j in 0..=10 {
            let f = j as f32 / 10.0;
            let u = u0 + len * f;
            let (p, nm) = brush_at(u, 0.0);
            let off = side * (BRUSH_T * 1.3 * brush_taper(u) + lift * f);
            pts.push(d([p[0] + nm[0] * off, p[1] + nm[1] * off]));
        }
        let poly = stroke_poly(&pts, 1.6, 1.0, 0.0);
        if poly.len() >= 3 {
            cv.fill(&poly, if k % 2 == 0 { red(0.8) } else { ink(0.6) });
        }
    }
    cv
}
