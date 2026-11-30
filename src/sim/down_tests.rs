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
        (g.vulnerable_after, g.second_pct, g.down_bonus_pct),
        (60, 50, None)
    );
    assert_eq!(g.second_hit_steps, refs(json!(["smashes"])));

    // A place naming only a step adds it and keeps both effects.
    let add = knock(json!([path("AAAAAB")]), None, None);
    let g = folded(&[own.clone(), add.clone()]).expect("a grant");
    assert_eq!(g.steps, refs(json!(["smashes", path("AAAAAB")])));
    assert_eq!((g.vulnerable_after, g.second_pct), (60, 50));
    assert_eq!(g.second_hit_steps, refs(json!(["smashes"])));

    // A later place naming `vulnerable_after` and no step replaces it, the second hit stays.
    let longer = knock(json!([]), Some(90), None);
    let g = folded(&[own.clone(), add.clone(), longer]).expect("a grant");
    assert_eq!(g.vulnerable_after, 90);
    assert_eq!((g.second_pct, g.steps.len()), (50, 2));

    // A later place naming `second_hit` replaces steps and pct together.
    let again = knock(json!([]), None, Some((json!([path("AAAAB")]), 80)));
    let g = folded(&[own.clone(), again]).expect("a grant");
    assert_eq!(g.second_hit_steps, refs(json!([path("AAAAB")])));
    assert_eq!(g.second_pct, 80);
    assert_eq!(g.vulnerable_after, 60);

    // Each number past its cap clamps.
    let big = knock(
        json!(["smashes"]),
        Some(5_000),
        Some((json!(["smashes"]), 5_000)),
    );
    let g = folded(&[big]).expect("a grant");
    assert_eq!((g.vulnerable_after, g.second_pct), (300, 1_000));
    let g = folded(&[bonus(5_000)]).expect("a grant");
    assert_eq!(g.down_bonus_pct, Some(1_000));

    // The bonus alone: `Some(50)` and no step; it rides beside the steps too.
    let g = folded(&[bonus(50)]).expect("a grant");
    assert_eq!(g.down_bonus_pct, Some(50));
    assert!(g.steps.is_empty());
    let g = folded(&[own, bonus(50)]).expect("a grant");
    assert_eq!((g.down_bonus_pct, g.steps.len()), (Some(50), 1));
}

/// The smash percent folds: kept, clamped, and not cleared by a later place's other kind.
#[test]
fn the_grant_keeps_the_smash_percent() {
    let smash = |pct: u32| json!({ "type": "smash_damage_pct", "pct": pct });
    let g = folded(&[smash(6)]).expect("a grant");
    assert_eq!(g.smash_pct, Some(6));
    assert!(g.steps.is_empty());
    assert_eq!(folded(&[smash(5_000)]).unwrap().smash_pct, Some(1_000));
    let g = folded(&[smash(6), bonus(50)]).expect("a grant");
    assert_eq!((g.smash_pct, g.down_bonus_pct), (Some(6), Some(50)));
    let g = folded(&[smash(6), knock(json!(["smashes"]), None, None)]).expect("a grant");
    assert_eq!((g.smash_pct, g.steps.len()), (Some(6), 1));
    assert_eq!(folded(&[bonus(50)]).unwrap().smash_pct, None);
}

/// F1: a style naming neither kind has no grant, in the fold and in the world.
#[test]
fn a_style_with_neither_kind_has_no_grant() {
    assert_eq!(folded(&[]), None);
    let other = json!({ "type": "combo_tempo_pct", "max_stacks": 2, "effects": [
        { "type": "speed_pct", "pct": 5 }] });
    assert_eq!(folded(std::slice::from_ref(&other)), None);
    let mut r = rig(&Setup::new(vec![other]), 1);
    let Run::V2 { world, state, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_down_grant);
    assert!(world.down_of(state, ME).is_none());
}

/// F1: the world gives each style, and each number of places taken, its fold.
#[test]
fn the_world_reads_the_grant_of_the_style() {
    let setup = down_setup(vec![knock(json!([path("AAB")]), None, None), bonus(50)])
        .level(0, vec![knock(json!([path("AAAB")]), Some(60), None)]);
    let mut r = rig(&setup, 1);
    for (taken, steps, after) in [(0usize, 1usize, 0u32), (1, 2, 60)] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_down_grant);
        let g = world.down_of(state, ME).expect("a grant");
        assert_eq!(g.down_bonus_pct, Some(50), "{taken} places");
        assert_eq!(
            (g.steps.len(), g.vulnerable_after),
            (steps, after),
            "{taken} places"
        );
    }
}

#[path = "snip_tests.rs"]
mod snip_tests;

#[path = "cull_tests.rs"]
mod cull_tests;

#[path = "harvest_tests.rs"]
mod harvest_tests;

#[path = "reaper_tests.rs"]
mod reaper_tests;

#[path = "scythe_kinds_tests.rs"]
mod scythe_kinds_tests;

#[path = "status_apply_tests.rs"]
mod status_apply_tests;

#[path = "bike_kinds_a_tests.rs"]
mod bike_kinds_a_tests;
#[path = "bike_kinds_b_tests.rs"]
mod bike_kinds_b_tests;
#[path = "drag_tests.rs"]
mod drag_tests;
#[path = "recorder_kinds_b_tests.rs"]
mod recorder_kinds_b_tests;
#[path = "recorder_kinds_tests.rs"]
mod recorder_kinds_tests;
#[path = "ride_tests.rs"]
mod ride_tests;
#[path = "staff_kinds_a_tests.rs"]
mod staff_kinds_a_tests;
#[path = "staff_kinds_b_tests.rs"]
mod staff_kinds_b_tests;
#[path = "staff_kinds_c_tests.rs"]
mod staff_kinds_c_tests;

