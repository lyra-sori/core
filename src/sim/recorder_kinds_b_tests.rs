//! The Recorder's second dormant set (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the base
//! tree's `songs`, the style kinds `mark_cap` and `mark_spread`, the gauge's `per_song` and the
//! rules key `stagger_values.sleep` into their grants, every number clamped again at the fold. A
//! child of `down_tests`, using its rig; every number is a test value, not content.

use super::*;
use crate::expertise::{MarkCap, MarkSpread, StyleKind};
use crate::sim::world::{clamped, mark_fold, songs_fold};
use crate::weapon::{AttackSong, RegenSong, Songs, SpeedSong};

/// The Values songs: AAB, AAAB and AAAAAB.
fn songs() -> Value {
    json!({ "reach_px": 160,
        "attack": { "step": ["main","main","smash"], "ticks": 600, "pct": 20 },
        "speed": { "step": ["main","main","main","smash"], "ticks": 600, "pct": 15 },
        "regen": { "step": ["main","main","main","main","main","smash"],
                   "ticks": 600, "pct": 1 } })
}

fn path(presses: &[Press]) -> crate::expertise::StepRef {
    crate::expertise::StepRef::Path(presses.to_vec())
}

#[test]
fn the_songs_fold_into_the_bit_form_of_a_stored_step() {
    let s: Songs = serde_json::from_value(songs()).expect("the songs");
    let g = songs_fold(&s);
    assert_eq!(g.reach_px, 160);
    let (a, sp, re) = (g.attack.unwrap(), g.speed.unwrap(), g.regen.unwrap());
    assert_eq!((a.path, a.depth, a.ticks, a.pct), (0b100, 3, 600, 20));
    assert_eq!((sp.path, sp.depth, sp.ticks, sp.pct), (0b1000, 4, 600, 15));
    assert_eq!((re.path, re.depth, re.ticks, re.pct), (0b100000, 6, 600, 1));
    // A song the tree does not name stays none.
    let mut only = s.clone();
    only.speed = None;
    only.regen = None;
    let g = songs_fold(&only);
    assert!(g.attack.is_some() && g.speed.is_none() && g.regen.is_none());
}

#[test]
fn out_of_range_songs_are_held_again() {
    let wild = Songs {
        reach_px: 9_999,
        attack: Some(AttackSong {
            step: path(&[Press::Smash]),
            ticks: 99_999,
            pct: 99_999,
        }),
        speed: Some(SpeedSong {
            step: path(&[Press::Smash]),
            ticks: 0,
            pct: 9_999,
        }),
        regen: Some(RegenSong {
            step: path(&[Press::Smash]),
            ticks: 5,
            pct: 999,
        }),
    };
    let g = songs_fold(&wild);
    assert_eq!(g.reach_px, 160);
    let a = g.attack.expect("attack");
    assert_eq!((a.ticks, a.pct), (3_600, 1_000));
    let s = g.speed.expect("speed");
    assert_eq!((s.ticks, s.pct), (1, 800));
    assert_eq!(g.regen.expect("regen").pct, 10);
}

#[test]
fn a_group_step_names_no_song() {
    let mut s: Songs = serde_json::from_value(songs()).expect("the songs");
    s.attack.as_mut().expect("attack").step =
        crate::expertise::StepRef::Group(crate::expertise::StepGroup::Smashes);
    assert!(songs_fold(&s).attack.is_none());
}

#[test]
fn the_world_holds_the_songs_of_its_base_tree_only() {
    let none = rig(&Setup::new(vec![]), 1);
    let Run::V2 { world, .. } = none.e.run() else {
        panic!("the live rules");
    };
    assert!(world.songs().is_none());
    let named = rig(&Setup::new(vec![]).songs(songs()).unchecked(), 1);
    let Run::V2 { world, .. } = named.e.run() else {
        panic!("the live rules");
    };
    let g = world.songs().expect("the songs");
    assert_eq!(g.reach_px, 160);
    assert_eq!(g.attack.map(|a| a.depth), Some(3));
    assert_eq!(g.speed.map(|a| a.depth), Some(4));
    assert_eq!(g.regen.map(|a| a.depth), Some(6));
}

fn mark_cap(cap: u32, effects: Vec<Value>) -> MarkCap {
    let mut v = json!({ "cap": cap, "effects": effects });
    v["type"] = json!("mark_cap");
    v.as_object_mut().expect("a kind").remove("type");
    serde_json::from_value(v).expect("a mark cap")
}

