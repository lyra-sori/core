//! The size stacks and the normal pull (ADR-SIM-9 points 3 to 5), and the step reset they rely
//! on. Like `gauge_fill_tests`, the tests patch the bundled pack's Sword and stand the enemies
//! ahead of the player at chosen distances. Every number is a test value.
//! "Stacks" is `(size_stacks, size_ticks)`.

use super::state::{PlayerIdx, State};
use crate::engine::{Engine, Run};
use crate::input::Input;
use crate::pack::Pack;
use crate::run_setup::RunSetup;
use serde_json::Value;

const ME: PlayerIdx = PlayerIdx::SOLO;

/// The Sword's pack with its first style stripped of the gauge and the spirit: a style that
/// names neither, so `has_gauge` and `has_spirit` are off for the whole pack.
fn gaugeless_pack() -> Pack {
    let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
    strip(&mut v["expertise"]);
    Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the test pack")
}

/// Every `kinds` list in the expertise loses its gauge and spirit entries.
fn strip(v: &mut Value) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if k == "kinds" {
                    if let Some(a) = x.as_array_mut() {
                        a.retain(|k| k["type"] != "gauge" && k["type"] != "spirit");
                    }
                }
                strip(x);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(strip),
        _ => {}
    }
}

fn st(e: &mut Engine) -> &mut State {
    match e.run_mut() {
        Run::V2 { state, .. } => state,
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn start(pack: &Pack) -> Engine {
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_122,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), 1).expect("a run");
    if let Some(g) = st(&mut e).players.career_mut(ME).expertise.as_mut() {
        g.style = Some(0);
    }
    e
}

fn press(e: &mut Engine, main: bool, smash: bool) {
    let i = Input {
        main,
        smash,
        ..Input::default()
    };
    e.step(&[i, Input::default(), Input::default()]);
}

// ---- T3a: the step reset needs no gauge ----

/// A style with no gauge still starts every step with the per-step state cleared: a hand-set
/// flag and owed rune fire are gone at the next step's start (the reset was behind `has_gauge`).
#[test]
fn a_step_start_clears_the_step_state_without_a_gauge() {
    let mut e = start(&gaugeless_pack());
    {
        let c = &mut st(&mut e).players[ME].combat;
        c.step_flags = 1;
        c.rune_fire_owed = 1;
        c.gauge_step_fill = 5;
    }
    press(&mut e, true, false);
    let c = &st(&mut e).players[ME].combat;
    assert_eq!(
        (c.step_flags, c.rune_fire_owed, c.gauge_step_fill),
        (0, 0, 0)
    );
}
