//! The lingering area's opening fire (ADR-SIM-9 points 3 and 4): an area whose node names
//! `opens_with_runes` owes its owner's step one rune fire when it opens, spent at the step's first
//! landed combo hit by the rune-fire primitive. State-level cases over a bare state; every number
//! is a test value.

use super::World;
use super::entity::Who;
use super::linger_tests::{
    HERE, bare, crowd, linger, name, node, open, place, pulse, push_run, slot, zone,
};
use super::player::TRIGGER_RING_SLOT;
use super::rune_fire_tests::{COOLING, held, land_on, owed, rune_slots, slot_of};
use super::state::State;
use crate::attack::{LingerAt, LingerNode};
use crate::limits::{MAX_LINGERS_ALIVE, MAX_LINGERS_PER_OWNER, MAX_ZONES_ALIVE};
use crate::rune::Rune;

fn rider() -> LingerNode {
    LingerNode {
        opens_with_runes: true,
        ..node(LingerAt::Player, 60, 20)
    }
}

/// A world with the circle phase naming `n`, and its attack and phase.
fn named(players: u8, n: LingerNode) -> (World, State, super::AttackIndex, u8) {
    let (mut w, s) = bare(players);
    let (a, j) = name(&mut w, n, None);
    (w, s, a, j)
}

/// L1: a combo-slot run opens an area and owes one fire; the entry is the control's, field for
/// field.
#[test]
fn an_opening_that_names_the_field_owes_one_fire() {
    let (w, mut s, a, j) = named(1, rider());
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 1);
    assert_eq!(owed(&s, 0), 1);
    let (w2, mut c, a2, j2) = named(
        1,
        LingerNode {
            opens_with_runes: false,
            ..rider()
        },
    );
    let run = push_run(&mut c, 0, a2, j2);
    open(&w2, &mut c, run);
    assert_eq!(c.lingers.len(), 1);
    assert_eq!(owed(&c, 0), 0);
    assert_eq!(s.lingers[0], c.lingers[0]);
}

/// L2: without the field the flag stays 0, and a flag already owed stays 1.
#[test]
fn without_the_field_nothing_is_owed_and_nothing_is_cleared() {
    let plain = LingerNode {
        opens_with_runes: false,
        ..rider()
    };
    let (w, mut s, a, j) = named(1, plain.clone());
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(owed(&s, 0), 0);
    s.lingers.clear();
    s.players[slot(0)].combat.rune_fire_owed = 1;
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 1);
    assert_eq!(owed(&s, 0), 1);
}

/// L3: coalescing, and the step's first combo hit fires the rune once.
#[test]
fn the_fire_is_owed_once_and_spent_once() {
    let (w, mut s, a, j) = named(1, rider());
    s.players[slot(0)].combat.rune_fire_owed = 1;
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(owed(&s, 0), 1, "a surge already owed stays 1");
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 2);
    assert_eq!(owed(&s, 0), 1, "two openings in one step owe 1");
    let (w, mut s) = {
        let (w, mut s) = crowd(1, 1);
        let mut w2 = w;
        let (a, j) = name(&mut w2, rider(), None);
        let run = push_run(&mut s, 0, a, j);
        open(&w2, &mut s, run);
        (w2, s)
    };
    held(&mut s, 0, &[(Rune::Explosion, COOLING)]);
    assert_eq!(owed(&s, 0), 1);
    land_on(&w, &mut s, 0, true, Who::Enemy(0));
    assert_eq!(rune_slots(&s, 0), vec![slot_of(Rune::Explosion)]);
    assert_eq!(owed(&s, 0), 0);
    land_on(&w, &mut s, 0, true, Who::Enemy(0));
    assert_eq!(
        rune_slots(&s, 0),
        vec![slot_of(Rune::Explosion)],
        "a second combo hit of the step fires none"
    );
}

