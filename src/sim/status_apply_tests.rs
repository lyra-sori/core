//! The status row engine on the enemy side (ADR-SIM-5 points 2 and 9, ADR-SIM-9 points 3 and 5):
//! a content row applied by a hit, aged, tuned by the applier's style and read by the damage and
//! the pulse. The tests are a child of `down_tests` and play on its rig; every number is a test
//! value, not content.

use super::*;
use crate::sim::state::ContentStatus;

/// First content row of the table (after the eight built-ins).
const FIRST: u8 = 8;

fn row(id: &str, cap: u8, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": cap, "ticks": ticks })
}

/// The test table: `mark`, `lull`, `infection`, then `r1` to `r5`.
fn table() -> Vec<Value> {
    let mut rows = vec![
        row("mark", 3, 300, &["regular", "elite", "boss"]),
        row("lull", 1, 180, &["regular"]),
        {
            let mut r = row("infection", 5, 600, &["regular", "elite", "boss"]);
            r["vulnerable_pct"] = json!(20);
            r["pulse"] = json!({ "every_ticks": 60, "damage_pct": 30,
                "targets": ["regular", "elite", "boss"] });
            r
        },
    ];
    for i in 1..=5 {
        rows.push(row(&format!("r{i}"), 1, 100, &["regular", "elite", "boss"]));
    }
    rows
}

fn setup(own: Vec<Value>) -> Setup {
    Setup::new(own).status_rows(table())
}

/// The content slots of `who`.
fn content_of(r: &mut Rig, who: crate::sim::entity::Who) -> Vec<ContentStatus> {
    use crate::sim::entity::Who;
    let s = st(&mut r.e);
    let store = match who {
        Who::Enemy(i) => &s.enemies[i].statuses,
        Who::Boss => &s.boss.as_ref().expect("a boss").statuses,
        Who::BossPart(i) => &s.boss.as_ref().expect("a boss").parts[i].statuses,
        Who::Player(_) | Who::Companion(_) => panic!("no content slots there"),
    };
    store.content.iter().copied().collect()
}

#[test]
fn a_pack_naming_content_rows_loads_and_the_world_sees_none_without_them() {
    let r = rig(&setup(vec![]), 1);
    let Run::V2 { .. } = r.e.run() else {
        panic!("the live rules");
    };
    assert_eq!(FIRST as usize, crate::limits::MAX_BUILTIN_SLOTS);
}

// ---- A. The apply, direct ----

use crate::sim::entity::{Applied, Who};
use crate::sim::world::World;

const MARK: u8 = FIRST;
const LULL: u8 = FIRST + 1;
const INFECTION: u8 = FIRST + 2;
const R1: u8 = FIRST + 3;

fn with<R>(r: &mut Rig, f: impl FnOnce(&World, &mut State) -> R) -> R {
    match r.e.run_mut() {
        Run::V2 { world, state } => f(world, state),
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn id_of(r: &mut Rig, player: u8) -> EntityId {
    st(&mut r.e).players.id(slot(player))
}

/// One application, with the events it reported.
fn apply(
    r: &mut Rig,
    who: Who,
    row: u8,
    stacks: u8,
    source: EntityId,
    power: u32,
) -> (Applied, Vec<DomainEvent>) {
    with(r, |w, s| {
        let mut ev = Vec::new();
        let got = s.apply_content_row(w, who, row, stacks, source, power, &mut ev);
        (got, ev)
    })
}

fn rows_of(r: &mut Rig, who: Who) -> Vec<u8> {
    content_of(r, who).iter().map(|c| c.row).collect()
}

fn make_hidden(r: &mut Rig, i: usize) {
    make_elite(r, i);
    st(&mut r.e).enemies[i]
        .elite
        .as_mut()
        .expect("an elite")
        .disguised = true;
}

#[test]
fn a_first_application_writes_the_slot_and_reports_it() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    let (got, ev) = apply(&mut r, Who::Enemy(0), MARK, 1, me, 1000);
    assert_eq!(got, Applied::Put);
    assert_eq!(
        content_of(&mut r, Who::Enemy(0)),
        vec![ContentStatus {
            row: 8,
            stacks: 1,
            variant: 0,
            source: me,
            ticks_left: 300,
            total: 300,
            value_pct: 0,
            next_pulse: 0,
            power: 1000,
        }]
    );
    let [
        DomainEvent::StatusApplied {
            target,
            status,
            stacks,
            duration_ticks,
            source,
        },
    ] = &ev[..]
    else {
        panic!("one StatusApplied: {ev:?}");
    };
    assert_eq!(*target, st(&mut r.e).enemies[0].id);
    assert_eq!(status.as_str(), "mark");
    assert_eq!((*stacks, *duration_ticks), (1, 300));
    assert_eq!(*source, Some(me));
}

#[test]
fn stacks_rise_to_the_cap_and_a_refresh_restarts_the_timer() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    for _ in 0..4 {
        apply(&mut r, Who::Enemy(0), MARK, 1, me, 1);
    }
    assert_eq!(
        content_of(&mut r, Who::Enemy(0))[0].stacks,
        3,
        "the cap is 3"
    );
    st(&mut r.e).enemies[0].statuses.content[0].ticks_left = 120;
    apply(&mut r, Who::Enemy(0), MARK, 1, me, 1);
    let c = content_of(&mut r, Who::Enemy(0))[0];
    assert_eq!((c.ticks_left, c.total), (300, 300));
}

