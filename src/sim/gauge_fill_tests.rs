//! The weapon gauge's three Wave 3 fills (ADR-SIM-9 points 3 to 5): `per_rune`, `outer_half_pct`
//! (once a step, through `STEP_FLAG_OUTER_PAID`) and `per_smash_hit` with `smash_cap`. Like
//! `gauge_tests`, the tests patch the bundled pack's Sword with a gauge on its first style and
//! stand the enemies ahead of the player at chosen distances. Every number is a test value.
//! "Gauge" is `(weapon_gauge, gauge_step_fill)`.

use super::state::{HeldRune, PlayerIdx, State};
use crate::bench_fixtures::worst_case;
use crate::engine::{Engine, Run};
use crate::event::DomainEvent;
use crate::fixed::{Fx, Point};
use crate::id::EntityId;
use crate::input::Input;
use crate::limits::STEP_FLAG_OUTER_PAID;
use crate::pack::Pack;
use crate::run_setup::RunSetup;
use crate::rune::Rune;
use serde_json::{Value, json};

pub(super) const ME: PlayerIdx = PlayerIdx::SOLO;
const BIG: u32 = 1_000_000_000;
/// Where a foe that must not be hit stands: far off the side.
pub(super) const FAR: i32 = -1;

/// The test gauge: 100 long. `per_step` 10, `step_cap` 20 unless a case says.
#[derive(Clone, Copy)]
pub(super) struct Cfg {
    pub(super) per_step: u32,
    pub(super) per_hit: u32,
    pub(super) step_cap: u32,
    pub(super) per_rune: u32,
    pub(super) outer_half_pct: u32,
    pub(super) per_smash_hit: u32,
    pub(super) smash_cap: u32,
    /// A `proc_factor` on the first step, at this percent.
    pub(super) proc_pct: Option<u32>,
}

pub(super) const BASE: Cfg = Cfg {
    per_step: 10,
    per_hit: 0,
    step_cap: 20,
    per_rune: 0,
    outer_half_pct: 0,
    per_smash_hit: 0,
    smash_cap: 0,
    proc_pct: None,
};

fn full_attack() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
          "hit_box": { "type": "circle", "radius": 12000, "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 6 }
    ] })
}

fn pack(cfg: Cfg, extra: Vec<Value>) -> Pack {
    let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    let mut gauge = json!({
        "type": "gauge", "max": 100, "per_step": cfg.per_step, "per_hit": cfg.per_hit,
        "step_cap": cfg.step_cap,
        "spend": { "type": "full_smash", "attack": full_attack() }
    });
    for (key, n) in [
        ("per_rune", cfg.per_rune),
        ("outer_half_pct", cfg.outer_half_pct),
        ("per_smash_hit", cfg.per_smash_hit),
        ("smash_cap", cfg.smash_cap),
    ] {
        if n > 0 {
            gauge[key] = json!(n);
        }
    }
    let mut kinds = vec![gauge];
    kinds.extend(extra);
    if let Some(p) = cfg.proc_pct {
        kinds.push(json!({ "type": "proc_factor", "step": ["main"], "proc_pct": p }));
    }
    w["styles"][0]["kinds"] = Value::Array(kinds);
    Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the test pack")
}

pub(super) fn st(e: &mut Engine) -> &mut State {
    match e.run_mut() {
        Run::V2 { state, .. } => state,
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

/// What one pressed step did, tick by tick.
struct Trace {
    gauge: Vec<(u32, u32)>,
    /// The `amount` of each tick's `GaugeFilled` events of player 0.
    filled: Vec<Vec<u32>>,
    flags: Vec<u16>,
}

impl Trace {
    fn end(&self) -> (u32, u32) {
        *self.gauge.last().expect("a tick")
    }

    fn all_filled(&self) -> Vec<u32> {
        self.filled.iter().flatten().copied().collect()
    }
}

pub(super) struct Rig {
    pub(super) e: Engine,
    pub(super) foes: Vec<EntityId>,
}

pub(super) fn rig(cfg: Cfg, players: u8, foes: u32) -> Rig {
    rig_with(cfg, players, foes, vec![])
}

fn rig_with(cfg: Cfg, players: u8, foes: u32, extra: Vec<Value>) -> Rig {
    let pack = pack(cfg, extra);
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_122,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), players).expect("a run");
    while !st(&mut e).enemies.iter().any(|x| x.hp > 0 && !x.hidden()) {
        e.step(&[Input::default(); 3]);
    }
    let s = st(&mut e);
    let model = s
        .enemies
        .iter()
        .find(|x| x.hp > 0 && !x.hidden())
        .expect("one")
        .clone();
    s.enemies.clear();
    let mut ids = Vec::new();
    for i in 0..foes {
        let mut f = model.clone();
        f.id = EntityId(s.next_id + i);
        f.hp = BIG;
        f.max_hp = BIG;
        ids.push(f.id);
        s.enemies.push(f);
    }
    s.next_id += foes;
    for i in 0..players {
        let p = &mut s.players[slot(i)];
        p.hp = 1_000;
        p.max_hp = 1_000;
        p.invulnerable = 0;
        if let Some(g) = s.players.career_mut(slot(i)).expertise.as_mut() {
            g.style = Some(0);
        }
    }
    Rig { e, foes: ids }
}

