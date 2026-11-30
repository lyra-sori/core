//! The lull: a content row whose `control` is `sleep` (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and
//! 5). A regular enemy that takes one does nothing while it sleeps, it is a hard control under the
//! hard-control list, and with `breaks_on_hit` a friendly hit that deals damage wakes it; an elite,
//! a boss part and the boss take `stagger_values.sleep` into the stagger gauge instead. The tests
//! are a child of `down_tests` and play on its rig; every number is a test value, not content.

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

/// The bundled rules' `stagger_values` without the lull's `sleep` value.
fn stagger_without_sleep() -> Value {
    let mut v: Value = serde_json::from_slice::<Value>(super::super::before::pack_bytes()).unwrap()
        ["rules"]["stagger_values"]
        .clone();
    v.as_object_mut().unwrap().remove("sleep");
    v
}

/// The test table with a base smash that applies the lull: a world that can put a sleeper on a
/// foe, so a friendly hit's wake scan runs (`World::can_sleep`).
fn can_apply() -> Setup {
    setup(vec![]).smash_effect(base_smash("lull"))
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

fn wake(r: &mut Rig, i: usize) {
    with(r, |w, s| crate::sim::stun::wake(w, s, i));
}

fn asleep_of(r: &mut Rig, i: usize) -> bool {
    with(r, |w, s| crate::sim::stun::asleep(w, &s.enemies[i]))
}

fn lull(r: &mut Rig) -> (Applied, Vec<DomainEvent>) {
    let me = id_of(r, 0);
    put(r, Who::Enemy(0), LULL, me, 1000)
}

fn ticks_of(r: &mut Rig) -> Vec<u32> {
    slots_of(r, Who::Enemy(0))
        .iter()
        .map(|c| c.ticks_left)
        .collect()
}

// ---- A. The apply on a regular enemy ----

#[test]
fn a_lull_writes_its_slot_counts_one_hard_control_and_reports_once() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    let (got, ev) = lull(&mut r);
    assert_eq!(got, Applied::Put);
    assert_eq!(
        slots_of(&mut r, Who::Enemy(0)),
        vec![ContentStatus {
            row: LULL,
            stacks: 1,
            variant: 0,
            source: me,
            ticks_left: 180,
            total: 180,
            value_pct: 0,
            next_pulse: 0,
            power: 1000,
        }]
    );
    assert_eq!(counts_of(&mut r, 0), (1, 180, 0));
    let target = st(&mut r.e).enemies[0].id;
    assert_eq!(
        ev,
        vec![DomainEvent::StatusApplied {
            target,
            status: "lull".into(),
            stacks: 1,
            duration_ticks: 180,
            source: Some(me),
        }]
    );
    assert!(
        st(&mut r.e).enemies[0].statuses.iter().next().is_none(),
        "no vulnerable, no stun"
    );
    assert!(asleep_of(&mut r, 0));
}

#[test]
fn the_hard_control_list_shortens_each_lull_and_refuses_the_fourth() {
    let mut r = rig(&setup(vec![]), 1);
    for (n, ticks) in [(1u8, 180u32), (2, 90), (3, 45)] {
        assert_eq!(lull(&mut r).0, Applied::Put, "lull {n}");
        assert_eq!(ticks_of(&mut r), vec![ticks], "lull {n}");
        assert_eq!(counts_of(&mut r, 0).0, n);
        wake(&mut r, 0);
        assert!(slots_of(&mut r, Who::Enemy(0)).is_empty(), "woken {n}");
    }
    let (got, ev) = lull(&mut r);
    assert_eq!(got, Applied::Refused);
    assert!(ev.is_empty());
    assert!(slots_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!(counts_of(&mut r, 0), (0, 0, 120));
}

#[test]
fn the_count_resets_after_the_window_and_the_next_lull_is_whole_again() {
    let mut r = rig(&setup(vec![]), 1);
    lull(&mut r);
    wake(&mut r, 0);
    lull(&mut r);
    wake(&mut r, 0);
    assert_eq!(counts_of(&mut r, 0).0, 2);
    r.idle(181);
    assert_eq!(counts_of(&mut r, 0).0, 0, "the window ran out");
    assert_eq!(lull(&mut r).0, Applied::Put);
    assert_eq!(ticks_of(&mut r), vec![180]);
}

fn tuned() -> Setup {
    setup(vec![
        json!({ "type": "status_tune", "row": "lull", "ticks_pct": 150 }),
    ])
    .unchecked()
}

#[test]
fn a_tuned_length_scales_the_lull_and_the_list_scales_it_again() {
    let mut r = rig(&tuned(), 1);
    lull(&mut r);
    let c = slots_of(&mut r, Who::Enemy(0));
    assert_eq!((c[0].ticks_left, c[0].total), (270, 270));
    wake(&mut r, 0);
    lull(&mut r);
    assert_eq!(ticks_of(&mut r), vec![135]);
}

/// The slot list, the counts and the events of enemy 0 before and after `f` (nothing moves).
fn nothing_moves(r: &mut Rig, f: impl FnOnce(&mut Rig)) {
    let before = (slots_of(r, Who::Enemy(0)), counts_of(r, 0));
    f(r);
    assert_eq!((slots_of(r, Who::Enemy(0)), counts_of(r, 0)), before);
}

#[test]
fn a_stunned_enemy_refuses_a_lull() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    with(&mut r, |w, s| {
        crate::sim::stun::apply(w, s, Who::Enemy(0), me, 120, &mut Vec::new())
    });
    assert_eq!(counts_of(&mut r, 0).0, 1);
    nothing_moves(&mut r, |r| {
        let (got, ev) = lull(r);
        assert_eq!(got, Applied::Refused);
        assert!(ev.is_empty());
    });
}

