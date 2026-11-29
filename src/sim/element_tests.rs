//! The element cycle and `element_of` (ADR-SIM-5, ADR-SIM-9 points 4 to 6): a combo smash takes
//! the cycle's next element at its first active tick and moves the player's row on; a style's
//! `element_of` gives the steps it selects an element by its source. A child of `down_tests`,
//! using its rig; every number is a test value.

use super::*;
use crate::attack::DamageType as T;

/// The Staff's list: the cycle of the Values.
fn four() -> Value {
    json!({ "elements": ["pyro", "hydro", "electro", "cryo"] })
}

/// A rig of `players` Swords whose base tree names the cycle, one foe in reach.
fn cycle_rig(players: u8) -> Rig {
    rig_party(
        &Setup::new(Vec::new()).element_cycle(four()).unchecked(),
        1,
        players,
    )
}

/// A rig whose base tree names `cycle` and whose style names the `kinds`.
fn styled_rig(cycle: Value, kinds: Vec<Value>) -> Rig {
    rig(&Setup::new(kinds).element_cycle(cycle).unchecked(), 1)
}

fn of(source: Value, steps: Value) -> Value {
    json!({ "type": "element_of", "source": source, "steps": steps })
}

/// Player `i`'s cycle row.
fn row_of(r: &mut Rig, i: u8) -> u8 {
    st(&mut r.e).players[slot(i)].combat.element_cycle
}

/// The type of every `Hit` a player's own swing landed that the rig has logged, in order (the
/// runes' bleed ticks are another source's).
fn hit_types(r: &Rig) -> Vec<Option<T>> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                source,
                damage_type,
                rune: None,
                ..
            } if crate::id::player_of(*source).is_some() => Some(*damage_type),
            _ => None,
        })
        .collect()
}

/// The types of the hits `walk` of `presses` adds, each type once in a row (a swing hits once).
fn walked(r: &mut Rig, presses: &str) -> Vec<Option<T>> {
    let before = r.log.len();
    r.walk(presses, 0);
    r.idle(60);
    let mut out = hit_types(r).split_off(hit_types_before(r, before));
    out.dedup();
    out
}

fn hit_types_before(r: &Rig, before: usize) -> usize {
    r.log[..before]
        .iter()
        .filter(|(_, e)| {
            matches!(e, DomainEvent::Hit { source, rune: None, .. } if crate::id::player_of(*source).is_some())
        })
        .count()
}

/// One smash from the root, hit or miss, then the combo resets.
fn smash(r: &mut Rig) -> Vec<Option<T>> {
    r.reset_combo();
    walked(r, "B")
}

#[test]
fn a_lone_smash_moves_the_row_on_and_takes_the_first_element() {
    let mut r = cycle_rig(1);
    assert_eq!(row_of(&mut r, 0), 0);
    assert_eq!(walked(&mut r, "B"), vec![Some(T::Pyro)]);
    assert_eq!(row_of(&mut r, 0), 1);
}

#[test]
fn a_smash_in_reach_of_nothing_still_moves_the_row() {
    let mut r = cycle_rig(1);
    r.at = vec![FAR];
    r.walk("B", 60);
    assert_eq!(row_of(&mut r, 0), 1);
    assert!(hit_types(&r).is_empty());
}

#[test]
fn smashes_take_the_elements_in_turn_and_wrap() {
    let mut r = cycle_rig(1);
    let mut rows = Vec::new();
    let mut types = Vec::new();
    for _ in 0..5 {
        types.extend(smash(&mut r));
        rows.push(row_of(&mut r, 0));
    }
    assert_eq!(rows, vec![1, 2, 3, 0, 1]);
    assert_eq!(
        types,
        [T::Pyro, T::Hydro, T::Electro, T::Cryo, T::Pyro]
            .map(Some)
            .to_vec()
    );
}

#[test]
fn a_normal_step_moves_nothing_and_keeps_its_type() {
    let mut r = cycle_rig(1);
    let plain = {
        let mut p = rig(&Setup::new(Vec::new()).unchecked(), 1);
        walked(&mut p, "A")
    };
    assert_eq!(walked(&mut r, "A"), plain);
    assert_eq!(row_of(&mut r, 0), 0);
    assert!(!plain.contains(&Some(T::Pyro)));
}

#[test]
fn a_press_chain_moves_the_row_once_at_its_smash() {
    let mut r = cycle_rig(1);
    r.walk("AB", 0);
    r.idle(60);
    assert_eq!(row_of(&mut r, 0), 1);
}

