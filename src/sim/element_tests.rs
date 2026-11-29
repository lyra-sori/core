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
