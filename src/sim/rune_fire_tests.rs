//! The rune-fire primitive (`runes::fire_all`, `runes::fire_owed`): a player that owes a fire
//! (`PlayerCombat::rune_fire_owed` = 1) fires every on-hit rune once at the first landed combo
//! hit of the step, after the hit's normal fire, with no draw and no cooldown read or set; forced
//! fires never count for the gauge's `per_rune`. State-level tests call the primitive and the
//! hit path (`collide::damage`) over a bare state; run-level tests press a step on an engine.
//! Every number is a test value.

use super::entity::Who;
use super::gauge_fill_tests::{BASE, Cfg, FAR, INNER, ME, Rig, rig, st};
use super::linger_tests::{HERE, crowd, linger, place, pulse};
use super::repeat_tests::{bare, draws_since, slot};
use super::runes::{FIRST_SLOT, MISSILE_SLOT};
use super::state::{HeldRune, PartState, PlayerIdx, State};
use super::{Shot, World, collide, combat, runes};
use crate::bench_fixtures::worst_case;
use crate::engine::Run;
use crate::event::DomainEvent;
use crate::id::EntityId;
use crate::input::Input;
use crate::rune::Rune;

pub(super) const COOLING: u32 = 5_000;

pub(super) fn held(s: &mut State, me: u8, list: &[(Rune, u32)]) {
    let r = &mut s.players[slot(me)].runes;
    r.clear();
    for &(rune, cooldown_left) in list {
        r.push(HeldRune {
            rune,
            cooldown_left,
        });
    }
}

fn cooldowns(s: &State, me: u8) -> Vec<u32> {
    s.players[slot(me)]
        .runes
        .iter()
        .map(|r| r.cooldown_left)
        .collect()
}

/// The slots of the on-hit rune runs player `me` has, in order of the state's runs.
pub(super) fn rune_slots(s: &State, me: u8) -> Vec<u8> {
    let owner = slot(me).id();
    s.runs
        .iter()
        .filter(|r| r.owner == owner && r.slot >= FIRST_SLOT)
        .map(|r| r.slot)
        .collect()
}

pub(super) fn slot_of(rune: Rune) -> u8 {
    FIRST_SLOT + rune.index()
}

/// A state with player `me` owing a fire and holding `list`; the foe it is fired at.
fn owing(n: u8, list: &[(Rune, u32)]) -> (World, State, EntityId, crate::fixed::Point) {
    let (w, mut s) = bare(n, 1);
    held(&mut s, 0, list);
    s.players[slot(0)].combat.rune_fire_owed = 1;
    let (id, at) = (s.enemies[0].id, s.enemies[0].at);
    (w, s, id, at)
}

fn shot(s: &State, me: u8, combo: bool, target: Who) -> Shot {
    Shot {
        at: s.at(target),
        owner: slot(me).id(),
        friendly: true,
        damage: 10,
        damage_type: None,
        breaks_charge: false,
        smash: None,
        combo,
        rune: None,
        chain: false,
        dot: false,
    }
}

pub(super) fn land_on(w: &World, s: &mut State, me: u8, combo: bool, target: Who) {
    let b = shot(s, me, combo, target);
    collide::damage(w, s, slot(me), b, target, &mut Vec::new());
}

pub(super) fn owed(s: &State, me: u8) -> u8 {
    s.players[slot(me)].combat.rune_fire_owed
}

// ---- T1: the primitive ----

/// Two runes on cooldown, a step that names a proc factor: the owed fire fires both, neither
/// cooldown moves, no draw is taken, the flag is cleared.
#[test]
fn the_owed_fire_fires_every_rune_with_no_draw_and_no_cooldown() {
    let (w, mut s, id, at) = owing(1, &[(Rune::Explosion, 100), (Rune::Thunder, 0)]);
    let rng = s.rng.attack.clone();
    runes::fire_owed(&w, &mut s, slot(0), id, at, &mut Vec::new());
    assert_eq!(
        rune_slots(&s, 0),
        vec![slot_of(Rune::Explosion), slot_of(Rune::Thunder)]
    );
    assert_eq!(cooldowns(&s, 0), vec![100, 0]);
    assert_eq!(s.rng.attack, rng);
    assert_eq!(owed(&s, 0), 0);
}

