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
    // C4: offset from the torch in pool radii (xy) + strength (z; 0 = off);
    // w: biome (BIOME_*), from globals so fs_main stays uniform-free.
    @location(6) torch: vec4<f32>,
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
// Terrain kit (crate::terrain / gpu::backdrop): bark, leaves, the painted
// backdrop behind the board and full-screen weather in front of it.
const MAT_BARK: f32 = 8.0;
const MAT_LEAF: f32 = 9.0;
const MAT_SKY: f32 = 10.0;
const MAT_WEATHER: f32 = 11.0;
// Biome (globals.screen.w): forest is 0.
const BIOME_RUINS: f32 = 1.0;
const BIOME_SNOW: f32 = 2.0;
const FOG: vec3<f32> = vec3<f32>(0.010, 0.011, 0.014);
// Pieta night: the mist is cold blue, not black, so snow fades into it.
const FOG_SNOW: vec3<f32> = vec3<f32>(0.030, 0.036, 0.052);
const SNOW_LIT: vec3<f32> = vec3<f32>(0.80, 0.85, 0.93);
const SNOW_SHADOW: vec3<f32> = vec3<f32>(0.40, 0.48, 0.66);
// C1 forest mist: the cold blue-grey haze the far trunks fade into.
const FOREST_MIST: vec3<f32> = vec3<f32>(0.085, 0.095, 0.115);
// Ruins: multiplier that turns the mud tint (board::terrain_tint) neutral grey.
const RUIN_MUD_GREY: vec3<f32> = vec3<f32>(0.69, 1.29, 2.44);
// Ruins: same for the grass tint under the courtyard flags.
const RUIN_GRASS_GREY: vec3<f32> = vec3<f32>(2.15, 1.08, 3.2);
// Forest canopy sprays: share of the depth mist they always take, so the
// crowns dissolve into the haze instead of reading as dark tufts.
const CANOPY_MIST: f32 = 0.28;
// Pieta cathedral: dome radius in NDC, and the repeat period of the landmark.
const CATH_R: f32 = 0.105;
const CATH_PERIOD: f32 = 2.6;
// Screen shift of the landmark off the board's far apex, where the
// near floor would cover the foot of the nave and the rose window.
const CATH_SHIFT: f32 = 0.55;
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

