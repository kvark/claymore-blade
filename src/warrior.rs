//! Procedural Claymore warrior: a tall, slim armored woman built in code
//! (no downloaded model) from lofted tubes, ellipsoids and open shells, with
//! per-vertex albedo (the "texture": white bodysuit, silver-steel armor,
//! dark slate cape, pale hair) and an 8-joint skin for hunt.wgsl.
//!
//! Joints: 0 hip, 1 torso, 2 head, 3 sword arm, 4 off arm, 5/6 legs,
//! 7 cape hem (lags and billows behind the body).
//!
//! The buffer is laid out [back sword | body | hand sword], so one draw
//! covers either the sheathed idle (sword on the back) or the drawn blade.

use crate::clip::FightClip;
use crate::skel::{pose_fighter, PoseInput, JOINTS};

/// pos, normal, joints, weights, packed albedo (rgb + metal in alpha).
pub type WarriorVertex = ([f32; 3], [f32; 3], u32, u32, u32);

/// Left and right eye centers in model space, read from Clare's emissive eye vertices.
pub const EYE_WIDTH: f32 = 0.014;
pub const EYE_HEIGHT: f32 = h::HEAD + 0.004;
pub const EYE_FORWARD: f32 = -0.045;
pub const HEAD_CROWN: [f32; 3] = [0.008, h::HEAD + 0.064, 0.0];

pub fn clare_eye_centers() -> [[f32; 3]; 2] {
    static EYES: std::sync::OnceLock<[[f32; 3]; 2]> = std::sync::OnceLock::new();
    *EYES.get_or_init(|| {
        let mesh = build(&CLARE);
        let mut sum = [[0.0f32; 3]; 2];
        let mut count = [0usize; 2];
        for &(pos, _, joints, _, color) in &mesh.verts {
            let rgb = [0, 8, 16].map(|shift| ((color >> shift) & 0xFF) as f32 / 255.0);
            let tag = (color >> 24) as f32 / 255.0;
            if tag > EMISSIVE_THRESHOLD
                && joints & 0xFF == 2
                && rgb[0] > 0.80
                && rgb[1] > 0.84
                && rgb[2] > 0.90
            {
                let i = usize::from(pos[2] > 0.0);
                for k in 0..3 {
                    sum[i][k] += pos[k];
                }
                count[i] += 1;
            }
        }
        [0, 1].map(|i| {
            if count[i] > 0 {
                sum[i].map(|v| v / count[i] as f32)
            } else {
                [EYE_FORWARD, EYE_HEIGHT, if i == 0 { -0.016 } else { 0.016 }]
            }
        })
    })
}

/// Material tags in the alpha byte of a warrior vertex color.
/// The shader loader injects these same values into hunt.wgsl.
pub const MATTE_TAG: f32 = 0.0;
/// Adult Claymore hair: lit, but kept pale in the night scene.
pub const HAIR_TAG: f32 = 0.5;
/// Armor, trim, blades and eyes: unlit on warriors.
pub const EMISSIVE_TAG: f32 = 1.0;
/// Above this value the shader treats a warrior vertex as emissive.
pub const EMISSIVE_THRESHOLD: f32 = 0.97;

/// WGSL declarations generated from the warrior material constants.
pub fn material_tags_wgsl() -> String {
    let tags = [
        ("MATTE_TAG", MATTE_TAG),
        ("HAIR_TAG", HAIR_TAG),
        ("EMISSIVE_TAG", EMISSIVE_TAG),
        ("EMISSIVE_THRESHOLD", EMISSIVE_THRESHOLD),
    ];
    let mut out = String::new();
    for (name, value) in tags {
        out.push_str(&format!("const {name}: f32 = {value:?};\n"));
    }
    out
}

/// Packed white albedo, not metal: every non-warrior mesh uses this.
pub const PLAIN: u32 = 0x00FF_FFFF;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hair {
    /// Clare's chin-length bob.
    Bob,
    /// Shoulder-length (Miria).
    Long,
    /// Cropped (Helen, Raki).
    Short,
    /// Tied tail down the back (Deneve).
    Tail,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub hair: Hair,
    pub hair_rgb: [f32; 3],
    pub suit: [f32; 3],
    pub armor: [f32; 3],
    pub cape_out: [f32; 3],
    pub cape_in: [f32; 3],
    /// Pauldron radius scale (0 = none).
    pub pauldron: f32,
    /// Greatsword blade length in body heights.
    pub blade: f32,
    /// Raki: a boy in travel clothes, no Claymore plate.
    pub kid: bool,
}

pub const CLARE: Look = Look {
    hair: Hair::Bob,
    hair_rgb: [1.00, 0.98, 0.88],
    suit: [0.90, 0.90, 0.94],
    armor: [0.40, 0.43, 0.49],
    cape_out: [0.15, 0.16, 0.23],
    cape_in: [0.08, 0.09, 0.14],
    pauldron: 1.0,
    blade: 0.72,
    kid: false,
};

/// Party looks share the Claymore base; hair, cape and plate vary.
pub fn look_for(template_id: &str) -> Look {
    match template_id {
        "clare" => CLARE,
        "miria" => Look {
            hair: Hair::Long,
            hair_rgb: [0.86, 0.87, 0.92],
            cape_out: [0.12, 0.16, 0.23],
            cape_in: [0.07, 0.09, 0.14],
            ..CLARE
        },
        "helen" => Look {
            hair: Hair::Short,
            hair_rgb: [0.90, 0.82, 0.64],
            cape_out: [0.20, 0.14, 0.15],
            cape_in: [0.11, 0.08, 0.09],
            pauldron: 1.12,
            ..CLARE
        },
        "deneve" => Look {
            hair: Hair::Tail,
            hair_rgb: [0.92, 0.92, 0.95],
            armor: [0.36, 0.39, 0.45],
            cape_out: [0.14, 0.15, 0.18],
            cape_in: [0.08, 0.08, 0.10],
            blade: 0.76,
            ..CLARE
        },
        "raki" => Look {
            hair: Hair::Short,
            hair_rgb: [0.20, 0.13, 0.08],
            suit: [0.46, 0.34, 0.22],
            armor: [0.24, 0.17, 0.11],
            cape_out: [0.36, 0.22, 0.11],
            cape_in: [0.52, 0.38, 0.24],
            pauldron: 0.0,
            blade: 0.36,
            kid: true,
        },
        _ => Look {
            cape_out: [0.10, 0.10, 0.13],
            cape_in: [0.44, 0.44, 0.50],
            hair_rgb: [0.90, 0.88, 0.80],
            ..CLARE
        },
    }
}