impl Rig {
    /// Stands foe `i` `px` pixels ahead of player 0 (`FAR`: out of every reach).
    pub(super) fn place(&mut self, layout: &[i32]) {
        let s = st(&mut self.e);
        let (at, facing) = (s.players[ME].at, s.players[ME].facing);
        s.enemies.retain(|x| self.foes.contains(&x.id));
        let scale = i64::from(crate::trig::SCALE);
        let (fx, fy) = (i64::from(facing.x), i64::from(facing.y));
        for (f, &px) in s.enemies.iter_mut().zip(layout) {
            f.hp = BIG;
            f.at = if px == FAR {
                Point {
                    x: Fx(at.x.0 + Fx::px(4000).0),
                    y: Fx(at.y.0 + Fx::px(4000).0),
                }
            } else {
                let along = i64::from(Fx::px(px).0);
                Point {
                    x: Fx(at.x.0 + i32::try_from(fx * along / scale).unwrap_or(0)),
                    y: Fx(at.y.0 + i32::try_from(fy * along / scale).unwrap_or(0)),
                }
            };
        }
    }

    pub(super) fn runes(&mut self, held: &[(Rune, u32)]) {
        let r = &mut st(&mut self.e).players[ME].runes;
        r.clear();
        for &(rune, cooldown_left) in held {
            r.push(HeldRune {
                rune,
                cooldown_left,
            });
        }
    }

    pub(super) fn gauge(&mut self) -> (u32, u32) {
        let c = &st(&mut self.e).players[ME].combat;
        (c.weapon_gauge, c.gauge_step_fill)
    }

    /// One press by player 0 (`b`: smash), then `ticks` ticks in all, the foes laid out each
    /// tick by `layout(tick, gauge_so_far)`.
    fn press(
        &mut self,
        b: bool,
        ticks: u32,
        layout: impl Fn(u32, (u32, u32)) -> Vec<i32>,
    ) -> Trace {
        let mut t = Trace {
            gauge: vec![],
            filled: vec![],
            flags: vec![],
        };
        for k in 0..ticks {
            let now = self.gauge();
            self.place(&layout(k, now));
            let press = if k == 0 {
                Input {
                    main: !b,
                    smash: b,
                    ..Input::default()
                }
            } else {
                Input::default()
            };
            self.e.step(&[press, Input::default(), Input::default()]);
            t.gauge.push(self.gauge());
            t.flags.push(st(&mut self.e).players[ME].combat.step_flags);
            t.filled.push(
                self.e
                    .events()
                    .iter()
                    .filter_map(|e| match e {
                        DomainEvent::GaugeFilled { player, amount, .. } if *player == ME => {
                            Some(*amount)
                        }
                        _ => None,
                    })
                    .collect(),
            );
        }
        t
    }

    /// A step with every foe at `px`.
    fn step_at(&mut self, b: bool, px: &[i32]) -> Trace {
        let px = px.to_vec();
        self.press(b, 40, move |_, _| px.clone())
    }
}

pub(super) const INNER: i32 = 8;
const OUTER: i32 = 24;

// ---- T1: per_rune ----

fn runes_cfg() -> Cfg {
    Cfg {
        per_rune: 4,
        ..BASE
    }
}

/// A rune that fires pays `per_rune` after `per_step` (the order trap: a fill at the fire would
/// have made the step's `per_step` unpaid).
#[test]
fn a_fired_rune_pays_per_rune_after_per_step() {
    let mut r = rig(runes_cfg(), 1, 1);
    r.runes(&[(Rune::Explosion, 0)]);
    assert_eq!(r.step_at(false, &[INNER]).end(), (14, 14));
    let mut two = rig(runes_cfg(), 1, 1);
    two.runes(&[(Rune::Explosion, 0), (Rune::Thunder, 0)]);
    assert_eq!(two.step_at(false, &[INNER]).end(), (18, 18));
}

