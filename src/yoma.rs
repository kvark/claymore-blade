//! Original procedural Claymore Yoma monster: a lanky, hunched humanoid
//! with protruding ribs, gangly arms, oversized blood-tipped claws and an
//! elongated snarling jaw with fangs (per c1-anime-yoma-settei.jpg and the
//! claw cut-in art).
//!
//! Uses the same 8-joint skinned `WarriorVertex` format as `warrior.rs`
//! (per-vertex albedo + metal, WebGL2-safe, no external model asset).
//!
//! Joints: 0 hip, 1 hunched torso, 2 head/upper skull, 3 right claw arm,
//! 4 left claw arm, 5/6 bowed legs, 7 hinged elongated lower jaw.

use crate::clip::FightClip;
use crate::skel::{pose_fighter, PoseInput, JOINTS};
use crate::warrior::{WarriorMesh, WarriorVertex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub flesh: [f32; 3],
    pub sinew: [f32; 3],
    pub cloth: [f32; 3],
    pub hair: [f32; 3],
    pub eye: [f32; 3],
    pub claw_base: [f32; 3],
    pub claw_tip: [f32; 3],
    /// Forearm reach multiplier (1.0 common, >1.0 Long Yoma).
    pub arm_reach: f32,
    /// Claw length multiplier.
    pub claw_scale: f32,
    /// Jaw elongation multiplier.
    pub jaw_scale: f32,
    /// Silhouette family built on the shared 8-joint skeleton.
    pub form: Form,
}

/// Body plan for a yoma variant. Joints and pivots stay the common layout,
/// so every FightClip drives each form unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Broad hunched back, heavy right arm, swept horns.
    Hulk,
    /// Elongated limbs and neck, swept-back crest.
    Stretch,
    /// Small, low, forward-hunched sprinter with a spiny ridge.
    Skitter,
}

pub const COMMON: Look = Look {
    flesh: [0.25, 0.19, 0.17],
    sinew: [0.36, 0.27, 0.23],
    cloth: [0.09, 0.07, 0.08],
    hair: [0.30, 0.18, 0.11],
    eye: [1.0, 0.52, 0.12],
    claw_base: [0.85, 0.81, 0.72],
    claw_tip: [0.64, 0.06, 0.05],
    arm_reach: 1.08,
    claw_scale: 1.28,
    jaw_scale: 1.28,
    form: Form::Hulk,
};

pub const STRETCH: Look = Look {
    flesh: [0.30, 0.31, 0.36],
    sinew: [0.42, 0.43, 0.48],
    cloth: [0.07, 0.06, 0.09],
    hair: [0.12, 0.12, 0.16],
    eye: [1.0, 0.70, 0.16],
    claw_base: [0.88, 0.84, 0.76],
    claw_tip: [0.74, 0.05, 0.05],
    arm_reach: 1.24,
    claw_scale: 1.32,
    jaw_scale: 1.18,
    form: Form::Stretch,
};

/// Small, fast common yoma: sickly olive hide and a hot green eye glow.
pub const SKITTER: Look = Look {
    flesh: [0.20, 0.23, 0.16],
    sinew: [0.30, 0.33, 0.22],
    cloth: [0.07, 0.08, 0.06],
    hair: [0.10, 0.11, 0.08],
    eye: [0.62, 1.0, 0.30],
    claw_base: [0.82, 0.80, 0.70],
    claw_tip: [0.55, 0.08, 0.05],
    arm_reach: 1.0,
    claw_scale: 1.1,
    jaw_scale: 1.05,
    form: Form::Skitter,
};

pub fn look_for(template_id: &str) -> Look {
    match template_id {
        "yoma_stretch" => STRETCH,
        _ => COMMON,
    }
}

/// Mesh id of the small skitter variant (a second look for common yoma).
pub const SKITTER_MESH: &str = "yoma_skitter";

/// Which variant a board unit wears. Long Yoma stretch; common yoma split
/// between the hulk and the skitter by a stable hash of the unit id, so the
/// same enemy always looks the same and rules are untouched.
pub fn variant_mesh(template_id: &str, unit_id: &str) -> &'static str {
    if template_id == "yoma_stretch" {
        return "yoma_stretch";
    }
    let h = unit_id.bytes().fold(2166136261u32, |a, b| (a ^ b as u32).wrapping_mul(16777619));
    if h & 1 == 1 { SKITTER_MESH } else { "yoma" }
}

