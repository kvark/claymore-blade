struct Globals {
    origin_zoom: vec4<f32>,
    screen: vec4<f32>,
    depth_origin_scale: vec4<f32>,
    light_dir: vec4<f32>,
    lamp0: vec4<f32>,
    lamp0c: vec4<f32>,
    lamp1: vec4<f32>,
    lamp1c: vec4<f32>,
    torch: vec4<f32>,
};
var<uniform> globals: Globals;

struct Locals {
    world: vec4<f32>,
    color: vec4<f32>,
    pose: vec4<f32>,
    rim: vec4<f32>,
    mat: vec4<f32>,
    joints: array<mat3x4<f32>, 8>,
};
var<uniform> locals: Locals;

struct Vertex {
    pos: vec3<f32>,
    normal: vec3<f32>,
    joints: u32,
    weights: u32,
    // Packed albedo multiplier (rgb) + metal (a), 0x00FFFFFF = plain.
    color: u32,
};

struct VSOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    // Board-relative position in tile units (xyz) + time (w), for the
    // per-pixel terrain / ground materials. Varyings only: fs_main reads no
    // uniforms, so WebGL2 never sees a block shared by both stages.
    @location(1) rel: vec4<f32>,
    @location(2) normal: vec3<f32>,
    // Material: kind, seed, board radius (tiles), unused. Constant per draw.
    @location(3) mat: vec4<f32>,
    // Raw mesh position (unit hex prism: radius 1, y 0..1) for the ink edges.
    @location(4) local: vec4<f32>,
    // Per-draw rim (rgb, strength) for the per-pixel silhouette edge.
    @location(5) rim: vec4<f32>,
    // C4: offset from the torch in pool radii (xy) + strength (z; 0 = off).
    @location(6) torch: vec3<f32>,
    // Screen position in NDC for the vignette.
    @location(7) ndc: vec2<f32>,
};

// Material kinds (`HuntLocal::mat.x`); see `gpu::board::Material`.
const MAT_MOSS: f32 = 1.0;
const MAT_MUD: f32 = 2.0;
const MAT_STONE: f32 = 3.0;
const MAT_WATER: f32 = 4.0;
const MAT_GROUND: f32 = 5.0;
const MAT_ROCK: f32 = 6.0;
// Ink hull: a fighter redrawn black, pushed out along its screen-space normal
// by `mat.y` px and back by `mat.z` depth, so only a thin contour survives.
const MAT_INK: f32 = 7.0;
const FOG: vec3<f32> = vec3<f32>(0.010, 0.011, 0.014);
// C1 grade (Madhouse anime): cold blue-gray shadows, desaturated moss, with
// blood red the one hue that keeps its chroma. Only the 3D scene runs this;
// the flat HUD, hex overlays, markers and cut-ins are untouched.
const GRADE_SAT: f32 = 0.5;
const GRADE_SHADOW: vec3<f32> = vec3<f32>(0.80, 0.90, 1.12);
const GRADE_LIGHT: vec3<f32> = vec3<f32>(0.96, 1.0, 1.05);
// Thin black line art and Clare's cold silver edge.
const INK: vec3<f32> = vec3<f32>(0.006, 0.007, 0.010);
const INK_PX: f32 = 0.9;
const SILVER: vec3<f32> = vec3<f32>(0.90, 0.96, 1.0);
const STEEL: vec3<f32> = vec3<f32>(0.84, 0.91, 1.0);
const VIEW: vec3<f32> = vec3<f32>(0.57735027);
// C4 gothic light: a warm torch pool around Clare that sinks to TORCH_FLOOR
// (tiles) / TORCH_FLOOR_UNIT (fighters) at its rim, darker but readable, and
// a heavy smooth vignette, dithered so the dark falloff never bands.
const TORCH_WARM: vec3<f32> = vec3<f32>(1.38, 1.14, 0.86);
const TORCH_FLOOR: f32 = 0.35;
const TORCH_FLOOR_UNIT: f32 = 0.62;
const VIG_STRENGTH: f32 = 0.92;
const VIG_IN: f32 = 0.45;
const VIG_OUT: f32 = 1.5;
const DITHER: f32 = 0.04;
// Yoma cel bands (fighter mat.y = strength): light factor thresholds and the
// three stepped light levels, so the body reads as inked shadow masses.
const TOON_LO: f32 = 0.38;
const TOON_HI: f32 = 0.80;
const TOON_SOFT: f32 = 0.035;
// Yoma blood rim (fighter mat.y > 0.5): red only on the lit outer edge.
// Thin limbs are almost all grazing normals, so the soft edge^2 rim and the
// 0.5 band painted them red end to end; a sharper falloff and a later band
// leave the dark mass to carry the read, and limbs turned from the sun get
// only RIM_LIGHT_FLOOR of it. Mirrored by `board::yoma_rim_weight`.
const YOMA_RIM_POW: f32 = 4.0;
const YOMA_RIM_EDGE: f32 = 0.75;
const YOMA_RIM_LIGHT_FLOOR: f32 = 0.25;
const WARRIOR_LAMP: f32 = 0.12;
const TOON_LEVELS: vec3<f32> = vec3<f32>(0.20, 0.58, 1.0);