#[path = "aura_tests.rs"]
mod aura_tests;
#[path = "beat_tests.rs"]
mod beat_tests;
#[path = "element_tests.rs"]
mod element_tests;
#[path = "fill_pct_tests.rs"]
mod fill_pct_tests;
#[path = "marks_tests.rs"]
mod marks_tests;
#[path = "reaction_fill_tests.rs"]
mod reaction_fill_tests;
#[path = "reaction_tests.rs"]
mod reaction_tests;
#[path = "recorder_views_tests.rs"]
mod recorder_views_tests;
#[path = "row_gate_tests.rs"]
mod row_gate_tests;
#[path = "segments_tests.rs"]
mod segments_tests;
#[path = "sleep_tests.rs"]
mod sleep_tests;
#[path = "songs_tests.rs"]
mod songs_tests;
#[path = "spin_tests.rs"]
mod spin_tests;
#[path = "starfall_tests.rs"]
mod starfall_tests;
#[path = "status_bursts_tests.rs"]
mod status_bursts_tests;
#[path = "status_views_tests.rs"]
mod status_views_tests;
#[path = "stored_rules_tests.rs"]
mod stored_rules_tests;
#[path = "stored_tests.rs"]
mod stored_tests;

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
    /// The style names kinds the pack check refuses: the content is built without that check
    /// (`content`), from the expertise this setup writes over a pack that names none.
    unchecked: bool,
    own: Vec<Value>,
    levels: [Option<Vec<Value>>; 3],
    rules: Vec<(String, Value)>,
    factor: Option<u32>,
    /// Attacks laid over steps of the base tree: the presses ("AB") and the attack's JSON.
    attacks: Vec<(String, Value)>,
    /// Steps taken out of the base tree: the presses ("AAB").
    removed: Vec<String>,
    /// Keys laid over steps of the base tree (a `charge`, a `hold`): the presses, the key, its JSON.
    steps: Vec<(String, String, Value)>,
    /// The weapon's base smash effect: `None` keeps the tree's, `Some(Null)` removes it.
    smash: Option<Value>,
    /// The kinds of the Sword's second style, which the rig's player never takes.
    second: Option<Vec<Value>>,
    /// Content rows of the statuses table, after the eight built-ins: `None` keeps the bundled
    /// table, `Some` replaces its content rows with these.
    rows: Option<Vec<Value>>,
    /// The reactions of the statuses file (`None` keeps the bundled, empty list).
    reactions: Option<Vec<Value>>,
    /// The Sword's base-tree `songs` and the rules' `stagger_values.sleep`: both are refused by the
    /// pack check until their rules ship, so `content` lays them over the unchecked content last.
    songs: Option<Value>,
    /// The Sword's base-tree `ride`: refused by the pack check until its rule ships too.
    ride: Option<Value>,
    /// The Sword's base-tree `element_cycle`: refused by the pack check until its rule ships too.
    cycle: Option<Value>,
    sleep: Option<u32>,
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

    fn attack(mut self, presses: &str, attack: Value) -> Setup {
        self.attacks.push((presses.to_owned(), attack));
        self
    }

    /// A key of the base tree's step at `presses`, set to `value`.
    fn with(mut self, presses: &str, key: &str, value: Value) -> Setup {
        self.steps.push((presses.to_owned(), key.to_owned(), value));
        self
    }

    fn smash_effect(mut self, effect: Value) -> Setup {
        self.smash = Some(effect);
        self
    }

    fn level(mut self, i: usize, kinds: Vec<Value>) -> Setup {
        self.levels[i] = Some(kinds);
        self
    }

    fn unchecked(mut self) -> Setup {
        self.unchecked = true;
        self
    }

    /// The Sword's base tree names `songs` (an unchecked setup only).
    fn songs(mut self, songs: Value) -> Setup {
        self.songs = Some(songs);
        self
    }

    /// The Sword's base tree names `ride` (an unchecked setup only).
    fn ride(mut self, ride: Value) -> Setup {
        self.ride = Some(ride);
        self
    }

    /// The Sword's base tree names `element_cycle` (an unchecked setup only).
    fn element_cycle(mut self, cycle: Value) -> Setup {
        self.cycle = Some(cycle);
        self
    }

    /// The rules name `stagger_values.sleep` (an unchecked setup only).
    fn sleep(mut self, sleep: u32) -> Setup {
        self.sleep = Some(sleep);
        self
    }

    /// Content rows pushed onto the statuses table, so the pack names them.
    fn status_rows(mut self, rows: Vec<Value>) -> Setup {
        self.rows = Some(rows);
        self
    }

    /// The statuses file's `reactions`.
    fn reactions(mut self, reactions: Vec<Value>) -> Setup {
        self.reactions = Some(reactions);
        self
    }

    /// The run's content: the checked pack's, or with `unchecked` the bare pack's with this
    /// setup's expertise laid over it (a setup with rules or attacks of its own is not supported).
    fn content(&self) -> crate::run_content::RunContent {
        if !self.unchecked {
            return self.pack().content().clone();
        }
        let bare = Setup {
            own: Vec::new(),
            levels: Default::default(),
            second: None,
            ..self.clone()
        };
        let bytes = serde_json::to_vec(&self.value()["expertise"]).unwrap();
        let expertise =
            crate::expertise::Expertise::parse(&bytes, crate::version::Versions::CURRENT)
                .expect("the expertise");
        let mut content = bare.pack().content().clone().with_expertise(expertise);
        let versions = crate::version::Versions::CURRENT;
        if self.songs.is_some() || self.ride.is_some() || self.cycle.is_some() {
            let mut weapons = bare.value()["weapons"].clone();
            let w = weapons["weapons"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|w| w["id"] == "giant_sword")
                .expect("the Sword");
            if let Some(songs) = &self.songs {
                w["trees"][0]["weapon"]["songs"] = songs.clone();
            }
            if let Some(ride) = &self.ride {
                w["trees"][0]["weapon"]["ride"] = ride.clone();
            }
            if let Some(cycle) = &self.cycle {
                w["trees"][0]["weapon"]["element_cycle"] = cycle.clone();
            }
            let bytes = serde_json::to_vec(&weapons).unwrap();
            content = content.with_weapons(
                crate::weapons::Weapons::parse(&bytes, versions).expect("the songs' weapons"),
            );
        }
        if let Some(sleep) = self.sleep {
            let mut rules = bare.value()["rules"].clone();
            rules["stagger_values"]["sleep"] = json!(sleep);
            let bytes = serde_json::to_vec(&rules).unwrap();
            content = content
                .with_rules(crate::rules::Rules::parse(&bytes, versions).expect("the sleep rules"));
        }
        content
    }

    fn value(&self) -> Value {
        let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
        strip(&mut v["expertise"]);
        for (k, x) in &self.rules {
            if x.is_null() {
                v["rules"].as_object_mut().unwrap().remove(k);
            } else {
                v["rules"][k] = x.clone();
            }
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
        match &self.smash {
            Some(Value::Null) => {
                w["trees"][0]["weapon"]
                    .as_object_mut()
                    .unwrap()
                    .remove("smash");
            }
            Some(effect) => w["trees"][0]["weapon"]["smash"] = effect.clone(),
            None => {}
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
        for (presses, key, value) in &self.steps {
            let mut at = &mut w["trees"][0]["weapon"]["combo"];
            for (i, p) in presses.chars().enumerate() {
                if i > 0 {
                    at = &mut at["next"];
                }
                at = &mut at[if p == 'B' { "smash" } else { "main" }];
            }
            at[key] = value.clone();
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
        if let Some(kinds) = &self.second {
            w["styles"][1]["kinds"] = json!(kinds);
        }
        if let Some(rows) = &self.rows {
            let table = v["statuses"]["rows"].as_array_mut().unwrap();
            table.truncate(crate::limits::MAX_BUILTIN_SLOTS);
            table.extend(rows.iter().cloned());
        }
        if let Some(reactions) = &self.reactions {
            v["statuses"]["reactions"] = json!(reactions);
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
    flags: Vec<u16>,
    /// Ticks after which the boss, or its part, had lost hit points (the rig refills them).
    hurt: u32,
    /// The combo steps taken, in order: the press and the depth the event reports.
    steps: Vec<(Press, u8)>,
    /// The hit points the foes lost in all (the rig refills them each tick).
    dealt: u64,
    /// Every event, with the tick (counted from the rig's start) it was reported in.
    log: Vec<(u32, DomainEvent)>,
    /// Ticks the rig has run.
    ticks: u32,
    /// The hit points the foes are set to each tick (`BIG` when none).
    hp_cap: Option<u32>,
    /// Each foe's own hit points, set each tick in place of `hp_cap` where a test names them.
    hps: Vec<u32>,
    /// The state hash after every tick, when a test turns it on (`Some`).
    trace: Option<Vec<u64>>,
}

/// How a test keeps the boss: where it stands, how long it is held staggered each tick, and
/// whether its part (not its body) is the one in reach.
#[derive(Clone, Copy)]
struct BossMode {
    px: i32,
    stagger: u16,
    part: bool,
    /// Ticks of invulnerability held on the boss each tick.
    shield: u32,
}

fn rig(setup: &Setup, foes: u32) -> Rig {
    rig_party(setup, foes, 1)
}

fn rig_party(setup: &Setup, foes: u32, players: u8) -> Rig {
    let content = setup.content();
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&run, &content, players).expect("a run");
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
        log: Vec::new(),
        ticks: 0,
        hp_cap: None,
        hps: Vec::new(),
        trace: None,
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
    fn place(&mut self) {
        let s = st(&mut self.e);
        s.enemies.retain(|x| self.foes.contains(&x.id));
        let lead = slot(self.lead);
        let (at, facing) = (s.players[lead].at, s.players[lead].facing);
        let scale = i64::from(crate::trig::SCALE);
        let (fx, fy) = (i64::from(facing.x), i64::from(facing.y));
        for (f, &px) in s.enemies.iter_mut().zip(&self.at) {
            let own = self
                .foes
                .iter()
                .position(|id| *id == f.id)
                .and_then(|n| self.hps.get(n));
            f.hp = own.copied().or(self.hp_cap).unwrap_or(BIG);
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
        b.invulnerable = mode.shield;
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
        self.ticks += 1;
        for ev in self.e.events() {
            self.log.push((self.ticks, ev.clone()));
            if let DomainEvent::ComboStep { press, depth } = ev {
                self.steps.push((*press, *depth));
            }
        }
        let s = st(&mut self.e);
        self.dealt += s
            .enemies
            .iter()
            .filter(|f| self.foes.contains(&f.id))
            .map(|f| u64::from(BIG - f.hp.min(BIG)))
            .sum::<u64>();
        let flags = s.players[slot(self.lead)].combat.step_flags;
        self.flags.push(flags);
        if let Some(trace) = self.trace.as_mut() {
            trace.push(self.e.state_hash());
        }
        let s = st(&mut self.e);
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

    /// Ticks until the combo is back at its root.
    fn reset_combo(&mut self) {
        for _ in 0..600 {
            if self.depth() == 0 {
                return;
            }
            self.tick(Input::default());
        }
        panic!("the combo never resets");
    }

    fn walk(&mut self, presses: &str, tail: u32) {
        self.walk_for(&[0], presses, tail);
    }
}

// ---- Helpers of the play ----

use super::state::StatusKind;

fn smashes() -> Value {
    json!("smashes")
}

fn normals() -> Value {
    json!("normals")
}

/// The test rules: a knockdown of 30 ticks, a bonus of 25 percent, `vulnerable` of 20 percent on a
/// knockdown, a resisted knockback adding 10 and its knockdown 5, a stagger of 20 ticks.
fn down_setup(own: Vec<Value>) -> Setup {
    Setup::new(own)
        .rule("down_ticks", json!(30))
        .rule("down_bonus_pct", json!(25))
        .rule("vulnerable_pcts", json!({ "knockdown": 20 }))
        .rule("stagger_values", json!({ "knockback": 10, "knockdown": 5 }))
        .rule("staggered_ticks", json!(20))
}

fn listed(paths: &[&str]) -> Setup {
    down_setup(vec![knock(
        json!(paths.iter().map(|p| path(p)).collect::<Vec<_>>()),
        None,
        None,
    )])
}

impl Rig {
    fn down_of(&mut self, i: usize) -> u16 {
        st(&mut self.e).enemies[i].control.knocked_down
    }

    /// Ticks (up to `limit`) until foe `i` is down; the tick, or none.
    fn until_down(&mut self, i: usize, limit: u32) -> Option<u32> {
        for _ in 0..limit {
            if self.down_of(i) > 0 {
                return Some(self.ticks);
            }
            self.tick(Input::default());
        }
        (self.down_of(i) > 0).then_some(self.ticks)
    }

    fn events_where(&self, f: impl Fn(&DomainEvent) -> bool) -> Vec<(u32, DomainEvent)> {
        self.log.iter().filter(|(_, e)| f(e)).cloned().collect()
    }

    fn downs(&self) -> Vec<(u32, DomainEvent)> {
        self.events_where(
            |e| matches!(e, DomainEvent::StatusApplied { status, .. } if status == &super::snapshot::KNOCKED_DOWN_ID.clone()),
        )
    }

    /// The `vulnerable` status of foe `i`: `(percent, remaining)`.
    fn vulnerable_of(&mut self, i: usize) -> Vec<(u32, u32)> {
        st(&mut self.e).enemies[i]
            .statuses
            .iter()
            .filter(|x| x.kind == StatusKind::Vulnerable)
            .map(|x| (u32::from(x.value_pct), x.remaining))
            .collect()
    }
}

/// The bit a listed step stamps (`limits.rs` names it once the rule lands).
const KNOCKDOWN: u16 = 1 << 4;
/// The bit a second-hit step stamps.
const SECOND_HIT: u16 = 1 << 5;

fn ended(r: &Rig) -> Vec<(u32, DomainEvent)> {
    r.events_where(|e| matches!(e, DomainEvent::KnockdownEnded { .. }))
}

fn applied_ticks(e: &DomainEvent) -> u32 {
    match e {
        DomainEvent::StatusApplied { duration_ticks, .. } => *duration_ticks,
        other => panic!("not a status: {other:?}"),
    }
}

/// Sets the number of path places taken by every player of the rig.
fn places(r: &mut Rig, taken: usize) {
    let s = st(&mut r.e);
    for i in 0..s.players.len() {
        let me = slot(u8::try_from(i).unwrap());
        if let Some(g) = s.players.career_mut(me).expertise.as_mut() {
            g.path = vec![1; taken].into_iter().collect();
        }
    }
}

impl Rig {
    /// Presses `presses` as `walk` does, then ticks until foe 0 is down.
    fn walk_stop_at_down(&mut self, presses: &str) {
        let base = self.depth();
        for (i, p) in presses.chars().enumerate() {
            self.tick(Input::default());
            self.tick(press(p == 'B'));
            let mut waited = 0;
            while usize::from(self.depth()) < usize::from(base) + i + 1 {
                self.tick(Input::default());
                waited += 1;
                assert!(waited < 300);
            }
        }
        let mut n = 0;
        while self.down_of(0) == 0 {
            self.tick(Input::default());
            n += 1;
            assert!(n < 60, "never down");
        }
    }
}

// ---- The knockdown steps ----

/// K1: a listed step's hit knocks a regular enemy down for the rules' length, as a hard control,
/// with `vulnerable`; an unlisted step's hit does not.
#[test]
fn a_listed_step_knocks_down() {
    let mut r = rig(&listed(&["AAB"]), 1);
    r.walk("AA", 0);
    assert_eq!(r.down_of(0), 0, "the unlisted steps before it down none");
    r.walk_stop_at_down("B");
    assert_eq!(r.down_of(0), 30, "the rules' length at the hit tick");
    let downs = r.downs();
    assert_eq!(downs.len(), 1, "one StatusApplied for the knockdown");
    assert_eq!(applied_ticks(&downs[0].1), 30);
    assert_eq!(r.vulnerable_of(0), vec![(20, 30)]);
    let at = r.ticks;
    r.idle(40);
    let end = ended(&r);
    assert_eq!(end.len(), 1);
    assert_eq!(end[0].0 - at, 30, "KnockdownEnded 30 ticks later");
    for presses in ["AAAB", "A", "AB", "AAAAB"] {
        let mut r = rig(&listed(&["AAB"]), 1);
        r.walk(presses, 40);
        assert!(r.downs().is_empty(), "{presses}");
        assert_eq!(r.down_of(0), 0, "{presses}");
    }
}

/// K2: whatever the base smash is, the style's knockdown lands; with a knockback it lands once.
#[test]
fn the_base_smash_does_not_matter() {
    let effects = [
        Value::Null,
        json!({ "type": "pull", "distance": 0, "ticks": 1 }),
        json!({ "type": "stun", "ticks": 5 }),
        json!({ "type": "bleed" }),
    ];
    for effect in effects {
        let mut r = rig(&listed(&["AAB"]).smash_effect(effect.clone()), 1);
        r.walk("AAB", 40);
        assert_eq!(r.downs().len(), 1, "{effect}");
    }
    let knockback = json!({ "type": "knockback", "distance": 0, "ticks": 1 });
    let mut r = rig(&listed(&["AAB"]).smash_effect(knockback), 1);
    r.walk("AA", 0);
    r.walk_stop_at_down("B");
    assert_eq!(r.down_of(0), 30, "knocked down once, 30 and not more");
    r.idle(5);
    assert_eq!(r.downs().len(), 1, "exactly one StatusApplied for the hit");
    assert_eq!(r.vulnerable_of(0).len(), 1, "no second vulnerable status");
    assert_eq!(r.vulnerable_of(0)[0].0, 20);
}

/// K3: what names a step.
#[test]
fn what_names_a_step() {
    let downs = |setup: Setup, presses: &str| {
        let mut r = rig(&setup, 1);
        r.walk(presses, 40);
        !r.downs().is_empty()
    };
    let smash_group = down_setup(vec![knock(json!([smashes()]), None, None)]);
    for presses in ["AB", "AAB", "AAAB"] {
        assert!(downs(smash_group.clone(), presses), "smashes {presses}");
    }
    let normal_group = down_setup(vec![knock(json!([normals()]), None, None)]);
    for presses in ["AA", "AAA"] {
        assert!(downs(normal_group.clone(), presses), "normals {presses}");
    }
    assert!(!downs(normal_group, "B"), "a smash is no normal step");
    let one = listed(&["AAB"]);
    assert!(downs(one.clone(), "AAB"));
    assert!(!downs(one.clone(), "AB"));
    assert!(!downs(one, "AAAB"));
    // Levels: a place adds a step, a later effect-only level adds none.
    let lv = down_setup(vec![knock(json!([path("AAB")]), None, None)])
        .level(0, vec![knock(json!([path("AAAB")]), None, None)])
        .level(1, vec![knock(json!([]), Some(30), None)]);
    for (taken, aaab) in [(0, false), (1, true), (2, true)] {
        for (presses, want) in [("AAB", true), ("AAAB", aaab)] {
            let mut r = rig(&lv, 1);
            places(&mut r, taken);
            r.walk(presses, 40);
            assert_eq!(!r.downs().is_empty(), want, "{taken} places, {presses}");
        }
    }
}

/// K4: who swings. The full-gauge attack, a companion's swing and a downed player down none.
#[test]
fn only_the_players_combo_swing_knocks_down() {
    let gauge = json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    let gauged = down_setup(vec![gauge, knock(json!([smashes()]), None, None)]);
    let mut r = rig(&gauged, 5);
    r.walk("B", 40);
    assert_eq!(r.downs().len(), 5, "control: a plain B downs the crowd");
    let mut r = rig(&gauged, 5);
    st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
    st(&mut r.e).players[ME].combat.step_flags = KNOCKDOWN | SECOND_HIT;
    r.walk("B", 40);
    assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 0, "spent");
    assert_eq!(
        st(&mut r.e).players[ME].combat.step_flags & (KNOCKDOWN | SECOND_HIT),
        0,
        "the spend clears the bits and stamps none"
    );
    assert!(r.downs().is_empty(), "the full-gauge attack downs none");

    for who in ["companion", "downed"] {
        let mut r = rig(&listed(&["AAB"]), 3);
        r.walk("AAB", 0);
        if who == "companion" {
            st(&mut r.e).runs[0].owner = EntityId(u32::MAX - 1);
        } else {
            st(&mut r.e).players[ME].hp = 0;
        }
        r.idle(40);
        assert!(r.downs().is_empty(), "{who} downs none");
    }
}

/// K5: the flag follows the step.
#[test]
fn the_knockdown_flag_follows_the_step() {
    let mut r = rig(&listed(&["AAB"]), 0);
    r.walk("A", 0);
    assert!(r.flags.iter().all(|f| f & KNOCKDOWN == 0), "not at A");
    let mut r = rig(&listed(&["AAB"]), 0);
    r.walk("AB", 0);
    assert!(r.flags.iter().all(|f| f & KNOCKDOWN == 0), "not at AB");
    let mut r = rig(&listed(&["AAB"]), 0);
    r.walk("AAB", 0);
    assert_ne!(
        st(&mut r.e).players[ME].combat.step_flags & KNOCKDOWN,
        0,
        "set at the start of AAB"
    );
    r.idle(2);
    assert_ne!(
        st(&mut r.e).players[ME].combat.step_flags & KNOCKDOWN,
        0,
        "kept"
    );
    r.reset_combo();
    r.walk("A", 0);
    assert_eq!(
        st(&mut r.e).players[ME].combat.step_flags & KNOCKDOWN,
        0,
        "cleared at the next step's start"
    );
    // A down clears it.
    let mut r = rig(&listed(&["AAB"]), 0);
    st(&mut r.e).players[ME].combat.step_flags = KNOCKDOWN | 1;
    let Run::V2 { world, state, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    super::player::stand_down(world, state, ME, &mut Vec::new());
    assert_eq!(state.players[ME].combat.step_flags, 0, "a down clears it");
    // A step that is not listed leaves it clear.
    let mut r = rig(&listed(&["AAAB"]), 0);
    r.walk("AAB", 5);
    assert!(r.flags.iter().all(|f| f & KNOCKDOWN == 0));
}

/// K5: a savepoint written mid-step with the bit set restores, and the two hash alike on every
/// later tick.
#[test]
fn a_savepoint_keeps_the_knockdown_bit() {
    let setup = listed(&["AAB"]);
    let mut a = rig(&setup, 1);
    a.walk("AAB", 0);
    assert_ne!(st(&mut a.e).players[ME].combat.step_flags & KNOCKDOWN, 0);
    let mut b = restored_rig(&a, &setup);
    assert_eq!(
        st(&mut b.e).players[ME].combat.step_flags & KNOCKDOWN,
        KNOCKDOWN
    );
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

fn restored_rig(a: &Rig, setup: &Setup) -> Rig {
    let content = setup.content();
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let fresh = Engine::start_party_with(&run, &content, 1).expect("a run");
    let bytes = crate::savepoint::encode_state(&a.e);
    let (state, ledger, counted, stats) =
        crate::savepoint::decode_state(&bytes, &fresh).expect("the state decodes");
    Rig {
        e: fresh.with_saved(state, ledger, counted, stats),
        at: a.at.clone(),
        lead: 0,
        foes: a.foes.clone(),
        boss: a.boss,
        flags: Vec::new(),
        hurt: 0,
        steps: Vec::new(),
        dealt: 0,
        log: Vec::new(),
        ticks: 0,
        hp_cap: None,
        hps: Vec::new(),
        trace: None,
    }
}

/// K6: the hard-control list counts a listed knockdown with stuns; a stun-immune enemy is not
/// downed.
#[test]
fn a_listed_knockdown_is_a_hard_control() {
    let two = listed(&["AAB"]).rule("control_repeat_pcts", json!([100, 50]));
    let mut r = rig(&two, 1);
    r.walk("AAB", 0);
    r.until_down(0, 60).expect("the first knockdown");
    assert_eq!(r.down_of(0), 30);
    st(&mut r.e).enemies[0].control.knocked_down = 0;
    st(&mut r.e).enemies[0].stun_immune = 0;
    r.reset_combo();
    r.walk("AAB", 0);
    r.until_down(0, 60).expect("the second knockdown");
    assert_eq!(r.down_of(0), 15, "the second lasts 15 (C42)");
    st(&mut r.e).enemies[0].control.knocked_down = 0;
    st(&mut r.e).enemies[0].stun_immune = 0;
    r.reset_combo();
    let before = r.downs().len();
    r.walk("AAB", 0);
    r.idle(20);
    assert_eq!(r.downs().len(), before, "the third is refused");

    let mut r = rig(&listed(&["AAB"]), 1);
    st(&mut r.e).enemies[0].stun_immune = 10_000;
    r.walk("AAB", 40);
    assert!(r.downs().is_empty());
    assert_eq!(r.down_of(0), 0);
}

/// K7: co-op: only the player whose style names it downs.
#[test]
fn only_the_player_whose_style_names_it_downs() {
    let mut r = rig_party(&listed(&["AAB"]), 1, 3);
    let (at, facing) = {
        let s = st(&mut r.e);
        (s.players[ME].at, s.players[ME].facing)
    };
    for (i, style) in [1u8, 0, 1].into_iter().enumerate() {
        let me = slot(u8::try_from(i).unwrap());
        let s = st(&mut r.e);
        s.players[me].at = at;
        s.players[me].facing = facing;
        s.players.career_mut(me).expertise.as_mut().unwrap().style = Some(style);
    }
    r.walk_for(&[0, 2], "AAB", 40);
    assert!(r.downs().is_empty(), "players 0 and 2 down none");
    r.lead = 1;
    r.walk_for(&[1], "AAB", 40);
    assert_eq!(r.downs().len(), 1, "player 1's AAB downs the enemy");
}

// ---- The resisting target ----

use super::state::{EliteState, PartState, Stagger};
use std::sync::Arc;

/// The gauge a resisting target of the rig names, and the rules for it: every enemy def and every
/// boss names a `stagger_max` of `max`, a smash itself fills nothing.
fn arm_stagger(e: &mut Engine, max: u32) {
    let Run::V2 { world, state } = e.run_mut() else {
        panic!("the live rules");
    };
    let defs: Vec<_> = state.enemies.iter().map(|x| x.def).collect();
    let w = Arc::make_mut(world);
    w.tuning.stagger_smash = 0;
    w.tuning.stagger_refill_len = 0;
    w.has_stagger = true;
    for def in defs {
        w.defs.agent_mut(def).stagger_max = Some(max);
    }
    for b in &mut w.bosses {
        b.boss.stagger_max = Some(max);
    }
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

/// A rig of `n` elites with a gauge of `max`.
fn elite_rig(setup: &Setup, n: u32, max: u32) -> Rig {
    let mut r = rig(setup, n);
    for i in 0..n as usize {
        make_elite(&mut r, i);
    }
    arm_stagger(&mut r.e, max);
    r
}

fn elite_gauge(r: &mut Rig, i: usize) -> (u32, u16) {
    let g = st(&mut r.e).enemies[i]
        .elite
        .as_ref()
        .expect("an elite")
        .stagger;
    (g.gauge, g.staggered)
}

/// A rig with a boss held `px` ahead of the lead, `parts` parts in the swing and a gauge of 100.
fn boss_rig(setup: &Setup, px: i32, parts: usize, stagger: u16, shield: u32) -> Rig {
    let mut r = rig(setup, 0);
    let mut n = 0;
    while st(&mut r.e).boss.is_none() && n < 40_000 {
        r.tick(Input::default());
        n += 1;
    }
    arm_stagger(&mut r.e, 100);
    let s = st(&mut r.e);
    let parts32 = u32::try_from(parts).expect("a few parts");
    let ids: Vec<EntityId> = (0..parts32).map(|k| EntityId(s.next_id + k)).collect();
    s.next_id += parts32;
    let b = s.boss.as_mut().expect("a boss");
    b.invulnerable = 0;
    b.stagger.staggered = 0;
    let kind = b.kind;
    b.parts = ids
        .into_iter()
        .map(|id| PartState {
            id,
            name: crate::id::ContentId::from("horn"),
            kind,
            hp: BIG,
            max_hp: BIG,
            defence: 0,
            offset: Point::default(),
            radius: Fx::px(20).0,
            statuses: Default::default(),
        })
        .collect();
    r.boss = Some(BossMode {
        px,
        stagger,
        part: false,
        shield,
    });
    r
}

fn boss_gauge(r: &mut Rig) -> u32 {
    st(&mut r.e).boss.as_ref().expect("a boss").stagger.gauge
}

/// A smash with two boxed active phases, a recovery between them.
fn two_phases(keeps_hits: bool) -> Value {
    let phase = json!({ "kind": "active", "ticks": 2, "type": "slash", "damage": 10,
        "hit_box": { "type": "circle", "radius": 20_000,
                     "offset": { "forward": 0, "right": 0 } } });
    let mut second = phase.clone();
    second["keeps_hits"] = json!(keeps_hits);
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 3 }, phase,
        { "kind": "recovery", "ticks": 2 }, second,
        { "kind": "recovery", "ticks": 3 }] })
}

/// S1: a listed step's hit on an elite adds the knockdown's value once and does not down it; an
/// unlisted step adds none.
#[test]
fn a_listed_step_fills_an_elite() {
    let mut r = elite_rig(&listed(&["AAB"]), 1, 100);
    r.walk("AAB", 40);
    assert_eq!(elite_gauge(&mut r, 0), (5, 0));
    assert_eq!(r.down_of(0), 0, "an elite is not downed");
    assert!(r.downs().is_empty());
    let mut r = elite_rig(&listed(&["AAAB"]), 1, 100);
    r.walk("AAB", 40);
    assert_eq!(elite_gauge(&mut r, 0), (0, 0), "an unlisted step adds 0");
}

/// S2: the boss's body and its parts each take the value once per landed hit, into one gauge.
#[test]
fn a_listed_step_fills_the_boss_and_its_parts() {
    let mut r = boss_rig(&listed(&["AAB"]), 24, 0, 0, 0);
    r.walk("AAB", 40);
    assert_eq!(boss_gauge(&mut r), 5, "the body");

    // A part's hit fills its boss's gauge (C12): the body is out of reach.
    let mut r = boss_rig(&listed(&["AAB"]), 24, 1, 0, 0);
    r.boss = Some(BossMode {
        part: true,
        ..r.boss.unwrap()
    });
    r.walk("AAB", 40);
    assert_eq!(boss_gauge(&mut r), 5, "a part");

    // The body and two parts in one swing: 15.
    let mut r = boss_rig(&listed(&["AAB"]), 24, 2, 0, 0);
    r.walk("AAB", 40);
    assert_eq!(boss_gauge(&mut r), 15, "body and two parts");

    // An active phase starts a new hit list, so a second phase is a second landed hit: each lands
    // the value once. A phase that keeps its hits lands none again.
    let mut r = boss_rig(
        &listed(&["AAB"]).attack("AAB", two_phases(false)),
        24,
        2,
        0,
        0,
    );
    r.walk("AAB", 60);
    assert_eq!(boss_gauge(&mut r), 30, "one value per landed hit");
    let mut r = boss_rig(
        &listed(&["AAB"]).attack("AAB", two_phases(true)),
        24,
        2,
        0,
        0,
    );
    r.walk("AAB", 60);
    assert_eq!(
        boss_gauge(&mut r),
        15,
        "a phase that keeps its hits adds nothing"
    );

    // A staggered boss and an invulnerable one take none.
    let mut r = boss_rig(&listed(&["AAB"]), 24, 2, 600, 0);
    r.walk("AAB", 40);
    assert_eq!(boss_gauge(&mut r), 0, "staggered");
    let mut r = boss_rig(&listed(&["AAB"]), 24, 2, 0, 600);
    r.walk("AAB", 40);
    assert_eq!(boss_gauge(&mut r), 0, "invulnerable");
}

/// S3: with a knockback smash the listed step adds the knockdown's value once: 10 + 5.
#[test]
fn a_knockback_smash_fills_once() {
    let knockback = json!({ "type": "knockback", "distance": 0, "ticks": 1 });
    let mut r = elite_rig(&listed(&["AAB"]).smash_effect(knockback.clone()), 1, 100);
    r.walk("AAB", 40);
    assert_eq!(elite_gauge(&mut r, 0).0, 15, "10 + 5, not 20");
    let mut r = elite_rig(&listed(&["AAAB"]).smash_effect(knockback), 1, 100);
    r.walk("AAB", 40);
    assert_eq!(elite_gauge(&mut r, 0).0, 15, "an unlisted step: as at Base");
}

/// S4: the Breaker scales the fill like any other.
#[test]
fn the_breaker_scales_the_fill() {
    let breaker = json!({ "type": "breaker", "effects": [{ "type": "stagger_pct", "pct": 200 }] });
    let setup = down_setup(vec![knock(json!([path("AAB")]), None, None), breaker]);
    let mut r = elite_rig(&setup, 1, 100);
    r.walk("AAB", 40);
    assert_eq!(elite_gauge(&mut r, 0), (10, 0), "5 doubled");
    let mut r = elite_rig(&setup, 1, 10);
    r.walk("AAB", 0);
    let mut staggered = false;
    for _ in 0..40 {
        staggered |= elite_gauge(&mut r, 0).1 > 0;
        r.tick(Input::default());
    }
    assert!(staggered, "a fill that fills the gauge staggers it");
}

/// S5: no value, no stagger; no gauge named anywhere, no fill and no panic.
#[test]
fn no_value_no_fill() {
    let none = listed(&["AAB"]).rule("stagger_values", json!({ "knockback": 10 }));
    let mut r = elite_rig(&none, 1, 100);
    r.walk("AAB", 40);
    assert_eq!(elite_gauge(&mut r, 0), (0, 0));
    // No gauge is named by any elite or boss: the rules' `has_stagger` stays off.
    let mut r = rig(&listed(&["AAB"]), 1);
    make_elite(&mut r, 0);
    r.walk("AAB", 40);
    assert_eq!(elite_gauge(&mut r, 0), (0, 0));
}

/// S6: the full-gauge attack and a companion fill nothing.
#[test]
fn the_full_gauge_attack_and_a_companion_fill_nothing() {
    let gauge = json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    let setup = down_setup(vec![gauge, knock(json!([smashes()]), None, None)]);
    let mut r = elite_rig(&setup, 1, 100);
    r.walk("B", 40);
    assert_eq!(elite_gauge(&mut r, 0).0, 5, "control: a plain B fills");
    let mut r = elite_rig(&setup, 1, 100);
    st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
    r.walk("B", 40);
    assert_eq!(
        elite_gauge(&mut r, 0).0,
        0,
        "the full-gauge attack fills none"
    );
    let mut r = elite_rig(&listed(&["AAB"]), 1, 100);
    r.walk("AAB", 0);
    st(&mut r.e).runs[0].owner = EntityId(u32::MAX - 1);
    r.idle(40);
    assert_eq!(elite_gauge(&mut r, 0).0, 0, "a companion fills none");
}

// ---- The down bonus ----

/// The hit points the foe loses to the last press of `presses` when it is (`downed`) down and
/// (`vulnerable`) carries a `vulnerable` of 20, with player `who` swinging.
fn hit_damage(setup: &Setup, presses: &str, downed: bool, vulnerable: bool) -> u64 {
    let mut r = rig(setup, 1);
    prepare_foe(&mut r, downed, vulnerable);
    r.walk(presses, 40);
    r.dealt
}

fn prepare_foe(r: &mut Rig, downed: bool, vulnerable: bool) {
    let s = st(&mut r.e);
    if downed {
        s.enemies[0].control.knocked_down = 1_000;
    }
    if vulnerable {
        let id = s.players.id(ME);
        s.add_status(
            super::entity::Who::Enemy(0),
            StatusKind::Vulnerable,
            id,
            20,
            1_000,
            &mut Vec::new(),
        );
    }
}

/// The style names the bonus (or nothing), and the smash has no effect of its own: a bleed would
/// add damage over time to the comparison.
fn styled(pct: Option<u32>) -> Setup {
    down_setup(pct.map(bonus).into_iter().collect()).smash_effect(Value::Null)
}

/// B1: the style's bonus replaces the rules' for that player's smash hits on a downed enemy.
#[test]
fn the_style_bonus_replaces_the_rules() {
    let style = styled(Some(50));
    let y0 = hit_damage(&style, "B", false, false);
    assert!(y0 > 0);
    // `vulnerable` 20 and the bonus 50 make (100+20)*(100+50)/100 - 100 = 80 percent in all.
    assert_eq!(hit_damage(&style, "B", true, true), y0 * 180 / 100);
    // Not +25 (the rules') and not +50 alone.
    assert_ne!(hit_damage(&style, "B", true, true), y0 * 150 / 100);
    // The same player's A hit takes neither: only `vulnerable`.
    let a0 = hit_damage(&style, "A", false, false);
    assert_eq!(hit_damage(&style, "A", true, true), a0 * 120 / 100);
    // A standing enemy takes none.
    assert_eq!(hit_damage(&style, "B", false, true), y0 * 120 / 100);
}

/// B2: the style's number may be below the rules', and works with the rules' key absent.
#[test]
fn the_style_bonus_may_be_lower_or_stand_alone() {
    let y0 = hit_damage(&styled(None), "B", false, false);
    assert_eq!(
        hit_damage(&styled(Some(10)), "B", true, false),
        y0 * 110 / 100
    );
    assert_eq!(hit_damage(&styled(None), "B", true, false), y0 * 125 / 100);
    let bare = styled(Some(50)).rule("down_bonus_pct", Value::Null);
    assert_eq!(hit_damage(&bare, "B", true, false), y0 * 150 / 100);
}

/// B3: per player: only the player whose style names it takes the style's number.
#[test]
fn the_bonus_is_the_players_own() {
    let setup = styled(Some(50));
    let swing = |who: u8, downed: bool| {
        let mut r = rig_party(&setup, 1, 3);
        let (at, facing) = {
            let s = st(&mut r.e);
            (s.players[ME].at, s.players[ME].facing)
        };
        for (i, style) in [1u8, 0, 1].into_iter().enumerate() {
            let me = slot(u8::try_from(i).unwrap());
            let s = st(&mut r.e);
            s.players[me].at = at;
            s.players[me].facing = facing;
            s.players.career_mut(me).expertise.as_mut().unwrap().style = Some(style);
        }
        r.lead = who;
        prepare_foe(&mut r, downed, false);
        r.walk_for(&[who], "B", 40);
        r.dealt
    };
    for (who, pct) in [(0u8, 25u64), (1, 50)] {
        let y0 = swing(who, false);
        assert_eq!(swing(who, true), y0 * (100 + pct) / 100, "player {who}");
    }
}

/// B4: an enemy a knockback smash downed takes the style's bonus from the next smash.
#[test]
fn a_knockback_downed_enemy_takes_the_style_bonus() {
    let knockback = json!({ "type": "knockback", "distance": 0, "ticks": 1 });
    // A long knockdown, so it outlasts the combo's reset.
    let setup = styled(Some(50))
        .smash_effect(knockback)
        .rule("down_ticks", json!(180));
    let y0 = hit_damage(&setup, "B", false, false);
    let mut r = rig(&setup, 1);
    r.walk("B", 0);
    r.until_down(0, 60).expect("the knockback knocks it down");
    r.reset_combo();
    r.dealt = 0;
    r.walk("B", 0);
    assert_ne!(r.down_of(0), 0, "still down");
    r.idle(5);
    // `vulnerable` 20 from the knockdown and the bonus 50.
    assert_eq!(r.dealt, y0 * 180 / 100);
}

/// B5: the kind named at a place only applies once the place is taken.
#[test]
fn the_bonus_follows_the_places_taken() {
    let setup = styled(None).level(0, vec![bonus(50)]);
    let y0 = hit_damage(&setup, "B", false, false);
    for (taken, pct) in [(0usize, 25u64), (1, 50)] {
        let mut r = rig(&setup, 1);
        places(&mut r, taken);
        prepare_foe(&mut r, true, false);
        r.walk("B", 40);
        assert_eq!(r.dealt, y0 * (100 + pct) / 100, "{taken} places");
    }
}

/// B6: a style naming knockdown steps and no bonus keeps the rules' value.
#[test]
fn a_style_without_a_bonus_keeps_the_rules() {
    let setup = listed(&["AAB"]).smash_effect(Value::Null);
    let y0 = hit_damage(&setup, "B", false, false);
    assert_eq!(hit_damage(&setup, "B", true, false), y0 * 125 / 100);
}

// ---- vulnerable_after ----

fn lasting(paths: &[&str], after: u32) -> Setup {
    down_setup(vec![knock(
        json!(paths.iter().map(|p| path(p)).collect::<Vec<_>>()),
        Some(after),
        None,
    )])
}

/// V1: the knockdown's `vulnerable` outlasts it by the effect's ticks.
#[test]
fn the_vulnerable_status_outlasts_the_knockdown() {
    let mut r = rig(&lasting(&["AAB"], 60), 1);
    r.walk("AA", 0);
    r.walk_stop_at_down("B");
    assert_eq!(r.down_of(0), 30);
    assert_eq!(
        r.vulnerable_of(0),
        vec![(20, 90)],
        "30 + 60 at the hit tick"
    );
    let hit = r.ticks;
    for t in 1..=95u32 {
        r.tick(Input::default());
        let present = !r.vulnerable_of(0).is_empty();
        assert_eq!(present, t < 90, "tick {t} after the hit");
        if t == 30 {
            let end = ended(&r);
            assert_eq!(end.len(), 1);
            assert_eq!(end[0].0 - hit, 30, "the enemy stands at tick 30");
            assert!(present, "and is still vulnerable");
        }
    }

    // A hit at tick 80 takes the +20 percent.
    let step_a = lasting(&["A"], 60).smash_effect(Value::Null);
    let a0 = hit_damage(&step_a, "A", false, false);
    let mut r = rig(&step_a, 1);
    r.walk_stop_at_down("A");
    r.idle(55);
    r.dealt = 0;
    r.walk("A", 0);
    r.idle(20);
    assert!(r.dealt > 0);
    assert_eq!(r.dealt, a0 * 120 / 100, "the +20 percent at tick ~80");
}

/// V2: only the knockdowns of listed steps carry it.
#[test]
fn only_listed_knockdowns_are_extended() {
    let knockback = json!({ "type": "knockback", "distance": 0, "ticks": 1 });
    // A knockback step that is not listed: the plain 30.
    let mut r = rig(&lasting(&["AAAB"], 60).smash_effect(knockback.clone()), 1);
    r.walk("AA", 0);
    r.walk_stop_at_down("B");
    assert_eq!(r.vulnerable_of(0), vec![(20, 30)], "no extension");
    // A listed knockback step carries it.
    let mut r = rig(&lasting(&["AAB"], 60).smash_effect(knockback), 1);
    r.walk("AA", 0);
    r.walk_stop_at_down("B");
    assert_eq!(
        r.vulnerable_of(0),
        vec![(20, 90)],
        "the listed step extends"
    );
}

/// V3: a second listed hit on a downed enemy keeps the longer remainder, one status. (The enemy
/// is set to 29 ticks left when B is pressed, the longest that a longer knockdown still lengthens.)
#[test]
fn a_lengthened_knockdown_keeps_the_longer_remainder() {
    let mut r = rig(&lasting(&["AAB"], 60), 1);
    r.walk("AA", 0);
    {
        let s = st(&mut r.e);
        s.enemies[0].control.knocked_down = 29;
        let id = s.players.id(ME);
        s.add_status(
            super::entity::Who::Enemy(0),
            StatusKind::Vulnerable,
            id,
            20,
            29,
            &mut Vec::new(),
        );
    }
    r.tick(Input::default());
    r.tick(press(true));
    let mut n = 0;
    while r.vulnerable_of(0).first().is_none_or(|v| v.1 < 50) {
        r.tick(Input::default());
        n += 1;
        assert!(n < 29, "never lengthened: {:?}", r.vulnerable_of(0));
    }
    let held = r.vulnerable_of(0);
    assert_eq!(held.len(), 1, "one vulnerable status, not stacked");
    assert_eq!(held[0], (20, 90), "max(held, 30 + 60)");
}

/// V4: with no rules' percent the knockdown adds no status, as at Base.
#[test]
fn no_percent_no_status() {
    let setup = listed(&["AAB"]).rule("vulnerable_pcts", Value::Null);
    let mut r = rig(&setup, 1);
    r.walk("AA", 0);
    r.walk_stop_at_down("B");
    assert!(r.vulnerable_of(0).is_empty());
    assert_eq!(r.down_of(0), 30);
}

/// V5: a resisting elite gets no status from it.
#[test]
fn an_elite_gets_no_vulnerable_status() {
    let mut r = elite_rig(&lasting(&["AAB"], 60), 1, 100);
    r.walk("AAB", 40);
    assert!(r.vulnerable_of(0).is_empty());
    assert_eq!(r.down_of(0), 0);
}

// ---- The second hit ----

fn second(knock_paths: &[&str], hit: Option<(&[&str], u32)>) -> Setup {
    let paths = |p: &[&str]| json!(p.iter().map(|x| path(x)).collect::<Vec<_>>());
    down_setup(vec![knock(
        paths(knock_paths),
        None,
        hit.map(|(steps, pct)| (paths(steps), pct)),
    )])
    .smash_effect(Value::Null)
}

const KD: [&str; 3] = ["AAAB", "AAAAB", "AAAAAB"];

fn prepare_foes(r: &mut Rig, downed: &[bool]) {
    for (i, &down) in downed.iter().enumerate() {
        let s = st(&mut r.e);
        if down {
            s.enemies[i].control.knocked_down = 1_000;
            let id = s.players.id(ME);
            s.add_status(
                super::entity::Who::Enemy(i),
                StatusKind::Vulnerable,
                id,
                20,
                1_000,
                &mut Vec::new(),
            );
        }
    }
}

impl Rig {
    /// The damage of every hit foe `i` took, in order.
    fn damages_of(&mut self, i: usize) -> Vec<u32> {
        let id = self.foes[i];
        self.log
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit { target, damage, .. } if *target == id => Some(*damage),
                _ => None,
            })
            .collect()
    }
}

/// The damage of each hit each of `downed.len()` foes took over `presses`, the foes pre-set down
/// or standing.
fn damages(setup: &Setup, presses: &str, downed: &[bool]) -> Vec<Vec<u32>> {
    let mut r = rig(setup, u32::try_from(downed.len()).unwrap());
    prepare_foes(&mut r, downed);
    r.walk(presses, 40);
    (0..downed.len()).map(|i| r.damages_of(i)).collect()
}

fn with_hit(pct: u32) -> Setup {
    second(&KD, Some((&["AAAAAB"], pct)))
}

/// H1: a downed enemy takes the swing's damage and the percent of it; a standing one takes one
/// hit and is downed by it, with no second.
#[test]
fn a_downed_enemy_is_hit_a_second_time() {
    let plain = damages(&second(&KD, None), "AAAAAB", &[true]);
    let with = damages(&with_hit(50), "AAAAAB", &[true]);
    assert_eq!(with[0].len(), plain[0].len() + 1, "one more hit");
    let n = with[0].len();
    let (first, again) = (with[0][n - 2], with[0][n - 1]);
    assert_eq!(first, plain[0][n - 2], "the swing's own hit is unchanged");
    // Half of it, each with the down bonus and `vulnerable` applied (a rounding of 1 at most).
    assert!(
        again.abs_diff(first / 2) <= 1 && again >= 1,
        "{first} {again}"
    );
    assert!(first > again);

    let standing = damages(&with_hit(50), "AAAAAB", &[false]);
    let control = damages(&second(&KD, None), "AAAAAB", &[false]);
    assert_eq!(
        standing[0].len(),
        control[0].len(),
        "one hit on a standing foe"
    );
    let mut r = rig(&with_hit(50), 1);
    r.walk("AAAAAB", 40);
    assert_eq!(r.downs().len(), 1, "and it is downed by it");
}

/// H2: the scope: a knockdown step that is no second-hit step hits once; the flag is the second-
/// hit step's own.
#[test]
fn only_a_second_hit_step_hits_twice() {
    for presses in ["AAAAB", "AAAB"] {
        let plain = damages(&second(&KD, None), presses, &[true]);
        let with = damages(&with_hit(50), presses, &[true]);
        assert_eq!(with[0].len(), plain[0].len(), "{presses}: one hit");
    }
    let mut r = rig(&with_hit(50), 0);
    r.walk("AAAAB", 0);
    assert!(r.flags.iter().all(|f| f & SECOND_HIT == 0), "not at AAAAB");
    let mut r = rig(&with_hit(50), 0);
    r.walk("AAAAAB", 0);
    assert_ne!(
        st(&mut r.e).players[ME].combat.step_flags & SECOND_HIT,
        0,
        "set at the start of AAAAAB"
    );
    r.reset_combo();
    r.walk("A", 0);
    assert_eq!(
        st(&mut r.e).players[ME].combat.step_flags & SECOND_HIT,
        0,
        "cleared at the next step's start"
    );
    let mut r = rig(&with_hit(50), 0);
    st(&mut r.e).players[ME].combat.step_flags = SECOND_HIT | KNOCKDOWN;
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    super::player::stand_down(world, state, ME, &mut Vec::new());
    assert_eq!(state.players[ME].combat.step_flags, 0, "a down clears it");
}

fn rehit_attack() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 2 },
        { "kind": "active", "ticks": 10, "type": "slash", "damage": 10, "rehit_ticks": 3,
          "hit_box": { "type": "circle", "radius": 20_000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 4 }] })
}

