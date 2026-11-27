//! The Bike's ride, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the weapon field
//! `ride` and of the style kind `ride` into their grants, every number clamped again at the fold,
//! and the proof that naming them moves nothing. A child of `down_tests`, using its rig; every
//! number is a test value, not content.

use super::*;
use crate::expertise::StyleKind;
use crate::sim::world::{RideBonusGrant, RideGrant, RideRamGrant, ride_bonus_fold, ride_fold};
use crate::weapon::Ride;

fn ride_json() -> Value {
    json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 },
        "ends_on": ["stun"] })
}

fn ride_of(v: Value) -> Ride {
    serde_json::from_value(v).expect("a ride")
}

fn grant(ticks: u16, speed_pct: u16, ram: (u16, u16, u32), stun: bool, hit: bool) -> RideGrant {
    RideGrant {
        ticks,
        speed_pct,
        ram: RideRamGrant {
            radius_px: ram.0,
            rate_ticks: ram.1,
            damage_pct: ram.2,
        },
        stun_ends: stun,
        hit_ends: hit,
    }
}

#[test]
fn the_weapon_field_folds_to_its_grant() {
    assert_eq!(
        ride_fold(&ride_of(ride_json())),
        grant(180, 75, (48, 15, 30), true, false)
    );
    let mut v = ride_json();
    v["ends_on"] = json!(["stun", "hit"]);
    assert_eq!(
        ride_fold(&ride_of(v.clone())),
        grant(180, 75, (48, 15, 30), true, true)
    );
    v["ends_on"] = json!([]);
    assert_eq!(
        ride_fold(&ride_of(v)),
        grant(180, 75, (48, 15, 30), false, false)
    );
}

#[test]
fn a_hand_built_ride_is_held_to_its_caps_again() {
    let wild = |ticks: u32, speed: u32, radius: u32, rate: u32, damage: u32| {
        ride_fold(&ride_of(json!({ "ticks": ticks, "speed_pct": speed,
            "ram": { "radius_px": radius, "rate_ticks": rate, "damage_pct": damage },
            "ends_on": [] })))
    };
    assert_eq!(
        wild(9_999, 9_999, 9_999, 15, 99_999),
        grant(360, 200, (240, 15, 1_000), false, false)
    );
    assert_eq!(wild(0, 0, 0, 0, 0), grant(1, 1, (1, 1, 1), false, false));
    // The rate is held to the ride's own length, and at least one tick.
    assert_eq!(wild(180, 75, 48, 500, 30).ram.rate_ticks, 180);
    assert_eq!(wild(180, 75, 48, 0, 30).ram.rate_ticks, 1);
    assert_eq!(wild(9_999, 75, 48, 500, 30).ram.rate_ticks, 360);
}

fn bonus(max_ticks_pct: u32, ram_pct: u32, on_beat: bool) -> StyleKind {
    let mut k = json!({ "type": "ride" });
    if max_ticks_pct != 0 {
        k["max_ticks_pct"] = json!(max_ticks_pct);
    }
    if ram_pct != 0 {
        k["ram_pct"] = json!(ram_pct);
    }
    if on_beat {
        k["on_beat"] = json!(true);
    }
    serde_json::from_value(k).expect("a ride bonus")
}

fn fold_all(kinds: &[StyleKind]) -> Option<RideBonusGrant> {
    let mut g = None;
    for k in kinds {
        ride_bonus_fold(&mut g, k);
    }
    g
}

fn bg(max_ticks_pct: u32, ram_pct: u32, on_beat: bool) -> RideBonusGrant {
    RideBonusGrant {
        max_ticks_pct,
        ram_pct,
        on_beat,
    }
}

#[test]
fn a_later_naming_replaces_what_it_names_and_keeps_the_rest() {
    assert_eq!(fold_all(&[bonus(50, 0, true)]), Some(bg(50, 0, true)));
    // Only the ram bonus: the earlier length bonus stays.
    assert_eq!(
        fold_all(&[bonus(50, 0, true), bonus(0, 30, false)]),
        Some(bg(50, 30, true)),
        "on_beat stays on once named"
    );
    // A later length bonus replaces the earlier one.
    assert_eq!(
        fold_all(&[bonus(50, 0, false), bonus(20, 0, false)]),
        Some(bg(20, 0, false))
    );
    assert_eq!(
        fold_all(&[bonus(50, 10, false), bonus(0, 30, false)]),
        Some(bg(50, 30, false))
    );
}

#[test]
fn a_hand_built_bonus_is_held_again_and_other_kinds_change_nothing() {
    let wild: StyleKind = serde_json::from_value(
        json!({ "type": "ride", "max_ticks_pct": 99_999, "ram_pct": 99_999 }),
    )
    .unwrap();
    assert_eq!(fold_all(&[wild]), Some(bg(1_000, 1_000, false)));
    assert_eq!(fold_all(&[StyleKind::RepeatSizeStack {}]), None);
    assert_eq!(fold_all(&[]), None);
}