/// `fire_all` clears no flag (the counter calls it with its own) and counts what it fired.
#[test]
fn fire_all_counts_the_runes_and_clears_nothing() {
    let (w, mut s, id, at) = owing(1, &[(Rune::Explosion, 3), (Rune::Thunder, 0)]);
    let n = runes::fire_all(&w, &mut s, slot(0), id, at, &mut Vec::new());
    assert_eq!(n, 2);
    assert_eq!(owed(&s, 0), 1);
    assert_eq!(cooldowns(&s, 0), vec![3, 0]);
}

/// Over a run: the step's first landed hit fires both cooling runes once each, though two foes
/// are hit; nothing else fires, no draw is taken (a twin without the flag draws the same) and
/// the cooldowns run down as in the twin.
#[test]
fn the_first_hit_of_a_step_fires_both_runes_once() {
    let cfg = Cfg {
        proc_pct: Some(1),
        ..BASE
    };
    let go = |owed: bool| {
        let mut r = rig(cfg, 1, 2);
        r.runes(&[(Rune::Explosion, COOLING), (Rune::Thunder, COOLING)]);
        let o = drive(&mut r, owed, 40, |_| vec![INNER, INNER]);
        (
            o,
            cooldowns(st(&mut r.e), 0),
            st(&mut r.e).rng.attack.clone(),
        )
    };
    let (twin, twin_cool, twin_rng) = go(false);
    assert!(twin.fired_at().is_none(), "no flag: nothing fires");
    let (o, cool, rng) = go(true);
    let at = o.fired_at().expect("the owed fire");
    assert!(
        at > 0,
        "the hit lands after the step starts and the flag is set"
    );
    assert_eq!(
        o.runes[at],
        vec![slot_of(Rune::Explosion), slot_of(Rune::Thunder)]
    );
    assert_eq!(o.owed[at], 0, "cleared at the first hit");
    assert!(o.owed[..at].iter().all(|&f| f == 1));
    assert_eq!(cool, twin_cool, "no cooldown set or reset");
    assert_eq!(rng, twin_rng, "no draw");
}

// ---- T2: after the normal fire ----

/// A rune ready at the hit fires normally once (its cooldown is set as for any fire); a rune on
/// cooldown fires forced and keeps its cooldown.
#[test]
fn the_owed_fire_follows_the_normal_fire() {
    let go = |owed: bool| {
        let mut r = rig(BASE, 1, 1);
        r.runes(&[(Rune::Explosion, 0), (Rune::Thunder, COOLING)]);
        let o = drive(&mut r, owed, 40, |_| vec![INNER]);
        (o, cooldowns(st(&mut r.e), 0))
    };
    let (twin, twin_cool) = go(false);
    let t = twin.fired_at().expect("the normal fire");
    assert_eq!(twin.runes[t], vec![slot_of(Rune::Explosion)]);
    let (o, cool) = go(true);
    let at = o.fired_at().expect("the fires");
    assert_eq!(at, t, "the same hit");
    assert_eq!(
        o.runes[at],
        vec![slot_of(Rune::Explosion), slot_of(Rune::Thunder)],
        "the explosion once, then the cooling thunder"
    );
    assert_eq!(cool[0], twin_cool[0], "the normal fire set the cooldown");
    assert!(cool[0] > 0);
    assert_eq!(cool[1], twin_cool[1], "the forced fire left it");
}