fn joints_head(raw: u32) -> bool {
    let j = unpack_joints(raw);
    return j.x == 2u;
}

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
    // Dying enemy (render-only): pose.w <= -2 marks a corpse.
    //   pose.w in [-3, -2]: whole body (boss collapse, or a yoma still staggering)
    //   pose.w in [-5, -4]: yoma half on the + side of the cut plane
    //   pose.w in [-7, -6]: yoma half on the - side of the cut plane
    // Split halves: pose.z = apart 0..1, mat.w = attacker forward angle + 8 * fall.
    let dying = locals.pose.w <= -1.5;
    let half = dying && locals.pose.w <= -3.5;
    let side = select(-1.0, 1.0, locals.pose.w > -5.5);
    var cut_d = 1.0;
    if (dying && !half && locals.pose.z > 0.0) {
        // Collapse: the whole body tips backward about its feet.
        // Stored x is -forward, so forward is -lp.x.
        let ang = locals.pose.z * 1.45;
        let ca = cos(ang);
        let sa = sin(ang);
        let f = -lp.x;
        let f2 = f * ca - lp.y * sa;
        let y2 = f * sa + lp.y * ca;
        lp = vec3<f32>(-f2, max(y2, 0.0), lp.z);
    }
    let rx = lp.x * c - lp.z * s;
    let rz = lp.x * s + lp.z * c;
    let lean = select(locals.pose.z, 0.0, dying);
    lp = vec3<f32>(rx, lp.y + lean * rx, rz);
    if (half) {
        // Yawed world axes: lp = (x, y, z).
        let packed = locals.mat.w;
        let fall = clamp(floor(packed / 8.0) / 4.0, 0.0, 1.0);
        let aang = packed - floor(packed / 8.0) * 8.0;
        let apart = clamp(locals.pose.z, 0.0, 1.0);
        let fwd = vec3<f32>(sin(aang), 0.0, cos(aang));
        // Split halves carry the killing swing's impact tangent in rim.xyz
        // (yawed world space); their fixed rim lighting is restored below.
        let tang = normalize(locals.rim.xyz);
        let n = normalize(cross(tang, fwd));
        let hgt = max(locals.color.w, 0.001);
        let wid = max(locals.world.w, 0.001);
        let scale = vec3<f32>(wid, hgt, wid);
        let ctr = vec3<f32>(0.0, 0.46 * hgt, 0.0);
        // Side from the posed position before the fall, so the seam stays put.
        cut_d = dot(lp * scale - ctr, n) * side;
        // Fall: both halves tip backward about the feet (victim's own back).
        if (fall > 0.0) {
            let bx = -c;
            let bz = -s;
            let f = lp.x * bx + lp.z * bz;
            let fa = fall * 1.45;
            let cf = cos(fa);
            let sf = sin(fa);
            let f2 = f * cf - lp.y * sf;
            let y2 = f * sf + lp.y * cf;
            let df = f2 - f;
            lp = vec3<f32>(lp.x + bx * df, max(y2, 0.0) - fall * 0.04, lp.z + bz * df);
        }
        // Slide apart along the plane normal and tilt outward about the trail.
        let wp = lp * scale + n * side * apart * 0.28 * hgt;
        let rel = wp - ctr;
        let ta = side * apart * 0.42;
        let ct = cos(ta);
        let st = sin(ta);
        let rot = rel * ct + cross(tang, rel) * st + tang * dot(tang, rel) * (1.0 - ct);
        lp = (ctr + rot) / scale;
    }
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
    lit += albedo * max(locals.pose.w, 0.0);
    // Plate and blade: a cold, tight sun glint (metal in vc.w).
    let glint = pow(max(dot(reflect(-sun_dir, n), VIEW), 0.0), 10.0);
    // metal 1.0 marks a yoma accent (eyes, horn tips, crest, spines): unlit.
    let emissive = warrior && vc.w > EMISSIVE_THRESHOLD;
    lit += vec3<f32>(0.78, 0.84, 0.95) * (glint * 0.9 * vc.w) * select(1.0, 0.0, emissive);
    lit = select(lit, vc.xyz * 1.35 + vec3<f32>(0.08), emissive);
    // Yoki release: pose.w in (-1.5, 0) is the release strength, stored negative
    // so it does not mark a corpse (pose.w <= -1.5) or add body glow.
    let yoki = select(0.0, clamp(-locals.pose.w, 0.0, 1.0), warrior && locals.pose.w < -0.001 && locals.pose.w > -1.5);
    let eye = emissive && joints_head(v.joints) && vc.x > 0.80 && vc.y > 0.84 && vc.z > 0.90;
    if (eye && yoki > 0.001) {
        lit = mix(lit, vec3<f32>(1.0, 0.78, 0.22), yoki);
    }
    // Pale Claymore hair: preserve some shading without letting the night
    // lighting merge it with the silver-steel armor.
    // HAIR_TAG and the other material tags are injected by src/io.rs from warrior.rs.
    if (warrior && abs(vc.w - HAIR_TAG) < 0.01) {
        lit = albedo * (0.80 + 0.18 * sun);
    }
    // Silhouette rim: the iso camera looks down -(1, 1, 1), so normals
    // perpendicular to that axis sit on the outline. Per-vertex like the rest
    // of the lighting (plain math, fine for GLSL ES 3.0 / WebGL2).
    let facing = abs(dot(n, vec3<f32>(0.57735027)));
    let edge = 1.0 - facing;
    var rim = locals.rim;
    if (half) {
        // Yoma rim (YOMA_RIM); the ink hull has none.
        rim = select(vec4<f32>(0.90, 0.06, 0.05, 0.4), vec4<f32>(0.0), abs(locals.mat.x - MAT_INK) < 0.5);
    }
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
    // Negative w flags an emissive accent for the fragment stage.
    let alb_l = dot(albedo, vec3<f32>(0.2126, 0.7152, 0.0722));
    o.color = vec4<f32>(lit, select(alb_l, -1.0 - alb_l, emissive));
    let inv = 1.0 / max(locals.mat.w, 0.0001);
    o.rel = vec4<f32>((p - globals.depth_origin_scale.xyz) * inv, globals.screen.z);
    o.normal = n;
    o.mat = locals.mat;
    // Corpse dissolve amount 0..1 rides in local.w (0 for everything else).
    var dissolve = clamp(-locals.pose.w - 2.0, 0.0, 1.0);
    if (dying && locals.pose.w <= -5.5) {
        dissolve = clamp(-locals.pose.w - 6.0, 0.0, 1.0);
    } else if (half) {
        dissolve = clamp(-locals.pose.w - 4.0, 0.0, 1.0);
    }
    // Split halves carry their signed distance to the cut plane in local.x
    // (>= 0 keeps the fragment); other draws keep the raw mesh position.
    o.local = vec4<f32>(select(v.pos.x, cut_d * 0.02 + 100.0 * select(0.0, 1.0, half), half), v.pos.y, v.pos.z, select(0.0, dissolve, dying));
    o.rim = rim;
    o.torch = vec4<f32>((p.xz - globals.torch.xy) / max(globals.torch.z, 0.001), globals.torch.w, globals.screen.w);
    o.ndc = vec2<f32>(ndc_x, ndc_y);
    if (locals.mat.x > MAT_SKY - 0.5) {
        // Full-screen layers on the unit prism's top face (radius 1.7 covers
        // NDC; the side faces collapse to zero area). The backdrop sits just in
        // front of the far floor, the weather in front of everything 3D.
        let q = v.pos.xz * 1.7;
        var zs = 0.999;
        if (locals.mat.x > MAT_WEATHER - 0.5) {
            zs = 0.0005;
        }
        o.clip = vec4<f32>(q, zs, 1.0);
        o.ndc = q;
        // Board centre on screen and the NDC height of its far edge: the
        // horizon rides just above it and the layers slide with pan / zoom.
        let c = globals.depth_origin_scale.xyz;
        let zoom = globals.origin_zoom.z;
        let cx = globals.origin_zoom.x + (c.x - c.z) * 0.8660254 * zoom;
        let cy = globals.origin_zoom.y + (c.x + c.z) * 0.5 * zoom;
        let top = cy - locals.mat.z * locals.mat.w * 0.42 * zoom;
        o.rel = vec4<f32>(
            cx / max(globals.screen.x, 1.0) * 2.0 - 1.0,
            1.0 - top / max(globals.screen.y, 1.0) * 2.0,
            zoom,
            globals.screen.z,
        );
    }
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
fn terrain_top(kind: f32, uv: vec2<f32>, t: f32, biome: f32) -> vec3<f32> {
    let n = fbm(uv * 2.6);
    let fine = vnoise(uv * 11.0);
    // Forest roots: thin ridges of a slow noise, read as dark wandering lines.
    let root = 1.0 - smoothstep(0.0, 0.045, abs(fbm(uv * 1.3 + 3.0) - 0.5));
    let ruins = step(BIOME_RUINS - 0.5, biome) * (1.0 - step(BIOME_SNOW - 0.5, biome));
    let forest = 1.0 - step(BIOME_RUINS - 0.5, biome);
    if (kind < MAT_MUD - 0.5) {
        // Moss: clumps of lighter growth over dark root mats, fine speckle.
        let clump = smoothstep(0.35, 0.75, n);
        var m = mix(vec3<f32>(0.55, 0.62, 0.50), vec3<f32>(1.25, 1.30, 1.05), clump) * (0.82 + 0.3 * fine);
        // Forest: roots and red-brown leaf litter over the moss.
        let litter = step(0.86, vnoise(uv * 13.0 + 7.0)) * forest;
        m = mix(m, vec3<f32>(2.2, 0.85, 0.9), litter * 0.6);
        m = mix(m, vec3<f32>(1.3, 0.45, 0.5), root * forest * 0.85);
        // Ruins: a laid courtyard of worn flags with grass in the joints.
        return mix(m, ruin_paving(uv, n, fine), ruins);
    }
    if (kind < MAT_STONE - 0.5) {
        // Mud: churned earth, dark wet puddles with a faint sheen.
        let wet = smoothstep(0.58, 0.68, n);
        let base = vec3<f32>(0.75 + 0.45 * fine);
        let mud = mix(base, vec3<f32>(0.42, 0.40, 0.44), wet) + vec3<f32>(0.10) * wet * fine;
        // Ruins: small grey setts (the multiplier cancels the mud tint's
        // brown), crisp dark joints, a few sunk or missing stones.
        let su = uv * vec2<f32>(3.4, 4.2);
        let srow = floor(su.y);
        let scell = vec2<f32>(floor(su.x + srow * 0.5), srow);
        let sg = fract(vec2<f32>(su.x + srow * 0.5, su.y));
        let se = min(min(sg.x, 1.0 - sg.x), min(sg.y, 1.0 - sg.y));
        let sjoint = 1.0 - smoothstep(0.06, 0.11, se);
        let sh = hash2(scell * 5.3 + 2.0);
        let sunk = step(0.88, sh);
        let sett = RUIN_MUD_GREY * (0.62 + 0.3 * hash2(scell * 2.9) - 0.25 * sunk) * (0.93 + 0.1 * fine);
        let setts = mix(sett, RUIN_MUD_GREY * 0.28, sjoint);
        return mix(mix(mud, mud * 0.45, root * forest), setts, ruins);
    }
    if (kind < MAT_WATER - 0.5) {
        // Stone: laid flags in staggered courses, each its own shade, with
        // dark joints (moss-filled in the forest) and hairline cracks.
        let fu = uv * vec2<f32>(1.5, 2.1);
        let row = floor(fu.y);
        let cell = vec2<f32>(floor(fu.x + row * 0.5), row);
        let g = fract(vec2<f32>(fu.x + row * 0.5, fu.y));
        let e = min(min(g.x, 1.0 - g.x), min(g.y, 1.0 - g.y));
        let joint = 1.0 - smoothstep(0.03, 0.07, e);
        let crack = 1.0 - smoothstep(0.0, 0.05, abs(vnoise(uv * 3.2 + 5.0) - 0.5));
        let slab = (0.62 + 0.55 * hash2(cell * 7.1)) * (0.85 + 0.25 * n) + 0.12 * fine;
        var m = vec3<f32>(slab * (1.0 - 0.45 * crack));
        let fill = mix(vec3<f32>(0.25), vec3<f32>(0.25, 0.42, 0.22), forest);
        return mix(m, fill, joint);
    }
    // Water: still black pool with slow ripples catching the light.
    let ripple = sin(uv.x * 7.0 + uv.y * 3.0 + n * 6.0 + t * 1.3) * 0.5 + 0.5;
    return vec3<f32>(0.7 + 0.25 * n) + vec3<f32>(0.25, 0.30, 0.38) * pow(ripple, 8.0);
}