#[test]
fn a_downed_or_immune_enemy_refuses_a_lull() {
    let mut r = rig(&setup(vec![]), 1);
    st(&mut r.e).enemies[0].control.knocked_down = 60;
    nothing_moves(&mut r, |r| assert_eq!(lull(r).0, Applied::Refused));
    let mut r = rig(&setup(vec![]), 1);
    st(&mut r.e).enemies[0].stun_immune = 50;
    nothing_moves(&mut r, |r| assert_eq!(lull(r).0, Applied::Refused));
}

#[test]
fn a_sleeper_refuses_a_second_row_and_keeps_its_ticks() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    assert_eq!(put(&mut r, Who::Enemy(0), DEEP, me, 1).0, Applied::Put);
    st(&mut r.e).enemies[0].statuses.content[0].ticks_left = 100;
    for row in [DEEP, LULL] {
        nothing_moves(&mut r, |r| {
            let (got, ev) = put(r, Who::Enemy(0), row, me, 1);
            assert_eq!(got, Applied::Refused);
            assert!(ev.is_empty());
        });
    }
    assert_eq!(ticks_of(&mut r), vec![100]);
}

#[test]
fn a_stun_or_a_knockdown_does_not_land_on_a_sleeper_and_counts_nothing() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    lull(&mut r);
    with(&mut r, |w, s| {
        crate::sim::stun::apply(w, s, Who::Enemy(0), me, 120, &mut Vec::new());
        crate::sim::stun::knock_down(w, s, slot(0), 0, &mut Vec::new());
    });
    let e = &st(&mut r.e).enemies[0];
    assert!(e.statuses.iter().next().is_none(), "no stun status");
    assert_eq!(e.control.knocked_down, 0);
    assert_eq!(e.control.hard_controls, 1);
}

#[test]
fn six_places_then_a_drop_and_the_drop_counts_no_hard_control() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    for row in [MARK, R1, R1 + 1, R1 + 2, R1 + 3, R1 + 4] {
        assert_eq!(put(&mut r, Who::Enemy(0), row, me, 1).0, Applied::Put);
    }
    nothing_moves(&mut r, |r| {
        let (got, ev) = lull(r);
        assert_eq!(got, Applied::Dropped);
        assert!(ev.is_empty());
    });
    assert_eq!(counts_of(&mut r, 0).0, 0);
}

#[test]
fn a_seventh_row_on_a_sleeper_is_refused_not_dropped() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    lull(&mut r);
    for row in [MARK, R1, R1 + 1, R1 + 2, R1 + 3] {
        assert_eq!(put(&mut r, Who::Enemy(0), row, me, 1).0, Applied::Put);
    }
    assert_eq!(slots_of(&mut r, Who::Enemy(0)).len(), 6);
    assert_eq!(lull(&mut r).0, Applied::Refused);
}

#[test]
fn nobody_else_takes_a_lull() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    st(&mut r.e).enemies[0].hp = 0;
    assert_eq!(lull(&mut r).0, Applied::NotThere, "dead");
    let mut r = rig(&setup(vec![]), 1);
    make_hidden_foe(&mut r);
    assert_eq!(lull(&mut r).0, Applied::NotThere, "hidden");
    assert_eq!(
        put(&mut r, Who::Player(slot(0)), LULL, me, 1).0,
        Applied::NotThere
    );
    assert_eq!(counts_of(&mut r, 0).0, 0);
}

#[test]
fn a_companion_and_a_shrine_take_no_lull() {
    let mut r = rig(&setup(vec![]), 2);
    let me = id_of(&mut r, 0);
    let s = st(&mut r.e);
    let mut c = s.enemies[0].clone();
    c.id = EntityId(s.next_id);
    s.next_id += 1;
    s.companions.push(c);
    assert_eq!(
        put(&mut r, Who::Companion(0), LULL, me, 1).0,
        Applied::NotThere,
        "a companion"
    );
    st(&mut r.e).enemies[1].shrine = Some(Box::new(crate::sim::state::ShrineState {
        fight: None,
        guardians: vec![],
    }));
    let (got, ev) = put(&mut r, Who::Enemy(1), LULL, me, 1);
    assert_eq!((got, ev.len()), (Applied::NotThere, 0), "a shrine");
    assert!(slots_of(&mut r, Who::Enemy(1)).is_empty());
    assert_eq!(counts_of(&mut r, 1), (0, 0, 0), "nothing counted");
}

