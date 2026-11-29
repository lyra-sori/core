//! `per_reaction`: a style whose gauge names it adds that much to its weapon gauge at the one
//! place `reactions::react` counts a reaction (the owner's hit only), held to the bar's room. A
//! child of `down_tests` beside `reaction_tests`, on its rig and its nine-reaction table; every
//! number is a test value. "Gauge" is `weapon_gauge`.

use super::aura_tests::{HYDRO, PYRO, Src, hit, hit_as, id_of, idle, put_slot, slot_of, with};
use super::reaction_tests::{reactions, rows};
use super::*;
use crate::attack::DamageType;
use crate::input::Input;
use crate::rune::Rune;
use crate::sim::entity::Who;
use serde_json::{Value, json};

const AURA: u8 = super::aura_tests::AURA;
/// The variant of a Pyro aura in the test table (the aura of `reaction_tests`).
const PYRO_VARIANT: u8 = 3;

pub(super) fn spend() -> Value {
    json!({ "type": "full_smash", "attack": { "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
          "hit_box": { "type": "circle", "radius": 12000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 6 }] } })
}

/// A gauge 100 long, `step_cap` 3, naming `per_reaction`.
pub(super) fn gauge(per_reaction: u32) -> Value {
    json!({ "type": "gauge", "max": 100, "step_cap": 3, "per_reaction": per_reaction,
        "spend": spend() })
}

pub(super) fn setup_with(kinds: Vec<Value>, rx: Vec<Value>) -> Setup {
    Setup::new(kinds)
        .smash_effect(Value::Null)
        .status_rows(rows())
        .reactions(rx)
        .unchecked()
}

/// `foes` foes standing at `REACH`, every match-up neutral, for `players` players.
pub(super) fn rig_k(kinds: Vec<Value>, foes: u32, players: u8) -> Rig {
    let mut r = rig_party(&setup_with(kinds, reactions()), foes, players);
    r.at = vec![REACH; foes as usize];
    r.place();
    neutral_of(&mut r);
    r
}

fn neutral_of(r: &mut Rig) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let defs: Vec<_> = state.enemies.iter().map(|x| x.def).collect();
    let w = std::sync::Arc::make_mut(world);
    for d in defs {
        w.defs.agent_mut(d).profile = None;
    }
}

/// Enemy `i` holds a Pyro aura laid by player `who`.
fn pyro_on(r: &mut Rig, i: usize, who: u8) {
    let p = id_of(r, who);
    put_slot(r, Who::Enemy(i), slot_of(AURA, PYRO_VARIANT, p, 300, 1));
}

fn gauge_of(r: &mut Rig, who: u8) -> u32 {
    with(r, |_, s| s.players[slot(who)].combat.weapon_gauge)
}

fn step_fill(r: &mut Rig) -> u32 {
    with(r, |_, s| s.players[slot(0)].combat.gauge_step_fill)
}

/// The events as `(label, amount, value, full)`: what the order test reads.
fn labels(ev: &[DomainEvent]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::Reaction { .. } => Some("reaction".to_string()),
            DomainEvent::GaugeFilled {
                amount,
                value,
                full,
                ..
            } => Some(format!("gauge {amount} {value} {full}")),
            DomainEvent::Hit { .. } => Some("hit".to_string()),
            _ => None,
        })
        .collect()
}

pub(super) fn filled(ev: &[DomainEvent]) -> Vec<(u32, u32, bool)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::GaugeFilled {
                amount,
                value,
                full,
                ..
            } => Some((*amount, *value, *full)),
            _ => None,
        })
        .collect()
}

/// Player 0's Hydro normal on enemy `i`'s Pyro aura (laid first): the events.
pub(super) fn vaporize(r: &mut Rig, i: usize) -> Vec<DomainEvent> {
    pyro_on(r, i, 0);
    hit(r, 0, Who::Enemy(i), HYDRO, Src::Normal, 1000)
}

// ---- credit and order ----

#[test]
fn one_reaction_adds_per_reaction_between_the_reaction_and_its_burst() {
    let mut r = rig_k(vec![gauge(5)], 2, 1);
    let ev = vaporize(&mut r, 0);
    assert_eq!(
        labels(&ev),
        ["hit", "reaction", "gauge 5 5 false", "hit"],
        "the hit, the reaction, the fill, then the burst"
    );
    assert_eq!(gauge_of(&mut r, 0), 5);
    assert_eq!(step_fill(&mut r), 0, "no step fill");
    let ev = vaporize(&mut r, 1);
    assert_eq!(filled(&ev), [(5, 10, false)]);
    assert_eq!(gauge_of(&mut r, 0), 10);
}