// Ruins courtyard multiplier over the grass tint: staggered dressed flags
// of mixed size and shade, worn darker at the edges, grass-filled joints,
// cracks and the odd missing flag left as rubble.
fn ruin_paving(uv: vec2<f32>, n: f32, fine: f32) -> vec3<f32> {
    let fu = uv * vec2<f32>(1.3, 1.8);
    let row = floor(fu.y);
    let sx = fu.x + row * 0.37 + hash2(vec2<f32>(row, 3.0));
    let cell = vec2<f32>(floor(sx), row);
    let g = fract(vec2<f32>(sx, fu.y));
    let e = min(min(g.x, 1.0 - g.x), min(g.y, 1.0 - g.y));
    // Crisp, narrow joints and a thin worn arris: dressed stone, not dirt.
    let joint = 1.0 - smoothstep(0.03, 0.055, e);
    let hs = hash2(cell * 3.7 + 1.0);
    let worn = 0.84 + 0.16 * smoothstep(0.03, 0.1, e);
    let crack = 1.0 - smoothstep(0.0, 0.02, abs(vnoise(uv * 2.7 + cell) - 0.5));
    // Grey stone: the multiplier cancels the grass tint's green.
    var stone = RUIN_GRASS_GREY * (0.78 + 0.34 * hs) * (0.94 + 0.08 * fine + 0.06 * n) * worn * (1.0 - 0.45 * crack);
    let lost = step(0.9, hash2(cell * 1.9 + 7.0)) * step(0.45, n);
    let peb = smoothstep(0.45, 0.7, vnoise(uv * 9.0));
    let rubble = RUIN_GRASS_GREY * (0.35 + 0.35 * peb) * (0.85 + 0.2 * fine);
    stone = mix(stone, rubble, lost);
    return mix(stone, RUIN_GRASS_GREY * 0.3, joint * (1.0 - lost));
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
    if (abs(kind - MAT_INK) < 0.5) {
        // Gold-amber aura hull: mat.w < 0.5 marks the yoki aura, drawn behind the ink contour.
        if (v.mat.w < 0.5) {
            let flick = 0.78 + 0.22 * sin(v.rel.w * 15.0);
            let a = clamp(v.rim.w, 0.0, 1.0);
            return vec4<f32>(vec3<f32>(0.90, 0.62, 0.18) * flick * (0.15 + 0.85 * a) * min(a * 4.0, 1.0), 1.0);
        }
        return vec4<f32>(INK, 1.0);
    }
    if (kind > MAT_WEATHER - 0.5) {
        return snowfall(v);
    }
    if (kind > MAT_SKY - 0.5) {
        return backdrop(v);
    }
    if (kind < 0.5) {
        let rim_hi = max(v.rim.r, max(v.rim.g, v.rim.b));
        let rim_sat = (rim_hi - min(v.rim.r, min(v.rim.g, v.rim.b))) / max(rim_hi, 0.001);
        let silver = (1.0 - smoothstep(0.2, 0.4, rim_sat)) * step(0.001, v.rim.w);
        let e0 = select(0.5, YOMA_RIM_EDGE, v.mat.y > 0.5);
        let band = smoothstep(e0, e0 + max(fw_edge, 0.04), edge) * max(v.rim.w, 0.0);
        // Cel bands (yoma): step the per-vertex light factor into 3 levels.
        let shade = dot(v.color.xyz, vec3<f32>(0.2126, 0.7152, 0.0722)) / max(abs(v.color.w), 0.001);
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
        if (v.color.w < 0.0) {
            // Emissive yoma accent: unlit and bright, so it survives fog and night.
            c = min(v.color.xyz, vec3<f32>(1.0));
        }
        return vec4<f32>(c, 1.0);
    }
    let uv = v.rel.xz + vec2<f32>(v.mat.y * 7.3, v.mat.y * 3.1);
    let dist = length(v.rel.xz);
    let radius = max(v.mat.z, 1.0);
    // Ground fog: the lit clearing fades into mist a few tiles past the dais.
    let mist = vnoise(v.rel.xz * 0.35 + vec2<f32>(v.rel.w * 0.05, v.rel.w * 0.02));
    let fog = clamp(smoothstep(radius + 1.0, radius + 9.0, dist) + (mist - 0.5) * 0.35, 0.0, 1.0);
    let biome = v.torch.w;
    let snowy = step(BIOME_SNOW - 0.5, biome);
    let fogc = mix(FOG, FOG_SNOW, snowy);
    if (kind > MAT_GROUND - 0.5 && kind < MAT_ROCK - 0.5) {
        // Nest floor: dark loam with moss and pale bone grit, lit only near
        // the board (lamp pool) and swallowed by fog beyond.
        let n = fbm(v.rel.xz * 0.9);
        let moss = smoothstep(0.55, 0.8, fbm(v.rel.xz * 0.4 + 9.0));
        let grit = step(0.93, vnoise(v.rel.xz * 9.0));
        var alb = mix(vec3<f32>(0.026, 0.021, 0.017), vec3<f32>(0.016, 0.026, 0.012), moss) * (0.6 + 0.8 * n);
        alb += vec3<f32>(0.03, 0.028, 0.025) * grit;
        let root = 1.0 - smoothstep(0.0, 0.04, abs(fbm(v.rel.xz * 0.5 + 3.0) - 0.5));
        if (biome < BIOME_RUINS - 0.5) {
            alb = mix(alb, vec3<f32>(0.006, 0.005, 0.004), root * 0.8);
        } else if (biome < BIOME_SNOW - 0.5) {
            // Ruins: the courtyard paving runs on past the board, breaking
            // up into loose flags and dust as it fades into the dark.
            let fu = v.rel.xz * vec2<f32>(0.6, 0.8);
            let row = floor(fu.y);
            let sx = fu.x + row * 0.37 + hash2(vec2<f32>(row, 3.0));
            let cell = vec2<f32>(floor(sx), row);
            let g = fract(vec2<f32>(sx, fu.y));
            let e = min(min(g.x, 1.0 - g.x), min(g.y, 1.0 - g.y));
            let flag = vec3<f32>(0.036, 0.036, 0.037) * (0.88 + 0.2 * hash2(cell * 2.3)) * (0.9 + 0.1 * smoothstep(0.04, 0.2, e));
            let near_k = 1.0 - smoothstep(radius, radius + 4.0, dist);
            let paved = smoothstep(0.06, 0.09, e) * step(hash2(cell * 1.7 + 4.0), 0.92) * near_k;
            alb = mix(alb * vec3<f32>(1.15, 1.12, 1.1), flag, paved);
        } else {
            // Snow: wind-carved drifts, blue in the hollows.
            let drift = smoothstep(0.3, 0.75, fbm(v.rel.xz * 0.45 + vec2<f32>(5.0, 1.0)));
            alb = mix(SNOW_SHADOW * 0.16, SNOW_LIT * 0.22, drift) * (0.9 + 0.2 * n);
        }
        let pool = 1.0 - smoothstep(radius * 0.6, radius + 6.0, dist);
        let lit = alb * (0.35 + 2.0 * pool);
        return vec4<f32>(grade(mix(lit, fogc, fog), 0.55), 1.0);
    }
    var m: vec3<f32>;
    let prop = kind > MAT_ROCK - 0.5;
    if (kind > MAT_LEAF - 0.5) {
        // Leaves: inky mass with a few lit clumps on top, black underneath.
        let n = fbm(vec2<f32>(v.rel.x - v.rel.z, v.rel.y * 1.4) * 2.4 + uv);
        let top = clamp(v.normal.y * 0.5 + 0.5, 0.0, 1.0);
        m = mix(vec3<f32>(0.45), vec3<f32>(1.7, 1.8, 1.4), smoothstep(0.5, 0.78, n) * top) * (0.35 + 0.75 * top);
    } else if (kind > MAT_BARK - 0.5) {
        // Bark: vertical furrows.
        let streak = vnoise(vec2<f32>((v.rel.x - v.rel.z) * 10.0, v.rel.y * 1.1));
        m = vec3<f32>(0.5 + 0.9 * streak * streak);
    } else if (prop) {
        // Plinths / kit stone: rough dark stone, strata on the sides.
        let n = fbm(vec2<f32>(v.rel.x + v.rel.z, v.rel.y * 3.0) * 1.7 + uv);
        m = vec3<f32>(0.65 + 0.6 * n);
    } else if (v.normal.y > 0.5) {
        m = terrain_top(kind, uv, v.rel.w, biome);
    } else {
        // Tile sides: packed earth strata under every terrain kind.
        let n = vnoise(vec2<f32>(v.rel.x + v.rel.z, v.rel.y * 9.0) * 2.0);
        m = vec3<f32>(0.62, 0.55, 0.50) * (0.7 + 0.5 * n);
    }
    var ink: f32;
    if (prop) {
        ink = 0.0; // kit props: their ink hull draws the contour
    } else if (v.mat.y < -0.5) {
        ink = 0.0; // under-tile plinth: plain shadow in the gaps, no hatching
    } else if (v.normal.y > 0.5) {
        ink = ink_line(hex_d, fw_hex);
    } else {
        ink = ink_line(top_d, fw_top);
    }
    var c = mix(grade(v.color.xyz * m, 0.55), INK, ink * 0.9);
    if (snowy > 0.5 && v.mat.y > -0.5) {
        c = snow_cover(c, v, kind, uv, prop, top_d);
    }
    if (prop) {
        if (biome < BIOME_RUINS - 0.5) {
            // C1 forest: trunks fade into cold mist with depth, and the mist
            // pools around their feet.
            let deep = smoothstep(radius - 1.0, radius + 6.0, dist);
            let feet = 1.0 - smoothstep(0.0, 1.8, v.rel.y);
            let crown = select(0.0, CANOPY_MIST, kind > MAT_LEAF - 0.5);
            c = mix(c, FOREST_MIST, clamp(crown + deep * 0.8 + feet * (0.15 + 0.3 * mist), 0.0, 0.9));
        } else {
            c = mix(c, fogc, fog);
        }
    }
    return vec4<f32>(c, 1.0);
}

