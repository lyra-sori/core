//! The encore (ADR-SIM-9 points 3 and 4): the grant folds every field of the kind, and the rule
//! plays the window, the deeper start, the speed and the wave presses. Every number is a test
//! value, not content.

use crate::expertise::{Encore, StepRef};
use crate::sim::world::{EncoreGrant, encore_fold};
use serde_json::{Value, json};

fn encore(v: Value) -> Encore {
    serde_json::from_value(v).expect("an encore")
}

fn folded(encores: &[Value]) -> Option<EncoreGrant> {
    let mut g = None;
    for v in encores {
        encore_fold(&mut g, &encore(v.clone()));
    }
    g
}

fn aaaaab() -> Value {
    json!(["main", "main", "main", "main", "main", "smash"])
}

/// F1: the grant carries the whole kind; a later level's required fields replace the earlier
/// ones, a `wave_presses` it does not name stays, and every number is held to its cap.
#[test]
fn the_grant_folds_every_field_of_the_kind() {
    let own = json!({ "step": aaaaab(), "skip_presses": 2, "ticks": 180, "speed_pct": 25 });
    let g = folded(std::slice::from_ref(&own)).expect("a grant");
    assert_eq!(g.step, encore(own.clone()).step);
    assert_eq!(
        (g.skip_presses, g.ticks, g.speed_pct, g.wave_presses),
        (2, 180, 25, 0)
    );

    // A later place restating the required fields.
    let again = json!({ "step": aaaaab(), "skip_presses": 3, "ticks": 300, "speed_pct": 25 });
    let g = folded(&[own.clone(), again.clone()]).expect("a grant");
    assert_eq!(
        (g.skip_presses, g.ticks, g.speed_pct, g.wave_presses),
        (3, 300, 25, 0)
    );

    // A later place naming `wave_presses`, and a still later one that does not: it stays.
    let waves = json!({ "step": aaaaab(), "skip_presses": 3, "ticks": 300, "speed_pct": 25,
        "wave_presses": 1 });
    let g = folded(&[own.clone(), again.clone(), waves.clone(), again.clone()]).expect("a grant");
    assert_eq!(g.wave_presses, 1);
    assert_eq!((g.skip_presses, g.ticks), (3, 300));

    // A later level's step replaces the earlier one.
    let smashes = json!({ "step": "smashes", "skip_presses": 3, "ticks": 300, "speed_pct": 25 });
    let g = folded(&[own, smashes.clone()]).expect("a grant");
    assert_eq!(g.step, encore(smashes).step);
    assert!(matches!(g.step, StepRef::Group(_)));
}

/// F1: each number past its cap clamps.
#[test]
fn the_grant_holds_each_number_to_its_cap() {
    let big = json!({ "step": aaaaab(), "skip_presses": 9, "ticks": 5000, "speed_pct": 900,
        "wave_presses": 99 });
    let g = folded(&[big]).expect("a grant");
    assert_eq!(g.ticks, u32::from(crate::limits::MAX_ENCORE_TICKS));
    assert_eq!(g.ticks, 1_800);
    assert_eq!(g.speed_pct, crate::run_stats::MAX_ATTACK_SPEED_PCT);
    assert_eq!(g.speed_pct, 800);
    assert_eq!(g.wave_presses, crate::expertise::MAX_COUNTED_PRESSES);
    assert_eq!(g.wave_presses, 16);
    assert_eq!(
        u32::from(g.skip_presses),
        crate::validate::limits::MAX_COMBO_DEPTH - 2
    );
}

/// F1: a style with no encore has none.
#[test]
fn a_style_with_no_encore_has_none() {
    assert_eq!(folded(&[]), None);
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

/// The encore kind with test numbers: `step`, `skip`, `ticks`, 25 percent speed, and the wave
/// presses when named.
fn kind(step: Value, skip: u32, ticks: u32, waves: Option<u32>) -> Value {
    kind_with(step, skip, ticks, 25, waves)
}

/// The encore kind with its speed named.
fn kind_with(step: Value, skip: u32, ticks: u32, speed: u32, waves: Option<u32>) -> Value {
    let mut k = json!({ "type": "encore", "step": step, "skip_presses": skip, "ticks": ticks,
        "speed_pct": speed });
    if let Some(n) = waves {
        k["wave_presses"] = json!(n);
    }
    k
}

/// What a test patches into the Sword's old-content pack: the first style's own kinds, the
/// kinds of its three levels, the rules' `sweep_min_enemies`, the base tree's `press_factor`.
#[derive(Clone, Default)]
struct Setup {
    own: Vec<Value>,
    levels: [Option<Vec<Value>>; 3],
    key: Option<u32>,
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

    fn key(mut self, n: u32) -> Setup {
        self.key = Some(n);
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
        if let Some(n) = self.key {
            v["rules"]["sweep_min_enemies"] = json!(n);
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

    /// `(encore_ticks, encore_ready)` of player `i`.
    fn window_of(&mut self, i: u8) -> (u16, u8) {
        let c = &st(&mut self.e).players[slot(i)].combat;
        (c.encore_ticks, c.encore_ready)
    }

    fn window(&mut self) -> (u16, u8) {
        self.window_of(self.lead)
    }

    fn depth(&mut self) -> u8 {
        st(&mut self.e).players[slot(self.lead)].combo.depth
    }

    /// Player `i`'s view as JSON.
    fn view(&self, i: usize) -> Value {
        serde_json::to_value(&self.e.snapshot().players[i]).expect("a view")
    }

    /// Plays `presses` ("A" a main press, "B" a smash) by hand with every player of `who`: each
    /// press is one tick of input after a tick with the button up, the next waits until the
    /// combo has taken the step. Returns the lead's window after every tick of the walk and of
    /// `tail` more ticks after the last press has been taken.
    fn walk_for(&mut self, who: &[u8], presses: &str, tail: u32) -> Vec<(u16, u8)> {
        let mut log = Vec::new();
        let base = self.depth();
        for (i, p) in presses.chars().enumerate() {
            let before = log.len();
            // A tick with the button up first: a held button is no new press.
            self.tick_who(who, Input::default());
            log.push(self.window());
            self.tick_who(who, press(p == 'B'));
            log.push(self.window());
            while usize::from(self.depth()) < usize::from(base) + i + 1 {
                self.tick_who(who, Input::default());
                log.push(self.window());
                assert!(
                    log.len() - before < 300,
                    "the press {p} at {i} is never taken"
                );
            }
        }
        for _ in 0..tail {
            self.tick(Input::default());
            log.push(self.window());
        }
        log
    }

    fn walk(&mut self, presses: &str, tail: u32) -> Vec<(u16, u8)> {
        self.walk_for(&[0], presses, tail)
    }

    fn tick_who(&mut self, who: &[u8], input: Input) {
        let mut inputs = [Input::default(); 3];
        for &i in who {
            inputs[usize::from(i)] = input;
        }
        self.tick_all(inputs);
    }
}

/// The first entry of a walk's log that reads an open window.
fn opened(log: &[(u16, u8)]) -> Option<(u16, u8)> {
    log.iter().copied().find(|w| w.0 > 0)
}

fn smashes() -> Value {
    json!("smashes")
}

/// The style the window tests use: the encore on AAAAAB, skip 2, 180 ticks, a key of 3.
fn base() -> Setup {
    Setup::new(vec![kind(aaaaab(), 2, 180, None)]).key(3)
}

fn idle_input() -> Input {
    Input::default()
}

// ---- The window: the sweep clause ----

/// T1: the named step's last active phase end opens the window with a crowd of the key's size,
/// and counts that tick; a crowd of one less opens nothing.
#[test]
fn a_swept_named_step_opens_the_window() {
    let mut r = rig(&base(), 3);
    let log = r.walk("AAAAAB", 40);
    assert_eq!(
        opened(&log),
        Some((179, 1)),
        "ticks - 1 after the tick it opens"
    );
    let (left, _) = r.window();
    assert_eq!(
        r.view(0)["encore"]["ticks_left"],
        left,
        "the view reads the window"
    );

    let mut r = rig(&base(), 3);
    r.crowd(2);
    let log = r.walk("AAAAAB", 40);
    assert_eq!(opened(&log), None, "two enemies are no sweep");
    assert_eq!(r.window(), (0, 0));
}

/// T2: only the named step opens it: a path names one step, a group each member.
#[test]
fn only_the_named_step_opens_the_window() {
    let mut r = rig(&base(), 3);
    assert_eq!(opened(&r.walk("AAAAB", 40)), None, "AAAAB is not AAAAAB");

    let smash_steps = Setup::new(vec![kind(smashes(), 2, 180, None)]).key(3);
    let mut r = rig(&smash_steps, 3);
    assert_eq!(
        opened(&r.walk("AAAB", 40)),
        Some((179, 1)),
        "a group names every smash step"
    );
    let mut r = rig(&smash_steps, 3);
    assert_eq!(opened(&r.walk("A", 40)), None, "an A press is no smash");
    let mut r = rig(&smash_steps, 3);
    assert_eq!(opened(&r.walk("AA", 40)), None, "nor is AA");
}

/// The state of a step with no hit box: AB's active phase has no box.
fn boxless() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 4 },
        { "kind": "active", "ticks": 3 },
        { "kind": "recovery", "ticks": 6 }] })
}

