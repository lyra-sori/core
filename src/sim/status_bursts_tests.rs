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

// ---- C. The death queue ----

use crate::sim::state::StatusBurst;

const BLOOM_ROW: u8 = BLOOM;

fn hold(r: &mut Rig, i: usize, row: u8, stacks: u8, power: u32) {
    let me = id_of(r, 0);
    assert_eq!(
        apply(r, Who::Enemy(i), row, stacks, me, power),
        Applied::Put
    );
}

fn set_hp(r: &mut Rig, i: usize, hp: u32) {
    let s = st(&mut r.e);
    s.enemies[i].hp = hp;
    s.enemies[i].max_hp = hp.max(1);
}

/// A hit of `damage` by player 0 on `who`; `dot` marks a damage-over-time tick.
fn strike(r: &mut Rig, who: Who, damage: u32, dot: bool) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let b = crate::sim::Shot {
            at: s.at(who),
            owner: s.players.id(slot(0)),
            friendly: true,
            damage,
            damage_type: None,
            breaks_charge: false,
            smash: None,
            combo: false,
            rune: None,
            chain: false,
            dot,
        };
        let mut ev = Vec::new();
        crate::sim::damage(w, s, slot(0), b, who, &mut ev);
        ev
    })
}

fn queued(r: &mut Rig) -> Vec<StatusBurst> {
    st(&mut r.e).status_bursts.iter().copied().collect()
}

fn infected_entry(r: &mut Rig, at: Point) -> StatusBurst {
    StatusBurst {
        applier: id_of(r, 0),
        row: INFECTION,
        at,
        power: 1_000,
        radius: 48,
        damage_pct: 30,
        spread_count: 2,
        spread_radius: 48,
        spread_stacks: 1,
    }
}

fn tuned(kinds: Vec<Value>) -> Setup {
    setup(kinds)
}

fn tune(row: &str, fields: Value) -> Value {
    let mut t = json!({ "type": "status_tune", "row": row });
    for (k, v) in fields.as_object().expect("fields") {
        t[k] = v.clone();
    }
    t
}

#[test]
fn a_holder_that_dies_queues_one_entry_with_the_rows_numbers() {
    let mut r = rig(&setup(vec![]), 1);
    set_hp(&mut r, 0, 1_000);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    let at = st(&mut r.e).enemies[0].at;
    strike(&mut r, Who::Enemy(0), 1_000, false);
    assert_eq!(st(&mut r.e).enemies[0].hp, 0);
    let want = infected_entry(&mut r, at);
    assert_eq!(queued(&mut r), vec![want]);
}

#[test]
fn a_hit_that_leaves_the_holder_standing_queues_nothing() {
    let mut r = rig(&setup(vec![]), 1);
    set_hp(&mut r, 0, 1_000);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    strike(&mut r, Who::Enemy(0), 999, false);
    assert_eq!(queued(&mut r), vec![]);
    // The corpse is not struck again into a second entry.
    strike(&mut r, Who::Enemy(0), 1, false);
    strike(&mut r, Who::Enemy(0), 1, false);
    assert_eq!(queued(&mut r).len(), 1);
}

#[test]
fn one_entry_per_row_with_on_death_in_slot_order() {
    let mut r = rig(&setup(vec![]), 2);
    for i in 0..2 {
        set_hp(&mut r, i, 10);
    }
    hold(&mut r, 0, BLAST, 1, 500);
    hold(&mut r, 0, PLAIN, 1, 500);
    hold(&mut r, 0, INFECTION, 1, 700);
    strike(&mut r, Who::Enemy(0), 10, false);
    let rows: Vec<(u8, u32)> = queued(&mut r).iter().map(|b| (b.row, b.power)).collect();
    assert_eq!(rows, vec![(BLAST, 500), (INFECTION, 700)], "slot order");
    // A holder of a row without `on_death` queues nothing.
    hold(&mut r, 1, PLAIN, 1, 500);
    strike(&mut r, Who::Enemy(1), 10, false);
    assert_eq!(queued(&mut r).len(), 2);
}

#[test]
fn a_cull_a_dot_tick_each_queue_one() {
    let mut r = rig(&setup(vec![]), 2);
    for i in 0..2 {
        set_hp(&mut r, i, 10);
        hold(&mut r, i, INFECTION, 1, 1_000);
    }
    strike(&mut r, Who::Enemy(0), 10, true);
    assert_eq!(queued(&mut r).len(), 1, "a dot tick");
    with(&mut r, |w, s| {
        let mut ev = Vec::new();
        crate::sim::damage::cull_kill(w, s, slot(0), 1, &mut ev);
    });
    assert_eq!(queued(&mut r).len(), 2, "a cull");
}

