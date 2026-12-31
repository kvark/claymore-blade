//! Presentation juice. Never mutates combat math.

use crate::clip::ClipBank;
use crate::hex::Axial;
use crate::rng::Rng;

pub use crate::clip::FightClip;

#[derive(Clone, Debug)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub max: f32,
    pub size: f32,
    pub sprite: &'static str,
    pub tint: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct Floater {
    pub x: f32,
    pub y: f32,
    pub vy: f32,
    pub life: f32,
    pub max: f32,
    pub text: String,
    pub tint: [f32; 4],
    /// Dark ink plate behind the glyphs (hints on busy town art).
    pub plate: bool,
    /// Outcome plate of a killing blow: raised clear of the body, then faded
    /// out once the corpse's stagger begins (render-only).
    pub kill: bool,
    /// Extra opacity multiplier (kill plates fade with it).
    pub fade: f32,
    /// Hit-table outcome (MISS / GLANCE / BLOCKED / SOLID), drawn above its defender.
    pub outcome: bool,
    /// Defender matched by the renderer on the first frame; presentation only.
    pub anchor: std::cell::RefCell<Option<String>>,
}

/// Horizontal plate padding around floater text.
const FLOATER_PAD_X: f32 = 0.010;
/// Keep-clear margin between a floater (plate included) and the screen edge.
const FLOATER_EDGE: f32 = 0.010;

impl Floater {
    /// Glyph height this frame (floaters pop a little as they fade), shrunk
    /// so the text and its plate always fit across the screen.
    pub fn glyph_h(&self) -> f32 {
        let a = (self.life / self.max).clamp(0.0, 1.0);
        let pop = 0.016 * (1.0 + (1.0 - a) * 0.25);
        crate::font::fit(&self.text, pop, 1.0 - 2.0 * (FLOATER_EDGE + FLOATER_PAD_X))
    }

    /// Left edge of the text, shifted so text and plate stay on screen.
    pub fn draw_x(&self) -> f32 {
        let text_w = crate::font::text_w(&self.text, self.glyph_h());
        let lo = FLOATER_EDGE + FLOATER_PAD_X;
        let hi = (1.0 - lo - text_w).max(lo);
        self.x.clamp(lo, hi)
    }

    /// Normalized `[x, y, w, h]` of the ink plate behind a plated hint.
    pub fn plate_rect(&self) -> [f32; 4] {
        let glyph_h = self.glyph_h();
        let text_w = crate::font::text_w(&self.text, glyph_h);
        let pad_y = 0.006;
        [self.draw_x() - FLOATER_PAD_X, self.y - pad_y, text_w + FLOATER_PAD_X * 2.0, glyph_h + pad_y * 2.0]
    }
}

#[derive(Clone, Debug)]
pub struct Burst {
    pub x: f32,
    pub y: f32,
    pub life: f32,
    pub max: f32,
    pub size: f32,
    pub sprite: &'static str,
    pub tint: [f32; 4],
}

/// Directional blood / gothic-ink spray droplet or streak emitted on impact.
#[derive(Clone, Copy, Debug)]
pub struct Spray {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub max: f32,
    /// Streak length in normalized screen heights.
    pub len: f32,
    /// Streak thickness in normalized screen heights.
    pub thick: f32,
    pub tint: [f32; 4],
}

/// C4 crit splash: a brief blood-ink frame behind a SOLID hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    pub x: f32,
    pub y: f32,
    /// Seconds left (wall clock, so hitstop never stretches it).
    pub life: f32,
    /// The hit killed its target: only kills get the frame-0 scene wash.
    pub kill: bool,
}

/// Crit splash length: three held frames over a quarter second.
pub const SPLASH_LIFE: f32 = 0.20;
pub const SPLASH_FRAMES: u32 = 3;

impl Splash {
    /// Held anime frame 0..SPLASH_FRAMES (0 = the impact frame).
    pub fn frame(&self) -> u32 {
        let u = 1.0 - (self.life / SPLASH_LIFE).clamp(0.0, 1.0);
        ((u * SPLASH_FRAMES as f32) as u32).min(SPLASH_FRAMES - 1)
    }
}

/// Cut windup: the blade is drawn back over the shoulder for this long (sim
/// seconds) before contact. Hit FX, outcome words and the defender's flinch
/// emitted on the swing's frame wait for it. Fits inside the 0.3 s enemy beat.
pub const STRIKE_WINDUP: f32 = 0.09;
/// Battle camera push-in on contact: zoom gain toward the hit (fraction of
/// the current zoom) per outcome, its rise / ease-back (wall seconds), the
/// drift of the hit toward the board centre at full push, and how much of it
/// survives under an active cut-in (which owns the camera).
pub const PUNCH_HIT: f32 = 0.05;
pub const PUNCH_SOLID: f32 = 0.07;
pub const PUNCH_KILL: f32 = 0.085;
pub const PUNCH_IN: f32 = 0.06;
pub const PUNCH_OUT: f32 = 0.32;
pub const PUNCH_DRIFT: f32 = 0.08;
pub const PUNCH_UNDER_CUTIN: f32 = 0.3;
/// Hex-to-hex glide length (sim seconds), inside the 0.3 s enemy beat.
pub const GLIDE_TIME: f32 = 0.26;
/// Longer jumps (loads, teleports) snap instead of gliding.
pub const GLIDE_MAX_HEXES: i32 = 6;
/// Ink-wipe reveal between screens (wall seconds).
pub const WIPE_TIME: f32 = 0.42;
/// Hit-stop on contact (wall seconds; the sim runs at 15% meanwhile).
pub const HITSTOP_HIT: f32 = 0.06;
pub const HITSTOP_SOLID: f32 = 0.075;
pub const HITSTOP_KILL: f32 = 0.10;
/// Extra trauma a SOLID (crit) outcome adds on top of the hit.
pub const SOLID_TRAUMA: f32 = 0.34;
/// Peak camera shake at trauma 1, as a fraction of the screen.
pub const SHAKE_X: f32 = 0.022;
pub const SHAKE_Y: f32 = 0.019;

/// Smooth ease-in-out (cubic smoothstep) on 0..1.
pub fn ease_in_out(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Fast-out ease (cubic) on 0..1.
pub fn ease_out(u: f32) -> f32 {
    let v = 1.0 - u.clamp(0.0, 1.0);
    1.0 - v * v * v
}

#[derive(Clone, Debug)]
enum Deferred {
    Hit { x: f32, y: f32, dmg: i32, kind: String },
    Outcome { x: f32, y: f32, kind: String, dmg: i32 },
    Clip { unit: String, clip: FightClip },
}

/// Camera push-in toward a hit point (normalized screen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punch {
    pub x: f32,
    pub y: f32,
    pub amt: f32,
    pub t0: f32,
}

/// An eased hex-to-hex move shown after the rules already placed the unit.
#[derive(Clone, Debug)]
pub struct Glide {
    pub unit: String,
    pub from: Axial,
    pub to: Axial,
    pub t0: f32,
}

/// Render-only death of an enemy: stagger, split along the cut, ink burst,
/// then an ink dissolve into the ground. Never read by the rules.
#[derive(Clone, Debug)]
pub struct Corpse {
    pub id: String,
    pub template_id: String,
    pub hex: Axial,
    pub facing: i32,
    /// Wall-clock start (hit-stop does not stretch the death).
    pub t0: f32,
    /// Screen position of the body, for the burst.
    pub screen: [f32; 2],
    burst_done: bool,
    /// Unyawed world XZ direction the killer swung toward (unit length).
    /// The cut plane of the final swing is built from its trail direction.
    pub cut: [f32; 2],
    /// Unyawed world direction of the killing swing's trail at impact.
    pub cut_tangent: [f32; 3],
    pending_swing: Option<Swing>,
    seam_done: bool,
}

/// An attack whose trail determines the cut if it kills.
#[derive(Clone, Copy, Debug)]
struct Swing {
    clip: FightClip,
    t0: f32,
    dur: f32,
    impact: f32,
    enemy: bool,
}

/// Trail window (start, end) in clip progress for a Slash.
pub fn slash_trail_window(enemy: bool) -> (f32, f32) {
    let c = crate::skel::SLASH_CONTACT_U;
    let s0 = if enemy { c } else { (c - 0.05).max(0.0) };
    (s0, (c + 0.44).min(1.0))
}

/// Position along the trail at the leading edge of a swing.
pub fn trail_head(clip: FightClip, u: f32, enemy: bool) -> f32 {
    match clip {
        FightClip::Slash => {
            let (s0, s1) = slash_trail_window(enemy);
            let p = ((u - s0) / (s1 - s0)).clamp(0.0, 1.0);
            ease_out((p * 1.55).min(1.0))
        }
        FightClip::Flash => {
            let p = (u / 0.75).clamp(0.0, 1.0);
            ease_out((p * 1.8).min(1.0))
        }
        _ => 0.0,
    }
}

pub fn trail_reach(enemy: bool) -> f32 {
    if enemy { 1.75 } else { 1.95 }
}

/// Trail point in the attacker's frame: [forward, up, right], per unit size.
pub fn trail_point(s: f32, reach: f32) -> [f32; 3] {
    let ang = -1.35 + s * 2.60;
    [ang.cos() * reach, (0.55 - s * 0.85) * 0.95, -ang.sin() * reach * 0.85]
}

/// Derivative of the trail at s: [forward, up, right].
pub fn trail_tangent(s: f32, enemy: bool) -> [f32; 3] {
    let ang = -1.35 + s * 2.60;
    let r = trail_reach(enemy);
    [-ang.sin() * 2.60 * r, -0.85 * 0.95, -ang.cos() * 2.60 * r * 0.85]
}