pub fn look_for_mesh(mesh_id: &str) -> Look {
    match mesh_id {
        "yoma_stretch" => STRETCH,
        SKITTER_MESH => SKITTER,
        _ => COMMON,
    }
}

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

/// Build the procedural Yoma mesh. `sheathed` and `drawn` cover the same full
/// range (yoma fight with their claws).
pub fn build(look: &Look) -> WarriorMesh {
    let mut b = Builder { out: Vec::new() };
    let flesh = pack(look.flesh, 0.0);
    let sinew = pack(look.sinew, 0.05);
    let cloth = pack(look.cloth, 0.0);
    let hair = pack(look.hair, 0.0);
    // metal 1.0 marks an emissive accent: the shader draws it unlit.
    let eye = pack(look.eye, 1.0);
    let mouth = pack([0.16, 0.02, 0.03], 0.0);
    let fang = pack([0.92, 0.90, 0.84], 0.2);
    let claw0 = pack(look.claw_base, 0.25);
    let claw1 = pack(look.claw_tip, 0.4);
    let x = [1.0, 0.0, 0.0];
    let z = [0.0, 0.0, 1.0];

    // --- Bowed, sinewy legs (joints 5 right, 6 left) + splayed 3-talon feet ---
    for (j, sx) in [(5u32, 1.0f32), (6, -1.0)] {
        let bind = rigid(j);
        let hip = [sx * 0.075, 0.45, -0.04];
        let knee = [sx * 0.135, 0.26, 0.075];
        let ankle = [sx * 0.115, 0.05, -0.02];
        let foot = [sx * 0.125, 0.024, 0.045];
        b.tube(
            &[
                (hip, 0.042, 0.046),
                ([sx * 0.11, 0.35, 0.025], 0.030, 0.034),
                (knee, 0.028, 0.030),
                ([sx * 0.125, 0.15, 0.02], 0.021, 0.024),
                (ankle, 0.017, 0.020),
            ],
            6,
            z,
            bind,
            flesh,
        );
        // Bony knee cap
        b.blob(add(knee, [0.0, 0.0, 0.018]), [0.022, 0.024, 0.018], 4, 6, bind, sinew);
        // Splayed foot pad
        b.blob(foot, [0.032, 0.018, 0.048], 4, 6, bind, flesh);
        // Three clawed toes gripping forward
        for (ti, spread) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
            let base = add(foot, [spread * 0.022, -0.004, 0.036]);
            let mid = add(base, [spread * 0.016, 0.004, 0.028]);
            let tip = add(mid, [spread * 0.010, -0.016, 0.024 + if ti == 1 { 0.008 } else { 0.0 }]);
            b.claw(base, mid, tip, 0.007, x, bind, claw0, claw1);
        }
    }

    // --- Pelvis + ragged dark loincloth/shorts (joint 0) ---
    b.tube(
        &[
            ([0.0, 0.40, -0.045], 0.088, 0.058),
            ([0.0, 0.48, -0.030], 0.072, 0.050),
        ],
        8,
        z,
        rigid(0),
        cloth,
    );
    // Ragged shorts cuffs over upper thighs
    for sx in [1.0f32, -1.0] {
        b.tube(
            &[
                ([sx * 0.070, 0.45, -0.038], 0.048, 0.052),
                ([sx * 0.095, 0.36, 0.005], 0.042, 0.044),
            ],
            6,
            z,
            rigid(0),
            cloth,
        );
    }

    // --- Hunched emaciated torso, protruding ribs, bony spine (joint 1) ---
    b.tube(
        &[
            ([0.0, 0.47, -0.025], 0.055, 0.042),
            ([0.0, 0.56, 0.005], 0.052, 0.040),
            ([0.0, 0.66, 0.040], 0.084, 0.058),
            ([0.0, 0.76, 0.072], 0.118, 0.062),
            ([0.0, 0.81, 0.095], 0.054, 0.042),
        ],
        8,
        z,
        rigid(1),
        flesh,
    );
    // Four pairs of protruding rib ridges wrapping around the gaunt chest
    for i in 0..4 {
        let t = i as f32 / 3.0;
        let ry = 0.58 + t * 0.135;
        let rz = 0.015 + t * 0.045;
        let rx = 0.064 + t * 0.028;
        for sx in [1.0f32, -1.0] {
            b.tube(
                &[
                    ([sx * 0.025, ry + 0.012, rz - 0.042], 0.008, 0.008),
                    ([sx * (rx + 0.010), ry, rz + 0.004], 0.009, 0.008),
                    ([sx * 0.028, ry - 0.010, rz + 0.048], 0.007, 0.007),
                ],
                4,
                [0.0, 1.0, 0.0],
                rigid(1),
                sinew,
            );
        }
    }
    // Sharp hunched dorsal vertebrae spikes along the spine
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let base = [0.0, 0.52 + t * 0.25, -0.048 + t * 0.075];
        let tip = add(base, [0.0, 0.012, -0.036 - 0.010 * (1.0 - (t - 0.6).abs())]);
        b.tube(&[(base, 0.014, 0.016), (tip, 0.003, 0.003)], 4, x, rigid(1), sinew);
    }

    // --- Long gangly arms + oversized 3-claw hands (joints 3 right, 4 left) ---
    let reach = look.arm_reach;
    let cs = look.claw_scale;
    for (j, sx) in [(3u32, 1.0f32), (4, -1.0)] {
        let bind = rigid(j);
        let sh = [sx * 0.132, 0.77, 0.065];
        let el = [sx * 0.185, 0.54, 0.035];
        let wr = [sx * (0.145 + 0.015 * reach), 0.34 - 0.05 * (reach - 1.0), 0.165 * reach];
        // Bony shoulder knot
        b.blob(sh, [0.036, 0.034, 0.036], 4, 6, bind, sinew);
        b.tube(
            &[
                (sh, 0.028, 0.028),
                ([sx * 0.165, 0.65, 0.048], 0.020, 0.022),
                (el, 0.024, 0.024),
                ([sx * 0.170, 0.44, 0.105 * reach], 0.022, 0.025),
                (wr, 0.020, 0.022),
            ],
            6,
            z,
            bind,
            flesh,
        );
        // Gaunt palm
        let palm = add(wr, [-sx * 0.008, -0.026, 0.028]);
        b.blob(palm, [0.024, 0.024, 0.034], 4, 6, bind, flesh);
        // Three long hooked scythe claws (ivory base -> blood-stained razor tip)
        for (ci, spread) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
            let len = (if ci == 1 { 0.135 } else { 0.115 }) * cs;
            let c_base = add(palm, [spread * 0.018, -0.008, 0.026]);
            let c_mid = add(c_base, [spread * 0.026 - sx * 0.012, -len * 0.28, len * 0.52]);
            let c_tip = add(c_mid, [spread * 0.010 - sx * 0.034, -len * 0.55, len * 0.22]);
            b.claw(c_base, c_mid, c_tip, 0.0095 * cs.sqrt(), x, bind, claw0, claw1);
        }
        // Dewclaw / thumb talon
        let t_base = add(palm, [-sx * 0.020, -0.006, 0.012]);
        let t_mid = add(t_base, [-sx * 0.028, -0.020, 0.030 * cs]);
        let t_tip = add(t_mid, [-sx * 0.016, -0.032 * cs, 0.014 * cs]);
        b.claw(t_base, t_mid, t_tip, 0.0075, x, bind, claw0, claw1);
    }

    // --- Feral skull, amber eyes, spiky hair & elongated snarling jaw ---
    let hb = rigid(2);
    // Sinewy forward-thrust neck
    b.tube(
        &[
            ([0.0, 0.78, 0.088], 0.036, 0.036),
            ([0.0, 0.84, 0.145], 0.030, 0.032),
        ],
        6,
        z,
        hb,
        flesh,
    );
    // Cranium + prominent brow ridge
    let head = [0.0, 0.88, 0.165];
    b.blob(head, [0.056, 0.062, 0.068], 5, 8, hb, flesh);
    b.blob(add(head, [0.0, 0.016, 0.048]), [0.052, 0.018, 0.024], 4, 6, hb, sinew);
    // Pointed feral ears
    for sx in [1.0f32, -1.0] {
        b.tube(
            &[
                ([sx * 0.052, 0.875, 0.155], 0.012, 0.014),
                ([sx * 0.082, 0.905, 0.130], 0.003, 0.004),
            ],
            4,
            z,
            hb,
            flesh,
        );
    }
    // Glowing amber-gold slit eyes
    for sx in [1.0f32, -1.0] {
        b.blob(add(head, [sx * 0.024, 0.004, 0.062]), [0.020, 0.012, 0.010], 3, 5, hb, eye);
    }
    // Spiky rust-brown hair crown (matching c1-anime-yoma-settei.jpg)
    b.blob(add(head, [0.0, 0.032, -0.012]), [0.058, 0.042, 0.062], 4, 7, hb, hair);
    for (hx, hz, lift) in [
        (0.0, -0.055, 0.045),
        (0.038, -0.040, 0.038),
        (-0.038, -0.040, 0.038),
        (0.024, 0.020, 0.048),
        (-0.024, 0.020, 0.048),
    ] {
        let base = add(head, [hx, 0.036, hz]);
        let tip = add(base, [hx * 0.5, lift, hz * 0.8 - 0.025]);
        b.tube(&[(base, 0.018, 0.016), (tip, 0.003, 0.003)], 4, x, hb, hair);
    }

    // Upper snout / maxilla + dark crimson mouth interior + upper fangs
    let js = look.jaw_scale;
    let snout = add(head, [0.0, -0.024, 0.062 * js]);
    b.blob(snout, [0.042, 0.022, 0.044 * js], 4, 6, hb, flesh);
    b.blob(add(snout, [0.0, -0.018, -0.008]), [0.034, 0.022, 0.036 * js], 4, 6, hb, mouth);
    for fx in [-0.026f32, -0.010, 0.010, 0.026] {
        let fz = snout[2] + (0.034 - fx.abs() * 0.45) * js;
        let len = if fx.abs() > 0.018 { 0.024 } else { 0.016 };
        b.tube(
            &[([fx, snout[1] - 0.010, fz], 0.005, 0.005), ([fx * 0.95, snout[1] - 0.010 - len, fz + 0.004], 0.0015, 0.0015)],
            4,
            x,
            hb,
            fang,
        );
    }

    // --- Elongated hinged lower jaw (joint 7) + lower fangs ---
    let jb = rigid(7);
    let jaw_hinge = add(head, [0.0, -0.045, 0.018]);
    let jaw_mid = add(head, [0.0, -0.088, 0.068 * js]);
    let jaw_chin = add(head, [0.0, -0.105, 0.112 * js]);
    b.tube(
        &[
            (jaw_hinge, 0.040, 0.020),
            (jaw_mid, 0.036, 0.018),
            (jaw_chin, 0.022, 0.014),
        ],
        6,
        x,
        jb,
        flesh,
    );
    for fx in [-0.024f32, -0.009, 0.009, 0.024] {
        let fz = jaw_chin[2] - fx.abs() * 0.55;
        let len = if fx.abs() > 0.016 { 0.022 } else { 0.015 };
        b.tube(
            &[([fx, jaw_chin[1] + 0.008, fz], 0.0048, 0.0048), ([fx * 0.95, jaw_chin[1] + 0.008 + len, fz + 0.004], 0.0015, 0.0015)],
            4,
            x,
            jb,
            fang,
        );
    }

    // --- Variant features (same joints: horns/crest ride the head, hump the torso) ---
    let horn = pack([0.62, 0.58, 0.50], 0.1);
    // Emissive accents (metal 1.0): drawn unlit so they read through fog and night.
    let horn_tip = pack([1.0, 0.46, 0.10], 1.0);
    let amber = pack([1.0, 0.70, 0.16], 1.0);
    let green = pack([0.55, 1.0, 0.25], 1.0);
    match look.form {
        Form::Hulk => {
            // Big swept ram horns curling out, up and back from the temples.
            for sx in [1.0f32, -1.0] {
                b.tube(
                    &[
                        (add(head, [sx * 0.040, 0.040, 0.000]), 0.030, 0.030),
                        (add(head, [sx * 0.120, 0.100, -0.035]), 0.023, 0.023),
                        (add(head, [sx * 0.165, 0.090, -0.100]), 0.014, 0.014),
                        (add(head, [sx * 0.160, 0.035, -0.140]), 0.004, 0.004),
                    ],
                    5,
                    z,
                    hb,
                    horn,
                );
                // Glowing ember tip on each horn.
                b.blob(add(head, [sx * 0.168, 0.055, -0.120]), [0.034, 0.034, 0.034], 3, 6, hb, horn_tip);
            }
            // Heavy shoulder mass: a broad hump behind the neck plus two shoulder slabs.
            b.blob([0.0, 0.85, 0.010], [0.190, 0.105, 0.120], 4, 8, rigid(1), flesh);
            for sx in [1.0f32, -1.0] {
                b.blob([sx * 0.150, 0.76, 0.000], [0.085, 0.080, 0.090], 4, 7, rigid(1), flesh);
            }
        }
        Form::Stretch => {
            // Swept-back crest of long thin spines, amber-lit tips.
            for (i, hx) in [-0.03f32, 0.0, 0.03].into_iter().enumerate() {
                let base = add(head, [hx, 0.045, -0.02]);
                let tip = add(base, [hx * 1.5, 0.05 - 0.01 * i as f32, -0.15]);
                b.tube(&[(base, 0.010, 0.010), (tip, 0.002, 0.002)], 4, x, hb, hair);
                b.blob(tip, [0.024, 0.024, 0.024], 3, 5, hb, amber);
            }
            // Amber throat glow under the long jaw.
            b.blob(add(head, [0.0, -0.075, 0.045]), [0.040, 0.024, 0.026], 3, 6, hb, amber);
        }
        Form::Skitter => {
            // Row of short spines down the hunched back.
            for i in 0..4 {
                let t = i as f32 / 3.0;
                let base = [0.0, 0.56 + t * 0.22, -0.05 + t * 0.07];
                let tip = add(base, [0.0, 0.05, -0.05]);
                b.tube(&[(base, 0.012, 0.012), (tip, 0.002, 0.002)], 4, x, rigid(1), sinew);
                // Sickly green glow at the spine tips, readable from above.
                b.blob(tip, [0.022, 0.022, 0.022], 3, 5, rigid(1), green);
            }
            // Big swept ears.
            for sx in [1.0f32, -1.0] {
                b.tube(
                    &[
                        (add(head, [sx * 0.045, 0.885 - 0.875, -0.0]), 0.012, 0.016),
                        (add(head, [sx * 0.110, 0.070, -0.070]), 0.002, 0.003),
                    ],
                    4,
                    z,
                    hb,
                    flesh,
                );
            }
        }
    }

    reshape_form(&mut b.out, look.form);

    let total = b.out.len() as u32;
    WarriorMesh {
        verts: b.out,
        sheathed: (0, total),
        drawn: (0, total),
    }
}