fn spread(count: u32, radius: u32) -> MarkSpread {
    MarkSpread { count, radius }
}

fn all_effects() -> Vec<Value> {
    vec![
        json!({ "type": "doom", "delay_ticks": 60, "pct": 50 }),
        json!({ "type": "vs_status", "row": "infection", "pct": 50 }),
        json!({ "type": "kill_marks", "radius": 64, "stacks": 2 }),
    ]
}

/// The test rows after the built-ins: `infection` is the third, slot 10.
fn table_rows() -> Vec<Value> {
    ["mark", "lull", "infection"]
        .iter()
        .map(|id| {
            json!({ "id": id, "targets": ["regular", "elite", "boss"],
            "stack_cap": 3, "ticks": 300 })
        })
        .collect()
}

/// The statuses table of a pack that holds them.
fn rows() -> Vec<crate::statuses::StatusRow> {
    Setup::new(vec![])
        .status_rows(table_rows())
        .content()
        .statuses()
        .rows()
        .to_vec()
}

#[test]
fn the_marks_fold_over_levels_and_replace_what_they_name() {
    let rows = rows();
    let mut g = None;
    mark_fold(
        &mut g,
        &StyleKind::MarkCap(mark_cap(5, all_effects())),
        &rows,
    );
    mark_fold(&mut g, &StyleKind::MarkSpread(spread(2, 48)), &rows);
    let m = g.expect("marks");
    assert_eq!(m.cap, 5);
    assert_eq!(m.spread.map(|s| (s.count, s.radius)), Some((2, 48)));
    assert_eq!(m.doom.map(|d| (d.delay_ticks, d.pct)), Some((60, 50)));
    assert_eq!(m.vs_status.map(|v| (v.row, v.pct)), Some((10, 50)));
    assert_eq!(m.kill_marks.map(|k| (k.radius, k.stacks)), Some((64, 2)));
    // A later level replaces the cap and the doom it names; the other effects stay.
    mark_fold(
        &mut g,
        &StyleKind::MarkCap(mark_cap(
            7,
            vec![json!({ "type": "doom", "delay_ticks": 30, "pct": 80 })],
        )),
        &rows,
    );
    let m = g.expect("marks");
    assert_eq!(m.cap, 7);
    assert_eq!(m.doom.map(|d| (d.delay_ticks, d.pct)), Some((30, 80)));
    assert!(m.vs_status.is_some() && m.kill_marks.is_some() && m.spread.is_some());
    // A spread restated replaces its numbers.
    mark_fold(&mut g, &StyleKind::MarkSpread(spread(3, 20)), &rows);
    assert_eq!(
        g.and_then(|m| m.spread).map(|s| (s.count, s.radius)),
        Some((3, 20))
    );
}

#[test]
fn out_of_range_marks_are_held_again() {
    let rows = rows();
    let mut g = None;
    mark_fold(
        &mut g,
        &StyleKind::MarkCap(mark_cap(
            99,
            vec![
                json!({ "type": "doom", "delay_ticks": 9999, "pct": 99999 }),
                json!({ "type": "vs_status", "row": "infection", "pct": 99999 }),
                json!({ "type": "kill_marks", "radius": 999, "stacks": 99 }),
            ],
        )),
        &rows,
    );
    mark_fold(&mut g, &StyleKind::MarkSpread(spread(99, 999)), &rows);
    let m = g.expect("marks");
    assert_eq!(m.cap, 10);
    assert_eq!(m.spread.map(|s| (s.count, s.radius)), Some((4, 128)));
    assert_eq!(m.doom.map(|d| (d.delay_ticks, d.pct)), Some((120, 1_000)));
    assert_eq!(m.vs_status.map(|v| v.pct), Some(1_000));
    assert_eq!(m.kill_marks.map(|k| (k.radius, k.stacks)), Some((128, 10)));
    let mut low = None;
    mark_fold(&mut low, &StyleKind::MarkCap(mark_cap(0, vec![])), &rows);
    assert_eq!(low.expect("marks").cap, 1);
}