/// A rune a proc draw refused fires forced; the draw was taken once for it, as today.
#[test]
fn a_rune_the_draw_refused_fires_forced() {
    let (w, mut s, id, at) = owing(1, &[(Rune::Explosion, 0)]);
    // A seed whose first draw fails a 1 percent factor.
    let seed = (0..64u64)
        .find(|&k| {
            let mut r = crate::rng::derive(k, crate::rng::TAG_ATTACK);
            r.below(100) >= 1
        })
        .expect("a seed");
    s.rng.attack = crate::rng::derive(seed, crate::rng::TAG_ATTACK);
    let before = s.rng.attack.clone();
    let mut ev = Vec::new();
    let normal = runes::on_hit(&w, &mut s, slot(0), id, at, &mut ev, Some(1));
    assert_eq!(normal, 0, "the draw refused it");
    assert_eq!(draws_since(&before, &s), 1);
    let after_normal = s.rng.attack.clone();
    runes::fire_owed(&w, &mut s, slot(0), id, at, &mut ev);
    assert_eq!(rune_slots(&s, 0), vec![slot_of(Rune::Explosion)]);
    assert_eq!(s.rng.attack, after_normal, "the forced fire drew nothing");
    assert_eq!(cooldowns(&s, 0), vec![0]);
}

// ---- T3: a busy slot ----

#[test]
fn a_busy_slot_refuses_and_the_flag_is_cleared() {
    let (w, mut s, id, at) = owing(
        1,
        &[
            (Rune::Explosion, 7),
            (Rune::Thunder, 0),
            (Rune::HomingMissiles, COOLING),
        ],
    );
    // Explosion's slot and the first missile's slot already run.
    let explosion = w.rune_attacks[usize::from(Rune::Explosion.index())].expect("an attack");
    let mut ev = Vec::new();
    let facing = s.players[slot(0)].facing;
    assert!(super::attacks::start_rune(
        &w,
        &mut s,
        slot(0),
        slot_of(Rune::Explosion),
        at,
        facing,
        explosion,
        1,
        &mut ev
    ));
    assert!(super::attacks::start_rune(
        &w,
        &mut s,
        slot(0),
        MISSILE_SLOT,
        at,
        facing,
        explosion,
        1,
        &mut ev
    ));
    let before = s.runs.len();
    runes::fire_owed(&w, &mut s, slot(0), id, at, &mut ev);
    let slots = rune_slots(&s, 0);
    assert_eq!(
        slots
            .iter()
            .filter(|&&k| k == slot_of(Rune::Explosion))
            .count(),
        1,
        "no second run in a busy slot"
    );
    assert_eq!(s.runs.len(), before + 1, "only the free thunder started");
    assert!(slots.contains(&slot_of(Rune::Thunder)));
    assert_eq!(slots.iter().filter(|&&k| k >= MISSILE_SLOT).count(), 1);
    assert_eq!(cooldowns(&s, 0), vec![7, 0, COOLING]);
    assert_eq!(owed(&s, 0), 0);
}

// ---- T4: nothing held ----

#[test]
fn with_no_rune_held_the_first_hit_clears_the_flag_and_does_nothing() {
    let (w, mut s, ..) = owing(1, &[]);
    let (rng, events) = (s.rng.states(), s.runs.len());
    land_on(&w, &mut s, 0, true, Who::Enemy(0));
    assert_eq!(owed(&s, 0), 0);
    assert_eq!((s.rng.states(), s.runs.len()), (rng, events));
    // The next step's hit fires nothing.
    held(&mut s, 0, &[(Rune::Explosion, COOLING)]);
    land_on(&w, &mut s, 0, true, Who::Enemy(0));
    assert!(rune_slots(&s, 0).is_empty());
}

// ---- T5: which runes ----

