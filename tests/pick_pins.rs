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
const PINS: [(&str, [Pin; 6]); 3] = [
    (
        "easy",
        [
            (15890990749426861082, 0, 142),
            (2252314230111500385, 3, 202),
            (8264404709021827385, 0, 262),
            (13087334750822956533, 0, 292),
            (2737906153169337522, 3, 322),
            (15618392007113018998, 0, 352),
        ],
    ),
    (
        "elites",
        [
            (6573151568157482716, 0, 4042),
            (4233335928965166192, 0, 4072),
            (13482374410804580705, 0, 4102),
            (12564134749522425739, 0, 4132),
            (12756148732812590719, 0, 23122),
            (13155840595862901632, 0, 23152),
        ],
    ),
    (
        "rainy",
        [
            (12979935815263807763, 3, 202),
            (3022968440829891675, 0, 262),
            (7029359809791193093, 3, 322),
            (8419865323220676662, 0, 352),
            (14064683110577962901, 0, 382),
            (16271776459224294332, 0, 412),
        ],
    ),
];

#[test]
fn a_choice_does_what_it_did_before_it_moved_into_the_input() {
    for (name, pins) in PINS {
        assert_eq!(after_commands(name, 6), pins, "run case {name}");
    }
}
