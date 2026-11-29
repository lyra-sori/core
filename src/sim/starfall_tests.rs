//! The Staff's `crescendo` (ADR-SIM-9 points 5 to 7): each combo smash reads the A presses of its
//! combo path into a wider burst, a longer aura and a larger stagger fill. A child of
//! `down_tests`, using its rig; every number is a test value, not content.

use super::aura_tests::{ALL, setup_with, with};
use super::*;
use crate::sim::world::CrescendoGrant;

fn crescendo(burst: u32, aura: u32, stagger: u32, stop: u32) -> Value {
    json!({ "type": "crescendo", "burst_pct": burst, "aura_pct": aura,
        "stagger_pct": stagger, "hit_stop_ticks": stop })
}

/// A smash with one circle box of 100 px, a stagger of 25, of `element`.
fn smash_attack(element: Option<&str>) -> Value {
    let mut phase = json!({ "kind": "active", "ticks": 3, "damage": 1000, "stagger": 25,
        "hit_box": { "type": "circle", "radius": 25_600,
                     "offset": { "forward": 0, "right": 0 } } });
    if let Some(e) = element {
        phase["type"] = json!(e);
    }
    json!({ "inline": [phase, { "kind": "recovery", "ticks": 10 }] })
}

/// A setup whose every smash step the tests press is the attack above, the level 0 kinds named.
fn setup(kinds: Vec<Value>, element: Option<&str>) -> Setup {
    let mut s = Setup::new(kinds).unchecked();
    for p in ["B", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB"] {
        s = s.attack(p, smash_attack(element));
    }
    s
}

/// The aura row of the aura tests: ticks 300, every cooldown 60 (the area's 30).
fn aura_table() -> Vec<Value> {
    let mut a = json!({ "id": "aura", "targets": ALL, "stack_cap": 1, "ticks": 300 });
    a["aura"] = json!({
        "elements": ["pyro", "hydro", "electro", "cryo", "dendro"],
        "apply_cooldowns": { "normals": 60, "smashes": 60, "area": 30 }
    });
    vec![a]
}

/// `width_pct` of player 0's combo run once `presses` are walked (the last starts the run).
fn width_of(r: &mut Rig, presses: &str) -> u32 {
    r.walk(presses, 0);
    let s = st(&mut r.e);
    let me = s.players.id(slot(0));
    s.runs
        .iter()
        .find(|x| x.owner == me && x.slot == 0)
        .map(|x| x.width_pct)
        .expect("the combo run")
}

fn width_in(kinds: Vec<Value>, presses: &str) -> u32 {
    width_of(&mut rig(&setup(kinds, None), 1), presses)
}

#[test]
fn held_at_scales_each_total_by_the_presses_and_holds_each_cap() {
    let a = CrescendoGrant {
        burst_pct: 10,
        aura_pct: 30,
        stagger_pct: 30,
        hit_stop_ticks: 2,
    };
    let g = |n, b: CrescendoGrant| {
        let h = b.held_at(n);
        (h.burst_pct, h.aura_pct, h.stagger_pct, h.hit_stop_ticks)
    };
    assert_eq!(g(0, a), (0, 0, 0, 0));
    assert_eq!(g(1, a), (10, 30, 30, 2));
    assert_eq!(g(4, a), (40, 120, 120, 8));
    assert_eq!(g(5, a), (50, 150, 150, 10));
    let b = CrescendoGrant {
        burst_pct: 25,
        aura_pct: 250,
        stagger_pct: 250,
        hit_stop_ticks: 7,
    };
    assert_eq!(g(4, b), (100, 1000, 1000, 28));
    assert_eq!(g(5, b), (100, 1000, 1000, 30));
}

#[test]
fn the_burst_widens_a_smash_by_its_presses() {
    let k = || vec![crescendo(10, 0, 0, 0)];
    let none = width_in(Vec::new(), "B");
    assert_eq!(width_in(k(), "B"), none, "n = 0 changes nothing");
    let mut r = rig(&setup(k(), None), 1);
    assert_eq!(width_of(&mut r, "AB"), none + 10);
    let mut r = rig(&setup(k(), None), 1);
    assert_eq!(width_of(&mut r, "AAAAB"), none + 40);
}

