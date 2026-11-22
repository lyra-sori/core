//! How a hit box widens with the range term the size stacks feed (`wider_box`): a circle's
//! radius and offsets, an arc's radius and offsets with its angle kept, a line's length, width
//! and offsets, and the clamp at `MAX_RANGE_PCT`. Pure: no engine. Every number is a test value.

use super::phases::wider_box;
use crate::attack::{Anchor, HitBox, Offset};
use crate::fixed::Fx;
use crate::rewards::MAX_RANGE_PCT;

fn off(forward: Fx, right: Fx) -> Offset {
    Offset { forward, right }
}

/// 2 stacks of 20% make a 40% run: a circle of radius 100 px at 96 px forward becomes 140 px at
/// 134.4 px, floored in raw units (1/256 px).
#[test]
fn a_circle_grows_its_radius_and_offsets() {
    let b = HitBox::Circle {
        anchor: Anchor::Attacker,
        offset: off(Fx::px(96), Fx::px(10)),
        radius: Fx::px(100),
    };
    let HitBox::Circle { offset, radius, .. } = wider_box(&b, 40) else {
        panic!("a circle stays a circle");
    };
    assert_eq!(radius, Fx::px(140));
    assert_eq!(offset.forward, Fx(96 * 256 * 140 / 100));
    assert_eq!(offset.forward.0, 34_406, "134.4 px floored in raw units");
    assert_eq!(offset.right, Fx::px(14));
}

#[test]
fn an_arc_grows_its_radius_and_offsets_and_keeps_its_angle() {
    let b = HitBox::Arc {
        anchor: Anchor::Attacker,
        offset: off(Fx::px(8), Fx::px(0)),
        radius: Fx::px(32),
        half_angle: 15_360,
    };
    let HitBox::Arc {
        offset,
        radius,
        half_angle,
        ..
    } = wider_box(&b, 40)
    else {
        panic!("an arc stays an arc");
    };
    assert_eq!(radius.0, 32 * 256 * 140 / 100);
    assert_eq!(offset.forward.0, 8 * 256 * 140 / 100);
    assert_eq!(half_angle, 15_360);
}

#[test]
fn a_line_grows_its_length_width_and_offsets_and_keeps_its_angle() {
    let b = HitBox::Line {
        anchor: Anchor::Attacker,
        offset: off(Fx::px(4), Fx::px(-6)),
        angle: 5_000,
        length: Fx::px(80),
        width: Fx::px(20),
    };
    let HitBox::Line {
        offset,
        angle,
        length,
        width,
        ..
    } = wider_box(&b, 50)
    else {
        panic!("a line stays a line");
    };
    assert_eq!(length, Fx::px(120));
    assert_eq!(width, Fx::px(30));
    assert_eq!(offset.forward, Fx::px(6));
    assert_eq!(offset.right, Fx::px(-9), "rounded toward zero, signed");
    assert_eq!(angle, 5_000);
}

/// No width leaves the box as it is; a percent past the cap is the cap (3 stacks of 40% with a
/// range reward of 50 is 170%, held to 100%).
#[test]
fn no_width_changes_nothing_and_the_sum_is_held_to_the_cap() {
    let b = HitBox::Circle {
        anchor: Anchor::Attacker,
        offset: off(Fx::px(10), Fx::px(0)),
        radius: Fx::px(50),
    };
    assert_eq!(wider_box(&b, 0), b);
    let HitBox::Circle { radius, .. } = wider_box(&b, 3 * 40 + 50) else {
        panic!();
    };
    assert_eq!(radius, Fx::px(100));
    assert_eq!(wider_box(&b, 170), wider_box(&b, MAX_RANGE_PCT));
}

/// A ring is consecutive growing circles that keep one hit list: each phase is widened alike.
#[test]
fn every_circle_of_a_ring_widens_alike() {
    let ring = |r: i32| HitBox::Circle {
        anchor: Anchor::Attacker,
        offset: Offset::default(),
        radius: Fx::px(r),
    };
    for r in [20, 40, 60] {
        let HitBox::Circle { radius, .. } = wider_box(&ring(r), 40) else {
            panic!();
        };
        assert_eq!(radius, Fx::px(r * 140 / 100));
    }
}
