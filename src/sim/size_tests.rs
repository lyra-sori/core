//! The size stacks and the normal pull (ADR-SIM-9 points 3 to 5), and the step reset they rely
//! on. Like `gauge_fill_tests`, the tests patch the bundled pack's Sword and stand the enemies
//! ahead of the player at chosen distances. Every number is a test value.
//! "Stacks" is `(size_stacks, size_ticks)`.

use super::state::{PlayerIdx, State};
use crate::engine::{Engine, Run};
use crate::fixed::{Fx, Point};
use crate::id::EntityId;
use crate::input::Input;
use crate::limits::{STEP_FLAG_NORMAL_PULL, STEP_FLAG_STACK_GIVEN};
use crate::pack::Pack;
use crate::run_setup::RunSetup;
use serde_json::{Value, json};

const ME: PlayerIdx = PlayerIdx::SOLO;

const BIG: u32 = 1_000_000_000;
/// Ahead of the arc's centre (8 px out) and of its widened centre (up to 12 px), so a widened
/// arc still covers it.
const INNER: i32 = 20;
const FAR: i32 = -1;

/// The test pack: the Sword's base tree with `size_stacks` (`pct_per_stack`, `max_stacks`,
/// `ticks`) unless none, and the first style's gauge and spirit stripped (`has_gauge` and
/// `has_spirit` off for the whole pack) or, with `pull`, a gauge and a spirit whose level 2 names
/// `normal_pull` (8 px over 6 ticks) and level 3's, when `second_pull`, 12 px.
#[derive(Clone, Copy)]
struct Cfg {
    stacks: Option<(u32, u32, u32)>,
    pull: bool,
    second_pull: bool,
}

const STACKS: Cfg = Cfg {
    stacks: Some((20, 3, 300)),
    pull: false,
    second_pull: false,
};

fn pack(cfg: Cfg) -> Pack {
    let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
    strip(&mut v["expertise"]);
    if let Some((pct, max, ticks)) = cfg.stacks {
        let w = v["weapons"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["id"] == "giant_sword")
            .expect("the Sword");
        w["trees"][0]["weapon"]["size_stacks"] =
            json!({ "pct_per_stack": pct, "max_stacks": max, "ticks": ticks });
    }
    if cfg.pull {
        let w = v["expertise"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["weapon"] == "giant_sword")
            .expect("the Sword's expertise");
        let mut levels = vec![
            json!([]),
            json!([{ "type": "normal_pull", "distance": 8 * 256, "ticks": 6 }]),
            json!([]),
        ];
        if cfg.second_pull {
            levels[2] = json!([{ "type": "normal_pull", "distance": 12 * 256, "ticks": 6 }]);
        }
        w["styles"][0]["kinds"] = json!([
            { "type": "gauge", "max": 100, "per_step": 10, "step_cap": 20,
              "spend": { "type": "full_smash", "attack": { "inline": [
                  { "kind": "wind_up", "ticks": 1 },
                  { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
                    "hit_box": { "type": "circle", "radius": 12000,
                                 "offset": { "forward": 0, "right": 0 } } },
                  { "kind": "recovery", "ticks": 6 }] } } },
            { "type": "spirit", "decay_ticks": 1200, "levels": levels }
        ]);
    }
    Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the test pack")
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

fn st(e: &mut Engine) -> &mut State {
    match e.run_mut() {
        Run::V2 { state, .. } => state,
        Run::V1 { .. } => panic!("the live rules"),
    }
}

struct Rig {
    e: Engine,
}

fn rig(cfg: Cfg, foes: u32) -> Rig {
    let pack = pack(cfg);
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_122,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), 1).expect("a run");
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
    let p = &mut s.players[ME];
    p.hp = 1_000;
    p.max_hp = 1_000;
    p.invulnerable = 0;
    if let Some(g) = s.players.career_mut(ME).expertise.as_mut() {
        g.style = Some(0);
    }
    Rig { e }
}

impl Rig {
    /// Stands foe `i` `layout[i]` pixels ahead of the player (`FAR`: out of every reach).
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

    fn stacks(&mut self) -> (u8, u16) {
        let c = &st(&mut self.e).players[ME].combat;
        (c.size_stacks, c.size_ticks)
    }

    /// One press (`smash`: B, else A), then `ticks` ticks in all with every foe at `px`; the
    /// stacks and flags after each tick.
    fn step(&mut self, smash: bool, px: &[i32], ticks: u32) -> Vec<((u8, u16), u8)> {
        self.step_placed(smash, px, ticks, ticks)
    }

    /// As `step`, but the foes are laid out only on the first `placed` ticks and move freely
    /// after, so a pull's move order shows.
    fn step_placed(
        &mut self,
        smash: bool,
        px: &[i32],
        placed: u32,
        ticks: u32,
    ) -> Vec<((u8, u16), u8)> {
        let mut out = Vec::new();
        for k in 0..ticks {
            if k < placed {
                self.place(px);
            }
            let i = Input {
                main: k == 0 && !smash,
                smash: k == 0 && smash,
                ..Input::default()
            };
            self.e.step(&[i, Input::default(), Input::default()]);
            let flags = st(&mut self.e).players[ME].combat.step_flags;
            out.push((self.stacks(), flags));
        }
        out
    }

