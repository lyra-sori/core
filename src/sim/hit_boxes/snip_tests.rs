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
    for facing in [Dir::UP, EAST] {
        // The axis is in both.
        assert!(covered(&arc(), facing, Fx::px(60).0, 0));
        assert!(covered(&line(0), facing, Fx::px(60).0, 0));
        // 30 px to the side at 30 px ahead is inside the arc's 45 degrees and outside the line.
        assert!(covered(&arc(), facing, Fx::px(30).0, right));
        assert!(!covered(&line(0), facing, Fx::px(30).0, right));
        // On the axis past the arc's radius and its target radius, only the line reaches.
        assert!(!covered(&arc(), facing, Fx::px(96 + R + 5).0, 0));
        assert!(covered(&line(0), facing, Fx::px(96 + R + 5).0, 0));
    }
}

#[test]
fn the_angle_turns_the_line_off_the_facing_axis() {
    let angle = 4_096;
    for facing in [Dir::UP, EAST] {
        let turned = crate::sim::attacks::rotate(facing, angle);
        assert_ne!(turned, facing);
        let on_turned_axis = centre(ORIGIN, turned, Fx::px(100).0, 0);
        let turned_line = area_of(&line(angle), ORIGIN, facing);
        assert!(turned_line.covers(on_turned_axis, Fx::px(R).0));
        assert!(
            !covered(&line(angle), facing, Fx::px(100).0, 0),
            "the old axis"
        );
        // At 60 px the old axis is only 44 * sin(16 degrees) = 12 px off the turned axis, inside
        // the half width and the radius (22 px): still covered; at 100 px it is 23 px off.
        assert!(
            covered(&line(angle), facing, Fx::px(60).0, 0),
            "the old axis at 60 px is still within the width"
        );
        assert!(
            !area_of(&line(0), ORIGIN, facing).covers(on_turned_axis, Fx::px(R).0),
            "the unturned line misses it"
        );
    }
}

// ---- The snip's hit pass ----

use super::swings::{Source, Swing, active_swings};
use crate::attack::{AttackPhase, PhaseVulnerable};
use crate::bench_fixtures::worst_case;
use crate::engine::Run;
use crate::event::DomainEvent;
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
    // No on-hit rune of the warmed-up run adds a hit of its own.
    p.runes.clear();
    let mut run = template;
    run.owner = s.players.id(crate::sim::PlayerIdx::SOLO);
    run.slot = crate::sim::player::COMBO_SLOT;
    run.at = None;
    run.friendly = true;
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

fn phase_of(v: serde_json::Value) -> AttackPhase {
    serde_json::from_value(v).expect("a phase")
}

/// Gives run 0's attack the phases `phases`.
fn attack_of(w: &mut World, s: &State, phases: Vec<AttackPhase>) {
    let at = usize::from(s.runs[0].attack.0);
    w.attacks[at].phases = phases;
}