#[test]
fn each_player_has_their_own_row() {
    let mut r = cycle_rig(2);
    r.walk_for(&[0], "B", 0);
    r.reset_combo();
    r.walk_for(&[0], "B", 0);
    r.idle(60);
    r.lead = 1;
    r.walk_for(&[1], "B", 0);
    r.idle(60);
    assert_eq!((row_of(&mut r, 0), row_of(&mut r, 1)), (2, 1));
}

#[test]
fn a_one_entry_cycle_stays_at_its_element() {
    let mut r = rig(
        &Setup::new(Vec::new())
            .element_cycle(json!({ "elements": ["geo"] }))
            .unchecked(),
        1,
    );
    for _ in 0..3 {
        assert_eq!(smash(&mut r), vec![Some(T::Geo)]);
        assert_eq!(row_of(&mut r, 0), 0);
    }
}

#[test]
fn a_row_past_the_list_is_read_modulo_its_length() {
    let mut r = rig(
        &Setup::new(Vec::new())
            .element_cycle(json!({ "elements": ["pyro", "hydro"] }))
            .unchecked(),
        1,
    );
    st(&mut r.e).players[slot(0)].combat.element_cycle = 3;
    assert_eq!(smash(&mut r), vec![Some(T::Hydro)]);
    assert_eq!(row_of(&mut r, 0), 0);
}

#[test]
fn a_typed_phase_is_dealt_in_the_cycles_element() {
    let strike = json!({ "inline": [
        { "kind": "active", "ticks": 6, "type": "strike", "damage": 10,
          "hit_box": { "type": "circle", "radius": 20_000,
                       "offset": { "forward": 0, "right": 0 } } }] });
    let mut r = rig(
        &Setup::new(Vec::new())
            .element_cycle(four())
            .attack("B", strike)
            .unchecked(),
        1,
    );
    assert_eq!(smash(&mut r), vec![Some(T::Pyro)]);
}

// ---- element_of ----

#[test]
fn a_fixed_source_gives_the_selected_steps_its_element() {
    let kinds = vec![of(json!({ "fixed": "geo" }), json!(["main", "smash"]))];
    let mut r = styled_rig(four(), kinds.clone());
    let ab = walked(&mut r, "AB");
    assert!(ab.contains(&Some(T::Geo)), "{ab:?}");
    assert_eq!(row_of(&mut r, 0), 1, "the smash still moves the cycle on");
    let mut r = styled_rig(four(), kinds);
    let aab = walked(&mut r, "AAB");
    assert!(!aab.contains(&Some(T::Geo)), "{aab:?}");
}

#[test]
fn last_smash_gives_the_normals_the_element_the_last_smash_took() {
    let mut r = styled_rig(four(), vec![of(json!("last_smash"), json!("normals"))]);
    r.at = vec![REACH];
    assert_eq!(
        walked(&mut r, "A"),
        vec![Some(T::Cryo)],
        "before any smash: the last entry"
    );
    assert_eq!(row_of(&mut r, 0), 0);
    smash(&mut r);
    r.reset_combo();
    assert_eq!(walked(&mut r, "A").last(), Some(&Some(T::Pyro)));
    smash(&mut r);
    r.reset_combo();
    assert_eq!(walked(&mut r, "A").last(), Some(&Some(T::Hydro)));
    assert_eq!(row_of(&mut r, 0), 2, "an A never moves the row");
}

#[test]
fn the_cycle_source_on_normals_moves_the_row_at_each_press() {
    let mut r = styled_rig(four(), vec![of(json!("cycle"), json!("normals"))]);
    let mut types = Vec::new();
    for _ in 0..2 {
        r.reset_combo();
        types.extend(walked(&mut r, "A"));
    }
    assert_eq!(types, vec![Some(T::Pyro), Some(T::Hydro)]);
    assert_eq!(row_of(&mut r, 0), 2);
    assert_eq!(smash(&mut r), vec![Some(T::Electro)]);
    assert_eq!(row_of(&mut r, 0), 3);
}

#[test]
fn a_smash_selected_by_the_cycle_or_last_smash_advances_once() {
    for source in [json!("cycle"), json!("last_smash")] {
        let mut r = styled_rig(four(), vec![of(source.clone(), json!("smashes"))]);
        assert_eq!(smash(&mut r), vec![Some(T::Pyro)], "{source}");
        assert_eq!(row_of(&mut r, 0), 1, "{source}");
    }
}