#[test]
fn the_burst_total_is_held_at_its_cap() {
    let k = vec![crescendo(25, 0, 0, 0)];
    let none = width_in(Vec::new(), "B");
    assert_eq!(width_in(k.clone(), "AAAAB"), none + 100);
    assert_eq!(width_in(k, "AAAAAB"), none + 100, "125 held to 100");
}

#[test]
fn a_normal_step_takes_no_burst() {
    let k = vec![crescendo(10, 0, 0, 0)];
    let none = width_in(Vec::new(), "AAAA");
    assert_eq!(width_in(k, "AAAA"), none);
}

#[test]
fn a_foe_at_the_burst_edge_is_missed_before_and_hit_after() {
    // 100 px circle: a foe 150 px out is outside it at n = 0 and inside it at 10 percent x 4.
    let hit_at = |presses: &str, kinds: Vec<Value>| {
        let mut r = rig(&setup(kinds, None), 1);
        r.at = vec![150];
        r.walk(presses, 30);
        r.dealt > 0
    };
    let k = || vec![crescendo(20, 0, 0, 0)];
    assert!(!hit_at("B", k()));
    assert!(hit_at("AAAAB", k()));
}

/// The gauge an elite holds after one smash of `presses`.
fn gauge_after(kinds: Vec<Value>, presses: &str) -> u32 {
    let mut r = elite_rig(&setup(kinds, None), 1, 10_000);
    r.walk(presses, 30);
    elite_gauge(&mut r, 0).0
}

#[test]
fn the_stagger_fill_grows_by_its_presses_truncated() {
    let k = || vec![crescendo(0, 0, 30, 0)];
    assert_eq!(gauge_after(Vec::new(), "AAAAB"), 25);
    assert_eq!(gauge_after(k(), "B"), 25);
    assert_eq!(gauge_after(k(), "AAAAB"), 25 * 220 / 100);
    assert_eq!(gauge_after(k(), "AAAAAB"), 25 * 250 / 100);
}

#[test]
fn a_normal_step_fills_no_more() {
    // The normal step names a stagger of 25 itself, so the scaling arm is the only thing that
    // could move it: 25 stays 25 with the grant (30 x 3 A presses would make it 25 * 190 / 100).
    let gauge = |kinds: Vec<Value>| {
        let s = setup(kinds, None).attack("AAAA", smash_attack(None));
        let mut r = elite_rig(&s, 1, 10_000);
        r.walk("AAAA", 30);
        elite_gauge(&mut r, 0).0
    };
    assert_eq!(gauge(Vec::new()), 25);
    assert_eq!(gauge(vec![crescendo(0, 0, 30, 0)]), 25);
}

/// The ticks the pyro aura holds on the foe after a smash of `presses`, and its event length.
fn aura_setup(kinds: Vec<Value>, ticks: u32, element: &str) -> Setup {
    let mut a = aura_table();
    a[0]["ticks"] = json!(ticks);
    let mut s = setup_with(a, kinds);
    for p in ["B", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB"] {
        s = s.attack(p, smash_attack(Some(element)));
    }
    s
}

/// What the pyro aura on the foe holds after a smash of `presses`: its length and the length the
/// `StatusApplied` event reported.
fn aura_after(kinds: Vec<Value>, ticks: u32, presses: &str) -> (u32, u32) {
    let mut r = rig(&aura_setup(kinds, ticks, "pyro"), 1);
    r.walk(presses, 2);
    let c = st(&mut r.e).enemies[0]
        .statuses
        .content
        .iter()
        .next()
        .cloned()
        .expect("laid");
    let ev = r
        .log
        .iter()
        .find_map(|(_, e)| match e {
            DomainEvent::StatusApplied {
                status,
                duration_ticks,
                ..
            } if status.as_str() == "aura" => Some(*duration_ticks),
            _ => None,
        })
        .expect("the lay's event");
    (c.total, ev)
}