fn make_hidden_foe(r: &mut Rig) {
    make_elite(r, 0);
    st(&mut r.e).enemies[0]
        .elite
        .as_mut()
        .expect("an elite")
        .disguised = true;
}

#[test]
fn a_landing_lull_cancels_the_run_and_ends_the_flinch_a_refused_one_does_not() {
    let mut r = rig(&setup(vec![]), 1);
    r.walk("B", 1);
    let foe = st(&mut r.e).enemies[0].id;
    let mut run = st(&mut r.e).runs[0].clone();
    run.owner = foe;
    run.friendly = false;
    st(&mut r.e).runs.push(run);
    st(&mut r.e).enemies[0].control.flinch = 12;
    assert_eq!(runs_of(&mut r, foe), 1);
    st(&mut r.e).enemies[0].stun_immune = 50;
    assert_eq!(lull(&mut r).0, Applied::Refused);
    assert_eq!(runs_of(&mut r, foe), 1, "kept");
    assert_eq!(st(&mut r.e).enemies[0].control.flinch, 12);
    st(&mut r.e).enemies[0].stun_immune = 0;
    let (got, ev) = lull(&mut r);
    assert_eq!(got, Applied::Put);
    assert_eq!(runs_of(&mut r, foe), 0, "cancelled");
    assert_eq!(st(&mut r.e).enemies[0].control.flinch, 0);
    assert!(ev.contains(&DomainEvent::FlinchEnded { target: foe }));
}

#[test]
fn a_party_of_two_shares_the_enemys_count() {
    let mut r = rig_party(&setup(vec![]), 1, 2);
    let (a, b) = (id_of(&mut r, 0), id_of(&mut r, 1));
    assert_eq!(put(&mut r, Who::Enemy(0), LULL, a, 1000).0, Applied::Put);
    wake(&mut r, 0);
    assert_eq!(put(&mut r, Who::Enemy(0), LULL, b, 1000).0, Applied::Put);
    let c = slots_of(&mut r, Who::Enemy(0));
    assert_eq!((c[0].source, c[0].ticks_left), (b, 90));
    assert_eq!(counts_of(&mut r, 0).0, 2);
}

// ---- B. A sleeper does nothing ----

#[test]
fn a_sleeping_enemy_does_not_flinch_a_standing_one_does() {
    let poised = |r: &mut Rig| {
        with(r, |w, s| {
            let me = s.players.id(slot(0));
            crate::sim::stun::flinch(w, s, 0, 1_000_000, me, &mut Vec::new());
            s.enemies[0].control.flinch
        })
    };
    let mut r = rig(&setup(vec![]), 1);
    set_poise_and_flinch(&mut r);
    assert!(poised(&mut r) > 0, "a standing enemy flinches");
    let mut r = rig(&setup(vec![]), 1);
    set_poise_and_flinch(&mut r);
    lull(&mut r);
    assert_eq!(poised(&mut r), 0, "a sleeper does not");
}

fn set_poise_and_flinch(r: &mut Rig) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let def = state.enemies[0].def;
    let w = std::sync::Arc::make_mut(world);
    w.tuning.flinch_ticks = 20;
    w.defs.agent_mut(def).poise = Some(1);
}

// ---- C. Waking ----

fn smash_lull() -> Setup {
    setup(vec![]).smash_effect(base_smash("lull")).unchecked()
}

fn dot_hit(r: &mut Rig, damage: u32, dot: bool) {
    with(r, |w, s| {
        let b = crate::sim::Shot {
            at: s.at(Who::Enemy(0)),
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
        crate::sim::damage(w, s, slot(0), b, Who::Enemy(0), &mut Vec::new());
    });
}

#[test]
fn a_smash_lulls_after_its_own_hit_a_normal_hit_wakes_it_and_the_count_stays() {
    let mut r = rig(&smash_lull(), 1);
    r.walk("B", 5);
    assert_eq!(
        ticks_of(&mut r).len(),
        1,
        "a smash never wakes what it lulls"
    );
    assert_eq!(slots_of(&mut r, Who::Enemy(0))[0].total, 180);
    r.reset_combo();
    r.walk("A", 5);
    assert!(
        slots_of(&mut r, Who::Enemy(0)).is_empty(),
        "the normal hit woke it"
    );
    let (n, reset, immune) = counts_of(&mut r, 0);
    assert_eq!((n, immune), (1, 0));
    assert!(reset > 0, "the window keeps counting");
    r.reset_combo();
    r.walk("B", 5);
    assert_eq!(
        slots_of(&mut r, Who::Enemy(0))[0].total,
        90,
        "a second smash lulls for 90"
    );
}

#[test]
fn a_row_without_breaks_on_hit_survives_a_normal_hit() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    put(&mut r, Who::Enemy(0), DEEP, me, 1);
    dot_hit(&mut r, 1000, false);
    assert_eq!(slots_of(&mut r, Who::Enemy(0)).len(), 1);
}