#[test]
fn a_vs_status_row_that_is_missing_or_built_in_is_skipped() {
    let rows = rows();
    let mut g = None;
    mark_fold(
        &mut g,
        &StyleKind::MarkCap(mark_cap(
            3,
            vec![json!({ "type": "vs_status", "row": "nowhere", "pct": 50 })],
        )),
        &rows,
    );
    assert!(g.expect("marks").vs_status.is_none());
    let builtin = rows[0].id.as_str().to_owned();
    assert!(
        crate::limits::MAX_BUILTIN_SLOTS > 0 && !builtin.is_empty(),
        "the table starts with built-ins"
    );
    let mut g = None;
    mark_fold(
        &mut g,
        &StyleKind::MarkCap(mark_cap(
            3,
            vec![json!({ "type": "vs_status", "row": builtin, "pct": 50 })],
        )),
        &rows,
    );
    assert!(g.expect("marks").vs_status.is_none());
}

#[test]
fn a_spread_with_no_cap_names_no_marks() {
    let mut g = None;
    mark_fold(&mut g, &StyleKind::MarkSpread(spread(2, 48)), &rows());
    assert!(g.is_none(), "the owner marks nothing without a cap");
}

#[test]
fn the_world_has_marks_only_when_a_style_names_them() {
    let table = table_rows();
    let none = Setup::new(vec![]).status_rows(table.clone());
    let mut r = rig(&none, 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_marks);
    assert!(world.mark_of(state, ME).is_none());
    let named = Setup::new(vec![
        json!({ "type": "mark_cap", "cap": 5, "effects": all_effects() }),
        json!({ "type": "mark_spread", "count": 2, "radius": 48 }),
    ])
    .status_rows(table)
    .unchecked();
    let mut r = rig(&named, 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(world.has_marks);
    let m = world.mark_of(state, ME).expect("the marks");
    assert_eq!(m.cap, 5);
    assert!(m.spread.is_some() && m.doom.is_some());
    assert!(m.vs_status.is_some() && m.kill_marks.is_some());
}

#[test]
fn the_gauge_holds_per_song_to_the_bar() {
    let g = |per_song: u32| -> crate::expertise::Gauge {
        serde_json::from_value(json!({ "max": 100, "step_cap": 20, "per_song": per_song,
            "spend": { "type": "full_smash", "attack": { "preset": { "id": "slash",
            "args": [] } } } }))
        .expect("a gauge")
    };
    assert_eq!(clamped(&g(5)).per_song, 5);
    assert_eq!(clamped(&g(5_000)).per_song, 100);
}

#[test]
fn the_tuning_holds_the_sleep_value() {
    let none = rig(&Setup::new(vec![]), 1);
    let Run::V2 { world, .. } = none.e.run() else {
        panic!("the live rules");
    };
    assert_eq!(world.tuning.stagger_sleep, 0);
    let named = rig(&Setup::new(vec![]).sleep(30).unchecked(), 1);
    let Run::V2 { world, .. } = named.e.run() else {
        panic!("the live rules");
    };
    assert_eq!(world.tuning.stagger_sleep, 30);
}

#[test]
fn a_checked_rig_with_the_sleep_value_builds_and_holds_it() {
    let bundled: serde_json::Value = serde_json::from_slice(crate::pack::Pack::BUNDLED).unwrap();
    let mut values = bundled["rules"]["stagger_values"].clone();
    values["sleep"] = serde_json::json!(30);
    let setup = Setup::new(vec![]).rule("stagger_values", values);
    let named = rig(&setup, 1);
    let Run::V2 { world, .. } = named.e.run() else {
        panic!("the live rules");
    };
    assert_eq!(world.tuning.stagger_sleep, 30);
}

// ---- No outcome moves ----

/// A gauge that fills at once, with a `per_song` fill and a full-gauge attack that hits.
fn fed_gauge(per_song: Option<u32>) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    if let Some(p) = per_song {
        g["per_song"] = json!(p);
    }
    g
}

