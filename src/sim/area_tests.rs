//! The area bonus (ADR-SIM-9 points 3 and 4): the grant folds the kind's three numbers, and the
//! lingering areas of the style's player open longer, wider and with the style's proc. Every
//! number is a test value, not content.

use crate::expertise::StyleKind;
use crate::sim::world::{AreaGrant, area_fold};
use serde_json::{Value, json};

fn bonus(ticks: Option<u32>, range: Option<u32>, proc: Option<u32>) -> Value {
    let mut k = json!({ "type": "area_bonus" });
    for (key, v) in [
        ("ticks_pct", ticks),
        ("range_pct", range),
        ("proc_pct", proc),
    ] {
        if let Some(n) = v {
            k[key] = json!(n);
        }
    }
    k
}

fn folded(kinds: &[Value]) -> Option<AreaGrant> {
    let mut g = None;
    for v in kinds {
        let kind: StyleKind = serde_json::from_value(v.clone()).expect("a style kind");
        if let StyleKind::AreaBonus(a) = &kind {
            area_fold(g.get_or_insert_with(AreaGrant::default), a);
        }
    }
    g
}

fn grant(ticks_pct: u32, range_pct: u32, proc_pct: Option<u32>) -> Option<AreaGrant> {
    Some(AreaGrant {
        ticks_pct,
        range_pct,
        proc_pct,
    })
}

/// F1: the kind at the style's own level folds to the grant; a place naming one field replaces
/// that field and leaves the others; a style naming no area bonus has none.
#[test]
fn the_grant_folds_every_field_of_the_kind() {
    let own = bonus(Some(33), Some(20), Some(100));
    assert_eq!(folded(std::slice::from_ref(&own)), grant(33, 20, Some(100)));
    let range = bonus(None, Some(50), None);
    assert_eq!(
        folded(&[own.clone(), range.clone()]),
        grant(33, 50, Some(100))
    );
    let ticks = bonus(Some(10), None, None);
    assert_eq!(folded(&[own, range, ticks]), grant(10, 50, Some(100)));
    assert_eq!(folded(&[]), None);
    assert_eq!(
        folded(&[json!({ "type": "down_bonus_pct", "pct": 5 })]),
        None
    );
}

/// F2: every number past its cap clamps again in the grant.
#[test]
fn each_number_clamps_to_its_cap() {
    assert_eq!(
        folded(&[bonus(Some(5_000), Some(500), Some(500))]),
        grant(1_000, 100, Some(100))
    );
}

// ---- The opening, over a state ----

use super::linger_tests::{ORIGIN, bare, circle_phase, name, node, open, push_run, slot};
use super::state::{ExpertiseGauge, Linger, LingerAnchor, State};
use super::world::PATH_PLACES;
use super::{World, zones};
use crate::attack::{LingerAt, LingerNode, ZoneShape};
use crate::event::DomainEvent;
use crate::fixed::{Fx, Point};
use crate::limits::{MAX_LINGER_TICKS, MAX_LINGERS_PER_OWNER};

fn gauge(style: u8) -> ExpertiseGauge {
    ExpertiseGauge {
        level: 10,
        points: 0,
        next: 100,
        range_pct: 0,
        style: Some(style),
        path: Vec::new(),
    }
}

/// Player `i` holds style `i`; style `i` has the grant `grants[i]` (none past the list).
fn styled(w: &mut World, s: &mut State, grants: &[Option<AreaGrant>]) {
    let mut all = vec![None; 3 * PATH_PLACES];
    for (i, g) in grants.iter().enumerate() {
        all[i * PATH_PLACES] = *g;
    }
    w.set_area_grants(all);
    let present: Vec<u8> = (0..3u8)
        .filter(|i| s.players.is_present(slot(*i)))
        .collect();
    for i in present {
        if let Some(c) = s.players.career_mut(slot(i)).expertise.as_mut() {
            c.style = Some(i);
        } else {
            s.players.career_mut(slot(i)).expertise = Some(gauge(i));
        }
    }
}

fn px(v: i32) -> Fx {
    Fx::px(v)
}

fn circle_of(px_: i32) -> ZoneShape {
    ZoneShape::Circle { radius: px(px_) }
}

/// "The vortex": 180 ticks at a rate of 15, a circle of 80 px, `place`.
fn vortex() -> LingerNode {
    LingerNode {
        shape: circle_of(80),
        damage_pct: 100,
        ..node(LingerAt::Place, 180, 15)
    }
}

