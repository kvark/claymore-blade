//! Battle setup, turn flow, and helpers.

use super::*;
use crate::catalog::{self, derived, EncounterDef};
use crate::hex::{hex_eq, hex_ring, place_footprint, Axial};
use crate::rng::Rng;

pub fn effect_scale(pa: i32, pd: i32) -> f32 {
    let d = (pa - pd).clamp(-4, 8);
    1.0 + 0.25 * d as f32
}

fn max_ap(stats: &Stats) -> i32 {
    (2 + stats.a / 4).clamp(2, 5)
}

fn find_template(id: &str) -> Option<&'static UnitTemplate> {
    catalog::warrior(id).or_else(|| catalog::enemy(id))
}

pub(crate) fn in_bounds(h: Axial, cols: i32, rows: i32) -> bool {
    h.q >= 0 && h.r >= 0 && h.q < cols && h.r < rows
}

pub fn live_cells(u: &Unit) -> Vec<Axial> {
    let placed = place_footprint(&u.footprint, u.origin, u.facing);
    placed
        .into_iter()
        .enumerate()
        .filter(|(i, _)| {
            u.parts
                .iter()
                .find(|p| p.hex_index == *i)
                .map(|p| p.hp > 0)
                .unwrap_or(true)
        })
        .map(|(_, h)| h)
        .collect()
}

pub fn core_hex(u: &Unit) -> Axial {
    let placed = place_footprint(&u.footprint, u.origin, u.facing);
    placed.get(u.core_index).copied().unwrap_or(u.origin)
}

pub(crate) fn terrain_at(state: &CombatState, h: Axial) -> Terrain {
    state
        .terrain
        .iter()
        .find(|(a, _)| hex_eq(*a, h))
        .map(|(_, t)| *t)
        .unwrap_or(Terrain::Grass)
}

pub(crate) fn occupied(state: &CombatState, ignore: Option<&str>) -> Vec<(Axial, String)> {
    let mut m = Vec::new();
    for u in &state.units {
        if u.dead || ignore == Some(u.id.as_str()) {
            continue;
        }
        for c in live_cells(u) {
            m.push((c, u.id.clone()));
        }
    }
    m
}

pub(crate) fn spawn(t: &UnitTemplate, id: String, origin: Axial, facing: i32) -> Unit {
    let d = derived(&t.stats);
    let ap = max_ap(&t.stats);
    let parts: Vec<Part> = if t.parts.is_empty() {
        vec![Part {
            id: "body".into(),
            name: "Body".into(),
            hex_index: 0,
            hp: t.body_hp,
            max_hp: t.body_hp,
            zone: None,
        }]
    } else {
        t.parts
            .iter()
            .map(|(id, name, idx, hp, zone)| Part {
                id: (*id).into(),
                name: (*name).into(),
                hex_index: *idx,
                hp: *hp,
                max_hp: *hp,
                zone: zone.map(|z| z.into()),
            })
            .collect()
    };
    let hp: i32 = parts.iter().map(|p| p.hp).sum();
    Unit {
        id,
        template_id: t.id.into(),
        name: t.name.into(),
        title: t.title.into(),
        rank: t.rank,
        side: t.side,
        portrait: t.portrait.into(),
        sprite: t.sprite.into(),
        origin,
        facing,
        footprint: t.footprint.to_vec(),
        core_index: t.core_index,
        parts,
        hp,
        max_hp: hp,
        yoki: d.yoki,
        max_yoki: d.yoki,
        trans: t.trans,
        ap,
        max_ap: ap,
        stats: t.stats,
        skills: t.skills.iter().map(|s| (*s).into()).collect(),
        statuses: Vec::new(),
        raised_trans: false,
        next_hint: None,
        color: t.color,
        dead: false,
    }
}

pub fn living(state: &CombatState, side: Option<Side>) -> Vec<&Unit> {
    state
        .units
        .iter()
        .filter(|u| !u.dead && side.map_or(true, |s| u.side == s))
        .collect()
}

