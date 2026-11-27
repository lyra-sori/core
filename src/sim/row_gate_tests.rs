//! The row gate: `World::has_status_table` is true only when the table holds a content row and
//! this run can put one on a foe (ADR-SIM-9 point 3; ADR-SIM-6 for the tick cost). A child of
//! `down_tests`, on its rig; the rows are test values.

use super::*;
use crate::sim::entity::{Applier, Who};
use crate::sim::state::ContentStatus;
use crate::sim::world::World;

/// The row index of `infection` (after the eight built-ins, `mark` and `lull`).
const INFECTION: u8 = 10;

fn all() -> &'static [&'static str] {
    &["regular", "elite", "boss"]
}

/// `mark`, `lull`, the probe `infection` (its pulse on every target) and `r1`.
fn rows() -> Vec<Value> {
    let r = |id: &str, ticks: u32| json!({ "id": id, "targets": all(), "stack_cap": 1, "ticks": ticks });
    let mut infection = r("infection", 300);
    infection["on_death"] = json!({ "burst": { "radius": 48, "damage_pct": 30 },
        "spread": { "count": 2, "radius": 48, "stacks": 1 } });
    infection["pulse"] = json!({ "every_ticks": 60, "damage_pct": 30, "targets": all() });
    infection["vulnerable_pct"] = json!(20);
    vec![r("mark", 300), r("lull", 180), infection, r("r1", 100)]
}

