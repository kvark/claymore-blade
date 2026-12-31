//! Our own terrain kit: the biome a hunt is fought in and the ruins, trees
//! and rocks around the board, all built in code (no downloaded models).
//! Pure data here; `gpu::backdrop` uploads and draws it. No rules touched.
use crate::hex::Axial;

/// Where a hunt is fought: picks the off-board props, the ground textures,
/// the painted backdrop layers and the weather.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    /// Dark wood (C1 Clare forest): trunks, canopy, roots and moss.
    Forest,
    /// Broken stone (Tactics Ogre ruins): columns, arches, wall stubs, rubble.
    Ruins,
    /// Snowy north (Pieta night): snow-dusted pines and walls, falling snow.
    Snow,
}

impl Biome {
    /// `HuntGlobals::screen.w`, read by hunt.wgsl (`BIOME_*`).
    pub fn code(self) -> f32 {
        match self {
            Biome::Forest => 0.0,
            Biome::Ruins => 1.0,
            Biome::Snow => 2.0,
        }
    }
}

/// Biome from the encounter id (catalog `ENCOUNTERS`); unknown ids fall back
/// to the forest the first hunts are set in.
pub fn biome_for(encounter_id: &str) -> Biome {
    let region = encounter_id.split('-').next().unwrap_or("");
    match region {
        "pieta" => Biome::Snow,
        "doga" | "gonal" => Biome::Ruins,
        _ => Biome::Forest,
    }
}

/// One kit mesh, in hex-radius units, standing on y = 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Prop {
    Column,
    Arch,
    Wall,
    Rubble,
    Trunk,
    Canopy,
    Pine,
    Rock,
    /// Ruins: a broken robed statue on a plinth, head and one arm gone.
    Statue,
}

pub const PROPS: [Prop; 9] = [
    Prop::Column,
    Prop::Arch,
    Prop::Wall,
    Prop::Rubble,
    Prop::Trunk,
    Prop::Canopy,
    Prop::Pine,
    Prop::Rock,
    Prop::Statue,
];

impl Prop {
    pub fn index(self) -> usize {
        PROPS.iter().position(|p| *p == self).unwrap()
    }
    /// Tall props would hide the board when they stand on the camera side.
    pub fn tall(self) -> bool {
        !matches!(self, Prop::Rubble | Prop::Rock)
    }
    /// Low stand-in for the camera side of the board.
    pub fn low(self) -> Prop {
        match self {
            Prop::Trunk | Prop::Canopy | Prop::Pine => Prop::Rock,
            Prop::Column | Prop::Arch | Prop::Wall | Prop::Statue => Prop::Rubble,
            p => p,
        }
    }
}

pub type KitVertex = ([f32; 3], [f32; 3]);

/// All kit meshes in one non-indexed triangle list plus each prop's
/// (first vertex, count), in `PROPS` order.
pub struct Kit {
    pub verts: Vec<KitVertex>,
    pub ranges: [(u32, u32); PROPS.len()],
}

struct Builder {
    v: Vec<KitVertex>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Small deterministic hash in 0..1.
fn h(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

impl Builder {
    /// Flat-shaded triangle, wound so the normal faces away from `inside`.
    fn tri(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3], inside: [f32; 3]) {
        let mut n = norm(cross(sub(b, a), sub(c, a)));
        let mid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        let out = sub(mid, inside);
        if n[0] * out[0] + n[1] * out[1] + n[2] * out[2] < 0.0 {
            n = [-n[0], -n[1], -n[2]];
            self.v.extend_from_slice(&[(a, n), (c, n), (b, n)]);
        } else {
            self.v.extend_from_slice(&[(a, n), (b, n), (c, n)]);
        }
    }

    fn quad(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], inside: [f32; 3]) {
        self.tri(a, b, c, inside);
        self.tri(a, c, d, inside);
    }

    /// Rings of `n` points, joined into a closed tube with flat caps.
    /// Each ring: (centre, radius x, radius z, per-point y jitter seed).
    fn tube(&mut self, rings: &[([f32; 3], f32, f32)], n: usize, twist: f32, jag: f32, seed: u32) {
        let pts: Vec<Vec<[f32; 3]>> = rings
            .iter()
            .enumerate()
            .map(|(ri, (c, rx, rz))| {
                (0..n)
                    .map(|i| {
                        let a = (i as f32 + 0.5) / n as f32 * std::f32::consts::TAU + twist * ri as f32;
                        let top = ri + 1 == rings.len();
                        let dy = if top { jag * h(seed + i as u32 * 7) } else { 0.0 };
                        [c[0] + rx * a.cos(), c[1] + dy, c[2] + rz * a.sin()]
                    })
                    .collect()
            })
            .collect();
        for r in 0..rings.len() - 1 {
            let c = rings[r].0;
            let c2 = rings[r + 1].0;
            let inside = [(c[0] + c2[0]) * 0.5, (c[1] + c2[1]) * 0.5, (c[2] + c2[2]) * 0.5];
            for i in 0..n {
                let j = (i + 1) % n;
                self.quad(pts[r][i], pts[r][j], pts[r + 1][j], pts[r + 1][i], inside);
            }
        }
        for (ri, ring) in [(0usize, &pts[0]), (rings.len() - 1, &pts[rings.len() - 1])] {
            let c = rings[ri].0;
            let cap = [c[0], c[1] + if ri == 0 { 0.0 } else { jag * 0.5 }, c[2]];
            let inside = [c[0], c[1] + if ri == 0 { 1.0 } else { -1.0 }, c[2]];
            for i in 0..n {
                self.tri(cap, ring[i], ring[(i + 1) % n], inside);
            }
        }
    }