/// "The spin": 180 ticks at a rate of 20, a circle of 72 px, on the player, a 30% proc.
fn spin() -> LingerNode {
    LingerNode {
        shape: circle_of(72),
        damage_pct: 100,
        proc_pct: Some(30),
        ..node(LingerAt::Player, 180, 20)
    }
}

const BONUS: AreaGrant = AreaGrant {
    ticks_pct: 33,
    range_pct: 20,
    proc_pct: None,
};

/// The entry player 0 opens for `n` with `grant`, and the control's (no grant, the same state).
fn opened(n: LingerNode, grant: Option<AreaGrant>) -> (Linger, Linger) {
    let (mut w, mut s) = bare(3);
    let (a, j) = name(&mut w, n, None);
    styled(&mut w, &mut s, &[grant]);
    let mut control = (w.clone(), s.clone());
    control.0.set_area_grants(Vec::new());
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    let run = push_run(&mut control.1, 0, a, j);
    open(&control.0, &mut control.1, run);
    assert_eq!((s.lingers.len(), control.1.lingers.len()), (1, 1));
    (s.lingers[0].clone(), control.1.lingers[0].clone())
}

/// O1: the vortex opens 33% longer and 20% wider; nothing else of the entry moves.
#[test]
fn the_vortex_opens_longer_and_wider_and_nothing_else_moves() {
    let (got, control) = opened(vortex(), Some(BONUS));
    assert_eq!((control.ticks, control.ticks_left), (180, 180));
    assert_eq!(control.shape, circle_of(80));
    assert_eq!((got.ticks, got.ticks_left), (240, 240));
    assert_eq!(got.shape, circle_of(96));
    assert_eq!(got.rate_ticks, 15);
    assert_eq!(got.next_pulse, control.next_pulse);
    assert_eq!(
        (
            got.damage_pct,
            got.pull,
            got.cuts_orbs,
            got.damage,
            got.damage_type
        ),
        (
            control.damage_pct,
            control.pull,
            control.cuts_orbs,
            control.damage,
            control.damage_type
        )
    );
    assert_eq!((got.owner, got.anchor), (control.owner, control.anchor));
}

fn centre(l: &Linger) -> Point {
    match l.anchor {
        LingerAnchor::Place { at, .. } => at,
        LingerAnchor::Player => panic!("a placed area"),
    }
}

/// The lives (1-based) on which the entry in `s` hit enemy `foe`, over `ticks` of its life.
fn pulses(w: &World, s: &mut State, foe: usize, ticks: u32) -> Vec<u32> {
    let id = s.enemies[foe].id;
    let mut out = Vec::new();
    for life in 1..=ticks {
        let mut ev = Vec::new();
        zones::deal_lingers(w, s, &mut ev);
        if ev
            .iter()
            .any(|e| matches!(e, DomainEvent::Hit { target, .. } if *target == id))
        {
            out.push(life);
        }
    }
    out
}

/// An opened vortex over enemies at `at_px` from its centre (one per entry), `grant` or none.
fn crowd_of(grant: Option<AreaGrant>, at_px: &[i32]) -> (World, State) {
    let (mut w, mut s) = bare(3);
    let (a, j) = name(&mut w, vortex(), None);
    styled(&mut w, &mut s, &[grant]);
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    let c = centre(&s.lingers[0]);
    for (e, d) in s.enemies.iter_mut().zip(at_px) {
        e.at = Point {
            x: Fx(c.x.0 + px(*d).0),
            y: c.y,
        };
    }
    (w, s)
}

/// O2: 16 pulses on lives 15, 30, ..., 240 against the control's 12; gone after the last.
#[test]
fn it_pulses_longer() {
    let (w, mut s) = crowd_of(Some(BONUS), &[50]);
    let got = pulses(&w, &mut s, 0, 300);
    assert_eq!(got, (1..=16).map(|k| k * 15).collect::<Vec<u32>>());
    assert!(s.lingers.is_empty(), "gone after tick 240's pulse");
    let (w, mut s) = crowd_of(None, &[50]);
    let got = pulses(&w, &mut s, 0, 300);
    assert_eq!(got, (1..=12).map(|k| k * 15).collect::<Vec<u32>>());
}