fn unpack_joints(raw: u32) -> vec4<u32> {
    return (vec4<u32>(raw) >> vec4<u32>(0u, 8u, 16u, 24u)) & vec4<u32>(0xFFu);
}

fn apply_affine(m: mat3x4<f32>, p: vec3<f32>) -> vec3<f32> {
    return vec4<f32>(p, 1.0) * m;
}

fn skin_blend(j: u32, w: u32) -> mat3x4<f32> {
    let joints = unpack_joints(j);
    let weights = vec4<f32>(f32(w & 0xFFu), f32((w >> 8u) & 0xFFu), f32((w >> 16u) & 0xFFu), f32((w >> 24u) & 0xFFu)) / 255.0;
    return locals.joints[joints.x] * weights.x
        + locals.joints[joints.y] * weights.y
        + locals.joints[joints.z] * weights.z
        + locals.joints[joints.w] * weights.w;
}

fn lamp(p: vec3<f32>, n: vec3<f32>, pos_i: vec4<f32>, col_r: vec4<f32>) -> vec3<f32> {
    let to_l = pos_i.xyz - p;
    let dist = length(to_l);
    let radius = max(col_r.w, 1.0);
    let att = pos_i.w / (1.0 + (dist * dist) / (radius * radius));
    let ndl = max(dot(n, normalize(to_l + vec3<f32>(0.0, 0.001, 0.0))), 0.0);
    return col_r.xyz * att * (0.35 + 0.65 * ndl);
}

