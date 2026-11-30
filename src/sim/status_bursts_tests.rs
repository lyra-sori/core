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
    st(&mut r.e).status_bursts.to_vec()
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

// ---- E. The resolve and the caps ----

/// A rig of the holder (enemy 0, 100 px out) and the enemies `near` px beyond it, each with `hp`.
fn scene(setup: &Setup, near: &[i32], hp: u32) -> Rig {
    let n = u32::try_from(near.len() + 1).unwrap();
    let mut r = rig(setup, n);
    r.at = std::iter::once(100)
        .chain(near.iter().map(|d| 100 + d))
        .collect();
    r.hps = vec![hp; r.at.len()];
    r.hps[0] = 1_000;
    r.place();
    r
}

/// Enemy `i` takes `rows` (row, power) and falls to a 1,000-damage hit.
fn die(r: &mut Rig, i: usize, rows: &[(u8, u32)]) {
    for &(row, power) in rows {
        hold(r, i, row, 1, power);
    }
    set_hp(r, i, 1_000);
    strike(r, Who::Enemy(i), 1_000, false);
    r.hps[i] = 0;
    r.place();
}

fn story(r: &Rig, tick: u32) -> Vec<String> {
    r.log
        .iter()
        .filter(|(t, _)| *t == tick)
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                target,
                damage,
                player,
                crit,
                echo,
                rune,
                ..
            } => {
                assert!(
                    !crit && !echo && rune.is_none(),
                    "a burst never crits or echoes"
                );
                Some(format!(
                    "hit {} {} by {:?}",
                    target.0,
                    damage,
                    player.map(|p| p.0)
                ))
            }
            DomainEvent::Died { entity, killer, .. } => {
                Some(format!("died {} by {:?}", entity.0, killer.map(|p| p.0)))
            }
            DomainEvent::StatusApplied {
                target,
                status,
                stacks,
                duration_ticks,
                source,
            } => Some(format!(
                "applied {} {} {} {} {:?}",
                target.0,
                status.as_str(),
                stacks,
                duration_ticks,
                source.map(|p| p.0)
            )),
            DomainEvent::StatusBurst {
                radius,
                status,
                source,
                damage,
                hit,
                spread,
                ..
            } => Some(format!(
                "burst r{radius} {} by {} dmg {damage} hit {hit} spread {spread}",
                status.as_str(),
                source.0
            )),
            _ => None,
        })
        .collect()
}

/// Each foe's hit points in the rig's order; an enemy swept away at 0 reads 0.
fn hps(r: &mut Rig) -> Vec<u32> {
    let ids = r.foes.clone();
    let s = st(&mut r.e);
    ids.iter()
        .map(|id| s.enemies.iter().find(|e| e.id == *id).map_or(0, |e| e.hp))
        .collect()
}

fn push_entry(r: &mut Rig, b: StatusBurst) {
    st(&mut r.e).status_bursts.push(b);
}

#[test]
fn the_entry_waits_a_tick_then_hurts_and_spreads_in_a_fixed_order() {
    let mut r = scene(&setup(vec![]), &[30, 40, 45, 100], 1_000);
    die(&mut r, 0, &[(INFECTION, 1_000)]);
    assert_eq!(
        hps(&mut r),
        vec![0, 1_000, 1_000, 1_000, 1_000],
        "nothing yet"
    );
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    let id = |k: usize| r.foes[k].0;
    let want = vec![
        format!("hit {} 300 by Some({p0})", id(1)),
        format!("hit {} 300 by Some({p0})", id(2)),
        format!("hit {} 300 by Some({p0})", id(3)),
        format!("applied {} infection 1 300 Some({p0})", id(1)),
        format!("applied {} infection 1 300 Some({p0})", id(2)),
        format!("burst r12288 infection by {p0} dmg 300 hit 3 spread 2"),
    ];
    assert_eq!(story(&r, 1), want);
    assert_eq!(hps(&mut r), vec![0, 700, 700, 700, 1_000]);
    assert_eq!(queued(&mut r), vec![], "the entry is spent");
    let held = |r: &mut Rig, k: usize| {
        let id = r.foes[k];
        st(&mut r.e)
            .enemies
            .iter()
            .find(|e| e.id == id)
            .expect("alive")
            .statuses
            .content
            .iter()
            .map(|c| (c.row, c.stacks, c.ticks_left, c.source.0, c.power))
            .collect::<Vec<_>>()
    };
    assert_eq!(held(&mut r, 1), vec![(INFECTION, 1, 300, p0, 1_000)]);
    assert_eq!(held(&mut r, 2), vec![(INFECTION, 1, 300, p0, 1_000)]);
    assert_eq!(held(&mut r, 3), vec![]);
    assert_eq!(held(&mut r, 4), vec![]);
}

#[test]
fn a_tiny_power_still_deals_one() {
    let mut r = scene(&setup(vec![]), &[30], 1_000);
    die(&mut r, 0, &[(BLAST, 1)]);
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    let id1 = r.foes[1].0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("hit {id1} 1 by Some({p0})"),
            format!("burst r12288 blast by {p0} dmg 1 hit 1 spread 0"),
        ]
    );
}

#[test]
fn the_oldest_eight_resolve_each_tick_in_order() {
    let mut r = scene(&setup(vec![]), &[30], 1_000_000);
    r.hps[0] = 0;
    r.place();
    let me = id_of(&mut r, 0);
    let at = st(&mut r.e).enemies[0].at;
    for k in 1..=12u32 {
        push_entry(
            &mut r,
            StatusBurst {
                applier: me,
                row: BLAST,
                at,
                power: 100 * k,
                radius: 48,
                damage_pct: 100,
                ..StatusBurst::default()
            },
        );
    }
    let dealt = |r: &Rig, tick: u32| -> Vec<String> {
        story(r, tick)
            .into_iter()
            .filter(|l| l.starts_with("hit"))
            .map(|l| l.split(' ').nth(2).unwrap().to_owned())
            .collect()
    };
    r.tick(Input::default());
    assert_eq!(
        dealt(&r, 1),
        ["100", "200", "300", "400", "500", "600", "700", "800"]
    );
    assert_eq!(queued(&mut r).len(), 4);
    r.tick(Input::default());
    assert_eq!(dealt(&r, 2), ["900", "1000", "1100", "1200"]);
    assert_eq!(queued(&mut r), vec![]);
}

#[test]
fn a_burst_hurts_at_most_the_lowest_thirty_two() {
    let mut r = scene(&setup(vec![]), &[30; 40], 1_000);
    set_hp(&mut r, 0, 0);
    r.hps[0] = 0;
    let me = id_of(&mut r, 0);
    let at = st(&mut r.e).enemies[0].at;
    push_entry(
        &mut r,
        StatusBurst {
            applier: me,
            row: BLAST,
            at,
            power: 1_000,
            radius: 48,
            damage_pct: 30,
            ..StatusBurst::default()
        },
    );
    r.tick(Input::default());
    let got = hps(&mut r);
    assert_eq!(got[0], 0);
    assert!(got[1..=32].iter().all(|&h| h == 700), "{got:?}");
    assert!(got[33..].iter().all(|&h| h == 1_000), "{got:?}");
    let last = story(&r, 1).pop().unwrap();
    assert!(last.ends_with("dmg 300 hit 32 spread 0"), "{last}");
}

