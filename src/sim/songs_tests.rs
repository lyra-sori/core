//! The base tree's songs (ADR-SIM-5 point 9, ADR-SIM-7, ADR-SIM-9 points 3 to 5): a smash path a
//! combo step finishes plays its song at the step's last active tick, for the singer and every
//! up player within reach. A child of `down_tests`, using its rig; every number is a test value.

use super::*;
use crate::sim::attacks::phase;
use crate::sim::player::FULL_GAUGE_SLOT;
use crate::sim::state::StoredStep;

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
    // No companion heals or fights beside the players.
    st(&mut r.e).companions.clear();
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

/// A song of 600 ticks seen at the end of the tick it is played in: the same tick's countdown
/// has already taken one.
const PLAYED: u16 = 599;

/// Player `i` plays `presses`, then the rig ticks until some player hears a song (at most 300
/// ticks), and stops at the end of that tick.
fn sing(r: &mut Rig, i: u8, presses: &str) {
    r.lead = i;
    r.walk_for(&[i], presses, 0);
    for _ in 0..300 {
        if (0..3)
            .any(|j| slot(j).get() < st(&mut r.e).players.len() && timers_of(r, j) != (0, 0, 0))
        {
            return;
        }
        r.tick_who(&[i], Input::default());
    }
}

#[test]
fn a_smash_path_plays_its_song() {
    for (presses, want) in [
        ("AAB", (PLAYED, 0, 0)),
        ("AAAB", (0, PLAYED, 0)),
        ("AAAAAB", (0, 0, PLAYED)),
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
    assert_eq!(timers_of(&mut r, 1), (0, PLAYED, 0));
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
        assert_eq!(timers_of(&mut r, 0), (PLAYED, 0, 0));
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
        PLAYED,
        "the longer old timer is replaced"
    );
    r.idle(10);
    assert_eq!(timers_of(&mut r, 0).0, PLAYED - 10);
}

#[test]
fn a_song_of_no_songs_world_is_nothing() {
    let none = Setup::new(Vec::new());
    let mut r = rig_party(&none, 1, 1);
    r.at = vec![FAR];
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

#[test]
fn a_downed_singer_plays_nothing() {
    // The control: the same script, standing, plays.
    let mut up = songs_rig(1);
    sing(&mut up, 0, "AAB");
    assert_eq!(timers_of(&mut up, 0), (PLAYED, 0, 0));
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
    assert_eq!(timers_of(&mut r, 1), (PLAYED, 0, 0));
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
    assert_eq!(timers_of(&mut r, 1), (PLAYED, 0, 0), "at 160");
    let mut r = two_at(161);
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0), "at 161");
    assert_eq!(timers_of(&mut r, 0), (PLAYED, 0, 0), "the singer");
}

#[test]
fn a_downed_ally_does_not_hear_it() {
    let mut r = two_at(100);
    st(&mut r.e).players[slot(1)].hp = 0;
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0));
    assert_eq!(timers_of(&mut r, 0), (PLAYED, 0, 0));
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
    assert_eq!(timers_of(&mut r, 0), (PLAYED, 0, 0));
}

#[test]
fn only_the_ally_in_reach_of_three_hears_it() {
    let mut r = songs_rig(3);
    place_at(&mut r, 0, 0);
    place_at(&mut r, 1, 120);
    place_at(&mut r, 2, 400);
    sing(&mut r, 0, "AAB");
    assert_eq!(timers_of(&mut r, 1), (PLAYED, 0, 0));
    assert_eq!(timers_of(&mut r, 2), (0, 0, 0));
    assert_eq!(timers_of(&mut r, 0), (PLAYED, 0, 0));
}

// ---- C. Effects ----

/// One tick that leaves every player's hit points as the test set them (the rig's own tick tops
/// them up).
fn bare_tick(r: &mut Rig, input: Input) {
    r.place();
    r.e.step(&[input, Input::default(), Input::default()]);
    r.ticks += 1;
    for ev in r.e.events() {
        r.log.push((r.ticks, ev.clone()));
    }
}

fn set_timers(r: &mut Rig, i: u8, timers: (u16, u16, u16), source: u8) {
    let c = &mut st(&mut r.e).players[slot(i)].combat;
    c.song_attack_ticks = timers.0;
    c.song_speed_ticks = timers.1;
    c.song_regen_ticks = timers.2;
    (
        c.song_attack_source,
        c.song_speed_source,
        c.song_regen_source,
    ) = (source, source, source);
}

/// The hit points the foe loses to the first main press, with the attack timer at `timer`.
fn first_hit(timer: u16) -> u64 {
    let mut r = songs_rig(1);
    r.at = vec![REACH];
    set_timers(&mut r, 0, (timer, 0, 0), 0);
    r.walk("A", 40);
    r.dealt
}

#[test]
fn the_attack_song_raises_every_hit_the_receiver_starts() {
    let plain = first_hit(0);
    assert!(plain > 0);
    assert_eq!(first_hit(600), plain + plain * 20 / 100);
}

#[test]
fn the_attack_song_is_read_when_the_run_starts() {
    // A timer of 1 is still up at the press that starts the run; the run keeps it.
    let plain = first_hit(0);
    let mut r = songs_rig(1);
    r.at = vec![REACH];
    r.tick(Input::default());
    set_timers(&mut r, 0, (2, 0, 0), 0);
    r.tick(press(false));
    r.idle(60);
    assert_eq!(r.dealt, plain + plain * 20 / 100);
}

/// The speed of the combo run the first press starts, with the speed timer at `timer`.
fn first_run_speed(timer: u16, cap: Option<u32>) -> u32 {
    let mut r = songs_rig(1);
    set_timers(&mut r, 0, (0, timer, 0), 0);
    if let Some(cap) = cap {
        st(&mut r.e).max_attack_speed_pct = cap;
    }
    r.tick(Input::default());
    r.tick(press(false));
    for _ in 0..10 {
        if let Some(x) = st(&mut r.e)
            .runs
            .iter()
            .find(|x| x.slot == crate::sim::player::COMBO_SLOT)
        {
            return x.speed_pct;
        }
        r.tick(Input::default());
    }
    panic!("no combo run");
}

#[test]
fn the_speed_song_adds_to_the_attack_speed_under_the_cap() {
    let plain = first_run_speed(0, None);
    assert_eq!(first_run_speed(600, None), plain + 15);
    assert_eq!(first_run_speed(600, Some(10)), 10);
    assert_eq!(first_run_speed(0, Some(10)), plain.min(10));
}

/// Plays `ticks` bare ticks and returns the hit points after each.
fn hp_over(r: &mut Rig, i: u8, ticks: u32) -> Vec<u32> {
    (0..ticks)
        .map(|_| {
            bare_tick(r, Input::default());
            st(&mut r.e).players[slot(i)].hp
        })
        .collect()
}

fn healed(r: &Rig) -> Vec<(EntityId, u32, Option<EntityId>)> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Healed {
                target,
                amount,
                source,
            } => Some((*target, *amount, *source)),
            _ => None,
        })
        .collect()
}

fn hurt(r: &mut Rig, i: u8, hp: u32, max: u32) {
    let p = &mut st(&mut r.e).players[slot(i)];
    p.hp = hp;
    p.max_hp = max;
}

#[test]
fn the_regen_song_heals_a_percent_of_the_most_a_second() {
    let mut r = songs_rig(1);
    hurt(&mut r, 0, 100, 200);
    set_timers(&mut r, 0, (0, 0, 120), 0);
    let hp = hp_over(&mut r, 0, 130);
    let id = st(&mut r.e).players.id(ME);
    assert_eq!(hp.last(), Some(&104), "two pulses of 2");
    let steps: Vec<u32> = hp.windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(steps.iter().filter(|d| **d == 2).count(), 2);
    assert_eq!(steps.iter().filter(|d| **d == 0).count(), 127);
    assert_eq!(healed(&r), vec![(id, 2, Some(id)), (id, 2, Some(id))]);
}

#[test]
fn the_regen_song_heals_at_least_one_and_never_past_the_most() {
    let mut r = songs_rig(1);
    hurt(&mut r, 0, 10, 50);
    set_timers(&mut r, 0, (0, 0, 120), 0);
    assert_eq!(
        hp_over(&mut r, 0, 130).last(),
        Some(&12),
        "1 a pulse at max 50"
    );
    let mut r = songs_rig(1);
    hurt(&mut r, 0, 199, 200);
    set_timers(&mut r, 0, (0, 0, 120), 0);
    assert_eq!(hp_over(&mut r, 0, 130).last(), Some(&200));
    assert_eq!(
        healed(&r).len(),
        1,
        "the second pulse is at full hit points"
    );
    assert_eq!(healed(&r)[0].1, 1);
}

