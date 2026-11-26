//! The reaper form's effects (ADR-SIM-9 points 3 to 7, ADR-SIM-5, ADR-SIM-8): while a player's giant
//! trigger runs, a soul heals by the trigger's `soul_heal_pct` and lengthens the state by its
//! `harvest_extend`. Every number is a test value, not content. A child of `down_tests`, played on
//! `harvest_tests`'s arena.

use super::harvest_tests::{MAX, arena, bar_of, deaths, fills, harvest, heals, hp_of, soul_gauge};
use super::*;

/// A style with the soul gauge, `harvest` and a giant trigger of 600 ticks naming `effects`.
fn setup(effects: Vec<Value>) -> Setup {
    let trigger = json!({ "type": "giant_trigger", "ticks": 600, "effects": effects });
    Setup::new(vec![soul_gauge(5), harvest(), trigger])
        .smash_effect(Value::Null)
        .unchecked()
}

fn heal_effect(pct: u32) -> Vec<Value> {
    vec![json!({ "type": "soul_heal_pct", "pct": pct })]
}

fn extend_effect(ticks: u32, max_ticks: u32) -> Vec<Value> {
    vec![json!({ "type": "harvest_extend", "ticks": ticks, "max_ticks": max_ticks })]
}

fn run_state(r: &mut Rig, ticks: u16) {
    st(&mut r.e).players[ME].combat.giant_trigger = ticks;
}

fn count(r: &mut Rig) -> (u16, u16) {
    let c = &st(&mut r.e).players[ME].combat;
    (c.giant_trigger, c.harvest_extended)
}

/// One smash kill by player 0 with `foes` foes at 1 hit point.
fn kill(setup: &Setup, foes: usize, state: Option<u16>) -> Rig {
    let mut r = arena(setup, 1, &vec![1; foes], 5);
    if let Some(t) = state {
        run_state(&mut r, t);
    }
    r.smash_kill();
    r
}

#[test]
fn s1_the_heal_factor() {
    let s = setup(heal_effect(150));
    let r = kill(&s, 1, Some(400));
    assert_eq!(heals(&r), [75]);
    let mut r = kill(&s, 1, Some(400));
    assert_eq!(hp_of(&mut r, 0), 575);
    // No trigger running: the plain heal.
    let r = kill(&s, 1, None);
    assert_eq!(heals(&r), [50]);
    // A trigger that names no factor.
    let r = kill(&setup(extend_effect(12, 300)), 1, Some(400));
    assert_eq!(heals(&r), [50]);
}

#[test]
fn s2_one_truncation_and_no_key() {
    let s = setup(heal_effect(150));
    let mut r = arena(&s, 1, &[1], 5);
    {
        let p = &mut st(&mut r.e).players[ME];
        (p.max_hp, p.hp) = (99, 50);
    }
    run_state(&mut r, 400);
    r.smash_kill();
    assert_eq!(heals(&r), [7]);
    let mut r = arena(&s, 1, &[1], 0);
    run_state(&mut r, 400);
    r.smash_kill();
    assert!(heals(&r).is_empty());
    assert_eq!(fills(&r, 0), [(5, 5, false)]);
}

#[test]
fn s3_the_cap_and_the_downed() {
    let s = setup([heal_effect(150), extend_effect(12, 300)].concat());
    let mut r = arena(&s, 1, &[1], 5);
    st(&mut r.e).players[ME].hp = 990;
    run_state(&mut r, 400);
    r.smash_kill();
    assert_eq!(heals(&r), [10]);
    assert_eq!(hp_of(&mut r, 0), 1_000);
}

#[test]
fn s4_the_extension() {
    let s = setup(extend_effect(12, 300));
    let mut plain = arena(&s, 1, &[1], 5);
    run_state(&mut plain, 400);
    let mut r = arena(&setup(heal_effect(150)), 1, &[1], 5);
    run_state(&mut r, 400);
    plain.smash_kill();
    r.smash_kill();
    let (left_plain, ext_plain) = count(&mut plain);
    let (left_none, ext_none) = count(&mut r);
    assert_eq!((ext_plain, ext_none), (12, 0));
    assert_eq!(left_plain, left_none + 12);
    // A second soul: 24.
    let mut r = arena(&s, 1, &[1, 1], 5);
    run_state(&mut r, 400);
    r.smash_kill();
    assert_eq!(count(&mut r).1, 24);
}