#[test]
fn per_reaction_does_not_pass_step_cap_and_a_style_naming_none_fills_nothing() {
    // step_cap is 3 and per_reaction 5: the cap does not hold it.
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    vaporize(&mut r, 0);
    assert_eq!(gauge_of(&mut r, 0), 5);
    for kinds in [vec![gauge(0)], vec![]] {
        let mut r = rig_k(kinds, 1, 1);
        let ev = vaporize(&mut r, 0);
        assert_eq!(filled(&ev), []);
        assert_eq!(gauge_of(&mut r, 0), 0);
    }
}

// ---- the bar ----

#[test]
fn the_fill_is_held_to_the_rooms_and_a_full_bar_says_nothing() {
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 98;
    let ev = vaporize(&mut r, 0);
    assert_eq!(filled(&ev), [(2, 100, true)]);
    assert_eq!(gauge_of(&mut r, 0), 100);
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 100;
    let ev = vaporize(&mut r, 0);
    assert_eq!(filled(&ev), []);
    assert_eq!(gauge_of(&mut r, 0), 100);
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 95;
    let ev = vaporize(&mut r, 0);
    assert_eq!(filled(&ev), [(5, 100, true)], "exactly the room");
}

#[test]
fn a_per_reaction_of_the_whole_bar_fills_it_from_one_reaction() {
    let mut r = rig_k(vec![gauge(100)], 1, 1);
    let ev = vaporize(&mut r, 0);
    assert_eq!(filled(&ev), [(100, 100, true)]);
}

// ---- the cap of 16 ----

fn many(per: u32, n: u32) -> (Vec<(u32, u32, bool)>, u32) {
    let mut r = rig_k(vec![gauge(per)], n, 1);
    let mut all = Vec::new();
    for i in 0..n as usize {
        all.extend(filled(&vaporize(&mut r, i)));
    }
    let v = gauge_of(&mut r, 0);
    (all, v)
}

#[test]
fn the_17th_reaction_of_a_tick_credits_nothing() {
    let (all, v) = many(5, 17);
    assert_eq!(v, 80);
    assert_eq!(all.len(), 16);
    assert!(all.iter().all(|f| f.0 == 5));
    assert_eq!(all[15], (5, 80, false));
}

#[test]
fn seven_a_reaction_reaches_98_then_adds_the_last_2_and_then_nothing() {
    let (all, v) = many(7, 16);
    assert_eq!(v, 100);
    assert_eq!(all.len(), 15, "the 16th finds the bar full");
    assert_eq!(all[13], (7, 98, false));
    assert_eq!(all[14], (2, 100, true));
}

// ---- who ----

#[test]
fn a_hit_of_player_1_on_player_0s_aura_credits_player_1_alone() {
    let mut r = rig_k(vec![gauge(5)], 1, 2);
    pyro_on(&mut r, 0, 0);
    let ev = hit(&mut r, 1, Who::Enemy(0), HYDRO, Src::Normal, 1000);
    assert_eq!(filled(&ev).len(), 1);
    assert_eq!((gauge_of(&mut r, 0), gauge_of(&mut r, 1)), (0, 5));
}

#[test]
fn a_downed_owner_is_credited_nothing() {
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    st(&mut r.e).players[slot(0)].hp = 0;
    let ev = vaporize(&mut r, 0);
    assert_eq!(filled(&ev), []);
    assert_eq!(gauge_of(&mut r, 0), 0);
}

// ---- which reactions count ----

