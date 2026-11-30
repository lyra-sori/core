//! The Giant Recorder's bundled content on the in-crate rig (`down_tests`): the soundwave's
//! timing against the stored smash, the joined release, the songs by path, the Stocked Song, the
//! Beat, Doom Notes and the lull. The kinds, the attacks and the numbers are read from the
//! bundled pack; the rig (a Sword's tree, the pack's statuses) plays them over its own foes.
//! Test code only: no rule is changed.

use super::*;
use crate::attack::AttackPhase;
use crate::pack::Pack;
use crate::sim::attacks::phase_ticks;

fn pack_file() -> Value {
    serde_json::from_slice(Pack::BUNDLED).expect("the bundled pack")
}

fn recorder_style(id: &str) -> Value {
    pack_file()["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == "giant_recorder")
        .expect("the Recorder's expertise")["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("style {id}"))
        .clone()
}

/// The Recorder's base `weapon` object.
fn recorder_weapon() -> Value {
    pack_file()["weapons"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "giant_recorder")
        .expect("the Recorder")["trees"][0]["weapon"]
        .clone()
}

/// Every combo step of the Recorder's tree as `(presses, attack)`, depth first.
fn tree_attacks() -> Vec<(String, Value)> {
    fn walk(node: &Value, at: &str, out: &mut Vec<(String, Value)>) {
        for (key, press) in [("main", 'A'), ("smash", 'B')] {
            let Some(step) = node.get(key) else { continue };
            let presses = format!("{at}{press}");
            out.push((presses.clone(), step["attack"].clone()));
            if let Some(next) = step.get("next") {
                walk(next, &presses, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(&recorder_weapon()["combo"], "", &mut out);
    out
}

fn attack_of(presses: &str) -> Value {
    tree_attacks()
        .into_iter()
        .find(|(p, _)| p == presses)
        .unwrap_or_else(|| panic!("step {presses}"))
        .1
}

fn phases_of(attack: &Value) -> Vec<AttackPhase> {
    serde_json::from_value(attack["inline"].clone()).expect("inline phases")
}

/// The bundled style's gauge's soundwave attack.
fn wave_attack() -> Value {
    recorder_style("stocked_song")["kinds"][0]["spend"]["attack"].clone()
}

/// The pack's content statuses after the eight built-ins.
fn pack_rows() -> Vec<Value> {
    pack_file()["statuses"]["rows"].as_array().unwrap()[crate::limits::MAX_BUILTIN_SLOTS..].to_vec()
}

/// A world of the bundled Recorder style `id`, played on the rig's tree: the pack's attacks laid
/// over every step, its songs, smash effect, rows and sleep key, the style's kinds and the
/// first `levels` of its levels.
fn recorder(id: &str) -> Setup {
    let s = recorder_style(id);
    let weapon = recorder_weapon();
    let mut setup = Setup::new(s["kinds"].as_array().unwrap().clone())
        .smash_effect(weapon["smash"].clone())
        .songs(weapon["songs"].clone())
        .status_rows(pack_rows())
        .sleep(
            u32::try_from(
                pack_file()["rules"]["stagger_values"]["sleep"]
                    .as_u64()
                    .unwrap(),
            )
            .unwrap(),
        )
        .unchecked();
    for (presses, attack) in tree_attacks() {
        setup = setup.with(&presses, "attack", attack);
    }
    for (i, field) in ["upgrade_1", "upgrade_2", "capstone"].iter().enumerate() {
        setup = setup.level(i, s[field][0]["kinds"].as_array().unwrap().clone());
    }
    setup
}

/// The run takes the first `n` of the style's levels (upgrade 1, upgrade 2, capstone).
fn take_levels(r: &mut Rig, n: usize) {
    let path = &mut st(&mut r.e)
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("an expertise")
        .path;
    for _ in 0..n {
        path.push(0);
    }
}

fn timers(r: &mut Rig) -> (u16, u16, u16) {
    let c = &st(&mut r.e).players[ME].combat;
    (c.song_attack_ticks, c.song_speed_ticks, c.song_regen_ticks)
}

/// A song of 600 ticks seen at the end of the tick it is played in.
const PLAYED: u16 = 599;

/// `(tick, damage)` of every hit from log entry `from` on.
fn hits_from(r: &Rig, from: usize) -> Vec<(u32, u32)> {
    r.log[from..]
        .iter()
        .filter_map(|(t, e)| match e {
            DomainEvent::Hit { damage, .. } => Some((*t, *damage)),
            _ => None,
        })
        .collect()
}

fn fills_from(r: &Rig, from: usize) -> Vec<(u32, u32)> {
    r.log[from..]
        .iter()
        .filter_map(|(t, e)| match e {
            DomainEvent::GaugeFilled { amount, .. } => Some((*t, *amount)),
            _ => None,
        })
        .collect()
}

fn spends_from(r: &Rig, from: usize) -> usize {
    r.log[from..]
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::GaugeSpent { .. }))
        .count()
}

/// `(tick, duration)` of every sleep applied from log entry `from` on.
fn sleeps_from(r: &Rig, from: usize) -> Vec<(u32, u32)> {
    r.log[from..]
        .iter()
        .filter_map(|(t, e)| match e {
            DomainEvent::StatusApplied {
                status,
                stacks: 1,
                duration_ticks,
                ..
            } if status.as_str() == "sleep" => Some((*t, *duration_ticks)),
            _ => None,
        })
        .collect()
}

/// The ticks after the series' first, counted from its start, at which some timer rises.
fn rises(seen: &[(u16, u16, u16)]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut last = seen[0];
    for (i, t) in seen.iter().enumerate().skip(1) {
        if t.0 > last.0 || t.1 > last.1 || t.2 > last.2 {
            out.push(i);
        }
        last = *t;
    }
    out
}

/// Plays `AAAAAB` (it is stored, not dealt) when `store`, lets the foes' lull wear off, then at a
/// full gauge (when `full`) a lone B. Returns the rig, the log index of the B and the timers
/// after each of the 150 ticks from the B on (the B's own tick first). `levels` upgrades are taken.
fn released(
    id: &str,
    levels: usize,
    store: bool,
    full: bool,
) -> (Rig, usize, Vec<(u16, u16, u16)>) {
    let mut r = rig(&recorder(id), 1);
    take_levels(&mut r, levels);
    r.idle(60);
    if store {
        r.walk("AAAAAB", 0);
        // The store's own lull has run out and its control memory reset.
        r.idle(200);
    }
    r.reset_combo();
    if full {
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    }
    r.idle(1);
    let from = r.log.len();
    let mut seen = Vec::new();
    r.tick(press(true));
    seen.push(timers(&mut r));
    for _ in 0..149 {
        r.tick(Input::default());
        seen.push(timers(&mut r));
    }
    (r, from, seen)
}

fn stored_len(r: &mut Rig) -> usize {
    st(&mut r.e).players[ME].stored.len()
}

/// Follow-up 1 of the stored finisher, in behaviour: at every attack speed from 0 to 800 the
/// pack's soundwave ends its last active phase strictly before the stored AAAAAB's and is no
/// longer than it, so the wave's hits land first and its songs are played first.
#[test]
fn the_soundwave_lands_before_the_stored_smash_at_every_speed() {
    let wave = phases_of(&wave_attack());
    let stored = phases_of(&attack_of("AAAAAB"));
    let ends = |p: &[AttackPhase], s: u32| phase_ticks(p, s, 0) + phase_ticks(p, s, 1);
    let len = |p: &[AttackPhase], s: u32| (0..3).map(|i| phase_ticks(p, s, i)).sum::<u32>();
    // The pack's numbers: 14/4/22 against 27/8/48.
    assert_eq!(
        (
            ends(&wave, 0),
            len(&wave, 0),
            ends(&stored, 0),
            len(&stored, 0)
        ),
        (18, 40, 35, 83)
    );
    // The two ends of the range, pinned exactly.
    assert_eq!(
        (
            ends(&wave, 800),
            len(&wave, 800),
            ends(&stored, 800),
            len(&stored, 800)
        ),
        (2, 4, 4, 9)
    );
    for speed in 0..=800 {
        assert!(
            ends(&wave, speed) < ends(&stored, speed),
            "the wave's last active phase ends first at {speed}"
        );
        assert!(
            len(&wave, speed) <= len(&stored, speed),
            "the wave is no longer than the stored smash at {speed}"
        );
    }
}

/// The joined release with the real attacks (capstone, a full gauge, one stored AAAAAB, a lone
/// B): the spend once, the stored smash's fill of 5 alone (the wave fills nothing), the foe asleep
/// once for the full 180 ticks and still asleep after the wave's hit (the wave resolves first), and
/// the song timers read from the ticks: attack and speed restarted by the wave and run down by
/// the gap to the stored smash's play, the regen restarted by that play at 900.
#[test]
fn a_joined_release_plays_the_wave_first_and_the_stored_smash_second() {
    let (mut r, from, seen) = released("stocked_song", 3, true, true);
    assert_eq!(spends_from(&r, from), 1);
    let fills = fills_from(&r, from);
    assert_eq!(fills.iter().map(|f| f.1).collect::<Vec<_>>(), [5]);
    let hits = hits_from(&r, from);
    assert_eq!(
        hits.iter().map(|h| h.1).collect::<Vec<_>>(),
        [20_000, 22_000]
    );
    let sleeps = sleeps_from(&r, from);
    assert_eq!(sleeps.len(), 1, "one sleep");
    assert_eq!(sleeps[0].1, 180);
    assert!(
        hits[0].0 < sleeps[0].0,
        "the wave's hit is before the sleep"
    );
    // The song ticks: the wave's, then the stored smash's, which is the tick of its fill.
    let r_ = rises(&seen);
    assert_eq!(r_, [17, 32]);
    assert_eq!(fills[0].0 - r.log[from].0, 32);
    assert_eq!(seen[17], (PLAYED, PLAYED, PLAYED));
    let gap = u16::try_from(r_[1] - r_[0]).unwrap();
    assert_eq!(gap, 15);
    assert_eq!(seen[32], (PLAYED - gap, PLAYED - gap, PLAYED + 300));
    // Still asleep at the end of the window, 180 ticks from the sleep's own tick.
    let asleep: Vec<(u8, u32)> = st(&mut r.e).enemies[0]
        .statuses
        .content
        .iter()
        .map(|c| (c.row, c.ticks_left))
        .collect();
    assert_eq!(asleep, [(10, 180 - (r.ticks - sleeps[0].0))]);
    assert_eq!(stored_len(&mut r), 0);
}

/// A plain full-gauge B (no stored step, or the capstone not taken so the slot is kept): the
/// wave alone, all three songs at 600 at its last active tick, the regen 600, no `per_song`
/// fill, one spend, and the sleep of its own hit (it is the combo's smash then).
#[test]
fn a_plain_full_gauge_b_plays_all_three_songs_at_600_and_keeps_the_slot() {
    // No stored step at all, capstone taken.
    let (mut r, from, seen) = released("stocked_song", 3, false, true);
    assert_eq!(rises(&seen), [17]);
    assert_eq!(seen[17], (PLAYED, PLAYED, PLAYED));
    assert_eq!(seen[0], (0, 0, 0));
    assert_eq!(spends_from(&r, from), 1);
    assert_eq!(fills_from(&r, from), []);
    assert_eq!(
        hits_from(&r, from).iter().map(|h| h.1).collect::<Vec<_>>(),
        [20_000]
    );
    assert_eq!(sleeps_from(&r, from).len(), 1);
    assert_eq!(stored_len(&mut r), 0);
    // A stored step and a full gauge without the capstone: the same wave, the slot kept.
    let (mut r, from, seen) = released("stocked_song", 2, true, true);
    assert_eq!(rises(&seen), [17]);
    assert_eq!(seen[17], (PLAYED, PLAYED, PLAYED));
    assert_eq!(spends_from(&r, from), 1);
    assert_eq!(fills_from(&r, from), []);
    assert_eq!(
        hits_from(&r, from).iter().map(|h| h.1).collect::<Vec<_>>(),
        [20_000]
    );
    assert_eq!(stored_len(&mut r), 1, "the stored step is kept");
}

/// Player `i`'s timers.
fn timers_of(r: &mut Rig, i: u8) -> (u16, u16, u16) {
    let c = &st(&mut r.e).players[slot(i)].combat;
    (c.song_attack_ticks, c.song_speed_ticks, c.song_regen_ticks)
}

/// Plays `presses` with player 0 and ticks until some player hears a song (at most 300 ticks).
fn sing(r: &mut Rig, presses: &str) {
    r.walk_for(&[0], presses, 0);
    for _ in 0..300 {
        if (0..u8::try_from(st(&mut r.e).players.len()).unwrap())
            .any(|j| timers_of(r, j) != (0, 0, 0))
        {
            return;
        }
        r.tick_who(&[0], Input::default());
    }
}

/// A party of `players` on the bundled Recorder with the foes out of reach, player `i` at
/// `x[i]` pixels on the lead's row.
fn party(players: u8, x: &[i32]) -> Rig {
    let mut r = rig_party(&recorder("doom_notes"), 1, players);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    for (i, &px) in x.iter().enumerate() {
        st(&mut r.e).players[slot(u8::try_from(i).unwrap())].at = Point {
            x: Fx::px(px),
            y: Fx::px(0),
        };
    }
    r
}

/// The songs by path, from the pack's tree: AAB the attack song, AAAB the speed song, AAAAAB the
/// regen song, each for 600 ticks; B, AB and AAAAB play none.
#[test]
fn the_songs_play_by_path_and_the_others_play_none() {
    let songs = recorder_weapon()["songs"].clone();
    assert_eq!(songs["reach_px"], 160);
    for (name, pct, ticks, step) in [
        ("attack", 20, 600, "AAB"),
        ("speed", 15, 600, "AAAB"),
        ("regen", 1, 600, "AAAAAB"),
    ] {
        assert_eq!(songs[name]["pct"], pct, "{name}");
        assert_eq!(songs[name]["ticks"], ticks, "{name}");
        let want: Vec<Value> = step
            .chars()
            .map(|c| json!(if c == 'B' { "smash" } else { "main" }))
            .collect();
        assert_eq!(songs[name]["step"], json!(want), "{name}");
    }
    for (presses, want) in [
        ("AAB", (PLAYED, 0, 0)),
        ("AAAB", (0, PLAYED, 0)),
        ("AAAAAB", (0, 0, PLAYED)),
    ] {
        let mut r = party(1, &[0]);
        r.idle(60);
        sing(&mut r, presses);
        assert_eq!(timers_of(&mut r, 0), want, "{presses}");
    }
    for presses in ["B", "AB", "AAAAB"] {
        let mut r = party(1, &[0]);
        r.idle(60);
        sing(&mut r, presses);
        r.idle(300);
        assert_eq!(timers_of(&mut r, 0), (0, 0, 0), "{presses}");
    }
}

/// The reach is the pack's 160 px, inclusive: an ally at 160 hears the song, one at 161 does not.
#[test]
fn the_songs_reach_160_pixels_inclusive() {
    let mut r = party(2, &[0, 160]);
    sing(&mut r, "AAB");
    assert_eq!(timers_of(&mut r, 1), (PLAYED, 0, 0), "at 160");
    let mut r = party(2, &[0, 161]);
    sing(&mut r, "AAB");
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0), "at 161");
    assert_eq!(timers_of(&mut r, 0), (PLAYED, 0, 0), "the singer");
}