/// O3: an enemy 90 px out is reached only by the widened vortex, one 110 px out by neither (a
/// foe is hit when its body touches the shape, so the far one stands past the shape and the body).
#[test]
fn it_reaches_further() {
    let (w, mut s) = crowd_of(None, &[90, 110]);
    assert!(pulses(&w, &mut s, 0, 300).is_empty());
    let (w, mut s) = crowd_of(None, &[90, 110]);
    assert!(pulses(&w, &mut s, 1, 300).is_empty());
    let (w, mut s) = crowd_of(Some(BONUS), &[90, 110]);
    assert!(!pulses(&w, &mut s, 0, 300).is_empty());
    let (w, mut s) = crowd_of(Some(BONUS), &[90, 110]);
    assert!(pulses(&w, &mut s, 1, 300).is_empty());
}

fn grant_of(t: u32, r: u32, p: Option<u32>) -> Option<AreaGrant> {
    grant(t, r, p)
}

/// O4: the area's chance is the style's, replacing the node's, and a ready on-hit rune fires on
/// each pulse with a chance and not without one.
#[test]
fn the_proc_is_the_styles_and_replaces_the_nodes() {
    let proc = |n: LingerNode, g: AreaGrant| opened(n, Some(g)).0.proc_pct;
    let only = |p| AreaGrant {
        ticks_pct: 0,
        range_pct: 0,
        proc_pct: Some(p),
    };
    assert_eq!(proc(spin(), only(100)), Some(100));
    assert_eq!(
        proc(spin(), BONUS),
        Some(30),
        "no proc named keeps the node's"
    );
    let mut bare_node = spin();
    bare_node.proc_pct = None;
    assert_eq!(
        proc(bare_node, only(100)),
        Some(100),
        "an area with none gains it"
    );
    let mut hundred = spin();
    hundred.proc_pct = Some(100);
    assert_eq!(proc(hundred, only(40)), Some(40), "replaces, never raises");
    // A ready on-hit rune fires on a pulse of an entry that has a chance, and not otherwise.
    for (g, fires) in [(Some(only(100)), true), (None, false)] {
        let mut n = spin();
        n.proc_pct = None;
        let (mut w, mut s) = bare(3);
        let (a, j) = name(&mut w, n, None);
        styled(&mut w, &mut s, &[g]);
        for r in &mut s.players[slot(0)].runes {
            r.cooldown_left = 0;
        }
        let run = push_run(&mut s, 0, a, j);
        open(&w, &mut s, run);
        let me = s.players[slot(0)].at;
        s.enemies[0].at = me;
        let mut ev = Vec::new();
        for _ in 0..40 {
            zones::deal_lingers(&w, &mut s, &mut ev);
        }
        let fired = s.players[slot(0)].runes.iter().any(|r| r.cooldown_left > 0);
        assert_eq!(fired, fires, "grant {g:?}");
    }
}

/// O5: only the numbers a style names move; every combination of the three against the control.
#[test]
fn only_the_numbers_named_move() {
    for mask in 0..8u32 {
        let (t, r, p) = (mask & 1 != 0, mask & 2 != 0, mask & 4 != 0);
        let g = grant_of(
            if t { 33 } else { 0 },
            if r { 20 } else { 0 },
            p.then_some(100),
        );
        let (got, control) = opened(spin(), g);
        assert_eq!(got.ticks != control.ticks, t, "mask {mask}");
        assert_eq!(got.ticks_left != control.ticks_left, t, "mask {mask}");
        assert_eq!(got.shape != control.shape, r, "mask {mask}");
        assert_eq!(got.proc_pct != control.proc_pct, p, "mask {mask}");
    }
}

/// O7: each player's grant is read from that player's own slot.
#[test]
fn each_player_reads_their_own_grant() {
    let (mut w, mut s) = bare(3);
    let (a, j) = name(&mut w, vortex(), None);
    styled(
        &mut w,
        &mut s,
        &[None, Some(BONUS), grant_of(50, 0, Some(100))],
    );
    for i in 0..3 {
        let run = push_run(&mut s, i, a, j);
        open(&w, &mut s, run);
    }
    let shown: Vec<_> = s
        .lingers
        .iter()
        .map(|l| (l.owner, l.ticks, l.shape.clone(), l.proc_pct))
        .collect();
    assert_eq!(
        shown,
        [
            (0, 180, circle_of(80), None),
            (1, 240, circle_of(96), None),
            (2, 270, circle_of(80), Some(100)),
        ]
    );
}

