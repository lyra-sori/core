//! The Staff's `crescendo` and `smash_linger` through the engine (ADR-SIM-9 points 5 to 7): a
//! Hammer run whose style names the kinds, played through the public API. The simulation rules are
//! pinned in `src/sim/starfall_tests.rs`; this file pins that a pack naming them runs them end to
//! end. Test code only: the numbers are test values.

use crate::style_staff_kinds_c::{alloc_engine, crescendo, hammer_expertise, linger};
use serde_json::{Value, json};
use stella_rain_core::event::DomainEvent;
use stella_rain_core::id::PlayerIdx;
use stella_rain_core::input::{EquipAction, Input};

const AAAAB: [&str; 5] = ["main", "main", "main", "main", "smash"];
const AAB: [&str; 3] = ["main", "main", "smash"];

/// The player's hits, each as `(tick, damage)`, of a run that takes the four tree points and
/// plays `presses`, each press 40 ticks apart, then idles 200 ticks.
fn hits_of(kinds: Vec<Value>, presses: &str) -> (Vec<(usize, u32)>, Vec<u64>) {
    let mut e = alloc_engine(hammer_expertise([kinds, vec![], vec![], vec![]]));
    for _ in 0..4 {
        e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
            .expect("a pick");
    }
    let (mut hits, mut hashes) = (Vec::new(), Vec::new());
    let mut tick = |e: &mut stella_rain_core::engine::Engine, input: Input| {
        e.step(&[input, Input::default(), Input::default()]);
        hashes.push(e.state_hash());
        let n = hashes.len();
        for ev in e.events() {
            if let DomainEvent::Hit {
                damage,
                player: Some(_),
                ..
            } = ev
            {
                hits.push((n, *damage));
            }
        }
    };
    for _ in 0..80 {
        tick(&mut e, Input::default());
    }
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
    for _ in 0..200 {
        tick(&mut e, Input::default());
    }
    (hits, hashes)
}

#[test]
fn a_listed_smash_leaves_an_area_that_pulses_four_times_through_the_engine() {
    let stars = || linger(json!([AAAAB]), 60, 15, 50);
    let (none, none_hashes) = hits_of(Vec::new(), "AAAAB");
    let (named, named_hashes) = hits_of(vec![stars()], "AAAAB");
    assert_eq!(
        named.len(),
        none.len() + 4,
        "the swing's hits and four pulses of the area"
    );
    let extra: Vec<u32> = named
        .iter()
        .filter(|h| !none.contains(h))
        .map(|h| h.1)
        .collect();
    assert_eq!(extra.len(), 4);
    assert!(extra.iter().all(|d| *d > 0), "each pulse deals damage");
    let ticks: Vec<usize> = named
        .iter()
        .filter(|h| !none.contains(h))
        .map(|h| h.0)
        .collect();
    assert_eq!(
        ticks.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>(),
        vec![15, 15, 15],
        "one pulse every 15 ticks"
    );
    // The hash first differs where the area opens, before its first pulse.
    let first = none_hashes
        .iter()
        .zip(&named_hashes)
        .position(|(a, b)| a != b)
        .expect("the hash moves");
    assert!(
        first + 1 < ticks[0],
        "the opening is before the first pulse"
    );
}

#[test]
fn a_smash_that_is_not_listed_leaves_the_run_as_it_was() {
    let stars = || linger(json!([AAAAB]), 60, 15, 50);
    let (none, none_hashes) = hits_of(Vec::new(), "AAB");
    let (named, named_hashes) = hits_of(vec![stars()], "AAB");
    assert!(none == named, "the same hits");
    assert_eq!(none_hashes, named_hashes, "the same hash every tick");
    assert_eq!(AAB.len(), 3);
}

#[test]
fn a_crescendo_with_a_hit_stop_alone_leaves_the_run_as_it_was() {
    let (none, none_hashes) = hits_of(Vec::new(), "AAAAB");
    let (named, named_hashes) = hits_of(vec![crescendo(0, 0, 0, 30)], "AAAAB");
    assert!(none == named, "the same hits");
    assert_eq!(none_hashes, named_hashes, "the same hash every tick");
}