#[test]
fn only_the_on_hit_runes_fire_and_each_as_a_normal_fire_does() {
    let (mut w, mut s, id, at) = owing(
        1,
        &[
            (Rune::Bleed, 0),
            (Rune::Explosion, COOLING),
            (Rune::Boomerang, COOLING),
            (Rune::HomingMissiles, COOLING),
            (Rune::Thunder, COOLING),
        ],
    );
    // Thunder has no compiled attack: it is skipped.
    w.rune_attacks[usize::from(Rune::Thunder.index())] = None;
    let missiles = u8::try_from(
        s.runes
            .on_hit(Rune::HomingMissiles)
            .and_then(|e| e.missiles)
            .unwrap_or(1),
    )
    .unwrap();
    runes::fire_owed(&w, &mut s, slot(0), id, at, &mut Vec::new());
    let slots = rune_slots(&s, 0);
    assert!(slots.contains(&slot_of(Rune::Explosion)));
    assert!(!slots.contains(&slot_of(Rune::Thunder)));
    assert!(!slots.contains(&slot_of(Rune::Bleed)));
    assert_eq!(
        slots.iter().filter(|&&k| k >= MISSILE_SLOT).count(),
        usize::from(missiles)
    );
    let boomerang = s
        .runs
        .iter()
        .find(|r| r.slot == slot_of(Rune::Boomerang))
        .expect("thrown");
    assert!(boomerang.throw.is_some());
}

/// No damage-over-time stack beyond what `apply_dots` gives the same hit.
#[test]
fn the_owed_fire_adds_no_damage_over_time_stack() {
    let stacks = |owed: bool| {
        let (w, mut s, ..) = owing(1, &[(Rune::Bleed, 0), (Rune::Explosion, COOLING)]);
        s.players[slot(0)].combat.rune_fire_owed = u8::from(owed);
        land_on(&w, &mut s, 0, true, Who::Enemy(0));
        s.enemies[0]
            .statuses
            .iter()
            .map(|st| (st.kind, st.stacks))
            .collect::<Vec<_>>()
    };
    assert_eq!(stacks(true), stacks(false));
    assert!(!stacks(false).is_empty(), "the bleed is applied by the hit");
}

// ---- T6: when it is lost ----

#[test]
fn a_flag_left_at_the_steps_end_is_cleared_and_fires_nothing_later() {
    let mut r = rig(BASE, 1, 1);
    r.runes(&[(Rune::Explosion, COOLING)]);
    let o = drive(&mut r, true, 40, |_| vec![FAR]);
    assert_eq!(o.owed[0], 1);
    assert_eq!(*o.owed.last().unwrap(), 0, "cleared by the end of the step");
    assert!(o.fired_at().is_none());
    // The next step's hit fires nothing.
    let o = drive(&mut r, false, 40, |_| vec![INNER]);
    assert!(o.fired_at().is_none());
}

/// A flag set while no step runs is gone once the next step starts.
#[test]
fn the_next_step_start_clears_a_flag_set_between_steps() {
    let mut r = rig(BASE, 1, 1);
    r.runes(&[(Rune::Explosion, COOLING)]);
    st(&mut r.e).players[ME].combat.rune_fire_owed = 1;
    let o = drive(&mut r, false, 40, |_| vec![INNER]);
    assert!(o.fired_at().is_none());
    assert!(o.owed.iter().all(|&f| f == 0));
}

/// Cleared with no gauge and no counter bonus named: the bundled pack names neither.
#[test]
fn the_end_of_step_clear_needs_no_gauge_or_counter_bonus() {
    let mut e = worst_case::warmed_up();
    {
        let Run::V2 { world, state } = e.run_mut() else {
            panic!("the live rules");
        };
        assert!(!world.has_gauge && !world.has_counter_bonus);
        state.players[ME].combat.rune_fire_owed = 1;
        // No step runs: the bench player's combo is stopped for the tick.
        let c = &mut state.players[ME].combo;
        c.running = false;
        c.charge = None;
        c.hold = None;
    }
    e.step(&[Input::default(); 3]);
    assert_eq!(st(&mut e).players[ME].combat.rune_fire_owed, 0);
}