// Pieta snow over a lit tile / prop: deep drifts on grass, a dusting on
// flags and props (up-facing only), none on water; committed-threat red and
// the hover / move tints still show through.
fn snow_cover(c: vec3<f32>, v: VSOut, kind: f32, uv: vec2<f32>, prop: bool, top_d: f32) -> vec3<f32> {
    let n = fbm(uv * 1.7 + 4.0);
    let up = clamp(v.normal.y, 0.0, 1.0);
    var cov: f32;
    if (prop) {
        cov = smoothstep(0.25, 0.7, up) * (0.7 + 0.4 * n);
    } else if (v.normal.y < 0.5) {
        cov = (1.0 - smoothstep(0.07, 0.18, top_d)) * 0.9; // drift lip over the tile edge
    } else if (kind < MAT_MUD - 0.5) {
        cov = 0.88 + 0.12 * smoothstep(0.3, 0.6, n);
    } else if (kind < MAT_STONE - 0.5) {
        cov = 0.5 + 0.3 * smoothstep(0.5, 0.8, n); // trampled slush
    } else if (kind < MAT_WATER - 0.5) {
        cov = 0.62 + 0.3 * smoothstep(0.45, 0.75, n);
    } else {
        cov = 0.0; // black water / thin ice
    }
    let red = clamp((v.color.r - max(v.color.g, v.color.b)) / max(v.color.r, 0.001), 0.0, 1.0);
    cov = cov * (1.0 - smoothstep(0.45, 0.7, red));
    let tint_luma = select(0.15, 0.27, kind > MAT_STONE - 0.5 && kind < MAT_WATER - 0.5);
    if (!prop && v.color.w > tint_luma) {
        cov = cov * 0.5;
    }
    let shade = clamp(dot(v.color.xyz, vec3<f32>(0.2126, 0.7152, 0.0722)) / max(v.color.w, 0.002), 0.0, 2.5);
    let snow = mix(SNOW_SHADOW, SNOW_LIT, smoothstep(0.25, 0.7, n)) * shade * 0.42;
    return mix(c, grade(snow, 0.55), cov);
}

