//! The lingering area over a state (ADR-SIM-5 point 9, ADR-SIM-9 points 3 and 4, ADR-SIM-7): how
//! an active phase opens one, the caps it counts inside, and what a pulse is. The state, hash and
//! save format of the entry are tested where they live; whole runs of a dormant pack are the
//! corpus.

use super::AttackIndex;
use super::state::{Aim, AttackRun, Dir, LingerAnchor, PlayerIdx, State, ZoneState};
use super::{World, attacks, hit_boxes, zones};
use crate::attack::DamageType;
use crate::attack::{HitBox, LingerAt, LingerNode, PhaseKind, ZoneShape};
use crate::bench_fixtures::worst_case;
use crate::engine::{Engine, Run};
use crate::fixed::{Fx, Point};
use crate::limits::{MAX_LINGERS_ALIVE, MAX_LINGERS_PER_OWNER, MAX_ZONES_ALIVE};

fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

/// A party's world and state with the tick's other work taken away and the foes parked far away.
fn bare(n: u8) -> (World, State) {
    let e: Engine = worst_case::warmed_up().into_party(n);
    let (w, s) = match e.run() {
        Run::V2 { world, state, .. } => (world, state),
        Run::V1 { .. } => panic!("the live rules"),
    };
    let mut s = s.clone();
    s.runs.clear();
    s.orbs.clear();
    s.zones.clear();
    s.echoes.clear();
    s.repeats.clear();
    s.lingers.clear();
    s.boss = None;
    for (i, e) in s.enemies.iter_mut().enumerate() {
        e.hp = 100_000;
        e.defence = 0;
        e.at = Point {
            x: Fx::px(10_000),
            y: Fx::px(10_000 + 100 * i32::try_from(i).unwrap()),
        };
    }
    (World::clone(w), s)
}

/// An attack of the run's table with an active circle phase: its index, the phase and the box.
fn circle_phase(w: &World) -> (AttackIndex, u8) {
    for (i, a) in w.attacks.iter().enumerate() {
        for (j, p) in a.phases.iter().enumerate() {
            if let (PhaseKind::Active, Some(HitBox::Circle { .. })) = (p.kind, &p.hit_box) {
                return (
                    AttackIndex(u16::try_from(i).unwrap()),
                    u8::try_from(j).unwrap(),
                );
            }
        }
    }
    panic!("an attack with an active circle");
}

fn node(anchor: LingerAt, ticks: u32, rate_ticks: u32) -> LingerNode {
    LingerNode {
        anchor,
        ticks,
        rate_ticks,
        shape: ZoneShape::Circle { radius: Fx::px(40) },
        damage_pct: 50,
        pull: None,
        cuts_orbs: false,
        proc_pct: None,
        opens_with_runes: false,
    }
}

/// Names `n` on the circle phase and gives it `ty`; returns where.
fn name(w: &mut World, n: LingerNode, ty: Option<DamageType>) -> (AttackIndex, u8) {
    let (a, j) = circle_phase(w);
    let p = &mut w.attacks[usize::from(a.0)].phases[usize::from(j)];
    p.linger = Some(n);
    p.damage_type = ty;
    (a, j)
}

const ORIGIN: Point = Point {
    x: Fx::px(100),
    y: Fx::px(50),
};

/// Pushes a run of player `owner` standing at `ORIGIN` in the named phase; its index.
fn push_run(s: &mut State, owner: u8, attack: AttackIndex, phase: u8) -> usize {
    s.runs.push(AttackRun {
        owner: s.players.id(slot(owner)),
        slot: 0,
        attack,
        speed_pct: 0,
        width_pct: 0,
        phase: phase.into(),
        tick: 0,
        facing: Dir::UP,
        aim: Aim::Fixed(Dir::UP),
        friendly: true,
        ranged: false,
        base: 1_000,
        atk_up_pct: 0,
        damage_pct: 100,
        type_bonus_pct: None,
        age: 0,
        hits: Vec::new(),
        smash: None,
        at: Some(ORIGIN),
        throw: None,
        homing: None,
        spot: None,
    });
    s.runs.len() - 1
}

fn open(w: &World, s: &mut State, run: usize) {
    zones::open_linger(w, s, run);
}

fn zone(s: &State) -> ZoneState {
    let _ = s;
    ZoneState {
        at: Point::default(),
        dir: Dir::UP,
        shape: ZoneShape::Circle { radius: Fx::px(10) },
        wind_left: 0,
        active_left: 5,
        wind_ticks: 0,
        active_ticks: 5,
        warn_only: false,
        friendly: true,
        owner: crate::id::EntityId(1),
        damage: 1,
        damage_type: None,
        breaks_charge: false,
        hits: Vec::new(),
        program: super::ProgramIndex(0),
    }
}

