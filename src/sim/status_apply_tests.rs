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

use crate::sim::entity::{Applied, Applier, Who};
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
        let got = s.apply_content_row(w, who, row, stacks, Applier { source, power }, &mut ev);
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

// ---- C. The hit wiring (a played swing) ----

fn apply_kind(row: &str, on: &str, steps: Option<Value>, stacks: u32) -> Value {
    let mut k = json!({ "type": "status_apply", "row": row, "on": on, "stacks": stacks });
    if let Some(steps) = steps {
        k["steps"] = steps;
    }
    k
}

/// A setup whose style names `kinds`; built without the dormancy check, which refuses them until
/// the rule ships.
fn styled(kinds: Vec<Value>) -> Setup {
    setup(kinds).unchecked()
}

fn applied_events(r: &Rig) -> Vec<(EntityId, String, u16)> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::StatusApplied {
                target,
                status,
                stacks,
                ..
            } => Some((*target, status.as_str().to_owned(), *stacks)),
            _ => None,
        })
        .collect()
}

/// The hits the player dealt, in order.
fn hit_damages(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .collect()
}

#[test]
fn a_normal_hit_applies_the_row_with_the_hits_damage_as_power() {
    let mut r = rig(&styled(vec![apply_kind("mark", "normal_hit", None, 1)]), 1);
    r.walk("A", 30);
    let c = content_of(&mut r, Who::Enemy(0));
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!((c[0].row, c[0].stacks), (MARK, 1));
    let hits = hit_damages(&r);
    assert_eq!(hits.len(), 1, "one hit");
    assert_eq!(c[0].power, hits[0]);
    assert_eq!(c[0].source, id_of(&mut r, 0));
}

#[test]
fn the_class_of_the_hit_decides() {
    // A smash hit puts no normal-hit row.
    let mut r = rig(&styled(vec![apply_kind("mark", "normal_hit", None, 1)]), 1);
    r.walk("B", 30);
    assert!(content_of(&mut r, Who::Enemy(0)).is_empty());
    // A smash-hit row puts one on a smash hit only.
    let kinds = vec![apply_kind("mark", "smash_hit", Some(json!("smashes")), 1)];
    let mut r = rig(&styled(kinds.clone()), 1);
    r.walk("A", 30);
    assert!(content_of(&mut r, Who::Enemy(0)).is_empty(), "a normal hit");
    let mut r = rig(&styled(kinds), 1);
    r.walk("B", 30);
    assert_eq!(rows_of(&mut r, Who::Enemy(0)), vec![MARK]);
}

#[test]
fn a_step_list_names_the_hits_that_apply() {
    let kinds = vec![apply_kind("mark", "smash_hit", Some(path("B")), 1)];
    let mut r = rig(&styled(kinds.clone()), 1);
    r.walk("B", 30);
    assert_eq!(rows_of(&mut r, Who::Enemy(0)), vec![MARK], "B");
    let mut r = rig(&styled(kinds), 1);
    r.walk("AB", 30);
    assert!(content_of(&mut r, Who::Enemy(0)).is_empty(), "AB");
}

#[test]
fn a_counter_applies_on_the_step_that_took_the_bonus() {
    let kinds = vec![apply_kind("mark", "counter", None, 1)];
    let mut r = rig(&styled(kinds.clone()), 1);
    r.walk("A", 30);
    assert!(
        content_of(&mut r, Who::Enemy(0)).is_empty(),
        "no counter taken"
    );
    let mut r = rig(&styled(kinds), 1);
    r.tick(Input::default());
    r.tick(press(false));
    st(&mut r.e).players[slot(0)].combat.counter_bonus_step = 1;
    r.idle(30);
    assert_eq!(rows_of(&mut r, Who::Enemy(0)), vec![MARK], "counter taken");
}

fn base_smash(row: &str) -> Value {
    json!({ "type": "apply_row", "row": row, "stacks": 1 })
}

#[test]
fn the_base_smash_applies_its_row_on_a_smash_hit() {
    let s = setup(vec![]).smash_effect(base_smash("lull")).unchecked();
    let mut r = rig(&s, 1);
    r.walk("B", 30);
    assert_eq!(rows_of(&mut r, Who::Enemy(0)), vec![LULL]);
    let mut r = rig(&s, 1);
    r.walk("A", 30);
    assert!(content_of(&mut r, Who::Enemy(0)).is_empty(), "a normal hit");
}

