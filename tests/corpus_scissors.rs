//! The three Giant Scissors run cases, `scissors_cutting_edge`, `scissors_twin_blades` and
//! `scissors_cross_cut` (ADR-SIM-7, ADR-SIM-9): the solo run corpus plays `giant_scissors` with one
//! style locked in the setup, and these promises read the picks and the style's visible effect
//! from the replay and its re-simulated events and snapshots, never from the seed. The promise is
//! `scissors_miss`: the first predicate a run misses, as a message; `promise` in `corpus_seeds.rs`
//! and the tests below use it. The numbers a promise compares with are read from the bundled pack,
//! never typed here.
//!
//! Cutting Edge's X is a full-bar smash: its two slash lines cross ahead of the player, and a foe
//! on the crossing is on both lines, so it is hit once (`keeps_hits`). The hits come a few ticks
//! after the spend (attack speed shortens the wind-up), so the X's window is "after the spend,
//! before the next combo step".
//!
//! Twin Blades' repeats overlap the next press's, so the capstone's pair on the fifth step is read
//! as a count of repeat ticks between a depth 5 step and the next chain's first step.
//!
//! Cross-cut's own effect, the closing hit, lands on no foe on the current numbers (the snip and
//! the sweep kill every regular enemy, so the hit list is dead when the repeat is due): the case
//! pins the picks and the snip's `vulnerable` on an elite, and nothing else.

use crate::common;
use crate::common::run::SCISSORS_TICKS;
use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::{case_content, runs_dir};
use serde_json::Value;
use std::fs;
use std::path::Path;
use stella_rain_core::attack::DamageType;
use stella_rain_core::engine::Outcome;
use stella_rain_core::event::{DomainEvent, Press};
use stella_rain_core::input::EquipAction;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::{self, RunReplay};
use stella_rain_core::snapshot::ExpertiseOfferKind;

const WEAPON: &str = "giant_scissors";
/// The smallest count of repeat ticks that only the capstone reaches between a depth 5 step and the
/// next chain: measured on 349 runs, at most 5 before the capstone and 6 or 7 after it.
const CAPSTONE_TICKS: usize = 6;
/// The most ticks after a depth 5 step that its repeats are counted, if no new chain starts.
const CHAIN_WITHIN: u32 = 90;

/// One spend of the full bar: its tick and the player's position and facing then (the X's anchor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Spend {
    pub tick: u32,
    pub at: (i32, i32),
    pub facing: (i32, i32),
}

/// One hit of an X: its tick, the spend that dealt it, the target and the target's centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct XHit {
    pub tick: u32,
    pub spend: u32,
    pub target: u32,
    pub foe_at: (i32, i32),
}

/// One cull: its tick, whether it falls in an X window (the spend and the combo step are the same
/// tick) and whether the combo step it follows is a smash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cull {
    pub tick: u32,
    pub in_x: bool,
    pub smash: bool,
}

/// One `vulnerable` put on a target by a player, read on the tick it landed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mark {
    pub tick: u32,
    pub target: u32,
    pub ticks: u32,
    /// The target was an elite on the tick before.
    pub elite: bool,
    /// A player's Pierce hit on the same target the same tick.
    pub pierce: bool,
    /// The `total` of the target's snapshot `vulnerable` on that tick (`None` if it shows none).
    pub snapshot: Option<u32>,
}

/// What a Scissors run did, read by re-simulating it. A tick is the engine's tick after the step
/// whose events are read; a pick's tick is the one it was taken at.
#[derive(Default, Clone)]
pub(crate) struct ScissorsReach {
    /// Each `TreePick`: the offer's kind, the id at the taken option and the tick it was taken at.
    pub picks: Vec<(ExpertiseOfferKind, String, u32)>,
    pub spends: Vec<Spend>,
    pub x_hits: Vec<XHit>,
    pub culls: Vec<Cull>,
    /// The ticks of a player's delayed repeat hit.
    pub repeats: Vec<u32>,
    /// Each `ComboStep`: its tick, press and depth.
    pub steps: Vec<(u32, Press, u8)>,
    pub marks: Vec<Mark>,
}