pub fn current_unit(state: &CombatState) -> Option<&Unit> {
    let id = state.order.get(state.turn)?;
    state.units.iter().find(|u| u.id == *id && !u.dead)
}

pub(crate) fn current_unit_mut(state: &mut CombatState) -> Option<&mut Unit> {
    let id = state.order.get(state.turn)?.clone();
    state.units.iter_mut().find(|u| u.id == id && !u.dead)
}

pub(crate) fn push_log(state: &mut CombatState, kind: &str, text: String) {
    state.log.push(CombatLog {
        text,
        kind: kind.into(),
    });
    if state.log.len() > 48 {
        state.log.remove(0);
    }
}

pub fn create_battle(enc: &EncounterDef, party: &[String], seed: u32) -> CombatState {
    let mut rng = Rng::new(seed);
    let cols = enc.cols;
    let rows = enc.rows;
    let mut units = Vec::new();
    let mut order = Vec::new();

    for (i, id) in party.iter().enumerate() {
        let Some(t) = find_template(id) else { continue };
        let origin = enc
            .player_origins
            .get(i)
            .copied()
            .unwrap_or(Axial::new(1, rows / 2));
        let u = spawn(t, id.clone(), origin, 1);
        order.push(u.id.clone());
        units.push(u);
    }

    for (i, es) in enc.enemies.iter().enumerate() {
        let Some(t) = find_template(es.template) else { continue };
        let id = format!("{}-{}", es.template, i);
        let u = spawn(t, id, es.origin, es.facing);
        order.push(u.id.clone());
        units.push(u);
    }

    if enc.raki {
        if let Some(t) = find_template("raki") {
            let taken: Vec<Axial> = units.iter().map(|u| u.origin).collect();
            let origin = enc
                .player_origins
                .iter()
                .copied()
                .find(|h| !taken.iter().any(|o| hex_eq(*o, *h)))
                .unwrap_or(Axial::new(2, enc.rows / 2 + 1));
            let u = spawn(t, "raki".into(), origin, 1);
            order.push(u.id.clone());
            units.push(u);
        }
    }

    order.sort_by_key(|id| {
        let u = units.iter().find(|x| x.id == *id).unwrap();
        let noise = rng.int(0, 6);
        (-u.stats.a * 10 - noise, id.clone())
    });

    let mut terrain = Vec::new();
    // Gorky-style arena: mud patches, ruin cover, stagnant water seam.
    let taken = |terrain: &[(Axial, Terrain)], h: Axial| {
        terrain.iter().any(|(a, _)| hex_eq(*a, h))
    };
    for _ in 0..((cols * rows) / 5).max(8) {
        let h = Axial::new(rng.int(0, cols - 1), rng.int(0, rows - 1));
        if !taken(&terrain, h) {
            terrain.push((h, Terrain::Mud));
        }
    }
    for _ in 0..((cols + rows) / 3).max(3) {
        let h = Axial::new(rng.int(0, cols - 1), rng.int(0, rows - 1));
        if !taken(&terrain, h) {
            terrain.push((h, Terrain::Ruin));
        }
    }
    let mid_r = rows / 2;
    for q in 0..cols {
        let h0 = Axial::new(q, mid_r);
        if rng.int(0, 100) < 35 && !taken(&terrain, h0) {
            terrain.push((h0, Terrain::Water));
        }
        let h1 = Axial::new(q, (mid_r + 1).min(rows - 1));
        if rng.int(0, 100) < 20 && !taken(&terrain, h1) {
            terrain.push((h1, Terrain::Water));
        }
    }
    // Fill every map cell so the hunt board draws as ground, not a black void
    // between sparse mud/ruin/water (draw_board iterates combat.terrain only).
    for r in 0..rows {
        for q in 0..cols {
            let h = Axial::new(q, r);
            if !taken(&terrain, h) {
                terrain.push((h, Terrain::Grass));
            }
        }
    }

    let mut state = CombatState {
        id: enc.id.into(),
        title: enc.title.into(),
        seed,
        hit_rng: None,
        turn: 0,
        round: 1,
        order,
        units,
        terrain,
        cols,
        rows,
        zones: Vec::new(),
        log: Vec::new(),
        over: None,
        briefing: enc.briefing.into(),
        support_raki: enc.raki,
    };
    begin_turn(&mut state);
    state
}