#[test]
fn an_elite_is_hurt_a_shrine_and_a_hidden_mimic_are_not() {
    let mut r = scene(&setup(vec![]), &[30, 30, 30, 30], 1_000);
    {
        let s = st(&mut r.e);
        let at = s.enemies[2].at;
        let elite = |disguised| {
            Some(crate::sim::state::EliteState {
                home: at,
                called: false,
                boss_call: Default::default(),
                disguised,
                stagger: Default::default(),
            })
        };
        s.enemies[1].elite = elite(false);
        s.enemies[2].elite = elite(true);
        s.enemies[3].shrine = Some(Box::new(crate::sim::state::ShrineState {
            fight: None,
            guardians: vec![],
        }));
    }
    die(&mut r, 0, &[(BLAST, 1_000)]);
    r.tick(Input::default());
    assert_eq!(
        hps(&mut r),
        vec![0, 0, 1_000, 1_000, 0],
        "elite 1 and plain 4 fall; mimic and shrine stand"
    );
}

#[test]
fn the_boss_is_not_hurt_by_a_burst() {
    let mut r = boss_rig(&setup(vec![]), 130, 0, 0, 0);
    let model = {
        let mut other = rig(&setup(vec![]), 1);
        st(&mut other.e).enemies[0].clone()
    };
    {
        let s = st(&mut r.e);
        let mut f = model;
        f.id = EntityId(s.next_id);
        s.next_id += 1;
        f.hp = 1_000;
        f.max_hp = 1_000;
        r.foes.push(f.id);
        s.enemies.push(f);
    }
    r.at = vec![100];
    r.hps = vec![1_000];
    r.place();
    die(&mut r, 0, &[(BLAST, 1_000)]);
    // The boss comes at the time limit; wind the clock back so the run does not end on the tick.
    st(&mut r.e).tick = 100;
    let boss = st(&mut r.e).boss.as_ref().expect("a boss").id;
    r.tick(Input::default());
    let lines = story(&r, r.ticks);
    assert_eq!(
        lines.last().unwrap().as_str(),
        &format!(
            "burst r12288 blast by {} dmg 1000 hit 0 spread 0",
            id_of(&mut r, 0).0
        )
    );
    assert_eq!(lines.len(), 1, "no hit event: {lines:?}");
    assert!(
        !r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::Hit { target, .. } if *target == boss)),
        "the boss takes no hit"
    );
}

#[test]
fn a_burst_kills_credit_the_applier_and_the_victims_own_entry_waits_a_tick() {
    let mut r = scene(&setup(vec![]), &[30], 200);
    hold(&mut r, 1, INFECTION, 1, 400);
    die(&mut r, 0, &[(BLAST, 1_000)]);
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    let id1 = r.foes[1].0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("hit {id1} 1000 by Some({p0})"),
            format!("died {id1} by Some({p0})"),
            format!("burst r12288 blast by {p0} dmg 1000 hit 1 spread 0"),
        ]
    );
    let q = queued(&mut r);
    assert_eq!(
        q.len(),
        1,
        "its entry is queued behind, not resolved the same tick"
    );
    assert_eq!((q[0].row, q[0].power), (INFECTION, 400));
    r.tick(Input::default());
    let last = story(&r, 2).pop().unwrap();
    assert_eq!(
        last,
        format!("burst r12288 infection by {p0} dmg 120 hit 0 spread 0")
    );
}

#[test]
fn the_party_credit_follows_the_applier_and_a_gone_applier_is_dropped() {
    let mut r = rig_party(&setup(vec![]), 2, 2);
    r.at = vec![100, 130];
    r.hps = vec![0, 200];
    r.place();
    let p1 = id_of(&mut r, 1);
    let at = st(&mut r.e).enemies[0].at;
    let entry = |applier| StatusBurst {
        applier,
        row: BLAST,
        at,
        power: 1_000,
        radius: 48,
        damage_pct: 30,
        ..StatusBurst::default()
    };
    push_entry(&mut r, entry(EntityId(9_999)));
    push_entry(&mut r, entry(p1));
    r.tick_who(&[0, 1], Input::default());
    // 1 player's percent is 100; two players scale the hit: the Hit event still carries 300.
    assert_eq!(
        story(&r, 1),
        vec![
            format!("hit {} 300 by Some({})", r.foes[1].0, p1.0),
            format!("died {} by Some({})", r.foes[1].0, p1.0),
            format!("burst r12288 blast by {} dmg 300 hit 1 spread 0", p1.0),
        ],
        "player 1's burst kill is player 1's; the departed applier's entry is dropped, uncounted"
    );
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn a_run_with_no_content_row_never_queues() {
    let mut r = rig(&Setup::new(vec![]), 3);
    for _ in 0..600 {
        r.tick(press(false));
        assert_eq!(queued(&mut r), vec![]);
    }
    assert_eq!(st(&mut r.e).status_drops, 0);
}

// ---- G. The spread ----

/// A scene whose holder is already dead and a queued entry at its point.
fn entry_scene(
    setup: &Setup,
    near: &[i32],
    hp: u32,
    entry: impl FnOnce(EntityId, Point) -> StatusBurst,
) -> Rig {
    let mut r = scene(setup, near, hp);
    r.hps[0] = 0;
    r.place();
    let me = id_of(&mut r, 0);
    let at = st(&mut r.e).enemies[0].at;
    push_entry(&mut r, entry(me, at));
    r
}

fn spread_only(row: u8, count: u8, stacks: u8) -> impl FnOnce(EntityId, Point) -> StatusBurst {
    move |applier, at| StatusBurst {
        applier,
        row,
        at,
        power: 1_000,
        spread_count: count,
        spread_radius: 48,
        spread_stacks: stacks,
        ..StatusBurst::default()
    }
}

#[test]
fn the_burst_runs_first_so_a_burst_kill_holds_no_row_and_the_next_nearest_take_it() {
    let mut r = scene(&setup(vec![]), &[30, 40, 45], 1_000);
    r.hps[1] = 200;
    r.place();
    die(&mut r, 0, &[(INFECTION, 1_000)]);
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    let id = |k: usize| r.foes[k].0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("hit {} 300 by Some({p0})", id(1)),
            format!("died {} by Some({p0})", id(1)),
            format!("hit {} 300 by Some({p0})", id(2)),
            format!("hit {} 300 by Some({p0})", id(3)),
            format!("applied {} infection 1 300 Some({p0})", id(2)),
            format!("applied {} infection 1 300 Some({p0})", id(3)),
            format!("burst r12288 infection by {p0} dmg 300 hit 3 spread 2"),
        ]
    );
}