#[test]
fn a_replaced_unknown_or_built_in_smash_row_applies_nothing() {
    let replaced = setup(vec![
        json!({ "type": "smash_effect", "effect": { "type": "bleed" } }),
    ])
    .smash_effect(base_smash("lull"))
    .unchecked();
    for s in [
        replaced,
        setup(vec![])
            .smash_effect(base_smash("no_such_row"))
            .unchecked(),
        setup(vec![]).smash_effect(base_smash("bleed")).unchecked(),
    ] {
        let mut r = rig(&s, 1);
        r.walk("B", 30);
        assert!(content_of(&mut r, Who::Enemy(0)).is_empty());
        let rows = applied_events(&r);
        assert!(
            rows.iter()
                .all(|(_, row, _)| !["mark", "lull", "infection"].contains(&row.as_str())),
            "{rows:?}"
        );
    }
}

#[test]
fn a_hit_that_kills_applies_nothing() {
    let mut r = rig(&styled(vec![apply_kind("mark", "normal_hit", None, 1)]), 1);
    r.hps = vec![1];
    r.walk("A", 30);
    assert!(applied_events(&r).is_empty(), "{:?}", applied_events(&r));
}

#[test]
fn a_hit_on_a_boss_part_puts_the_row_on_the_boss() {
    let kinds = vec![apply_kind("mark", "normal_hit", None, 1)];
    let mut r = boss_rig(&styled(kinds), 24, 1, 0, 0);
    r.boss = Some(BossMode {
        part: true,
        ..r.boss.unwrap()
    });
    r.walk("A", 30);
    assert_eq!(rows_of(&mut r, Who::Boss), vec![MARK]);
    assert!(content_of(&mut r, Who::BossPart(0)).is_empty());
    let boss = st(&mut r.e).boss.as_ref().expect("a boss").id;
    assert!(applied_events(&r).iter().all(|(t, _, _)| *t == boss));
    assert!(!applied_events(&r).is_empty());
}

#[test]
fn a_part_hit_with_a_row_that_skips_the_boss_applies_nothing() {
    let kinds = vec![apply_kind("lull", "normal_hit", None, 1)];
    let mut r = boss_rig(&styled(kinds), 24, 1, 0, 0);
    r.boss = Some(BossMode {
        part: true,
        ..r.boss.unwrap()
    });
    r.walk("A", 30);
    assert!(content_of(&mut r, Who::Boss).is_empty());
}

#[test]
fn a_party_of_two_leaves_the_last_player_as_source() {
    let kinds = vec![apply_kind("mark", "normal_hit", None, 1)];
    let mut r = rig_party(&styled(kinds), 1, 2);
    r.tick_who(&[0, 1], Input::default());
    r.tick_who(&[0, 1], press(false));
    r.idle(30);
    let c = content_of(&mut r, Who::Enemy(0));
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].source, id_of(&mut r, 1), "the last in index order");
}

// ---- D. Tuned stacks and ticks ----

fn tune_kind(row: &str, field: &str, value: Value) -> Value {
    let mut t = json!({ "type": "status_tune", "row": row });
    t[field] = value;
    t
}

fn put(r: &mut Rig, row: u8, times: u32) {
    let me = id_of(r, 0);
    for _ in 0..times {
        apply(r, Who::Enemy(0), row, 1, me, 1);
    }
}

#[test]
fn the_appliers_tune_raises_the_stack_cap() {
    let mut r = rig(&styled(vec![tune_kind("mark", "stack_cap", json!(5))]), 1);
    put(&mut r, MARK, 6);
    assert_eq!(content_of(&mut r, Who::Enemy(0))[0].stacks, 5);
    let mut r = rig(&styled(vec![]), 1);
    put(&mut r, MARK, 6);
    assert_eq!(content_of(&mut r, Who::Enemy(0))[0].stacks, 3, "untuned");
}

