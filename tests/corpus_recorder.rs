//! The three Giant Recorder run cases, `recorder_stocked_song`, `recorder_beat` and
//! `recorder_doom_notes` (ADR-SIM-7, ADR-SIM-9): the solo run corpus plays `giant_recorder` with
//! one style locked in the setup, and these promises read the style's visible effect from the
//! re-simulated run, never from the seed. The promise is `style_case_miss`
//! (`tests/common/case_gen.rs`): the generic promise, then the effect predicate below, as a
//! message. The numbers a promise compares with are read from the bundled pack.
//!
//! Not covered by a case: the accent's range, the song lengthening, the doom repeat and the
//! kill marks (each is pinned by a rig test); the promises name the style's one visible mark.

use crate::common;
use crate::common::case_gen::read_pick;
use crate::common::run_steps::{self, RunSteps, Step};
use serde_json::Value;
use stella_rain_core::event::{DomainEvent, Press};
use stella_rain_core::id::EntityId;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::RunReplay;
use stella_rain_core::snapshot::ExpertiseOfferKind;

const WEAPON: &str = "giant_recorder";

/// One tick of a re-simulated run: the tick the step played, its events and the stored slots the
/// player held after it.
pub(crate) struct Reach {
    pub tick: u32,
    pub events: Vec<DomainEvent>,
    pub stored: u8,
}

/// Re-simulates `replay` on `content`: every tick's reach, and the tick the style was picked at.
pub(crate) fn reach_of(replay: &RunReplay, content: &RunContent) -> (Vec<Reach>, Option<u32>) {
    let mut engine = run_steps::start(replay, content);
    let mut out = Vec::new();
    let mut picked = None;
    for step in RunSteps::of(replay).steps() {
        if let Some((ExpertiseOfferKind::Style, _, tick)) = read_pick(&engine, step) {
            picked = Some(tick);
        }
        run_steps::apply(&mut engine, step);
        if matches!(step, Step::Tick(_)) {
            out.push(Reach {
                // The tick the step played: the engine has counted it.
                tick: engine.tick() - 1,
                events: engine.events().to_vec(),
                stored: engine.snapshot().players[0].stored,
            });
        }
    }
    (out, picked)
}

fn style_file(style: &str) -> Value {
    let file: Value = serde_json::from_slice(common::bundled_file("expertise")).unwrap();
    file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Recorder's expertise")["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == style)
        .unwrap_or_else(|| panic!("style {style}"))
        .clone()
}

fn kind(style: &str, name: &str) -> Value {
    style_file(style)["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["type"] == name)
        .unwrap_or_else(|| panic!("{style} names no {name}"))
        .clone()
}

/// How many steps the stored finisher's path holds, read from the pack.
fn stored_depth() -> u8 {
    u8::try_from(
        kind("stocked_song", "stored_finisher")["step"]
            .as_array()
            .unwrap()
            .len(),
    )
    .unwrap()
}

/// Stocked Song's miss: a slot shown stored (`PlayerView.stored`) and then a release, a smash step
/// at the path's depth with no main step since the combo last reset (a typed path has them), or the
/// first predicate that fails.
pub(crate) fn stocked_song_miss(reach: &[Reach], depth: u8) -> Option<String> {
    let mut main_since_reset = false;
    let mut release = None;
    for (i, r) in reach.iter().enumerate() {
        for e in &r.events {
            match e {
                DomainEvent::ComboReset => main_since_reset = false,
                DomainEvent::ComboStep {
                    press: Press::Main, ..
                } => main_since_reset = true,
                DomainEvent::ComboStep {
                    press: Press::Smash,
                    depth: d,
                } if *d == depth && !main_since_reset && release.is_none() => {
                    release = Some(i);
                }
                _ => {}
            }
        }
    }
    let Some(at) = release else {
        return Some(format!(
            "no release: no smash step at depth {depth} without a main step"
        ));
    };
    (!reach[..at].iter().any(|r| r.stored >= 1)).then(|| {
        format!(
            "no slot shows stored before the release at tick {}",
            reach[at].tick
        )
    })
}

pub(crate) fn stocked_song_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    stocked_song_miss(&reach_of(replay, content).0, stored_depth())
}

/// The beat's numbers read from the pack: period, window and the fewest on-beat steps a case shows.
const BEAT_MIN_STEPS: usize = 10;