/// A rune on cooldown, one a proc draw refuses and no rune at all pay only `per_step`.
#[test]
fn a_rune_that_does_not_fire_pays_nothing() {
    let mut cooling = rig(runes_cfg(), 1, 1);
    cooling.runes(&[(Rune::Explosion, 500)]);
    assert_eq!(cooling.step_at(false, &[INNER]).end(), (10, 10));
    let mut refused = rig(
        Cfg {
            proc_pct: Some(0),
            ..runes_cfg()
        },
        1,
        1,
    );
    refused.runes(&[(Rune::Explosion, 0)]);
    assert_eq!(refused.step_at(false, &[INNER]).end(), (10, 10));
    let mut none = rig(runes_cfg(), 1, 1);
    assert_eq!(none.step_at(false, &[INNER]).end(), (10, 10));
}

/// The step's cap clips the rune fill; the next step starts again.
#[test]
fn per_rune_is_held_to_the_step_cap() {
    let cfg = Cfg {
        step_cap: 12,
        ..runes_cfg()
    };
    let mut r = rig(cfg, 1, 1);
    r.runes(&[(Rune::Explosion, 0), (Rune::Thunder, 0)]);
    assert_eq!(r.step_at(false, &[INNER]).end(), (12, 12));
}

/// A smash step fills nothing from a rune, and the fire it counted is not left for the next
/// step: the step after, with no rune ready, pays `per_step` only.
#[test]
fn a_smash_step_pays_no_rune_and_leaves_no_count() {
    let mut r = rig(runes_cfg(), 1, 3);
    r.runes(&[(Rune::Explosion, 0)]);
    assert_eq!(r.step_at(true, &[INNER, INNER, INNER]).end(), (0, 0));
    assert!(
        st(&mut r.e).players[ME].runes[0].cooldown_left > 0,
        "the smash did fire the rune"
    );
    r.runes(&[(Rune::Explosion, 5_000)]);
    r.step_at(false, &[FAR; 3]);
    assert_eq!(r.step_at(false, &[INNER, INNER, INNER]).end(), (10, 10));
}

/// A rune's own run hitting fills nothing: the explosion's run hits the foe after the fire and
/// the tick's fill is the step's alone.
#[test]
fn a_runes_own_hits_fill_nothing() {
    let mut r = rig(runes_cfg(), 1, 1);
    r.runes(&[(Rune::Explosion, 0)]);
    let t = r.step_at(false, &[INNER]);
    assert_eq!(t.end(), (14, 14));
    assert_eq!(t.all_filled(), vec![14]);
}

/// A queued repeat's on-hit fire counts for nothing: the rune is made ready again on every tick
/// while the repeat deals, fires from it, and the gauge keeps the step's own 14.
#[test]
fn a_repeats_rune_fire_fills_nothing() {
    let repeat = json!({
        "type": "repeat", "step": ["main"], "after_ticks": 10, "repeat_pct": 50,
        "anchor": "hit_list", "proc_pct": 100
    });
    let cfg = Cfg {
        step_cap: 100,
        ..runes_cfg()
    };
    let mut r = rig_with(cfg, 1, 1, vec![repeat]);
    let mut fired_again = false;
    r.runes(&[(Rune::Explosion, 0)]);
    let mut end = (0, 0);
    for k in 0..60 {
        r.place(&[INNER]);
        if k > 8 {
            let rune = &mut st(&mut r.e).players[ME].runes[0];
            fired_again |= rune.cooldown_left > 0 && k > 12;
            rune.cooldown_left = 0;
        }
        let press = Input {
            main: k == 0,
            ..Input::default()
        };
        r.e.step(&[press, Input::default(), Input::default()]);
        end = r.gauge();
    }
    assert!(fired_again, "the rune fired again from the repeat");
    assert_eq!(end, (14, 14));
}

/// Co-op: each player's gauge takes only that player's fires.
#[test]
fn a_party_member_fills_only_from_its_own_rune() {
    let mut r = rig(runes_cfg(), 3, 1);
    r.runes(&[(Rune::Explosion, 0)]);
    let t = r.step_at(false, &[INNER]);
    assert_eq!(t.end(), (14, 14));
    for i in 1..3 {
        let c = &st(&mut r.e).players[slot(i)].combat;
        assert_eq!((c.weapon_gauge, c.gauge_step_fill), (0, 0));
    }
}

// ---- T2: outer_half_pct ----