#[test]
fn a_tune_of_another_row_changes_nothing() {
    let mut other = tune_kind("lull", "stack_cap", json!(1));
    other["ticks_pct"] = json!(200);
    let kinds = vec![other];
    let mut r = rig(&styled(kinds), 1);
    put(&mut r, MARK, 6);
    let c = content_of(&mut r, Who::Enemy(0))[0];
    assert_eq!((c.stacks, c.total), (3, 300));
}

#[test]
fn a_higher_held_count_stays_when_a_lower_cap_applies() {
    let mut r = rig(&styled(vec![]), 1);
    put(&mut r, MARK, 1);
    st(&mut r.e).enemies[0].statuses.content[0].stacks = 4;
    put(&mut r, MARK, 1);
    assert_eq!(
        content_of(&mut r, Who::Enemy(0))[0].stacks,
        4,
        "not 3, not 5"
    );
}

#[test]
fn ticks_pct_scales_the_duration_and_the_result_is_clamped() {
    let kinds = vec![tune_kind("mark", "ticks_pct", json!(150))];
    let mut r = rig(&styled(kinds), 1);
    put(&mut r, MARK, 1);
    let c = content_of(&mut r, Who::Enemy(0))[0];
    assert_eq!((c.ticks_left, c.total), (450, 450));

    let long = row("long", 1, 18_000, &["regular"]);
    let s = Setup::new(vec![tune_kind("long", "ticks_pct", json!(1000))])
        .status_rows(vec![long])
        .unchecked();
    let mut r = rig(&s, 1);
    put(&mut r, FIRST, 1);
    let c = content_of(&mut r, Who::Enemy(0))[0];
    assert_eq!((c.ticks_left, c.total), (36_000, 36_000));
}

// ---- E. vulnerable_pct ----

fn tuned_vulnerable() -> Vec<Value> {
    vec![tune_kind("infection", "vulnerable_pct", json!(true))]
}

/// What a 1,000-damage hit by player 0 on enemy 0 dealt.
fn dealt(r: &mut Rig) -> u32 {
    dealt_on(r, Who::Enemy(0))
}

