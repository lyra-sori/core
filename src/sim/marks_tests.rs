//! The mark row: a content row with a `detonate` hook (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and
//! 5). A style naming `mark_cap` marks the enemies its normal combo hits land on, a smash hit
//! consumes the stacks and bursts, and a marked enemy that dies passes them on. A child of
//! `down_tests`, on its rig; every number is a test value, not content.

use super::*;
use crate::sim::entity::{Applied, Applier, Who};
use crate::sim::state::ContentStatus;
use crate::sim::world::World;

/// First content row of the table (after the eight built-ins).
const FIRST: u8 = 8;
const MARK: u8 = FIRST;
const LULL: u8 = FIRST + 1;
const INFECTION: u8 = FIRST + 2;

fn row(id: &str, cap: u8, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": cap, "ticks": ticks })
}

/// The test table: `mark`, `lull`, `infection`, then `r1` to `r3`. `boss_pct` is the mark row's.
fn table_with(boss_pct: u32) -> Vec<Value> {
    let all = ["regular", "elite", "boss"];
    let mut mark = row("mark", 3, 300, &all);
    mark["detonate"] = json!({ "by": "smash_hit", "pct_per_stack": 20, "boss_pct": boss_pct });
    mark["on_death"] = json!({ "spread": { "count": 2, "radius": 48, "stacks": "carry" } });
    let mut lull = row("lull", 1, 180, &["regular"]);
    lull["control"] = json!({ "type": "sleep", "breaks_on_hit": true });
    let mut infection = row("infection", 1, 300, &all);
    infection["on_death"] = json!({
        "burst": { "radius": 48, "damage_pct": 30 },
        "spread": { "count": 2, "radius": 48, "stacks": 1 }
    });
    let mut rows = vec![mark, lull, infection];
    for i in 1..=5 {
        rows.push(row(&format!("r{i}"), 1, 100, &all));
    }
    rows
}

pub(super) fn table() -> Vec<Value> {
    table_with(100)
}

/// The style: `mark_cap` with every effect, and the spread.
pub(super) fn marks_style() -> Vec<Value> {
    vec![
        json!({ "type": "mark_cap", "cap": 5, "effects": [
            { "type": "doom", "delay_ticks": 60, "pct": 50 },
            { "type": "vs_status", "row": "lull", "pct": 50 },
            { "type": "kill_marks", "radius": 64, "stacks": 2 } ] }),
        json!({ "type": "mark_spread", "count": 2, "radius": 48 }),
    ]
}

pub(super) fn setup(own: Vec<Value>) -> Setup {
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

/// One direct application of `stacks` stacks, with the events it reported.
fn put(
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

/// A combo hit of `damage` by player `who` on `target`: a smash press (path 1, depth 1) or a
/// normal one (path 0, depth 1). The events it reported.
pub(super) fn hit(r: &mut Rig, who: u8, target: Who, smash: bool, damage: u32) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let me = slot(who);
        s.players[me].combo.path = u32::from(smash);
        s.players[me].combo.depth = 1;
        let b = crate::sim::Shot {
            at: s.at(target),
            owner: s.players.id(me),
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
        crate::sim::damage(w, s, me, b, target, &mut ev);
        ev
    })
}

/// The content slots of `who`.
fn marks_of(r: &mut Rig, who: Who) -> Vec<ContentStatus> {
    let s = st(&mut r.e);
    let store = match who {
        Who::Enemy(i) => &s.enemies[i].statuses,
        Who::Boss => &s.boss.as_ref().expect("a boss").statuses,
        Who::BossPart(i) => &s.boss.as_ref().expect("a boss").parts[i].statuses,
        Who::Player(_) | Who::Companion(_) => panic!("no content slots there"),
    };
    store.content.iter().copied().collect()
}

/// `n` ticks with no input.
fn idle(r: &mut Rig, n: u32) {
    for _ in 0..n {
        r.tick(Input::default());
    }
}

fn damages(ev: &[DomainEvent]) -> Vec<u32> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .collect()
}

#[test]
fn the_rig_lands_an_unmarked_shot_at_its_exact_damage() {
    let mut r = rig(&setup(vec![]), 1);
    assert_eq!((MARK, LULL, INFECTION), (8, 9, 10));
    assert_eq!(FIRST as usize, crate::limits::MAX_BUILTIN_SLOTS);
    let ev = hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(damages(&ev), vec![1000], "defence 0, a neutral match-up");
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
    // A direct put and an idle tick: the helpers the groups below use.
    let me = id_of(&mut r, 0);
    assert_eq!(
        put(&mut r, Who::Enemy(0), MARK, 1, me, 1000).0,
        Applied::Put
    );
    idle(&mut r, 1);
    assert_eq!(marks_of(&mut r, Who::Enemy(0)).len(), 1);
    assert_eq!(marks_style().len(), 2);
}

// ---- helpers for the groups ----

fn slot_of(row: u8, stacks: u8, source: EntityId, ticks_left: u32, power: u32) -> ContentStatus {
    ContentStatus {
        row,
        stacks,
        variant: 0,
        source,
        ticks_left,
        total: 300,
        value_pct: 0,
        next_pulse: 0,
        power,
    }
}

fn stacks_of(r: &mut Rig, who: Who) -> Vec<u8> {
    marks_of(r, who)
        .iter()
        .filter(|c| c.row == MARK)
        .map(|c| c.stacks)
        .collect()
}

fn set_hp(r: &mut Rig, i: usize, hp: u32) {
    let s = st(&mut r.e);
    s.enemies[i].hp = hp;
    s.enemies[i].max_hp = hp.max(1);
}

fn hp_of(r: &mut Rig, i: usize) -> u32 {
    st(&mut r.e).enemies[i].hp
}

/// Enemy `i` holds `stacks` marks put by player 0 with power 1,000.
pub(super) fn hold(r: &mut Rig, who: Who, stacks: u8) {
    let me = id_of(r, 0);
    assert_eq!(put(r, who, MARK, stacks, me, 1000).0, Applied::Put);
}

fn applied(ev: &[DomainEvent], status: &str) -> Vec<(u16, u32)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::StatusApplied {
                status: s,
                stacks,
                duration_ticks,
                ..
            } if s.as_str() == status => Some((*stacks, *duration_ticks)),
            _ => None,
        })
        .collect()
}

fn make_hidden(r: &mut Rig, i: usize) {
    make_elite(r, i);
    st(&mut r.e).enemies[i]
        .elite
        .as_mut()
        .expect("an elite")
        .disguised = true;
}

fn queued(r: &mut Rig) -> Vec<crate::sim::state::StatusBurst> {
    st(&mut r.e).status_bursts.to_vec()
}

// ---- A. Marking ----

#[test]
fn a_normal_hit_marks_to_the_grants_cap_and_reports_each_add() {
    let mut r = rig(&setup(marks_style()), 1);
    let me = id_of(&mut r, 0);
    let ev = hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(
        marks_of(&mut r, Who::Enemy(0)),
        vec![slot_of(MARK, 1, me, 300, 1000)]
    );
    assert_eq!(
        ev.iter()
            .filter(|e| matches!(e, DomainEvent::StatusApplied { .. }))
            .collect::<Vec<_>>(),
        vec![&DomainEvent::StatusApplied {
            target: st(&mut r.e).enemies[0].id,
            status: "mark".into(),
            stacks: 1,
            duration_ticks: 300,
            source: Some(me),
        }]
    );
    let mut seen = vec![1];
    for _ in 0..6 {
        hit(&mut r, 0, Who::Enemy(0), false, 1000);
        seen.push(stacks_of(&mut r, Who::Enemy(0))[0]);
    }
    assert_eq!(
        seen,
        vec![1, 2, 3, 4, 5, 5, 5],
        "the row's own cap is 3, the grant's 5"
    );
}

#[test]
fn the_timer_counts_down_and_each_add_restarts_it() {
    let mut r = rig(&setup(marks_style()), 1);
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    idle(&mut r, 100);
    assert_eq!(marks_of(&mut r, Who::Enemy(0))[0].ticks_left, 200);
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(marks_of(&mut r, Who::Enemy(0))[0].ticks_left, 300);
}

#[test]
fn without_a_grant_or_a_row_to_mark_nothing_is_marked() {
    let mut r = rig(&setup(vec![]), 1);
    let ev = hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
    assert!(applied(&ev, "mark").is_empty());
    // A table with no `detonate` row marks nothing and reports what the no-grant run does.
    let mut plain = table();
    plain[0].as_object_mut().expect("a row").remove("detonate");
    let a = {
        let mut r = rig(&Setup::new(marks_style()).status_rows(plain).unchecked(), 1);
        let ev = hit(&mut r, 0, Who::Enemy(0), false, 1000);
        assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
        ev
    };
    let b = hit(&mut rig(&setup(vec![]), 1), 0, Who::Enemy(0), false, 1000);
    assert_eq!(a, b);
}

