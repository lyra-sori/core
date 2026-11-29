//! The Bike's ride, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the weapon field
//! `ride` and of the style kind `ride` into their grants, every number clamped again at the fold,
//! and the proof that naming them moves nothing. A child of `down_tests`, using its rig; every
//! number is a test value, not content.

use super::*;
use crate::expertise::StyleKind;
use crate::sim::world::{
    DragGrant, RideBonusGrant, RideGrant, RideRamGrant, drag_fold, ride_bonus_fold, ride_fold,
};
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
    /// The state hash after every tick of the script.
    ticks: Vec<u64>,
    hash: u64,
    rng: String,
    parts: Vec<Vec<DomainEvent>>,
    /// Player 0's `(hp, down_ticks, out)` after the case's trouble.
    trouble: (u32, u32, bool),
    /// The grants the world held while it played: `(ride, bonus at player 0)`.
    grants: (bool, bool),
    /// The most ticks any foe was knocked down for, read after every part and the trouble.
    foe_down: u16,
    /// The `min_carried` stamped on each repeat of player 0's weapon copy while the run played,
    /// by the presses of its step.
    stamps: Vec<(String, u8)>,
}

#[derive(Clone, Copy, Debug)]
enum Case {
    Plain,
    Downed,
    Revived,
    Out,
}

/// What a world holds of the grants a test watches: `(first, second)`.
type Probe = fn(&crate::sim::world::World, &State) -> (bool, bool);

fn ride_probe(world: &crate::sim::world::World, state: &State) -> (bool, bool) {
    (
        world.ride().is_some(),
        world.ride_bonus_of(state, ME).is_some(),
    )
}

/// AA, a B, AAAAA, a hit taken, a dash and an idle stretch, with the case's player trouble in
/// the middle; ``dragged` stays empty on every tick (no rule writes it), `ride_left` too for a tap.
fn play(setup: &Setup, case: Case, probe: Probe) -> Played {
    play_script(setup, case, probe, Script::Smash)
}

/// The script's middle part: a smash (B), or an evade attack (a dash, then a main press in it).
#[derive(Clone, Copy, Debug)]
enum Script {
    Smash,
    EvadeAttack,
}

