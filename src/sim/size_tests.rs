//! The size stacks and the normal pull (ADR-SIM-9 points 3 to 5), and the step reset they rely
//! on. Like `gauge_fill_tests`, the tests patch the bundled pack's Sword and stand the enemies
//! ahead of the player at chosen distances. Every number is a test value.
//! "Stacks" is `(size_stacks, size_ticks)`.

use super::state::{PlayerIdx, State};
use crate::engine::{Engine, Run};
use crate::event::{DomainEvent, SizeStackSource};
use crate::fixed::{Fx, Point};
use crate::id::EntityId;
use crate::input::Input;
use crate::limits::{STEP_FLAG_NORMAL_PULL, STEP_FLAG_STACK_GIVEN};
use crate::pack::Pack;
use crate::run_setup::RunSetup;
use serde_json::{Value, json};

const ME: PlayerIdx = PlayerIdx::SOLO;

fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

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
    /// A `repeat` on the first step (30 ticks later, half the damage, on the hit list).
    repeat: bool,
    /// A lingering area on the first step's active phase, wide enough to reach past the step.
    zone: bool,
    /// The smash is a Yo-Yo throw built from today's fields: a circle 96 px out, radius 36 px,
    /// an out phase and a back phase.
    throw: bool,
}

const STACKS: Cfg = Cfg {
    stacks: Some((20, 3, 300)),
    pull: false,
    second_pull: false,
    repeat: false,
    zone: false,
    throw: false,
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
    if cfg.throw {
        let w = v["weapons"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["id"] == "giant_sword")
            .expect("the Sword");
        let phase = || {
            json!({ "kind": "active", "ticks": 2, "type": "strike", "damage": 1000,
                "hit_box": { "type": "circle", "radius": 36 * 256,
                             "offset": { "forward": 96 * 256, "right": 0 } } })
        };
        w["trees"][0]["weapon"]["combo"]["smash"]["attack"] = json!({ "inline": [
            { "kind": "wind_up", "ticks": 2 }, phase(), phase(), { "kind": "recovery", "ticks": 6 }
        ] });
    }
    if cfg.zone {
        let w = v["weapons"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["id"] == "giant_sword")
            .expect("the Sword");
        w["trees"][0]["weapon"]["combo"]["main"]["attack"] = json!({ "inline": [
            { "kind": "wind_up", "ticks": 4 },
            { "kind": "active", "ticks": 3, "type": "slash",
              "hit_box": { "type": "arc", "radius": 8192, "half_angle": 15360,
                           "offset": { "forward": 2048, "right": 0 } },
              "linger": { "anchor": "place", "ticks": 120, "rate_ticks": 5,
                          "shape": { "type": "circle", "radius": 38_400 }, "damage_pct": 30 } },
            { "kind": "recovery", "ticks": 10 }
        ] });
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
        if cfg.repeat {
            w["styles"][0]["kinds"].as_array_mut().unwrap().push(json!({
                "type": "repeat", "step": ["main"], "after_ticks": 30, "repeat_pct": 50,
                "anchor": "hit_list", "proc_pct": 100 }));
        }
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
    rig_n(cfg, foes, 1)
}

fn rig_n(cfg: Cfg, foes: u32, players: u8) -> Rig {
    let pack = pack(cfg);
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
    for i in 0..foes {
        let mut f = model.clone();
        f.id = EntityId(s.next_id + i);
        f.hp = BIG;
        f.max_hp = BIG;
        s.enemies.push(f);
    }
    s.next_id += foes;
    for i in 0..players {
        let me = slot(i);
        let p = &mut s.players[me];
        p.hp = 1_000;
        p.max_hp = 1_000;
        p.invulnerable = 0;
        if let Some(g) = s.players.career_mut(me).expertise.as_mut() {
            g.style = Some(0);
            // The level the style pick needs, so a savepoint of this state decodes.
            g.level = 10;
        }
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
    fn step(&mut self, smash: bool, px: &[i32], ticks: u32) -> Vec<((u8, u16), u16)> {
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
    ) -> Vec<((u8, u16), u16)> {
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

    /// As `step`, the size-stack gains pushed on each tick, as `(tick index, gain)`.
    fn gains(&mut self, smash: bool, px: &[i32], ticks: u32) -> Vec<(u32, DomainEvent)> {
        let mut out = Vec::new();
        for k in 0..ticks {
            self.place(px);
            let i = Input {
                main: k == 0 && !smash,
                smash: k == 0 && smash,
                ..Input::default()
            };
            self.e.step(&[i, Input::default(), Input::default()]);
            out.extend(
                self.e
                    .events()
                    .iter()
                    .filter(|e| matches!(e, DomainEvent::SizeStacksGained { .. }))
                    .map(|e| (k, e.clone())),
            );
        }
        out
    }
}

/// The first tick of `t` that holds `n` stacks, with its timer.
fn landing(t: &[((u8, u16), u16)], n: u8) -> Option<usize> {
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
    repeat: false,
    zone: false,
    throw: false,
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
        raise_per_smash: 1,
    };
    assert_eq!(g.normal_pull_at(3), pull(12));
    assert_eq!(g.normal_pull_at(2), pull(8));
    assert_eq!(g.normal_pull_at(1), pull(8), "decayed: the lowest entry");
    assert_eq!(g.normal_pull_at(0), pull(8));
    let none = SpiritGrant {
        decay_ticks: 100,
        levels: vec![fx(None)],
        raise_per_smash: 1,
    };
    assert_eq!(none.normal_pull_at(1), None);
}

// ---- T7 (the rest): who the pull does not reach ----

use super::state::{EliteState, HeldRune, PartState, Stagger};
use crate::rune::Rune;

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

fn gap_between(a: Point, b: Point) -> i64 {
    let (dx, dy) = (i64::from(a.x.0 - b.x.0), i64::from(a.y.0 - b.y.0));
    (dx * dx + dy * dy).isqrt()
}

/// A normal step at spirit `level`, the foes laid out at `px` for the first 5 ticks, then free.
fn pulled_run(cfg: Cfg, level: u8, px: &[i32], prep: impl Fn(&mut Rig)) -> Rig {
    let mut r = rig(cfg, u32::try_from(px.len()).expect("a few foes"));
    prep(&mut r);
    at_level(&mut r, level);
    r.step_placed(false, px, 5, 40);
    r
}

/// An elite is hit and is not pulled: it stands where the same hit with no pull leaves it, with
/// no move order, and its stagger gauge is the same (the pull's own stagger is a smash's).
#[test]
fn an_elite_is_not_pulled_and_takes_no_extra_stagger() {
    let elite = |r: &mut Rig| make_elite(r, 0);
    let mut pulled = pulled_run(PULL, 2, &[24], elite);
    let mut plain = pulled_run(PULL, 1, &[24], elite);
    let (p, q) = (&st(&mut pulled.e).enemies[0], &st(&mut plain.e).enemies[0]);
    assert!(p.hp < BIG, "the step did hit it");
    assert!(p.order.is_none());
    assert_eq!(p.at, q.at, "not drawn in");
    assert_eq!(
        p.elite.as_ref().unwrap().stagger.gauge,
        q.elite.as_ref().unwrap().stagger.gauge
    );
}

fn boss_part_rig(level: u8) -> Rig {
    let mut r = rig(PULL, 0);
    let mut n = 0;
    while st(&mut r.e).boss.is_none() && n < 40_000 {
        r.idle(1);
        let s = st(&mut r.e);
        s.enemies.clear();
        s.players[ME].hp = 1_000;
        n += 1;
    }
    let s = st(&mut r.e);
    s.players[ME].hp = 1_000;
    let b = s.boss.as_mut().expect("a boss");
    b.invulnerable = 0;
    let kind = b.kind;
    let id = EntityId(s.next_id);
    s.next_id += 1;
    s.boss.as_mut().unwrap().parts = vec![PartState {
        id,
        name: crate::id::ContentId::from("horn"),
        kind,
        hp: BIG,
        max_hp: BIG,
        defence: 0,
        offset: Point::default(),
        radius: Fx::px(20).0,
        statuses: Default::default(),
    }];
    at_level(&mut r, level);
    for tick in 0..40u32 {
        let s = st(&mut r.e);
        let (at, facing) = (s.players[ME].at, s.players[ME].facing);
        let scale = i64::from(crate::trig::SCALE);
        let along = i64::from(Fx::px(24).0);
        let b = s.boss.as_mut().unwrap();
        b.invulnerable = 0;
        if tick < 5 {
            b.at = Point {
                x: Fx(at.x.0 + i32::try_from(i64::from(facing.x) * along / scale).unwrap_or(0)),
                y: Fx(at.y.0 + i32::try_from(i64::from(facing.y) * along / scale).unwrap_or(0)),
            };
            b.parts[0].hp = BIG;
        }
        let input = Input {
            main: tick == 0,
            ..Input::default()
        };
        r.e.step(&[input, Input::default(), Input::default()]);
    }
    r
}

/// The boss and its parts have no pull arm: a pulled step leaves the boss, its hit points and
/// its part exactly as the same step with no pull does.
#[test]
fn the_boss_and_its_parts_are_not_pulled() {
    let (mut pulled, mut plain) = (boss_part_rig(2), boss_part_rig(1));
    let (p, q) = (
        st(&mut pulled.e).boss.as_ref().unwrap().clone(),
        st(&mut plain.e).boss.as_ref().unwrap().clone(),
    );
    assert!(p.parts[0].hp < BIG, "the step did hit the part");
    assert_eq!((p.at, p.hp, p.parts[0].hp), (q.at, q.hp, q.parts[0].hp));
}

/// Two players each pull what they hit toward their own player.
#[test]
fn two_players_each_pull_toward_their_own() {
    let run = |level: u8| {
        let mut r = rig_n(PULL, 2, 2);
        {
            let s = st(&mut r.e);
            let (at, facing) = (s.players[ME].at, s.players[ME].facing);
            let p1 = &mut s.players[slot(1)];
            p1.at = Point {
                x: Fx(at.x.0 + Fx::px(500).0),
                y: at.y,
            };
            p1.facing = facing;
        }
        for i in 0..2 {
            let c = &mut st(&mut r.e).players[slot(i)].combat;
            c.spirit_level = level;
            c.spirit_decay = 1200;
        }
        for k in 0..40u32 {
            let s = st(&mut r.e);
            let facing = s.players[ME].facing;
            let scale = i64::from(crate::trig::SCALE);
            for i in 0..2u8 {
                let owner = s.players[slot(i)].at;
                let along = i64::from(Fx::px(24).0);
                if k < 5 {
                    s.enemies[usize::from(i)].hp = BIG;
                    s.enemies[usize::from(i)].at = Point {
                        x: Fx(owner.x.0
                            + i32::try_from(i64::from(facing.x) * along / scale).unwrap_or(0)),
                        y: Fx(owner.y.0
                            + i32::try_from(i64::from(facing.y) * along / scale).unwrap_or(0)),
                    };
                }
            }
            let press = Input {
                main: k == 0,
                ..Input::default()
            };
            r.e.step(&[press, press, Input::default()]);
        }
        let s = st(&mut r.e);
        [0u8, 1].map(|i| gap_between(s.enemies[usize::from(i)].at, s.players[slot(i)].at))
    };
    let (pulled, plain) = (run(2), run(1));
    for i in 0..2 {
        assert!(
            pulled[i] < plain[i],
            "player {i}'s foe: {pulled:?} vs {plain:?}"
        );
    }
}

/// A down clears the step's bits with the step, and a downed player's step lands no hit.
#[test]
fn a_down_clears_the_step_bits_and_lands_nothing() {
    let mut r = rig_n(PULL, 1, 2);
    for i in 0..2 {
        let c = &mut st(&mut r.e).players[slot(i)].combat;
        c.spirit_level = 2;
        c.spirit_decay = 1200;
    }
    let press = Input {
        main: true,
        ..Input::default()
    };
    r.e.step(&[Input::default(), press, Input::default()]);
    let flags = st(&mut r.e).players[slot(1)].combat.step_flags;
    assert_eq!(
        flags & STEP_FLAG_NORMAL_PULL,
        STEP_FLAG_NORMAL_PULL,
        "stamped"
    );
    // The down: a hit taking the last hit point in a party calls `stand_down`.
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        state.players[slot(1)].hp = 0;
        super::player::stand_down(world, state, slot(1), &mut Vec::new());
    }
    for _ in 0..40 {
        r.e.step(&[Input::default(); 3]);
    }
    let s = st(&mut r.e);
    assert_eq!(
        s.players[slot(1)].combat.step_flags,
        0,
        "a down clears the bits"
    );
    assert!(s.enemies.iter().all(|e| e.order.is_none()));
}

/// A queued repeat does not pull: once the step's own order has run out (the flinch holds it
/// for a while), the repeat's deal 30 ticks after the hit leaves no new move order.
#[test]
fn a_queued_repeat_does_not_pull() {
    let mut r = rig(
        Cfg {
            repeat: true,
            ..PULL
        },
        1,
    );
    at_level(&mut r, 2);
    let mut hp_before = 0;
    let mut orders_after = Vec::new();
    for k in 0..70u32 {
        if k < 5 {
            r.place(&[24]);
        }
        let press = Input {
            main: k == 0,
            ..Input::default()
        };
        r.e.step(&[press, Input::default(), Input::default()]);
        let e = &st(&mut r.e).enemies[0];
        if k == 26 {
            hp_before = e.hp;
        }
        if k >= 26 {
            orders_after.push(e.order.is_some());
        }
    }
    let e = &st(&mut r.e).enemies[0];
    assert!(
        e.hp < hp_before,
        "the repeat dealt after the step's own order ended"
    );
    assert!(orders_after.iter().all(|o| !o), "no pull from the repeat");
}

/// A lingering area's hits do not pull: the area reaches an enemy the step never touches, and it
/// stands where the same step with no pull leaves it.
#[test]
fn a_zone_does_not_pull() {
    let cfg = Cfg { zone: true, ..PULL };
    let run = |level: u8| {
        let mut r = rig(cfg, 2);
        at_level(&mut r, level);
        // The A winds up 6 ticks (it was 4): the foes stay placed 7 ticks, one past the first hit as 5
        // were, and the run is watched for 60 ticks (40). The distance, 150 px, is unchanged.
        r.step_placed(false, &[24, 150], 7, 60);
        r
    };
    let (mut pulled, mut plain) = (run(2), run(1));
    let (p, q) = (
        st(&mut pulled.e).enemies[1].clone(),
        st(&mut plain.e).enemies[1].clone(),
    );
    assert!(p.hp < BIG, "the area did hit it");
    assert_eq!(p.at, q.at);
}

/// A rune's own run does not pull: the explosion reaches an enemy 80 px out that the step (it
/// reaches 54 px) never touches, and it stands where the same step with no pull leaves it.
#[test]
fn a_rune_run_does_not_pull() {
    let run = |level: u8| {
        let mut r = rig(PULL, 2);
        // The first foe is an elite: hit (the rune fires) but never pulled, so it does not push
        // the second apart differently in the two runs.
        make_elite(&mut r, 0);
        {
            let rs = &mut st(&mut r.e).players[ME].runes;
            rs.clear();
            rs.push(HeldRune {
                rune: Rune::Explosion,
                cooldown_left: 0,
            });
        }
        at_level(&mut r, level);
        // The A winds up 6 ticks (it was 4) and is active 5 (3): the foes stay placed 7 ticks, one
        // past the first hit as 5 were, and the run is watched for 60 ticks (40). The explosion
        // draws the second foe 24 px in and the longer active phase then reaches it (traced: the
        // step's own normal pull took it at 72 px), so it stands at 80 px, out of the step's 54.
        r.step_placed(false, &[24, 80], 7, 60);
        r
    };
    let (mut pulled, mut plain) = (run(2), run(1));
    let (p, q) = (
        st(&mut pulled.e).enemies[1].clone(),
        st(&mut plain.e).enemies[1].clone(),
    );
    assert!(p.hp < BIG, "the explosion did hit it");
    assert_eq!(p.at, q.at);
}

// ---- T6: the throw is data on today's hit boxes ----

const THROW: Cfg = Cfg {
    throw: true,
    ..STACKS
};

/// The throw's own hits (1000 damage; a rune's later tick has another number) on the first foe
/// over a smash step at `px`, with `stacks` held when it starts.
fn throw_hits(px: i32, stacks: u8) -> usize {
    let mut r = rig(THROW, 1);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.size_stacks = stacks;
        c.size_ticks = if stacks > 0 { 300 } else { 0 };
    }
    let id = st(&mut r.e).enemies[0].id;
    let mut hits = 0;
    for k in 0..30u32 {
        r.place(&[px]);
        let press = Input {
            smash: k == 0,
            ..Input::default()
        };
        r.e.step(&[press, Input::default(), Input::default()]);
        hits += r
            .e
            .events()
            .iter()
            .filter(|e| matches!(e, DomainEvent::Hit { target, damage: 1000, .. } if *target == id))
            .count();
    }
    hits
}