// ---- T7: what takes no owed fire ----

#[test]
fn a_repeat_a_runes_own_hit_and_a_pulse_take_no_owed_fire() {
    let (w, mut s, ..) = owing(1, &[(Rune::Explosion, COOLING)]);
    // A hit that is not a combo hit: a rune's own run's.
    land_on(&w, &mut s, 0, false, Who::Enemy(0));
    assert_eq!(owed(&s, 0), 1);
    assert!(rune_slots(&s, 0).is_empty());
    // A queued repeat's hit.
    s.tick = 10;
    let a = super::repeat_tests::list(&s, &[0]);
    let mut e = super::repeat_tests::entry(&w, 0, 10, 100, a);
    e.proc_pct = Some(100);
    s.repeats.push(e);
    combat::deal_repeats(&w, &mut s, &mut Vec::new());
    assert_eq!(owed(&s, 0), 1);
    assert!(
        rune_slots(&s, 0).is_empty(),
        "the cooling rune is not forced"
    );
    // A linger pulse with a proc factor.
    let (w, mut s) = crowd(1, 1);
    held(&mut s, 0, &[(Rune::Explosion, COOLING)]);
    s.players[slot(0)].combat.rune_fire_owed = 1;
    let mut l = linger(0, place(HERE), 4, 1, 1_000, 10);
    l.proc_pct = Some(100);
    s.lingers.push(l);
    pulse(&w, &mut s);
    assert_eq!(owed(&s, 0), 1);
    assert!(rune_slots(&s, 0).is_empty());
    // The next combo hit takes it.
    land_on(&w, &mut s, 0, true, Who::Enemy(0));
    assert_eq!(owed(&s, 0), 0);
    assert_eq!(rune_slots(&s, 0), vec![slot_of(Rune::Explosion)]);
}

/// An enemy, the boss and a boss part each take the owed fire as the step's first combo hit.
#[test]
fn an_enemy_the_boss_and_a_part_each_take_it() {
    let e = worst_case::warmed_up();
    let Run::V2 { world, state, .. } = e.run() else {
        panic!("the live rules");
    };
    let w = World::clone(world);
    let mut base = state.clone();
    base.runs.clear();
    held(&mut base, 0, &[(Rune::Explosion, COOLING)]);
    base.players[slot(0)].combat.rune_fire_owed = 1;
    let boss = base
        .boss
        .as_mut()
        .expect("the bundled worst case has a boss");
    boss.hp = 1_000_000;
    // The bundled worst case's boss has no part: give it one.
    let id = EntityId(base.next_id);
    base.next_id += 1;
    let b = base.boss.as_mut().unwrap();
    b.parts = vec![PartState {
        id,
        name: crate::id::ContentId::from("horn"),
        kind: b.kind,
        hp: 1_000_000,
        max_hp: 1_000_000,
        defence: 0,
        offset: crate::fixed::Point::default(),
        radius: crate::fixed::Fx::px(20).0,
        statuses: Default::default(),
    }];
    let targets = [Who::Enemy(0), Who::Boss, Who::BossPart(0)];
    for target in targets {
        let mut s = base.clone();
        s.enemies[0].hp = 1_000_000;
        land_on(&w, &mut s, 0, true, target);
        assert_eq!(owed(&s, 0), 0, "{target:?}");
        assert_eq!(
            rune_slots(&s, 0),
            vec![slot_of(Rune::Explosion)],
            "{target:?}"
        );
    }
}

// ---- T8: per_rune ----