/// T3: the record is this swing's: an earlier swing's three enemies do not open the window of
/// the named step that hits one; an evade in the named step's wind-up opens none.
#[test]
fn the_record_read_is_the_swings_own() {
    let ab = Setup::new(vec![kind(json!(["main", "smash"]), 1, 180, None)]).key(3);
    let mut r = rig(&ab, 3);
    let log = r.walk("A", 20);
    assert_eq!(opened(&log), None, "A is not the named step");
    assert_eq!(
        st(&mut r.e).players[ME].sweep_hits.len(),
        3,
        "A swept three"
    );
    r.crowd(1);
    let log = r.walk("B", 60);
    assert_eq!(
        opened(&log),
        None,
        "B hit one: the record was cleared at its first active tick"
    );
    assert_eq!(st(&mut r.e).players[ME].sweep_hits.len(), 1);
    // The control: the same two steps over three open it.
    let mut r = rig(&ab, 3);
    assert_eq!(
        opened(&r.walk("AB", 60)),
        Some((179, 1)),
        "B over three qualifies"
    );

    // Cancelled in its wind-up.
    let b = Setup::new(vec![kind(json!(["smash"]), 1, 180, None)]).key(3);
    let mut r = rig(&b, 3);
    r.tick(idle_input());
    r.tick(press(true));
    r.tick(idle_input());
    r.tick(Input {
        evade: true,
        ..idle_input()
    });
    let mut log = Vec::new();
    for _ in 0..80 {
        r.tick(idle_input());
        log.push(r.window());
    }
    assert_eq!(opened(&log), None, "an evaded step ends nothing");
}

/// T4: a new qualification while a window runs restarts both, ready again.
#[test]
fn a_new_qualification_restarts_the_window() {
    let mut r = rig(&base(), 3);
    r.walk("AAAAA", 0);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.encore_ticks = 100;
        c.encore_ready = 0;
    }
    let log = r.walk("B", 40);
    assert!(
        log[..2].iter().all(|w| w.1 == 0),
        "ready stays off until it qualifies"
    );
    assert!(
        log.contains(&(179, 1)),
        "restarted: ticks - 1 and ready: {log:?}"
    );
}

/// T5: the window counts down a tick at a time and ready clears with it.
#[test]
fn the_window_counts_down_and_ends() {
    let five = Setup::new(vec![kind(aaaaab(), 2, 5, None)]).key(3);
    let mut r = rig(&five, 3);
    let log = r.walk("AAAAAB", 80);
    let at = log.iter().position(|w| w.0 > 0).expect("it opens");
    assert_eq!(
        log[at..at + 5],
        [(4, 1), (3, 1), (2, 1), (1, 1), (0, 0)],
        "ready until the last tick"
    );
    assert!(r.view(0).get("encore").is_none(), "no window, no view");
}

/// T6: a down ends the window, the revive does not resume it, and another player's is untouched.
#[test]
fn a_down_ends_the_window() {
    let mut r = rig(&base(), 3);
    r.walk("AAAAAB", 40);
    assert!(r.window().0 > 100, "a window runs");
    st(&mut r.e).players[ME].hp = 0;
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    super::player::stand_down(world, state, ME, &mut Vec::new());
    assert_eq!(r.window(), (0, 0), "on the tick of the down");
    st(&mut r.e).players[ME].hp = 1_000_000;
    r.idle(5);
    assert_eq!(r.window(), (0, 0), "the revive does not resume it");

    let mut r = rig_party(&base(), 3, 2);
    {
        let c = &mut st(&mut r.e).players[slot(1)].combat;
        c.encore_ticks = 50;
        c.encore_ready = 1;
    }
    st(&mut r.e).players[ME].hp = 0;
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    super::player::stand_down(world, state, ME, &mut Vec::new());
    assert_eq!(r.window_of(1), (50, 1), "the other player's window stands");
    r.idle(1);
    assert_eq!(r.window_of(1), (49, 1), "and counts down");
    assert_eq!(r.window_of(0), (0, 0));
}

