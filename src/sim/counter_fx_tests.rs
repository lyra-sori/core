//! The counter bonus's four extra effects (`pull_round`, `fill_size_stacks`, `clear_bullets`,
//! `fire_runes`): the fold into the grant, and their payout at a taken counter's first landed
//! combo hit. Every number is a test value, not content.

use super::counter_tests::{
    ME, Rig, as_json, count, counter_kind, gauge_kind, named, pack_patched, rig, slot, st, stand,
};
use super::entity::Who;
use super::runes::FIRST_SLOT;
use super::state::{
    Dir, EliteState, HeldRune, OrbState, PartState, ShrineState, Stagger, ZoneState,
};
use super::world::{CounterGrant, counter_fold};
use crate::attack::ZoneShape;
use crate::engine::{Engine, Run};
use crate::expertise::{CounterBonus, CounterEffect};
use crate::fixed::{Fx, Point};
use crate::id::EntityId;
use crate::input::Input;
use crate::rewards::MAX_BURST_RADIUS_PX;
use crate::run_setup::RunSetup;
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
    take_with(r, me, ticks, Input::default(), |_| ()).0
}

/// `take` pressing `press` (its `main` or `smash` set) on the first tick, with `probe` read from
/// the run after every tick.
fn take_with<T>(
    r: &mut Rig,
    me: u8,
    ticks: u32,
    press: Input,
    mut probe: impl FnMut(&mut Rig) -> T,
) -> (Obs, Vec<T>) {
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
    let mut probes = Vec::new();
    for k in 0..ticks {
        let mut inputs = [Input::default(); 3];
        if k == 0 {
            inputs[usize::from(me)] = Input {
                main: press.main || !press.smash,
                smash: press.smash,
                ..Input::default()
            };
        }
        let (lost, ev) = r.step(inputs);
        let after = rune_counts(r);
        o.starts.push(rises(&before, &after));
        before = after;
        o.lost.push(lost);
        o.events.push(ev);
        probes.push(probe(r));
    }
    (o, probes)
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

// ---- fill_size_stacks: T7 to T11 ----

/// The Hammer's base tree with `size_stacks { pct_per_stack 20, max_stacks 3, ticks 300 }`.
fn with_stacks(v: &mut Value) {
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_hammer")
        .expect("the Hammer");
    w["trees"][0]["weapon"]["size_stacks"] =
        json!({ "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 });
}

/// A run of `players` on the Hammer whose base tree holds size stacks, style 0 naming `kinds`.
fn sized(players: u8, kinds: Vec<Value>, foes: u32, stacks: bool) -> Rig {
    let pack = pack_patched(kinds, |v| {
        if stacks {
            with_stacks(v);
        }
    });
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_hammer".into(),
        seed: 20_261_114,
        ..RunSetup::default()
    };
    let e = Engine::start_party_with(&setup, pack.content(), players).expect("a run");
    stand(e, players, 0, foes)
}

/// As `sized` with no base `size_stacks` but a style that names `fill_size_stacks`, which the
/// pack check refuses: the weapons come from a pack without the field, the expertise from one
/// with it.
fn sized_unchecked(foes: u32) -> Rig {
    let named = pack_patched(vec![fill_stacks()], with_stacks);
    let bare = pack_patched(vec![plain()], |_| {});
    let content = bare
        .content()
        .clone()
        .with_expertise(named.content().expertise().clone());
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_hammer".into(),
        seed: 20_261_114,
        ..RunSetup::default()
    };
    let e = Engine::start_party_with(&setup, &content, 1).expect("a run");
    stand(e, 1, 0, foes)
}

fn fill_stacks() -> Value {
    counter_kind(json!([{ "type": "fill_size_stacks" }]))
}

fn held_stacks(r: &mut Rig, me: u8, stacks: u8, ticks: u16) {
    let c = &mut st(&mut r.e).players[slot(me)].combat;
    c.size_stacks = stacks;
    c.size_ticks = ticks;
}

fn stacks_of(r: &mut Rig, me: u8) -> (u8, u16) {
    let c = &st(&mut r.e).players[slot(me)].combat;
    (c.size_stacks, c.size_ticks)
}

/// The stacks read at the end of the tick of the first landed hit.
fn at_first_hit(r: &mut Rig, then: (u8, u16)) -> ((u8, u16), Obs) {
    held_stacks(r, 0, then.0, then.1);
    let (o, probes) = take_with(r, 0, 40, Input::default(), |r| stacks_of(r, 0));
    let hit = o.first().expect("the counter lands");
    (probes[hit], o)
}

/// T7 (fills): the first landed hit sets the stacks to the cap and the timer to its length,
/// restarting a running timer, at the cap too; the next combo step is `3 * 20` percent wider.
#[test]
fn a_taken_counter_fills_the_size_stacks() {
    for then in [(0, 0), (1, 10), (3, 10)] {
        let mut r = sized(1, vec![fill_stacks()], 1, true);
        let (now, o) = at_first_hit(&mut r, then);
        assert_eq!(now, (3, 300), "from {then:?}");
        let hit = o.first().unwrap();
        // Before the hit nothing was filled.
        assert!(
            o.lost[..hit].iter().all(|&l| l == 0),
            "the hit is the first damage"
        );
        // The next combo step starts `3 * 20` percent wider.
        r.idle(60);
        r.step([
            Input {
                main: true,
                ..Input::default()
            },
            Input::default(),
            Input::default(),
        ]);
        let s = st(&mut r.e);
        let me = s.players.id(ME);
        let width = s.runs.iter().find(|x| x.slot == 0 && x.owner == me);
        assert_eq!(width.map(|x| x.width_pct), Some(3 * 20), "from {then:?}");
    }
}

/// T8 (A's fold): a spirit level naming `size_stack_cap 1` and `size_stack_ticks_pct 50` makes
/// the fill `(4, 450)`; a level that names none `(3, 300)`.
#[test]
fn the_fill_reads_the_effective_cap_and_length() {
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [[
        { "type": "size_stack_cap", "stacks": 1 },
        { "type": "size_stack_ticks_pct", "pct": 50 }
    ], []] });
    for (level, want) in [(1u8, (4, 450)), (2u8, (3, 300))] {
        let mut r = sized(
            1,
            vec![gauge_kind(json!({})), spirit.clone(), fill_stacks()],
            1,
            true,
        );
        st(&mut r.e).players[ME].combat.spirit_level = level;
        let (now, _) = at_first_hit(&mut r, (0, 0));
        assert_eq!(now, want, "level {level}");
    }
}