/// O8: a `place` and a `player` area, and every node of the owner, are widened; an enemy's run
/// opens none.
#[test]
fn every_area_of_the_owner_is_widened_and_no_one_elses() {
    let (mut w, mut s) = bare(3);
    let (a, j) = name(&mut w, vortex(), None);
    styled(&mut w, &mut s, &[Some(BONUS)]);
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    // The same phase now names the spin: a `player` area of the same owner.
    w.attacks[usize::from(a.0)].phases[usize::from(j)].linger = Some(spin());
    let run = push_run(&mut s, 0, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 2);
    assert_eq!(s.lingers[0].shape, circle_of(96));
    assert_eq!(
        s.lingers[1].shape,
        ZoneShape::Circle {
            radius: Fx(Fx::px(72).0 * 120 / 100)
        }
    );
    assert_eq!(s.lingers[1].anchor, LingerAnchor::Player);
    assert_eq!(s.lingers[1].ticks, 240);
    // An enemy's run opens nothing, whatever the grants.
    let run = push_run(&mut s, 0, a, j);
    s.runs[run].owner = s.enemies[0].id;
    s.runs[run].friendly = false;
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), 2);
}

/// O9: the caps that count areas are checked first and unchanged: a bonus makes no room.
#[test]
fn a_bonus_makes_no_room() {
    let (mut w, mut s) = bare(2);
    let (a, j) = name(&mut w, vortex(), None);
    styled(&mut w, &mut s, &[Some(BONUS)]);
    for _ in 0..=MAX_LINGERS_PER_OWNER {
        let run = push_run(&mut s, 0, a, j);
        open(&w, &mut s, run);
    }
    assert_eq!(s.lingers.len(), MAX_LINGERS_PER_OWNER);
    assert!(s.lingers.iter().all(|l| l.ticks == 240));
    let run = push_run(&mut s, 1, a, j);
    open(&w, &mut s, run);
    assert_eq!(s.lingers.len(), MAX_LINGERS_PER_OWNER + 1);
    assert_eq!(s.lingers.last().map(|l| l.owner), Some(1));
    // The zone cap: room for one, the second is dropped.
    let cap = usize::try_from(crate::sim::MAX_ZONES_ALIVE).unwrap();
    let (mut w, mut s) = bare(1);
    let (a, j) = name(&mut w, vortex(), None);
    styled(&mut w, &mut s, &[Some(BONUS)]);
    let zones: Vec<_> = (0..cap - 1)
        .map(|_| super::linger_tests::zone(&s))
        .collect();
    s.zones = zones;
    for _ in 0..2 {
        let run = push_run(&mut s, 0, a, j);
        open(&w, &mut s, run);
    }
    assert_eq!(s.lingers.len(), 1);
}

/// O10: the run clamps again: 1,500 ticks at 33% hold 1,800, a 250 px circle at 20% holds 65,536.
#[test]
fn the_opening_clamps_again() {
    let mut long = vortex();
    long.ticks = 1_500;
    let (got, _) = opened(long, Some(BONUS));
    assert_eq!(
        (got.ticks, got.ticks_left),
        (MAX_LINGER_TICKS, MAX_LINGER_TICKS)
    );
    let mut wide = vortex();
    wide.shape = circle_of(250);
    let (got, _) = opened(wide, Some(BONUS));
    assert_eq!(got.shape, ZoneShape::Circle { radius: Fx(65_536) });
    let _ = ORIGIN;
    let _ = circle_phase;
}

// ---- Packs and runs on the Sword ----

use super::state::PlayerIdx;
use crate::engine::{Engine, Run};
use crate::id::EntityId;
use crate::input::Input;
use crate::pack::{Pack, PackError};
use crate::run_setup::RunSetup;
use crate::validate::Error;

const ME: PlayerIdx = PlayerIdx::SOLO;
const BIG: u32 = 1_000_000_000;

fn st(e: &mut Engine) -> &mut State {
    match e.run_mut() {
        Run::V2 { state, .. } => state,
        Run::V1 { .. } => panic!("the live rules"),
    }
}

/// The JSON of a node in the pack's own spelling (lengths are 1/256 px).
fn node_json(anchor: &str, ticks: u32, rate: u32, radius_px: i32, proc: Option<u32>) -> Value {
    let mut n = json!({ "anchor": anchor, "ticks": ticks, "rate_ticks": rate,
        "shape": { "type": "circle", "radius": radius_px * 256 }, "damage_pct": 100 });
    if let Some(p) = proc {
        n["proc_pct"] = json!(p);
    }
    n
}

/// A short attack whose strike phase names `node`.
fn lingering(node: Value) -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "type": "strike", "ticks": 2, "linger": node,
          "hit_box": { "type": "circle", "radius": 20 * 256, "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 3 }] })
}

