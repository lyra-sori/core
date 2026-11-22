//! The knockdown steps and the down bonus (ADR-SIM-9 points 3 and 4): the grant folds every
//! field of the kinds, and the rules play the knockdown, the resisting target's fill, the down
//! bonus, `vulnerable_after` and the second hit. Every number is a test value, not content.

use crate::expertise::StyleKind;
use crate::sim::world::{DownGrant, down_fold};
use serde_json::{Value, json};

fn kind(v: Value) -> StyleKind {
    serde_json::from_value(v).expect("a style kind")
}

fn folded(kinds: &[Value]) -> Option<DownGrant> {
    let mut g = None;
    for v in kinds {
        down_fold(&mut g, &kind(v.clone()));
    }
    g
}

fn path(presses: &str) -> Value {
    json!(
        presses
            .chars()
            .map(|c| if c == 'B' { "smash" } else { "main" })
            .collect::<Vec<_>>()
    )
}

fn knock(steps: Value, after: Option<u32>, hit: Option<(Value, u32)>) -> Value {
    let mut k = json!({ "type": "knockdown_steps", "steps": steps });
    if let Some(n) = after {
        k["vulnerable_after"] = json!(n);
    }
    if let Some((steps, pct)) = hit {
        k["second_hit"] = json!({ "steps": steps, "pct": pct });
    }
    k
}

fn bonus(pct: u32) -> Value {
    json!({ "type": "down_bonus_pct", "pct": pct })
}

fn refs(v: Value) -> Vec<crate::expertise::StepRef> {
    serde_json::from_value(v).expect("step refs")
}

/// F1: the grant carries every field of the kinds; a place adds steps, a later `vulnerable_after`
/// replaces the earlier one, a later `second_hit` replaces its steps and pct together, each number
/// past its cap clamps, the bonus is the style's own.
#[test]
fn the_grant_folds_every_field_of_the_kinds() {
    let own = knock(json!(["smashes"]), Some(60), Some((json!(["smashes"]), 50)));
    let g = folded(std::slice::from_ref(&own)).expect("a grant");
    assert_eq!(g.steps, refs(json!(["smashes"])));
    assert_eq!(
        (g.vulnerable_after, g.second_hit_pct, g.down_bonus_pct),
        (60, 50, None)
    );
    assert_eq!(g.second_hit_steps, refs(json!(["smashes"])));

    // A place naming only a step adds it and keeps both effects.
    let add = knock(json!([path("AAAAAB")]), None, None);
    let g = folded(&[own.clone(), add.clone()]).expect("a grant");
    assert_eq!(g.steps, refs(json!(["smashes", path("AAAAAB")])));
    assert_eq!((g.vulnerable_after, g.second_hit_pct), (60, 50));
    assert_eq!(g.second_hit_steps, refs(json!(["smashes"])));

    // A later place naming `vulnerable_after` and no step replaces it, the second hit stays.
    let longer = knock(json!([]), Some(90), None);
    let g = folded(&[own.clone(), add.clone(), longer]).expect("a grant");
    assert_eq!(g.vulnerable_after, 90);
    assert_eq!((g.second_hit_pct, g.steps.len()), (50, 2));

    // A later place naming `second_hit` replaces steps and pct together.
    let again = knock(json!([]), None, Some((json!([path("AAAAB")]), 80)));
    let g = folded(&[own.clone(), again]).expect("a grant");
    assert_eq!(g.second_hit_steps, refs(json!([path("AAAAB")])));
    assert_eq!(g.second_hit_pct, 80);
    assert_eq!(g.vulnerable_after, 60);

    // Each number past its cap clamps.
    let big = knock(
        json!(["smashes"]),
        Some(5_000),
        Some((json!(["smashes"]), 5_000)),
    );
    let g = folded(&[big]).expect("a grant");
    assert_eq!((g.vulnerable_after, g.second_hit_pct), (300, 1_000));
    let g = folded(&[bonus(5_000)]).expect("a grant");
    assert_eq!(g.down_bonus_pct, Some(1_000));

    // The bonus alone: `Some(50)` and no step; it rides beside the steps too.
    let g = folded(&[bonus(50)]).expect("a grant");
    assert_eq!(g.down_bonus_pct, Some(50));
    assert!(g.steps.is_empty());
    let g = folded(&[own, bonus(50)]).expect("a grant");
    assert_eq!((g.down_bonus_pct, g.steps.len()), (Some(50), 1));
}