type Where = (i32, i32);

/// The ids, centres and elite flags of the enemies of a snapshot.
fn foes(s: &stella_rain_core::snapshot::Snapshot) -> Vec<(u32, Where, bool)> {
    s.entities
        .iter()
        .map(|e| (e.id.0, (e.at.x.0, e.at.y.0), e.elite))
        .collect()
}

/// Re-simulates `replay` (a verified run) with its `content` and reads what it did.
pub(crate) fn scissors_reach_of(replay: &RunReplay, content: &RunContent) -> ScissorsReach {
    let mut engine = run_steps::start(replay, content);
    let mut r = ScissorsReach::default();
    let mut prev: Vec<(u32, Where, bool)> = Vec::new();
    // The latest spend still open (no combo step after its tick), the latest combo step.
    let mut open: Option<Spend> = None;
    let mut last_step: Option<(u32, Press)> = None;
    let mut last_spend_tick: Option<u32> = None;
    for step in RunSteps::of(replay).steps() {
        if let Step::Actions(actions) = step
            && let Some(EquipAction::TreePick { option }) = actions[0]
        {
            let ready = engine.snapshot().players[0]
                .tree_ready
                .clone()
                .expect("a tree pick is made at an offer");
            let id = ready.options[option as usize].as_str().to_string();
            r.picks.push((ready.kind, id, engine.tick()));
        }
        run_steps::apply(&mut engine, step);
        if !matches!(step, Step::Tick(_)) {
            continue;
        }
        let tick = engine.tick();
        let s = engine.snapshot();
        let me = &s.players[0];
        let events = engine.events();
        let now = foes(&s);
        let foe_at = |id: u32| -> Option<Where> {
            prev.iter()
                .chain(now.iter())
                .find(|f| f.0 == id)
                .map(|f| f.1)
        };
        for e in events {
            match e {
                DomainEvent::ComboStep { press, depth } => {
                    r.steps.push((tick, *press, *depth));
                    last_step = Some((tick, *press));
                    if open.is_some_and(|o| o.tick < tick) {
                        open = None;
                    }
                }
                DomainEvent::GaugeSpent { style, .. }
                    if style.as_ref().is_some_and(|s| s.as_str() == "cutting_edge") =>
                {
                    let spend = Spend {
                        tick,
                        at: (me.at.x.0, me.at.y.0),
                        facing: (me.facing.x, me.facing.y),
                    };
                    r.spends.push(spend);
                    open = Some(spend);
                    last_spend_tick = Some(tick);
                }
                DomainEvent::Hit {
                    target,
                    rune: None,
                    repeat: false,
                    echo: false,
                    player: Some(_),
                    ..
                } => {
                    if let Some(o) = open
                        && o.tick < tick
                        && let Some(at) = foe_at(target.0)
                    {
                        r.x_hits.push(XHit {
                            tick,
                            spend: o.tick,
                            target: target.0,
                            foe_at: at,
                        });
                    }
                }
                DomainEvent::Culled { .. } => {
                    let step = last_step;
                    r.culls.push(Cull {
                        tick,
                        in_x: step.is_some_and(|(t, _)| Some(t) == last_spend_tick),
                        smash: step.is_some_and(|(_, p)| p == Press::Smash),
                    });
                }
                _ => {}
            }
            if let DomainEvent::Hit {
                repeat: true,
                player: Some(_),
                ..
            } = e
                && r.repeats.last() != Some(&tick)
            {
                r.repeats.push(tick);
            }
            if let DomainEvent::StatusApplied {
                target,
                status,
                duration_ticks,
                source: Some(_),
                ..
            } = e
                && status.as_str() == "vulnerable"
            {
                let same = |f: &dyn Fn(&DomainEvent) -> bool| events.iter().any(f);
                let pierce = same(
                    &|x| matches!(x, DomainEvent::Hit { target: t, damage_type: Some(DamageType::Pierce), player: Some(_), .. } if t == target),
                );
                let snapshot = s
                    .entities
                    .iter()
                    .find(|en| en.id == *target)
                    .and_then(|en| en.statuses.iter().find(|st| st.id.as_str() == "vulnerable"))
                    .map(|st| st.total);
                r.marks.push(Mark {
                    tick,
                    target: target.0,
                    ticks: *duration_ticks,
                    elite: prev.iter().any(|f| f.0 == target.0 && f.2),
                    pierce,
                    snapshot,
                });
            }
        }
        prev = now;
    }
    r
}