#[test]
fn only_a_normal_friendly_combo_hit_marks() {
    let mut r = rig(&setup(marks_style()), 1);
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty(), "a smash");
    for (combo, friendly, dot) in [
        (false, true, false),
        (false, true, true),
        (true, false, false),
    ] {
        with(&mut r, |w, s| {
            let b = crate::sim::Shot {
                at: s.at(Who::Enemy(0)),
                owner: s.players.id(slot(0)),
                friendly,
                damage: 1000,
                damage_type: None,
                breaks_charge: false,
                smash: None,
                combo,
                rune: None,
                chain: !combo,
                dot,
            };
            s.players[slot(0)].combo.path = 0;
            s.players[slot(0)].combo.depth = 1;
            crate::sim::damage(w, s, slot(0), b, Who::Enemy(0), &mut Vec::new());
        });
        assert!(
            marks_of(&mut r, Who::Enemy(0)).is_empty(),
            "{combo} {friendly} {dot}"
        );
    }
    // A counter step and a dash-branch normal press mark like any normal step.
    with(&mut r, |_, s| {
        s.players[slot(0)].combat.counter_bonus_step = 1
    });
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    with(&mut r, |_, s| {
        s.players[slot(0)].combat.counter_bonus_step = 0;
        s.players[slot(0)].combo.dash = true;
    });
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(stacks_of(&mut r, Who::Enemy(0)), vec![2]);
}

#[test]
fn an_elite_the_boss_and_a_part_take_the_mark_a_hidden_foe_none() {
    let mut r = rig(&setup(marks_style()), 2);
    make_elite(&mut r, 0);
    make_hidden(&mut r, 1);
    for _ in 0..6 {
        hit(&mut r, 0, Who::Enemy(0), false, 1000);
    }
    assert_eq!(stacks_of(&mut r, Who::Enemy(0)), vec![5]);
    let ev = hit(&mut r, 0, Who::Enemy(1), false, 1000);
    assert!(marks_of(&mut r, Who::Enemy(1)).is_empty() && ev.is_empty());
    let me = id_of(&mut r, 0);
    let (got, ev) = put(&mut r, Who::Enemy(1), MARK, 1, me, 1);
    assert_eq!((got, ev.len()), (Applied::NotThere, 0));

    let mut b = boss_rig(&setup(marks_style()), 16, 1, 0, 0);
    b.place();
    hit(&mut b, 0, Who::Boss, false, 1000);
    hit(&mut b, 0, Who::BossPart(0), false, 1000);
    assert_eq!(
        stacks_of(&mut b, Who::Boss),
        vec![2],
        "a part's hit marks the boss"
    );
    assert!(marks_of(&mut b, Who::BossPart(0)).is_empty());
}

#[test]
fn the_cap_is_the_tune_then_the_grant_then_the_row() {
    let me = |r: &mut Rig| id_of(r, 0);
    let mut none = rig(&setup(vec![]), 1);
    let id = me(&mut none);
    put(&mut none, Who::Enemy(0), MARK, 9, id, 1);
    assert_eq!(
        stacks_of(&mut none, Who::Enemy(0)),
        vec![3],
        "the row's own cap"
    );
    let mut two = rig(
        &setup(vec![json!({ "type": "mark_cap", "cap": 2, "effects": [] })]),
        1,
    );
    let id = me(&mut two);
    put(&mut two, Who::Enemy(0), MARK, 9, id, 1);
    assert_eq!(
        stacks_of(&mut two, Who::Enemy(0)),
        vec![2],
        "the grant's cap"
    );
    let tuned = setup(vec![
        json!({ "type": "mark_cap", "cap": 2, "effects": [] }),
        json!({ "type": "status_tune", "row": "mark", "stack_cap": 4 }),
    ]);
    let mut r = rig(&tuned, 1);
    let id = me(&mut r);
    put(&mut r, Who::Enemy(0), MARK, 9, id, 1);
    assert_eq!(
        stacks_of(&mut r, Who::Enemy(0)),
        vec![4],
        "a tune wins over the grant"
    );
}

// ---- B. Detonation ----

#[test]
fn a_smash_consumes_every_stack_and_bursts_a_fifth_of_the_hit_a_stack() {
    let mut r = rig(&setup(marks_style()), 1);
    let me = id_of(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    let before = hp_of(&mut r, 0);
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000, 600]);
    let id = st(&mut r.e).enemies[0].id;
    let DomainEvent::Hit {
        source,
        target,
        damage,
        damage_type,
        rune,
        crit,
        echo,
        repeat,
        player,
        ..
    } = ev[1].clone()
    else {
        panic!("a Hit")
    };
    assert_eq!(
        (
            source,
            target,
            damage,
            damage_type,
            rune,
            crit,
            echo,
            repeat
        ),
        (me, id, 600, None, None, false, false, false)
    );
    assert_eq!(player, Some(me));
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty(), "consumed");
    assert!(applied(&ev, "mark").is_empty());
    assert_eq!(before - hp_of(&mut r, 0), 1600);
}

#[test]
fn the_burst_is_stacks_times_a_fifth_truncated_once_with_a_floor_of_one() {
    for (stacks, damage, want) in [(1, 1000, 200), (5, 1000, 1000), (3, 7, 4), (1, 3, 1)] {
        let mut r = rig(&setup(marks_style()), 1);
        hold(&mut r, Who::Enemy(0), stacks);
        let ev = hit(&mut r, 0, Who::Enemy(0), true, damage);
        assert_eq!(
            damages(&ev),
            vec![damage, want],
            "{stacks} stacks, damage {damage}"
        );
    }
}

#[test]
fn the_burst_comes_before_the_lull_a_smash_puts_on() {
    let setup = setup(marks_style())
        .smash_effect(json!({ "type": "apply_row", "row": "lull", "stacks": 1 }));
    let mut r = rig(&setup, 1);
    hold(&mut r, Who::Enemy(0), 3);
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    let kinds: Vec<&str> = ev
        .iter()
        .map(|e| match e {
            DomainEvent::Hit { .. } => "hit",
            DomainEvent::StatusApplied { status, .. } if status.as_str() == "lull" => "lull",
            _ => "other",
        })
        .filter(|k| *k != "other")
        .collect();
    assert_eq!(kinds, vec!["hit", "hit", "lull"]);
    assert_eq!(
        marks_of(&mut r, Who::Enemy(0)).len(),
        1,
        "the lull stands, the mark is gone"
    );
}

#[test]
fn a_normal_hit_a_non_combo_shot_and_a_hostile_one_detonate_nothing() {
    let mut r = rig(&setup(vec![marks_style()[0].clone()]), 1);
    hold(&mut r, Who::Enemy(0), 3);
    let ev = hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(damages(&ev), vec![1000]);
    assert_eq!(stacks_of(&mut r, Who::Enemy(0)), vec![4]);
    for (combo, friendly) in [(false, true), (true, false)] {
        let ev = with(&mut r, |w, s| {
            s.players[slot(0)].combo.path = 1;
            s.players[slot(0)].combo.depth = 1;
            let b = crate::sim::Shot {
                at: s.at(Who::Enemy(0)),
                owner: s.players.id(slot(0)),
                friendly,
                damage: 1000,
                damage_type: None,
                breaks_charge: false,
                smash: None,
                combo,
                rune: None,
                chain: false,
                dot: false,
            };
            let mut ev = Vec::new();
            crate::sim::damage(w, s, slot(0), b, Who::Enemy(0), &mut ev);
            ev
        });
        assert_eq!(damages(&ev), vec![1000], "{combo} {friendly}");
        assert_eq!(stacks_of(&mut r, Who::Enemy(0)), vec![4]);
    }
}

#[test]
fn a_smash_that_kills_detonates_nothing_and_spreads_the_marks_it_held() {
    let mut r = rig(&setup(marks_style()), 1);
    let me = id_of(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    set_hp(&mut r, 0, 900);
    let at = st(&mut r.e).enemies[0].at;
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000]);
    assert_eq!(
        queued(&mut r),
        vec![crate::sim::state::StatusBurst {
            applier: me,
            row: MARK,
            at,
            power: 1000,
            radius: 0,
            damage_pct: 0,
            spread_count: 2,
            spread_radius: 48,
            spread_stacks: 3,
        }]
    );
}