#[test]
fn s5_the_ceiling() {
    let s = setup(extend_effect(12, 30));
    let mut r = arena(&s, 1, &[1, 1, 1, 1], 5);
    run_state(&mut r, 500);
    r.smash_kill();
    // Four souls, 12 + 12 + 6 + 0.
    assert_eq!(count(&mut r).1, 30);
    // The count never passes the codec bound.
    let s = setup(extend_effect(12, 300));
    let mut r = arena(&s, 1, &[1], 5);
    run_state(&mut r, crate::limits::MAX_TRIGGER_TICKS - 5);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    crate::sim::player::trigger_extend(world, state, ME);
    assert_eq!(count(&mut r), (crate::limits::MAX_TRIGGER_TICKS, 5));
}

#[test]
fn s6_only_while_it_runs() {
    let s = setup(extend_effect(12, 300));
    let mut r = kill(&s, 1, None);
    assert_eq!(count(&mut r), (0, 0));
    let mut r = kill(&setup(heal_effect(150)), 1, Some(400));
    assert_eq!(count(&mut r).1, 0);
}

#[test]
fn s7_the_counters_reset() {
    let s = setup(extend_effect(12, 300));
    // The invariant over a script: the extension never outlives the count.
    let mut r = arena(&s, 1, &[1, 1, 1], 5);
    run_state(&mut r, 20);
    for t in 0..900 {
        r.tick_keep(
            &[0],
            if t == 0 {
                press(true)
            } else {
                Input::default()
            },
        );
        let (left, ext) = count(&mut r);
        assert!(ext == 0 || left > 0, "tick {t}: {left} {ext}");
    }
    assert_eq!(count(&mut r), (0, 0));
}

#[test]
fn s8_one_soul_order_and_no_event() {
    let order = |r: &Rig| -> Vec<&'static str> {
        r.log
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Died { .. } => Some("died"),
                DomainEvent::GaugeFilled { .. } => Some("fill"),
                DomainEvent::Healed { .. } => Some("heal"),
                _ => None,
            })
            .collect()
    };
    let a = kill(
        &setup([heal_effect(150), extend_effect(12, 300)].concat()),
        1,
        Some(400),
    );
    let b = kill(&setup(heal_effect(150)), 1, Some(400));
    assert_eq!(order(&a), ["died", "heal", "fill"]);
    assert_eq!(order(&a), order(&b));
    assert_eq!(a.log.len(), b.log.len());
    let _ = (MAX, bar_of, deaths);
}

// ---- The counter start and the counter-kill harvest ----

/// A style with a counter bonus (window 30, `counter_fx` its effects) and a giant trigger of 300
/// ticks starting from `start`, naming `trigger_fx`, plus `extra` kinds.
fn counter_setup(
    start: &str,
    trigger_fx: Vec<Value>,
    counter_fx: Vec<Value>,
    extra: Vec<Value>,
) -> Setup {
    let mut kinds = vec![
        json!({ "type": "counter_bonus", "window_ticks": 30, "effects": counter_fx }),
        json!({ "type": "giant_trigger", "ticks": 300, "start": start, "effects": trigger_fx }),
    ];
    kinds.extend(extra);
    Setup::new(kinds).smash_effect(Value::Null).unchecked()
}

/// A trigger needs one effect: super armour changes nothing these tests read.
fn armour() -> Vec<Value> {
    vec![json!({ "type": "super_armour" })]
}

fn range_fx() -> Vec<Value> {
    vec![json!({ "type": "range_pct", "pct": 100 })]
}

fn damage_fx(harvest: bool) -> Vec<Value> {
    let mut fx = vec![json!({ "type": "damage_pct", "pct": 100 })];
    if harvest {
        fx.push(json!({ "type": "harvest_on_kill" }));
    }
    fx
}

/// Opens the counter window and presses the dash branch's first step at once.
fn take(r: &mut Rig, smash: bool) {
    let c = &mut st(&mut r.e).players[ME];
    c.combat.counter_window = 30;
    c.combo.dash_strike_left = 1_000;
    r.tick_keep(&[0], press(smash));
}

fn started(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::TriggerStarted { ticks, .. } => Some(*ticks),
            _ => None,
        })
        .collect()
}