/// What a 1,000-damage hit by player 0 on `who` dealt.
fn dealt_on(r: &mut Rig, who: Who) -> u32 {
    with(r, |w, s| {
        let b = crate::sim::Shot {
            at: s.at(who),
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
        let mut ev = Vec::new();
        crate::sim::damage(w, s, slot(0), b, who, &mut ev);
        ev.iter()
            .find_map(|e| match e {
                DomainEvent::Hit { damage, .. } => Some(*damage),
                _ => None,
            })
            .expect("a hit")
    })
}

#[test]
fn a_tuned_row_raises_the_damage_the_enemy_takes() {
    let mut r = rig(&styled(tuned_vulnerable()), 1);
    assert_eq!(dealt(&mut r), 1000);
    put(&mut r, INFECTION, 1);
    assert_eq!(dealt(&mut r), 1200, "flat, not per stack");
    put(&mut r, INFECTION, 3);
    assert_eq!(dealt(&mut r), 1200, "stacks do not add");
}

#[test]
fn it_adds_to_the_built_in_and_is_held_to_the_cap() {
    let mut r = rig(&styled(tuned_vulnerable()), 1);
    put(&mut r, INFECTION, 1);
    let me = id_of(&mut r, 0);
    with(&mut r, |_, s| {
        s.add_status(
            Who::Enemy(0),
            StatusKind::Vulnerable,
            me,
            30,
            600,
            &mut Vec::new(),
        );
    });
    assert_eq!(dealt(&mut r), 1500, "30 and 20 add");
    with(&mut r, |_, s| {
        let list = &mut s.enemies[0].statuses;
        let v = list
            .iter_mut()
            .find(|b| b.kind == StatusKind::Vulnerable)
            .unwrap();
        v.value_pct = 1000;
        v.stacks = 1;
    });
    // 1,000 percent is the cap: the row cannot raise it.
    assert_eq!(dealt(&mut r), 11_000);
}

#[test]
fn two_tuned_rows_add() {
    let mut second = row("sting", 1, 300, &["regular"]);
    second["vulnerable_pct"] = json!(30);
    let mut infection = row("infection", 5, 600, &["regular"]);
    infection["vulnerable_pct"] = json!(20);
    let tunes = vec![
        tune_kind("infection", "vulnerable_pct", json!(true)),
        tune_kind("sting", "vulnerable_pct", json!(true)),
    ];
    let s = Setup::new(tunes)
        .status_rows(vec![infection, second])
        .unchecked();
    let mut r = rig(&s, 1);
    put(&mut r, FIRST, 1);
    put(&mut r, FIRST + 1, 1);
    assert_eq!(dealt(&mut r), 1500);
}

#[test]
fn an_untuned_row_or_another_players_refresh_is_inert() {
    let mut r = rig(&styled(vec![]), 1);
    put(&mut r, INFECTION, 1);
    assert_eq!(dealt(&mut r), 1000, "no tune");
    let mut r = rig_party(&styled(tuned_vulnerable()), 1, 2);
    put(&mut r, INFECTION, 1);
    assert_eq!(dealt(&mut r), 1200);
    // Player 1 has the same style, so make its refresh untuned by dropping its style.
    let p1 = id_of(&mut r, 1);
    with(&mut r, |_, s| {
        s.players
            .career_mut(slot(1))
            .expertise
            .as_mut()
            .expect("a gauge")
            .style = None;
    });
    apply(&mut r, Who::Enemy(0), INFECTION, 1, p1, 1);
    assert_eq!(dealt(&mut r), 1000, "the source holds no tune");
}

#[test]
fn a_repeat_and_a_lingering_area_read_it_too() {
    use crate::sim::{linger_tests, repeat_tests};
    let mut r = rig(&styled(tuned_vulnerable()), 1);
    put(&mut r, INFECTION, 1);
    let got = with(&mut r, |w, s| {
        let tick = s.tick;
        let at = repeat_tests::list(s, &[0]);
        s.repeats.push(repeat_tests::entry(w, 0, tick, 100, at));
        let mut ev = Vec::new();
        crate::sim::combat::deal_repeats(w, s, &mut ev);
        ev
    });
    let hit = |ev: &[DomainEvent]| {
        ev.iter()
            .find_map(|e| match e {
                DomainEvent::Hit { damage, .. } => Some(*damage),
                _ => None,
            })
            .expect("a hit")
    };
    assert_eq!(hit(&got), 1200, "the repeat");
    let got = with(&mut r, |w, s| {
        s.enemies[0].at = linger_tests::HERE;
        s.lingers.push(linger_tests::linger(
            0,
            linger_tests::place(linger_tests::HERE),
            10,
            1,
            1000,
            100,
        ));
        linger_tests::pulse(w, s)
    });
    assert_eq!(hit(&got), 1200, "the lingering area");
}

// ---- F. pulse ----

fn tuned_pulse() -> Vec<Value> {
    vec![tune_kind("infection", "pulse", json!(true))]
}

fn put_with(r: &mut Rig, row: u8, power: u32) {
    let me = id_of(r, 0);
    apply(r, Who::Enemy(0), row, 1, me, power);
}

#[test]
fn a_pulse_hurts_on_its_timer_and_never_in_between() {
    let mut r = rig(&styled(tuned_pulse()), 1);
    put_with(&mut r, INFECTION, 1000);
    assert_eq!(content_of(&mut r, Who::Enemy(0))[0].next_pulse, 60);
    r.idle(59);
    assert_eq!(r.dealt, 0);
    r.idle(1);
    assert_eq!(r.dealt, 300, "tick 60");
    r.idle(59);
    assert_eq!(r.dealt, 300);
    r.idle(1);
    assert_eq!(r.dealt, 600, "tick 120");
}

#[test]
fn a_refresh_never_resets_the_countdown() {
    let mut r = rig(&styled(tuned_pulse()), 1);
    put_with(&mut r, INFECTION, 1000);
    r.idle(30);
    put_with(&mut r, INFECTION, 1000);
    assert_eq!(content_of(&mut r, Who::Enemy(0))[0].next_pulse, 30);
    r.idle(29);
    assert_eq!(r.dealt, 0);
    r.idle(1);
    assert_eq!(r.dealt, 300, "still tick 60");
}

#[test]
fn an_untuned_pulse_counts_down_and_hurts_nothing() {
    let mut r = rig(&styled(vec![apply_kind("r1", "normal_hit", None, 1)]), 1);
    put_with(&mut r, INFECTION, 1000);
    r.idle(61);
    assert_eq!(r.dealt, 0);
    assert_eq!(content_of(&mut r, Who::Enemy(0))[0].next_pulse, 59);
}

#[test]
fn a_pulse_does_at_least_one_while_there_is_power() {
    let mut r = rig(&styled(tuned_pulse()), 1);
    put_with(&mut r, INFECTION, 1);
    r.idle(60);
    assert_eq!(r.dealt, 1);
}

#[test]
fn an_invulnerable_boss_absorbs_the_pulse_and_keeps_the_row() {
    let mut r = boss_rig(&styled(tuned_pulse()), 40, 0, 0, 10);
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Boss, INFECTION, 1, me, 1000);
    let before = r.hurt;
    r.idle(61);
    assert_eq!(r.hurt, before);
    assert_eq!(rows_of(&mut r, Who::Boss), vec![INFECTION]);
}

