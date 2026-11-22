//! The counter bonus's four extra effects (`pull_round`, `fill_size_stacks`, `clear_bullets`,
//! `fire_runes`): the fold into the grant, and their payout at a taken counter's first landed
//! combo hit. Every number is a test value, not content.

use super::counter_tests::{
    BIG, ME, Rig, as_json, count, counter_kind, gauge_kind, pack, rig, slot, st,
};
use super::entity::Who;
use super::runes::FIRST_SLOT;
use super::state::HeldRune;
use super::world::{CounterGrant, counter_fold};
use crate::engine::Run;
use crate::event::DomainEvent;
use crate::expertise::{CounterBonus, CounterEffect};
use crate::fixed::Fx;
use crate::id::EntityId;
use crate::input::Input;
use crate::rewards::MAX_BURST_RADIUS_PX;
use crate::rune::Rune;
use crate::validate::limits::MAX_PULL_TICKS;
use serde_json::{Value, json};

fn bonus(effects: Vec<CounterEffect>) -> CounterBonus {
    CounterBonus {
        window_ticks: 30,
        effects,
    }
}

fn folded(levels: &[Vec<CounterEffect>]) -> CounterGrant {
    let mut g = CounterGrant::none();
    for l in levels {
        counter_fold(&mut g, &bonus(l.clone()));
    }
    g
}

/// F1: the four effects fold into their fields, a later level replaces the same effect and keeps
/// the others, a radius past the cap clamps, and a counter naming none keeps `pays()` as it was.
#[test]
fn the_four_effects_fold_into_the_grant() {
    let g = folded(&[vec![
        CounterEffect::PullRound {
            radius_px: 96,
            ticks: 12,
        },
        CounterEffect::FillSizeStacks {},
        CounterEffect::ClearBullets { radius_px: 64 },
        CounterEffect::FireRunes {},
    ]]);
    assert_eq!(g.pull_round, Fx::px(96).0);
    assert_eq!(g.pull_ticks, 12);
    assert!(g.fill_size_stacks);
    assert_eq!(g.clear_bullets, Fx::px(64).0);
    assert!(g.fire_runes);
    assert!(g.pays());

    let none = folded(&[vec![CounterEffect::DamagePct { pct: 50 }]]);
    assert_eq!(none.pull_round, 0);
    assert_eq!(none.pull_ticks, 0);
    assert!(!none.fill_size_stacks && !none.fire_runes);
    assert_eq!(none.clear_bullets, 0);
    assert_eq!(none.pays(), none.refund_evade || none.gauge_fill_pct > 0);
    assert!(!none.pays());
    let refund = folded(&[vec![CounterEffect::RefundEvade {}]]);
    assert!(refund.pays());
    let gauge = folded(&[vec![CounterEffect::GaugeFillPct { pct: 5 }]]);
    assert!(gauge.pays());

    // Each of the four alone pays.
    for e in [
        CounterEffect::PullRound {
            radius_px: 1,
            ticks: 1,
        },
        CounterEffect::FillSizeStacks {},
        CounterEffect::ClearBullets { radius_px: 1 },
        CounterEffect::FireRunes {},
    ] {
        assert!(folded(&[vec![e.clone()]]).pays(), "{e:?}");
    }

    let later = folded(&[
        vec![
            CounterEffect::PullRound {
                radius_px: 96,
                ticks: 12,
            },
            CounterEffect::FillSizeStacks {},
            CounterEffect::ClearBullets { radius_px: 64 },
            CounterEffect::FireRunes {},
        ],
        vec![CounterEffect::PullRound {
            radius_px: 48,
            ticks: 20,
        }],
    ]);
    assert_eq!((later.pull_round, later.pull_ticks), (Fx::px(48).0, 20));
    assert!(later.fill_size_stacks && later.fire_runes);
    assert_eq!(later.clear_bullets, Fx::px(64).0);

    let huge = folded(&[vec![
        CounterEffect::PullRound {
            radius_px: MAX_BURST_RADIUS_PX + 100,
            ticks: MAX_PULL_TICKS + 5,
        },
        CounterEffect::ClearBullets {
            radius_px: MAX_BURST_RADIUS_PX + 100,
        },
    ]]);
    assert_eq!(
        huge.pull_round,
        Fx::px(i32::try_from(MAX_BURST_RADIUS_PX).unwrap()).0
    );
    assert_eq!(
        huge.clear_bullets,
        Fx::px(i32::try_from(MAX_BURST_RADIUS_PX).unwrap()).0
    );
    assert_eq!(huge.pull_ticks, MAX_PULL_TICKS);
}

// ---- the rig: a taken counter, observed tick by tick ----

const COOLING: u32 = 5_000;

fn held(r: &mut Rig, me: u8, list: &[(Rune, u32)]) {
    let runes = &mut st(&mut r.e).players[slot(me)].runes;
    runes.clear();
    for &(rune, cooldown_left) in list {
        runes.push(HeldRune {
            rune,
            cooldown_left,
        });
    }
}