@vertex
fn vs_main(v: Vertex) -> VSOut {
    let skin = skin_blend(v.joints, v.weights);
    let linear = transpose(mat3x3<f32>(skin[0].xyz, skin[1].xyz, skin[2].xyz));
    var lp = apply_affine(skin, v.pos);
    let c = locals.pose.x;
    let s = locals.pose.y;
    let rx = lp.x * c - lp.z * s;
    let rz = lp.x * s + lp.z * c;
    lp = vec3<f32>(rx, lp.y + locals.pose.z * rx, rz);
    var n0 = linear * v.normal;
    n0 = vec3<f32>(n0.x * c - n0.z * s, n0.y, n0.x * s + n0.z * c);
    let p = vec3<f32>(
        lp.x * locals.world.w,
        lp.y * locals.color.w,
        lp.z * locals.world.w,
    ) + locals.world.xyz;
    let iso_x = (p.x - p.z) * 0.8660254;
    let iso_y = (p.x + p.z) * 0.5 - p.y;
    let sx = globals.origin_zoom.x + iso_x * globals.origin_zoom.z;
    let sy = globals.origin_zoom.y + iso_y * globals.origin_zoom.z;
    let ndc_x = sx / max(globals.screen.x, 1.0) * 2.0 - 1.0;
    let ndc_y = 1.0 - sy / max(globals.screen.y, 1.0) * 2.0;
    // Camera-relative linear depth, perpendicular to both isometric screen axes.
    // CPU bounds cover the whole scene; clamping would collapse its occlusion.
    let depth = 0.5 - dot(p - globals.depth_origin_scale.xyz, vec3<f32>(1.0))
        * globals.depth_origin_scale.w;
    let n = normalize(n0);
    let sun_dir = normalize(globals.light_dir.xyz);
    let sun = max(dot(n, sun_dir), 0.0);
    // Per-vertex albedo (procedural warriors); manual unpack for GLSL ES 3.0.
    let vc = vec4<f32>(f32(v.color & 0xFFu), f32((v.color >> 8u) & 0xFFu), f32((v.color >> 16u) & 0xFFu), f32(v.color >> 24u)) / 255.0;
    let albedo = locals.color.xyz * vc.xyz;
    var lit = albedo * (0.16 + 0.62 * sun);
    // Warrior bodies only: fighter kind (mat.x = 0) with the warrior flag
    // (mat.z = 1). Terrain, nest rocks and the ground store a board radius in
    // mat.z, so the kind must be checked too or their lamp pools dim.
    let warrior = abs(locals.mat.x) < 0.5 && locals.mat.z > 0.5;
    let lamp_k = select(1.0, WARRIOR_LAMP, warrior);
    lit += lamp(p, n, globals.lamp0, globals.lamp0c) * lamp_k;
    lit += lamp(p, n, globals.lamp1, globals.lamp1c) * lamp_k;
    lit += albedo * locals.pose.w;
    // Plate and blade: a cold, tight sun glint (metal in vc.w).
    let glint = pow(max(dot(reflect(-sun_dir, n), VIEW), 0.0), 10.0);
    lit += vec3<f32>(0.78, 0.84, 0.95) * (glint * 0.9 * vc.w);
    // Silhouette rim: the iso camera looks down -(1, 1, 1), so normals
    // perpendicular to that axis sit on the outline. Per-vertex like the rest
    // of the lighting (plain math, fine for GLSL ES 3.0 / WebGL2).
    let facing = abs(dot(n, vec3<f32>(0.57735027)));
    let edge = 1.0 - facing;
    var rim = locals.rim;
    var rim_k = edge * edge;
    if (locals.mat.y > 0.5) {
        rim.w = rim.w * (YOMA_RIM_LIGHT_FLOOR + (1.0 - YOMA_RIM_LIGHT_FLOOR) * sun);
        rim_k = pow(edge, YOMA_RIM_POW);
    }
    lit += rim.xyz * (rim.w * rim_k);
    // Cool sky fill from above so nothing sits in a dead-black studio void.
    lit += albedo * vec3<f32>(0.07, 0.08, 0.10) * (0.6 + 0.4 * n.y);
    var o: VSOut;
    // The nest floor sits below every board cell and fighter: pin it to the
    // far plane so its huge extent never touches the board's depth range.
    var z = depth;
    if (abs(locals.mat.x - MAT_GROUND) < 0.5) {
        z = 0.9995;
    }
    o.clip = vec4<f32>(ndc_x, ndc_y, z, 1.0);
    if (abs(locals.mat.x - MAT_INK) < 0.5) {
        let sn = vec2<f32>((n.x - n.z) * 0.8660254, n.y - (n.x + n.z) * 0.5);
        let push = sn / max(length(sn), 0.3) * locals.mat.y;
        o.clip = o.clip + vec4<f32>(push * 2.0 / max(globals.screen.xy, vec2<f32>(1.0)), locals.mat.z, 0.0);
    }
    // w: albedo luminance, so the fragment stage can recover the light factor.
    o.color = vec4<f32>(lit, dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722)));
    let inv = 1.0 / max(locals.mat.w, 0.0001);
    o.rel = vec4<f32>((p - globals.depth_origin_scale.xyz) * inv, globals.screen.z);
    o.normal = n;
    o.mat = locals.mat;
    o.local = vec4<f32>(v.pos, 0.0);
    o.rim = rim;
    o.torch = vec3<f32>((p.xz - globals.torch.xy) / max(globals.torch.z, 0.001), globals.torch.w);
    o.ndc = vec2<f32>(ndc_x, ndc_y);
    return o;
}

fn hash2(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.55 + vnoise(p * 2.03 + 17.0) * 0.3 + vnoise(p * 4.11 + 41.0) * 0.15;
}

// Albedo multiplier for a terrain top face; the CPU tint (incl. occupancy)
// stays the base hue, so move / threat / hover read through the texture.
fn terrain_top(kind: f32, uv: vec2<f32>, t: f32) -> vec3<f32> {
    let n = fbm(uv * 2.6);
    let fine = vnoise(uv * 11.0);
    if (kind < MAT_MUD - 0.5) {
        // Moss: clumps of lighter growth over dark root mats, fine speckle.
        let clump = smoothstep(0.35, 0.75, n);
        return mix(vec3<f32>(0.55, 0.62, 0.50), vec3<f32>(1.25, 1.30, 1.05), clump) * (0.82 + 0.3 * fine);
    }
    if (kind < MAT_STONE - 0.5) {
        // Mud: churned earth, dark wet puddles with a faint sheen.
        let wet = smoothstep(0.58, 0.68, n);
        let base = vec3<f32>(0.75 + 0.45 * fine);
        return mix(base, vec3<f32>(0.42, 0.40, 0.44), wet) + vec3<f32>(0.10) * wet * fine;
    }
    if (kind < MAT_WATER - 0.5) {
        // Stone: worn flagstones split by dark cracks.
        let crack = 1.0 - smoothstep(0.0, 0.05, abs(vnoise(uv * 3.2 + 5.0) - 0.5));
        let slab = 0.78 + 0.35 * n + 0.12 * fine;
        return vec3<f32>(slab * (1.0 - 0.65 * crack));
    }
    // Water: still black pool with slow ripples catching the light.
    let ripple = sin(uv.x * 7.0 + uv.y * 3.0 + n * 6.0 + t * 1.3) * 0.5 + 0.5;
    return vec3<f32>(0.7 + 0.25 * n) + vec3<f32>(0.25, 0.30, 0.38) * pow(ripple, 8.0);
}