#[test]
fn the_bonus_composes_with_the_weapon_through_the_shared_helpers() {
    let grant = ride_fold(&ride_of(ride_json()));
    let bonus = fold_all(&[bonus(50, 30, true)]).expect("a bonus");
    let ride = ride_of(json!({ "ticks": u32::from(grant.ticks), "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": grant.ram.damage_pct } }));
    assert_eq!(ride.ticks_with(bonus.max_ticks_pct), 270);
    assert_eq!(ride.ram.damage_with(bonus.ram_pct), 39);
}

// ---- The world ----

fn beat_json() -> Value {
    json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20, "effects": [] })
}

fn ride_kind(max_ticks_pct: u32, ram_pct: u32, on_beat: bool) -> Value {
    let mut k = json!({ "type": "ride" });
    if max_ticks_pct != 0 {
        k["max_ticks_pct"] = json!(max_ticks_pct);
    }
    if ram_pct != 0 {
        k["ram_pct"] = json!(ram_pct);
    }
    if on_beat {
        k["on_beat"] = json!(true);
    }
    k
}

/// Beat Rider's two levels and Road Rage's ram level: the beat at the style level, the length
/// bonus on the beat at upgrade 2, the ram bonus at the capstone.
fn path_setup() -> Setup {
    Setup::new(vec![beat_json()])
        .level(0, vec![neutral()])
        .level(1, vec![ride_kind(50, 0, true)])
        .level(2, vec![ride_kind(0, 30, false)])
        .ride(ride_json())
        .unchecked()
}

fn neutral() -> Value {
    json!({ "type": "down_bonus_pct", "pct": 1 })
}

fn area() -> Value {
    json!({ "type": "area_bonus", "ticks_pct": 10 })
}

/// The same path naming no ride anywhere: the beat and the same number of levels.
fn baseline_setup() -> Setup {
    Setup::new(vec![beat_json()])
        .level(0, vec![neutral()])
        .level(1, vec![area()])
        .level(2, vec![area()])
        .unchecked()
}

#[test]
fn the_world_folds_the_weapon_ride_and_the_bonus_along_the_path() {
    let mut r = rig(&path_setup(), 1);
    for (taken, want) in [
        (0, None),
        (1, None),
        (2, Some(bg(50, 0, true))),
        (3, Some(bg(50, 30, true))),
    ] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_ride_bonus);
        assert_eq!(
            world.ride().copied(),
            Some(grant(180, 75, (48, 15, 30), true, false))
        );
        assert_eq!(world.ride_bonus_of(state, ME).copied(), want, "{taken}");
    }
}

#[test]
fn a_run_naming_no_ride_has_none() {
    let mut r = rig(&baseline_setup(), 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_ride_bonus);
    assert_eq!(world.ride(), None);
    assert_eq!(world.ride_bonus_of(state, ME), None);
}

// ---- Nothing moves ----

struct Played {
    log: Vec<(u32, DomainEvent)>,
    hashes: Vec<u64>,
    hash: u64,
    rng: String,
    parts: Vec<Vec<DomainEvent>>,
    /// Player 0's `(hp, down_ticks, out)` after the case's trouble.
    trouble: (u32, u32, bool),
    /// The grants the world held while it played: `(ride, bonus at player 0)`.
    grants: (bool, bool),
}

#[derive(Clone, Copy, Debug)]
enum Case {
    Plain,
    Downed,
    Revived,
    Out,
}

