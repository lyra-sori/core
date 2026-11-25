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
/// when the bundled rules named `sweep_min_enemies` (`easy` and `rainy` move, `elites` does not), and again for `FoeControl::exposed` (all three move); the events and ticks are as they were.
const PINS: [(&str, [Pin; 6]); 3] = [
    (
        "easy",
        [
            (10686568826628503194, 0, 142),
            (1656746496200779617, 3, 202),
            (14152612359129602409, 0, 262),
            (5747245612220749941, 0, 292),
            (4811720717486388338, 3, 322),
            (473545616473031510, 0, 352),
        ],
    ),
    (
        "elites",
        [
            (5251023732913532508, 0, 4042),
            (1185541538940567168, 0, 4072),
            (1181943369182739137, 0, 4102),
            (7983772112898647995, 0, 4132),
            (12052036327657059039, 0, 23122),
            (6747328467731142608, 0, 23152),
        ],
    ),
    (
        "rainy",
        [
            (16717392786410709987, 3, 202),
            (11131947114578685819, 0, 262),
            (5226638509303734005, 3, 322),
            (5781536596627330262, 0, 352),
            (12670787339694642597, 0, 382),
            (6935290886658016300, 0, 412),
        ],
    ),
];

#[test]
fn a_choice_does_what_it_did_before_it_moved_into_the_input() {
    for (name, pins) in PINS {
        assert_eq!(after_commands(name, 6), pins, "run case {name}");
    }
}