/// Proportions per form, applied per joint around that joint's pivot so the
/// shared skeleton and its clips keep working. Scales are in body space
/// (x right, y up, z forward); stored vertices are [-z, y, -x].
fn reshape_form(verts: &mut [WarriorVertex], form: Form) {
    if form == Form::Hulk {
        // Hulk keeps the base proportions and only gains bulk below.
    }
    let piv = pivots();
    for v in verts.iter_mut() {
        let j = (v.2 & 0xff) as usize;
        let p = piv[j.min(JOINTS - 1)];
        // body space
        let mut b = [-v.0[2], v.0[1], -v.0[0]];
        let pb = [-p[2], p[1], -p[0]];
        let mut d = sub(b, pb);
        match form {
            Form::Hulk => {
                match j {
                    1 => {
                        d[0] *= 1.62; // broad back / chest
                        d[2] *= 1.38;
                        d[1] *= 1.04;
                    }
                    0 => {
                        d[0] *= 1.45;
                        d[2] *= 1.26;
                    }
                    2 | 7 => {
                        d[0] *= 1.18;
                        d[2] *= 1.08;
                    }
                    3 => {
                        // heavy right arm: thick, but not longer, so the
                        // claws still clear the ground.
                        d[0] *= 1.75;
                        d[2] *= 1.75;
                        d[1] *= 1.08;
                    }
                    4 => {
                        d[0] *= 1.35;
                        d[2] *= 1.35;
                        d[1] *= 1.04;
                    }
                    5 | 6 => {
                        d[0] *= 1.55;
                        d[2] *= 1.45;
                    }
                    _ => {}
                }
                b = add(pb, d);
                // slight forward hunch of the upper body
                if matches!(j, 1 | 2 | 7) {
                    b[2] += 0.02;
                }
            }
            Form::Stretch => {
                match j {
                    3 | 4 => {
                        // elongate arms away from the shoulder, thinner
                        d[0] *= 0.82;
                        d[2] *= 0.82;
                        d[1] *= 1.22;
                        b = add(pb, d);
                        b[1] -= 0.05;
                    }
                    5 | 6 => {
                        d[0] *= 0.80;
                        d[2] *= 0.80;
                        d[1] *= 1.12;
                        b = add(pb, d);
                        b[1] += 0.055; // hips ride higher on long legs
                    }
                    2 | 7 => {
                        d[0] *= 0.86;
                        d = mul(d, 1.0);
                        d[2] *= 1.12;
                        b = add(pb, d);
                        // long neck: push the skull forward and up
                        b[2] += 0.075;
                        b[1] += 0.075;
                    }
                    1 => {
                        d[0] *= 0.84;
                        d[2] *= 0.86;
                        d[1] *= 1.12;
                        b = add(pb, d);
                        b[1] += 0.055;
                    }
                    0 => {
                        d[0] *= 0.86;
                        b = add(pb, d);
                        b[1] += 0.055;
                    }
                    _ => {
                        b = add(pb, d);
                    }
                }
            }
            Form::Skitter => {
                // Whole body smaller and lower, head thrust forward.
                let k = 0.72;
                d = mul(d, k);
                match j {
                    3 | 4 => {
                        // long forearms reaching forward along the ground
                        d[0] *= 1.15;
                        d[2] *= 1.15;
                        d[1] *= 1.45;
                        b = add(pb, d);
                    }
                    _ => {
                        b = add(pb, d);
                    }
                }
                // compress height toward the ground and hunch forward
                b[1] *= 0.66;
                if matches!(j, 2 | 7) {
                    b[2] += 0.05;
                    b[1] -= 0.03;
                }
                if j == 1 {
                    b[2] += 0.03;
                }
            }
        }
        v.0 = [-b[2], b[1], -b[0]];
    }
    if form == Form::Skitter {
        // Drop the small body so its feet meet the ground again.
        let min_y = verts.iter().map(|v| v.0[1]).fold(f32::MAX, f32::min);
        for v in verts.iter_mut() {
            v.0[1] -= min_y;
        }
    }
}