#[test]
fn a_spread_only_entry_has_no_hits_and_a_tie_goes_to_the_lower_id() {
    let mut r = entry_scene(&setup(vec![]), &[30, 40], 1_000, spread_only(BLOOM, 1, 1));
    // Two enemies on the very same point (a tick's push-apart would part them): equal squared
    // distances, so the lower entity ID takes the copy.
    let events = with(&mut r, |w, s| {
        let same = s.enemies[1].at;
        s.enemies[2].at = same;
        let mut ev = Vec::new();
        crate::sim::status_bursts::resolve_pending(w, s, &mut ev);
        ev
    });
    let p0 = id_of(&mut r, 0).0;
    let id = |k: usize| r.foes[k].0;
    let lines: Vec<String> = events
        .iter()
        .map(|e| match e {
            DomainEvent::StatusApplied { target, .. } => format!("applied {}", target.0),
            DomainEvent::StatusBurst {
                radius,
                damage,
                hit,
                spread,
                source,
                ..
            } => {
                format!(
                    "burst r{radius} dmg {damage} hit {hit} spread {spread} by {}",
                    source.0
                )
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        lines,
        vec![
            format!("applied {}", id(1)),
            format!("burst r0 dmg 0 hit 0 spread 1 by {p0}")
        ]
    );
}

#[test]
fn a_holder_a_shrine_and_a_hidden_mimic_are_skipped() {
    let mut r = entry_scene(
        &setup(vec![]),
        &[30, 30, 30, 40, 45],
        1_000,
        spread_only(BLOOM, 2, 1),
    );
    {
        let s = st(&mut r.e);
        let at = s.enemies[2].at;
        s.enemies[2].elite = Some(crate::sim::state::EliteState {
            home: at,
            called: false,
            boss_call: Default::default(),
            disguised: true,
            stagger: Default::default(),
        });
        s.enemies[3].shrine = Some(Box::new(crate::sim::state::ShrineState {
            fight: None,
            guardians: vec![],
        }));
    }
    hold(&mut r, 1, BLOOM, 1, 5);
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("applied {} bloom 1 300 Some({p0})", r.foes[4].0),
            format!("applied {} bloom 1 300 Some({p0})", r.foes[5].0),
            format!("burst r0 bloom by {p0} dmg 0 hit 0 spread 2"),
        ],
        "the enemy that already holds the row, the mimic and the shrine are passed over"
    );
}

#[test]
fn a_carry_entry_places_its_stacks() {
    let mut r = entry_scene(&setup(vec![]), &[30], 1_000, spread_only(BLOOM, 2, 4));
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("applied {} bloom 4 300 Some({p0})", r.foes[1].0),
            format!("burst r0 bloom by {p0} dmg 0 hit 0 spread 1"),
        ],
        "one target in reach: one copy, the event counts what was placed"
    );
}

#[test]
fn a_copy_that_finds_six_rows_held_is_dropped_counted_and_not_in_the_event() {
    let mut r = entry_scene(
        &setup(vec![]),
        &[30, 40],
        1_000,
        spread_only(INFECTION, 2, 1),
    );
    for row in [BLOOM, BLAST, PLAIN, R1, R1 + 1, R1 + 2] {
        hold(&mut r, 1, row, 1, 5);
    }
    assert_eq!(st(&mut r.e).status_drops, 0);
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("applied {} infection 1 300 Some({p0})", r.foes[2].0),
            format!("burst r0 infection by {p0} dmg 0 hit 0 spread 1"),
        ]
    );
    assert_eq!(st(&mut r.e).status_drops, 1);
}

#[test]
fn the_appliers_ticks_tune_lengthens_a_copy() {
    let kinds = vec![tune("infection", json!({ "ticks_pct": 150 }))];
    let mut r = entry_scene(&tuned(kinds), &[30], 1_000, spread_only(INFECTION, 1, 1));
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("applied {} infection 1 450 Some({p0})", r.foes[1].0),
            format!("burst r0 infection by {p0} dmg 0 hit 0 spread 1"),
        ]
    );
}

#[test]
fn an_entry_whose_row_the_table_lacks_bursts_but_spreads_and_reports_nothing() {
    let mut r = entry_scene(&setup(vec![]), &[30], 1_000, |applier, at| StatusBurst {
        applier,
        row: 40,
        at,
        power: 1_000,
        radius: 48,
        damage_pct: 30,
        spread_count: 2,
        spread_radius: 48,
        spread_stacks: 1,
    });
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    assert_eq!(
        story(&r, 1),
        vec![format!("hit {} 300 by Some({p0})", r.foes[1].0)]
    );
    assert_eq!(
        st(&mut r.e)
            .enemies
            .iter()
            .filter(|e| !e.statuses.content.is_empty())
            .count(),
        0
    );
}

// ---- K. The tuned fields through a checked pack ----

fn apply_r1() -> Value {
    json!({ "type": "status_apply", "row": "r1", "on": "normal_hit", "stacks": 1 })
}

/// A pack the check accepts: `r1` is applied by a normal hit and tuned by `fields`; `edit` may
/// change the table first.
fn checked(fields: Value, edit: impl FnOnce(&mut Vec<Value>)) -> Setup {
    let mut rows = table();
    edit(&mut rows);
    Setup::new(vec![apply_r1(), tune("r1", fields)]).status_rows(rows)
}

fn r1_slots(r: &mut Rig) -> Vec<(u8, u32)> {
    st(&mut r.e).enemies[0]
        .statuses
        .content
        .iter()
        .map(|c| (c.stacks, c.ticks_left))
        .collect()
}

#[test]
fn a_tuned_stack_cap_and_ticks_hold_through_a_checked_pack() {
    let mut r = rig(
        &checked(json!({ "stack_cap": 5, "ticks_pct": 150 }), |_| {}),
        1,
    );
    let me = id_of(&mut r, 0);
    for _ in 0..6 {
        apply(&mut r, Who::Enemy(0), R1, 1, me, 1);
    }
    assert_eq!(
        r1_slots(&mut r),
        vec![(5, 150)],
        "cap 5 (untuned 1), 100 ticks x 150%"
    );
    let mut plain = rig(&Setup::new(vec![]).status_rows(table()), 1);
    let me = id_of(&mut plain, 0);
    for _ in 0..6 {
        apply(&mut plain, Who::Enemy(0), R1, 1, me, 1);
    }
    assert_eq!(r1_slots(&mut plain), vec![(1, 100)], "untuned");
}

#[test]
fn a_tuned_vulnerability_raises_the_next_hit() {
    let rows = |t: &mut Vec<Value>| t[4]["vulnerable_pct"] = json!(20);
    let mut r = rig(&checked(json!({ "vulnerable_pct": true }), rows), 1);
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Enemy(0), R1, 1, me, 1);
    let ev = strike(&mut r, Who::Enemy(0), 1_000, false);
    let dealt = ev.iter().find_map(|e| match e {
        DomainEvent::Hit { damage, .. } => Some(*damage),
        _ => None,
    });
    assert_eq!(dealt, Some(1_200), "a 1,000 hit on a vulnerable holder");
}

