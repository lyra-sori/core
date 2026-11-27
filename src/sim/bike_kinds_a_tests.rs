//! The Bike's gauge half, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the gauge's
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
    assert_eq!(fold_all(&[style.clone()]), Some(grant(5, 48, 30)));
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