fn beat_numbers() -> (u32, u32) {
    let beat = kind("beat", "beat");
    (
        u32::try_from(beat["period_ticks"].as_u64().unwrap()).unwrap(),
        u32::try_from(beat["window_ticks"].as_u64().unwrap()).unwrap(),
    )
}

/// Beat's miss: `steps` are the ticks combo steps started on and `picked` the tick the style was
/// taken at (the beat's anchor). At least `BEAT_MIN_STEPS` start on the beat (`(tick - picked) %
/// period <= window`) and their share of all steps exceeds the unsnapped rate `(window + 1) /
/// period`, which only the snap produces.
pub(crate) fn beat_miss(
    steps: &[u32],
    picked: Option<u32>,
    period: u32,
    window: u32,
) -> Option<String> {
    let Some(picked) = picked else {
        return Some("the style is never picked".into());
    };
    let on = steps
        .iter()
        .filter(|t| t.checked_sub(picked).is_some_and(|d| d % period <= window))
        .count();
    if on < BEAT_MIN_STEPS {
        return Some(format!(
            "{on} of {} steps start on the beat, fewer than {BEAT_MIN_STEPS}",
            steps.len()
        ));
    }
    let on = u64::try_from(on).unwrap();
    let all = u64::try_from(steps.len()).unwrap();
    (on * u64::from(period) <= all * u64::from(window + 1)).then(|| {
        format!(
            "{on} of {all} steps on the beat is not above the unsnapped {} in {period}",
            window + 1
        )
    })
}

pub(crate) fn beat_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    let (reach, picked) = reach_of(replay, content);
    let steps: Vec<u32> = reach
        .iter()
        .filter(|r| {
            r.events
                .iter()
                .any(|e| matches!(e, DomainEvent::ComboStep { .. }))
        })
        .map(|r| r.tick)
        .collect();
    let (period, window) = beat_numbers();
    beat_miss(&steps, picked, period, window)
}

/// Doom Notes' miss: a target marked to `stacks` or more (`StatusApplied` of `mark`), and on a
/// later tick within the row's ticks two `Hit`s on it from one source: the smash's own and the
/// detonation's (`chain`, which the event does not carry).
pub(crate) fn doom_notes_miss(reach: &[Reach], stacks: u16, mark_ticks: u32) -> Option<String> {
    let mut marked: Vec<(EntityId, u32)> = Vec::new();
    for r in reach {
        for e in &r.events {
            if let DomainEvent::StatusApplied {
                target,
                status,
                stacks: n,
                ..
            } = e
                && status.as_str() == "mark"
                && *n >= stacks
            {
                marked.push((*target, r.tick));
            }
        }
        let mut seen: Vec<(EntityId, EntityId)> = Vec::new();
        for e in &r.events {
            if let DomainEvent::Hit { source, target, .. } = e {
                if seen.contains(&(*source, *target))
                    && marked
                        .iter()
                        .any(|(t, at)| t == target && *at < r.tick && r.tick - *at <= mark_ticks)
                {
                    return None;
                }
                seen.push((*source, *target));
            }
        }
    }
    if marked.is_empty() {
        return Some(format!("no target is marked to {stacks} stacks"));
    }
    Some(format!(
        "no marked target takes a second hit from one source on a tick, within {mark_ticks} ticks of its marks"
    ))
}

