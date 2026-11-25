//! The between-blades centre line is today's `HitBox::Line`, with no box of its own: a rectangle
//! from the attacker's point plus `offset` along the facing, `length` long and `width` wide, half
//! to each side. These tests pin its geometry (the snip's centre line sits between two arcs).
//! Every number is a test value, not content.

use super::centre;
use super::swings::area_of;
use crate::attack::{HitBox, Offset};
use crate::fixed::{Fx, Point};
use crate::sim::state::Dir;

const ORIGIN: Point = Point { x: Fx(0), y: Fx(0) };
/// The target's radius, in pixels.
const R: i32 = 10;

fn line(angle: i32) -> HitBox {
    HitBox::Line {
        anchor: Default::default(),
        offset: Offset {
            forward: Fx::px(16),
            right: Fx(0),
        },
        angle,
        length: Fx::px(96),
        width: Fx::px(24),
    }
}

fn arc() -> HitBox {
    HitBox::Arc {
        anchor: Default::default(),
        offset: Offset::default(),
        radius: Fx::px(96),
        half_angle: 45 * 256,
    }
}

const EAST: Dir = Dir {
    x: crate::trig::SCALE,
    y: 0,
};

/// Whether a target of radius `R` at `forward` and `right` raw units from the origin, seen down
/// `facing`, is covered by `h` facing `facing`.
fn covered(h: &HitBox, facing: Dir, forward: i32, right: i32) -> bool {
    let at = centre(ORIGIN, facing, forward, right);
    area_of(h, ORIGIN, facing).covers(at, Fx::px(R).0)
}

#[test]
fn the_line_runs_from_its_offset_for_its_length() {
    for facing in [Dir::UP, EAST] {
        let h = line(0);
        let px = |n: i32| Fx::px(n).0;
        assert!(covered(&h, facing, px(60), 0), "on the axis");
        assert!(covered(&h, facing, px(16), 0), "the start");
        assert!(
            covered(&h, facing, px(16 - R), 0),
            "its circle reaches the start edge"
        );
        assert!(!covered(&h, facing, px(16 - R) - 1, 0), "behind the start");
        assert!(covered(&h, facing, px(112), 0), "the far end");
        assert!(
            covered(&h, facing, px(112 + R), 0),
            "the far end and the radius"
        );
        assert!(
            !covered(&h, facing, px(112 + R) + 1, 0),
            "one raw unit past"
        );
    }
}

#[test]
fn the_line_is_half_its_width_to_each_side() {
    for facing in [Dir::UP, EAST] {
        let h = line(0);
        let edge = Fx::px(12 + R).0;
        for side in [1, -1] {
            assert!(
                covered(&h, facing, Fx::px(60).0, side * edge),
                "the width and the radius"
            );
            assert!(
                !covered(&h, facing, Fx::px(60).0, side * (edge + 1)),
                "one raw unit more"
            );
        }
    }
}

#[test]
fn between_the_blades_of_an_arc_the_line_covers_what_the_arc_cannot() {
    let right = Fx::px(30).0;
    // The axis is in both.
    assert!(covered(&arc(), Dir::UP, Fx::px(60).0, 0));
    assert!(covered(&line(0), Dir::UP, Fx::px(60).0, 0));
    // 30 px to the side at 30 px ahead is inside the arc's 45 degrees and outside the line.
    assert!(covered(&arc(), Dir::UP, Fx::px(30).0, right));
    assert!(!covered(&line(0), Dir::UP, Fx::px(30).0, right));
    // On the axis past the arc's radius and its target radius, only the line reaches.
    assert!(!covered(&arc(), Dir::UP, Fx::px(96 + R + 5).0, 0));
    assert!(covered(&line(0), Dir::UP, Fx::px(96 + R + 5).0, 0));
}

#[test]
fn the_angle_turns_the_line_toward_the_right() {
    let angle = 4_096;
    let turned = crate::sim::attacks::rotate(Dir::UP, angle);
    assert_ne!(turned, Dir::UP);
    let on_turned_axis = centre(ORIGIN, turned, Fx::px(100).0, 0);
    let turned_line = area_of(&line(angle), ORIGIN, Dir::UP);
    assert!(turned_line.covers(on_turned_axis, Fx::px(R).0));
    assert!(
        !covered(&line(angle), Dir::UP, Fx::px(100).0, 0),
        "the old axis"
    );
    assert!(
        !area_of(&line(0), ORIGIN, Dir::UP).covers(on_turned_axis, Fx::px(R).0),
        "the unturned line misses it"
    );
}