fn grade(c: vec3<f32>, keep_from: f32) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let tone = mix(GRADE_SHADOW, GRADE_LIGHT, smoothstep(0.02, 0.4, l));
    let red = clamp((c.r - max(c.g, c.b)) / max(c.r, 0.001), 0.0, 1.0);
    let keep = smoothstep(keep_from, keep_from + 0.3, red);
    return mix(vec3<f32>(l), c, mix(GRADE_SAT, 1.0, keep)) * mix(tone, vec3<f32>(1.0), keep);
}

// 1 on a line `d` units from an edge, fading out over ~INK_PX screen pixels.
fn ink_line(d: f32, fw: f32) -> f32 {
    return 1.0 - smoothstep(fw * INK_PX * 0.5, fw * INK_PX * 1.5, d);
}

fn surface(v: VSOut) -> vec4<f32> {
    let kind = v.mat.x;
    // Prism ink edges, measured in raw mesh space. Derivatives are taken here,
    // before any branch on the material, to stay in uniform control flow.
    let q = v.local.xz;
    let hex_d = 0.8660254 - max(abs(q.x), max(abs(0.5 * q.x + 0.8660254 * q.y), abs(-0.5 * q.x + 0.8660254 * q.y)));
    let top_d = 1.0 - v.local.y;
    let fw_hex = fwidth(hex_d);
    let fw_top = fwidth(top_d);
    // Fighters: a sharp per-pixel rim band inside the ink hull; near-white
    // rims (Clare) go cold silver, warm / blood rims keep their hue.
    let edge = 1.0 - abs(dot(normalize(v.normal), VIEW));
    let fw_edge = fwidth(edge);
    if (kind > MAT_INK - 0.5) {
        return vec4<f32>(INK, 1.0);
    }
    if (kind < 0.5) {
        let rim_hi = max(v.rim.r, max(v.rim.g, v.rim.b));
        let rim_sat = (rim_hi - min(v.rim.r, min(v.rim.g, v.rim.b))) / max(rim_hi, 0.001);
        let silver = (1.0 - smoothstep(0.2, 0.4, rim_sat)) * step(0.001, v.rim.w);
        let e0 = select(0.5, YOMA_RIM_EDGE, v.mat.y > 0.5);
        let band = smoothstep(e0, e0 + max(fw_edge, 0.04), edge) * max(v.rim.w, 0.0);
        // Cel bands (yoma): step the per-vertex light factor into 3 levels.
        let shade = dot(v.color.xyz, vec3<f32>(0.2126, 0.7152, 0.0722)) / max(v.color.w, 0.001);
        let t1 = smoothstep(TOON_LO - TOON_SOFT, TOON_LO + TOON_SOFT, shade);
        let t2 = smoothstep(TOON_HI - TOON_SOFT, TOON_HI + TOON_SOFT, shade);
        let toon = mix(mix(TOON_LEVELS.x, TOON_LEVELS.y, t1), TOON_LEVELS.z, t2);
        let cel = v.color.xyz * (toon / max(shade, 0.001));
        let lit = grade(mix(v.color.xyz, cel, clamp(v.mat.y, 0.0, 1.0)), 0.2);
        // Warm / blood rims: additive glow inside the ink, hue kept.
        var c = min(lit + v.rim.rgb * band * 0.55, vec3<f32>(1.0));
        // Silver rim (Clare): roll the over-bright body down to cold steel so
        // it keeps its shading, then cut a hard cold-white edge inside the ink.
        let steel = lit / (vec3<f32>(1.0) + lit) * 1.45 * STEEL;
        // Warriors (mat.z = 1) keep their painted albedo and only take the
        // cold-white silver edge.
        let keep = clamp(v.mat.z, 0.0, 1.0);
        c = mix(c, mix(mix(steel, c, keep), SILVER, min(band, 1.0)), silver);
        return vec4<f32>(c, 1.0);
    }
    let uv = v.rel.xz + vec2<f32>(v.mat.y * 7.3, v.mat.y * 3.1);
    let dist = length(v.rel.xz);
    let radius = max(v.mat.z, 1.0);
    // Ground fog: the lit clearing fades into mist a few tiles past the dais.
    let mist = vnoise(v.rel.xz * 0.35 + vec2<f32>(v.rel.w * 0.05, v.rel.w * 0.02));
    let fog = clamp(smoothstep(radius + 1.0, radius + 9.0, dist) + (mist - 0.5) * 0.35, 0.0, 1.0);
    if (kind > MAT_GROUND - 0.5 && kind < MAT_ROCK - 0.5) {
        // Nest floor: dark loam with moss and pale bone grit, lit only near
        // the board (lamp pool) and swallowed by fog beyond.
        let n = fbm(v.rel.xz * 0.9);
        let moss = smoothstep(0.55, 0.8, fbm(v.rel.xz * 0.4 + 9.0));
        let grit = step(0.93, vnoise(v.rel.xz * 9.0));
        var alb = mix(vec3<f32>(0.026, 0.021, 0.017), vec3<f32>(0.016, 0.026, 0.012), moss) * (0.6 + 0.8 * n);
        alb += vec3<f32>(0.03, 0.028, 0.025) * grit;
        let pool = 1.0 - smoothstep(radius * 0.6, radius + 6.0, dist);
        let lit = alb * (0.35 + 2.0 * pool);
        return vec4<f32>(grade(mix(lit, FOG, fog), 0.55), 1.0);
    }
    var m: vec3<f32>;
    if (kind > MAT_ROCK - 0.5) {
        // Dais / boulders: rough dark stone, strata on the sides.
        let n = fbm(vec2<f32>(v.rel.x + v.rel.z, v.rel.y * 3.0) * 1.7 + uv);
        m = vec3<f32>(0.65 + 0.6 * n);
    } else if (v.normal.y > 0.5) {
        m = terrain_top(kind, uv, v.rel.w);
    } else {
        // Tile sides: packed earth strata under every terrain kind.
        let n = vnoise(vec2<f32>(v.rel.x + v.rel.z, v.rel.y * 9.0) * 2.0);
        m = vec3<f32>(0.62, 0.55, 0.50) * (0.7 + 0.5 * n);
    }
    var ink: f32;
    if (v.mat.y < -0.5) {
        ink = 0.0; // under-tile plinth: plain shadow in the gaps, no hatching
    } else if (v.normal.y > 0.5) {
        ink = ink_line(hex_d, fw_hex);
    } else {
        ink = ink_line(top_d, fw_top);
    }
    var c = mix(grade(v.color.xyz * m, 0.55), INK, ink * 0.9);
    if (kind > MAT_ROCK - 0.5) {
        c = mix(c, FOG, fog);
    }
    return vec4<f32>(c, 1.0);
}

// C4 torch pool + vignette over the graded scene (combat only: torch.z).
fn c4_light(c: vec3<f32>, v: VSOut, fighter: bool) -> vec3<f32> {
    let t = 1.0 - smoothstep(0.25, 1.0, length(v.torch.xy));
    var pool = mix(vec3<f32>(TORCH_FLOOR), TORCH_WARM, t);
    if (fighter) {
        pool = vec3<f32>(mix(TORCH_FLOOR_UNIT, 1.0, t));
    }
    let r = length(v.ndc * vec2<f32>(0.9, 1.0) - vec2<f32>(0.0, 0.1));
    let vig = 1.0 - VIG_STRENGTH * smoothstep(VIG_IN, VIG_OUT, r);
    let dither = 1.0 + (hash2(v.clip.xy) - 0.5) * DITHER;
    return c * mix(vec3<f32>(1.0), pool * vig * dither, v.torch.z);
}

@fragment
fn fs_main(v: VSOut) -> @location(0) vec4<f32> {
    let c = surface(v);
    if (v.mat.x > MAT_INK - 0.5) {
        return c;
    }
    return vec4<f32>(c4_light(c.xyz, v, v.mat.x < 0.5), 1.0);
}
