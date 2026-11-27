//! Pins what a choice does when it enters the step log (ADR-REPL-5, ADR-SIM-7): for corpus run
//! cases, the state hash, the number of events and the tick after each of the first equipment
//! actions (the run cases are equipment runs: no offer opens, so no PICKS step; each of the first
//! six ACTIONS steps takes the place of the first six picks the offers-era pins held). The
//! constants are what the blessed files compute (ADR-SIM-3).
use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::{case_content, runs_dir};
use stella_rain_core::run_replay::RunReplay;

type Pin = (u64, usize, u32);

/// The (hash, events, tick) after each of the first `take` ACTIONS steps of run case `name`.
fn after_commands(name: &str, take: usize) -> Vec<Pin> {
    let case = runs_dir().join(name);
    let content = case_content(&case).unwrap();
    let replay = RunReplay::from_bytes(&std::fs::read(case.join("run.replay")).unwrap()).unwrap();
    let mut engine = run_steps::start(&replay, &content);
    let mut seen = Vec::new();
    for step in RunSteps::of(&replay).steps() {
        if matches!(step, Step::Tick(_)) && seen.len() >= take {
            break;
        }
        run_steps::apply(&mut engine, step);
        if matches!(step, Step::Actions(_)) {
            seen.push((engine.state_hash(), engine.events().len(), engine.tick()));
        }
    }
    seen
}

/// The first six equipment actions of three run cases: the state hash, the events and the tick
/// after each. The hash column was re-pinned when the swing's hit record replaced `sweep_count`, and again for `step_flags`, and again
/// when the bundled rules named `sweep_min_enemies` (`easy` and `rainy` move, `elites` does not), and again for `FoeControl::exposed` (all three move), and again for a player's store dropping the content slots (all three move); the events and ticks are as they were.
/// All three runs moved again with the Sword's steps 1.5 times as long (`elites` also re-seeded): the bot's first
/// six actions come at other ticks, with other events, so all three columns changed.
/// The hash column moved again for the player's mode state and the knockdown window moving into
/// the status store (format 19), and for the run's `status_drops` counter (format 20); the events
/// and ticks columns are identical.
const PINS: [(&str, [Pin; 6]); 3] = [
    (
        "easy",
        [
            (993297415671094394, 0, 172),
            (7543353894415233824, 0, 202),
            (12134975451183009153, 0, 292),
            (15233943674239736869, 0, 322),
            (4971462962847837509, 0, 352),
            (2382749471184108398, 0, 382),
        ],
    ),
    (
        "elites",
        [
            (11115209003634066776, 0, 4508),
            (9851730233179521159, 0, 23048),
            (18003114545849832098, 0, 23378),
            (7854445487709646191, 0, 23408),
            (2054000442881117876, 0, 23438),
            (10246975911267460605, 0, 23798),
        ],
    ),
    (
        "rainy",
        [
            (14269115618713327287, 0, 232),
            (11456962941114242871, 0, 322),
            (6326970450583919495, 0, 382),
            (17265437328702642839, 0, 412),
            (11471002724215217254, 0, 502),
            (1307439811062077564, 0, 592),
        ],
    ),
];

#[test]
fn a_choice_does_what_it_did_before_it_moved_into_the_input() {
    for (name, pins) in PINS {
        assert_eq!(after_commands(name, 6), pins, "run case {name}");
    }
}
