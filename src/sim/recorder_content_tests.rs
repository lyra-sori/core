//! The Giant Recorder's bundled content on the in-crate rig (`down_tests`): the soundwave's
//! timing against the stored smash, the joined release, the songs by path, the Stocked Song, the
//! Beat, Doom Notes and the lull. The kinds, the attacks and the numbers are read from the
//! bundled pack; the rig (a Sword's tree, the pack's statuses) plays them over its own foes.
//! Test code only: no rule is changed.

use super::*;
use crate::attack::AttackPhase;
use crate::limits::{STEP_FLAG_ACCENT, STEP_FLAG_ON_BEAT, STEP_FLAG_STORED_RELEASE};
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

fn beat_rig(levels: usize) -> Rig {
    let mut r = rig(&recorder("beat"), 1);
    take_levels(&mut r, levels);
    r.idle(200);
    r
}

/// The beat of the pack's style.
fn pack_beat() -> Value {
    recorder_style("beat")["kinds"][0].clone()
}

/// `(flags right after the press, ticks from the press to the first hit, its damage)` of a lone
/// A pressed `phase` ticks after a beat of period 30.
fn lone_a(phase: u32) -> (u16, u32, u32) {
    let mut r = beat_rig(0);
    r.reset_combo();
    let from = r.press_at(30, phase, false);
    let pressed = r.ticks;
    let flags = r.flags_now();
    r.idle(60);
    let hit = hits_from(&r, from)[0];
    (flags, hit.0 - pressed + 1, hit.1)
}

/// The beat (period 30, window 4, snap 6, +20%), read from the pack: a step that starts 0 to 4
/// ticks after a beat is on the beat and deals 1,392 for a plain 1,160; one pressed 6 to 1 ticks
/// before the beat waits for it (its hit comes 12 ticks of wind-up plus the wait after the press)
/// and is on the beat; the bounds are exact on both sides.
#[test]
fn the_beat_window_the_snap_and_the_bonus() {
    let beat = pack_beat();
    assert_eq!(
        (
            beat["period_ticks"].as_u64(),
            beat["window_ticks"].as_u64(),
            beat["snap_ticks"].as_u64(),
            beat["on_beat_pct"].as_u64()
        ),
        (Some(30), Some(4), Some(6), Some(20))
    );
    assert_eq!(1_160 * 120 / 100, 1_392);
    let on = STEP_FLAG_ON_BEAT;
    for phase in [0, 1, 4] {
        assert_eq!(lone_a(phase), (on, 12, 1_392), "phase {phase}");
    }
    for phase in [5, 6, 10, 23] {
        assert_eq!(lone_a(phase), (0, 12, 1_160), "phase {phase}");
    }
    // Pressed 6 to 1 ticks before the next beat: held until it, so on the beat.
    for (phase, wait) in [(24, 6), (25, 5), (28, 2), (29, 1)] {
        assert_eq!(lone_a(phase), (0, 12 + wait, 1_392), "phase {phase}");
    }
}

/// The accent (upgrade 1): every 4th on-beat step is an accent (`on_beat` and `accent` flags),
/// the counter wraps to 0 and an off-beat step does not advance it; its box is 60% wider (a foe at
/// 80 px is hit by the 4th and 8th on-beat steps only) and its stagger fill is 100% larger.
#[test]
fn the_accent_every_fourth_on_beat_step() {
    let mut r = beat_rig(1);
    r.at = vec![80];
    let mut seen = Vec::new();
    for combo in 0..2 {
        r.reset_combo();
        for step in 0..4 {
            let from = r.press_at(30, 0, false);
            r.tick(Input::default());
            let flags = r.flags_now();
            r.idle(40);
            seen.push((
                combo,
                step,
                flags,
                r.accent_count(),
                hits_from(&r, from).len(),
            ));
        }
    }
    let on = STEP_FLAG_ON_BEAT;
    let both = STEP_FLAG_ON_BEAT | STEP_FLAG_ACCENT;
    assert_eq!(
        seen,
        [
            (0, 0, on, 1, 0),
            (0, 1, on, 2, 0),
            (0, 2, on, 3, 0),
            (0, 3, both, 0, 1),
            (1, 0, on, 1, 0),
            (1, 1, on, 2, 0),
            (1, 2, on, 3, 0),
            (1, 3, both, 0, 1),
        ]
    );
    // An off-beat step in between leaves the count where it was.
    let mut r = beat_rig(1);
    r.reset_combo();
    r.press_at(30, 0, false);
    r.press_at(30, 10, false);
    r.idle(40);
    assert_eq!(r.accent_count(), 1);
    // The fill: the 4th step's is twice a plain on-beat step's, a lower count's is the same as plain.
    let fill = |count: u8| {
        let mut r = boss_rig(&recorder("beat"), 24, 0, 0, 0);
        take_levels(&mut r, 1);
        {
            let Run::V2 { world, .. } = r.e.run_mut() else {
                panic!("the live rules");
            };
            std::sync::Arc::make_mut(world).tuning.stagger_smash = 10;
        }
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.accent_count = count;
        r.press_at(30, 0, true);
        r.idle(40);
        boss_gauge(&mut r)
    };
    let base = fill(0);
    assert!(base > 0);
    assert_eq!((base, fill(1), fill(3)), (base, base, base * 2));
}