    /// Oriented box: centre, half extents, yaw (radians), tilt about x.
    fn boxy(&mut self, c: [f32; 3], e: [f32; 3], yaw: f32, tilt: f32) {
        let (s, co) = yaw.sin_cos();
        let (ts, tc) = tilt.sin_cos();
        let p = |x: f32, y: f32, z: f32| {
            let (y, z) = (y * tc - z * ts, y * ts + z * tc);
            [c[0] + x * co - z * s, c[1] + y, c[2] + x * s + z * co]
        };
        let v: Vec<[f32; 3]> = (0..8)
            .map(|i| {
                p(
                    if i & 1 == 0 { -e[0] } else { e[0] },
                    if i & 2 == 0 { -e[1] } else { e[1] },
                    if i & 4 == 0 { -e[2] } else { e[2] },
                )
            })
            .collect();
        for f in [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]] {
            self.quad(v[f[0]], v[f[1]], v[f[2]], v[f[3]], c);
        }
    }

    /// Lumpy low-poly blob (boulder, canopy clump).
    fn blob(&mut self, c: [f32; 3], r: [f32; 3], seed: u32) {
        let (sl, st) = (7usize, 4usize);
        let pt = |i: usize, j: usize| {
            let th = j as f32 / st as f32 * std::f32::consts::PI;
            let ph = i as f32 / sl as f32 * std::f32::consts::TAU;
            let k = if j == 0 || j == st { 1.0 } else { 0.8 + 0.4 * h(seed + (i * 13 + j * 31) as u32) };
            [
                c[0] + r[0] * k * th.sin() * ph.cos(),
                c[1] + r[1] * k * th.cos(),
                c[2] + r[2] * k * th.sin() * ph.sin(),
            ]
        };
        for j in 0..st {
            for i in 0..sl {
                let i2 = (i + 1) % sl;
                if j == 0 {
                    self.tri(pt(i, 0), pt(i, 1), pt(i2, 1), c);
                } else if j + 1 == st {
                    self.tri(pt(i, j), pt(i2, j), pt(i, st), c);
                } else {
                    self.quad(pt(i, j), pt(i2, j), pt(i2, j + 1), pt(i, j + 1), c);
                }
            }
        }
    }

    fn cone(&mut self, base: [f32; 3], r: f32, height: f32, n: usize, seed: u32) {
        let tip = [base[0], base[1] + height, base[2]];
        let inside = [base[0], base[1] + height * 0.3, base[2]];
        let ring: Vec<[f32; 3]> = (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU + h(seed) * 2.0;
                let k = 0.8 + 0.35 * h(seed + 3 + i as u32);
                // Drooping, ragged hem: tips hang lower than the notches.
                let dy = if i % 2 == 0 { -0.12 * height } else { 0.04 * height };
                [base[0] + r * k * a.cos(), base[1] + dy, base[2] + r * k * a.sin()]
            })
            .collect();
        for i in 0..n {
            let j = (i + 1) % n;
            self.tri(tip, ring[i], ring[j], inside);
            self.tri(base, ring[j], ring[i], tip);
        }
    }
}

