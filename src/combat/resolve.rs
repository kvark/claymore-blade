//! Hits, zones, and the act() entry point.

use super::*;
use crate::catalog::{self};
use crate::hex::{facing_toward, hex_distance, hex_eq, hex_neighbors, Axial};
use crate::rng::Rng;

pub(crate) fn resolve_hit(
    rng: &mut Rng,
    _atk: &Unit,
    def: &Unit,
    skill: &SkillDef,
    pa: i32,
    pd: i32,
) -> (HitKind, i32) {
    let scale = effect_scale(pa, pd);
    let power = (skill.power as f32 * scale).round() as i32;
    if skill.unblockable {
        return (HitKind::Solid, power.max(1));
    }
    let hit_chance = 0.55 + 0.05 * (pa - pd) as f32 + if skill.aimed { 0.12 } else { 0.0 };
    if !rng.chance(hit_chance.clamp(0.15, 0.95)) {
        return (HitKind::Miss, 0);
    }
    let guard = def
        .statuses
        .iter()
        .filter(|s| s.guard > 0)
        .map(|s| s.guard)
        .sum::<i32>();
    if guard > 0 && rng.chance(0.35 + guard as f32 * 0.08) {
        return (HitKind::Blocked, (power / 3).max(1));
    }
    if rng.chance(0.18) {
        return (HitKind::Glance, (power / 2).max(1));
    }
    (HitKind::Solid, power.max(1))
}

pub(crate) fn apply_zone(
    state: &mut CombatState,
    cells: &[Axial],
    power: i32,
    pa: Attr,
    pd: Attr,
    actor_id: &str,
    aimed: bool,
    unblockable: bool,
) {
    let Some(atk) = state.units.iter().find(|u| u.id == actor_id).cloned() else {
        return;
    };
    // Keep the first roll compatible with older saves, then use the running
    // stream so identical attacks in a turn do not repeat the same outcome.
    let initial_seed = state
        .seed
        .wrapping_add((state.round as u32).wrapping_mul(31))
        .wrapping_add(state.turn as u32);
    let mut rng = state.hit_rng.take();
    for &cell in cells {
        let targets: Vec<_> = state
            .units
            .iter()
            .filter(|u| !u.dead && live_cells(u).iter().any(|h| hex_eq(*h, cell)))
            .map(|u| u.id.clone())
            .collect();
        for tid in targets {
            let Some(def) = state.units.iter().find(|u| u.id == tid).cloned() else {
                continue;
            };
            if def.side == atk.side && !unblockable {
                continue;
            }
            let skill = SkillDef {
                id: "zone",
                name: "Zone",
                blurb: "",
                ap: 0,
                trans: 0,
                yoki: 0,
                shape: ShapeKind::Single,
                range: 0,
                length: 0,
                pa,
                pd,
                power,
                aimed,
                self_cast: false,
                heal: 0,
                trans_delta: 0,
                r#move: 0,
                guard: 0,
                telegraph: false,
                afterimage: false,
                unblockable,
                strikes: true,
            };
            let (kind, dmg) = resolve_hit(
                rng.get_or_insert_with(|| Rng::new(initial_seed)),
                &atk,
                &def,
                &skill,
                atk.stats.get(pa),
                def.stats.get(pd),
            );
            apply_damage(state, &tid, dmg, kind, &atk.name);
        }
    }
    state.hit_rng = rng;
}

