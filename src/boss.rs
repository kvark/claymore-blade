//! Original procedural boss models: Ophelia and the awakened worm.
//!
//! Same 8-joint skinned `WarriorVertex` format as `warrior.rs` / `yoma.rs`.
//! WebGL2-safe, no external model asset.
//!
//! Ophelia is always the awakened boss in combat, but the game has no separate
//! human/awakened toggle, so she keeps a Claymore body: long dark wavy hair,
//! a manic grin, dark armor, and a snake-like trailing cape.
//!
//! The worm is a segmented armored body rising from the ground, with a ringed
//! maw of teeth and rear plates. Idle sway and attack lunges come from the
//! existing fight clips plus a time-based sway in the palette.

use crate::clip::FightClip;
use crate::skel::{pose_fighter, PoseInput, JOINTS};
use crate::warrior::{WarriorMesh, WarriorVertex};

fn pack(rgb: [f32; 3], metal: f32) -> u32 {
    let b = |c: f32| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    b(rgb[0]) | (b(rgb[1]) << 8) | (b(rgb[2]) << 16) | (b(metal) << 24)
}

type V3 = [f32; 3];
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-6);
    mul(a, 1.0 / l)
}

#[derive(Clone, Copy)]
struct Bind(u32, u32, f32);
const fn rigid(j: u32) -> Bind {
    Bind(j, j, 0.0)
}

/// Body space: x = right, y = up, z = forward (same convention as warrior.rs).
struct Builder {
    out: Vec<WarriorVertex>,
}