/// H3: once per swing: a run that lands on the downed enemy again pays it on the first landing
/// only; of two crowd enemies, one down and one standing, one gets it.
#[test]
fn the_second_hit_is_paid_once_per_swing() {
    let with = with_hit(50).attack("AAAAAB", rehit_attack());
    let plain = second(&KD, None).attack("AAAAAB", rehit_attack());
    let a = damages(&with, "AAAAAB", &[true]);
    let b = damages(&plain, "AAAAAB", &[true]);
    assert!(
        b[0].len() >= 3 + 5,
        "the swing lands more than twice: {:?}",
        b[0]
    );
    assert_eq!(
        a[0].len(),
        b[0].len() + 1,
        "one second hit, however many landings"
    );
    let a = damages(&with, "AAAAAB", &[true, false]);
    let b = damages(&plain, "AAAAAB", &[true, false]);
    assert_eq!(a[0].len(), b[0].len() + 1, "the downed one pays it");
    assert_eq!(a[1].len(), b[1].len(), "the standing one does not");
}

/// H4: who: an elite, the boss and a part never get one; neither do the full-gauge attack, a
/// companion's swing, a downed player's.
#[test]
fn the_second_hit_is_a_regular_enemys_and_a_players_combo_swing() {
    // An elite held down by hand.
    let count = |setup: &Setup| {
        let mut r = elite_rig(setup, 1, 1_000_000);
        st(&mut r.e).enemies[0].control.knocked_down = 1_000;
        r.walk("AAAAAB", 40);
        r.damages_of(0).len()
    };
    assert_eq!(count(&with_hit(50)), count(&second(&KD, None)), "an elite");
    // The boss and a part.
    let boss = |setup: &Setup| {
        let mut r = boss_rig(setup, 24, 1, 0, 0);
        r.walk("AAAAAB", 40);
        let id = st(&mut r.e).boss.as_ref().unwrap().id;
        r.log
            .iter()
            .filter(|(_, e)| matches!(e, DomainEvent::Hit { target, .. } if *target == id))
            .count()
    };
    assert_eq!(boss(&with_hit(50)), boss(&second(&KD, None)), "the boss");
    // A companion's swing and a downed player's.
    for who in ["companion", "downed"] {
        let run = |setup: &Setup| {
            let mut r = rig(setup, 1);
            prepare_foes(&mut r, &[true]);
            r.walk("AAAAAB", 0);
            if who == "companion" {
                st(&mut r.e).runs[0].owner = EntityId(u32::MAX - 1);
            } else {
                st(&mut r.e).players[ME].hp = 0;
            }
            r.idle(40);
            r.damages_of(0).len()
        };
        assert_eq!(run(&with_hit(50)), run(&second(&KD, None)), "{who}");
    }
    // The full-gauge attack.
    let gauge = json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    let all = |hit: bool| {
        let k = knock(
            json!([smashes()]),
            None,
            hit.then(|| (json!([smashes()]), 50)),
        );
        let setup = down_setup(vec![gauge.clone(), k]).smash_effect(Value::Null);
        let mut r = rig(&setup, 1);
        prepare_foes(&mut r, &[true]);
        st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
        r.walk("B", 40);
        r.damages_of(0).len()
    };
    assert_eq!(all(true), all(false), "the full-gauge attack");
}