/// The farthest foe (px ahead) the taken counter's first step reaches.
fn reach_of(setup: &Setup) -> i32 {
    let mut best = 0;
    for d in (8..400).step_by(4) {
        let mut r = rig(setup, 1);
        r.at = vec![d];
        let c = &mut st(&mut r.e).players[ME];
        c.combat.counter_window = 30;
        c.combo.dash_strike_left = 1_000;
        r.tick(press(false));
        r.idle(30);
        if r.dealt > 0 {
            best = d;
        }
    }
    best
}

#[test]
fn c1_the_counter_starts_the_state() {
    let s = counter_setup("counter", range_fx(), damage_fx(false), vec![]);
    let mut r = arena(&s, 1, &[MAX], 5);
    take(&mut r, false);
    assert_eq!(started(&r), [300]);
    assert!(matches!(count(&mut r).0, 299 | 300));
    // An ordinary combo press, and a press after the window: none.
    let mut r = arena(&s, 1, &[MAX], 5);
    r.tick_keep(&[0], press(false));
    assert!(started(&r).is_empty());
    let mut r = arena(&s, 1, &[MAX], 5);
    let c = &mut st(&mut r.e).players[ME];
    (c.combat.counter_window, c.combo.dash_strike_left) = (0, 1_000);
    r.tick_keep(&[0], press(false));
    assert!(started(&r).is_empty());
}

#[test]
fn c2_the_counters_own_step_carries_the_state() {
    let with = reach_of(&counter_setup(
        "counter",
        range_fx(),
        damage_fx(false),
        vec![],
    ));
    // The same trigger, started by the full gauge: the counter does not start it.
    let without = reach_of(&counter_setup(
        "full_gauge",
        range_fx(),
        damage_fx(false),
        vec![],
    ));
    assert!(with > without, "{with} vs {without}");
}

#[test]
fn c3_a_second_counter_restarts() {
    let s = counter_setup("counter", extend_effect(12, 300), damage_fx(false), vec![]);
    let mut r = arena(&s, 1, &[MAX], 5);
    run_state(&mut r, 100);
    st(&mut r.e).players[ME].combat.harvest_extended = 7;
    take(&mut r, false);
    assert!(matches!(count(&mut r), (299 | 300, 0)));
    assert_eq!(started(&r), [300]);
}

#[test]
fn c4_the_source_is_exclusive() {
    let s = counter_setup("full_gauge", range_fx(), damage_fx(false), vec![]);
    let mut r = arena(&s, 1, &[MAX], 5);
    take(&mut r, false);
    assert!(started(&r).is_empty());
    // A counter-start trigger on a style that also names a full-smash gauge: the slam starts
    // nothing.
    let s = counter_setup("counter", range_fx(), damage_fx(false), vec![soul_gauge(5)]);
    let mut r = arena(&s, 1, &[MAX], 5);
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    r.play_keep(&[0], "B", 10);
    assert!(started(&r).is_empty());
    assert_eq!(count(&mut r).0, 0);
}

fn soul_events(r: &Rig) -> (Vec<(u32, u32, bool)>, Vec<u32>) {
    (fills(r, 0), heals(r))
}

#[test]
fn c5_the_counter_kill_harvests() {
    let gauge = vec![soul_gauge(5)];
    let s = counter_setup("full_gauge", armour(), damage_fx(true), gauge.clone());
    let mut r = arena(&s, 1, &[1], 5);
    take(&mut r, false);
    for _ in 0..10 {
        r.tick_keep(&[0], Input::default());
    }
    assert_eq!(deaths(&r), 1);
    assert_eq!(soul_events(&r), (vec![(5, 5, false)], vec![50]));
    // The same kill by an ordinary step: none.
    let mut r = arena(&s, 1, &[1], 5);
    r.play_keep(&[0], "A", 10);
    assert_eq!(deaths(&r), 1);
    assert_eq!(soul_events(&r), (vec![], vec![]));
    // The same counter without the effect: none.
    let s = counter_setup("full_gauge", armour(), damage_fx(false), gauge);
    let mut r = arena(&s, 1, &[1], 5);
    take(&mut r, false);
    for _ in 0..10 {
        r.tick_keep(&[0], Input::default());
    }
    assert_eq!(deaths(&r), 1);
    assert_eq!(soul_events(&r), (vec![], vec![]));
}