#[test]
fn a_friendly_hit_wakes_but_a_dot_tick_or_zero_damage_does_not() {
    let mut r = rig(&can_apply(), 1);
    lull(&mut r);
    dot_hit(&mut r, 1000, true);
    assert_eq!(slots_of(&mut r, Who::Enemy(0)).len(), 1, "a dot");
    for _ in 0..60 {
        dot_hit(&mut r, 5, true);
    }
    assert_eq!(slots_of(&mut r, Who::Enemy(0)).len(), 1, "60 dot ticks");
    with(&mut r, |w, s| {
        let how = crate::sim::damage::Landing {
            dot: false,
            id: s.enemies[0].id,
            source: s.players.id(slot(0)),
            damage_type: None,
            match_up: crate::attack::MatchUp::None,
            rune: None,
            crit: false,
            echo: true,
            repeat: false,
            buffed_by: None,
        };
        crate::sim::damage::land(w, s, slot(0), Who::Enemy(0), 0, how, &mut Vec::new());
    });
    assert_eq!(slots_of(&mut r, Who::Enemy(0)).len(), 1, "zero damage");
    with(&mut r, |w, s| {
        let how = crate::sim::damage::Landing {
            dot: false,
            id: s.enemies[0].id,
            source: s.players.id(slot(0)),
            damage_type: None,
            match_up: crate::attack::MatchUp::None,
            rune: None,
            crit: false,
            echo: true,
            repeat: false,
            buffed_by: None,
        };
        crate::sim::damage::land(w, s, slot(0), Who::Enemy(0), 1000, how, &mut Vec::new());
    });
    assert!(slots_of(&mut r, Who::Enemy(0)).is_empty(), "an echo wakes");
}

#[test]
fn a_killing_hit_wakes_no_neighbour() {
    let mut r = rig(&setup(vec![]), 2);
    let me = id_of(&mut r, 0);
    put(&mut r, Who::Enemy(1), LULL, me, 1);
    st(&mut r.e).enemies[0].hp = 1;
    dot_hit(&mut r, 1000, false);
    assert_eq!(st(&mut r.e).enemies[0].hp, 0);
    assert_eq!(slots_of(&mut r, Who::Enemy(1)).len(), 1);
}

#[test]
fn a_repeat_and_a_lingering_area_wake_a_sleeper() {
    use crate::sim::{linger_tests, repeat_tests};
    let mut r = rig(&can_apply(), 1);
    lull(&mut r);
    with(&mut r, |w, s| {
        let tick = s.tick;
        let at = repeat_tests::list(s, &[0]);
        s.repeats.push(repeat_tests::entry(w, 0, tick, 100, at));
        crate::sim::combat::deal_repeats(w, s, &mut Vec::new());
    });
    assert!(slots_of(&mut r, Who::Enemy(0)).is_empty(), "a repeat");
    lull_again_after_window(&mut r);
    with(&mut r, |w, s| {
        s.enemies[0].at = linger_tests::HERE;
        s.lingers.push(linger_tests::linger(
            0,
            linger_tests::place(linger_tests::HERE),
            10,
            1,
            1000,
            100,
        ));
        linger_tests::pulse(w, s);
    });
    assert!(
        slots_of(&mut r, Who::Enemy(0)).is_empty(),
        "a lingering area"
    );
}

fn lull_again_after_window(r: &mut Rig) {
    r.idle(181);
    assert_eq!(lull(r).0, Applied::Put);
}

// ---- D. Elite, part and boss ----

fn make_elite_foe_gauge(r: &mut Rig) -> (u32, u16) {
    elite_gauge(r, 0)
}

fn bundled_refill(r: &mut Rig) {
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let w = std::sync::Arc::make_mut(world);
    w.tuning.stagger_refill_pcts[..3].copy_from_slice(&[100, 75, 50]);
    w.tuning.stagger_refill_len = 3;
}

fn lull_on(r: &mut Rig, who: Who) -> (Applied, Vec<DomainEvent>) {
    let me = id_of(r, 0);
    put(r, who, LULL, me, 1000)
}