pub(crate) fn apply_damage(
    state: &mut CombatState,
    unit_id: &str,
    dmg: i32,
    kind: HitKind,
    from: &str,
) {
    let Some(idx) = state.units.iter().position(|x| x.id == unit_id) else {
        return;
    };
    if state.units[idx].dead {
        return;
    }
    let (label, log_kind) = match kind {
        HitKind::Miss => ("misses", "miss"),
        HitKind::Glance => ("glances", "glance"),
        HitKind::Blocked => ("is blocked", "blocked"),
        HitKind::Solid => ("hits", "solid"),
    };
    let name = state.units[idx].name.clone();
    if dmg <= 0 {
        push_log(
            state,
            log_kind,
            format!("{} {} {}.", from, label, name),
        );
        return;
    }

    // Mutate, then drop the borrow completely before any logging.
    let (dealt, died) = {
        let u = &mut state.units[idx];
        let mut remaining = dmg;
        let mut parts: Vec<_> = u.parts.iter_mut().filter(|p| p.hp > 0).collect();
        parts.sort_by_key(|p| if p.zone.is_some() { 0 } else { 1 });
        for p in &mut parts {
            if remaining <= 0 {
                break;
            }
            let take = remaining.min(p.hp);
            p.hp -= take;
            remaining -= take;
        }
        u.hp = u.parts.iter().map(|p| p.hp).sum();
        let dealt = dmg - remaining;
        let died = if u.hp <= 0 {
            u.dead = true;
            u.ap = 0;
            true
        } else {
            false
        };
        (dealt, died)
    };

    push_log(
        state,
        log_kind,
        format!("{} {} {} for {}.", from, label, name, dealt),
    );
    if died {
        push_log(state, "kill", format!("{} falls.", name));
    }
}

pub fn act(state: &mut CombatState, action: PlayerAction, is_player: bool) {
    if state.over.is_some() {
        return;
    }
    let Some(actor_id) = state.order.get(state.turn).cloned() else {
        return;
    };
    let Some(u) = state.units.iter().find(|x| x.id == actor_id).cloned() else {
        return;
    };
    if u.dead {
        advance_turn(state);
        return;
    }
    if is_player && u.side != Side::Player {
        return;
    }
    match action {
        PlayerAction::Wait => {
            if let Some(uu) = current_unit_mut(state) {
                uu.ap = 0;
            }
            push_log(state, "info", format!("{} waits.", u.name));
            advance_turn(state);
        }
        PlayerAction::Raise => {
            let mut msg = None;
            if let Some(uu) = current_unit_mut(state) {
                if !uu.raised_trans && uu.trans < 100 {
                    uu.trans = (uu.trans + 15).min(100);
                    uu.raised_trans = true;
                    msg = Some(format!("{} raises yoki. Trans {}.", uu.name, uu.trans));
                }
            }
            if let Some(m) = msg {
                push_log(state, "trans", m);
            }
        }
        PlayerAction::Move(hex) => {
            let legal = legal_moves(state, &actor_id);
            if !legal.iter().any(|h| hex_eq(*h, hex)) {
                return;
            }
            let cost = move_cost(state, hex);
            let mut name = None;
            if let Some(uu) = current_unit_mut(state) {
                if uu.ap < cost {
                    return;
                }
                uu.origin = hex;
                uu.ap -= cost;
                name = Some(uu.name.clone());
            }
            if let Some(n) = name {
                push_log(state, "move", format!("{} advances.", n));
            }
            let ap = current_unit(state).map(|u| u.ap).unwrap_or(0);
            if ap <= 0 {
                advance_turn(state);
            }
        }
        PlayerAction::Skill { id, hex } => {
            let Some(skill) = catalog::skill(&id) else {
                return;
            };
            if !can_use(&u, skill, raki_can_help(state, &actor_id)) {
                return;
            }
            let targets = legal_targets(state, &actor_id, &id);
            if !targets.iter().any(|h| hex_eq(*h, hex)) {
                return;
            }
            if let Some(uu) = current_unit_mut(state) {
                uu.ap -= skill.ap;
                uu.yoki = (uu.yoki - skill.yoki).max(0);
                if skill.trans_delta != 0 {
                    uu.trans = (uu.trans + skill.trans_delta).clamp(0, 100);
                }
                if skill.guard > 0 {
                    uu.statuses.push(Status {
                        id: "guard".into(),
                        name: "Guard".into(),
                        turns: 1,
                        guard: skill.guard,
                        telegraph: false,
                        afterimage: None,
                    });
                }
            }
            let zone = zone_for(state, &u, skill, hex);
            if skill.shape == ShapeKind::Ripple {
                state.zones.push(DelayedZone {
                    source_id: actor_id.clone(),
                    center: core_hex(&u),
                    radius: 1,
                    max_radius: skill.range.max(2),
                    power: skill.power,
                    pa: skill.pa,
                });
                push_log(state, "skill", format!("{} starts a ripple.", u.name));
            } else if skill.heal > 0 {
                let mut msg = None;
                if let Some(uu) = current_unit_mut(state) {
                    let heal = skill.heal;
                    uu.hp = (uu.hp + heal).min(uu.max_hp);
                    let n = uu.parts.len().max(1) as i32;
                    for p in &mut uu.parts {
                        p.hp = (p.hp + heal / n).min(p.max_hp);
                    }
                    msg = Some(format!("{} recovers {}.", uu.name, heal));
                }
                if let Some(m) = msg {
                    push_log(state, "heal", m);
                }
            } else if skill.id == "lure" {
                pull_lure(state, &actor_id, hex);
            } else {
                push_log(
                    state,
                    "skill",
                    format!("{} uses {}.", u.name, skill.name),
                );
                if skill.strikes {
                    apply_zone(
                        state,
                        &zone,
                        skill.power,
                        skill.pa,
                        skill.pd,
                        &actor_id,
                        skill.aimed,
                        skill.unblockable,
                    );
                }
                if skill.shape == ShapeKind::Leap || skill.r#move != 0 {
                    if let Some(uu) = current_unit_mut(state) {
                        uu.origin = hex;
                        uu.facing = facing_toward(core_hex(uu), hex);
                    }
                }
            }
            let ap = current_unit(state).map(|u| u.ap).unwrap_or(0);
            if ap <= 0 {
                advance_turn(state);
            }
            check_over(state);
        }
    }
}