#[test]
fn a_cycle_source_with_no_cycle_gives_no_element_and_a_fixed_one_needs_none() {
    for source in [json!("cycle"), json!("last_smash")] {
        let mut r = rig(
            &Setup::new(vec![of(source.clone(), json!("smashes"))]).unchecked(),
            1,
        );
        let none = smash(&mut r);
        assert!(
            none.iter().all(|t| !matches!(t, Some(x) if x.index() >= 3)),
            "{source}: {none:?}"
        );
        assert_eq!(row_of(&mut r, 0), 0);
    }
    let mut r = rig(
        &Setup::new(vec![of(json!({ "fixed": "geo" }), json!("smashes"))]).unchecked(),
        1,
    );
    assert_eq!(smash(&mut r), vec![Some(T::Geo)]);
}

/// A gauge whose full-gauge attack is a beam of two types of phase: a wind-up and one active.
fn gauge() -> Value {
    json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } })
}

fn of_beam(source: Value) -> Value {
    json!({ "type": "element_of", "source": source, "full_gauge": true })
}

/// A full gauge, a B press at the root, then the types the beam hit in.
fn beam(r: &mut Rig) -> Vec<Option<T>> {
    r.reset_combo();
    st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
    walked(r, "B")
}

#[test]
fn the_full_gauge_attack_takes_the_cycle_only_through_element_of() {
    let mut r = styled_rig(four(), vec![gauge()]);
    assert_eq!(beam(&mut r), vec![Some(T::Slash)]);
    assert_eq!(
        row_of(&mut r, 0),
        0,
        "the beam moves nothing without element_of"
    );
    let mut r = styled_rig(four(), vec![gauge(), of_beam(json!("cycle"))]);
    assert_eq!(beam(&mut r), vec![Some(T::Pyro)]);
    assert_eq!(row_of(&mut r, 0), 1);
    assert_eq!(beam(&mut r), vec![Some(T::Hydro)], "two beams in a row");
    assert_eq!(row_of(&mut r, 0), 2);
}

#[test]
fn full_gauge_selects_the_beam_and_a_normal_b_is_not_selected() {
    let mut r = styled_rig(
        json!({ "elements": ["pyro", "hydro"] }),
        vec![gauge(), of_beam(json!({ "fixed": "geo" }))],
    );
    r.reset_combo();
    let b = walked(&mut r, "B");
    assert_eq!(
        b,
        vec![Some(T::Pyro)],
        "a plain B takes the base smash's element"
    );
    assert_eq!(beam(&mut r), vec![Some(T::Geo)]);
    assert_eq!(row_of(&mut r, 0), 1, "the fixed beam moves the row no more");
}

#[test]
fn a_steps_selector_never_selects_the_beam() {
    let mut r = styled_rig(
        four(),
        vec![gauge(), of(json!({ "fixed": "geo" }), json!("smashes"))],
    );
    assert_eq!(beam(&mut r), vec![Some(T::Slash)]);
}

/// A step of one long active phase that hits again every three ticks, typed Slash.
fn rehit() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 2 },
        { "kind": "active", "ticks": 30, "type": "slash", "damage": 10, "rehit_ticks": 3,
          "hit_box": { "type": "circle", "radius": 20_000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 4 }] })
}

/// The grant is read at the swing: a swing started under the style and finishing without it
/// takes the phase's own type from the tick the style is gone.
#[test]
fn the_grant_is_read_at_the_swing_so_a_style_change_takes_effect_at_once() {
    let setup = Setup::new(vec![of(json!({ "fixed": "geo" }), json!("normals"))])
        .element_cycle(four())
        .attack("A", rehit())
        .unchecked();
    let mut r = rig(&setup, 1);
    r.walk("A", 0);
    let mut waited = 0;
    while hit_types(&r).is_empty() {
        r.idle(1);
        waited += 1;
        assert!(waited < 60, "the swing never lands");
    }
    assert_eq!(hit_types(&r).last(), Some(&Some(T::Geo)));
    let landed = hit_types(&r).len();
    if let Some(g) = st(&mut r.e).players.career_mut(ME).expertise.as_mut() {
        g.style = None;
    }
    r.idle(20);
    let after = hit_types(&r).split_off(landed);
    assert!(!after.is_empty(), "the swing keeps hitting");
    assert!(after.iter().all(|t| *t == Some(T::Slash)), "{after:?}");
}

