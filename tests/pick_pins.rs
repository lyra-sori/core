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
/// The hash column moved again for the player's mode state and the knockdown window moving into
/// the status store (format 19), and for the run's `status_drops` counter (format 20); the events
/// and ticks columns are identical.
const PINS: [(&str, [Pin; 6]); 3] = [
    (
        "easy",
        [
            (3950669381621372410, 0, 142),
            (12739009620041033393, 3, 202),
            (16081846747758218185, 0, 262),
            (12052048012401352261, 0, 292),
            (1172580920636463610, 3, 322),
            (13116282530988646146, 0, 352),
        ],
    ),
    (
        "elites",
        [
            (12730270362346252356, 0, 4042),
            (423607028190041656, 0, 4072),
            (9447382697046648953, 0, 4102),
            (17063601953789678939, 0, 4132),
            (17689334396030285487, 0, 23122),
            (12628295960451184672, 0, 23152),
        ],
    ),
    (
        "rainy",
        [
            (14531395443979779851, 3, 202),
            (4437174806084197195, 0, 262),
            (3941793014041498861, 3, 322),
            (2491222404280094562, 0, 352),
            (13439446165586489613, 0, 382),
            (1207776043286708212, 0, 412),
        ],
    ),
];

#[test]
fn a_choice_does_what_it_did_before_it_moved_into_the_input() {
    for (name, pins) in PINS {
        assert_eq!(after_commands(name, 6), pins, "run case {name}");
    }
}