/// H5: a second hit that kills reports one death, credited to the player, and no knockdown end.
#[test]
fn a_second_hit_can_kill() {
    let setup = with_hit(50);
    // The smash's own damage on a downed enemy, from a run with no second hit.
    let first = *damages(&second(&KD, None), "AAAAAB", &[true])[0]
        .last()
        .expect("a hit");
    let mut r = rig(&setup, 1);
    prepare_foes(&mut r, &[true]);
    st(&mut r.e).players[ME].crit_chance_pct = 0;
    r.walk("AAAAA", 0);
    // The first hit leaves a quarter of itself, the second (half of it) finishes the enemy.
    r.hp_cap = Some(first + first / 4);
    r.tick(Input::default());
    r.tick(press(true));
    r.idle(40);
    let id = r.foes[0];
    let deaths: Vec<_> =
        r.events_where(|e| matches!(e, DomainEvent::Died { entity, .. } if *entity == id));
    assert_eq!(deaths.len(), 1, "one death");
    let me = st(&mut r.e).players.id(ME);
    match &deaths[0].1 {
        DomainEvent::Died { killer, .. } => assert_eq!(*killer, Some(me), "credit"),
        _ => unreachable!(),
    }
    assert!(ended(&r).is_empty(), "no KnockdownEnded for the dead");
}

