//! The Bike's gauge half (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the gauge's
//! `per_ram_hit` and `ram_cap` (a later naming of the path's gauge replaces them) and of the style
//! kind `segment_burst` into their grants, every number clamped again at the fold. A child of
//! `down_tests`, using its rig; every number is a test value, not content.

use super::*;
use crate::attack::DamageType;
use crate::expertise::{Gauge, StyleKind};
use crate::sim::world::{FullBurstGrant, SegmentGrant, clamped, gauge_fold, segment_fold};

fn gauge(per_ram_hit: u32, ram_cap: u32) -> Gauge {
    let mut g = json!({ "max": 100, "per_step": 3, "step_cap": 5,
        "spend": { "type": "full_smash", "attack": { "preset": { "id": "slash", "args": [] } } } });
    if per_ram_hit != 0 {
        g["per_ram_hit"] = json!(per_ram_hit);
    }
    if ram_cap != 0 {
        g["ram_cap"] = json!(ram_cap);
    }
    serde_json::from_value(g).expect("a gauge")
}

fn gauge_kind(per_ram_hit: u32, ram_cap: u32) -> Value {
    let mut v = serde_json::to_value(gauge(per_ram_hit, ram_cap)).expect("a gauge");
    v["type"] = json!("gauge");
    v
}

/// The fold of two namings, the second laid over the first.
fn folded(first: &Gauge, later: &Gauge) -> Gauge {
    let mut g = None;
    gauge_fold(&mut g, first);
    gauge_fold(&mut g, later);
    g.expect("a gauge")
}

#[test]
fn a_later_naming_replaces_the_ram_fill_and_nothing_else() {
    let g = folded(&gauge(1, 5), &gauge(2, 5));
    assert_eq!((g.per_ram_hit, g.ram_cap), (2, 5));
    assert_eq!((g.max, g.per_step, g.step_cap), (100, 3, 5));
    let g = folded(&gauge(1, 5), &gauge(2, 8));
    assert_eq!((g.per_ram_hit, g.ram_cap), (2, 8));
    // A naming that restates no ram fill (hand-built, past the validator) changes nothing.
    let g = folded(&gauge(1, 5), &gauge(0, 0));
    assert_eq!((g.per_ram_hit, g.ram_cap), (1, 5));
    // Everything else stays the first naming's, whatever a hand-built later one says.
    let mut other: Gauge = gauge(3, 6);
    other.max = 200;
    other.per_step = 4;
    let g = folded(&gauge(1, 5), &other);
    assert_eq!(
        (g.per_ram_hit, g.ram_cap, g.max, g.per_step),
        (3, 6, 100, 3)
    );
}

#[test]
fn a_gauge_naming_no_ram_fill_folds_to_none_of_it() {
    let g = folded(&gauge(0, 0), &gauge(0, 0));
    assert_eq!((g.per_ram_hit, g.ram_cap), (0, 0));
}

#[test]
fn the_clamp_holds_the_ram_fill_again() {
    let mut g = gauge(5_000, 99);
    assert_eq!((clamped(&g).per_ram_hit, clamped(&g).ram_cap), (100, 32));
    g.per_ram_hit = 5;
    g.ram_cap = 5;
    assert_eq!((clamped(&g).per_ram_hit, clamped(&g).ram_cap), (5, 5));
    g.ram_cap = 32;
    assert_eq!(clamped(&g).ram_cap, 32);
    g.ram_cap = 0;
    assert_eq!(clamped(&g).ram_cap, 0);
    // A later naming's wild fill is clamped too.
    let g = folded(&gauge(1, 5), &gauge(5_000, 99));
    assert_eq!((g.per_ram_hit, g.ram_cap), (100, 32));
}

fn burst(segments: u32, radius_px: u32, damage_pct: u32, effects: Vec<Value>) -> StyleKind {
    serde_json::from_value(json!({ "type": "segment_burst", "segments": segments,
        "radius_px": radius_px, "damage_pct": damage_pct, "damage_type": "strike",
        "effects": effects }))
    .expect("a segment burst")
}