#[test]
fn a_burst_that_kills_leaves_no_mark_spread_but_the_other_rows_still_queue() {
    let mut r = rig(&setup(marks_style()), 1);
    let me = id_of(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    put(&mut r, Who::Enemy(0), INFECTION, 1, me, 1000);
    set_hp(&mut r, 0, 1500);
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000, 600]);
    let died: Vec<&DomainEvent> = ev
        .iter()
        .filter(|e| matches!(e, DomainEvent::Died { .. }))
        .collect();
    assert_eq!(died.len(), 1);
    assert!(
        matches!(died[0], DomainEvent::Died { killer: Some(k), .. } if *k == me),
        "the burst's kill is the smasher's: {died:?}"
    );
    let q = queued(&mut r);
    assert_eq!(q.len(), 1);
    assert_eq!((q[0].row, q[0].applier), (INFECTION, me));
}

#[test]
fn the_burst_goes_through_the_pipeline_once_and_is_never_a_crit_or_an_echo() {
    // Vulnerable 100 percent: the smash and the burst each double.
    let mut r = rig(&setup(marks_style()), 1);
    hold(&mut r, Who::Enemy(0), 3);
    let id = id_of(&mut r, 0);
    st(&mut r.e).add_status(
        Who::Enemy(0),
        crate::sim::state::StatusKind::Vulnerable,
        id,
        100,
        1_000,
        &mut Vec::new(),
    );
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![2000, 1200]);
    // A crit smash: the burst is not one; one echo, queued by the smash alone.
    let mut r = rig(&setup(marks_style()), 1);
    hold(&mut r, Who::Enemy(0), 3);
    st(&mut r.e).players[slot(0)].crit_chance_pct = 100;
    st(&mut r.e).players[slot(0)].echo_hit_pct = 50;
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    let crits: Vec<bool> = ev
        .iter()
        .filter_map(|e| match e {
            DomainEvent::Hit { crit, .. } => Some(*crit),
            _ => None,
        })
        .collect();
    assert_eq!(crits, vec![true, false]);
    assert_eq!(st(&mut r.e).echoes.len(), 1);
    assert_eq!(damages(&ev)[1], 600);
}

#[test]
fn a_marked_smash_fills_what_an_unmarked_one_fills() {
    let play = |marked: bool| {
        let mut r = rig(&setup(marks_style()), 1);
        if marked {
            hold(&mut r, Who::Enemy(0), 3);
        }
        hit(&mut r, 0, Who::Enemy(0), true, 1000);
        let s = st(&mut r.e);
        format!(
            "{:?} {:?}",
            s.players[slot(0)].combat,
            s.players.career(slot(0)).expertise
        )
    };
    assert_eq!(play(true), play(false));
}

#[test]
fn the_burst_on_a_knocked_down_foe_takes_the_down_bonus_only_for_the_smash() {
    let run = |marked: bool| {
        let mut r = rig(&setup(marks_style()), 1);
        if marked {
            hold(&mut r, Who::Enemy(0), 3);
        }
        st(&mut r.e).enemies[0].control.knocked_down = 60;
        damages(&hit(&mut r, 0, Who::Enemy(0), true, 1000))
    };
    let (marked, plain) = (run(true), run(false));
    assert_eq!(marked, vec![plain[0], 600]);
}

#[test]
fn the_detonation_hits_the_one_enemy_whatever_the_rows_radius() {
    let mut r = rig(&setup(marks_style()), 2);
    hold(&mut r, Who::Enemy(0), 3);
    let at = st(&mut r.e).enemies[0].at;
    st(&mut r.e).enemies[1].at = Point {
        x: Fx(at.x.0 + Fx::px(10).0),
        y: at.y,
    };
    let before = hp_of(&mut r, 1);
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(hp_of(&mut r, 1), before);
}

// ---- C. Boss, parts, elites ----

#[test]
fn the_boss_takes_boss_pct_of_the_burst_and_a_part_takes_it_in_its_own_hp() {
    for (pct, want) in [(100, 600), (50, 300)] {
        let table = table_with(pct);
        let mut r = boss_rig(
            &Setup::new(marks_style()).status_rows(table).unchecked(),
            16,
            1,
            0,
            0,
        );
        r.place();
        hold(&mut r, Who::Boss, 3);
        let ev = hit(&mut r, 0, Who::Boss, true, 1000);
        assert_eq!(damages(&ev), vec![1000, want], "boss_pct {pct}");
        assert!(marks_of(&mut r, Who::Boss).is_empty());
    }
    let mut r = boss_rig(&setup(marks_style()), 16, 1, 0, 0);
    r.place();
    hold(&mut r, Who::Boss, 3);
    let before = st(&mut r.e).boss.as_ref().expect("boss").parts[0].hp;
    let ev = hit(&mut r, 0, Who::BossPart(0), true, 1000);
    let after = st(&mut r.e).boss.as_ref().expect("boss").parts[0].hp;
    assert_eq!(damages(&ev), vec![1000, 600]);
    assert_eq!(before - after, 1600, "the burst lands on the part");
    assert!(
        marks_of(&mut r, Who::Boss).is_empty(),
        "the boss's slot is consumed"
    );
}

#[test]
fn an_elite_takes_the_whole_burst_and_an_invulnerable_boss_none() {
    let mut r = rig(&setup(marks_style()), 1);
    make_elite(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    assert_eq!(
        damages(&hit(&mut r, 0, Who::Enemy(0), true, 1000)),
        vec![1000, 600]
    );
    let mut b = boss_rig(&setup(marks_style()), 16, 0, 0, 0);
    b.place();
    hold(&mut b, Who::Boss, 3);
    st(&mut b.e).boss.as_mut().expect("boss").invulnerable = 30;
    let ev = hit(&mut b, 0, Who::Boss, true, 1000);
    assert_eq!(
        damages(&ev),
        vec![1000],
        "the smash lands, no burst: {ev:?}"
    );
    assert_eq!(stacks_of(&mut b, Who::Boss), vec![3], "nothing consumed");
}

// ---- D. The effects ----

#[test]
fn vs_status_adds_its_percent_when_the_enemy_held_the_row_before_the_hit() {
    let mut r = rig(&setup(marks_style()), 1);
    let me = id_of(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    put(&mut r, Who::Enemy(0), LULL, 1, me, 1);
    assert_eq!(
        damages(&hit(&mut r, 0, Who::Enemy(0), true, 1000)),
        vec![1000, 900]
    );
    assert!(
        marks_of(&mut r, Who::Enemy(0)).is_empty(),
        "the smash woke the lull; the burst still read it"
    );
    let mut r = rig(&setup(marks_style()), 1);
    hold(&mut r, Who::Enemy(0), 3);
    assert_eq!(
        damages(&hit(&mut r, 0, Who::Enemy(0), true, 1000)),
        vec![1000, 600]
    );
    let mut r = rig(
        &setup(vec![json!({ "type": "mark_cap", "cap": 5, "effects": [] })]),
        1,
    );
    let me = id_of(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    put(&mut r, Who::Enemy(0), LULL, 1, me, 1);
    assert_eq!(
        damages(&hit(&mut r, 0, Who::Enemy(0), true, 1000)),
        vec![1000, 600]
    );
}

/// Foes at the given distances (px) from enemy 0, which stands where it does.
fn spaced(r: &mut Rig, at: &[i32]) {
    let o = st(&mut r.e).enemies[0].at;
    for (i, px) in at.iter().enumerate() {
        st(&mut r.e).enemies[i + 1].at = Point {
            x: Fx(o.x.0 + Fx::px(*px).0),
            y: o.y,
        };
    }
}

#[test]
fn kill_marks_marks_the_enemies_near_a_detonation_kill_in_index_order_to_the_cap() {
    let mut r = rig(&setup(marks_style()), 4);
    let me = id_of(&mut r, 0);
    spaced(&mut r, &[50, 100, 60]);
    hold(&mut r, Who::Enemy(0), 3);
    hold(&mut r, Who::Enemy(1), 4);
    make_hidden(&mut r, 3);
    set_hp(&mut r, 0, 1500);
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(hp_of(&mut r, 0), 0);
    assert_eq!(
        stacks_of(&mut r, Who::Enemy(1)),
        vec![5],
        "4 and 2, held to 5"
    );
    assert!(
        marks_of(&mut r, Who::Enemy(2)).is_empty(),
        "out of the radius"
    );
    assert!(marks_of(&mut r, Who::Enemy(3)).is_empty(), "a hidden mimic");
    let mut r = rig(&setup(marks_style()), 2);
    spaced(&mut r, &[60]);
    hold(&mut r, Who::Enemy(0), 3);
    set_hp(&mut r, 0, 1500);
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(
        marks_of(&mut r, Who::Enemy(1)),
        vec![slot_of(MARK, 2, me, 300, 600)]
    );
}

#[test]
fn kill_marks_needs_a_burst_that_kills() {
    let mut r = rig(&setup(marks_style()), 2);
    spaced(&mut r, &[30]);
    hold(&mut r, Who::Enemy(0), 3);
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert!(
        marks_of(&mut r, Who::Enemy(1)).is_empty(),
        "the burst did not kill"
    );
    let mut r = rig(&setup(marks_style()), 2);
    spaced(&mut r, &[30]);
    hold(&mut r, Who::Enemy(0), 3);
    set_hp(&mut r, 0, 900);
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert!(
        marks_of(&mut r, Who::Enemy(1)).is_empty(),
        "the smash killed it"
    );
}

/// Plays one smash with nothing near so a combo run of player 0 is in `s.runs`.
pub(super) fn with_run(r: &mut Rig) {
    r.walk("B", 1);
    let me = id_of(r, 0);
    assert!(
        st(&mut r.e).runs.iter().any(|x| x.owner == me),
        "a combo run"
    );
}

#[test]
fn doom_queues_a_repeat_of_the_burst_that_the_repeat_pass_deals_later() {
    let mut r = rig(&setup(marks_style()), 1);
    with_run(&mut r);
    r.hps = vec![];
    hold(&mut r, Who::Enemy(0), 3);
    let tick = st(&mut r.e).tick;
    let me = id_of(&mut r, 0);
    let id = st(&mut r.e).enemies[0].id;
    let run = st(&mut r.e)
        .runs
        .iter()
        .find(|x| x.owner == me)
        .cloned()
        .expect("run");
    let before = st(&mut r.e).repeats.len();
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    let reps = st(&mut r.e).repeats.to_vec();
    assert_eq!(reps.len(), before + 1);
    let q = reps.last().expect("the doom repeat");
    assert_eq!(
        (
            q.owner,
            q.due,
            q.percent,
            q.proc_pct,
            q.damage,
            q.width_pct,
            q.bleed
        ),
        (0, tick + 60, 50, Some(0), 600, 0, 0)
    );
    assert_eq!(
        (q.stack_given, q.queued, q.from_burst, q.attack, q.phase),
        (
            0,
            tick,
            1,
            run.attack,
            u8::try_from(run.phase).expect("phase")
        )
    );
    assert_eq!(
        q.anchor,
        crate::sim::state::RepeatAnchor::HitList([id].into_iter().collect())
    );
}

#[test]
fn doom_is_dealt_on_its_due_tick_at_half_the_burst() {
    let mut r = rig(&setup(marks_style()), 1);
    with_run(&mut r);
    hold(&mut r, Who::Enemy(0), 3);
    let due = st(&mut r.e).tick + 60;
    r.log.clear();
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    let repeats = |r: &Rig| -> Vec<u32> {
        r.log
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    repeat: true,
                    damage,
                    ..
                } => Some(*damage),
                _ => None,
            })
            .collect()
    };
    while st(&mut r.e).tick + 1 < due {
        r.tick(Input::default());
    }
    assert!(repeats(&r).is_empty(), "one tick before it is due");
    r.tick(Input::default());
    assert_eq!(repeats(&r), vec![300], "on the due tick: 600 at 50 percent");
}