/// Plays `presses` as one combo from neutral, each press `phase` ticks after a beat, then ticks
/// until some song is heard; the timers then.
fn beat_path(levels: usize, presses: &str, phase: u32) -> (u16, u16, u16) {
    let mut r = beat_rig(levels);
    r.reset_combo();
    for p in presses.chars() {
        r.press_at(30, phase, p == 'B');
        r.tick(Input::default());
    }
    for _ in 0..300 {
        if timers(&mut r) != (0, 0, 0) {
            return timers(&mut r);
        }
        r.tick(Input::default());
    }
    panic!("no song is played: {presses} at {phase} with {levels} levels");
}

/// `song_ticks` 60 (upgrade 2) lengthens an on-beat smash's song to 660; an off-beat one is 600;
/// `song_below` (capstone) also plays the next shorter song, on the beat only.
#[test]
fn an_on_beat_smash_sings_longer_and_the_capstone_sings_one_below() {
    assert_eq!(beat_path(2, "AAB", 0), (PLAYED + 60, 0, 0));
    assert_eq!(beat_path(2, "AAB", 10), (PLAYED, 0, 0));
    assert_eq!(beat_path(0, "AAB", 0), (PLAYED, 0, 0), "no song_ticks yet");
    assert_eq!(
        beat_path(2, "AAAAAB", 0),
        (0, 0, PLAYED + 60),
        "no song below yet"
    );
    assert_eq!(beat_path(3, "AAAAAB", 0), (0, PLAYED + 60, PLAYED + 60));
    assert_eq!(
        beat_path(3, "AAAAAB", 10),
        (0, 0, PLAYED),
        "off the beat none below"
    );
}

/// A run that stores `AAAAAB` `n` times (each time letting the song and the lull end), with
/// `levels` upgrades taken; the log index the first store began at.
fn stored_rig(levels: usize, n: usize) -> (Rig, usize) {
    let mut r = rig(&recorder("stocked_song"), 1);
    take_levels(&mut r, levels);
    r.idle(60);
    let from = r.log.len();
    for _ in 0..n {
        r.walk("AAAAAB", 0);
        r.idle(200);
        r.reset_combo();
    }
    (r, from)
}

