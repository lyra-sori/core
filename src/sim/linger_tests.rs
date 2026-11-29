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

pub(super) fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

/// A party's world and state with the tick's other work taken away and the foes parked far away.
pub(super) fn bare(n: u8) -> (World, State) {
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
pub(super) fn circle_phase(w: &World) -> (AttackIndex, u8) {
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

pub(super) fn node(anchor: LingerAt, ticks: u32, rate_ticks: u32) -> LingerNode {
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
pub(super) fn name(w: &mut World, n: LingerNode, ty: Option<DamageType>) -> (AttackIndex, u8) {
    let (a, j) = circle_phase(w);
    let p = &mut w.attacks[usize::from(a.0)].phases[usize::from(j)];
    p.linger = Some(n);
    p.damage_type = ty;
    (a, j)
}

pub(super) const ORIGIN: Point = Point {
    x: Fx::px(100),
    y: Fx::px(50),
};

/// Pushes a run of player `owner` standing at `ORIGIN` in the named phase; its index.
pub(super) fn push_run(s: &mut State, owner: u8, attack: AttackIndex, phase: u8) -> usize {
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

pub(super) fn open(w: &World, s: &mut State, run: usize) {
    zones::open_linger(w, s, run);
}

pub(super) fn zone(s: &State) -> ZoneState {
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
        assert_eq!(l.damage, attacks::phase_damage(&w, &s, &s.runs[run]));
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
        opened.push(s.lingers[0]);
    }
    assert_eq!(
        opened[0], opened[1],
        "the two entries are equal field for field"
    );
}

// ---- the pulse ----

use crate::event::DomainEvent;
use crate::id::EntityId;
use crate::sim::state::Linger;

/// An area of `owner` standing at `at`, resolved as an opening would: `ticks`, `rate`, the step's
/// `damage` and `pct` percent of it per pulse, a circle of 40 px, no pull and no rider.
pub(super) fn linger(
    owner: u8,
    anchor: LingerAnchor,
    ticks: u16,
    rate: u16,
    damage: u32,
    pct: u16,
) -> Linger {
    Linger {
        owner,
        anchor,
        ticks_left: ticks,
        ticks,
        next_pulse: rate,
        rate_ticks: rate,
        damage,
        damage_pct: pct,
        shape: ZoneShape::Circle { radius: Fx::px(40) },
        pull: Fx(0),
        cuts_orbs: false,
        proc_pct: None,
        damage_type: None,
    }
}

pub(super) fn place(at: Point) -> LingerAnchor {
    LingerAnchor::Place {
        at,
        facing: Dir::UP,
    }
}

pub(super) const HERE: Point = Point {
    x: Fx::px(500),
    y: Fx::px(500),
};

/// A state with the foes' defence and hit points as the tests need, enemy `i` for `i < n` standing
/// on `HERE`.
pub(super) fn crowd(players: u8, n: usize) -> (World, State) {
    let (w, mut s) = bare(players);
    for e in s.enemies.iter_mut().take(n) {
        e.at = HERE;
        e.hp = 1_000_000;
    }
    (w, s)
}

pub(super) fn pulse(w: &World, s: &mut State) -> Vec<DomainEvent> {
    let mut ev = Vec::new();
    zones::deal_lingers(w, s, &mut ev);
    ev
}

/// `(target, damage, repeat, player)` of every `Hit`, in order.
fn hits(ev: &[DomainEvent]) -> Vec<(EntityId, u32, bool, Option<EntityId>)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::Hit {
                target,
                damage,
                repeat,
                player,
                ..
            } => Some((*target, *damage, *repeat, *player)),
            _ => None,
        })
        .collect()
}