/// H6: the numbers: at least 1 when the swing deals damage, none when it deals none, and ten
/// times at 1,000 percent.
#[test]
fn the_second_hit_has_a_floor_and_scales() {
    let attack = |dmg: u32| {
        json!({ "inline": [
            { "kind": "wind_up", "ticks": 2 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": dmg,
              "hit_box": { "type": "circle", "radius": 20_000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 4 }] })
    };
    let run = |pct: u32, dmg: u32| {
        let setup = with_hit(pct).attack("AAAAAB", attack(dmg));
        let d = damages(&setup, "AAAAAB", &[true]);
        let plain = damages(
            &second(&KD, None).attack("AAAAAB", attack(dmg)),
            "AAAAAB",
            &[true],
        );
        (d[0].clone(), plain[0].len())
    };
    let (d, plain) = run(1, 10);
    assert_eq!(d.len(), plain + 1);
    assert_eq!(d[d.len() - 1], 1, "the floor");
    let (d, plain) = run(1_000, 10);
    assert_eq!(d.len(), plain + 1);
    assert_eq!(d[d.len() - 1], d[d.len() - 2] * 10, "ten times");
    // A swing of 0 cannot be written (an attack phase's damage is 1 to 1,000,000), so the rule's
    // own guard for it has no case here.
}

/// H7: co-op: only the players whose style names it get the hit, each its own.
#[test]
fn each_player_pays_their_own_second_hit() {
    let run = |styles: [u8; 3], who: &[u8], setup: &Setup| {
        let mut r = rig_party(setup, 1, 3);
        let (at, facing) = {
            let s = st(&mut r.e);
            (s.players[ME].at, s.players[ME].facing)
        };
        for (i, style) in styles.into_iter().enumerate() {
            let me = slot(u8::try_from(i).unwrap());
            let s = st(&mut r.e);
            s.players[me].at = at;
            s.players[me].facing = facing;
            s.players.career_mut(me).expertise.as_mut().unwrap().style = Some(style);
        }
        prepare_foes(&mut r, &[true]);
        r.walk_for(who, "AAAAAB", 40);
        r.damages_of(0).len()
    };
    let (w, p) = (with_hit(50), second(&KD, None));
    // Players 0 and 1 swing; only player 1 names it.
    assert_eq!(run([1, 0, 1], &[0, 1], &w), run([1, 0, 1], &[0, 1], &p) + 1);
    // Both name it.
    assert_eq!(run([0, 0, 1], &[0, 1], &w), run([0, 0, 1], &[0, 1], &p) + 2);
}

/// H8: a later level's second hit replaces the earlier scope.
#[test]
fn a_later_level_replaces_the_second_hit_scope() {
    let own = knock(
        json!([path("AAAAB"), path("AAAAAB")]),
        None,
        Some((json!([path("AAAAAB")]), 50)),
    );
    let place = knock(json!([]), None, Some((json!([path("AAAAB")]), 80)));
    let keep = knock(json!([]), Some(30), None);
    let setup = down_setup(vec![own.clone()])
        .smash_effect(Value::Null)
        .level(0, vec![place])
        .level(1, vec![keep]);
    let plain = down_setup(vec![knock(
        json!([path("AAAAB"), path("AAAAAB")]),
        None,
        None,
    )])
    .smash_effect(Value::Null);
    let extra = |taken: usize, presses: &str| {
        let count = |setup: &Setup| {
            let mut r = rig(setup, 1);
            places(&mut r, taken);
            prepare_foes(&mut r, &[true]);
            r.walk(presses, 40);
            r.damages_of(0)
        };
        let (a, b) = (count(&setup), count(&plain));
        a.len() - b.len()
    };
    assert_eq!(
        (extra(0, "AAAAAB"), extra(0, "AAAAB")),
        (1, 0),
        "before the place"
    );
    assert_eq!((extra(1, "AAAAAB"), extra(1, "AAAAB")), (0, 1), "with it");
    assert_eq!(
        (extra(2, "AAAAAB"), extra(2, "AAAAB")),
        (0, 1),
        "a place naming none keeps it"
    );
}

/// H9: a savepoint written mid-step with bit 5 set restores, and the two hash alike.
#[test]
fn a_savepoint_keeps_the_second_hit_bit() {
    let setup = with_hit(50);
    let mut a = rig(&setup, 1);
    a.walk("AAAAAB", 0);
    assert_ne!(st(&mut a.e).players[ME].combat.step_flags & SECOND_HIT, 0);
    let mut b = restored_rig(&a, &setup);
    assert_eq!(
        st(&mut b.e).players[ME].combat.step_flags & SECOND_HIT,
        SECOND_HIT
    );
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

// ---- The second hit inside the knockdown's window ----

/// A knockdown by `AAB` (and `AAAAAB`, which a second-hit step must be) that outlasts the fall by
/// 300 ticks, and a second-hit step `AAAAAB`.
fn windowed(hit: bool) -> Setup {
    let paths = |p: &[&str]| json!(p.iter().map(|x| path(x)).collect::<Vec<_>>());
    down_setup(vec![knock(
        paths(&["AAB", "AAAAAB"]),
        Some(300),
        hit.then(|| (paths(&["AAAAAB"]), 50)),
    )])
    .smash_effect(Value::Null)
}

impl Rig {
    /// Knocks foe 0 down with `AAB` and waits until it stands with its window still open.
    fn fall_and_stand(&mut self) {
        self.walk_stop_at_down("AAB");
        let mut n = 0;
        while self.down_of(0) > 0 {
            self.tick(Input::default());
            n += 1;
            assert!(n < 100, "never stands");
        }
        assert!(!self.vulnerable_of(0).is_empty(), "the window is open");
    }

    /// The hits foe 0 takes from `AAAAAB` pressed from the combat root.
    fn swing_hits(&mut self) -> usize {
        let before = self.damages_of(0).len();
        self.reset_combo();
        self.walk("AAAAAB", 40);
        self.damages_of(0).len() - before
    }
}

/// W1: a foe that stood up with its knockdown's window open takes the second hit.
#[test]
fn a_second_hit_lands_after_the_fall_inside_the_window() {
    let mut plain = rig(&windowed(false), 1);
    plain.fall_and_stand();
    let one = plain.swing_hits();
    let mut r = rig(&windowed(true), 1);
    r.fall_and_stand();
    assert_eq!(r.swing_hits(), one + 1, "one more hit inside the window");
}

/// W2: once the window is over there is no second hit.
#[test]
fn a_second_hit_does_not_land_after_the_window_ends() {
    let mut r = rig(&windowed(true), 1);
    r.fall_and_stand();
    let mut n = 0;
    while !r.vulnerable_of(0).is_empty() {
        r.tick(Input::default());
        n += 1;
        assert!(n < 400, "the status never ends");
    }
    let mut plain = rig(&windowed(false), 1);
    plain.fall_and_stand();
    let mut n = 0;
    while !plain.vulnerable_of(0).is_empty() {
        plain.tick(Input::default());
        n += 1;
        assert!(n < 400);
    }
    assert_eq!(r.swing_hits(), plain.swing_hits());
}

/// W3: a `vulnerable` status of another source (a stun's, a skill's) opens no second hit.
#[test]
fn a_stun_or_skill_vulnerable_opens_no_second_hit() {
    let hits = |hit: bool| {
        let mut r = rig(&windowed(hit), 1);
        let s = st(&mut r.e);
        let id = s.players.id(ME);
        s.add_status(
            super::entity::Who::Enemy(0),
            StatusKind::Vulnerable,
            id,
            20,
            1_000,
            &mut Vec::new(),
        );
        r.walk("AAAAAB", 40);
        r.damages_of(0).len()
    };
    assert_eq!(hits(true), hits(false), "one hit on a foe that is not down");
}

/// W4: a savepoint taken inside the window restores it, so the restored run lands the second hit.
#[test]
fn a_savepoint_inside_the_window_restores_it() {
    let setup = windowed(true);
    let mut a = rig(&setup, 1);
    a.fall_and_stand();
    let mut b = restored_rig(&a, &setup);
    for tick in 0..20 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    let mut plain = rig(&windowed(false), 1);
    plain.fall_and_stand();
    plain.idle(20);
    let one = plain.swing_hits();
    assert_eq!(b.swing_hits(), one + 1, "the restored foe is still exposed");
}

impl Rig {
    fn exposed_of(&mut self, i: usize) -> u16 {
        st(&mut self.e).enemies[i].statuses.exposed
    }
}

/// W5: a fresh knockdown opens a window of the fall and the `vulnerable_after`; it counts down by
/// one a tick, ends with the knockdown's status and never falls below `knocked_down`.
#[test]
fn a_knockdown_opens_a_window_that_counts_down_with_its_status() {
    let mut r = rig(&lasting(&["AAB"], 60), 1);
    r.walk("AA", 0);
    r.walk_stop_at_down("B");
    assert_eq!(r.down_of(0), 30);
    assert_eq!(r.exposed_of(0), 90, "30 + 60 at the hit tick");
    for t in 1..=95u32 {
        r.tick(Input::default());
        let (down, window) = (r.down_of(0), r.exposed_of(0));
        assert!(window >= down, "tick {t}");
        assert_eq!(u32::from(window), 90u32.saturating_sub(t), "tick {t}");
        assert_eq!(
            window > 0,
            !r.vulnerable_of(0).is_empty(),
            "the window ends with the status, tick {t}"
        );
    }
}

/// W6: a lengthening knockdown raises the window to the longer one; one that lengthens nothing
/// leaves it.
#[test]
fn a_lengthening_knockdown_raises_the_window_and_another_leaves_it() {
    let mut r = rig(&lasting(&["AAB"], 60), 1);
    r.walk("AA", 0);
    {
        let s = st(&mut r.e);
        s.enemies[0].control.knocked_down = 29;
        s.enemies[0].statuses.exposed = 29;
    }
    r.tick(Input::default());
    r.tick(press(true));
    let mut n = 0;
    while r.exposed_of(0) < 50 {
        r.tick(Input::default());
        n += 1;
        assert!(n < 29, "never lengthened: {}", r.exposed_of(0));
    }
    assert_eq!(r.exposed_of(0), 90, "max(held, 30 + 60)");

    let mut r = rig(&lasting(&["AAB"], 60), 1);
    r.walk("AA", 0);
    {
        let s = st(&mut r.e);
        s.enemies[0].control.knocked_down = 30;
        s.enemies[0].statuses.exposed = 200;
    }
    r.tick(Input::default());
    r.tick(press(true));
    r.idle(3);
    assert!(
        r.exposed_of(0) > 150,
        "left alone, not set to 90: {}",
        r.exposed_of(0)
    );
}

/// W7: with no `vulnerable` percent in the rules the window is the fall alone; an elite gets none.
#[test]
fn the_window_is_the_fall_without_the_status_and_an_elite_has_none() {
    let setup = listed(&["AAB"]).rule("vulnerable_pcts", Value::Null);
    let mut r = rig(&setup, 1);
    r.walk("AA", 0);
    r.walk_stop_at_down("B");
    assert_eq!(r.exposed_of(0), 30);

    let mut r = elite_rig(&lasting(&["AAB"], 60), 1, 100);
    r.walk("AAB", 40);
    assert_eq!(r.exposed_of(0), 0);
}

/// W8: the predicate reads the window and the fall, never a status: a foe with only a stun's or
/// a skill's `vulnerable` is not exposed.
#[test]
fn only_the_window_or_the_fall_makes_a_foe_exposed() {
    let mut r = rig(&windowed(true), 1);
    let s = st(&mut r.e);
    let id = s.players.id(ME);
    s.add_status(
        super::entity::Who::Enemy(0),
        StatusKind::Vulnerable,
        id,
        20,
        1_000,
        &mut Vec::new(),
    );
    assert!(!super::stun::exposed(&s.enemies[0]));
    s.enemies[0].statuses.exposed = 1;
    assert!(super::stun::exposed(&s.enemies[0]));
    s.enemies[0].statuses.exposed = 0;
    s.enemies[0].control.knocked_down = 1;
    s.enemies[0].statuses.exposed = 1;
    assert!(super::stun::exposed(&s.enemies[0]));
}

// ---- The smash damage percent ----

fn smash_pct(pct: u32) -> Value {
    json!({ "type": "smash_damage_pct", "pct": pct })
}

/// The style names the smash damage percent (or nothing), and the smash has no effect of its own.
fn smashing(own: Vec<Value>) -> Setup {
    down_setup(own).smash_effect(Value::Null)
}

/// A smash of one 16000 hit that every foe in reach takes once; no damage type, so no type bonus.
fn ring() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 2 },
        { "kind": "active", "ticks": 4, "damage": 16_000,
          "hit_box": { "type": "circle", "radius": 20_000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 4 }] })
}