/// T9 (a smash counter): a counter step that is also a smash step ends at the cap, never above
/// it; a non-smash counter step adds no stack beyond the fill.
#[test]
fn a_smash_counter_never_goes_past_the_cap() {
    // A non-smash counter step: the fill alone.
    let mut r = sized(1, vec![fill_stacks()], 1, true);
    let (o, _) = take_with(&mut r, 0, 60, Input::default(), |_| ());
    assert!(o.first().is_some());
    assert_eq!(stacks_of(&mut r, 0).0, 3);
    // The same counter step marked as a smash step: the fill, then `size_from_hits`' stack held
    // to the cap. The path bit is set as a B press sets it.
    let mut r = sized(1, vec![fill_stacks()], 1, true);
    {
        let p = &mut st(&mut r.e).players[ME];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    let mut peak = 0;
    for k in 0..60 {
        let mut input = Input::default();
        if k == 0 {
            input.main = true;
        }
        r.step([input, Input::default(), Input::default()]);
        let c = &mut st(&mut r.e).players[ME].combo;
        if c.depth > 0 {
            c.path |= 1 << (c.depth - 1);
        }
        peak = peak.max(stacks_of(&mut r, 0).0);
    }
    assert_eq!(peak, 3, "the fill, then the smash's stack held to the cap");
}

/// T10 (none to fill): a weapon with no `size_stacks` sets nothing and does not panic; a downed
/// player's counter and a whiffed counter fill nothing.
#[test]
fn nothing_is_filled_where_there_is_nothing_to_fill() {
    let mut r = sized_unchecked(1);
    held_stacks(&mut r, 0, 0, 0);
    let o = take(&mut r, 0, 40);
    assert!(o.first().is_some());
    assert_eq!(stacks_of(&mut r, 0), (0, 0));
    // A downed player's payout (a player who went down between the take and the hit) fills
    // nothing.
    let mut r = sized(2, vec![fill_stacks()], 1, true);
    held_stacks(&mut r, 0, 0, 0);
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        state.players[ME].hp = 0;
        let g = world.counter_of(state, ME).expect("a counter").clone();
        super::player::counter_pay(world, state, ME, &g, (Who::Enemy(0), 1), &mut Vec::new());
    }
    assert_eq!(stacks_of(&mut r, 0), (0, 0));
    // A whiff fills nothing.
    let mut r = sized(1, vec![fill_stacks()], 0, true);
    let o = take(&mut r, 0, 40);
    assert!(o.first().is_none());
    assert_eq!(stacks_of(&mut r, 0), (0, 0));
}