fn pivots() -> [V3; JOINTS] {
    let m = |v: V3| [-v[2], v[1], -v[0]];
    [
        m([0.0, 0.44, -0.04]),
        m([0.0, 0.54, 0.00]),
        m([0.0, 0.80, 0.10]),
        m([0.132, 0.77, 0.065]),
        m([-0.132, 0.77, 0.065]),
        m([0.075, 0.45, -0.04]),
        m([-0.075, 0.45, -0.04]),
        m([0.0, 0.835, 0.183]), // jaw hinge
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

/// 8-joint animation palette for the procedural Yoma, driven by FightClip.
pub fn yoma_palette(p: &PoseInput) -> [[f32; 12]; JOINTS] {
    let at = |q: &PoseInput| pose_fighter(&PoseInput { x: 0.0, z: 0.0, facing: 0, cam_yaw: 0, ..*q });
    let posed = at(p);
    let rest = at(&PoseInput { time: 0.0, hurt: false, clip: FightClip::Idle, clip_u: 0.0, ..*p });
    let s = p.size.max(1e-3);
    let piv = pivots();
    let d = |i: usize| [-(posed[i].x - rest[i].x) / s, (posed[i].y - rest[i].y) / s, -(posed[i].z - rest[i].z) / s];
    let dyaw = |i: usize| posed[i].yaw - rest[i].yaw;
    let dlean = |i: usize| posed[i].lean - rest[i].lean;

    let mut out = [[0.0; 12]; JOINTS];
    out[0] = joint(piv[0], d(0), dyaw(0), 0.0);
    out[1] = joint(piv[1], d(1), dyaw(1) * 0.55, dlean(1) * 0.55);
    out[2] = joint(piv[2], d(2), dyaw(2) * 0.8, dlean(2) * 0.5);
    // Tether shoulder sockets to torso so gangly arms stay attached during lunges.
    let tether = |i: usize| {
        let a = d(1);
        let b = d(i);
        [a[0] + (b[0] - a[0]) * 0.25, a[1] + (b[1] - a[1]) * 0.30, a[2] + (b[2] - a[2]) * 0.25]
    };
    // Right rake arm: big predatory overhead swing
    out[3] = joint(piv[3], tether(3), dyaw(3) * 0.65, dlean(3) * 1.45);
    // Left claw arm: counter-rakes on swings
    out[4] = joint(piv[4], tether(4), dyaw(4) * 0.55, dlean(4) * 1.05);
    out[5] = joint(piv[5], d(5), 0.0, dlean(5) * 0.45);
    out[6] = joint(piv[6], d(6), 0.0, dlean(6) * 0.45);
    // Elongated lower jaw: follows the head and snaps wider open during attacks / hurt.
    let jaw_open = match p.clip {
        FightClip::Slash | FightClip::Flash => 0.28 + 0.20 * (p.clip_u * std::f32::consts::PI).sin(),
        FightClip::Hurt => 0.32,
        _ => 0.06 * (p.time * 2.4).sin().abs(),
    };
    out[7] = joint(piv[7], d(2), dyaw(2) * 0.8, dlean(2) * 0.5 + jaw_open);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Side;

    #[test]
    fn yoma_mesh_fits_unit_envelope_and_has_distinct_colors() {
        for id in ["yoma", "yoma_stretch", "yoma_skitter"] {
            let mesh = build(&look_for_mesh(id));
            assert!(mesh.verts.len() > 1000, "{id} too sparse: {}", mesh.verts.len());
            assert!(mesh.verts.len() < 8000, "{id} too heavy: {}", mesh.verts.len());
            let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
            let mut cols = std::collections::HashSet::new();
            for &(pos, _, _, _, col) in &mesh.verts {
                min_y = min_y.min(pos[1]);
                max_y = max_y.max(pos[1]);
                cols.insert(col);
            }
            assert!(min_y >= -0.05 && min_y <= 0.05, "{id} feet at {min_y}");
            // The skitter is deliberately small and low.
            let (lo, hi) = if id == "yoma_skitter" { (0.40, 0.75) } else { (0.85, 1.10) };
            assert!(max_y >= lo && max_y <= hi, "{id} crown at {max_y}");
            println!("{id}: {} verts, crown {max_y:.3}", mesh.verts.len());
            assert!(cols.len() >= 6, "{id} needs distinct flesh/sinew/claw/eye/fang/hair colors");
        }
    }

    #[test]
    fn yoma_jaw_opens_wider_on_slash_than_idle() {
        let base = PoseInput {
            x: 0.0,
            z: 0.0,
            size: 1.0,
            facing: 0,
            cam_yaw: 0,
            time: 0.0,
            color: [1.0; 3],
            side: Side::Enemy,
            acting: true,
            hurt: false,
            trans: 0,
            clip: FightClip::Idle,
            clip_u: 0.0,
        };
        let idle = yoma_palette(&base);
        let slash = yoma_palette(&PoseInput { clip: FightClip::Slash, clip_u: 0.4, ..base });
        // Jaw joint (7) rotation differs during slash.
        let diff: f32 = (0..12).map(|i| (idle[7][i] - slash[7][i]).abs()).sum();
        assert!(diff > 0.1, "jaw should open during slash, diff={diff}");
    }
}