#[test]
fn doom_does_not_queue_without_the_grant_or_after_a_kill() {
    let mut r = rig(
        &setup(vec![json!({ "type": "mark_cap", "cap": 5, "effects": [] })]),
        1,
    );
    with_run(&mut r);
    hold(&mut r, Who::Enemy(0), 3);
    let before = st(&mut r.e).repeats.len();
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(st(&mut r.e).repeats.len(), before, "no doom in the grant");
    let mut r = rig(&setup(marks_style()), 1);
    with_run(&mut r);
    hold(&mut r, Who::Enemy(0), 3);
    set_hp(&mut r, 0, 1500);
    let before = st(&mut r.e).repeats.len();
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(st(&mut r.e).repeats.len(), before, "the burst killed it");
}

#[test]
fn doom_carries_the_burst_600_and_800_and_a_full_queue_drops_it() {
    let mut r = rig(&setup(marks_style()), 2);
    with_run(&mut r);
    let me = id_of(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 2);
    hold(&mut r, Who::Enemy(1), 4);
    put(&mut r, Who::Enemy(0), LULL, 1, me, 1);
    let before = st(&mut r.e).repeats.len();
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    hit(&mut r, 0, Who::Enemy(1), true, 1000);
    let reps = st(&mut r.e).repeats.to_vec();
    let new: Vec<u32> = reps[before..].iter().map(|q| q.damage).collect();
    assert_eq!(
        new,
        vec![600, 800],
        "2 stacks with vs_status 400 * 1.5, 4 stacks 800"
    );
    let mut r = rig(&setup(marks_style()), 1);
    with_run(&mut r);
    hold(&mut r, Who::Enemy(0), 3);
    while st(&mut r.e).repeats.len() < crate::limits::MAX_REPEATS_QUEUED {
        let at = st(&mut r.e).tick + 1_000_000;
        let attack = st(&mut r.e).runs[0].attack;
        st(&mut r.e).repeats.push(crate::sim::state::Repeat {
            owner: 0,
            due: at,
            percent: 1,
            proc_pct: None,
            anchor: crate::sim::state::RepeatAnchor::HitList(Default::default()),
            attack,
            phase: 0,
            damage: 1,
            width_pct: 0,
            bleed: 0,
            stack_given: 0,
            queued: 0,
            from_burst: 0,
            element: 0,
        });
    }
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(
        st(&mut r.e).repeats.len(),
        crate::limits::MAX_REPEATS_QUEUED
    );
    assert_eq!(st(&mut r.e).status_drops, 0);
}

/// Player 1's smash on enemy 0 (holding P0's 3 marks) in a two-player rig with `foes` foes.
fn p1_party(foes: u32, hp: Option<u32>) -> (Rig, EntityId, EntityId) {
    let mut r = rig_party(&setup(marks_style()), foes, 2);
    let (p0, p1) = (id_of(&mut r, 0), id_of(&mut r, 1));
    hold(&mut r, Who::Enemy(0), 3);
    r.lead = 1;
    r.walk_for(&[1], "B", 1);
    assert!(
        st(&mut r.e).runs.iter().any(|x| x.owner == p1),
        "a combo run of P1"
    );
    if let Some(hp) = hp {
        set_hp(&mut r, 0, hp);
    }
    (r, p0, p1)
}

fn hit_sources(ev: &[DomainEvent]) -> Vec<EntityId> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::Hit { source, .. } => Some(*source),
            _ => None,
        })
        .collect()
}

#[test]
fn a_party_members_smash_owns_the_burst_and_queues_the_doom_for_its_slot() {
    let (mut r, p0, p1) = p1_party(1, None);
    let before = st(&mut r.e).repeats.len();
    let ev = hit(&mut r, 1, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000, 600], "the burst does not kill");
    assert_eq!(hit_sources(&ev), vec![p1, p1]);
    assert!(!ev.iter().any(|e| matches!(e, DomainEvent::Died { .. })));
    let reps = st(&mut r.e).repeats.to_vec();
    assert_eq!(reps.len(), before + 1);
    let q = reps.last().expect("the doom repeat");
    assert_eq!((q.owner, q.damage, q.from_burst), (1, 600, 1));
    assert_eq!(q.element, 0, "the doom repeat's element stays none");
    assert_ne!(p0, p1);
}

#[test]
fn a_party_members_burst_kill_is_its_own_and_its_kill_marks_carry_its_source() {
    let (mut r, _p0, p1) = p1_party(2, Some(1500));
    spaced(&mut r, &[60]);
    let ev = hit(&mut r, 1, Who::Enemy(0), true, 1000);
    assert_eq!(hit_sources(&ev), vec![p1, p1]);
    assert!(
        ev.iter()
            .any(|e| matches!(e, DomainEvent::Died { killer: Some(k), .. } if *k == p1))
    );
    assert_eq!(
        marks_of(&mut r, Who::Enemy(1)),
        vec![slot_of(MARK, 2, p1, 300, 600)],
        "P1 is the source, the power is the burst"
    );
    // The grant's cap is the detonator's: 4 held by another, plus 2, held to its 5.
    let (mut r, p0, p1) = p1_party(2, Some(1500));
    spaced(&mut r, &[60]);
    put(&mut r, Who::Enemy(1), MARK, 4, p0, 1000);
    hit(&mut r, 1, Who::Enemy(0), true, 1000);
    let got = marks_of(&mut r, Who::Enemy(1));
    assert_eq!((got[0].stacks, got[0].source), (5, p1));
}

// ---- E. The spread ----

/// Foe `k` of the rig by its ID, wherever the dead ones removed in a tick left it.
fn marks_of_foe(r: &mut Rig, k: usize) -> Vec<ContentStatus> {
    let w = foe(r, k);
    marks_of(r, w)
}