/// World-space unit tangent at the leading edge of a swing.
pub fn swing_world_tangent(clip: FightClip, u: f32, enemy: bool, dir: [f32; 2]) -> [f32; 3] {
    tangent_to_world(trail_tangent(trail_head(clip, u, enemy), enemy), dir)
}

fn tangent_to_world(t: [f32; 3], dir: [f32; 2]) -> [f32; 3] {
    // Trail right = (-fwd.z, fwd.x).
    let x = dir[0] * t[0] - dir[1] * t[2];
    let y = t[1];
    let z = dir[1] * t[0] + dir[0] * t[2];
    let l = (x * x + y * y + z * z).sqrt().max(1e-6);
    [x / l, y / l, z / l]
}

fn default_cut_tangent(dir: [f32; 2]) -> [f32; 3] {
    tangent_to_world(trail_tangent(0.5, false), dir)
}

impl Corpse {
    fn resolve_cut(&mut self, now: f32) {
        if let Some(sw) = self.pending_swing {
            if now + 1e-6 >= sw.impact {
                // Sample the swing's own clock at its contact moment, so the
                // cut does not depend on how far a frame overshoots it.
                let u = ((sw.impact - sw.t0) / sw.dur).clamp(0.0, 1.0);
                self.cut_tangent = swing_world_tangent(sw.clip, u, sw.enemy, self.cut);
                self.pending_swing = None;
            }
        }
    }
}

/// Yoma ink droplet: airborne spray, or a drop that lands on the tiles.
#[derive(Clone, Copy, Debug)]
pub struct InkDrop {
    pub hex: Axial,
    /// Offset from the corpse's tile, normalized screen coordinates.
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub age: f32,
    pub flight: f32,
    pub life: f32,
    pub len: f32,
    pub thick: f32,
    pub lands: bool,
    pub dark: bool,
    pub arc: f32,
}

pub const INK_GROUND_LIFE: f32 = 2.4;

/// Diameter of the narrow tail of an airborne ink drop, relative to its head.
pub const INK_TAIL: f32 = 0.5;

impl InkDrop {
    /// Airborne drop shape: head diameter and the distance from the head
    /// center to the tail center, in normalized screen heights.
    pub fn air_blob(&self) -> (f32, f32) {
        let u = (self.age / self.flight.max(1e-6)).clamp(0.0, 1.0);
        let width = self.thick * if self.lands { 1.0 } else { 1.30 };
        let ends = width * (0.5 + 0.5 * INK_TAIL);
        // Short, round drops: at most 2.5 head widths from end to end,
        // rounding further as the drop slows down.
        let stretch = if self.lands {
            1.5
        } else {
            (1.5 + 12.0 * self.len).min(INK_MAX_LENGTH_RATIO)
        };
        let ratio = 1.25 + (stretch - 1.25) * (1.0 - 0.5 * u);
        (width, (width * ratio - ends).max(0.0))
    }
}

pub const INK_MAX_LENGTH_RATIO: f32 = 2.5;

/// Extra height (normalized screen) a killing blow's outcome plate is lifted.
pub const KILL_PLATE_LIFT: f32 = 0.13;
/// Seconds the halves take to slide and tilt apart after the stagger.
pub const DEATH_APART: f32 = 0.30;

/// Seconds: stagger, split, dissolve.
pub const DEATH_STAGGER: f32 = 0.22;
pub const DEATH_SPLIT: f32 = 0.38;
pub const DEATH_DISSOLVE: f32 = 1.0;
pub const DEATH_TOTAL: f32 = DEATH_STAGGER + DEATH_APART + DEATH_SPLIT + DEATH_DISSOLVE;

/// Pose of a dying enemy at age t seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeathPose {
    /// 0..1 stagger recoil.
    pub stagger: f32,
    /// Collapse progress 0..1 (body tips backward onto the ground).
    pub split: f32,
    /// 0..1: halves slide and tilt apart along the cut (yoma only).
    pub apart: f32,
    /// 0..1 dissolve progress (shader dither).
    pub dissolve: f32,
}

pub fn death_pose(t: f32) -> DeathPose {
    let stagger = (t / DEATH_STAGGER).clamp(0.0, 1.0);
    let apart = ease_out(((t - DEATH_STAGGER) / DEATH_APART).clamp(0.0, 1.0));
    let sp = ((t - DEATH_STAGGER - DEATH_APART) / DEATH_SPLIT).clamp(0.0, 1.0);
    let split = ease_out(sp);
    let dissolve = ((t - DEATH_STAGGER - DEATH_APART - DEATH_SPLIT) / DEATH_DISSOLVE).clamp(0.0, 1.0);
    DeathPose { stagger, split, dissolve, apart }
}

/// Render-only directional flinch of a defender.
#[derive(Clone, Debug)]
pub struct Flinch {
    pub id: String,
    /// World-space (unyawed) direction away from the attacker, unit length.
    pub dir: [f32; 2],
    /// Peak offset in world units.
    pub amp: f32,
    pub t0: f32,
    swing: Option<Swing>,
}

pub const FLINCH_TIME: f32 = 0.46;

pub struct Fx {
    pub time: f32,
    /// Unscaled clock (hitstop never slows it): shake noise and the wipe.
    pub wall: f32,
    /// Wall seconds left on the screen-change ink wipe.
    pub wipe: f32,
    pub glides: Vec<Glide>,
    seen: Vec<(String, Axial)>,
    pub punch: Option<Punch>,
    strike_gate: Option<f32>,
    deferred: Vec<(f32, Deferred)>,
    /// Enemy whose claw telegraph is armed: its resolve Slash skips the windup.
    telegraphed: Option<String>,
    pub splash: Option<Splash>,
    pub trauma: f32,
    pub hitstop: f32,
    pub flash: f32,
    /// Frozen visual animation timestamp while hitstop is active (render-only).
    hitstop_pose_t: Option<f32>,
    pub particles: Vec<Particle>,
    pub sprays: Vec<Spray>,
    pub floaters: Vec<Floater>,
    pub bursts: Vec<Burst>,
    pub clips: ClipBank,
    rng: Rng,
    /// Enemies seen alive on the board, to spot the moment one dies.
    live_enemies: Vec<(String, String, Axial, i32)>,
    pub corpses: Vec<Corpse>,
    flinches: Vec<Flinch>,
    last_swing: Option<Swing>,
    pub ink_drops: Vec<InkDrop>,
    /// Recent defender hits, used to start Clare's yoki release.
    yoki_hits: Vec<(String, i32, f32, bool)>,
}

impl Default for Fx {
    fn default() -> Self {
        Self {
            time: 0.0,
            wall: 0.0,
            wipe: 0.0,
            glides: Vec::new(),
            seen: Vec::new(),
            punch: None,
            strike_gate: None,
            deferred: Vec::new(),
            telegraphed: None,
            splash: None,
            trauma: 0.0,
            hitstop: 0.0,
            flash: 0.0,
            hitstop_pose_t: None,
            particles: Vec::new(),
            sprays: Vec::new(),
            floaters: Vec::new(),
            bursts: Vec::new(),
            clips: ClipBank::default(),
            rng: Rng::new(0xC1A4_0001),
            live_enemies: Vec::new(),
            corpses: Vec::new(),
            flinches: Vec::new(),
            last_swing: None,
            ink_drops: Vec::new(),
            yoki_hits: Vec::new(),
        }
    }
}