/// T11 (once a counter): the second hit of the step does not refill after the stacks were spent
/// or decayed; the next taken counter fills again.
#[test]
fn the_fill_is_paid_once_a_counter_too() {
    let mut r = sized(1, vec![fill_stacks()], 2, true);
    {
        let p = &mut st(&mut r.e).players[ME];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    // The step's first landing fills; the stacks are then spent and the same step lands again
    // (two foes, many ticks): no second fill.
    let mut seen = false;
    for k in 0..40 {
        let input = Input {
            main: k == 0,
            ..Input::default()
        };
        let (lost, _) = r.step([input, Input::default(), Input::default()]);
        if lost > 0 && !seen {
            seen = true;
            assert_eq!(stacks_of(&mut r, 0), (3, 300));
            held_stacks(&mut r, 0, 0, 0);
        } else if seen {
            assert_eq!(stacks_of(&mut r, 0), (0, 0), "no second fill");
        }
    }
    assert!(seen);
    r.idle(60);
    let (now, _) = at_first_hit(&mut r, (0, 0));
    assert_eq!(now, (3, 300), "the next taken counter fills again");
}

// ---- clear_bullets: T13 to T17 ----

fn clear_bullets(px: u32) -> Value {
    counter_kind(json!([{ "type": "clear_bullets", "radius_px": px }]))
}

fn orb(at: Point, breakable: bool) -> OrbState {
    OrbState {
        at,
        vx: Fx(0),
        vy: Fx(0),
        dir: Dir::DOWN,
        style: 0,
        owner: EntityId(5000),
        damage: 0,
        damage_type: None,
        breaks_charge: false,
        smash: None,
        combo: false,
        hook: None,
        breakable,
        life: 6_000,
        stop: Some(0),
        link: None,
        program: super::ProgramIndex(0),
    }
}

/// A point `px` pixels behind player `me` (the player faces down, the swings go forward), `plus`
/// raw units further.
fn behind(r: &mut Rig, me: u8, px: i32, plus: i32) -> Point {
    let at = st(&mut r.e).players[slot(me)].at;
    Point {
        x: at.x,
        y: Fx(at.y.0 - Fx::px(px).0 - plus),
    }
}

/// Every player faces down and no orb of the run is left.
fn face_down(r: &mut Rig) {
    let s = st(&mut r.e);
    s.orbs.clear();
    for i in s.players.indices() {
        s.players[i].facing = Dir::DOWN;
    }
}

/// The orbs left as `(x, y, breakable)`.
fn orbs_left(r: &mut Rig) -> Vec<(i32, i32, bool)> {
    st(&mut r.e)
        .orbs
        .iter()
        .map(|o| (o.at.x.0, o.at.y.0, o.breakable))
        .collect()
}

/// T13 (clears orbs in the radius): `clear_bullets 96` removes breakable orbs at 50 px and at
/// exactly 96 px (edge included), leaves one at 97 px and an unbreakable one at 50 px, with one
/// `OrbBroken` for each removed orb carrying its `at` and `owner` and the taker, and no damage:
/// the foes lose what a twin counter's hit costs them.
#[test]
fn clear_bullets_removes_the_breakable_orbs_in_the_radius() {
    let run = |kinds: Vec<Value>| {
        let mut r = rig(1, kinds, 1);
        face_down(&mut r);
        let orbs = [
            (behind(&mut r, 0, 50, 0), true),
            (behind(&mut r, 0, 96, 0), true),
            (behind(&mut r, 0, 97, 0), true),
            (behind(&mut r, 0, 50, 256), false),
        ];
        st(&mut r.e)
            .orbs
            .extend(orbs.iter().map(|&(at, b)| orb(at, b)));
        let o = take(&mut r, 0, 40);
        (o, orbs, orbs_left(&mut r))
    };
    let (twin, _, twin_left) = run(vec![plain()]);
    let (o, orbs, left) = run(vec![clear_bullets(96)]);
    assert_eq!(
        twin_left.len(),
        4,
        "a twin counter clears nothing: {twin_left:?}"
    );
    assert_eq!(
        left,
        vec![
            (orbs[2].0.x.0, orbs[2].0.y.0, true),
            (orbs[3].0.x.0, orbs[3].0.y.0, false)
        ]
    );
    let broken: Vec<Value> = o
        .events
        .iter()
        .flat_map(|e| named(e, "OrbBroken"))
        .collect();
    assert_eq!(broken.len(), 2);
    for (d, orb) in broken.iter().zip(&orbs[..2]) {
        assert_eq!(d["owner"], serde_json::to_value(EntityId(5000)).unwrap());
        assert_eq!(d["at"], serde_json::to_value(orb.0).unwrap());
        assert_eq!(d["player"], json!(ME));
    }
    assert_eq!(o.lost, twin.lost, "no damage of its own");
}

/// T14 (zones stay): an enemy zone inside the radius is not touched.
#[test]
fn clear_bullets_leaves_the_zones() {
    let mut r = rig(1, vec![clear_bullets(96)], 1);
    face_down(&mut r);
    let at = behind(&mut r, 0, 20, 0);
    st(&mut r.e).zones.push(ZoneState {
        at,
        dir: Dir::UP,
        shape: ZoneShape::Circle { radius: Fx::px(10) },
        wind_left: 0,
        active_left: 1_000,
        wind_ticks: 0,
        active_ticks: 1_000,
        warn_only: true,
        friendly: false,
        owner: EntityId(5000),
        damage: 0,
        damage_type: None,
        breaks_charge: false,
        hits: Vec::new(),
        program: super::ProgramIndex(0),
    });
    let o = take(&mut r, 0, 40);
    assert!(o.first().is_some());
    let zones = &st(&mut r.e).zones;
    assert_eq!(zones.len(), 1);
    assert_eq!((zones[0].at, zones[0].owner), (at, EntityId(5000)));
}

/// T15 (once, at the first hit): the clear runs at the first landed combo hit and not at the
/// take; an orb that enters the radius after it is not cleared by the same step; a whiffed
/// counter clears nothing; a second taken counter clears again.
#[test]
fn clear_bullets_runs_once_at_the_first_hit() {
    let mut r = rig(1, vec![clear_bullets(96)], 2);
    face_down(&mut r);
    let near = behind(&mut r, 0, 50, 0);
    st(&mut r.e).orbs.push(orb(near, true));
    {
        let p = &mut st(&mut r.e).players[ME];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    let mut late = false;
    let mut cleared_at = None;
    for k in 0..60 {
        let input = Input {
            main: k == 0,
            ..Input::default()
        };
        let (lost, ev) = r.step([input, Input::default(), Input::default()]);
        let broken = count(&ev, "OrbBroken");
        if broken > 0 {
            assert!(cleared_at.is_none(), "cleared once");
            cleared_at = Some(k);
            assert!(lost > 0, "at the tick of the first hit, not at the take");
            assert!(k > 0, "not at the take");
            // An orb that enters the radius after the first hit stays for the rest of the step.
            st(&mut r.e).orbs.push(orb(near, true));
            late = true;
        }
    }
    assert!(late && cleared_at.is_some());
    assert_eq!(orbs_left(&mut r).len(), 1, "the late orb was not cleared");
    // A second taken counter clears again.
    r.idle(60);
    let o = take(&mut r, 0, 60);
    assert_eq!(
        o.events
            .iter()
            .map(|e| count(e, "OrbBroken"))
            .sum::<usize>(),
        1
    );
    assert!(orbs_left(&mut r).is_empty());
    // A whiff clears nothing.
    let mut w = rig(1, vec![clear_bullets(96)], 0);
    face_down(&mut w);
    let near = behind(&mut w, 0, 50, 0);
    st(&mut w.e).orbs.push(orb(near, true));
    let o = take(&mut w, 0, 60);
    assert!(o.first().is_none());
    assert_eq!(orbs_left(&mut w).len(), 1);
}

/// T16 (the party): player 1's counter clears the orbs within the radius of player 1's centre,
/// whoever fired them or stands near; orbs near player 0, beyond the radius, stay.
#[test]
fn a_counter_clears_around_its_own_player() {
    let mut r = rig(3, vec![clear_bullets(96)], 1);
    face_down(&mut r);
    // Player 0 stands 400 px away from player 1; the foe is stacked in front of player 1.
    {
        let s = st(&mut r.e);
        let one = s.players[slot(1)].at;
        s.players[ME].at = Point {
            x: Fx(one.x.0 + Fx::px(400).0),
            y: one.y,
        };
    }
    let near_one = behind(&mut r, 1, 50, 0);
    let near_zero = behind(&mut r, 0, 50, 0);
    st(&mut r.e).orbs.push(orb(near_one, true));
    st(&mut r.e).orbs.push(orb(near_zero, true));
    {
        let p = &mut st(&mut r.e).players[slot(1)];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    let mut broken = Vec::new();
    for k in 0..40 {
        // The foe stays in front of player 1 (the rig stacks it at player 0).
        let s = st(&mut r.e);
        let one = s.players[slot(1)].at;
        for e in &mut s.enemies {
            e.at = Point {
                x: one.x,
                y: Fx(one.y.0 + Fx::px(24).0),
            };
            e.hp = 1_000_000_000;
        }
        let mut inputs = [Input::default(); 3];
        inputs[1].main = k == 0;
        r.e.step(&inputs);
        broken.extend(named(&as_json(r.e.events()), "OrbBroken"));
    }
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0]["player"], json!(slot(1)));
    assert_eq!(broken[0]["at"], serde_json::to_value(near_one).unwrap());
    assert_eq!(orbs_left(&mut r).len(), 1);
    assert_eq!(st(&mut r.e).orbs[0].at, near_zero);
}

/// T17 (the same helper): the counter's clear and `break_orbs_within` called with the same
/// radius remove the same orbs and report the same events (the full-gauge attack's clear is the
/// same call with the rules' `orb_clear_radius`; its own tests are unedited).
#[test]
fn the_counter_and_the_helper_clear_the_same_orbs() {
    let place = |r: &mut Rig| {
        face_down(r);
        let mut orbs: Vec<OrbState> = Vec::new();
        for d in [30, 60, 95, 96, 97, 150] {
            let at = behind(r, 0, d, 0);
            orbs.push(orb(at, true));
        }
        let at = behind(r, 0, 40, 256);
        orbs.push(orb(at, false));
        st(&mut r.e).orbs.extend(orbs);
    };
    let mut c = rig(1, vec![clear_bullets(96)], 1);
    place(&mut c);
    let o = take(&mut c, 0, 40);
    let by_counter: Vec<(i32, i32, bool)> = orbs_left(&mut c);
    let events: Vec<Value> = o
        .events
        .iter()
        .flat_map(|e| named(e, "OrbBroken"))
        .collect();
    let mut h = rig(1, vec![plain()], 1);
    place(&mut h);
    let mut ev = Vec::new();
    {
        let s = st(&mut h.e);
        super::hit_boxes::break_orbs_within(s, ME, i64::from(Fx::px(96).0), &mut ev);
    }
    assert_eq!(orbs_left(&mut h), by_counter);
    assert_eq!(named(&as_json(&ev), "OrbBroken"), events);
}

// ---- pull_round: T18 to T24 ----

fn pull_kind(radius: u32, ticks: u32, more: Vec<Value>) -> Value {
    let mut effects = more;
    effects.push(json!({ "type": "pull_round", "radius_px": radius, "ticks": ticks }));
    counter_kind(json!(effects))
}

/// Enemy `i` placed `dx` px along x from player 0 (the swings go down, so none is hit).
fn put(r: &mut Rig, i: usize, dx: i32) {
    put_at(r, i, dx, 0);
}

/// Enemy `i` placed `dx` px along x and `dy` px along y from player 0.
fn put_at(r: &mut Rig, i: usize, dx: i32, dy: i32) {
    put_raw(r, i, Fx::px(dx).0, Fx::px(dy).0);
}

/// Enemy `i` placed `dx` and `dy` raw units from player 0.
fn put_raw(r: &mut Rig, i: usize, dx: i32, dy: i32) {
    let s = st(&mut r.e);
    let me = s.players[ME].at;
    s.enemies[i].at = Point {
        x: Fx(me.x.0 + dx),
        y: Fx(me.y.0 + dy),
    };
    s.enemies[i].order = None;
    s.enemies[i].hp = 1_000_000_000;
}

/// The distance between enemy `i` and player 0 in raw units.
fn gap_of(r: &mut Rig, i: usize) -> i64 {
    let s = st(&mut r.e);
    let (me, e) = (s.players[ME].at, s.enemies[i].at);
    let (dx, dy) = (
        i64::from(e.x.0) - i64::from(me.x.0),
        i64::from(e.y.0) - i64::from(me.y.0),
    );
    i64::try_from((dx * dx + dy * dy).unsigned_abs().isqrt()).unwrap()
}

/// Player 0's agent radius and the contact distance of an enemy of the rig's def.
fn contact(r: &mut Rig) -> i64 {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let radius = world.defs.agent(state.enemies[0].def).radius.0;
    i64::from(world.tuning.player_radius) + i64::from(radius)
}

/// Every enemy of the rig has a circle of `px` pixels.
fn agent_radius(r: &mut Rig, px: i32) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let def = state.enemies[0].def;
    std::sync::Arc::make_mut(world).defs.agent_mut(def).radius = Fx::px(px);
}