/// F1: a style naming neither kind has no grant, in the fold and in the world.
#[test]
fn a_style_with_neither_kind_has_no_grant() {
    assert_eq!(folded(&[]), None);
    let other = json!({ "type": "combo_tempo_pct", "max_stacks": 2, "effects": [
        { "type": "speed_pct", "pct": 5 }] });
    assert_eq!(folded(&[other.clone()]), None);
    let mut r = rig(&Setup::new(vec![other]), 1);
    let Run::V2 { world, state, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_down_grant);
    assert!(world.down_of(state, ME).is_none());
}

// ---- The play: a rig on the Sword ----

use super::state::{PlayerIdx, State};
use crate::engine::{Engine, Run};
use crate::event::{DomainEvent, Press};
use crate::fixed::{Fx, Point};
use crate::id::EntityId;
use crate::input::Input;
use crate::pack::Pack;
use crate::run_setup::RunSetup;

const ME: PlayerIdx = PlayerIdx::SOLO;
const BIG: u32 = 1_000_000_000;
/// Ahead of the player, inside every Sword step's reach.
const REACH: i32 = 16;
/// Out of every step's reach.
const FAR: i32 = -1;

fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

fn st(e: &mut Engine) -> &mut State {
    match e.run_mut() {
        Run::V2 { state, .. } => state,
        Run::V1 { .. } => panic!("the live rules"),
    }
}

/// What a test patches into the Sword's old-content pack: the first style's own kinds, the
/// kinds of its three levels, keys of the rules, the base tree's `press_factor`.
#[derive(Clone, Default)]
struct Setup {
    own: Vec<Value>,
    levels: [Option<Vec<Value>>; 3],
    rules: Vec<(String, Value)>,
    factor: Option<u32>,
    /// Attacks laid over steps of the base tree: the presses ("AB") and the attack's JSON.
    attacks: Vec<(String, Value)>,
    /// Steps taken out of the base tree: the presses ("AAB").
    removed: Vec<String>,
}

impl Setup {
    fn new(own: Vec<Value>) -> Setup {
        Setup {
            own,
            ..Setup::default()
        }
    }

    /// A key of the pack's rules set to `v`.
    fn rule(mut self, key: &str, v: Value) -> Setup {
        self.rules.push((key.to_owned(), v));
        self
    }

    fn factor(mut self, pct: u32) -> Setup {
        self.factor = Some(pct);
        self
    }

    fn attack(mut self, presses: &str, attack: Value) -> Setup {
        self.attacks.push((presses.to_owned(), attack));
        self
    }

    fn without(mut self, presses: &str) -> Setup {
        self.removed.push(presses.to_owned());
        self
    }

    fn level(mut self, i: usize, kinds: Vec<Value>) -> Setup {
        self.levels[i] = Some(kinds);
        self
    }