#[test]
fn a_lull_on_an_elite_fills_its_gauge_and_the_fourth_staggers_it() {
    let mut r = elite_rig(&sleepy(vec![]), 1, 100);
    bundled_refill(&mut r);
    for want in [30, 60, 90] {
        let (got, ev) = lull_on(&mut r, Who::Enemy(0));
        assert_eq!(got, Applied::Resisted);
        assert!(
            !ev.iter()
                .any(|e| matches!(e, DomainEvent::StatusApplied { .. }))
        );
        assert_eq!(make_elite_foe_gauge(&mut r), (want, 0));
    }
    assert!(slots_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!(counts_of(&mut r, 0).0, 0);
    lull_on(&mut r, Who::Enemy(0));
    let el = st(&mut r.e).enemies[0]
        .elite
        .as_ref()
        .expect("an elite")
        .stagger;
    assert!(el.staggered > 0);
    assert_eq!((el.gauge, el.breaks), (0, 1));
    st(&mut r.e).enemies[0]
        .elite
        .as_mut()
        .expect("an elite")
        .stagger
        .staggered = 0;
    lull_on(&mut r, Who::Enemy(0));
    assert_eq!(
        make_elite_foe_gauge(&mut r).0,
        22,
        "30 * 75 / 100 on the second bar"
    );
}

#[test]
fn a_lull_on_the_boss_or_a_part_fills_the_boss_gauge_only() {
    let mut r = boss_rig(&sleepy(vec![]), REACH, 1, 0, 0);
    bundled_refill(&mut r);
    assert_eq!(lull_on(&mut r, Who::Boss).0, Applied::Resisted);
    assert_eq!(boss_gauge(&mut r), 30);
    assert_eq!(lull_on(&mut r, Who::BossPart(0)).0, Applied::Resisted);
    assert_eq!(boss_gauge(&mut r), 60);
    assert!(slots_of(&mut r, Who::Boss).is_empty());
    assert!(slots_of(&mut r, Who::BossPart(0)).is_empty());
}

#[test]
fn nothing_is_added_where_the_gauge_does_not_take_it() {
    // The elite's gauge is off (`has_stagger` false) although the rules name the value.
    let mut r = elite_rig(&sleepy(vec![]), 1, 100);
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).has_stagger = false;
    assert_eq!(lull_on(&mut r, Who::Enemy(0)).0, Applied::Resisted);
    assert_eq!(make_elite_foe_gauge(&mut r), (0, 0), "no gauge");
    // The rules name no sleep value.
    let mut r = elite_rig(
        &setup(vec![]).rule("stagger_values", stagger_without_sleep()),
        1,
        100,
    );
    lull_on(&mut r, Who::Enemy(0));
    assert_eq!(make_elite_foe_gauge(&mut r).0, 0, "no value");
    // An elite already staggered.
    let mut r = elite_rig(&sleepy(vec![]), 1, 100);
    st(&mut r.e).enemies[0]
        .elite
        .as_mut()
        .expect("an elite")
        .stagger
        .staggered = 50;
    lull_on(&mut r, Who::Enemy(0));
    assert_eq!(make_elite_foe_gauge(&mut r).0, 0, "staggered");
    // A boss that is invulnerable, and one at 0.
    let mut r = boss_rig(&sleepy(vec![]), REACH, 0, 0, 0);
    st(&mut r.e).boss.as_mut().expect("a boss").invulnerable = 60;
    lull_on(&mut r, Who::Boss);
    assert_eq!(boss_gauge(&mut r), 0, "invulnerable");
    st(&mut r.e).boss.as_mut().expect("a boss").invulnerable = 0;
    st(&mut r.e).boss.as_mut().expect("a boss").hp = 0;
    lull_on(&mut r, Who::Boss);
    assert_eq!(boss_gauge(&mut r), 0, "dead boss");
    // A dead elite, a downed applier and a source that is no player.
    let mut r = elite_rig(&sleepy(vec![]), 1, 100);
    st(&mut r.e).enemies[0].hp = 0;
    lull_on(&mut r, Who::Enemy(0));
    assert_eq!(make_elite_foe_gauge(&mut r).0, 0, "dead elite");
    let mut r = elite_rig(&sleepy(vec![]), 1, 100);
    st(&mut r.e).players[slot(0)].hp = 0;
    lull_on(&mut r, Who::Enemy(0));
    assert_eq!(make_elite_foe_gauge(&mut r).0, 0, "downed applier");
    let mut r = elite_rig(&sleepy(vec![]), 1, 100);
    let foe = st(&mut r.e).enemies[0].id;
    put(&mut r, Who::Enemy(0), LULL, foe, 1000);
    assert_eq!(make_elite_foe_gauge(&mut r).0, 0, "no player");
}

#[test]
fn the_smash_effect_and_a_status_apply_entry_both_route_to_the_gauge_or_the_sleep() {
    let entry = json!({ "type": "status_apply", "row": "lull", "on": "smash_hit", "stacks": 1 });
    let by_entry = sleepy(vec![entry]);
    let by_smash = sleepy(vec![]).smash_effect(base_smash("lull"));
    for s in [&by_smash, &by_entry] {
        let mut r = rig(s, 1);
        make_elite(&mut r, 0);
        arm_stagger(&mut r.e, 100);
        r.walk("B", 5);
        assert_eq!(make_elite_foe_gauge(&mut r).0, 30);
        let mut r = rig(s, 1);
        r.walk("B", 5);
        assert_eq!(
            slots_of(&mut r, Who::Enemy(0)).len(),
            1,
            "a regular enemy sleeps"
        );
    }
}

/// How far enemy 0 moved in one tick from where the rig stood it (200 px ahead of the player).
fn moved_in_a_tick(r: &mut Rig) -> i64 {
    r.at = vec![200];
    r.place();
    let from = st(&mut r.e).enemies[0].at;
    r.e.step(&[Input::default(); 3]);
    let to = st(&mut r.e).enemies[0].at;
    let (dx, dy) = (i64::from(to.x.0 - from.x.0), i64::from(to.y.0 - from.y.0));
    dx.abs() + dy.abs()
}

