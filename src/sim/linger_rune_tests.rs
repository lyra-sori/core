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

// ---- Run level: a pack, an engine, real steps ----

use super::trigger_tests::{Rig, full_effects, levelled_value, rig_from, st, trigger_kind};
use crate::fixed::Fx;
use crate::input::Input;
use crate::pack::Pack;
use serde_json::{Value, json};

fn node_json(rider: bool) -> Value {
    json!({ "anchor": "player", "ticks": 180, "rate_ticks": 20,
        "shape": { "type": "circle", "radius": 72 * 256 },
        "damage_pct": 30, "proc_pct": 30, "opens_with_runes": rider })
}

fn load(v: &Value) -> Pack {
    Pack::from_bytes(&serde_json::to_vec(v).unwrap()).expect("the test pack")
}

/// The Hammer's first step with the node on its active phase.
fn step_pack(rider: bool) -> Pack {
    load(&step_value(
        levelled_value(vec![], vec![], vec![], vec![]),
        rider,
    ))
}

/// `v` with the node on the Hammer's first step.
fn step_value(mut v: Value, rider: bool) -> Value {
    let hammer = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_hammer")
        .expect("the Hammer");
    hammer["trees"][0]["weapon"]["combo"]["main"]["attack"]["inline"][1]["linger"] =
        node_json(rider);
    v
}

/// The Rune Bloom spin's shape: a full-gauge smash of a 12-tick wind-up, 4 active ticks with a
/// 72 px box and the node, a 20-tick recovery; `per_rune` 4 on the gauge, and the trigger's end
/// ring when `trigger` names it.
fn spin_value(rider: bool, trigger: bool) -> Value {
    let extra = if trigger {
        let mut e = full_effects();
        e.push(json!({ "type": "end_ring" }));
        vec![trigger_kind(e)]
    } else {
        vec![]
    };
    let mut v = levelled_value(extra, vec![], vec![], vec![]);
    let hammer = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_hammer")
        .expect("the Hammer's expertise");
    let gauge = &mut hammer["styles"][0]["kinds"][0];
    gauge["per_rune"] = json!(4);
    gauge["spend"]["attack"] = json!({ "inline": [
        { "kind": "wind_up", "ticks": 12 },
        { "kind": "active", "ticks": 4, "type": "slash", "damage": 100,
          "hit_box": { "type": "circle", "radius": 72 * 256,
                       "offset": { "forward": 0, "right": 0 } },
          "linger": node_json(rider) },
        { "kind": "recovery", "ticks": 20 }
    ] });
    v
}

/// What one tick left of player 0: the flag, the rune runs, the open areas, the gauge.
#[derive(Debug, PartialEq, Eq, Clone)]
struct Tick {
    owed: u8,
    runes: Vec<u8>,
    areas: usize,
    gauge: (u32, u32),
}

fn look(r: &mut Rig) -> Tick {
    let s = st(&mut r.e);
    let c = &s.players[slot(0)].combat;
    Tick {
        owed: c.rune_fire_owed,
        runes: rune_slots(s, 0),
        areas: s.lingers.len(),
        gauge: (c.weapon_gauge, c.gauge_step_fill),
    }
}

fn cooling_rune(r: &mut Rig) {
    held(st(&mut r.e), 0, &[(Rune::Explosion, COOLING)]);
}

/// Presses (A, or the smash) on the first tick and runs `ticks` ticks in all.
fn run(r: &mut Rig, smash: bool, ticks: u32) -> Vec<Tick> {
    (0..ticks)
        .map(|k| {
            let press = k == 0;
            r.step([
                Input {
                    main: press && !smash,
                    smash: press && smash,
                    ..Input::default()
                },
                Input::default(),
                Input::default(),
            ]);
            look(r)
        })
        .collect()
}

fn idle(r: &mut Rig, ticks: u32) -> Vec<Tick> {
    (0..ticks)
        .map(|_| {
            r.step([Input::default(); 3]);
            look(r)
        })
        .collect()
}

/// How many times a rune run starts (the list goes from shorter to longer).
fn rune_starts(t: &[Tick]) -> usize {
    t.windows(2)
        .filter(|w| w[1].runes.len() > w[0].runes.len())
        .count()
        + usize::from(t.first().is_some_and(|f| !f.runes.is_empty()))
}

/// Idles until player 0's step has ended (bounded), then reads the tick.
fn finish_step(r: &mut Rig) -> Vec<Tick> {
    let mut seen = Vec::new();
    for _ in 0..200 {
        if !r.busy() {
            break;
        }
        seen.extend(idle(r, 1));
    }
    assert!(!r.busy(), "the step ends");
    seen
}

const FAR_ALONG: i32 = 4_000 * 256;

fn step_rig(rider: bool, along: i32) -> Rig {
    let mut r = rig_from(1, step_pack(rider), 1);
    r.along = along;
    cooling_rune(&mut r);
    r
}

/// R1: a real step with an enemy in its box: the hit fires the cooling rune once, the flag is
/// spent, the area stands, and the next step fires nothing forced; the control never fires.
#[test]
fn a_real_steps_first_hit_fires_the_rune_once() {
    let mut r = step_rig(true, Fx::px(24).0);
    let t = run(&mut r, false, 40);
    let opened = t.iter().position(|x| x.areas == 1).expect("the area opens");
    let fired = t
        .iter()
        .position(|x| !x.runes.is_empty())
        .expect("the owed fire lands");
    assert!(fired >= opened, "no fire before the area opens");
    assert_eq!(rune_starts(&t), 1, "once");
    assert!(t[opened..fired].iter().all(|x| x.owed <= 1));
    assert!(t[fired..].iter().all(|x| x.owed == 0), "spent at the hit");
    assert_eq!(t.last().unwrap().areas, 1, "the area stands");
    // The next step's hit fires nothing forced.
    finish_step(&mut r);
    assert!(look(&mut r).runes.is_empty());
    let next = run(&mut r, false, 40);
    assert_eq!(rune_starts(&next), 0);
    assert!(next.iter().all(|x| x.owed == 0));
    // The control.
    let mut c = step_rig(false, Fx::px(24).0);
    let t = run(&mut c, false, 40);
    assert!(t.iter().any(|x| x.areas == 1));
    assert!(t.iter().all(|x| x.owed == 0 && x.runes.is_empty()));
}