#[test]
fn the_regen_song_names_its_singer_and_skips_a_downed_receiver() {
    let mut r = songs_rig(2);
    hurt(&mut r, 1, 100, 200);
    set_timers(&mut r, 1, (0, 0, 120), 0);
    hp_over(&mut r, 1, 130);
    let (a, b) = {
        let s = st(&mut r.e);
        (s.players.id(slot(0)), s.players.id(slot(1)))
    };
    assert_eq!(healed(&r), vec![(b, 2, Some(a)), (b, 2, Some(a))]);
    let mut r = songs_rig(2);
    hurt(&mut r, 1, 0, 200);
    set_timers(&mut r, 1, (0, 0, 120), 0);
    assert_eq!(hp_over(&mut r, 1, 130).last(), Some(&0));
    assert!(healed(&r).is_empty());
}

#[test]
fn a_timer_counts_down_and_clears_its_source_at_zero() {
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (3, 2, 1), 1);
    bare_tick(&mut r, Input::default());
    assert_eq!(timers_of(&mut r, 1), (2, 1, 0));
    assert_eq!(sources_of(&mut r, 1), (1, 1, 0));
    bare_tick(&mut r, Input::default());
    assert_eq!(timers_of(&mut r, 1), (1, 0, 0));
    assert_eq!(sources_of(&mut r, 1), (1, 0, 0));
    bare_tick(&mut r, Input::default());
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0));
    assert_eq!(sources_of(&mut r, 1), (0, 0, 0));
}

#[test]
fn only_the_receivers_own_runs_read_the_attack_song() {
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (600, 0, 0), 0);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules")
    };
    use crate::sim::entity::Who;
    use crate::sim::player::attack_pct;
    assert_eq!(attack_pct(world, state, Who::Player(slot(1)), slot(1)), 20);
    assert_eq!(attack_pct(world, state, Who::Player(slot(0)), slot(0)), 0);
    assert_eq!(attack_pct(world, state, Who::Enemy(0), slot(1)), 0);
}

// ---- G. Down ----

#[test]
fn a_down_ends_the_players_own_timers_and_keeps_the_ones_it_set() {
    let mut r = songs_rig(2);
    set_timers(&mut r, 0, (50, 60, 70), 1);
    set_timers(&mut r, 1, (50, 60, 70), 0);
    hurt(&mut r, 0, 0, 200);
    bare_tick(&mut r, Input::default());
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
    assert_eq!(sources_of(&mut r, 0), (0, 0, 0));
    assert_eq!(timers_of(&mut r, 1), (49, 59, 69));
    assert_eq!(sources_of(&mut r, 1), (0, 0, 0));
    hurt(&mut r, 0, 100, 200);
    bare_tick(&mut r, Input::default());
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0), "a stand holds none");
}

#[test]
fn a_standing_player_keeps_its_timers_and_a_songless_world_never_clears() {
    let mut r = songs_rig(1);
    set_timers(&mut r, 0, (50, 60, 70), 0);
    bare_tick(&mut r, Input::default());
    assert_eq!(timers_of(&mut r, 0), (49, 59, 69));
    let mut none = rig_party(&Setup::new(Vec::new()), 1, 1);
    none.at = vec![FAR];
    set_timers(&mut none, 0, (50, 60, 70), 0);
    hurt(&mut none, 0, 0, 200);
    bare_tick(&mut none, Input::default());
    assert_eq!(timers_of(&mut none, 0), (50, 60, 70));
}

// ---- D. The support credit ----

/// The `buffed_by` of every landed hit of player `i`'s first main press.
fn buffers(r: &mut Rig, i: u8) -> Vec<Option<EntityId>> {
    r.lead = i;
    r.at = vec![REACH];
    r.walk_for(&[i], "A", 40);
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                buffed_by,
                repeat: false,
                ..
            } => Some(*buffed_by),
            _ => None,
        })
        .collect()
}

fn id_of(r: &mut Rig, i: u8) -> EntityId {
    st(&mut r.e).players.id(slot(i))
}

fn atk_up(r: &mut Rig, on: u8, from: u8) {
    let s = st(&mut r.e);
    let source = s.players.id(slot(from));
    s.add_status(
        crate::sim::entity::Who::Player(slot(on)),
        StatusKind::AtkUp,
        source,
        20,
        1_000,
        &mut Vec::new(),
    );
}

#[test]
fn a_hit_under_an_allys_attack_song_credits_the_singer() {
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (600, 0, 0), 0);
    let p0 = id_of(&mut r, 0);
    let hits = buffers(&mut r, 1);
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|b| *b == Some(p0)), "{hits:?}");
    // The singer's own hit under the same song names no one; nor does a hit after the timer.
    let mut r = songs_rig(2);
    set_timers(&mut r, 0, (600, 0, 0), 0);
    assert!(buffers(&mut r, 0).iter().all(Option::is_none));
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (0, 0, 0), 0);
    assert!(buffers(&mut r, 1).iter().all(Option::is_none));
}

#[test]
fn an_atk_up_status_is_credited_before_the_song() {
    let mut r = songs_rig(3);
    set_timers(&mut r, 1, (600, 0, 0), 0);
    atk_up(&mut r, 1, 2);
    let p2 = id_of(&mut r, 2);
    assert!(buffers(&mut r, 1).iter().all(|b| *b == Some(p2)));
    // An atk-up the receiver gave itself is no buffer: the song's singer is.
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (600, 0, 0), 0);
    atk_up(&mut r, 1, 1);
    let p0 = id_of(&mut r, 0);
    assert!(buffers(&mut r, 1).iter().all(|b| *b == Some(p0)));
    // A song the receiver sang for itself credits no one.
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (600, 0, 0), 1);
    assert!(buffers(&mut r, 1).iter().all(Option::is_none));
}

#[test]
fn a_solo_run_and_the_other_songs_credit_no_one() {
    let mut r = songs_rig(1);
    set_timers(&mut r, 0, (600, 0, 0), 0);
    assert!(buffers(&mut r, 0).iter().all(Option::is_none));
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (0, 600, 600), 0);
    assert!(buffers(&mut r, 1).iter().all(Option::is_none));
}

#[test]
fn the_ledger_credits_the_singer_with_the_damage_and_the_heal() {
    let mut r = songs_rig(2);
    set_timers(&mut r, 1, (600, 0, 0), 0);
    buffers(&mut r, 1);
    let mut stats = crate::ledger::PlayerStats::default();
    let events: Vec<DomainEvent> = r.log.iter().map(|(_, e)| e.clone()).collect();
    stats.fold(&events);
    let dealt = stats.slot(slot(1)).damage_dealt;
    assert!(dealt > 0);
    assert_eq!(stats.slot(slot(0)).support, dealt);
    assert_eq!(stats.slot(slot(1)).support, 0);
    // An ally's regen pulse is support by the amount; a self-sung one is none.
    let mut r = songs_rig(2);
    hurt(&mut r, 1, 100, 200);
    set_timers(&mut r, 1, (0, 0, 120), 0);
    hp_over(&mut r, 1, 130);
    let mut stats = crate::ledger::PlayerStats::default();
    let events: Vec<DomainEvent> = r.log.iter().map(|(_, e)| e.clone()).collect();
    stats.fold(&events);
    assert_eq!(stats.slot(slot(0)).support, 4);
    let mut r = songs_rig(2);
    hurt(&mut r, 1, 100, 200);
    set_timers(&mut r, 1, (0, 0, 120), 1);
    hp_over(&mut r, 1, 130);
    let mut stats = crate::ledger::PlayerStats::default();
    let events: Vec<DomainEvent> = r.log.iter().map(|(_, e)| e.clone()).collect();
    stats.fold(&events);
    assert_eq!(stats.slot(slot(1)).support, 0);
}

// ---- E. Lengths ----

/// A beat that holds the ticks of a script on it (ON) or off it (OFF): `tick_aligned` sets the
/// anchor before each tick.
const ON: bool = true;
const OFF: bool = false;

fn beat_with(on: bool, effects: Value) -> Value {
    let (period, window) = if on { (120, 59) } else { (120, 1) };
    json!({ "type": "beat", "period_ticks": period, "window_ticks": window, "snap_ticks": 0,
        "on_beat_pct": 20, "effects": effects })
}

fn stored_with(step: Value, song_pct: u32) -> Value {
    json!({ "type": "stored_finisher", "step": step, "slots": 1, "song_pct": song_pct })
}

fn long_songs() -> Value {
    let mut s = songs_json();
    s["regen"]["ticks"] = json!(3_000);
    s
}

fn rig_of(kinds: Vec<Value>, songs: Value, players: u8) -> Rig {
    let setup = Setup::new(kinds)
        .smash_effect(Value::Null)
        .songs(songs)
        .unchecked();
    let mut r = rig_party(&setup, 1, players);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    // The beat's phase is read as ticks since its anchor: let a period pass first.
    r.idle(130);
    r
}

/// The beat's anchor so that the next tick is on the beat (`on`) or off it.
fn align(r: &mut Rig, on: bool) {
    r.align_for(120, if on { 0 } else { 60 });
}