#[test]
fn a_sleeper_does_not_move_and_moves_again_when_the_sleep_ends() {
    let mut control = rig(&setup(vec![]), 1);
    assert!(
        moved_in_a_tick(&mut control) > 0,
        "the control enemy chases"
    );
    let mut r = rig(&setup(vec![]), 1);
    lull(&mut r);
    assert!(asleep_of(&mut r, 0));
    for tick in 0..60 {
        assert_eq!(moved_in_a_tick(&mut r), 0, "asleep at tick {tick}");
    }
    r.at = vec![200];
    r.idle(130);
    assert!(!asleep_of(&mut r, 0), "the slot aged out at tick 180");
    assert!(moved_in_a_tick(&mut r) > 0, "it moves again");
}

// ---- E. Dormancy and the savepoint ----

#[test]
fn without_a_sleep_row_the_path_is_dormant() {
    let mut r = rig(
        &Setup::new(vec![]).rule("stagger_values", stagger_without_sleep()),
        1,
    );
    let (table, status, tuned) = with(&mut r, |w, _| {
        (
            w.status_table.has_sleep(),
            w.has_status_table,
            w.tuning.stagger_sleep,
        )
    });
    assert_eq!(
        (table, status, tuned),
        (true, false, 0),
        "the bundled table holds the `sleep` row; the world with no value and no content gates it off"
    );
    let marks = Setup::new(vec![]).status_rows(vec![row("mark", 3, 300, &["regular"])]);
    let mut r = rig(&marks, 1);
    let (table, status) = with(&mut r, |w, _| {
        (w.status_table.has_sleep(), w.has_status_table)
    });
    assert_eq!(
        (table, status),
        (false, false),
        "a table with only a mark and nothing to apply it"
    );
    let mut r = rig(&setup(vec![]), 1);
    assert!(
        with(&mut r, |w, _| w.status_table.has_sleep()),
        "a lull row"
    );
}

/// The table of `table()` with `lull` stripped of its `control`: the same slot, no sleep.
fn control_setup() -> Setup {
    let mut rows = table();
    rows[1] = row("lull", 1, 180, &["regular"]);
    Setup::new(vec![])
        .status_rows(rows)
        .smash_effect(base_smash("lull"))
        .unchecked()
}

#[test]
fn a_scripted_fight_differs_only_by_the_sleep_path() {
    let mut control = rig(&control_setup(), 1);
    let mut sleeping = rig(&smash_lull(), 1);
    for tick in 0..60 {
        let input = if tick == 1 {
            press(true)
        } else {
            Input::default()
        };
        control.tick(input);
        sleeping.tick(input);
        if tick == 10 {
            assert_eq!(
                slots_of(&mut sleeping, Who::Enemy(0)).len(),
                1,
                "the sleep rig sleeps"
            );
            assert_eq!(
                counts_of(&mut sleeping, 0).0,
                1,
                "and counts one hard control"
            );
            assert_eq!(
                slots_of(&mut control, Who::Enemy(0)).len(),
                1,
                "the control rig holds the slot"
            );
            assert!(!asleep_of(&mut control, 0), "but no sleeper");
            assert_eq!(counts_of(&mut control, 0).0, 0, "and counts none");
        }
    }
    // The path ran: the control enemy is free to chase the player, the sleeper stands still.
    assert!(moved_in_a_tick(&mut control) > 0, "the control enemy moves");
    assert_eq!(moved_in_a_tick(&mut sleeping), 0, "the sleeper does not");
    assert_ne!(control.e.state_hash(), sleeping.e.state_hash());
}

#[test]
fn a_savepoint_holding_a_sleeper_and_a_count_round_trips() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 22);
    let setup = setup(vec![]);
    let mut a = rig(&setup, 2);
    let me = id_of(&mut a, 0);
    let (got, _) = put(&mut a, Who::Enemy(0), LULL, me, 1000);
    assert!(matches!(got, Applied::Put));
    st(&mut a.e).enemies[1].control.hard_controls = 2;
    st(&mut a.e).enemies[1].control.hard_control_reset = 100;
    let mut b = restored_rig(&a, &setup);
    assert!(asleep_of(&mut b, 0), "the sleeper is restored");
    assert_eq!(counts_of(&mut b, 1).0, 2, "and the count");
    assert_eq!(a.e.state_hash(), b.e.state_hash());
    let mut woke = None;
    for tick in 0..240 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
        assert_eq!(asleep_of(&mut a, 0), asleep_of(&mut b, 0), "tick {tick}");
        if woke.is_none() && !asleep_of(&mut a, 0) {
            woke = Some(tick);
        }
    }
    assert_eq!(
        woke,
        Some(179),
        "the sleeper wakes on the same tick in both"
    );
}

// ---- Gap closers: cooldowns, a real bleed ----

#[test]
fn a_sleepers_rule_cooldowns_still_count_down_to_zero() {
    let mut r = rig(&setup(vec![]), 1);
    st(&mut r.e).enemies[0]
        .rules
        .push(crate::sim::state::RuleState {
            cooldown_left: 100,
            charges_left: u32::MAX,
            fired: false,
        });
    lull(&mut r);
    r.idle(60);
    assert_eq!(st(&mut r.e).enemies[0].rules[0].cooldown_left, 40);
    r.idle(60);
    assert!(asleep_of(&mut r, 0), "still asleep at tick 120");
    assert_eq!(st(&mut r.e).enemies[0].rules[0].cooldown_left, 0);
    assert!(
        !st(&mut r.e).enemies[0].rules[0].fired,
        "and it fired nothing"
    );
}