/// L4: only the opening owner's flag; a companion's or an out owner's area opens nothing.
#[test]
fn only_the_opening_players_flag_is_set() {
    let (w, mut s, a, j) = named(3, rider());
    let run = push_run(&mut s, 1, a, j);
    open(&w, &mut s, run);
    assert_eq!([owed(&s, 0), owed(&s, 1), owed(&s, 2)], [0, 1, 0]);
    s.lingers.clear();
    s.players[slot(1)].combat.rune_fire_owed = 0;
    // An enemy's run (no player owner).
    let run = push_run(&mut s, 0, a, j);
    s.runs[run].owner = s.enemies[0].id;
    s.runs[run].friendly = false;
    open(&w, &mut s, run);
    assert!(s.lingers.is_empty());
    // An owner who is out.
    let run = push_run(&mut s, 2, a, j);
    s.players[slot(2)].out = true;
    open(&w, &mut s, run);
    assert!(s.lingers.is_empty());
    assert_eq!([owed(&s, 0), owed(&s, 1), owed(&s, 2)], [0, 0, 0]);
}

/// L5: an area that is dropped, or a phase that deals nothing, owes nothing.
#[test]
fn an_area_that_does_not_open_owes_nothing() {
    // The owner cap.
    let (w, mut s, a, j) = named(1, rider());
    for _ in 0..MAX_LINGERS_PER_OWNER {
        s.lingers.push(linger(0, place(HERE), 60, 20, 1_000, 10));
    }
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), MAX_LINGERS_PER_OWNER);
    assert_eq!(owed(&s, 0), 0);
    // The alive cap, held by the other players' areas.
    let (w, mut s, a, j) = named(3, rider());
    for i in 0..MAX_LINGERS_ALIVE {
        let owner = u8::try_from(1 + i % 2).unwrap();
        s.lingers
            .push(linger(owner, place(HERE), 60, 20, 1_000, 10));
    }
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), MAX_LINGERS_ALIVE);
    assert_eq!(owed(&s, 0), 0);
    // The zone cap.
    let (w, mut s, a, j) = named(1, rider());
    let cap = usize::try_from(MAX_ZONES_ALIVE).unwrap();
    s.zones = (0..cap).map(|_| zone(&s)).collect();
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert!(s.lingers.is_empty());
    assert_eq!(owed(&s, 0), 0);
    // A phase that deals nothing.
    let (w, mut s, a, j) = named(1, rider());
    let run = push_run(&mut s, 0, a, j);
    s.runs[run].damage_pct = 0;
    open(&w, &mut s, run);
    assert!(s.lingers.is_empty());
    assert_eq!(owed(&s, 0), 0);
}

/// L6: the end ring's run opens its area and owes nothing.
#[test]
fn a_run_no_combo_hit_follows_owes_nothing() {
    let (w, mut s, a, j) = named(1, rider());
    let run = push_run(&mut s, 0, a, j);
    s.runs[run].slot = TRIGGER_RING_SLOT;
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 1);
    assert_eq!(owed(&s, 0), 0);
}

/// L7: the first combo hit after the opening fires the cooling rune once; the forced fire counts
/// nothing for the gauge.
#[test]
fn the_first_combo_hit_spends_the_opening_fire() {
    let (mut w, mut s) = crowd(1, 1);
    let (a, j) = name(&mut w, rider(), None);
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    held(&mut s, 0, &[(Rune::Explosion, COOLING)]);
    let fires = s.scratch.rune_fires;
    land_on(&w, &mut s, 0, true, Who::Enemy(0));
    assert_eq!(rune_slots(&s, 0), vec![slot_of(Rune::Explosion)]);
    assert_eq!(s.scratch.rune_fires, fires);
    assert_eq!(owed(&s, 0), 0);
}

/// L8: a pulse of the opening's own area never spends it; the next combo hit does.
#[test]
fn a_pulse_of_the_opening_area_does_not_spend_it() {
    let (mut w, mut s) = crowd(1, 1);
    let (a, j) = name(&mut w, rider(), None);
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    held(&mut s, 0, &[(Rune::Explosion, COOLING)]);
    // Stand the area on the crowd, due now, with a proc factor of 100.
    let l = &mut s.lingers[0];
    l.anchor = place(HERE);
    l.next_pulse = 1;
    l.proc_pct = Some(100);
    pulse(&w, &mut s);
    assert_eq!(owed(&s, 0), 1);
    assert!(rune_slots(&s, 0).is_empty());
    land_on(&w, &mut s, 0, true, Who::Enemy(0));
    assert_eq!(owed(&s, 0), 0);
    assert_eq!(rune_slots(&s, 0), vec![slot_of(Rune::Explosion)]);
}