#[test]
fn a_tuned_pulse_hurts_at_sixty_and_one_hundred_twenty() {
    let rows = |t: &mut Vec<Value>| {
        t[4]["pulse"] = json!({ "every_ticks": 60, "damage_pct": 30, "targets": ["regular"] })
    };
    let mut r = rig(
        &checked(json!({ "pulse": true, "ticks_pct": 300 }), rows),
        1,
    );
    r.hps = vec![1_000_000];
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Enemy(0), R1, 1, me, 1_000);
    r.idle(120);
    let pulses: Vec<u32> = r
        .log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::Hit { damage: 300, .. }))
        .map(|(t, _)| *t)
        .collect();
    assert_eq!(pulses, vec![60, 120]);
}

// ---- L. Contagion, end to end ----

#[test]
fn contagion_passes_from_the_dead_to_the_crowd_one_hop_a_tick() {
    let kinds = vec![
        json!({ "type": "status_apply", "row": "infection", "on": "normal_hit", "stacks": 1 }),
        tune("infection", json!({ "spread_count": 3 })),
    ];
    let mut r = scene(
        &Setup::new(kinds).status_rows(table()),
        &[30, 40, 45],
        1_000,
    );
    r.hps[1] = 200;
    r.place();
    hold(&mut r, 1, INFECTION, 1, 500);
    die(&mut r, 0, &[(INFECTION, 1_000)]);
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    let ids: Vec<u32> = r.foes.iter().map(|f| f.0).collect();
    let id = |k: usize| ids[k];
    assert_eq!(
        story(&r, 1),
        vec![
            format!("hit {} 300 by Some({p0})", id(1)),
            format!("died {} by Some({p0})", id(1)),
            format!("hit {} 300 by Some({p0})", id(2)),
            format!("hit {} 300 by Some({p0})", id(3)),
            format!("applied {} infection 1 300 Some({p0})", id(2)),
            format!("applied {} infection 1 300 Some({p0})", id(3)),
            format!("burst r12288 infection by {p0} dmg 300 hit 3 spread 2"),
        ]
    );
    let q = queued(&mut r);
    assert_eq!(
        q.len(),
        1,
        "the dead neighbour's own entry waits for the next tick"
    );
    assert_eq!(
        (q[0].row, q[0].power, q[0].spread_count),
        (INFECTION, 500, 3)
    );
    r.tick(Input::default());
    assert_eq!(
        story(&r, 2),
        vec![
            format!("hit {} 150 by Some({p0})", id(2)),
            format!("hit {} 150 by Some({p0})", id(3)),
            format!("burst r12288 infection by {p0} dmg 150 hit 2 spread 0"),
        ]
    );
    assert_eq!(queued(&mut r), vec![]);
}

// ---- M. Dormancy and the savepoint ----

#[test]
fn the_bundled_pack_holds_its_content_rows_and_a_sword_world_gates_them_off() {
    let mut r = rig(&Setup::new(vec![]), 1);
    assert!(!with(&mut r, |w, _| w.has_status_table));
    assert_eq!(
        crate::statuses::Statuses::bundled().rows().len(),
        crate::limits::MAX_BUILTIN_SLOTS + 3
    );
}

#[test]
fn entries_at_every_decoder_maximum_survive_a_savepoint_and_play_alike() {
    let setup = setup(vec![]);
    let mut a = scene(&setup, &[30, 40], 1_000_000);
    a.hps[0] = 0;
    a.place();
    let me = id_of(&mut a, 0);
    let at = st(&mut a.e).enemies[0].at;
    for row in [INFECTION, 63] {
        push_entry(
            &mut a,
            StatusBurst {
                applier: me,
                row,
                at,
                power: 1_000_000,
                radius: 128,
                damage_pct: 1_000,
                spread_count: 4,
                spread_radius: 128,
                spread_stacks: 20,
            },
        );
    }
    st(&mut a.e).status_drops = 9;
    let mut b = restored_rig(&a, &setup);
    assert_eq!(st(&mut b.e).status_drops, 9);
    assert_eq!(queued(&mut b), queued(&mut a));
    assert_eq!(a.e.state_hash(), b.e.state_hash());
    for tick in 0..120 {
        a.e.step(&[Input::default(); 3]);
        b.e.step(&[Input::default(); 3]);
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    assert_eq!(queued(&mut a), vec![], "both resolved the entries");
    assert_eq!(queued(&mut b), vec![]);
}

// ---- I. burst_soul ----

use super::harvest_tests::{MAX, arena, bar_of, fills, heals, hp_of, set_heal, soul_gauge};

fn soul_setup(burst_soul: Option<u32>) -> Setup {
    let mut kinds = vec![soul_gauge(5)];
    if let Some(n) = burst_soul {
        kinds.push(tune("infection", json!({ "burst_soul": n })));
    }
    Setup::new(kinds).status_rows(table()).unchecked()
}

/// An arena of `players` with a dead holder and `hit` living enemies, and one queued burst entry
/// of `applier`'s at the holder; the heal of a soul is 10 percent of 1,000.
fn soul_arena(setup: &Setup, players: u8, hit: usize, applier: u8) -> Rig {
    soul_arena_hp(setup, players, hit, applier, MAX)
}

fn soul_arena_hp(setup: &Setup, players: u8, hit: usize, applier: u8, hp: u32) -> Rig {
    let mut hps = vec![0];
    hps.extend(std::iter::repeat_n(hp, hit));
    let mut r = arena(setup, players, &hps, 10);
    r.place();
    let who = id_of(&mut r, applier);
    let at = st(&mut r.e).enemies[0].at;
    push_entry(
        &mut r,
        StatusBurst {
            applier: who,
            row: INFECTION,
            at,
            power: 1_000,
            radius: 48,
            damage_pct: 30,
            ..StatusBurst::default()
        },
    );
    r
}

#[test]
fn a_burst_that_hurts_enough_enemies_raises_one_soul_once() {
    for hit in [3, 5] {
        let mut r = soul_arena(&soul_setup(Some(3)), 1, hit, 0);
        r.tick_keep(&[0], Input::default());
        assert_eq!(bar_of(&mut r, 0), 5, "{hit} hurt: one soul's fill");
        assert_eq!(hp_of(&mut r, 0), 600, "10 percent of 1,000, once");
        assert_eq!(heals(&r), vec![100]);
        assert_eq!(fills(&r, 0), vec![(5, 5, false)]);
        let last = story(&r, 1).pop().unwrap();
        assert!(
            last.ends_with(&format!("dmg 300 hit {hit} spread 0")),
            "the event is the same with the soul: {last}"
        );
    }
}

#[test]
fn too_few_hurt_or_no_tune_raises_no_soul() {
    let mut r = soul_arena(&soul_setup(Some(3)), 1, 2, 0);
    r.tick_keep(&[0], Input::default());
    assert_eq!(
        (bar_of(&mut r, 0), hp_of(&mut r, 0)),
        (0, 500),
        "2 hurt of 3"
    );
    assert!(heals(&r).is_empty() && fills(&r, 0).is_empty());

    let mut r = soul_arena(&soul_setup(None), 1, 3, 0);
    r.tick_keep(&[0], Input::default());
    assert_eq!((bar_of(&mut r, 0), hp_of(&mut r, 0)), (0, 500), "no tune");
    assert!(heals(&r).is_empty() && fills(&r, 0).is_empty());
}

#[test]
fn the_soul_fills_only_up_to_the_bar() {
    let mut r = soul_arena(&soul_setup(Some(3)), 1, 3, 0);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 98;
    r.tick_keep(&[0], Input::default());
    assert_eq!(bar_of(&mut r, 0), 100);
    assert_eq!(fills(&r, 0), vec![(2, 100, true)]);
}

#[test]
fn a_downed_applier_hurts_and_keeps_the_kills_but_gets_no_soul() {
    let mut r = soul_arena_hp(&soul_setup(Some(3)), 2, 3, 0, 200);
    set_heal(&mut r, 10);
    st(&mut r.e).players[slot(0)].hp = 0;
    let p0 = id_of(&mut r, 0);
    r.tick_keep(&[0, 1], Input::default());
    let killers: Vec<Option<EntityId>> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Died { killer, .. } => Some(*killer),
            _ => None,
        })
        .collect();
    assert_eq!(
        killers,
        vec![Some(p0); 3],
        "the burst kills, the downed applier's"
    );
    assert_eq!(bar_of(&mut r, 0), 0);
    assert_eq!(bar_of(&mut r, 1), 0, "nobody else is credited");
    assert!(heals(&r).is_empty() && fills(&r, 0).is_empty());
}

