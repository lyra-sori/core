//! The songs' allocation twin (ADR-SIM-5 point 9, T1b): a run whose base tree names songs and
//! whose style names a gauge with `per_song`, played through the three song paths, allocates and
//! frees what the same run naming none does on every tick, and an idle tick allocates nothing.
//! Test code only: the numbers are test values.

use crate::style_recorder_kinds_b::{
    engine_with, gauge_with, hammer_expertise, songs, weapons_with,
};
use serde_json::Value;
use stella_rain_core::id::PlayerIdx;
use stella_rain_core::input::{EquipAction, Input};
use stella_rain_core::pack::Pack;
use stella_rain_core::rules::Rules;
use stella_rain_core::version::Versions;
use stella_rain_core::weapons::Weapons;

fn press(smash: bool) -> Input {
    Input {
        main: !smash,
        smash,
        ..Input::default()
    }
}

#[test]
fn a_run_playing_the_three_songs_allocates_as_one_naming_none() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let rules = || Rules::parse(pack["rules"].to_string().as_bytes(), Versions::CURRENT).unwrap();
    let run = |per_song: Option<u32>, songs: Option<Value>| {
        let weapons = Weapons::parse(
            weapons_with(songs).to_string().as_bytes(),
            Versions::CURRENT,
        )
        .expect("the weapons");
        let mut e = engine_with(
            hammer_expertise(vec![gauge_with(per_song)]),
            weapons,
            rules(),
        );
        e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
            .expect("a pick");
        let mut seen = Vec::new();
        let mut hashes = Vec::new();
        let mut tick = |e: &mut stella_rain_core::engine::Engine, input: Input| {
            let counts = crate::alloc::counted3(|| {
                e.step(&[input, Input::default(), Input::default()]);
            });
            seen.push(format!("{counts:?}"));
            hashes.push(e.state_hash());
        };
        for _ in 0..80 {
            tick(&mut e, Input::default());
        }
        for presses in ["AAB", "AAAB", "AAAAAB"] {
            for p in presses.chars() {
                tick(&mut e, press(p == 'B'));
                for _ in 0..20 {
                    tick(&mut e, Input::default());
                }
            }
            for _ in 0..200 {
                tick(&mut e, Input::default());
            }
        }
        // The regen song's pulses run through the last idle ticks.
        for _ in 0..300 {
            tick(&mut e, Input::default());
        }
        (seen, hashes)
    };
    let (none_seen, none_hashes) = run(None, None);
    let (seen, hashes) = run(Some(5), Some(songs()));
    assert_ne!(hashes, none_hashes, "the songs ran");
    assert_eq!(seen, none_seen, "the same allocations every tick");
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let idle = &seen[seen.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
}