    fn value(&self) -> Value {
        let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
        strip(&mut v["expertise"]);
        for (k, x) in &self.rules {
            v["rules"][k] = x.clone();
        }
        let w = v["weapons"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["id"] == "giant_sword")
            .expect("the Sword");
        if let Some(pct) = self.factor {
            w["trees"][0]["weapon"]["press_factor"] = json!({ "pct_per_press": pct });
        }
        for (presses, attack) in &self.attacks {
            let mut at = &mut w["trees"][0]["weapon"]["combo"];
            for (i, p) in presses.chars().enumerate() {
                if i > 0 {
                    at = &mut at["next"];
                }
                at = &mut at[if p == 'B' { "smash" } else { "main" }];
            }
            at["attack"] = attack.clone();
        }
        for presses in &self.removed {
            let w = v["weapons"]["weapons"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|w| w["id"] == "giant_sword")
                .expect("the Sword");
            let mut at = &mut w["trees"][0]["weapon"]["combo"];
            let n = presses.chars().count();
            for (i, p) in presses.chars().enumerate() {
                if i > 0 {
                    at = &mut at["next"];
                }
                let key = if p == 'B' { "smash" } else { "main" };
                if i + 1 == n {
                    at.as_object_mut().unwrap().remove(key);
                } else {
                    at = &mut at[key];
                }
            }
        }
        let w = v["expertise"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["weapon"] == "giant_sword")
            .expect("the Sword's expertise");
        let style = &mut w["styles"][0];
        style["kinds"] = json!(self.own);
        for (field, kinds) in ["upgrade_1", "upgrade_2", "capstone"]
            .iter()
            .zip(&self.levels)
        {
            if let Some(kinds) = kinds {
                let level = &mut style[field][0];
                level["effect"] = json!("none");
                level.as_object_mut().unwrap().remove("amount");
                level["kinds"] = json!(kinds);
            }
        }
        v
    }

    fn pack(&self) -> Pack {
        Pack::from_bytes(&serde_json::to_vec(&self.value()).unwrap()).expect("the test pack")
    }
}

/// Every `kinds` list in the expertise loses its gauge and spirit entries, so a test names its own.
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
    /// Where every foe stands each tick, in pixels ahead of the lead player (`FAR`: out of reach).
    at: Vec<i32>,
    /// The player the foes stand ahead of.
    lead: u8,
    /// The foes' IDs: every other enemy is removed before a tick.
    foes: Vec<EntityId>,
    /// The boss the rig keeps in reach, when a test has one.
    boss: Option<BossMode>,
    /// The lead's `step_flags` after every tick.
    flags: Vec<u8>,
    /// Ticks after which the boss, or its part, had lost hit points (the rig refills them).
    hurt: u32,
    /// The combo steps taken, in order: the press and the depth the event reports.
    steps: Vec<(Press, u8)>,
    /// The hit points the foes lost in all (the rig refills them each tick).
    dealt: u64,
}

/// How a test keeps the boss: where it stands, how long it is held staggered each tick, and
/// whether its part (not its body) is the one in reach.
#[derive(Clone, Copy)]
struct BossMode {
    px: i32,
    stagger: u16,
    part: bool,
}

fn rig(setup: &Setup, foes: u32) -> Rig {
    rig_party(setup, foes, 1)
}

fn rig_party(setup: &Setup, foes: u32, players: u8) -> Rig {
    let pack = setup.pack();
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&run, pack.content(), players).expect("a run");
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
        f.defence = 0;
        ids.push(f.id);
        s.enemies.push(f);
    }
    s.next_id += foes;
    for i in 0..players {
        let me = slot(i);
        let p = &mut s.players[me];
        p.hp = 1_000_000;
        p.max_hp = 1_000_000;
        p.invulnerable = 0;
        if let Some(g) = s.players.career_mut(me).expertise.as_mut() {
            g.style = Some(0);
            g.level = 10;
        }
    }
    Rig {
        e,
        at: vec![REACH; foes as usize],
        lead: 0,
        foes: ids,
        boss: None,
        flags: Vec::new(),
        hurt: 0,
        steps: Vec::new(),
        dealt: 0,
    }
}

/// The player's input: one press, or nothing.
fn press(smash: bool) -> Input {
    Input {
        main: !smash,
        smash,
        ..Input::default()
    }
}

impl Rig {
    /// All `n` foes (the first `n`, the others stay out of reach) in reach this tick on.
    fn crowd(&mut self, n: usize) {
        for (i, at) in self.at.iter_mut().enumerate() {
            *at = if i < n { REACH } else { FAR };
        }
    }

