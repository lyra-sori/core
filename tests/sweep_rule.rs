//! The crowd sweep as the engine plays it (ADR-SIM-9 points 3 and 4): a combo swing over a crowd
//! sets the sweep once when it has hit the rules' `sweep_min_enemies` distinct enemies, and the
//! next swing counts again from nothing. Without the key nothing is emitted.

use crate::common;

use common::*;
use serde_json::{Value, json};
use stella_rain_core::engine::Engine;
use stella_rain_core::event::DomainEvent;
use stella_rain_core::id::PlayerIdx;
use stella_rain_core::input::Input;
use stella_rain_core::rules::Rules;
use stella_rain_core::stage::Stage;
use stella_rain_core::version::Versions;

const TARGET_Y: i32 = START_Y - 12_000;
const CROWD: u16 = 20;
/// Ticks between presses: the step (two active, two recovery) is over.
const GAP: usize = 8;

fn attack() -> Value {
    json!({ "inline": [
        { "kind": "active", "ticks": 2, "damage": 1,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 30_000 } },
        { "kind": "recovery", "ticks": 2 }
    ] })
}

fn stage() -> Stage {
    let e = enemy(1_000_000, hold(START_X, TARGET_Y), json!([]));
    let weapon = json!({ "inline": { "combo": { "main": { "attack": attack() } },
                                     "window_ticks": 30, "assist_range": 0 } });
    let mut stage = armed(
        stage_full(
            18_000,
            Some(far_boss()),
            vec![wave(1, CROWD, 1, e, START_X, TARGET_Y)],
            vec![],
        ),
        weapon,
    );
    stage.sim_version = 2;
    stage
}

fn engine_with(key: Option<u32>) -> Engine {
    let mut rules: Value = dormant_rules_value();
    if let Some(n) = key {
        rules["sweep_min_enemies"] = json!(n);
    }
    let rules = Rules::parse(rules.to_string().as_bytes(), Versions::CURRENT).expect("rules");
    Engine::new_with(&stage(), &design_content().with_rules(rules)).expect("the stage")
}

fn step(e: &mut Engine, input: Input) -> Vec<DomainEvent> {
    e.step(&[input, Default::default(), Default::default()]);
    e.events().to_vec()
}

/// Presses A once, then lets the step play out; the sweep events of all those ticks.
fn press(e: &mut Engine) -> Vec<(PlayerIdx, u32)> {
    let mut out = Vec::new();
    let mut inputs = vec![Input {
        main: true,
        ..idle()
    }];
    inputs.extend(std::iter::repeat_n(idle(), GAP));
    for input in inputs {
        for ev in step(e, input) {
            if let DomainEvent::SweepSet { player, count } = ev {
                out.push((player, count));
            }
        }
    }
    out
}

fn warm(e: &mut Engine) {
    for _ in 0..40 {
        step(e, idle());
    }
}

#[test]
fn a_real_swing_over_a_crowd_sets_the_sweep_once_and_the_next_starts_again() {
    let mut e = engine_with(Some(3));
    warm(&mut e);
    let first = press(&mut e);
    assert_eq!(
        first,
        vec![(PlayerIdx::SOLO, u32::from(CROWD))],
        "one event, the exact count"
    );
    let second = press(&mut e);
    assert_eq!(
        second,
        vec![(PlayerIdx::SOLO, u32::from(CROWD))],
        "a new swing counts from nothing"
    );
}

#[test]
fn a_key_above_the_crowd_never_sets() {
    let mut e = engine_with(Some(u32::from(CROWD) + 1));
    warm(&mut e);
    assert!(press(&mut e).is_empty());
}

#[test]
fn without_the_key_the_swing_emits_nothing_and_moves_no_hash() {
    let mut a = engine_with(None);
    let mut b = engine_with(None);
    warm(&mut a);
    warm(&mut b);
    assert!(press(&mut a).is_empty());
    press(&mut b);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn the_same_inputs_hash_the_same_on_every_tick_with_the_key() {
    let mut a = engine_with(Some(3));
    let mut b = engine_with(Some(3));
    for t in 0..60 {
        let input = Input {
            main: t % 9 == 3,
            ..idle()
        };
        step(&mut a, input);
        step(&mut b, input);
        assert_eq!(a.state_hash(), b.state_hash(), "tick {t}");
    }
}