fn outer_cfg() -> Cfg {
    Cfg {
        outer_half_pct: 50,
        ..BASE
    }
}

#[test]
fn an_outer_hit_pays_the_bonus_once_and_an_inner_one_does_not() {
    let mut inner = rig(outer_cfg(), 1, 1);
    assert_eq!(inner.step_at(false, &[INNER]).end(), (10, 10));
    assert_eq!(st(&mut inner.e).players[ME].combat.step_flags, 0);
    let mut outer = rig(outer_cfg(), 1, 1);
    assert_eq!(outer.step_at(false, &[OUTER]).end(), (15, 15));
    let mut both = rig(outer_cfg(), 1, 2);
    let t = both.step_at(false, &[INNER, OUTER]);
    assert_eq!(t.end(), (15, 15), "once, not per outer enemy");
    assert_eq!(t.all_filled(), vec![15], "one event for the tick");
}

#[test]
fn the_bonus_is_floored_and_held_to_the_cap() {
    let mut floor = rig(
        Cfg {
            per_step: 3,
            ..outer_cfg()
        },
        1,
        1,
    );
    assert_eq!(floor.step_at(false, &[OUTER]).end(), (4, 4));
    let mut capped = rig(
        Cfg {
            step_cap: 12,
            ..outer_cfg()
        },
        1,
        1,
    );
    let t = capped.step_at(false, &[OUTER]);
    assert_eq!(t.end(), (12, 12));
    assert_eq!(*t.flags.last().unwrap(), STEP_FLAG_OUTER_PAID);
}

/// The marker records the step's chance spent: a cap that clips the bonus does not give it back.
#[test]
fn a_cap_that_clips_the_bonus_still_sets_the_flag() {
    let mut r = rig(
        Cfg {
            step_cap: 12,
            per_hit: 1,
            ..outer_cfg()
        },
        1,
        1,
    );
    let t = r.step_at(false, &[OUTER]);
    assert!(t.flags.contains(&STEP_FLAG_OUTER_PAID));
    assert_eq!(t.end(), (12, 12));
}

/// Payable on any hitting tick: a first tick that hits only an inner enemy leaves the flag clear
/// and a later tick of the same step that hits an outer one pays it, once.
#[test]
fn the_bonus_is_payable_on_any_hitting_tick_once_per_step() {
    let mut r = rig(outer_cfg(), 1, 2);
    let t = r.press(false, 40, |_, (_, fill)| {
        // The outer foe comes into reach only after the first hit.
        vec![INNER, if fill > 0 { OUTER } else { FAR }]
    });
    let first = t.gauge.iter().position(|g| g.0 > 0).expect("a hit");
    assert_eq!(t.gauge[first], (10, 10));
    assert_eq!(t.flags[first], 0);
    assert_eq!(t.end(), (15, 15));
    assert_eq!(*t.flags.last().unwrap(), STEP_FLAG_OUTER_PAID);
    assert_eq!(t.all_filled(), vec![10, 5]);
    // The next step pays again: the reset cleared the bit.
    let again = r.step_at(false, &[OUTER, OUTER]);
    assert_eq!(again.end().1, 15);
}

#[test]
fn a_smash_never_pays_or_sets_the_outer_bonus() {
    let mut r = rig(outer_cfg(), 1, 1);
    let t = r.step_at(true, &[OUTER]);
    assert_eq!(t.end(), (0, 0));
    assert!(t.flags.iter().all(|&f| f == 0));
}

/// A run's `width_pct` widens the box the reach is read from: 24 px is outer of a 32 px arc and
/// inner of the 64 px one.
#[test]
fn the_widened_box_is_the_one_read() {
    let mut r = rig(outer_cfg(), 1, 1);
    let t = r.press(false, 40, |_, _| vec![OUTER]);
    assert_eq!(t.end(), (15, 15));
    let mut wide = rig(outer_cfg(), 1, 1);
    let mut gauge = (0, 0);
    for k in 0..40 {
        wide.place(&[OUTER]);
        for run in &mut st(&mut wide.e).runs {
            run.width_pct = 100;
        }
        let press = Input {
            main: k == 0,
            ..Input::default()
        };
        wide.e.step(&[press, Input::default(), Input::default()]);
        gauge = wide.gauge();
    }
    assert_eq!(gauge, (10, 10));
}

// ---- T3: per_smash_hit and the wave cap ----

fn smash_cfg() -> Cfg {
    Cfg {
        per_smash_hit: 1,
        smash_cap: 10,
        step_cap: 3,
        ..BASE
    }
}

