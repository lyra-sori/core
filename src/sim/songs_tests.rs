//! The base tree's songs (ADR-SIM-5 point 9, ADR-SIM-7, ADR-SIM-9 points 3 to 5): a smash path a
//! combo step finishes plays its song at the step's last active tick, for the singer and every
//! up player within reach. A child of `down_tests`, using its rig; every number is a test value.

use super::*;
use crate::sim::attacks::phase;

/// The Values songs: AAB, AAAB and AAAAAB, 600 ticks each, reach 160 px.
fn songs_json() -> Value {
    json!({ "reach_px": 160,
        "attack": { "step": ["main","main","smash"], "ticks": 600, "pct": 20 },
        "speed": { "step": ["main","main","main","smash"], "ticks": 600, "pct": 15 },
        "regen": { "step": ["main","main","main","main","main","smash"],
                   "ticks": 600, "pct": 1 } })
}

/// A rig of `players` Swords whose base tree names the songs, with no enemy in reach.
fn songs_rig(players: u8) -> Rig {
    let setup = Setup::new(Vec::new()).songs(songs_json()).unchecked();
    let mut r = rig_party(&setup, 1, players);
    r.at = vec![FAR];
    r
}

/// Player `i` stands `x_px` pixels to the right of the origin, on the same row as the others.
fn place_at(r: &mut Rig, i: u8, x_px: i32) {
    let s = st(&mut r.e);
    s.players[slot(i)].at = Point {
        x: Fx::px(x_px),
        y: Fx::px(0),
    };
}

/// A player's three timers, in the order attack, speed, regen.
fn timers_of(r: &mut Rig, i: u8) -> (u16, u16, u16) {
    let c = &st(&mut r.e).players[slot(i)].combat;
    (c.song_attack_ticks, c.song_speed_ticks, c.song_regen_ticks)
}

/// A player's three timer sources, in the same order.
fn sources_of(r: &mut Rig, i: u8) -> (u8, u8, u8) {
    let c = &st(&mut r.e).players[slot(i)].combat;
    (
        c.song_attack_source,
        c.song_speed_source,
        c.song_regen_source,
    )
}

/// Player `i` plays `presses`, then waits for the step to end and its recovery to pass.
fn sing(r: &mut Rig, i: u8, presses: &str) {
    r.lead = i;
    r.walk_for(&[i], presses, 120);
}

#[test]
fn a_smash_path_plays_its_song() {
    for (presses, want) in [
        ("AAB", (600, 0, 0)),
        ("AAAB", (0, 600, 0)),
        ("AAAAAB", (0, 0, 600)),
        ("B", (0, 0, 0)),
        ("AB", (0, 0, 0)),
        ("AAAAB", (0, 0, 0)),
    ] {
        let mut r = songs_rig(1);
        sing(&mut r, 0, presses);
        assert_eq!(timers_of(&mut r, 0), want, "{presses}");
    }
}

#[test]
fn a_song_names_its_singer() {
    let mut r = songs_rig(1);
    sing(&mut r, 0, "AAB");
    assert_eq!(sources_of(&mut r, 0), (0, 0, 0));
    let mut r = songs_rig(2);
    sing(&mut r, 1, "AAAB");
    assert_eq!(timers_of(&mut r, 1), (0, 600, 0));
    assert_eq!(sources_of(&mut r, 1), (0, 1, 0));
}

/// Whether player 0's combo run stands in its last active phase.
fn in_last_active(r: &mut Rig) -> bool {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules")
    };
    let Some(x) = state
        .runs
        .iter()
        .find(|x| x.slot == crate::sim::player::COMBO_SLOT)
    else {
        return false;
    };
    let active = |i: usize| phase(world, x, i).kind == crate::attack::PhaseKind::Active;
    active(x.phase as usize)
        && (x.phase as usize + 1..crate::sim::attacks::phase_count(world, x)).all(|i| !active(i))
}