fn stacks_of_foe(r: &mut Rig, k: usize) -> Vec<u8> {
    let w = foe(r, k);
    stacks_of(r, w)
}

fn foe(r: &mut Rig, k: usize) -> Who {
    let id = r.foes[k];
    let at = st(&mut r.e).enemies.iter().position(|e| e.id == id);
    Who::Enemy(at.expect("the foe is still there"))
}

fn scene(own: Vec<Value>, near: &[i32], hp: u32) -> Rig {
    let n = u32::try_from(near.len() + 1).expect("few");
    let mut r = rig(&setup(own), n);
    r.at = std::iter::once(100)
        .chain(near.iter().map(|d| 100 + d))
        .collect();
    r.hps = vec![hp; r.at.len()];
    r.hps[0] = 1_000;
    r.place();
    r
}

/// Enemy 0 holds `stacks` marks and a normal hit kills it.
fn kill_marked(r: &mut Rig, stacks: u8) {
    hold(r, Who::Enemy(0), stacks);
    set_hp(r, 0, 1_000);
    hit(r, 0, Who::Enemy(0), false, 1_000);
    r.hps[0] = 0;
    r.place();
}

#[test]
fn a_marked_enemys_death_passes_its_stacks_to_the_nearest_in_reach_a_tick_later() {
    let mut r = scene(marks_style(), &[30, 40, 60], 100_000);
    let me = id_of(&mut r, 0);
    kill_marked(&mut r, 3);
    assert_eq!(queued(&mut r).len(), 1);
    r.tick(Input::default());
    for k in [1, 2] {
        let got = marks_of_foe(&mut r, k);
        assert_eq!(got.len(), 1, "enemy {k}");
        assert_eq!((got[0].stacks, got[0].source, got[0].power), (3, me, 1000));
    }
    assert!(marks_of_foe(&mut r, 3).is_empty(), "60 px is out of reach");
    let bursts: Vec<_> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::StatusBurst {
                status,
                radius,
                damage,
                hit,
                spread,
                ..
            } if status.as_str() == "mark" => Some((*radius, *damage, *hit, *spread)),
            _ => None,
        })
        .collect();
    assert_eq!(bursts, vec![(0, 0, 0, 2)]);
}

#[test]
fn the_spread_skips_enemies_that_hold_the_mark_already() {
    let mut r = scene(marks_style(), &[30, 40, 45], 100_000);
    let me = id_of(&mut r, 0);
    put(&mut r, Who::Enemy(1), MARK, 1, me, 1);
    kill_marked(&mut r, 3);
    r.tick(Input::default());
    assert_eq!(stacks_of_foe(&mut r, 1), vec![1], "skipped");
    assert_eq!(stacks_of_foe(&mut r, 2), vec![3]);
    assert_eq!(stacks_of_foe(&mut r, 3), vec![3]);
}

#[test]
fn only_a_source_with_mark_spread_spreads_and_its_numbers_win() {
    let mut r = scene(vec![marks_style()[0].clone()], &[30], 100_000);
    kill_marked(&mut r, 3);
    assert!(queued(&mut r).is_empty(), "mark_cap alone spreads nothing");
    r.tick(Input::default());
    assert!(marks_of_foe(&mut r, 1).is_empty());
    let mut own = vec![marks_style()[0].clone()];
    own.push(json!({ "type": "mark_spread", "count": 1, "radius": 20 }));
    let mut r = scene(own, &[10, 15, 40], 100_000);
    kill_marked(&mut r, 3);
    r.tick(Input::default());
    assert_eq!(
        stacks_of_foe(&mut r, 1),
        vec![3],
        "the one nearest in 20 px"
    );
    assert!(marks_of_foe(&mut r, 2).is_empty(), "count 1");
    assert!(marks_of_foe(&mut r, 3).is_empty(), "radius 20");
}

#[test]
fn a_source_who_left_queues_no_entry_and_counts_no_drop() {
    let mut r = rig_party(&setup(marks_style()), 1, 2);
    let p1 = id_of(&mut r, 1);
    put(&mut r, Who::Enemy(0), MARK, 3, p1, 1000);
    assert_eq!(r.e.leave(slot(1)), Ok(()));
    set_hp(&mut r, 0, 100);
    hit(&mut r, 0, Who::Enemy(0), false, 1_000);
    assert!(queued(&mut r).is_empty());
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn one_hop_a_tick_and_a_copy_that_dies_spreads_a_tick_later() {
    let mut r = scene(marks_style(), &[30, 40, 70], 100_000);
    kill_marked(&mut r, 3);
    r.tick(Input::default());
    assert_eq!(stacks_of_foe(&mut r, 1), vec![3]);
    assert_eq!(stacks_of_foe(&mut r, 2), vec![3]);
    assert!(
        marks_of_foe(&mut r, 3).is_empty(),
        "70 px from the first death"
    );
    assert!(queued(&mut r).is_empty());
    // The copy on foe 1 dies: its own entry waits for the next tick.
    let Who::Enemy(b) = foe(&mut r, 1) else {
        panic!("an enemy")
    };
    set_hp(&mut r, b, 1_000);
    hit(&mut r, 0, Who::Enemy(b), false, 1_000);
    r.hps[1] = 0;
    r.place();
    assert_eq!(queued(&mut r).len(), 1, "queued, not resolved");
    assert!(marks_of_foe(&mut r, 3).is_empty());
    r.tick(Input::default());
    assert_eq!(
        stacks_of_foe(&mut r, 3),
        vec![3],
        "40 px from the second death"
    );
}

#[test]
fn ten_marked_deaths_resolve_eight_then_two_and_none_is_dropped() {
    let mut r = rig(&setup(marks_style()), 10);
    for i in 0..10 {
        hold(&mut r, Who::Enemy(i), 2);
        set_hp(&mut r, i, 10);
    }
    for i in 0..10 {
        hit(&mut r, 0, Who::Enemy(i), false, 1_000);
    }
    assert_eq!(queued(&mut r).len(), 10);
    let mut ev = Vec::new();
    with(&mut r, |w, s| {
        crate::sim::status_bursts::resolve_pending(w, s, &mut ev)
    });
    assert_eq!(queued(&mut r).len(), 2);
    with(&mut r, |w, s| {
        crate::sim::status_bursts::resolve_pending(w, s, &mut ev)
    });
    assert!(queued(&mut r).is_empty());
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn the_copies_keep_the_marks_last_applier_and_that_appliers_cap() {
    let mut r = rig_party(&setup(marks_style()), 2, 2);
    let (p0, _p1) = (id_of(&mut r, 0), id_of(&mut r, 1));
    put(&mut r, Who::Enemy(0), MARK, 5, p0, 1000);
    set_hp(&mut r, 0, 100);
    let at = st(&mut r.e).enemies[0].at;
    st(&mut r.e).enemies[1].at = Point {
        x: Fx(at.x.0 + Fx::px(20).0),
        y: at.y,
    };
    hit(&mut r, 1, Who::Enemy(0), false, 1_000);
    assert_eq!(queued(&mut r)[0].applier, p0);
    let mut ev = Vec::new();
    with(&mut r, |w, s| {
        crate::sim::status_bursts::resolve_pending(w, s, &mut ev)
    });
    let got = marks_of(&mut r, Who::Enemy(1));
    assert_eq!(
        (got[0].stacks, got[0].source),
        (5, p0),
        "carry 5 under P0's cap 5"
    );
    let capped = setup(vec![
        json!({ "type": "mark_cap", "cap": 2, "effects": [] }),
        json!({ "type": "mark_spread", "count": 2, "radius": 48 }),
    ]);
    let mut r = rig(&capped, 2);
    let me = id_of(&mut r, 0);
    put(&mut r, Who::Enemy(0), MARK, 5, me, 1000);
    set_hp(&mut r, 0, 100);
    let at = st(&mut r.e).enemies[0].at;
    st(&mut r.e).enemies[1].at = Point {
        x: Fx(at.x.0 + Fx::px(20).0),
        y: at.y,
    };
    hit(&mut r, 0, Who::Enemy(0), false, 1_000);
    with(&mut r, |w, s| {
        crate::sim::status_bursts::resolve_pending(w, s, &mut Vec::new())
    });
    assert_eq!(stacks_of(&mut r, Who::Enemy(1)), vec![2], "P0's cap 2");
}

#[test]
fn an_elite_neighbour_takes_the_copy_a_dead_one_does_not_and_a_dying_boss_queues_nothing() {
    let mut r = scene(marks_style(), &[30, 35], 100_000);
    make_elite(&mut r, 1);
    r.hps[2] = 0;
    r.place();
    kill_marked(&mut r, 3);
    r.tick(Input::default());
    let elite = foe(&mut r, 1);
    assert_eq!(stacks_of(&mut r, elite), vec![3], "an elite");
    let spread: Vec<u8> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::StatusBurst { spread, .. } => Some(*spread),
            _ => None,
        })
        .collect();
    assert_eq!(spread, vec![1], "the dead one took none of the two copies");
    let mut b = boss_rig(&setup(marks_style()), 16, 0, 0, 0);
    b.place();
    hold(&mut b, Who::Boss, 3);
    st(&mut b.e).boss.as_mut().expect("boss").hp = 10;
    hit(&mut b, 0, Who::Boss, false, 1_000);
    assert!(queued(&mut b).is_empty());
}