#[test]
fn c6_only_the_counters_step() {
    let s = counter_setup("full_gauge", armour(), damage_fx(true), vec![soul_gauge(5)]);
    // The step after the counter's: its kill harvests nothing.
    let mut r = arena(&s, 1, &[MAX], 5);
    take(&mut r, false);
    for _ in 0..60 {
        r.tick_keep(&[0], Input::default());
    }
    r.hps = vec![1];
    r.play_keep(&[0], "A", 10);
    assert_eq!(deaths(&r), 1);
    assert_eq!(soul_events(&r), (vec![], vec![]));
}

#[test]
fn c7_one_soul_a_kill() {
    // A counter step that is also a harvest smash: one soul a kill, not two.
    let s = counter_setup(
        "full_gauge",
        armour(),
        damage_fx(true),
        vec![soul_gauge(5), harvest()],
    );
    let mut r = arena(&s, 1, &[1], 5);
    take(&mut r, true);
    for _ in 0..10 {
        r.tick_keep(&[0], Input::default());
    }
    assert_eq!(deaths(&r), 1);
    assert_eq!(heals(&r), [50]);
    // Two foes killed by the swing: two souls.
    let s = counter_setup("full_gauge", armour(), damage_fx(true), vec![soul_gauge(5)]);
    let mut r = arena(&s, 1, &[1, 1], 5);
    take(&mut r, false);
    for _ in 0..10 {
        r.tick_keep(&[0], Input::default());
    }
    assert_eq!(deaths(&r), 2);
    assert_eq!(heals(&r), [50, 50]);
}

#[test]
fn c8_which_enemies() {
    let s = counter_setup("full_gauge", armour(), damage_fx(true), vec![soul_gauge(5)]);
    let mut r = arena(&s, 1, &[1], 5);
    make_elite(&mut r, 0);
    take(&mut r, false);
    for _ in 0..10 {
        r.tick_keep(&[0], Input::default());
    }
    assert_eq!(fills(&r, 0), [(5, 5, false)], "an elite");
    for part in [false, true] {
        let mut r = boss_rig(&s, 24, 1, 0, 0);
        r.boss.as_mut().expect("a boss").part = part;
        set_heal_for(&mut r);
        r.tick_keep(&[0], Input::default());
        r.boss = None;
        let b = st(&mut r.e).boss.as_mut().expect("a boss");
        b.hp = 1;
        b.parts[0].hp = 1;
        take(&mut r, false);
        for _ in 0..20 {
            r.tick_keep(&[0], Input::default());
        }
        assert!(
            fills(&r, 0).is_empty() && heals(&r).is_empty(),
            "part {part}"
        );
    }
}

fn set_heal_for(r: &mut Rig) {
    super::harvest_tests::set_heal(r, 5);
}

#[test]
fn c9_the_reaper_loop() {
    let both = [heal_effect(150), extend_effect(12, 300)].concat();
    let loop_run = |trigger_fx: Vec<Value>| {
        let s = counter_setup("counter", trigger_fx, damage_fx(true), vec![soul_gauge(5)]);
        let mut r = arena(&s, 1, &[1], 5);
        take(&mut r, false);
        for _ in 0..10 {
            r.tick_keep(&[0], Input::default());
        }
        r
    };
    let mut on = loop_run(both);
    let mut off = loop_run(vec![json!({ "type": "range_pct", "pct": 10 })]);
    assert_eq!(started(&on), [300]);
    assert_eq!(heals(&on), [75]);
    assert_eq!(heals(&off), [50]);
    assert_eq!(count(&mut on).1, 12);
    assert_eq!(count(&mut off).1, 0);
    assert_eq!(count(&mut on).0, count(&mut off).0 + 12);
}

// ---- The speed ----

fn speed_setup(effects: Vec<Value>) -> Setup {
    Setup::new(vec![
        json!({ "type": "giant_trigger", "ticks": 600, "effects": effects }),
    ])
    .unchecked()
}

fn speed_fx(pct: u32) -> Vec<Value> {
    vec![json!({ "type": "speed_pct", "pct": pct })]
}

/// The ticks each of `players` runs its first step after all press the main button together,
/// counted from the press; `before` runs after the press tick (a state starting mid-step).
fn step_lens(r: &mut Rig, players: &[u8], before: impl FnOnce(&mut Rig)) -> Vec<u32> {
    r.tick_who(players, press(false));
    before(r);
    let mut lens = vec![0; players.len()];
    let mut done = vec![false; players.len()];
    for t in 1..300u32 {
        for (k, &p) in players.iter().enumerate() {
            if !done[k] && !st(&mut r.e).players[slot(p)].combo.running {
                done[k] = true;
                lens[k] = t;
            }
        }
        if done.iter().all(|d| *d) {
            break;
        }
        r.tick_who(players, Input::default());
    }
    assert!(done.iter().all(|d| *d), "every step ends");
    lens
}