pub struct WarriorMesh {
    pub verts: Vec<WarriorVertex>,
    /// Vertex ranges (first, count) of the sheathed and drawn variants.
    pub sheathed: (u32, u32),
    pub drawn: (u32, u32),
}

/// Blade in hand while she acts or plays a fight clip (not idle/hurt).
pub fn blade_drawn(acting: bool, clip: FightClip) -> bool {
    acting || !matches!(clip, FightClip::Idle | FightClip::Ready | FightClip::Hurt)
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
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-6);
    mul(a, 1.0 / l)
}

/// Skin binding: up to two joints with the weight of the second.
#[derive(Clone, Copy)]
struct Bind(u32, u32, f32);
const fn rigid(j: u32) -> Bind {
    Bind(j, j, 0.0)
}

/// Builder in body space: x = right, y = up, z = forward.
struct Builder {
    out: Vec<WarriorVertex>,
}

impl Builder {
    fn vert(&mut self, p: V3, n: V3, bind: Bind, col: u32) {
        // Body space -> model space: the hunt draw turns model -X to the
        // hex facing (see board::draw_units), so forward -> -X, right -> -Z.
        let m = |v: V3| [-v[2], v[1], -v[0]];
        let w1 = (bind.2.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        let joints = bind.0 | (bind.1 << 8);
        let weights = (255 - w1) | (w1 << 8);
        self.out.push((m(p), m(norm(n)), joints, weights, col));
    }

    fn tri(&mut self, p: [V3; 3], n: [V3; 3], b: [Bind; 3], col: u32) {
        // Wind so the face normal agrees with the vertex normals.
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

    /// Tube along a polyline of (center, radius across 'side', radius across
    /// the other axis), elliptical cross-section, capped at both ends.
    fn tube(&mut self, pts: &[(V3, f32, f32)], sides: usize, side: V3, bind: Bind, col: u32) {
        let n = pts.len();
        let mut rings: Vec<Vec<(V3, V3)>> = Vec::with_capacity(n);
        for i in 0..n {
            let a = pts[i.saturating_sub(1)].0;
            let b = pts[(i + 1).min(n - 1)].0;
            let t = norm(sub(b, a));
            let v = norm(cross(t, side));
            let u = norm(cross(v, t));
            let (c, ru, rv) = pts[i];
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
            for k in 0..sides {
                let k1 = (k + 1) % sides;
                self.tri([c, rings[ri][k].0, rings[ri][k1].0], [t, t, t], [bind; 3], col);
            }
        }
    }

    /// Ellipsoid (lat/long).
    fn blob(&mut self, c: V3, r: V3, bind: Bind, col: u32) {
        let (lat, lon) = (6usize, 10usize);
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

    /// Open shell around a vertical axis: horizontal elliptical arcs
    /// (center, rx, rz) from angle a0 to a1 (0 = +x, pi/2 = forward), with a
    /// thickness, outer/inner colors and a per-ring bind.
    #[allow(clippy::too_many_arguments)]
    fn shell(
        &mut self,
        rings: &[(V3, f32, f32, Bind)],
        a0: f32,
        a1: f32,
        segs: usize,
        thick: f32,
        out_col: u32,
        in_col: u32,
    ) {
        let pt = |ri: usize, k: usize, inner: bool| {
            let (c, rx, rz, _) = rings[ri];
            let th = a0 + (a1 - a0) * k as f32 / segs as f32;
            let (s, co) = th.sin_cos();
            let n = norm([co / rx, 0.0, s / rz]);
            let p = add(c, [co * rx, 0.0, s * rz]);
            if inner {
                (sub(p, mul(n, thick)), mul(n, -1.0))
            } else {
                (p, n)
            }
        };
        for ri in 0..rings.len() - 1 {
            let (b0, b1) = (rings[ri].3, rings[ri + 1].3);
            for k in 0..segs {
                for inner in [false, true] {
                    let (a, b, c, d) = (pt(ri, k, inner), pt(ri, k + 1, inner), pt(ri + 1, k + 1, inner), pt(ri + 1, k, inner));
                    let col = if inner { in_col } else { out_col };
                    self.quad([a.0, b.0, c.0, d.0], [a.1, b.1, c.1, d.1], [b0, b0, b1, b1], col);
                }
            }
            // Side edges.
            for k in [0, segs] {
                let (a, b) = (pt(ri, k, false), pt(ri + 1, k, false));
                let (c, d) = (pt(ri + 1, k, true), pt(ri, k, true));
                let th = a0 + (a1 - a0) * k as f32 / segs as f32;
                let en = if k == 0 { [th.sin(), 0.0, -th.cos()] } else { [-th.sin(), 0.0, th.cos()] };
                self.quad([a.0, b.0, c.0, d.0], [en; 4], [b0, b1, b1, b0], out_col);
            }
        }
        // Hem.
        let last = rings.len() - 1;
        let b = rings[last].3;
        for k in 0..segs {
            let (a, bb) = (pt(last, k, false), pt(last, k + 1, false));
            let (c, d) = (pt(last, k + 1, true), pt(last, k, true));
            self.quad([a.0, bb.0, c.0, d.0], [[0.0, -1.0, 0.0]; 4], [b; 4], in_col);
        }
    }

    /// Iconic Claymore greatsword from the pommel end 'hilt' along 'dir',
    /// flat across 'flat': heavy pommel, long two-handed grip, flared winged
    /// cross-guard with central emblem boss, and broad straight fuller blade.
    #[allow(clippy::too_many_arguments)]
    fn sword(&mut self, hilt: V3, dir: V3, flat: V3, blade: f32, bind: Bind, steel: u32, dark: u32) {
        self.sword_scaled(hilt, dir, flat, blade, bind, steel, dark, 1.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn sword_scaled(
        &mut self,
        hilt: V3,
        dir: V3,
        flat: V3,
        blade: f32,
        bind: Bind,
        steel: u32,
        dark: u32,
        hs: f32,
    ) {
        let d = norm(dir);
        let grip = 0.105 * hs;
        let guard = add(hilt, mul(d, grip));
        let tip = add(guard, mul(d, blade));
        let w = norm(cross(d, cross(flat, d)));
        let fuller = pack([0.36, 0.39, 0.46], EMISSIVE_TAG);
        // Heavy silver-trimmed pommel + two-handed leather grip.
        let pommel = 0.015 * if hs > 1.0 { 1.65 } else { 1.0 };
        self.blob(hilt, [pommel, pommel, pommel], bind, steel);
        self.tube(
            &[(hilt, 0.0085 * hs, 0.0085 * hs), (guard, 0.0095 * hs, 0.0095 * hs)],
            6,
            flat,
            bind,
            dark,
        );
        // Flared winged cross-guard curving slightly toward the blade + central boss.
        let wing = 0.068 * hs;
        let flare = mul(d, 0.014 * hs);
        self.tube(
            &[
                (add(sub(guard, mul(w, wing)), flare), 0.007 * hs, 0.007 * hs),
                (sub(guard, mul(w, wing * 0.45)), 0.012 * hs, 0.010 * hs),
                (guard, 0.014 * hs, 0.012 * hs),
                (add(guard, mul(w, wing * 0.45)), 0.012 * hs, 0.010 * hs),
                (add(add(guard, mul(w, wing)), flare), 0.007 * hs, 0.007 * hs),
            ],
            6,
            d,
            bind,
            dark,
        );
        self.blob(guard, [0.017 * hs, 0.017 * hs, 0.017 * hs], bind, steel);
        // Central fuller ridge along the spine of the greatsword.
        let f0 = add(guard, mul(d, 0.025));
        let f1 = add(guard, mul(d, blade * 0.72));
        self.tube(&[(f0, 0.009, 0.008), (f1, 0.006, 0.006)], 4, w, bind, fuller);
        // Broad straight double-edged Claymore blade (kept last so verts.last() is tip).
        let base = add(guard, mul(d, 0.012));
        let shoulder = add(guard, mul(d, blade * 0.87));
        self.tube(
            &[(base, 0.031, 0.007), (shoulder, 0.026, 0.0055), (tip, 0.002, 0.002)],
            4,
            w,
            bind,
            steel,
        );
    }
}

/// Body heights of the key landmarks (feet at 0, crown at ~1).
mod h {
    pub const HEAD: f32 = 0.935;
    pub const NECK: f32 = 0.86;
    pub const SHOULDER: f32 = 0.79;
    pub const CHEST: f32 = 0.73;
    pub const WAIST: f32 = 0.585;
    pub const HIP: f32 = 0.50;
    pub const KNEE: f32 = 0.27;
    pub const ANKLE: f32 = 0.04;
}

/// Shoulder offset (right) of the arm joints, in body heights.
pub const SHOULDER_X: f32 = 0.098;
/// Hip offset (right) of the leg joints.
pub const HIP_X: f32 = 0.038;

/// Build the warrior mesh for a look.
pub fn build(look: &Look) -> WarriorMesh {
    let mut b = Builder { out: Vec::new() };
    let wide = if look.kid { 1.0 / 0.92 } else { 1.0 }; // a boy's frame is stockier per height
    let suit = pack(look.suit, MATTE_TAG);
    let armor = pack(look.armor, EMISSIVE_TAG);
    let trim = if look.kid {
        pack([0.66, 0.68, 0.74], EMISSIVE_TAG)
    } else {
        pack([0.52, 0.55, 0.61], EMISSIVE_TAG)
    };
    let skin = pack([0.93, 0.85, 0.79], MATTE_TAG);
    // Adult Claymore hair stays pale in the night scene; Raki's hair is matte.
    let hair = pack(look.hair_rgb, if look.kid { MATTE_TAG } else { HAIR_TAG });
    let collar = pack([0.05, 0.05, 0.06], MATTE_TAG);
    let cape_o = pack(look.cape_out, MATTE_TAG);
    let cape_i = pack(look.cape_in, MATTE_TAG);
    let steel = pack([0.70, 0.72, 0.78], EMISSIVE_TAG);
    let leather = pack([0.10, 0.08, 0.07], MATTE_TAG);
    let x = [1.0, 0.0, 0.0];
    let z = [0.0, 0.0, 1.0];

    // --- Back sword (torso joint): diagonal across the back, cross hilt
    // rising over the right shoulder. Sits outside the cloak. ---
    let back_scale = 1.4;
    let back_hilt = [0.112, 1.025, -0.170];
    let back_dir = norm([-0.34, -0.94, 0.0]);
    // A warmer, lighter grip reads against the dark cloak.
    let back_grip = pack([0.30, 0.21, 0.13], EMISSIVE_TAG);
    b.sword_scaled(
        back_hilt,
        back_dir,
        x,
        look.blade,
        rigid(1),
        steel,
        back_grip,
        back_scale,
    );
    // Wider cross-guard so the hilt reads as a cross over the shoulder.
    {
        let d = back_dir;
        let guard = add(back_hilt, mul(d, 0.105 * back_scale));
        let w = norm(cross(d, cross(x, d)));
        let wing = 0.100 * back_scale;
        let end = 0.008 * back_scale;
        let mid = 0.012 * back_scale;
        b.tube(
            &[
                (sub(guard, mul(w, wing)), end, end),
                (guard, mid, mid),
                (add(guard, mul(w, wing)), end, end),
            ],
            5,
            d,
            rigid(1),
            steel,
        );
    }
    let back_count = b.out.len() as u32;

    // --- Legs (5 right, 6 left): long and slim, dark plated greaves + boots. ---
    for (j, sx) in [(5u32, 1.0f32), (6, -1.0)] {
        let lx = sx * HIP_X * wide;
        let bind = rigid(j);
        b.tube(
            &[
                ([lx, h::HIP + 0.01, 0.0], 0.040 * wide, 0.044 * wide),
                ([lx * 1.05, h::KNEE + 0.06, 0.004], 0.028 * wide, 0.030 * wide),
                ([lx * 1.08, h::KNEE, 0.006], 0.024 * wide, 0.026 * wide),
            ],
            8,
            z,
            bind,
            suit,
        );
        // Greave + boot from just over the knee to the ankle.
        b.tube(
            &[
                ([lx * 1.08, h::KNEE + 0.035, 0.008], 0.031 * wide, 0.034 * wide),
                ([lx * 1.1, h::KNEE - 0.07, 0.004], 0.027 * wide, 0.030 * wide),
                ([lx * 1.12, h::ANKLE + 0.02, 0.0], 0.022 * wide, 0.024 * wide),
            ],
            8,
            z,
            bind,
            armor,
        );
        // Knee cop + boot top cuff in silver trim.
        b.blob([lx * 1.08, h::KNEE + 0.01, 0.022], [0.022, 0.026, 0.016], bind, trim);
        b.tube(
            &[([lx * 1.08, h::KNEE + 0.032, 0.007], 0.033 * wide, 0.036 * wide), ([lx * 1.08, h::KNEE + 0.044, 0.007], 0.034 * wide, 0.037 * wide)],
            8,
            z,
            bind,
            trim,
        );
        // Foot.
        b.blob([lx * 1.12, 0.022, 0.028], [0.022 * wide, 0.022, 0.048], bind, armor);
    }

    // --- Hips + plated skirt (hip joint). ---
    b.tube(
        &[([0.0, h::HIP - 0.035, 0.0], 0.054 * wide, 0.042 * wide), ([0.0, h::WAIST, 0.0], 0.042 * wide, 0.034 * wide)],
        10,
        z,
        rigid(0),
        suit,
    );
    let tau = std::f32::consts::TAU;
    if !look.kid {
        // Segmented Claymore fauld / tasset plates flaring from the silver belt.
        let plates = 8usize;
        let gap = 0.09;
        let step = tau / plates as f32;
        for i in 0..plates {
            let a0 = i as f32 * step + gap;
            let a1 = (i + 1) as f32 * step - gap;
            b.shell(
                &[
                    ([0.0, h::WAIST + 0.004, 0.0], 0.060, 0.047, rigid(0)),
                    ([0.0, h::HIP - 0.042, -0.004], 0.084, 0.066, rigid(0)),
                ],
                a0,
                a1,
                2,
                0.006,
                armor,
                armor,
            );
            // Silver trim hem at the bottom of each tasset plate.
            b.shell(
                &[
                    ([0.0, h::HIP - 0.034, -0.003], 0.081, 0.064, rigid(0)),
                    ([0.0, h::HIP - 0.046, -0.005], 0.085, 0.067, rigid(0)),
                ],
                a0,
                a1,
                2,
                0.005,
                trim,
                trim,
            );
        }
        b.tube(&[([0.0, h::WAIST, 0.0], 0.059, 0.047), ([0.0, h::WAIST + 0.018, 0.0], 0.057, 0.045)], 12, z, rigid(0), trim);
    } else {
        // Raki: a belted tunic skirt.
        b.shell(
            &[
                ([0.0, h::WAIST + 0.01, 0.0], 0.06 * wide, 0.048 * wide, rigid(0)),
                ([0.0, h::HIP - 0.06, 0.0], 0.078 * wide, 0.064 * wide, rigid(0)),
            ],
            0.0,
            tau,
            12,
            0.006,
            suit,
            suit,
        );
    }

    // --- Torso (joint 1): narrow waist, chest, shoulders; white bodysuit. ---
    b.tube(
        &[
            ([0.0, h::WAIST - 0.01, 0.0], 0.040 * wide, 0.032 * wide),
            ([0.0, h::CHEST - 0.05, 0.004], 0.048 * wide, 0.036 * wide),
            ([0.0, h::CHEST, 0.010], 0.060 * wide, 0.044 * wide),
            ([0.0, h::SHOULDER + 0.01, 0.0], 0.074 * wide, 0.038 * wide),
            ([0.0, h::NECK - 0.015, 0.0], 0.028, 0.026),
        ],
        12,
        z,
        rigid(1),
        suit,
    );
    if !look.kid {
        // Sculpted Claymore gorget & upper breastplate with silver emblem bar.
        b.shell(
            &[
                ([0.0, h::SHOULDER + 0.012, 0.004], 0.080, 0.048, rigid(1)),
                ([0.0, h::CHEST + 0.005, 0.013], 0.072, 0.054, rigid(1)),
            ],
            0.20,
            std::f32::consts::PI - 0.20,
            10,
            0.006,
            armor,
            armor,
        );
        // Silver gorget rim and vertical Claymore symbol on the chest.
        b.tube(
            &[([0.0, h::SHOULDER + 0.018, 0.006], 0.044, 0.036), ([0.0, h::NECK - 0.012, 0.004], 0.033, 0.031)],
            10,
            z,
            rigid(1),
            trim,
        );
        b.tube(
            &[([0.0, h::CHEST + 0.005, 0.066], 0.005, 0.005), ([0.0, h::SHOULDER + 0.010, 0.052], 0.005, 0.005)],
            4,
            x,
            rigid(1),
            trim,
        );
        b.tube(
            &[([-0.016, h::CHEST + 0.034, 0.061], 0.004, 0.004), ([0.016, h::CHEST + 0.034, 0.061], 0.004, 0.004)],
            4,
            z,
            rigid(1),
            trim,
        );
    }
    // Black high collar.
    b.tube(&[([0.0, h::NECK - 0.02, 0.0], 0.028, 0.027), ([0.0, h::NECK + 0.03, 0.002], 0.026, 0.025)], 8, z, rigid(1), collar);

    // --- Claymore cloak (torso at shoulders, hem billows on joint 7).
    // The upper cloak stays joined; below the hips it splits into two panels
    // so the legs and boots show through the back slit. ---
    let cape_len = if look.kid { 0.42 } else { 0.74 };
    let ring_at = |t: f32| {
        let y = h::SHOULDER + 0.018 - t * cape_len;
        let rx = (0.090 + 0.028 * t) * wide;
        let rz = 0.046 + 0.028 * t;
        let cz = -0.012 - 0.036 * t;
        ([0.0, y, cz], rx, rz, Bind(1, 7, t.powf(1.25)))
    };
    let pi = std::f32::consts::PI;
    if look.kid {
        let rings: Vec<_> = (0..=4).map(|i| ring_at(i as f32 / 4.0)).collect();
        b.shell(&rings, pi + 0.08, tau - 0.08, 12, 0.006, cape_o, cape_i);
    } else {
        let upper: Vec<_> = (0..=3).map(|i| ring_at(i as f32 / 3.0 * 0.40)).collect();
        b.shell(&upper, pi + 0.10, tau - 0.10, 12, 0.006, cape_o, cape_i);
        let lower: Vec<_> = (0..=4).map(|i| ring_at(0.40 + i as f32 / 4.0 * 0.60)).collect();
        // Gap sits toward the camera-facing back so the legs and boots read
        // through the slit at the default board view.
        let slit = 0.62;
        let gap = pi + pi * 0.5 + 0.72;
        b.shell(&lower, pi + 0.02, gap - slit, 5, 0.006, cape_o, cape_i);
        b.shell(&lower, gap + slit, tau - 0.02, 5, 0.006, cape_o, cape_i);
    }

    // --- Arms (3 sword arm right, 4 off arm left). ---
    for (j, sx) in [(3u32, 1.0f32), (4, -1.0)] {
        let bind = rigid(j);
        let sh = [sx * SHOULDER_X * wide, h::SHOULDER - 0.01, 0.0];
        let el = [sx * (SHOULDER_X + 0.018) * wide, h::SHOULDER - 0.14, -0.01];
        let wr = if j == 3 {
            [sx * (SHOULDER_X + 0.02) * wide, h::SHOULDER - 0.255, 0.04]
        } else {
            [sx * (SHOULDER_X + 0.026) * wide, h::SHOULDER - 0.265, 0.005]
        };
        b.tube(&[(sh, 0.026, 0.026), (el, 0.020, 0.020)], 7, z, bind, suit);
        // Gauntlet from elbow to wrist with silver vambrace cuff, and the fist.
        b.tube(&[(el, 0.022, 0.022), (wr, 0.019, 0.019)], 7, z, bind, armor);
        if !look.kid {
            b.tube(&[(el, 0.025, 0.025), (add(el, [0.0, -0.016, 0.006]), 0.024, 0.024)], 7, z, bind, trim);
        }
        b.blob(add(wr, [0.0, -0.018, 0.004]), [0.016, 0.02, 0.016], bind, armor);
        if look.pauldron > 0.0 {
            // Distinct shoulder plates: a cap that stands off the torso, a
            // lower lame, and a silver lip so the pauldrons read at board zoom.
            let p = look.pauldron;
            let c = [sx * (SHOULDER_X + 0.016), h::SHOULDER + 0.030, -0.002];
            b.blob(c, [0.054 * p, 0.026 * p, 0.060 * p], bind, armor);
            b.blob(add(c, [sx * 0.006, -0.024 * p, 0.006]), [0.050 * p, 0.016 * p, 0.054 * p], bind, armor);
            b.blob(add(c, [sx * 0.008, -0.040 * p, 0.006]), [0.046 * p, 0.008 * p, 0.048 * p], bind, trim);
            // Dark underside so the plate separates from the cloak.
            b.blob(add(c, [sx * 0.002, -0.012 * p, -0.012]), [0.044 * p, 0.010 * p, 0.046 * p], bind, collar);
        }
    }

    // --- Head (joint 2): pale skin, silver eyes, hair cap + style. ---
    let hb = rigid(2);
    b.blob([0.0, h::HEAD - 0.005, 0.006], [0.040, 0.054, 0.046], hb, skin);
    // Silver eyes: two tiny cold-white dots, visible only up close.
    for sx in [1.0f32, -1.0] {
        b.blob([sx * 0.016, h::HEAD + 0.004, 0.045], [0.007, 0.004, 0.004], hb, pack([0.86, 0.90, 0.98], EMISSIVE_TAG));
    }
    // Cap over crown and back of the head, and the fringe.
    b.blob([0.0, h::HEAD + 0.012, -0.008], [0.050, 0.052, 0.054], hb, hair);
    b.blob([0.0, h::HEAD + 0.026, 0.030], [0.044, 0.016, 0.024], hb, hair);
    // Short pale bob: side locks and a fringe, kept under the crown.
    if !look.kid {
        for sx in [1.0f32, -1.0] {
            b.blob([sx * 0.042, h::HEAD - 0.006, -0.002], [0.014, 0.042, 0.032], hb, hair);
        }
        b.blob([0.0, h::HEAD + 0.018, 0.040], [0.036, 0.014, 0.012], hb, hair);
    }
    let open = 1.15; // half-angle of the open face
    let front = std::f32::consts::FRAC_PI_2;
    let (len, flare) = match look.hair {
        Hair::Bob => (0.075, 0.012),
        Hair::Long => (0.15, 0.022),
        Hair::Short => (0.035, 0.004),
        Hair::Tail => (0.04, 0.006),
    };
    let mut hr = Vec::new();
    for i in 0..=3 {
        let t = i as f32 / 3.0;
        let follow = if look.hair == Hair::Long { t * 0.6 } else { 0.0 };
        hr.push(([0.0, h::HEAD + 0.02 - t * len, -0.006 - t * 0.01], 0.049 + flare * t, 0.052 + flare * t, Bind(2, 1, follow)));
    }
    b.shell(&hr, front + open, front + tau - open, 10, 0.006, hair, hair);
    if look.hair == Hair::Tail {
        b.tube(
            &[
                ([0.0, h::HEAD + 0.01, -0.05], 0.018, 0.016),
                ([0.0, h::HEAD - 0.08, -0.065], 0.016, 0.014),
                ([0.0, h::HEAD - 0.20, -0.075], 0.006, 0.006),
            ],
            6,
            x,
            Bind(2, 1, 0.5),
            hair,
        );
    }
    let body_end = b.out.len() as u32;

    // --- Sword in hand (sword arm): tip low and forward, the settei carry. ---
    let hand = [SHOULDER_X + 0.02, h::SHOULDER - 0.275, 0.045];
    let dir = norm([0.06, -0.92, 0.38]);
    b.sword(sub(hand, mul(dir, 0.03)), dir, x, look.blade, rigid(3), steel, leather);
    let total = b.out.len() as u32;
    WarriorMesh {
        verts: b.out,
        sheathed: (0, body_end),
        drawn: (back_count, total - back_count),
    }
}

/// Model-space pivots per joint (see Builder::vert for the axis swap).
fn pivots() -> [V3; JOINTS] {
    let m = |v: V3| [-v[2], v[1], -v[0]];
    [
        m([0.0, h::HIP, 0.0]),
        m([0.0, h::WAIST, 0.0]),
        m([0.0, h::NECK, 0.0]),
        m([SHOULDER_X, h::SHOULDER, 0.0]),
        m([-SHOULDER_X, h::SHOULDER, 0.0]),
        m([HIP_X, h::HIP, 0.0]),
        m([-HIP_X, h::HIP, 0.0]),
        m([0.0, h::SHOULDER, -0.02]),
    ]
}

/// p' = Ry(yaw) * Rz(roll) * (p - pivot) + pivot + d, rows of a 3x4.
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

/// Joint palette for the warrior, driven by the same fight clips as the
/// procedural skeleton. Deltas are taken in a facing-0 pose frame (x =
/// forward, z = right) and mapped to model space (forward -X, right -Z), so
/// swings go toward the target whatever the hex facing or camera yaw.
pub fn warrior_palette(p: &PoseInput) -> [[f32; 12]; JOINTS] {
    let at = |q: &PoseInput| pose_fighter(&PoseInput { x: 0.0, z: 0.0, facing: 0, cam_yaw: 0, ..*q });
    let posed = at(p);
    // Rest keeps 'acting' so the actor's raised-arm offset does not swing the
    // long blade up; a small lift (below) reads as the drawn guard instead.
    let rest = at(&PoseInput { time: 0.0, hurt: false, clip: FightClip::Idle, clip_u: 0.0, ..*p });
    let s = p.size.max(1e-3);
    let piv = pivots();
    let d = |i: usize| [-(posed[i].x - rest[i].x) / s, (posed[i].y - rest[i].y) / s, -(posed[i].z - rest[i].z) / s];
    let dyaw = |i: usize| posed[i].yaw - rest[i].yaw;
    let dlean = |i: usize| posed[i].lean - rest[i].lean;
    let mut out = [[0.0; 12]; JOINTS];
    out[0] = joint(piv[0], d(0), dyaw(0), 0.0);
    // Torso: half the yaw whip (arms pivot apart), lean as a pitch.
    out[1] = joint(piv[1], d(1), dyaw(1) * 0.5, dlean(1) * 0.5);
    out[2] = joint(piv[2], d(2), dyaw(2), dlean(2) * 0.4);
    // Sword & off arms: tether shoulder translation to torso so the pauldron
    // stays connected through deep windups; rotation drives the big greatsword arc.
    let tether = |i: usize| {
        let a = d(1);
        let b = d(i);
        [a[0] + (b[0] - a[0]) * 0.22, a[1] + (b[1] - a[1]) * 0.30, a[2] + (b[2] - a[2]) * 0.22]
    };
    let raise = if p.acting { 0.18 } else { 0.0 };
    out[3] = joint(piv[3], tether(3), dyaw(3) * 0.65, dlean(3) * 1.55 - raise);
    out[4] = joint(piv[4], tether(4), dyaw(4) * 0.5, dlean(4) * 0.8);
    out[5] = joint(piv[5], d(5), 0.0, dlean(5) * 0.5);
    out[6] = joint(piv[6], d(6), 0.0, dlean(6) * 0.5);
    // Cape hem: follows the torso, lags behind motion and billows.
    let body = d(1);
    let speed = (body[0] * body[0] + body[2] * body[2]).sqrt();
    let t = p.time;
    let hem = [
        body[0] * 0.45 + 0.010 * (t * 1.7).sin() + speed * 0.6,
        body[1] + speed * 0.25,
        body[2] * 0.45 + 0.012 * (t * 1.3).cos(),
    ];
    out[7] = joint(piv[7], hem, dyaw(1) * 0.3, 0.0);
    if p.side == crate::combat::Side::Player {
        apply_anticipation(&mut out, p, &piv);
    }
    out
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Anticipation weight: rises, holds, then releases into the strike.
fn antic_weight(u: f32, rise: f32, hold: f32, release: f32) -> f32 {
    if u <= 0.0 {
        return 0.0;
    }
    if u < rise {
        return ease(u / rise);
    }
    if u < hold {
        return 1.0;
    }
    if u < release {
        return 1.0 - ease((u - hold) / (release - hold).max(1e-4));
    }
    0.0
}

fn mul_joint(a: &[f32; 12], b: &[f32; 12]) -> [f32; 12] {
    let mut o = [0.0; 12];
    for r in 0..3 {
        for c in 0..3 {
            o[r * 4 + c] = a[r * 4] * b[c] + a[r * 4 + 1] * b[4 + c] + a[r * 4 + 2] * b[8 + c];
        }
        o[r * 4 + 3] = a[r * 4] * b[3] + a[r * 4 + 1] * b[7] + a[r * 4 + 2] * b[11] + a[r * 4 + 3];
    }
    o
}

/// Extra anticipation on the shared fight-clip pose, player warriors only.
/// Model space: forward is -X, right is -Z, up is +Y.
fn apply_anticipation(out: &mut [[f32; 12]; JOINTS], p: &PoseInput, piv: &[V3; JOINTS]) {
    let u = p.clip_u.clamp(0.0, 1.0);
    match p.clip {
        FightClip::Slash => {
            // Big two-handed wind-up: claymore high behind the shoulder, weight back.
            let c = crate::skel::SLASH_CONTACT_U;
            let w = antic_weight(u, c * 0.65, c, c + 0.16);
            if w <= 0.001 {
                return;
            }
            // Weight back, torso leaning away from the target.
            let back = joint(piv[0], [w * 0.13, -w * 0.03, 0.0], 0.0, 0.0);
            for i in 0..JOINTS {
                out[i] = mul_joint(&back, &out[i]);
            }
            // Keep the claymore high, but tip it back behind the shoulder and
            // bring the off hand up onto the hilt.
            let arm = joint(
                piv[3],
                [w * 0.06, w * 0.08, -w * 0.03],
                -w * 0.55,
                -w * 0.35,
            );
            out[3] = mul_joint(&arm, &out[3]);
            let off = joint(piv[4], [w * 0.05, w * 0.16, w * 0.02], w * 0.15, -w * 1.35);
            out[4] = mul_joint(&off, &out[4]);
            let torso = joint(piv[1], [w * 0.04, 0.0, 0.0], -w * 0.35, -w * 0.42);
            out[1] = mul_joint(&torso, &out[1]);
            out[2] = mul_joint(
                &joint(piv[2], [w * 0.02, 0.0, 0.0], -w * 0.2, -w * 0.16),
                &out[2],
            );
        }
        FightClip::Flash => {
            // Low crouch, blade drawn back at the hip, then release into the strike.
            let w = antic_weight(u, 0.06, 0.20, 0.40);
            if w <= 0.001 {
                return;
            }
            let drop = joint(piv[0], [w * 0.02, -w * 0.10, 0.0], 0.0, 0.0);
            for i in 0..JOINTS {
                out[i] = mul_joint(&drop, &out[i]);
            }
            out[1] = mul_joint(
                &joint(piv[1], [w * 0.015, -w * 0.02, 0.0], -w * 0.55, w * 0.28),
                &out[1],
            );
            out[2] = mul_joint(
                &joint(piv[2], [0.0, -w * 0.015, 0.0], -w * 0.25, w * 0.12),
                &out[2],
            );
            out[3] = mul_joint(
                &joint(piv[3], [w * 0.06, -w * 0.08, -w * 0.05], -w * 0.9, w * 0.55),
                &out[3],
            );
            out[4] = mul_joint(
                &joint(piv[4], [w * 0.01, -w * 0.03, w * 0.02], w * 0.35, w * 0.25),
                &out[4],
            );
            out[5] = mul_joint(
                &joint(piv[5], [-w * 0.03, -w * 0.02, -w * 0.025], 0.0, w * 0.15),
                &out[5],
            );
            out[6] = mul_joint(
                &joint(piv[6], [w * 0.035, -w * 0.02, w * 0.025], 0.0, -w * 0.12),
                &out[6],
            );
        }
        FightClip::Guard => {
            // Blade vertical across the body, feet planted, a small brace.
            let w = if u < 0.16 {
                ease(u / 0.16)
            } else if u < 0.78 {
                1.0
            } else {
                1.0 - ease((u - 0.78) / 0.22)
            };
            if w <= 0.001 {
                return;
            }
            let brace = if u < 0.22 {
                ease(u / 0.22)
            } else {
                1.0 - 0.35 * ease(((u - 0.22) / 0.25).min(1.0))
            };
            let sink = joint(piv[0], [0.0, -w * 0.018 * brace, 0.0], 0.0, 0.0);
            for i in 0..JOINTS {
                out[i] = mul_joint(&sink, &out[i]);
            }
            // Lower the vertical blade so it stands in front of the chest, across the body.
            out[3] = mul_joint(
                &joint(
                    piv[3],
                    [-w * 0.22, -w * 0.38, w * 0.02],
                    -w * 0.05,
                    -w * 1.25,
                ),
                &out[3],
            );
            out[4] = mul_joint(
                &joint(
                    piv[4],
                    [-w * 0.10, -w * 0.06, -w * 0.02],
                    w * 0.20,
                    -w * 0.45,
                ),
                &out[4],
            );
            out[1] = mul_joint(
                &joint(piv[1], [0.0, 0.0, 0.0], w * 0.08, -w * 0.04),
                &out[1],
            );
            out[5] = mul_joint(&joint(piv[5], [0.0, 0.0, -w * 0.012], 0.0, 0.0), &out[5]);
            out[6] = mul_joint(&joint(piv[6], [0.0, 0.0, w * 0.012], 0.0, 0.0), &out[6]);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Side;

    fn input(clip: FightClip, u: f32) -> PoseInput {
        PoseInput {
            x: 3.0,
            z: -2.0,
            size: 1.6,
            facing: 2,
            cam_yaw: 1,
            time: 0.0,
            color: [1.0; 3],
            side: Side::Player,
            acting: false,
            hurt: false,
            trans: 0,
            clip,
            clip_u: u,
        }
    }

    fn apply(m: &[f32; 12], p: V3) -> V3 {
        [
            m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
            m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
            m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
        ]
    }

    #[test]
    fn tall_slim_and_on_its_feet() {
        let m = build(&CLARE);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for v in &m.verts[..m.sheathed.1 as usize] {
            for i in 0..3 {
                lo[i] = lo[i].min(v.0[i]);
                hi[i] = hi[i].max(v.0[i]);
            }
        }
        assert!(lo[1] > -0.01 && lo[1] < 0.02, "feet on the ground: {lo:?}");
        assert!(hi[1] > 0.98 && hi[1] < 1.10, "about one unit tall: {hi:?}");
        // Slim: the larger sheathed cross-guard still stays well under half
        // the height, and the body keeps its narrower span.
        assert!(hi[2] - lo[2] < 0.39, "width {:?}", hi[2] - lo[2]);
        let start = m.sheathed.0.max(m.drawn.0) as usize;
        let body = &m.verts[start..m.sheathed.1 as usize];
        let body_lo = body.iter().map(|v| v.0[2]).fold(f32::MAX, f32::min);
        let body_hi = body.iter().map(|v| v.0[2]).fold(f32::MIN, f32::max);
        assert!(body_hi - body_lo < 0.36, "body width {:?}", body_hi - body_lo);
        assert_eq!(m.verts.len() % 3, 0);
        assert!(m.verts.len() < 16_000, "board-cheap: {}", m.verts.len());
    }

    #[test]
    fn sheathed_and_drawn_share_the_body() {
        let m = build(&CLARE);
        assert_eq!(m.sheathed.0, 0);
        let body_end = m.sheathed.1;
        assert!(m.drawn.0 > 0 && m.drawn.0 < body_end);
        assert_eq!((m.drawn.0 + m.drawn.1) as usize, m.verts.len());
        assert!(blade_drawn(true, FightClip::Idle));
        assert!(blade_drawn(false, FightClip::Slash));
        assert!(!blade_drawn(false, FightClip::Idle));
    }

    #[test]
    fn party_looks_vary_but_share_the_base() {
        let clare = look_for("clare");
        assert_eq!(clare, CLARE);
        assert_ne!(look_for("miria").hair, clare.hair);
        assert!(look_for("raki").kid && look_for("raki").pauldron == 0.0);
        assert!(build(&look_for("deneve")).verts.len() > build(&clare).verts.len() / 2);
    }

    #[test]
    fn idle_palette_is_identity() {
        let pal = warrior_palette(&input(FightClip::Idle, 0.0));
        for (i, m) in pal.iter().enumerate().take(7) {
            let p = [0.1, 0.5, -0.07];
            let q = apply(m, p);
            for k in 0..3 {
                assert!((q[k] - p[k]).abs() < 1e-4, "joint {i}: {q:?}");
            }
        }
    }

    #[test]
    fn slash_swings_the_blade_forward_and_up() {
        let m = build(&CLARE);
        let tip = m.verts.last().unwrap().0;
        let pal = warrior_palette(&input(FightClip::Slash, 0.2));
        let q = apply(&pal[3], tip);
        assert!(q[1] > tip[1] + 0.1, "tip rises: {tip:?} -> {q:?}");
    }

    #[test]
    fn anticipation_is_distinct_smooth_and_deterministic() {
        let m = build(&CLARE);
        let tip = m.verts.last().unwrap().0;
        let clips = [FightClip::Slash, FightClip::Flash, FightClip::Guard];
        let peaks = [0.20, 0.16, 0.20];
        let tips: Vec<V3> = clips
            .iter()
            .zip(peaks)
            .map(|(&clip, u)| {
                let p = input(clip, u);
                let a = warrior_palette(&p);
                assert_eq!(a, warrior_palette(&p), "deterministic {clip:?}");
                apply(&a[3], tip)
            })
            .collect();
        for a in 0..3 {
            for b in a + 1..3 {
                let d = sub(tips[a], tips[b]);
                assert!(
                    dot(d, d) > 0.01,
                    "{:?} and {:?} differ: {tips:?}",
                    clips[a],
                    clips[b]
                );
            }
        }
        for clip in clips {
            // At the start and end of the clip the underlying pose is unchanged.
            for u in [0.0, 1.0] {
                let p = input(clip, u);
                let pal = warrior_palette(&p);
                let mut copy = pal;
                apply_anticipation(&mut copy, &p, &pivots());
                assert_eq!(pal, copy, "{clip:?} at {u}");
            }
            // Allow the fast underlying strike at contact, but catch discontinuities.
            let mut prev = warrior_palette(&input(clip, 0.0));
            for k in 1..=100 {
                let cur = warrior_palette(&input(clip, k as f32 / 100.0));
                for j in 0..JOINTS {
                    assert!(cur[j].iter().all(|v| v.is_finite()), "{clip:?} joint {j}");
                    let point = [0.0, 0.6, 0.0];
                    let d = sub(apply(&cur[j], point), apply(&prev[j], point));
                    assert!(
                        dot(d, d).sqrt() < 0.35,
                        "{clip:?} jumps at step {k}, joint {j}: {d:?}"
                    );
                }
                prev = cur;
            }
        }
        for u in [0.0, 0.2, 0.5, 1.0] {
            let mut a = warrior_palette(&input(FightClip::Hurt, u));
            let before = a;
            apply_anticipation(&mut a, &input(FightClip::Hurt, u), &pivots());
            assert_eq!(a, before);
        }
    }
}