// ---- Gaps closed after the plan check ----

/// Where each enemy stands, to put it back before every tick (a plain tick would also refill
/// the hit points).
struct Pins(Vec<(EntityId, Point)>);

fn pin(r: &mut Rig) -> Pins {
    r.place();
    Pins(st(&mut r.e).enemies.iter().map(|e| (e.id, e.at)).collect())
}

/// Moves enemy `k` (the rig's order) and its pin.
fn put_at(r: &mut Rig, pins: &mut Pins, k: usize, at: Point) {
    let id = r.foes[k];
    for e in &mut st(&mut r.e).enemies {
        if e.id == id {
            e.at = at;
        }
    }
    for p in &mut pins.0 {
        if p.0 == id {
            p.1 = at;
        }
    }
}

/// One tick with every foe back where `pins` says and the hit points left as they are.
fn step_pinned(r: &mut Rig, pins: &Pins) {
    let ids = r.foes.clone();
    let s = st(&mut r.e);
    s.enemies.retain(|e| ids.contains(&e.id));
    for e in &mut s.enemies {
        if let Some((_, at)) = pins.0.iter().find(|(i, _)| *i == e.id) {
            e.at = *at;
        }
    }
    for i in 0..3 {
        if let Some(me) = PlayerIdx::new(i) {
            if usize::from(i) < s.players.len() && s.players[me].hp > 0 {
                s.players[me].hp = 1_000_000;
            }
        }
    }
    r.e.step(&[Input::default(); 3]);
    r.ticks += 1;
    for ev in r.e.events() {
        r.log.push((r.ticks, ev.clone()));
    }
}

fn blast_entry(applier: EntityId, at: Point, power: u32) -> StatusBurst {
    StatusBurst {
        applier,
        row: BLAST,
        at,
        power,
        radius: 48,
        damage_pct: 100,
        ..StatusBurst::default()
    }
}

// C4: what queues and what does not.

#[test]
fn a_pulse_kill_queues_one_entry() {
    let mut rows = table();
    rows[0]["pulse"] =
        json!({ "every_ticks": 5, "damage_pct": 30, "targets": ["regular", "elite", "boss"] });
    let kinds = vec![tune("infection", json!({ "pulse": true }))];
    let mut r = rig(&Setup::new(kinds).status_rows(rows).unchecked(), 1);
    let pins = pin(&mut r);
    set_hp(&mut r, 0, 300);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    for _ in 0..12 {
        step_pinned(&mut r, &pins);
        if !queued(&mut r).is_empty() {
            break;
        }
    }
    let q = queued(&mut r);
    assert_eq!(q.len(), 1, "the pulse's 300 killed the 300-point holder");
    assert_eq!((q[0].row, q[0].power), (INFECTION, 1_000));
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::Died { entity, .. } if *entity == r.foes[0])),
        "it died"
    );
}

#[test]
fn a_rune_burst_kill_queues_one_entry() {
    let mut r = scene(&setup(vec![]), &[30], 1_000);
    hold(&mut r, 1, INFECTION, 1, 1_000);
    set_hp(&mut r, 1, 10);
    with(&mut r, |w, s| {
        let p = &mut s.players[slot(0)];
        p.burst_pct = 100;
        p.burst_radius = 48;
        p.burst_depth = 1;
        s.enemies[0].hp = 0;
        s.enemies[0].max_hp = 1_000;
        let mut gone_off = 0;
        let mut ev = Vec::new();
        crate::sim::combat::bursts(w, s, slot(0), &mut gone_off, &mut ev);
        assert_eq!(gone_off, 1, "the kill burst went off");
    });
    assert_eq!(st(&mut r.e).enemies[1].hp, 0);
    let q = queued(&mut r);
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].row, INFECTION);
}