fn play_script(setup: &Setup, case: Case, probe: Probe, script: Script) -> Played {
    let mut r = rig_party(setup, 1, 2);
    r.trace = Some(Vec::new());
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
    let weapon_stamps = |r: &mut Rig| {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let mut out = Vec::new();
        if let Some(w) = world.weapon_of(state, ME) {
            stamps(&w.combo, &mut Vec::new(), &mut out);
        }
        out.sort();
        out
    };
    let mut stamped = Vec::new();
    let held = |r: &mut Rig| {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        probe(world, state)
    };
    let foe_down = std::cell::Cell::new(0u16);
    let empty = |r: &mut Rig| {
        for e in st(&mut r.e).enemies.iter() {
            foe_down.set(foe_down.get().max(e.control.knocked_down));
        }
        for i in 0..2 {
            let p = &st(&mut r.e).players[slot(i)];
            assert_eq!(p.combat.ride_left, 0, "ride_left");
            assert_eq!(p.dragged.len(), 0, "dragged");
        }
    };
    let middle = match script {
        Script::Smash => "B",
        Script::EvadeAttack => "E",
    };
    for (i, (path, tail)) in [("AA", 30), (middle, 30), ("AAAAA", 60)]
        .into_iter()
        .enumerate()
    {
        let from = r.log.len();
        if path == "E" {
            // A dash held 12 ticks, a main press inside it, then the swing plays out.
            st(&mut r.e).players[ME].evade_charges = 2;
            for _ in 0..12 {
                r.tick(Input {
                    evade: true,
                    ..Input::default()
                });
            }
            r.tick(Input {
                evade: true,
                main: true,
                ..Input::default()
            });
            r.idle(tail);
        } else {
            r.walk(path, tail);
        }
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
            stamped = weapon_stamps(&mut r);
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
        assert_eq!(
            weapon_stamps(&mut r),
            stamped,
            "the stamps stand to the end of the script"
        );
        now
    };
    Played {
        trouble,
        grants,
        foe_down: foe_down.get(),
        stamps: stamped,
        ticks: r.trace.take().unwrap_or_default(),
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
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
    for case in [Case::Plain, Case::Downed, Case::Revived, Case::Out] {
        let base = play(&baseline_setup(), case, ride_probe);
        let dormant = play(&path_setup(), case, ride_probe);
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

// ---- The drag ----

fn drag_kind(cap: u32, forms: &[&str], drop_down: bool) -> StyleKind {
    let effects = if drop_down {
        json!([{ "type": "drop_down" }])
    } else {
        json!([])
    };
    serde_json::from_value(
        json!({ "type": "drag", "cap": cap, "forms": forms, "effects": effects }),
    )
    .expect("a drag")
}

const FORMS: [&str; 3] = ["ride", "evade_attack", "smash"];

fn dg(cap: u8, forms: (bool, bool, bool), drop_down: bool) -> DragGrant {
    DragGrant {
        cap,
        ride: forms.0,
        evade_attack: forms.1,
        smash: forms.2,
        drop_down,
    }
}

fn drag_all(kinds: &[StyleKind]) -> Option<DragGrant> {
    let mut g = None;
    for k in kinds {
        drag_fold(&mut g, k);
    }
    g
}

#[test]
fn the_drag_folds_along_the_path_and_the_effect_stays() {
    let all = (true, true, true);
    assert_eq!(
        drag_all(&[drag_kind(8, &FORMS, false)]),
        Some(dg(8, all, false))
    );
    assert_eq!(
        drag_all(&[drag_kind(8, &FORMS, false), drag_kind(8, &FORMS, true)]),
        Some(dg(8, all, true))
    );
    // Road Rage's four levels: the cap rises to 12 with the forms reordered, drop_down stays.
    assert_eq!(
        drag_all(&[
            drag_kind(8, &FORMS, false),
            drag_kind(8, &FORMS, true),
            drag_kind(12, &["smash", "ride", "evade_attack"], false),
        ]),
        Some(dg(12, all, true))
    );
    // A forms list with one form folds to that form alone.
    assert_eq!(
        drag_all(&[drag_kind(3, &["smash"], false)]),
        Some(dg(3, (false, false, true), false))
    );
}

#[test]
fn a_later_drag_never_lowers_the_cap_nor_changes_the_forms() {
    let all = (true, true, true);
    // Hand-built past the validator: a later cap of 4 leaves 8.
    assert_eq!(
        drag_all(&[drag_kind(8, &FORMS, false), drag_kind(4, &FORMS, false)]),
        Some(dg(8, all, false))
    );
    // A later naming's different forms leave the first naming's.
    assert_eq!(
        drag_all(&[drag_kind(8, &FORMS, false), drag_kind(8, &["smash"], false)]),
        Some(dg(8, all, false))
    );
}

#[test]
fn a_hand_built_drag_is_held_to_its_caps_again_and_other_kinds_change_nothing() {
    assert_eq!(
        drag_all(&[drag_kind(99, &FORMS, false)]).map(|g| g.cap),
        Some(12)
    );
    assert_eq!(
        drag_all(&[drag_kind(13, &FORMS, false)]).map(|g| g.cap),
        Some(12)
    );
    assert_eq!(
        drag_all(&[drag_kind(0, &FORMS, false)]).map(|g| g.cap),
        Some(1)
    );
    assert_eq!(
        drag_all(&[drag_kind(1, &FORMS, false)]).map(|g| g.cap),
        Some(1)
    );
    assert_eq!(
        drag_all(&[drag_kind(12, &FORMS, false)]).map(|g| g.cap),
        Some(12)
    );
    assert_eq!(drag_all(&[StyleKind::RepeatSizeStack {}]), None);
    assert_eq!(drag_all(&[]), None);
}

fn drag_json(cap: u32, drop_down: bool) -> Value {
    let effects = if drop_down {
        json!([{ "type": "drop_down" }])
    } else {
        json!([])
    };
    json!({ "type": "drag", "cap": cap, "forms": FORMS, "effects": effects })
}

fn repeat_json(step: Value, min_carried: Option<u32>) -> Value {
    let mut k = json!({ "type": "repeat", "step": step, "after_ticks": 20, "repeat_pct": 100,
        "anchor": "hit_list" });
    if let Some(n) = min_carried {
        k["min_carried"] = json!(n);
    }
    k
}

/// Road Rage's levels over the Sword rig: the drag at the style level, `drop_down` at upgrade 1,
/// the cap raised at upgrade 2, and the capstone's repeats, one naming `min_carried` 5.
fn drag_setup() -> Setup {
    Setup::new(vec![drag_json(8, false)])
        .level(0, vec![drag_json(8, true)])
        .level(1, vec![drag_json(12, false)])
        .level(
            2,
            vec![
                repeat_json(json!(["main"]), Some(5)),
                repeat_json(json!(["main", "main"]), None),
            ],
        )
        .unchecked()
}

/// The drag as the dormancy test names it: only the forms the script never plays (it presses A
/// and B from the root, no dash), and the same repeats as the baseline, naming no `min_carried`
/// (that field is tested in `drag_tests`: a repeat naming 5 queues nothing with nothing carried).
fn dormant_drag_setup() -> Setup {
    forms_setup(&["ride", "evade_attack"])
}

/// The dormant setup's levels, the drag naming `forms`.
fn forms_setup(forms: &[&str]) -> Setup {
    let forms = json!(forms);
    let kind = |cap: u32, drop_down: bool| {
        let effects = if drop_down {
            json!([{ "type": "drop_down" }])
        } else {
            json!([])
        };
        json!({ "type": "drag", "cap": cap, "forms": forms, "effects": effects })
    };
    Setup::new(vec![kind(8, false)])
        .level(0, vec![kind(8, true)])
        .level(1, vec![kind(12, false)])
        .level(
            2,
            vec![
                repeat_json(json!(["main"]), None),
                repeat_json(json!(["main", "main"]), None),
            ],
        )
        .unchecked()
}

/// The same path with no drag and the same repeats naming no `min_carried`.
fn drag_baseline_setup() -> Setup {
    Setup::new(vec![area()])
        .level(0, vec![neutral()])
        .level(1, vec![area()])
        .level(
            2,
            vec![
                repeat_json(json!(["main"]), None),
                repeat_json(json!(["main", "main"]), None),
            ],
        )
        .unchecked()
}

#[test]
fn the_world_folds_the_drag_along_the_path() {
    let all = (true, true, true);
    let mut r = rig(&drag_setup(), 1);
    for (taken, want) in [
        (0, dg(8, all, false)),
        (1, dg(8, all, true)),
        (2, dg(12, all, true)),
        (3, dg(12, all, true)),
    ] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_drags);
        assert_eq!(world.drag_of(state, ME).copied(), Some(want), "{taken}");
    }
}

#[test]
fn a_run_naming_no_drag_has_none() {
    let mut r = rig(&drag_baseline_setup(), 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_drags);
    assert_eq!(world.drag_of(state, ME), None);
}

/// The `min_carried` of every repeat of the weapon, with the presses of its step.
fn stamps(b: &crate::weapon::Branches, presses: &mut Vec<Press>, out: &mut Vec<(String, u8)>) {
    for (press, step) in [(Press::Main, &b.main), (Press::Smash, &b.smash)] {
        if let Some(step) = step {
            presses.push(press);
            for rep in &step.repeats {
                out.push((format!("{presses:?}"), rep.min_carried));
            }
            stamps(&step.next, presses, out);
            presses.pop();
        }
    }
}

#[test]
fn min_carried_is_stamped_on_that_repeat_alone() {
    let mut r = rig(&drag_setup(), 1);
    // No repeat before the capstone.
    places(&mut r, 2);
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let mut out = Vec::new();
        stamps(
            &world.weapon_of(state, ME).unwrap().combo,
            &mut Vec::new(),
            &mut out,
        );
        assert!(out.is_empty(), "{out:?}");
    }
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let mut out = Vec::new();
    stamps(
        &world.weapon_of(state, ME).unwrap().combo,
        &mut Vec::new(),
        &mut out,
    );
    out.sort();
    assert_eq!(
        out,
        vec![("[Main, Main]".to_owned(), 0), ("[Main]".to_owned(), 5)]
    );
}