impl Builder {
    /// Flat drooping feather from root along yaw a: len long, at most about
    /// w wide, its spine sagging towards the tip; emitted double-sided so it
    /// reads at every camera yaw.
    fn spray(&mut self, root: [f32; 3], a: f32, len: f32, w: f32, seed: u32) {
        let (ca, sa) = (a.cos(), a.sin());
        let seg = 3;
        let droop = 0.06 + 0.08 * h(seed);
        let spine = |t: f32| {
            let r = len * t;
            [root[0] + r * ca, root[1] - 0.12 * t - droop * t * t, root[2] + r * sa]
        };
        // Broad all the way out and blunt at the tip (the old profile
        // tapered to a hair, which read as a bare pole in the mist).
        let half = |t: f32| w * (0.5 + 1.0 * t * (1.0 - 0.55 * t));
        // Side vector in the ground plane, across the spray.
        let side = [-sa, 0.0, ca];
        let mut prev: Option<([f32; 3], [f32; 3])> = None;
        for k in 0..=seg {
            let t = k as f32 / seg as f32;
            let c = spine(t);
            let hw = half(t);
            let l = [c[0] + side[0] * hw, c[1], c[2] + side[2] * hw];
            let r = [c[0] - side[0] * hw, c[1], c[2] - side[2] * hw];
            if let Some((pl, pr)) = prev {
                let mid = [(pl[0] + r[0]) * 0.5, (pl[1] + r[1]) * 0.5, (pl[2] + r[2]) * 0.5];
                for dy in [-1.0f32, 1.0] {
                    let inside = [mid[0], mid[1] + dy, mid[2]];
                    if k < seg {
                        self.quad(pl, pr, r, l, inside);
                    } else {
                        self.tri(pl, pr, c, inside);
                    }
                }
            }
            prev = Some((l, r));
        }
    }
}

fn column(b: &mut Builder) {
    // Square plinth, a fluted shaft that tapers and snaps off, a fallen drum.
    b.boxy([0.0, 0.12, 0.0], [0.42, 0.12, 0.42], 0.2, 0.0);
    b.boxy([0.0, 0.3, 0.0], [0.34, 0.06, 0.34], 0.2, 0.0);
    b.tube(&[([0.0, 0.36, 0.0], 0.27, 0.27), ([0.0, 1.6, 0.0], 0.25, 0.25), ([0.0, 2.6, 0.0], 0.23, 0.23)], 10, 0.0, 0.55, 11);
    b.tube(&[([0.55, 0.0, 0.35], 0.2, 0.2), ([0.6, 0.0, 0.35], 0.2, 0.2)], 10, 0.0, 0.0, 0);
    b.boxy([0.58, 0.17, 0.42], [0.36, 0.17, 0.18], 0.9, 0.12);
}

fn arch(b: &mut Builder) {
    // An intact arcade: three round arches on square piers, a moulded
    // cornice over them, the far right pier broken down to a stump.
    let piers = [-1.35f32, -0.45, 0.45, 1.35];
    for (i, x) in piers.iter().enumerate() {
        b.boxy([*x, 0.08, 0.0], [0.2, 0.08, 0.26], 0.0, 0.0);
        let hgt = if i == 3 { 0.55 } else { 1.15 };
        b.boxy([*x, 0.16 + hgt * 0.5, 0.0], [0.13, hgt * 0.5, 0.2], 0.0, 0.0);
        if i < 3 {
            b.boxy([*x, 1.36, 0.0], [0.17, 0.06, 0.23], 0.0, 0.0);
        }
    }
    for span in 0..2 {
        let cx = -0.9 + span as f32 * 0.9;
        let n = 7;
        for i in 0..n {
            let a = std::f32::consts::PI * (1.0 - (i as f32 + 0.5) / n as f32);
            let c = [cx + 0.34 * a.cos(), 1.38 + 0.46 * a.sin(), 0.0];
            let start = b.v.len();
            b.boxy(c, [0.09, 0.13, 0.19], 0.0, 0.0);
            rot_z_from(b, start, c, a - std::f32::consts::FRAC_PI_2);
        }
    }
    // Cornice across the two intact spans, broken before the stump.
    b.boxy([-0.45, 1.98, 0.0], [1.1, 0.05, 0.24], 0.0, 0.0);
    // Fallen voussoirs at the broken end.
    b.boxy([1.15, 0.08, 0.42], [0.16, 0.08, 0.12], 0.6, 0.2);
    b.boxy([1.5, 0.07, -0.38], [0.13, 0.07, 0.11], 1.1, -0.2);
}

/// Rotate every vertex emitted since index start about the z axis through
/// c. Callers record start before building the piece, so the rotated range
/// always matches what was actually emitted.
fn rot_z_from(b: &mut Builder, start: usize, c: [f32; 3], angle: f32) {
    let (s, co) = angle.sin_cos();
    for (p, nrm) in &mut b.v[start..] {
        let (x, y) = (p[0] - c[0], p[1] - c[1]);
        *p = [c[0] + x * co - y * s, c[1] + x * s + y * co, p[2]];
        let (nx, ny) = (nrm[0], nrm[1]);
        *nrm = [nx * co - ny * s, nx * s + ny * co, nrm[2]];
    }
}