fn ridge(x: f32, seed: f32, freq: f32) -> f32 {
    let a = vnoise(vec2<f32>(x * freq, seed));
    let b = vnoise(vec2<f32>(x * freq * 2.7, seed + 5.0));
    let d = vnoise(vec2<f32>(x * freq * 7.3, seed + 9.0));
    return a * 0.62 + b * 0.28 + d * 0.1;
}

// 1 under the silhouette edge y = h, anti-aliased over about a pixel.
fn under(y: f32, h: f32) -> f32 {
    return 1.0 - smoothstep(h - 0.002, h + 0.002, y);
}

// Painted backdrop (C1 anime matte + C4 ink): a cold sky with a moon haze,
// a far ridge, a mist band, a near silhouette per biome (forest line,
// ruined keep, Pieta's roofs) and drifting mist, dithered into the floor.
fn backdrop(v: VSOut) -> vec4<f32> {
    let biome = v.torch.w;
    let snow = step(BIOME_SNOW - 0.5, biome);
    let ruins = step(BIOME_RUINS - 0.5, biome) * (1.0 - snow);
    let forest = 1.0 - step(BIOME_RUINS - 0.5, biome);
    let t = v.rel.w;
    let p = v.ndc;
    let base = clamp(v.rel.y + 0.04, -0.2, 0.7);
    let yawk = v.mat.y * 1.37;
    let pan = v.rel.x;
    // Sky: cold haze at the horizon to near-black at the top.
    var col = mix(vec3<f32>(0.060, 0.070, 0.095), vec3<f32>(0.008, 0.009, 0.016), smoothstep(base, base + 0.7, p.y));
    col = mix(col, col * vec3<f32>(0.9, 0.95, 1.25) + vec3<f32>(0.01, 0.012, 0.02), snow);
    let moon = vec2<f32>(0.42 + pan * 0.05 + fract(yawk * 0.13) * 0.4 - 0.2, base + 0.42);
    let md = length((p - moon) * vec2<f32>(1.6, 1.0));
    col += vec3<f32>(0.09, 0.10, 0.12) * exp(-md * 3.2);
    col = mix(col, vec3<f32>(0.62, 0.64, 0.66), (1.0 - smoothstep(0.052, 0.058, md)) * (1.0 - ruins * 0.6));
    // Far ridge: mountains (snowy peaks in the north).
    let x1 = p.x + pan * 0.15 + yawk * 0.37;
    let rf = ridge(x1, 3.0 + v.mat.y, 1.4);
    let far_h = base + 0.08 + 0.26 * rf * rf;
    let far = under(p.y, far_h);
    var far_c = mix(vec3<f32>(0.040, 0.048, 0.064), vec3<f32>(0.060, 0.058, 0.064), ruins);
    let cap = smoothstep(far_h - 0.06, far_h - 0.01, p.y) * smoothstep(0.35, 0.6, rf + 0.3 * vnoise(vec2<f32>(x1 * 30.0, p.y * 40.0)));
    far_c = mix(far_c, mix(vec3<f32>(0.10, 0.12, 0.16), vec3<f32>(0.32, 0.36, 0.45), cap), snow);
    col = mix(col, far_c, far);
    // Mist band in front of the ridge.
    let mist_col = mix(vec3<f32>(0.075, 0.085, 0.10), vec3<f32>(0.11, 0.13, 0.17), snow);
    let band = exp(-pow((p.y - base - 0.07) / 0.05, 2.0)) * (0.45 + 0.55 * vnoise(vec2<f32>(x1 * 3.0 + t * 0.03, 1.0)));
    col = mix(col, mist_col, band * 0.75);
    let x2 = p.x + pan * 0.4 + yawk * 0.81;
    // C1 forest: tall straight trunks in three depth layers, the far ones
    // nearly lost in the mist, each layer fading out towards the top so
    // the unit queue sits on quiet haze.
    if (forest > 0.5) {
        for (var l = 0; l < 3; l = l + 1) {
            let fl = f32(l);
            let freq = 19.0 - fl * 6.0;
            let xs = p.x + pan * (0.12 + 0.14 * fl) + yawk * (0.33 + 0.24 * fl) + fl * 3.1;
            let cx = floor(xs * freq);
            let fx = fract(xs * freq);
            let tx = 0.2 + 0.6 * hash2(vec2<f32>(cx, 21.0 + fl));
            let hw = 0.05 + 0.05 * hash2(vec2<f32>(cx, 31.0 + fl)) + 0.02 * fl;
            let on = step(0.16, hash2(vec2<f32>(cx, 41.0 + fl)));
            let aa = freq * 0.0016;
            let dx = fx - tx - 0.01 * sin(p.y * (3.0 + fl) + cx);
            let trunk = (1.0 - smoothstep(hw - aa, hw + aa, abs(dx))) * on;
            let foot = base - 0.02 + 0.03 * (2.0 - fl) * hash2(vec2<f32>(cx, 51.0 + fl));
            let up = step(foot, p.y) * (1.0 - smoothstep(base + 0.45 + 0.1 * fl, base + 1.1, p.y) * (0.75 - 0.2 * fl));
            let far_k = 0.78 - fl * 0.34;
            var tc = mix(vec3<f32>(0.016, 0.017, 0.022), FOREST_MIST, far_k);
            // Moonlit left edge of each trunk.
            tc += vec3<f32>(0.035, 0.04, 0.05) * smoothstep(-0.2, -0.85, dx / hw) * (1.0 - far_k);
            col = mix(col, tc, trunk * up);
            let haze = exp(-pow((p.y - base - 0.06 - 0.05 * fl) / (0.1 + 0.05 * fl), 2.0));
            col = mix(col, mist_col, haze * 0.22 * (0.5 + 0.5 * vnoise(vec2<f32>(xs * 2.0 + t * 0.02, fl))));
        }
    }
    // Pieta: a dense snowbound town in three rows (far ones in fog), roofs
    // of mixed pitch and height, chimneys, spires and domed churches; the
    // near row has the big dome and warm lit windows.
    if (snow > 0.5) {
        // The cathedral stands in a clearing: no house roof of any row
        // overlaps its body, so the dome and both towers read as a landmark.
        let cxs = p.x + pan * (0.15 + 0.13 * 2.0) + yawk * (0.4 + 0.2 * 2.0) + 2.0 * 1.7 + 0.6 * 2.0 - CATH_SHIFT;
        let cxd = cxs - (floor(cxs / CATH_PERIOD + 0.5) * CATH_PERIOD + 0.17 * CATH_PERIOD);
        let clear = 1.0 - step(abs(cxd), CATH_R * 3.5);
        for (var l = 0; l < 3; l = l + 1) {
            let fl = f32(l);
            let xs = p.x + pan * (0.15 + 0.13 * fl) + yawk * (0.4 + 0.2 * fl) + fl * 1.7;
            let b0 = base + 0.06 - 0.035 * fl;
            let tw = town(xs, p.y, b0, 11.0 + fl * 7.0, 22.0 - fl * 6.0, 0.22 + 0.2 * fl);
            // Far rows keep their small domed churches; the near cathedral
            // is drawn on its own after the haze (see below).
            let dome = town_dome(xs + 0.6 * fl, p.y, b0, 2.4 + fl * 0.9, 0.04 + 0.018 * fl) * (1.0 - step(1.5, fl));
            let inside = max(tw.x * clear, dome.x);
            let fogk = 0.62 - fl * 0.28;
            var wall = mix(vec3<f32>(0.012, 0.014, 0.022), FOG_SNOW * 1.6, fogk);
            let roof = mix(vec3<f32>(0.30, 0.33, 0.42), vec3<f32>(0.11, 0.13, 0.18), fogk);
            wall = mix(wall, roof * (0.75 + 0.4 * dome.z), max(tw.y * clear, dome.y));
            let warm = vec3<f32>(0.78, 0.46, 0.17) * (1.0 - fogk);
            wall = mix(wall, warm, min(max(tw.z * clear, dome.w), 1.0));
            col = mix(col, wall, inside);
            let fogb = exp(-pow((p.y - b0 + 0.005) / 0.035, 2.0));
            col = mix(col, mist_col * 1.1, fogb * 0.4 * (0.5 + 0.5 * vnoise(vec2<f32>(xs * 3.0 - t * 0.03, 3.0 + fl))));
        }
    }
    // Near silhouette (forest brush / ruined keep), faster parallax.
    let forest_h = base + 0.012 + 0.022 * vnoise(vec2<f32>(x2 * 8.0, 2.0)) + 0.008 * vnoise(vec2<f32>(x2 * 60.0, 4.0));
    // Ruined keep: curtain wall with crenels and an arcade, towers with
    // slit and broken windows, a few spires, collapsed stretches.
    let kc = floor(x2 * 5.0);
    let kf = fract(x2 * 5.0);
    let kh = hash2(vec2<f32>(kc, 9.0));
    let cren = 0.009 * step(0.5, fract(x2 * 55.0));
    let wall_top = 0.035 + 0.03 * kh;
    let tower = step(0.5, kh) * step(abs(kf - 0.5), 0.12);
    let tower_top = 0.12 + 0.08 * kh;
    let broken_top = step(0.7, hash2(vec2<f32>(kc, 13.0))) * 0.05 * vnoise(vec2<f32>(x2 * 70.0, 1.0));
    let spire = step(0.82, kh) * max(0.12 - abs(kf - 0.5), 0.0) * 1.4;
    var keep = mix(wall_top + cren, max(tower_top + cren * 1.2 - broken_top, tower_top + spire), tower);
    let gap = step(0.86, hash2(vec2<f32>(floor(x2 * 23.0), 5.0))) * 0.04;
    keep = max(keep - gap * (1.0 - tower), 0.012);
    let ruins_h = base + keep;
    // Openings: the sky shows through the arcade and the tower windows.
    let ad = (fract(x2 * 16.0) - 0.5) / 16.0;
    let ar = 0.012;
    let arch_top = base + wall_top * 0.35 + sqrt(max(ar * ar - ad * ad, 0.0));
    let arcade = (1.0 - tower) * step(0.35, hash2(vec2<f32>(floor(x2 * 16.0), 17.0))) * step(abs(ad), ar) * step(base + 0.004, p.y) * step(p.y, arch_top) * step(0.02, keep);
    let wy = (p.y - base) / 0.04;
    let wd = abs(kf - 0.5) / 5.0;
    let wide = step(0.6, hash2(vec2<f32>(kc, floor(wy) + 23.0)));
    let wwin = mix(0.0035, 0.008 + 0.003 * vnoise(vec2<f32>(x2 * 200.0, p.y * 150.0)), wide);
    let slit = tower * step(wd, wwin) * step(abs(fract(wy) - 0.55), 0.22) * step(p.y, ruins_h - 0.03) * step(base + 0.03, p.y);
    let hole = max(arcade, slit) * ruins;
    let near_h = forest_h * forest + ruins_h * ruins + (base - 1.0) * snow;
    let near = under(p.y, near_h) * (1.0 - hole);
    var near_c = vec3<f32>(0.010, 0.012, 0.016);
    // Moonlit stone faces on the keep: a faint lit band under each top.
    near_c += vec3<f32>(0.02, 0.022, 0.026) * smoothstep(near_h - 0.03, near_h - 0.005, p.y) * ruins;
    col = mix(col, near_c, near);
    // Low mist drifting over the near silhouette's feet.
    let low = exp(-pow((p.y - base + 0.02) / 0.045, 2.0)) * (0.35 + 0.65 * vnoise(vec2<f32>(x2 * 2.2 - t * 0.05, 7.0)));
    col = mix(col, mist_col * 0.8, low * 0.8);
    // Pieta cathedral: its own night palette, drawn after every mist band
    // so the haze never washes it out. Dark stone silhouette with a faint
    // moonlit edge, snow only as a thin line on the roofs, warm lit windows
    // and a lit rose window matching the town lights. Set lower and a
    // little smaller than before so the spires and lantern clear the
    // turn-order strip.
    if (snow > 0.5) {
        let fl = 2.0;
        let xs = p.x + pan * (0.15 + 0.13 * fl) + yawk * (0.4 + 0.2 * fl) + fl * 1.7;
        let cb0 = base - 0.035 * fl - 0.012;
        let cath = town_dome(xs + 0.6 * fl - CATH_SHIFT, p.y, cb0, CATH_PERIOD, CATH_R);
        var cc = vec3<f32>(0.020, 0.023, 0.034);
        // Moonlit left faces and roof lines: a faint cold edge, not snow white.
        cc += vec3<f32>(0.030, 0.034, 0.046) * cath.z * 0.6;
        cc = mix(cc, vec3<f32>(0.075, 0.085, 0.115), cath.y * 0.35);
        cc = mix(cc, vec3<f32>(0.80, 0.47, 0.17), min(cath.w, 1.0));
        // The rose window burns a little hotter than the lancets.
        cc = mix(cc, vec3<f32>(0.98, 0.62, 0.24), step(1.5, cath.w));
        col = mix(col, cc, cath.x);
    }
    // Dither into the floor below the horizon.
    let alpha = smoothstep(base - 0.22, base - 0.03, p.y);
    if (alpha < hash2(v.clip.xy)) {
        discard;
    }
    return vec4<f32>(col, 1.0);
}