/// The Tuna's smash: rings of 16000 on `B` and `AAAAAB`, 25 percent more per counted press, so
/// the deepest smash is 16000 x 225 / 100.
fn tuna_like(own: Vec<Value>) -> Setup {
    let mut s = smashing(own).attack("B", ring()).attack("AAAAAB", ring());
    s.factor = Some(25);
    s
}

/// What the smash alone deals: the presses of `presses` less the plain presses before it.
fn smash_damage(setup: &Setup, presses: &str) -> u64 {
    let before = hit_damage(setup, &presses[..presses.len() - 1], false, false);
    hit_damage(setup, presses, false, false) - before
}

/// S1: the percent scales the player's smash swings only, exactly (the swing's damage is fixed
/// when it starts, so the press bonus rides on the scaled number): 9000 against 36000 plain at
/// `AAAAAB`, 4000 against 16000 at `B`. A style naming no percent deals the plain 36000 and
/// 16000, which is Spring Tide and Encore.
#[test]
fn the_smash_percent_scales_the_smash_swings_only() {
    let plain = tuna_like(vec![]);
    let scaled = tuna_like(vec![smash_pct(25)]);
    assert_eq!(smash_damage(&plain, "AAAAAB"), 36_000);
    assert_eq!(smash_damage(&plain, "B"), 16_000);
    assert_eq!(smash_damage(&scaled, "AAAAAB"), 9_000);
    assert_eq!(smash_damage(&scaled, "B"), 4_000);
    // The normals' last press is no smash.
    for presses in ["A", "AAAAA"] {
        assert_eq!(
            hit_damage(&scaled, presses, false, false),
            hit_damage(&plain, presses, false, false),
            "{presses}"
        );
    }
    // A style naming only the down bonus is plain too.
    let bonus_only = tuna_like(vec![bonus(25)]);
    assert_eq!(smash_damage(&bonus_only, "AAAAAB"), 36_000);
    assert_eq!(smash_damage(&bonus_only, "B"), 16_000);
}