    fn place(&mut self) {
        let s = st(&mut self.e);
        s.enemies.retain(|x| self.foes.contains(&x.id));
        let lead = slot(self.lead);
        let (at, facing) = (s.players[lead].at, s.players[lead].facing);
        let scale = i64::from(crate::trig::SCALE);
        let (fx, fy) = (i64::from(facing.x), i64::from(facing.y));
        for (f, &px) in s.enemies.iter_mut().zip(&self.at) {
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
        let Some(mode) = self.boss else {
            return;
        };
        let Some(b) = s.boss.as_mut() else {
            return;
        };
        let ahead = |px: i32| Point {
            x: Fx(at.x.0 + i32::try_from(fx * i64::from(Fx::px(px).0) / scale).unwrap_or(0)),
            y: Fx(at.y.0 + i32::try_from(fy * i64::from(Fx::px(px).0) / scale).unwrap_or(0)),
        };
        b.invulnerable = 0;
        b.hp = BIG;
        b.stagger.staggered = b.stagger.staggered.max(mode.stagger);
        if mode.part {
            // The body is behind the player, only the part is in reach.
            b.at = ahead(-120);
            let to = ahead(mode.px);
            b.parts[0].offset = Point {
                x: Fx(to.x.0 - b.at.x.0),
                y: Fx(to.y.0 - b.at.y.0),
            };
            b.parts[0].hp = BIG;
        } else {
            b.at = ahead(mode.px);
        }
    }

    /// One tick with player 0's input and the others idle; the foes first stand where `at` says
    /// and every player has its hit points.
    fn tick(&mut self, input: Input) {
        self.tick_all([input, Input::default(), Input::default()]);
    }

    fn tick_all(&mut self, inputs: [Input; 3]) {
        self.place();
        let s = st(&mut self.e);
        for i in 0..3 {
            if let Some(me) = PlayerIdx::new(i) {
                if usize::from(i) < s.players.len() && s.players[me].hp > 0 {
                    s.players[me].hp = 1_000_000;
                }
            }
        }
        self.e.step(&inputs);
        for ev in self.e.events() {
            if let DomainEvent::ComboStep { press, depth } = ev {
                self.steps.push((*press, *depth));
            }
        }
        let s = st(&mut self.e);
        self.dealt += s
            .enemies
            .iter()
            .map(|f| u64::from(BIG - f.hp.min(BIG)))
            .sum::<u64>();
        let flags = s.players[slot(self.lead)].combat.step_flags;
        self.flags.push(flags);
        if s.boss
            .as_ref()
            .is_some_and(|b| b.hp < BIG || b.parts.iter().any(|p| p.hp < BIG))
        {
            self.hurt += 1;
        }
    }

    fn idle(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.tick(Input::default());
        }
    }

    fn depth(&mut self) -> u8 {
        st(&mut self.e).players[slot(self.lead)].combo.depth
    }

    fn tick_who(&mut self, who: &[u8], input: Input) {
        let mut inputs = [Input::default(); 3];
        for &i in who {
            inputs[usize::from(i)] = input;
        }
        self.tick_all(inputs);
    }
    /// Plays `presses` ("A" a main press, "B" a smash) by hand with every player of `who`: each
    /// press is one tick of input after a tick with the button up, the next waits until the combo
    /// has taken the step; then `tail` more ticks pass.
    fn walk_for(&mut self, who: &[u8], presses: &str, tail: u32) {
        let base = self.depth();
        for (i, p) in presses.chars().enumerate() {
            let mut waited = 0;
            self.tick_who(who, Input::default());
            self.tick_who(who, press(p == 'B'));
            while usize::from(self.depth()) < usize::from(base) + i + 1 {
                self.tick_who(who, Input::default());
                waited += 1;
                assert!(waited < 300, "the press {p} at {i} is never taken");
            }
        }
        self.idle(tail);
    }

    fn walk(&mut self, presses: &str, tail: u32) {
        self.walk_for(&[0], presses, tail);
    }
}