    fn idle(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.e.step(&[Input::default(); 3]);
        }
    }
}

/// The first tick of `t` that holds `n` stacks, with its timer.
fn landing(t: &[((u8, u16), u8)], n: u8) -> Option<usize> {
    t.iter().position(|x| x.0.0 == n)
}

// ---- T3a: the step reset needs no gauge ----

/// A style with no gauge still starts every step with the per-step state cleared: a hand-set
/// flag and owed rune fire are gone at the next step's start (the reset was behind `has_gauge`).
#[test]
fn a_step_start_clears_the_step_state_without_a_gauge() {
    let mut r = rig(STACKS, 1);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.step_flags = 1;
        c.rune_fire_owed = 1;
        c.gauge_step_fill = 5;
    }
    r.step(true, &[FAR], 1);
    let c = &st(&mut r.e).players[ME].combat;
    assert_eq!(
        (c.step_flags, c.rune_fire_owed, c.gauge_step_fill),
        (0, 0, 0)
    );
}

// ---- T1: the add ----

/// A smash step that lands gives one stack at its first hit, whatever the number of targets,
/// and the step's flag says so.
#[test]
fn a_landed_smash_gives_one_stack_with_the_timer_and_the_flag() {
    for foes in [1u32, 5] {
        let mut r = rig(STACKS, foes);
        let t = r.step(true, &vec![INNER; foes as usize], 40);
        let at = landing(&t, 1).expect("a stack was added");
        assert_eq!(t[at], ((1, 300), STEP_FLAG_STACK_GIVEN), "{foes} foes");
        assert!(t.iter().all(|x| x.0.0 <= 1), "once, not per enemy");
    }
}

/// A smash that hits nothing and a normal step that hits give none.
#[test]
fn a_miss_and_a_normal_step_give_no_stack() {
    let mut r = rig(STACKS, 1);
    assert_eq!(r.step(true, &[FAR], 40).last().unwrap().0, (0, 0));
    assert_eq!(r.step(false, &[INNER], 40).last().unwrap().0, (0, 0));
    assert_eq!(st(&mut r.e).players[ME].combat.step_flags, 0);
}

/// Each smash step gives one: 1, 2, 3, then at the cap the count holds and the timer restarts.
#[test]
fn smashes_stack_to_the_cap_and_the_timer_restarts_there() {
    let mut r = rig(STACKS, 1);
    for n in 1..=3u8 {
        let t = r.step(true, &[INNER], 40);
        assert_eq!(t[landing(&t, n).expect("a stack")].0, (n, 300));
        r.step(false, &[FAR], 40);
    }
    let t = r.step(true, &[INNER], 40);
    let first_hit = t.iter().position(|x| x.1 & STEP_FLAG_STACK_GIVEN != 0);
    let at = first_hit.expect("the cap smash still marks the step");
    assert_eq!(t[at].0, (3, 300), "held at 3, the timer back to 300");
}

/// A pack that names no size stacks never gets a count.
#[test]
fn a_pack_with_no_size_stacks_never_gets_a_count() {
    let mut r = rig(
        Cfg {
            stacks: None,
            ..STACKS
        },
        1,
    );
    let t = r.step(true, &[INNER], 40);
    assert!(t.iter().all(|x| x.0 == (0, 0) && x.1 == 0));
}

// ---- T2: the timer ----

/// The stacks end together: held `ticks - 1` ticks after the landing, gone `ticks` ticks after.
#[test]
fn the_stacks_end_together_when_the_timer_runs_out() {
    let mut r = rig(STACKS, 1);
    r.step(true, &[INNER], 40);
    r.step(false, &[FAR], 40);
    let t = r.step(true, &[INNER], 40);
    assert_eq!(t[landing(&t, 2).expect("a second stack")].0, (2, 300));
    let left = r.stacks().1;
    r.idle(u32::from(left) - 1);
    assert_eq!(r.stacks(), (2, 1));
    r.idle(1);
    assert_eq!(r.stacks(), (0, 0));
}

// ---- T3: the once-per-step bit resets without a gauge ----

/// With no gauge in the pack, smash, A, smash gives two stacks: the bit is cleared at each step.
#[test]
fn a_gaugeless_pack_gives_a_stack_per_smash_step() {
    let mut r = rig(STACKS, 1);
    r.step(true, &[INNER], 40);
    r.step(false, &[FAR], 40);
    r.step(true, &[INNER], 40);
    assert_eq!(r.stacks().0, 2);
}

// ---- T4: the widening ----