fn refund(segments: u32) -> Value {
    json!({ "type": "sweep_refund", "segments": segments })
}

fn full(radius_px: u32, damage_pct: u32) -> Value {
    json!({ "type": "full_burst", "radius_px": radius_px, "damage_pct": damage_pct })
}

fn fold_all(kinds: &[StyleKind]) -> Option<SegmentGrant> {
    let mut g = None;
    for k in kinds {
        segment_fold(&mut g, k);
    }
    g
}

fn fb(radius_px: u16, damage_pct: u32) -> FullBurstGrant {
    FullBurstGrant {
        radius_px,
        damage_pct,
    }
}

fn grant(segments: u8, radius_px: u16, pct: u32) -> SegmentGrant {
    SegmentGrant {
        segments,
        radius_px,
        damage_pct: pct,
        damage_type: DamageType::Strike,
        sweep_refund: None,
        full_burst: None,
    }
}

#[test]
fn the_levels_of_a_path_fold_to_one_grant() {
    let style = burst(5, 48, 30, vec![]);
    assert_eq!(
        fold_all(std::slice::from_ref(&style)),
        Some(grant(5, 48, 30))
    );
    let with_refund = burst(5, 48, 30, vec![refund(1)]);
    let mut want = grant(5, 48, 30);
    want.sweep_refund = Some(1);
    assert_eq!(fold_all(&[style.clone(), with_refund.clone()]), Some(want));
    // The capstone lists only full_burst: the refund of the level before stays.
    let capstone = burst(5, 48, 30, vec![full(120, 150)]);
    want.full_burst = Some(fb(120, 150));
    assert_eq!(fold_all(&[style, with_refund, capstone]), Some(want));
}

#[test]
fn a_later_naming_replaces_the_numbers_but_not_the_segments() {
    let g = fold_all(&[burst(5, 48, 30, vec![]), burst(5, 56, 40, vec![])]).expect("a grant");
    assert_eq!((g.radius_px, g.damage_pct, g.segments), (56, 40, 5));
    // A hand-built later `segments` leaves the first naming's.
    let g = fold_all(&[burst(5, 48, 30, vec![]), burst(4, 48, 30, vec![])]).expect("a grant");
    assert_eq!(g.segments, 5);
    // A later refund replaces the earlier one.
    let g = fold_all(&[
        burst(5, 48, 30, vec![refund(1)]),
        burst(5, 48, 30, vec![refund(2)]),
    ])
    .expect("a grant");
    assert_eq!(g.sweep_refund, Some(2));
}

#[test]
fn out_of_range_segment_numbers_are_held_again() {
    let wild = fold_all(&[burst(
        99,
        9_999,
        99_999,
        vec![refund(99), full(9_999, 99_999)],
    )])
    .expect("a grant");
    assert_eq!(
        (
            wild.segments,
            wild.radius_px,
            wild.damage_pct,
            wild.sweep_refund
        ),
        (5, 240, 1_000, Some(5))
    );
    assert_eq!(wild.full_burst, Some(fb(240, 1_000)));
    let low = fold_all(&[burst(0, 0, 0, vec![refund(0), full(0, 0)])]).expect("a grant");
    assert_eq!(
        (
            low.segments,
            low.radius_px,
            low.damage_pct,
            low.sweep_refund
        ),
        (2, 1, 1, Some(1))
    );
    assert_eq!(low.full_burst, Some(fb(1, 1)));
    assert_eq!(
        fold_all(&[burst(1, 48, 30, vec![])]).map(|g| g.segments),
        Some(2)
    );
    // A refund is held to the grant's own segments.
    let g = fold_all(&[burst(3, 48, 30, vec![refund(99)])]).expect("a grant");
    assert_eq!(g.sweep_refund, Some(3));
}

#[test]
fn a_kind_that_is_no_burst_changes_nothing() {
    let mut g = None;
    segment_fold(&mut g, &StyleKind::RepeatSizeStack {});
    assert!(g.is_none());
}