#[test]
fn a_self_destruct_queues_nothing() {
    let mut r = rig(&setup(vec![]), 1);
    set_hp(&mut r, 0, 1_000);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    let rule: crate::behaviour::Rule = serde_json::from_value(json!({
        "when": { "type": "always" }, "target": "self",
        "do": { "type": "telegraph", "ticks": 4 }, "self_destruct": true }))
    .expect("a rule");
    with(&mut r, |w, s| {
        s.enemies[0].rules.clear();
        s.enemies[0].rules.push(crate::sim::state::RuleState {
            cooldown_left: 0,
            charges_left: crate::sim::state::UNLIMITED,
            fired: false,
        });
        let mut ev = Vec::new();
        crate::sim::agents::fire_first_rule(w, s, Who::Enemy(0), &[rule], &mut ev);
    });
    let e = &st(&mut r.e).enemies[0];
    assert_eq!((e.hp, e.burst), (0, true), "the exploder removed itself");
    assert_eq!(queued(&mut r), vec![]);
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn a_shrine_clearing_queues_nothing() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let def = state.enemies[0].def;
        let w = std::sync::Arc::make_mut(world);
        let enemy = w.defs.agent(def).clone();
        w.defs.agent_mut(def).movement = crate::behaviour::Movement::Shrine {
            fight_ticks: 600,
            guardians: crate::behaviour::Guardians {
                enemy: Box::new(enemy),
                count: 1,
                radius: Fx::px(10),
            },
        };
        let e = &mut state.enemies[0];
        e.shrine = Some(Box::new(crate::sim::state::ShrineState {
            fight: Some(0),
            guardians: vec![],
        }));
        e.statuses.content.push(crate::sim::state::ContentStatus {
            row: INFECTION,
            stacks: 1,
            variant: 0,
            source: me,
            ticks_left: 300,
            total: 300,
            value_pct: 0,
            next_pulse: 0,
            power: 1_000,
        });
    }
    let pins = pin(&mut r);
    step_pinned(&mut r, &pins);
    let id = r.foes[0];
    assert!(
        r.log.iter().any(|(_, e)| matches!(
            e,
            DomainEvent::Died { entity, killer: None, .. } if *entity == id
        )),
        "the shrine was cleared (a Died with no killer)"
    );
    // The dots pass runs while the shrine holds a row, so an entry queued this tick would
    // resolve this tick: no event is the proof as much as the empty queue.
    assert!(
        !r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::StatusBurst { .. })),
        "no burst went off"
    );
    assert_eq!(queued(&mut r), vec![]);
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn a_shrine_that_leaves_unkilled_queues_nothing() {
    let mut r = rig(&setup(vec![]), 2);
    let me = id_of(&mut r, 0);
    let guardian = r.foes[1];
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let def = state.enemies[0].def;
        let w = std::sync::Arc::make_mut(world);
        let enemy = w.defs.agent(def).clone();
        w.defs.agent_mut(def).movement = crate::behaviour::Movement::Shrine {
            fight_ticks: 600,
            guardians: crate::behaviour::Guardians {
                enemy: Box::new(enemy),
                count: 1,
                radius: Fx::px(10),
            },
        };
        let e = &mut state.enemies[0];
        // One tick short of the timer, with a guardian still alive: the shrine leaves.
        e.shrine = Some(Box::new(crate::sim::state::ShrineState {
            fight: Some(599),
            guardians: vec![guardian],
        }));
        e.statuses.content.push(crate::sim::state::ContentStatus {
            row: INFECTION,
            stacks: 1,
            variant: 0,
            source: me,
            ticks_left: 300,
            total: 300,
            value_pct: 0,
            next_pulse: 0,
            power: 1_000,
        });
    }
    let pins = pin(&mut r);
    let id = r.foes[0];
    step_pinned(&mut r, &pins);
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::EliteLeft { elite } if *elite == id)),
        "the shrine left, alive"
    );
    // The dots pass runs while the shrine holds a row, so an entry queued this tick would
    // resolve this tick: no event is the proof as much as the empty queue.
    assert!(
        !r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::StatusBurst { .. })),
        "no burst went off"
    );
    assert_eq!(queued(&mut r), vec![]);
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn a_boss_part_breaking_queues_nothing() {
    let mut r = boss_rig(&setup(vec![]), 40, 1, 0, 0);
    let me = id_of(&mut r, 0);
    assert_eq!(
        apply(&mut r, Who::Boss, INFECTION, 1, me, 1_000),
        Applied::Put
    );
    st(&mut r.e).boss.as_mut().expect("a boss").parts[0].hp = 10;
    let ev = strike(&mut r, Who::BossPart(0), 10, false);
    assert!(
        ev.iter()
            .any(|e| matches!(e, DomainEvent::PartBroken { .. })),
        "the part broke"
    );
    assert_eq!(queued(&mut r), vec![]);
    assert_eq!(
        st(&mut r.e).boss.as_ref().unwrap().statuses.content.len(),
        1
    );
}

// B: a living elite is no place for a regular-only row.

fn regular_only_bloom() -> Vec<Value> {
    let mut rows = table();
    rows[1]["targets"] = json!(["regular"]);
    rows
}

#[test]
fn a_living_elite_takes_no_regular_only_row_and_it_is_not_counted() {
    let mut r = rig(
        &Setup::new(vec![])
            .status_rows(regular_only_bloom())
            .unchecked(),
        2,
    );
    super::make_elite(&mut r, 1);
    let me = id_of(&mut r, 0);
    for row in [INFECTION, BLAST, PLAIN, R1, R1 + 1, R1 + 2] {
        assert_eq!(apply(&mut r, Who::Enemy(1), row, 1, me, 1), Applied::Put);
    }
    assert_eq!(
        apply(&mut r, Who::Enemy(1), BLOOM, 1, me, 1),
        Applied::NotThere,
        "the elite is the wrong kind, though its six slots are full"
    );
    assert_eq!(st(&mut r.e).status_drops, 0);
    assert_eq!(apply(&mut r, Who::Enemy(0), BLOOM, 1, me, 1), Applied::Put);
}

// G: the target mask and the carry clamp.

#[test]
fn a_regular_only_rows_spread_skips_a_living_elite() {
    let setup = Setup::new(vec![])
        .status_rows(regular_only_bloom())
        .unchecked();
    let mut r = entry_scene(&setup, &[30, 40], 1_000, spread_only(BLOOM, 1, 1));
    super::make_elite(&mut r, 1);
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    assert_eq!(
        story(&r, 1),
        vec![
            format!("applied {} bloom 1 300 Some({p0})", r.foes[2].0),
            format!("burst r0 bloom by {p0} dmg 0 hit 0 spread 1"),
        ],
        "the elite 30 px out is passed over, the regular 40 px out takes it"
    );
}

#[test]
fn a_carry_of_twenty_is_held_to_the_rows_cap() {
    let mut r = entry_scene(&setup(vec![]), &[30], 1_000, spread_only(BLOOM, 1, 20));
    r.tick(Input::default());
    let p0 = id_of(&mut r, 0).0;
    assert_eq!(
        story(&r, 1)[0],
        format!("applied {} bloom 5 300 Some({p0})", r.foes[1].0),
        "bloom's cap is 5"
    );
}

// The entry's reach is the row's, inside the savepoint's bound by the statuses file's own check.

#[test]
fn an_entrys_radii_are_the_rows_at_their_maximum_and_a_wider_row_is_refused() {
    let mut rows = table();
    rows[0]["on_death"]["burst"]["radius"] = json!(128);
    rows[0]["on_death"]["spread"]["radius"] = json!(128);
    let mut r = rig(&Setup::new(vec![]).status_rows(rows).unchecked(), 1);
    set_hp(&mut r, 0, 10);
    hold(&mut r, 0, INFECTION, 1, 1_000);
    strike(&mut r, Who::Enemy(0), 10, false);
    let b = queued(&mut r)[0];
    assert_eq!((b.radius, b.spread_radius), (128, 128));
    assert!(
        u32::from(b.radius) <= crate::rewards::MAX_BURST_RADIUS_PX
            && u32::from(b.spread_radius) <= crate::rewards::MAX_BURST_RADIUS_PX,
        "inside the decoder's bound (240 px), the row's own 128 px being the file's"
    );
    // One past it never reaches the engine: the statuses file is refused at the row.
    let mut rows = table();
    rows[0]["on_death"]["burst"]["radius"] = json!(129);
    let refused =
        std::panic::catch_unwind(|| rig(&Setup::new(vec![]).status_rows(rows).unchecked(), 1));
    assert!(refused.is_err(), "radius 129 is refused by the pack check");
}