// ---- The type bonus ----

/// The damage of the first hit of a player's own swing in the rig's log.
fn first_damage(r: &Rig) -> u32 {
    r.log
        .iter()
        .find_map(|(_, e)| match e {
            DomainEvent::Hit {
                source,
                damage,
                rune: None,
                ..
            } if crate::id::player_of(*source).is_some() => Some(*damage),
            _ => None,
        })
        .expect("a hit")
}

/// A cycle rig whose main character holds `pct` percent for `ty`.
fn bonus_rig(pct: u32, ty: T) -> Rig {
    let mut r = cycle_rig(1);
    st(&mut r.e).players[ME].type_bonus_pct[ty.index()] = pct;
    r
}

/// The damage of the last landed hit of player 0's own swing.
fn last_damage(r: &Rig) -> u32 {
    r.log
        .iter()
        .rev()
        .find_map(|(_, e)| match e {
            DomainEvent::Hit {
                source,
                damage,
                rune: None,
                ..
            } if crate::id::player_of(*source).is_some() => Some(*damage),
            _ => None,
        })
        .expect("a hit")
}

#[test]
fn the_type_bonus_follows_the_element_the_smash_takes() {
    let mut r = bonus_rig(0, T::Pyro);
    smash(&mut r);
    assert_eq!(first_damage(&r), 1160, "control: no bonus held");
    let mut r = bonus_rig(30, T::Pyro);
    smash(&mut r);
    assert_eq!(first_damage(&r), 1508, "a Pyro smash takes Pyro's 30%");
    smash(&mut r);
    let mut plain = bonus_rig(0, T::Pyro);
    smash(&mut plain);
    smash(&mut plain);
    assert_eq!(last_damage(&plain), 1392);
    assert_eq!(last_damage(&r), 1392, "the same smash in Hydro takes none");
}

#[test]
fn a_bonus_held_for_the_phases_own_type_no_longer_applies_to_a_smash_in_an_element() {
    let mut r = bonus_rig(30, T::Slash);
    smash(&mut r);
    assert_eq!(first_damage(&r), 1160, "the smash is Pyro, not Slash");
}

#[test]
fn a_plain_step_keeps_the_bonus_of_its_own_type() {
    let mut plain = rig(&Setup::new(Vec::new()).unchecked(), 1);
    st(&mut plain.e).players[ME].type_bonus_pct[T::Slash.index()] = 30;
    walked(&mut plain, "A");
    let want = first_damage(&plain);
    let mut r = cycle_rig(1);
    st(&mut r.e).players[ME].type_bonus_pct[T::Slash.index()] = 30;
    st(&mut r.e).players[ME].type_bonus_pct[T::Pyro.index()] = 30;
    walked(&mut r, "A");
    assert_eq!(first_damage(&r), want);
}

// ---- Repeats ----

fn repeat_kind() -> Value {
    json!({ "type": "repeat", "step": "smashes", "after_ticks": 10, "repeat_pct": 100,
        "anchor": "hit_list" })
}

/// A smash's queued repeat carries the element's bonus in its damage and is dealt in the phase's
/// own type (the rule does not touch what a repeat is dealt in).
#[test]
fn a_repeat_of_a_pyro_smash_carries_the_pyro_bonus_and_deals_the_phases_type() {
    let setup = Setup::new(vec![repeat_kind()])
        .element_cycle(four())
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&setup, 1);
    st(&mut r.e).players[ME].type_bonus_pct[T::Pyro.index()] = 30;
    r.walk("B", 0);
    r.idle(60);
    let hits: Vec<(u32, Option<T>)> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                source,
                damage,
                damage_type,
                rune: None,
                ..
            } if crate::id::player_of(*source).is_some() => Some((*damage, *damage_type)),
            _ => None,
        })
        .collect();
    // The repeat carries 1,508 (the Pyro smash's damage) and the foe is weak to Slash by 20% at
    // the deal: 1,809.
    assert_eq!(hits, vec![(1508, Some(T::Pyro)), (1809, Some(T::Slash))]);
}

#[test]
fn one_hit_has_one_type_and_one_match_up() {
    let mut r = cycle_rig(1);
    smash(&mut r);
    smash(&mut r);
    let seen: Vec<(Option<T>, crate::attack::MatchUp)> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                source,
                damage_type,
                match_up,
                rune: None,
                ..
            } if crate::id::player_of(*source).is_some() => Some((*damage_type, *match_up)),
            _ => None,
        })
        .collect();
    use crate::attack::MatchUp as M;
    assert_eq!(
        seen,
        vec![(Some(T::Pyro), M::None), (Some(T::Hydro), M::Weak)]
    );
}