/// The numbers of the Scissors in the bundled pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Numbers {
    /// The ticks of the snip's `vulnerable` (every smash's snip agrees).
    pub snip_ticks: u32,
    /// How far ahead of the player the X's two lines cross, in Fx.
    pub crossing: i64,
    /// Half the X's line width, in Fx.
    pub half_width: i64,
    /// The number of the capstone's repeat entries on five `main` presses.
    pub cap_entries: usize,
}

fn num(v: &Value) -> i64 {
    v.as_i64().expect("a number")
}

/// Every `vulnerable.ticks` found under `v`.
fn vulnerable_ticks(v: &Value, out: &mut Vec<i64>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "vulnerable" {
                    out.push(num(&x["ticks"]));
                } else {
                    vulnerable_ticks(x, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| vulnerable_ticks(x, out)),
        _ => {}
    }
}

/// Reads `Numbers` from the bundled weapons and expertise files.
pub(crate) fn bundled_numbers() -> Numbers {
    let weapons: Value = serde_json::from_slice(common::bundled_file("weapons")).unwrap();
    let weapon = weapons["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == WEAPON)
        .expect("the Scissors are in the bundled weapons");
    let mut snips = Vec::new();
    vulnerable_ticks(weapon, &mut snips);
    assert!(
        !snips.is_empty() && snips.iter().all(|t| *t == snips[0]),
        "every snip of the Scissors has the same vulnerable ticks: {snips:?}"
    );
    let file: Value = serde_json::from_slice(common::bundled_file("expertise")).unwrap();
    let w = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Scissors are in the bundled expertise");
    let style = |id: &str| -> &Value {
        w["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap_or_else(|| panic!("{id} is in the bundled pack"))
    };
    let kinds = |v: &Value| v["kinds"].as_array().unwrap().clone();
    let edge = style("cutting_edge");
    let gauge = kinds(edge)
        .into_iter()
        .find(|k| k["type"] == "gauge")
        .expect("Cutting Edge has a gauge");
    let lines: Vec<Value> = gauge["spend"]["attack"]["inline"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == "active")
        .map(|p| p["hit_box"].clone())
        .collect();
    assert_eq!(lines.len(), 2, "the X is two lines");
    let (a, b) = (&lines[0], &lines[1]);
    for k in ["offset", "length", "width"] {
        let same = if k == "offset" {
            a[k]["forward"] == b[k]["forward"]
        } else {
            a[k] == b[k]
        };
        assert!(same, "the X's two lines share their {k}");
    }
    // The lines are 45 degrees each way (`46341 / 65536` is cos 45 degrees), so they cross ahead
    // of the player at the offset plus half a length along the facing.
    let crossing = num(&a["offset"]["forward"]) + num(&a["length"]) / 2 * 46_341 / 65_536;
    let cap = &style("twin_blades")["capstone"][0];
    let cap_entries = kinds(cap)
        .iter()
        .filter(|k| {
            k["type"] == "repeat"
                && k["step"]
                    .as_array()
                    .is_some_and(|s| s.len() == 5 && s.iter().all(|p| p == "main"))
        })
        .count();
    Numbers {
        snip_ticks: u32::try_from(snips[0]).unwrap(),
        crossing,
        half_width: num(&a["width"]) / 2,
        cap_entries,
    }
}

/// The first predicate the case in `case` misses of the promise of the Scissors style `style`
/// (`cutting_edge`, `twin_blades` or `cross_cut`), or `None`. Each predicate reads the replay and
/// the re-simulated state, never the seed; the weapon is the first.
pub(crate) fn scissors_miss(case: &Path, style: &str) -> Option<String> {
    let bytes = fs::read(case.join("run.replay")).unwrap();
    let replay = RunReplay::from_bytes(&bytes).unwrap();
    if replay.setup.weapon.as_str() != WEAPON {
        return Some(format!(
            "the weapon is {}, not {WEAPON}",
            replay.setup.weapon.as_str()
        ));
    }
    let locked: Option<Vec<&str>> = replay
        .setup
        .unlocked_styles
        .as_ref()
        .map(|v| v.iter().map(|s| s.as_str()).collect());
    if locked.as_deref() != Some(&[style][..]) {
        return Some(format!(
            "the styles unlocked are {locked:?}, not [{style:?}]"
        ));
    }
    let content = match case_content(case) {
        Ok(c) => c,
        Err(e) => return Some(format!("the case has no content: {e}")),
    };
    let v = match run_replay::verify_run_with(&bytes, &content) {
        Ok(v) => v,
        Err(e) => return Some(format!("the run does not verify: {e:?}")),
    };
    if v.outcome != Outcome::Running || v.ticks != SCISSORS_TICKS {
        return Some(format!(
            "the run ends {:?} at {}, not Running at {SCISSORS_TICKS}",
            v.outcome, v.ticks
        ));
    }
    let r = scissors_reach_of(&replay, &content);
    picks_miss(&r, style).or_else(|| match style {
        "cutting_edge" => cutting_edge_miss(&r, &bundled_numbers()),
        "twin_blades" => twin_blades_miss(&r),
        "cross_cut" => cross_cut_miss(&r, &bundled_numbers()),
        other => panic!("no Scissors promise for the style `{other}`"),
    })
}

/// Cutting Edge's effect promise, for the case table.
pub(crate) fn cutting_edge_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    cutting_edge_miss(&scissors_reach_of(replay, content), &bundled_numbers())
}

/// Twin Blades' effect promise, for the case table.
pub(crate) fn twin_blades_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    twin_blades_miss(&scissors_reach_of(replay, content))
}

