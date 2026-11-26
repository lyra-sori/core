//! The death bursts of a content status and the run's shared drop counter (ADR-SIM-5 points 2
//! and 9, ADR-SIM-9 points 3 and 5, ADR-SAVE-4). A child of `down_tests`, on its rig; every
//! number is a test value, not content.

use super::*;

// ---- A. The counter and the format ----

#[test]
fn a_fresh_run_has_dropped_nothing() {
    let mut r = rig(&Setup::new(vec![]), 1);
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn the_counter_is_part_of_the_hash() {
    let mut a = rig(&Setup::new(vec![]), 1);
    let mut b = rig(&Setup::new(vec![]), 1);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
    st(&mut b.e).status_drops = 1;
    assert_ne!(a.e.state_hash(), b.e.state_hash(), "0 against 1");
    st(&mut a.e).status_drops = 1;
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "1 against 1");
}

#[test]
fn the_counter_survives_a_savepoint_and_hashes_alike() {
    let setup = Setup::new(vec![]);
    let mut a = rig(&setup, 1);
    st(&mut a.e).status_drops = 7;
    let mut b = restored_rig(&a, &setup);
    assert_eq!(st(&mut b.e).status_drops, 7);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
}

// ---- The rig and the test table (Values) ----

use crate::sim::entity::{Applied, Applier, Who};
use crate::sim::world::World;

const FIRST: u8 = 8;
const INFECTION: u8 = FIRST;
const BLOOM: u8 = FIRST + 1;
const BLAST: u8 = FIRST + 2;
const PLAIN: u8 = FIRST + 3;
const R1: u8 = FIRST + 4;

fn row(id: &str, cap: u8, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": cap, "ticks": ticks })
}

/// `infection`, `bloom`, `blast`, `plain`, `r1` to `r3` (seven rows besides the built-ins).
fn table() -> Vec<Value> {
    let all = ["regular", "elite", "boss"];
    let mut infection = row("infection", 1, 300, &all);
    infection["on_death"] = json!({
        "burst": { "radius": 48, "damage_pct": 30 },
        "spread": { "count": 2, "radius": 48, "stacks": 1 }
    });
    let mut bloom = row("bloom", 5, 300, &["regular", "elite"]);
    bloom["on_death"] = json!({ "spread": { "count": 2, "radius": 48, "stacks": "carry" } });
    let mut blast = row("blast", 1, 300, &["regular", "elite"]);
    blast["on_death"] =
        json!({ "burst": { "radius": 48, "damage_pct": 100, "damage_type": "pyro" } });
    let mut rows = vec![infection, bloom, blast, row("plain", 1, 300, &all)];
    for i in 1..=3 {
        rows.push(row(&format!("r{i}"), 1, 100, &all));
    }
    rows
}

fn setup(own: Vec<Value>) -> Setup {
    Setup::new(own).status_rows(table()).unchecked()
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

fn apply(r: &mut Rig, who: Who, row: u8, stacks: u8, source: EntityId, power: u32) -> Applied {
    with(r, |w, s| {
        let mut ev = Vec::new();
        s.apply_content_row(w, who, row, stacks, Applier { source, power }, &mut ev)
    })
}

// ---- B. The dropped row counted ----

#[test]
fn a_seventh_row_is_dropped_and_counted_but_a_refresh_and_a_miss_are_not() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    for row in [INFECTION, BLOOM, BLAST, R1, R1 + 1, R1 + 2] {
        assert_eq!(apply(&mut r, Who::Enemy(0), row, 1, me, 1), Applied::Put);
    }
    assert_eq!(st(&mut r.e).status_drops, 0, "six rows fit");
    assert_eq!(
        apply(&mut r, Who::Enemy(0), PLAIN, 1, me, 1),
        Applied::Dropped
    );
    assert_eq!(st(&mut r.e).status_drops, 1);
    assert_eq!(
        apply(&mut r, Who::Enemy(0), PLAIN, 1, me, 1),
        Applied::Dropped
    );
    assert_eq!(st(&mut r.e).status_drops, 2);
    assert_eq!(
        apply(&mut r, Who::Enemy(0), R1, 1, me, 1),
        Applied::Put,
        "a refresh"
    );
    // A dead target takes nothing.
    st(&mut r.e).enemies[0].hp = 0;
    assert_eq!(
        apply(&mut r, Who::Enemy(0), PLAIN, 1, me, 1),
        Applied::NotThere
    );
    assert_eq!(
        st(&mut r.e).status_drops,
        2,
        "a refresh and a miss leave it"
    );
}

#[test]
fn the_counter_never_wraps() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    for row in [INFECTION, BLOOM, BLAST, R1, R1 + 1, R1 + 2] {
        apply(&mut r, Who::Enemy(0), row, 1, me, 1);
    }
    st(&mut r.e).status_drops = u32::MAX;
    assert_eq!(
        apply(&mut r, Who::Enemy(0), PLAIN, 1, me, 1),
        Applied::Dropped
    );
    assert_eq!(st(&mut r.e).status_drops, u32::MAX);
}