/// A circle at a forward offset with an out phase and a back phase hits a target on the way out
/// and again on the way back; no attack field was added for it.
#[test]
fn a_throw_hits_on_the_way_out_and_again_on_the_way_back() {
    assert_eq!(throw_hits(100, 0), 2);
}

/// Three stacks of 20% make the throw 60% wider: a target at 160 px, past the unwidened reach
/// (96 + 36 = 132 px) and inside 1.6 times it, is hit with them and was not before.
#[test]
fn three_stacks_reach_a_target_past_the_throws_unwidened_reach() {
    assert_eq!(throw_hits(160, 0), 0, "out of the plain throw's reach");
    assert_eq!(throw_hits(160, 3), 2, "inside the widened throw");
}

// ---- The full-gauge attack gives no stack ----

/// The full-gauge attack is the vortex's opening, not a smash hit: with the gauge full a B press
/// plays it, hits, and adds no stack and sets no step bit; the next smash (gauge empty) does.
#[test]
fn the_full_gauge_attack_adds_no_stack() {
    let mut r = rig(
        Cfg {
            pull: true,
            ..STACKS
        },
        1,
    );
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    let (mut hit, mut t) = (false, Vec::new());
    for k in 0..40u32 {
        r.place(&[INNER]);
        let press = Input {
            smash: k == 0,
            ..Input::default()
        };
        r.e.step(&[press, Input::default(), Input::default()]);
        hit |=
            r.e.events()
                .iter()
                .any(|e| matches!(e, DomainEvent::Hit { damage, .. } if *damage >= 9000));
        let c = &st(&mut r.e).players[ME].combat;
        t.push(((c.size_stacks, c.size_ticks), c.step_flags));
    }
    assert!(hit, "the full-gauge attack did hit");
    assert!(
        t.iter()
            .all(|x| x.0 == (0, 0) && x.1 & STEP_FLAG_STACK_GIVEN == 0),
        "no stack, no bit"
    );
    r.step(false, &[FAR], 40);
    let t = r.step(true, &[INNER], 40);
    assert_eq!(
        t[landing(&t, 1).expect("an ordinary smash stacks")].0,
        (1, 300)
    );
}