#[test]
fn the_last_applier_holds_source_and_power() {
    let mut r = rig_party(&setup(vec![]), 1, 2);
    let (p0, p1) = (id_of(&mut r, 0), id_of(&mut r, 1));
    apply(&mut r, Who::Enemy(0), MARK, 1, p0, 1000);
    apply(&mut r, Who::Enemy(0), MARK, 1, p1, 700);
    let c = content_of(&mut r, Who::Enemy(0))[0];
    assert_eq!((c.source, c.power), (p1, 700));
    apply(&mut r, Who::Enemy(0), MARK, 1, p0, 1000);
    let c = content_of(&mut r, Who::Enemy(0))[0];
    assert_eq!((c.source, c.power), (p0, 1000));
}

#[test]
fn a_row_stands_only_on_the_targets_it_lists() {
    let mut r = rig(&setup(vec![]), 2);
    make_elite(&mut r, 1);
    let me = id_of(&mut r, 0);
    let (got, ev) = apply(&mut r, Who::Enemy(1), LULL, 1, me, 1);
    assert_eq!((got, ev.len()), (Applied::NotThere, 0));
    assert!(content_of(&mut r, Who::Enemy(1)).is_empty());
    let (got, _) = apply(&mut r, Who::Enemy(1), MARK, 1, me, 1);
    assert_eq!(got, Applied::Put, "mark lists elites");
    assert_eq!(rows_of(&mut r, Who::Enemy(1)), vec![MARK]);
}

#[test]
fn a_boss_takes_a_row_that_lists_it() {
    let mut r = boss_rig(&setup(vec![]), 40, 1, 0, 0);
    let me = id_of(&mut r, 0);
    let (got, ev) = apply(&mut r, Who::Boss, LULL, 1, me, 1);
    assert_eq!((got, ev.len()), (Applied::NotThere, 0));
    let (got, _) = apply(&mut r, Who::Boss, MARK, 1, me, 1);
    assert_eq!(got, Applied::Put);
    assert_eq!(rows_of(&mut r, Who::Boss), vec![MARK]);
}

#[test]
fn six_places_then_a_drop_and_a_refresh_is_not_a_drop() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    for row in [MARK, LULL, INFECTION, R1, R1 + 1, R1 + 2] {
        assert_eq!(apply(&mut r, Who::Enemy(0), row, 1, me, 1).0, Applied::Put);
    }
    assert_eq!(
        rows_of(&mut r, Who::Enemy(0)),
        vec![MARK, LULL, INFECTION, R1, R1 + 1, R1 + 2]
    );
    let before = content_of(&mut r, Who::Enemy(0));
    let (got, ev) = apply(&mut r, Who::Enemy(0), R1 + 3, 1, me, 1);
    assert_eq!((got, ev.len()), (Applied::Dropped, 0));
    assert_eq!(content_of(&mut r, Who::Enemy(0)), before);
    assert_eq!(apply(&mut r, Who::Enemy(0), MARK, 1, me, 1).0, Applied::Put);
}