pub(crate) fn doom_notes_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    let rows: Value = serde_json::from_slice(common::bundled_file("statuses")).unwrap();
    let mark = rows["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "mark")
        .unwrap();
    let ticks = u32::try_from(mark["ticks"].as_u64().unwrap()).unwrap();
    doom_notes_miss(&reach_of(replay, content).0, 2, ticks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stella_rain_core::id::ContentId;

    fn at(tick: u32, stored: u8, events: Vec<DomainEvent>) -> Reach {
        Reach {
            tick,
            events,
            stored,
        }
    }
    fn step(press: Press, depth: u8) -> DomainEvent {
        DomainEvent::ComboStep { press, depth }
    }
    fn mark(target: u32, stacks: u16) -> DomainEvent {
        DomainEvent::StatusApplied {
            target: EntityId(target),
            status: ContentId::from("mark"),
            stacks,
            duration_ticks: 300,
            source: None,
        }
    }
    fn hit(target: u32) -> DomainEvent {
        DomainEvent::Hit {
            source: EntityId(7),
            target: EntityId(target),
            target_kind: None,
            damage: 10,
            damage_type: None,
            match_up: Default::default(),
            rune: None,
            crit: false,
            echo: false,
            repeat: false,
            player: None,
            buffed_by: None,
        }
    }

    #[test]
    fn stocked_song_names_the_missing_release_and_the_missing_slot() {
        let good = vec![
            at(1, 0, vec![step(Press::Main, 1)]),
            at(2, 0, vec![step(Press::Smash, 6), DomainEvent::ComboReset]),
            at(3, 1, vec![]),
            at(4, 0, vec![step(Press::Smash, 6)]),
        ];
        assert_eq!(stocked_song_miss(&good, 6), None);
        // The typed path alone is no release: it has main steps.
        let typed = vec![
            at(1, 0, vec![step(Press::Main, 1)]),
            at(2, 1, vec![step(Press::Smash, 6)]),
        ];
        assert!(stocked_song_miss(&typed, 6).unwrap().contains("no release"));
        // A release with no slot shown before it.
        let unseen = vec![at(1, 0, vec![step(Press::Smash, 6)])];
        assert!(
            stocked_song_miss(&unseen, 6)
                .unwrap()
                .contains("no slot shows stored")
        );
        // A release at another depth is none.
        let short = vec![at(1, 1, vec![]), at(2, 0, vec![step(Press::Smash, 3)])];
        assert!(stocked_song_miss(&short, 6).unwrap().contains("depth 6"));
    }

    #[test]
    fn beat_names_the_count_and_the_share() {
        // Period 30, window 4: ticks 100, 130, ... are on the beat of an anchor at 100.
        let on: Vec<u32> = (0..12).map(|i| 100 + 30 * i).collect();
        assert_eq!(beat_miss(&on, Some(100), 30, 4), None);
        assert!(
            beat_miss(&on[..9], Some(100), 30, 4)
                .unwrap()
                .contains("fewer than 10")
        );
        assert!(
            beat_miss(&on, None, 30, 4)
                .unwrap()
                .contains("never picked")
        );
        // 12 on the beat among 72 steps is 1 in 6, exactly the unsnapped 5 in 30: not above.
        let mut many = on.clone();
        many.extend((0..60).map(|i| 100 + 30 * i + 15));
        assert!(
            beat_miss(&many, Some(100), 30, 4)
                .unwrap()
                .contains("not above")
        );
        // The window's last tick counts, the next does not.
        assert_eq!(beat_miss(&vec![104; 10], Some(100), 30, 4), None);
        assert!(beat_miss(&vec![105; 10], Some(100), 30, 4).is_some());
    }

    #[test]
    fn doom_notes_names_the_mark_and_the_double_hit() {
        let good = vec![
            at(1, 0, vec![mark(5, 1)]),
            at(2, 0, vec![mark(5, 2)]),
            at(9, 0, vec![hit(5), hit(5)]),
        ];
        assert_eq!(doom_notes_miss(&good, 2, 300), None);
        let one_stack = vec![at(1, 0, vec![mark(5, 1)]), at(9, 0, vec![hit(5), hit(5)])];
        assert!(
            doom_notes_miss(&one_stack, 2, 300)
                .unwrap()
                .contains("marked to 2")
        );
        let single = vec![at(2, 0, vec![mark(5, 2)]), at(9, 0, vec![hit(5)])];
        assert!(
            doom_notes_miss(&single, 2, 300)
                .unwrap()
                .contains("second hit")
        );
        // Another target's second hit, and a hit after the marks aged out, are not it.
        let other = vec![at(2, 0, vec![mark(5, 2)]), at(9, 0, vec![hit(6), hit(6)])];
        assert!(doom_notes_miss(&other, 2, 300).is_some());
        let late = vec![at(2, 0, vec![mark(5, 2)]), at(303, 0, vec![hit(5), hit(5)])];
        assert!(doom_notes_miss(&late, 2, 300).is_some());
        let edge = vec![at(2, 0, vec![mark(5, 2)]), at(302, 0, vec![hit(5), hit(5)])];
        assert_eq!(doom_notes_miss(&edge, 2, 300), None);
    }
}