/// Cross-cut's effect promise, for the case table.
pub(crate) fn cross_cut_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    cross_cut_miss(&scissors_reach_of(replay, content), &bundled_numbers())
}

/// The four picks of a style, in order: `Style`, `Upgrade` `_up_1`, `Upgrade` `_up_2`, `Capstone`
/// `_cap`.
fn picks_miss(r: &ScissorsReach, style: &str) -> Option<String> {
    let want = [
        (ExpertiseOfferKind::Style, style.to_string()),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_1")),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_2")),
        (ExpertiseOfferKind::Capstone, format!("{style}_cap")),
    ];
    let got: Vec<_> = r.picks.iter().map(|p| (p.0, p.1.clone())).collect();
    (got != want).then(|| format!("the picks are {got:?}, not {want:?}"))
}

/// The four phases the picks cut a run into: from the style pick, `up_1`, `up_2` and the capstone.
fn phases(r: &ScissorsReach) -> [(u32, u32); 4] {
    let [a, b, c, d] = [r.picks[0].2, r.picks[1].2, r.picks[2].2, r.picks[3].2];
    [(a, b), (b, c), (c, d), (d, u32::MAX)]
}

/// Whether the X hit `h` is on both lines: its foe's centre within the half width of the
/// crossing point, which lies `crossing` ahead of the player along the facing at the spend.
fn at_crossing(r: &ScissorsReach, h: &XHit, n: &Numbers) -> bool {
    let Some(s) = r.spends.iter().find(|s| s.tick == h.spend) else {
        return false;
    };
    let scale = 65_536i64;
    let px = i64::from(s.at.0) + i64::from(s.facing.0) * n.crossing / scale;
    let py = i64::from(s.at.1) + i64::from(s.facing.1) * n.crossing / scale;
    let (dx, dy) = (i64::from(h.foe_at.0) - px, i64::from(h.foe_at.1) - py);
    dx * dx + dy * dy <= n.half_width * n.half_width
}