#[test]
fn only_a_reaction_react_counts_is_credited() {
    // An inert row (cryo on a dendro aura), a pair with no row, a dot, a chain, a hostile hit.
    let cryo = DamageType::Cryo;
    for (held_variant, element, src) in [
        (
            u8::try_from(DamageType::Dendro.index()).unwrap(),
            cryo,
            Src::Normal,
        ), // an inert row
        (PYRO_VARIANT, cryo, Src::Normal), // a pair with no row
        (PYRO_VARIANT, HYDRO, Src::Dot),
        (PYRO_VARIANT, HYDRO, Src::Chain),
        (PYRO_VARIANT, HYDRO, Src::Hostile),
    ] {
        let mut r = rig_k(vec![gauge(5)], 1, 1);
        let p = id_of(&mut r, 0);
        put_slot(
            &mut r,
            Who::Enemy(0),
            slot_of(AURA, held_variant, p, 300, 1),
        );
        let ev = hit(&mut r, 0, Who::Enemy(0), element, src, 1000);
        assert_eq!(filled(&ev), [], "held {held_variant}");
        assert_eq!(gauge_of(&mut r, 0), 0);
    }
    // A companion's hit on a Pyro aura the player laid: no reaction, no credit, to nobody.
    let mut r = rig_k(vec![gauge(5)], 2, 2);
    let mut c = st(&mut r.e).enemies[1].clone();
    c.id = EntityId(st(&mut r.e).next_id);
    st(&mut r.e).next_id += 1;
    let cid = c.id;
    st(&mut r.e).companions.push(c);
    pyro_on(&mut r, 0, 0);
    let ev = hit_as(
        &mut r,
        0,
        Some(cid),
        Who::Enemy(0),
        Some(HYDRO),
        Src::Normal,
        1000,
    );
    assert_eq!(filled(&ev), [], "a companion's hit");
    assert!(!labels(&ev).contains(&"reaction".to_string()));
    assert_eq!((gauge_of(&mut r, 0), gauge_of(&mut r, 1)), (0, 0));
}

#[test]
fn a_lethal_hit_and_a_hit_inside_the_cooldown_credit_nothing() {
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    pyro_on(&mut r, 0, 0);
    st(&mut r.e).enemies[0].hp = 1000;
    let ev = hit(&mut r, 0, Who::Enemy(0), HYDRO, Src::Normal, 1000);
    assert_eq!(filled(&ev), [], "lethal");
    // A reaction sets the class cooldown; the next pair inside it does not react.
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    vaporize(&mut r, 0);
    assert_eq!(gauge_of(&mut r, 0), 5);
    pyro_on(&mut r, 0, 0);
    let ev = hit(&mut r, 0, Who::Enemy(0), HYDRO, Src::Normal, 1000);
    assert_eq!(filled(&ev), [], "inside the cooldown, not forced");
    assert_eq!(gauge_of(&mut r, 0), 5);
}

fn force_kind() -> Value {
    json!({ "type": "reaction_force", "steps": "normals" })
}

#[test]
fn a_forced_reaction_inside_the_cooldown_credits_once() {
    let mut r = rig_k(vec![gauge(5), force_kind()], 1, 1);
    vaporize(&mut r, 0);
    assert_eq!(gauge_of(&mut r, 0), 5);
    pyro_on(&mut r, 0, 0);
    let ev = hit(&mut r, 0, Who::Enemy(0), HYDRO, Src::Normal, 1000);
    assert_eq!(filled(&ev), [(5, 10, false)]);
}

#[test]
fn a_keeping_row_and_a_runes_reaction_credit_once_each() {
    // Burning: a pyro hit on a dendro aura keeps the aura.
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    hit(
        &mut r,
        0,
        Who::Enemy(0),
        DamageType::Dendro,
        Src::Normal,
        1000,
    );
    idle(&mut r, 61);
    let ev = hit(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 1000);
    assert_eq!(filled(&ev), [(5, 5, false)], "burning keeps its aura");
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    pyro_on(&mut r, 0, 0);
    let ev = hit(
        &mut r,
        0,
        Who::Enemy(0),
        HYDRO,
        Src::Rune(Rune::Explosion),
        1000,
    );
    assert_eq!(filled(&ev), [(5, 5, false)], "a rune's reaction");
}

// ---- the full-gauge attack ----

#[test]
fn the_full_gauge_attack_running_credits_none_and_the_same_reaction_after_it_credits_5() {
    let mut r = rig_k(vec![gauge(5)], 1, 1);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 100;
    r.walk("B", 0);
    let live = |r: &mut Rig| {
        with(r, |w, s| {
            s.runs
                .iter()
                .any(|x| crate::sim::hit_boxes::is_full_gauge_run(w, s, slot(0), x))
        })
    };
    assert!(live(&mut r), "the full-gauge attack is running");
    let spent = gauge_of(&mut r, 0);
    let ev = vaporize(&mut r, 0);
    assert_eq!(filled(&ev), [], "none while it runs");
    assert_eq!(gauge_of(&mut r, 0), spent);
    for _ in 0..120 {
        if !live(&mut r) {
            break;
        }
        idle(&mut r, 1);
    }
    assert!(!live(&mut r));
    idle(&mut r, 61);
    let before = gauge_of(&mut r, 0);
    let ev = vaporize(&mut r, 0);
    assert_eq!(filled(&ev), [(5, before + 5, false)]);
}