/// A harmless second kind: a style that names no area bonus.
fn other() -> Value {
    json!({ "type": "combo_tempo_pct", "max_stacks": 2, "effects": [
        { "type": "speed_pct", "pct": 5 }] })
}

#[derive(Clone, Default)]
struct Setup {
    own: Vec<Value>,
    levels: [Option<Vec<Value>>; 3],
    /// Attacks laid over steps of the base tree: the presses ("AA") and the attack's JSON.
    attacks: Vec<(String, Value)>,
    /// Edits of the Sword's weapon JSON: a JSON pointer and the value set there.
    edits: Vec<(String, Value)>,
}

impl Setup {
    fn new(own: Vec<Value>) -> Setup {
        Setup {
            own,
            ..Setup::default()
        }
    }

    fn level(mut self, i: usize, kinds: Vec<Value>) -> Setup {
        self.levels[i] = Some(kinds);
        self
    }

    fn attack(mut self, presses: &str, attack: Value) -> Setup {
        self.attacks.push((presses.to_owned(), attack));
        self
    }

    fn edit(mut self, pointer: &str, v: Value) -> Setup {
        self.edits.push((pointer.to_owned(), v));
        self
    }

    fn value(&self) -> Value {
        let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
        strip(&mut v["expertise"]);
        let w = v["weapons"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["id"] == "giant_sword")
            .expect("the Sword");
        let tree = &mut w["trees"][0]["weapon"];
        for (presses, attack) in &self.attacks {
            let mut at = &mut tree["combo"];
            for (i, p) in presses.chars().enumerate() {
                if i > 0 {
                    at = &mut at["next"];
                }
                at = &mut at[if p == 'B' { "smash" } else { "main" }];
            }
            at["attack"] = attack.clone();
        }
        for (pointer, value) in &self.edits {
            let (parent, key) = pointer.rsplit_once('/').expect("a pointer");
            tree.pointer_mut(parent).expect("a parent")[key] = value.clone();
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

    /// `(path, message)` of every refusal the pack check makes; none when it loads.
    fn issues(&self) -> Vec<(String, String)> {
        match Pack::from_bytes(&serde_json::to_vec(&self.value()).unwrap()) {
            Ok(_) => Vec::new(),
            Err(PackError::File {
                file: "expertise",
                error: Error::Invalid(issues),
            }) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
            Err(e) => panic!("expected an expertise refusal or a load, got {e:?}"),
        }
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

fn sword_index() -> usize {
    let v = Setup::default().value();
    v["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise")
}

/// The path of the style's own kind `k`.
fn own_kind(k: usize) -> String {
    format!("$.weapons[{}].styles[0].kinds[{k}]", sword_index())
}

/// The path of kind `k` of the style's first option at upgrade `field`.
fn level_kind(field: &str, k: usize) -> String {
    format!(
        "$.weapons[{}].styles[0].{field}[0].kinds[{k}]",
        sword_index()
    )
}

fn refused(issues: &[(String, String)], path: &str, word: &str) -> bool {
    issues.iter().any(|(p, m)| p == path && m.contains(word))
}

/// The Sword's first step names the vortex: the shape of Big Top's full-smash attack.
fn big_top(own: Vec<Value>) -> Setup {
    Setup::new(own).attack("A", lingering(node_json("place", 180, 15, 80, None)))
}

/// One tick of `e`, pressing the main button when `press`, the foes held 60 px ahead and refilled.
fn drive(e: &mut Engine, press: bool) {
    let s = st(e);
    s.players[ME].hp = 1_000_000;
    let (at, facing) = (s.players[ME].at, s.players[ME].facing);
    let scale = i64::from(crate::trig::SCALE);
    let along = i64::from(Fx::px(60).0);
    for f in &mut s.enemies {
        f.hp = BIG;
        f.at = Point {
            x: Fx(at.x.0 + i32::try_from(i64::from(facing.x) * along / scale).unwrap()),
            y: Fx(at.y.0 + i32::try_from(i64::from(facing.y) * along / scale).unwrap()),
        };
    }
    let i = Input {
        main: press,
        ..Input::default()
    };
    e.step(&[i, Input::default(), Input::default()]);
}

struct Rig {
    e: Engine,
}

fn rig(setup: &Setup, foes: u32) -> Rig {
    let pack = setup.pack();
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&run, pack.content(), 1).expect("a run");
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
        f.defence = 0;
        s.enemies.push(f);
    }
    s.next_id += foes;
    let p = &mut s.players[ME];
    p.hp = 1_000_000;
    p.max_hp = 1_000_000;
    p.invulnerable = 0;
    if let Some(g) = s.players.career_mut(ME).expertise.as_mut() {
        g.style = Some(0);
        g.level = 10;
    }
    Rig { e }
}

impl Rig {
    /// One tick, pressing the main button when `press`, the foes held 60 px ahead and refilled.
    fn tick(&mut self, press: bool) {
        drive(&mut self.e, press);
    }

    /// Ticks until an area stands (pressing once first); its entry.
    fn open(&mut self) -> Linger {
        for k in 0..30 {
            self.tick(k == 0);
            if let Some(l) = st(&mut self.e).lingers.first() {
                return l.clone();
            }
        }
        panic!("no area opened");
    }

    fn view(&self) -> crate::snapshot::LingerView {
        self.e.snapshot().lingers[0].clone()
    }

    fn take(&mut self, place: u8) {
        st(&mut self.e)
            .players
            .career_mut(ME)
            .expertise
            .as_mut()
            .expect("a gauge")
            .path
            .push(place);
    }
}

fn area(t: Option<u32>, r: Option<u32>, p: Option<u32>) -> Value {
    bonus(t, r, p)
}

/// O1 (view): the view carries the baked length and reach: 240 ticks and 96 px, the control's
/// 180 and 80 px.
#[test]
fn the_view_carries_the_baked_numbers() {
    for (own, ticks, radius) in [
        (vec![area(Some(33), Some(20), None)], 240, 96),
        (vec![other()], 180, 80),
    ] {
        let mut r = rig(&big_top(own), 1);
        let entry = r.open();
        assert_eq!(u32::from(entry.ticks), ticks);
        let view = r.view();
        assert_eq!(view.ticks, ticks);
        assert_eq!(view.shape, circle_of(radius));
    }
}

/// O6: an open area is baked: a path place restating `ticks_pct` changes nothing inside it, the
/// next one opens with the new number, and a save and restore mid-area change nothing after.
#[test]
fn an_open_area_is_baked_and_survives_a_save() {
    let setup = big_top(vec![area(Some(33), Some(20), None)])
        .attack("AA", lingering(node_json("place", 180, 15, 80, None)))
        .level(0, vec![area(Some(100), None, None)]);
    let mut r = rig(&setup, 1);
    let first = r.open();
    for _ in 0..3 {
        r.tick(false);
    }
    let mut control = r.e.clone();
    r.take(0);
    // The second step opens the next area under the new numbers; the first area and the
    // control's (the same presses, no place taken) agree on every tick.
    for k in 0..30 {
        r.tick(k == 0);
        drive(&mut control, k == 0);
        let (mine, theirs) = (
            st(&mut r.e).lingers[0].clone(),
            st(&mut control).lingers[0].clone(),
        );
        assert_eq!(mine, theirs, "tick {k}");
        if st(&mut r.e).lingers.len() == 2 {
            break;
        }
    }
    let lingers = st(&mut r.e).lingers.clone();
    assert_eq!(lingers.len(), 2);
    assert_eq!(
        (lingers[0].ticks, lingers[0].shape.clone()),
        (first.ticks, first.shape.clone()),
        "the open area is unchanged"
    );
    assert_eq!(lingers[1].ticks, 360, "the next area: 100% longer");
    assert_eq!(lingers[1].shape, circle_of(96));
    // Save and restore mid-area: equal entries, equal hashes on every later tick.
    use crate::savepoint::Reader;
    use crate::savepoint::testing::to_bytes;
    let bytes = to_bytes(st(&mut r.e));
    let mut back = r.e.clone();
    let fresh = st(&mut back).clone();
    let restored = State::decode_over(&mut Reader::new(&bytes), &fresh).expect("a decode");
    assert_eq!(restored.lingers, st(&mut r.e).lingers);
    *st(&mut back) = restored;
    for tick in 0..300 {
        drive(&mut r.e, false);
        drive(&mut back, false);
        assert_eq!(back.state_hash(), r.e.state_hash(), "tick {tick} after");
    }
}

// ---- The pack check ----

fn vortex_attack() -> Value {
    lingering(node_json("place", 180, 15, 80, None))
}

fn gauge_kind(attack: Value) -> Value {
    json!({ "type": "gauge", "max": 1000, "per_step": 10, "step_cap": 20,
        "spend": { "type": "full_smash", "attack": attack } })
}

/// P1: the kind loads with each field alone and together over a node; a gauge's full-smash attack
/// that carries the node (Big Top's and Rune Bloom's shape) counts with no node in the tree.
#[test]
fn the_kind_loads_over_a_lingering_area() {
    for kind in [
        area(Some(33), None, None),
        area(None, Some(20), None),
        area(None, None, Some(100)),
        area(Some(33), Some(20), Some(100)),
    ] {
        let issues = big_top(vec![kind.clone()]).issues();
        assert!(issues.is_empty(), "{kind}: {issues:?}");
        // The bundled pack names none: the old-content pack loads with the node alone.
        let issues = Setup::new(vec![other(), gauge_kind(vortex_attack()), kind.clone()]).issues();
        assert!(issues.is_empty(), "{kind}: {issues:?}");
    }
}

/// P2: no lingering area anywhere: refused at the kind; a node on a charge level, a hold's
/// release or a dash step counts; a gauge named at a later level counts; a preset counts as none.
#[test]
fn a_bonus_needs_a_lingering_area() {
    let kind = area(Some(33), None, None);
    let word = "the weapon names no lingering area";
    let none = Setup::new(vec![kind.clone()]).issues();
    assert!(refused(&none, &own_kind(0), word), "{none:?}");
    // A gauge whose attack is a preset carries none.
    let preset = json!({ "preset": { "id": "slash" } });
    let issues = Setup::new(vec![gauge_kind(preset), kind.clone()]).issues();
    assert!(refused(&issues, &own_kind(1), word), "{issues:?}");
    let on_charge = Setup::new(vec![kind.clone()]).edit(
        "/combo/main/charge",
        json!({ "levels": [{ "at_ticks": 20, "attack": vortex_attack() }], "max_ticks": 60 }),
    );
    let issues = on_charge.issues();
    assert!(issues.is_empty(), "a charge level: {issues:?}");
    let on_hold = Setup::new(vec![kind.clone()]).edit(
        "/combo/main/hold",
        json!({ "loop": { "inline": [
            { "kind": "active", "type": "strike", "ticks": 4,
              "hit_box": { "type": "circle", "radius": 20 * 256,
                           "offset": { "forward": 0, "right": 0 } } }] },
            "release": vortex_attack(), "max_ticks": 60 }),
    );
    let issues = on_hold.issues();
    assert!(issues.is_empty(), "a hold's release: {issues:?}");
    let on_dash = Setup::new(vec![kind.clone()]).edit("/dash/main/attack", vortex_attack());
    let issues = on_dash.issues();
    assert!(issues.is_empty(), "a dash step: {issues:?}");
    // A gauge named at a later level than the bonus counts.
    let later = Setup::new(vec![kind.clone()]).level(0, vec![gauge_kind(vortex_attack())]);
    let issues = later.issues();
    assert!(issues.is_empty(), "a later gauge: {issues:?}");
}

/// P3: the kind at the style's level and again at a place loads; twice in one level is refused.
#[test]
fn a_bonus_may_be_restated_at_a_place_but_not_twice_in_a_level() {
    let kind = area(Some(10), None, None);
    let issues = big_top(vec![kind.clone()])
        .level(0, vec![area(None, Some(20), None)])
        .issues();
    assert!(issues.is_empty(), "{issues:?}");
    let twice = big_top(vec![kind.clone(), area(None, Some(20), None)]).issues();
    assert!(
        refused(
            &twice,
            &own_kind(1),
            "the level already names an area bonus"
        ),
        "{twice:?}"
    );
}

/// P4: a folded number that would take a node past its cap is refused at its field, the cap
/// reached exactly loads, and a proc is never refused for a cap.
#[test]
fn a_number_past_a_cap_is_refused() {
    let long = |ticks: u32, pct: u32| {
        Setup::new(vec![area(Some(pct), None, None)])
            .attack("A", lingering(node_json("place", ticks, 15, 80, None)))
            .issues()
    };
    let at = format!("{}.ticks_pct", own_kind(0));
    let refusal = long(1_500, 33);
    assert!(
        refused(&refusal, &at, "the area would last 1995 ticks, past 1800"),
        "{refusal:?}"
    );
    assert!(long(1_500, 20).is_empty());
    let wide = |radius: i32, pct: u32| {
        Setup::new(vec![area(None, Some(pct), None)])
            .attack("A", lingering(node_json("place", 180, 15, radius, None)))
            .issues()
    };
    let at = format!("{}.range_pct", own_kind(0));
    let refusal = wide(250, 20);
    assert!(
        refused(&refusal, &at, "the area would reach past the widest shape"),
        "{refusal:?}"
    );
    assert!(wide(213, 20).is_empty());
    // A later level restating `range_pct` 100 is read on the finished path.
    let restated = |radius: i32| {
        Setup::new(vec![area(Some(10), None, None)])
            .attack("A", lingering(node_json("place", 180, 15, radius, None)))
            .level(0, vec![area(None, Some(100), None)])
            .issues()
    };
    assert!(restated(80).is_empty());
    let refusal = restated(140);
    let at = format!("{}.range_pct", level_kind("upgrade_1", 0));
    assert!(
        refused(&refusal, &at, "past the widest shape"),
        "{refusal:?}"
    );
    // A bonus that is only a proc is never refused for a cap.
    let proc = Setup::new(vec![area(None, None, Some(100))])
        .attack("A", lingering(node_json("place", 1_800, 15, 256, None)))
        .issues();
    assert!(proc.is_empty(), "{proc:?}");
}

/// P5: Big Top's shape (the vortex, upgrade 2 naming 33% and 20%) loads and the run opens 240
/// ticks and 96 px; Rune Bloom's (the spin with a 30% proc, upgrade 2 naming a proc of 100) loads,
/// and the entry holds 100 from that level and 30 before it.
#[test]
fn the_two_designs_load_and_play() {
    let big = big_top(vec![other()]).level(1, vec![area(Some(33), Some(20), None)]);
    assert!(big.issues().is_empty(), "{:?}", big.issues());
    let bloom = Setup::new(vec![other()])
        .attack("A", lingering(node_json("player", 180, 20, 72, Some(30))))
        .level(1, vec![area(None, None, Some(100))]);
    assert!(bloom.issues().is_empty(), "{:?}", bloom.issues());
    // The same shapes with the bonus at the first upgrade, taken in the run.
    let big = big_top(vec![other()]).level(0, vec![area(Some(33), Some(20), None)]);
    let mut r = rig(&big, 1);
    r.take(0);
    let entry = r.open();
    assert_eq!((entry.ticks, entry.shape), (240, circle_of(96)));
    let bloom = Setup::new(vec![other()])
        .attack("A", lingering(node_json("player", 180, 20, 72, Some(30))))
        .level(0, vec![area(None, None, Some(100))]);
    let before = rig(&bloom, 1).open().proc_pct;
    let mut r = rig(&bloom, 1);
    r.take(0);
    let after = r.open().proc_pct;
    assert_eq!((before, after), (Some(30), Some(100)));
}

/// F1 (world): each style and number of places taken has its own fold; a path taken in fewer
/// places does not see a later level's number, and a style naming none has none.
#[test]
fn the_world_reads_the_grant_of_the_places_taken() {
    let setup = big_top(vec![area(Some(33), Some(20), Some(100))])
        .level(0, vec![area(None, Some(50), None)])
        .level(1, vec![area(Some(10), None, None)]);
    let mut r = rig(&setup, 1);
    for (path, want) in [
        (vec![], grant(33, 20, Some(100))),
        (vec![0], grant(33, 50, Some(100))),
        (vec![0, 0], grant(10, 50, Some(100))),
    ] {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        state
            .players
            .career_mut(ME)
            .expertise
            .as_mut()
            .expect("a gauge")
            .path = path.clone();
        assert!(world.has_area);
        assert_eq!(world.area_of(state, ME).copied(), want, "path {path:?}");
    }
    let mut r = rig(&big_top(vec![other()]), 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_area);
    assert!(world.area_of(state, ME).is_none());
}

// ---- Dormancy ----

/// D1: a style that names the bonus over a node but whose player never opens the area, and one
/// that picks another style, hash like the same pack with the kind removed on every tick.
/// Guard, expected green at once (the corpus and the observables, unedited, are the proof for the
/// bundled pack).
#[test]
fn a_style_that_never_opens_an_area_plays_as_its_control() {
    for style in [0u8, 1] {
        let mut with = rig(&big_top(vec![area(Some(33), Some(20), Some(100))]), 1);
        let mut without = rig(&big_top(vec![]), 1);
        for r in [&mut with, &mut without] {
            if let Some(g) = st(&mut r.e).players.career_mut(ME).expertise.as_mut() {
                g.style = Some(style);
            }
        }
        for tick in 0..240 {
            drive(&mut with.e, false);
            drive(&mut without.e, false);
            assert_eq!(
                with.e.state_hash(),
                without.e.state_hash(),
                "style {style}, tick {tick}"
            );
        }
        assert!(st(&mut with.e).lingers.is_empty());
    }
}