/// T1 (open, place): every field of the entry is the node's, the phase's or the run's, fixed then.
#[test]
fn a_place_node_opens_an_entry_with_the_nodes_numbers() {
    for ty in [None, Some(DamageType::ALL[1])] {
        let (mut w, mut s) = bare(1);
        let (a, j) = name(&mut w, node(LingerAt::Place, 60, 15), ty);
        let run = push_run(&mut s, 0, a, j);
        open(&w, &mut s, run);
        assert_eq!(s.lingers.len(), 1);
        let l = &s.lingers[0];
        let view = attacks::phase(&w, &s.runs[run], usize::from(j));
        let Some(HitBox::Circle { offset, .. }) = view.hit_box() else {
            panic!("a circle")
        };
        let at = hit_boxes::centre(ORIGIN, Dir::UP, offset.forward.0, offset.right.0);
        assert_eq!(l.owner, 0);
        assert_eq!(
            l.anchor,
            LingerAnchor::Place {
                at,
                facing: Dir::UP
            }
        );
        assert_eq!((l.ticks, l.ticks_left), (60, 60));
        assert_eq!((l.rate_ticks, l.next_pulse), (15, 15));
        assert_eq!(l.damage, attacks::phase_damage(&w, &s.runs[run]));
        assert!(l.damage > 0);
        assert_eq!(l.damage_pct, 50);
        assert_eq!(l.shape, ZoneShape::Circle { radius: Fx::px(40) });
        assert_eq!((l.pull, l.cuts_orbs, l.proc_pct), (Fx(0), false, None));
        assert_eq!(l.damage_type, ty);
    }
}

/// T1: the type is read once at the opening; a wider run changes nothing in the shape.
#[test]
fn the_entry_fixes_its_type_and_a_wider_run_does_not_widen_it() {
    let (mut w, mut s) = bare(1);
    let ty = Some(DamageType::ALL[1]);
    let (a, j) = name(&mut w, node(LingerAt::Place, 60, 15), ty);
    let run = push_run(&mut s, 0, a, j);
    s.runs[run].width_pct = 100;
    open(&w, &mut s, run);
    w.attacks[usize::from(a.0)].phases[usize::from(j)].damage_type = None;
    assert_eq!(s.lingers[0].damage_type, ty);
    assert_eq!(s.lingers[0].shape, ZoneShape::Circle { radius: Fx::px(40) });
}

/// T2: a `player` node stores the anchor, no position; an enemy's run, a companion's run and a run
/// of a player who is out open nothing.
#[test]
fn a_player_node_follows_and_only_a_present_player_opens_one() {
    let (mut w, mut s) = bare(2);
    let (a, j) = name(&mut w, node(LingerAt::Player, 30, 10), None);
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 1);
    assert_eq!(s.lingers[0].anchor, LingerAnchor::Player);
    s.lingers.clear();
    // An enemy's run.
    let run = push_run(&mut s, 0, a, j);
    s.runs[run].owner = s.enemies[0].id;
    s.runs[run].friendly = false;
    open(&w, &mut s, run);
    assert!(s.lingers.is_empty(), "an enemy's run opens none");
    // A player who is out.
    let run = push_run(&mut s, 1, a, j);
    s.players[slot(1)].out = true;
    open(&w, &mut s, run);
    assert!(s.lingers.is_empty(), "a player who is out opens none");
}