/// Cutting Edge: the gauge pays in each phase; the X lands in each phase; one hit per foe per X;
/// a hit on the crossing of its two lines; a cull inside an X window; every cull in a smash's swing.
fn cutting_edge_miss(r: &ScissorsReach, n: &Numbers) -> Option<String> {
    let t_style = r.picks[0].2;
    for (i, &(from, to)) in phases(r).iter().enumerate() {
        if !r.spends.iter().any(|s| s.tick >= from && s.tick < to) {
            return Some(format!(
                "no gauge spend of cutting_edge in phase {i} ({from}..{to})"
            ));
        }
    }
    for (i, &(from, to)) in phases(r).iter().enumerate() {
        if !r.x_hits.iter().any(|h| h.tick >= from && h.tick < to) {
            return Some(format!("no X hit in phase {i} ({from}..{to})"));
        }
    }
    for h in &r.x_hits {
        if r.x_hits
            .iter()
            .any(|o| o.spend == h.spend && o.target == h.target && o.tick > h.tick)
        {
            return Some(format!(
                "foe {} is hit twice by the X spent at tick {}",
                h.target, h.spend
            ));
        }
    }
    if !r.x_hits.iter().any(|h| at_crossing(r, h, n)) {
        return Some(format!(
            "no X hit has its foe within {} of the crossing {} ahead",
            n.half_width, n.crossing
        ));
    }
    if !r.culls.iter().any(|c| c.tick >= t_style && c.in_x) {
        return Some("no cull in an X window after the style pick".into());
    }
    r.culls
        .iter()
        .find(|c| !c.smash)
        .map(|c| format!("the cull at tick {} falls in a normal's swing", c.tick))
}

/// The repeat ticks counted for the depth 5 `Main` step at `tick`: those from it to the next
/// depth 1 `Main` step, at most `CHAIN_WITHIN` ticks later.
fn chain_repeats(r: &ScissorsReach, tick: u32) -> usize {
    let end = r
        .steps
        .iter()
        .find(|&&(t, p, d)| t > tick && p == Press::Main && d == 1)
        .map_or(u32::MAX, |s| s.0)
        .min(tick + CHAIN_WITHIN);
    r.repeats.iter().filter(|&&t| t >= tick && t < end).count()
}

/// Twin Blades: a repeat tick in each of the four segments and none before the first combo step;
/// after the capstone a depth 5 step whose chain holds `CAPSTONE_TICKS` repeat ticks; none before.
fn twin_blades_miss(r: &ScissorsReach) -> Option<String> {
    for (i, &(lo, hi)) in phases(r).iter().enumerate() {
        if !r.repeats.iter().any(|t| (lo..hi).contains(t)) {
            return Some(format!(
                "no repeat hit in segment {i} ({lo}..{hi}): {:?}",
                r.repeats.len()
            ));
        }
    }
    let first_step = r.steps.first().map(|s| s.0);
    if let Some(&rep) = r.repeats.first()
        && first_step.is_none_or(|s| rep < s)
    {
        return Some(format!(
            "a repeat hit at tick {rep} comes before the first combo step ({first_step:?})"
        ));
    }
    let t_cap = r.picks[3].2;
    let deep = |from: u32, to: u32| -> Vec<(u32, usize)> {
        r.steps
            .iter()
            .filter(|&&(t, p, d)| t >= from && t < to && p == Press::Main && d == 5)
            .map(|&(t, _, _)| (t, chain_repeats(r, t)))
            .collect()
    };
    let after = deep(t_cap, u32::MAX);
    if !after.iter().any(|&(_, c)| c >= CAPSTONE_TICKS) {
        return Some(format!(
            "no depth 5 step after the capstone (tick {t_cap}) has {CAPSTONE_TICKS} repeat ticks in its chain: {after:?}"
        ));
    }
    deep(0, t_cap)
        .into_iter()
        .find(|&(_, c)| c >= CAPSTONE_TICKS)
        .map(|(t, c)| {
            format!(
                "the depth 5 step at tick {t} before the capstone has {c} repeat ticks in its chain"
            )
        })
}