#[test]
fn a_smash_fills_per_hit_to_the_wave_cap_not_the_step_cap() {
    let mut four = rig(smash_cfg(), 1, 4);
    assert_eq!(four.step_at(true, &[INNER; 4]).end(), (4, 4));
    let mut fifteen = rig(smash_cfg(), 1, 15);
    assert_eq!(fifteen.step_at(true, &[INNER; 15]).end(), (10, 10));
    // The next smash fills again to its own 10.
    let t = fifteen.step_at(true, &[INNER; 15]);
    assert_eq!(t.end(), (20, 10));
    // A normal step in the same style stops at `step_cap`.
    let mut normal = rig(
        Cfg {
            per_hit: 1,
            ..smash_cfg()
        },
        1,
        15,
    );
    assert_eq!(normal.step_at(false, &[INNER; 15]).end(), (3, 3));
}

/// A wave that reaches its crowd over several ticks caps across them: 4, then 8, then 10.
#[test]
fn the_wave_cap_holds_across_the_ticks_of_one_smash() {
    let mut r = rig(smash_cfg(), 1, 12);
    let t = r.press(true, 40, |_, (_, fill)| {
        let reach = match fill {
            0 => 4,
            4 => 8,
            _ => 12,
        };
        (0..12)
            .map(|i| if i < reach { INNER } else { FAR })
            .collect()
    });
    let steps: Vec<u32> = t.gauge.iter().map(|g| g.1).filter(|&f| f > 0).collect();
    assert_eq!(steps.first(), Some(&4));
    assert_eq!(t.end(), (10, 10));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn a_smash_is_held_to_the_gauges_max() {
    let mut r = rig(smash_cfg(), 1, 8);
    st(&mut r.e).players[ME].combat.weapon_gauge = 95;
    assert_eq!(r.step_at(true, &[INNER; 8]).end(), (100, 5));
}

/// With neither key named, a smash fills nothing, as before.
#[test]
fn a_smash_with_no_smash_fill_fills_nothing() {
    let mut r = rig(BASE, 1, 4);
    assert_eq!(r.step_at(true, &[INNER; 4]).end(), (0, 0));
}

// ---- T4: what fills nothing, and the order ----

#[test]
fn the_fills_of_one_tick_are_added_in_order_and_clipped_in_order() {
    let cfg = Cfg {
        per_step: 10,
        per_hit: 1,
        per_rune: 4,
        outer_half_pct: 50,
        step_cap: 18,
        ..BASE
    };
    let mut r = rig(cfg, 1, 2);
    r.runes(&[(Rune::Explosion, 0)]);
    let t = r.step_at(false, &[INNER, OUTER]);
    // 10 + 5, then 2 hits, then the rune's 4 clipped to 1.
    assert_eq!(t.end(), (18, 18));
    assert_eq!(t.all_filled(), vec![18]);
}

#[test]
fn the_full_gauge_attack_never_fills_even_with_per_smash_hit() {
    let mut r = rig(smash_cfg(), 1, 5);
    r.press(true, 5, |_, _| vec![FAR; 5]);
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    let t = r.press(true, 40, |_, _| vec![INNER; 5]);
    assert_eq!(t.end().0, 0, "spent to 0 and not refilled by its own hits");
}

// ---- T7: savepoint ----

/// A step's counter and flag are in the hashed state: two engines from the same inputs hash equal
/// on every tick, with all three fills named.
#[test]
fn two_runs_of_the_same_inputs_hash_equal_every_tick() {
    let cfg = Cfg {
        per_rune: 4,
        outer_half_pct: 50,
        per_smash_hit: 1,
        smash_cap: 10,
        ..BASE
    };
    let run = || {
        let mut r = rig(cfg, 1, 6);
        r.runes(&[(Rune::Explosion, 0)]);
        let mut hashes = Vec::new();
        for k in 0..200u32 {
            r.place(&[INNER, OUTER, INNER, OUTER, FAR, INNER]);
            let press = Input {
                main: k % 40 == 0 && k % 120 != 80,
                smash: k % 120 == 80,
                ..Input::default()
            };
            r.e.step(&[press, Input::default(), Input::default()]);
            hashes.push(r.e.state_hash());
        }
        hashes
    };
    assert_eq!(run(), run());
}

#[test]
fn the_bundled_pack_never_sets_a_step_flag() {
    let mut e = worst_case::warmed_up();
    for _ in 0..300 {
        e.step(&[Input::default(); 3]);
        assert_eq!(st(&mut e).players[ME].combat.step_flags, 0);
    }
}
