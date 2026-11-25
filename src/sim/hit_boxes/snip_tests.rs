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

// ---- The snip's hit pass ----

use super::swings::{Source, Swing};
use crate::attack::PhaseVulnerable;
use crate::bench_fixtures::worst_case;
use crate::engine::Run;
use crate::id::EntityId;
use crate::sim::state::{EliteState, Stagger, State, StatusKind};
use crate::sim::world::World;

const FOE: u32 = 10_000;

/// One player at the origin facing up, one run of its combo (place 0), no boss, no companion, and
/// the elites `at` (forward and right, in pixels), IDs `FOE`, `FOE + 1`, ...
fn stage(at: &[(i32, i32)]) -> (World, State) {
    let e = worst_case::warmed_up();
    let Run::V2 { world, state } = e.run() else {
        panic!("the live rules");
    };
    let (w, mut s) = (World::clone(world), state.clone());
    let template = s.runs[0].clone();
    let enemy = s.enemies[0].clone();
    s.runs.clear();
    s.enemies.clear();
    s.zones.clear();
    s.orbs.clear();
    s.boss = None;
    s.companions.clear();
    let p = &mut s.players[crate::sim::PlayerIdx::SOLO];
    p.hp = p.max_hp;
    p.at = ORIGIN;
    p.facing = Dir::UP;
    let mut run = template;
    run.owner = s.players.id(crate::sim::PlayerIdx::SOLO);
    run.slot = crate::sim::player::COMBO_SLOT;
    run.at = None;
    run.facing = Dir::UP;
    run.hits = Vec::new();
    run.phase = 0;
    run.tick = 0;
    s.runs.push(run);
    for (i, &(forward, right)) in at.iter().enumerate() {
        let mut f = enemy.clone();
        f.id = EntityId(FOE + u32::try_from(i).expect("small"));
        f.at = centre(ORIGIN, Dir::UP, Fx::px(forward).0, Fx::px(right).0);
        f.hp = 1_000_000;
        f.max_hp = 1_000_000;
        f.defence = 0;
        f.elite = Some(EliteState {
            home: f.at,
            called: false,
            boss_call: Default::default(),
            disguised: false,
            stagger: Stagger::default(),
        });
        s.enemies.push(f);
    }
    (w, s)
}

fn vulnerable_of(s: &State, i: usize) -> Vec<(u16, u16)> {
    s.enemies[i]
        .statuses
        .iter()
        .filter(|x| x.kind == StatusKind::Vulnerable)
        .map(|x| (x.value_pct, x.stacks))
        .collect()
}

/// A swing like run 0's, hand-built: an area over the first elite, the snip named.
fn copied(s: &State, source: Source, combo: bool) -> Swing {
    Swing {
        source,
        owner: s.players.id(crate::sim::PlayerIdx::SOLO),
        slot: 0,
        friendly: true,
        area: super::area::Area {
            centre: ORIGIN,
            facing: Dir::UP,
            radius: Fx::px(200).0,
            arc: None,
            line: None,
        },
        damage: 10,
        damage_type: None,
        rehit_ticks: None,
        breaks_charge: false,
        smash: None,
        combo,
        poise_damage: None,
        stagger: None,
        vulnerable: Some(PhaseVulnerable {
            pct: 20,
            ticks: 120,
        }),
        rune: None,
        once: false,
    }
}

fn land_one(w: &World, s: &mut State, sw: &Swing) {
    s.tick += 1;
    let mut ev = Vec::new();
    let (mut bits, mut found) = (Vec::new(), Vec::new());
    super::land::land(
        w,
        s,
        &mut None,
        std::slice::from_ref(sw),
        (&mut bits, &mut found),
        &mut ev,
    );
}

/// A zone's swing never carries the field, and even one that did (a hand-built swing naming it
/// over a zone's hit list) puts none: only a combo swing snips.
#[test]
fn a_zone_swing_with_the_field_copied_puts_none() {
    let (w, mut s) = stage(&[(60, 0)]);
    s.runs.clear();
    s.zones.push(crate::sim::state::ZoneState {
        owner: s.players.id(crate::sim::PlayerIdx::SOLO),
        friendly: true,
        shape: crate::attack::ZoneShape::Circle {
            radius: Fx::px(200),
        },
        at: ORIGIN,
        dir: Dir::UP,
        wind_left: 0,
        active_left: 10,
        wind_ticks: 0,
        active_ticks: 10,
        damage: 10,
        damage_type: None,
        breaks_charge: false,
        warn_only: false,
        hits: Vec::new(),
        program: crate::sim::world::ProgramIndex(0),
    });
    let zone = copied(&s, Source::Zone(0), false);
    land_one(&w, &mut s, &zone);
    assert!(s.enemies[0].hp < 1_000_000, "the zone swing hit it");
    assert!(vulnerable_of(&s, 0).is_empty());
}

/// Control for the above: the same hand-built swing as a combo swing of a run snips, so the
/// absence above is the guard and not the setup.
#[test]
fn the_same_hand_built_swing_snips_as_a_combo_swing() {
    let (w, mut s) = stage(&[(60, 0)]);
    let mut run_swing = copied(&s, Source::Run(0), true);
    run_swing.slot = crate::sim::player::COMBO_SLOT;
    land_one(&w, &mut s, &run_swing);
    assert_eq!(vulnerable_of(&s, 0), vec![(20, 1)]);
}

/// A downed player's combo swing, played through the hit pass (`land`), puts none; the same swing
/// of an up player puts one (the control above).
#[test]
fn a_downed_players_combo_swing_puts_none_through_the_hit_pass() {
    let (w, mut s) = stage(&[(60, 0)]);
    let mut sw = copied(&s, Source::Run(0), true);
    sw.slot = crate::sim::player::COMBO_SLOT;
    s.players[crate::sim::PlayerIdx::SOLO].hp = 0;
    land_one(&w, &mut s, &sw);
    assert!(
        s.runs[0].hits.iter().any(|h| h.0 == EntityId(FOE)),
        "the pass reached the elite and took the hit"
    );
    assert!(vulnerable_of(&s, 0).is_empty());
    // Up again, a later landing (a fresh hit list) puts it.
    s.players[crate::sim::PlayerIdx::SOLO].hp = 10;
    s.runs[0].hits.clear();
    land_one(&w, &mut s, &sw);
    assert_eq!(vulnerable_of(&s, 0), vec![(20, 1)]);
}