/// T5 (timing): `ticks` 60 at rate 15 pulses on the 15th, 30th, 45th and 60th tick of life and is
/// gone after; a rate equal to the length pulses once, on the last tick; 20 at 7 pulses twice.
#[test]
fn an_area_pulses_at_its_rate_for_its_ticks() {
    for (ticks, rate, at) in [
        (60u16, 15u16, vec![15, 30, 45, 60]),
        (60, 60, vec![60]),
        (20, 7, vec![7, 14]),
    ] {
        let (w, mut s) = crowd(1, 1);
        s.lingers
            .push(linger(0, place(HERE), ticks, rate, 1_000, 50));
        let mut got = Vec::new();
        for life in 1..=u32::from(ticks) {
            if !hits(&pulse(&w, &mut s)).is_empty() {
                got.push(life);
            }
            if life == 20 && ticks == 60 && rate == 15 {
                assert_eq!((s.lingers[0].ticks_left, s.lingers[0].next_pulse), (40, 10));
            }
        }
        assert_eq!(got, at, "ticks {ticks} rate {rate}");
        assert!(s.lingers.is_empty(), "gone after its last tick");
    }
}

/// T6 (damage): the percent of the step's damage, floored at 1, through the pipeline: the `Hit`
/// is no repeat, no crit, no echo, credits the owner, and a kill credits the owner too.
#[test]
fn a_pulse_deals_its_percent_through_the_damage_pipeline() {
    let (w, mut s) = crowd(1, 1);
    let owner = s.players.id(slot(0));
    s.lingers.push(linger(0, place(HERE), 1, 1, 1_000, 30));
    let ev = pulse(&w, &mut s);
    assert_eq!(hits(&ev), vec![(s.enemies[0].id, 300, false, Some(owner))]);
    assert_eq!(s.enemies[0].hp, 999_700);
    for e in &ev {
        if let DomainEvent::Hit {
            source,
            crit,
            echo,
            damage_type,
            ..
        } = e
        {
            assert_eq!(
                (*source, *crit, *echo, *damage_type),
                (owner, false, false, None)
            );
        }
    }
    // The floor: 1 percent of 50 is 1.
    let (w, mut s) = crowd(1, 1);
    s.lingers.push(linger(0, place(HERE), 1, 1, 50, 1));
    assert_eq!(hits(&pulse(&w, &mut s))[0].1, 1);
    // A kill is the owner's.
    let (w, mut s) = crowd(1, 1);
    s.enemies[0].hp = 10;
    s.lingers.push(linger(0, place(HERE), 1, 1, 1_000, 50));
    let ev = pulse(&w, &mut s);
    assert!(
        ev.iter()
            .any(|e| matches!(e, DomainEvent::Died { killer: Some(k), .. } if *k == owner))
    );
}

/// T6: the entry's type reaches the `Hit` with the match-up of the target's profile.
#[test]
fn a_pulse_deals_the_entrys_type() {
    let (w, mut s) = crowd(1, 1);
    let ty = DamageType::ALL[1];
    let mut l = linger(0, place(HERE), 1, 1, 1_000, 100);
    l.damage_type = Some(ty);
    s.lingers.push(l);
    let ev = pulse(&w, &mut s);
    let DomainEvent::Hit { damage_type, .. } = ev
        .iter()
        .find(|e| matches!(e, DomainEvent::Hit { .. }))
        .expect("a hit")
    else {
        unreachable!()
    };
    assert_eq!(*damage_type, Some(ty));
}

/// T7 (targets): the 32 lowest IDs of 40 inside, the same each pulse; the shape's edge counts; a
/// foe outside, a defeated one and a player inside are not hit; events in ID order.
#[test]
fn a_pulse_hits_the_lowest_ids_inside_the_shape_in_order() {
    let (w, mut s) = crowd(2, 40);
    s.lingers.push(linger(0, place(HERE), 3, 1, 1_000, 10));
    s.players[slot(1)].at = HERE;
    s.enemies[3].hp = 0;
    let ids: Vec<_> = s.enemies.iter().map(|e| e.id).collect();
    let want: Vec<_> = (0..40)
        .filter(|&i| i != 3)
        .take(32)
        .map(|i| ids[i])
        .collect();
    for _ in 0..2 {
        let got: Vec<_> = hits(&pulse(&w, &mut s)).iter().map(|h| h.0).collect();
        assert_eq!(got, want);
    }
    // The edge: a foe whose circle just touches the shape is hit, one more unit out is not.
    let (w, mut s) = crowd(1, 0);
    let r = w.defs.agent(s.enemies[0].def).radius.0;
    let reach = Fx::px(40).0 + r;
    s.enemies[0].at = Point {
        x: Fx(HERE.x.0 + reach),
        y: HERE.y,
    };
    s.enemies[1].at = Point {
        x: Fx(HERE.x.0 + reach + 1),
        y: HERE.y,
    };
    s.enemies[0].hp = 1_000_000;
    s.enemies[1].hp = 1_000_000;
    s.lingers.push(linger(0, place(HERE), 1, 1, 1_000, 10));
    let got: Vec<_> = hits(&pulse(&w, &mut s)).iter().map(|h| h.0).collect();
    assert_eq!(got, vec![s.enemies[0].id]);
}