/// T7: the view carries the window: its length is the fold's, ready only while ready, and a run
/// whose style names no encore never shows one.
#[test]
fn the_view_carries_the_window() {
    let with_place = base().level(0, vec![kind(aaaaab(), 3, 300, None)]);
    let mut r = rig(&with_place, 3);
    r.walk("AAAAAB", 40);
    let (left, ready) = r.window();
    assert_eq!(ready, 1);
    assert_eq!(
        r.view(0)["encore"],
        json!({ "ticks_left": left, "ready": true, "ticks": 180 })
    );
    st(&mut r.e).players[ME].combat.encore_ready = 0;
    assert_eq!(
        r.view(0)["encore"],
        json!({ "ticks_left": left, "ticks": 180 }),
        "not ready: the key is absent"
    );
    st(&mut r.e)
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("an expertise")
        .path
        .push(0);
    assert_eq!(
        r.view(0)["encore"]["ticks"],
        300,
        "the place's restated length"
    );
    r.idle(200);
    assert!(r.view(0).get("encore").is_none(), "absent at no ticks");

    // A style with no encore: no tick shows one.
    let mut seen = false;
    for presses in ["AAAAAB", "AAAAB", "A"] {
        let mut r = rig(&Setup::new(vec![]).key(3), 3);
        let log = r.walk(presses, 40);
        seen |= opened(&log).is_some() || r.view(0).get("encore").is_some();
    }
    assert!(!seen, "no encore named, none played");
}

/// A Sword style that names a gauge a test fills by hand, and the encore on the smashes.
fn gauged() -> Setup {
    let gauge = json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    Setup::new(vec![gauge, kind(smashes(), 2, 180, None)]).key(3)
}

/// T8: who counts. The full-gauge attack, a dash-branch step, a companion's swing and a downed
/// player's swing open nothing, and a step with no box never reads the record.
#[test]
fn the_full_gauge_attack_a_dash_step_a_companion_a_downed_player_and_a_boxless_step_open_none() {
    // The full-gauge attack over five enemies: a window would open if it counted.
    let mut r = rig(&gauged(), 5);
    let log = r.walk("B", 40);
    assert_eq!(opened(&log), Some((179, 1)), "control: a plain B qualifies");
    let mut r = rig(&gauged(), 5);
    st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
    let log = r.walk("B", 40);
    assert_eq!(
        st(&mut r.e).players[ME].combat.weapon_gauge,
        0,
        "the gauge was spent"
    );
    assert_eq!(opened(&log), None, "the full-gauge attack opens none");

    // A dash-branch step, named by nothing.
    let mut r = rig(&base(), 3);
    r.walk("AAAAAB", 0);
    st(&mut r.e).players[ME].combo.dash = true;
    let mut log = Vec::new();
    for _ in 0..80 {
        r.tick(idle_input());
        log.push(r.window());
    }
    assert_eq!(opened(&log), None, "a dash-branch step opens none");

    // A companion's swing: the run is not the player's combo run.
    let mut r = rig(&base(), 3);
    r.walk("AAAAAB", 0);
    st(&mut r.e).runs[0].owner = EntityId(u32::MAX - 1);
    let mut log = Vec::new();
    for _ in 0..80 {
        r.tick(idle_input());
        log.push(r.window());
    }
    assert_eq!(opened(&log), None, "a companion's swing opens none");

    // A downed player's swing, with the stale record of three the sweep clause would read.
    let mut r = rig(&base(), 3);
    r.walk("AAAAAB", 0);
    let ids: Vec<EntityId> = st(&mut r.e).enemies.iter().map(|e| e.id).collect();
    st(&mut r.e).players[ME].sweep_hits = ids;
    st(&mut r.e).players[ME].hp = 0;
    let mut log = Vec::new();
    for _ in 0..80 {
        r.tick(idle_input());
        log.push(r.window());
    }
    assert_eq!(opened(&log), None, "a downed player's swing opens none");
    assert_eq!(
        st(&mut r.e).players[ME].sweep_hits.len(),
        3,
        "the stale record was still there to read"
    );

    // A step whose attack has no box never reads the record: a stale three does not open it.
    let ab = Setup::new(vec![kind(json!(["main", "smash"]), 1, 180, None)])
        .key(3)
        .attack("AB", boxless());
    let mut r = rig(&ab, 3);
    r.walk("A", 20);
    r.crowd(0);
    let ids: Vec<EntityId> = st(&mut r.e).enemies.iter().map(|e| e.id).collect();
    st(&mut r.e).players[ME].sweep_hits = ids;
    let log = r.walk("B", 40);
    assert_eq!(
        st(&mut r.e).players[ME].sweep_hits.len(),
        3,
        "the boxless step never cleared the record"
    );
    assert_eq!(opened(&log), None, "and never read it");
}

/// T9: co-op: each player's window is its own.
#[test]
fn each_players_window_is_their_own() {
    let mut r = rig_party(&base(), 3, 3);
    let styles = [1u8, 0, 2];
    for (i, style) in styles.iter().enumerate() {
        let me = slot(u8::try_from(i).unwrap());
        st(&mut r.e)
            .players
            .career_mut(me)
            .expertise
            .as_mut()
            .expect("an expertise")
            .style = Some(*style);
    }
    r.lead = 1;
    r.walk_for(&[1], "AAAAAB", 40);
    assert_eq!(r.window_of(0), (0, 0));
    assert_eq!(r.window_of(2), (0, 0));
    assert!(
        r.window_of(1).0 > 0,
        "player 1's swing over three opens player 1's window"
    );

    // Two players' swings over the same three each open their own.
    let mut r = rig_party(&base(), 3, 2);
    let (at, facing) = {
        let s = st(&mut r.e);
        (s.players[ME].at, s.players[ME].facing)
    };
    {
        let s = st(&mut r.e);
        s.players[slot(1)].at = at;
        s.players[slot(1)].facing = facing;
    }
    r.walk_for(&[0, 1], "AAAAAB", 40);
    assert!(
        r.window_of(0).0 > 0 && r.window_of(1).0 > 0,
        "each opens its own"
    );
}

// ---- The boss clause ----

/// `STEP_FLAG_BOSS_STAGGERED`'s bit, as the tests read it.
const BOSS_STAGGERED: u8 = 1 << 3;
const _: () = assert!(BOSS_STAGGERED == crate::limits::STEP_FLAG_BOSS_STAGGERED);

use super::state::PartState;
use std::sync::Arc;

/// What the boss rig lays over the world: the stagger rules (a smash fills the bar of 40, a
/// stagger lasts 120 ticks) when `rules`, else none.
fn arm_boss(e: &mut Engine, rules: bool) {
    let Run::V2 { world, .. } = e.run_mut() else {
        panic!("the live rules");
    };
    if !rules {
        return;
    }
    let w = Arc::make_mut(world);
    w.tuning.stagger_smash = 40;
    w.tuning.staggered_ticks = 120;
    w.tuning.stagger_refill_len = 0;
    w.has_stagger = true;
    for b in &mut w.bosses {
        b.boss.stagger_max = Some(40);
    }
}