// ---- Dormancy ----

/// Every tick's state hash and events of a 600-tick script of `presses` pressed in turn from the
/// root, on a rig made by `setup`.
fn trace(setup: &Setup, script: &str) -> Vec<(u64, Vec<DomainEvent>)> {
    let mut r = rig(setup, 1);
    let mut out = Vec::new();
    let presses: Vec<bool> = script.chars().map(|c| c == 'B').collect();
    for t in 0..600u32 {
        let input = match presses.get((t / 40) as usize) {
            Some(smash) if t % 40 == 1 => press(*smash),
            _ => Input::default(),
        };
        r.tick(input);
        out.push((r.e.state_hash(), r.e.events().to_vec()));
    }
    out
}

fn same_every_tick(none: &Setup, named: &Setup, script: &str, what: &str) {
    let (a, b) = (trace(none, script), trace(named, script));
    let first = a.iter().zip(&b).position(|(x, y)| x != y);
    assert_eq!(first, None, "{what}: the same hash and events every tick");
}

#[test]
fn a_world_naming_the_rule_runs_as_one_naming_none_until_the_rule_is_reached() {
    let none = Setup::new(vec![gauge()]).unchecked();
    let cycle = Setup::new(vec![gauge()]).element_cycle(four()).unchecked();
    same_every_tick(&none, &cycle, "AAAA", "the cycle, A presses only");
    let never = of(
        json!({ "fixed": "geo" }),
        json!(["smash", "smash", "smash", "smash", "smash", "smash"]),
    );
    let fixed = Setup::new(vec![gauge(), never])
        .element_cycle(four())
        .unchecked();
    same_every_tick(
        &cycle,
        &fixed,
        "AAAA",
        "a fixed source on a path never pressed",
    );
    for source in [json!("cycle"), json!("last_smash")] {
        let named = Setup::new(vec![gauge(), of(source.clone(), json!("normals"))]).unchecked();
        same_every_tick(&none, &named, "AAAA", &format!("{source} with no cycle"));
        same_every_tick(&none, &named, "AB", &format!("{source} with no cycle, B"));
    }
    let beam_named = Setup::new(vec![gauge(), of_beam(json!("cycle"))])
        .element_cycle(four())
        .unchecked();
    same_every_tick(
        &cycle,
        &beam_named,
        "AAAA",
        "full_gauge with the gauge never full",
    );
}

#[test]
fn the_same_script_with_a_smash_moves_the_hash_and_only_the_smashs_type() {
    let none = Setup::new(vec![gauge()]).unchecked();
    let cycle = Setup::new(vec![gauge()]).element_cycle(four()).unchecked();
    let (a, b) = (trace(&none, "AAB"), trace(&cycle, "AAB"));
    assert!(a.iter().zip(&b).any(|(x, y)| x.0 != y.0), "the hash moves");
    let hits = |t: &[(u64, Vec<DomainEvent>)]| -> Vec<(u32, u32)> {
        t.iter()
            .flat_map(|(_, ev)| ev)
            .filter_map(|e| match e {
                DomainEvent::Hit {
                    source,
                    target,
                    damage,
                    rune: None,
                    ..
                } if crate::id::player_of(*source).is_some() => Some((target.0, *damage)),
                _ => None,
            })
            .collect()
    };
    let (ha, hb) = (hits(&a), hits(&b));
    assert_eq!(ha.len(), hb.len(), "the same hits");
    assert_eq!(
        ha[..ha.len() - 1],
        hb[..hb.len() - 1],
        "the normals are the same"
    );
}

// ---- Savepoints ----