// ---- F. Players ----

#[test]
fn a_downed_or_out_player_marks_and_detonates_nothing_and_the_marks_run_out() {
    for out in [false, true] {
        let mut r = rig(&setup(marks_style()), 1);
        hold(&mut r, Who::Enemy(0), 3);
        with(&mut r, |_, s| {
            s.players[slot(0)].hp = 0;
            s.players[slot(0)].out = out;
        });
        let ev = hit(&mut r, 0, Who::Enemy(0), false, 1000);
        assert_eq!(
            stacks_of(&mut r, Who::Enemy(0)),
            vec![3],
            "no add (out {out})"
        );
        assert_eq!(damages(&ev), vec![1000]);
        let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
        assert_eq!(damages(&ev), vec![1000], "no burst (out {out})");
        assert_eq!(stacks_of(&mut r, Who::Enemy(0)), vec![3]);
    }
    let mut r = rig(&setup(marks_style()), 1);
    hold(&mut r, Who::Enemy(0), 3);
    idle(&mut r, 299);
    assert_eq!(marks_of(&mut r, Who::Enemy(0))[0].ticks_left, 1);
    idle(&mut r, 1);
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
}

#[test]
fn the_marks_of_a_party_are_shared() {
    let mut r = rig_party(&setup(marks_style()), 1, 2);
    let p1 = id_of(&mut r, 1);
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    let ev = hit(&mut r, 1, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000, 600]);
    assert!(
        ev.iter()
            .all(|e| !matches!(e, DomainEvent::Hit { source, .. } if *source != p1))
    );
}

// ---- G. Dead and expired ----

#[test]
fn a_dead_enemy_takes_no_mark_and_an_expired_one_spreads_nothing() {
    let mut r = rig(&setup(marks_style()), 1);
    set_hp(&mut r, 0, 0);
    let me = id_of(&mut r, 0);
    assert_eq!(
        put(&mut r, Who::Enemy(0), MARK, 1, me, 1).0,
        Applied::NotThere
    );
    let mut r = scene(marks_style(), &[30], 100_000);
    hold(&mut r, Who::Enemy(0), 3);
    idle(&mut r, 300);
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
    set_hp(&mut r, 0, 10);
    hit(&mut r, 0, Who::Enemy(0), false, 1_000);
    assert!(queued(&mut r).is_empty());
    let mut r = rig(&setup(marks_style()), 1);
    hold(&mut r, Who::Enemy(0), 1);
    idle(&mut r, 299);
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(marks_of(&mut r, Who::Enemy(0))[0].ticks_left, 300);
}

#[test]
fn a_seventh_row_is_dropped_and_counted_for_a_mark_add_too() {
    let mut r = rig(&setup(marks_style()), 1);
    let me = id_of(&mut r, 0);
    // Six rows besides the mark (no lull: a hit wakes it and frees its slot).
    for row in INFECTION..=INFECTION + 5 {
        put(&mut r, Who::Enemy(0), row, 1, me, 1);
    }
    assert_eq!(marks_of(&mut r, Who::Enemy(0)).len(), 6);
    let (got, _) = put(&mut r, Who::Enemy(0), MARK, 1, me, 1);
    assert_eq!(got, Applied::Dropped);
    hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(st(&mut r.e).status_drops, 2);
}

// ---- I. Dormancy, the path ran, the savepoint ----

#[test]
fn the_bundled_world_gates_the_marks_off_and_a_table_without_a_detonate_row_has_no_mark_row() {
    // The bundled table holds the `mark` row, but a Sword world names none of it and gates it off.
    let mut r = rig(&Setup::new(vec![]), 1);
    with(&mut r, |w, _| {
        assert!(!w.has_status_table);
        assert!(!w.has_marks);
        assert_eq!(w.status_table.mark_row(), Some(9));
    });
    let mut plain = table();
    plain[0].as_object_mut().expect("a row").remove("detonate");
    let mut r = rig(&Setup::new(marks_style()).status_rows(plain).unchecked(), 1);
    with(&mut r, |w, _| {
        assert!(w.has_status_table);
        assert_eq!(w.status_table.mark_row(), None, "only plain rows");
    });
    let mut r = rig(&setup(marks_style()), 1);
    with(&mut r, |w, _| {
        assert!(w.has_marks);
        assert_eq!(w.status_table.mark_row(), Some(8));
    });
}

/// What one scripted fight (two normal presses, a smash, 120 ticks) did.
struct Fight {
    log: Vec<(u32, DomainEvent)>,
    hash: u64,
}

fn fight(setup: &Setup) -> Fight {
    let mut r = rig(setup, 1);
    r.walk("AAB", 120);
    Fight {
        hash: r.e.state_hash(),
        log: r.log,
    }
}

#[test]
fn a_fight_on_the_live_table_marks_bursts_and_dooms_where_the_other_two_play_alike() {
    let live = fight(&setup(marks_style()));
    // The same style against a table whose `mark` row has no `detonate`, and the table with no
    // style naming the marks: both play as the rig with no marks at all.
    let mut plain = table();
    plain[0].as_object_mut().expect("a row").remove("detonate");
    let no_row = fight(&Setup::new(marks_style()).status_rows(plain).unchecked());
    let no_grant = fight(&setup(vec![]));
    assert_eq!(no_row.log, no_grant.log, "every log entry");
    assert_eq!(no_row.hash, no_grant.hash, "and the hash");
    assert_ne!(live.hash, no_grant.hash, "the mark path is the difference");
    let applied: Vec<u16> = live
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::StatusApplied { status, stacks, .. } if status.as_str() == "mark" => {
                Some(*stacks)
            }
            _ => None,
        })
        .collect();
    assert_eq!(applied.first(), Some(&1), "the first normal hit marks once");
    let held = u32::from(*applied.iter().max().expect("a mark"));
    let hits: Vec<(u32, u32, bool)> = live
        .log
        .iter()
        .filter_map(|(t, e)| match e {
            DomainEvent::Hit { damage, repeat, .. } => Some((*t, *damage, *repeat)),
            _ => None,
        })
        .collect();
    // The burst follows the smash hit it came from: a fifth a stack of that hit.
    let burst = hits
        .windows(2)
        .find(|w| !w[1].2 && w[1].1 == w[0].1 * held * 20 / 100 && w[0].0 == w[1].0)
        .expect("a burst of stacks times a fifth of the smash hit");
    let doom = hits.iter().find(|h| h.2).expect("doom's repeat was dealt");
    assert_eq!(doom.1, burst[1].1 / 2, "half the burst");
    assert_eq!(doom.0 - burst[1].0, 60, "sixty ticks later");
}

#[test]
fn a_run_holding_marks_a_spread_and_a_doom_entry_survives_a_savepoint() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 22);
    let setup = setup(marks_style());
    let mut a = rig(&setup, 3);
    with_run(&mut a);
    let me = id_of(&mut a, 0);
    put(&mut a, Who::Enemy(0), MARK, 5, me, 1000);
    let at = st(&mut a.e).enemies[0].at;
    let run = st(&mut a.e)
        .runs
        .iter()
        .find(|x| x.owner == me)
        .cloned()
        .expect("a run");
    let tick = st(&mut a.e).tick;
    st(&mut a.e)
        .status_bursts
        .push(crate::sim::state::StatusBurst {
            applier: me,
            row: MARK,
            at,
            power: 1000,
            radius: 0,
            damage_pct: 0,
            spread_count: 2,
            spread_radius: 48,
            spread_stacks: 5,
        });
    let id = st(&mut a.e).enemies[1].id;
    st(&mut a.e).repeats.push(crate::sim::state::Repeat {
        owner: 0,
        due: tick + 30,
        percent: 50,
        proc_pct: Some(0),
        anchor: crate::sim::state::RepeatAnchor::HitList([id].into_iter().collect()),
        attack: run.attack,
        phase: u8::try_from(run.phase).expect("phase"),
        damage: 600,
        width_pct: 0,
        bleed: 0,
        stack_given: 0,
        queued: tick,
        from_burst: 1,
        element: 0,
    });
    let mut b = restored_rig(&a, &setup);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
    for k in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {k}");
    }
    let repeat_hits = |r: &Rig| -> Vec<(u32, u32)> {
        r.log
            .iter()
            .filter_map(|(t, e)| match e {
                DomainEvent::Hit {
                    repeat: true,
                    damage,
                    ..
                } => Some((*t, *damage)),
                _ => None,
            })
            .collect()
    };
    let damages_of = |r: &Rig| repeat_hits(r).iter().map(|h| h.1).collect::<Vec<_>>();
    assert_eq!(damages_of(&a), damages_of(&b));
    assert_eq!(
        damages_of(&a).iter().filter(|d| **d == 300).count(),
        1,
        "the doom hit lands once, with the same damage, in both"
    );
}