fn len_in_state(setup: &Setup, state: bool) -> u32 {
    let mut r = rig(setup, 1);
    if state {
        run_state(&mut r, 600);
    }
    step_lens(&mut r, &[0], |_| {})[0]
}

#[test]
fn p1_the_speed() {
    let plain = len_in_state(&speed_setup(speed_fx(20)), false);
    let fast = len_in_state(&speed_setup(speed_fx(20)), true);
    let faster = len_in_state(&speed_setup(speed_fx(60)), true);
    assert!(fast < plain, "{fast} vs {plain}");
    assert!(faster < fast, "{faster} vs {fast}");
    // A step already running keeps its speed.
    let mut r = rig(&speed_setup(speed_fx(20)), 1);
    let kept = step_lens(&mut r, &[0], |r| run_state(r, 600))[0];
    assert_eq!(kept, plain);
    // After the state ends the next step is at the base speed.
    let mut r = rig(&speed_setup(speed_fx(20)), 1);
    run_state(&mut r, 1);
    r.idle(2);
    assert_eq!(count(&mut r).0, 0);
    r.reset_combo();
    assert_eq!(step_lens(&mut r, &[0], |_| {})[0], plain);
}

#[test]
fn p2_the_sum_and_the_cap() {
    let at = |pct: u32, cap: u32| {
        let mut r = rig(&speed_setup(speed_fx(pct)), 1);
        st(&mut r.e).max_attack_speed_pct = cap;
        run_state(&mut r, 600);
        step_lens(&mut r, &[0], |_| {})[0]
    };
    // Held to the run's cap: 90 under a cap of 50 is 50.
    assert_eq!(at(90, 50), at(50, 500));
    assert!(at(90, 500) < at(90, 50));
}

#[test]
fn p3_no_trigger_no_change() {
    let plain = len_in_state(&Setup::new(vec![]).unchecked(), false);
    assert_eq!(len_in_state(&Setup::new(vec![]).unchecked(), true), plain);
    // A trigger that names no speed.
    assert_eq!(len_in_state(&speed_setup(armour()), true), plain);
}

#[test]
fn p4_per_player() {
    let mut r = rig_party(&speed_setup(speed_fx(40)), 1, 2);
    st(&mut r.e).players[slot(0)].combat.giant_trigger = 600;
    let lens = step_lens(&mut r, &[0, 1], |_| {});
    assert!(lens[0] < lens[1], "{lens:?}");
}

// ---- The state's own rally ----

use crate::rules::Rally;

fn own_rally(add: u32, ticks: u32, regain: u32) -> Vec<Value> {
    vec![json!({ "type": "rally", "add_pct": add, "ticks": ticks, "regain_pct": regain })]
}

fn rally_setup(effects: Vec<Value>) -> Setup {
    Setup::new(vec![
        json!({ "type": "giant_trigger", "ticks": 600, "effects": effects }),
    ])
    .unchecked()
}

fn rules_rally(r: &mut Rig, pct: u8, ticks: u16, regain_pct: u32) {
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).tuning.rally = Some(Rally {
        pct,
        ticks,
        regain_pct,
    });
}

/// A hit of `damage` on player `i`, as the hit pass reports it: the hit points it took.
fn hurt(r: &mut Rig, i: u8, damage: u32) -> u32 {
    use crate::sim::{Blame, Culprit, Shot, hurt_player};
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let before = state.players[slot(i)].hp;
    let shot = Shot {
        at: state.players[slot(i)].at,
        owner: EntityId(99),
        friendly: false,
        damage,
        damage_type: None,
        breaks_charge: false,
        smash: None,
        combo: false,
        rune: None,
        chain: false,
        dot: false,
    };
    let by = Blame {
        kind: crate::event::HitKind::Attack,
        by: Culprit::Run(crate::sim::world::AttackIndex(0)),
    };
    let mut events = Vec::new();
    hurt_player(world, state, slot(i), shot, by, &mut events);
    let after = state.players[slot(i)].hp;
    for e in events {
        r.log.push((r.ticks, e));
    }
    before - after
}