/// A named test of a mark.
type Check<'a> = (&'a str, &'a dyn Fn(&Mark) -> bool);

/// Cross-cut: the snip's `vulnerable` on an elite, at least once: a mark of the pack's ticks on a
/// target that was an elite the tick before, with a player's Pierce hit on it that tick, and
/// the target's snapshot showing the same `total`.
fn cross_cut_miss(r: &ScissorsReach, n: &Numbers) -> Option<String> {
    let t = n.snip_ticks;
    if r.marks.is_empty() {
        return Some("no vulnerable mark by a player".into());
    }
    let steps: [Check; 4] = [
        ("a mark of the snip's ticks", &|m| m.ticks == t),
        ("a mark on an elite", &|m| m.elite),
        (
            "a mark with a Pierce hit on the same target that tick",
            &|m| m.pierce,
        ),
        ("a mark the snapshot shows with the snip's ticks", &|m| {
            m.snapshot == Some(t)
        }),
    ];
    let mut left: Vec<&Mark> = r.marks.iter().collect();
    for (what, keep) in steps {
        left.retain(|m| keep(m));
        if left.is_empty() {
            return Some(format!("no vulnerable mark is {what} (snip {t} ticks)"));
        }
    }
    None
}

/// The promise as a panic, for the corpus tests and the seed search.
pub(crate) fn assert_scissors_cutting_edge(case: &Path) {
    if let Some(miss) = scissors_miss(case, "cutting_edge") {
        panic!("{miss}");
    }
}

pub(crate) fn assert_scissors_twin_blades(case: &Path) {
    if let Some(miss) = scissors_miss(case, "twin_blades") {
        panic!("{miss}");
    }
}

pub(crate) fn assert_scissors_cross_cut(case: &Path) {
    if let Some(miss) = scissors_miss(case, "cross_cut") {
        panic!("{miss}");
    }
}

fn case(name: &str) -> std::path::PathBuf {
    let dir = runs_dir().join(name);
    assert!(dir.is_dir(), "the case `{name}` is not in the corpus");
    dir
}

const STYLES: [(&str, &str); 3] = [
    ("scissors_cutting_edge", "cutting_edge"),
    ("scissors_twin_blades", "twin_blades"),
    ("scissors_cross_cut", "cross_cut"),
];

#[test]
fn the_scissors_cases_are_in_the_corpus_and_checked() {
    for (name, _) in STYLES {
        let dir = case(name);
        let replay = RunReplay::from_bytes(&fs::read(dir.join("run.replay")).unwrap()).unwrap();
        assert_eq!(replay.ticks, SCISSORS_TICKS, "{name}");
        // One set of hashes every 60th tick (ADR-SIM-3).
        assert_eq!(
            replay.checkpoints.len(),
            16 * (SCISSORS_TICKS / 60) as usize,
            "{name}"
        );
    }
    for (name, style) in STYLES {
        assert_eq!(scissors_miss(&case(name), style), None, "{name}");
    }
}

#[test]
fn the_scissors_promises_separate_the_styles() {
    for (name, _) in STYLES {
        for (_, other) in STYLES.iter().filter(|(n, _)| *n != name) {
            let miss = scissors_miss(&case(name), other).expect("not this style");
            assert!(
                miss.contains("styles unlocked"),
                "{name} as {other}: {miss}"
            );
        }
    }
}

#[test]
fn the_scissors_promises_refuse_another_weapon_run() {
    for (name, weapon) in [
        ("tuna_encore", "giant_tuna"),
        ("hammer_titan", "giant_hammer"),
        ("umbrella_rain_dance", "giant_umbrella"),
    ] {
        for (_, style) in STYLES {
            let miss = scissors_miss(&case(name), style).expect("no Scissors run");
            assert!(miss.contains(WEAPON), "{miss}");
            assert!(miss.contains(weapon), "{miss}");
        }
    }
}