/// Stocked Song, from the pack: AAAAAB is stored, not dealt, in one slot, and two from upgrade 2;
/// a store fills the gauge by 3 on each of the five normal steps and by `per_song` 5 once for the
/// song it plays; a lone B releases the oldest slot with bit 8 set: the stored smash's 22,000, one
/// fill of 5, and the regen song at 600, or 900 with upgrade 2's `song_pct` 50 (the store's own
/// play stays 600).
#[test]
fn stocked_song_stores_and_releases() {
    let kind = recorder_style("stocked_song")["kinds"][1].clone();
    assert_eq!(
        (
            kind["slots"].as_u64(),
            kind["step"].as_array().map(Vec::len)
        ),
        (Some(1), Some(6))
    );
    for (levels, slots, regen) in [(0, 1, PLAYED), (2, 2, PLAYED + 300)] {
        let (mut r, from) = stored_rig(levels, 3);
        assert_eq!(stored_len(&mut r), slots, "slots at {levels} upgrades");
        // One store: five step fills of 3 and the song's 5; none of the AAAAAB's own hit.
        let one = fills_from(&r, from);
        assert_eq!(
            &one[..6].iter().map(|f| f.1).collect::<Vec<_>>(),
            &[3, 3, 3, 3, 3, 5]
        );
        let (mut r, from, seen) = released("stocked_song", levels, true, false);
        let hits = hits_from(&r, from);
        assert_eq!(hits.iter().map(|h| h.1).collect::<Vec<_>>(), [22_000]);
        assert_eq!(
            fills_from(&r, from).iter().map(|f| f.1).collect::<Vec<_>>(),
            [5]
        );
        let at = rises(&seen);
        assert_eq!(at.len(), 1);
        assert_eq!(seen[at[0]], (0, 0, regen), "regen at {levels} upgrades");
        assert_eq!(stored_len(&mut r), 0, "the one stored step is taken");
        let bit = r
            .flags
            .iter()
            .position(|f| f & STEP_FLAG_STORED_RELEASE != 0);
        assert_eq!(bit, Some(r.flags.len() - 150), "bit 8 from the B on");
    }
    // Two slots: the release leaves the second.
    let mut r = stored_rig(2, 2).0;
    assert_eq!(stored_len(&mut r), 2);
    r.tick(press(true));
    r.idle(120);
    assert_eq!(stored_len(&mut r), 1);
}

// ---- Doom Notes and the lull ----

use super::marks_tests::hit as direct_hit;
use crate::sim::entity::{Applied, Applier, Who};
use crate::sim::state::ContentStatus;

/// The table row of the pack's status `id`.
fn row_of(id: &str) -> u8 {
    let i = pack_rows()
        .iter()
        .position(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("row {id}"));
    u8::try_from(crate::limits::MAX_BUILTIN_SLOTS + i).unwrap()
}