// Pieta town row: (inside, roof snow, lit window) at NDC (x, y) for houses
// 1/freq wide standing on b0, a lit share of their windows warm: one to
// four storeys, steep or shallow gables, stepped gables and hipped roofs,
// chimneys, the odd tower with a spire, snow lying on the roof slopes.
fn town(x: f32, y: f32, b0: f32, seed: f32, freq: f32, lit: f32) -> vec3<f32> {
    let c = floor(x * freq);
    let f = fract(x * freq);
    let hh = hash2(vec2<f32>(c, seed));
    let h2 = hash2(vec2<f32>(c, seed + 1.7));
    let h3 = hash2(vec2<f32>(c, seed + 4.3));
    let w = 1.0 / freq;
    let storeys = 1.0 + floor(hh * hh * 4.0);
    let wall = b0 + w * (0.25 + 0.42 * storeys + 0.15 * h3);
    let ridge_x = 1.0 - abs(f - 0.5) * 2.0;
    // Roof kind: steep gable, shallow gable, stepped gable, hipped (flat top).
    let pitch = mix(0.95, 0.45, step(0.55, h3));
    let gable = w * pitch * max(ridge_x * 1.1, 0.0);
    let stepped = w * 0.8 * floor(max(ridge_x * 1.1, 0.0) * 4.0) / 4.0;
    let hipped = w * 0.35 * min(max(ridge_x * 1.1, 0.0) * 3.0, 1.0);
    let kind = h2 * 4.0;
    var rise = gable;
    if (kind > 3.0) {
        rise = hipped;
    } else if (kind > 2.4) {
        rise = stepped;
    }
    let top_roof = wall + rise;
    let chim = step(0.5, h2) * step(abs(f - 0.22 - 0.5 * h3), 0.05) * (wall + w * (0.35 + 0.3 * h3));
    let tower_on = step(0.93, hh);
    let tower = tower_on * step(abs(f - 0.5), 0.17) * (wall + w * 1.1);
    let spire = tower_on * step(abs(f - 0.5), 0.17) * (wall + w * 1.1 + w * 1.6 * (1.0 - abs(f - 0.5) / 0.17));
    let top = max(max(top_roof, chim), max(tower, spire));
    let inside = under(y, top);
    let roof = smoothstep(top - w * 0.22, top - w * 0.05, y) * step(wall + 0.001, y);
    // Windows: three per storey, a lit share warm with a faint halo.
    let wy = (y - b0) / w * 2.4;
    let gx = floor(f * 3.0);
    let gy = floor(wy);
    let on = step(1.0 - lit, hash2(vec2<f32>(c * 3.0 + gx, gy + seed)));
    let dx = abs(fract(f * 3.0) - 0.5);
    let dy = abs(fract(wy) - 0.45);
    let pane = step(dx, 0.15) * step(dy, 0.22);
    let halo = (1.0 - smoothstep(0.15, 0.32, dx)) * (1.0 - smoothstep(0.22, 0.42, dy)) * 0.3;
    let win = on * max(pane, halo) * step(y, wall - w * 0.08) * step(b0 + w * 0.08, y);
    return vec3<f32>(inside, roof, win);
}