fn wall(b: &mut Builder) {
    // A standing wall section: coursed blocks, two arched window openings
    // punched through, a string course, crenels along the top, the right
    // end broken down, and three steps up to its foot.
    let mut seed = 40u32;
    // Openings centred at x = -0.42 and x = 0.42, from course 1 to 3.
    let opening = |x: f32, course: i32| {
        (1..=4).contains(&course) && ((x + 0.46).abs() < 0.22 || (x - 0.46).abs() < 0.22)
    };
    for course in 0..7i32 {
        let y = 0.15 + course as f32 * 0.28;
        let width = if course < 5 { 1.7 } else { 1.7 - (course - 4) as f32 * 0.5 };
        let mut x = -0.85 + (course % 2) as f32 * 0.14;
        while x < -0.85 + width {
            seed += 1;
            let w = 0.2 + 0.1 * h(seed);
            let cx = x + w * 0.5;
            let broken = h(seed + 99) < 0.08 && course > 1;
            if !broken && !opening(cx, course) {
                b.boxy([cx, y, 0.02 * h(seed + 5)], [w * 0.47, 0.13, 0.18], 0.04 * (h(seed + 7) - 0.5), 0.0);
            }
            x += w;
        }
    }
    // Pointed heads over the two openings.
    for wx in [-0.42f32, 0.42] {
        for i in 0..5 {
            let a = std::f32::consts::PI * (1.0 - (i as f32 + 0.5) / 5.0);
            let c = [wx + 0.2 * a.cos(), 1.2 + 0.2 * a.sin(), 0.0];
            let start = b.v.len();
            b.boxy(c, [0.06, 0.09, 0.19], 0.0, 0.0);
            rot_z_from(b, start, c, a - std::f32::consts::FRAC_PI_2);
        }
    }
    // String course and pilasters.
    b.boxy([-0.1, 1.62, 0.2], [0.78, 0.04, 0.04], 0.0, 0.0);
    for x in [-0.8f32, 0.0, 0.78] {
        b.boxy([x, 0.95, 0.2], [0.05, 0.85, 0.035], 0.0, 0.0);
    }
    for i in 0..4 {
        b.boxy([-0.72 + i as f32 * 0.3, 2.12, 0.0], [0.08, 0.11, 0.19], 0.0, 0.0);
    }
    // Steps up to the wall foot.
    for i in 0..3 {
        let k = i as f32;
        b.boxy([-0.42, 0.04 + k * 0.07, 0.34 + k * 0.13], [0.42, 0.04 + k * 0.035, 0.07], 0.0, 0.0);
    }
    b.boxy([0.75, 0.08, 0.45], [0.16, 0.08, 0.13], 0.7, 0.25);
}

fn rubble(b: &mut Builder) {
    for i in 0..7u32 {
        let a = h(i * 5) * std::f32::consts::TAU;
        let r = 0.15 + 0.5 * h(i * 5 + 1);
        let e = [0.12 + 0.12 * h(i * 5 + 2), 0.08 + 0.08 * h(i * 5 + 3), 0.1 + 0.1 * h(i * 5 + 4)];
        b.boxy([r * a.cos(), e[1], r * a.sin()], e, a, 0.5 * (h(i + 70) - 0.5));
    }
    b.tube(&[([-0.1, 0.18, 0.4], 0.18, 0.18), ([-0.1, 0.4, 0.4], 0.17, 0.17)], 6, 0.0, 0.12, 3);
    // A carved slab (relief panel) lying tilted.
    b.boxy([0.25, 0.1, -0.4], [0.42, 0.07, 0.26], 0.5, 0.18);
    // Collapsed apse: a curved half-ring of wall, broken lower on one side.
    for i in 0..6u32 {
        let a = std::f32::consts::PI * (0.08 + 0.84 * i as f32 / 5.0);
        let hgt = if i >= 4 { 0.28 } else { 0.62 - 0.06 * i as f32 };
        b.boxy([0.62 * a.cos() - 0.15, hgt * 0.5, 0.62 * a.sin() - 0.55], [0.16, hgt * 0.5, 0.1], -a, 0.0);
    }
}