fn fire_runes() -> Value {
    counter_kind(json!([{ "type": "fire_runes" }]))
}

/// A counter that pays something without naming any of the four (a refund of nothing).
fn plain() -> Value {
    counter_kind(json!([{ "type": "refund_evade" }]))
}

/// What a played counter looked like: for each tick the damage the foes lost, the events, the
/// rune runs started in it as `(owner, slot)` and the state after.
struct Obs {
    lost: Vec<u32>,
    events: Vec<Vec<Value>>,
    starts: Vec<Vec<(EntityId, u8)>>,
}

impl Obs {
    /// The tick of the first landed hit.
    fn first(&self) -> Option<usize> {
        self.lost.iter().position(|&l| l > 0)
    }

    /// Every rune run started in the whole play, in order, as `(owner, slot)`.
    fn all_starts(&self) -> Vec<(EntityId, u8)> {
        self.starts.iter().flatten().copied().collect()
    }
}

fn rune_counts(r: &mut Rig) -> Vec<(EntityId, u8)> {
    let mut v: Vec<(EntityId, u8)> = st(&mut r.e)
        .runs
        .iter()
        .filter(|x| x.slot >= FIRST_SLOT)
        .map(|x| (x.owner, x.slot))
        .collect();
    v.sort();
    v
}

/// Starts since `before`: per `(owner, slot)` the rise of the count.
fn rises(before: &[(EntityId, u8)], after: &[(EntityId, u8)]) -> Vec<(EntityId, u8)> {
    let mut out = Vec::new();
    let mut keys: Vec<(EntityId, u8)> = after.to_vec();
    keys.dedup();
    for k in keys {
        let (a, b) = (
            after.iter().filter(|x| **x == k).count(),
            before.iter().filter(|x| **x == k).count(),
        );
        for _ in b..a {
            out.push(k);
        }
    }
    out
}