#[test]
fn a_repeat_naming_nothing_carries_zero_and_a_hand_built_count_is_held() {
    let mut r = rig(&drag_baseline_setup(), 1);
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let base = world.weapon().expect("a base tree").clone();
    let stamped = |n: Option<u32>| -> u8 {
        let style: crate::expertise::Style = serde_json::from_value(json!({
            "id": "hand_built", "effect": "none",
            "kinds": [repeat_json(json!(["main"]), n)],
            "upgrade_1": [], "upgrade_2": [], "capstone": []
        }))
        .expect("a style");
        let w = crate::expertise::weapon_with_style(&base, &style, 0);
        w.combo.main.as_ref().expect("a first step").repeats[0].min_carried
    };
    assert_eq!(stamped(None), 0);
    assert_eq!(stamped(Some(1)), 1);
    assert_eq!(stamped(Some(12)), 12);
    assert_eq!(stamped(Some(13)), 12);
    assert_eq!(stamped(Some(99)), 12);
    assert_eq!(stamped(Some(0)), 0);
}

fn drag_probe(world: &crate::sim::world::World, state: &State) -> (bool, bool) {
    let drag = world.drag_of(state, ME).copied();
    (
        drag.is_some(),
        drag.is_some_and(|g| g.drop_down && g.cap == 12),
    )
}