#[test]
fn a_real_bleed_ticks_for_60_ticks_and_never_wakes_or_shortens_the_sleep() {
    let mut r = rig(&setup(vec![]), 1);
    let me = id_of(&mut r, 0);
    lull(&mut r);
    let before = st(&mut r.e).enemies[0].hp;
    with(&mut r, |_, s| {
        s.add_dot(
            Who::Enemy(0),
            crate::sim::state::StatusKind::Bleed,
            me,
            crate::sim::state::DotState {
                damage: 4,
                damage_type: None,
                atk_up_pct: 0,
                type_bonus_pct: 0,
                interval: 10,
                next_in: 10,
            },
            120,
            1,
            &mut Vec::new(),
        );
    });
    r.idle(60);
    let lost = before - st(&mut r.e).enemies[0].hp;
    assert!(lost > 0, "the path ran: the bleed hurt it ({lost})");
    assert_eq!(lost % 4, 0, "in whole ticks of 4");
    assert_eq!(
        ticks_of(&mut r),
        vec![120],
        "the sleep aged 60 ticks and held"
    );
    assert!(asleep_of(&mut r, 0));
}

#[test]
fn with_no_hard_control_list_a_lull_keeps_its_length_counts_nothing_and_starts_no_immunity() {
    let mut r = rig(&setup(vec![]), 1);
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).tuning.control_repeat_len = 0;
    for round in 0..5 {
        let (got, ev) = lull(&mut r);
        assert_eq!(got, Applied::Put, "lull {round}");
        assert_eq!(ev.len(), 1, "one event, lull {round}");
        assert_eq!(ticks_of(&mut r), vec![180], "whole again, lull {round}");
        assert_eq!(
            counts_of(&mut r, 0),
            (0, 0, 0),
            "nothing counted, lull {round}"
        );
        wake(&mut r, 0);
    }
    // Aged out on its own: no immunity starts at its end either.
    lull(&mut r);
    r.idle(181);
    assert!(!asleep_of(&mut r, 0));
    assert_eq!(counts_of(&mut r, 0), (0, 0, 0), "no immunity at the end");
}

#[test]
fn an_echo_wakes_a_sleeper_through_deal_echoes() {
    let mut r = rig(&can_apply(), 1);
    let me = id_of(&mut r, 0);
    lull(&mut r);
    let before = st(&mut r.e).enemies[0].hp;
    with(&mut r, |w, s| {
        s.echoes.push(crate::sim::state::Echo {
            source: me,
            target: s.enemies[0].id,
            damage: 1000,
            damage_type: None,
        });
        crate::sim::combat::deal_echoes(w, s, &mut Vec::new());
    });
    assert_eq!(
        before - st(&mut r.e).enemies[0].hp,
        1000,
        "the echo hit for 1000"
    );
    assert!(slots_of(&mut r, Who::Enemy(0)).is_empty(), "and woke it");
    assert_eq!(counts_of(&mut r, 0).0, 1, "the count stays");
}

/// A friendly hit of `damage` on `target`, a plain (non-dot) one.
fn hit_on(r: &mut Rig, target: Who, damage: u32) {
    with(r, |w, s| {
        let b = crate::sim::Shot {
            at: s.at(target),
            owner: s.players.id(slot(0)),
            friendly: true,
            damage,
            damage_type: None,
            breaks_charge: false,
            smash: None,
            combo: false,
            rune: None,
            chain: false,
            dot: false,
        };
        crate::sim::damage(w, s, slot(0), b, target, &mut Vec::new());
    });
}

#[test]
fn a_hit_on_an_elite_or_a_boss_part_after_a_lull_adds_no_slot_and_moves_no_gauge() {
    let mut r = elite_rig(&sleepy(vec![]), 1, 100);
    assert_eq!(lull_on(&mut r, Who::Enemy(0)).0, Applied::Resisted);
    assert_eq!(make_elite_foe_gauge(&mut r), (30, 0));
    hit_on(&mut r, Who::Enemy(0), 1000);
    assert!(
        slots_of(&mut r, Who::Enemy(0)).is_empty(),
        "an elite holds no slot"
    );
    assert_eq!(
        make_elite_foe_gauge(&mut r),
        (30, 0),
        "the gauge is as the lull left it"
    );
    let mut r = boss_rig(&sleepy(vec![]), REACH, 1, 0, 0);
    assert_eq!(lull_on(&mut r, Who::BossPart(0)).0, Applied::Resisted);
    assert_eq!(boss_gauge(&mut r), 30);
    hit_on(&mut r, Who::BossPart(0), 1000);
    assert!(
        slots_of(&mut r, Who::BossPart(0)).is_empty(),
        "the part holds none"
    );
    assert!(slots_of(&mut r, Who::Boss).is_empty(), "nor does the boss");
    assert_eq!(
        boss_gauge(&mut r),
        30,
        "the boss gauge is as the lull left it"
    );
}