/// `Rig::walk_for` for player 0 with the beat aligned before every tick.
fn walk_aligned(r: &mut Rig, presses: &str, on: bool, tail: u32) {
    let base = r.depth();
    for (i, p) in presses.chars().enumerate() {
        let mut waited = 0;
        align(r, on);
        r.tick(Input::default());
        align(r, on);
        r.tick(press(p == 'B'));
        while usize::from(r.depth()) < usize::from(base) + i + 1 {
            align(r, on);
            r.tick(Input::default());
            waited += 1;
            assert!(waited < 300, "the press {p} at {i} is never taken");
        }
    }
    for _ in 0..tail {
        align(r, on);
        r.tick(Input::default());
    }
}

/// Ticks until some player hears a song and returns player `i`'s timers then.
fn heard(r: &mut Rig, i: u8) -> (u16, u16, u16) {
    for _ in 0..300 {
        if (0..3)
            .any(|j| slot(j).get() < st(&mut r.e).players.len() && timers_of(r, j) != (0, 0, 0))
        {
            return timers_of(r, i);
        }
        r.tick(Input::default());
    }
    panic!("no song is played");
}

/// Plays `presses` from neutral and returns the timers of the tick the song is heard.
fn played(r: &mut Rig, presses: &str, on: bool) -> (u16, u16, u16) {
    walk_aligned(r, presses, on, 0);
    heard(r, 0)
}

const LONG: u16 = PLAYED + 60;