#[test]
fn a_player_a_companion_and_a_hidden_enemy_take_nothing() {
    let mut r = rig(&setup(vec![]), 2);
    make_hidden(&mut r, 1);
    let me = id_of(&mut r, 0);
    let s = st(&mut r.e);
    let mut c = s.enemies[0].clone();
    c.id = EntityId(s.next_id);
    s.next_id += 1;
    s.companions.push(c);
    for who in [Who::Player(slot(0)), Who::Companion(0), Who::Enemy(1)] {
        let (got, ev) = apply(&mut r, who, MARK, 1, me, 1);
        assert_eq!((got, ev.len()), (Applied::NotThere, 0), "{who:?}");
    }
}

#[test]
fn a_dead_target_takes_nothing() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    st(&mut r.e).enemies[0].hp = 0;
    assert_eq!(
        apply(&mut r, Who::Enemy(0), MARK, 1, me, 1).0,
        Applied::NotThere
    );
}

// ---- B. Ageing ----

/// One pass of the per-tick status step; whether it reports work for the dots pass.
fn age_once(r: &mut Rig) -> bool {
    with(r, |w, s| {
        let mut ev = Vec::new();
        crate::sim::entity::tick_statuses_and_aggro(
            s,
            w.tuning.aggro_decay,
            crate::sim::entity::ControlTick::of(&w.tuning),
            &mut ev,
        )
    })
}

#[test]
fn a_row_runs_out_after_its_ticks_and_the_pass_reports_it_while_it_lives() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Enemy(0), MARK, 1, me, 1);
    for _ in 0..299 {
        assert!(
            age_once(&mut r),
            "work for the dots pass while the row lives"
        );
    }
    assert_eq!(content_of(&mut r, Who::Enemy(0))[0].ticks_left, 1);
    assert!(!age_once(&mut r), "the last tick removes it");
    assert!(content_of(&mut r, Who::Enemy(0)).is_empty());
    assert!(!age_once(&mut r), "none lives, no dot lives");
}

#[test]
fn a_built_in_ages_as_it_did_beside_a_row() {
    let remaining = |with_row: bool| {
        let mut r = rig(&setup(vec![]), 1);
        let me = id_of(&mut r, 0);
        with(&mut r, |_, s| {
            s.add_status(
                Who::Enemy(0),
                StatusKind::Slow,
                me,
                10,
                100,
                &mut Vec::new(),
            );
        });
        if with_row {
            apply(&mut r, Who::Enemy(0), MARK, 1, me, 1);
        }
        for _ in 0..30 {
            age_once(&mut r);
        }
        let list = &st(&mut r.e).enemies[0].statuses;
        list.iter()
            .map(|b| (b.kind, b.remaining, b.stacks))
            .collect::<Vec<_>>()
    };
    assert_eq!(remaining(true), remaining(false));
    assert_eq!(remaining(false)[0].1, 70);
}

#[test]
fn the_boss_row_ages_too() {
    let mut r = boss_rig(&setup(vec![]), 40, 0, 0, 0);
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Boss, MARK, 1, me, 1);
    age_once(&mut r);
    assert_eq!(content_of(&mut r, Who::Boss)[0].ticks_left, 299);
}

#[test]
fn an_expired_row_closes_up_and_frees_its_place() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    for row in [MARK, LULL, INFECTION, R1, R1 + 1, R1 + 2] {
        apply(&mut r, Who::Enemy(0), row, 1, me, 1);
    }
    st(&mut r.e).enemies[0].statuses.content[1].ticks_left = 1;
    age_once(&mut r);
    assert_eq!(
        rows_of(&mut r, Who::Enemy(0)),
        vec![MARK, INFECTION, R1, R1 + 1, R1 + 2]
    );
    assert_eq!(
        apply(&mut r, Who::Enemy(0), R1 + 3, 1, me, 1).0,
        Applied::Put
    );
    assert_eq!(
        rows_of(&mut r, Who::Enemy(0)),
        vec![MARK, INFECTION, R1, R1 + 1, R1 + 2, R1 + 3]
    );
}