/// S2: a style naming no percent, one naming only the bonus and a percent of 100 deal the plain
/// amount.
#[test]
fn no_percent_or_a_hundred_changes_nothing() {
    let y = hit_damage(&smashing(vec![]), "AAAAAB", false, false);
    for own in [vec![bonus(25)], vec![smash_pct(100)]] {
        assert_eq!(hit_damage(&smashing(own), "AAAAAB", false, false), y);
    }
}

/// S3: the percent is the player's own: a party's other player, without the kind, deals the
/// plain amount in the same run.
#[test]
fn the_smash_percent_is_the_players_own() {
    let setup = smashing(vec![smash_pct(25)]);
    let swing = |who: u8, with: bool| {
        let mut r = rig_party(&setup, 1, 2);
        let (at, facing) = {
            let s = st(&mut r.e);
            (s.players[ME].at, s.players[ME].facing)
        };
        for (i, style) in [with, !with].into_iter().enumerate() {
            let me = slot(u8::try_from(i).unwrap());
            let s = st(&mut r.e);
            s.players[me].at = at;
            s.players[me].facing = facing;
            // Style 0 names the percent; no style names nothing.
            s.players.career_mut(me).expertise.as_mut().unwrap().style = style.then_some(0);
        }
        r.lead = who;
        r.walk_for(&[who], "B", 40);
        r.dealt
    };
    let plain = hit_damage(&smashing(vec![]), "B", false, false);
    assert_eq!(swing(0, false), plain);
    assert!(swing(0, true) < plain);
    assert_eq!(swing(1, true), plain);
}

/// S4: the percent follows the places taken.
#[test]
fn the_smash_percent_follows_the_places_taken() {
    let setup = smashing(vec![]).level(0, vec![smash_pct(25)]);
    let plain = hit_damage(&smashing(vec![]), "B", false, false);
    for (taken, scaled) in [(0usize, false), (1, true)] {
        let mut r = rig(&setup, 1);
        places(&mut r, taken);
        r.walk("B", 40);
        assert_eq!(r.dealt < plain, scaled, "{taken} places");
    }
}

/// S4b: a style change clears it: the same player on another style of the weapon deals the plain
/// smash, and back on the style it deals the scaled one.
#[test]
fn a_style_change_clears_the_smash_percent() {
    let setup = tuna_like(vec![smash_pct(25)]);
    for (style, want) in [(0u8, 4_000u64), (1, 16_000), (0, 4_000)] {
        let mut r = rig(&setup, 1);
        st(&mut r.e)
            .players
            .career_mut(slot(0))
            .expertise
            .as_mut()
            .expect("an expertise gauge")
            .style = Some(style);
        r.walk("B", 40);
        assert_eq!(r.dealt, want, "style {style}");
    }
}

/// S5: a savepoint taken mid-swing of a scaled smash restores the swing's damage percent and the
/// two runs hash alike on every later tick.
#[test]
fn a_savepoint_keeps_the_swings_smash_percent() {
    let setup = smashing(vec![smash_pct(25)]);
    let mut a = rig(&setup, 1);
    a.walk("AAAAAB", 0);
    let held: Vec<u32> = st(&mut a.e).runs.iter().map(|r| r.damage_pct).collect();
    assert!(held.contains(&25), "the smash swing runs at 25: {held:?}");
    let mut b = restored_rig(&a, &setup);
    let restored: Vec<u32> = st(&mut b.e).runs.iter().map(|r| r.damage_pct).collect();
    assert_eq!(restored, held);
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

// ---- The smash percent on every shape of a smash press ----

/// The ways a smash press starts its swing.
#[derive(Clone, Copy, Debug)]
enum Shape {
    Plain,
    Charged,
    Held,
    FullGauge,
    /// A charge on the normal press: the control, no smash.
    ChargedNormal,
}

const SMASH_SHAPES: [Shape; 4] = [Shape::Plain, Shape::Charged, Shape::Held, Shape::FullGauge];

fn charge_of() -> Value {
    json!({ "levels": [{ "at_ticks": 10, "attack": ring() }], "max_ticks": 40 })
}

fn hold_of() -> Value {
    json!({ "loop": { "inline": [{ "kind": "active", "ticks": 4, "damage": 16_000,
              "hit_box": { "type": "circle", "radius": 20_000,
                           "offset": { "forward": 0, "right": 0 } } }] },
           "release": ring(), "max_ticks": 30 })
}

fn full_gauge_kind() -> Value {
    json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } })
}