fn take_a_hit(r: &mut Rig) {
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

struct Played {
    log: Vec<(u32, DomainEvent)>,
    hashes: Vec<u64>,
    hash: u64,
    rng: String,
    /// The depths at which a smash step began, and the hits that followed each step by depth.
    smash_depths: Vec<u8>,
    main_hits: [usize; 6],
    taken: usize,
    kills: usize,
    gauge_spent: usize,
    /// The song timers read at the end of every script part: all three must stay 0.
    timers: Vec<(u16, u16, u16)>,
}

/// The script of part A (AAAAAB, AB, B, AAB, AAAAB) plus AAAB, so the three song paths all play;
/// a hit is taken before the fourth part and the first foe dies in the second.
fn play(setup: &Setup) -> Played {
    let mut r = rig(setup, 2);
    let mut hashes = Vec::new();
    let mut timers = Vec::new();
    for (i, (path, tail)) in [
        ("AAAAAB", 90),
        ("AB", 60),
        ("B", 60),
        ("AAB", 60),
        ("AAAAB", 90),
        ("AAAB", 90),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 1 {
            r.hps = vec![1];
        }
        if i == 3 {
            take_a_hit(&mut r);
        }
        r.walk(path, tail);
        r.reset_combo();
        hashes.push(r.e.state_hash());
        let c = &st(&mut r.e).players[ME].combat;
        timers.push((c.song_attack_ticks, c.song_speed_ticks, c.song_regen_ticks));
    }
    let mut b = restored_rig(&r, setup);
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..120 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored, tick {tick}");
    }
    let mut smash_depths = Vec::new();
    let mut main_hits = [0; 6];
    let mut step: Option<u8> = None;
    for (_, e) in &r.log {
        match e {
            DomainEvent::ComboStep { press, depth } => {
                step = Some(*depth);
                if *press == Press::Smash {
                    smash_depths.push(*depth);
                }
            }
            DomainEvent::Hit { repeat: false, .. } => {
                if let Some(n) = step.and_then(|d| main_hits.get_mut(usize::from(d) - 1)) {
                    *n += 1;
                }
            }
            _ => {}
        }
    }
    let count = |f: fn(&DomainEvent) -> bool| r.log.iter().filter(|(_, e)| f(e)).count();
    Played {
        smash_depths,
        main_hits,
        taken: count(|e| matches!(e, DomainEvent::PlayerHit { .. })),
        kills: count(|e| matches!(e, DomainEvent::Died { .. })),
        gauge_spent: count(|e| matches!(e, DomainEvent::GaugeSpent { .. })),
        hash: r.e.state_hash(),
        hashes,
        timers,
        rng: format!("{:?}", st(&mut r.e).rng),
        log: r.log,
    }
}

/// A base tree naming songs, rules naming `sleep` and a style naming `per_song`, `mark_cap` and
/// `mark_spread` play as the rig naming none: the same events, the same state hash after each
/// script part and at the end, the same streams. The named world does hold every grant, the
/// script does reach every dormant path, and no song timer rises: nothing reads the songs.
#[test]
fn a_run_naming_the_second_recorder_set_plays_as_one_naming_none() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 20);
    let table = table_rows();
    let none = Setup::new(vec![fed_gauge(None)])
        .smash_effect(Value::Null)
        .status_rows(table.clone());
    let named = Setup::new(vec![
        fed_gauge(Some(5)),
        json!({ "type": "mark_cap", "cap": 5, "effects": all_effects() }),
        json!({ "type": "mark_spread", "count": 2, "radius": 48 }),
    ])
    .smash_effect(Value::Null)
    .status_rows(table)
    .songs(songs())
    .sleep(30)
    .unchecked();
    let base = play(&none);
    assert!(!base.log.is_empty(), "the script does something");
    for depth in [3, 4, 6] {
        assert!(
            base.smash_depths.contains(&depth),
            "a smash lands at depth {depth}: {:?}",
            base.smash_depths
        );
    }
    assert!(
        base.main_hits.iter().all(|&n| n > 0),
        "a hit lands on each step: {:?}",
        base.main_hits
    );
    assert!(base.taken > 0, "a hit is taken");
    assert!(base.kills > 0, "a kill happens");
    assert!(base.gauge_spent > 0, "the full-gauge attack plays");
    let dormant = play(&named);
    assert_eq!(dormant.log, base.log, "the same events");
    assert_eq!(dormant.hashes, base.hashes, "the same hash after each part");
    assert_eq!(dormant.hash, base.hash, "the same final hash");
    assert_eq!(dormant.rng, base.rng, "the same streams");
    assert!(
        dormant.timers.iter().all(|t| *t == (0, 0, 0)),
        "no song timer rose: {:?}",
        dormant.timers
    );
    // The named world holds every grant.
    let mut r = rig(&named, 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let songs = world.songs().expect("the songs");
    assert!(songs.attack.is_some() && songs.speed.is_some() && songs.regen.is_some());
    assert!(world.has_marks);
    let m = world.mark_of(state, ME).expect("the marks");
    assert!(m.spread.is_some() && m.doom.is_some());
    assert!(m.vs_status.is_some() && m.kill_marks.is_some());
    let g = world.gauge_of(state, ME).expect("the gauge");
    assert!(g.per_song > 0);
    assert_eq!(world.tuning.stagger_sleep, 30);
}