/// R2: no enemy in reach: the flag reads 1 from the opening to the step's end, then 0; an enemy
/// that walks in is hit by pulses, and the next step's hit fires nothing forced.
#[test]
fn with_no_enemy_in_reach_the_fire_is_lost_at_the_steps_end() {
    let mut r = step_rig(true, FAR_ALONG);
    let mut t = run(&mut r, false, 1);
    t.extend(finish_step(&mut r));
    let first = t.iter().position(|x| x.owed == 1).expect("owed");
    let last = t.iter().rposition(|x| x.owed == 1).unwrap();
    assert!(t[first..=last].iter().all(|x| x.owed == 1), "1 throughout");
    assert!(last > first, "owed over the active phase and after");
    assert!(t[last + 1..].iter().all(|x| x.owed == 0), "then 0");
    assert!(!t[last + 1..].is_empty());
    assert_eq!(rune_starts(&t), 0);
    assert!(t.iter().all(|x| x.areas <= 1));
    // An enemy walks in as the next step (inside the combo window) starts: the step hits it and
    // fires nothing forced.
    r.along = Fx::px(24).0;
    let next = run(&mut r, false, 40);
    assert!(
        r.e.events().len() <= 1024,
        "events are drained each tick, nothing to carry over"
    );
    assert_eq!(
        rune_starts(&next),
        0,
        "the next step's hit fires nothing forced"
    );
    assert!(next.iter().all(|x| x.owed == 0));
    assert!(next.iter().any(|x| x.areas == 1), "the first area stands");
}

fn spin_rig(rider: bool, trigger: bool) -> Rig {
    let mut r = rig_from(1, load(&spin_value(rider, trigger)), 1);
    cooling_rune(&mut r);
    r
}

/// R3: the spin: a B at a full gauge opens the area, the first landed hit fires the cooling rune
/// once, the gauge takes no `per_rune` from that fire, and the pulses at 20 and 40 fire none.
#[test]
fn the_spins_opening_hit_fires_once_and_the_pulses_fire_none() {
    let mut r = spin_rig(true, false);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 100;
    let t = run(&mut r, true, 80);
    assert!(t.iter().any(|x| x.areas == 1), "the area opens");
    assert_eq!(
        rune_starts(&t),
        1,
        "the opening hit fires once, no pulse fires"
    );
    let fired = t.iter().position(|x| !x.runes.is_empty()).unwrap();
    assert!(t[fired..].iter().all(|x| x.owed == 0));
    assert!(
        t.iter().all(|x| x.gauge == (0, 0)),
        "the spent gauge takes nothing from the forced fire: {:?}",
        t.last()
    );
}

/// R4: the giant trigger's end ring plays the same attack: it opens its area and never owes.
#[test]
fn the_end_ring_opens_its_area_and_never_owes() {
    let mut r = spin_rig(true, true);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 100;
    r.set_trigger(0, 3);
    let t = idle(&mut r, 30);
    assert!(
        t.iter().any(|x| x.runes.contains(&TRIGGER_RING_SLOT)),
        "the ring plays"
    );
    assert!(t.iter().any(|x| x.areas == 1), "the ring's area opens");
    assert!(t.iter().all(|x| x.owed == 0), "and owes nothing");
    assert!(
        t.iter()
            .all(|x| !x.runes.contains(&slot_of(Rune::Explosion))),
        "the cooling rune fires none"
    );
}

/// R5: a save taken while the fire is owed decodes to the same state; the restored run hashes
/// like the unsaved one on every later tick. (No rune is held: a held rune with no slot filled is
/// refused by a load.)
#[test]
fn a_save_taken_while_the_fire_is_owed_restores_the_run() {
    use crate::engine::{Engine, Run};
    use crate::savepoint::{decode_state, encode_state};
    let bundled: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
    let pack = load(&step_value(bundled, true));
    let setup = crate::run_setup::RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_hammer".into(),
        seed: 20_261_122,
        ..crate::run_setup::RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), 1).expect("a run");
    let owed = |e: &mut Engine| match e.run_mut() {
        Run::V2 { state, .. } => state.players[slot(0)].combat.rune_fire_owed,
        Run::V1 { .. } => panic!("the live rules"),
    };
    let press = Input {
        main: true,
        ..Input::default()
    };
    e.step(&[press, Input::default(), Input::default()]);
    for _ in 0..40 {
        if owed(&mut e) == 1 {
            break;
        }
        e.step(&[Input::default(); 3]);
    }
    assert_eq!(owed(&mut e), 1, "saved while owed");
    let fresh = e.clone();
    let bytes = encode_state(&e);
    let (saved, ..) = decode_state(&bytes, &fresh).expect("the save decodes");
    let mut restored = fresh.clone();
    match restored.run_mut() {
        Run::V2 { state, .. } => *state = saved.v2(),
        Run::V1 { .. } => panic!("the live rules"),
    }
    assert_eq!(restored.state_hash(), e.state_hash(), "decodes equal");
    for _ in 0..40 {
        e.step(&[Input::default(); 3]);
        restored.step(&[Input::default(); 3]);
        assert_eq!(restored.state_hash(), e.state_hash());
    }
}
