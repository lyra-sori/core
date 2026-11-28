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

/// Whether the taken counter's first step (a smash if `smash`) hits a foe `d` px ahead, with the
/// state already running `preset` ticks when it is `Some`.
fn counter_hits(setup: &Setup, d: i32, preset: Option<u16>) -> bool {
    let mut r = rig(setup, 1);
    r.at = vec![d];
    let c = &mut st(&mut r.e).players[ME];
    c.combat.counter_window = 30;
    c.combo.dash_strike_left = 1_000;
    if let Some(ticks) = preset {
        c.combat.giant_trigger = ticks;
    }
    r.tick(press(false));
    r.idle(30);
    r.dealt > 0
}

/// The farthest foe (px ahead) the taken counter's first step reaches. Foes from 40 px out are hit
/// up to that reach and none past it, so a binary search finds it to the pixel.
fn reach_of(setup: &Setup, preset: Option<u16>) -> i32 {
    let (mut lo, mut hi) = (40, 400);
    assert!(counter_hits(setup, lo, preset) && !counter_hits(setup, hi, preset));
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if counter_hits(setup, mid, preset) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// The damage the taken counter's smash step deals a foe in reach, with the state already running
/// `preset` ticks when it is `Some`.
fn counter_smash_damage(setup: &Setup, preset: Option<u16>) -> u64 {
    let mut r = rig(setup, 1);
    let c = &mut st(&mut r.e).players[ME];
    c.combat.counter_window = 30;
    c.combo.dash_strike_left = 1_000;
    if let Some(ticks) = preset {
        c.combat.giant_trigger = ticks;
    }
    r.tick(press(true));
    r.idle(60);
    r.dealt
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
    let fx = || {
        vec![
            json!({ "type": "range_pct", "pct": 100 }),
            json!({ "type": "smash_pct", "pct": 50 }),
        ]
    };
    let counter_start = counter_setup("counter", fx(), damage_fx(false), vec![]);
    let full_start = counter_setup("full_gauge", fx(), damage_fx(false), vec![]);
    // The counter starts the state at the take, so its own step is as wide as the step of a state
    // that was already running: the same reach to the pixel, wider than the plain step's.
    let plain = reach_of(&full_start, None);
    let started = reach_of(&counter_start, None);
    let running = reach_of(&full_start, Some(300));
    assert_eq!(
        started, running,
        "the counter's step carries the whole range"
    );
    assert!(started > plain, "{started} vs {plain}");
    // And it carries `smash_pct` the same way: the counter's own smash step deals what a running
    // state's deals, more than the plain step, by the state's 50 over the counter's own 100.
    let plain_damage = counter_smash_damage(&full_start, None);
    let started_damage = counter_smash_damage(&counter_start, None);
    let running_damage = counter_smash_damage(&full_start, Some(300));
    assert_eq!(started_damage, running_damage);
    assert!(plain_damage > 0);
    assert_eq!(
        started_damage,
        plain_damage * 250 / 200,
        "{started_damage} vs {plain_damage}"
    );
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
    // The counter's dash step runs 32 ticks (it ran 21) and its 36-tick window follows: 71 idle
    // ticks put the A press past the window as 60 did, leaving the same 5 ticks of margin.
    for _ in 0..71 {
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
    // The same 20 percent from the tempo's one stack is the same step, to the tick.
    assert_eq!(
        fast,
        len_with_tempo(20, 1, None),
        "equal to a 20 percent speed term"
    );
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
    // Held to the run's cap: 90 under a cap of 50 is a total of 50. The rig's level adds 9 percent
    // of attack speed (`style_speed_pct`), so the same total uncapped is 41 here, not 50 (50 here
    // is 59 in all; the 17-tick step rounded both to 12 ticks and hid it, the 26-tick one does not).
    assert_eq!(at(90, 50), at(41, 500));
    assert!(at(50, 500) < at(90, 50));
    assert!(at(90, 500) < at(90, 50));
    // It joins the tempo's term before the cap: 20 here and 20 there is 40 of either.
    assert_eq!(len_with_tempo(20, 1, Some(20)), len_with_tempo(40, 1, None));
    assert!(len_with_tempo(20, 1, Some(20)) < len_with_tempo(20, 1, None));
}

/// The first step's length with a tempo of `tempo_pct` percent a stack and `stacks` held, and the
/// giant trigger running with `trigger_pct` more when it is `Some`.
fn len_with_tempo(tempo_pct: u32, stacks: u8, trigger_pct: Option<u32>) -> u32 {
    let mut kinds = vec![json!({ "type": "combo_tempo_pct", "max_stacks": 5,
        "effects": [{ "type": "speed_pct", "pct": tempo_pct }] })];
    if let Some(pct) = trigger_pct {
        kinds.push(json!({ "type": "giant_trigger", "ticks": 600, "effects": speed_fx(pct) }));
    }
    let mut r = rig(&Setup::new(kinds).unchecked(), 1);
    st(&mut r.e).players[ME].combat.combo_tempo = stacks;
    if trigger_pct.is_some() {
        run_state(&mut r, 600);
    }
    step_lens(&mut r, &[0], |_| {})[0]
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
    let plain = len_in_state(&speed_setup(speed_fx(40)), false);
    assert_eq!(lens[1], plain, "the other player plays the plain step");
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

/// The damage of every hit the rig saw land on a foe (a hit on a player is not counted).
fn foe_hit_damages(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .collect()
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
    // Every combo hit won back its whole damage (the state's regain is 100 percent); the rules'
    // 50 would have won half of each.
    let dealt = foe_hit_damages(&r);
    assert!(!dealt.is_empty());
    assert_eq!(won, dealt.iter().sum::<u32>());
    let mut outside = arena(&rally_setup(own_rally(50, 180, 100)), 1, &[MAX], 5);
    rules_rally(&mut outside, 20, 300, 50);
    {
        let c = &mut st(&mut outside.e).players[ME];
        c.max_hp = 1_000_000;
        c.hp = 500;
        c.combat.rally = 900_000;
        c.combat.rally_ticks = 180;
    }
    outside.play_keep(&[0], "A", 10);
    let won_outside: u32 = outside
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::RallyWon { amount, .. } => Some(*amount),
            _ => None,
        })
        .sum();
    let want: u32 = foe_hit_damages(&outside).iter().map(|d| d * 50 / 100).sum();
    assert_eq!(won_outside, want, "outside the state the rules' 50 percent");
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
    // 200 held, 10 more taken, but only the 110 missing points can stay.
    let c = &st(&mut r.e).players[ME];
    assert_eq!((c.hp, c.max_hp - c.hp), (890, 110));
    assert_eq!(c.combat.rally, 110);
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

/// The script of the proof: a counter is taken and kills a foe, a hit is taken inside the state,
/// then the step plays out and a smash follows. With `named` the six paths run and are asserted
/// to have, so the comparison with the unnamed style is never vacuous; without it none ran.
fn reaper_script(setup: &Setup, named: bool) -> Rig {
    let mut r = arena(setup, 1, &[1, MAX], 5);
    take(&mut r, false);
    for _ in 0..10 {
        r.tick_keep(&[0], Input::default());
    }
    let lost = hurt(&mut r, 0, 100);
    assert!(lost > 0);
    if named {
        assert_eq!(started(&r), [300], "a counter start");
        assert_eq!(deaths(&r), 1, "the counter's step killed a foe");
        assert_eq!(
            heals(&r),
            [75],
            "a counter-kill soul healed with the factor"
        );
        assert_eq!(fills(&r, 0), [(5, 5, false)]);
        assert_eq!(count(&mut r).1, 12, "the soul extended the state");
        assert_eq!(
            rally_of(&mut r, 0),
            (lost * 50 / 100, 180),
            "the form's rally"
        );
    } else {
        assert!(started(&r).is_empty());
        assert_eq!(deaths(&r), 1);
        assert_eq!(heals(&r), [] as [u32; 0]);
        assert_eq!(count(&mut r), (0, 0));
        assert_eq!(rally_of(&mut r, 0), (0, 0));
    }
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
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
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
    let mut named = reaper_script(&s, true);
    let mut none = reaper_script(&no_names(), false);
    assert_eq!(
        format!("{:?}", st(&mut named.e).rng),
        format!("{:?}", st(&mut none.e).rng)
    );
}

// ---- Gaps the review found ----

/// A downed killer gets no heal, no fill and no extension, whatever the state's factor.
#[test]
fn a_downed_killer_gets_no_soul_under_the_reaper_form() {
    let s = setup([heal_effect(150), extend_effect(12, 300)].concat());
    let mut r = arena(&s, 1, &[MAX], 5);
    run_state(&mut r, 400);
    st(&mut r.e).players[ME].hp = 0;
    let mut events = Vec::new();
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    crate::sim::kills::raise_soul(world, state, ME, &mut events);
    assert!(events.is_empty(), "{events:?}");
    let p = &state.players[ME];
    assert_eq!((p.hp, p.combat.weapon_gauge), (0, 0));
    assert_eq!(
        (p.combat.giant_trigger, p.combat.harvest_extended),
        (400, 0)
    );
    // The same call for a player who is up heals, fills and extends.
    state.players[ME].hp = 500;
    crate::sim::kills::raise_soul(world, state, ME, &mut events);
    let p = &state.players[ME];
    assert_eq!((p.hp, p.combat.weapon_gauge), (575, 5));
    assert_eq!(
        (p.combat.giant_trigger, p.combat.harvest_extended),
        (412, 12)
    );
}

/// The extension is 0 after a down, whatever the state held.
#[test]
fn a_down_zeroes_the_extension() {
    let s = setup(extend_effect(12, 300));
    let mut r = arena(&s, 2, &[MAX], 5);
    run_state(&mut r, 400);
    st(&mut r.e).players[ME].combat.harvest_extended = 12;
    assert!(hurt(&mut r, 0, 1_000_000) > 0);
    r.tick_keep(&[1], Input::default());
    assert_eq!(count(&mut r), (0, 0));
}

/// A kill that is no combo swing of the player's own, made while the counter's mark is held, harvests
/// nothing: a rune's, a zone's, a companion's. The mark is held by hand every tick so only the
/// source's own gates keep the soul out.
fn marked_late_kill(area: bool, rune: bool, companion: bool) -> Rig {
    let kinds = vec![
        json!({ "type": "counter_bonus", "window_ticks": 30, "effects": damage_fx(true) }),
        soul_gauge(5),
    ];
    let mut s = Setup::new(kinds).smash_effect(Value::Null).unchecked();
    if area {
        s = s.attack("B", counter_area());
    }
    let mut r = arena(&s, 1, &[MAX], 5);
    if rune {
        st(&mut r.e).players[ME]
            .runes
            .push(crate::sim::state::HeldRune {
                rune: crate::rune::Rune::Explosion,
                cooldown_left: 0,
            });
    }
    let hold = |r: &mut Rig| st(&mut r.e).players[ME].combat.counter_bonus_step = 1;
    hold(&mut r);
    r.tick_keep(&[0], Input::default());
    hold(&mut r);
    r.tick_keep(&[0], press(true));
    if companion {
        let s = st(&mut r.e);
        let mut c = s.enemies[0].clone();
        c.id = EntityId(s.next_id);
        s.next_id += 1;
        s.runs[0].owner = c.id;
        s.companions.push(c);
        r.hps = vec![1];
    } else {
        let mut waited = 0;
        while foe_hit_damages(&r).is_empty() {
            hold(&mut r);
            r.tick_keep(&[0], Input::default());
            waited += 1;
            assert!(waited < 60, "the swing never landed");
        }
        r.hps = vec![1];
    }
    for _ in 0..90 {
        hold(&mut r);
        r.tick_keep(&[0], Input::default());
    }
    r
}

/// A smash whose box is too small to reach, with a lingering area that does.
fn counter_area() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
          "linger": { "anchor": "place", "ticks": 30, "rate_ticks": 5,
                      "shape": { "type": "circle", "radius": 38_400 }, "damage_pct": 50 },
          "hit_box": { "type": "circle", "radius": 12_000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 6 }] })
}

#[test]
fn c6_a_rune_a_zone_and_a_companion_harvest_nothing_through_the_counter() {
    // A rune's hit finishes the foe the swing left standing.
    let mut r = marked_late_kill(false, true, false);
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::Hit { rune: Some(_), .. })),
        "a rune hit landed"
    );
    assert_eq!(deaths(&r), 1, "the rune killed it");
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty(), "a rune");
    assert_eq!(hp_of(&mut r, 0), 500);
    // A lingering area's pulse finishes it.
    let mut r = marked_late_kill(true, false, false);
    assert_eq!(deaths(&r), 1, "the area killed it");
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty(), "a zone");
    assert_eq!(hp_of(&mut r, 0), 500);
    // A companion's swing finishes it.
    let mut r = marked_late_kill(false, false, true);
    assert_eq!(deaths(&r), 1, "the companion killed it");
    assert!(
        fills(&r, 0).is_empty() && heals(&r).is_empty(),
        "a companion"
    );
    assert_eq!(hp_of(&mut r, 0), 500);
}
