//! The Recorder's dormant kinds (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of `beat`,
//! `accent`, `stored_finisher` and `on_beat_only` into the grants, every number clamped again at
//! the fold, and the proof that nothing reads them yet (a style naming them plays as one naming
//! none). A child of `down_tests`, using its rig; every number is a test value, not content.

use super::*;
use crate::attack::DamageType;
use crate::expertise::{Accent, Beat, ComboTempo, StoredFinisher};
use crate::sim::world::{accent_fold, beat_fold, stored_fold, tempo_fold};

fn parsed<T: serde::de::DeserializeOwned>(mut v: Value) -> T {
    v.as_object_mut().expect("a kind").remove("type");
    serde_json::from_value(v).expect("a kind body")
}

fn beat(period: u32, window: u32, snap: u32, pct: u32, effects: Vec<Value>) -> Beat {
    parsed(
        json!({ "type": "beat", "period_ticks": period, "window_ticks": window,
        "snap_ticks": snap, "on_beat_pct": pct, "effects": effects }),
    )
}

#[test]
fn the_beat_folds_over_levels_and_clamps() {
    let mut g = None;
    beat_fold(
        &mut g,
        &beat(
            30,
            4,
            6,
            20,
            vec![json!({ "type": "song_ticks", "ticks": 60 })],
        ),
    );
    beat_fold(
        &mut g,
        &beat(24, 3, 4, 30, vec![json!({ "type": "song_below" })]),
    );
    let b = g.expect("a beat");
    assert_eq!(
        (
            b.period,
            b.window,
            b.snap,
            b.on_beat_pct,
            b.song_ticks,
            b.song_below
        ),
        (24, 3, 4, 30, 60, true)
    );
    // Hand-built out-of-range numbers are held again (ADR-SVC-1).
    let mut g = None;
    beat_fold(
        &mut g,
        &beat(
            500,
            400,
            400,
            5000,
            vec![json!({ "type": "song_ticks", "ticks": 9999 })],
        ),
    );
    let b = g.unwrap();
    assert_eq!(
        (b.period, b.window, b.snap, b.on_beat_pct, b.song_ticks),
        (120, 59, 59, 1000, 3600)
    );
}

fn accent(every: u32, range: u32, effects: Vec<Value>) -> Accent {
    parsed(
        json!({ "type": "accent", "every": every, "counts": "on_beat", "range_pct": range,
        "stagger_pct": 100, "effects": effects }),
    )
}

fn spin(radius: u32) -> Value {
    json!({ "type": "spin", "radius_px": radius, "damage_pct": 50, "damage_type": "strike" })
}

#[test]
fn the_accent_folds_and_clamps() {
    let mut g = None;
    accent_fold(&mut g, &accent(99, u32::MAX, vec![spin(48)]));
    let a = g.unwrap();
    assert_eq!(a.every, 8);
    assert_eq!(a.range_pct, crate::rewards::MAX_RANGE_PCT);
    let ring = a.spin.expect("the ring");
    assert_eq!((ring.radius_px, ring.damage_type), (48, DamageType::Strike));
    // A later level's numbers replace; 0 holds at 2; a level naming no ring keeps it.
    accent_fold(&mut g, &accent(0, 10, vec![]));
    let a = g.unwrap();
    assert_eq!((a.every, a.range_pct), (2, 10));
    assert!(a.spin.is_some());
    accent_fold(&mut g, &accent(4, 10, vec![spin(64)]));
    assert_eq!(g.unwrap().spin.unwrap().radius_px, 64);
}

fn stored(step: Value, slots: u32, flags: bool, song: Option<u32>) -> StoredFinisher {
    let mut v = json!({ "type": "stored_finisher", "step": step, "slots": slots });
    if flags {
        v["counter_lull"] = json!(true);
        v["with_full_gauge"] = json!(true);
    }
    if let Some(n) = song {
        v["song_pct"] = json!(n);
    }
    parsed(v)
}

#[test]
fn the_stored_finisher_folds_in_the_stored_steps_bit_form() {
    let mut g = None;
    stored_fold(
        &mut g,
        &stored(json!(["main", "main", "smash"]), 5, true, Some(5000)),
    );
    let s = g.unwrap();
    assert_eq!((s.path, s.depth, s.slots), (0b100, 3, 2));
    assert!(s.counter_lull && s.with_full_gauge);
    assert_eq!(s.song_pct, 1000);
    // A later level keeps the step and the larger slots; flags stay on; song_pct replaces.
    stored_fold(
        &mut g,
        &stored(json!(["smash", "smash"]), 1, false, Some(50)),
    );
    let s = g.unwrap();
    assert_eq!((s.path, s.depth, s.slots, s.song_pct), (0b100, 3, 2, 50));
    assert!(s.counter_lull && s.with_full_gauge);
    // A group names no path: nothing folds.
    let mut none = None;
    stored_fold(&mut none, &stored(json!("smashes"), 1, false, None));
    assert!(none.is_none());
}