#[test]
fn a_forced_fire_adds_nothing_to_per_rune() {
    let cfg = Cfg {
        per_rune: 4,
        ..BASE
    };
    let end = |list: &[(Rune, u32)], owed: bool| {
        let mut r = rig(cfg, 1, 1);
        r.runes(list);
        let o = drive(&mut r, owed, 40, |_| vec![INNER]);
        let forced = o.runes.iter().any(|x| x.contains(&slot_of(Rune::Thunder)));
        assert_eq!(forced, owed, "the thunder fires when the fire is owed");
        o.gauge
    };
    // A normal fire and a forced one: per_step plus one rune.
    assert_eq!(
        end(&[(Rune::Explosion, 0), (Rune::Thunder, COOLING)], true),
        (14, 14)
    );
    // The owed fire alone: per_step only.
    assert_eq!(end(&[(Rune::Thunder, COOLING)], true), (10, 10));
}

// ---- T9: co-op ----

#[test]
fn only_the_owing_players_runes_fire() {
    let (w, mut s) = bare(3, 1);
    for p in 0..3 {
        held(&mut s, p, &[(Rune::Explosion, COOLING), (Rune::Thunder, 0)]);
    }
    s.players[slot(1)].combat.rune_fire_owed = 1;
    land_on(&w, &mut s, 1, true, Who::Enemy(0));
    let mut got = rune_slots(&s, 1);
    got.sort_unstable();
    // The thunder was ready: it fired normally, the explosion forced.
    assert_eq!(got, vec![slot_of(Rune::Explosion), slot_of(Rune::Thunder)]);
    for p in [0, 2] {
        assert!(rune_slots(&s, p).is_empty(), "player {p}");
        assert_eq!(owed(&s, p), 0);
        assert_eq!(cooldowns(&s, p)[0], COOLING, "player {p} untouched");
    }
}

/// A downed player's flag is cleared by the end-of-step clear (it has no step) and nothing fires.
#[test]
fn a_downed_players_flag_is_cleared_and_nothing_fires() {
    let (_, mut s, ..) = owing(1, &[(Rune::Explosion, COOLING)]);
    s.players[slot(0)].hp = 0;
    // A down stops the step (`stand_down`).
    let c = &mut s.players[slot(0)].combo;
    (c.running, c.charge, c.hold) = (false, None, None);
    super::player::rune_fire_tick(&mut s, slot(0));
    assert_eq!(owed(&s, 0), 0);
    assert!(rune_slots(&s, 0).is_empty());
}

// ---- T10: determinism ----

#[test]
fn the_same_owed_set_hashes_the_same_every_tick() {
    let run = || {
        let mut r = rig(BASE, 1, 2);
        r.runes(&[(Rune::Explosion, 0), (Rune::Thunder, COOLING)]);
        let mut hashes = Vec::new();
        for k in 0..40 {
            step_once(&mut r, k, &[INNER, INNER], k == 0);
            hashes.push(r.e.state_hash());
        }
        hashes
    };
    assert_eq!(run(), run());
}

// ---- the run-level driver ----

struct Obs {
    /// Player 0's `rune_fire_owed`, after each tick.
    owed: Vec<u8>,
    /// The slots of player 0's rune runs, after each tick.
    runes: Vec<Vec<u8>>,
    gauge: (u32, u32),
    /// The `RuneFireSpent` events of each tick, as `(player, fired)`.
    spends: Vec<Vec<(PlayerIdx, u32)>>,
}

impl Obs {
    /// The first tick a rune run exists.
    fn fired_at(&self) -> Option<usize> {
        self.runes.iter().position(|r| !r.is_empty())
    }
}

/// One tick: the foes laid out, the step pressed on tick 0, the flag set after it when `owe`.
fn step_once(r: &mut Rig, k: u32, layout: &[i32], owe: bool) {
    r.place(layout);
    let press = Input {
        main: k == 0,
        ..Input::default()
    };
    r.e.step(&[press, Input::default(), Input::default()]);
    if owe {
        st(&mut r.e).players[ME].combat.rune_fire_owed = 1;
    }
}