/// A style naming the drag and the condition plays as the same style naming neither: the same
/// events, hashes after each part and at the end, streams, in a plain run, downed, revived and
/// out, when no swing of the script is a form the grant names; the repeat still fires, the carried
/// list stays empty, and nobody is put down.
#[test]
fn a_run_naming_the_drag_plays_as_one_naming_none() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
    for case in [Case::Plain, Case::Downed, Case::Revived, Case::Out] {
        let base = play(&drag_baseline_setup(), case, drag_probe);
        let dormant = play(&dormant_drag_setup(), case, drag_probe);
        let hits = |p: &Played| {
            p.log
                .iter()
                .filter(|(_, e)| matches!(e, DomainEvent::Hit { .. }))
                .count()
        };
        let repeat_hits = |p: &Played| {
            p.log
                .iter()
                .filter(|(_, e)| matches!(e, DomainEvent::Hit { repeat: true, .. }))
                .count()
        };
        assert!(hits(&base) > 0, "{case:?}: the script lands hits");
        assert!(
            repeat_hits(&dormant) > 0,
            "{case:?}: the repeat fires with min_carried named"
        );
        assert_eq!(repeat_hits(&dormant), repeat_hits(&base), "{case:?}");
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
        assert_eq!(
            dormant.ticks, base.ticks,
            "{case:?}: the same hash per tick"
        );
        assert!(dormant.ticks.len() > 300, "{case:?}: every tick is hashed");
        assert_eq!(dormant.hash, base.hash, "{case:?}: the same final hash");
        assert_eq!(dormant.rng, base.rng, "{case:?}: the same streams");
        // The dormant paths ran: the named world held the drag (drop_down, cap 12) while it
        // played, also at the downed player's slot; the baseline none; the trouble happened.
        assert_eq!(dormant.grants, (true, true), "{case:?}");
        assert_eq!(base.grants, (false, false), "{case:?}");
        assert_eq!(dormant.trouble, base.trouble, "{case:?}");
        // Neither run's repeats name a condition, and no foe was put down: no swing of the
        // script is a drag form, so nothing is carried and nothing dropped (`dragged` is hashed,
        // so the equal hash after every tick says it stayed empty).
        assert_eq!(
            dormant.stamps,
            vec![("[Main, Main]".to_owned(), 0), ("[Main]".to_owned(), 0)],
            "{case:?}"
        );
        assert_eq!(
            base.stamps,
            vec![("[Main, Main]".to_owned(), 0), ("[Main]".to_owned(), 0)],
            "{case:?}"
        );
        assert_eq!(dormant.foe_down, 0, "{case:?}: no foe knocked down");
        assert_eq!(base.foe_down, 0, "{case:?}");
        let (hp, down_ticks, out) = dormant.trouble;
        match case {
            Case::Plain => assert!(hp > 0 && down_ticks == 0 && !out),
            Case::Downed => assert_eq!((hp, out), (0, false), "downed"),
            Case::Revived => assert!(hp > 0 && down_ticks == 0 && !out, "revived"),
            Case::Out => assert_eq!((hp, out), (0, true), "out"),
        }
        if matches!(case, Case::Downed) {
            assert_eq!(down_ticks, 1, "downed one tick ago");
        }
    }
}

/// A savepoint restores the named run: the same hash and the same next 120 ticks.
#[test]
fn a_savepoint_of_a_run_naming_the_drag_restores_it() {
    let setup = drag_setup();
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

/// A grant naming one form, played with the other form's swing, plays as no drag at all: the same
/// log entry by entry and the same hash after every tick, in every case. A `[smash]` grant is
/// played with an evade attack and an `[evade_attack]` grant with a smash; the same grant played
/// with its own form differs from the baseline at some tick, so the script does reach the form.
#[test]
fn a_grant_naming_one_form_is_dormant_under_the_other_forms_swing() {
    for (forms, script, own) in [
        (&["smash"][..], Script::EvadeAttack, Script::Smash),
        (&["evade_attack"][..], Script::Smash, Script::EvadeAttack),
    ] {
        for case in [Case::Plain, Case::Downed, Case::Revived, Case::Out] {
            let base = play_script(&drag_baseline_setup(), case, drag_probe, script);
            let named = play_script(&forms_setup(forms), case, drag_probe, script);
            let tag = format!("{forms:?} under {script:?}, {case:?}");
            assert!(
                base.log
                    .iter()
                    .any(|(_, e)| matches!(e, DomainEvent::Hit { .. })),
                "{tag}: the script lands hits"
            );
            assert_eq!(named.log, base.log, "{tag}: entry by entry");
            assert_eq!(named.ticks, base.ticks, "{tag}: every tick's hash");
            assert!(named.ticks.len() > 300, "{tag}");
            assert_eq!(named.hash, base.hash, "{tag}");
            assert_eq!(named.rng, base.rng, "{tag}");
            assert_eq!(named.foe_down, 0, "{tag}");
            assert_eq!(named.grants, (true, true), "{tag}");
            if matches!(case, Case::Plain) {
                // The mirror: the same grant under its own form's swing is not the baseline.
                let b = play_script(&drag_baseline_setup(), case, drag_probe, own);
                let live = play_script(&forms_setup(forms), case, drag_probe, own);
                assert_ne!(live.ticks, b.ticks, "{tag}: the own form's swing carries");
            }
        }
    }
}