/// T3 (caps): the zone cap counts the areas; the area cap, the owner cap and the order.
#[test]
fn the_caps_count_areas_inside_the_zone_cap_and_drop_never_replace() {
    let cap = usize::try_from(MAX_ZONES_ALIVE).unwrap();
    // 128 zones: none opens; 127: one opens and the second is dropped.
    for (zones_alive, opened) in [(cap, 0), (cap - 1, 1)] {
        let (mut w, mut s) = bare(1);
        let (a, j) = name(&mut w, node(LingerAt::Place, 60, 15), None);
        s.zones = (0..zones_alive).map(|_| zone(&s)).collect();
        let r1 = push_run(&mut s, 0, a, j);
        let r2 = push_run(&mut s, 0, a, j);
        open(&w, &mut s, r1);
        open(&w, &mut s, r2);
        assert_eq!(s.lingers.len(), opened);
    }
    // 127 zones and one area: a zone placed now is dropped.
    let (mut w, mut s) = bare(1);
    let (a, j) = name(&mut w, node(LingerAt::Place, 60, 15), None);
    s.zones = (0..cap - 2).map(|_| zone(&s)).collect();
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 1);
    let z = zone(&s);
    zones::place(&mut s, z);
    let z = zone(&s);
    zones::place(&mut s, z);
    assert_eq!(s.zones.len(), cap - 1, "zones + areas stop at the cap");
    // 16 areas alive: the 17th is dropped, and the oldest stays.
    let (mut w, mut s) = bare(3);
    let (a, j) = name(&mut w, node(LingerAt::Place, 60, 15), None);
    for i in 0..MAX_LINGERS_ALIVE {
        let run = push_run(&mut s, u8::try_from(i % 3).unwrap(), a, j);
        s.runs[run].at = Some(Point {
            x: Fx::px(i32::try_from(i).unwrap()),
            y: Fx::px(0),
        });
        open(&w, &mut s, run);
    }
    let held = s.lingers.len();
    let run = push_run(&mut s, 2, a, j);
    open(&w, &mut s, run);
    assert!(held <= MAX_LINGERS_ALIVE);
    assert_eq!(s.lingers.len(), held.min(MAX_LINGERS_ALIVE));
    // One owner at 4: its 5th is dropped while the other player's opens.
    let (mut w, mut s) = bare(2);
    let (a, j) = name(&mut w, node(LingerAt::Place, 60, 15), None);
    for _ in 0..=MAX_LINGERS_PER_OWNER {
        let run = push_run(&mut s, 0, a, j);
        open(&w, &mut s, run);
    }
    assert_eq!(s.lingers.len(), MAX_LINGERS_PER_OWNER);
    let run = push_run(&mut s, 1, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), MAX_LINGERS_PER_OWNER + 1);
    assert_eq!(s.lingers.last().map(|l| l.owner), Some(1));
}

/// T3: two runs that begin on one tick with room for one: the first in `s.runs` order opens.
#[test]
fn with_room_for_one_the_first_run_opens() {
    let cap = usize::try_from(MAX_ZONES_ALIVE).unwrap();
    let (mut w, mut s) = bare(2);
    let (a, j) = name(&mut w, node(LingerAt::Place, 60, 15), None);
    s.zones = (0..cap - 1).map(|_| zone(&s)).collect();
    let first = push_run(&mut s, 1, a, j);
    let second = push_run(&mut s, 0, a, j);
    open(&w, &mut s, first);
    open(&w, &mut s, second);
    assert_eq!(s.lingers.len(), 1);
    assert_eq!(s.lingers[0].owner, 1);
}

/// T4 (dormant): the bundled pack names no node, so a run of each bench case never holds an area.
#[test]
fn a_pack_that_names_no_node_never_holds_an_area() {
    use crate::bench_fixtures::{hit_case, time_limit_case};
    for mut e in [
        worst_case::warmed_up(),
        hit_case::warmed_up(),
        time_limit_case::warmed_up(),
    ] {
        for _ in 0..60 {
            e.step(&[Default::default(); 3]);
            let Run::V2 { state, .. } = e.run() else {
                panic!("the live rules")
            };
            assert!(state.lingers.is_empty());
        }
    }
}

/// An attack whose circle phase `j` follows another phase: the attack and `j`.
fn second_phase(w: &World) -> (AttackIndex, u8) {
    for (i, a) in w.attacks.iter().enumerate() {
        for (j, p) in a.phases.iter().enumerate().skip(1) {
            if let (PhaseKind::Active, Some(HitBox::Circle { .. })) = (p.kind, &p.hit_box) {
                return (
                    AttackIndex(u16::try_from(i).unwrap()),
                    u8::try_from(j).unwrap(),
                );
            }
        }
    }
    panic!("an attack with a circle phase after another");
}

/// T17 (`keeps_hits` and the area): the flag decides whether the run's hit list is emptied and
/// nothing else; the opening reads neither the list nor the flag.
#[test]
fn keeps_hits_and_an_area_on_one_phase_do_not_touch() {
    let mut opened = Vec::new();
    for keeps in [false, true] {
        let (mut w, mut s) = bare(1);
        let (a, j) = second_phase(&w);
        let p = &mut w.attacks[usize::from(a.0)].phases[usize::from(j)];
        p.linger = Some(node(LingerAt::Place, 60, 15));
        p.keeps_hits = keeps;
        let run = push_run(&mut s, 0, a, j - 1);
        s.runs[run].hits.push((s.enemies[0].id, 0));
        // The earlier phase ends this tick: the next begins and opens its area.
        s.runs[run].tick = attacks::phase(&w, &s.runs[run], usize::from(j - 1))
            .ticks
            .saturating_sub(1);
        let mut ev = Vec::new();
        attacks::advance_runs(&w, &mut s, &mut ev);
        assert_eq!(s.lingers.len(), 1, "keeps_hits {keeps}");
        assert_eq!(
            s.runs[0].hits.len(),
            usize::from(keeps),
            "keeps_hits {keeps}"
        );
        opened.push(s.lingers[0].clone());
    }
    assert_eq!(
        opened[0], opened[1],
        "the two entries are equal field for field"
    );
}