/// Player 0's counter pays now, as at a first landed hit on enemy 0 of `hit` damage: the mark
/// is set (so the counter's stagger factor applies) and `counter_pay` runs.
fn pay(r: &mut Rig, hit: u32) -> Vec<Value> {
    let mut events = Vec::new();
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    state.players[ME].combat.counter_bonus_step = 1;
    let g = world.counter_of(state, ME).expect("a counter").clone();
    super::player::counter_pay(world, state, ME, &g, (Who::Enemy(0), hit), &mut events);
    as_json(&events)
}

fn ordered(r: &mut Rig) -> Vec<bool> {
    st(&mut r.e)
        .enemies
        .iter()
        .map(|e| e.order.is_some())
        .collect()
}

fn idle_ticks(r: &mut Rig, n: u32) {
    for _ in 0..n {
        r.e.step(&[Input::default(); 3]);
    }
}

/// T18 (pulls the round): regular enemies at 40 px, 90 px and 100 px (a circle of 10 px reaches
/// the 96 px round) get a move order; after the effect's `ticks` each stands where its circle
/// touches the player's; one at 150 px is not moved; a shorter `ticks` arrives sooner.
#[test]
fn pull_round_draws_the_round_in() {
    for ticks in [12u32, 3] {
        let mut r = rig(1, vec![pull_kind(96, ticks, vec![])], 4);
        agent_radius(&mut r, 10);
        face_down(&mut r);
        // 40 px, 90 px and 100 px out, 120 degrees apart so that the ring of contact points
        // (which the enemies' push-apart reads as at least 8 px wide each) pushes none; a circle
        // of 10 px at 100 px touches the 96 px round. The fourth is 150 px out.
        put_raw(&mut r, 0, Fx::px(40).0, 0);
        put_raw(&mut r, 1, -Fx::px(45).0, 19_953);
        put_raw(&mut r, 2, -12_800, -22_170);
        put_at(&mut r, 3, 0, 150);
        let before = st(&mut r.e).enemies[3].at;
        pay(&mut r, 10);
        assert_eq!(
            ordered(&mut r),
            vec![true, true, true, false],
            "ticks {ticks}"
        );
        assert_eq!(st(&mut r.e).enemies[3].at, before);
        let contact = contact(&mut r);
        if ticks == 12 {
            idle_ticks(&mut r, 3);
            assert!(gap_of(&mut r, 2) > contact, "not there yet");
            idle_ticks(&mut r, 9);
        } else {
            idle_ticks(&mut r, ticks);
        }
        for i in 0..3 {
            let off = (gap_of(&mut r, i) - contact).abs();
            assert!(
                off <= 3,
                "enemy {i}, ticks {ticks}: {off} raw units from contact"
            );
        }
    }
}