fn put_row(r: &mut Rig, who: Who, id: &str, stacks: u8) -> Applied {
    let row = row_of(id);
    let me = st(&mut r.e).players.id(slot(0));
    match r.e.run_mut() {
        Run::V2 { world, state } => {
            let mut ev = Vec::new();
            state.apply_content_row(
                world,
                who,
                row,
                stacks,
                Applier {
                    source: me,
                    power: 1000,
                },
                &mut ev,
            )
        }
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn slots_of(r: &mut Rig, who: Who) -> Vec<ContentStatus> {
    let s = st(&mut r.e);
    match who {
        Who::Enemy(i) => s.enemies[i].statuses.content.iter().copied().collect(),
        Who::Boss => s
            .boss
            .as_ref()
            .expect("a boss")
            .statuses
            .content
            .iter()
            .copied()
            .collect(),
        _ => panic!("no slots there"),
    }
}

fn dmg(ev: &[DomainEvent]) -> Vec<u32> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .collect()
}

/// Player 0's `n` marks on `who`, put directly (a normal hit would also wake a sleeper).
fn hold(r: &mut Rig, who: Who, n: u8) {
    assert_eq!(put_row(r, who, "mark", n), Applied::Put);
}

fn mark_stacks(r: &mut Rig, who: Who) -> Vec<u8> {
    let row = row_of("mark");
    slots_of(r, who)
        .iter()
        .filter(|c| c.row == row)
        .map(|c| c.stacks)
        .collect()
}

fn sleep_ticks(r: &mut Rig, who: Who) -> Vec<u32> {
    let row = row_of("sleep");
    slots_of(r, who)
        .iter()
        .filter(|c| c.row == row)
        .map(|c| c.ticks_left)
        .collect()
}

/// Marks are bursts of 2,500 here: a hit of 2,500 and a fifth a stack of it.
const HIT: u32 = 2_500;

/// Normal hits mark to the style's cap of 5 (over the row's cap of 3), a smash consumes every
/// stack and bursts a fifth of its damage a stack (a regular foe, an elite and the boss at the
/// row's `boss_pct` 100), and a mark is not left behind.
#[test]
fn doom_notes_marks_stack_to_five_and_a_smash_bursts_a_fifth_a_stack() {
    let mut r = rig(&recorder("doom_notes"), 1);
    let mut seen = Vec::new();
    for _ in 0..7 {
        direct_hit(&mut r, 0, Who::Enemy(0), false, HIT);
        seen.push(mark_stacks(&mut r, Who::Enemy(0)));
    }
    let want: Vec<Vec<u8>> = [1, 2, 3, 4, 5, 5, 5].iter().map(|&n| vec![n]).collect();
    assert_eq!(seen, want);
    for n in 1..=5u32 {
        let mut r = rig(&recorder("doom_notes"), 1);
        hold(&mut r, Who::Enemy(0), u8::try_from(n).unwrap());
        let ev = direct_hit(&mut r, 0, Who::Enemy(0), true, HIT);
        assert_eq!(dmg(&ev), [HIT, HIT * n * 20 / 100], "{n} stacks");
        assert_eq!(mark_stacks(&mut r, Who::Enemy(0)), Vec::<u8>::new());
    }
    // An elite takes the whole burst.
    let mut r = rig(&recorder("doom_notes"), 1);
    make_elite(&mut r, 0);
    hold(&mut r, Who::Enemy(0), 3);
    assert_eq!(
        dmg(&direct_hit(&mut r, 0, Who::Enemy(0), true, HIT)),
        [HIT, 1_500]
    );
    // The boss takes `boss_pct` 100 of it: the pack's number, read here.
    let mark = pack_rows().into_iter().find(|x| x["id"] == "mark").unwrap();
    assert_eq!(mark["detonate"]["boss_pct"], 100);
    assert_eq!(mark["detonate"]["pct_per_stack"], 20);
    let mut r = boss_rig(&recorder("doom_notes"), REACH, 0, 0, 0);
    r.place();
    hold(&mut r, Who::Boss, 5);
    assert_eq!(mark_stacks(&mut r, Who::Boss), [5]);
    assert_eq!(
        dmg(&direct_hit(&mut r, 0, Who::Boss, true, HIT)),
        [HIT, 2_500]
    );
    assert_eq!(mark_stacks(&mut r, Who::Boss), Vec::<u8>::new());
}

/// Enemy 0 and foes `near` px from it (each 100 px ahead of the lead plus its offset), the others
/// at 100,000 hit points.
fn scene(id: &str, levels: usize, near: &[i32]) -> Rig {
    let mut r = rig(&recorder(id), u32::try_from(near.len() + 1).unwrap());
    take_levels(&mut r, levels);
    r.at = std::iter::once(100)
        .chain(near.iter().map(|d| 100 + d))
        .collect();
    r.hps = vec![100_000; r.at.len()];
    r.hps[0] = 1_000;
    r.place();
    r
}

fn stacks_of_foe(r: &mut Rig, k: usize) -> Vec<u8> {
    let id = r.foes[k];
    let at = st(&mut r.e)
        .enemies
        .iter()
        .position(|e| e.id == id)
        .unwrap();
    mark_stacks(r, Who::Enemy(at))
}

/// A marked foe that dies passes its stacks to the 2 nearest foes within 48 px (plus the foe's own 8 px), a tick later.
#[test]
fn a_dying_marked_foe_passes_its_marks_to_the_two_nearest_within_48_px() {
    let spread = |near: &[i32]| {
        let mut r = scene("doom_notes", 0, near);
        hold(&mut r, Who::Enemy(0), 3);
        direct_hit(&mut r, 0, Who::Enemy(0), false, 1_000);
        r.hps[0] = 0;
        r.place();
        r.tick(Input::default());
        (1..=near.len())
            .map(|k| stacks_of_foe(&mut r, k))
            .collect::<Vec<_>>()
    };
    // Four in reach or near it: the nearest two take it, 48 px is the third and 49 the fourth.
    assert_eq!(
        spread(&[20, 40, 48, 49]),
        [vec![3], vec![3], vec![], vec![]]
    );
    // The reach is the 48 px radius plus the neighbour's body, inclusive (observed: 62 px apart
    // takes it, 63 does not).
    assert_eq!(spread(&[62]), [vec![3]]);
    assert_eq!(spread(&[63]), [Vec::<u8>::new()]);
    // The count is 2 and no more, whichever two stand nearest.
    assert_eq!(spread(&[61, 30, 10]), [vec![], vec![3], vec![3]]);
}

/// The pack's style numbers behind the spread, the doom repeat, `vs_status` and `kill_marks`.
#[test]
fn doom_notes_names_its_numbers_in_the_pack() {
    let s = recorder_style("doom_notes");
    assert_eq!(
        s["kinds"][0],
        json!({ "type": "mark_cap", "cap": 5, "effects": [] })
    );
    assert_eq!(
        s["kinds"][1],
        json!({ "type": "mark_spread", "count": 2, "radius": 48 })
    );
    assert_eq!(
        s["upgrade_1"][0]["kinds"][0]["effects"],
        json!([{ "type": "doom", "delay_ticks": 60, "pct": 50 }])
    );
    assert_eq!(
        s["upgrade_2"][0]["kinds"][0]["effects"],
        json!([{ "type": "vs_status", "row": "sleep", "pct": 50 }])
    );
    assert_eq!(
        s["capstone"][0]["kinds"][0]["effects"],
        json!([{ "type": "kill_marks", "radius": 64, "stacks": 2 }])
    );
}

/// Doom: from upgrade 1 a smash's burst queues a repeat 60 ticks later at 50% of it; before the
/// upgrade, none.
#[test]
fn doom_repeats_the_burst_sixty_ticks_later_at_half_from_upgrade_one() {
    let play = |levels: usize| {
        let mut r = rig(&recorder("doom_notes"), 1);
        take_levels(&mut r, levels);
        r.walk("B", 1);
        r.hps = vec![];
        hold(&mut r, Who::Enemy(0), 5);
        let before = st(&mut r.e).repeats.len();
        let ev = direct_hit(&mut r, 0, Who::Enemy(0), true, HIT);
        assert_eq!(dmg(&ev), [HIT, HIT]);
        let queued = st(&mut r.e).repeats.len() - before;
        let mut got = Vec::new();
        for k in 1..=70u32 {
            let from = r.log.len();
            r.tick(Input::default());
            for (_, e) in &r.log[from..] {
                if let DomainEvent::Hit {
                    damage,
                    repeat: true,
                    ..
                } = e
                {
                    got.push((k, *damage));
                }
            }
        }
        (queued, got)
    };
    assert_eq!(play(0), (0, vec![]));
    // 60 ticks after the hit's own tick, half of 2,500.
    assert_eq!(play(1), (1, vec![(60, 1_250)]));
    assert_eq!(play(3), (1, vec![(60, 1_250)]));
}

/// `vs_status` (upgrade 2): a burst on a foe that held a sleep before the hit takes 50% more;
/// a foe that did not, or the style before the upgrade, takes the plain burst.
#[test]
fn vs_status_adds_half_on_a_sleeper_from_upgrade_two() {
    let burst = |levels: usize, asleep: bool| {
        let mut r = rig(&recorder("doom_notes"), 1);
        take_levels(&mut r, levels);
        hold(&mut r, Who::Enemy(0), 5);
        if asleep {
            assert_eq!(put_row(&mut r, Who::Enemy(0), "sleep", 1), Applied::Put);
        }
        dmg(&direct_hit(&mut r, 0, Who::Enemy(0), true, HIT))
    };
    assert_eq!(burst(2, true), [HIT, 3_750]);
    assert_eq!(burst(3, true), [HIT, 3_750]);
    assert_eq!(burst(2, false), [HIT, 2_500]);
    assert_eq!(burst(1, true), [HIT, 2_500]);
}

/// `kill_marks` (capstone): a burst that kills puts 2 marks on every foe within 64 px of its circle (a foe's own 8 px included, so 72 px apart, inclusive), held to
/// 5; before the capstone, none.
#[test]
fn kill_marks_puts_two_marks_on_the_foes_within_64_px_from_the_capstone() {
    let kill = |levels: usize, near: &[i32]| {
        let mut r = rig(
            &recorder("doom_notes"),
            u32::try_from(near.len() + 1).unwrap(),
        );
        take_levels(&mut r, levels);
        let o = st(&mut r.e).enemies[0].at;
        for (i, px) in near.iter().enumerate() {
            st(&mut r.e).enemies[i + 1].at = Point {
                x: Fx(o.x.0 + Fx::px(*px).0),
                y: o.y,
            };
        }
        hold(&mut r, Who::Enemy(0), 5);
        // The smash leaves 500, the burst of 2,500 kills.
        let s = st(&mut r.e);
        s.enemies[0].hp = 3_000;
        s.enemies[0].max_hp = 3_000;
        direct_hit(&mut r, 0, Who::Enemy(0), true, HIT);
        assert_eq!(st(&mut r.e).enemies[0].hp, 0, "the burst killed it");
        (1..=near.len())
            .map(|k| mark_stacks(&mut r, Who::Enemy(k)))
            .collect::<Vec<_>>()
    };
    assert_eq!(kill(3, &[72, 73, 30]), [vec![2], vec![], vec![2]]);
    assert_eq!(kill(2, &[30]), [Vec::<u8>::new()]);
    // Held to the cap of 5: a foe with 4 takes 2 and holds 5.
    let mut r = rig(&recorder("doom_notes"), 2);
    take_levels(&mut r, 3);
    let o = st(&mut r.e).enemies[0].at;
    st(&mut r.e).enemies[1].at = Point {
        x: Fx(o.x.0 + Fx::px(40).0),
        y: o.y,
    };
    hold(&mut r, Who::Enemy(0), 5);
    hold(&mut r, Who::Enemy(1), 4);
    st(&mut r.e).enemies[0].hp = 3_000;
    direct_hit(&mut r, 0, Who::Enemy(0), true, HIT);
    assert_eq!(mark_stacks(&mut r, Who::Enemy(1)), [5]);
}

/// The lull: a regular foe sleeps 180 ticks (the second within the window 90, the third 45, the
/// fourth refused), any hit wakes it; an elite and the boss take `stagger_values.sleep` 30 into
/// the gauge instead, three times, and the fourth staggers them.
#[test]
fn the_lull_sleeps_180_then_90_then_45_and_an_elite_or_boss_takes_30_stagger() {
    let mut r = rig(&recorder("doom_notes"), 1);
    for (n, ticks) in [(1, 180), (2, 90), (3, 45)] {
        assert_eq!(
            put_row(&mut r, Who::Enemy(0), "sleep", 1),
            Applied::Put,
            "{n}"
        );
        assert_eq!(sleep_ticks(&mut r, Who::Enemy(0)), [ticks], "lull {n}");
        direct_hit(&mut r, 0, Who::Enemy(0), false, 1_000);
        assert_eq!(
            sleep_ticks(&mut r, Who::Enemy(0)),
            Vec::<u32>::new(),
            "woken {n}"
        );
    }
    assert_eq!(put_row(&mut r, Who::Enemy(0), "sleep", 1), Applied::Refused);
    // Left alone it runs out at the 180th tick, not before.
    let mut r = rig(&recorder("doom_notes"), 1);
    put_row(&mut r, Who::Enemy(0), "sleep", 1);
    r.idle(179);
    assert_eq!(sleep_ticks(&mut r, Who::Enemy(0)), [1]);
    r.idle(1);
    assert_eq!(sleep_ticks(&mut r, Who::Enemy(0)), Vec::<u32>::new());
    // An elite and the boss: gauge 30, 60, 90, then the fourth staggers; no sleep slot.
    let mut r = elite_rig(&recorder("doom_notes"), 1, 100);
    for want in [30, 60, 90] {
        assert_eq!(
            put_row(&mut r, Who::Enemy(0), "sleep", 1),
            Applied::Resisted
        );
        assert_eq!(elite_gauge(&mut r, 0), (want, 0));
    }
    assert_eq!(sleep_ticks(&mut r, Who::Enemy(0)), Vec::<u32>::new());
    put_row(&mut r, Who::Enemy(0), "sleep", 1);
    assert_eq!(elite_gauge(&mut r, 0), (0, 120));
    let mut r = boss_rig(&recorder("doom_notes"), REACH, 0, 0, 0);
    for want in [30, 60, 90, 0] {
        assert_eq!(put_row(&mut r, Who::Boss, "sleep", 1), Applied::Resisted);
        assert_eq!(boss_gauge(&mut r), want);
    }
    assert_eq!(sleep_ticks(&mut r, Who::Boss), Vec::<u32>::new());
}