fn path_setup() -> Setup {
    Setup::new(vec![gauge_kind(1, 5), burst_json(5, vec![])])
        .level(0, vec![gauge_kind(2, 5)])
        .level(1, vec![burst_json(5, vec![refund(1)])])
        .level(2, vec![burst_json(5, vec![full(120, 150)])])
        .unchecked()
}

fn burst_json(segments: u32, effects: Vec<Value>) -> Value {
    json!({ "type": "segment_burst", "segments": segments, "radius_px": 48, "damage_pct": 30,
        "damage_type": "strike", "effects": effects })
}

#[test]
fn the_world_restates_the_gauge_at_each_place_it_takes() {
    let mut r = rig(&path_setup(), 1);
    for (taken, per_ram_hit) in [(0, 1), (1, 2), (2, 2), (3, 2)] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let g = world.gauge_of(state, ME).expect("a gauge");
        assert_eq!(
            (g.per_ram_hit, g.ram_cap, g.per_step, g.max),
            (per_ram_hit, 5, 3, 100),
            "{taken} places"
        );
    }
}

#[test]
fn the_world_folds_the_burst_along_the_path() {
    let mut r = rig(&path_setup(), 1);
    for (taken, refund, burst) in [
        (0, None, None),
        (1, None, None),
        (2, Some(1), None),
        (3, Some(1), Some(fb(120, 150))),
    ] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_segments);
        let g = world.segment_of(state, ME).expect("a grant");
        let mut want = grant(5, 48, 30);
        want.sweep_refund = refund;
        want.full_burst = burst;
        assert_eq!(*g, want, "{taken} places");
    }
}

#[test]
fn the_restated_gauge_keeps_the_spend_at_each_place_it_takes() {
    let mut r = rig(&path_setup(), 1);
    let first = gauge(1, 5).spend;
    for taken in 0..=3 {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let g = world.gauge_of(state, ME).expect("a gauge");
        assert_eq!(g.spend, first, "{taken} places");
    }
}

#[test]
fn a_restated_ram_cap_is_read_through_the_world_at_the_place() {
    let setup = Setup::new(vec![gauge_kind(1, 5)])
        .level(0, vec![gauge_kind(2, 8)])
        .unchecked();
    let mut r = rig(&setup, 1);
    for (taken, per_ram_hit, ram_cap) in [(0, 1, 5), (1, 2, 8), (2, 2, 8), (3, 2, 8)] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let g = world.gauge_of(state, ME).expect("a gauge");
        assert_eq!(
            (g.per_ram_hit, g.ram_cap),
            (per_ram_hit, ram_cap),
            "{taken} places"
        );
    }
}

#[test]
fn a_gauge_naming_no_ram_fill_has_none_at_every_place() {
    let setup = Setup::new(vec![gauge_kind(0, 0)])
        .level(0, vec![neutral()])
        .level(1, vec![area()])
        .level(2, vec![area()])
        .unchecked();
    let mut r = rig(&setup, 1);
    for taken in 0..=3 {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let g = world.gauge_of(state, ME).expect("a gauge");
        assert_eq!((g.per_ram_hit, g.ram_cap), (0, 0), "{taken} places");
        assert_eq!((g.max, g.per_step), (100, 3), "{taken} places");
    }
}

#[test]
fn a_later_naming_replaces_the_damage_type() {
    let later: StyleKind = serde_json::from_value(json!({ "type": "segment_burst",
        "segments": 5, "radius_px": 48, "damage_pct": 30, "damage_type": "pyro",
        "effects": [] }))
    .expect("a segment burst");
    let g = fold_all(&[burst(5, 48, 30, vec![]), later]).expect("a grant");
    assert_eq!(g.damage_type, DamageType::Pyro);
}

/// The style's own weapon, built over the base tree with the whole path taken, is the base tree
/// when the style names only the gauge and the burst: neither changes a step (`weapon_with_style`).
#[test]
fn a_style_naming_the_gauge_and_the_burst_changes_no_step_of_the_weapon() {
    let setup = path_setup();
    let content = setup.content();
    let style = &content
        .expertise()
        .weapon(&"giant_sword".into())
        .expect("the Sword's expertise")
        .styles[0];
    let base = content
        .weapons()
        .tree("giant_sword", None)
        .expect("the tree")
        .clone();
    for taken in 0..=3 {
        let built = crate::expertise::weapon_with_style(&base, style, taken);
        assert_eq!(built, base, "{taken} places");
    }
}