/// Rows 1, 2 and 3, each saved at the smash's first active tick, mid-phase and in the last ticks of
/// its end recovery: the restored run has the same hash on every tick after and the same element
/// on every hit. Mutation: the savepoint reader loading `element_cycle` as 0 turns it red.
#[test]
fn a_savepoint_keeps_the_row_and_the_element_of_a_smash_in_flight() {
    use crate::attack::PhaseKind;
    assert_eq!(
        crate::savepoint::SAVEPOINT_FORMAT,
        22,
        "no format step is taken"
    );
    let shape = json!({ "inline": [
        { "kind": "wind_up", "ticks": 2 }, active(6), { "kind": "recovery", "ticks": 6 }] });
    let setup = Setup::new(Vec::new())
        .element_cycle(four())
        .attack("B", shape)
        .unchecked();
    for row in 1u8..=3 {
        for (extra, kind) in [
            (0u32, PhaseKind::Active),
            (3, PhaseKind::Active),
            (10, PhaseKind::Recovery),
        ] {
            let mut r = rig(&setup, 1);
            for _ in 1..row {
                smash(&mut r);
            }
            r.reset_combo();
            r.tick(Input::default());
            r.tick(press(true));
            while row_of(&mut r, 0) != row {
                r.tick(Input::default());
            }
            r.idle(extra);
            let seen = super::aura_tests::with(&mut r, |w, s| {
                let run = s
                    .runs
                    .iter()
                    .find(|x| crate::sim::attacks::is_combo(s, x))
                    .expect("the smash is in flight");
                crate::sim::attacks::phase(w, run, run.phase as usize).kind
            });
            assert_eq!(seen, kind, "row {row} +{extra}: where the save lands");
            let mut back = restored_rig(&r, &setup);
            assert_eq!(
                back.e.state_hash(),
                r.e.state_hash(),
                "restored at row {row} +{extra}"
            );
            for t in 0..120 {
                r.tick(Input::default());
                back.tick(Input::default());
                assert_eq!(
                    back.e.state_hash(),
                    r.e.state_hash(),
                    "row {row} +{extra} tick {t}"
                );
            }
            assert_eq!(
                hit_types(&back),
                hit_types(&r).split_off(hit_types(&r).len() - hit_types(&back).len()),
                "row {row} +{extra}"
            );
            assert_eq!(row_of(&mut back, 0), row, "row {row} +{extra}");
        }
    }
}

#[test]
fn a_row_past_a_shorter_list_loads_and_the_next_smash_reads_it_modulo() {
    let setup = Setup::new(Vec::new())
        .element_cycle(json!({ "elements": ["pyro", "hydro"] }))
        .unchecked();
    let mut r = rig(&setup, 1);
    st(&mut r.e).players[ME].combat.element_cycle = 3;
    let mut back = restored_rig(&r, &setup);
    assert_eq!(row_of(&mut back, 0), 3);
    assert_eq!(smash(&mut back), vec![Some(T::Hydro)]);
    assert_eq!(row_of(&mut back, 0), 0);
}

// ---- Shapes of a smash's attack ----

fn active(ticks: u32) -> Value {
    json!({ "kind": "active", "ticks": ticks, "type": "slash", "damage": 10, "rehit_ticks": 1,
        "hit_box": { "type": "circle", "radius": 20_000,
                     "offset": { "forward": 0, "right": 0 } } })
}

/// Two active phases with a wind-up between them move the row once, and both deal the element.
#[test]
fn a_second_active_phase_after_a_gap_does_not_advance_again() {
    let two = json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 }, active(4), { "kind": "wind_up", "ticks": 4 },
        active(4), { "kind": "recovery", "ticks": 4 }] });
    let setup = Setup::new(Vec::new())
        .element_cycle(four())
        .attack("B", two)
        .unchecked();
    let mut r = rig(&setup, 1);
    assert_eq!(walked(&mut r, "B"), vec![Some(T::Pyro)]);
    assert_eq!(row_of(&mut r, 0), 1);
}

/// A smash with no wind-up moves the row on its press tick.
#[test]
fn a_smash_with_no_wind_up_advances_on_its_press_tick() {
    let one = json!({ "inline": [active(4), { "kind": "recovery", "ticks": 4 }] });
    let setup = Setup::new(Vec::new())
        .element_cycle(four())
        .attack("B", one)
        .unchecked();
    let mut r = rig(&setup, 1);
    r.tick(Input::default());
    assert_eq!(row_of(&mut r, 0), 0);
    r.tick(press(true));
    assert_eq!(row_of(&mut r, 0), 1);
}