/// Presses a step and runs `ticks` ticks in all; `owed` sets the flag after the step started.
fn drive(r: &mut Rig, owed: bool, ticks: u32, layout: impl Fn(u32) -> Vec<i32>) -> Obs {
    let mut o = Obs {
        owed: vec![],
        runes: vec![],
        gauge: (0, 0),
        spends: vec![],
    };
    for k in 0..ticks {
        step_once(r, k, &layout(k), owed && k == 0);
        o.spends.push(
            r.e.events()
                .iter()
                .filter_map(|e| match e {
                    DomainEvent::RuneFireSpent { player, fired } => Some((*player, *fired)),
                    _ => None,
                })
                .collect(),
        );
        let s = st(&mut r.e);
        o.owed.push(s.players[ME].combat.rune_fire_owed);
        let me = s.players.id(ME);
        o.runes.push(
            s.runs
                .iter()
                .filter(|x| x.owner == me && x.slot >= FIRST_SLOT)
                .map(|x| x.slot)
                .collect(),
        );
    }
    o.gauge = r.gauge();
    o
}

// ---- the spend's event ----

fn spends_of(ev: &[DomainEvent]) -> Vec<(PlayerIdx, u32)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::RuneFireSpent { player, fired } => Some((*player, *fired)),
            _ => None,
        })
        .collect()
}

/// Two on-hit runes: one `RuneFireSpent { fired: 2 }` at the step's first landed combo hit, none
/// at the second.
#[test]
fn the_spend_of_an_owed_fire_says_how_many_runes_fired() {
    let (w, mut s, id, at) = owing(1, &[(Rune::Explosion, COOLING), (Rune::Thunder, COOLING)]);
    let mut ev = Vec::new();
    runes::fire_owed(&w, &mut s, slot(0), id, at, &mut ev);
    assert_eq!(spends_of(&ev), vec![(slot(0), 2)]);
    // Over a run: once, at the first landed hit, though two foes are hit.
    let mut r = rig(BASE, 1, 2);
    r.runes(&[(Rune::Explosion, COOLING), (Rune::Thunder, COOLING)]);
    let o = drive(&mut r, true, 40, |_| vec![INNER, INNER]);
    let all: Vec<_> = o.spends.iter().flatten().collect();
    assert_eq!(all, vec![&(ME, 2)]);
    let hit = o.spends.iter().position(|v| !v.is_empty()).unwrap();
    assert_eq!(Some(hit), o.fired_at(), "at the tick the runes start");
}

/// A busy slot lowers the count; no rune held says 0.
#[test]
fn a_busy_slot_lowers_the_count() {
    let (w, mut s, id, at) = owing(1, &[(Rune::Explosion, 7), (Rune::Thunder, 0)]);
    let explosion = w.rune_attacks[usize::from(Rune::Explosion.index())].expect("an attack");
    let facing = s.players[slot(0)].facing;
    let mut ev = Vec::new();
    assert!(super::attacks::start_rune(
        &w,
        &mut s,
        slot(0),
        slot_of(Rune::Explosion),
        at,
        facing,
        explosion,
        1,
        &mut ev
    ));
    ev.clear();
    runes::fire_owed(&w, &mut s, slot(0), id, at, &mut ev);
    assert_eq!(spends_of(&ev), vec![(slot(0), 1)]);
}

#[test]
fn a_spend_with_no_rune_held_says_zero() {
    let (w, mut s, id, at) = owing(1, &[]);
    let mut ev = Vec::new();
    runes::fire_owed(&w, &mut s, slot(0), id, at, &mut ev);
    assert_eq!(spends_of(&ev), vec![(slot(0), 0)]);
}

/// A flag that dies at its step's end spends nothing.
#[test]
fn a_flag_lost_at_the_steps_end_emits_nothing() {
    let mut r = rig(BASE, 1, 1);
    r.runes(&[(Rune::Explosion, COOLING)]);
    let o = drive(&mut r, true, 40, |_| vec![FAR]);
    assert_eq!(*o.owed.last().unwrap(), 0);
    assert!(o.spends.iter().all(Vec::is_empty));
}