/// The timer rises on the tick the step's last active phase ends, not before.
#[test]
fn the_song_plays_at_the_last_active_tick_hit_or_miss() {
    for foe in [FAR, REACH] {
        let mut r = songs_rig(1);
        r.at = vec![foe];
        r.walk("AAB", 0);
        let mut before = false;
        let mut rose = None;
        for t in 0..200 {
            before = in_last_active(&mut r);
            assert_eq!(timers_of(&mut r, 0).0, 0, "tick {t}: not yet");
            r.tick(Input::default());
            if timers_of(&mut r, 0).0 > 0 {
                rose = Some(t);
                break;
            }
        }
        assert!(rose.is_some(), "the song plays");
        assert!(
            before,
            "the tick before, the run stands in its last active phase"
        );
        assert!(!in_last_active(&mut r), "and the phase has ended");
        assert_eq!(timers_of(&mut r, 0), (600, 0, 0));
    }
}

#[test]
fn a_replay_restarts_the_timer_and_never_adds() {
    let mut r = songs_rig(1);
    r.walk("AAB", 0);
    st(&mut r.e).players[ME].combat.song_attack_ticks = 3_000;
    st(&mut r.e).players[ME].combat.song_attack_source = 0;
    let mut risen = None;
    for t in 0..200u16 {
        let before = timers_of(&mut r, 0).0;
        r.tick(Input::default());
        let now = timers_of(&mut r, 0).0;
        if now != before.saturating_sub(1) {
            risen = Some(t);
            break;
        }
    }
    assert!(risen.is_some(), "the song plays");
    assert_eq!(
        timers_of(&mut r, 0).0,
        600,
        "the longer old timer is replaced"
    );
    r.idle(10);
    assert_eq!(timers_of(&mut r, 0).0, 590);
}

#[test]
fn a_song_of_no_songs_world_is_nothing() {
    let none = Setup::new(Vec::new());
    let mut r = rig_party(&none, 1, 1);
    r.at = vec![FAR];
    r.walk("AAB", 120);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

#[test]
fn a_downed_singer_plays_nothing() {
    // The control: the same script, standing, plays.
    let mut up = songs_rig(1);
    up.walk("AAB", 120);
    assert_eq!(timers_of(&mut up, 0), (600, 0, 0));
    let mut r = songs_rig(1);
    r.walk("AAB", 0);
    st(&mut r.e).players[ME].hp = 0;
    r.idle(200);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

// ---- B. Reach ----

fn two_at(distance: i32) -> Rig {
    let mut r = songs_rig(2);
    place_at(&mut r, 0, 0);
    place_at(&mut r, 1, distance);
    r
}

#[test]
fn an_ally_inside_the_reach_hears_the_song() {
    let mut r = two_at(100);
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (600, 0, 0));
    assert_eq!(sources_of(&mut r, 1), (0, 0, 0));
    let mut r = songs_rig(2);
    place_at(&mut r, 1, 0);
    place_at(&mut r, 0, 100);
    sing(&mut r, 1, "AAB");
    assert_eq!(sources_of(&mut r, 0), (1, 0, 0));
}

#[test]
fn the_reach_is_inclusive_at_160_px() {
    let mut r = two_at(160);
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (600, 0, 0), "at 160");
    let mut r = two_at(161);
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0), "at 161");
    assert_eq!(timers_of(&mut r, 0), (600, 0, 0), "the singer");
}

#[test]
fn a_downed_ally_does_not_hear_it() {
    let mut r = two_at(100);
    st(&mut r.e).players[slot(1)].hp = 0;
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0));
    assert_eq!(timers_of(&mut r, 0), (600, 0, 0));
}

#[test]
fn a_reach_of_nothing_is_the_singer_alone() {
    let setup = Setup::new(Vec::new())
        .songs({
            let mut s = songs_json();
            s["reach_px"] = json!(0);
            s
        })
        .unchecked();
    let mut r = rig_party(&setup, 1, 2);
    r.at = vec![FAR];
    place_at(&mut r, 0, 0);
    place_at(&mut r, 1, 10);
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0));
    assert_eq!(timers_of(&mut r, 0), (600, 0, 0));
}

#[test]
fn only_the_ally_in_reach_of_three_hears_it() {
    let mut r = songs_rig(3);
    place_at(&mut r, 0, 0);
    place_at(&mut r, 1, 120);
    place_at(&mut r, 2, 400);
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (600, 0, 0));
    assert_eq!(timers_of(&mut r, 2), (0, 0, 0));
    assert_eq!(timers_of(&mut r, 0), (600, 0, 0));
}