#[test]
fn a_run_naming_no_burst_has_no_segments_and_a_gauge_without_a_ram_fill() {
    let none = Setup::new(vec![gauge_kind(0, 0)]).unchecked();
    let mut r = rig(&none, 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_segments);
    assert!(world.segment_of(state, ME).is_none());
    let g = world.gauge_of(state, ME).expect("a gauge");
    assert_eq!((g.per_ram_hit, g.ram_cap), (0, 0));
}

// ---- No outcome moves ----

/// A gauge that part-fills (20 a step, cap 20) with the ram fill given, and a full-gauge attack
/// that hits.
fn part_gauge(ram: Option<(u32, u32)>) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 20, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    if let Some((hit, cap)) = ram {
        g["per_ram_hit"] = json!(hit);
        g["ram_cap"] = json!(cap);
    }
    g
}

struct Played {
    log: Vec<(u32, DomainEvent)>,
    hashes: Vec<u64>,
    hash: u64,
    rng: String,
    /// The gauge after each script part, and the events of each part.
    gauges: Vec<u32>,
    parts: Vec<Vec<DomainEvent>>,
    taken: usize,
}

/// `taken` places of the style's path are taken. AA (the gauge holds 40), B below full, AAAAA (the
/// gauge is full from the third step), a hit taken, then B: the full-gauge attack plays.
fn play(setup: &Setup, taken: usize) -> Played {
    let mut r = rig(setup, 2);
    places(&mut r, taken);
    // The saved path names a choice each level lists: the one the setup gives, the first.
    for i in 0..st(&mut r.e).players.len() {
        let me = slot(u8::try_from(i).unwrap());
        if let Some(g) = st(&mut r.e).players.career_mut(me).expertise.as_mut() {
            g.path = vec![0; taken].into_iter().collect();
        }
    }
    let mut hashes = Vec::new();
    let mut gauges = Vec::new();
    let mut parts = Vec::new();
    for (i, (path, tail)) in [("AA", 60), ("B", 60), ("AAAAA", 90), ("B", 90)]
        .into_iter()
        .enumerate()
    {
        let from = r.log.len();
        if i == 3 {
            take_a_hit(&mut r);
        }
        r.walk(path, tail);
        r.reset_combo();
        hashes.push(r.e.state_hash());
        gauges.push(st(&mut r.e).players[ME].combat.weapon_gauge);
        parts.push(r.log[from..].iter().map(|(_, e)| e.clone()).collect());
    }
    let mut b = restored_rig(&r, setup);
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..120 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored, tick {tick}");
    }
    let count = |f: fn(&DomainEvent) -> bool| r.log.iter().filter(|(_, e)| f(e)).count();
    Played {
        taken: count(|e| matches!(e, DomainEvent::PlayerHit { .. })),
        hash: r.e.state_hash(),
        hashes,
        gauges,
        parts,
        rng: format!("{:?}", st(&mut r.e).rng),
        log: r.log,
    }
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

/// A kind that changes nothing the script reaches (the down bonus only matters against a foe that is down, the area bonus
/// against an area, and the script has neither), so the baseline's path is as long as the named run's: the path is hashed.
fn neutral() -> Value {
    json!({ "type": "down_bonus_pct", "pct": 1 })
}

fn area() -> Value {
    json!({ "type": "area_bonus", "ticks_pct": 10 })
}