// Domed cathedral repeating every period NDC: a wide nave block with a
// lit rose window, two flanking towers with spires, a tall drum with lit
// arched windows, a ribbed dome, lantern and cross.
// Returns (inside, snow / lead on the dome, dome light 0..1, lit window).
fn town_dome(x: f32, y: f32, b0: f32, period: f32, r: f32) -> vec4<f32> {
    let xd = x - (floor(x / period + 0.5) * period + 0.17 * period);
    let ax = abs(xd);
    // Everything below is in dome radii: u across, v up from the foot.
    let u = xd / r;
    let au = ax / r;
    let v = (y - b0) / r;
    let foot = step(-0.5, v);
    // Wide, low nave with shallow gabled side roofs.
    let nave = step(au, 2.3) * step(v, 1.0) * foot;
    let nave_roof = step(au, 2.3) * step(1.0, v) * step(v, 1.0 + (2.3 - au) * 0.12);
    // Two square flanking towers with pyramid spires, clear of the dome.
    let tu = abs(au - 2.75);
    let tower = step(tu, 0.4) * step(v, 1.8) * foot;
    let tspire = step(tu, 0.4) * step(1.8, v) * step(v, 1.8 + (0.4 - tu) * 2.0);
    let tbelt = step(tu, 0.44) * step(abs(v - 1.8), 0.05);
    // Tall drum, cornice, ribbed dome (a little flattened), lantern and cross.
    let drum = step(au, 1.1) * step(v, 1.7) * foot;
    let cornice = step(au, 1.25) * step(abs(v - 1.7), 0.07);
    let dv = v - 1.7;
    let dome = step(length(vec2<f32>(u, dv / 0.9)), 1.0) * step(0.0, dv);
    let lantern = step(au, 0.17) * step(v, 3.0) * step(2.55, v);
    let cross_bar = step(au, 0.13) * step(abs(v - 3.15), 0.03);
    let spike = step(au, 0.03) * step(v, 3.3);
    let inside = max(max(max(max(drum, cornice), dome), max(lantern, max(cross_bar, spike))), max(max(nave, nave_roof), max(max(tower, tbelt), tspire)));
    // Lead dome under a snow cap: ribs darken, the cap brightens up top.
    let rib = step(0.8, fract(u * 2.5 + 0.5)) * 0.35;
    let snowcap = dome * (0.55 + 0.45 * smoothstep(0.2, 0.55, dv)) * (1.0 - rib);
    let snowroof = max(nave_roof, tspire) * 0.6;
    let light = clamp(0.5 - u * 0.5, 0.0, 1.0);
    // Arched windows round the drum, the lantern lit.
    let wx = fract(u * 1.6 + 0.5);
    let wdy = v - 1.38;
    let arch = step(abs(wx - 0.5), 0.17) * step(-0.24, wdy) * step(wdy, 0.2 - 5.0 * (wx - 0.5) * (wx - 0.5));
    let drum_win = drum * arch * step(au, 1.0);
    let lant_win = lantern * step(au, 0.09) * step(2.65, v) * step(v, 2.92);
    // Rose window on the nave front: warm glass cut by eight spokes, a ring
    // and a hub of dark tracery, inside a dark stone frame.
    let ry = v - 0.56;
    let rr = length(vec2<f32>(u, ry));
    let sector = fract(atan2(ry, u) * 1.2732);
    let sd = min(sector, 1.0 - sector);
    let spokes = step(sd, 0.07);
    let ring = step(abs(rr - 0.17), 0.025);
    let hub = step(rr, 0.06);
    let rose = step(rr, 0.3) * (1.0 - max(max(spokes, ring), hub));
    // Tall lancet windows either side: straight sides, pointed arch head.
    let nx = abs(au - 1.6);
    let nx2 = abs(au - 0.9);
    let head = 0.92;
    let lan = step(nx, 0.1) * step(0.18, v) * step(v, head - 4.0 * max(nx - 0.03, 0.0));
    let lan2 = step(nx2, 0.1) * step(0.18, v) * step(v, head - 4.0 * max(nx2 - 0.03, 0.0)) * (1.0 - step(rr, 0.42));
    let tower_win = step(tu, 0.07) * step(abs(fract(v * 1.5) - 0.5), 0.27) * step(0.35, v) * step(v, 1.6);
    // Rose is warmer than the other glass: win above 1.5 marks it.
    let glass = max(max(drum_win, lant_win), max(nave * max(lan, lan2), tower * tower_win));
    let win = max(glass, nave * rose * 2.0);
    return vec4<f32>(inside, max(max(snowcap, cornice * 0.8), snowroof), light, win);
}