#[test]
fn a_stun_on_a_sleeper_still_fills_the_resisted_share_before_it_is_refused() {
    let mut r = elite_rig(&setup(vec![]), 1, 100);
    let me = id_of(&mut r, 0);
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let w = std::sync::Arc::make_mut(world);
        w.tuning.stagger_values[0] = 40;
        state.stun.elite_pct = 50;
        let at = state.enemies[0].id;
        state.enemies[0].statuses.content.push(ContentStatus {
            row: LULL,
            stacks: 1,
            variant: 0,
            source: at,
            ticks_left: 180,
            total: 180,
            value_pct: 0,
            next_pulse: 0,
            power: 1,
        });
    }
    assert!(
        asleep_of(&mut r, 0),
        "the path ran: the elite holds a sleeping slot"
    );
    with(&mut r, |w, s| {
        crate::sim::stun::apply(w, s, Who::Enemy(0), me, 120, &mut Vec::new());
    });
    assert_eq!(
        make_elite_foe_gauge(&mut r),
        (20, 0),
        "40 * (100 - 50) / 100 filled"
    );
    let e = &st(&mut r.e).enemies[0];
    assert!(e.statuses.iter().next().is_none(), "but no stun landed");
    assert_eq!(e.control.hard_controls, 0, "and nothing counted");
}

#[test]
fn the_breaker_burst_of_an_elites_lull_takes_the_lulls_power() {
    let breaker = json!({ "type": "breaker", "effects": [
        { "type": "on_stagger_burst", "radius_px": 128, "effects": [
            { "type": "damage_pct", "pct": 50 } ] } ] });
    for (power, lost) in [(1000, 500), (400, 200)] {
        let mut r = elite_rig(&sleepy(vec![breaker.clone()]), 2, 100);
        st(&mut r.e).enemies[1].elite = None;
        r.at = vec![100, 130];
        r.place();
        places(&mut r, 1);
        st(&mut r.e).enemies[0]
            .elite
            .as_mut()
            .expect("an elite")
            .stagger
            .gauge = 90;
        let before = st(&mut r.e).enemies[1].hp;
        let me = id_of(&mut r, 0);
        let (got, _) = put(&mut r, Who::Enemy(0), LULL, me, power);
        assert_eq!(got, Applied::Resisted);
        assert_eq!(
            make_elite_foe_gauge(&mut r),
            (0, 120),
            "the lull filled the bar: staggered"
        );
        assert_eq!(
            before - st(&mut r.e).enemies[1].hp,
            lost,
            "the burst took 50% of the lull's power {power}"
        );
    }
}

#[test]
fn a_style_knockdown_in_the_same_hit_as_a_base_lull_loses_to_the_lull() {
    let kinds = vec![knock(json!(["smashes"]), None, None)];
    // The control: the same style and hit with no lull knocks the enemy down.
    let mut control = rig(&Setup::new(kinds.clone()).unchecked(), 1);
    places(&mut control, 1);
    control.walk("B", 5);
    assert!(
        st(&mut control.e).enemies[0].control.knocked_down > 0,
        "the control falls"
    );
    let mut r = rig(
        &setup(kinds).smash_effect(base_smash("lull")).unchecked(),
        1,
    );
    places(&mut r, 1);
    r.walk("B", 5);
    assert_eq!(slots_of(&mut r, Who::Enemy(0)).len(), 1, "the lull landed");
    assert_eq!(
        st(&mut r.e).enemies[0].control.knocked_down,
        0,
        "the fall did not"
    );
    assert_eq!(counts_of(&mut r, 0).0, 1, "and only the lull counted");
}

// ---- E. The gate on the wake ----

/// 200 ticks of presses on a rig with two foes: the state hash after every tick, the events and
/// the hit points dealt.
fn hits_script(r: &mut Rig) -> Vec<u64> {
    let mut hashes = Vec::new();
    for t in 0..200u32 {
        let input = match t % 30 {
            1 | 7 | 13 => press(false),
            19 => press(true),
            _ => Input::default(),
        };
        r.tick(input);
        hashes.push(r.e.state_hash());
    }
    hashes
}

#[test]
fn a_hit_in_a_world_that_cannot_sleep_a_foe_skips_the_wake_and_changes_nothing() {
    // The table holds a sleep row, nothing applies it: the compiled flag is off.
    let mut off = rig(&setup(vec![]), 2);
    assert!(!with(&mut off, |w, _| w.can_sleep));
    assert!(with(&mut off, |w, _| w.status_table.has_sleep()));
    // The same world with the flag forced on: every hit scans the foe's slots for a sleeper.
    let mut on = rig(&setup(vec![]), 2);
    let Run::V2 { world, .. } = on.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).can_sleep = true;
    let a = hits_script(&mut off);
    let b = hits_script(&mut on);
    assert_eq!(a, b, "the hash after every tick");
    assert_eq!(off.log, on.log, "every event, in order");
    assert_eq!(off.dealt, on.dealt);
    assert_eq!(off.dealt, 79_264, "the hit points the 200 ticks dealt");
    assert_eq!(off.log.len(), 88, "events");
}