/// Player `me` takes a counter (window open, dash-strike held) and the run plays `ticks` ticks,
/// the press on the first; the others' inputs are idle.
fn take(r: &mut Rig, me: u8, ticks: u32) -> Obs {
    {
        let p = &mut st(&mut r.e).players[slot(me)];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    let mut o = Obs {
        lost: vec![],
        events: vec![],
        starts: vec![],
    };
    let mut before = rune_counts(r);
    for k in 0..ticks {
        let mut inputs = [Input::default(); 3];
        if k == 0 {
            inputs[usize::from(me)].main = true;
        }
        let (lost, ev) = r.step(inputs);
        let after = rune_counts(r);
        o.starts.push(rises(&before, &after));
        before = after;
        o.lost.push(lost);
        o.events.push(ev);
    }
    o
}

fn cooldowns(r: &mut Rig, me: u8) -> Vec<u32> {
    st(&mut r.e).players[slot(me)]
        .runes
        .iter()
        .map(|x| x.cooldown_left)
        .collect()
}

fn slot_of(rune: Rune) -> u8 {
    FIRST_SLOT + rune.index()
}

fn me_id(r: &mut Rig, me: u8) -> EntityId {
    st(&mut r.e).players.id(slot(me))
}

// ---- fire_runes: T1 to T6 ----

/// T1 (fires every rune): two on-hit runes held, one cooling; the counter's first landed combo
/// hit starts a run in each slot once; the cooling one's cooldown is as in a twin counter that
/// does not fire runes, and the other's was set by the hit's normal fire (which came first).
#[test]
fn a_taken_counter_fires_every_rune_once() {
    let run = |kinds: Vec<Value>| {
        let mut r = rig(1, kinds, 1);
        held(&mut r, 0, &[(Rune::Explosion, COOLING), (Rune::Thunder, 0)]);
        let o = take(&mut r, 0, 40);
        (o, cooldowns(&mut r, 0), me_id(&mut r, 0))
    };
    let (twin, twin_cool, me) = run(vec![plain()]);
    let (o, cool, _) = run(vec![fire_runes()]);
    let hit = o.first().expect("the counter lands");
    assert_eq!(Some(hit), twin.first(), "the same hit");
    assert_eq!(
        twin.all_starts(),
        vec![(me, slot_of(Rune::Thunder))],
        "without the effect only the normal fire starts a run"
    );
    let mut starts = o.starts[hit].clone();
    starts.sort();
    assert_eq!(
        starts,
        vec![(me, slot_of(Rune::Explosion)), (me, slot_of(Rune::Thunder))],
        "a run in each slot at the first hit"
    );
    assert_eq!(o.all_starts().len(), 2, "once each");
    assert_eq!(
        cool, twin_cool,
        "no cooldown set or reset by the forced fire"
    );
    assert!(cool[1] > 0, "the normal fire set the ready rune's cooldown");
    assert!(
        cool[0] >= COOLING - 40,
        "the cooling rune kept its cooldown"
    );
}

/// T2 (not twice): a rune ready at the hit fires normally and the counter's call finds its slot
/// busy: one run for it. With no rune held nothing happens and nothing panics.
#[test]
fn a_rune_that_fired_normally_does_not_fire_again() {
    let mut r = rig(1, vec![fire_runes()], 1);
    held(&mut r, 0, &[(Rune::Explosion, 0)]);
    let o = take(&mut r, 0, 40);
    let me = me_id(&mut r, 0);
    assert_eq!(o.all_starts(), vec![(me, slot_of(Rune::Explosion))]);
    let mut r = rig(1, vec![fire_runes()], 1);
    held(&mut r, 0, &[]);
    let o = take(&mut r, 0, 40);
    assert!(o.first().is_some());
    assert!(o.all_starts().is_empty());
}

/// T3 (once a counter): a second landed hit of the step fires nothing more; the next taken
/// counter pays again; a counter that whiffs pays nothing.
#[test]
fn the_fire_is_paid_once_a_counter() {
    let mut r = rig(1, vec![fire_runes()], 2);
    held(
        &mut r,
        0,
        &[(Rune::Explosion, COOLING), (Rune::Thunder, COOLING)],
    );
    let o = take(&mut r, 0, 60);
    assert_eq!(o.all_starts().len(), 2, "two foes, many ticks, one payout");
    assert_eq!(r.payout(0), 0);
    // The next taken counter pays again (the earlier runs have ended).
    r.idle(60);
    assert!(
        rune_counts(&mut r).is_empty(),
        "the first fire's runs ended"
    );
    let o = take(&mut r, 0, 60);
    assert_eq!(o.all_starts().len(), 2);
    // A whiff pays nothing.
    let mut w = rig(1, vec![fire_runes()], 0);
    held(&mut w, 0, &[(Rune::Explosion, COOLING)]);
    let o = take(&mut w, 0, 60);
    assert!(o.first().is_none());
    assert!(o.all_starts().is_empty());
}

/// T4 (no draw, no per-rune): the forced fire takes no draw and adds nothing to the weapon
/// gauge's `per_rune`: a twin counter without the effect leaves the same attack stream and the
/// same gauge.
#[test]
fn the_forced_fire_draws_nothing_and_fills_no_gauge() {
    let proc = json!({ "type": "proc_factor", "step": ["main"], "proc_pct": 1 });
    let run = |counter: Value| {
        let mut r = rig(
            1,
            vec![gauge_kind(json!({ "per_rune": 4 })), proc.clone(), counter],
            1,
        );
        held(
            &mut r,
            0,
            &[(Rune::Explosion, COOLING), (Rune::Thunder, COOLING)],
        );
        let o = take(&mut r, 0, 40);
        let s = st(&mut r.e);
        let c = &s.players[ME].combat;
        (
            o.all_starts().len(),
            s.rng.attack.clone(),
            (c.weapon_gauge, c.gauge_step_fill),
        )
    };
    let (n_twin, rng_twin, gauge_twin) = run(plain());
    let (n, rng, gauge) = run(fire_runes());
    assert_eq!((n_twin, n), (0, 2), "the effect is what fires them");
    assert_eq!(rng, rng_twin, "no draw");
    assert_eq!(gauge, gauge_twin, "forced fires never count for per_rune");
}

/// T5 (the one path with a surge): a step that also owes the surge's fire (`rune_fire_owed`)
/// and takes the counter starts as many runs as the counter alone: the second forced fire finds
/// every slot busy. (A spirit's surge cannot name the dash branch, so the flag is set as
/// `surge_owed` sets it.)
#[test]
fn a_surge_and_a_counter_on_one_step_fire_each_rune_once() {
    let runs = |owed: bool| {
        let mut r = rig(1, vec![fire_runes()], 1);
        held(
            &mut r,
            0,
            &[(Rune::Explosion, COOLING), (Rune::Thunder, COOLING)],
        );
        {
            let Run::V2 { state, .. } = r.e.run_mut() else {
                panic!("the live rules");
            };
            state.players[ME].combat.rune_fire_owed = u8::from(owed);
        }
        let o = take(&mut r, 0, 40);
        o.all_starts().len()
    };
    assert_eq!(runs(false), 2);
    assert_eq!(runs(true), 2);
}

/// T6 (co-op): player 1 counters; only player 1's runes fire.
#[test]
fn only_the_countering_players_runes_fire() {
    let mut r = rig(3, vec![fire_runes()], 1);
    for i in 0..3 {
        held(&mut r, i, &[(Rune::Explosion, COOLING)]);
    }
    let o = take(&mut r, 1, 40);
    let (first, second) = (me_id(&mut r, 1), [me_id(&mut r, 0), me_id(&mut r, 2)]);
    assert_eq!(o.all_starts(), vec![(first, slot_of(Rune::Explosion))]);
    assert!(o.all_starts().iter().all(|(who, _)| !second.contains(who)));
}