/// T8 (anchors and co-op): a `Player` area is centred on its owner at each pulse, a `Place` one
/// is not; a downed owner drops a `Player` area and not a `Place` one; an owner out drops both.
#[test]
fn anchors_and_a_downed_or_absent_owner() {
    // Player anchor: the second pulse hits what stands where the owner is then.
    let (w, mut s) = crowd(1, 1);
    s.players[slot(0)].at = HERE;
    s.lingers
        .push(linger(0, LingerAnchor::Player, 4, 2, 1_000, 10));
    assert!(hits(&pulse(&w, &mut s)).is_empty());
    assert_eq!(hits(&pulse(&w, &mut s)).len(), 1);
    s.players[slot(0)].at = Point {
        x: Fx::px(2_000),
        y: Fx::px(2_000),
    };
    s.enemies[1].at = s.players[slot(0)].at;
    pulse(&w, &mut s);
    let got: Vec<_> = hits(&pulse(&w, &mut s)).iter().map(|h| h.0).collect();
    assert_eq!(got, vec![s.enemies[1].id]);
    // Downed: the Player area is gone before it pulses, the Place one pulses and fills nothing.
    let (w, mut s) = crowd(1, 1);
    s.players[slot(0)].at = HERE;
    s.players[slot(0)].hp = 0;
    s.lingers
        .push(linger(0, LingerAnchor::Player, 4, 1, 1_000, 10));
    s.lingers.push(linger(0, place(HERE), 4, 1, 1_000, 10));
    let ev = pulse(&w, &mut s);
    assert_eq!(s.lingers.len(), 1);
    assert_eq!(hits(&ev).len(), 1);
    assert_eq!(s.players[slot(0)].combat.weapon_gauge, 0);
    // Out: both go.
    s.players[slot(0)].out = true;
    pulse(&w, &mut s);
    assert!(s.lingers.is_empty());
    // A second player's pulse credits the second player.
    let (w, mut s) = crowd(2, 1);
    let second = s.players.id(slot(1));
    s.lingers.push(linger(1, place(HERE), 1, 1, 1_000, 10));
    assert_eq!(hits(&pulse(&w, &mut s))[0].3, Some(second));
}

/// T9 (no credit): a pulse fills no gauge, tempo, rally, spirit or stack, writes no sweep record
/// and takes no draw when no rune is held.
#[test]
fn a_pulse_gives_no_combo_credit() {
    let (w, mut s) = crowd(1, 3);
    s.enemies[2].hp = 1;
    s.lingers.push(linger(0, place(HERE), 1, 1, 1_000, 50));
    let p = &s.players[slot(0)];
    let before = (
        p.combat.weapon_gauge,
        p.combat.gauge_step_fill,
        p.combat.combo_tempo,
        p.combat.rally,
        p.combat.spirit_level,
        p.combat.size_stacks,
        p.combat.rune_fire_owed,
        p.sweep_hits.clone(),
    );
    let draws = s.rng.states();
    let ev = pulse(&w, &mut s);
    assert!(!hits(&ev).is_empty());
    let p = &s.players[slot(0)];
    let after = (
        p.combat.weapon_gauge,
        p.combat.gauge_step_fill,
        p.combat.combo_tempo,
        p.combat.rally,
        p.combat.spirit_level,
        p.combat.size_stacks,
        p.combat.rune_fire_owed,
        p.sweep_hits.clone(),
    );
    assert_eq!(before, after);
    assert_eq!(draws, s.rng.states());
}