pub(crate) fn begin_turn(state: &mut CombatState) {
    let Some(id) = state.order.get(state.turn).cloned() else {
        return;
    };
    let Some(u) = state.units.iter_mut().find(|u| u.id == id) else {
        return;
    };
    u.ap = u.max_ap;
    // Raise is 0 AP once per turn (DESIGN §11.2). Clear so it can stack across the fight.
    u.raised_trans = false;
    for s in &mut u.statuses {
        if s.turns > 0 {
            s.turns -= 1;
        }
    }
    u.statuses.retain_mut(|s| {
        if s.turns > 0 {
            true
        } else {
            false
        }
    });
    let name = u.name.clone();
    let trans = u.trans;
    let seed = state.seed;
    let round = state.round;
    let lost_turn = if trans >= 90 && u.side == Side::Player {
        let mut rng = Rng::new(seed + round as u32 * 17 + trans as u32);
        if rng.chance(0.25 + (trans - 90) as f32 / 80.0) {
            u.ap = 0;
            true
        } else {
            false
        }
    } else {
        false
    };
    let _ = u;
    if lost_turn {
        push_log(
            state,
            "trans",
            format!("{} loses the bar. The turn is gone.", name),
        );
    }
    tick_ripples(state, &id);
}

pub(crate) fn tick_ripples(state: &mut CombatState, actor_id: &str) {
    let zones = std::mem::take(&mut state.zones);
    let mut keep = Vec::new();
    for z in zones {
        let ring: Vec<_> = hex_ring(z.center, z.radius)
            .into_iter()
            .filter(|h| in_bounds(*h, state.cols, state.rows))
            .collect();
        resolve::apply_zone(state, &ring, z.power, z.pa, Attr::A, actor_id, false, false);
        push_log(state, "info", format!("Ripple expands to {}.", z.radius));
        if z.radius < z.max_radius {
            keep.push(DelayedZone {
                radius: z.radius + 1,
                ..z
            });
        }
    }
    state.zones = keep;
}

pub(crate) fn advance_turn(state: &mut CombatState) {
    if state.over.is_some() {
        return;
    }
    check_over(state);
    if state.over.is_some() {
        return;
    }
    let mut guard = 0;
    loop {
        state.turn += 1;
        if state.turn >= state.order.len() {
            state.turn = 0;
            state.round += 1;
        }
        guard += 1;
        if current_unit(state).is_some() || guard > state.order.len() + 2 {
            break;
        }
    }
    begin_turn(state);
    check_over(state);
}