#[test]
fn an_on_beat_smash_plays_its_song_longer_by_song_ticks() {
    let beat = |on| beat_with(on, json!([{ "type": "song_ticks", "ticks": 60 }]));
    let mut r = rig_of(vec![beat(ON)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAB", ON), (LONG, 0, 0));
    let mut r = rig_of(vec![beat(OFF)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAB", OFF), (PLAYED, 0, 0));
    let mut r = rig_of(vec![beat(ON)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAAB", ON), (0, LONG, 0));
    // An on-beat AB plays none.
    let mut r = rig_of(vec![beat(ON)], songs_json(), 1);
    walk_aligned(&mut r, "AB", ON, 200);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

#[test]
fn a_style_naming_no_song_ticks_leaves_the_length() {
    let mut r = rig_of(vec![beat_with(ON, json!([]))], songs_json(), 1);
    assert_eq!(played(&mut r, "AAB", ON), (PLAYED, 0, 0));
}

/// Plays AAAAAB to store it, ends the combo, clears the timers, and releases it with a lone B;
/// the regen timer of the tick the song is heard.
fn released_regen(r: &mut Rig, on: bool) -> u16 {
    walk_aligned(r, "AAAAAB", on, 0);
    r.reset_combo();
    set_timers(r, 0, (0, 0, 0), 0);
    walk_aligned(r, "B", on, 0);
    heard(r, 0).2
}

#[test]
fn a_released_smash_plays_its_song_longer_by_song_pct() {
    let stored = || stored_with(json!(["main", "main", "main", "main", "main", "smash"]), 50);
    let mut r = rig_of(vec![stored()], songs_json(), 1);
    assert_eq!(released_regen(&mut r, OFF), 899);
    // Played by the combo it is the plain song.
    let mut r = rig_of(vec![stored()], songs_json(), 1);
    assert_eq!(played(&mut r, "AAAAAB", OFF), (0, 0, PLAYED));
    // On the beat as well: (600 + 60) * 150 / 100.
    let kinds = |on| {
        vec![
            beat_with(on, json!([{ "type": "song_ticks", "ticks": 60 }])),
            stored(),
        ]
    };
    let mut r = rig_of(kinds(ON), songs_json(), 1);
    assert_eq!(released_regen(&mut r, ON), 989);
    // A base song of 3,000 holds at 3,600.
    let mut r = rig_of(kinds(ON), long_songs(), 1);
    assert_eq!(released_regen(&mut r, ON), 3_599);
}

#[test]
fn a_stored_ab_plays_no_song() {
    let mut r = rig_of(
        vec![stored_with(json!(["main", "smash"]), 50)],
        songs_json(),
        1,
    );
    walk_aligned(&mut r, "AB", OFF, 0);
    r.reset_combo();
    walk_aligned(&mut r, "B", OFF, 300);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

#[test]
fn song_below_also_plays_the_next_shorter_song() {
    let beat = |on| {
        beat_with(
            on,
            json!([{ "type": "song_ticks", "ticks": 60 }, { "type": "song_below" }]),
        )
    };
    let mut r = rig_of(vec![beat(ON)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAAAAB", ON), (0, LONG, LONG));
    let mut r = rig_of(vec![beat(ON)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAAB", ON), (LONG, LONG, 0));
    let mut r = rig_of(vec![beat(ON)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAB", ON), (LONG, 0, 0));
    // Off the beat each plays its own alone.
    let mut r = rig_of(vec![beat(OFF)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAAAAB", OFF), (0, 0, PLAYED));
    let mut r = rig_of(vec![beat(OFF)], songs_json(), 1);
    assert_eq!(played(&mut r, "AAAB", OFF), (0, PLAYED, 0));
}

#[test]
fn the_shorter_song_reaches_the_allies_in_range_and_no_other() {
    let beat = || beat_with(ON, json!([{ "type": "song_below" }]));
    let mut r = rig_of(vec![beat()], songs_json(), 3);
    place_at(&mut r, 0, 0);
    place_at(&mut r, 1, 100);
    place_at(&mut r, 2, 500);
    assert_eq!(played(&mut r, "AAAB", ON), (PLAYED, PLAYED, 0));
    assert_eq!(timers_of(&mut r, 1), (PLAYED, PLAYED, 0));
    assert_eq!(timers_of(&mut r, 2), (0, 0, 0));
}

#[test]
fn a_smash_with_no_song_of_its_own_plays_no_song_below() {
    let beat = || beat_with(ON, json!([{ "type": "song_below" }]));
    let mut r = rig_of(vec![beat()], songs_json(), 1);
    walk_aligned(&mut r, "AAAAB", ON, 200);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

// ---- F. per_song ----

fn song_gauge(per_song: u32, step_cap: u32) -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 0, "step_cap": step_cap,
        "per_song": per_song,
        "spend": { "type": "full_smash", "attack": { "preset": { "id": "slash", "args": [] } } } })
}

/// `(amount, value, full)` of every `GaugeFilled` of the log.
fn fills(r: &Rig) -> Vec<(u32, u32, bool)> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::GaugeFilled {
                amount,
                value,
                full,
                ..
            } => Some((*amount, *value, *full)),
            _ => None,
        })
        .collect()
}

fn gauge_of(r: &mut Rig) -> (u32, u32) {
    let c = &st(&mut r.e).players[ME].combat;
    (c.weapon_gauge, c.gauge_step_fill)
}

#[test]
fn each_song_played_fills_the_singers_gauge_once() {
    // Two receivers, one fill.
    let mut r = rig_of(vec![song_gauge(5, 20)], songs_json(), 2);
    place_at(&mut r, 0, 0);
    place_at(&mut r, 1, 100);
    sing(&mut r, 0, "AAB");
    assert_eq!(fills(&r), vec![(5, 5, false)]);
    assert_eq!(gauge_of(&mut r), (5, 0), "the step's own fill is untouched");
    // The song below is one more song: one event each.
    let kinds = vec![
        song_gauge(5, 20),
        beat_with(ON, json!([{ "type": "song_below" }])),
    ];
    let mut r = rig_of(kinds, songs_json(), 1);
    assert_eq!(played(&mut r, "AAAAAB", ON), (0, PLAYED, PLAYED));
    assert_eq!(fills(&r), vec![(5, 5, false), (5, 10, false)]);
    assert_eq!(gauge_of(&mut r).0, 10);
}

#[test]
fn the_fill_stops_at_the_bar_and_ignores_the_step_cap() {
    let mut r = rig_of(vec![song_gauge(5, 20)], songs_json(), 1);
    st(&mut r.e).players[ME].combat.weapon_gauge = 98;
    sing(&mut r, 0, "AAB");
    assert_eq!(fills(&r), vec![(2, 100, true)]);
    // The first song fills the bar; the song below finds it full and adds no event.
    let kinds = vec![
        song_gauge(5, 20),
        beat_with(ON, json!([{ "type": "song_below" }])),
    ];
    let mut r = rig_of(kinds, songs_json(), 1);
    st(&mut r.e).players[ME].combat.weapon_gauge = 95;
    assert_eq!(played(&mut r, "AAAAAB", ON), (0, PLAYED, PLAYED));
    assert_eq!(fills(&r), vec![(5, 100, true)]);
    assert_eq!(gauge_of(&mut r).0, 100);
    // A step cap of 1 does not hold it.
    let mut r = rig_of(vec![song_gauge(5, 1)], songs_json(), 1);
    sing(&mut r, 0, "AAB");
    assert_eq!(fills(&r), vec![(5, 5, false)]);
}

#[test]
fn no_gauge_and_a_per_song_of_nothing_fill_nothing() {
    let mut r = rig_of(vec![song_gauge(0, 20)], songs_json(), 1);
    sing(&mut r, 0, "AAB");
    assert!(fills(&r).is_empty());
    assert_eq!(gauge_of(&mut r), (0, 0));
    let mut r = rig_of(vec![], songs_json(), 1);
    sing(&mut r, 0, "AAB");
    assert!(fills(&r).is_empty());
}

// ---- I. Proofs ----

/// The script of the dormancy proof: a main press then a smash (AB), a long gap, again.
fn ab_script() -> Vec<Input> {
    let mut script = Vec::new();
    for _ in 0..6 {
        script.push(Input::default());
        script.push(press(false));
        script.extend([Input::default(); 22]);
        script.push(press(true));
        script.extend([Input::default(); 126]);
    }
    script
}

/// Plays `script` on both rigs in step: every tick's hash, and in the end the events and streams.
fn same_play(a: &mut Rig, b: &mut Rig, script: &[Input]) {
    for (t, input) in script.iter().enumerate() {
        a.tick(*input);
        b.tick(*input);
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {t}");
    }
    assert_eq!(a.log, b.log, "the same events");
    assert_eq!(
        format!("{:?}", st(&mut a.e).rng),
        format!("{:?}", st(&mut b.e).rng),
        "the same streams"
    );
}

#[test]
fn songs_on_paths_the_script_never_completes_play_as_a_songless_world() {
    let named = Setup::new(vec![song_gauge(5, 20)])
        .smash_effect(Value::Null)
        .songs(songs_json())
        .unchecked();
    let none = Setup::new(vec![song_gauge(5, 20)])
        .smash_effect(Value::Null)
        .unchecked();
    let (mut a, mut b) = (rig(&named, 1), rig(&none, 1));
    for r in [&mut a, &mut b] {
        r.at = vec![REACH];
    }
    same_play(&mut a, &mut b, &ab_script());
    assert!(!a.log.is_empty(), "the script lands hits");
    assert!(a.steps.contains(&(Press::Smash, 2)), "AB is played");
    assert_eq!(timers_of(&mut a, 0), (0, 0, 0));
}

#[test]
fn the_paths_the_songs_name_move_the_hash_raise_each_timer_and_fill_the_gauge() {
    let named = Setup::new(vec![song_gauge(5, 20)])
        .smash_effect(Value::Null)
        .songs(songs_json())
        .unchecked();
    let none = Setup::new(vec![song_gauge(5, 20)])
        .smash_effect(Value::Null)
        .unchecked();
    let (mut a, mut b) = (rig(&named, 1), rig(&none, 1));
    let mut seen = (0, 0, 0);
    for presses in ["AAB", "AAAB", "AAAAAB"] {
        for r in [&mut a, &mut b] {
            r.at = vec![FAR];
            r.reset_combo();
            r.walk(presses, 0);
        }
        let t = heard(&mut a, 0);
        seen = (seen.0.max(t.0), seen.1.max(t.1), seen.2.max(t.2));
        a.reset_combo();
        b.reset_combo();
        set_timers(&mut a, 0, (0, 0, 0), 0);
    }
    assert_eq!(seen, (PLAYED, PLAYED, PLAYED));
    assert_eq!(gauge_of(&mut a).0, 15);
    assert_eq!(gauge_of(&mut b).0, 0);
    assert_ne!(a.e.state_hash(), b.e.state_hash());
}

#[test]
fn a_savepoint_keeps_running_songs() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 22);
    let setup = Setup::new(Vec::new()).songs(songs_json()).unchecked();
    let mut r = rig(&setup, 1);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    hurt(&mut r, 0, 100, 200);
    set_timers(&mut r, 0, (300, 200, 100), 0);
    bare_tick(&mut r, Input::default());
    let mut b = restored_rig(&r, &setup);
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..120 {
        bare_tick(&mut r, Input::default());
        bare_tick(&mut b, Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    assert_eq!(timers_of(&mut r, 0), (179, 79, 0));
    assert_eq!(timers_of(&mut b, 0), (179, 79, 0));
    assert!(!healed(&r).is_empty(), "the regen pulses");
    assert_eq!(healed(&r), healed(&b), "the regen pulses agree");
}

// ---- A. What plays none ----

#[test]
fn the_dash_branch_plays_none() {
    let mut r = songs_rig(1);
    r.walk("AAB", 0);
    st(&mut r.e).players[ME].combo.dash = true;
    r.idle(200);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

#[test]
fn a_step_with_a_hold_plays_none() {
    let setup = Setup::new(Vec::new())
        .songs(songs_json())
        .with("AAB", "hold", hold_of())
        .unchecked();
    let mut r = rig_party(&setup, 1, 1);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    r.walk("AAB", 300);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

#[test]
fn a_step_cancelled_by_an_evade_plays_none() {
    let mut r = songs_rig(1);
    r.walk("AAB", 0);
    // The smash is taken: run its wind-up, then evade on a tick that finds the run inside its
    // last active phase, strictly before that phase ends.
    for _ in 0..60 {
        if in_last_active(&mut r) {
            break;
        }
        r.tick(Input::default());
    }
    assert!(
        in_last_active(&mut r),
        "the run reaches its last active phase"
    );
    assert_eq!(
        timers_of(&mut r, 0),
        (0, 0, 0),
        "and has played nothing yet"
    );
    r.tick(Input {
        evade: true,
        ..Input::default()
    });
    r.idle(200);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

#[test]
fn two_singers_share_one_timer_and_the_later_one_is_its_source() {
    let mut r = songs_rig(2);
    place_at(&mut r, 0, 0);
    place_at(&mut r, 1, 50);
    sing(&mut r, 0, "AAB");
    r.reset_combo();
    r.lead = 1;
    r.walk_for(&[1], "AAB", 0);
    for _ in 0..300 {
        if sources_of(&mut r, 1).0 == 1 {
            break;
        }
        r.tick_who(&[1], Input::default());
    }
    assert_eq!(timers_of(&mut r, 0).0, PLAYED);
    assert_eq!(timers_of(&mut r, 1).0, PLAYED);
    assert_eq!(sources_of(&mut r, 0).0, 1);
    assert_eq!(sources_of(&mut r, 1).0, 1);
}

/// A receiver downed on the very tick of a pulse is not healed (the clear comes after the
/// pulse in the same update, so only the pulse's own test keeps it down).
#[test]
fn a_downed_receiver_is_not_healed_on_a_pulse_tick() {
    for offset in [0, 1] {
        let mut r = songs_rig(2);
        hurt(&mut r, 1, 0, 200);
        set_timers(&mut r, 1, (0, 0, 120), 0);
        let s = st(&mut r.e);
        s.tick = (s.tick / 60 + 2) * 60 - offset;
        let hp = hp_over(&mut r, 1, 3);
        assert_eq!(hp, vec![0, 0, 0], "offset {offset}");
        assert!(healed(&r).is_empty(), "offset {offset}");
    }
}

/// The regen pulse lands exactly on the tick the global clock is a multiple of 60: none one tick
/// before or after, 102 at the first pulse and 104 at the second.
#[test]
fn the_regen_pulse_lands_on_the_clock_and_nowhere_else() {
    let mut r = songs_rig(1);
    hurt(&mut r, 0, 100, 200);
    set_timers(&mut r, 0, (0, 0, 300), 0);
    let s = st(&mut r.e);
    s.tick = (s.tick / 60 + 2) * 60 - 3;
    let mut hps = Vec::new();
    for _ in 0..130 {
        let before = st(&mut r.e).players[ME].hp;
        bare_tick(&mut r, Input::default());
        let s = st(&mut r.e);
        let (hp, clock) = (s.players[ME].hp, s.tick);
        // The heal lands on the step that ends on a multiple of 60, and on none other.
        assert_eq!(hp != before, clock % 60 == 0, "clock {clock}");
        if hp != before {
            hps.push(hp);
        }
    }
    assert_eq!(hps, vec![102, 104, 106]);
}

/// A song named on a lone smash (depth 1): the dash branch's smash, pressed right after an evade,
/// has the same path and depth and plays none; the same smash from neutral plays it.
#[test]
fn the_dash_branchs_smash_plays_none_where_the_combos_plays() {
    let mut s = songs_json();
    s["attack"]["step"] = json!(["smash"]);
    let setup = Setup::new(Vec::new()).songs(s).unchecked();
    let mut plain = rig_party(&setup, 1, 1);
    plain.at = vec![FAR];
    plain.walk("B", 0);
    assert_eq!(heard(&mut plain, 0), (PLAYED, 0, 0), "from neutral");
    let mut r = rig_party(&setup, 1, 1);
    r.at = vec![FAR];
    r.idle(2);
    r.tick(Input {
        evade: true,
        move_x: 100,
        ..Input::default()
    });
    let mut taken = false;
    for _ in 0..40 {
        r.tick(press(true));
        r.tick(Input::default());
        if r.depth() == 1 {
            taken = true;
            break;
        }
    }
    assert!(taken, "a smash is taken after the evade");
    assert!(st(&mut r.e).players[ME].combo.dash, "in the dash branch");
    r.idle(300);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

// ---- C1: whose runs carry the attack song, and the timer's edge ----

/// The `atk_up_pct` of the run `owner` starts (a rune's attack for the player) with the attack
/// timer of player 0 at `timer`, in a world with its companions.
fn started_atk_up(timer: u16, owner: crate::sim::entity::Who) -> u32 {
    use crate::sim::entity::Who;
    let setup = Setup::new(Vec::new()).songs(songs_json()).unchecked();
    let mut r = rig_party(&setup, 1, 1);
    set_timers(&mut r, 0, (timer, 0, 0), 0);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules")
    };
    let mut ev = Vec::new();
    let before = state.runs.len();
    let started = if owner == Who::Player(ME) {
        let attack = world.rune_attacks[usize::from(crate::rune::Rune::Explosion.index())]
            .expect("an attack");
        let (at, facing) = (state.players[ME].at, state.players[ME].facing);
        crate::sim::attacks::start_rune(world, state, ME, 3, at, facing, attack, 1_000, &mut ev)
    } else {
        // The Sword's first step's attack is compiled with the world.
        let attack = world
            .weapon_of(state, ME)
            .and_then(|w| w.combo.get(false))
            .map(|step| step.attack.clone())
            .expect("a step");
        crate::sim::attacks::start(
            world,
            state,
            owner,
            5,
            Who::Player(ME),
            &attack,
            1_000,
            &mut ev,
        )
    };
    assert!(started, "the run starts");
    assert_eq!(state.runs.len(), before + 1);
    state.runs[before].atk_up_pct
}

#[test]
fn a_rune_run_of_the_receiver_carries_the_attack_song_and_no_other_owners_do() {
    use crate::sim::entity::Who;
    assert_eq!(
        started_atk_up(600, Who::Player(ME)),
        20,
        "the rune's attack"
    );
    assert_eq!(started_atk_up(0, Who::Player(ME)), 0, "no timer");
    assert_eq!(started_atk_up(600, Who::Enemy(0)), 0, "an enemy's run");
    assert_eq!(
        started_atk_up(600, Who::Companion(0)),
        0,
        "a companion's run"
    );
}

/// The timers count down before the press is read: a timer of 2 at the start of the tick is 1
/// when the run starts and carries the song; a timer of 1 is 0 and starts a plain run.
#[test]
fn the_attack_song_ends_at_its_timer_not_a_tick_later() {
    let hit = |timer: u16| {
        let mut r = songs_rig(1);
        r.at = vec![REACH];
        r.tick(Input::default());
        set_timers(&mut r, 0, (timer, 0, 0), 0);
        r.tick(press(false));
        r.idle(60);
        r.dealt
    };
    let plain = hit(0);
    assert_eq!(hit(1), plain);
    assert_eq!(hit(2), plain + plain * 20 / 100);
}

// ---- Review additions ----

#[test]
fn a_tempo_stack_and_the_speed_song_add_under_the_one_cap() {
    let setup = Setup::new(vec![super::beat_tests::tempo_kind(false)])
        .songs(songs_json())
        .unchecked();
    let speed = |timer: u16| {
        let mut r = rig_party(&setup, 1, 1);
        r.at = vec![FAR];
        st(&mut r.e).companions.clear();
        set_timers(&mut r, 0, (0, timer, 0), 0);
        st(&mut r.e).players[ME].combat.combo_tempo = 1;
        r.tick(Input::default());
        r.tick(press(false));
        for _ in 0..10 {
            if let Some(x) = st(&mut r.e)
                .runs
                .iter()
                .find(|x| x.slot == crate::sim::player::COMBO_SLOT)
            {
                return x.speed_pct;
            }
            r.tick(Input::default());
        }
        panic!("no combo run");
    };
    let plain = speed(0);
    assert_eq!(speed(600), plain + 15, "the song adds to the tempo's 5");
    // The tempo's 5 is in `plain` (the stack survives the press): compare with the no-tempo rig.
    assert_eq!(plain, first_run_speed(0, None) + 5);
    assert_eq!(speed(600), first_run_speed(600, None) + 5);
}

/// A style naming songs' effects with no song in the base tree plays as a plain world: the same
/// hash every tick over the three song paths, and with a player downed.
#[test]
fn a_songless_world_with_song_styles_hashes_as_a_plain_one_every_tick() {
    let styled = Setup::new(vec![
        song_gauge(5, 20),
        beat_with(ON, json!([{ "type": "song_below" }])),
    ])
    .smash_effect(Value::Null)
    .unchecked();
    let plain = Setup::new(vec![song_gauge(0, 20), beat_with(ON, json!([]))])
        .smash_effect(Value::Null)
        .unchecked();
    let (mut a, mut b) = (rig(&styled, 1), rig(&plain, 1));
    let mut script = Vec::new();
    for presses in ["AAB", "AAAB", "AAAAAB"] {
        for p in presses.chars() {
            script.push(press(p == 'B'));
            script.extend([Input::default(); 25]);
        }
        script.extend([Input::default(); 150]);
    }
    same_play(&mut a, &mut b, &script);
    assert_eq!(timers_of(&mut a, 0), (0, 0, 0));
    // A downed player: the same hash, tick after tick.
    for r in [&mut a, &mut b] {
        st(&mut r.e).players[ME].hp = 0;
    }
    same_play(&mut a, &mut b, &[Input::default(); 120]);
}

#[test]
fn a_stored_song_pct_changes_nothing_for_a_smash_the_combo_plays() {
    let stored = stored_with(json!(["main", "main", "main", "main", "main", "smash"]), 50);
    let mut r = rig_of(vec![stored], songs_json(), 1);
    assert_eq!(played(&mut r, "AAB", OFF), (PLAYED, 0, 0));
}

/// A song finishing at a full bar finds it full: no event and no change.
#[test]
fn a_song_played_at_a_full_bar_adds_nothing() {
    let mut r = rig_of(vec![song_gauge(5, 20)], songs_json(), 1);
    r.walk("AAB", 0);
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    assert_eq!(heard(&mut r, 0), (PLAYED, 0, 0));
    assert!(fills(&r).is_empty());
    assert_eq!(gauge_of(&mut r), (100, 0));
}

/// The parser refuses a regen of 0 at its path, so the heal's `max(1, ...)` is never asked to
/// heal nothing.
#[test]
fn a_regen_song_of_zero_is_refused_at_its_path() {
    let mut weapons = Setup::new(Vec::new()).value()["weapons"].clone();
    let w = weapons["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .unwrap();
    let mut s = songs_json();
    s["regen"]["pct"] = json!(0);
    w["trees"][0]["weapon"]["songs"] = s;
    let bytes = serde_json::to_vec(&weapons).unwrap();
    let crate::validate::Error::Invalid(issues) =
        crate::weapons::Weapons::parse(&bytes, crate::version::Versions::CURRENT)
            .expect_err("refused")
    else {
        panic!("an invalid pack")
    };
    assert!(
        issues
            .iter()
            .any(|i| i.path.ends_with("trees[0].weapon.songs.regen.pct")
                && i.message.contains("1 to 10 (found 0)")),
        "{issues:?}"
    );
}

/// Auto mode replays the last hand-played combo (AAB here) at a target; the path alone decides,
/// so the attack song plays again.
#[test]
fn auto_mode_plays_the_path_it_replays() {
    let mut r = songs_rig(1);
    r.at = vec![REACH];
    r.walk("AAB", 0);
    r.reset_combo();
    set_timers(&mut r, 0, (0, 0, 0), 0);
    let target = r.foes[0];
    let from = r.steps.len();
    let mut rose = false;
    for _ in 0..400 {
        st(&mut r.e).players[ME].target = Some(target);
        r.tick(Input {
            auto: true,
            ..Input::default()
        });
        if timers_of(&mut r, 0) != (0, 0, 0) {
            rose = true;
            break;
        }
    }
    assert!(rose, "auto's AAB plays the attack song");
    assert_eq!(timers_of(&mut r, 0), (PLAYED, 0, 0));
    assert_eq!(
        r.steps[from..],
        [(Press::Main, 1), (Press::Main, 2), (Press::Smash, 3)]
    );
}

/// A combo the encore starts two deep (a smash pressed first plays AAB) plays the song by path.
#[test]
fn an_encore_started_combo_plays_its_song() {
    let encore = json!({ "type": "encore", "step": ["main","main","main","main","main","smash"],
        "skip_presses": 2, "ticks": 180, "speed_pct": 25 });
    let setup = Setup::new(vec![encore])
        .songs(songs_json())
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig_party(&setup, 1, 1);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    let c = &mut st(&mut r.e).players[ME].combat;
    c.encore_ticks = 600;
    c.encore_ready = 1;
    r.walk("B", 0);
    assert_eq!(r.steps, [(Press::Smash, 3)], "the encore starts AAB");
    assert_eq!(heard(&mut r, 0), (PLAYED, 0, 0));
}

/// A savepoint written with a timer running on an ally (source 0) and the singer's own restores
/// to an equal hash; the two tick on alike, the pulses and the countdown agreeing.
#[test]
fn a_savepoint_keeps_a_song_running_on_an_ally() {
    let setup = Setup::new(Vec::new()).songs(songs_json()).unchecked();
    let mut r = rig_party(&setup, 1, 2);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    hurt(&mut r, 1, 100, 200);
    set_timers(&mut r, 0, (300, 0, 0), 0);
    set_timers(&mut r, 1, (200, 150, 100), 0);
    bare_tick(&mut r, Input::default());
    let content = setup.content();
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let fresh = Engine::start_party_with(&run, &content, 2).expect("a run");
    let bytes = crate::savepoint::encode_state(&r.e);
    let (state, ledger, counted, stats) =
        crate::savepoint::decode_state(&bytes, &fresh).expect("the state decodes");
    let mut b = Rig {
        e: fresh.with_saved(state, ledger, counted, stats),
        at: r.at.clone(),
        lead: 0,
        foes: r.foes.clone(),
        boss: r.boss,
        flags: Vec::new(),
        hurt: 0,
        steps: Vec::new(),
        dealt: 0,
        log: Vec::new(),
        ticks: 0,
        hp_cap: None,
        hps: Vec::new(),
        trace: None,
    };
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..130 {
        bare_tick(&mut r, Input::default());
        bare_tick(&mut b, Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    assert_eq!(timers_of(&mut b, 1), (69, 19, 0));
    assert_eq!(sources_of(&mut b, 1), (0, 0, 0));
    assert_eq!(healed(&r), healed(&b), "the pulses agree");
    assert!(!healed(&b).is_empty());
}

// ---- G. The full-gauge soundwave plays every named song ----

/// A gauge a normal press fills at once, whose full-gauge attack (the soundwave) runs one
/// wind-up tick, `active` active ticks and six recovery ticks; `per_song` as named.
fn wave_gauge_active(per_song: Option<u32>, active: u32) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": active, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    if let Some(p) = per_song {
        g["per_song"] = json!(p);
    }
    g
}

fn wave_gauge(per_song: Option<u32>) -> Value {
    wave_gauge_active(per_song, 2)
}

/// A gauge that never fills within a script.
fn slow_gauge() -> Value {
    let mut g = wave_gauge(Some(5));
    g["per_step"] = json!(1);
    g
}

/// A stored finisher whose release at a full gauge joins the soundwave.
fn joined_kind(step: Value, song_pct: u32, joins: bool) -> Value {
    let mut k = stored_with(step, song_pct);
    if song_pct == 0 {
        k.as_object_mut().unwrap().remove("song_pct");
    }
    if joins {
        k["with_full_gauge"] = json!(true);
    }
    k
}

/// The tree's `AB`, `AAB` and `AAAAAB` run the soundwave's phases (1 wind-up, 2 active, 6
/// recovery), so a joined release's two runs end their last active phase on one tick.
fn same_phases() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "radius": 12000, "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 6 }] })
}

fn wave_setup(kinds: Vec<Value>, songs: Option<Value>) -> Setup {
    let setup = Setup::new(kinds)
        .smash_effect(Value::Null)
        .attack("AB", same_phases())
        .attack("AAB", same_phases())
        .attack("AAAAAB", same_phases());
    match songs {
        Some(songs) => setup.songs(songs),
        None => setup,
    }
    .unchecked()
}

fn wave_rig(kinds: Vec<Value>, songs: Value, players: u8) -> Rig {
    wave_rig_of(wave_setup(kinds, Some(songs)), players)
}

fn wave_rig_of(setup: Setup, players: u8) -> Rig {
    let mut r = rig_party(&setup, 1, players);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    r.idle(130);
    r
}

/// Player 0 holds the stored `step` and a full gauge, with the combo at rest, and one idle tick
/// before the press.
fn arm_release(r: &mut Rig, path: u32, depth: u8) {
    let p = &mut st(&mut r.e).players[ME];
    p.stored.clear();
    p.stored.push(StoredStep {
        path,
        depth,
        song: 0,
    });
    r.reset_combo();
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    r.idle(1);
}

const AB: (u32, u8) = (0b10, 2);
const AAB: (u32, u8) = (0b100, 3);
const AAAAAB: (u32, u8) = (0b10_0000, 6);

/// A joined release of the stored `step` (kind `AB`, `AAB` or `AAAAAB` as its tree path), with the
/// press just made and nothing ticked after it.
fn joined_rig(step: (u32, u8), song_pct: u32, per_song: Option<u32>, players: u8) -> Rig {
    let presses = ["main"; 5];
    let names = match step.1 {
        2 => json!(["main", "smash"]),
        3 => json!(["main", "main", "smash"]),
        _ => json!([
            presses[0], presses[1], presses[2], presses[3], presses[4], "smash"
        ]),
    };
    let mut r = wave_rig(
        vec![wave_gauge(per_song), joined_kind(names, song_pct, true)],
        songs_json(),
        players,
    );
    arm_release(&mut r, step.0, step.1);
    r.tick(press(true));
    r
}

/// `(slot, is_full_gauge_run)` of player 0's runs, in the order they run.
fn slot_flags(r: &mut Rig) -> Vec<(u8, bool)> {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules")
    };
    let id = state.players.id(ME);
    state
        .runs
        .iter()
        .filter(|x| x.owner == id)
        .map(|x| {
            (
                x.slot,
                crate::sim::hit_boxes::is_full_gauge_run(world, state, ME, x),
            )
        })
        .collect()
}

/// A plain full-gauge B: `lead` presses, then a full gauge and the B, ticked until a song is heard.
fn plain_wave(r: &mut Rig, lead: &str) -> (u16, u16, u16) {
    if !lead.is_empty() {
        r.walk(lead, 0);
    }
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    r.walk("B", 0);
    heard(r, 0)
}

#[test]
fn a_joined_release_plays_all_three_songs_at_the_waves_last_active_tick() {
    // AB is in no song, so every timer is the wave's. The tick before it, none.
    let mut r = joined_rig(AB, 0, None, 1);
    assert_eq!(
        slot_flags(&mut r),
        vec![(FULL_GAUGE_SLOT, true), (0, false)]
    );
    let mut before = (0, 0, 0);
    let mut ticks = 0;
    while timers_of(&mut r, 0) == (0, 0, 0) {
        before = timers_of(&mut r, 0);
        r.tick(Input::default());
        ticks += 1;
        assert!(ticks < 50, "the wave plays");
    }
    assert_eq!(before, (0, 0, 0));
    assert_eq!(timers_of(&mut r, 0), (PLAYED, PLAYED, PLAYED));
    assert_eq!(sources_of(&mut r, 0), (0, 0, 0));
    assert_eq!(ticks, 3, "wind-up 1 and active 2 after the press tick");
}

#[test]
fn the_stored_smashs_own_song_and_the_wave_restart_one_timer() {
    // AAB plays the attack song too; the wave's attack timer is restarted to the same length.
    let mut r = joined_rig(AAB, 0, None, 1);
    assert_eq!(heard(&mut r, 0), (PLAYED, PLAYED, PLAYED));
    // AAAAAB with song_pct 50: the stored smash plays second and lengthens regen to 900.
    let mut r = joined_rig(AAAAAB, 50, None, 1);
    assert_eq!(heard(&mut r, 0), (PLAYED, PLAYED, 899));
}

#[test]
fn a_plain_full_gauge_b_plays_all_three_and_not_the_paths_song() {
    // the retarget of `the_full_gauge_attack_plays_none`: a plain wave in the combo slot.
    let mut r = rig_of(vec![wave_gauge(Some(5))], songs_json(), 1);
    assert_eq!(plain_wave(&mut r, "AA"), (PLAYED, PLAYED, PLAYED));
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::GaugeSpent { .. })),
        "the full-gauge attack was played"
    );
    // A lone B at the root names no song of its own either.
    let mut r = rig_of(vec![wave_gauge(Some(5))], songs_json(), 1);
    assert_eq!(plain_wave(&mut r, ""), (PLAYED, PLAYED, PLAYED));
}

#[test]
fn the_wave_plays_the_songs_the_tree_names_and_no_others() {
    // by name, a tree naming two plays two, a tree naming one plays one.
    let mut two = songs_json();
    two.as_object_mut().unwrap().remove("speed");
    let mut r = rig_of(vec![wave_gauge(None)], two, 1);
    assert_eq!(plain_wave(&mut r, "AA"), (PLAYED, 0, PLAYED));
    let mut one = songs_json();
    for k in ["attack", "regen"] {
        one.as_object_mut().unwrap().remove(k);
    }
    let mut r = rig_of(vec![wave_gauge(None)], one, 1);
    assert_eq!(plain_wave(&mut r, "AA"), (0, PLAYED, 0));
}

#[test]
fn the_wave_plays_at_its_own_last_active_tick_not_the_stored_smashs() {
    // the wave's active phase is 8 ticks, the stored AAB's 2.
    let mut r = wave_rig(
        vec![
            wave_gauge_active(None, 8),
            joined_kind(json!(["main", "main", "smash"]), 0, true),
        ],
        songs_json(),
        1,
    );
    arm_release(&mut r, AAB.0, AAB.1);
    r.tick(press(true));
    // The stored smash plays its attack song first.
    assert_eq!(heard(&mut r, 0), (PLAYED, 0, 0));
    r.idle(4);
    assert_eq!(timers_of(&mut r, 0), (PLAYED - 4, 0, 0));
    r.tick(Input::default());
    assert_eq!(timers_of(&mut r, 0), (PLAYED, PLAYED, PLAYED));
}

#[test]
fn the_wave_reaches_up_players_inside_160_px_and_the_singer() {
    // plain wave: an ally 160 px away hears it, 161 does not, a downed one does not.
    for (x, down, want) in [
        (160, false, (PLAYED, PLAYED, PLAYED)),
        (161, false, (0, 0, 0)),
        (100, true, (0, 0, 0)),
    ] {
        let mut r = wave_rig(vec![wave_gauge(None)], songs_json(), 2);
        place_at(&mut r, 0, 0);
        place_at(&mut r, 1, x);
        if down {
            st(&mut r.e).players[slot(1)].hp = 0;
        }
        assert_eq!(plain_wave(&mut r, "AA"), (PLAYED, PLAYED, PLAYED));
        assert_eq!(timers_of(&mut r, 1), want, "ally at {x} px, down {down}");
    }
    let mut none = songs_json();
    none["reach_px"] = json!(0);
    let mut r = wave_rig(vec![wave_gauge(None)], none, 2);
    place_at(&mut r, 1, 1);
    assert_eq!(plain_wave(&mut r, "AA"), (PLAYED, PLAYED, PLAYED));
    assert_eq!(timers_of(&mut r, 1), (0, 0, 0));
}

#[test]
fn a_downed_singer_plays_no_wave() {
    // hp 0 set directly (a single player's 0 hp only ends its up state), run kept.
    let mut up = wave_rig(vec![wave_gauge(None)], songs_json(), 1);
    assert_eq!(plain_wave(&mut up, "AA"), (PLAYED, PLAYED, PLAYED));
    let mut r = wave_rig(vec![wave_gauge(None)], songs_json(), 1);
    r.walk("AA", 0);
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    r.walk("B", 0);
    st(&mut r.e).players[ME].hp = 0;
    r.idle(200);
    assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
}

fn beat_wave(on: bool, joined: bool, song_ticks: u32, extra: Value) -> Rig {
    let mut effects = vec![json!({ "type": "song_ticks", "ticks": song_ticks })];
    effects.extend(extra.as_array().cloned().unwrap_or_default());
    let mut kinds = vec![beat_with(on, json!(effects)), wave_gauge(Some(5))];
    if joined {
        kinds.push(joined_kind(json!(["main", "smash"]), 0, true));
    }
    let mut r = wave_rig(kinds, songs_json(), 1);
    walk_aligned(&mut r, "AA", on, 0);
    r.reset_combo();
    r
}

/// The wave of a plain B or of a joined AB release, pressed with the beat aligned.
fn beat_played(r: &mut Rig, on: bool, joined: bool) -> (u16, u16, u16) {
    if joined {
        arm_release(r, AB.0, AB.1);
        align(r, on);
        r.tick(press(true));
    } else {
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        walk_aligned(r, "B", on, 0);
    }
    heard(r, 0)
}

#[test]
fn an_on_beat_wave_plays_longer_by_song_ticks_and_an_off_beat_one_does_not() {
    // plain and joined, on and off the beat.
    for joined in [false, true] {
        let mut r = beat_wave(ON, joined, 60, json!([]));
        assert_eq!(
            beat_played(&mut r, ON, joined),
            (LONG, LONG, LONG),
            "{joined}"
        );
        let mut r = beat_wave(OFF, joined, 60, json!([]));
        assert_eq!(
            beat_played(&mut r, OFF, joined),
            (PLAYED, PLAYED, PLAYED),
            "{joined}"
        );
    }
}

#[test]
fn song_pct_never_lengthens_the_wave_and_the_length_is_clamped() {
    // a joined AB release with song_pct 50 plays the wave at 600.
    let mut r = wave_rig(
        vec![
            wave_gauge(None),
            joined_kind(json!(["main", "smash"]), 50, true),
        ],
        songs_json(),
        1,
    );
    arm_release(&mut r, AB.0, AB.1);
    r.tick(press(true));
    assert_eq!(heard(&mut r, 0), (PLAYED, PLAYED, PLAYED));
    // 3,000 and the beat's 60 give 3,059; 700 gives 3,599 (clamped to 3,600).
    for (ticks, short, long) in [(60, 659, 3_059), (700, 1_299, 3_599)] {
        let beat = beat_with(ON, json!([{ "type": "song_ticks", "ticks": ticks }]));
        let mut r = rig_of(vec![beat, wave_gauge(None)], long_songs(), 1);
        walk_aligned(&mut r, "AA", ON, 0);
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        walk_aligned(&mut r, "B", ON, 0);
        assert_eq!(heard(&mut r, 0), (short, short, long), "song_ticks {ticks}");
    }
}

#[test]
fn song_below_adds_nothing_to_the_wave() {
    // all three already play: the same timers and no extra fill.
    let beat = |below: bool| {
        beat_with(
            ON,
            json!([{ "type": "song_ticks", "ticks": 60 }, { "type": "song_below" }]),
        )
        .as_object()
        .cloned()
        .map(|mut o| {
            if !below {
                o["effects"] = json!([{ "type": "song_ticks", "ticks": 60 }]);
            }
            Value::Object(o)
        })
        .unwrap()
    };
    let mut results = Vec::new();
    for below in [true, false] {
        let mut r = rig_of(vec![beat(below), wave_gauge(Some(5))], songs_json(), 1);
        walk_aligned(&mut r, "AA", ON, 0);
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        walk_aligned(&mut r, "B", ON, 0);
        results.push((heard(&mut r, 0), fills(&r)));
    }
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0].0, (LONG, LONG, LONG));
}

#[test]
fn a_joined_release_fills_the_gauge_by_the_stored_smashs_song_alone() {
    // AAB with per_song 5 gives exactly one fill, the stored smash's.
    let mut r = joined_rig(AAB, 0, Some(5), 1);
    assert_eq!(heard(&mut r, 0), (PLAYED, PLAYED, PLAYED));
    assert_eq!(fills(&r), vec![(5, 5, false)]);
    assert_eq!(gauge_of(&mut r).0, 5);
    // The plain wave fills nothing.
    let mut r = rig_of(vec![wave_gauge(Some(5))], songs_json(), 1);
    assert_eq!(plain_wave(&mut r, "AA"), (PLAYED, PLAYED, PLAYED));
    assert_eq!(fills(&r), vec![]);
}

#[test]
fn a_joined_aaaaab_plays_regen_once_from_the_stored_smash() {
    // the stored smash fills once for its regen song; the wave's songs fill none.
    let mut r = joined_rig(AAAAAB, 0, Some(5), 1);
    // Every timer stands at 0 up to the tick before the wave's, and nothing filled before it.
    let mut ticks = 0;
    while timers_of(&mut r, 0) == (0, 0, 0) {
        assert_eq!(fills(&r), vec![], "no fill before the songs play");
        r.tick(Input::default());
        ticks += 1;
        assert!(ticks < 50, "the wave plays");
    }
    assert_eq!(ticks, 3, "the tick before, the timers were (0, 0, 0)");
    assert_eq!(timers_of(&mut r, 0), (PLAYED, PLAYED, PLAYED));
    assert_eq!(fills(&r), vec![(5, 5, false)]);
    // The control: the same stored step with song_below on the beat plays two songs below.
    let beat = beat_with(ON, json!([{ "type": "song_below" }]));
    let mut r = wave_rig(
        vec![
            beat,
            wave_gauge(Some(5)),
            joined_kind(
                json!(["main", "main", "main", "main", "main", "smash"]),
                0,
                true,
            ),
        ],
        songs_json(),
        1,
    );
    arm_release(&mut r, AAAAAB.0, AAAAAB.1);
    align(&mut r, ON);
    r.tick(press(true));
    heard(&mut r, 0);
    assert_eq!(fills(&r), vec![(5, 5, false), (5, 10, false)]);
}

#[test]
fn the_waves_run_is_told_from_the_stored_smashs_by_slot() {
    //
    let mut r = joined_rig(AAB, 0, None, 1);
    assert_eq!(
        slot_flags(&mut r),
        vec![(FULL_GAUGE_SLOT, true), (0, false)]
    );
}

#[test]
fn two_joined_releases_restart_the_timers_and_never_add() {
    //
    let mut r = joined_rig(AB, 0, None, 1);
    assert_eq!(heard(&mut r, 0), (PLAYED, PLAYED, PLAYED));
    r.idle(60);
    arm_release(&mut r, AB.0, AB.1);
    r.tick(press(true));
    // The timers fall until the second wave restarts them, then stand at one length.
    let mut before = timers_of(&mut r, 0).0;
    assert!(before < PLAYED, "the first wave's timers still run");
    for _ in 0..50 {
        r.tick(Input::default());
        if timers_of(&mut r, 0).0 > before {
            break;
        }
        before = timers_of(&mut r, 0).0;
    }
    assert_eq!(timers_of(&mut r, 0), (PLAYED, PLAYED, PLAYED));
}

#[test]
fn without_the_joined_kind_a_release_plays_what_it_always_did() {
    // the script with and without the kind's flag, every tick's hash and log equal, and the
    // stored smash alone plays its one song.
    let build = |joins| {
        wave_rig(
            vec![
                slow_gauge(),
                joined_kind(json!(["main", "main", "smash"]), 0, joins),
            ],
            songs_json(),
            1,
        )
    };
    let (mut a, mut b) = (build(true), build(false));
    for r in [&mut a, &mut b] {
        arm_release(r, AAB.0, AAB.1);
        st(&mut r.e).players[ME].combat.weapon_gauge = 50;
    }
    let mut script = vec![press(true)];
    script.extend([Input::default(); 200]);
    same_play(&mut a, &mut b, &script);
    assert_eq!(
        timers_of(&mut a, 0),
        (402, 0, 0),
        "the stored smash's one song, 201 ticks on"
    );
    assert_eq!(fills(&a), vec![(5, 55, false)]);
}

#[test]
fn a_songless_world_plays_no_wave_in_either_slot() {
    // no songs named: the joined release, the plain wave and a long wave play nothing.
    for active in [2, 8] {
        let setup = Setup::new(vec![
            wave_gauge_active(Some(5), active),
            joined_kind(json!(["main", "main", "smash"]), 0, true),
        ])
        .smash_effect(Value::Null)
        .attack("AAB", same_phases())
        .unchecked();
        let mut r = rig_party(&setup, 1, 1);
        r.at = vec![FAR];
        arm_release(&mut r, AAB.0, AAB.1);
        r.tick(press(true));
        r.idle(30);
        assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
        assert_eq!(fills(&r), vec![]);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        r.walk("B", 30);
        assert_eq!(timers_of(&mut r, 0), (0, 0, 0));
        assert_eq!(fills(&r), vec![]);
    }
}

#[test]
fn songs_named_and_no_wave_play_as_without_the_joined_flag() {
    // AAB, AAAB and AAAAAB walks with a gauge below full: with and without the flag equal.
    let build = |joins| {
        wave_rig(
            vec![
                slow_gauge(),
                joined_kind(json!(["main", "main", "smash"]), 0, joins),
            ],
            songs_json(),
            1,
        )
    };
    let (mut a, mut b) = (build(true), build(false));
    let mut script = Vec::new();
    for presses in ["AAB", "AAAB", "AAAAAB"] {
        for p in presses.chars() {
            script.push(Input::default());
            script.push(press(p == 'B'));
            script.extend([Input::default(); 22]);
        }
        script.extend([Input::default(); 120]);
    }
    same_play(&mut a, &mut b, &script);
}

/// `song_check` for player 0's run in `slot`, called by hand at the run's current state; the
/// timers it leaves.
fn check_run(r: &mut Rig, slot_of_run: u8) -> (u16, u16, u16) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules")
    };
    let id = state.players.id(ME);
    let at = state
        .runs
        .iter()
        .position(|x| x.owner == id && x.slot == slot_of_run)
        .expect("the run");
    let mut events = Vec::new();
    crate::sim::player::song_check(world, state, at, &mut events);
    timers_of(r, 0)
}

#[test]
fn the_wave_check_reads_the_up_test_and_not_the_dash_or_a_hold() {
    // Called by hand on a run that stands, so a down that cancels runs cannot hide the guard.
    let build = || {
        let mut r = joined_rig(AB, 0, None, 1);
        set_timers(&mut r, 0, (0, 0, 0), 0);
        r
    };
    let mut r = build();
    assert_eq!(check_run(&mut r, FULL_GAUGE_SLOT), (600, 600, 600));
    let mut r = build();
    st(&mut r.e).players[ME].hp = 0;
    assert_eq!(check_run(&mut r, FULL_GAUGE_SLOT), (0, 0, 0));
    // The dash branch stops no wave.
    let mut r = build();
    st(&mut r.e).players[ME].combo.dash = true;
    assert_eq!(check_run(&mut r, FULL_GAUGE_SLOT), (600, 600, 600));
}

#[test]
fn the_wave_check_ignores_a_hold_and_a_step_the_tree_does_not_have() {
    // The wave is no combo step: the hold of the step the combo stands on, or no step there at
    // all, stops nothing. The combo's step is the stored release's AAB.
    let held = || {
        let setup = wave_setup(
            vec![
                wave_gauge(None),
                joined_kind(json!(["main", "main", "smash"]), 0, true),
            ],
            Some(songs_json()),
        )
        .with("AAB", "hold", hold_of());
        let mut r = wave_rig_of(setup, 1);
        arm_release(&mut r, AAB.0, AAB.1);
        r.tick(press(true));
        set_timers(&mut r, 0, (0, 0, 0), 0);
        r
    };
    let mut r = held();
    let stands = {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules")
        };
        let main = world.weapon_of(state, ME).expect("the weapon");
        crate::sim::player::step_at(main, &state.players[ME].combo)
            .is_some_and(|step| step.hold.is_some())
    };
    assert!(stands, "the combo stands on a step with a hold");
    assert_eq!(check_run(&mut r, FULL_GAUGE_SLOT), (600, 600, 600));
    // The stored smash's own check is stopped by the hold, as before.
    let mut r = held();
    assert_eq!(check_run(&mut r, 0), (0, 0, 0));
    // No step at the combo's path.
    let mut r = joined_rig(AB, 0, None, 1);
    set_timers(&mut r, 0, (0, 0, 0), 0);
    st(&mut r.e).players[ME].combo.depth = 9;
    assert_eq!(check_run(&mut r, FULL_GAUGE_SLOT), (600, 600, 600));
}

/// Two rigs of one script, one naming the songs and one not: while no song has played every
/// tick hashes the same, the songs rig then diverges by its timers alone, and the whole log is
/// the same (no hit, no fill, no heal in the script).
fn songs_only_move_the_timers(kinds: Vec<Value>, arm: Option<(u32, u8)>) {
    let build = |songs: Option<Value>| {
        let mut r = wave_rig_of(wave_setup(kinds.clone(), songs), 1);
        match arm {
            Some((path, depth)) => arm_release(&mut r, path, depth),
            None => {
                st(&mut r.e).players[ME].combat.weapon_gauge = 100;
                r.idle(1);
            }
        }
        r
    };
    let (mut named, mut omitted) = (build(Some(songs_json())), build(None));
    let mut played = false;
    let mut script = vec![press(true)];
    script.extend([Input::default(); 90]);
    for (t, input) in script.iter().enumerate() {
        named.tick(*input);
        omitted.tick(*input);
        played |= timers_of(&mut named, 0) != (0, 0, 0);
        assert_eq!(timers_of(&mut omitted, 0), (0, 0, 0));
        if !played {
            assert_eq!(named.e.state_hash(), omitted.e.state_hash(), "tick {t}");
        }
    }
    assert!(played, "the wave plays in the songs rig");
    assert_ne!(named.e.state_hash(), omitted.e.state_hash());
    assert_eq!(named.log, omitted.log, "the same events");
}

#[test]
fn naming_songs_changes_nothing_but_the_timers_of_a_wave() {
    for active in [2, 8] {
        // A joined release and a plain full-gauge B, with a wave of 2 and of 8 active ticks.
        songs_only_move_the_timers(
            vec![
                wave_gauge_active(None, active),
                joined_kind(json!(["main", "main", "smash"]), 0, true),
            ],
            Some(AAB),
        );
        songs_only_move_the_timers(vec![wave_gauge_active(None, active)], None);
    }
}