/// T19 (not the unhurtable): a shrine, a mimic in disguise and a dead enemy in the round are not
/// moved; a downed player's counter pulls nothing.
#[test]
fn pull_round_leaves_the_unhurtable() {
    let mut r = rig(1, vec![pull_kind(96, 12, vec![])], 4);
    face_down(&mut r);
    for i in 0..4 {
        put(&mut r, i, 60);
    }
    {
        let s = st(&mut r.e);
        s.enemies[0].shrine = Some(Box::new(ShrineState {
            fight: None,
            guardians: vec![],
        }));
        let at = s.enemies[1].at;
        s.enemies[1].elite = Some(EliteState {
            home: at,
            called: false,
            boss_call: Default::default(),
            disguised: true,
            stagger: Stagger::default(),
        });
        s.enemies[2].hp = 0;
    }
    pay(&mut r, 10);
    assert_eq!(
        ordered(&mut r),
        vec![false, false, false, true],
        "the regular one only"
    );
    // A downed player's payout pulls nothing.
    let mut d = rig(1, vec![pull_kind(96, 12, vec![])], 1);
    face_down(&mut d);
    put(&mut d, 0, 60);
    st(&mut d.e).players[ME].hp = 0;
    pay(&mut d, 10);
    assert_eq!(ordered(&mut d), vec![false]);
}

/// An elite's gauge.
fn gauge(r: &mut Rig, i: usize) -> u32 {
    st(&mut r.e).enemies[i]
        .elite
        .as_ref()
        .expect("an elite")
        .stagger
        .gauge
}

fn make_elite(r: &mut Rig, i: usize) {
    let s = st(&mut r.e);
    let at = s.enemies[i].at;
    s.enemies[i].elite = Some(EliteState {
        home: at,
        called: false,
        boss_call: Default::default(),
        disguised: false,
        stagger: Stagger::default(),
    });
}

/// Rules with a stagger gauge of 1000 for the rig's enemy def.
fn with_stagger(r: &mut Rig) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let def = state.enemies[0].def;
    let w = std::sync::Arc::make_mut(world);
    w.defs.agent_mut(def).stagger_max = Some(1_000);
    w.has_stagger = true;
}

fn stagger_300() -> Vec<Value> {
    vec![json!({ "type": "stagger_pct", "pct": 300 })]
}

/// T20 (elites resist): an elite in the round keeps its place and its gauge gains the pull's
/// value (30) scaled by the counter's `stagger_pct` 300: 90; two elites each gain 90; one
/// outside the radius, a staggered one and a dead one gain nothing.
#[test]
fn an_elite_in_the_round_resists_and_fills() {
    let mut r = rig(1, vec![pull_kind(96, 12, stagger_300())], 6);
    with_stagger(&mut r);
    face_down(&mut r);
    for (i, dx) in [60, 80, 150, 70, 50, 40].into_iter().enumerate() {
        put(&mut r, i, dx);
    }
    // 0 is the hit enemy, regular. 1 and 4: elites in the round. 2: outside. 3: staggered. 5: dead.
    for i in [1, 2, 3, 4, 5] {
        make_elite(&mut r, i);
    }
    st(&mut r.e).enemies[3]
        .elite
        .as_mut()
        .unwrap()
        .stagger
        .staggered = 100;
    st(&mut r.e).enemies[5].hp = 0;
    let places: Vec<Point> = st(&mut r.e).enemies.iter().map(|e| e.at).collect();
    pay(&mut r, 10);
    assert_eq!(
        (gauge(&mut r, 1), gauge(&mut r, 4)),
        (90, 90),
        "each elite in the round gains the pull's 30 scaled by 300"
    );
    assert_eq!(gauge(&mut r, 2), 0, "outside the radius");
    assert_eq!(gauge(&mut r, 3), 0, "staggered");
    assert_eq!(gauge(&mut r, 5), 0, "dead");
    let s = st(&mut r.e);
    for i in [1, 2, 3, 4, 5] {
        assert!(s.enemies[i].order.is_none(), "elite {i} is not pulled");
        assert_eq!(s.enemies[i].at, places[i]);
    }
    assert!(s.enemies[0].order.is_some(), "the regular enemy is");
}