fn rally_of(r: &mut Rig, i: u8) -> (u32, u16) {
    let c = &st(&mut r.e).players[slot(i)].combat;
    (c.rally, c.rally_ticks)
}

fn gained(r: &Rig) -> usize {
    r.log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::RallyGained { .. }))
        .count()
}

#[test]
fn r1_the_states_rally_replaces_the_rules() {
    let s = rally_setup(own_rally(50, 180, 100));
    let mut r = arena(&s, 1, &[MAX], 5);
    run_state(&mut r, 600);
    let lost = hurt(&mut r, 0, 100);
    assert!(lost > 0);
    assert_eq!(rally_of(&mut r, 0), (lost * 50 / 100, 180));
    assert_eq!(gained(&r), 1);
    // Outside the state the same hit leaves none.
    let mut r = arena(&s, 1, &[MAX], 5);
    hurt(&mut r, 0, 100);
    assert_eq!(rally_of(&mut r, 0), (0, 0));
    assert_eq!(gained(&r), 0);
    // A combo hit inside the state wins back its damage.
    let mut r = arena(&s, 1, &[MAX], 5);
    run_state(&mut r, 600);
    {
        let c = &mut st(&mut r.e).players[ME];
        c.max_hp = 1_000_000;
        c.hp = 500;
        c.combat.rally = 900_000;
        c.combat.rally_ticks = 180;
    }
    r.play_keep(&[0], "A", 10);
    let won: u32 = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::RallyWon { amount, .. } => Some(*amount),
            _ => None,
        })
        .sum();
    assert!(won > 0, "a combo hit won rally back inside the state");
}

#[test]
fn r2_the_numbers_swap_while_it_runs() {
    let s = rally_setup(own_rally(50, 180, 100));
    let mut inside = arena(&s, 1, &[MAX], 5);
    rules_rally(&mut inside, 20, 300, 50);
    run_state(&mut inside, 600);
    let lost = hurt(&mut inside, 0, 100);
    assert_eq!(rally_of(&mut inside, 0), (lost * 50 / 100, 180));
    let mut outside = arena(&s, 1, &[MAX], 5);
    rules_rally(&mut outside, 20, 300, 50);
    let lost = hurt(&mut outside, 0, 100);
    assert_eq!(rally_of(&mut outside, 0), (lost * 20 / 100, 300));
    // A rally taken inside keeps its own clock after the state ends.
    run_state(&mut inside, 1);
    for _ in 0..5 {
        inside.tick_keep(&[0], Input::default());
    }
    let (held, ticks) = rally_of(&mut inside, 0);
    assert!(held > 0, "the state's rally outlives the state");
    assert!(
        (170..180).contains(&ticks),
        "counting down on its own clock: {ticks}"
    );
}

#[test]
fn r3_rally_pct_still_scales_the_rules() {
    let s = rally_setup(vec![json!({ "type": "rally_pct", "pct": 200 })]);
    let mut inside = arena(&s, 1, &[MAX], 5);
    rules_rally(&mut inside, 20, 300, 50);
    run_state(&mut inside, 600);
    let lost = hurt(&mut inside, 0, 100);
    assert_eq!(rally_of(&mut inside, 0).0, lost * 40 / 100);
    let mut outside = arena(&s, 1, &[MAX], 5);
    rules_rally(&mut outside, 20, 300, 50);
    let lost = hurt(&mut outside, 0, 100);
    assert_eq!(rally_of(&mut outside, 0).0, lost * 20 / 100);
}

#[test]
fn r4_the_cap() {
    let s = rally_setup(own_rally(100, 180, 100));
    let mut r = arena(&s, 1, &[MAX], 5);
    run_state(&mut r, 600);
    hurt(&mut r, 0, 200);
    st(&mut r.e).players[ME].hp = 900;
    hurt(&mut r, 0, 10);
    let c = &st(&mut r.e).players[ME];
    assert!(c.combat.rally <= c.max_hp - c.hp);
    assert!(c.combat.rally > 0);
}

#[test]
fn r5_a_down_lapses_the_rally_and_ends_the_state() {
    let s = rally_setup(own_rally(100, 180, 100));
    let mut r = arena(&s, 2, &[MAX], 5);
    run_state(&mut r, 600);
    hurt(&mut r, 0, 200);
    assert!(rally_of(&mut r, 0).0 > 0);
    hurt(&mut r, 0, 1_000_000);
    r.tick_keep(&[1], Input::default());
    assert_eq!(rally_of(&mut r, 0), (0, 0));
    assert_eq!(count(&mut r), (0, 0));
}

