//! The spirit's size, rune-cooldown, extra-press and raise effects (ADR-SIM-9): each folds into
//! the spirit grant, per level, and plays at the player's current level. Every number is a test
//! value, not content.

use crate::expertise::MAX_COUNTED_PRESSES;
use crate::limits::{MAX_SIZE_STACKS, MAX_SPIRIT_LEVEL};
use crate::rewards::MAX_RUNE_HASTE_PCT;
use crate::sim::world::{SpiritGrant, spirit_fold};
use serde_json::{Value, json};

fn spirit(v: Value) -> crate::expertise::Spirit {
    serde_json::from_value(v).expect("a spirit")
}

fn folded(spirits: &[Value]) -> SpiritGrant {
    let mut g = SpiritGrant::none();
    for v in spirits {
        spirit_fold(&mut g, &spirit(v.clone()));
    }
    g
}

/// F1: each effect lands in its own level's entry and no other field moves.
#[test]
fn each_effect_folds_into_its_level() {
    let g = folded(&[json!({ "decay_ticks": 100, "levels": [
        [{ "type": "size_stack_cap", "stacks": 2 }],
        [{ "type": "size_stack_ticks_pct", "pct": 50 }],
        [{ "type": "size_stacks_per_hit", "stacks": 2 },
         { "type": "rune_cooldown_pct", "pct": 30 },
         { "type": "extra_presses", "presses": 3 }]
    ] })]);
    assert_eq!(g.levels[0].size_stack_cap, 2);
    assert_eq!(g.levels[1].size_stack_ticks_pct, 50);
    assert_eq!(
        (
            g.levels[2].size_stacks_per_hit,
            g.levels[2].rune_cooldown_pct,
            g.levels[2].extra_presses
        ),
        (2, 30, 3)
    );
    let l0 = g.levels[0].clone();
    assert_eq!(
        (
            l0.size_stack_ticks_pct,
            l0.size_stacks_per_hit,
            l0.rune_cooldown_pct,
            l0.extra_presses,
            l0.damage_pct
        ),
        (0, 0, 0, 0, 0)
    );
    let l1 = g.levels[1].clone();
    assert_eq!((l1.size_stack_cap, l1.extra_presses), (0, 0));
}

/// F2: a later fold replaces the same effect of the same level only; an entry past the table
/// extends it up to `MAX_SPIRIT_LEVEL`.
#[test]
fn a_later_fold_replaces_that_levels_effect_only() {
    let g = folded(&[
        json!({ "decay_ticks": 100, "levels": [
            [{ "type": "size_stack_cap", "stacks": 2 }, { "type": "extra_presses", "presses": 1 }],
            [{ "type": "size_stack_cap", "stacks": 1 }]
        ] }),
        json!({ "decay_ticks": 100, "levels": [
            [{ "type": "size_stack_cap", "stacks": 3 }], [], [{ "type": "rune_cooldown_pct", "pct": 10 }]
        ] }),
    ]);
    assert_eq!(g.levels.len(), usize::from(MAX_SPIRIT_LEVEL));
    assert_eq!(g.levels[0].size_stack_cap, 3);
    assert_eq!(
        g.levels[0].extra_presses, 1,
        "an effect it does not list stays"
    );
    assert_eq!(
        g.levels[1].size_stack_cap, 1,
        "an empty entry changes nothing"
    );
    assert_eq!(g.levels[2].rune_cooldown_pct, 10);
}

/// F3: a value past its cap (one the validator refuses) is held to it.
#[test]
fn the_folds_are_clamped_again() {
    let g = folded(&[json!({ "decay_ticks": 100, "levels": [[
        { "type": "size_stack_cap", "stacks": 200 },
        { "type": "size_stacks_per_hit", "stacks": 200 },
        { "type": "rune_cooldown_pct", "pct": 5000 },
        { "type": "extra_presses", "presses": 99 },
        { "type": "size_stack_ticks_pct", "pct": 4_000_000_000u32 }
    ]] })]);
    let fx = g.levels[0].clone();
    assert_eq!(fx.size_stack_cap, u32::from(MAX_SIZE_STACKS));
    assert_eq!(fx.size_stacks_per_hit, u32::from(MAX_SIZE_STACKS));
    assert_eq!(fx.rune_cooldown_pct, MAX_RUNE_HASTE_PCT);
    assert_eq!(fx.extra_presses, MAX_COUNTED_PRESSES);
    assert_eq!(fx.size_stack_ticks_pct, crate::limits::MAX_PCT);
}

/// F4: `raise_per_smash` is spirit-wide: absent it is 1, it is held to 1 to the top level, a later
/// spirit naming none keeps the earlier one and one naming a number replaces it.
#[test]
fn the_raise_is_spirit_wide() {
    let with = |n: Option<u32>| match n {
        Some(n) => json!({ "decay_ticks": 100, "raise_per_smash": n, "levels": [[]] }),
        None => json!({ "decay_ticks": 100, "levels": [[]] }),
    };
    assert_eq!(folded(&[with(None)]).raise_per_smash, 1);
    assert_eq!(folded(&[with(Some(2))]).raise_per_smash, 2);
    assert_eq!(folded(&[with(Some(9))]).raise_per_smash, MAX_SPIRIT_LEVEL);
    assert_eq!(folded(&[with(Some(2)), with(None)]).raise_per_smash, 2);
    assert_eq!(folded(&[with(Some(2)), with(Some(1))]).raise_per_smash, 1);
}

/// F5: `rune_surge` and `smash_repeat` fold into their own level's entry; other fields stay and a
/// later fold replaces the same effect of that level only.
#[test]
fn the_surge_and_the_smash_repeat_fold_into_their_level() {
    use crate::event::Press::{Main as A, Smash as B};
    let g = folded(&[json!({ "decay_ticks": 100, "levels": [
        [], [{ "type": "rune_surge", "steps": [[ "main", "main" ]] }],
        [{ "type": "smash_repeat", "repeats": [{ "after_ticks": 20, "repeat_pct": 60 }] },
         { "type": "rune_surge", "steps": [] }]
    ] })]);
    assert_eq!(g.levels[0].rune_surge, None);
    assert_eq!(
        g.levels[1].rune_surge,
        Some(vec![crate::expertise::StepRef::Path(vec![A, A])])
    );
    assert!(g.levels[1].smash_repeat.is_empty());
    assert_eq!(
        g.levels[2].rune_surge,
        Some(Vec::new()),
        "empty: the level reached only"
    );
    assert_eq!(g.levels[2].smash_repeat.len(), 1);
    assert_eq!(g.levels[2].smash_repeat[0].repeat_pct, 60);
    let _ = B;
    let g = folded(&[
        json!({ "decay_ticks": 100, "levels": [[
            { "type": "rune_surge", "steps": [[ "main" ]] },
            { "type": "smash_repeat", "repeats": [{ "after_ticks": 20, "repeat_pct": 60 }] }]] }),
        json!({ "decay_ticks": 100, "levels": [[
            { "type": "smash_repeat", "repeats": [{ "after_ticks": 30, "repeat_pct": 10 }] }]] }),
    ]);
    assert_eq!(g.levels[0].smash_repeat[0].after_ticks, 30, "replaced");
    assert_eq!(
        g.levels[0].rune_surge.as_ref().map(Vec::len),
        Some(1),
        "kept"
    );
}

// ---- The play: a rig on the Sword ----

use crate::engine::{Engine, Run};
use crate::fixed::{Fx, Point};
use crate::id::EntityId;
use crate::input::Input;
use crate::pack::Pack;
use crate::run_setup::RunSetup;
use crate::sim::state::{PlayerIdx, State};

const ME: PlayerIdx = PlayerIdx::SOLO;
const BIG: u32 = 1_000_000_000;
/// Ahead of the arc's centre and of its widened centre, so a widened arc still covers it.
const INNER: i32 = 20;
const FAR: i32 = -1;
const DECAY: u32 = 1200;

fn st(e: &mut Engine) -> &mut State {
    match e.run_mut() {
        Run::V2 { state, .. } => state,
        Run::V1 { .. } => panic!("the live rules"),
    }
}

/// The test pack: the Sword's base tree with `size_stacks { 20 a stack, 3, 300 }` when
/// `stacks`, a `press_factor { pct_per_press }` when named, and the first style's gauge (a
/// bar no test fills) and a spirit with `levels`; every other style loses its gauge and spirit.
fn pack(levels: Value, stacks: bool, press: Option<u32>) -> Pack {
    pack_raise(levels, stacks, press, None)
}

/// The spirit kind: `levels`, the test countdown and, when named, `raise_per_smash`.
fn spirit_kind(levels: Value, raise: Option<u32>) -> Value {
    let mut k = json!({ "type": "spirit", "decay_ticks": DECAY, "levels": levels });
    if let Some(n) = raise {
        k["raise_per_smash"] = json!(n);
    }
    k
}