impl Builder {
    fn vert(&mut self, p: V3, n: V3, bind: Bind, col: u32) {
        let m = |v: V3| [-v[2], v[1], -v[0]];
        let w1 = (bind.2.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        let joints = bind.0 | (bind.1 << 8);
        let weights = (255 - w1) | (w1 << 8);
        self.out.push((m(p), m(norm(n)), joints, weights, col));
    }

    fn tri(&mut self, p: [V3; 3], n: [V3; 3], b: [Bind; 3], col: u32) {
        let face = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let avg = add(add(n[0], n[1]), n[2]);
        let order = if dot(face, avg) >= 0.0 { [0, 1, 2] } else { [0, 2, 1] };
        for i in order {
            self.vert(p[i], n[i], b[i], col);
        }
    }

    fn quad(&mut self, p: [V3; 4], n: [V3; 4], b: [Bind; 4], col: u32) {
        self.tri([p[0], p[1], p[2]], [n[0], n[1], n[2]], [b[0], b[1], b[2]], col);
        self.tri([p[0], p[2], p[3]], [n[0], n[2], n[3]], [b[0], b[2], b[3]], col);
    }

    fn tube_cols(&mut self, pts: &[(V3, f32, f32, u32)], sides: usize, side: V3, bind: Bind) {
        let n = pts.len();
        let mut rings: Vec<Vec<(V3, V3)>> = Vec::with_capacity(n);
        for i in 0..n {
            let a = pts[i.saturating_sub(1)].0;
            let b = pts[(i + 1).min(n - 1)].0;
            let t = norm(sub(b, a));
            let v = norm(cross(t, side));
            let u = norm(cross(v, t));
            let (c, ru, rv, _) = pts[i];
            let mut ring = Vec::with_capacity(sides);
            for k in 0..sides {
                let th = (k as f32 + 0.5) / sides as f32 * std::f32::consts::TAU;
                let (s, co) = th.sin_cos();
                let p = add(c, add(mul(u, co * ru), mul(v, s * rv)));
                let nn = norm(add(mul(u, co / ru.max(1e-4)), mul(v, s / rv.max(1e-4))));
                ring.push((p, nn));
            }
            rings.push(ring);
        }
        for i in 0..n - 1 {
            let col = pts[i + 1].3;
            for k in 0..sides {
                let k1 = (k + 1) % sides;
                let (a, b, c, d) = (rings[i][k], rings[i][k1], rings[i + 1][k1], rings[i + 1][k]);
                self.quad([a.0, b.0, c.0, d.0], [a.1, b.1, c.1, d.1], [bind; 4], col);
            }
        }
        for ri in [0usize, n - 1] {
            let other = if ri == 0 { 1 } else { n - 2 };
            let t = norm(sub(pts[ri].0, pts[other].0));
            let c = pts[ri].0;
            let col = pts[ri].3;
            for k in 0..sides {
                let k1 = (k + 1) % sides;
                self.tri([c, rings[ri][k].0, rings[ri][k1].0], [t, t, t], [bind; 3], col);
            }
        }
    }

    fn tube(&mut self, pts: &[(V3, f32, f32)], sides: usize, side: V3, bind: Bind, col: u32) {
        let with_col: Vec<(V3, f32, f32, u32)> = pts.iter().map(|&(p, ru, rv)| (p, ru, rv, col)).collect();
        self.tube_cols(&with_col, sides, side, bind);
    }

    fn blob(&mut self, c: V3, r: V3, lat: usize, lon: usize, bind: Bind, col: u32) {
        let pt = |i: usize, k: usize| {
            let phi = i as f32 / lat as f32 * std::f32::consts::PI;
            let th = k as f32 / lon as f32 * std::f32::consts::TAU;
            let s = [phi.sin() * th.cos(), phi.cos(), phi.sin() * th.sin()];
            let p = add(c, [s[0] * r[0], s[1] * r[1], s[2] * r[2]]);
            let n = norm([s[0] / r[0], s[1] / r[1], s[2] / r[2]]);
            (p, n)
        };
        for i in 0..lat {
            for k in 0..lon {
                let (a, b, cc, d) = (pt(i, k), pt(i, k + 1), pt(i + 1, k + 1), pt(i + 1, k));
                self.quad([a.0, b.0, cc.0, d.0], [a.1, b.1, cc.1, d.1], [bind; 4], col);
            }
        }
    }

    /// Curved tapered claw/talon from `base` through `mid` to razor `tip`.
    fn claw(&mut self, base: V3, mid: V3, tip: V3, r0: f32, side: V3, bind: Bind, c0: u32, c1: u32) {
        self.tube_cols(
            &[
                (base, r0, r0 * 0.85, c0),
                (mid, r0 * 0.65, r0 * 0.55, c0),
                (tip, 0.002, 0.002, c1),
            ],
            4,
            side,
            bind,
        );
    }
}


fn finish(b: Builder) -> WarriorMesh {
    let total = b.out.len() as u32;
    WarriorMesh { verts: b.out, sheathed: (0, total), drawn: (0, total) }
}

/// Ophelia: Claymore silhouette, long dark wavy hair, manic grin, trailing cape.
pub fn build_ophelia() -> WarriorMesh {
    let mut b = Builder { out: Vec::new() };
    let suit = pack([0.90, 0.89, 0.92], 0.0);
    let armor = pack([0.16, 0.15, 0.20], 0.7);
    let trim = pack([0.55, 0.52, 0.58], 0.7);
    let skin = pack([0.96, 0.88, 0.82], 0.0);
    let hair = pack([0.16, 0.08, 0.12], 0.0);
    let hair_hi = pack([0.34, 0.18, 0.24], 0.0);
    let cape_o = pack([0.22, 0.10, 0.16], 0.0);
    let cape_i = pack([0.46, 0.16, 0.22], 0.0);
    let lip = pack([0.28, 0.04, 0.07], 0.0);
    let tooth = pack([0.92, 0.90, 0.84], 0.15);
    let eye = pack([0.72, 0.62, 0.28], 0.4);
    let steel = pack([0.62, 0.64, 0.70], 1.0);
    let leather = pack([0.08, 0.06, 0.06], 0.0);
    let x = [1.0, 0.0, 0.0];
    let z = [0.0, 0.0, 1.0];

    // Legs
    for (j, sx) in [(5u32, 1.0f32), (6, -1.0)] {
        let bind = rigid(j);
        let lx = sx * 0.040;
        b.tube(
            &[
                ([lx, 0.50, 0.0], 0.038, 0.042),
                ([lx * 1.05, 0.30, 0.004], 0.027, 0.030),
                ([lx * 1.08, 0.16, 0.002], 0.024, 0.026),
                ([lx * 1.10, 0.05, 0.0], 0.021, 0.023),
            ],
            7, z, bind, suit,
        );
        b.tube(
            &[
                ([lx * 1.08, 0.30, 0.006], 0.030, 0.033),
                ([lx * 1.10, 0.14, 0.002], 0.026, 0.028),
                ([lx * 1.12, 0.05, 0.0], 0.022, 0.024),
            ],
            7, z, bind, armor,
        );
        b.blob([lx * 1.12, 0.022, 0.030], [0.022, 0.020, 0.046], 4, 6, bind, armor);
    }

    // Hips and torso
    b.tube(
        &[([0.0, 0.47, 0.0], 0.060, 0.046), ([0.0, 0.585, 0.0], 0.050, 0.040)],
        8, z, rigid(0), suit,
    );
    b.tube(
        &[
            ([0.0, 0.575, 0.0], 0.050, 0.040),
            ([0.0, 0.68, 0.006], 0.060, 0.046),
            ([0.0, 0.75, 0.008], 0.070, 0.050),
            ([0.0, 0.80, 0.0], 0.080, 0.044),
            ([0.0, 0.845, 0.0], 0.030, 0.028),
        ],
        10, z, rigid(1), suit,
    );
    // Dark breastplate
    b.blob([0.0, 0.74, 0.028], [0.062, 0.055, 0.028], 4, 8, rigid(1), armor);
    b.tube(&[([0.0, 0.84, 0.0], 0.028, 0.026), ([0.0, 0.875, 0.002], 0.026, 0.024)], 8, z, rigid(1), armor);

    // Arms and pauldrons
    for (j, sx) in [(3u32, 1.0f32), (4, -1.0)] {
        let bind = rigid(j);
        let sh = [sx * 0.10, 0.78, 0.0];
        let el = [sx * 0.118, 0.64, -0.01];
        let wr = [sx * 0.122, 0.52, 0.03];
        b.tube(&[(sh, 0.024, 0.024), (el, 0.019, 0.019)], 6, z, bind, suit);
        b.tube(&[(el, 0.021, 0.021), (wr, 0.018, 0.018)], 6, z, bind, armor);
        b.blob(add(wr, [0.0, -0.016, 0.004]), [0.016, 0.018, 0.015], 4, 6, bind, armor);
        let c = [sx * 0.112, 0.805, -0.004];
        b.blob(c, [0.052, 0.034, 0.050], 4, 7, bind, armor);
        b.blob(add(c, [sx * 0.014, -0.032, 0.0]), [0.044, 0.018, 0.044], 4, 6, bind, trim);
    }

    // Head, eyes, manic grin
    let hb = rigid(2);
    b.blob([0.0, 0.930, 0.006], [0.050, 0.062, 0.052], 6, 8, hb, skin);
    for sx in [1.0f32, -1.0] {
        b.blob([sx * 0.016, 0.938, 0.046], [0.008, 0.005, 0.004], 3, 5, hb, eye);
    }
    // Wide manic grin: dark mouth, teeth row, upturned corners
    b.blob([0.0, 0.898, 0.052], [0.040, 0.018, 0.012], 3, 6, hb, lip);
    for i in 0..6 {
        let fx = -0.022 + i as f32 * 0.009;
        b.blob([fx, 0.902, 0.056], [0.0040, 0.0065, 0.0030], 3, 4, hb, tooth);
    }
    b.blob([-0.032, 0.910, 0.044], [0.008, 0.006, 0.005], 3, 4, hb, lip);
    b.blob([0.032, 0.910, 0.044], [0.008, 0.006, 0.005], 3, 4, hb, lip);

    // Long dark wavy hair: crown plus waves down the sides past the waist
    b.blob([0.0, 0.962, -0.016], [0.066, 0.058, 0.058], 5, 8, hb, hair);
    b.blob([-0.072, 0.78, -0.05], [0.034, 0.20, 0.030], 5, 7, hb, hair);
    b.blob([0.074, 0.76, -0.055], [0.032, 0.21, 0.028], 5, 7, Bind(2, 7, 0.25), hair_hi);
    b.blob([0.0, 0.958, 0.030], [0.036, 0.016, 0.016], 4, 6, hb, hair);
    // side-swept fringe
    b.tube(
        &[([0.028, 0.955, 0.030], 0.016, 0.012), ([0.040, 0.910, 0.034], 0.012, 0.010), ([0.034, 0.870, 0.028], 0.006, 0.005)],
        5, x, hb, hair,
    );
    for (sx, phase) in [(1.0f32, 0.0f32), (-1.0, 1.3), (0.15, 2.2), (-0.35, 0.7)] {
        let mut pts = Vec::new();
        for i in 0..7 {
            let t = i as f32 / 6.0;
            let wave = (t * 8.0 + phase).sin() * 0.034;
            let y = 0.96 - t * 0.78;
            let zz = -0.055 - t * 0.04 + (t * 6.0 + phase).cos() * 0.016;
            let xx = sx * (0.046 + t * 0.028) + wave;
            let r = 0.026 * (1.0 - t * 0.62);
            pts.push(([xx, y, zz], r, r * 0.75));
        }
        b.tube(&pts, 5, x, Bind(2, 7, 0.35), if phase > 1.0 { hair_hi } else { hair });
    }

    // Snake-like trailing cape: narrow wavy ribbon behind, curling sideways
    let mut cape = Vec::new();
    for i in 0..11 {
        let t = i as f32 / 10.0;
        let y = 0.78 - t * 0.70;
        let wave = (t * std::f32::consts::TAU * 1.6).sin();
        let xx = 0.02 + wave * (0.05 + t * 0.16);
        let zz = -0.06 - t * 0.72;
        let rx = 0.034 + t * 0.018;
        let rz = 0.016 + t * 0.006;
        cape.push(([xx, y.max(0.03), zz], rx, rz));
    }
    b.tube(&cape, 7, x, Bind(1, 7, 0.7), cape_o);
    // inner ridge so the trail reads as a second tone
    let mut ridge = Vec::new();
    for i in 0..10 {
        let t = i as f32 / 9.0;
        let y = 0.76 - t * 0.64;
        let wave = (t * std::f32::consts::TAU * 1.6).sin();
        ridge.push(([0.02 + wave * (0.05 + t * 0.16), y.max(0.05), -0.05 - t * 0.66], 0.014, 0.010));
    }
    b.tube(&ridge, 5, x, Bind(1, 7, 0.75), cape_i);
    // shoulder cape collar
    b.blob([0.0, 0.80, -0.03], [0.10, 0.03, 0.05], 4, 8, rigid(1), cape_o);

    // Claymore on the back, diagonal
    let hilt = [0.07, 0.98, -0.07];
    let dir = norm([-0.16, -1.0, -0.04]);
    b.tube(&[(hilt, 0.008, 0.008), (add(hilt, mul(dir, 0.10)), 0.008, 0.008)], 5, z, rigid(1), leather);
    b.blob(hilt, [0.012, 0.012, 0.012], 3, 5, rigid(1), steel);
    let guard = add(hilt, mul(dir, 0.10));
    let side = norm(cross(dir, z));
    b.tube(&[(sub(guard, mul(side, 0.055)), 0.008, 0.007), (add(guard, mul(side, 0.055)), 0.008, 0.007)], 5, dir, rigid(1), armor);
    let tip = add(guard, mul(dir, 0.70));
    b.tube(&[(add(guard, mul(dir, 0.01)), 0.026, 0.006), (add(guard, mul(dir, 0.58)), 0.022, 0.005), (tip, 0.002, 0.002)], 4, side, rigid(1), steel);

    finish(b)
}

/// Awakened worm: fleshy curved body rising from the ground, wide maw on top.
pub fn build_worm() -> WarriorMesh {
    let mut b = Builder { out: Vec::new() };
    let flesh = pack([0.62, 0.30, 0.22], 0.02);
    let flesh_hi = pack([0.74, 0.40, 0.28], 0.02);
    let rust = pack([0.48, 0.22, 0.14], 0.04);
    let brown = pack([0.34, 0.16, 0.11], 0.0);
    let fold = pack([0.26, 0.11, 0.08], 0.0);
    let gullet = pack([0.28, 0.03, 0.04], 0.0);
    let gullet_dk = pack([0.12, 0.01, 0.02], 0.0);
    let tooth = pack([0.90, 0.82, 0.66], 0.15);
    let lip = pack([0.55, 0.20, 0.16], 0.0);
    let eye = pack([0.92, 0.62, 0.16], 0.35);
    let x = [1.0, 0.0, 0.0];

    // Curved centerline: tail on the ground, body leans and arches, head tips forward.
    let spine: [(V3, f32, u32); 12] = [
        ([0.10, 0.035, -0.70], 0.038, 6),
        ([0.16, 0.055, -0.56], 0.070, 6),
        ([0.12, 0.09, -0.42], 0.105, 0),
        ([0.02, 0.16, -0.32], 0.145, 0),
        ([-0.08, 0.28, -0.26], 0.125, 0),
        ([-0.12, 0.42, -0.18], 0.160, 1),
        ([-0.06, 0.56, -0.10], 0.135, 1),
        ([0.04, 0.70, -0.02], 0.168, 5),
        ([0.10, 0.82, 0.06], 0.140, 5),
        ([0.06, 0.93, 0.12], 0.175, 2),
        ([0.00, 1.00, 0.16], 0.190, 2),
        ([0.00, 1.04, 0.18], 0.175, 2),
    ];
    // Soft connecting flesh, no hard rings.
    for i in 0..spine.len() - 1 {
        let (a, ra, ja) = spine[i];
        let (c, rc, _) = spine[i + 1];
        let col = if i % 3 == 0 { flesh } else if i % 3 == 1 { rust } else { brown };
        b.tube(&[(a, ra * 0.92, ra * 0.84), (c, rc * 0.92, rc * 0.84)], 10, x, rigid(ja), col);
    }
    // Bulging uneven segments with slight lateral wobble and soft folds.
    for i in 1..spine.len() - 1 {
        let (c, r, j) = spine[i];
        let wobble = ((i as f32) * 1.7).sin() * 0.018;
        let bulge = r * (1.08 + 0.10 * ((i as f32) * 2.3).sin().abs());
        let squash = 0.78 + 0.08 * ((i as f32) * 1.1).cos();
        let col = match i % 4 {
            0 => flesh_hi,
            1 => flesh,
            2 => rust,
            _ => brown,
        };
        b.blob(
            [c[0] + wobble, c[1], c[2] - wobble * 0.4],
            [bulge, bulge * 0.72, bulge * squash],
            5,
            9,
            rigid(j),
            col,
        );
        // Soft fold tucked under the bulge, darker, not a regular band.
        if i % 2 == 0 {
            b.blob(
                [c[0] + wobble * 0.5, c[1] - bulge * 0.28, c[2] + 0.01],
                [bulge * 0.78, bulge * 0.16, bulge * 0.62],
                3,
                7,
                rigid(j),
                fold,
            );
        }
    }

    // Wide maw at the top, opening upward toward the camera.
    let hb = rigid(2);
    let head = [0.00, 1.02, 0.16];
    b.blob(head, [0.22, 0.13, 0.20], 6, 10, hb, flesh);
    b.blob([head[0], head[1] + 0.06, head[2]], [0.20, 0.055, 0.185], 4, 12, hb, lip);
    // Dark red gullet, wide and visible from above.
    b.blob([head[0], head[1] + 0.085, head[2] + 0.01], [0.145, 0.040, 0.135], 4, 12, hb, gullet);
    b.blob([head[0], head[1] + 0.055, head[2] + 0.01], [0.070, 0.045, 0.065], 4, 8, hb, gullet_dk);
    // Rings of teeth around the opening, tips leaning inward and up.
    for (ring, rad, n, lift) in [
        (0usize, 0.155f32, 18usize, 0.10f32),
        (1, 0.108, 13, 0.075),
        (2, 0.062, 9, 0.055),
    ] {
        for k in 0..n {
            let a = k as f32 / n as f32 * std::f32::consts::TAU + ring as f32 * 0.21;
            let (sn, cs) = a.sin_cos();
            let base = [
                head[0] + cs * rad,
                head[1] + lift,
                head[2] + 0.01 + sn * rad * 0.92,
            ];
            let tip = [
                head[0] + cs * rad * 0.42,
                head[1] + lift + 0.055,
                head[2] + 0.01 + sn * rad * 0.38,
            ];
            let mid = mul(add(base, tip), 0.5);
            b.claw(base, mid, tip, 0.014, x, hb, tooth, tooth);
        }
    }
    // Lower jaw lip on joint 7, front edge of the opening.
    b.blob([0.0, 0.96, 0.32], [0.12, 0.035, 0.045], 4, 8, rigid(7), rust);
    // Small eyes on the rim, not covering the maw.
    for (ex, ez) in [(-0.16f32, 0.08f32), (-0.10, 0.02), (0.10, 0.02), (0.16, 0.08)] {
        b.blob([ex, 1.08, ez], [0.018, 0.012, 0.014], 3, 5, hb, eye);
    }

    finish(b)
}

fn pivots_ophelia() -> [V3; JOINTS] {
    let m = |v: V3| [-v[2], v[1], -v[0]];
    [
        m([0.0, 0.50, 0.0]),
        m([0.0, 0.585, 0.0]),
        m([0.0, 0.86, 0.0]),
        m([0.10, 0.79, 0.0]),
        m([-0.10, 0.79, 0.0]),
        m([0.04, 0.50, 0.0]),
        m([-0.04, 0.50, 0.0]),
        m([0.0, 0.78, -0.04]),
    ]
}

fn pivots_worm() -> [V3; JOINTS] {
    let m = |v: V3| [-v[2], v[1], -v[0]];
    [
        m([0.0, 0.18, -0.32]),
        m([0.0, 0.48, -0.10]),
        m([0.0, 0.86, 0.18]),
        m([0.08, 0.70, 0.04]),
        m([-0.08, 0.70, 0.04]),
        m([0.0, 0.70, 0.02]),
        m([0.0, 0.06, -0.70]),
        m([0.0, 0.78, 0.32]),
    ]
}

fn joint(pivot: V3, d: V3, yaw: f32, roll: f32) -> [f32; 12] {
    let (sy, cy) = yaw.sin_cos();
    let (sr, cr) = roll.sin_cos();
    let ry = [[cy, 0.0, -sy], [0.0, 1.0, 0.0], [sy, 0.0, cy]];
    let rz = [[cr, -sr, 0.0], [sr, cr, 0.0], [0.0, 0.0, 1.0]];
    let mut r = [[0.0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = (0..3).map(|k| ry[i][k] * rz[k][j]).sum();
        }
    }
    let rp = [dot(r[0], pivot), dot(r[1], pivot), dot(r[2], pivot)];
    let t = add(sub(pivot, rp), d);
    [
        r[0][0], r[0][1], r[0][2], t[0],
        r[1][0], r[1][1], r[1][2], t[1],
        r[2][0], r[2][1], r[2][2], t[2],
    ]
}

fn deltas(p: &PoseInput) -> ([[f32; 3]; 7], [f32; 7], [f32; 7]) {
    let at = |q: &PoseInput| pose_fighter(&PoseInput { x: 0.0, z: 0.0, facing: 0, cam_yaw: 0, ..*q });
    let posed = at(p);
    let rest = at(&PoseInput { time: 0.0, hurt: false, clip: FightClip::Idle, clip_u: 0.0, ..*p });
    let s = p.size.max(1e-3);
    let mut d = [[0.0; 3]; 7];
    let mut yaw = [0.0; 7];
    let mut lean = [0.0; 7];
    for i in 0..7 {
        d[i] = [-(posed[i].x - rest[i].x) / s, (posed[i].y - rest[i].y) / s, -(posed[i].z - rest[i].z) / s];
        yaw[i] = posed[i].yaw - rest[i].yaw;
        lean[i] = posed[i].lean - rest[i].lean;
    }
    (d, yaw, lean)
}

pub fn ophelia_palette(p: &PoseInput) -> [[f32; 12]; JOINTS] {
    let (d, yaw, lean) = deltas(p);
    let piv = pivots_ophelia();
    let mut out = [[0.0; 12]; JOINTS];
    out[0] = joint(piv[0], d[0], yaw[0], 0.0);
    out[1] = joint(piv[1], d[1], yaw[1] * 0.5, lean[1] * 0.5);
    out[2] = joint(piv[2], d[2], yaw[2], lean[2] * 0.4);
    out[3] = joint(piv[3], d[3], yaw[3] * 0.6, lean[3] * 1.2);
    out[4] = joint(piv[4], d[4], yaw[4] * 0.5, lean[4] * 0.9);
    out[5] = joint(piv[5], d[5], 0.0, lean[5] * 0.5);
    out[6] = joint(piv[6], d[6], 0.0, lean[6] * 0.5);
    // Trailing cape sways and follows the torso.
    let sway = (p.time * 1.6).sin() * 0.03;
    let hem = [d[1][0] * 0.4 + sway, d[1][1], d[1][2] * 0.5 - 0.02];
    out[7] = joint(piv[7], hem, yaw[1] * 0.35 + sway * 2.0, 0.0);
    out
}

pub fn worm_palette(p: &PoseInput) -> [[f32; 12]; JOINTS] {
    let (d, yaw, lean) = deltas(p);
    let piv = pivots_worm();
    let t = p.time;
    // Idle sway: lateral wave along the body, stronger toward the head.
    let sway = |phase: f32, amp: f32| (t * 1.7 + phase).sin() * amp;
    let lunge = match p.clip {
        FightClip::Slash | FightClip::Flash => {
            let u = p.clip_u.clamp(0.0, 1.0);
            if u < 0.22 { -0.04 * (u / 0.22) } else { 0.16 * ((u - 0.22) / 0.25).min(1.0) * (1.0 - ((u - 0.55) / 0.45).clamp(0.0, 1.0)) }
        }
        _ => 0.0,
    };
    let mut out = [[0.0; 12]; JOINTS];
    out[0] = joint(piv[0], [d[0][0] + sway(0.4, 0.025), d[0][1], d[0][2] + lunge * 0.35], yaw[0] + sway(0.4, 0.08), 0.0);
    out[1] = joint(piv[1], [d[1][0] + sway(1.1, 0.04), d[1][1], d[1][2] + lunge * 0.7], yaw[1] * 0.5 + sway(1.1, 0.12), lean[1] * 0.4);
    out[2] = joint(piv[2], [d[2][0] + sway(1.8, 0.055), d[2][1] + sway(0.6, 0.015), d[2][2] + lunge], yaw[2] + sway(1.8, 0.16), lean[2] * 0.5);
    out[3] = joint(piv[3], d[3], yaw[3] * 0.4, lean[3] * 0.6);
    out[4] = joint(piv[4], d[4], yaw[4] * 0.4, lean[4] * 0.6);
    out[5] = joint(piv[5], [d[1][0] + sway(1.4, 0.035), d[1][1], d[1][2] + lunge * 0.8], sway(1.4, 0.10), 0.0);
    out[6] = joint(piv[6], [d[6][0] + sway(0.0, 0.03), d[6][1], d[6][2]], sway(0.0, 0.14), 0.0);
    // Jaw opens on the attack.
    let open = match p.clip {
        FightClip::Slash | FightClip::Flash => 0.35 + 0.25 * (p.clip_u * std::f32::consts::PI).sin(),
        FightClip::Hurt => 0.22,
        _ => 0.05 * (t * 2.0).sin().abs(),
    };
    out[7] = joint(piv[7], [d[2][0], d[2][1], d[2][2] + lunge], yaw[2], open);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(m: &WarriorMesh) -> (f32, f32, usize) {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for v in &m.verts {
            lo = lo.min(v.0[1]);
            hi = hi.max(v.0[1]);
        }
        (lo, hi, m.verts.len())
    }

    #[test]
    fn ophelia_and_worm_are_original_board_meshes() {
        let o = build_ophelia();
        let w = build_worm();
        let (olo, ohi, on) = bounds(&o);
        let (wlo, whi, wn) = bounds(&w);
        assert!(on > 1500 && on < 20000, "ophelia verts {on}");
        assert!(wn > 1200 && wn < 20000, "worm verts {wn}");
        assert!(olo > -0.05 && ohi > 0.9 && ohi < 1.25, "ophelia y {olo}..{ohi}");
        assert!(wlo > -0.05 && whi > 0.8 && whi < 1.25, "worm y {wlo}..{whi}");
        assert_eq!(o.verts.len() % 3, 0);
        assert_eq!(w.verts.len() % 3, 0);
    }
}