#[test]
fn a_boss_that_is_not_invulnerable_takes_it() {
    let mut r = boss_rig(&styled(tuned_pulse()), 40, 0, 0, 0);
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Boss, INFECTION, 1, me, 1000);
    let before = r.hurt;
    r.idle(60);
    assert_eq!(r.hurt, before + 1);
}

#[test]
fn the_pulse_is_the_sources_plain_dot_hit_and_can_kill() {
    let mut r = rig(&styled(tuned_pulse()), 1);
    put_with(&mut r, INFECTION, 1000);
    r.hps = vec![300];
    r.idle(60);
    let me = id_of(&mut r, 0);
    let hits: Vec<_> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                damage,
                crit,
                echo,
                rune,
                player,
                ..
            } => Some((*damage, *crit, *echo, *rune, *player)),
            _ => None,
        })
        .collect();
    assert_eq!(hits, vec![(300, false, false, None, Some(me))]);
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::Died { killer, .. } if *killer == Some(me))),
        "the source killed it"
    );
    assert_eq!(applied_events(&r).len(), 0, "a pulse applies no row itself");
}

#[test]
fn a_pulse_hurts_only_the_kinds_it_lists() {
    let mut r_row = row("sting", 1, 600, &["regular", "elite"]);
    r_row["pulse"] = json!({ "every_ticks": 60, "damage_pct": 30, "targets": ["regular"] });
    let s = Setup::new(vec![tune_kind("sting", "pulse", json!(true))])
        .status_rows(vec![r_row])
        .unchecked();
    let mut r = rig(&s, 1);
    put_with(&mut r, FIRST, 1000);
    r.idle(60);
    assert_eq!(r.dealt, 300, "a regular enemy");
    let mut r = rig(&s, 1);
    make_elite(&mut r, 0);
    put_with(&mut r, FIRST, 1000);
    r.idle(60);
    assert_eq!(r.dealt, 0, "an elite is not in the pulse's targets");
}

// ---- H. The savepoint ----

#[test]
fn a_run_holding_rows_round_trips_through_a_savepoint_and_ticks_on_alike() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
    let mut r = rig(&styled(tuned_pulse()), 3);
    let mut guard = 0;
    while st(&mut r.e).boss.is_none() {
        r.tick(Input::default());
        guard += 1;
        assert!(guard < 40_000, "a boss arrives");
    }
    let me = id_of(&mut r, 0);
    for i in 0..3 {
        apply(&mut r, Who::Enemy(i), MARK, 1, me, 500);
    }
    apply(&mut r, Who::Enemy(0), INFECTION, 2, me, 1000);
    apply(&mut r, Who::Boss, MARK, 1, me, 500);
    apply(&mut r, Who::Boss, INFECTION, 1, me, 1000);
    r.idle(7);
    let mut b = restored_rig(&r, &styled(tuned_pulse()));
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    assert_eq!(rows_of(&mut b, Who::Boss), vec![MARK, INFECTION]);
    for tick in 0..120 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

// ---- Tests added after review ----