/// As `pack`, the spirit also naming `raise_per_smash`.
fn pack_raise(levels: Value, stacks: bool, press: Option<u32>, raise: Option<u32>) -> Pack {
    pack_full(levels, stacks, press, raise, &[])
}

/// As `pack_raise`, the style also naming the kinds `extra`.
fn pack_full(
    levels: Value,
    stacks: bool,
    press: Option<u32>,
    raise: Option<u32>,
    extra: &[Value],
) -> Pack {
    let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
    strip(&mut v["expertise"]);
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    if stacks {
        w["trees"][0]["weapon"]["size_stacks"] =
            json!({ "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 });
    }
    if let Some(pct) = press {
        w["trees"][0]["weapon"]["press_factor"] = json!({ "pct_per_press": pct });
    }
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    w["styles"][0]["kinds"] = json!([
        { "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
          "spend": { "type": "full_smash", "attack": { "inline": [
              { "kind": "wind_up", "ticks": 1 },
              { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
                "hit_box": { "type": "circle", "radius": 12000,
                             "offset": { "forward": 0, "right": 0 } } },
              { "kind": "recovery", "ticks": 6 }] } } },
        spirit_kind(levels, raise)
    ]);
    w["styles"][0]["kinds"]
        .as_array_mut()
        .unwrap()
        .extend(extra.iter().cloned());
    Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the test pack")
}

/// The pack's load error as text, empty when it loads.
fn pack_error(levels: Value, stacks: bool, press: Option<u32>) -> String {
    pack_error_raise(levels, stacks, press, None)
}

fn pack_error_raise(levels: Value, stacks: bool, press: Option<u32>, raise: Option<u32>) -> String {
    let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
    strip(&mut v["expertise"]);
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    if stacks {
        w["trees"][0]["weapon"]["size_stacks"] =
            json!({ "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 });
    }
    if let Some(pct) = press {
        w["trees"][0]["weapon"]["press_factor"] = json!({ "pct_per_press": pct });
    }
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    w["styles"][0]["kinds"] = json!([
        { "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
          "spend": { "type": "full_smash", "attack": { "inline": [
              { "kind": "wind_up", "ticks": 1 },
              { "kind": "recovery", "ticks": 6 }] } } },
        spirit_kind(levels, raise)
    ]);
    match Pack::from_bytes(&serde_json::to_vec(&v).unwrap()) {
        Ok(_) => String::new(),
        Err(e) => format!("{e:?}"),
    }
}

/// Every `kinds` list in the expertise loses its gauge and spirit entries.
fn strip(v: &mut Value) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if k == "kinds" {
                    if let Some(a) = x.as_array_mut() {
                        a.retain(|k| k["type"] != "gauge" && k["type"] != "spirit");
                    }
                }
                strip(x);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(strip),
        _ => {}
    }
}

struct Rig {
    e: Engine,
}

fn rig(pack: Pack, foes: u32) -> Rig {
    rig_party(pack, foes, 1)
}

fn rig_party(pack: Pack, foes: u32, players: u8) -> Rig {
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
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
    for i in 0..foes {
        let mut f = model.clone();
        f.id = EntityId(s.next_id + i);
        f.hp = BIG;
        f.max_hp = BIG;
        s.enemies.push(f);
    }
    s.next_id += foes;
    for i in 0..players {
        let me = PlayerIdx::new(i).expect("a slot");
        let p = &mut s.players[me];
        p.hp = 1_000;
        p.max_hp = 1_000;
        p.invulnerable = 0;
        if let Some(g) = s.players.career_mut(me).expertise.as_mut() {
            g.style = Some(0);
            g.level = 10;
        }
    }
    Rig { e }
}

impl Rig {
    /// Player's spirit level and its full countdown.
    fn level(&mut self, level: u8) {
        let c = &mut st(&mut self.e).players[ME].combat;
        c.spirit_level = level;
        c.spirit_decay = u16::try_from(DECAY).unwrap();
    }

    fn place(&mut self, layout: &[i32]) {
        let s = st(&mut self.e);
        let (at, facing) = (s.players[ME].at, s.players[ME].facing);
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

    /// `(size_stacks, size_ticks)`.
    fn stacks(&mut self) -> (u8, u16) {
        let c = &st(&mut self.e).players[ME].combat;
        (c.size_stacks, c.size_ticks)
    }

    /// One press (`smash`: B, else A), then `ticks` ticks in all with every foe at `px`; the
    /// stacks after each tick.
    fn step(&mut self, smash: bool, px: &[i32], ticks: u32) -> Vec<(u8, u16)> {
        let mut out = Vec::new();
        for k in 0..ticks {
            self.place(px);
            let i = Input {
                main: k == 0 && !smash,
                smash: k == 0 && smash,
                ..Input::default()
            };
            self.e.step(&[i, Input::default(), Input::default()]);
            out.push(self.stacks());
        }
        out
    }

    fn idle(&mut self, ticks: u32) {
        for _ in 0..ticks {
            // The foes stand on the player: keep it alive for the long waits.
            st(&mut self.e).players[ME].hp = 1_000;
            self.e.step(&[Input::default(); 3]);
        }
    }

    /// The size numbers player `ME` plays with now: `(pct_per_stack, max_stacks, ticks, per_hit)`.
    fn numbers(&mut self) -> Option<(u32, u32, u32, u32)> {
        let Run::V2 { world, state } = self.e.run_mut() else {
            panic!("the live rules");
        };
        world
            .size_stacks_of(state, ME)
            .map(|n| (n.pct_per_stack, n.max_stacks, n.ticks, n.per_hit))
    }
}

/// The first tick of `t` that holds `n` stacks.
fn landing(t: &[(u8, u16)], n: u8) -> Option<usize> {
    t.iter().position(|x| x.0 == n)
}

// ---- T1: the cap ----

/// The cap adds to the base, at the level held, up to `MAX_SIZE_STACKS`.
#[test]
fn the_cap_effect_adds_to_the_base_cap_at_the_level_held() {
    let levels = json!([[{ "type": "size_stack_cap", "stacks": 2 }], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    assert_eq!(r.numbers().map(|n| n.1), Some(3), "level 0");
    r.level(1);
    assert_eq!(r.numbers().map(|n| n.1), Some(5));
    let big = json!([[{ "type": "size_stack_cap", "stacks": 8 }], [], []]);
    let mut r = rig(pack(big, true, None), 1);
    r.level(1);
    assert_eq!(r.numbers().map(|n| n.1), Some(8), "held to MAX_SIZE_STACKS");
}

/// Five smashes at level 1 reach five stacks, the sixth holds them and restarts the timer.
#[test]
fn smashes_stack_to_the_raised_cap() {
    let levels = json!([[{ "type": "size_stack_cap", "stacks": 2 }], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.level(1);
    for n in 1..=5u8 {
        let t = r.step(true, &[INNER], 40);
        assert_eq!(t[landing(&t, n).expect("a stack")], (n, 300), "stack {n}");
        r.step(false, &[FAR], 40);
        r.level(1);
    }
    let t = r.step(true, &[INNER], 40);
    assert_eq!(t.iter().map(|x| x.0).max(), Some(5), "held at 5");
    assert!(t.contains(&(5, 300)), "the timer back at 300");
}

/// A spirit naming a size effect on a weapon with no size stacks is refused at load.
#[test]
fn a_size_effect_without_base_size_stacks_is_refused() {
    let levels = json!([[{ "type": "size_stack_cap", "stacks": 2 }], [], []]);
    let e = pack_error(levels, false, None);
    assert!(e.contains("no size-stack field"), "{e}");
    assert!(e.contains("levels[0][0]"), "{e}");
    let ok = pack_error(
        json!([[{ "type": "size_stack_cap", "stacks": 2 }], [], []]),
        true,
        None,
    );
    assert_eq!(ok, "", "{ok}");
}

// ---- T2: the length ----

/// A percent more ticks, floored, held to `MAX_SIZE_TICKS`; a smash's timer starts at it.
#[test]
fn the_length_effect_adds_a_percent_of_the_base_ticks() {
    let levels = json!([[], [{ "type": "size_stack_ticks_pct", "pct": 50 }], []]);
    let mut r = rig(pack(levels, true, None), 1);
    assert_eq!(r.numbers().map(|n| n.2), Some(300));
    r.level(2);
    assert_eq!(r.numbers().map(|n| n.2), Some(450));
    let t = r.step(true, &[INNER], 40);
    let at = landing(&t, 1).expect("a stack");
    assert_eq!(t[at], (1, 450), "the timer starts at the folded length");
    // It counts down from 450 as the base's does from 300: one a tick after the landing.
    let ticks_since = u16::try_from(t.len() - 1 - at).unwrap();
    assert_eq!(r.stacks(), (1, 450 - ticks_since));
}

#[test]
fn the_length_is_floored_and_held_to_the_cap() {
    let levels = json!([[{ "type": "size_stack_ticks_pct", "pct": 33 }], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.level(1);
    assert_eq!(r.numbers().map(|n| n.2), Some(399), "33% of 300, floored");
    let levels = json!([[{ "type": "size_stack_ticks_pct", "pct": 1000 }], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.level(1);
    assert_eq!(
        r.numbers().map(|n| n.2),
        Some(1800),
        "held to MAX_SIZE_TICKS"
    );
}

// ---- T3: per hit ----

/// A smash step adds the level's stacks once, up to the cap; a normal step adds none.
#[test]
fn the_per_hit_effect_adds_that_many_stacks_once_per_step() {
    let levels = json!([[], [], [{ "type": "size_stacks_per_hit", "stacks": 2 }]]);
    let mut r = rig(pack(levels, true, None), 5);
    r.level(3);
    let t = r.step(true, &[INNER; 5], 40);
    assert_eq!(t[landing(&t, 2).expect("two stacks")], (2, 300));
    assert!(t.iter().all(|x| x.0 <= 2), "once, not per enemy");
    r.step(false, &[FAR; 5], 40);
    r.level(3);
    let t = r.step(true, &[INNER; 5], 40);
    assert_eq!(
        t.iter().map(|x| x.0).max(),
        Some(3),
        "held to the cap, not 4"
    );
    let mut n = rig(
        pack(
            json!([[], [], [{ "type": "size_stacks_per_hit", "stacks": 2 }]]),
            true,
            None,
        ),
        5,
    );
    n.level(3);
    let t = n.step(false, &[INNER; 5], 40);
    assert!(t.iter().all(|x| x.0 == 0), "a normal step adds none");
}

// ---- T4: the one function ----

/// The widening, the add and the timer all read `size_stacks_of`.
#[test]
fn the_widening_reads_the_folded_numbers() {
    let levels = json!([[{ "type": "size_stack_cap", "stacks": 2 }], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.level(1);
    for _ in 0..2 {
        r.step(true, &[INNER], 40);
        r.step(false, &[FAR], 40);
        r.level(1);
    }
    let held = u32::from(r.stacks().0);
    assert_eq!(held, 2);
    let (pct, ..) = r.numbers().expect("numbers");
    r.step(false, &[FAR], 1);
    let s = st(&mut r.e);
    let me = s.players.id(ME);
    let width = s
        .runs
        .iter()
        .find(|x| x.slot == 0 && x.owner == me)
        .map(|x| x.width_pct);
    assert_eq!(width, Some(held * pct));
}

// ---- T5: the clamp ----

/// Held stacks and timer are held to the numbers of the level the player has now, each tick.
#[test]
fn a_level_that_falls_clamps_the_held_stacks_and_timer() {
    let levels = json!([[
        { "type": "size_stack_cap", "stacks": 2 },
        { "type": "size_stack_ticks_pct", "pct": 50 }
    ], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.level(1);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.size_stacks = 5;
        c.size_ticks = 400;
        c.spirit_decay = 1;
    }
    r.idle(1);
    assert_eq!(
        r.stacks(),
        (5, 399),
        "the level still stands: nothing moves"
    );
    r.idle(1);
    assert_eq!(
        r.stacks(),
        (3, 299),
        "level 0: the cap 3 and the length 300"
    );
}

#[test]
fn nothing_moves_while_the_level_holds_and_no_stacks_clamp_nothing() {
    let levels = json!([[{ "type": "size_stack_cap", "stacks": 2 }], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.level(1);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.size_stacks = 5;
        c.size_ticks = 300;
    }
    r.idle(10);
    assert_eq!(r.stacks(), (5, 290));
    let mut none = rig(pack(json!([[], [], []]), true, None), 1);
    none.idle(10);
    assert_eq!(none.stacks(), (0, 0));
}

#[test]
fn a_downed_players_stacks_clamp_the_same() {
    let levels = json!([[{ "type": "size_stack_cap", "stacks": 2 }], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    {
        // Level 0 but holding more than the cap: the next tick clamps it, down or up.
        let p = &mut st(&mut r.e).players[ME];
        p.combat.size_stacks = 5;
        p.combat.size_ticks = 100;
        p.hp = 0;
    }
    r.idle(1);
    assert_eq!(r.stacks().0, 3);
}

// ---- T6, T7: the rune cooldown ----

use super::state::HeldRune;
use crate::rewards::rune_haste_ticks;
use crate::rune::Rune;

impl Rig {
    /// Holds `rune` (ready) with Rune Haste `haste` under the run's cap `cap`, hits one foe with
    /// a normal step, and returns the cooldown the rune was given, with the cooldown the rune's
    /// own entry names. The first tick it shows is the one it was set on or the next: `offset`
    /// reads that from a level-0 twin, so both are compared on the same footing.
    fn rune_cooldown(&mut self, rune: Rune, haste: u32, cap: u32) -> (u32, u32) {
        let s = st(&mut self.e);
        s.players[ME].runes.clear();
        s.players[ME].runes.push(HeldRune {
            rune,
            cooldown_left: 0,
        });
        s.players[ME].rune_haste_pct = haste;
        s.max_rune_haste_pct = cap;
        let entry = s.runes.on_hit(rune).expect("an on-hit rune").cooldown_ticks;
        for k in 0..40 {
            self.place(&[INNER]);
            let i = Input {
                main: k == 0,
                ..Input::default()
            };
            self.e.step(&[i, Input::default(), Input::default()]);
            let left = st(&mut self.e).players[ME].runes[0].cooldown_left;
            if left > 0 {
                return (left, entry);
            }
        }
        panic!("the rune never fired");
    }
}

fn cooldown_levels(pct: u32) -> Value {
    json!([[{ "type": "rune_cooldown_pct", "pct": pct }], [], []])
}

/// The effect adds to Rune Haste where the cooldown is set, under the run's cap.
#[test]
fn the_cooldown_effect_adds_to_rune_haste_when_it_is_set() {
    let mut twin = rig(pack(cooldown_levels(30), true, None), 1);
    let (seen0, entry) = twin.rune_cooldown(Rune::Explosion, 20, 100);
    assert!(entry > 1, "a cooldown to shorten");
    let offset = rune_haste_ticks(entry, 20) - seen0;
    assert!(offset <= 1, "set on this tick or the one before");
    for (level, haste, cap, plays) in [
        (1u8, 20u32, 100u32, 50u32),
        (1, 20, 40, 40),
        (0, 20, 100, 20),
    ] {
        let mut r = rig(pack(cooldown_levels(30), true, None), 1);
        r.level(level);
        let (seen, _) = r.rune_cooldown(Rune::Explosion, haste, cap);
        assert_eq!(
            seen,
            rune_haste_ticks(entry, plays) - offset,
            "level {level}, haste {haste}, cap {cap}"
        );
    }
}

/// Every rune that fires takes the same Rune Haste: the missile and the boomerang too.
#[test]
fn every_fire_takes_the_spirits_cooldown() {
    for rune in [Rune::HomingMissiles, Rune::Boomerang] {
        let mut flat = rig(pack(cooldown_levels(30), true, None), 1);
        let (seen0, entry) = flat.rune_cooldown(rune, 20, 100);
        let offset = rune_haste_ticks(entry, 20) - seen0;
        let mut r = rig(pack(cooldown_levels(30), true, None), 1);
        r.level(1);
        let (seen, _) = r.rune_cooldown(rune, 20, 100);
        assert_eq!(seen, rune_haste_ticks(entry, 50) - offset, "{rune:?}");
    }
}

// ---- T8, T9: the extra presses ----

impl Rig {
    /// The atk-up percent of the combo run the last tick started (a smash's own bonus plus the
    /// press factor's); the same in a level-0 twin but for the effect.
    fn smash_atk_up(&mut self, a_presses: u32) -> u32 {
        for _ in 0..a_presses {
            self.step(false, &[FAR], 40);
        }
        self.step(true, &[FAR], 1);
        let s = st(&mut self.e);
        let me = s.players.id(ME);
        s.runs
            .iter()
            .find(|r| r.slot == 0 && r.owner == me)
            .map(|r| r.atk_up_pct)
            .expect("the smash's run")
    }
}

fn presses_levels(presses: u32) -> Value {
    json!([[{ "type": "extra_presses", "presses": presses }], [], []])
}

/// The level's presses add to the counted presses of a smash, whatever the path held.
#[test]
fn extra_presses_add_to_the_counted_presses() {
    for a in [0u32, 5] {
        let mut twin = rig(pack(presses_levels(2), true, Some(10)), 1);
        let base = twin.smash_atk_up(a);
        let mut r = rig(pack(presses_levels(2), true, Some(10)), 1);
        r.level(1);
        assert_eq!(
            r.smash_atk_up(a),
            base + 20,
            "{a} A presses, 2 extra at 10 each"
        );
    }
    // Held to the cap: 5 + 16 counts 16.
    let mut twin = rig(pack(presses_levels(16), true, Some(10)), 1);
    let base = twin.smash_atk_up(5);
    let mut r = rig(pack(presses_levels(16), true, Some(10)), 1);
    r.level(1);
    assert_eq!(r.smash_atk_up(5), base + 110, "16 counted, not 21");
}

/// A weapon with no press factor is refused at load; the effect is read only where a smash counts presses.
#[test]
fn extra_presses_need_a_press_factor() {
    let e = pack_error(presses_levels(2), true, None);
    assert!(e.contains("no press factor"), "{e}");
    assert!(e.contains("levels[0][0]"), "{e}");
    assert_eq!(pack_error(presses_levels(2), true, Some(10)), "");
}

// ---- R1 to R5: raise_per_smash ----

use crate::event::DomainEvent;

impl Rig {
    /// A full gauge and a B press: the levels the press raised to (one `SpiritRaised` each), then
    /// the level and countdown the press tick ends with.
    fn full_smash(&mut self) -> (Vec<u8>, (u8, u16)) {
        st(&mut self.e).players[ME].combat.weapon_gauge = 1000;
        self.place(&[FAR]);
        let press = Input {
            smash: true,
            ..Input::default()
        };
        self.e.step(&[press, Input::default(), Input::default()]);
        let raised = self
            .e
            .events()
            .iter()
            .filter_map(|e| match e {
                DomainEvent::SpiritRaised { level, .. } => Some(*level),
                _ => None,
            })
            .collect();
        let c = &st(&mut self.e).players[ME].combat;
        (raised, (c.spirit_level, c.spirit_decay))
    }
}

fn plain_levels() -> Value {
    json!([[], [], []])
}

/// R1: a raise of 2 takes level 0 to 2 in one press (one event, no level-1 event), then 3 (held to
/// the top), then the press at the top says nothing and restarts the countdown.
#[test]
fn a_raise_of_two_jumps_two_levels_and_stops_at_the_top() {
    let mut r = rig(pack_raise(plain_levels(), true, None, Some(2)), 1);
    assert_eq!(r.full_smash(), (vec![2], (2, 1200)));
    r.idle(30);
    assert_eq!(r.full_smash(), (vec![3], (3, 1200)));
    r.idle(30);
    st(&mut r.e).players[ME].combat.spirit_decay = 500;
    assert_eq!(
        r.full_smash(),
        (vec![], (3, 1200)),
        "the top: nothing, restarted"
    );
}

/// R2: no raise names one level a smash; a raise of 1 equals the default; 3 goes 0 to 3 at once.
#[test]
fn the_default_raise_is_one_level() {
    for raise in [None, Some(1)] {
        let mut r = rig(pack_raise(plain_levels(), true, None, raise), 1);
        assert_eq!(r.full_smash(), (vec![1], (1, 1200)), "{raise:?}");
        r.idle(30);
        assert_eq!(r.full_smash(), (vec![2], (2, 1200)), "{raise:?}");
    }
    let mut r = rig(pack_raise(plain_levels(), true, None, Some(3)), 1);
    assert_eq!(r.full_smash(), (vec![3], (3, 1200)));
}

/// R3: the smash's own hits carry the level reached: its range and counted presses.
#[test]
fn the_smash_carries_the_level_it_raised_to() {
    let levels = json!([[], [
        { "type": "range_pct", "pct": 20 },
        { "type": "extra_presses", "presses": 2 }
    ], []]);
    let run_of = |r: &mut Rig| {
        let s = st(&mut r.e);
        let me = s.players.id(ME);
        s.runs
            .iter()
            .find(|x| x.slot == 0 && x.owner == me)
            .map(|x| (x.width_pct, x.atk_up_pct))
            .expect("the smash's run")
    };
    let mut twin = rig(pack(levels.clone(), true, Some(25)), 1);
    twin.full_smash();
    let (width, atk) = run_of(&mut twin);
    let mut r = rig(pack_raise(levels, true, Some(25), Some(2)), 1);
    assert_eq!(r.full_smash().1.0, 2);
    let (width2, atk2) = run_of(&mut r);
    assert_eq!(width2, width + 20, "level 2's range, not level 1's (none)");
    assert_eq!(atk2, atk + 50, "two more counted presses at 25 each");
}

/// R4: the countdown drops one level at a time from the top, as it does.
#[test]
fn the_level_falls_one_at_a_time() {
    let mut r = rig(pack_raise(plain_levels(), true, None, Some(3)), 1);
    r.full_smash();
    st(&mut r.e).players[ME].combat.spirit_decay = 2;
    r.idle(2);
    assert_eq!(st(&mut r.e).players[ME].combat.spirit_level, 2);
}

/// R5: 1 to 3 loads, 0 and 4 are refused at the field.
#[test]
fn the_raise_is_checked_one_to_the_top() {
    for ok in 1..=3 {
        let e = pack_error_raise(plain_levels(), true, None, Some(ok));
        assert_eq!(e, "", "{ok}: {e}");
    }
    for bad in [0, 4] {
        let e = pack_error_raise(plain_levels(), true, None, Some(bad));
        assert!(e.contains(".raise_per_smash"), "{bad}: {e}");
    }
}

// ---- T10 to T15: rune_surge ----

use crate::sim::runes::FIRST_SLOT;

const COOLING: u32 = 5_000;

/// What a press showed: the owed flag after each tick, the rune runs started (a slot's run that was
/// not there the tick before), and the runes' cooldowns at the end.
struct Trace {
    owed: Vec<u8>,
    started: u32,
    cooldowns: Vec<u32>,
}

impl Rig {
    /// Player `me` holds `list` as on-hit runes.
    fn hold(&mut self, me: usize, list: &[(Rune, u32)]) {
        let r =
            &mut st(&mut self.e).players[PlayerIdx::new(u8::try_from(me).unwrap()).unwrap()].runes;
        r.clear();
        for &(rune, cooldown_left) in list {
            r.push(HeldRune {
                rune,
                cooldown_left,
            });
        }
    }

    /// The combo at `depth` presses along `path` (one bit a press, 1 for a smash), then one press
    /// (`smash`: B, else A), with a full gauge when `full`, foes at `px`, for `ticks` ticks.
    fn press_from(
        &mut self,
        depth: u8,
        path: u32,
        smash: bool,
        full: bool,
        px: &[i32],
        ticks: u32,
    ) -> Trace {
        let c = &mut st(&mut self.e).players[ME];
        c.combo.depth = depth;
        c.combo.path = path;
        c.combo.window_left = 60;
        if full {
            c.combat.weapon_gauge = 1000;
        }
        let mut t = Trace {
            owed: Vec::new(),
            started: 0,
            cooldowns: Vec::new(),
        };
        let mut before = 0;
        for k in 0..ticks {
            self.place(px);
            let i = Input {
                main: k == 0 && !smash,
                smash: k == 0 && smash,
                ..Input::default()
            };
            self.e.step(&[i, Input::default(), Input::default()]);
            let s = st(&mut self.e);
            t.owed.push(s.players[ME].combat.rune_fire_owed);
            let me = s.players.id(ME);
            let now = s
                .runs
                .iter()
                .filter(|x| x.owner == me && x.slot >= FIRST_SLOT)
                .count();
            t.started += u32::try_from(now.saturating_sub(before)).unwrap();
            before = now;
        }
        t.cooldowns = st(&mut self.e).players[ME]
            .runes
            .iter()
            .map(|r| r.cooldown_left)
            .collect();
        t
    }
}

fn surge(steps: Value) -> Value {
    json!({ "type": "rune_surge", "steps": steps })
}

const AAAAA: (u8, u32) = (5, 0);
const A_ONLY: u32 = 0;
const B_AT_5: u32 = 0b10_0000;

/// T10: an empty surge owes a fire when its level is reached: the full-gauge smash that raises to
/// level 2 forces the cooling rune at its first hit; the next one, already at the top of what the
/// level raises, owes none.
#[test]
fn the_level_reached_fires_the_runes_once() {
    let levels = json!([[], [surge(json!([]))], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    r.level(1);
    let t = r.press_from(AAAAA.0, A_ONLY, true, true, &[INNER], 40);
    assert_eq!(st(&mut r.e).players[ME].combat.spirit_level, 2);
    assert_eq!(t.started, 1, "one forced fire");
    assert_eq!(
        t.cooldowns,
        vec![COOLING - 40],
        "the cooldown just ran down"
    );
    assert_eq!(t.owed.last(), Some(&0));
    // At level 2 the next full-gauge smash raises to 3: level 3 names no surge, nothing is owed.
    r.idle(40);
    let t = r.press_from(AAAAA.0, A_ONLY, true, true, &[INNER], 40);
    assert_eq!(t.started, 0);
}

/// T11: the trap: a stamp made before `spend_gauge` would be wiped by its `restart_step()`. The
/// AAAAAB that reaches level 3 fires once; at level 3 the listed AAAAAB fires once again; and a
/// raise of two counts as reached when it jumps over the level.
#[test]
fn the_flag_survives_the_gauges_spend() {
    let aaaaab = json!([["main", "main", "main", "main", "main", "smash"]]);
    let levels = json!([[], [], [surge(aaaaab)]]);
    let mut r = rig(pack(levels.clone(), true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    r.level(2);
    let t = r.press_from(AAAAA.0, A_ONLY, true, true, &[INNER], 40);
    assert_eq!(st(&mut r.e).players[ME].combat.spirit_level, 3);
    assert_eq!(t.started, 1, "reached");
    assert_eq!(
        t.owed[0], 1,
        "owed after take_step, though spend_gauge restarted the step"
    );
    r.idle(40);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    let t = r.press_from(AAAAA.0, A_ONLY, true, true, &[INNER], 40);
    assert_eq!(t.started, 1, "listed, not reached");
    // A raise of two from level 0 to 2 passes level... and level 3 is reached from 1.
    let mut r = rig(pack_raise(levels, true, None, Some(2)), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    r.level(1);
    let t = r.press_from(AAAAA.0, A_ONLY, true, true, &[INNER], 40);
    assert_eq!(st(&mut r.e).players[ME].combat.spirit_level, 3);
    assert_eq!(t.started, 1, "a jump of two reaches the level");
}

/// T12: listed steps: AA owes at its start and fires at its first landed hit; A and AAA owe
/// nothing; the group `normals` owes on every A-only step and on no smash.
#[test]
fn only_the_listed_steps_owe() {
    let levels = json!([[], [], [surge(json!([["main", "main"]]))]]);
    let mut r = rig(pack(levels, true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    r.level(3);
    let t = r.press_from(1, A_ONLY, false, false, &[INNER], 40);
    assert_eq!((t.owed[0], t.started), (1, 1), "AA");
    r.idle(40);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    assert_eq!(
        r.press_from(0, A_ONLY, false, false, &[INNER], 40).started,
        0,
        "A"
    );
    r.idle(40);
    assert_eq!(
        r.press_from(2, A_ONLY, false, false, &[INNER], 40).started,
        0,
        "AAA"
    );

    let levels = json!([[], [], [surge(json!(["normals"]))]]);
    let mut r = rig(pack(levels, true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    r.level(3);
    for depth in 0..5u8 {
        r.hold(0, &[(Rune::Explosion, COOLING)]);
        let t = r.press_from(depth, A_ONLY, false, false, &[INNER], 40);
        assert_eq!(t.started, 1, "normal step {}", depth + 1);
        r.idle(40);
    }
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    let t = r.press_from(0, A_ONLY, true, false, &[INNER], 40);
    assert_eq!(t.started, 0, "a smash");
    let _ = B_AT_5;
}

/// T12: the dash branch owes none, though its steps are A-only.
#[test]
fn a_dash_branch_step_owes_nothing() {
    let levels = json!([[], [], [surge(json!(["normals"]))]]);
    let mut r = rig(pack(levels, true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    r.level(3);
    st(&mut r.e).players[ME].combo.dash_strike_left = 30;
    let t = r.press_from(0, A_ONLY, false, false, &[INNER], 5);
    assert!(
        st(&mut r.e).players[ME].combo.dash,
        "the press took the dash branch"
    );
    assert!(t.owed.iter().all(|&o| o == 0));
}

/// T13: the owed fire is lost with the step: a step that hits nothing leaves the flag 0 the tick
/// after, and the next step's hit fires nothing; a style change clears it too.
#[test]
fn the_owed_fire_is_lost_with_the_step() {
    let levels = json!([[], [], [surge(json!([["main"]]))]]);
    let mut r = rig(pack(levels, true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    r.level(3);
    let t = r.press_from(0, A_ONLY, false, false, &[FAR], 60);
    assert_eq!(t.owed[0], 1);
    assert_eq!(t.owed.last(), Some(&0), "lost at the step's end");
    assert_eq!(t.started, 0);
    // The next step (AA, not listed) hits and fires nothing.
    let t = r.press_from(1, A_ONLY, false, false, &[INNER], 40);
    assert_eq!(t.started, 0);
}

/// T14: no second path: a surge fire is a forced fire: it adds nothing to the gauge's `per_rune`
/// and sets no cooldown (the cooldown only runs down).
#[test]
fn a_surge_fire_is_a_forced_fire() {
    let levels = json!([[], [], [surge(json!([["main"]]))]]);
    let mut r = rig(pack(levels, true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING), (Rune::Thunder, 7)]);
    r.level(3);
    let gauge = st(&mut r.e).players[ME].combat.weapon_gauge;
    let t = r.press_from(0, A_ONLY, false, false, &[INNER], 30);
    assert_eq!(t.started, 2);
    assert_eq!(t.cooldowns, vec![COOLING - 30, 0]);
    let after = st(&mut r.e).players[ME].combat.weapon_gauge;
    assert!(
        after - gauge <= 20,
        "the step's own fill only: {gauge} -> {after}"
    );
}

/// T15: no spirit, level 0: never owes; a party of three: the surge fires its own player's runes.
#[test]
fn nothing_owes_without_a_level() {
    let levels = json!([[surge(json!(["normals"]))], [], []]);
    let mut r = rig(pack(levels, true, None), 1);
    r.hold(0, &[(Rune::Explosion, COOLING)]);
    let t = r.press_from(0, A_ONLY, false, false, &[INNER], 40);
    assert_eq!((t.owed[0], t.started), (0, 0), "level 0");
    r.level(1);
    let t = r.press_from(0, A_ONLY, false, false, &[INNER], 40);
    assert_eq!(t.started, 1, "level 1");
}

// ---- T16 to T21: smash_repeat ----

use crate::sim::state::{Repeat, RepeatAnchor};

fn slash(damage: u32) -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "type": "slash", "damage": damage,
          "hit_box": { "type": "circle", "radius": 12000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 4 }] })
}

/// The smashes of the first style charge in three levels (10, 20 and 30 ticks held).
fn charge_smashes() -> Value {
    let levels: Vec<Value> = (1..=3)
        .map(|i| json!({ "at_ticks": 10 * i, "attack": slash(9_000 + 1_000 * i) }))
        .collect();
    json!({ "type": "replace_step", "step": "smashes",
        "grant": { "charge": { "levels": levels, "max_ticks": 100 } } })
}

fn repeats_of(list: Value) -> Value {
    json!({ "type": "smash_repeat", "repeats": list })
}

fn one_repeat() -> Value {
    json!([
        [],
        [],
        [repeats_of(json!([{ "after_ticks": 20, "repeat_pct": 60 }]))]
    ])
}

/// What a smash press queued: the tick it was seen, the entries, and the run's last width.
struct Queued {
    seen: u32,
    entries: Vec<Repeat>,
    width: u32,
}

impl Rig {
    /// The combo at `depth` along `path`, B pressed (`full`: at a full gauge) and held for `hold`
    /// ticks (1 is a tap), foes at `px`, for up to `ticks` ticks; what the queue first held.
    fn smash_queue(
        &mut self,
        depth: u8,
        path: u32,
        hold: u32,
        full: bool,
        px: &[i32],
        ticks: u32,
    ) -> Option<Queued> {
        let c = &mut st(&mut self.e).players[ME];
        c.combo.depth = depth;
        c.combo.path = path;
        c.combo.window_left = 60;
        if full {
            c.combat.weapon_gauge = 1000;
        }
        let mut width = 0;
        for k in 0..ticks {
            self.place(px);
            let i = Input {
                smash: k < hold,
                ..Input::default()
            };
            self.e.step(&[i, Input::default(), Input::default()]);
            let s = st(&mut self.e);
            if let Some(r) = s
                .runs
                .iter()
                .find(|r| r.slot == crate::sim::player::COMBO_SLOT)
            {
                width = r.width_pct;
            }
            if !s.repeats.is_empty() {
                return Some(Queued {
                    seen: s.tick,
                    entries: s.repeats.to_vec(),
                    width,
                });
            }
        }
        None
    }
}

/// T16: a smash that ends queues one entry on `Place`, `due` 20 later, 60 percent, no proc, no
/// bleed, no stack given, queued at the end tick, the run's own width: even when it hit nothing;
/// level 2 queues none.
#[test]
fn a_smash_queues_its_repeat_at_the_phase_end_hit_or_not() {
    let mut r = rig(pack(one_repeat(), true, None), 1);
    r.level(3);
    let q = r.smash_queue(0, 0, 1, false, &[FAR], 60).expect("queued");
    assert_eq!(q.entries.len(), 1);
    let e = q.entries[0];
    assert!(matches!(e.anchor, RepeatAnchor::Place { .. }));
    assert_eq!(e.due - e.queued, 20);
    assert!(e.queued <= q.seen);
    assert_eq!(
        (e.percent, e.proc_pct, e.bleed, e.stack_given),
        (60, None, 0, 0)
    );
    assert_eq!(e.width_pct, q.width, "the run's own range");
    assert_eq!(e.owner, 0);
    assert_eq!(e.element, 0, "the queued repeat's element stays none");
    let mut r = rig(pack(one_repeat(), true, None), 1);
    r.level(2);
    assert!(
        r.smash_queue(0, 0, 1, false, &[FAR], 60).is_none(),
        "level 2"
    );
}

/// T16: it deals 60 percent to what stands in the widened box at `due`, and nothing before.
#[test]
fn the_smash_repeat_deals_at_its_due_tick() {
    let mut r = rig(pack(one_repeat(), true, None), 1);
    r.level(3);
    let q = r.smash_queue(0, 0, 1, false, &[FAR], 60).expect("queued");
    let due = q.entries[0].due;
    let mut dropped_at = None;
    for _ in 0..40 {
        let before = st(&mut r.e).enemies[0].hp;
        r.place(&[INNER]);
        st(&mut r.e).enemies[0].hp = BIG;
        r.e.step(&[Input::default(); 3]);
        if st(&mut r.e).enemies[0].hp < before.min(BIG) && dropped_at.is_none() {
            dropped_at = Some(st(&mut r.e).tick);
        }
    }
    let at = dropped_at.expect("the repeat dealt");
    assert!(at >= due, "tick {at} before due {due}");
}

/// T16: two entries (30 and 50 ticks) queue in order.
#[test]
fn two_entries_queue_in_order() {
    let l = json!([
        [],
        [],
        [repeats_of(json!([
        { "after_ticks": 30, "repeat_pct": 10 }, { "after_ticks": 50, "repeat_pct": 20 }]))]
    ]);
    let mut r = rig(pack(l, true, None), 1);
    r.level(3);
    let q = r.smash_queue(0, 0, 1, false, &[FAR], 60).expect("queued");
    let got: Vec<(u32, u16)> = q
        .entries
        .iter()
        .map(|e| (e.due - e.queued, e.percent))
        .collect();
    assert_eq!(got, vec![(30, 10), (50, 20)]);
}

/// T17: at a full queue (`MAX_REPEATS_QUEUED`) the entry that does not fit and those behind it are
/// dropped and the queue never passes the bound.
#[test]
fn a_full_queue_drops_the_entries_that_do_not_fit() {
    let l = json!([
        [],
        [],
        [repeats_of(json!([
        { "after_ticks": 30, "repeat_pct": 10 }, { "after_ticks": 40, "repeat_pct": 20 },
        { "after_ticks": 50, "repeat_pct": 30 }]))]
    ]);
    let mut r = rig(pack(l, true, None), 1);
    r.level(3);
    let q = r.smash_queue(0, 0, 1, false, &[FAR], 60).expect("queued");
    let model = q.entries[0];
    let s = st(&mut r.e);
    s.repeats.clear();
    for _ in 0..crate::limits::MAX_REPEATS_QUEUED - 1 {
        s.repeats.push(Repeat {
            due: s.tick + 1000,
            ..model
        });
    }
    let mut r2 = r;
    r2.idle(30);
    r2.level(3);
    let len = st(&mut r2.e).repeats.len();
    assert_eq!(len, crate::limits::MAX_REPEATS_QUEUED - 1);
    let mut seen = (0usize, 0u16);
    {
        // The queue is not empty from the start: run the press by hand.
        let c = &mut st(&mut r2.e).players[ME];
        c.combo.depth = 0;
        c.combo.path = 0;
        c.combo.window_left = 60;
        for k in 0..60 {
            r2.place(&[FAR]);
            let i = Input {
                smash: k == 0,
                ..Input::default()
            };
            r2.e.step(&[i, Input::default(), Input::default()]);
            let q = &st(&mut r2.e).repeats;
            if q.len() > seen.0 {
                seen = (q.len(), q.last().map_or(0, |e| e.percent));
            }
        }
    }
    assert_eq!(
        seen,
        (crate::limits::MAX_REPEATS_QUEUED, 10),
        "the first entry fit, the two behind it were dropped"
    );
}

/// T18: `min_charge_level 2` on a 3-level charge: released at 1 queues none, at 2 and 3 queues it;
/// a tap (level 0) queues none; an entry with no minimum always queues.
#[test]
fn the_minimum_charge_level_gates_the_entry() {
    let l = json!([
        [],
        [],
        [repeats_of(json!([
        { "after_ticks": 20, "repeat_pct": 60, "min_charge_level": 2 }]))]
    ]);
    let queued = |hold: u32| {
        let mut r = rig(
            pack_full(l.clone(), true, None, None, &[charge_smashes()]),
            1,
        );
        r.level(3);
        r.smash_queue(0, 0, hold, false, &[FAR], 140).is_some()
    };
    assert!(!queued(1), "a tap: level 0");
    assert!(!queued(15), "level 1");
    assert!(queued(25), "level 2");
    assert!(queued(35), "level 3");
    let any = json!([
        [],
        [],
        [repeats_of(json!([{ "after_ticks": 20, "repeat_pct": 60 }]))]
    ]);
    let mut r = rig(pack_full(any, true, None, None, &[charge_smashes()]), 1);
    r.level(3);
    assert!(
        r.smash_queue(0, 0, 1, false, &[FAR], 140).is_some(),
        "no minimum"
    );
}

/// T19: a normal step, the full-gauge attack, the dash branch and a held smash queue none.
#[test]
fn only_a_plain_smash_step_queues() {
    let mk = || {
        let mut r = rig(pack(one_repeat(), true, None), 1);
        r.level(3);
        r
    };
    let mut r = mk();
    let a = Input {
        main: true,
        ..Input::default()
    };
    for k in 0..60 {
        r.place(&[FAR]);
        let i = if k == 0 { a } else { Input::default() };
        r.e.step(&[i, Input::default(), Input::default()]);
        assert!(st(&mut r.e).repeats.is_empty(), "a normal step");
    }
    let mut r = mk();
    assert!(
        r.smash_queue(0, 0, 1, true, &[FAR], 60).is_none(),
        "the full-gauge attack"
    );
    // The Sword's dash branch has no smash step, so none can be pressed there; the rule's
    // `!combo.dash` guard is read, not played.
    let held = json!({ "type": "replace_step", "step": "smashes",
        "grant": { "hold": { "loop": json!({ "inline": [
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9_000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } }] }), "release": slash(9_000), "max_ticks": 30 } } });
    let mut r = rig(pack_full(one_repeat(), true, None, None, &[held]), 1);
    r.level(3);
    assert!(
        r.smash_queue(0, 0, 10, false, &[FAR], 80).is_none(),
        "a held smash"
    );
}

/// T20: a style's own repeat bleed and range rider reach its repeats and not the spirit's.
#[test]
fn the_style_riders_do_not_reach_the_smash_repeat() {
    let own = json!({ "type": "repeat", "step": "smashes", "anchor": "place",
                      "after_ticks": 10, "repeat_pct": 50 });
    let range = json!({ "type": "repeat_range_pct", "pct": 30 });
    let bleed = json!({ "type": "repeat_bleed", "stacks": 1, "duration_ticks": 60,
                        "damage": 5, "max_stacks": 3 });
    for (rider, is_range) in [(range, true), (bleed, false)] {
        let mut r = rig(
            pack_full(one_repeat(), true, None, None, &[own.clone(), rider]),
            1,
        );
        r.level(3);
        let q = r.smash_queue(0, 0, 1, false, &[FAR], 60).expect("queued");
        assert_eq!(q.entries.len(), 2, "the style's own, then the spirit's");
        let (mine, spirit) = (q.entries[0], q.entries[1]);
        if is_range {
            assert_eq!(mine.width_pct, q.width + 30);
        } else {
            assert_ne!(mine.bleed, 0);
        }
        assert_eq!((spirit.width_pct, spirit.bleed), (q.width, 0));
        assert_eq!(spirit.percent, 60);
    }
}

/// T21: a pack whose only repeat is a spirit's names the world flag; one with none does not.
#[test]
fn a_spirit_repeat_sets_the_worlds_repeat_flag() {
    let flag = |levels: Value| {
        let mut r = rig(pack(levels, true, None), 1);
        match r.e.run_mut() {
            Run::V2 { world, .. } => world.has_repeat,
            Run::V1 { .. } => panic!("the live rules"),
        }
    };
    assert!(flag(one_repeat()));
    assert!(!flag(json!([[], [], []])));
}

// ---- T22 to T27: repeat_size_stack ----

fn place_own(after: u32) -> Value {
    json!({ "type": "repeat", "step": "smashes", "anchor": "place",
            "after_ticks": after, "repeat_pct": 50 })
}

fn rider() -> Value {
    json!({ "type": "repeat_size_stack" })
}

/// A spirit level 3 naming one smash repeat `after` ticks after the smash.
fn spirit_after(after: u32) -> Value {
    json!([
        [],
        [],
        [repeats_of(
            json!([{ "after_ticks": after, "repeat_pct": 40 }])
        )]
    ])
}

/// The rider's rig: the style's place repeat (10 ticks) and the rider, the spirit at level 3.
fn rider_rig(levels: Value, foes: u32) -> Rig {
    let mut r = rig(
        pack_full(levels, true, None, None, &[place_own(10), rider()]),
        foes,
    );
    r.level(3);
    r
}

impl Rig {
    /// Where, along the queued entry's facing from its place, a foe stands in the box's inner half
    /// and in its outer half: `(inner, outer)` points, from a scan of the real widened box.
    fn spots(&mut self, e: &Repeat) -> (Point, Point) {
        let Run::V2 { world, state } = self.e.run_mut() else {
            panic!("the live rules");
        };
        let RepeatAnchor::Place { at, facing } = e.anchor else {
            panic!("a place entry");
        };
        let h =
            crate::sim::attacks::widened_box(world, e.attack, usize::from(e.phase), e.width_pct)
                .expect("a box");
        let area = crate::sim::hit_boxes::area_of(&h, at, facing);
        let radius = world.defs.agent(state.enemies[0].def).radius.0;
        let scale = i64::from(crate::trig::SCALE);
        let at_px = |px: i32| Point {
            x: Fx(at.x.0
                + i32::try_from(i64::from(facing.x) * i64::from(Fx::px(px).0) / scale).unwrap()),
            y: Fx(at.y.0
                + i32::try_from(i64::from(facing.y) * i64::from(Fx::px(px).0) / scale).unwrap()),
        };
        let (mut inner, mut outer) = (None, None);
        for px in 0..900 {
            let p = at_px(px);
            if !area.covers(p, radius) {
                continue;
            }
            if crate::sim::hit_boxes::outer_half(&h, at, p) {
                outer = Some(p);
            } else {
                inner = Some(p);
            }
        }
        (inner.expect("an inner spot"), outer.expect("an outer spot"))
    }

    /// Stands foe `i` at `p`, alive.
    fn put(&mut self, i: usize, p: Point) {
        let f = &mut st(&mut self.e).enemies[i];
        f.hp = BIG;
        f.at = p;
    }

    /// A smash with every foe far; the queued entries.
    fn throw(&mut self) -> Queued {
        self.smash_queue(0, 0, 1, false, &[FAR; 8], 60)
            .expect("queued")
    }

    /// Runs until `done` ticks after the first entry is due with the foes at `spots`; the stacks
    /// after each tick.
    fn run_to_due(&mut self, due: u32, extra: u32, spots: &[Point]) -> Vec<(u8, u16)> {
        let mut out = Vec::new();
        while st(&mut self.e).tick < due + extra {
            for (i, p) in spots.iter().enumerate() {
                self.put(i, *p);
            }
            st(&mut self.e).players[ME].hp = 1_000;
            self.e.step(&[Input::default(); 3]);
            out.push(self.stacks());
        }
        out
    }
}

/// T22: a repeat that hits the outer half adds one stack `(1, 300)`; one that hits only the inner
/// half adds none.
#[test]
fn a_repeat_in_the_outer_half_adds_one_stack() {
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    let (inner, outer) = r.spots(&q.entries[0]);
    let t = r.run_to_due(q.entries[0].due, 3, &[outer]);
    assert_eq!(t.last().map(|x| x.0), Some(1), "{t:?}");
    assert!(t.contains(&(1, 300)), "{t:?}");
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    let (inner2, _) = r.spots(&q.entries[0]);
    assert_eq!(inner, inner2);
    let t = r.run_to_due(q.entries[0].due, 3, &[inner]);
    assert!(t.iter().all(|x| x.0 == 0), "inner half: {t:?}");
}

/// The rider's gain is pushed as a repeat's, one stack higher, held at the cap, and an inner-half
/// repeat pushes none.
#[test]
fn an_outer_repeat_names_a_repeat_as_its_source() {
    use crate::event::SizeStackSource;
    let gains = |r: &mut Rig, due: u32, spot: Point| {
        let mut out = Vec::new();
        while st(&mut r.e).tick < due + 3 {
            r.put(0, spot);
            st(&mut r.e).players[ME].hp = 1_000;
            r.e.step(&[Input::default(); 3]);
            out.extend(
                r.e.events()
                    .iter()
                    .filter(|e| matches!(e, DomainEvent::SizeStacksGained { .. }))
                    .cloned(),
            );
        }
        out
    };
    let want = |stacks| DomainEvent::SizeStacksGained {
        player: ME,
        source: SizeStackSource::Repeat,
        stacks,
        ticks: 300,
    };
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    let (inner, outer) = r.spots(&q.entries[0]);
    assert_eq!(gains(&mut r, q.entries[0].due, outer), vec![want(1)]);
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    assert!(
        gains(&mut r, q.entries[0].due, inner).is_empty(),
        "inner half"
    );
    // Held at the cap: 3 of 3 pushes one more, with the cap.
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.size_stacks = 3;
        c.size_ticks = 50;
    }
    assert_eq!(gains(&mut r, q.entries[0].due, outer), vec![want(3)]);
}

/// T23: once a throw: two entries of one throw (one due the same tick, one later) add one stack;
/// a second throw after the first finished adds its own.
#[test]
fn a_throw_gives_one_stack_whatever_its_entries() {
    for later in [10, 25] {
        let mut r = rider_rig(spirit_after(later), 1);
        let q = r.throw();
        assert_eq!(q.entries.len(), 2);
        assert_eq!(q.entries[0].queued, q.entries[1].queued, "one throw");
        let (_, outer) = r.spots(&q.entries[0]);
        let t = r.run_to_due(q.entries[1].due, 4, &[outer]);
        assert_eq!(t.iter().map(|x| x.0).max(), Some(1), "after {later}: {t:?}");
        assert_eq!(st(&mut r.e).repeats.len(), 0, "both dealt");
    }
    // A second throw once the first is done gives its own stack.
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    let (_, outer) = r.spots(&q.entries[0]);
    r.run_to_due(q.entries[0].due, 3, &[outer]);
    assert_eq!(r.stacks().0, 1);
    r.idle(10);
    let q = r.throw();
    let t = r.run_to_due(q.entries[0].due, 3, &[outer]);
    assert_eq!(t.last().map(|x| x.0), Some(2), "its own: {t:?}");
}

/// T24: five foes in the outer half of one entry: one stack; a foe already down adds none.
#[test]
fn many_foes_in_the_outer_half_still_give_one_stack() {
    let mut r = rider_rig(json!([[], [], []]), 5);
    let q = r.throw();
    let (_, outer) = r.spots(&q.entries[0]);
    let t = r.run_to_due(q.entries[0].due, 3, &[outer; 5]);
    assert_eq!(t.iter().map(|x| x.0).max(), Some(1), "{t:?}");
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    let (_, outer) = r.spots(&q.entries[0]);
    // A foe at 0 hp is no hit: its spot is refreshed alive by `put`, so keep it down by hand.
    let mut got = Vec::new();
    while st(&mut r.e).tick < q.entries[0].due + 3 {
        // The sim sweeps a foe at 0 hp away, so it is put down again each tick while it stands.
        if let Some(f) = st(&mut r.e).enemies.get_mut(0) {
            f.hp = 0;
            f.at = outer;
        }
        r.e.step(&[Input::default(); 3]);
        got.push(r.stacks().0);
    }
    assert!(got.iter().all(|&n| n == 0), "a downed foe: {got:?}");
}

/// T25: at the cap the count stays and the timer restarts; 2 of 3 becomes 3.
#[test]
fn the_rider_stops_at_the_cap_and_restarts_the_timer() {
    let mut r = rider_rig(json!([[], [], []]), 1);
    let q = r.throw();
    let (_, outer) = r.spots(&q.entries[0]);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.size_stacks = 2;
        c.size_ticks = 50;
    }
    let t = r.run_to_due(q.entries[0].due, 2, &[outer]);
    assert!(t.contains(&(3, 300)), "2 of 3 becomes 3: {t:?}");
    r.idle(10);
    let q = r.throw();
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.size_stacks = 3;
        c.size_ticks = 50;
    }
    let t = r.run_to_due(q.entries[0].due, 2, &[outer]);
    assert!(
        t.contains(&(3, 300)),
        "held at the cap, timer restarted: {t:?}"
    );
}

/// T27: two engines with the rider, a smash repeat and a surge hash alike on every tick.
#[test]
fn the_rider_is_deterministic() {
    let run = || {
        let mut r = rider_rig(spirit_after(20), 1);
        let q = r.throw();
        let (_, outer) = r.spots(&q.entries[0]);
        let mut hashes = Vec::new();
        while st(&mut r.e).tick < q.entries[0].due + 40 {
            r.put(0, outer);
            r.e.step(&[Input::default(); 3]);
            hashes.push(r.e.state_hash());
        }
        hashes
    };
    assert_eq!(run(), run());
}

// ---- T15 (party) and T27 (savepoint) ----

fn slot_idx(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

/// T15: three players: player 1's surge fires player 1's runes only; the other two, at level 0,
/// owe nothing and their runes stay unfired.
#[test]
fn a_surge_fires_its_own_players_runes_only() {
    let levels = json!([[], [], [surge(json!([["main"]]))]]);
    let mut r = rig_party(pack(levels, true, None), 1, 3);
    for i in 0..3 {
        r.hold(i, &[(Rune::Explosion, COOLING)]);
    }
    let one = slot_idx(1);
    {
        let c = &mut st(&mut r.e).players[one].combat;
        c.spirit_level = 3;
        c.spirit_decay = u16::try_from(DECAY).unwrap();
    }
    let mut started = [0u32; 3];
    let mut before = [0usize; 3];
    for k in 0..40 {
        let s = st(&mut r.e);
        let (at, facing) = (s.players[one].at, s.players[one].facing);
        let scale = i64::from(crate::trig::SCALE);
        let along = i64::from(Fx::px(INNER).0);
        let f = &mut s.enemies[0];
        f.hp = BIG;
        f.at = Point {
            x: Fx(at.x.0 + i32::try_from(i64::from(facing.x) * along / scale).unwrap()),
            y: Fx(at.y.0 + i32::try_from(i64::from(facing.y) * along / scale).unwrap()),
        };
        let press = Input {
            main: k == 0,
            ..Input::default()
        };
        r.e.step(&[press, press, press]);
        let s = st(&mut r.e);
        for i in 0..3u8 {
            let id = s.players.id(slot_idx(i));
            let now = s
                .runs
                .iter()
                .filter(|x| x.owner == id && x.slot >= FIRST_SLOT)
                .count();
            started[usize::from(i)] +=
                u32::try_from(now.saturating_sub(before[usize::from(i)])).unwrap();
            before[usize::from(i)] = now;
        }
    }
    assert_eq!(started, [0, 1, 0], "only player 1's runes fired");
}

/// T27: a savepoint taken mid-throw after one stack, restored over a fresh state, gives no second
/// stack for the same throw (`stack_given` round trips through the codec).
#[test]
fn a_restored_throw_gives_no_second_stack() {
    use crate::savepoint::Reader;
    use crate::savepoint::testing::to_bytes;
    let run = |restore: bool| {
        let mut r = rider_rig(spirit_after(25), 1);
        let q = r.throw();
        assert_eq!(q.entries.len(), 2);
        let (_, outer) = r.spots(&q.entries[0]);
        // Until the first entry (10 ticks) has given its stack and the later one still waits.
        while st(&mut r.e).tick < q.entries[0].due + 2 {
            r.put(0, outer);
            r.e.step(&[Input::default(); 3]);
        }
        assert_eq!(r.stacks().0, 1);
        let waiting: Vec<u8> = st(&mut r.e).repeats.iter().map(|e| e.stack_given).collect();
        assert_eq!(waiting, vec![1], "the later entry is marked");
        if restore {
            let s = st(&mut r.e);
            let bytes = to_bytes(s);
            let fresh = s.clone();
            let mut rd = Reader::new(&bytes);
            let back = State::decode_over(&mut rd, &fresh).expect("decodes");
            rd.finish().expect("all read");
            *s = back;
            let waiting: Vec<u8> = st(&mut r.e).repeats.iter().map(|e| e.stack_given).collect();
            assert_eq!(waiting, vec![1], "stack_given round trips");
        }
        let t = r.run_to_due(q.entries[1].due, 4, &[outer]);
        t.iter().map(|x| x.0).max().unwrap_or(0)
    };
    assert_eq!(run(false), 1);
    assert_eq!(run(true), 1, "the restored throw gives no second stack");
}

// ---- the downed owner (T19, T25) ----

/// T19: a downed owner queues none: in a party of two, player 0 goes down mid-step and its smash
/// queues no spirit repeat, where the same smash with the owner up queues one.
#[test]
fn a_downed_owner_queues_no_smash_repeat() {
    let queued = |down: bool| {
        let mut r = rig_party(pack(one_repeat(), true, None), 1, 2);
        r.level(3);
        let mut any = false;
        for k in 0..60 {
            r.place(&[FAR]);
            if down && k == 2 {
                st(&mut r.e).players[ME].hp = 0;
            }
            let i = Input {
                smash: k == 0,
                ..Input::default()
            };
            r.e.step(&[i, Input::default(), Input::default()]);
            any |= !st(&mut r.e).repeats.is_empty();
        }
        any
    };
    assert!(queued(false), "the owner up queues one");
    assert!(!queued(true), "the owner downed queues none");
}

/// T25: a downed owner's queued repeat still deals and adds no stack: the owner is up when it
/// queues and is downed (0 hp, not out) before it is due; the foe in the outer half is hit, and
/// the stacks stay 0.
#[test]
fn a_downed_owners_repeat_deals_and_adds_no_stack() {
    let mut r = rig_party(
        pack_full(
            json!([[], [], []]),
            true,
            None,
            None,
            &[place_own(10), rider()],
        ),
        1,
        2,
    );
    r.level(3);
    let q = r.throw();
    let (_, outer) = r.spots(&q.entries[0]);
    st(&mut r.e).players[ME].hp = 0;
    let mut hit = false;
    let mut most = 0;
    while st(&mut r.e).tick < q.entries[0].due + 3 {
        let f = &mut st(&mut r.e).enemies[0];
        f.hp = BIG;
        f.at = outer;
        r.e.step(&[Input::default(); 3]);
        hit |= st(&mut r.e).enemies[0].hp < BIG;
        most = most.max(r.stacks().0);
        assert!(
            st(&mut r.e).players[ME].is_downed(),
            "still downed, not out"
        );
    }
    assert!(hit, "the repeat dealt");
    assert_eq!(most, 0, "and added no stack");
}

// ---- repeat_poise on the spirit's repeat ----

/// A repeat kind on a step the test never presses: it only lets `repeat_poise` close.
fn idle_repeat() -> Value {
    json!({ "type": "repeat", "step": "normals", "after_ticks": 10, "repeat_pct": 50,
            "anchor": "hit_list" })
}

/// How many flinches the spirit's smash repeat (level 3, 60 percent after 20 ticks, on the
/// foe's spot) makes on a foe of poise 150 when the style also names `extra`: the smash's own
/// hit deals the rules' 100 poise, so only a repeat's `repeat_poise` can reach 150.
fn spirit_flinches(extra: &[Value]) -> usize {
    let mut r = rig(pack_full(one_repeat(), true, None, None, extra), 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let def = state.enemies[0].def;
    let w = std::sync::Arc::make_mut(world);
    w.tuning.flinch_ticks = 20;
    w.tuning.flinch_immune_ticks = 0;
    w.defs.agent_mut(def).poise = Some(150);
    r.level(3);
    let q = r.smash_queue(0, 0, 1, false, &[FAR], 60).expect("queued");
    assert!(matches!(q.entries[0].anchor, RepeatAnchor::Place { .. }));
    let mut flinches = 0;
    for _ in 0..40 {
        r.place(&[INNER]);
        r.e.step(&[Input::default(); 3]);
        flinches +=
            r.e.events()
                .iter()
                .filter(|e| {
                    matches!(e, crate::event::DomainEvent::StatusApplied { status, .. }
                    if *status == crate::sim::snapshot::FLINCH_ID.clone())
                })
                .count();
    }
    flinches
}

/// A spirit `smash_repeat` entry carries the owner's `repeat_poise` like a style's repeat.
#[test]
fn a_spirit_smash_repeat_entry_deals_the_poise() {
    let poise = json!({ "type": "repeat_poise", "poise_damage": 200 });
    assert_eq!(
        spirit_flinches(&[idle_repeat()]),
        0,
        "control: no kind, no flinch"
    );
    assert_eq!(spirit_flinches(&[idle_repeat(), poise]), 1);
}