// ---- J. The full-gauge attack, the dash branch and a broken part ----

/// A gauge a normal press fills, whose full-gauge attack hits for 9,000.
fn fed_gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } })
}

#[test]
fn the_full_gauge_attack_detonates_and_dooms_like_any_smash() {
    let mut own = vec![fed_gauge()];
    own.extend(marks_style());
    let mut r = rig(&setup(own), 1);
    hold(&mut r, Who::Enemy(0), 3);
    r.walk("AB", 80);
    assert_eq!(
        r.log
            .iter()
            .filter(|(_, e)| matches!(e, DomainEvent::GaugeSpent { .. }))
            .count(),
        1,
        "the full-gauge attack played"
    );
    let hits: Vec<(u32, bool)> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit { damage, repeat, .. } => Some((*damage, *repeat)),
            _ => None,
        })
        .collect();
    // Three held and one added by the normal press: the attack hits for 10,800 (the weapon's own
    // bonuses on its 9,000) and bursts 4 stacks of a fifth, 8,640; doom repeats half of that.
    let at = hits
        .iter()
        .position(|h| *h == (8640, false))
        .expect("the burst of the full-gauge attack");
    assert_eq!(
        hits[at - 1],
        (10_800, false),
        "right after the hit it came from"
    );
    assert!(hits.contains(&(4320, true)), "and doom's repeat of it");
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
}

#[test]
fn a_dash_branch_smash_detonates() {
    let mut r = rig(&setup(marks_style()), 1);
    hold(&mut r, Who::Enemy(0), 3);
    with(&mut r, |_, s| s.players[slot(0)].combo.dash = true);
    assert_eq!(
        damages(&hit(&mut r, 0, Who::Enemy(0), true, 1000)),
        vec![1000, 600]
    );
}

#[test]
fn a_smash_that_breaks_a_part_leaves_the_bosss_marks_where_they_are() {
    let mut r = boss_rig(&setup(marks_style()), 16, 1, 0, 0);
    r.place();
    hold(&mut r, Who::Boss, 3);
    st(&mut r.e).boss.as_mut().expect("a boss").parts[0].hp = 1;
    let ev = hit(&mut r, 0, Who::BossPart(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000], "the part broke: no burst");
    assert_eq!(stacks_of(&mut r, Who::Boss), vec![3], "the marks stand");
    // A normal hit on the broken part's boss still marks it.
    let ev = hit(&mut r, 0, Who::Boss, false, 1000);
    assert_eq!(damages(&ev), vec![1000]);
    assert_eq!(stacks_of(&mut r, Who::Boss), vec![4]);
}

// ---- K. Effects: pins added after the first pass ----

fn repeat_damages(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                repeat: true,
                damage,
                ..
            } => Some(*damage),
            _ => None,
        })
        .collect()
}

/// Ticks until the repeat that is due `ticks` from now has had its tick.
fn run_to(r: &mut Rig, ticks: u32) {
    let due = st(&mut r.e).tick + ticks;
    while st(&mut r.e).tick < due {
        r.tick(Input::default());
    }
}

#[test]
fn doom_repeat_wakes_a_sleeper_the_same_smash_lulled() {
    let setup = setup(marks_style())
        .smash_effect(json!({ "type": "apply_row", "row": "lull", "stacks": 1 }));
    let mut r = rig(&setup, 1);
    with_run(&mut r);
    hold(&mut r, Who::Enemy(0), 3);
    let due = st(&mut r.e).tick + 60;
    r.log.clear();
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000, 600]);
    let slots = marks_of(&mut r, Who::Enemy(0));
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0].row, LULL, "the smash lulled the foe");
    while st(&mut r.e).tick + 1 < due {
        r.tick(Input::default());
    }
    assert!(repeat_damages(&r).is_empty(), "not yet due");
    assert_eq!(marks_of(&mut r, Who::Enemy(0)).len(), 1, "still asleep");
    r.tick(Input::default());
    assert_eq!(repeat_damages(&r), vec![300], "the doom hit lands");
    assert!(
        marks_of(&mut r, Who::Enemy(0)).is_empty(),
        "and it woke the sleeper"
    );
}