// Falling snow: three depths of small, soft flakes in screen pixels,
// drifting on a slow wind; opaque dots (no blending in the hunt
// pipeline), their soft edges dithered.
fn snowfall(v: VSOut) -> vec4<f32> {
    let t = v.rel.w;
    var hit = 0.0;
    var shade = 0.0;
    for (var i = 0; i < 3; i = i + 1) {
        let fi = f32(i);
        let cell = 34.0 - fi * 8.0;
        let speed = 16.0 + fi * 20.0;
        let drift = sin(t * 0.6 + fi * 2.1) * 12.0 + t * (5.0 + fi * 4.0);
        let q = (v.clip.xy - vec2<f32>(drift, t * speed)) / cell;
        let id = floor(q);
        let f = fract(q) - 0.5;
        let off = vec2<f32>(hash2(id + 7.0 + fi), hash2(id + 13.0 + fi)) - 0.5;
        let d = length((f - off * 0.6) * cell);
        let r = 0.45 + fi * 0.3;
        let on = step(hash2(id + fi * 31.0), 0.32) * (1.0 - smoothstep(r - 0.5, r + 0.9, d));
        if (on > hit) {
            hit = on;
            shade = 0.34 + fi * 0.13;
        }
    }
    if (hit < 0.25 + 0.7 * hash2(v.clip.xy + vec2<f32>(t, 0.0))) {
        discard;
    }
    return vec4<f32>(SNOW_LIT * shade, 1.0);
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
fn fs_main(v: VSOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    var c = surface(v);
    var cap = false;
    if (v.local.x >= 50.0) {
        // Split half: drop the far side of the cut plane.
        let d = (v.local.x - 100.0) / 0.02;
        if (d < 0.0) {
            discard;
        }
        // Yoma triangles are wound clockwise on screen when facing outward
        // (the mesh mapping is a reflection), so a front-facing triangle is
        // the inside of the cut half. Fill that inside with a flat dark-red cap.
        let inside = front;
        if (abs(v.mat.x - MAT_INK) < 0.5) {
            // Keep the outer ink contour black; never draw the hull over a cap.
            if (inside) {
                discard;
            }
        } else if (inside) {
            c = vec4<f32>(0.42, 0.018, 0.035, 1.0);
            cap = true;
        } else {
            let seam = 1.0 - smoothstep(0.0, 0.025, d);
            c = vec4<f32>(mix(c.xyz, vec3<f32>(0.42, 0.018, 0.035), seam * 0.9), c.w);
        }
    }
    if (v.local.w > 0.0) {
        // Ink dissolve: dithered breakup creeping up from the ground, the
        // dissolving edge darkening to ink.
        let n = hash2(floor(v.clip.xy / 2.0)) * 0.55 + clamp(v.local.y, 0.0, 1.0) * 0.45;
        if (n < v.local.w * 1.05) {
            discard;
        }
        let edge = 1.0 - smoothstep(v.local.w * 1.05, v.local.w * 1.05 + 0.18, n);
        c = vec4<f32>(mix(c.xyz, vec3<f32>(0.02, 0.015, 0.025), edge), c.w);
    }
    if (abs(v.mat.x - MAT_INK) < 0.5 || v.mat.x > MAT_WEATHER - 0.5) {
        return c;
    }
    if (v.mat.x > MAT_SKY - 0.5) {
        // Backdrop: the vignette only; the torch pool lights the board.
        let r = length(v.ndc * vec2<f32>(0.9, 1.0) - vec2<f32>(0.0, 0.1));
        return vec4<f32>(c.xyz * (1.0 - VIG_STRENGTH * 0.7 * smoothstep(VIG_IN, VIG_OUT, r)), 1.0);
    }
    if (cap || (v.mat.x < 0.5 && v.color.w < 0.0)) {
        return c;
    }
    return vec4<f32>(c4_light(c.xyz, v, v.mat.x < 0.5), 1.0);
}
