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
            (12180496518966538714, 0, 142),
            (2065675587901769313, 3, 202),
            (2599145059177006649, 0, 262),
            (10869509492756581749, 0, 292),
            (6286003858495141042, 3, 322),
            (4858911906978217398, 0, 352),
        ],
    ),
    (
        "elites",
        [
            (12131296623086391836, 0, 4042),
            (8577352526426489840, 0, 4072),
            (2175574386128414433, 0, 4102),
            (10350905295879260939, 0, 4132),
            (9642381753567310143, 0, 23122),
            (13941737841091560128, 0, 23152),
        ],
    ),
    (
        "rainy",
        [
            (6398776809234623443, 3, 202),
            (17374020722058870171, 0, 262),
            (14700034005084841669, 3, 322),
            (1846009249310948726, 0, 352),
            (12915501266559318165, 0, 382),
            (4747295384115740476, 0, 412),
        ],
    ),
];

#[test]
fn a_choice_does_what_it_did_before_it_moved_into_the_input() {
    for (name, pins) in PINS {
        assert_eq!(after_commands(name, 6), pins, "run case {name}");
    }
}