impl Fx {
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.08);
        if let Some(s) = self.splash.as_mut() {
            s.life -= dt;
        }
        self.splash = self.splash.filter(|s| s.life > 0.0);
        let sim = if self.hitstop > 0.0 {
            if self.hitstop_pose_t.is_none() {
                self.hitstop_pose_t = Some(self.time);
            }
            self.hitstop = (self.hitstop - dt).max(0.0);
            if self.hitstop <= 0.0 {
                self.hitstop_pose_t = None;
            }
            dt * 0.15
        } else {
            self.hitstop_pose_t = None;
            dt
        };
        self.time += sim;
        self.wall += dt;
        // Hold a fresh corpse at the start of its stagger while the kill
        // splash (the kill cut-in) covers the board, so the sequence only
        // starts once the cut-in ends and the stagger is visible.
        if self.splash.is_some_and(|s| s.kill) {
            for c in &mut self.corpses {
                if self.wall - c.t0 < DEATH_STAGGER {
                    c.t0 = self.wall;
                }
            }
        }
        for c in &mut self.corpses {
            c.resolve_cut(self.time);
        }
        let wall = self.wall;
        let mut bursts = Vec::new();
        // Purple-black yoma ink bursting from the seam as the halves part.
        let mut seams = Vec::new();
        for c in &mut self.corpses {
            if !c.seam_done && wall - c.t0 >= DEATH_STAGGER {
                c.seam_done = true;
                seams.push((c.hex, c.cut));
            }
        }
        for (hex, dir) in seams {
            self.emit_seam_spray(hex, dir);
        }
        for d in &mut self.ink_drops {
            d.age += dt;
        }
        self.ink_drops.retain(|d| d.age < d.life);
        // Kill plates fade out as the stagger begins.
        let stagger_started = self.corpses.iter().any(|c| wall - c.t0 > 0.02);
        if stagger_started {
            for f in &mut self.floaters {
                if f.kill {
                    f.fade = (f.fade - dt / 0.10).max(0.0);
                }
            }
        }
        for c in &mut self.corpses {
            if !c.burst_done && wall - c.t0 >= DEATH_STAGGER + DEATH_APART + DEATH_SPLIT * 0.6 {
                c.burst_done = true;
                bursts.push((c.screen, c.hex, c.cut, matches!(c.template_id.as_str(), "yoma" | "yoma_stretch")));
            }
        }
        for ([x, y], hex, dir, yoma) in bursts {
            if yoma {
                self.emit_yoma_ink(hex, dir, 10, 0, 0.75);
            } else {
                self.emit_blood_ink_spray(x, y - 0.03, 30, true);
            }
            self.emit_dust(x, y + 0.02);
        }
        self.corpses.retain(|c| wall - c.t0 < DEATH_TOTAL);
        self.flinches.retain(|f| wall - f.t0 < FLINCH_TIME);
        self.wipe = (self.wipe - dt).max(0.0);
        // The swing's frame is over: later emits are not part of its strike.
        self.strike_gate = None;
        let now = self.time;
        let mut due = Vec::new();
        self.deferred.retain(|(at, d)| {
            if *at <= now {
                due.push(d.clone());
                false
            } else {
                true
            }
        });
        for d in due {
            match d {
                Deferred::Hit { x, y, dmg, kind } => self.emit_hit(x, y, dmg, &kind),
                Deferred::Outcome { x, y, kind, dmg } => self.emit_outcome(x, y, &kind, dmg),
                Deferred::Clip { unit, clip } => self.clips.play(&unit, clip, now),
            }
        }
        if self.punch.is_some_and(|p| self.wall - p.t0 >= PUNCH_IN + PUNCH_OUT) {
            self.punch = None;
        }
        self.glides.retain(|g| now - g.t0 < GLIDE_TIME);
        self.trauma = (self.trauma - sim * 1.8).max(0.0);
        self.flash = (self.flash - sim * 4.5).max(0.0);
        for p in &mut self.particles {
            p.x += p.vx * sim;
            p.y += p.vy * sim;
            p.vy -= 0.12 * sim;
            p.life -= sim;
        }
        self.particles.retain(|p| p.life > 0.0);
        if self.particles.len() > 80 {
            self.particles.drain(0..self.particles.len() - 80);
        }
        // Blood / ink spray streaks advance on wall time so they burst cleanly
        // even during the brief visual impact hit-stop.
        let spray_dt = if self.hitstop > 0.0 { dt * 0.35 } else { dt };
        for s in &mut self.sprays {
            s.x += s.vx * spray_dt;
            s.y += s.vy * spray_dt;
            s.vx *= (1.0 - 2.6 * spray_dt).max(0.0);
            s.vy = s.vy * (1.0 - 1.8 * spray_dt).max(0.0) + 0.55 * spray_dt;
            s.life -= spray_dt;
        }
        self.sprays.retain(|s| s.life > 0.0);
        if self.sprays.len() > 140 {
            self.sprays.drain(0..self.sprays.len() - 140);
        }
        for f in &mut self.floaters {
            f.y += f.vy * sim;
            f.life -= sim;
        }
        self.floaters.retain(|f| f.life > 0.0);
        for b in &mut self.bursts {
            b.life -= sim;
        }
        self.bursts.retain(|b| b.life > 0.0);
        self.clips.tick(self.time);
    }

    pub fn shake(&self, w: f32, h: f32) -> [f32; 2] {
        let t = self.trauma.clamp(0.0, 1.0);
        let mag = t * t;
        if mag < 0.002 {
            return [0.0, 0.0];
        }
        // Wall-clock noise so the camera still shudders through a hit-stop.
        let t = self.wall;
        let n1 = ((t * 37.1).sin() * 0.6 + (t * 53.7).sin() * 0.4) * mag;
        let n2 = ((t * 41.9).cos() * 0.6 + (t * 29.3).sin() * 0.4) * mag;
        [n1 * w * SHAKE_X, n2 * h * SHAKE_Y]
    }

    pub fn add_trauma(&mut self, v: f32) {
        self.trauma = (self.trauma + v).clamp(0.0, 1.0);
    }

    pub fn emit_dust(&mut self, x: f32, y: f32) {
        for _ in 0..4 {
            self.spawn_p(
                x,
                y,
                0.04,
                "kenney/fx/dust.png",
                [0.48, 0.42, 0.34, 0.85],
                0.45,
            );
        }
    }

    pub fn emit_step(&mut self, x: f32, y: f32) {
        self.emit_dust(x, y + 0.02);
        self.spawn_burst(
            x,
            y + 0.03,
            0.05,
            "kenney/fx/dust.png",
            [0.42, 0.38, 0.30, 0.7],
            0.28,
        );
    }

    pub fn emit_hit(&mut self, x: f32, y: f32, dmg: i32, kind: &str) {
        // Everything a swing emits on its own frame lands at contact, the
        // "windup" streak included: it is the blade's trail at the target, so
        // drawing it during the draw-back would show the cut before the blade
        // moves. Intended, and covered by cut_contact_waits_for_the_windup.
        if let Some(at) = self.strike_gate {
            self.deferred.push((at, Deferred::Hit { x, y, dmg, kind: kind.to_string() }));
            return;
        }
        let (sprite, tint, trauma, flash) = match kind {
            "miss" => (
                "kenney/fx/twirl.png",
                [0.55, 0.55, 0.6, 0.7],
                0.08,
                0.0,
            ),
            "block" => (
                "kenney/fx/circle.png",
                [0.72, 0.7, 0.62, 0.9],
                0.22,
                0.08,
            ),
            "death" => (
                "kenney/fx/smoke.png",
                [0.35, 0.28, 0.24, 0.95],
                0.72,
                0.22,
            ),
            // The swing streak at the target: a light kick, the hit itself shakes.
            "windup" => (
                "kenney/fx/slash.png",
                [0.82, 0.18, 0.14, 0.55],
                0.12,
                0.08,
            ),
            _ => (
                "kenney/fx/slash.png",
                [0.82, 0.18, 0.14, 0.7],
                0.42,
                0.16,
            ),
        };
        self.add_trauma(trauma);
        self.flash = (self.flash + flash).min(0.45);
        if kind == "death" {
            // Death events land just before their SOLID outcome line.
            self.splash = Some(Splash { x, y, life: SPLASH_LIFE, kill: true });
        }
        if kind == "hit" || kind == "death" {
            let stop = if kind == "death" { HITSTOP_KILL } else { HITSTOP_HIT };
            self.hitstop = self.hitstop.max(stop);
            self.push_camera(x, y, if kind == "death" { PUNCH_KILL } else { PUNCH_HIT });
        }
        // Smaller, shorter bursts so the bodies read through the impact.
        self.spawn_burst(x, y, if kind == "death" { 0.12 } else { 0.08 }, sprite, tint, 0.24);
        if kind == "hit" || kind == "death" {
            self.spawn_burst(
                x + 0.01,
                y,
                0.07,
                "kenney/fx/slash2.png",
                [0.9, 0.85, 0.78, 0.6],
                0.16,
            );
            for _ in 0..6 {
                self.spawn_p(x, y, 0.035, "kenney/fx/spark.png", [0.92, 0.55, 0.28, 0.95], 0.4);
            }
            self.emit_blood_ink_spray(x, y, if kind == "death" { 24 } else { 14 }, kind == "death");
        }
        if kind == "block" {
            self.emit_steel_sparks(x, y, 8);
        }
        if kind == "death" {
            for _ in 0..10 {
                self.spawn_p(x, y, 0.06, "kenney/fx/smoke.png", [0.28, 0.24, 0.22, 0.8], 0.7);
            }
            self.spawn_burst(x, y, 0.14, "kenney/fx/scorch.png", [0.2, 0.08, 0.06, 0.7], 0.8);
        }
        let _ = dmg; // outcome words come from emit_outcome (not HP soup)
    }

    /// Discrete hit-table readout: MISS / GLANCE / BLOCKED / SOLID (plated).
    pub fn emit_outcome(&mut self, x: f32, y: f32, kind: &str, dmg: i32) {
        if let Some(at) = self.strike_gate {
            self.deferred.push((at, Deferred::Outcome { x, y, kind: kind.to_string(), dmg }));
            return;
        }
        let (text, tint, life) = match kind {
            "miss" => (
                "MISS".to_string(),
                [0.92, 0.90, 0.78, 1.0],
                1.7,
            ),
            "glance" => (
                if dmg > 0 {
                    format!("GLANCE {dmg}")
                } else {
                    "GLANCE".into()
                },
                [0.82, 0.78, 0.55, 1.0],
                1.25,
            ),
            "blocked" | "block" => (
                if dmg > 0 {
                    format!("BLOCKED {dmg}")
                } else {
                    "BLOCKED".into()
                },
                [0.72, 0.78, 0.88, 1.0],
                1.3,
            ),
            "solid" | "hit" | "death" => (
                if dmg > 0 {
                    format!("SOLID {dmg}")
                } else {
                    "SOLID".into()
                },
                [0.95, 0.55, 0.28, 1.0],
                1.35,
            ),
            _ => return,
        };
        // Keep the kill flag from this same beat's death event.
        // SOLID is the crit tier. The outcome has no defender id, so match it
        // to the latest flinch with the same damage from this beat.
        if matches!(kind, "solid" | "hit" | "death") && dmg > 0 {
            if let Some(hit) = self
                .yoki_hits
                .iter_mut()
                .rev()
                .find(|(_, hd, t0, _)| *hd == dmg && (self.wall - *t0).abs() < 0.8)
            {
                hit.3 = true;
            }
        }
        let kill = kind == "death"
            || self.splash.is_some_and(|s| s.kill && s.life >= SPLASH_LIFE - 1e-4);
        if matches!(kind, "solid" | "hit" | "death") {
            self.splash = Some(Splash { x, y, life: SPLASH_LIFE, kill });
            // Crit punch: a SOLID lands harder than a plain hit.
            self.add_trauma(SOLID_TRAUMA);
            self.hitstop = self.hitstop.max(HITSTOP_SOLID);
            self.push_camera(x, y, PUNCH_SOLID);
            self.emit_blood_ink_spray(x, y, if kill { 22 } else { 16 }, true);
        }
        // A killing blow's plate sits well above the body so the stagger
        // and split underneath stay visible.
        let lift = if kill { KILL_PLATE_LIFT } else { 0.0 };
        self.floaters.push(Floater {
            x: x - 0.03,
            y: y - 0.05 - lift,
            vy: if kind == "miss" { -0.035 } else { -0.05 },
            life,
            max: life,
            text,
            tint,
            plate: true,
            kill,
            fade: 1.0,
            outcome: true,
            anchor: Default::default(),
        });
    }

    /// Silver Quicksword burst (Flash clip companion).
    pub fn emit_flash_burst(&mut self, x: f32, y: f32) {
        self.spawn_burst(x, y, 0.14, "kenney/fx/light.png", [0.85, 0.90, 0.98, 0.85], 0.28);
        self.spawn_burst(x, y, 0.10, "kenney/fx/slash.png", [0.78, 0.82, 0.92, 0.9], 0.22);
        for _ in 0..8 {
            self.spawn_p(x, y, 0.03, "kenney/fx/spark.png", [0.88, 0.92, 1.0, 0.95], 0.35);
        }
        self.flash = (self.flash + 0.22).min(0.5);
        self.add_trauma(0.18);
        self.hitstop = self.hitstop.max(0.04);
    }

    pub fn emit_raise(&mut self, x: f32, y: f32) {
        self.spawn_burst(x, y, 0.14, "kenney/fx/magic.png", [0.62, 0.16, 0.22, 0.9], 0.45);
        self.spawn_burst(x, y, 0.1, "kenney/fx/light.png", [0.85, 0.55, 0.4, 0.55], 0.3);
        for _ in 0..6 {
            self.spawn_p(x, y, 0.04, "kenney/fx/star.png", [0.78, 0.28, 0.32, 0.9], 0.55);
        }
        self.add_trauma(0.12);
    }

    pub fn emit_guard(&mut self, x: f32, y: f32) {
        self.spawn_burst(x, y, 0.12, "kenney/fx/circle.png", [0.7, 0.68, 0.55, 0.8], 0.4);
        self.add_trauma(0.08);
    }

    pub fn emit_heal(&mut self, x: f32, y: f32, n: i32) {
        self.spawn_burst(x, y, 0.1, "kenney/fx/light.png", [0.45, 0.7, 0.4, 0.7], 0.4);
        self.floaters.push(Floater {
            x,
            y: y - 0.03,
            vy: -0.1,
            life: 0.7,
            max: 0.7,
            text: format!("+{n}"),
            tint: [0.55, 0.82, 0.45, 1.0],
            plate: false,
            kill: false,
            fade: 1.0,
            outcome: false,
            anchor: Default::default(),
        });
    }

    pub fn emit_win(&mut self) {
        for _ in 0..18 {
            let x = 0.2 + self.rng.next_f32() * 0.6;
            let y = 0.3 + self.rng.next_f32() * 0.4;
            self.spawn_p(x, y, 0.05, "kenney/fx/star.png", [0.82, 0.7, 0.42, 0.9], 1.1);
        }
        self.flash = 0.2;
    }

    pub fn emit_mote(&mut self, x: f32, y: f32) {
        if self.particles.len() > 40 {
            return;
        }
        self.spawn_p(
            x,
            y,
            0.02,
            "kenney/fx/dust.png",
            [0.55, 0.48, 0.38, 0.35],
            2.4,
        );
    }

    /// On-screen prompt line (far-pin, rest, Esc confirm). Slow rise, ~2s.
    pub fn emit_hint(&mut self, x: f32, y: f32, text: impl Into<String>) {
        self.floaters.push(Floater {
            x,
            y,
            vy: -0.025,
            life: 2.2,
            max: 2.2,
            text: text.into(),
            tint: [0.95, 0.88, 0.62, 1.0],
            plate: true,
            kill: false,
            fade: 1.0,
            outcome: false,
            anchor: Default::default(),
        });
    }

    fn spawn_p(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        sprite: &'static str,
        tint: [f32; 4],
        life: f32,
    ) {
        let a = self.rng.next_f32() * std::f32::consts::TAU;
        let s = 0.04 + self.rng.next_f32() * 0.12;
        self.particles.push(Particle {
            x: x + (self.rng.next_f32() - 0.5) * 0.02,
            y: y + (self.rng.next_f32() - 0.5) * 0.02,
            vx: a.cos() * s,
            vy: a.sin() * s * 0.6 - 0.04,
            life,
            max: life,
            size: size * (0.7 + self.rng.next_f32() * 0.6),
            sprite,
            tint,
        });
    }

    fn spawn_burst(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        sprite: &'static str,
        tint: [f32; 4],
        life: f32,
    ) {
        self.bursts.push(Burst {
            x,
            y,
            life,
            max: life,
            size,
            sprite,
            tint,
        });
    }

    pub fn play_clip(&mut self, unit: &str, clip: FightClip) {
        match clip {
            FightClip::Slash => {
                // Only the enemy resolve that follows its own armed telegraph
                // skips the windup; a player's back-to-back Cuts both wind up.
                let replay = self.telegraphed.as_deref() == Some(unit);
                if replay {
                    self.telegraphed = None;
                    // Already wound up during the telegraph: start at contact.
                    self.clips.play(unit, clip, self.time - STRIKE_WINDUP);
                } else {
                    self.clips.play(unit, clip, self.time);
                    self.strike_gate = Some(self.time + STRIKE_WINDUP);
                }
                let t0 = if replay { self.time - STRIKE_WINDUP } else { self.time };
                self.last_swing = Some(Swing {
                    clip,
                    t0,
                    dur: clip.duration(),
                    impact: t0 + STRIKE_WINDUP,
                    enemy: self.live_enemies.iter().any(|e| e.0 == unit),
                });
            }
            FightClip::Flash => {
                self.clips.play(unit, clip, self.time);
                self.last_swing = Some(Swing {
                    clip,
                    t0: self.time,
                    dur: clip.duration(),
                    impact: self.time,
                    enemy: self.live_enemies.iter().any(|e| e.0 == unit),
                });
            }
            FightClip::Hurt if self.strike_gate.is_some() => {
                let at = self.strike_gate.unwrap_or(self.time);
                self.deferred.push((at, Deferred::Clip { unit: unit.to_string(), clip }));
            }
            _ => self.clips.play(unit, clip, self.time),
        }
    }

    /// Follow the board's live units; a changed hex starts an eased glide
    /// from the old cell. Unknown units (a new fight, a load) just appear.
    pub fn track_units<'a>(&mut self, units: impl Iterator<Item = (&'a str, Axial)>) {
        let mut next = Vec::new();
        for (id, hex) in units {
            if let Some((_, old)) = self.seen.iter().find(|(u, _)| u == id) {
                let (dq, dr) = (hex.q - old.q, hex.r - old.r);
                let dist = (dq.abs() + dr.abs() + (dq + dr).abs()) / 2;
                if dist > 0 && dist <= GLIDE_MAX_HEXES {
                    self.glides.retain(|g| g.unit != id);
                    self.glides.push(Glide { unit: id.to_string(), from: *old, to: hex, t0: self.time });
                }
            }
            next.push((id.to_string(), hex));
        }
        self.seen = next;
    }

    /// Drop board tracking (off the combat screen).
    pub fn forget_units(&mut self) {
        self.seen.clear();
        self.glides.clear();
        self.live_enemies.clear();
        self.corpses.clear();
        self.flinches.clear();
        self.last_swing = None;
        self.ink_drops.clear();
        self.yoki_hits.clear();
    }

    /// Spot enemies that just died and start their render-only death.
    /// units: (id, template, side enemy?, dead, core hex, facing).
    pub fn note_deaths<'a>(
        &mut self,
        units: impl Iterator<Item = (&'a str, &'a str, bool, bool, Axial, i32)>,
    ) {
        let mut live = Vec::new();
        for (id, template, enemy, dead, hex, facing) in units {
            if !enemy {
                continue;
            }
            if !dead {
                live.push((id.to_string(), template.to_string(), hex, facing));
                continue;
            }
            if let Some((_, t, h, f)) = self.live_enemies.iter().find(|e| e.0 == id) {
                if !self.corpses.iter().any(|c| c.id == id) {
                    let screen = [0.5, 0.5];
                    let flinch = self.flinches.iter().find(|f| f.id == id);
                    let cut = flinch.map(|f| f.dir).unwrap_or([0.0, 1.0]);
                    let mut corpse = Corpse {
                        id: id.to_string(),
                        template_id: t.clone(),
                        hex: *h,
                        facing: *f,
                        t0: self.wall,
                        screen,
                        burst_done: false,
                        cut,
                        cut_tangent: default_cut_tangent(cut),
                        pending_swing: flinch.and_then(|f| f.swing),
                        seam_done: false,
                    };
                    corpse.resolve_cut(self.time);
                    self.corpses.push(corpse);
                }
            }
        }
        self.live_enemies = live;
    }

    /// Place a fresh corpse's burst at its screen position.
    pub fn set_corpse_screen(&mut self, id: &str, p: [f32; 2]) {
        if let Some(c) = self.corpses.iter_mut().find(|c| c.id == id) {
            c.screen = p;
        }
    }

    /// Start a directional flinch on a defender, pushed along dir (world XZ,
    /// unyawed) and scaled by damage.
    pub fn note_flinch(&mut self, id: &str, dir: [f32; 2], dmg: i32) {
        let l = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
        let dir = if l > 1e-4 { [dir[0] / l, dir[1] / l] } else { [0.0, -1.0] };
        let amp = 0.12 + 0.30 * (dmg.max(0) as f32 / 24.0).min(1.0);
        self.flinches.retain(|f| f.id != id);
        let swing = self
            .last_swing
            .filter(|s| self.time - s.t0 <= s.dur + STRIKE_WINDUP);
        self.flinches.push(Flinch { id: id.to_string(), dir, amp, t0: self.wall, swing });
        // Keep earlier hits until they expire so a small follow-up hit does not
        // cut short an active release.
        self.yoki_hits.retain(|(_, _, t0, _)| self.wall - *t0 < YOKI_LIFE);
        self.yoki_hits.push((id.to_string(), dmg.max(0), self.wall, false));
    }

    /// Current flinch offset (world XZ, unyawed) and lean amount for a unit.
    pub fn flinch_of(&self, id: &str) -> Option<([f32; 2], f32)> {
        let f = self.flinches.iter().find(|f| f.id == id)?;
        let u = ((self.wall - f.t0) / FLINCH_TIME).clamp(0.0, 1.0);
        // Snap away fast, settle back with a small overshoot.
        let k = if u < 0.25 { ease_out(u / 0.25) } else { (1.0 - (u - 0.25) / 0.75) * (1.0 - 0.35 * ((u - 0.25) * 9.0).sin()) };
        Some(([f.dir[0] * f.amp * k, f.dir[1] * f.amp * k], k * f.amp))
    }

    /// Active glide for a unit: (from, to, eased progress, raw progress).
    pub fn glide_of(&self, unit: &str) -> Option<(Axial, Axial, f32, f32)> {
        let g = self.glides.iter().find(|g| g.unit == unit)?;
        let u = ((self.time - g.t0) / GLIDE_TIME).clamp(0.0, 1.0);
        (u < 1.0).then(|| (g.from, g.to, ease_in_out(u), u))
    }

    /// Which enemy has a claw telegraph armed right now (Game::tick feeds it
    /// from enemy_tell before the tell resolves).
    pub fn note_telegraph(&mut self, unit: Option<&str>) {
        self.telegraphed = unit.map(str::to_string);
    }

    /// Drop any strike still waiting for contact (combat ended mid-windup):
    /// nothing fires late on the next screen.
    pub fn drop_strikes(&mut self) {
        self.deferred.clear();
        self.strike_gate = None;
        self.telegraphed = None;
        self.punch = None;
    }

    /// Effects still waiting for a swing's contact.
    pub fn pending_strikes(&self) -> usize {
        self.deferred.len()
    }

    fn push_camera(&mut self, x: f32, y: f32, amt: f32) {
        // A stronger hit inside a live push takes it over; weaker ones don't restart it.
        if let Some(p) = self.punch {
            if self.wall - p.t0 < PUNCH_IN + PUNCH_OUT && p.amt >= amt {
                return;
            }
        }
        self.punch = Some(Punch { x, y, amt, t0: self.wall });
    }

    /// Current push-in: hit point and zoom gain (quick ease-out in, eased back).
    pub fn punch_now(&self) -> Option<(f32, f32, f32)> {
        let p = self.punch?;
        let t = self.wall - p.t0;
        let k = if t < PUNCH_IN {
            ease_out(t / PUNCH_IN)
        } else {
            1.0 - ease_in_out((t - PUNCH_IN) / PUNCH_OUT)
        };
        (k > 0.0).then_some((p.x, p.y, p.amt * k))
    }

    pub fn start_wipe(&mut self) {
        self.wipe = WIPE_TIME;
    }

    /// Purple-black ink welling out of the cut seam as the halves part.
    pub fn emit_seam_spray(&mut self, hex: Axial, dir: [f32; 2]) {
        self.emit_yoma_ink(hex, dir, 22, 7, 1.0);
    }

    fn emit_yoma_ink(&mut self, hex: Axial, dir: [f32; 2], count: usize, landing: usize, scale: f32) {
        for i in 0..count + landing {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let r0 = self.rng.next_f32();
            let r1 = self.rng.next_f32();
            let r2 = self.rng.next_f32();
            let start = [(r2 - 0.5) * 0.018, -0.035 + (r0 - 0.5) * 0.018];
            let lands = i >= count;
            let drop = if lands {
                let k = (i - count) as f32;
                // Spread the landing spots around the front and sides of the tile.
                let spread = if landing > 1 { k / (landing - 1) as f32 } else { 0.5 };
                let ang = 0.12 + spread * (std::f32::consts::PI - 0.24) + (r0 - 0.5) * 0.18;
                let reach = 0.055 + r1 * 0.045;
                let flight = 0.25 + r2 * 0.25;
                InkDrop {
                    hex,
                    start,
                    end: [ang.cos() * reach * 1.25 + dir[0] * 0.008, 0.012 + ang.sin() * reach * 0.65],
                    age: 0.0,
                    flight,
                    life: flight + INK_GROUND_LIFE,
                    len: 0.022,
                    thick: 0.010 + r0 * 0.009,
                    lands: true,
                    dark: i % 3 != 1,
                    arc: 0.035 + r1 * 0.045,
                }
            } else {
                let ang = -std::f32::consts::FRAC_PI_2 + side * (0.35 + r0 * 1.25);
                let reach = (0.045 + r1 * 0.085) * scale;
                let flight = 0.42 + r2 * 0.28;
                InkDrop {
                    hex,
                    start,
                    end: [start[0] + ang.cos() * reach * 0.85, start[1] + ang.sin() * reach * 0.72 + 0.035],
                    age: 0.0,
                    flight,
                    life: flight,
                    len: (0.010 + r0 * 0.010) * scale,
                    thick: (0.0085 + r1 * 0.0075) * scale,
                    lands: false,
                    dark: i % 3 != 0,
                    arc: 0.012 + r2 * 0.018,
                }
            };
            self.ink_drops.push(drop);
        }
        if self.ink_drops.len() > 160 {
            let extra = self.ink_drops.len() - 160;
            self.ink_drops.drain(0..extra);
        }
    }

    /// Ink cover left on screen: 1 = fully inked, 0 = revealed.
    pub fn wipe_cover(&self) -> f32 {
        if self.wipe <= 0.0 {
            return 0.0;
        }
        1.0 - ease_in_out(1.0 - self.wipe / WIPE_TIME)
    }

    /// Render-only animation clock: freezes on the impact frame during
    /// hit-stop without altering combat rules or simulation timing.
    pub fn visual_time(&self) -> f32 {
        self.hitstop_pose_t.unwrap_or(self.time)
    }

    pub fn clip_of(&self, unit: &str) -> (FightClip, f32) {
        self.clips.of(unit, self.time)
    }

    /// Render-only clip sample: holds the exact impact pose during hit-stop.
    pub fn clip_of_visual(&self, unit: &str) -> (FightClip, f32) {
        self.clips.of(unit, self.visual_time())
    }

    /// Directional blood & gothic-ink spray burst on impact (C1/C4 style).
    pub fn emit_blood_ink_spray(&mut self, x: f32, y: f32, count: usize, heavy: bool) {
        let base_ang = -0.55 + (self.rng.next_f32() - 0.5) * 0.6;
        for i in 0..count {
            // Mix a focused directional spray fan (70%) with radial droplets (30%).
            let ang = if i * 10 < count * 7 {
                base_ang + (self.rng.next_f32() - 0.5) * 1.35
            } else {
                self.rng.next_f32() * std::f32::consts::TAU
            };
            let spd = (0.18 + self.rng.next_f32() * 0.42) * if heavy { 1.25 } else { 1.0 };
            let ink = i % 3 == 0;
            let tint = if ink {
                [0.03, 0.025, 0.04, 0.92]
            } else if i % 4 == 1 {
                [0.58, 0.03, 0.04, 0.95]
            } else {
                [0.84, 0.06, 0.06, 0.95]
            };
            let max = 0.22 + self.rng.next_f32() * 0.22;
            let len = (0.018 + self.rng.next_f32() * 0.034) * if heavy { 1.25 } else { 1.0 };
            let thick = if ink { 0.0045 } else { 0.0038 } * if heavy { 1.2 } else { 1.0 };
            self.sprays.push(Spray {
                x,
                y,
                vx: ang.cos() * spd * 0.72,
                vy: ang.sin() * spd - 0.08,
                life: max,
                max,
                len,
                thick,
                tint,
            });
        }
    }

    /// Bright silver-steel clash sparks on a blocked strike.
    pub fn emit_steel_sparks(&mut self, x: f32, y: f32, count: usize) {
        for _ in 0..count {
            let ang = self.rng.next_f32() * std::f32::consts::TAU;
            let spd = 0.22 + self.rng.next_f32() * 0.34;
            let max = 0.16 + self.rng.next_f32() * 0.14;
            self.sprays.push(Spray {
                x,
                y,
                vx: ang.cos() * spd * 0.75,
                vy: ang.sin() * spd - 0.05,
                life: max,
                max,
                len: 0.022 + self.rng.next_f32() * 0.020,
                thick: 0.0028,
                tint: [0.92, 0.95, 1.0, 0.95],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_floaters_stay_on_screen_at_every_size() {
        for (w, h) in [(390.0, 844.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            crate::font::set_screen(w, h);
            let mut fx = Fx::default();
            fx.emit_hint(0.97, 0.4, "THE YOMA SLIPS PAST THE RUINS TOWARD THE WELL");
            fx.emit_hint(-0.2, 0.5, "WALK CLOSER");
            fx.emit_outcome(0.99, 0.5, "glance", 3);
            fx.emit_heal(0.995, 0.6, 12);
            for f in fx.floaters.iter_mut() {
                for life in [f.max, 0.0] {
                    f.life = life;
                    let [x, _, pw, _] = f.plate_rect();
                    let tx = f.draw_x();
                    let tw = crate::font::text_w(&f.text, f.glyph_h());
                    assert!(x >= 0.0 && x + pw <= 1.0, "{w}x{h} {:?} plate {x}+{pw}", f.text);
                    assert!(tx >= 0.0 && tx + tw <= 1.0, "{w}x{h} {:?} text {tx}+{tw}", f.text);
                }
            }
            let mid = Floater { x: 0.4, y: 0.5, vy: 0.0, life: 1.0, max: 1.0, text: "OK".into(), tint: [1.0; 4], plate: false, kill: false, fade: 1.0, outcome: false, anchor: Default::default() };
            assert_eq!(mid.draw_x(), 0.4, "short centred floaters do not move");
        }
        crate::font::set_screen(1280.0, 800.0);
    }

    #[test]
    fn hitstop_freezes_visual_time_without_stopping_wall_clock() {
        let mut fx = Fx::default();
        fx.play_clip("clare", FightClip::Slash);
        fx.tick(0.10);
        fx.emit_hit(0.5, 0.5, 10, "hit");
        assert!(fx.hitstop > 0.0);
        let wall0 = fx.wall;
        fx.tick(0.016);
        let frozen = fx.visual_time();
        fx.tick(0.016);
        assert!((fx.visual_time() - frozen).abs() < 1e-6, "visual_time freezes during hitstop");
        assert!(fx.wall > wall0 + 0.03, "wall clock keeps advancing for shake");
        // After hitstop expires, visual_time resumes matching time.
        fx.tick(0.08);
        fx.tick(0.08);
        assert_eq!(fx.hitstop, 0.0);
        assert!((fx.visual_time() - fx.time).abs() < 1e-6);
    }

    #[test]
    fn hit_and_crit_emit_directional_blood_and_ink_sprays() {
        let mut fx = Fx::default();
        fx.emit_hit(0.5, 0.5, 8, "hit");
        assert!(fx.sprays.len() >= 10, "hit emits sprays: {}", fx.sprays.len());
        let has_ink = fx.sprays.iter().any(|s| s.tint[0] < 0.1 && s.tint[1] < 0.1);
        let has_blood = fx.sprays.iter().any(|s| s.tint[0] > 0.5 && s.tint[1] < 0.15);
        assert!(has_ink && has_blood, "spray mixes ink and crimson blood");
        let n0 = fx.sprays.len();
        fx.emit_outcome(0.5, 0.5, "solid", 14);
        assert!(fx.sprays.len() > n0, "crit adds extra spray burst");
    }

    #[test]
    fn trauma_decays() {
        let mut fx = Fx::default();
        fx.add_trauma(0.8);
        fx.tick(0.5);
        assert!(fx.trauma < 0.8);
        assert!(fx.trauma > 0.0);
    }

    #[test]
    fn hit_spawns_feedback() {
        let mut fx = Fx::default();
        fx.emit_hit(0.5, 0.5, 12, "hit");
        assert!(!fx.particles.is_empty());
        assert!(fx.trauma > 0.0);
        fx.emit_outcome(0.5, 0.5, "solid", 12);
        assert!(fx.floaters.iter().any(|f| f.text.starts_with("SOLID") && f.plate));
    }

    #[test]
    fn hint_requests_ink_plate() {
        let mut fx = Fx::default();
        fx.emit_hint(0.4, 0.5, "WALK CLOSER");
        assert!(fx.floaters.iter().all(|f| f.plate));
        fx.emit_hit(0.5, 0.5, 4, "hit");
        // Hit VFX no longer dumps raw HP digits; outcomes are plated words.
        assert!(fx.floaters.iter().all(|f| f.plate));
    }

    #[test]
    fn outcome_floaters_are_plated_words() {
        let mut fx = Fx::default();
        fx.emit_outcome(0.4, 0.5, "miss", 0);
        fx.emit_outcome(0.4, 0.5, "glance", 3);
        fx.emit_outcome(0.4, 0.5, "blocked", 2);
        fx.emit_outcome(0.4, 0.5, "solid", 14);
        let texts: Vec<_> = fx.floaters.iter().map(|f| f.text.as_str()).collect();
        assert!(texts.iter().any(|t| *t == "MISS"));
        assert!(texts.iter().any(|t| *t == "GLANCE 3"));
        assert!(texts.iter().any(|t| *t == "BLOCKED 2"));
        assert!(texts.iter().any(|t| *t == "SOLID 14"));
        assert!(fx.floaters.iter().all(|f| f.plate));
        // Miss should linger long enough to read.
        let miss = fx.floaters.iter().find(|f| f.text == "MISS").unwrap();
        assert!(miss.life >= 1.5);
    }

    #[test]
    fn solid_hits_splash_blood_for_a_quarter_second() {
        let mut fx = Fx::default();
        for kind in ["miss", "glance", "blocked"] {
            fx.emit_outcome(0.4, 0.5, kind, 3);
            assert!(fx.splash.is_none(), "{kind} must not splash");
        }
        fx.emit_outcome(0.4, 0.5, "solid", 14);
        let s = fx.splash.expect("SOLID is the crit tier");
        assert_eq!((s.x, s.y, s.frame(), s.kill), (0.4, 0.5, 0, false));
        // Wall-clock: a hitstop (sim at 15%) must not stretch it.
        fx.hitstop = 1.0;
        let mut t = 0.0;
        let mut frames = Vec::new();
        while let Some(s) = fx.splash {
            frames.push(s.frame());
            fx.tick(1.0 / 60.0);
            t += 1.0 / 60.0;
        }
        assert!(t >= 0.2 && t <= 0.3 + 1e-3, "{t}");
        frames.dedup();
        assert_eq!(frames, vec![0, 1, 2]);
    }

    #[test]
    fn only_a_kill_marks_the_splash_for_the_scene_wash() {
        // combat_flow order: the death event's emit_hit, then the SOLID line.
        let mut fx = Fx::default();
        fx.emit_hit(0.3, 0.4, 20, "death");
        fx.emit_outcome(0.3, 0.38, "solid", 20);
        assert!(fx.splash.unwrap().kill);
        // A later plain SOLID (next beat) is not a kill.
        fx.tick(0.1);
        fx.emit_hit(0.6, 0.4, 5, "hit");
        fx.emit_outcome(0.6, 0.38, "solid", 5);
        assert!(!fx.splash.unwrap().kill);
    }

    #[test]
    fn flash_burst_is_silver() {
        let mut fx = Fx::default();
        fx.emit_flash_burst(0.5, 0.5);
        assert!(fx.flash > 0.0);
        assert!(!fx.bursts.is_empty());
        assert!(fx.bursts.iter().any(|b| b.tint[2] > b.tint[0] * 0.9));
    }

    #[test]
    fn clip_plays_then_expires() {
        let mut fx = Fx::default();
        fx.play_clip("clare", FightClip::Slash);
        assert_eq!(fx.clip_of("clare").0, FightClip::Slash);
        fx.time = 1.0;
        fx.clips.tick(fx.time);
        assert_eq!(fx.clip_of("clare").0, FightClip::Idle);
        fx.play_clip("clare", FightClip::Flash);
        assert_eq!(fx.clip_of("clare").0, FightClip::Flash);
    }

    #[test]
    fn cut_contact_waits_for_the_windup() {
        let mut fx = Fx::default();
        fx.play_clip("clare", FightClip::Slash);
        fx.emit_hit(0.5, 0.5, 0, "windup");
        fx.emit_hit(0.5, 0.5, 9, "hit");
        fx.play_clip("yoma", FightClip::Hurt);
        fx.emit_outcome(0.5, 0.5, "solid", 9);
        assert_eq!(fx.trauma, 0.0, "no shake before contact");
        assert!(fx.floaters.is_empty() && fx.hitstop == 0.0);
        assert_eq!(fx.clip_of("yoma").0, FightClip::Idle);
        fx.tick(STRIKE_WINDUP * 0.5);
        assert_eq!(fx.trauma, 0.0);
        fx.tick(STRIKE_WINDUP * 0.6);
        assert!(fx.trauma > 0.5, "hit + SOLID crit shake at contact");
        assert!(fx.hitstop > 0.0 && !fx.floaters.is_empty());
        assert_eq!(fx.clip_of("yoma").0, FightClip::Hurt);
        assert_eq!(fx.clip_of("clare").0, FightClip::Slash);
    }

    #[test]
    fn telegraphed_claw_starts_at_contact_without_delay() {
        let mut fx = Fx::default();
        fx.play_clip("yoma", FightClip::Slash); // telegraph
        fx.tick(0.05);
        fx.note_telegraph(Some("yoma"));
        fx.play_clip("yoma", FightClip::Slash); // resolve
        fx.emit_hit(0.5, 0.5, 4, "hit");
        assert!(fx.trauma > 0.0, "resolve hit is immediate");
        let (_, u) = fx.clip_of("yoma");
        assert!((u - crate::skel::SLASH_CONTACT_U).abs() < 1e-3);
    }

    #[test]
    fn player_double_cut_winds_up_both_times() {
        let mut fx = Fx::default();
        fx.play_clip("clare", FightClip::Slash);
        fx.tick(0.05);
        fx.tick(0.05);
        fx.play_clip("clare", FightClip::Slash);
        fx.emit_hit(0.5, 0.5, 4, "hit");
        assert_eq!(fx.pending_strikes(), 1, "second Cut still waits for contact");
        assert!(fx.clip_of("clare").1 < 0.01);
    }

    #[test]
    fn camera_pushes_in_on_contact_and_eases_back() {
        let mut fx = Fx::default();
        assert!(fx.punch_now().is_none());
        fx.emit_hit(0.4, 0.5, 9, "hit");
        fx.tick(PUNCH_IN);
        let (_, _, hit) = fx.punch_now().expect("push");
        assert!((hit - PUNCH_HIT).abs() < 0.005);
        fx.emit_outcome(0.4, 0.5, "solid", 9);
        fx.tick(PUNCH_IN);
        let (_, _, solid) = fx.punch_now().unwrap();
        assert!(solid > hit && solid <= PUNCH_SOLID + 1e-4, "SOLID pushes harder");
        for _ in 0..8 {
            fx.tick(0.05);
        }
        assert!(fx.punch_now().is_none() && fx.punch.is_none(), "eased back");
        fx.emit_hit(0.4, 0.5, 9, "death");
        fx.tick(PUNCH_IN);
        assert!(fx.punch_now().unwrap().2 > PUNCH_SOLID, "kill pushes hardest");
    }

    #[test]
    fn drop_strikes_discards_a_pending_contact() {
        let mut fx = Fx::default();
        fx.play_clip("clare", FightClip::Slash);
        fx.emit_hit(0.5, 0.5, 9, "hit");
        fx.emit_outcome(0.5, 0.5, "solid", 9);
        assert_eq!(fx.pending_strikes(), 2);
        fx.drop_strikes();
        for _ in 0..4 {
            fx.tick(0.05);
        }
        assert_eq!(fx.trauma, 0.0);
        assert!(fx.floaters.is_empty() && fx.splash.is_none() && fx.punch.is_none());
    }

    #[test]
    fn glide_eases_between_hexes_and_snaps_long_jumps() {
        let mut fx = Fx::default();
        let a = Axial { q: 0, r: 0 };
        let b = Axial { q: 1, r: 0 };
        fx.track_units([("clare", a)].into_iter());
        assert!(fx.glide_of("clare").is_none(), "first sight never glides");
        fx.track_units([("clare", b)].into_iter());
        let (from, to, k, _) = fx.glide_of("clare").expect("glide");
        assert!(from == a && to == b && k == 0.0);
        fx.tick(GLIDE_TIME * 0.25); // under the 0.08 s tick clamp
        let k1 = fx.glide_of("clare").unwrap().2;
        assert!(k1 > 0.0 && k1 < 0.25, "eases in, got {k1}");
        for _ in 0..10 {
            fx.tick(GLIDE_TIME * 0.08);
        }
        assert!(fx.glide_of("clare").is_none());
        fx.track_units([("clare", Axial { q: 9, r: 0 })].into_iter());
        assert!(fx.glide_of("clare").is_none(), "long jumps snap");
        fx.forget_units();
        assert!(fx.glides.is_empty());
    }

    #[test]
    fn shake_decays_and_runs_through_hitstop() {
        let mut fx = Fx::default();
        fx.add_trauma(1.0);
        fx.hitstop = 0.1;
        fx.tick(0.016);
        let a = fx.shake(1000.0, 1000.0);
        fx.tick(0.016);
        let b = fx.shake(1000.0, 1000.0);
        assert!(a != b, "camera keeps shaking while the sim is held");
        assert!(a[0].abs() <= 1000.0 * SHAKE_X + 1e-3);
        for _ in 0..60 {
            fx.tick(0.016);
        }
        assert_eq!(fx.shake(1000.0, 1000.0), [0.0, 0.0]);
    }

    #[test]
    fn wipe_reveals_over_its_time() {
        let mut fx = Fx::default();
        assert_eq!(fx.wipe_cover(), 0.0);
        fx.start_wipe();
        assert!((fx.wipe_cover() - 1.0).abs() < 1e-5);
        fx.hitstop = 1.0; // wall clock: hitstop never stretches the wipe
        for _ in 0..5 {
            fx.tick(WIPE_TIME * 0.1);
        }
        let mid = fx.wipe_cover();
        assert!(mid > 0.3 && mid < 0.7);
        for _ in 0..6 {
            fx.tick(WIPE_TIME * 0.1);
        }
        assert_eq!(fx.wipe_cover(), 0.0);
    }

    #[test]
    fn slash_contact_matches_clip_duration() {
        let c = crate::skel::SLASH_CONTACT_U;
        assert!((c * FightClip::Slash.duration() - STRIKE_WINDUP).abs() < 1e-5);
        assert!(crate::skel::slash_windup(c * 0.9) > 0.95, "blade fully drawn back before contact");
        assert!(crate::skel::slash_windup(c + 0.12) < 0.01, "and gone right after");
        assert!(crate::skel::hurt_recoil(0.12) > 0.99 && crate::skel::hurt_recoil(1.0) < 0.01);
    }
}

#[cfg(test)]
mod death_feel_tests {
    use super::*;

    #[test]
    fn death_runs_stagger_then_split_then_dissolve() {
        let a = death_pose(0.1);
        assert!(a.stagger > 0.0 && a.split == 0.0 && a.dissolve == 0.0);
        let p = death_pose(DEATH_STAGGER + DEATH_APART * 0.5);
        assert!(p.apart > 0.05 && p.split == 0.0 && p.dissolve == 0.0);
        let b = death_pose(DEATH_STAGGER + DEATH_APART + DEATH_SPLIT * 0.5);
        assert!(b.apart == 1.0 && b.split > 0.05 && b.dissolve == 0.0);
        let c = death_pose(DEATH_STAGGER + DEATH_APART + DEATH_SPLIT + 0.5);
        assert!(c.dissolve > 0.4 && c.dissolve < 0.6);
        assert_eq!(death_pose(DEATH_TOTAL + 0.1).dissolve, 1.0);
    }

    #[test]
    fn corpses_start_only_when_a_seen_enemy_dies_and_expire() {
        let mut fx = Fx::default();
        let h = Axial { q: 3, r: 2 };
        fx.note_deaths([("yoma-0", "yoma", true, false, h, 3), ("clare", "clare", false, false, h, 1)].into_iter());
        assert!(fx.corpses.is_empty());
        fx.note_deaths([("yoma-0", "yoma", true, true, h, 3), ("clare", "clare", false, true, h, 1)].into_iter());
        assert_eq!(fx.corpses.len(), 1, "only the enemy leaves a corpse");
        for _ in 0..40 {
            fx.tick(0.05);
        }
        assert!(fx.corpses.is_empty(), "corpse dissolves away");
    }

    #[test]
    fn corpse_cut_follows_the_killers_swing_direction() {
        let mut fx = Fx::default();
        let h = Axial { q: 3, r: 2 };
        fx.note_deaths([("yoma-0", "yoma", true, false, h, 3)].into_iter());
        // Hit from the -x side: the defender flinches toward +x.
        fx.note_flinch("yoma-0", [1.0, 0.0], 9);
        fx.note_deaths([("yoma-0", "yoma", true, true, h, 3)].into_iter());
        let cut = fx.corpses[0].cut;
        assert!((cut[0] - 1.0).abs() < 1e-5 && cut[1].abs() < 1e-5, "{cut:?}");
    }

    #[test]
    fn kill_plate_is_lifted_and_fades_once_the_stagger_starts() {
        let mut fx = Fx::default();
        let h = Axial { q: 3, r: 2 };
        fx.note_deaths([("yoma-0", "yoma", true, false, h, 3)].into_iter());
        fx.emit_hit(0.5, 0.5, 9, "death");
        fx.emit_outcome(0.5, 0.48, "glance", 9);
        let f = fx.floaters.last().unwrap();
        assert!(f.kill && f.text.starts_with("GLANCE"));
        assert!((f.y - (0.48 - 0.05 - KILL_PLATE_LIFT)).abs() < 1e-5);
        fx.note_deaths([("yoma-0", "yoma", true, true, h, 3)].into_iter());
        // Held through the kill splash: plate stays.
        for _ in 0..3 {
            fx.tick(0.05);
        }
        assert_eq!(fx.floaters.last().unwrap().fade, 1.0);
        // Splash over: stagger runs, plate fades.
        for _ in 0..8 {
            fx.tick(0.05);
        }
        assert_eq!(fx.floaters.last().unwrap().fade, 0.0);
    }

    #[test]
    fn flinch_pushes_away_and_scales_with_damage() {
        let mut fx = Fx::default();
        fx.note_flinch("a", [1.0, 0.0], 4);
        fx.note_flinch("b", [0.0, 2.0], 30);
        fx.tick(0.08);
        let (da, _) = fx.flinch_of("a").unwrap();
        let (db, _) = fx.flinch_of("b").unwrap();
        assert!(da[0] > 0.0 && da[1].abs() < 1e-6);
        assert!(db[1] > da[0], "heavier hit flinches farther: {db:?} vs {da:?}");
        for _ in 0..10 {
            fx.tick(0.05);
        }
        assert!(fx.flinch_of("a").is_none());
    }

    fn killed_by(clip: FightClip, dt: f32) -> Fx {
        let mut fx = Fx::default();
        let h = Axial { q: 3, r: 2 };
        fx.note_deaths([("yoma-0", "yoma", true, false, h, 3)].into_iter());
        fx.play_clip("clare", clip);
        fx.note_flinch("yoma-0", [1.0, 0.0], 9);
        fx.note_deaths([("yoma-0", "yoma", true, true, h, 3)].into_iter());
        while fx.time < 0.16 {
            fx.tick(dt);
        }
        fx
    }

    #[test]
    fn cut_tangent_comes_from_each_swings_trail_at_impact() {
        let slash = killed_by(FightClip::Slash, 0.016);
        let flash = killed_by(FightClip::Flash, 0.016);
        let a = slash.corpses[0].cut_tangent;
        let b = flash.corpses[0].cut_tangent;
        assert_eq!(a, swing_world_tangent(FightClip::Slash, crate::skel::SLASH_CONTACT_U, false, [1.0, 0.0]));
        assert_eq!(b, swing_world_tangent(FightClip::Flash, 0.0, false, [1.0, 0.0]));
        let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        assert!(dot < 0.99, "different swings give different cuts: {a:?} {b:?}");
        assert_eq!(a, killed_by(FightClip::Slash, 0.05).corpses[0].cut_tangent);
        assert_eq!(b, killed_by(FightClip::Flash, 0.05).corpses[0].cut_tangent);
    }

    #[test]
    fn trail_tangent_matches_the_drawn_trail() {
        for enemy in [false, true] {
            for s in [0.0_f32, 0.2, 0.4, 0.7, 1.0] {
                let e = 0.001;
                let p0 = trail_point(s - e, trail_reach(enemy));
                let p1 = trail_point(s + e, trail_reach(enemy));
                let t = trail_tangent(s, enemy);
                for k in 0..3 {
                    assert!(((p1[k] - p0[k]) / (2.0 * e) - t[k]).abs() < 0.002);
                }
            }
        }
    }

    #[test]
    fn airborne_ink_drops_are_short_and_round() {
        let mut fx = killed_by(FightClip::Slash, 0.016);
        let mut seen = 0;
        for _ in 0..60 {
            fx.tick(0.025);
            for d in &fx.ink_drops {
                if d.lands && d.age >= d.flight {
                    continue;
                }
                let (width, center) = d.air_blob();
                let total = center + width * 0.5 + width * INK_TAIL * 0.5;
                assert!(width > 0.0);
                assert!(total >= width && total <= 2.5 * width + 1e-6,
                    "drop length {total} for width {width}");
                // Even an oversized stored length is capped when drawn.
                let mut long = *d;
                long.len = 1.0;
                let (w, c) = long.air_blob();
                assert!(c + w * 0.5 + w * INK_TAIL * 0.5 <= 3.0 * w + 1e-6);
                seen += 1;
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn kill_ink_bursts_and_leaves_droplets_that_expire() {
        let mut fx = killed_by(FightClip::Slash, 0.016);
        let mut seen_air = false;
        let mut seen_landed = false;
        for _ in 0..100 {
            fx.tick(0.05);
            seen_air |= fx.ink_drops.iter().any(|d| !d.lands);
            seen_landed |= fx.ink_drops.iter().any(|d| d.lands && d.age >= d.flight && d.age < d.life);
        }
        assert!(seen_air && seen_landed);
        assert!(fx.ink_drops.is_empty());
    }
}

/// Yoki release length, seconds. A big hit is at least 25% of max HP, or a SOLID crit.
pub const YOKI_LIFE: f32 = 1.4;
pub const YOKI_BIG_HIT: f32 = 0.25;

impl Fx {
    /// Strength of Clare's yoki release, 0..1. Triggers when a recorded hit on
    /// `id` is at least 25% of `max_hp`, or when that hit was a SOLID crit.
    /// Rises quickly, flickers, then fades.
    pub fn yoki_release(&self, id: &str, max_hp: i32) -> f32 {
        let thresh = (max_hp.max(1) as f32) * YOKI_BIG_HIT;
        let mut best = 0.0f32;
        for (hid, dmg, t0, crit) in &self.yoki_hits {
            if hid != id || (!*crit && (*dmg as f32) + 1e-3 < thresh) {
                continue;
            }
            let age = self.wall - t0;
            if age < 0.0 || age >= YOKI_LIFE {
                continue;
            }
            let env = if age < 0.08 {
                age / 0.08
            } else if age < 0.85 {
                1.0
            } else {
                1.0 - (age - 0.85) / (YOKI_LIFE - 0.85)
            };
            let flick = 0.92 + 0.08 * (age * 17.0).sin();
            best = best.max((env * flick).clamp(0.0, 1.0));
        }
        best
    }
}

/// Length of the opening eye flare, seconds.
pub const YOKI_FLARE_TIME: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YokiEyes {
    /// Opening flare envelope, 0..1.
    pub flare: f32,
    /// Halo opacity; follows the aura as it fades.
    pub glow: f32,
}

impl Fx {
    /// Deterministic eye effect for the latest active yoki release.
    pub fn yoki_eyes(&self, id: &str, max_hp: i32) -> Option<YokiEyes> {
        let mut latest: Option<f32> = None;
        for (hid, dmg, t0, crit) in &self.yoki_hits {
            if hid != id || (!*crit && (*dmg as f32) + 1e-3 < (max_hp.max(1) as f32) * YOKI_BIG_HIT)
            {
                continue;
            }
            let age = self.wall - t0;
            if age >= 0.0 && age < YOKI_LIFE {
                latest = Some(latest.map_or(age, |a| a.min(age)));
            }
        }
        let age = latest?;
        let flare = if age < 0.06 {
            0.55 + 0.45 * (age / 0.06)
        } else if age < 0.10 {
            1.0
        } else if age < YOKI_FLARE_TIME {
            let k = (age - 0.10) / (YOKI_FLARE_TIME - 0.10);
            1.0 - k * k * (3.0 - 2.0 * k)
        } else {
            0.0
        };
        let aura = self.yoki_release(id, max_hp);
        // The steady halo does not pulse; only match the aura's fade envelope.
        let glow = if age >= 0.85 {
            let mut fade = 0.0f32;
            for (hid, dmg, t0, crit) in &self.yoki_hits {
                if hid != id
                    || (!*crit && (*dmg as f32) + 1e-3 < (max_hp.max(1) as f32) * YOKI_BIG_HIT)
                {
                    continue;
                }
                let a = self.wall - t0;
                if a >= 0.0 && a < YOKI_LIFE {
                    let e = if a < 0.85 {
                        1.0
                    } else {
                        1.0 - (a - 0.85) / (YOKI_LIFE - 0.85)
                    };
                    fade = fade.max(e);
                }
            }
            fade
        } else if age < 0.08 {
            (aura / 0.92).clamp(0.0, 1.0).max(flare)
        } else {
            1.0
        };
        Some(YokiEyes {
            flare,
            glow: glow.clamp(0.0, 1.0),
        })
    }

    /// Whether this unit recently took the given damage (for anchoring banners).
    pub fn recent_hit_matches(&self, id: &str, damage: i32) -> bool {
        self.yoki_hits
            .iter()
            .any(|(hid, dmg, t0, _)| hid == id && *dmg == damage && self.wall - *t0 < 1.7)
    }
}

#[cfg(test)]
mod yoki_release_tests {
    use super::*;

    #[test]
    fn yoki_eyes_flare_settle_and_fade_with_the_release() {
        let mut fx = Fx::default();
        assert_eq!(fx.yoki_eyes("clare", 100), None);
        fx.wall = 1.0;
        fx.note_flinch("clare", [1.0, 0.0], 30);
        fx.wall = 1.06;
        let peak = fx.yoki_eyes("clare", 100).unwrap();
        assert!((peak.flare - 1.0).abs() < 1e-3);
        assert_eq!(fx.yoki_eyes("clare", 100), Some(peak));
        assert_eq!(fx.yoki_eyes("miria", 100), None);
        fx.wall = 1.25;
        let steady = fx.yoki_eyes("clare", 100).unwrap();
        assert_eq!(steady.flare, 0.0);
        assert_eq!(steady.glow, 1.0);
        fx.wall = 2.1;
        let fade = fx.yoki_eyes("clare", 100).unwrap();
        assert!(fade.glow > 0.0 && fade.glow < 1.0);
        assert_eq!(fade.flare, 0.0);
        assert!((fade.glow - (YOKI_LIFE - 1.1) / (YOKI_LIFE - 0.85)).abs() < 1e-3);
        fx.wall = 2.41;
        assert_eq!(fx.yoki_eyes("clare", 100), None);
    }

    #[test]
    fn yoki_release_needs_a_big_hit_or_a_crit_and_fades() {
        let mut fx = Fx::default();
        fx.wall = 1.0;
        fx.note_flinch("clare", [1.0, 0.0], 24);
        fx.emit_outcome(0.5, 0.5, "glance", 24);
        fx.wall = 1.3;
        assert_eq!(fx.yoki_release("clare", 100), 0.0);

        fx.wall = 2.0;
        fx.note_flinch("clare", [1.0, 0.0], 25);
        assert_eq!(fx.yoki_release("clare", 100), 0.0);
        fx.wall = 2.4;
        let peak = fx.yoki_release("clare", 100);
        assert!(peak > 0.6);
        assert_eq!(fx.yoki_release("miria", 100), 0.0);
        fx.note_flinch("clare", [1.0, 0.0], 3);
        assert!((fx.yoki_release("clare", 100) - peak).abs() < 1e-5);
        fx.wall = 3.2;
        let fade = fx.yoki_release("clare", 100);
        assert!(fade > 0.0 && fade < peak);
        fx.wall = 3.4;
        assert_eq!(fx.yoki_release("clare", 100), 0.0);

        fx.wall = 4.0;
        fx.note_flinch("clare", [1.0, 0.0], 10);
        fx.emit_outcome(0.5, 0.5, "solid", 10);
        fx.wall = 4.3;
        assert!(fx.yoki_release("clare", 100) > 0.6, "a small crit also releases yoki");
        fx.forget_units();
        assert_eq!(fx.yoki_release("clare", 100), 0.0);
    }
}