/// One pass of the swings of the tick over the run's current phase.
fn pass(w: &World, s: &mut State) -> Vec<DomainEvent> {
    s.tick += 1;
    let mut swings: Vec<Swing> = Vec::new();
    active_swings(w, s, &mut swings);
    let mut ev = Vec::new();
    let (mut bits, mut found) = (Vec::new(), Vec::new());
    super::land::land(w, s, &mut None, &swings, (&mut bits, &mut found), &mut ev);
    ev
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

/// An inline Arc phase, then a Line phase naming the snip when `snip`, as run 0's attack.
fn arc_then_line(w: &mut World, s: &State, snip: bool) {
    let arc = phase_of(
        serde_json::json!({ "kind": "active", "ticks": 4, "damage": 100,
        "hit_box": { "type": "arc", "offset": { "forward": 0, "right": 0 },
                     "radius": Fx::px(96).0, "half_angle": 45 * 256 } }),
    );
    let mut line = serde_json::json!({ "kind": "active", "ticks": 4, "damage": 300,
        "hit_box": { "type": "line", "offset": { "forward": 0, "right": 0 }, "angle": 0,
                     "length": Fx::px(96).0, "width": Fx::px(24).0 } });
    if snip {
        line["vulnerable"] = serde_json::json!({ "pct": 20, "ticks": 120 });
    }
    attack_of(w, s, vec![arc, phase_of(line)]);
}

/// The damages of the `Hit` events on each elite, in order.
fn hits_on(ev: &[DomainEvent], n: usize) -> Vec<Vec<u32>> {
    (0..n)
        .map(|i| {
            ev.iter()
                .filter_map(|e| match e {
                    DomainEvent::Hit { target, damage, .. }
                        if *target == EntityId(FOE + u32::try_from(i).expect("small")) =>
                    {
                        Some(*damage)
                    }
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// Plays the Arc phase, then the Line phase (a fresh hit list), over elites on the axis (60 px
/// ahead) and 30 px to the right (30 px ahead).
fn arc_then_line_pass(snip: bool) -> (State, Vec<DomainEvent>) {
    let (mut w, mut s) = stage(&[(60, 0), (30, 30)]);
    arc_then_line(&mut w, &s, snip);
    let mut ev = pass(&w, &mut s);
    s.runs[0].phase = 1;
    s.runs[0].hits.clear();
    ev.extend(pass(&w, &mut s));
    (s, ev)
}

/// The hit pass over an inline Arc then Line attack: the elite on the axis is hit by both phases
/// (two `Hit` events, the second the Line's own damage, with no bonus from the status it puts
/// on), the one 30 px to the right only by the Arc.
#[test]
fn an_arc_then_a_line_hit_the_axis_twice_and_the_side_once() {
    let (s, ev) = arc_then_line_pass(true);
    let hits = hits_on(&ev, 2);
    assert_eq!(hits[0].len(), 2, "the axis: both phases");
    assert_eq!(hits[1].len(), 1, "30 px right: the Arc only");
    assert!(hits[0][1] > hits[0][0], "the Line's damage is its own");
    let (plain, pev) = arc_then_line_pass(false);
    assert_eq!(hits_on(&pev, 2), hits, "the field changes no hit's damage");
    assert!(vulnerable_of(&plain, 0).is_empty());
    assert_eq!(vulnerable_of(&s, 0), vec![(20, 1)], "the snip put it once");
    assert!(
        vulnerable_of(&s, 1).is_empty(),
        "the Arc's target is not snipped"
    );
}

/// A companion's swing: it hits, but it is not the player's own combo, so it puts no snip and
/// leaves the player's combo, step flags, gauge and sweep record as they were. The elite stands
/// 60 px ahead of the companion; the companion's run is the fixture's own, with the Line phase
/// naming the snip.
#[test]
fn a_companions_swing_puts_no_snip_and_leaves_the_players_combo() {
    let e = worst_case::warmed_up();
    let Run::V2 { world, state } = e.run() else {
        panic!("the live rules");
    };
    let (mut w, mut s) = (World::clone(world), state.clone());
    let me = crate::sim::PlayerIdx::SOLO;
    let mut run = s
        .runs
        .iter()
        .find(|r| r.friendly && s.companions.iter().any(|c| c.id == r.owner))
        .expect("a companion's run")
        .clone();
    let enemy = s.enemies[0].clone();
    run.at = None;
    run.hits = Vec::new();
    run.phase = 0;
    run.tick = 0;
    let owner = run.owner;
    assert!(s.players.of_id(owner).is_none(), "not a player's");
    s.runs.clear();
    s.runs.push(run);
    s.enemies.clear();
    s.zones.clear();
    s.orbs.clear();
    s.boss = None;
    let from = s.at(s.find_ally(owner).expect("the companion"));
    let facing = s.runs[0].facing;
    let mut f = enemy;
    f.id = EntityId(FOE);
    f.at = centre(from, facing, Fx::px(60).0, 0);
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
    arc_then_line(&mut w, &s, true);
    let before = format!("{:?}", (&s.players[me].combo, &s.players[me].combat));
    let sweep = s.players[me].sweep_hits.clone();
    let mut ev = pass(&w, &mut s);
    s.runs[0].phase = 1;
    s.runs[0].hits.clear();
    ev.extend(pass(&w, &mut s));
    assert!(
        !hits_on(&ev, 1)[0].is_empty(),
        "the companion's swing hit the elite"
    );
    assert!(vulnerable_of(&s, 0).is_empty(), "and put no snip");
    assert_eq!(
        format!("{:?}", (&s.players[me].combo, &s.players[me].combat)),
        before,
        "the player's combo and combat are as they were"
    );
    assert_eq!(s.players[me].sweep_hits, sweep);
}