fn trunk(b: &mut Builder) {
    // C1 forest: a tall, straight, slender trunk (cedar / fir in mist), a
    // small root flare and a few thin dead limbs high up. No gnarled bulk.
    b.tube(
        &[
            ([0.0, 0.0, 0.0], 0.22, 0.2),
            ([0.0, 0.25, 0.0], 0.13, 0.12),
            ([0.01, 1.6, 0.01], 0.105, 0.1),
            ([0.03, 3.2, 0.02], 0.08, 0.078),
            ([0.05, 4.55, 0.03], 0.045, 0.045),
        ],
        5,
        0.0,
        0.0,
        0,
    );
    for i in 0..4u32 {
        let a = i as f32 / 4.0 * std::f32::consts::TAU + 0.7;
        let tip = [0.38 * a.cos(), 0.0, 0.38 * a.sin()];
        let l = [0.1 * (a + 0.6).cos(), 0.2, 0.1 * (a + 0.6).sin()];
        let r = [0.1 * (a - 0.6).cos(), 0.2, 0.1 * (a - 0.6).sin()];
        b.tri(tip, l, r, [0.0, -1.0, 0.0]);
        b.tri(tip, r, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        b.tri(tip, [0.0, 0.0, 0.0], l, [0.0, 1.0, 0.0]);
    }
}

fn canopy(b: &mut Builder) {
    // C1 forest crowns: a proper conifer mass. Five whorls of fir boughs
    // run from well down the trunk up to the tip, each whorl a ring of
    // long, broad, drooping boughs (flat double-sided feathers), longest
    // at the bottom, so the crown reads as a full spruce rather than a
    // bare pole.
    let whorls = 5u32;
    for w in 0..whorls {
        let k = w as f32 / (whorls - 1) as f32;
        let y0 = 2.2 + 2.25 * k;
        // Lower rings are denser (7 boughs) and broader, so the skirt of
        // the crown reads as a solid conifer mass rather than bare spokes.
        let per = if w < 2 { 7u32 } else { 5u32 };
        for j in 0..per {
            let i = w * 7 + j;
            let a = (j as f32 + 0.5 * (w % 2) as f32) / per as f32 * std::f32::consts::TAU + 0.4 * h(600 + i);
            let len = (1.45 - 1.0 * k) * (0.85 + 0.3 * h(620 + i));
            let width = 0.30 - 0.18 * k;
            b.spray([0.03 + 0.04 * a.cos(), y0, 0.02 + 0.04 * a.sin()], a, len, width, 640 + i);
        }
        // A second, shorter ring between the lower whorls fills the gaps.
        if w < 2 {
            for j in 0..5u32 {
                let i = 100 + w * 7 + j;
                let a = (j as f32 + 0.5 * ((w + 1) % 2) as f32) / 5.0 * std::f32::consts::TAU + 0.3 * h(700 + i);
                let len = (1.05 - 0.5 * k) * (0.85 + 0.3 * h(720 + i));
                b.spray([0.03 + 0.04 * a.cos(), y0 + 0.28, 0.02 + 0.04 * a.sin()], a, len, 0.22 - 0.06 * k, 740 + i);
            }
        }
    }
    // Leader: a small upright tuft at the tip.
    b.cone([0.05, 4.3, 0.03], 0.16, 0.45, 6, 690);
}

fn pine(b: &mut Builder) {
    b.tube(&[([0.0, 0.0, 0.0], 0.14, 0.14), ([0.0, 3.6, 0.0], 0.05, 0.05)], 6, 0.0, 0.0, 0);
    for (i, (y, r, ht)) in [(0.55f32, 0.95f32, 1.3f32), (1.35, 0.78, 1.15), (2.1, 0.58, 1.0), (2.8, 0.38, 0.95)].iter().enumerate() {
        b.cone([0.0, *y, 0.0], *r, *ht, 6, 300 + i as u32 * 11);
    }
}

fn statue(b: &mut Builder) {
    // A weathered robed figure on a stepped plinth: draped body tapering
    // to the shoulders, broken off at the neck, one arm raised and broken.
    b.boxy([0.0, 0.09, 0.0], [0.5, 0.09, 0.42], 0.15, 0.0);
    b.boxy([0.0, 0.25, 0.0], [0.4, 0.07, 0.33], 0.15, 0.0);
    b.tube(
        &[
            ([0.0, 0.32, 0.0], 0.3, 0.24),
            ([0.0, 0.9, 0.0], 0.25, 0.2),
            ([0.0, 1.45, 0.0], 0.2, 0.17),
            ([0.02, 1.75, 0.0], 0.22, 0.17),
            ([0.02, 1.9, 0.0], 0.1, 0.09),
        ],
        6,
        0.0,
        0.18,
        77,
    );
    // Raised arm, snapped at the elbow.
    b.tube(&[([0.2, 1.45, 0.08], 0.07, 0.07), ([0.42, 1.85, 0.12], 0.05, 0.05)], 4, 0.0, 0.25, 5);
    // Fallen head / carved chunk at the foot.
    b.boxy([0.42, 0.11, -0.32], [0.12, 0.11, 0.11], 0.6, 0.2);
}

fn rock(b: &mut Builder) {
    b.blob([0.0, 0.2, 0.0], [0.55, 0.38, 0.45], 500);
    b.blob([0.42, 0.1, 0.3], [0.3, 0.2, 0.26], 520);
}

/// Build every kit mesh into one vertex list.
pub fn kit() -> Kit {
    let mut b = Builder { v: Vec::new() };
    let mut ranges = [(0u32, 0u32); PROPS.len()];
    for p in PROPS {
        let start = b.v.len();
        match p {
            Prop::Column => column(&mut b),
            Prop::Arch => arch(&mut b),
            Prop::Wall => wall(&mut b),
            Prop::Rubble => rubble(&mut b),
            Prop::Statue => statue(&mut b),
            Prop::Trunk => trunk(&mut b),
            Prop::Canopy => canopy(&mut b),
            Prop::Pine => pine(&mut b),
            Prop::Rock => rock(&mut b),
        }
        ranges[p.index()] = (start as u32, (b.v.len() - start) as u32);
    }
    Kit { verts: b.v, ranges }
}

/// Height of each kit mesh (its highest vertex), in hex-radius units.
pub fn prop_top(prop: Prop) -> f32 {
    static TOPS: std::sync::OnceLock<[f32; PROPS.len()]> = std::sync::OnceLock::new();
    TOPS.get_or_init(|| {
        let k = kit();
        let mut tops = [0.0; PROPS.len()];
        for p in PROPS {
            let (s, n) = k.ranges[p.index()];
            tops[p.index()] = k.verts[s as usize..(s + n) as usize].iter().map(|v| v.0[1]).fold(0.0, f32::max);
        }
        tops
    })[prop.index()]
}

/// Fighter headroom above the board's far row, in hex radii: the zoom cap
/// keeps this band inside the board viewport (below the unit queue), so a
/// prop whose top stays under it never crowds the HUD.
pub const PROP_HEADROOM: f32 = 3.0;

/// Uniform scale factor (0..1) that keeps a prop of world height `height`
/// standing at iso depth `base_iso` ((x + z) / 2) under the headroom line
/// over the board's far row `top_iso`; `None` when even a stub would poke
/// above it (the prop is dropped, leaving the painted backdrop).
pub fn headroom_fit(base_iso: f32, top_iso: f32, height: f32, size: f32) -> Option<f32> {
    let allowed = base_iso - top_iso + PROP_HEADROOM * size;
    if allowed <= 0.0 {
        return None;
    }
    Some((allowed / height.max(1e-4)).min(1.0))
}

/// One placed prop: cell, kit mesh, hash (0..1) for scale / turn / tint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub hex: Axial,
    pub prop: Prop,
    pub hash: f32,
}

