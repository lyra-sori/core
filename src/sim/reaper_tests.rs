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
