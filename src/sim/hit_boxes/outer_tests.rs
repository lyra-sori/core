//! The outer half of a hit box's reach (`swings::outer_half`): the geometry the weapon gauge's
//! `outer_half_pct` bonus reads. Exactly half the reach is inner.

use super::swings::outer_half;
use crate::attack::{HitBox, Offset};
use crate::fixed::{Fx, Point};

const ORIGIN: Point = Point { x: Fx(0), y: Fx(0) };

fn east(raw: i32) -> Point {
    Point {
        x: Fx(raw),
        y: Fx(0),
    }
}

fn circle(forward: i32, radius: i32) -> HitBox {
    HitBox::Circle {
        anchor: Default::default(),
        offset: Offset {
            forward: Fx::px(forward),
            right: Fx(0),
        },
        radius: Fx::px(radius),
    }
}

/// A circle offset 96 px forward with radius 36 px reaches 132 px: 66 px is inner, one raw unit
/// more is outer.
#[test]
fn a_circles_reach_is_its_offset_plus_its_radius() {
    let h = circle(96, 36);
    assert!(!outer_half(&h, ORIGIN, east(Fx::px(66).0)), "exactly half");
    assert!(outer_half(&h, ORIGIN, east(Fx::px(66).0 + 1)));
    assert!(outer_half(&h, ORIGIN, east(Fx::px(132).0)));
    assert!(!outer_half(&h, ORIGIN, east(0)));
}

/// A sideways offset counts by its length: 30 px forward and 40 px right is 50 px, so with radius
/// 50 the reach is 100 and the half is 50 px.
#[test]
fn a_circles_offset_is_a_length_not_an_axis() {
    let h = HitBox::Circle {
        anchor: Default::default(),
        offset: Offset {
            forward: Fx::px(30),
            right: Fx::px(40),
        },
        radius: Fx::px(50),
    };
    assert!(!outer_half(&h, ORIGIN, east(Fx::px(50).0)));
    assert!(outer_half(&h, ORIGIN, east(Fx::px(50).0 + 1)));
}

/// An arc's reach is its radius and ignores its offset: 80 px, so 40 px is inner and 41 px outer.
#[test]
fn an_arcs_reach_is_its_radius() {
    let h = HitBox::Arc {
        anchor: Default::default(),
        offset: Offset {
            forward: Fx::px(8),
            right: Fx(0),
        },
        radius: Fx::px(80),
        half_angle: 15360,
    };
    assert!(!outer_half(&h, ORIGIN, east(Fx::px(40).0)));
    assert!(outer_half(&h, ORIGIN, east(Fx::px(41).0)));
}

/// A line's reach is its length: 100 px, so 50 px is inner and 51 px outer.
#[test]
fn a_lines_reach_is_its_length() {
    let h = HitBox::Line {
        anchor: Default::default(),
        offset: Offset::default(),
        angle: 0,
        length: Fx::px(100),
        width: Fx::px(10),
    };
    assert!(!outer_half(&h, ORIGIN, east(Fx::px(50).0)));
    assert!(outer_half(&h, ORIGIN, east(Fx::px(51).0)));
}

/// The distance is taken from the origin the box is centred from, in any direction.
#[test]
fn the_distance_is_from_the_origin_in_every_direction() {
    let h = circle(0, 40);
    let from = Point {
        x: Fx::px(500),
        y: Fx::px(-300),
    };
    let at = |dx: i32, dy: i32| Point {
        x: Fx(from.x.0 + dx),
        y: Fx(from.y.0 + dy),
    };
    assert!(!outer_half(&h, from, at(0, -Fx::px(20).0)));
    assert!(outer_half(&h, from, at(0, -Fx::px(20).0 - 1)));
    // 12 px by 16 px is 20 px away: exactly half.
    assert!(!outer_half(&h, from, at(Fx::px(12).0, Fx::px(16).0)));
    assert!(outer_half(&h, from, at(Fx::px(12).0 + 1, Fx::px(16).0)));
}