#[test]
fn r6_the_flag() {
    let world =
        crate::sim::World::for_test(crate::run_content::RunContent::bundled().trial().clone());
    assert!(!world.has_rally());
    assert!(!world.has_harvest_on_kill);
    let mut r = arena(&rally_setup(own_rally(50, 180, 100)), 1, &[], 5);
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(world.tuning.rally.is_none() && world.has_rally());
    let mut r = arena(&rally_setup(armour()), 1, &[], 5);
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_rally());
}

#[test]
fn r7_the_view() {
    let s = rally_setup(own_rally(50, 180, 100));
    let mut r = arena(&s, 1, &[MAX], 5);
    assert!(r.e.snapshot().players[0].rally.is_none());
    run_state(&mut r, 600);
    hurt(&mut r, 0, 100);
    r.tick_keep(&[0], Input::default());
    assert!(r.e.snapshot().players[0].rally.is_some());
}

#[test]
fn r8_each_player() {
    let s = rally_setup(own_rally(50, 180, 100));
    let mut r = arena(&s, 2, &[MAX], 5);
    run_state(&mut r, 600);
    hurt(&mut r, 0, 100);
    hurt(&mut r, 1, 100);
    assert!(rally_of(&mut r, 0).0 > 0);
    assert_eq!(rally_of(&mut r, 1), (0, 0));
}

#[test]
fn s9_a_style_change_zeroes_the_extension() {
    use crate::input::EquipAction;
    let mut s = setup(extend_effect(12, 300));
    s.second = Some(vec![]);
    let mut r = arena(&s, 1, &[MAX], 5);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).stage.try_styles = true;
    state
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("a gauge")
        .level = 99;
    let c = &mut state.players[ME].combat;
    (c.giant_trigger, c.harvest_extended) = (100, 12);
    r.e.act(ME, EquipAction::TreePick { option: 1 })
        .expect("a style pick");
    assert_eq!(count(&mut r), (0, 0));
}

// ---- No state, no rng, savepoint ----

/// Every name of the reaper form on one style: a counter starts a state that speeds, extends,
/// rallies and heals more, and a counter kill harvests.
fn all_names() -> Setup {
    let trigger = [
        speed_fx(20),
        extend_effect(12, 300),
        own_rally(50, 180, 100),
        heal_effect(150),
    ]
    .concat();
    counter_setup("counter", trigger, damage_fx(true), vec![soul_gauge(5)])
}

/// The same style with none of the six names: the full-gauge start and no effect they add.
fn no_names() -> Setup {
    counter_setup(
        "full_gauge",
        armour(),
        damage_fx(false),
        vec![soul_gauge(5)],
    )
}

fn reaper_script(setup: &Setup) -> Rig {
    let mut r = arena(setup, 1, &[1, MAX], 5);
    take(&mut r, false);
    for _ in 0..600 {
        if r.depth() == 0 && !st(&mut r.e).players[ME].combo.running {
            break;
        }
        r.tick_keep(&[0], Input::default());
    }
    r.play_keep(&[0], "B", 30);
    r
}

#[test]
fn d1_no_state_no_rng_savepoint() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 19);
    let s = all_names();
    // A savepoint after an extension, and one after a counter start.
    let mut after_start = arena(&s, 1, &[MAX], 5);
    take(&mut after_start, false);
    assert_eq!(started(&after_start), [300]);
    let mut after_extension = arena(&s, 1, &[1], 5);
    take(&mut after_extension, false);
    for _ in 0..10 {
        after_extension.tick_keep(&[0], Input::default());
    }
    assert!(
        count(&mut after_extension).1 > 0,
        "a soul extended the state"
    );
    for mut a in [after_start, after_extension] {
        let mut b = restored_rig(&a, &s);
        super::harvest_tests::set_heal(&mut b, 5);
        b.hps = a.hps.clone();
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "restored");
        for tick in 0..40 {
            a.tick_keep(&[0], Input::default());
            b.tick_keep(&[0], Input::default());
            assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
        }
    }
    // The four rng streams are those of the script with the names unnamed.
    let mut named = reaper_script(&s);
    let mut none = reaper_script(&no_names());
    assert_eq!(
        format!("{:?}", st(&mut named.e).rng),
        format!("{:?}", st(&mut none.e).rng)
    );
}