fn with<R>(r: &mut Rig, f: impl FnOnce(&World, &mut State) -> R) -> R {
    match r.e.run_mut() {
        Run::V2 { world, state } => f(world, state),
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn gate(r: &mut Rig) -> (bool, bool) {
    with(r, |w, _| (w.has_status_table, w.has_status_row))
}

fn put(r: &mut Rig, row: u8, power: u32) {
    let me = st(&mut r.e).players.id(slot(0));
    with(r, |w, s| {
        let mut ev = Vec::new();
        s.apply_content_row(
            w,
            Who::Enemy(0),
            row,
            1,
            Applier { source: me, power },
            &mut ev,
        );
    });
}

fn held(r: &mut Rig) -> Vec<ContentStatus> {
    st(&mut r.e).enemies[0]
        .statuses
        .content
        .iter()
        .copied()
        .collect()
}

fn apply_kind(on: &str, steps: Option<Value>) -> Value {
    let mut k = json!({ "type": "status_apply", "row": "infection", "on": on, "stacks": 1 });
    if let Some(steps) = steps {
        k["steps"] = steps;
    }
    k
}

fn apply_row() -> Value {
    json!({ "type": "apply_row", "row": "infection", "stacks": 1 })
}

/// A world with the probe table and the style's `kinds`, no base smash effect.
fn probe(kinds: Vec<Value>) -> Setup {
    Setup::new(kinds)
        .status_rows(rows())
        .smash_effect(Value::Null)
        .unchecked()
}

// ---- Red: a table with nothing that can apply a row ----

#[test]
fn a_table_with_no_applier_leaves_the_flag_off() {
    let mut r = rig(&Setup::new(vec![]).status_rows(rows()), 1);
    assert_eq!(gate(&mut r), (false, false));
}

#[test]
fn the_pulse_pass_does_not_run_without_an_applier() {
    let mut r = rig(&Setup::new(vec![]).status_rows(rows()), 1);
    put(&mut r, INFECTION, 1000);
    r.idle(10);
    assert_eq!(held(&mut r)[0].next_pulse, 60, "no tick counted it down");
    r.idle(51);
    assert_eq!((held(&mut r)[0].next_pulse, r.dealt), (60, 0));
    // A world that can apply counts the same slot down.
    let mut r = rig(&probe(vec![apply_kind("normal_hit", None)]), 1);
    put(&mut r, INFECTION, 1000);
    r.idle(10);
    assert_eq!(held(&mut r)[0].next_pulse, 50);
}

// ---- Red: the bundled weapons ----

#[test]
fn a_bundled_weapon_gates_the_pass_on_what_its_content_names() {
    let statuses = Setup::new(vec![])
        .status_rows(rows())
        .content()
        .statuses()
        .clone();
    let content = crate::run_content::RunContent::bundled()
        .clone()
        .with_statuses(statuses);
    const TAGS: [&str; 5] = [
        "status_apply",
        "status_tune",
        "mark_cap",
        "mark_spread",
        "apply_row",
    ];
    let named = |json: String| {
        TAGS.iter()
            .any(|t| json.contains(&format!("\"type\":\"{t}\"")))
    };
    let mut ids = 0;
    let mut on = Vec::new();
    for entry in content.weapons().list() {
        let id = &entry.id;
        let oracle = named(serde_json::to_string(&entry.trees[0]).unwrap())
            || named(
                serde_json::to_string(&content.expertise().weapon(id).unwrap().styles).unwrap(),
            );
        let run = RunSetup {
            mode: "time_limit".into(),
            weapon: id.as_str().into(),
            seed: 20_261_123,
            ..RunSetup::default()
        };
        let e = Engine::start_with(&run, &content).expect("a run");
        let Run::V2 { world, .. } = e.run() else {
            panic!("the live rules");
        };
        assert_eq!(world.has_status_table, oracle, "{id}");
        ids += 1;
        if oracle {
            on.push(id.as_str().to_owned());
        }
    }
    let registered = crate::registry::ENTRIES
        .iter()
        .filter(|e| e.kind == crate::registry::Kind::Weapon)
        .count();
    assert_eq!((ids, registered), (6, 6), "every registered weapon ran");
    assert_eq!(
        on,
        Vec::<String>::new(),
        "no bundled weapon applies a row yet"
    );
}

// ---- Guard: every applier turns the gate on ----

fn holds_infection(mut r: Rig) -> bool {
    held(&mut r).iter().any(|c| c.row == INFECTION)
}

#[test]
fn each_applier_turns_the_gate_on_and_lands_its_row() {
    let counter = |s: &Setup| {
        let mut r = rig(s, 1);
        r.tick(Input::default());
        r.tick(press(false));
        st(&mut r.e).players[slot(0)].combat.counter_bonus_step = 1;
        r.idle(30);
        r
    };
    let walked = |s: &Setup, presses: &str| {
        let mut r = rig(s, 1);
        r.walk(presses, 30);
        r
    };
    let smash_style = json!({ "type": "smash_effect", "effect": apply_row() });
    let cases: Vec<(&str, Setup, Rig)> = {
        let a = probe(vec![apply_kind("normal_hit", None)]);
        let b = probe(vec![apply_kind("smash_hit", Some(json!("smashes")))]);
        let c = probe(vec![apply_kind("counter", None)]);
        let d = probe(vec![]).smash_effect(apply_row());
        let e = probe(vec![smash_style]);
        vec![
            ("normal_hit", a.clone(), walked(&a, "A")),
            ("smash_hit", b.clone(), walked(&b, "B")),
            ("counter", c.clone(), counter(&c)),
            ("base smash", d.clone(), walked(&d, "B")),
            ("style smash", e.clone(), walked(&e, "B")),
        ]
    };
    assert_eq!(cases.len(), 5);
    for (name, _, mut r) in cases {
        assert_eq!(gate(&mut r).0, true, "{name}: gate");
        assert!(holds_infection(r), "{name}: the row landed");
    }
}

#[test]
fn a_mark_or_a_tune_alone_turns_the_gate_on() {
    let mark = json!({ "type": "mark_cap", "cap": 2, "effects": [] });
    let tune = json!({ "type": "status_tune", "row": "infection", "spread_count": 3 });
    for (name, kind) in [("mark_cap", mark), ("status_tune", tune)] {
        let mut r = rig(&probe(vec![kind]), 1);
        assert_eq!(gate(&mut r).0, true, "{name}");
    }
}

#[test]
fn nothing_that_can_apply_keeps_the_gate_off() {
    let mut r = rig(&probe(vec![]), 1);
    assert_eq!(gate(&mut r), (false, false), "no kind");
    let missing = json!({ "type": "status_apply", "row": "no_such_row", "on": "normal_hit",
        "stacks": 1 });
    let mut r = rig(&probe(vec![missing]), 1);
    assert_eq!(gate(&mut r), (false, false), "a row the table lacks");
    // Every applier, but no content row: the empty table keeps it off.
    let kinds = vec![
        apply_kind("normal_hit", None),
        json!({ "type": "mark_cap", "cap": 2, "effects": [] }),
        json!({ "type": "smash_effect", "effect": apply_row() }),
    ];
    let s = Setup::new(kinds).smash_effect(apply_row()).unchecked();
    let mut r = rig(&s, 1);
    assert_eq!(gate(&mut r), (false, false), "an empty table");
    assert!(with(&mut r, |w, _| w.has_marks), "the mark clause was true");
}

// ---- Guard: the death queue, and the same outcome ----

#[test]
fn a_hand_held_slot_dying_still_queues_its_burst_in_a_gated_off_world() {
    let mut r = rig(&Setup::new(vec![]).status_rows(rows()), 1);
    st(&mut r.e).enemies[0].hp = 1000;
    put(&mut r, INFECTION, 1000);
    with(&mut r, |w, s| {
        let b = crate::sim::Shot {
            at: s.at(Who::Enemy(0)),
            owner: s.players.id(slot(0)),
            friendly: true,
            damage: 1000,
            damage_type: None,
            breaks_charge: false,
            smash: None,
            combo: false,
            rune: None,
            chain: false,
            dot: false,
        };
        crate::sim::damage(w, s, slot(0), b, Who::Enemy(0), &mut Vec::new());
    });
    assert_eq!(st(&mut r.e).enemies[0].hp, 0);
    // The death queue reads the table with no flag (no path in play puts such a slot on a foe in
    // this world; only a test or a fixture holds one by hand): the gate does not touch it.
    let queued = st(&mut r.e).status_bursts.to_vec();
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert_eq!((queued[0].row, queued[0].power), (INFECTION, 1000));
}

fn play(s: &Setup) -> (Vec<(u32, DomainEvent)>, u64, String) {
    let mut r = rig(s, 2);
    r.walk("AB", 60);
    let rng = format!("{:?}", st(&mut r.e).rng);
    (r.log.clone(), r.e.state_hash(), rng)
}

#[test]
fn a_world_that_cannot_apply_plays_as_one_without_a_table() {
    let plain = play(&Setup::new(vec![]));
    assert!(!plain.0.is_empty(), "the script does something");
    assert_eq!(play(&Setup::new(vec![]).status_rows(rows())), plain);
}