/// A combo hit by player 0 of `damage` on `who` (a normal step: the combo state is at its root),
/// with the events it reported.
fn combo_hit(r: &mut Rig, who: Who, damage: u32) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let b = crate::sim::Shot {
            at: s.at(who),
            owner: s.players.id(slot(0)),
            friendly: true,
            damage,
            damage_type: None,
            breaks_charge: false,
            smash: None,
            combo: true,
            rune: None,
            chain: false,
            dot: false,
        };
        let mut ev = Vec::new();
        crate::sim::damage(w, s, slot(0), b, who, &mut ev);
        ev
    })
}

fn applied_in(ev: &[DomainEvent]) -> usize {
    ev.iter()
        .filter(|e| matches!(e, DomainEvent::StatusApplied { .. }))
        .count()
}

fn normal_mark() -> Vec<Value> {
    vec![apply_kind("mark", "normal_hit", None, 1)]
}

#[test]
fn a_hit_on_a_shrine_applies_nothing() {
    let mut r = rig(&styled(normal_mark()), 1);
    st(&mut r.e).enemies[0].shrine = Some(Box::new(crate::sim::state::ShrineState {
        fight: None,
        guardians: vec![],
    }));
    r.walk("A", 30);
    assert!(applied_events(&r).is_empty());
    assert!(content_of(&mut r, Who::Enemy(0)).is_empty());
    let me = id_of(&mut r, 0);
    assert_eq!(
        apply(&mut r, Who::Enemy(0), MARK, 1, me, 1).0,
        Applied::NotThere
    );
}

#[test]
fn a_hit_that_breaks_a_part_still_puts_the_row_on_the_boss() {
    let mut r = boss_rig(&styled(normal_mark()), 40, 1, 0, 0);
    st(&mut r.e).boss.as_mut().expect("a boss").parts[0].hp = 1;
    let ev = combo_hit(&mut r, Who::BossPart(0), 5_000);
    assert!(
        ev.iter()
            .any(|e| matches!(e, DomainEvent::PartBroken { .. })),
        "the part broke: {ev:?}"
    );
    assert_eq!(rows_of(&mut r, Who::Boss), vec![MARK]);
    assert!(content_of(&mut r, Who::BossPart(0)).is_empty());
}

#[test]
fn a_hit_that_takes_the_boss_to_zero_applies_nothing() {
    let mut r = boss_rig(&styled(normal_mark()), 40, 0, 0, 0);
    st(&mut r.e).boss.as_mut().expect("a boss").hp = 1;
    let ev = combo_hit(&mut r, Who::Boss, 5_000);
    assert_eq!(st(&mut r.e).boss.as_ref().expect("a boss").hp, 0);
    assert_eq!(applied_in(&ev), 0, "{ev:?}");
    assert!(content_of(&mut r, Who::Boss).is_empty());
}

fn slam_gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } })
}

#[test]
fn the_full_gauge_attack_applies_the_base_smashs_row() {
    let s = setup(vec![slam_gauge()])
        .smash_effect(base_smash("lull"))
        .unchecked();
    let mut r = rig(&s, 1);
    r.walk("A", 30);
    assert!(
        content_of(&mut r, Who::Enemy(0)).is_empty(),
        "a normal step"
    );
    r.reset_combo();
    r.walk("B", 30);
    let c = content_of(&mut r, Who::Enemy(0));
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].row, LULL);
    let slam = hit_damages(&r).last().copied().expect("a hit");
    assert!(
        slam >= 9000,
        "the full-gauge attack's hit, not a plain step's: {slam}"
    );
    assert_eq!(c[0].power, slam, "the full-gauge attack's own damage");
}