// ---- T9: a savepoint keeps the stacks, their timer and the step's bits ----

/// The engine of `e`'s state: the same pack and setup started fresh, the saved parts swapped in
/// (what a savepoint restore does, without the file's checks).
fn restored(e: &Engine, cfg: Cfg) -> Rig {
    let pack = pack(cfg);
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_122,
        ..RunSetup::default()
    };
    let fresh = Engine::start_party_with(&setup, pack.content(), 1).expect("a run");
    let bytes = crate::savepoint::encode_state(e);
    let (state, ledger, counted, stats) =
        crate::savepoint::decode_state(&bytes, &fresh).expect("the state decodes");
    Rig {
        e: fresh.with_saved(state, ledger, counted, stats),
    }
}

/// Stacks 2 with 120 ticks left, saved and restored: the timer ends them on the same tick as the
/// run that was not restored, and the two hash alike every tick.
#[test]
fn a_restore_keeps_the_stacks_and_the_timer() {
    let mut a = rig(STACKS, 0);
    {
        let c = &mut st(&mut a.e).players[ME].combat;
        c.size_stacks = 2;
        c.size_ticks = 120;
    }
    let mut b = restored(&a.e, STACKS);
    assert_eq!(b.stacks(), (2, 120));
    for tick in 0..130 {
        a.idle(1);
        b.idle(1);
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    assert_eq!((a.stacks(), b.stacks()), ((0, 0), (0, 0)));
}

/// A savepoint taken after a smash's first hit holds the bit: restored, the step's later hits
/// add nothing, as in the run that was not restored.
#[test]
fn a_restore_after_the_first_hit_keeps_the_bit_and_adds_nothing_more() {
    let mut a = rig(STACKS, 1);
    for k in 0..40u32 {
        a.place(&[INNER]);
        let press = Input {
            smash: k == 0,
            ..Input::default()
        };
        a.e.step(&[press, Input::default(), Input::default()]);
        if st(&mut a.e).players[ME].combat.step_flags & STEP_FLAG_STACK_GIVEN != 0 {
            break;
        }
    }
    assert_eq!(a.stacks().0, 1);
    let mut b = restored(&a.e, STACKS);
    assert_eq!(
        st(&mut b.e).players[ME].combat.step_flags,
        STEP_FLAG_STACK_GIVEN
    );
    for _ in 0..30 {
        for r in [&mut a, &mut b] {
            r.place(&[INNER]);
            r.e.step(&[Input::default(); 3]);
        }
        assert_eq!(a.e.state_hash(), b.e.state_hash());
    }
    assert_eq!((a.stacks().0, b.stacks().0), (1, 1));
}

// ---- the gain's event ----

fn gained(source: SizeStackSource, stacks: u32) -> DomainEvent {
    DomainEvent::SizeStacksGained {
        player: ME,
        source,
        stacks,
        ticks: 300,
    }
}

/// A landed smash pushes one gain naming a hit, once a step however many foes; at the cap it
/// still pushes one (the timer restarts) with the cap as its stacks.
#[test]
fn a_landed_smash_names_a_hit_as_its_source() {
    let mut r = rig(STACKS, 3);
    let g = r.gains(true, &[INNER; 3], 40);
    assert_eq!(g.len(), 1, "once a step: {g:?}");
    assert_eq!(g[0].1, gained(SizeStackSource::Hit, 1));
    for n in 2..=3 {
        r.step(false, &[FAR; 3], 40);
        let g = r.gains(true, &[INNER; 3], 40);
        assert_eq!(
            g.iter().map(|x| &x.1).collect::<Vec<_>>(),
            [&gained(SizeStackSource::Hit, n)]
        );
    }
    r.step(false, &[FAR; 3], 40);
    let g = r.gains(true, &[INNER; 3], 40);
    assert_eq!(g.len(), 1, "at the cap");
    assert_eq!(g[0].1, gained(SizeStackSource::Hit, 3));
}

/// A miss, a normal step, a downed player and a pack with no size stacks push nothing.
#[test]
fn a_miss_a_normal_step_a_downed_player_and_a_stackless_pack_emit_nothing() {
    let mut r = rig(STACKS, 1);
    assert!(r.gains(true, &[FAR], 40).is_empty(), "a miss");
    assert!(r.gains(false, &[INNER], 40).is_empty(), "a normal step");
    let mut r = rig(STACKS, 1);
    st(&mut r.e).players[ME].hp = 0;
    assert!(r.gains(true, &[INNER], 40).is_empty(), "a downed player");
    let mut r = rig(
        Cfg {
            stacks: None,
            ..STACKS
        },
        1,
    );
    assert!(r.gains(true, &[INNER], 40).is_empty(), "no size stacks");
}