/// A rig with a boss: the run goes on until it spawns, its body (or its part) stays `px` ahead
/// of the lead and `stagger` ticks of stagger are held on it each tick. `rules`: the stagger
/// rules of `arm_boss`, so a smash hit fills the bar.
fn boss_rig(setup: &Setup, px: i32, stagger: u16, rules: bool, part: bool) -> Rig {
    let mut r = rig(setup, 0);
    let mut n = 0;
    while st(&mut r.e).boss.is_none() && n < 40_000 {
        r.tick(idle_input());
        n += 1;
    }
    arm_boss(&mut r.e, rules);
    let s = st(&mut r.e);
    let id = EntityId(s.next_id);
    s.next_id += 1;
    let b = s.boss.as_mut().expect("a boss");
    b.invulnerable = 0;
    b.stagger.staggered = 0;
    if part {
        let kind = b.kind;
        b.parts = vec![PartState {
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
    }
    r.boss = Some(BossMode { px, stagger, part });
    r
}

fn boss_hp(r: &mut Rig) -> (u32, Option<u32>) {
    let b = st(&mut r.e).boss.as_ref().expect("a boss");
    (b.hp, b.parts.first().map(|p| p.hp))
}

/// A smash with two boxed active phases, a recovery between them.
fn two_phases() -> Value {
    let phase = json!({ "kind": "active", "ticks": 2, "type": "slash", "damage": 10,
        "hit_box": { "type": "circle", "radius": 20_000,
                     "offset": { "forward": 0, "right": 0 } } });
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 3 }, phase.clone(),
        { "kind": "recovery", "ticks": 2 }, phase,
        { "kind": "recovery", "ticks": 3 }] })
}

/// The one-smash style of the boss tests: the encore on B, key 3.
fn on_b() -> Setup {
    Setup::new(vec![kind(json!(["smash"]), 1, 180, None)]).key(3)
}

/// T10: a swing that hits the boss while it is staggered opens the window, with no crowd; the
/// same swing against an unstaggered boss opens none, and nor does the hit that itself fills
/// the bar; the next phase's hit on the now-staggered boss does.
#[test]
fn a_hit_on_a_staggered_boss_opens_the_window() {
    let mut r = boss_rig(&on_b(), 24, 600, false, false);
    let log = r.walk("B", 60);
    assert!(r.hurt > 0, "the swing hit the boss");
    assert_eq!(opened(&log), Some((179, 1)), "a staggered boss, no crowd");

    let mut r = boss_rig(&on_b(), 24, 0, false, false);
    assert_eq!(opened(&r.walk("B", 60)), None, "an unstaggered boss");

    // With the rules on, the hit fills the bar of 40 itself: not staggered when it lands.
    let mut r = boss_rig(&on_b(), 24, 0, true, false);
    let log = r.walk("B", 60);
    assert!(
        st(&mut r.e).boss.as_ref().unwrap().stagger.staggered > 0,
        "the hit staggered the boss"
    );
    assert_eq!(
        opened(&log),
        None,
        "the hit that fills the bar does not count"
    );

    // Two phases: the second lands on the boss the first staggered.
    let two = on_b().attack("B", two_phases());
    let mut r = boss_rig(&two, 24, 0, true, false);
    assert_eq!(
        opened(&r.walk("B", 80)),
        Some((179, 1)),
        "the next phase's hit counts"
    );
}

/// T11: a hit on a boss part while the boss is staggered qualifies the same.
#[test]
fn a_hit_on_a_part_of_a_staggered_boss_opens_the_window() {
    let mut r = boss_rig(&on_b(), 24, 600, false, true);
    let log = r.walk("B", 60);
    assert!(r.hurt > 0, "the swing hit the part");
    assert_eq!(boss_hp(&mut r).0, BIG, "the body was out of reach");
    assert_eq!(opened(&log), Some((179, 1)));

    let mut r = boss_rig(&on_b(), 24, 0, false, true);
    assert_eq!(opened(&r.walk("B", 60)), None, "an unstaggered boss's part");
}

/// A swing's step flags after each tick, with `perturb` applied to the state the tick the step
/// has been taken.
fn flags_after(perturb: impl FnOnce(&mut State)) -> Vec<u8> {
    let mut r = boss_rig(&on_b(), 24, 600, false, false);
    r.walk("B", 0);
    perturb(st(&mut r.e));
    r.flags.clear();
    r.idle(60);
    r.flags
}

/// T12: the flag is set by that hit and cleared at the next step's start; a rune's run, a
/// skill's, a companion's set none; a down clears it.
#[test]
fn the_boss_flag_follows_the_step() {
    let mut r = boss_rig(&on_b(), 24, 600, false, false);
    r.walk("B", 60);
    assert!(
        r.flags.iter().any(|f| f & BOSS_STAGGERED != 0),
        "set by the hit"
    );
    r.walk("A", 0);
    assert_eq!(
        st(&mut r.e).players[ME].combat.step_flags & BOSS_STAGGERED,
        0,
        "cleared at the next step's start"
    );

    let set = |f: &[u8]| f.iter().any(|f| f & BOSS_STAGGERED != 0);
    assert!(
        set(&flags_after(|_| {})),
        "control: the player's own swing sets it"
    );
    assert!(
        !set(&flags_after(|s| s.runs[0].owner = EntityId(u32::MAX - 1))),
        "a companion's swing sets none"
    );
    assert!(
        !set(&flags_after(
            |s| s.runs[0].slot = crate::sim::runes::FIRST_SLOT
        )),
        "a rune's run sets none"
    );
    assert!(
        !set(&flags_after(
            |s| s.runs[0].slot = crate::sim::skill::SKILL_SLOT
        )),
        "a skill's run sets none"
    );

    let mut r = rig(&base(), 0);
    st(&mut r.e).players[ME].combat.step_flags = BOSS_STAGGERED | 1;
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    super::player::stand_down(world, state, ME, &mut Vec::new());
    assert_eq!(
        state.players[ME].combat.step_flags, 0,
        "a down clears the flag"
    );
}

/// T13: the clauses are alternatives, and the boss clause stands where the sweep is off.
#[test]
fn the_sweep_and_the_boss_are_alternatives() {
    // A staggered boss and fewer than the key's enemies.
    let mut r = boss_rig(&on_b(), 24, 600, false, false);
    r.crowd(0);
    assert_eq!(opened(&r.walk("B", 60)), Some((179, 1)));
    // The key's enemies and no boss: T1's case on the same step.
    let mut r = rig(&on_b(), 3);
    assert_eq!(opened(&r.walk("B", 60)), Some((179, 1)));
    // Neither: two enemies and an unstaggered boss.
    let mut r = rig(&on_b(), 2);
    assert_eq!(opened(&r.walk("B", 60)), None);

    // The sweep clause off in the world: the boss clause still opens it, a crowd does not.
    let mut r = boss_rig(&on_b(), 24, 600, false, false);
    {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        Arc::make_mut(world).tuning.sweep_min_enemies = 0;
    }
    assert_eq!(
        opened(&r.walk("B", 60)),
        Some((179, 1)),
        "the boss clause alone"
    );
    let mut r = rig(&on_b(), 3);
    {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        Arc::make_mut(world).tuning.sweep_min_enemies = 0;
    }
    assert_eq!(opened(&r.walk("B", 60)), None, "no key, no sweep");
}