/// The area a smash's phase opens is in the smash's element and keeps it after the row moves on.
#[test]
fn an_opened_area_takes_the_smashs_element_and_keeps_it() {
    let node = json!({ "anchor": "place", "ticks": 600, "rate_ticks": 5,
        "shape": { "type": "circle", "radius": 20 * 256 }, "damage_pct": 100 });
    let lingering = json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "type": "strike", "ticks": 2, "linger": node,
          "hit_box": { "type": "circle", "radius": 20 * 256,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 3 }] });
    let setup = Setup::new(Vec::new())
        .element_cycle(four())
        .attack("B", lingering)
        .unchecked();
    let mut r = rig(&setup, 1);
    r.walk("B", 0);
    r.idle(5);
    assert_eq!(st(&mut r.e).lingers[0].damage_type, Some(T::Pyro));
    smash(&mut r);
    let types: Vec<_> = st(&mut r.e).lingers.iter().map(|l| l.damage_type).collect();
    assert_eq!(types, vec![Some(T::Pyro), Some(T::Hydro)]);
}

// ---- Plan gaps: cancels, the dash branch, other runs, the aura and orbs ----

/// A smash of a 6-tick wind-up, 4 active ticks and a recovery.
fn long_wind_up() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 6 }, active(4), { "kind": "recovery", "ticks": 4 }] })
}

fn evade() -> Input {
    Input {
        evade: true,
        ..Input::default()
    }
}

/// An evade in the smash's wind-up cancels it before the cycle moves; one after its first active
/// tick finds the row already moved. Mutation: `advance_run` without its `Active` test moves the
/// row at the wind-up (the first case reads 1).
#[test]
fn a_smash_cancelled_in_its_wind_up_leaves_row_0_and_after_its_first_active_tick_row_1() {
    let setup = Setup::new(Vec::new())
        .element_cycle(four())
        .attack("B", long_wind_up())
        .unchecked();
    let mut r = rig(&setup, 1);
    r.tick(Input::default());
    r.tick(press(true));
    r.tick(Input::default());
    assert_eq!(row_of(&mut r, 0), 0, "in the wind-up");
    r.tick(evade());
    r.idle(60);
    assert_eq!(row_of(&mut r, 0), 0, "cancelled in the wind-up");
    assert!(hit_types(&r).is_empty(), "the smash never hit");

    let mut r = rig(&setup, 1);
    r.tick(Input::default());
    r.tick(press(true));
    let mut waited = 0;
    while row_of(&mut r, 0) == 0 {
        r.tick(Input::default());
        waited += 1;
        assert!(waited < 30, "the smash never goes active");
    }
    r.tick(evade());
    r.idle(60);
    assert_eq!(
        row_of(&mut r, 0),
        1,
        "cancelled after its first active tick"
    );
}

/// A smash taken in the dash branch moves the row and takes the element; a style's `steps`
/// selector never selects a dash step, so it keeps the base smash's reading. Mutation: `selected`
/// passing `false` for the dash flag gives the dash smash the fixed Geo.
#[test]
fn a_dash_smash_advances_the_row_and_element_of_never_selects_a_dash_step() {
    let dash_smash = |r: &mut Rig| {
        r.reset_combo();
        {
            let p = &mut st(&mut r.e).players[ME];
            p.combo.dash_strike_left = 1_000;
        }
        let before = hit_types(r).len();
        r.tick(Input::default());
        r.tick(press(true));
        assert!(
            st(&mut r.e).players[ME].combo.dash,
            "the smash is a dash step"
        );
        r.idle(80);
        hit_types(r).split_off(before)
    };
    let mut r = cycle_rig(1);
    assert_eq!(dash_smash(&mut r), vec![Some(T::Pyro)]);
    assert_eq!(row_of(&mut r, 0), 1);
    assert_eq!(dash_smash(&mut r), vec![Some(T::Hydro)]);
    assert_eq!(row_of(&mut r, 0), 2);

    let mut r = styled_rig(
        four(),
        vec![of(json!({ "fixed": "geo" }), json!("smashes"))],
    );
    assert_eq!(
        smash(&mut r),
        vec![Some(T::Geo)],
        "a combo smash is selected"
    );
    assert_eq!(row_of(&mut r, 0), 1, "the base smash still moves the row");
    assert_eq!(
        dash_smash(&mut r),
        vec![Some(T::Hydro)],
        "a dash smash is not"
    );
    assert_eq!(row_of(&mut r, 0), 2);
}