/// The width of the combo run now in flight.
fn combo_width(e: &mut Engine) -> Option<u32> {
    let s = st(e);
    let me = s.players.id(ME);
    s.runs
        .iter()
        .find(|r| r.slot == 0 && r.owner == me)
        .map(|r| r.width_pct)
}

/// Every combo press starts as wide as the stacks held: 0 with none, 20 a stack; a step in
/// flight keeps the width it started with when a stack lands.
#[test]
fn a_combo_step_starts_as_wide_as_the_stacks_it_finds() {
    let mut r = rig(STACKS, 1);
    r.step(false, &[FAR], 1);
    assert_eq!(combo_width(&mut r.e), Some(0), "no stack, no width");
    r.step(false, &[FAR], 40);
    r.step(true, &[INNER], 40);
    assert_eq!(r.stacks().0, 1);
    r.step(false, &[FAR], 1);
    assert_eq!(combo_width(&mut r.e), Some(20), "an A step after one stack");
    r.step(false, &[FAR], 40);
    r.step(true, &[FAR], 1);
    assert_eq!(combo_width(&mut r.e), Some(20), "a smash step too");
}

// ---- T7: the normal pull ----

const PULL: Cfg = Cfg {
    stacks: None,
    pull: true,
    second_pull: false,
};

fn at_level(r: &mut Rig, level: u8) {
    let c = &mut st(&mut r.e).players[ME].combat;
    c.spirit_level = level;
    c.spirit_decay = 1200;
}

fn gap(r: &mut Rig) -> i64 {
    let s = st(&mut r.e);
    let (p, e) = (s.players[ME].at, s.enemies[0].at);
    let (dx, dy) = (i64::from(e.x.0 - p.x.0), i64::from(e.y.0 - p.y.0));
    (dx * dx + dy * dy).isqrt()
}

/// At spirit level 2 a normal step starts with the pull bit and its hit draws a regular enemy
/// closer than the same hit one level lower does; there the bit stays clear.
#[test]
fn a_normal_step_pulls_at_the_level_that_names_it() {
    let at = 24;
    let mut pulled = rig(PULL, 1);
    at_level(&mut pulled, 2);
    let t = pulled.step_placed(false, &[at], 5, 40);
    assert_eq!(t[0].1 & STEP_FLAG_NORMAL_PULL, STEP_FLAG_NORMAL_PULL);
    let mut plain = rig(PULL, 1);
    at_level(&mut plain, 1);
    let t = plain.step_placed(false, &[at], 5, 40);
    assert_eq!(t[0].1 & STEP_FLAG_NORMAL_PULL, 0);
    assert!(gap(&mut pulled) < gap(&mut plain));
}

/// A level that decays in the middle of the step does not stop its pull, and the next step
/// re-reads the level.
#[test]
fn a_decayed_level_keeps_the_stamped_step_pulling_and_the_next_step_rereads() {
    let mut r = rig(PULL, 1);
    at_level(&mut r, 2);
    r.step(false, &[FAR], 1);
    at_level(&mut r, 0);
    let flags = st(&mut r.e).players[ME].combat.step_flags;
    assert_eq!(flags & STEP_FLAG_NORMAL_PULL, STEP_FLAG_NORMAL_PULL, "kept");
    r.step(false, &[FAR], 40);
    let t = r.step(false, &[FAR], 1);
    assert_eq!(
        t[0].1 & STEP_FLAG_NORMAL_PULL,
        0,
        "the next step re-reads 0"
    );
}

/// A smash step never takes the pull bit.
#[test]
fn a_smash_step_never_takes_the_pull_bit() {
    let mut r = rig(PULL, 1);
    at_level(&mut r, 2);
    let t = r.step(true, &[INNER], 40);
    assert!(t.iter().all(|x| x.1 & STEP_FLAG_NORMAL_PULL == 0));
}

/// The pull's numbers: the current level's own entry, else the lowest entry that names one (a
/// step that decayed never pulls harder than the player earned); none when no level names it.
#[test]
fn the_pull_numbers_are_the_levels_or_the_lowest_entry() {
    use super::state::Pull;
    use super::world::{SpiritFx, SpiritGrant};
    let pull = |d| {
        Some(Pull {
            distance: d,
            ticks: 6,
        })
    };
    let fx = |normal_pull| SpiritFx {
        normal_pull,
        ..SpiritFx::default()
    };
    let g = SpiritGrant {
        decay_ticks: 100,
        levels: vec![fx(None), fx(pull(8)), fx(pull(12))],
    };
    assert_eq!(g.normal_pull_at(3), pull(12));
    assert_eq!(g.normal_pull_at(2), pull(8));
    assert_eq!(g.normal_pull_at(1), pull(8), "decayed: the lowest entry");
    assert_eq!(g.normal_pull_at(0), pull(8));
    let none = SpiritGrant {
        decay_ticks: 100,
        levels: vec![fx(None)],
    };
    assert_eq!(none.normal_pull_at(1), None);
}