// E7: the burst's type reaches the hit and the match-up applies.

#[test]
fn the_burst_carries_its_damage_type_and_the_match_up_applies() {
    let hit_of = |weak: bool| {
        let mut r = entry_scene(&setup(vec![]), &[30], 1_000_000, |applier, at| {
            blast_entry(applier, at, 1_000)
        });
        if weak {
            let Run::V2 { world, state } = r.e.run_mut() else {
                panic!("the live rules");
            };
            let def = state.enemies[1].def;
            std::sync::Arc::make_mut(world).defs.agent_mut(def).profile =
                Some(crate::attack::Profile {
                    weak: vec![crate::attack::DamageType::Pyro],
                    ..Default::default()
                });
        }
        r.tick(Input::default());
        r.log
            .iter()
            .find_map(|(_, e)| match e {
                DomainEvent::Hit {
                    damage,
                    damage_type,
                    match_up,
                    ..
                } => Some((*damage, *damage_type, *match_up)),
                _ => None,
            })
            .expect("a hit")
    };
    use crate::attack::{DamageType, MatchUp};
    assert_eq!(
        hit_of(false),
        (1_000, Some(DamageType::Pyro), MatchUp::None)
    );
    let (weak, ty, up) = hit_of(true);
    assert_eq!((ty, up), (Some(DamageType::Pyro), MatchUp::Weak));
    assert_eq!(weak, WEAK_PYRO_OF_1000);
}

/// What a 1,000 pyro hit deals to an enemy weak to pyro under the bundled match-up percent.
const WEAK_PYRO_OF_1000: u32 = 1_200;

// E4: a chain of five infected enemies takes five ticks, one hop a tick.

#[test]
fn a_chain_of_five_takes_five_ticks_one_hop_a_tick() {
    let mut r = rig(&setup(vec![]), 5);
    let mut pins = pin(&mut r);
    let base = st(&mut r.e).players[slot(0)].at;
    for k in 0..5 {
        let at = Point {
            x: Fx(base.x.0 + Fx::px(100 + 40 * i32::try_from(k).unwrap()).0),
            y: base.y,
        };
        put_at(&mut r, &mut pins, k, at);
    }
    for k in 1..5 {
        set_hp(&mut r, k, 200);
        hold(&mut r, k, BLAST, 1, 1_000);
    }
    // The first holder is already dead, its entry queued.
    set_hp(&mut r, 0, 0);
    let me = id_of(&mut r, 0);
    let at = st(&mut r.e).enemies[0].at;
    push_entry(&mut r, blast_entry(me, at, 1_000));
    let ids: Vec<u32> = r.foes.iter().map(|f| f.0).collect();
    let p0 = me.0;
    for tick in 1..=5u32 {
        step_pinned(&mut r, &pins);
        let deaths: Vec<String> = story(&r, tick)
            .into_iter()
            .filter(|l| l.starts_with("died"))
            .collect();
        let want = if tick <= 4 {
            vec![format!(
                "died {} by Some({p0})",
                ids[usize::try_from(tick).unwrap()]
            )]
        } else {
            vec![]
        };
        assert_eq!(deaths, want, "tick {tick}");
        let last = story(&r, tick).pop().unwrap();
        let hit = if tick <= 4 { 1 } else { 0 };
        assert_eq!(
            last,
            format!("burst r12288 blast by {p0} dmg 1000 hit {hit} spread 0"),
            "tick {tick}"
        );
    }
    assert_eq!(queued(&mut r), vec![], "the last link found nobody");
}

// E3: twelve entries, each aimed at its own enemy.

#[test]
fn twelve_entries_each_at_its_own_enemy_resolve_eight_then_four_in_order() {
    let mut r = rig(&setup(vec![]), 12);
    let mut pins = pin(&mut r);
    let base = st(&mut r.e).players[slot(0)].at;
    for k in 0..12usize {
        let (col, row) = (i32::try_from(k % 4).unwrap(), i32::try_from(k / 4).unwrap());
        let at = Point {
            x: Fx(base.x.0 + Fx::px(150 * col - 225).0),
            y: Fx(base.y.0 + Fx::px(200 * row - 200).0),
        };
        put_at(&mut r, &mut pins, k, at);
    }
    let me = id_of(&mut r, 0);
    for k in 0..12usize {
        let at = st(&mut r.e).enemies[k].at;
        push_entry(
            &mut r,
            blast_entry(me, at, 100 * u32::try_from(k + 1).unwrap()),
        );
    }
    let ids: Vec<u32> = r.foes.iter().map(|f| f.0).collect();
    let hits = |r: &Rig, tick: u32| -> Vec<String> {
        story(r, tick)
            .into_iter()
            .filter(|l| l.starts_with("hit"))
            .collect()
    };
    for k in 0..12 {
        set_hp(&mut r, k, 1_000_000);
    }
    step_pinned(&mut r, &pins);
    let p0 = me.0;
    let want = |range: std::ops::Range<usize>| -> Vec<String> {
        range
            .map(|k| format!("hit {} {} by Some({p0})", ids[k], 100 * (k + 1)))
            .collect()
    };
    assert_eq!(
        hits(&r, 1),
        want(0..8),
        "the first eight, each on its own enemy"
    );
    assert_eq!(queued(&mut r).len(), 4);
    step_pinned(&mut r, &pins);
    assert_eq!(hits(&r, 2), want(8..12));
    assert_eq!(queued(&mut r), vec![]);
}

// F: the dots pass runs for a queued entry and for nothing else.

#[test]
fn the_dots_pass_runs_only_for_a_queued_entry() {
    let mut r = rig(&Setup::new(vec![]), 3);
    let (idle, busy) = with(&mut r, |w, s| {
        let mut ev = Vec::new();
        let tick = |s: &mut State, ev: &mut Vec<DomainEvent>| {
            crate::sim::entity::tick_statuses_and_aggro(
                s,
                w.tuning.aggro_decay,
                crate::sim::entity::ControlTick::of(&w.tuning),
                ev,
            )
        };
        let idle = tick(s, &mut ev);
        s.status_bursts.push(StatusBurst::default());
        (idle, tick(s, &mut ev))
    });
    assert!(!idle, "no dot, no entry: the pass is skipped");
    assert!(busy, "an entry queued: the pass runs and resolves it");
}

// D: the frozen rules never emit the event.