/// The engine of `e`'s state: a fresh run of the same pack, the saved parts swapped in (what a
/// savepoint restore does, without the file's checks).
fn restored(e: &Engine, setup: &Setup, rules: bool) -> Engine {
    let pack = setup.pack();
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut fresh = Engine::start_party_with(&run, pack.content(), 1).expect("a run");
    arm_boss(&mut fresh, rules);
    let bytes = crate::savepoint::encode_state(e);
    let (state, ledger, counted, stats) =
        crate::savepoint::decode_state(&bytes, &fresh).expect("the state decodes");
    fresh.with_saved(state, ledger, counted, stats)
}

/// T14: a savepoint written mid-step with the bit set restores, and the two hash alike on every
/// later tick.
#[test]
fn a_savepoint_keeps_the_boss_bit() {
    let mut a = boss_rig(&on_b(), 24, 600, false, false);
    // Until the bit is set.
    a.walk("B", 0);
    let mut n = 0;
    while st(&mut a.e).players[ME].combat.step_flags & BOSS_STAGGERED == 0 {
        a.tick(idle_input());
        n += 1;
        assert!(n < 60, "the bit is never set");
    }
    let mut b = Rig {
        e: restored(&a.e, &on_b(), false),
        at: a.at.clone(),
        lead: 0,
        foes: Vec::new(),
        boss: a.boss,
        flags: Vec::new(),
        hurt: 0,
        steps: Vec::new(),
        dealt: 0,
    };
    assert_eq!(
        st(&mut b.e).players[ME].combat.step_flags & BOSS_STAGGERED,
        BOSS_STAGGERED,
        "the bit round-trips"
    );
    for tick in 0..120 {
        a.tick(idle_input());
        b.tick(idle_input());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    assert_eq!(a.window(), b.window());
}

// ---- Start deeper ----

/// Player `i`'s window set by hand.
fn open_window(r: &mut Rig, i: u8, ticks: u16, ready: u8) {
    let c = &mut st(&mut r.e).players[slot(i)].combat;
    c.encore_ticks = ticks;
    c.encore_ready = ready;
}

fn combo_of(r: &mut Rig, i: u8) -> (u32, u8) {
    let c = &st(&mut r.e).players[slot(i)].combo;
    (c.path, c.depth)
}

/// Whether player `i`'s combo is at the tree's step reached by `presses` ("AAB").
fn at_step(r: &mut Rig, i: u8, presses: &str) -> bool {
    let Run::V2 { world, state } = r.e.run() else {
        panic!("the live rules");
    };
    let me = slot(i);
    let main = world.weapon_of(state, me).expect("a weapon");
    let here = super::player::step_at(main, &state.players[me].combo);
    let mut branches = &main.combo;
    let mut want = None;
    for p in presses.chars() {
        want = branches.get(p == 'B');
        branches = &want.expect("the tree has it").next;
    }
    match (here, want) {
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        _ => false,
    }
}

fn encore_base() -> Setup {
    Setup::new(vec![kind(aaaaab(), 2, 180, None)]).key(3)
}

/// T15: with the encore ready, the first press from the root plays the step `skip_presses`
/// deep: A is AAA, B is AAB, and the encore is spent.
#[test]
fn the_first_combo_starts_deep_by_hand() {
    let mut r = rig(&encore_base(), 0);
    open_window(&mut r, 0, 600, 1);
    r.walk("A", 0);
    assert_eq!(r.steps, [(Press::Main, 3)], "AAA, three deep");
    assert_eq!(combo_of(&mut r, 0), (0b000, 3));
    assert!(at_step(&mut r, 0, "AAA"), "the tree's AAA");
    let (left, ready) = r.window_of(0);
    assert_eq!(ready, 0, "spent");
    assert!(left > 0, "the window runs");
    let v = r.view(0);
    assert_eq!(v["encore"]["ticks_left"], left);
    assert!(
        v["encore"].get("ready").is_none(),
        "the view reads it spent"
    );

    let mut r = rig(&encore_base(), 0);
    open_window(&mut r, 0, 600, 1);
    r.walk("B", 0);
    assert_eq!(r.steps, [(Press::Smash, 3)], "AAB, the smash at depth 3");
    assert_eq!(combo_of(&mut r, 0), (0b100, 3));
    assert!(at_step(&mut r, 0, "AAB"));
    assert_eq!(r.window_of(0).1, 0);
}

/// T16: the next combo is plain: the root step A, the encore spent, the window still running.
#[test]
fn the_next_combo_is_plain() {
    let mut r = rig(&encore_base(), 0);
    open_window(&mut r, 0, 1_000, 1);
    r.walk("A", 0);
    r.idle(120);
    assert_eq!(combo_of(&mut r, 0).1, 0, "back at the root");
    r.steps.clear();
    r.walk("A", 0);
    assert_eq!(r.steps, [(Press::Main, 1)], "the root step");
    assert!(at_step(&mut r, 0, "A"));
    let (left, ready) = r.window_of(0);
    assert!(left > 0, "the window still runs");
    assert_eq!(ready, 0);
}

/// T17: a combo already running when the window opens is not restarted; the next combo from the
/// root starts deep; a press that continues the qualifying step starts no combo.
#[test]
fn a_running_combo_is_not_restarted_and_a_continued_step_starts_nothing() {
    let mut r = rig(&encore_base(), 3);
    r.walk("AAAAAB", 40);
    assert_eq!(r.window().1, 1, "the window opened mid-combo");
    assert_eq!(combo_of(&mut r, 0).1, 6, "the combo is where it was");
    r.idle(60);
    assert_eq!(combo_of(&mut r, 0).1, 0, "the combo ended");
    r.steps.clear();
    r.walk("A", 0);
    assert_eq!(r.steps, [(Press::Main, 3)], "the next combo starts deep");

    // The named step has a next step: a press that continues it is no start.
    let a = Setup::new(vec![kind(json!(["main"]), 1, 180, None)]).key(3);
    let mut r = rig(&a, 3);
    r.walk("A", 30);
    assert_eq!(r.window().1, 1, "A opened it");
    assert_eq!(combo_of(&mut r, 0).1, 1);
    r.steps.clear();
    r.walk("A", 0);
    assert_eq!(r.steps, [(Press::Main, 2)], "AA continues the combo");
    assert_eq!(
        r.window().1,
        1,
        "the encore waits for a start from the root"
    );
}

/// T18: a deeper skip starts deeper.
#[test]
fn a_deeper_skip_starts_deeper() {
    for (skip, name) in [(3, "AAAA"), (4, "AAAAA")] {
        let s = Setup::new(vec![kind(aaaaab(), skip, 180, None)]).key(3);
        let mut r = rig(&s, 0);
        open_window(&mut r, 0, 600, 1);
        r.walk("A", 0);
        assert_eq!(r.steps, [(Press::Main, u8::try_from(skip + 1).unwrap())]);
        assert!(at_step(&mut r, 0, name), "{name}");
    }
    // Restated at a place, as the fold takes it.
    let s = encore_base().level(0, vec![kind(aaaaab(), 3, 180, None)]);
    let mut r = rig(&s, 0);
    st(&mut r.e)
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("an expertise")
        .path
        .push(0);
    open_window(&mut r, 0, 600, 1);
    r.walk("A", 0);
    assert_eq!(
        r.steps,
        [(Press::Main, 4)],
        "AAAA from the place's skip of 3"
    );
}

/// What the foes lost over `presses` after the encore's first press, `ready` or not.
fn smash_damage(setup: &Setup, ready: bool, first: &str, smash_after: &str) -> (u64, u32) {
    let mut r = rig(setup, 1);
    if ready {
        open_window(&mut r, 0, 1_000, 1);
    }
    r.walk(first, 40);
    let before = r.dealt;
    r.walk(smash_after, 60);
    let c = st(&mut r.e).players[ME].combo;
    (r.dealt - before, super::player::counted_presses(&c, 0))
}

/// T19: the skipped presses count for the per-press factor: AAAB after the encore's A deals what
/// AAAB from the root does.
#[test]
fn the_skipped_presses_count_for_the_press_factor() {
    let s = encore_base().factor(25);
    let (plain, plain_counted) = smash_damage(&s, false, "AAA", "B");
    let (deep, deep_counted) = smash_damage(&s, true, "A", "B");
    assert_eq!(
        (plain_counted, deep_counted),
        (3, 3),
        "three A presses before the smash"
    );
    assert!(plain > 0);
    assert_eq!(deep, plain, "the same damage as AAAB from the root");
    // The factor is what makes the difference: without it the smash is weaker.
    let (none, _) = smash_damage(&encore_base(), true, "A", "B");
    assert!(none < deep, "+75% is in the damage: {none} against {deep}");
}

/// T20: a start the tree cannot play leaves the encore ready.
#[test]
fn a_start_the_tree_cannot_play_keeps_the_encore_ready() {
    // A dash-branch start.
    let mut r = rig(&encore_base(), 0);
    open_window(&mut r, 0, 600, 1);
    r.tick(Input {
        evade: true,
        ..idle_input()
    });
    r.tick(press(false));
    let c = st(&mut r.e).players[ME].combo;
    assert!(c.dash, "a dash-strike step");
    assert_eq!(c.depth, 1);
    assert_eq!(r.window().1, 1, "ready stays");

    // A tree without AAB: the smash press starts a plain combo.
    let s = encore_base().without("AAB");
    let mut r = rig(&s, 0);
    open_window(&mut r, 0, 600, 1);
    r.walk("B", 0);
    assert_eq!(r.steps, [(Press::Smash, 1)], "B from the root");
    assert_eq!(r.window().1, 1, "ready stays");

    // No window: no change.
    let mut r = rig(&encore_base(), 0);
    r.walk("A", 0);
    assert_eq!(r.steps, [(Press::Main, 1)]);
    assert_eq!(r.window(), (0, 0));
}

/// The auto combo set by hand: `auto_path`, `auto_depth`.
fn auto_combo(r: &mut Rig, path: u32, depth: u8) {
    let c = &mut st(&mut r.e).players[ME].combo;
    c.auto_path = path;
    c.auto_depth = depth;
}

fn auto_input() -> Input {
    Input {
        auto: true,
        ..idle_input()
    }
}

/// T21: auto mode starts deep and presses on along the auto path, then starts again plain.
#[test]
fn auto_mode_starts_deep_and_goes_on_along_its_path() {
    let mut r = rig(&encore_base(), 1);
    auto_combo(&mut r, 0b100000, 6);
    open_window(&mut r, 0, 1_000, 1);
    for _ in 0..400 {
        r.tick(auto_input());
        if r.steps.len() >= 5 {
            break;
        }
    }
    assert_eq!(
        r.steps[..5],
        [
            (Press::Main, 3),
            (Press::Main, 4),
            (Press::Main, 5),
            (Press::Smash, 6),
            (Press::Main, 1)
        ],
        "AAA, AAAA, AAAAA, AAAAAB, then the auto combo again from the root, plain"
    );
    assert_eq!(r.window().1, 0, "spent");

    // An auto combo that starts with a smash: a plain start, ready stays.
    let mut r = rig(&encore_base(), 1);
    auto_combo(&mut r, 0b000001, 6);
    open_window(&mut r, 0, 1_000, 1);
    for _ in 0..30 {
        r.tick(auto_input());
    }
    assert_eq!(r.steps.first(), Some(&(Press::Smash, 1)));
    assert_eq!(r.window().1, 1, "ready stays");

    // An auto combo no deeper than the skip: the same.
    let mut r = rig(&encore_base(), 1);
    auto_combo(&mut r, 0, 2);
    open_window(&mut r, 0, 1_000, 1);
    for _ in 0..30 {
        r.tick(auto_input());
    }
    assert_eq!(r.steps.first(), Some(&(Press::Main, 1)));
    assert_eq!(r.window().1, 1, "ready stays");
}

/// T22: a hand combo played after an encore start records its whole path, the skipped presses
/// included, as the auto combo.
#[test]
fn the_recorded_auto_combo_includes_the_skipped_presses() {
    let mut r = rig(&encore_base(), 0);
    open_window(&mut r, 0, 1_000, 1);
    r.walk("A", 0);
    r.walk("B", 0);
    assert_eq!(r.steps, [(Press::Main, 3), (Press::Smash, 4)]);
    r.idle(120);
    let c = st(&mut r.e).players[ME].combo;
    assert_eq!((c.auto_path, c.auto_depth), (0b1000, 4), "AAAB");
}

/// T23: co-op: only the player whose window is ready starts deep.
#[test]
fn only_the_ready_player_starts_deep() {
    let mut r = rig_party(&encore_base(), 0, 2);
    open_window(&mut r, 0, 600, 1);
    r.walk_for(&[0, 1], "A", 0);
    assert_eq!(combo_of(&mut r, 0).1, 3, "player 0 starts deep");
    assert_eq!(combo_of(&mut r, 1).1, 1, "player 1 starts at the root");
    assert_eq!(r.window_of(1), (0, 0));
}

// ---- Speed ----

use crate::run_stats::StatEffect;

/// The speed the player's combo run runs at, `None` with no run.
fn run_speed(r: &mut Rig) -> Option<u32> {
    let s = st(&mut r.e);
    let me = s.players.id(ME);
    s.runs
        .iter()
        .find(|x| x.slot == super::player::COMBO_SLOT && x.owner == me)
        .map(|x| x.speed_pct)
}

/// The attack speed the levels give player 0, 0 or `pct`.
fn levels_speed(r: &mut Rig, pct: u32) {
    if let Some(p) = st(&mut r.e).players.career_mut(ME).progress.as_mut() {
        p.totals[StatEffect::AttackSpeedPct as usize] = pct;
        p.set_tenths[StatEffect::AttackSpeedPct as usize] = 0;
    }
}

/// The ticks the step pressed now runs: the press's tick, then until the combo slot is free.
fn step_ticks(r: &mut Rig, smash: bool) -> u32 {
    r.tick(press(smash));
    let mut ticks = 1;
    loop {
        let s = st(&mut r.e);
        if !super::attacks::busy(s, s.players.id(ME), super::player::COMBO_SLOT) || ticks > 300 {
            return ticks;
        }
        r.tick(idle_input());
        ticks += 1;
    }
}

fn speed_style(speed: u32) -> Setup {
    Setup::new(vec![kind_with(aaaaab(), 2, 180, speed, None)]).key(3)
}

/// T24: a step started in the window runs `speed_pct` faster, one before it or after it does not,
/// and a step in flight keeps its speed when the window ends.
#[test]
fn a_step_started_in_the_window_is_faster() {
    let mut r = rig(&speed_style(25), 0);
    levels_speed(&mut r, 0);
    r.tick(press(false));
    assert_eq!(run_speed(&mut r), Some(0), "before the window");
    let plain = step_ticks(&mut rig_levels(&speed_style(25), 0), false);

    let mut r = rig(&speed_style(25), 0);
    levels_speed(&mut r, 0);
    open_window(&mut r, 0, 600, 0);
    r.tick(press(false));
    assert_eq!(run_speed(&mut r), Some(25), "levels (0) plus 25");
    let fast = step_ticks(&mut rig_levels(&speed_style(25), 25), false);
    assert!(fast < plain, "the step is shorter: {fast} against {plain}");

    // A step in flight keeps its speed when the window ends.
    let mut r = rig(&speed_style(25), 0);
    levels_speed(&mut r, 0);
    open_window(&mut r, 0, 2, 0);
    r.tick(press(false));
    assert_eq!(run_speed(&mut r), Some(25));
    r.idle(3);
    assert_eq!(r.window(), (0, 0), "the window ended");
    assert_eq!(run_speed(&mut r), Some(25), "the step in flight keeps it");

    // After it.
    let mut r = rig(&speed_style(25), 0);
    levels_speed(&mut r, 0);
    open_window(&mut r, 0, 1, 0);
    r.idle(3);
    r.tick(press(false));
    assert_eq!(run_speed(&mut r), Some(0), "after the window");
}

/// A rig whose levels give `pct` attack speed and no window (the length of a step at a speed).
fn rig_levels(setup: &Setup, pct: u32) -> Rig {
    let mut r = rig(setup, 0);
    levels_speed(&mut r, pct);
    r
}

/// T25: the run's attack speed ceiling holds the sum.
#[test]
fn the_runs_ceiling_holds_the_encore_speed() {
    let mut r = rig(&speed_style(50), 0);
    levels_speed(&mut r, 90);
    st(&mut r.e).max_attack_speed_pct = 100;
    open_window(&mut r, 0, 600, 0);
    r.tick(press(false));
    assert_eq!(
        run_speed(&mut r),
        Some(100),
        "90 + 50 held to the run's 100, not 140"
    );

    let mut r = rig(&speed_style(800), 0);
    levels_speed(&mut r, 0);
    open_window(&mut r, 0, 600, 0);
    r.tick(press(false));
    let cap = st(&mut r.e).max_attack_speed_pct;
    assert_eq!(run_speed(&mut r), Some(cap), "800 is held to the run's cap");
    assert!(cap < 800);
}

/// T26: with a tempo the speed is both terms under one cap, and the stacks end as before.
#[test]
fn a_tempo_and_an_encore_share_one_cap() {
    let tempo = json!({ "type": "combo_tempo_pct", "max_stacks": 5,
        "effects": [{ "type": "speed_pct", "pct": 4 }] });
    let both = Setup::new(vec![tempo.clone(), kind(aaaaab(), 2, 180, None)]).key(3);
    let tempo_only = Setup::new(vec![tempo]).key(3);
    let stacks = |r: &mut Rig| st(&mut r.e).players[ME].combat.combo_tempo;

    let mut r = rig(&both, 0);
    levels_speed(&mut r, 0);
    st(&mut r.e).players[ME].combat.combo_tempo = 2;
    open_window(&mut r, 0, 600, 0);
    r.tick(press(false));
    assert_eq!(
        run_speed(&mut r),
        Some(2 * 4 + 25),
        "two stacks of 4 and the encore's 25"
    );

    let mut r = rig(&both, 0);
    levels_speed(&mut r, 0);
    st(&mut r.e).players[ME].combat.combo_tempo = 2;
    st(&mut r.e).max_attack_speed_pct = 20;
    open_window(&mut r, 0, 600, 0);
    r.tick(press(false));
    assert_eq!(run_speed(&mut r), Some(20), "one cap over the sum");

    // The tempo alone, for the control.
    let mut c = rig(&tempo_only, 0);
    levels_speed(&mut c, 0);
    st(&mut c.e).players[ME].combat.combo_tempo = 2;
    c.tick(press(false));
    assert_eq!(run_speed(&mut c), Some(8));

    // The stacks end as before: a combo that ends mid-way loses them, window or none.
    r.idle(200);
    c.idle(200);
    assert_eq!((stacks(&mut r), stacks(&mut c)), (0, 0));
}

/// T27: every step takes the term: a smash, a released charge and a held step.
#[test]
fn every_kind_of_step_takes_the_encore_speed() {
    // A smash.
    let mut r = rig(&speed_style(25), 0);
    levels_speed(&mut r, 0);
    open_window(&mut r, 0, 600, 0);
    r.tick(press(true));
    assert_eq!(run_speed(&mut r), Some(25), "a smash");

    // A released charge: AAA charges while the button is held.
    let mut r = rig(&speed_style(25), 0);
    levels_speed(&mut r, 0);
    open_window(&mut r, 0, 600, 0);
    r.walk("AA", 0);
    r.tick(idle_input());
    r.tick(press(false));
    for _ in 0..5 {
        r.tick(press(false));
    }
    assert!(st(&mut r.e).players[ME].combo.charge.is_some(), "charging");
    r.tick(idle_input());
    assert_eq!(
        run_speed(&mut r),
        Some(25),
        "released at the window's speed"
    );

    // A held step: AA holds.
    let hold = json!({ "type": "replace_step", "step": ["main", "main"],
        "grant": { "hold": { "max_ticks": 60, "move_pct": 50,
            "loop": { "inline": [{ "kind": "active", "ticks": 8, "type": "strike",
                "rehit_ticks": 8,
                "hit_box": { "type": "circle", "radius": 12288,
                             "offset": { "forward": 0, "right": 0 } } }] },
            "release": { "inline": [{ "kind": "wind_up", "ticks": 4 },
                { "kind": "recovery", "ticks": 6 }] } } } });
    let held = Setup::new(vec![hold, kind_with(aaaaab(), 2, 180, 25, None)]).key(3);
    let mut r = rig(&held, 0);
    levels_speed(&mut r, 0);
    open_window(&mut r, 0, 600, 0);
    r.walk("AA", 0);
    assert_eq!(combo_of(&mut r, 0).1, 2);
    assert_eq!(run_speed(&mut r), Some(25), "the held step's start");
}

// ---- Waves ----

/// The bonus percent the smash run the player has now was started with: the per-press factor
/// times the counted presses, and no other term in these styles.
fn smash_bonus(r: &mut Rig) -> u32 {
    let s = st(&mut r.e);
    let me = s.players.id(ME);
    s.runs
        .iter()
        .find(|x| x.slot == super::player::COMBO_SLOT && x.owner == me)
        .map(|x| x.atk_up_pct)
        .expect("the smash's run")
}

fn wave_style(waves: Option<u32>) -> Setup {
    Setup::new(vec![kind(aaaaab(), 2, 1_000, waves)])
        .key(3)
        .factor(25)
}

/// The smash after `before` ("AAA"), pressed with a window of `window` ticks open (none: no
/// window), and the bonus it started with.
fn smash_after(setup: &Setup, before: &str, window: Option<u16>) -> u32 {
    let mut r = rig(setup, 0);
    r.walk(before, 40);
    if let Some(ticks) = window {
        open_window(&mut r, 0, ticks, 0);
    }
    r.tick(idle_input());
    r.tick(press(true));
    smash_bonus(&mut r)
}

/// T28: `wave_presses` adds to the smash's counted presses while the window runs: AAAB counts 4
/// (+100%), outside the window or with none named 3 (+75%), and with a spirit's `extra_presses`
/// the sum is 5.
#[test]
fn a_smash_in_the_window_counts_the_wave_presses() {
    let waves = wave_style(Some(1));
    assert_eq!(
        smash_after(&waves, "AAA", Some(600)),
        100,
        "4 counted at 25"
    );
    assert_eq!(
        smash_after(&waves, "AAA", None),
        75,
        "outside the window: 3"
    );
    assert_eq!(
        smash_after(&wave_style(None), "AAA", Some(600)),
        75,
        "none named: 3"
    );
    // After the window: one that ended before the smash.
    let mut r = rig(&waves, 0);
    r.walk("AAA", 40);
    open_window(&mut r, 0, 1, 0);
    r.idle(3);
    r.tick(press(true));
    assert_eq!(smash_bonus(&mut r), 75, "a smash started after the window");

    // With the spirit's extra press: 3 + 1 + 1.
    let gauge = json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "recovery", "ticks": 6 }] } } });
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200,
        "levels": [[{ "type": "extra_presses", "presses": 1 }]] });
    let both = Setup::new(vec![gauge, spirit, kind(aaaaab(), 2, 1_000, Some(1))])
        .key(3)
        .factor(25);
    let mut r = rig(&both, 0);
    r.walk("AAA", 40);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.spirit_level = 1;
        c.spirit_decay = 1_200;
    }
    open_window(&mut r, 0, 600, 0);
    r.tick(idle_input());
    r.tick(press(true));
    assert_eq!(
        smash_bonus(&mut r),
        125,
        "3 + 1 spirit + 1 wave = 5 counted"
    );
}