// ---- pull, riders, determinism ----

/// The distance in whole px from `a` to `b`, rounded down.
fn dist_px(a: Point, b: Point) -> i64 {
    let (dx, dy) = (i64::from(a.x.0 - b.x.0), i64::from(a.y.0 - b.y.0));
    i64::try_from((dx * dx + dy * dy).unsigned_abs().isqrt()).unwrap() / 256
}

/// T10 (pull): a regular enemy moves `pull` px toward the centre, never past it; an area with no
/// pull moves nothing; one defeated by the pulse is not moved.
#[test]
fn a_pull_moves_a_regular_enemy_toward_the_centre_and_never_past_it() {
    let (w, mut s) = crowd(1, 0);
    let c = w.map().start();
    let at = |dx: i32| Point {
        x: Fx(c.x.0 + Fx::px(dx).0),
        y: c.y,
    };
    s.enemies[0].at = at(30);
    s.enemies[1].at = at(5);
    s.enemies[2].at = at(20);
    for i in 0..3 {
        s.enemies[i].hp = 1_000_000;
    }
    s.enemies[2].hp = 1;
    let mut l = linger(0, place(c), 1, 1, 1_000, 10);
    l.pull = Fx::px(8);
    s.lingers.push(l);
    pulse(&w, &mut s);
    assert_eq!(dist_px(s.enemies[0].at, c), 22);
    assert_eq!(dist_px(s.enemies[1].at, c), 0, "no overshoot");
    assert_eq!(s.enemies[2].at, at(20), "a defeated enemy is not moved");
    // No pull: nothing moves.
    let (w, mut s) = crowd(1, 0);
    let c = w.map().start();
    let at = |dx: i32| Point {
        x: Fx(c.x.0 + Fx::px(dx).0),
        y: c.y,
    };
    s.enemies[0].at = at(30);
    s.enemies[0].hp = 1_000_000;
    s.lingers.push(linger(0, place(c), 1, 1, 1_000, 10));
    pulse(&w, &mut s);
    assert_eq!(s.enemies[0].at, at(30));
}

/// T10: a foe covered when the pulse starts stays targeted after another was pulled into the
/// shape; one pulled in during the pulse is not hit by it.
#[test]
fn the_target_set_is_fixed_before_the_pull() {
    let (w, mut s) = crowd(1, 0);
    let r = w.defs.agent(s.enemies[0].def).radius.0;
    let edge = Fx::px(40).0 + r;
    s.enemies[0].at = Point {
        x: HERE.x,
        y: HERE.y,
    };
    s.enemies[0].hp = 1_000_000;
    // Just outside: the pull of the first foe's pulse must not make it a target.
    s.enemies[1].at = Point {
        x: Fx(HERE.x.0 + edge + Fx::px(2).0),
        y: HERE.y,
    };
    s.enemies[1].hp = 1_000_000;
    let mut l = linger(0, place(HERE), 1, 1, 1_000, 10);
    l.pull = Fx::px(8);
    s.lingers.push(l);
    let got: Vec<_> = hits(&pulse(&w, &mut s)).iter().map(|h| h.0).collect();
    assert_eq!(got, vec![s.enemies[0].id]);
}

fn orb(at: Point, breakable: bool) -> crate::sim::state::OrbState {
    let e = worst_case::warmed_up();
    let Run::V2 { state, .. } = e.run() else {
        panic!("the live rules")
    };
    let mut o = state.orbs.first().expect("the worst case has orbs").clone();
    o.at = at;
    o.breakable = breakable;
    o
}

