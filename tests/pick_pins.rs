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
/// the status store (format 19); the events and ticks columns are identical.
const PINS: [(&str, [Pin; 6]); 3] = [
    (
        "easy",
        [
            (16502871970729342202, 0, 142),
            (7171173454179043505, 3, 202),
            (10751977752436957497, 0, 262),
            (9793901601201060229, 0, 292),
            (3989628860005263418, 3, 322),
            (14497145812217609058, 0, 352),
        ],
    ),
    (
        "elites",
        [
            (8100852152352507908, 0, 4042),
            (4774186724232993800, 0, 4072),
            (16066252627089099865, 0, 4102),
            (3525194552931027787, 0, 4132),
            (12121412389328083279, 0, 23122),
            (1954824344906489456, 0, 23152),
        ],
    ),
    (
        "rainy",
        [
            (11063661371175963867, 3, 202),
            (12434087890994650539, 0, 262),
            (16930179336277394269, 3, 322),
            (11290276402384812546, 0, 352),
            (3837338461504844317, 0, 382),
            (14646163240846859812, 0, 412),
        ],
    ),
];

#[test]
fn a_choice_does_what_it_did_before_it_moved_into_the_input() {
    for (name, pins) in PINS {
        assert_eq!(after_commands(name, 6), pins, "run case {name}");
    }
}
