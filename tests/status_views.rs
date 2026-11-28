//! The content rows of the statuses table in the snapshot (`EntityView.statuses`) are output
//! only: showing them moves no hash and no event, and a real run holds them where the app reads
//! them (ADR-SIM-5, ADR-SIM-9, ADR-SIM-3).

use stella_rain_core::statuses::Statuses;

use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::current_dir;
use crate::corpus_pins::run_case_pack;
use stella_rain_core::run_replay::{RunRecorder, RunReplay};

const CASE: &str = "runs/scythe_contagion";

/// The ticks the bundled `infection` row sets, read from the table.
fn infection_ticks() -> u32 {
    Statuses::bundled()
        .rows()
        .iter()
        .find(|r| r.id.as_str() == "infection")
        .expect("the bundled `infection` row")
        .ticks
}

/// Plays the Scythe's Contagion case twice, one engine read through `snapshot()` every tick and
/// one never read: their state hashes and events agree after every tick, and their savepoint
/// bytes at the end. The read one shows an
/// `infection` row on an enemy in the run, with `total` the table's ticks.
#[test]
fn reading_the_snapshot_moves_nothing_and_an_infection_shows_in_a_real_run() {
    let dir = current_dir().join(CASE);
    let bytes = std::fs::read(dir.join("run.replay")).expect("run.replay");
    let recorded = RunReplay::from_bytes(&bytes).expect("the run replay parses");
    let pack = run_case_pack(&dir, &bytes).expect("the case's pack");
    let mut read = RunRecorder::start_with_pack(&recorded.setup, &pack).expect("a recorder");
    let mut unread = RunRecorder::start_with_pack(&recorded.setup, &pack).expect("a recorder");
    let total = infection_ticks();
    let mut shown = 0u32;
    let mut first = None;
    for step in RunSteps::of(&recorded).steps() {
        run_steps::apply_to(&mut read, step);
        run_steps::apply_to(&mut unread, step);
        if !matches!(step, Step::Tick(_)) {
            continue;
        }
        let (read_engine, unread_engine) = (read.engine(), unread.engine());
        let snapshot = read_engine.snapshot();
        let tick = read_engine.tick();
        assert_eq!(
            read_engine.state_hash(),
            unread_engine.state_hash(),
            "tick {tick}"
        );
        assert_eq!(read_engine.events(), unread_engine.events(), "tick {tick}");
        for view in snapshot
            .entities
            .iter()
            .flat_map(|e| e.statuses.iter())
            .filter(|s| s.id.as_str() == "infection")
        {
            assert_eq!(view.total, total);
            assert!(
                (1..=total).contains(&view.remaining),
                "remaining {} of {}",
                view.remaining,
                view.total
            );
            shown += 1;
            first.get_or_insert((tick, view.remaining));
        }
    }
    assert_eq!(read.save(), unread.save(), "the savepoint bytes at the end");
    assert!(shown > 0, "an infection is shown in the run");
    assert_eq!(first.map(|(_, r)| r), Some(total), "first seen whole");
}