#[test]
fn the_aura_a_smash_lays_lasts_longer_by_its_presses() {
    let k = || vec![crescendo(0, 30, 0, 0)];
    assert_eq!(aura_after(k(), 300, "B"), (300, 300));
    assert_eq!(aura_after(k(), 300, "AAAAB"), (660, 660));
    assert_eq!(aura_after(k(), 300, "AAAAAB"), (750, 750));
}

#[test]
fn the_aura_length_is_held_at_the_status_bound() {
    // 250 x 4 presses is held to 1,000 percent: 18,000 x 11 would pass the 36,000 bound.
    assert_eq!(
        aura_after(vec![crescendo(0, 250, 0, 0)], 18_000, "AAAAB").0,
        36_000
    );
}

#[test]
fn the_aura_length_rounds_a_bonus_up() {
    assert_eq!(
        aura_after(vec![crescendo(0, 30, 0, 0)], 7, "AB").0,
        10,
        "7 + ceil(2.1)"
    );
}

#[test]
fn a_normal_step_lays_the_plain_length() {
    let mut s = aura_setup(vec![crescendo(0, 30, 0, 0)], 300, "pyro");
    s = s.attack(
        "AAAA",
        json!({ "inline": [{ "kind": "active", "ticks": 3, "damage": 1000, "type": "pyro",
        "hit_box": { "type": "circle", "radius": 25_600, "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 10 }] }),
    );
    let mut r = rig(&s, 1);
    r.walk("AAAA", 2);
    let c = st(&mut r.e).enemies[0]
        .statuses
        .content
        .iter()
        .next()
        .cloned()
        .expect("laid");
    assert_eq!(c.total, 300);
}

/// The every-tick record of a script of presses: the events and the hash after each tick.
fn played(setup: &Setup, presses: &[&str]) -> (Vec<(u32, DomainEvent)>, Vec<u64>) {
    let mut r = elite_rig(setup, 1, 10_000);
    r.trace = Some(Vec::new());
    r.idle(80);
    for p in presses {
        r.reset_combo();
        r.walk(p, 120);
    }
    (r.log, r.trace.unwrap_or_default())
}

const SCRIPT: [&str; 4] = ["B", "AAAAB", "AB", "AAAAAB"];

#[test]
fn a_crescendo_naming_only_the_stop_moves_nothing() {
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &SCRIPT);
    let stop = played(
        &aura_setup(vec![crescendo(0, 0, 0, 30)], 300, "pyro"),
        &SCRIPT,
    );
    assert!(none.0 == stop.0, "the same events");
    assert_eq!(none.1, stop.1, "the same hash every tick");
}

#[test]
fn a_crescendo_with_no_a_press_before_a_smash_moves_nothing() {
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &["B", "B"]);
    let named = played(
        &aura_setup(vec![crescendo(25, 250, 250, 7)], 300, "pyro"),
        &["B", "B"],
    );
    assert!(none.0 == named.0, "the same events");
    assert_eq!(none.1, named.1, "the same hash every tick");
}

#[test]
fn a_crescendo_with_a_press_before_a_smash_moves_the_run() {
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &SCRIPT);
    let named = played(
        &aura_setup(vec![crescendo(10, 30, 30, 2)], 300, "pyro"),
        &SCRIPT,
    );
    assert!(none.0 != named.0, "the events differ (the aura length)");
    let first = none.1.iter().zip(&named.1).position(|(a, b)| a != b);
    assert!(first.is_some(), "the hash moves");
}

#[test]
fn the_encore_wave_presses_do_not_count_for_the_burst() {
    // An encore window running with a wave of 3 presses: the burst still counts the path's four.
    let encore = json!({ "type": "encore", "step": ["main", "main", "main", "main", "main", "smash"],
        "skip_presses": 3, "ticks": 300, "speed_pct": 25, "wave_presses": 3 });
    let kinds = vec![crescendo(10, 0, 0, 0), encore];
    let none = width_in(Vec::new(), "B");
    let mut r = rig(&setup(kinds, None), 1);
    st(&mut r.e).players[slot(0)].combat.encore_ticks = 200;
    assert_eq!(width_of(&mut r, "AAAAB"), none + 40, "not 70");
}