/// The picks of the hand-built reaches: 100, 200, 300 and 400.
fn picks() -> Vec<(ExpertiseOfferKind, String, u32)> {
    let p = |kind, id: &str, t| (kind, id.to_string(), t);
    vec![
        p(ExpertiseOfferKind::Style, "s", 100),
        p(ExpertiseOfferKind::Upgrade, "s_up_1", 200),
        p(ExpertiseOfferKind::Upgrade, "s_up_2", 300),
        p(ExpertiseOfferKind::Capstone, "s_cap", 400),
    ]
}

#[track_caller]
fn miss_of(miss: Option<String>, want: &str) {
    let m = miss.expect("a miss");
    assert!(m.contains(want), "{m}");
}

#[test]
fn the_crossing_is_read_from_the_pack() {
    let n = bundled_numbers();
    assert_eq!(n.crossing, 10_240, "the crossing, Fx");
    assert_eq!(n.half_width, 2_048, "half the X's width, Fx");
    assert_eq!(n.snip_ticks, 120, "the snip's vulnerable ticks");
    assert_eq!(n.cap_entries, 2, "the capstone's repeats on five presses");
}

/// A spend at tick `t` facing right from the origin, and the crossing it gives.
fn spend(t: u32) -> Spend {
    Spend {
        tick: t,
        at: (0, 0),
        facing: (65_536, 0),
    }
}

fn x_hit(tick: u32, spend: u32, target: u32, foe_at: (i32, i32)) -> XHit {
    XHit {
        tick,
        spend,
        target,
        foe_at,
    }
}

/// A Cutting Edge run that keeps the promise: a spend and an X hit on the crossing in each phase.
fn edge_kept() -> ScissorsReach {
    let c = 10_240;
    ScissorsReach {
        picks: picks(),
        spends: vec![spend(150), spend(250), spend(350), spend(450)],
        x_hits: vec![
            x_hit(160, 150, 1, (c, 0)),
            x_hit(260, 250, 1, (c, 0)),
            x_hit(360, 350, 1, (c, 0)),
            x_hit(460, 450, 1, (c, 0)),
        ],
        culls: vec![Cull {
            tick: 460,
            in_x: true,
            smash: true,
        }],
        ..ScissorsReach::default()
    }
}

#[test]
fn the_cutting_edge_promise_names_each_missed_predicate() {
    let n = bundled_numbers();
    assert_eq!(cutting_edge_miss(&edge_kept(), &n), None);
    let mut r = edge_kept();
    r.spends.retain(|s| s.tick != 250);
    miss_of(
        cutting_edge_miss(&r, &n),
        "no gauge spend of cutting_edge in phase 1",
    );
    let mut r = edge_kept();
    r.x_hits.retain(|h| h.tick != 360);
    miss_of(cutting_edge_miss(&r, &n), "no X hit in phase 2");
    let mut r = edge_kept();
    r.x_hits
        .push(x_hit(161, 150, 1, (i32::try_from(n.crossing).unwrap(), 0)));
    miss_of(cutting_edge_miss(&r, &n), "hit twice");
    let mut r = edge_kept();
    r.x_hits = vec![
        x_hit(160, 150, 1, (0, 0)),
        x_hit(260, 250, 1, (0, 0)),
        x_hit(360, 350, 1, (0, 0)),
        x_hit(460, 450, 1, (0, 0)),
    ];
    miss_of(cutting_edge_miss(&r, &n), "crossing");
    // Just outside the half width is a miss; on it is a hit.
    let edge = i32::try_from(n.crossing).unwrap() + i32::try_from(n.half_width).unwrap();
    let mut r = edge_kept();
    for h in &mut r.x_hits {
        h.foe_at = (edge + 1, 0);
    }
    miss_of(cutting_edge_miss(&r, &n), "crossing");
    for h in &mut r.x_hits {
        h.foe_at = (edge, 0);
    }
    assert_eq!(cutting_edge_miss(&r, &n), None);
    let mut r = edge_kept();
    r.culls[0].in_x = false;
    miss_of(cutting_edge_miss(&r, &n), "no cull in an X window");
    let mut r = edge_kept();
    r.culls.push(Cull {
        tick: 470,
        in_x: false,
        smash: false,
    });
    miss_of(cutting_edge_miss(&r, &n), "normal's swing");
}