#[test]
fn a_party_keeps_each_players_power_and_tune_apart() {
    let tuned = vec![
        apply_kind("mark", "normal_hit", None, 1),
        tune_kind("mark", "stack_cap", json!(5)),
    ];
    let mut s = styled(tuned);
    s.second = Some(vec![apply_kind("mark", "normal_hit", None, 1)]);
    let mut r = rig_party(&s, 2, 2);
    with(&mut r, |_, st| {
        st.players
            .career_mut(slot(1))
            .expertise
            .as_mut()
            .expect("a gauge")
            .style = Some(1);
    });
    r.tick_who(&[0, 1], Input::default());
    r.tick_who(&[0, 1], press(false));
    r.idle(30);
    let (p0, p1) = (id_of(&mut r, 0), id_of(&mut r, 1));
    let foe = st(&mut r.e).enemies[0].id;
    let hit_of = |r: &Rig, who: EntityId| -> Vec<u32> {
        r.log
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    source,
                    target,
                    damage,
                    ..
                } if *source == who && *target == foe => Some(*damage),
                _ => None,
            })
            .collect()
    };
    let c = content_of(&mut r, Who::Enemy(0));
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].source, p1, "the last in index order");
    assert_eq!(hit_of(&r, p1).len(), 1);
    assert_eq!(c[0].power, hit_of(&r, p1)[0], "player 1's own hit");
    // The tune is player 0's alone: five applications by each, on foes of their own.
    for _ in 0..5 {
        apply(&mut r, Who::Enemy(0), R1, 1, p1, 1);
        apply(&mut r, Who::Enemy(1), R1, 1, p0, 1);
    }
    let on = |r: &mut Rig, i: usize| {
        content_of(r, Who::Enemy(i))
            .iter()
            .map(|c| (c.row, c.stacks))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        on(&mut r, 0).iter().find(|c| c.0 == R1).map(|c| c.1),
        Some(1),
        "r1 caps at 1"
    );
    for _ in 0..5 {
        apply(&mut r, Who::Enemy(1), MARK, 1, p0, 1);
    }
    assert_eq!(
        on(&mut r, 1).iter().find(|c| c.0 == MARK).map(|c| c.1),
        Some(5),
        "player 0's cap"
    );
    for _ in 0..5 {
        apply(&mut r, Who::Enemy(0), MARK, 1, p1, 1);
    }
    assert_eq!(
        on(&mut r, 0).iter().find(|c| c.0 == MARK).map(|c| c.1),
        Some(3),
        "player 1 holds the row's own cap of 3, not player 0's 5"
    );
}

#[test]
fn a_counter_that_is_also_a_smash_meets_both_classes() {
    let kinds = vec![
        apply_kind("mark", "smash_hit", None, 1),
        apply_kind("lull", "counter", None, 1),
        apply_kind("infection", "normal_hit", None, 1),
    ];
    let mut r = rig(&styled(kinds.clone()), 1);
    r.tick(Input::default());
    r.tick(press(true));
    st(&mut r.e).players[slot(0)].combat.counter_bonus_step = 1;
    r.idle(30);
    let mut rows = rows_of(&mut r, Who::Enemy(0));
    rows.sort_unstable();
    assert_eq!(
        rows,
        vec![MARK, LULL],
        "smash_hit and counter, never normal_hit"
    );
    // A counter on a normal step meets the counter entry only.
    let mut r = rig(&styled(kinds), 1);
    r.tick(Input::default());
    r.tick(press(false));
    st(&mut r.e).players[slot(0)].combat.counter_bonus_step = 1;
    r.idle(30);
    assert_eq!(rows_of(&mut r, Who::Enemy(0)), vec![LULL]);
}

#[test]
fn a_boss_part_takes_the_bosss_rows_for_vulnerable_pct() {
    let mut r = boss_rig(&styled(tuned_vulnerable()), 40, 1, 0, 0);
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Boss, INFECTION, 1, me, 1);
    assert_eq!(dealt_on(&mut r, Who::BossPart(0)), 1200, "the part");
    assert_eq!(dealt_on(&mut r, Who::Boss), 1200, "the body");
}

#[test]
fn a_pulse_hurts_an_elite_that_its_targets_list() {
    let mut r = rig(&styled(tuned_pulse()), 1);
    make_elite(&mut r, 0);
    put_with(&mut r, INFECTION, 1000);
    r.idle(60);
    assert_eq!(r.dealt, 300);
}

#[test]
fn a_boss_takes_exactly_the_pulse() {
    let mut r = boss_rig(&styled(tuned_pulse()), 40, 0, 0, 0);
    let me = id_of(&mut r, 0);
    apply(&mut r, Who::Boss, INFECTION, 1, me, 1000);
    let boss = st(&mut r.e).boss.as_ref().expect("a boss").id;
    let first = r.log.len();
    r.idle(60);
    let hits: Vec<u32> = r.log[first..]
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit { target, damage, .. } if *target == boss => Some(*damage),
            _ => None,
        })
        .collect();
    assert_eq!(hits, vec![300]);
}