#[test]
fn the_tempo_fold_sets_on_beat_only_and_a_later_level_keeps_it() {
    let tempo = |effects: Vec<Value>| -> ComboTempo {
        parsed(json!({ "type": "combo_tempo_pct", "max_stacks": 3, "effects": effects }))
    };
    let mut g = crate::sim::world::TempoGrant::none();
    tempo_fold(
        &mut g,
        &tempo(vec![
            json!({ "type": "speed_pct", "pct": 5 }),
            json!({ "type": "on_beat_only" }),
        ]),
    );
    assert!(g.on_beat_only);
    tempo_fold(&mut g, &tempo(vec![]));
    assert!(g.on_beat_only);
}

#[test]
fn the_world_has_none_when_no_style_names_them() {
    let mut r = rig(&Setup::new(vec![]), 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_beat && !world.has_accent && !world.has_stored);
    assert!(world.beat_of(state, ME).is_none());
    assert!(world.accent_of(state, ME).is_none());
    assert!(world.stored_of(state, ME).is_none());
}

// ---- No outcome moves ----

struct Played {
    log: Vec<(u32, DomainEvent)>,
    hashes: Vec<u64>,
    hash: u64,
    rng: String,
    steps: usize,
    smashes: usize,
    raised: usize,
    full_gauge: usize,
    /// Hits landed on each step of the first script part's AAAAAB path, by depth (1 to 6; the
    /// sixth is the smash), each credited to the latest `ComboStep` before it.
    path_hits: [usize; 6],
    /// Hits landed after any smash step, hits the player took, and deaths.
    smash_hits: usize,
    taken: usize,
    kills: usize,
}

/// The hits of `log` credited to the step each followed, by depth, and the hits that followed a
/// smash step.
fn hits_by_step(log: &[(u32, DomainEvent)]) -> ([usize; 6], usize) {
    let mut by_depth = [0; 6];
    let mut smash = 0;
    let mut step: Option<(Press, u8)> = None;
    for (_, e) in log {
        match e {
            DomainEvent::ComboStep { press, depth } => step = Some((*press, *depth)),
            DomainEvent::Hit { repeat: false, .. } => {
                if let Some((press, depth)) = step {
                    if let Some(n) = by_depth.get_mut(usize::from(depth).wrapping_sub(1)) {
                        *n += 1;
                    }
                    if press == Press::Smash {
                        smash += 1;
                    }
                }
            }
            _ => {}
        }
    }
    (by_depth, smash)
}

pub(super) fn fed_gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } })
}

fn tempo(extra: Vec<Value>) -> Value {
    let mut effects = vec![json!({ "type": "speed_pct", "pct": 5 })];
    effects.extend(extra);
    json!({ "type": "combo_tempo_pct", "max_stacks": 3, "effects": effects })
}

/// The player takes one hit of 100 (`hurt_player`, the rule of every attack that lands), its
/// events written to the log as the rig's ticks write theirs.
pub(super) fn take_a_hit(r: &mut Rig) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let shot = crate::sim::Shot {
        at: state.players[ME].at,
        owner: EntityId(99),
        friendly: false,
        damage: 100,
        damage_type: None,
        breaks_charge: false,
        smash: None,
        combo: false,
        rune: None,
        chain: false,
        dot: false,
    };
    let by = crate::sim::Blame {
        kind: crate::event::HitKind::Attack,
        by: crate::sim::Culprit::Run(crate::sim::world::AttackIndex(0)),
    };
    let mut events = Vec::new();
    crate::sim::hurt_player(world, state, ME, shot, by, &mut events);
    let ticks = r.ticks;
    r.log.extend(events.into_iter().map(|e| (ticks, e)));
}