/// The boss stood up at `body` px along x from player 0 with parts at the offsets (px), as
/// `size_tests` stands one up: the run is played until one spawns.
fn boss_rig(body: i32, parts: &[i32]) -> Rig {
    let mut r = rig(1, vec![pull_kind(96, 12, stagger_300())], 0);
    for _ in 0..40_000 {
        if st(&mut r.e).boss.is_some() {
            break;
        }
        r.idle(1);
    }
    face_down(&mut r);
    let s = st(&mut r.e);
    let me = s.players[ME].at;
    let id0 = s.next_id;
    s.next_id += 4;
    let b = s.boss.as_mut().expect("a boss");
    b.invulnerable = 0;
    b.hp = b.hp.max(1);
    b.at = Point {
        x: Fx(me.x.0 + Fx::px(body).0),
        y: me.y,
    };
    let kind = b.kind;
    b.parts = parts
        .iter()
        .enumerate()
        .map(|(i, &off)| PartState {
            id: EntityId(id0 + u32::try_from(i).unwrap()),
            name: crate::id::ContentId::from("horn"),
            kind,
            hp: 1_000_000_000,
            max_hp: 1_000_000_000,
            defence: 0,
            offset: Point {
                x: Fx::px(off),
                y: Fx(0),
            },
            radius: Fx::px(20).0,
            statuses: Default::default(),
        })
        .collect();
    r
}

fn boss_gauge(r: &mut Rig) -> u32 {
    st(&mut r.e).boss.as_ref().expect("a boss").stagger.gauge
}

/// T21 (the boss): with its body at 80 px, with only a part inside the round and with the body
/// and two parts inside, its gauge gains 90 once; the boss is never moved; an invulnerable boss
/// gains nothing; with no stagger rules the pull still moves the regular enemies and fills
/// nothing.
#[test]
fn the_boss_takes_the_pull_fill_once() {
    // The body, then only a part (the body 600 px away, a part 520 px back toward the player),
    // then the body and two parts.
    for (body, parts) in [(80, vec![]), (600, vec![-520]), (80, vec![0, 10])] {
        let mut r = boss_rig(body, &parts);
        let before = st(&mut r.e).boss.as_ref().unwrap().at;
        pay(&mut r, 10);
        assert_eq!(boss_gauge(&mut r), 90, "body {body}, parts {parts:?}");
        assert_eq!(
            st(&mut r.e).boss.as_ref().unwrap().at,
            before,
            "never moved"
        );
    }
    // Nowhere near the round: nothing.
    let mut r = boss_rig(600, &[]);
    pay(&mut r, 10);
    assert_eq!(boss_gauge(&mut r), 0);
    // Invulnerable: stun::fill's own rule.
    let mut r = boss_rig(80, &[]);
    st(&mut r.e).boss.as_mut().unwrap().invulnerable = 10;
    pay(&mut r, 10);
    assert_eq!(boss_gauge(&mut r), 0);
    // No stagger rules: regular enemies are still pulled, nothing fills.
    let mut r = rig(1, vec![pull_kind(96, 12, stagger_300())], 2);
    face_down(&mut r);
    put(&mut r, 0, 60);
    put(&mut r, 1, 70);
    make_elite(&mut r, 1);
    {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        std::sync::Arc::make_mut(world).has_stagger = false;
    }
    pay(&mut r, 10);
    assert_eq!(ordered(&mut r), vec![true, false]);
    assert_eq!(gauge(&mut r, 1), 0);
}

/// Foe 0 is hit at 24 px ahead (down) every tick, the rest stand `behind` px behind (up) each
/// tick up to the first hit; the play records the tick of the first hit and, per tick, which
/// of the other foes has a move order.
struct PullPlay {
    /// Per tick: rune runs, size stacks, whether a timer runs, the weapon gauge and the evade
    /// charges still recovering.
    state: Vec<(usize, u8, bool, u32, usize)>,
    hit: Option<usize>,
    orders: Vec<Vec<bool>>,
    events: Vec<Vec<Value>>,
}

