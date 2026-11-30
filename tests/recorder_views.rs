//! The Recorder's views in the snapshot (`PlayerView.beat`, `accent_every`, `stored_slots`,
//! `StatusView.stacks`), read from the three real run cases. They are output only: reading the
//! snapshot moves no hash, event or savepoint byte.

use stella_rain_core::event::DomainEvent;
use stella_rain_core::run_replay::{RunRecorder, RunReplay};
use stella_rain_core::snapshot::{BeatView, Snapshot};

use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::current_dir;
use crate::corpus_pins::run_case_pack;

/// Plays a case, calling `f` after every tick with the engine's tick count, the snapshot and the
/// events of the tick.
fn play(case: &str, mut f: impl FnMut(u32, &Snapshot, &[DomainEvent])) {
    let dir = current_dir().join("runs").join(case);
    let bytes = std::fs::read(dir.join("run.replay")).expect("run.replay");
    let replay = RunReplay::from_bytes(&bytes).expect("the run replay parses");
    let pack = run_case_pack(&dir, &bytes).expect("the case's pack");
    let mut rec = RunRecorder::start_with_pack(&replay.setup, &pack).expect("a recorder");
    for step in RunSteps::of(&replay).steps() {
        run_steps::apply_to(&mut rec, step);
        if matches!(step, Step::Tick(_)) {
            let e = rec.engine();
            f(e.tick(), &e.snapshot(), e.events());
        }
    }
}

const PICK: u32 = 428;
const BEAT: BeatView = BeatView {
    period: 30,
    window: 4,
    snap: 6,
    phase: 0,
};

#[test]
fn the_beat_case_shows_the_beat_and_its_phase() {
    let (mut with, mut counts) = (0u32, Vec::<u8>::new());
    let mut at_8471 = None;
    play("recorder_beat", |tick, snap, _| {
        let p = &snap.players[0];
        // The pick lands before the tick that takes the engine to PICK + 1.
        if tick <= PICK {
            assert_eq!(p.beat, None, "no beat before the pick, tick {tick}");
            assert_eq!(p.accent_every, 0);
            return;
        }
        let b = p.beat.expect("the beat from the pick on");
        with += 1;
        assert_eq!(
            b,
            BeatView {
                phase: (tick + 1 - PICK) % 30,
                ..BEAT
            },
            "tick {tick}"
        );
        if tick == 8471 {
            at_8471 = Some(b.phase);
        }
        if p.accent_count > 0 {
            assert_eq!(p.accent_every, 4, "tick {tick}");
        }
        if counts.last() != Some(&p.accent_count) && tick > 8400 && counts.len() < 6 {
            counts.push(p.accent_count);
        }
    });
    assert!(with > 8000, "{with} ticks with a beat");
    assert_eq!(at_8471, Some(4));
}

#[test]
fn the_stocked_song_case_shows_the_stored_places() {
    let mut first = None;
    let mut slots_after_up_2 = Vec::new();
    play("recorder_stocked_song", |tick, snap, _| {
        let p = &snap.players[0];
        assert!(p.stored <= p.stored_slots, "tick {tick}");
        if p.stored > 0 {
            first.get_or_insert((tick, p.stored, p.stored_slots));
        }
        if tick >= 6562 + 1 {
            slots_after_up_2.push(p.stored_slots);
        }
    });
    assert_eq!(first, Some((564, 1, 1)));
    assert!(slots_after_up_2.iter().all(|&n| n == 2));
}

#[test]
fn the_doom_notes_case_shows_the_marks_stacks() {
    let mut most = 0u8;
    let mut at_508 = None;
    let mut last: Vec<(stella_rain_core::id::EntityId, u8)> = Vec::new();
    play("recorder_doom_notes", |tick, snap, events| {
        for e in events {
            if let DomainEvent::StatusApplied {
                target,
                status,
                stacks,
                ..
            } = e
                && status.as_str() == "mark"
            {
                last.retain(|(t, _)| t != target);
                last.push((*target, u8::try_from(*stacks).unwrap()));
            }
        }
        for ent in &snap.entities {
            for s in ent.statuses.iter().filter(|s| s.id.as_str() == "mark") {
                let held = last.iter().find(|(t, _)| *t == ent.id).map(|(_, n)| *n);
                assert_eq!(Some(s.stacks), held, "tick {tick}");
                most = most.max(s.stacks);
                if tick == 508 {
                    at_508 = Some((s.remaining, s.total, s.stacks));
                }
            }
        }
    });
    assert!(most >= 2, "the most stacks seen is {most}");
    assert_eq!(at_508, Some((300, 300, 1)));
}

#[test]
fn reading_the_snapshot_moves_nothing() {
    let dir = current_dir().join("runs/recorder_beat");
    let bytes = std::fs::read(dir.join("run.replay")).unwrap();
    let replay = RunReplay::from_bytes(&bytes).unwrap();
    let pack = run_case_pack(&dir, &bytes).unwrap();
    let mut read = RunRecorder::start_with_pack(&replay.setup, &pack).unwrap();
    let mut unread = RunRecorder::start_with_pack(&replay.setup, &pack).unwrap();
    for step in RunSteps::of(&replay).steps() {
        run_steps::apply_to(&mut read, step);
        run_steps::apply_to(&mut unread, step);
        if matches!(step, Step::Tick(_)) {
            let _ = read.engine().snapshot();
            let tick = read.engine().tick();
            assert_eq!(
                read.engine().state_hash(),
                unread.engine().state_hash(),
                "tick {tick}"
            );
            assert_eq!(read.engine().events(), unread.engine().events());
        }
    }
    assert_eq!(read.save(), unread.save(), "the savepoint bytes");
}

/// An old snapshot with none of the new keys still reads, and a run with no beat writes none.
#[test]
fn the_new_keys_are_optional_and_absent_when_empty() {
    let mut first = None;
    play("recorder_beat", |tick, snap, _| {
        if tick == 100 {
            first = Some(snap.clone());
        }
    });
    let snap = first.unwrap();
    let json = serde_json::to_value(&snap).unwrap();
    for key in ["beat", "accent_every", "stored_slots"] {
        assert!(json["players"][0].get(key).is_none(), "{key}");
    }
    let back: Snapshot = serde_json::from_value(json).unwrap();
    assert_eq!(back, snap);
}