/// A style naming the Bike's gauge half at all four levels plays as the same gauge naming no ram
/// fill: the same events, the same state hash after each part and at the end, the same streams.
/// The named world does hold the grant and the script does reach the no-ride path (no ride, no
/// ram fill): a B below full at 40, a full gauge spent, a hit taken. The burst's own rules are
/// `segments_tests.rs`.
#[test]
fn a_run_naming_the_bikes_gauge_half_plays_as_one_naming_none() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 22);
    let none = Setup::new(vec![part_gauge(None)])
        .smash_effect(Value::Null)
        .level(0, vec![neutral()])
        .level(1, vec![area()])
        .level(2, vec![area()])
        .unchecked();
    // The segment burst is read now (`segments_tests.rs` plays its rules), so the comparison
    // names the gauge half alone; the burst's grants are read off a world of their own below.
    let named = Setup::new(vec![part_gauge(Some((1, 5)))])
        .smash_effect(Value::Null)
        .level(0, vec![part_gauge(Some((2, 5)))])
        .level(1, vec![area()])
        .level(2, vec![area()])
        .unchecked();
    let bursts = Setup::new(vec![part_gauge(Some((1, 5))), burst_json(5, vec![])])
        .smash_effect(Value::Null)
        .level(0, vec![part_gauge(Some((2, 5)))])
        .level(1, vec![burst_json(5, vec![refund(1)])])
        .level(2, vec![burst_json(5, vec![full(120, 150)])])
        .unchecked();
    let base = play(&none, 3);
    assert_eq!(
        base.gauges,
        [40, 40, 100, 0],
        "AA fills 40, a B below full spends and fills nothing, AAAAA fills the bar, the last B spends it"
    );
    // The gauge fills a step at a time: 20, 40, then 60, 80 and 100 (full) on the first three
    // steps of AAAAA; the fourth and fifth step of a full bar fill nothing.
    let filled: Vec<(u32, u32, bool)> = base
        .parts
        .iter()
        .flatten()
        .filter_map(|e| match e {
            DomainEvent::GaugeFilled {
                amount,
                value,
                full,
                ..
            } => Some((*amount, *value, *full)),
            _ => None,
        })
        .collect();
    assert_eq!(
        filled,
        [
            (20, 20, false),
            (20, 40, false),
            (20, 60, false),
            (20, 80, false),
            (20, 100, true)
        ]
    );
    // A normal hit lands on each step of AAAAA.
    let mut hits = [0usize; 5];
    let mut at = 0usize;
    for e in &base.parts[2] {
        match e {
            DomainEvent::ComboStep { depth, .. } => at = usize::from(*depth),
            DomainEvent::Hit { repeat: false, .. } if (1..=5).contains(&at) => hits[at - 1] += 1,
            _ => {}
        }
    }
    assert!(hits.iter().all(|&n| n > 0), "a hit on each step: {hits:?}");
    // The full-gauge attack is spent by the last B alone (a spend needs a full bar and the B,
    // so it never lands on a step of AAAAA); the B below full spent nothing.
    let spent = |part: usize| -> Vec<u32> {
        base.parts[part]
            .iter()
            .filter_map(|e| match e {
                DomainEvent::GaugeSpent { amount, .. } => Some(*amount),
                _ => None,
            })
            .collect()
    };
    assert!(spent(0).is_empty() && spent(1).is_empty() && spent(2).is_empty());
    assert_eq!(spent(3), [100]);
    assert_eq!(base.taken, 1, "a hit is taken");
    let dormant = play(&named, 3);
    assert_eq!(
        dormant.gauges, base.gauges,
        "the same gauge after each part"
    );
    assert_eq!(dormant.log, base.log, "the same events");
    assert_eq!(dormant.parts, base.parts, "the same events in each part");
    assert_eq!(dormant.hashes, base.hashes, "the same hash after each part");
    assert_eq!(dormant.hash, base.hash, "the same final hash");
    assert_eq!(dormant.rng, base.rng, "the same streams");
    // The named world holds the gauge half's grant; the bursts' world holds the burst's.
    let mut r = rig(&named, 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let g = world.gauge_of(state, ME).expect("the gauge");
    assert_eq!((g.per_ram_hit, g.ram_cap), (2, 5));
    assert!(!world.has_segments);
    let mut r = rig(&bursts, 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(world.has_segments);
    let s = world.segment_of(state, ME).expect("the burst");
    assert_eq!(s.sweep_refund, Some(1));
    assert_eq!(s.full_burst, Some(fb(120, 150)));
}