#[test]
fn a_version_one_run_emits_no_status_burst() {
    let pack = crate::pack::Pack::from_bytes(include_bytes!(
        "../../tests/corpus/v1/packs/32ec7296e6d6391476878f95571c434f7a15ed74236d26988dd8d88573bc3dd5.json"
    ))
    .expect("the version 1 pack");
    let content = pack.content();
    let bytes: &[u8] = include_bytes!("../../tests/corpus/v1/runs/trial/run.replay");
    let recorded = crate::run_replay::RunReplay::from_bytes(bytes).expect("a run replay");
    let stage = crate::run_setup::stage_in(&recorded.setup, content).expect("a stage");
    let inputs = recorded
        .unpack_inputs(crate::run_setup::max_replay_ticks(
            &recorded.setup,
            &stage,
            content.time_limit(),
        ))
        .expect("inputs");
    let commands = recorded.unpack_commands().expect("commands");
    let mut e = Engine::start_with(&recorded.setup, content).expect("the run starts");
    let mut next = commands.iter().peekable();
    let mut events = 0usize;
    for input in inputs.into_iter().take(300) {
        while let Some(c) = next.next_if(|c| c.tick == e.tick()) {
            e.v1_pick_step(&[Some(c.index), None, None])
                .expect("a recorded choice");
        }
        e.step(&[input, Default::default(), Default::default()]);
        for event in e.events() {
            events += 1;
            assert!(
                !matches!(event, DomainEvent::StatusBurst { .. }),
                "{event:?}"
            );
        }
    }
    assert_eq!(e.tick(), 300, "the 300 ticks were played");
    assert!(events > 0, "the run did something");
}

// K: the tuned fields through a checked pack and six real hits.

const MARK: u8 = FIRST + 7;

fn mark_table() -> Vec<Value> {
    let mut rows = table();
    rows.push(row("mark", 3, 300, &["regular", "elite", "boss"]));
    rows
}

/// Six normal swings on `mark` applied by `status_apply`, tuned by `fields` when given: the stacks
/// and the total duration of the one slot the enemy holds.
fn six_hits(fields: Option<Value>) -> (u8, u32) {
    let mut kinds = vec![json!({ "type": "status_apply", "row": "mark",
        "on": "normal_hit", "stacks": 1 })];
    if let Some(f) = fields {
        kinds.push(tune("mark", f));
    }
    let mut r = rig(&Setup::new(kinds).status_rows(mark_table()), 1);
    for _ in 0..6 {
        r.walk("A", 30);
        r.reset_combo();
    }
    let hits = r
        .log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::Hit { .. }))
        .count();
    assert!(hits >= 6, "six swings landed ({hits} hits)");
    let slots = &st(&mut r.e).enemies[0].statuses.content;
    assert_eq!(slots.len(), 1);
    let c = slots.iter().next().copied().unwrap();
    assert_eq!(c.row, MARK);
    (c.stacks, c.total)
}

#[test]
fn six_hits_give_three_stacks_untuned_five_with_a_tuned_cap_and_450_ticks_tuned() {
    assert_eq!(
        six_hits(None),
        (3, 300),
        "untuned: the row's cap 3 and 300 ticks"
    );
    assert_eq!(six_hits(Some(json!({ "stack_cap": 5 }))), (5, 300));
    assert_eq!(six_hits(Some(json!({ "ticks_pct": 150 }))), (3, 450));
}

// L: Contagion end to end, from a smash hit.

/// A smash of one short active phase whose box is narrow enough to reach one enemy.
fn narrow_smash() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 1, "damage": 1_000,
          "hit_box": { "type": "circle", "radius": 3_000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 4 }] })
}

#[test]
fn contagion_from_a_smash_hit_through_the_second_swing_to_the_crowd() {
    let kinds = vec![
        json!({ "type": "status_apply", "row": "infection", "on": "smash_hit",
            "steps": "smashes", "stacks": 1 }),
        tune("infection", json!({ "spread_count": 3 })),
    ];
    let setup = Setup::new(kinds)
        .status_rows(table())
        .attack("B", narrow_smash());
    // The holder 16 px ahead of the player; its neighbours 30, 40 and 45 px beyond it.
    let mut r = rig(&setup, 4);
    r.at = vec![REACH, REACH + 30, REACH + 40, REACH + 45];
    let pins = pin(&mut r);
    set_hp(&mut r, 0, 1_500);
    set_hp(&mut r, 1, 200);
    for k in 2..4 {
        set_hp(&mut r, k, 1_000);
    }
    // The first swing (a smash press) infects the holder with the hit's damage as power.
    let swing = |r: &mut Rig, smash: bool| {
        for n in 0..20 {
            let input = if n == 1 {
                press(smash)
            } else {
                Input::default()
            };
            // Step with the foes pinned and the hit points kept: a swing in two presses.
            let ids = r.foes.clone();
            let s = st(&mut r.e);
            s.enemies.retain(|e| ids.contains(&e.id));
            for e in &mut s.enemies {
                if let Some((_, at)) = pins.0.iter().find(|(i, _)| *i == e.id) {
                    e.at = *at;
                }
            }
            s.players[slot(0)].hp = 1_000_000;
            r.e.step(&[input, Input::default(), Input::default()]);
            r.ticks += 1;
            for ev in r.e.events() {
                r.log.push((r.ticks, ev.clone()));
            }
        }
    };
    swing(&mut r, true);
    let holder = &st(&mut r.e).enemies[0];
    let slots: Vec<_> = holder
        .statuses
        .content
        .iter()
        .map(|c| (c.row, c.power))
        .collect();
    let dealt = r
        .log
        .iter()
        .find_map(|(_, e)| match e {
            DomainEvent::Hit { target, damage, .. } if *target == r.foes[0] => Some(*damage),
            _ => None,
        })
        .expect("the smash hit the holder");
    assert_eq!(
        slots,
        vec![(INFECTION, dealt)],
        "the row stands with the hit's damage as power"
    );
    assert_eq!(dealt, SMASH_DEALT);
    assert_eq!(st(&mut r.e).enemies[0].hp, 1_500 - dealt);
    // A second swing kills it.
    swing(&mut r, true);
    let died_at = r
        .log
        .iter()
        .find_map(|(t, e)| {
            matches!(e, DomainEvent::Died { entity, .. } if *entity == r.foes[0]).then_some(*t)
        })
        .expect("the second swing killed the holder");
    let ids: Vec<u32> = r.foes.iter().map(|f| f.0).collect();
    let p = id_of(&mut r, 0).0;
    // The burst tick: all three neighbours hit, the 200-point one dies, the copies go to the two
    // survivors (the dead one cannot hold the row: spread 2 of the tuned 3).
    let tick_after = died_at + 1;
    assert_eq!(
        story(&r, tick_after),
        vec![
            format!("hit {} 300 by Some({p})", ids[1]),
            format!("died {} by Some({p})", ids[1]),
            format!("hit {} 300 by Some({p})", ids[2]),
            format!("hit {} 300 by Some({p})", ids[3]),
            format!("applied {} infection 1 300 Some({p})", ids[2]),
            format!("applied {} infection 1 300 Some({p})", ids[3]),
            format!("burst r12288 infection by {p} dmg 300 hit 3 spread 2"),
        ]
    );
}

/// What the narrow smash deals the holder: its `damage`, no vulnerability or defence on a bare rig.
const SMASH_DEALT: u32 = 1_000;
