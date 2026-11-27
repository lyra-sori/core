//! The lull: a content row whose `control` is `sleep` (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and
//! 5). A regular enemy that takes one does nothing while it sleeps, it is a hard control under the
//! hard-control list, and with `breaks_on_hit` a friendly hit that deals damage wakes it; an elite,
//! a boss part and the boss take `stagger_values.sleep` into the stagger gauge instead. The tests
//! are a child of `down_tests` and play on its rig; every number is a test value, not content.

// The rig is used by the tests added next.
#![allow(dead_code)]

use super::*;
use crate::sim::entity::{Applied, Applier, Who};
use crate::sim::state::ContentStatus;
use crate::sim::world::World;

/// First content row of the table (after the eight built-ins).
const FIRST: u8 = 8;
const MARK: u8 = FIRST;
const LULL: u8 = FIRST + 1;
const DEEP: u8 = FIRST + 2;
const R1: u8 = FIRST + 3;

fn row(id: &str, cap: u8, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": cap, "ticks": ticks })
}

/// A sleep row: `breaks_on_hit` true is the lull, false the deep sleep.
fn sleeper(id: &str, breaks: bool) -> Value {
    let mut r = row(id, 1, 180, &["regular"]);
    r["control"] = json!({ "type": "sleep", "breaks_on_hit": breaks });
    r
}

/// The test table: `mark`, `lull`, `deep`, then `r1` to `r5`.
fn table() -> Vec<Value> {
    let mut rows = vec![
        row("mark", 3, 300, &["regular", "elite", "boss"]),
        sleeper("lull", true),
        sleeper("deep", false),
    ];
    for i in 1..=5 {
        rows.push(row(&format!("r{i}"), 1, 100, &["regular"]));
    }
    rows
}

/// The checked pack with the table; the hard-control list and refill list are the rules'.
fn setup(own: Vec<Value>) -> Setup {
    Setup::new(own).status_rows(table())
}

/// A setup whose rules name `stagger_values.sleep` 30 (built without the dormancy check, which
/// refuses the key until its rule ships).
fn sleepy(own: Vec<Value>) -> Setup {
    setup(own).unchecked().sleep(30)
}

fn base_smash(row: &str) -> Value {
    json!({ "type": "apply_row", "row": row, "stacks": 1 })
}

fn with<R>(r: &mut Rig, f: impl FnOnce(&World, &mut State) -> R) -> R {
    match r.e.run_mut() {
        Run::V2 { world, state } => f(world, state),
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn id_of(r: &mut Rig, player: u8) -> EntityId {
    st(&mut r.e).players.id(slot(player))
}

/// One direct application, with the events it reported.
fn put(
    r: &mut Rig,
    who: Who,
    row: u8,
    source: EntityId,
    power: u32,
) -> (Applied, Vec<DomainEvent>) {
    with(r, |w, s| {
        let mut ev = Vec::new();
        let got = s.apply_content_row(w, who, row, 1, Applier { source, power }, &mut ev);
        (got, ev)
    })
}

/// The content slots of `who`.
fn slots_of(r: &mut Rig, who: Who) -> Vec<ContentStatus> {
    let s = st(&mut r.e);
    let store = match who {
        Who::Enemy(i) => &s.enemies[i].statuses,
        Who::Boss => &s.boss.as_ref().expect("a boss").statuses,
        Who::BossPart(i) => &s.boss.as_ref().expect("a boss").parts[i].statuses,
        Who::Player(_) | Who::Companion(_) => panic!("no content slots there"),
    };
    store.content.iter().copied().collect()
}

/// The running attacks of `owner`.
fn runs_of(r: &mut Rig, owner: EntityId) -> usize {
    st(&mut r.e)
        .runs
        .iter()
        .filter(|run| run.owner == owner)
        .count()
}

/// `(hard_controls, hard_control_reset, stun_immune)` of enemy `i`.
fn counts_of(r: &mut Rig, i: usize) -> (u8, u16, u32) {
    let e = &st(&mut r.e).enemies[i];
    (
        e.control.hard_controls,
        e.control.hard_control_reset,
        e.stun_immune,
    )
}

#[test]
fn a_pack_naming_sleep_rows_loads_and_the_rig_holds_them() {
    let mut r = rig(&setup(vec![]), 1);
    assert_eq!(FIRST as usize, crate::limits::MAX_BUILTIN_SLOTS);
    assert!(slots_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!((MARK, LULL, DEEP, R1), (8, 9, 10, 11));
    let n = with(&mut r, |w, _| w.status_table.get(R1 + 4).is_some());
    assert!(n, "the table holds the eight content rows");
    let r2 = rig(&sleepy(vec![]), 1);
    let _ = (r2, base_smash("lull"));
}