/// AA, a B, AAAAA, a hit taken, a dash and an idle stretch, with the case's player trouble in
/// the middle; `ride_left` and `dragged` stay empty on every tick (no rule writes them).
fn play(setup: &Setup, case: Case) -> Played {
    let mut r = rig_party(setup, 1, 2);
    places(&mut r, 3);
    for i in 0..st(&mut r.e).players.len() {
        let me = slot(u8::try_from(i).unwrap());
        if let Some(g) = st(&mut r.e).players.career_mut(me).expertise.as_mut() {
            g.path = vec![0; 3].into_iter().collect();
        }
    }
    let mut hashes = Vec::new();
    let mut parts = Vec::new();
    let mut trouble = (0, 0, false);
    let mut grants = (true, true);
    let held = |r: &mut Rig| {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        (
            world.ride().is_some(),
            world.ride_bonus_of(state, ME).is_some(),
        )
    };
    let empty = |r: &mut Rig| {
        for i in 0..2 {
            let p = &st(&mut r.e).players[slot(i)];
            assert_eq!(p.combat.ride_left, 0, "ride_left");
            assert_eq!(p.dragged.len(), 0, "dragged");
        }
    };
    for (i, (path, tail)) in [("AA", 30), ("B", 30), ("AAAAA", 60)]
        .into_iter()
        .enumerate()
    {
        let from = r.log.len();
        r.walk(path, tail);
        r.reset_combo();
        empty(&mut r);
        hashes.push(r.e.state_hash());
        parts.push(r.log[from..].iter().map(|(_, e)| e.clone()).collect());
        if i == 2 {
            match case {
                Case::Plain => {}
                Case::Downed | Case::Revived => {
                    st(&mut r.e).players[ME].hp = 0;
                    r.tick(Input::default());
                    if matches!(case, Case::Revived) {
                        // The second player holds interact beside the downed one until it is up.
                        let held = Input {
                            interact: true,
                            ..Input::default()
                        };
                        for _ in 0..=crate::sim::state::REVIVE_HOLD_TICKS {
                            r.tick_who(&[1], held);
                        }
                        r.idle(5);
                    }
                }
                Case::Out => {
                    st(&mut r.e).players[ME].hp = 0;
                    st(&mut r.e).players[ME].out = true;
                    r.tick(Input::default());
                }
            }
            let p = &st(&mut r.e).players[ME];
            trouble = (p.hp, p.down_ticks, p.out);
            grants = held(&mut r);
            empty(&mut r);
        }
    }
    let from = r.log.len();
    r.tick(Input {
        evade: true,
        ..Input::default()
    });
    r.idle(90);
    empty(&mut r);
    hashes.push(r.e.state_hash());
    parts.push(r.log[from..].iter().map(|(_, e)| e.clone()).collect());
    let grants = {
        let now = held(&mut r);
        assert_eq!(now, grants, "the grants stand to the end of the script");
        now
    };
    Played {
        trouble,
        grants,
        hash: r.e.state_hash(),
        hashes,
        parts,
        rng: format!("{:?}", st(&mut r.e).rng),
        log: r.log,
    }
}

/// A style naming the ride at its levels plays as the same style naming none: the same events,
/// hashes after each part and at the end, and streams, in a plain run, with the player downed,
/// revived and out. The named world holds the grants and the script reaches hits and a dash.
#[test]
fn a_run_naming_the_ride_plays_as_one_naming_none() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 20);
    for case in [Case::Plain, Case::Downed, Case::Revived, Case::Out] {
        let base = play(&baseline_setup(), case);
        let dormant = play(&path_setup(), case);
        let hits = |p: &Played| {
            p.log
                .iter()
                .filter(|(_, e)| matches!(e, DomainEvent::Hit { .. }))
                .count()
        };
        assert!(hits(&base) > 0, "{case:?}: the script lands hits");
        assert_eq!(hits(&dormant), hits(&base), "{case:?}");
        assert_eq!(dormant.log, base.log, "{case:?}: the same events");
        assert_eq!(
            dormant.parts, base.parts,
            "{case:?}: the same events per part"
        );
        assert_eq!(
            dormant.hashes, base.hashes,
            "{case:?}: the same hash per part"
        );
        assert_eq!(dormant.hash, base.hash, "{case:?}: the same final hash");
        assert_eq!(dormant.rng, base.rng, "{case:?}: the same streams");
        // The dormant paths ran: the named world held both grants (at the downed player's slot
        // too) while it played, the baseline none, and the case's trouble really happened.
        assert_eq!(dormant.grants, (true, true), "{case:?}");
        assert_eq!(base.grants, (false, false), "{case:?}");
        assert_eq!(dormant.trouble, base.trouble, "{case:?}");
        let (hp, down_ticks, out) = dormant.trouble;
        match case {
            Case::Plain => assert!(hp > 0 && down_ticks == 0 && !out),
            Case::Downed => assert_eq!((hp, out), (0, false), "downed"),
            Case::Revived => assert!(
                hp > 0 && down_ticks == 0 && !out,
                "revived {:?}",
                dormant.trouble
            ),
            Case::Out => assert_eq!((hp, out), (0, true), "out"),
        }
        if matches!(case, Case::Downed) {
            assert_eq!(down_ticks, 1, "downed one tick ago");
        }
    }
    // The named world holds both grants at a downed player's slot too.
    let mut r = rig_party(&path_setup(), 1, 2);
    places(&mut r, 3);
    st(&mut r.e).players[ME].hp = 0;
    r.tick(Input::default());
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(world.ride().is_some());
    assert_eq!(
        world.ride_bonus_of(state, ME).copied(),
        Some(bg(50, 30, true))
    );
}

/// A savepoint restores the named run: the same hash and the same next 120 ticks.
#[test]
fn a_savepoint_of_a_run_naming_the_ride_restores_it() {
    let setup = path_setup();
    let mut a = rig(&setup, 1);
    places(&mut a, 3);
    for i in 0..st(&mut a.e).players.len() {
        let me = slot(u8::try_from(i).unwrap());
        if let Some(g) = st(&mut a.e).players.career_mut(me).expertise.as_mut() {
            g.path = vec![0; 3].into_iter().collect();
        }
    }
    a.walk("AAB", 0);
    let mut b = restored_rig(&a, &setup);
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}