/// Whether player `i` is running its full-gauge attack.
fn live(r: &mut Rig, i: u8) -> bool {
    with(r, |w, s| {
        s.runs
            .iter()
            .any(|x| crate::sim::hit_boxes::is_full_gauge_run(w, s, slot(i), x))
    })
}

/// Player `i` is running its full-gauge attack: the bar full, a smash pressed by `i` alone (the
/// combo helpers read slot 0's depth).
fn running(r: &mut Rig, i: u8) {
    st(&mut r.e).players[slot(i)].combat.weapon_gauge = 100;
    r.tick_who(&[i], Input::default());
    r.tick_who(&[i], super::press(true));
    for _ in 0..30 {
        if live(r, i) {
            break;
        }
        r.tick_who(&[i], Input::default());
    }
    assert!(live(r, i), "player {i}'s full-gauge attack is running");
}

/// Player `who`'s Hydro normal on enemy 0's Pyro aura (player 0's): the events.
fn react_as(r: &mut Rig, who: u8) -> Vec<DomainEvent> {
    pyro_on(r, 0, who);
    hit(r, who, Who::Enemy(0), HYDRO, Src::Normal, 1000)
}

#[test]
fn the_full_gauge_guard_is_the_owners_own_run() {
    for (runner, reactor) in [(1u8, 0u8), (0, 1)] {
        let mut r = rig_k(vec![gauge(5)], 1, 2);
        running(&mut r, runner);
        let spent = gauge_of(&mut r, runner);
        let ev = react_as(&mut r, reactor);
        assert_eq!(
            filled(&ev),
            [(5, 5, false)],
            "player {reactor} credits 5 while player {runner} runs its attack"
        );
        assert_eq!(gauge_of(&mut r, reactor), 5);
        assert_eq!(
            gauge_of(&mut r, runner),
            spent,
            "the runner is not credited"
        );
    }
}

// ---- dormancy ----

/// 600 ticks of one script: every 70 ticks (past the 60-tick cooldown) a combo hit on enemy 0 of
/// the next element of Pyro, Hydro, Pyro, Cryo, Hydro. The state hash after every tick and every
/// event, the hits' own included.
fn script(kinds: Vec<Value>, rx: Vec<Value>) -> Vec<(u64, Vec<String>)> {
    let mut r = rig_party(&setup_with(kinds, rx), 1, 1);
    r.at = vec![REACH];
    r.place();
    neutral_of(&mut r);
    let elements = [PYRO, HYDRO, PYRO, DamageType::Cryo, HYDRO];
    let mut log = Vec::new();
    for t in 0..600usize {
        let mut text = Vec::new();
        if t % 70 == 0 {
            let ev = hit(
                &mut r,
                0,
                Who::Enemy(0),
                elements[(t / 70) % 5],
                Src::Normal,
                1000,
            );
            text.extend(ev.iter().map(|e| format!("{e:?}")));
        }
        r.tick(Input::default());
        text.extend(r.e.events().iter().map(|e| format!("{e:?}")));
        log.push((r.e.state_hash(), text));
    }
    log
}

/// The reactions the script never meets: `quicken` (dendro held) and `dendro_cryo`.
fn quiet() -> Vec<Value> {
    reactions()
        .into_iter()
        .filter(|v| matches!(v["id"].as_str(), Some("quicken" | "dendro_cryo")))
        .collect()
}

#[test]
fn per_reaction_changes_no_tick_of_a_script_that_meets_no_reaction_and_every_reacting_one() {
    let (with, without) = (
        script(vec![gauge(5)], quiet()),
        script(vec![gauge(0)], quiet()),
    );
    assert_eq!(with.len(), 600);
    assert_eq!(with, without, "every tick's hash and every event");
    assert!(
        with.iter()
            .any(|(_, ev)| ev.iter().any(|e| e.contains("StatusApplied"))),
        "the script lays auras"
    );
    assert!(
        !with
            .iter()
            .any(|(_, ev)| ev.iter().any(|e| e.contains("Reaction")))
    );
    // The arm that must differ: the same two under the full table.
    let (with, without) = (
        script(vec![gauge(5)], reactions()),
        script(vec![gauge(0)], reactions()),
    );
    assert_ne!(with, without);
    assert!(
        with.iter().any(|(_, ev)| ev
            .iter()
            .any(|e| e.contains("GaugeFilled") && e.contains("amount: 5"))),
        "the fill is in the log"
    );
    assert!(
        !without
            .iter()
            .any(|(_, ev)| ev.iter().any(|e| e.contains("GaugeFilled"))),
        "none without it"
    );
}