fn play_pull(r: &mut Rig, behind_px: &[i32], ticks: u32) -> PullPlay {
    {
        let p = &mut st(&mut r.e).players[ME];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    let mut o = PullPlay {
        state: vec![],
        hit: None,
        orders: vec![],
        events: vec![],
    };
    for k in 0..ticks {
        {
            let s = st(&mut r.e);
            let me = s.players[ME].at;
            s.enemies[0].at = Point {
                x: me.x,
                y: Fx(me.y.0 + Fx::px(24).0),
            };
            s.enemies[0].hp = s.enemies[0].hp.max(1_000_000_000 - 1).max(1);
            for (i, &d) in behind_px.iter().enumerate() {
                let e = &mut s.enemies[i + 1];
                e.at = Point {
                    x: me.x,
                    y: Fx(me.y.0 - Fx::px(d).0),
                };
                if o.hit.is_some() {
                    e.order = None;
                }
            }
        }
        let input = Input {
            main: k == 0,
            ..Input::default()
        };
        r.e.step(&[input, Input::default(), Input::default()]);
        let k = usize::try_from(k).unwrap();
        let lost = st(&mut r.e).enemies[0].hp < 1_000_000_000;
        if lost && o.hit.is_none() {
            o.hit = Some(k);
        }
        o.orders.push(
            st(&mut r.e).enemies[1..]
                .iter()
                .map(|e| e.order.is_some())
                .collect(),
        );
        o.events.push(as_json(r.e.events()));
        let s = st(&mut r.e);
        let c = &s.players[ME].combat;
        o.state.push((
            s.runs.iter().filter(|x| x.slot >= FIRST_SLOT).count(),
            c.size_stacks,
            c.size_ticks > 0,
            c.weapon_gauge,
            s.players[ME].evade_recovering.len(),
        ));
    }
    o
}

/// T22 (once, at the first hit): the pull happens at the first landed combo hit and not at the
/// take; a second hit of the step pulls nothing more; a whiffed counter pulls nothing.
#[test]
fn pull_round_runs_once_at_the_first_hit() {
    let mut r = rig(1, vec![pull_kind(96, 12, vec![])], 3);
    face_down(&mut r);
    let o = play_pull(&mut r, &[60, 70], 50);
    let hit = o.hit.expect("the counter lands");
    assert!(hit > 0, "the hit comes after the take");
    assert!(
        o.orders[..hit].iter().all(|t| t.iter().all(|x| !x)),
        "not at the take"
    );
    assert_eq!(o.orders[hit], vec![true, true], "at the first hit");
    assert!(
        o.orders[hit + 1..].iter().all(|t| t.iter().all(|x| !x)),
        "orders are cleared after the first hit and none came again"
    );
    // A whiff pulls nothing.
    let mut w = rig(1, vec![pull_kind(96, 12, vec![])], 3);
    face_down(&mut w);
    {
        let p = &mut st(&mut w.e).players[ME];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    for k in 0..50 {
        for i in 0..3 {
            put(&mut w, i, 400);
        }
        let input = Input {
            main: k == 0,
            ..Input::default()
        };
        w.e.step(&[input, Input::default(), Input::default()]);
        assert!(ordered(&mut w).iter().all(|x| !x));
    }
}

/// T23 (order of the payout): all six payout effects with a refund and a gauge fill: after one
/// hit the gauge's event comes before the bullet clear's, the pull's orders, the stacks and the
/// rune run are all there, and the same counter with the effects listed in reverse gives the
/// same events and the same state.
#[test]
fn the_payout_has_a_fixed_order() {
    let effects = || {
        vec![
            json!({ "type": "refund_evade" }),
            json!({ "type": "gauge_fill_pct", "pct": 25 }),
            json!({ "type": "pull_round", "radius_px": 96, "ticks": 12 }),
            json!({ "type": "fill_size_stacks" }),
            json!({ "type": "clear_bullets", "radius_px": 96 }),
            json!({ "type": "fire_runes" }),
        ]
    };
    let play = |reverse: bool| {
        let mut list = effects();
        if reverse {
            list.reverse();
        }
        let kinds = vec![gauge_kind(json!({})), counter_kind(json!(list))];
        let mut r = sized(1, kinds, 2, true);
        face_down(&mut r);
        let near = behind(&mut r, 0, 50, 0);
        st(&mut r.e).orbs.push(orb(near, true));
        held(&mut r, 0, &[(Rune::Explosion, COOLING)]);
        {
            let p = &mut st(&mut r.e).players[ME];
            p.evade_charges = 2;
            p.evade_recovering.clear();
            p.evade_recovering.push(300);
        }
        let o = play_pull(&mut r, &[60], 50);
        let hit = o.hit.expect("a hit");
        let events: Vec<String> = o.events[hit]
            .iter()
            .map(|e| e["type"].as_str().unwrap().to_string())
            .collect();
        (
            events,
            o.orders[hit].clone(),
            o.state[hit],
            r.e.state_hash(),
        )
    };
    let (events, orders, now, hash) = play(false);
    let gauge_at = events
        .iter()
        .position(|e| e == "GaugeFilled")
        .expect("the fill event");
    let orb_at = events
        .iter()
        .position(|e| e == "OrbBroken")
        .expect("the clear event");
    assert!(
        gauge_at < orb_at,
        "the gauge fill precedes the bullet clear: {events:?}"
    );
    assert_eq!(orders, vec![true], "the pull's order");
    assert_eq!(
        now,
        (1, 3, true, 25, 0),
        "a rune run, the stacks, the gauge, the refund"
    );
    assert_eq!(play(true), (events, orders, now, hash));
}

/// T24 (determinism): two engines from the same stage, seed and inputs with all four named hash
/// equal on every tick; a savepoint taken after the take and before the first hit and restored
/// plays the same payout once. (No rune is held in this one: a savepoint refuses runes the slots
/// do not match, so the rune fire's own determinism is the first half's hash and T1's runs.)
#[test]
fn the_four_effects_are_deterministic_and_survive_a_savepoint() {
    let kinds = || {
        vec![counter_kind(json!([
            { "type": "pull_round", "radius_px": 96, "ticks": 12 },
            { "type": "fill_size_stacks" },
            { "type": "clear_bullets", "radius_px": 96 },
            { "type": "fire_runes" }
        ]))]
    };
    let setup = || {
        let mut r = sized(1, kinds(), 2, true);
        face_down(&mut r);
        // The style the rig put on the player is a tree point taken: the savepoint wants the
        // level that earns it.
        if let Some(g) = st(&mut r.e).players.career_mut(ME).expertise.as_mut() {
            g.level = 10;
        }
        let near = behind(&mut r, 0, 50, 0);
        st(&mut r.e).orbs.push(orb(near, true));
        {
            let p = &mut st(&mut r.e).players[ME];
            p.combat.counter_window = 30;
            p.combo.dash_strike_left = 1_000;
        }
        r
    };
    let drive = |r: &mut Rig, k: u32| {
        let input = Input {
            main: k == 0,
            ..Input::default()
        };
        let (_, ev) = r.step([input, Input::default(), Input::default()]);
        (r.e.state_hash(), count(&ev, "OrbBroken"))
    };
    let (mut a, mut b) = (setup(), setup());
    for k in 0..40 {
        assert_eq!(drive(&mut a, k).0, drive(&mut b, k).0, "tick {k}");
    }
    // The savepoint: after the take (tick 0), before the first landed hit.
    let mut a = setup();
    drive(&mut a, 0);
    assert_eq!(a.payout(0), 1, "taken, not yet paid");
    let pack = pack_patched(kinds(), with_stacks);
    let fresh_setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_hammer".into(),
        seed: 20_261_114,
        ..RunSetup::default()
    };
    let fresh = Engine::start_party_with(&fresh_setup, pack.content(), 1).expect("a run");
    let bytes = crate::savepoint::encode_state(&a.e);
    let (state, ledger, counted, stats) =
        crate::savepoint::decode_state(&bytes, &fresh).expect("the state decodes");
    let mut b = Rig {
        e: fresh.with_saved(state, ledger, counted, stats),
        foes: a.foes.clone(),
    };
    assert_eq!(b.payout(0), 1, "the owed flag round-trips");
    let (mut cleared_a, mut cleared_b) = (0, 0);
    for k in 1..40 {
        let (ha, ca) = drive(&mut a, k);
        let (hb, cb) = drive(&mut b, k);
        assert_eq!(ha, hb, "tick {k}");
        (cleared_a, cleared_b) = (cleared_a + ca, cleared_b + cb);
    }
    assert_eq!((cleared_a, cleared_b), (1, 1), "the payout plays once");
    assert_eq!(b.payout(0), 0);
}

// ---- the observable events of the payout ----

/// Every event of `kind` the play pushed, as `(tick, data)`.
fn events_of(o: &Obs, kind: &str) -> Vec<(usize, Value)> {
    let mut out = Vec::new();
    for (k, tick) in o.events.iter().enumerate() {
        for e in tick {
            if e["type"] == kind {
                out.push((k, e["data"].clone()));
            }
        }
    }
    out
}

fn held_evade(r: &mut Rig, me: u8, charges: u8, recovering: &[u32]) {
    let p = &mut st(&mut r.e).players[slot(me)];
    p.evade_charges = charges;
    p.evade_recovering = recovering.to_vec();
}

#[test]
fn a_taken_counter_with_refund_evade_emits_the_refund_once() {
    let mut r = rig(1, vec![plain()], 2);
    held_evade(&mut r, 0, 3, &[40]);
    let o = take(&mut r, 0, 60);
    let hit = o.first().expect("the counter lands");
    let refunds = events_of(&o, "EvadeRefunded");
    assert_eq!(refunds.len(), 1, "paid once, at the first landed hit");
    assert_eq!(refunds[0].0, hit);
    assert_eq!(refunds[0].1, json!({ "player": "first", "ready": 3 }));
    assert!(st(&mut r.e).players[ME].evade_recovering.is_empty());
}

#[test]
fn a_refund_with_no_charge_recovering_emits_nothing() {
    let mut r = rig(1, vec![plain()], 1);
    held_evade(&mut r, 0, 3, &[]);
    let o = take(&mut r, 0, 60);
    assert!(o.first().is_some());
    assert!(events_of(&o, "EvadeRefunded").is_empty());
    assert_eq!(st(&mut r.e).players[ME].evade_ready(), 3);
}

#[test]
fn two_recovering_charges_give_back_the_last_spent() {
    let mut r = rig(1, vec![plain()], 1);
    held_evade(&mut r, 0, 3, &[40, 10]);
    let (o, probes) = take_with(&mut r, 0, 60, Input::default(), |r| {
        st(&mut r.e).players[ME].evade_recovering.clone()
    });
    let refunds = events_of(&o, "EvadeRefunded");
    assert_eq!(refunds.len(), 1);
    assert_eq!(refunds[0].1, json!({ "player": "first", "ready": 2 }));
    // The timer of the first spent charge keeps running; the last spent one is gone.
    let left = &probes[o.first().unwrap()];
    assert!(left.len() == 1 && left[0] <= 40 && left[0] > 10, "{left:?}");
}

#[test]
fn a_counter_without_refund_evade_emits_no_refund() {
    let mut r = rig(1, vec![fire_runes()], 1);
    held_evade(&mut r, 0, 3, &[40]);
    let o = take(&mut r, 0, 60);
    assert!(o.first().is_some());
    assert!(events_of(&o, "EvadeRefunded").is_empty());
}

#[test]
fn a_taken_counter_fill_names_the_counter_as_its_source() {
    for then in [(0, 0), (3, 10)] {
        let mut r = sized(1, vec![fill_stacks()], 1, true);
        held_stacks(&mut r, 0, then.0, then.1);
        let o = take(&mut r, 0, 60);
        let hit = o.first().expect("the counter lands");
        let gains = events_of(&o, "SizeStacksGained");
        assert_eq!(gains.len(), 1, "one gain, even at the cap, from {then:?}");
        assert_eq!(gains[0].0, hit);
        assert_eq!(
            gains[0].1,
            json!({ "player": "first", "source": "counter", "stacks": 3, "ticks": 300 })
        );
    }
    // A pack with no size stacks pushes none.
    let mut r = sized_unchecked(1);
    let o = take(&mut r, 0, 60);
    assert!(o.first().is_some());
    assert!(events_of(&o, "SizeStacksGained").is_empty());
}

/// The counter's own `fire_runes` payout is not an owed fire: it pushes no `RuneFireSpent`.
#[test]
fn a_counters_fire_runes_payout_emits_no_spend() {
    let mut r = rig(1, vec![fire_runes()], 1);
    held(
        &mut r,
        0,
        &[(Rune::Explosion, COOLING), (Rune::Thunder, COOLING)],
    );
    let o = take(&mut r, 0, 40);
    assert_eq!(o.all_starts().len(), 2, "the runes did fire");
    assert!(events_of(&o, "RuneFireSpent").is_empty());
}
