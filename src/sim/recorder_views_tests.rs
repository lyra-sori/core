//! The snapshot's views of the Recorder's style (output only, never hashed): the beat with the
//! phase core computes, the accent's top and the stored places. A child of `down_tests`, on
//! `beat_tests`'s rig; every number is a test value.

use super::beat_tests::{PERIOD, accent_kind, beat_kind, setup_of};
use super::*;
use crate::limits::STEP_FLAG_ON_BEAT;
use crate::snapshot::{BeatView, PlayerView};

fn lead(r: &Rig) -> PlayerView {
    r.e.snapshot().players[0].clone()
}

fn beat_rig() -> Rig {
    let mut r = rig(&setup_of(vec![beat_kind(PERIOD, 4, 6, 20)]), 1);
    r.idle(200);
    r
}

fn view(phase: u32) -> Option<BeatView> {
    Some(BeatView {
        period: 30,
        window: 4,
        snap: 6,
        phase,
    })
}

/// The view reads the phase a step starting in the next tick reads, at every phase, and moves on
/// by one with each idle tick.
#[test]
fn the_beat_view_holds_every_phase_of_the_period() {
    let mut r = beat_rig();
    for phase in 0..PERIOD {
        r.align_for(PERIOD, phase);
        assert_eq!(lead(&r).beat, view(phase), "phase {phase}");
        r.idle(1);
        assert_eq!(lead(&r).beat, view((phase + 1) % PERIOD), "after a tick");
    }
}

/// The comparisons the app makes on the view are the rule's: on the beat is `phase <= window`,
/// held by the snap is `phase >= period - snap`.
#[test]
fn the_views_comparisons_are_the_rules() {
    for (phase, on_beat, held) in [
        (0, true, false),
        (4, true, false),
        (5, false, false),
        (23, false, false),
        (24, false, true),
    ] {
        let mut r = beat_rig();
        r.reset_combo();
        r.align_for(PERIOD, phase);
        let b = lead(&r).beat.expect("a beat");
        assert_eq!(b.phase <= b.window, on_beat, "view on the beat at {phase}");
        assert_eq!(
            b.snap > 0 && b.phase >= b.period - b.snap,
            held,
            "view in the snap at {phase}"
        );
        let before = r.steps.len();
        r.tick(press(false));
        assert_eq!(
            r.steps.len() == before,
            held,
            "the press is held at {phase}"
        );
        if !held {
            let flag = r.flags_now() & STEP_FLAG_ON_BEAT != 0;
            assert_eq!(flag, on_beat, "the step is on the beat at {phase}");
        }
    }
}

/// A run whose style names none shows none of the three, and the keys are left out.
#[test]
fn a_style_naming_none_shows_no_beat_accent_or_slots() {
    let mut r = rig(&setup_of(vec![]), 1);
    r.idle(100);
    let p = lead(&r);
    assert_eq!((p.beat, p.accent_every, p.stored_slots), (None, 0, 0));
    let json = serde_json::to_value(&p).unwrap();
    for key in ["beat", "accent_every", "stored_slots"] {
        assert!(json.get(key).is_none(), "{key} is left out");
    }
    // A hand-set anchor without a grant shows nothing.
    st(&mut r.e).players[ME].combat.beat_anchor = 7;
    assert_eq!(lead(&r).beat, None);
}

/// After a pick restamp the next view reads phase 1.
#[test]
fn a_restamp_reads_phase_one() {
    let mut r = beat_rig();
    let tick = st(&mut r.e).tick;
    st(&mut r.e).players[ME].combat.beat_anchor = tick;
    assert_eq!(lead(&r).beat, view(1));
}

/// Each player's view counts from its own anchor: two anchors 11 ticks apart show phases 11 apart.
#[test]
fn each_players_view_counts_from_its_own_anchor() {
    let mut r = rig_party(&setup_of(vec![beat_kind(PERIOD, 4, 6, 20)]), 1, 2);
    r.idle(200);
    r.align_for(PERIOD, 3);
    let next = st(&mut r.e).tick + 1;
    st(&mut r.e).players[slot(1)].combat.beat_anchor = (next + PERIOD - 11) % PERIOD;
    let players = r.e.snapshot().players;
    assert_eq!(players[0].beat, view(3));
    assert_eq!(players[1].beat, view(11));
}

/// The accent's top is the grant's; absent with a beat and no accent.
#[test]
fn the_accent_top_is_the_grants() {
    let kinds = vec![beat_kind(PERIOD, 4, 6, 20), accent_kind(4, 60, 100, vec![])];
    let mut r = rig(&setup_of(kinds), 1);
    r.idle(200);
    let mut counts = Vec::new();
    for _ in 0..5 {
        r.press_at(PERIOD, 0, false);
        r.idle(1);
        let p = lead(&r);
        assert_eq!(p.accent_every, 4);
        assert!(p.accent_count < p.accent_every);
        counts.push(p.accent_count);
        r.reset_combo();
    }
    assert_eq!(counts, [1, 2, 3, 0, 1]);
    let r = beat_rig();
    let p = lead(&r);
    assert_eq!(p.accent_every, 0);
    assert!(
        serde_json::to_value(&p)
            .unwrap()
            .get("accent_every")
            .is_none()
    );
}

fn stored(slots: u32) -> Value {
    json!({ "type": "stored_finisher", "step": ["main", "main", "smash"], "slots": slots })
}

/// The stored places are the larger of the levels' and the held count never passes them.
#[test]
fn the_stored_places_are_the_grants() {
    let mut r = rig(&setup_of(vec![stored(1)]), 1);
    r.idle(60);
    assert_eq!(lead(&r).stored_slots, 1);
    for _ in 0..3 {
        r.walk("AAB", 0);
        r.reset_combo();
        let p = lead(&r);
        assert!(p.stored <= p.stored_slots);
    }
    assert_eq!(lead(&r).stored, 1);
    let two = setup_of(vec![stored(1)]).level(0, vec![stored(2)]);
    let mut r = rig(&two, 1);
    r.idle(60);
    assert!(lead(&r).stored_slots >= 1);
    let none = rig(&setup_of(vec![]), 1);
    let p = lead(&none);
    assert_eq!(p.stored_slots, 0);
    assert!(
        serde_json::to_value(&p)
            .unwrap()
            .get("stored_slots")
            .is_none()
    );
}