/// Ruins cluster layouts on a 3x3 hex block (row-major, 'W' wall, 'A' arch,
/// 'C' column, 'S' statue, 'R' rubble, 'K' rock, '.' empty): a roofless hall,
/// a statue court and a fallen colonnade, so the carved stone stands in
/// groups with open ground between them (Tactics Ogre ruins) instead of
/// single props scattered at random.
const RUIN_CLUSTERS: [&str; 3] = ["RC.CWA.RK", "C.CRSRW.R", "CCR.RCA.."];

fn cluster_prop(c: u8) -> Option<Prop> {
    Some(match c {
        b'W' => Prop::Wall,
        b'A' => Prop::Arch,
        b'C' => Prop::Column,
        b'S' => Prop::Statue,
        b'R' => Prop::Rubble,
        b'K' => Prop::Rock,
        _ => return None,
    })
}

/// Props on hashed lattice cells outside a two-hex apron around the board,
/// out to the nest ring (same footprint as the old nest rocks). A tree
/// places its trunk and canopy on the same cell. Ruins place whole clusters.
pub fn layout(cols: i32, rows: i32, biome: Biome) -> Vec<Placed> {
    let ring = crate::iso::NEST_RING as i32;
    let mut out = Vec::new();
    for q in -ring..cols + ring {
        for r in -ring..rows + ring {
            if q >= -2 && r >= -2 && q <= cols + 1 && r <= rows + 1 {
                continue;
            }
            let id = ((q + 64) as u32) * 977 + (r + 64) as u32 * 131;
            let roll = h(id);
            let pick = h(id + 17);
            let hash = h(id + 33);
            let hex = Axial::new(q, r);
            if biome == Biome::Ruins {
                let (bq, br) = (q.div_euclid(3), r.div_euclid(3));
                let (lq, lr) = (q.rem_euclid(3), r.rem_euclid(3));
                let bid = ((bq + 64) as u32) * 7919 + (br + 64) as u32 * 104_729 + 5;
                let hb = h(bid);
                let cell = (lr * 3 + lq) as usize;
                let prop = if hb < 0.45 {
                    let kind = ((hb / 0.45) * RUIN_CLUSTERS.len() as f32) as usize;
                    cluster_prop(RUIN_CLUSTERS[kind.min(RUIN_CLUSTERS.len() - 1)].as_bytes()[cell])
                } else if cell == 4 && h(bid + 9) < 0.5 {
                    Some(if h(bid + 11) < 0.6 { Prop::Rubble } else { Prop::Rock })
                } else {
                    None
                };
                if let Some(prop) = prop {
                    // Walls, arches and columns of a cluster share its yaw,
                    // so the group reads as one built thing.
                    let aligned = matches!(prop, Prop::Wall | Prop::Arch | Prop::Column);
                    let hash = if aligned { h(bid + 3) } else { hash };
                    out.push(Placed { hex, prop, hash });
                }
                continue;
            }
            let density = if biome == Biome::Forest { 0.42 } else { 0.28 };
            // Forest edge: extra tall trunks, mostly bare, packed along the
            // board edges. Bare trunks are cheap, so the wall of trunks
            // grows without the canopy sprays.
            if biome == Biome::Forest && roll > density && roll <= density + 0.09 {
                out.push(Placed { hex, prop: Prop::Trunk, hash });
                if pick < 0.22 {
                    out.push(Placed { hex, prop: Prop::Canopy, hash });
                }
                continue;
            }
            if roll > density {
                continue;
            }
            let push = |out: &mut Vec<Placed>, prop| out.push(Placed { hex, prop, hash });
            match biome {
                Biome::Forest => {
                    if pick < 0.72 {
                        push(&mut out, Prop::Trunk);
                        push(&mut out, Prop::Canopy);
                    } else if pick < 0.85 {
                        push(&mut out, Prop::Column);
                    } else {
                        push(&mut out, Prop::Rock);
                    }
                }
                Biome::Ruins => {}
                Biome::Snow => push(
                    &mut out,
                    if pick < 0.55 {
                        Prop::Pine
                    } else if pick < 0.72 {
                        Prop::Wall
                    } else if pick < 0.85 {
                        Prop::Column
                    } else {
                        Prop::Rock
                    },
                ),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex::hex_distance;

    #[test]
    fn biome_follows_the_encounter_region() {
        assert_eq!(biome_for("pieta-worm"), Biome::Snow);
        assert_eq!(biome_for("paburo-nest"), Biome::Forest);
        assert_eq!(biome_for("doga-yoma"), Biome::Ruins);
        assert_eq!(biome_for("gonal-ripple"), Biome::Ruins);
        assert_eq!(biome_for("unknown"), Biome::Forest);
        for e in crate::catalog::ENCOUNTERS.iter() {
            let _ = biome_for(e.id);
        }
        let hunt = include_str!("../assets/hunt.wgsl");
        for (name, b) in [("BIOME_RUINS", Biome::Ruins), ("BIOME_SNOW", Biome::Snow)] {
            assert!(hunt.contains(&format!("const {name}: f32 = {:.1};", b.code())), "{name}");
        }
    }

    #[test]
    fn kit_meshes_are_closed_lists_with_unit_normals_and_sane_size() {
        let k = kit();
        assert_eq!(k.verts.len() % 3, 0);
        let mut next = 0;
        for p in PROPS {
            let (s, n) = k.ranges[p.index()];
            assert_eq!(s, next, "{p:?} contiguous");
            assert!(n >= 36 && n % 3 == 0, "{p:?} {n}");
            next = s + n;
            let vs = &k.verts[s as usize..(s + n) as usize];
            let top = vs.iter().map(|v| v.0[1]).fold(f32::MIN, f32::max);
            let bottom = vs.iter().map(|v| v.0[1]).fold(f32::MAX, f32::min);
            let reach = vs.iter().map(|v| v.0[0].hypot(v.0[2])).fold(0.0, f32::max);
            assert!(bottom > -0.2 && top < 4.8, "{p:?} y {bottom}..{top}");
            assert!(reach < 1.8, "{p:?} reach {reach}");
            if !p.tall() {
                assert!(top < 0.8, "{p:?} low {top}");
            }
            for (_, nrm) in vs {
                let l = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
                assert!((l - 1.0).abs() < 1e-3);
            }
        }
        assert_eq!(next as usize, k.verts.len());
        // A few thousand triangles at most: cheap on Lavapipe and WebGL2.
        assert!(k.verts.len() < 12_000, "{}", k.verts.len());
    }

    #[test]
    fn props_ring_the_board_and_differ_by_biome() {
        for e in crate::catalog::ENCOUNTERS.iter() {
            for biome in [Biome::Forest, Biome::Ruins, Biome::Snow] {
                let props = layout(e.cols, e.rows, biome);
                assert!(props.len() >= 12 && props.len() <= 200, "{} {biome:?} {}", e.id, props.len());
                for p in &props {
                    let near = (0..e.cols)
                        .flat_map(|q| (0..e.rows).map(move |r| Axial::new(q, r)))
                        .map(|c| hex_distance(c, p.hex))
                        .min()
                        .unwrap();
                    assert!(near >= 2, "{}: prop {:?} only {near} from the board", e.id, p.hex);
                }
            }
        }
        let has = |b, p| layout(11, 9, b).iter().any(|x| x.prop == p);
        assert!(has(Biome::Forest, Prop::Canopy) && !has(Biome::Forest, Prop::Pine));
        assert!(has(Biome::Ruins, Prop::Arch) && has(Biome::Ruins, Prop::Column));
        assert!(has(Biome::Ruins, Prop::Statue) && !has(Biome::Forest, Prop::Statue));
        assert!(has(Biome::Snow, Prop::Pine) && !has(Biome::Snow, Prop::Canopy));
        for p in PROPS {
            assert!(!p.low().tall());
        }
    }

    #[test]
    fn cathedral_tip_stays_under_the_turn_strip() {
        // Mirror of the clearance constants in hunt.wgsl. The turn-order
        // plate ends at screen fraction 0.136, NDC 1 - 2*0.136 = 0.728.
        let src = include_str!("../assets/hunt.wgsl");
        let val = |name: &str| {
            let key = format!("const {name}: f32 = ");
            let i = src.find(&key).expect(name) + key.len();
            src[i..].split(';').next().unwrap().trim().parse::<f32>().unwrap()
        };
        let top = val("CATH_TOP_MAX");
        let tip_v = val("CATH_TIP_V");
        let strip_bottom_ndc = 1.0 - 2.0 * 0.136;
        assert!(top <= strip_bottom_ndc - 0.06, "tip limit {top} vs strip {strip_bottom_ndc}");
        assert!(src.contains("CATH_TOP_MAX - cb0"), "shader fits the cathedral under CATH_TOP_MAX");
        // The drawn spike reaches CATH_TIP_V dome radii.
        assert!(src.contains(&format!("step(v, {tip_v:.2})")) || src.contains("step(v, 4.55)"), "tip {tip_v}");
        // Plate geometry the limit is checked against.
        let plate_bottom = 0.048 - 0.010 + 0.070 + 0.028;
        assert!((plate_bottom - 0.136f32).abs() < 1e-4);
    }

    #[test]
    fn ruins_stand_in_clusters() {
        let (mut heavy_n, mut grouped_n) = (0, 0);
        let mut seen = [false; 3];
        for e in crate::catalog::ENCOUNTERS.iter() {
            let props = layout(e.cols, e.rows, Biome::Ruins);
            for a in props.iter().filter(|p| matches!(p.prop, Prop::Wall | Prop::Arch | Prop::Statue)) {
                heavy_n += 1;
                let near = props.iter().filter(|b| b.hex != a.hex && hex_distance(a.hex, b.hex) <= 2).count();
                if near >= 3 {
                    grouped_n += 1;
                }
                match a.prop {
                    Prop::Wall => seen[0] = true,
                    Prop::Arch => seen[1] = true,
                    _ => seen[2] = true,
                }
            }
        }
        assert!(seen.iter().all(|s| *s), "walls, arches and statues all appear");
        assert!(grouped_n * 10 >= heavy_n * 8, "{grouped_n}/{heavy_n} heavy props grouped");
    }

    #[test]
    fn fir_boughs_stay_light() {
        let k = kit();
        let (_, n) = k.ranges[Prop::Canopy.index()];
        // Three-segment sprays: well under the old four-segment crown.
        assert!(n > 900 && n < 1800, "canopy {n}");
    }

    #[test]
    fn forest_trunks_are_tall_and_slender_with_a_high_sparse_canopy() {
        let k = kit();
        let span = |p: Prop| {
            let (s, n) = k.ranges[p.index()];
            let ys = k.verts[s as usize..(s + n) as usize].iter().map(|v| v.0[1]);
            (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max))
        };
        let (_, top) = span(Prop::Trunk);
        assert!(top > 4.0, "tall trunk {top}");
        let (s, n) = k.ranges[Prop::Trunk.index()];
        let shaft = k.verts[s as usize..(s + n) as usize]
            .iter()
            .filter(|v| v.0[1] > 0.6 && v.0[1] < 2.5)
            .map(|v| v.0[0].hypot(v.0[2]))
            .fold(0.0, f32::max);
        assert!(shaft < 0.14, "slender shaft {shaft}");
        let (lo, _) = span(Prop::Canopy);
        assert!(lo > 1.8 && lo < 2.6, "crown starts down the trunk {lo}");
        assert!(k.ranges[Prop::Canopy.index()].1 < 3000, "canopy stays cheap");
        for p in PROPS {
            assert!((prop_top(p) - span(p).1).abs() < 1e-5);
        }
    }

    #[test]
    fn headroom_fit_keeps_far_props_under_the_queue() {
        let size = 10.0;
        // Beside the board: full height.
        assert_eq!(headroom_fit(50.0, 0.0, 46.0, size), Some(1.0));
        // Just behind the far row: shrunk so the top stays on the line.
        let k = headroom_fit(-5.0, 0.0, 46.0, size).unwrap();
        assert!(((-5.0 + PROP_HEADROOM * size) / 46.0 - k).abs() < 1e-5);
        assert!(-5.0 - 46.0 * k >= -PROP_HEADROOM * size - 1e-3);
        // Far behind it: dropped.
        assert_eq!(headroom_fit(-40.0, 0.0, 46.0, size), None);
    }
}