pub(crate) fn check_over(state: &mut CombatState) {
    if living(state, Some(Side::Enemy)).is_empty() {
        state.over = Some(true);
    }
    let silvers_live = state
        .units
        .iter()
        .any(|u| !u.dead && u.side == Side::Player && u.template_id != "raki");
    if !silvers_live {
        state.over = Some(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_table() {
        assert!((effect_scale(0, 0) - 1.0).abs() < 1e-5);
        assert!((effect_scale(4, 0) - 2.0).abs() < 1e-5);
    }

    #[test]
    fn doga_starts() {
        let enc = catalog::encounter("doga-yoma").unwrap();
        let s = create_battle(enc, &["clare".into()], 7);
        assert!(s.units.len() >= 3);
        assert!(s.units.iter().any(|u| u.template_id == "raki"));
        assert!(s.support_raki);
        assert!(current_unit(&s).is_some());
    }

    #[test]
    fn nest_has_three_yoma_and_no_boy() {
        let enc = catalog::encounter("doga-nest").unwrap();
        let s = create_battle(enc, &["clare".into()], 1);
        assert_eq!(s.units.iter().filter(|u| u.side == Side::Enemy).count(), 3);
        assert!(!s.units.iter().any(|u| u.template_id == "raki"));
        assert!(!s.support_raki);
    }

    #[test]
    fn raise_is_once_per_turn_and_stacks_to_flash() {
        let enc = catalog::encounter("doga-yoma").unwrap();
        let mut s = create_battle(enc, &["clare".into()], 3);
        let flash = catalog::skill("flash").expect("flash");
        assert_eq!(flash.trans, 40, "Flash / Quicksword stays gated at trans 40");

        let clare_i = s
            .order
            .iter()
            .position(|id| id == "clare")
            .expect("clare in order");
        s.turn = clare_i;
        begin_turn(&mut s);

        let start = s.units.iter().find(|u| u.id == "clare").unwrap().trans;
        assert!(
            start < flash.trans,
            "Clare should start below Flash in a normal hunt, trans={start}"
        );
        {
            let clare = s.units.iter().find(|u| u.id == "clare").unwrap();
            assert!(
                !can_use(clare, flash, raki_can_help(&s, "clare")),
                "Flash must stay locked before Raises"
            );
        }

        // Same-turn: Raise once, then lock out.
        act(&mut s, PlayerAction::Raise, true);
        let after_one = s.units.iter().find(|u| u.id == "clare").unwrap().trans;
        assert_eq!(after_one, (start + 15).min(100));
        assert!(s.units.iter().find(|u| u.id == "clare").unwrap().raised_trans);
        act(&mut s, PlayerAction::Raise, true);
        let after_dup = s.units.iter().find(|u| u.id == "clare").unwrap().trans;
        assert_eq!(
            after_dup, after_one,
            "second Raise on the same turn must no-op"
        );

        // Across turns: each Clare turn allows one more Raise until Flash opens.
        let mut raises = 1i32;
        let mut guard = 0;
        while raises < 8 && guard < 48 {
            guard += 1;
            let as_player = current_unit(&s)
                .map(|u| u.side == Side::Player)
                .unwrap_or(false);
            act(&mut s, PlayerAction::Wait, as_player);
            let Some(u) = current_unit(&s) else {
                break;
            };
            if u.id != "clare" {
                continue;
            }
            let before = u.trans;
            if before >= flash.trans {
                break;
            }
            act(&mut s, PlayerAction::Raise, true);
            let after = s.units.iter().find(|x| x.id == "clare").unwrap().trans;
            assert!(
                after > before,
                "Raise on a fresh Clare turn should stack (before {before} after {after})"
            );
            raises += 1;
            // Same-turn lockout still holds after each stacking Raise.
            act(&mut s, PlayerAction::Raise, true);
            assert_eq!(
                s.units.iter().find(|x| x.id == "clare").unwrap().trans,
                after
            );
        }

        let clare = s.units.iter().find(|u| u.id == "clare").unwrap();
        assert!(
            clare.trans >= flash.trans,
            "Raise stacking should reach Flash gate, trans={} after {raises} Raises",
            clare.trans
        );
        assert!(
            raises >= 2,
            "one-shot fight lockout is gone: need multiple Raises, got {raises}"
        );
        assert!(
            can_use(clare, flash, raki_can_help(&s, "clare")),
            "Flash should be usable after stacked Raises (trans={})",
            clare.trans
        );
    }

    #[test]
    fn terrain_covers_every_map_hex() {
        let enc = catalog::encounter("doga-yoma").unwrap();
        let s = create_battle(enc, &["clare".into()], 7);
        assert_eq!(s.terrain.len(), (s.cols * s.rows) as usize);
        for q in 0..s.cols {
            for r in 0..s.rows {
                assert!(
                    s.terrain.iter().any(|(h, _)| hex_eq(*h, Axial::new(q, r))),
                    "missing terrain at ({q},{r})"
                );
            }
        }
        assert!(s.terrain.iter().any(|(_, t)| *t == Terrain::Grass));
        assert!(s.terrain.iter().any(|(_, t)| *t == Terrain::Ruin));
    }
}
