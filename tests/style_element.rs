//! The element cycle's allocations (T1b): a run whose weapon names the cycle allocates and frees
//! what the same run naming none does on every tick, and an idle tick allocates nothing. The
//! cycle's rule runs (the hashes differ); no state is added to the run.

use serde_json::{Value, json};
use stella_rain_core::input::Input;

fn attack() -> Value {
    json!({ "inline": [
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 30_000 } },
        { "kind": "recovery", "ticks": 2 }] })
}

fn stage(cycle: bool) -> stella_rain_core::stage::Stage {
    use crate::common::*;
    let node = || json!({ "attack": attack() });
    let mut inline = json!({ "combo": { "main": node(), "smash": node() },
        "window_ticks": 30, "assist_range": 0, "dash_strike_ticks": 30 });
    if cycle {
        inline["element_cycle"] = json!({ "elements": ["pyro", "hydro", "electro", "cryo"] });
    }
    let e = enemy(1_000_000, hold(START_X, START_Y - 12_000), json!([]));
    let mut stage = armed(
        stage_full(
            18_000,
            Some(far_boss()),
            vec![wave(1, 1, 0, e, START_X, START_Y - 12_000)],
            vec![],
        ),
        json!({ "inline": inline }),
    );
    stage.sim_version = 2;
    stage
}

/// The allocation counts and the state hash of every tick of a script of A, B, AB and B presses,
/// each 40 ticks apart.
fn play(cycle: bool) -> Vec<(String, u64)> {
    let mut e = crate::common::engine(&stage(cycle));
    let mut out = Vec::new();
    let mut tick = |e: &mut stella_rain_core::engine::Engine, input: Input| {
        let counts = crate::alloc::counted3(|| {
            e.step(&[input, Input::default(), Input::default()]);
        });
        out.push((format!("{counts:?}"), e.state_hash()));
    };
    for _ in 0..80 {
        tick(&mut e, Input::default());
    }
    for presses in ["A", "B", "AB", "B"] {
        for p in presses.chars() {
            tick(
                &mut e,
                Input {
                    main: p == 'A',
                    smash: p == 'B',
                    ..Input::default()
                },
            );
            for _ in 0..40 {
                tick(&mut e, Input::default());
            }
        }
        for _ in 0..120 {
            tick(&mut e, Input::default());
        }
    }
    out
}

#[test]
fn a_weapon_naming_the_cycle_allocates_as_one_naming_none() {
    let _ = play(false);
    let none = play(false);
    let named = play(true);
    assert_eq!(none.len(), named.len());
    let first = none.iter().zip(&named).position(|(a, b)| a.0 != b.0);
    assert_eq!(
        first.map(|i| (i, &none[i].0, &named[i].0)),
        None,
        "the same allocations every tick"
    );
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let idle = &named[named.len() - 120..];
    assert!(
        idle.iter().all(|c| c.0 == zero),
        "an idle tick allocates nothing"
    );
    assert!(
        none.iter().zip(&named).any(|(a, b)| a.1 != b.1),
        "the rule ran: the hashes differ"
    );
}
