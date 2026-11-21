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
/// after each. The hash column was re-pinned when the swing's hit record replaced `sweep_count`, and again for `step_flags`;
/// the events and ticks are as they were.
const PINS: [(&str, [Pin; 6]); 3] = [
    (
        "easy",
        [
            (15162310213938970018, 0, 142),
            (13376568526898944122, 3, 202),
            (7420119022002263998, 0, 262),
            (3830726090346170808, 0, 292),
            (15155470044050984401, 3, 322),
            (4269173557446062523, 0, 352),
        ],
    ),
    (
        "elites",
        [
            (15034568344055617220, 0, 4042),
            (17735159661034244680, 0, 4072),
            (926674160855287353, 0, 4102),
            (16085222965266507403, 0, 4132),
            (2530485873535217663, 0, 23122),
            (12085698913184343216, 0, 23152),
        ],
    ),
    (
        "rainy",
        [
            (1916615667137701963, 3, 202),
            (16065941495482653072, 0, 262),
            (13061815696493157693, 3, 322),
            (3346082589691225293, 0, 352),
            (6569514449593089165, 0, 382),
            (17386940013054714740, 0, 412),
        ],
    ),
];

#[test]
fn a_choice_does_what_it_did_before_it_moved_into_the_input() {
    for (name, pins) in PINS {
        assert_eq!(after_commands(name, 6), pins, "run case {name}");
    }
}