fn pull_lure(state: &mut CombatState, actor_id: &str, hex: Axial) {
    let Some(actor) = state.units.iter().find(|u| u.id == actor_id).cloned() else {
        return;
    };
    let from = core_hex(&actor);
    let target_id = state
        .units
        .iter()
        .find(|u| !u.dead && u.side != actor.side && live_cells(u).iter().any(|h| hex_eq(*h, hex)))
        .map(|u| u.id.clone());
    let Some(tid) = target_id else {
        push_log(state, "miss", format!("{} waves at empty air.", actor.name));
        return;
    };
    let occ = occupied(state, Some(&tid));
    let dest = {
        let Some(prey) = state.units.iter().find(|u| u.id == tid) else {
            return;
        };
        let here = core_hex(prey);
        hex_neighbors(here)
            .into_iter()
            .filter(|n| {
                in_bounds(*n, state.cols, state.rows)
                    && terrain_at(state, *n) != Terrain::Water
                    && !occ.iter().any(|(h, _)| hex_eq(*h, *n))
            })
            .min_by_key(|n| hex_distance(*n, from))
            .filter(|n| hex_distance(*n, from) < hex_distance(here, from))
    };
    let prey_name = state
        .units
        .iter()
        .find(|u| u.id == tid)
        .map(|u| u.name.clone())
        .unwrap_or_default();
    if let Some(step) = dest {
        if let Some(prey) = state.units.iter_mut().find(|u| u.id == tid) {
            prey.origin = step;
            prey.facing = facing_toward(step, from);
            prey.statuses.push(Status {
                id: "lured".into(),
                name: "Lured".into(),
                turns: 2,
                guard: 0,
                telegraph: false,
                afterimage: None,
            });
        }
        push_log(
            state,
            "skill",
            format!("{} lures {} closer.", actor.name, prey_name),
        );
    } else {
        push_log(
            state,
            "skill",
            format!("{} marks {}. It watches him.", actor.name, prey_name),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_on_legal_target_reduces_hp() {
        let enc = catalog::encounter("doga-yoma").unwrap();
        let mut s = create_battle(enc, &["clare".into()], 3);
        let cut = catalog::skill("cut").expect("cut skill");
        assert!(cut.strikes, "Cut must strike so hunt HP and hurt flinch fire");
        let claw = catalog::skill("claw").expect("rend/claw");
        assert!(claw.strikes, "Rend must strike like Cut");

        let clare_turn = s
            .order
            .iter()
            .position(|id| id == "clare")
            .expect("clare in order");
        s.turn = clare_turn;
        if let Some(c) = s.units.iter_mut().find(|u| u.id == "clare") {
            c.ap = 2;
        }
        let prey = s
            .units
            .iter()
            .find(|u| u.side == Side::Enemy && !u.dead)
            .cloned()
            .expect("yoma");
        let prey_hex = core_hex(&prey);
        // Place Clare adjacent so Cut is legal.
        if let Some(c) = s.units.iter_mut().find(|u| u.id == "clare") {
            let n = crate::hex::hex_neighbors(prey_hex)
                .into_iter()
                .find(|h| in_bounds(*h, s.cols, s.rows))
                .expect("neighbor");
            c.origin = n;
            c.ap = 2;
        }
        let targets = legal_targets(&s, "clare", "cut");
        assert!(
            targets.iter().any(|h| crate::hex::hex_eq(*h, prey_hex)),
            "prey hex should be a legal Cut target"
        );
        let hp_before = s.units.iter().find(|u| u.id == prey.id).unwrap().hp;
        act(
            &mut s,
            PlayerAction::Skill {
                id: "cut".into(),
                hex: prey_hex,
            },
            true,
        );
        let hp_after = s.units.iter().find(|u| u.id == prey.id).unwrap().hp;
        assert!(
            hp_after < hp_before,
            "Cut should reduce HP (before {hp_before} after {hp_after})"
        );
    }

    #[test]
    fn a_second_cut_rolls_again_even_after_saving_mid_turn() {
        let encounter = catalog::encounter("doga-yoma").unwrap();
        let mut state = create_battle(encounter, &["clare".into()], 859);
        state.turn = state.order.iter().position(|id| id == "clare").unwrap();
        let index = state.units.iter().position(|u| u.id == "yoma-0").unwrap();
        let target = core_hex(&state.units[index]);
        let hp = state.units[index].hp;
        let clare = current_unit_mut(&mut state).unwrap();
        clare.origin = hex_neighbors(target)[0];
        clare.ap = 3;
        let attack = PlayerAction::Skill {
            id: "cut".into(),
            hex: target,
        };
        assert!(legal_targets(&state, "clare", "cut").contains(&target));
        assert_eq!(current_unit(&state).unwrap().ap, 3);

        act(&mut state, attack.clone(), true);
        assert_eq!(state.units[index].hp, hp, "first roll misses");
        assert_eq!(current_unit(&state).unwrap().ap, 2);

        let mut resumed: CombatState =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        act(&mut state, attack.clone(), true);
        act(&mut resumed, attack, true);
        assert!(state.units[index].hp < hp, "second Cut should roll a hit");
        assert_eq!(resumed.units[index].hp, state.units[index].hp);
        assert_eq!(current_unit(&resumed).unwrap().ap, 1);
    }

    #[test]
    fn lure_marks_or_pulls_the_yoma() {
        let enc = catalog::encounter("doga-yoma").unwrap();
        let mut s = create_battle(enc, &["clare".into()], 3);
        let raki_turn = s
            .order
            .iter()
            .position(|id| id == "raki")
            .expect("raki in order");
        s.turn = raki_turn;
        let prey = s
            .units
            .iter()
            .find(|u| u.side == Side::Enemy && !u.dead)
            .cloned()
            .expect("yoma");
        let prey_hex = core_hex(&prey);
        if let Some(r) = s.units.iter_mut().find(|u| u.template_id == "raki") {
            r.origin = Axial::new((prey_hex.q - 2).max(0), prey_hex.r);
            r.ap = 2;
        }
        act(
            &mut s,
            PlayerAction::Skill {
                id: "lure".into(),
                hex: prey_hex,
            },
            true,
        );
        let after = s.units.iter().find(|u| u.id == prey.id).unwrap();
        let marked = after.statuses.iter().any(|st| st.id == "lured");
        let logged = s
            .log
            .iter()
            .any(|l| l.text.contains("lures") || l.text.contains("marks"));
        assert!(marked || logged);
    }
}