/// T11 (riders, orbs): `cuts_orbs` removes each breakable enemy orb inside the shape at each
/// pulse, with no enemy needed; an unbreakable one and one outside stay.
#[test]
fn cuts_orbs_removes_the_breakable_orbs_it_reaches() {
    let (w, mut s) = crowd(1, 0);
    let out = Point {
        x: Fx::px(900),
        y: HERE.y,
    };
    s.orbs = vec![orb(HERE, true), orb(HERE, false), orb(out, true)];
    let mut l = linger(0, place(HERE), 1, 1, 1_000, 10);
    l.cuts_orbs = true;
    s.lingers.push(l);
    let ev = pulse(&w, &mut s);
    assert_eq!(s.orbs.len(), 2);
    assert!(s.orbs.iter().all(|o| !(o.breakable && o.at == HERE)));
    assert_eq!(
        ev.iter()
            .filter(
                |e| matches!(e, DomainEvent::OrbBroken { player: Some(p), .. } if *p == slot(0))
            )
            .count(),
        1
    );
}

/// T11 (riders, runes): `proc_pct` 100 with a ready rune fires it on the hit; no `proc_pct` fires
/// none and takes no draw.
#[test]
fn proc_pct_fires_the_ready_runes_and_absent_means_none() {
    let ready = |w: &World, s: &State| -> bool {
        s.players[slot(0)].runes.iter().any(|r| {
            s.runes.on_hit(r.rune).is_some()
                && w.rune_attacks[usize::from(r.rune.index())].is_some()
        })
    };
    for proc in [Some(100u16), None] {
        let (w, mut s) = crowd(1, 1);
        for r in &mut s.players[slot(0)].runes {
            r.cooldown_left = 0;
        }
        assert!(ready(&w, &s), "the state holds an on-hit rune");
        let mut l = linger(0, place(HERE), 1, 1, 1_000, 10);
        l.proc_pct = proc;
        s.lingers.push(l);
        let attack = s.rng.attack.clone();
        pulse(&w, &mut s);
        let fired = s.players[slot(0)].runes.iter().any(|r| r.cooldown_left > 0);
        assert_eq!(fired, proc.is_some(), "proc {proc:?}");
        if proc.is_none() {
            assert_eq!(s.rng.attack, attack, "no draw without a factor");
        }
    }
}

/// T12: two copies of one state with an area give the same state at every tick.
#[test]
fn the_same_area_pulses_the_same_way_twice() {
    let (w, mut s) = crowd(2, 5);
    let mut l = linger(1, LingerAnchor::Player, 120, 7, 1_000, 40);
    l.pull = Fx::px(3);
    s.lingers.push(l);
    s.players[slot(1)].at = HERE;
    let mut t = s.clone();
    for tick in 0..120 {
        let (a, b) = (pulse(&w, &mut s), pulse(&w, &mut t));
        assert_eq!(hits(&a), hits(&b), "tick {tick}");
        assert_eq!(s.lingers, t.lingers);
        let hp = |s: &State| s.enemies.iter().map(|e| (e.hp, e.at)).collect::<Vec<_>>();
        assert_eq!(hp(&s), hp(&t));
    }
}

/// The list of areas is held inline in the state, so its size is a number to see: a field added to
/// `Linger` costs `MAX_LINGERS_ALIVE` copies of it in every `State`, every clone and every
/// rollback copy.
#[test]
fn the_inline_list_of_areas_is_sixteen_entries_of_sixty_bytes() {
    use super::state::Linger;
    use crate::inline::InlineVec;
    assert_eq!(size_of::<Linger>(), 60);
    assert!(
        size_of::<InlineVec<Linger, MAX_LINGERS_ALIVE>>()
            <= MAX_LINGERS_ALIVE * size_of::<Linger>() + align_of::<Linger>()
    );
}

/// `State::clone_from` moves the live areas only: the places past the length keep what the
/// destination held, which nothing reads.
#[test]
fn a_state_copy_moves_the_live_areas_only() {
    use super::state::Linger;
    let (_, mut dst) = bare(1);
    for _ in 0..3 {
        dst.lingers.push(Linger {
            damage: 777,
            ..Linger::default()
        });
    }
    dst.lingers.clear();
    let (_, mut src) = bare(1);
    src.lingers.push(Linger {
        damage: 5,
        ..Linger::default()
    });
    dst.clone_from(&src);
    assert_eq!(dst.lingers, src.lingers);
    assert!(
        dst.lingers.dead_slots()[..2]
            .iter()
            .all(|l| l.damage == 777)
    );
}