/// A fixed script: a full combo, a smash path, a lone smash with a full gauge, a hit on the
/// foes, then idle; written to a savepoint and restored, the copy hashes alike on.
fn play(setup: &Setup) -> Played {
    let mut r = rig(setup, 2);
    let mut hashes = Vec::new();
    let mut first_part = 0;
    for (i, (path, tail)) in [
        ("AAAAAB", 90),
        ("AB", 60),
        ("B", 60),
        ("AAB", 60),
        ("AAAAB", 90),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 1 {
            // The first foe stands at one hit point: the smash part kills it.
            r.hps = vec![1];
        }
        if i == 3 {
            take_a_hit(&mut r);
        }
        r.walk(path, tail);
        r.reset_combo();
        hashes.push(r.e.state_hash());
        if i == 0 {
            first_part = r.log.len();
        }
    }
    let mut b = restored_rig(&r, setup);
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..120 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored, tick {tick}");
    }
    let count = |f: fn(&DomainEvent) -> bool| r.log.iter().filter(|(_, e)| f(e)).count();
    let (path_hits, _) = hits_by_step(&r.log[..first_part]);
    let (_, smash_hits) = hits_by_step(&r.log);
    Played {
        path_hits,
        smash_hits,
        hash: r.e.state_hash(),
        hashes,
        rng: format!("{:?}", st(&mut r.e).rng),
        taken: count(|e| matches!(e, DomainEvent::PlayerHit { .. })),
        kills: count(|e| matches!(e, DomainEvent::Died { .. })),
        steps: count(|e| {
            matches!(
                e,
                DomainEvent::ComboStep {
                    press: Press::Main,
                    ..
                }
            )
        }),
        smashes: count(|e| {
            matches!(
                e,
                DomainEvent::ComboStep {
                    press: Press::Smash,
                    ..
                }
            )
        }),
        raised: count(|e| matches!(e, DomainEvent::TempoRaised { .. })),
        full_gauge: count(|e| matches!(e, DomainEvent::GaugeSpent { .. })),
        log: r.log,
    }
}

/// The Recorder's stored finisher is read now (`stored_tests.rs` plays its rules): a world naming
/// it holds its grant for the player, and the script still exercises the rules it sits beside,
/// so the checks below are never vacuous. The world is built without the pack check, which asks
/// `counter_lull` for a sleep row the script does not need.
#[test]
fn a_style_naming_the_stored_finisher_holds_its_grant() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
    let beat = json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20,
        "effects": [{ "type": "song_ticks", "ticks": 60 }, { "type": "song_below" }] });
    let accent = json!({ "type": "accent", "every": 4, "counts": "on_beat", "range_pct": 60,
        "stagger_pct": 100, "effects": [ spin(48) ] });
    let stored = json!({ "type": "stored_finisher",
        "step": ["main","main","main","main","main","smash"], "slots": 2,
        "counter_lull": true, "song_pct": 50, "with_full_gauge": true });
    let none = Setup::new(vec![fed_gauge(), tempo(vec![])]).smash_effect(Value::Null);
    // A level names at most four kinds: two styles split the five.
    let with_beat = Setup::new(vec![
        fed_gauge(),
        beat,
        accent,
        tempo(vec![json!({ "type": "on_beat_only" })]),
    ])
    .smash_effect(Value::Null)
    .unchecked();
    let with_stored = Setup::new(vec![fed_gauge(), tempo(vec![]), stored])
        .smash_effect(Value::Null)
        .unchecked();
    let base = play(&none);
    assert!(!base.log.is_empty(), "the script does something");
    assert!(
        base.steps > 0 && base.smashes > 0,
        "combo and smash steps land"
    );
    assert!(base.raised > 0, "the tempo stacks rise");
    assert!(base.full_gauge > 0, "the full-gauge attack plays");
    assert!(
        base.path_hits.iter().all(|&n| n > 0),
        "a hit lands on each step of the AAAAAB path: {:?}",
        base.path_hits
    );
    assert!(base.smash_hits > 0, "a smash hit lands");
    assert!(base.taken > 0, "a hit is taken");
    assert!(base.kills > 0, "a kill happens");
    // The named worlds hold every grant for the player.
    for (named, beat, accent, stored) in [
        (&with_beat, true, true, false),
        (&with_stored, false, false, true),
    ] {
        let mut r = rig(named, 1);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert_eq!(
            (world.has_beat, world.has_accent, world.has_stored),
            (beat, accent, stored)
        );
        assert_eq!(world.beat_of(state, ME).is_some(), beat);
        assert_eq!(world.accent_of(state, ME).is_some(), accent);
        assert_eq!(world.stored_of(state, ME).is_some(), stored);
        if beat {
            assert!(world.tempo_of(state, ME).is_some_and(|t| t.on_beat_only));
        }
    }
}

/// A style naming the stored finisher on a path the script never completes plays as one naming
/// none: the same events, hashes after each part and at the end, and streams. So a world with the
/// kind and no stored step changes nothing, and the grant reads alone move no state.
#[test]
fn a_stored_finisher_whose_path_is_never_played_changes_nothing() {
    let never = json!({ "type": "stored_finisher",
        "step": ["main", "main", "main", "smash"], "slots": 2 });
    let none = Setup::new(vec![tempo(vec![])]).smash_effect(Value::Null);
    let named = Setup::new(vec![tempo(vec![]), never])
        .smash_effect(Value::Null)
        .unchecked();
    let base = play(&none);
    assert!(base.smashes > 0 && base.steps > 0, "the script plays steps");
    let kind = play(&named);
    assert_eq!(kind.log, base.log, "the same events");
    assert_eq!(kind.hashes, base.hashes, "the same hash after each part");
    assert_eq!(kind.hash, base.hash, "the same final hash");
    assert_eq!(kind.rng, base.rng, "the same streams");
}