#[test]
fn the_tune_reads_at_the_death() {
    let kinds = vec![tune(
        "infection",
        json!({ "spread_count": 3, "burst_pct": 200 }),
    )];
    let mut r = rig(&tuned(kinds), 1);
    set_hp(&mut r, 0, 10);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    strike(&mut r, Who::Enemy(0), 10, false);
    let b = queued(&mut r)[0];
    assert_eq!((b.spread_count, b.damage_pct), (3, 60));

    // A tune of another row, or none: the row's own 2 and 30.
    let other = vec![tune("blast", json!({ "burst_pct": 500 }))];
    let mut r = rig(&tuned(other), 1);
    set_hp(&mut r, 0, 10);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    strike(&mut r, Who::Enemy(0), 10, false);
    let b = queued(&mut r)[0];
    assert_eq!((b.spread_count, b.damage_pct), (2, 30));
}

#[test]
fn a_tuned_percent_is_held_to_the_cap() {
    let mut rows = table();
    rows[0]["on_death"]["burst"]["damage_pct"] = json!(300);
    let kinds = vec![tune("infection", json!({ "burst_pct": 1_000 }))];
    let mut r = rig(&Setup::new(kinds).status_rows(rows).unchecked(), 1);
    set_hp(&mut r, 0, 10);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    strike(&mut r, Who::Enemy(0), 10, false);
    assert_eq!(
        queued(&mut r)[0].damage_pct,
        1_000,
        "300 x 1000% held to MAX_PCT"
    );
}

#[test]
fn a_carry_spread_takes_the_holders_stacks_and_has_no_burst() {
    let mut r = rig(&setup(vec![]), 1);
    set_hp(&mut r, 0, 10);
    hold(&mut r, 0, BLOOM_ROW, 4, 1_000);
    strike(&mut r, Who::Enemy(0), 10, false);
    let b = queued(&mut r)[0];
    assert_eq!(
        (
            b.spread_stacks,
            b.damage_pct,
            b.radius,
            b.spread_count,
            b.spread_radius
        ),
        (4, 0, 0, 2, 48)
    );
}

#[test]
fn the_entry_power_is_held_to_the_savepoint_bound() {
    let mut r = rig(&setup(vec![]), 1);
    set_hp(&mut r, 0, 10);
    hold(&mut r, 0, INFECTION, 1, 2_000_000);
    assert_eq!(
        st(&mut r.e).enemies[0].statuses.content[0].power,
        2_000_000,
        "the slot stores it whole"
    );
    strike(&mut r, Who::Enemy(0), 10, false);
    assert_eq!(queued(&mut r)[0].power, 1_000_000);
}

#[test]
fn the_boss_and_an_applier_who_left_queue_nothing() {
    let mut r = rig(&setup(vec![]), 1);
    set_hp(&mut r, 0, 10);
    apply(&mut r, Who::Enemy(0), INFECTION, 1, EntityId(9_999), 1_000);
    strike(&mut r, Who::Enemy(0), 10, false);
    assert_eq!(queued(&mut r), vec![], "an applier who is not in the party");
    assert_eq!(st(&mut r.e).status_drops, 0, "not counted");

    let mut r = boss_rig(&setup(vec![]), 40, 0, 0, 0);
    let me = id_of(&mut r, 0);
    assert_eq!(
        apply(&mut r, Who::Boss, INFECTION, 1, me, 1_000),
        Applied::Put
    );
    st(&mut r.e).boss.as_mut().expect("a boss").hp = 10;
    strike(&mut r, Who::Boss, 10, false);
    assert_eq!(queued(&mut r), vec![], "a dying boss");
}

#[test]
fn a_full_queue_drops_the_new_entry_and_counts_it_in_the_one_counter() {
    use crate::limits::MAX_PENDING_BURSTS;
    let mut r = rig(&setup(vec![]), 2);
    set_hp(&mut r, 0, 10);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    {
        let q = &mut st(&mut r.e).status_bursts;
        for n in 0..MAX_PENDING_BURSTS {
            q.push(StatusBurst {
                power: u32::try_from(n + 1).unwrap(),
                row: INFECTION,
                ..StatusBurst::default()
            });
        }
    }
    let before = queued(&mut r);
    strike(&mut r, Who::Enemy(0), 10, false);
    assert_eq!(queued(&mut r), before, "byte for byte");
    assert_eq!(st(&mut r.e).status_drops, 1);

    // A seventh row dropped too: one shared counter.
    let me = id_of(&mut r, 0);
    for row in [INFECTION, BLOOM, BLAST, R1, R1 + 1, R1 + 2] {
        apply(&mut r, Who::Enemy(1), row, 1, me, 1);
    }
    apply(&mut r, Who::Enemy(1), PLAIN, 1, me, 1);
    assert_eq!(st(&mut r.e).status_drops, 2);
}