#[test]
fn a_lulled_three_stack_smash_carries_900_and_its_repeat_deals_450() {
    let mut r = rig(&setup(marks_style()), 1);
    with_run(&mut r);
    let me = id_of(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    put(&mut r, Who::Enemy(0), LULL, 1, me, 1);
    let before = st(&mut r.e).repeats.len();
    r.log.clear();
    let ev = hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert_eq!(damages(&ev), vec![1000, 900]);
    let reps = st(&mut r.e).repeats.to_vec();
    assert_eq!(reps.len(), before + 1);
    assert_eq!(reps.last().expect("doom").damage, 900, "the entry");
    run_to(&mut r, 60);
    assert_eq!(repeat_damages(&r), vec![450], "50 percent of 900");
}

#[test]
fn doom_carries_the_burst_of_two_and_of_four_stacks() {
    let mut r = rig(&setup(marks_style()), 2);
    with_run(&mut r);
    hold(&mut r, Who::Enemy(0), 2);
    hold(&mut r, Who::Enemy(1), 4);
    let before = st(&mut r.e).repeats.len();
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    hit(&mut r, 0, Who::Enemy(1), true, 1000);
    let new: Vec<u32> = st(&mut r.e).repeats.to_vec()[before..]
        .iter()
        .map(|q| q.damage)
        .collect();
    assert_eq!(new, vec![400, 800]);
}

#[test]
fn a_plain_combo_repeat_is_not_a_burst_repeat() {
    let own = vec![
        json!({ "type": "repeat", "step": ["main"], "after_ticks": 120,
        "repeat_pct": 50, "anchor": "hit_list" }),
    ];
    let mut r = rig(&setup(own), 1);
    r.walk("A", 40);
    let reps = st(&mut r.e).repeats.to_vec();
    assert!(!reps.is_empty(), "the style's repeat is queued");
    assert!(reps.iter().all(|q| q.from_burst == 0), "{reps:?}");
    assert!(reps.iter().all(|q| q.element == 0), "{reps:?}");
}

#[test]
fn kill_marks_marks_an_elite_in_reach_and_not_a_boss_or_a_foe_past_the_radius() {
    // Layouts: the elite before the plain foe, and after it. 64 px reach: 50 is in, 70 is out.
    // Layouts: the elite in slot 1 with the plain foe in 2, and the other way round. The reach
    // is the radius 64 plus an enemy's own 8: 50 and 70 px are in, 80 is out.
    for (elite, plain) in [(1usize, 2usize), (2, 1)] {
        let mut r = rig(&setup(marks_style()), 4);
        let me = id_of(&mut r, 0);
        let mut at = [0, 0, 80];
        at[elite - 1] = 50;
        at[plain - 1] = 70;
        spaced(&mut r, &at);
        make_elite(&mut r, elite);
        hold(&mut r, Who::Enemy(0), 3);
        set_hp(&mut r, 0, 1500);
        hit(&mut r, 0, Who::Enemy(0), true, 1000);
        let marked = vec![slot_of(MARK, 2, me, 300, 600)];
        assert_eq!(
            marks_of(&mut r, Who::Enemy(elite)),
            marked,
            "elite in {elite}"
        );
        assert_eq!(
            marks_of(&mut r, Who::Enemy(plain)),
            marked,
            "70 px, slot {plain}"
        );
        assert!(marks_of(&mut r, Who::Enemy(3)).is_empty(), "80 px is out");
    }
    // A boss 30 px from the dead enemy takes none: the boss is not an enemy to kill_marks.
    let mut r = rig(&setup(marks_style()), 1);
    let mut n = 0;
    while st(&mut r.e).boss.is_none() && n < 40_000 {
        r.tick(Input::default());
        n += 1;
    }
    st(&mut r.e).boss.as_mut().expect("a boss").invulnerable = 0;
    r.at = vec![100];
    r.boss = Some(BossMode {
        px: 130,
        stagger: 0,
        part: false,
        shield: 0,
    });
    r.place();
    let (e, b) = (
        st(&mut r.e).enemies[0].at,
        st(&mut r.e).boss.as_ref().expect("boss").at,
    );
    assert_eq!(
        e.x.0.abs_diff(b.x.0).max(e.y.0.abs_diff(b.y.0)),
        Fx::px(30).0.unsigned_abs()
    );
    hold(&mut r, Who::Enemy(0), 3);
    set_hp(&mut r, 0, 1500);
    hit(&mut r, 0, Who::Enemy(0), true, 1000);
    assert!(marks_of(&mut r, Who::Boss).is_empty());
}

// ---- L. Bounds, both sides ----

/// The mark row's own cap set to `cap`, then a put of `stacks` stacks: what the mark holds. The
/// grant's cap and a tune's go through the same clamp. The pack checks refuse a cap of 0 or past
/// 10 (and a spread count past 4), so those inputs cannot be fed in: the ends that can are pinned.
fn held_after_put(cap: u32, stacks: u8) -> Vec<u8> {
    let mut rows = table();
    rows[0]["stack_cap"] = json!(cap);
    let mut r = rig(&Setup::new(vec![]).status_rows(rows).unchecked(), 1);
    let me = id_of(&mut r, 0);
    put(&mut r, Who::Enemy(0), MARK, stacks, me, 1);
    stacks_of(&mut r, Who::Enemy(0))
}

#[test]
fn a_put_is_held_to_the_cap_up_to_the_row_ceiling_of_ten() {
    assert_eq!(crate::statuses::MAX_ROW_STACK_CAP, 10);
    assert_eq!(held_after_put(10, 12), vec![10], "12 stacks, cap 10");
    assert_eq!(held_after_put(10, 255), vec![10], "255 stacks, cap 10");
    assert_eq!(held_after_put(10, 10), vec![10]);
    assert_eq!(held_after_put(9, 12), vec![9], "cap 9");
    assert_eq!(held_after_put(1, 12), vec![1], "cap 1");
}

#[test]
fn a_put_of_no_stacks_places_one_and_adds_none_to_a_held_row() {
    let mut r = rig(&setup(marks_style()), 1);
    let me = id_of(&mut r, 0);
    let (got, ev) = put(&mut r, Who::Enemy(0), MARK, 0, me, 1);
    assert_eq!(got, Applied::Put);
    assert_eq!(applied(&ev, "mark"), vec![(1, 300)]);
    assert_eq!(stacks_of(&mut r, Who::Enemy(0)), vec![1]);
    hold(&mut r, Who::Enemy(0), 2);
    idle(&mut r, 50);
    put(&mut r, Who::Enemy(0), MARK, 0, me, 1);
    assert_eq!(stacks_of(&mut r, Who::Enemy(0)), vec![3], "1 and 2 held");
    assert_eq!(
        marks_of(&mut r, Who::Enemy(0))[0].ticks_left,
        300,
        "restarted"
    );
}

/// The entry a marked enemy's death queued, for a style of `mark_spread` with `count`, the enemy
/// holding `stacks` stacks (set on the slot: a held count above the cap stays).
fn spread_entry(count: u32, stacks: u8) -> crate::sim::state::StatusBurst {
    let own = vec![
        json!({ "type": "mark_cap", "cap": 5, "effects": [] }),
        json!({ "type": "mark_spread", "count": count, "radius": 48 }),
    ];
    let mut r = rig(&setup(own), 1);
    hold(&mut r, Who::Enemy(0), 1);
    st(&mut r.e).enemies[0].statuses.content[0].stacks = stacks;
    set_hp(&mut r, 0, 10);
    hit(&mut r, 0, Who::Enemy(0), false, 1_000);
    queued(&mut r)[0]
}

#[test]
fn the_carried_stacks_are_held_to_twenty_and_the_style_count_is_what_it_names() {
    for (count, want) in [(1, 1), (3, 3), (4, 4)] {
        assert_eq!(spread_entry(count, 3).spread_count, want, "count {count}");
    }
    let top = crate::limits::MAX_STATUS_STACKS;
    assert_eq!(top, 20);
    for (stacks, want) in [(19, 19), (20, 20), (21, 20), (25, 20)] {
        assert_eq!(spread_entry(2, stacks).spread_stacks, want, "{stacks} held");
    }
}

/// Fills the repeat queue with far-off entries up to `n`.
fn fill_repeats(r: &mut Rig, n: usize) {
    let attack = st(&mut r.e).runs[0].attack;
    while st(&mut r.e).repeats.len() < n {
        let due = st(&mut r.e).tick + 1_000_000;
        st(&mut r.e).repeats.push(crate::sim::state::Repeat {
            owner: 0,
            due,
            percent: 1,
            proc_pct: None,
            anchor: crate::sim::state::RepeatAnchor::HitList(Default::default()),
            attack,
            phase: 0,
            damage: 1,
            width_pct: 0,
            bleed: 0,
            stack_given: 0,
            queued: 0,
            from_burst: 0,
            element: 0,
        });
    }
}

#[test]
fn doom_takes_the_last_slot_of_the_queue_and_not_one_past_it() {
    let last = crate::limits::MAX_REPEATS_QUEUED;
    assert_eq!(last, 64);
    for (fill, want) in [(last - 1, last), (last, last)] {
        let mut r = rig(&setup(marks_style()), 1);
        with_run(&mut r);
        hold(&mut r, Who::Enemy(0), 3);
        fill_repeats(&mut r, fill);
        hit(&mut r, 0, Who::Enemy(0), true, 1000);
        let reps = st(&mut r.e).repeats.to_vec();
        assert_eq!(reps.len(), want, "filled to {fill}");
        assert_eq!(
            reps.iter().filter(|q| q.from_burst == 1).count(),
            usize::from(fill < last)
        );
    }
}

// ---- M. Shrines and hidden foes ----

fn make_shrine(r: &mut Rig, i: usize) {
    st(&mut r.e).enemies[i].shrine = Some(Box::new(crate::sim::state::ShrineState {
        fight: None,
        guardians: Vec::new(),
    }));
}

#[test]
fn a_shrine_takes_no_mark() {
    let mut r = rig(&setup(marks_style()), 1);
    make_shrine(&mut r, 0);
    let me = id_of(&mut r, 0);
    let (got, ev) = put(&mut r, Who::Enemy(0), MARK, 1, me, 1);
    assert_eq!((got, ev.len()), (Applied::NotThere, 0));
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
}

#[test]
fn the_spread_passes_a_hidden_foe_and_a_shrine_to_the_next_in_reach() {
    let mut r = scene(marks_style(), &[30, 40, 50], 100_000);
    make_hidden(&mut r, 1);
    make_shrine(&mut r, 2);
    kill_marked(&mut r, 3);
    r.tick(Input::default());
    assert!(marks_of_foe(&mut r, 1).is_empty(), "a hidden mimic");
    assert!(marks_of_foe(&mut r, 2).is_empty(), "a shrine");
    assert_eq!(stacks_of_foe(&mut r, 3), vec![3]);
    let spread: Vec<u8> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::StatusBurst { spread, .. } => Some(*spread),
            _ => None,
        })
        .collect();
    assert_eq!(spread, vec![1], "one copy of the two");
}

#[test]
fn a_chain_of_deaths_takes_one_hop_a_tick_to_the_third_foe() {
    // A (100), B (130), C (170), D (210) px: each within 56 px of the next, none of the one before.
    let mut r = scene(marks_style(), &[30, 70, 110], 100_000);
    kill_marked(&mut r, 3);
    let mut ticks = 0;
    let kill_next = |r: &mut Rig, k: usize| {
        r.tick(Input::default());
        // The rig places the survivors by order: the dead one's spot goes with it.
        r.at.remove(0);
        let Who::Enemy(i) = foe(r, k) else {
            panic!("an enemy")
        };
        set_hp(r, i, 1_000);
        hit(r, 0, Who::Enemy(i), false, 1_000);
        r.hps[k] = 0;
        r.place();
    };
    kill_next(&mut r, 1);
    ticks += 1;
    assert_eq!(stacks_of_foe(&mut r, 1), vec![3], "B holds A's marks");
    assert!(marks_of_foe(&mut r, 2).is_empty(), "70 px from A");
    kill_next(&mut r, 2);
    ticks += 1;
    assert_eq!(stacks_of_foe(&mut r, 2), vec![3], "C holds B's");
    assert!(marks_of_foe(&mut r, 3).is_empty(), "D is 80 px from B");
    r.tick(Input::default());
    ticks += 1;
    assert_eq!(stacks_of_foe(&mut r, 3), vec![3], "D, from C's death");
    assert_eq!(ticks, 3);
}