/// A run that is not the player's combo step (another slot: a companion's or an on-hit rune's;
/// an enemy's owner) neither advances the row nor takes the element. The control run, the same
/// run untouched, does both. Mutations: dropping `is_combo`'s test in `read` gives the slot case
/// the element and the row. (`of_id`'s `?` after it is not reachable on its own: `is_combo` already
/// needs the owner to be a present player or slot 0, which cannot leave.)
#[test]
fn a_companion_a_rune_and_an_enemy_run_neither_advance_the_row_nor_change_type() {
    use crate::sim::attacks::phase;
    let mut r = cycle_rig(1);
    r.reset_combo();
    r.tick(Input::default());
    r.tick(press(true));
    let mut waited = 0;
    while row_of(&mut r, 0) == 0 {
        r.tick(Input::default());
        waited += 1;
        assert!(waited < 30, "the smash never goes active");
    }
    let foe = r.foes[0];
    let slot_other = crate::sim::player::COMBO_SLOT.wrapping_add(1);
    super::aura_tests::with(&mut r, |w, s| {
        let i = s
            .runs
            .iter()
            .position(|x| crate::sim::attacks::is_combo(s, x))
            .expect("the smash's run");
        assert_eq!(
            phase(w, &s.runs[i], s.runs[i].phase as usize).kind,
            crate::attack::PhaseKind::Active
        );
        let own = s.runs[i].clone();
        // The control: the run reads the cycle's previous place and moves the row on again.
        assert_eq!(crate::sim::element::run_element(w, s, &own), Some(T::Pyro));
        s.players[ME].combat.element_cycle = 0;
        crate::sim::element::advance(w, s, i);
        assert_eq!(
            s.players[ME].combat.element_cycle, 1,
            "the control advances"
        );
        for (what, edit) in [
            ("a companion's or rune's slot", 0u8),
            ("an enemy's run", 1u8),
        ] {
            s.players[ME].combat.element_cycle = 0;
            let mut run = own.clone();
            if edit == 0 {
                run.slot = slot_other;
            } else {
                run.owner = foe;
            }
            assert_eq!(crate::sim::element::run_element(w, s, &run), None, "{what}");
            s.runs[i] = run;
            crate::sim::element::advance(w, s, i);
            assert_eq!(
                s.players[ME].combat.element_cycle, 0,
                "{what} moves nothing"
            );
            s.runs[i] = own.clone();
        }
    });
}

/// The aura's variant is the element's index: 3 (pyro) after the first smash, 4 (hydro) after the
/// second. Mutation: `type_of` ignoring the run's element leaves the phase's own (none, no aura).
#[test]
fn the_aura_variant_is_3_after_the_first_smash_and_4_after_the_second() {
    let setup = Setup::new(Vec::new())
        .element_cycle(four())
        .status_rows(super::aura_tests::table_of(
            super::aura_tests::pub_row_aura(),
            0,
        ))
        .unchecked();
    let mut r = rig(&setup, 1);
    let variant = |r: &mut Rig| -> Vec<u8> {
        super::aura_tests::aura_of(r, crate::sim::entity::Who::Enemy(0))
            .iter()
            .map(|c| c.variant)
            .collect()
    };
    smash(&mut r);
    assert_eq!(variant(&mut r), vec![3]);
    r.idle(120);
    smash(&mut r);
    assert_eq!(variant(&mut r), vec![4]);
}

/// A smash's wind-up that opens a zone reads the element the smash is about to take (the row has
/// not moved yet): the first zone is pyro, and it keeps pyro when a second smash moves the row on
/// and opens a hydro one. (A player's attack cannot fire an orb: the validator refuses it, so the
/// zone is the spawned thing a wind-up can carry; the area's own pin is `an_opened_area_...`.)
/// Mutation: dropping the `!moved` arm of `run_element` gives the first zone the place before the
/// row (cryo).
#[test]
fn a_zone_opened_in_a_wind_up_takes_the_coming_element_and_keeps_it() {
    let zone = json!({ "type": "zone", "shape": { "type": "circle", "radius": 4096 },
        "wind_up_ticks": 0, "active_ticks": 600 });
    let shot = json!({ "inline": [
        { "kind": "wind_up", "ticks": 3, "damage": 10, "spawn": [zone] },
        active(2), { "kind": "recovery", "ticks": 2 }] });
    let setup = Setup::new(Vec::new())
        .element_cycle(four())
        .attack("B", shot)
        .unchecked();
    let mut r = rig(&setup, 1);
    let kinds = |r: &mut Rig| -> Vec<Option<T>> {
        st(&mut r.e).zones.iter().map(|z| z.damage_type).collect()
    };
    smash(&mut r);
    assert_eq!(kinds(&mut r), vec![Some(T::Pyro)]);
    smash(&mut r);
    assert_eq!(kinds(&mut r), vec![Some(T::Pyro), Some(T::Hydro)]);
}