/// The Sword's tree with `own` kinds and the shape laid on the press at `presses`.
fn shaped(shape: Shape, presses: &str, own: Vec<Value>) -> Setup {
    let mut own = own;
    if matches!(shape, Shape::FullGauge) {
        own.push(full_gauge_kind());
    }
    let s = tuna_like(own).attack(presses, ring());
    match shape {
        Shape::Plain | Shape::FullGauge => s,
        Shape::Charged | Shape::ChargedNormal => s.with(presses, "charge", charge_of()),
        Shape::Held => s.with(presses, "hold", hold_of()),
    }
}

struct Shot {
    dealt: u64,
    /// Every damage percent a swing of the player carried, over all ticks.
    own_pcts: std::collections::BTreeSet<u32>,
    gauge: u32,
}

/// Presses the last key of `presses` after walking the earlier ones, holding it `ticks` ticks
/// (the shape's own way), then idles until the swings are done.
fn play(shape: Shape, setup: &Setup, presses: &str, ticks: u32) -> Shot {
    let mut r = rig(setup, 1);
    let (head, last) = presses.split_at(presses.len() - 1);
    r.walk(head, 0);
    let before = r.dealt;
    if matches!(shape, Shape::FullGauge) {
        st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
    }
    let me = st(&mut r.e).players.id(ME);
    let mut own_pcts = std::collections::BTreeSet::new();
    let mut sample = |r: &mut Rig, input: Input| {
        r.tick(input);
        let id = me;
        own_pcts.extend(
            st(&mut r.e)
                .runs
                .iter()
                .filter(|run| run.owner == id)
                .map(|run| run.damage_pct),
        );
    };
    sample(&mut r, Input::default());
    for _ in 0..ticks {
        sample(&mut r, press(last == "B"));
    }
    for _ in 0..80 {
        sample(&mut r, Input::default());
    }
    let gauge = st(&mut r.e).players[ME].combat.weapon_gauge;
    Shot {
        dealt: r.dealt - before,
        own_pcts,
        gauge,
    }
}

fn pcts(v: &[u32]) -> std::collections::BTreeSet<u32> {
    v.iter().copied().collect()
}

/// A charged smash takes the percent at both levels of the charge.
#[test]
fn a_charged_smash_takes_the_percent() {
    let with = shaped(Shape::Charged, "B", vec![smash_pct(25)]);
    let without = shaped(Shape::Charged, "B", vec![]);
    for (ticks, level) in [(15, 1), (2, 0)] {
        let s = play(Shape::Charged, &with, "B", ticks);
        let p = play(Shape::Charged, &without, "B", ticks);
        assert_eq!(s.dealt, 4_000, "level {level}");
        assert_eq!(p.dealt, 16_000, "level {level}, no kind");
        assert_eq!(s.own_pcts, pcts(&[25]), "level {level}");
        assert_eq!(p.own_pcts, pcts(&[100]), "level {level}, no kind");
    }
    // A deeper smash: the charged swing is the plain one scaled, whatever the press bonus adds.
    let with = shaped(Shape::Charged, "AAAAAB", vec![smash_pct(25)]);
    let without = shaped(Shape::Charged, "AAAAAB", vec![]);
    let (s, p) = (
        play(Shape::Charged, &with, "AAAAAB", 15),
        play(Shape::Charged, &without, "AAAAAB", 15),
    );
    // The normals' hits still landing when B is pressed count in both runs: measure them alone.
    let rest = play(Shape::Charged, &without, "AAAAAB", 0).dealt;
    assert!(p.dealt > rest);
    assert_eq!(s.dealt - rest, (p.dealt - rest) * 25 / 100);
    // The five normals before it run at 100; the smash's own swings at 25.
    assert_eq!(s.own_pcts, pcts(&[25, 100]));
}

/// A held smash scales every loop and the release.
#[test]
fn a_held_smash_takes_the_percent_on_every_loop_and_the_release() {
    let s = play(
        Shape::Held,
        &shaped(Shape::Held, "B", vec![smash_pct(25)]),
        "B",
        12,
    );
    let p = play(Shape::Held, &shaped(Shape::Held, "B", vec![]), "B", 12);
    assert_eq!(p.dealt, 64_000);
    assert_eq!(s.dealt, 16_000);
    assert_eq!(s.own_pcts, pcts(&[25]));
    assert_eq!(p.own_pcts, pcts(&[100]));
}

/// The full-gauge attack of a smash press takes it too, and spends the gauge either way.
#[test]
fn the_full_gauge_smash_takes_the_percent() {
    let s = play(
        Shape::FullGauge,
        &shaped(Shape::FullGauge, "B", vec![smash_pct(25)]),
        "B",
        1,
    );
    let p = play(
        Shape::FullGauge,
        &shaped(Shape::FullGauge, "B", vec![]),
        "B",
        1,
    );
    assert_eq!(p.dealt, 10_800);
    assert_eq!(s.dealt, 2_700);
    assert_eq!(s.own_pcts, pcts(&[25]));
    assert_eq!(p.own_pcts, pcts(&[100]));
    assert_eq!((s.gauge, p.gauge), (0, 0), "spent");
}

/// A charge on a normal press is no smash: the percent stays out.
#[test]
fn a_charged_normal_step_keeps_the_plain_damage() {
    for ticks in [15, 2] {
        let s = play(
            Shape::ChargedNormal,
            &shaped(Shape::ChargedNormal, "A", vec![smash_pct(25)]),
            "A",
            ticks,
        );
        let p = play(
            Shape::ChargedNormal,
            &shaped(Shape::ChargedNormal, "A", vec![]),
            "A",
            ticks,
        );
        assert_eq!(s.dealt, p.dealt, "{ticks} ticks");
        assert!(s.dealt > 0);
        assert_eq!(s.own_pcts, pcts(&[100]), "{ticks} ticks");
    }
}

/// Every smash shape deals the plain damage times the percent over 100, and every swing of the
/// player carries the percent.
#[test]
fn every_smash_shape_scales_exactly_by_the_percent() {
    for shape in SMASH_SHAPES {
        let ticks = match shape {
            Shape::Charged => 15,
            Shape::Held => 12,
            _ => 1,
        };
        let plain = play(shape, &shaped(shape, "B", vec![]), "B", ticks).dealt;
        assert!(plain > 0, "{shape:?}");
        for pct in [1, 25, 100] {
            let s = play(shape, &shaped(shape, "B", vec![smash_pct(pct)]), "B", ticks);
            assert_eq!(s.dealt, plain * u64::from(pct) / 100, "{shape:?} at {pct}");
            assert_eq!(s.own_pcts, pcts(&[pct]), "{shape:?} at {pct}");
        }
    }
}

/// A percent named at a later level applies from the places that level takes, not before.
#[test]
fn the_percent_of_a_later_level_applies_from_its_places() {
    let dealt = |setup: &Setup, taken: usize| {
        let mut r = rig(setup, 1);
        places(&mut r, taken);
        r.walk("B", 40);
        r.dealt
    };
    let upgrade_2 = tuna_like(vec![]).level(1, vec![smash_pct(25)]);
    for (taken, want) in [(0, 16_000), (1, 16_000), (2, 4_000)] {
        assert_eq!(dealt(&upgrade_2, taken), want, "upgrade_2, {taken} places");
    }
    let capstone = tuna_like(vec![]).level(2, vec![smash_pct(25)]);
    for (taken, want) in [(0, 16_000), (1, 16_000), (2, 16_000), (3, 4_000)] {
        assert_eq!(dealt(&capstone, taken), want, "capstone, {taken} places");
    }
    // The style's own percent stays when a later level names only another kind.
    let kept = tuna_like(vec![smash_pct(25)]).level(0, vec![bonus(25)]);
    assert_eq!(dealt(&kept, 1), 4_000);
}

// ---- Dormancy ----

/// The input script the dormancy runs share: A presses and a smash now and then.
fn script(tick: u32) -> Input {
    Input {
        main: tick % 7 == 0 && tick % 50 > 5,
        smash: tick % 50 == 3,
        ..Input::default()
    }
}

/// D1: a pack naming none sets no bit of the kinds; a pack naming them on steps never played
/// hashes alike to the same pack with them removed, on every tick. Expected green at once.
#[test]
fn a_run_naming_no_down_kind_sets_none_and_a_never_played_one_moves_nothing() {
    let mut r = rig(&down_setup(vec![]), 3);
    for tick in 0..900 {
        r.tick(script(tick));
    }
    assert!(
        r.flags.iter().all(|f| f & (KNOCKDOWN | SECOND_HIT) == 0),
        "a pack naming none sets no bit"
    );
    // The kinds on steps the script never plays (the deepest smash, with no press for it).
    let deep = ["AAAAAB"];
    let named = second(&deep, Some((&deep, 50)));
    let none = down_setup(vec![]).smash_effect(Value::Null);
    let (mut a, mut b) = (rig(&named, 3), rig(&none, 3));
    for tick in 0..300 {
        let input = Input {
            move_x: if tick % 40 < 20 { 30 } else { -30 },
            ..Input::default()
        };
        a.tick(input);
        b.tick(input);
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

/// K5: a style change clears both step bits (the pick calls `restart_step()`): with the bits set
/// mid-step and no style held, picking the style leaves both clear.
#[test]
fn a_style_change_clears_both_bits() {
    let mut r = rig(&with_hit(50), 0);
    {
        let s = st(&mut r.e);
        let g = s.players.career_mut(ME).expertise.as_mut().unwrap();
        g.style = None;
        g.level = 10;
        s.players[ME].combat.step_flags = KNOCKDOWN | SECOND_HIT;
    }
    r.e.act(ME, crate::input::EquipAction::TreePick { option: 0 })
        .expect("the style pick");
    let s = st(&mut r.e);
    assert_eq!(
        s.players.career(ME).expertise.as_ref().unwrap().style,
        Some(0),
        "the style was picked"
    );
    assert_eq!(s.players[ME].combat.step_flags, 0, "both bits are clear");
}

/// B4: an enemy a Breaker's stagger burst knocked down takes the style's bonus from the next
/// smash (the burst calls the same `knock_down` the counter's burst does).
#[test]
fn a_burst_downed_enemy_takes_the_style_bonus() {
    let breaker = json!({ "type": "breaker", "effects": [
        { "type": "on_stagger_burst", "radius_px": 128, "effects": [{ "type": "knock_down" }] }] });
    let setup = down_setup(vec![bonus(50), breaker])
        .smash_effect(Value::Null)
        .rule("down_ticks", json!(180));
    let mut r = rig(&setup, 2);
    make_elite(&mut r, 0);
    arm_stagger(&mut r.e, 100);
    {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        // A smash fills the elite's whole gauge: its stagger bursts.
        Arc::make_mut(world).tuning.stagger_smash = 100;
    }
    r.walk("B", 0);
    r.until_down(1, 60)
        .expect("the burst knocks the regular enemy down");
    // The burst downs the regular enemy in the same hit pass, before its own first hit, so the
    // baseline is a control run on a standing enemy with no burst.
    let y0 = hit_damage(&styled(Some(50)), "B", false, false);
    r.reset_combo();
    r.walk("B", 40);
    let again = *r.damages_of(1).last().expect("a hit");
    // `vulnerable` 20 from the burst's knockdown and the style's bonus 50.
    assert_eq!(
        u64::from(again),
        y0 * 180 / 100,
        "the style's bonus, not the rules' 25"
    );
}