/// A Twin Blades run that keeps the promise: a repeat in each segment, a depth 5 step after the
/// capstone with a chain of `CAPSTONE_TICKS` repeat ticks and one before it with fewer.
fn twin_kept() -> ScissorsReach {
    let main = |t, d| (t, Press::Main, d);
    ScissorsReach {
        picks: picks(),
        steps: vec![
            main(90, 1),
            main(150, 5),
            main(190, 1),
            main(250, 1),
            main(450, 5),
            main(500, 1),
        ],
        repeats: vec![155, 255, 355, 455, 456, 457, 458, 459, 460],
        ..ScissorsReach::default()
    }
}

#[test]
fn the_twin_blades_promise_names_each_missed_predicate() {
    assert_eq!(twin_blades_miss(&twin_kept()), None);
    let mut r = twin_kept();
    r.repeats.retain(|&t| t != 255);
    miss_of(twin_blades_miss(&r), "no repeat hit in segment 1");
    let mut r = twin_kept();
    r.repeats.insert(0, 50);
    miss_of(twin_blades_miss(&r), "before the first combo step");
    let mut r = twin_kept();
    r.repeats.truncate(5);
    miss_of(twin_blades_miss(&r), "no depth 5 step after the capstone");
    // The control: a depth 5 step before the capstone with the count only the capstone reaches.
    let mut r = twin_kept();
    r.repeats.extend([151, 152, 153, 154, 156, 157]);
    r.repeats.sort_unstable();
    miss_of(twin_blades_miss(&r), "before the capstone has");
}

#[test]
fn the_capstone_window_ends_at_the_next_chain() {
    let main = |t, d| (t, Press::Main, d);
    let mut r = ScissorsReach {
        steps: vec![main(100, 5), main(110, 1)],
        repeats: vec![105, 108, 115, 118],
        ..ScissorsReach::default()
    };
    // The repeats that follow the depth 1 step belong to the next chain.
    assert_eq!(chain_repeats(&r, 100), 2);
    // With no next chain the window is `CHAIN_WITHIN` ticks.
    r.steps.truncate(1);
    assert_eq!(chain_repeats(&r, 100), 4);
    r.repeats.push(100 + CHAIN_WITHIN);
    assert_eq!(chain_repeats(&r, 100), 4);
    // A window cut at a smash step would count fewer: the smash is no chain boundary.
    r.steps.push((112, Press::Smash, 1));
    assert_eq!(chain_repeats(&r, 100), 4);
}

fn mark() -> Mark {
    Mark {
        tick: 500,
        target: 7,
        ticks: 120,
        elite: true,
        pierce: true,
        snapshot: Some(120),
    }
}

#[test]
fn the_cross_cut_promise_names_each_missed_predicate() {
    let n = bundled_numbers();
    let with = |m: Mark| ScissorsReach {
        picks: picks(),
        marks: vec![m],
        ..ScissorsReach::default()
    };
    assert_eq!(cross_cut_miss(&with(mark()), &n), None);
    let none = ScissorsReach {
        picks: picks(),
        ..ScissorsReach::default()
    };
    miss_of(cross_cut_miss(&none, &n), "no vulnerable mark");
    let regular = Mark {
        elite: false,
        ..mark()
    };
    miss_of(cross_cut_miss(&with(regular), &n), "on an elite");
    let short = Mark {
        ticks: 30,
        ..mark()
    };
    miss_of(cross_cut_miss(&with(short), &n), "snip's ticks");
    let no_hit = Mark {
        pierce: false,
        ..mark()
    };
    miss_of(
        cross_cut_miss(&with(no_hit), &n),
        "Pierce hit on the same target",
    );
    let unseen = Mark {
        snapshot: None,
        ..mark()
    };
    miss_of(cross_cut_miss(&with(unseen), &n), "the snapshot shows");
}