/// T29: the sum is held to the cap: 5 A presses and 16 wave presses count 16.
#[test]
fn the_wave_presses_are_held_to_the_cap() {
    let big = Setup::new(vec![kind(aaaaab(), 2, 1_000, Some(16))])
        .key(3)
        .factor(10);
    assert_eq!(
        smash_after(&big, "AAAAA", Some(600)),
        160,
        "16 counted, not 21"
    );
    assert_eq!(
        smash_after(&big, "AAAAA", None),
        50,
        "five without the window"
    );
}

/// T30: a weapon with no `press_factor` takes no bonus from `wave_presses`, and the pack check
/// does not refuse it.
#[test]
fn no_press_factor_no_effect() {
    let none = Setup::new(vec![kind(aaaaab(), 2, 1_000, Some(1))]).key(3);
    // `pack()` loads: the pack check accepts it.
    let _ = none.pack();
    assert_eq!(smash_after(&none, "AAA", Some(600)), 0, "nothing reads it");
}

/// T31: the effect ships; the other unshipped effects are still refused.
#[test]
fn the_wave_presses_effect_is_shipped() {
    use crate::expertise::StyleEffectName;
    assert!(StyleEffectName::EncoreWavePresses.shipped());
    assert!(!StyleEffectName::KnockdownVulnerableAfter.shipped());
    assert!(!StyleEffectName::AreaProcPct.shipped());
    let waves = Setup::new(vec![kind(aaaaab(), 2, 180, Some(3))]).key(3);
    let _ = waves.pack();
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

/// D1: the bundled pack names no encore: no tick of a run sets a window, ready or the boss bit.
/// (The corpus and the observables, green and unedited, are the proof the hashes did not move; this
/// shows the three fields the encore writes stay zero.) Guard, expected green at once.
#[test]
fn the_bundled_pack_never_sets_the_encore_fields() {
    let pack = Pack::from_bytes(Pack::BUNDLED).expect("the bundled pack");
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&run, pack.content(), 1).expect("a run");
    for tick in 0..1_500 {
        e.step(&[script(tick), Input::default(), Input::default()]);
        let c = st(&mut e).players[ME].combat;
        assert_eq!(
            (
                c.encore_ticks,
                c.encore_ready,
                c.step_flags & BOSS_STAGGERED
            ),
            (0, 0, 0),
            "tick {tick}"
        );
    }
}

/// D1: a pack whose style names an encore the player never qualifies for hashes, on every tick,
/// as the same pack with the kind removed. Guard, expected green at once.
#[test]
fn an_encore_that_never_qualifies_hashes_as_the_pack_without_it() {
    // A key no crowd reaches: the sweep clause never opens it, and no boss is about.
    let with = Setup::new(vec![kind(aaaaab(), 2, 180, Some(1))]).key(500);
    let without = Setup::new(vec![]).key(500);
    let (mut a, mut b) = (rig(&with, 3), rig(&without, 3));
    for tick in 0..900 {
        a.tick(script(tick));
        b.tick(script(tick));
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    assert_eq!(a.window(), (0, 0));
}
