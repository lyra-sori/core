//! The three Yo-Yo run cases, `yo_yo_big_top`, `yo_yo_counter_snap` and `yo_yo_echo_string`
//! (ADR-SIM-7, ADR-SIM-9): the solo run corpus plays `giant_yo_yo` with each of three styles
//! locked in the setup, and these promises read the picks and each style's visible effect from
//! the replay and its re-simulated events, never from the seed. The promise is `yoyo_miss`: the
//! first predicate a run misses, as a message; `promise` in `corpus_seeds.rs` and the tests below
//! use it.

use crate::common::run::YOYO_TICKS;
use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::{case_content, runs_dir};
use std::fs;
use std::path::Path;
use stella_rain_core::attack::ZoneShape;
use stella_rain_core::engine::Outcome;
use stella_rain_core::event::{DomainEvent, SizeStackSource};
use stella_rain_core::fixed::Point;
use stella_rain_core::input::EquipAction;
use stella_rain_core::run_replay::{self, RunReplay};
use stella_rain_core::snapshot::ExpertiseOfferKind;

/// How far before a window's opening the evade that earned it may have started (ticks): the
/// near miss falls within the evade's perfect window, a few ticks after the press.
const EVADE_LOOKBACK: u32 = 60;
/// A repeat after a depth 5 step falls within this many ticks of it.
const REPEAT_WITHIN: u32 = 40;
/// The repeats of the capstone's fifth step that must land within `REPEAT_WITHIN`.
const CAPSTONE_REPEATS: usize = 4;

/// Ticks a payout may follow its counter's take: measured on the blessed cases, the largest gap
/// between a `CounterBonusTaken` and the `EvadeRefunded` or counter `SizeStacksGained` it paid
/// was 2.
const PAY_WITHIN: u32 = 5;

/// What a Yo-Yo run did, read by re-simulating it. A tick is the engine's tick after the step
/// whose events are read; a pick's tick is the one it was taken at.
#[derive(Default, Clone)]
pub(crate) struct YoYoReach {
    /// Each `TreePick`: the offer's kind, the id at the taken option and the tick it was taken at.
    pub picks: Vec<(ExpertiseOfferKind, String, u32)>,
    /// Each `GaugeSpent`: its tick and the style that owns the gauge.
    pub gauge_spent: Vec<(u32, Option<String>)>,
    /// Each `SpiritRaised`: its tick and the level reached.
    pub spirit_raised: Vec<(u32, u8)>,
    /// The spirit's top level, once the style shows a spirit.
    pub spirit_max: Option<u8>,
    /// Each area that opened: its tick, its whole length and its radius (1/256 pixel).
    pub openings: Vec<(u32, u32, i32)>,
    /// Each `Evaded`.
    pub evaded: Vec<u32>,
    /// Each `CounterWindowOpened`.
    pub windows: Vec<u32>,
    /// Each `CounterBonusTaken`: its tick and the counter's `window_ticks` (the last one seen).
    pub taken: Vec<(u32, u32)>,
    /// The ticks of a step's delayed repeat that a player's hit made.
    pub repeats: Vec<u32>,
    /// Each `ComboStep`: its tick and depth.
    pub steps: Vec<(u32, u8)>,
    /// Each `EvadeRefunded`.
    pub refunds: Vec<u32>,
    /// Each `SizeStacksGained`: its tick, source, `stacks` and the snapshot's `max_stacks` then.
    pub size_gains: Vec<(u32, SizeStackSource, u32, u32)>,
}

/// Re-simulates the case in `case` (a verified run) and reads what it did. Panics when the run
/// does not verify or is not a run: `yoyo_miss` checks that first.
pub(crate) fn yoyo_reach_at(case: &Path) -> YoYoReach {
    let content = case_content(case).unwrap();
    let replay = RunReplay::from_bytes(&fs::read(case.join("run.replay")).unwrap()).unwrap();
    let mut engine = run_steps::start(&replay, &content);
    let mut r = YoYoReach::default();
    let mut prev: Vec<(Point, u32)> = Vec::new();
    let mut window_ticks = 0;
    for step in RunSteps::of(&replay).steps() {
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
        if let Some(sp) = &me.spirit {
            r.spirit_max.get_or_insert(sp.max_level);
        }
        if let Some(c) = me.counter {
            window_ticks = c.window_ticks;
        }
        let max_stacks = me.size.as_ref().map_or(0, |z| z.max_stacks);
        // An area is new when no area of the previous tick stands at its place with one more
        // tick left.
        let mut now = Vec::new();
        for l in &s.lingers {
            now.push((l.at, l.ticks_left));
            let fresh = l.ticks_left + 1 >= l.ticks
                && !prev
                    .iter()
                    .any(|&(at, left)| at == l.at && left == l.ticks_left + 1);
            if fresh && let ZoneShape::Circle { radius } = l.shape {
                r.openings.push((tick, l.ticks, radius.0));
            }
        }
        prev = now;
        for e in engine.events() {
            match e {
                DomainEvent::GaugeSpent { style, .. } => r
                    .gauge_spent
                    .push((tick, style.as_ref().map(|s| s.as_str().to_string()))),
                DomainEvent::SpiritRaised { level, .. } => r.spirit_raised.push((tick, *level)),
                DomainEvent::Evaded => r.evaded.push(tick),
                DomainEvent::CounterWindowOpened { .. } => r.windows.push(tick),
                DomainEvent::CounterBonusTaken { .. } => r.taken.push((tick, window_ticks)),
                DomainEvent::Hit {
                    repeat: true,
                    player: Some(_),
                    ..
                } => {
                    if r.repeats.last() != Some(&tick) {
                        r.repeats.push(tick);
                    }
                }
                DomainEvent::ComboStep { depth, .. } => r.steps.push((tick, *depth)),
                DomainEvent::EvadeRefunded { .. } => r.refunds.push(tick),
                DomainEvent::SizeStacksGained { source, stacks, .. } => {
                    r.size_gains.push((tick, *source, *stacks, max_stacks))
                }
                _ => {}
            }
        }
    }
    r
}

/// The pick ticks of a reach whose picks are the four of the promise.
fn pick_ticks(r: &YoYoReach) -> [u32; 4] {
    [r.picks[0].2, r.picks[1].2, r.picks[2].2, r.picks[3].2]
}

/// The first predicate the case in `case` misses of the promise of the Yo-Yo style `style`
/// (`big_top`, `counter_snap` or `echo_string`), or `None`. Each predicate reads the replay and
/// the re-simulated state, never the seed; the weapon is the first.
pub(crate) fn yoyo_miss(case: &Path, style: &str) -> Option<String> {
    let bytes = fs::read(case.join("run.replay")).unwrap();
    let replay = RunReplay::from_bytes(&bytes).unwrap();
    if replay.setup.weapon.as_str() != "giant_yo_yo" {
        return Some(format!(
            "the weapon is {}, not giant_yo_yo",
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
    if v.outcome != Outcome::Running || v.ticks != YOYO_TICKS {
        return Some(format!(
            "the run ends {:?} at {}, not Running at {YOYO_TICKS}",
            v.outcome, v.ticks
        ));
    }
    let r = yoyo_reach_at(case);
    picks_miss(&r, style).or_else(|| match style {
        "big_top" => big_top_miss(&r),
        "counter_snap" => counter_snap_miss(&r),
        "echo_string" => echo_string_miss(&r),
        other => panic!("no Yo-Yo promise for the style `{other}`"),
    })
}

/// The four picks of a style, in order: `Style`, `Upgrade` `_up_1`, `Upgrade` `_up_2`, `Capstone`
/// `_cap`.
fn picks_miss(r: &YoYoReach, style: &str) -> Option<String> {
    let want = [
        (ExpertiseOfferKind::Style, style.to_string()),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_1")),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_2")),
        (ExpertiseOfferKind::Capstone, format!("{style}_cap")),
    ];
    let got: Vec<_> = r.picks.iter().map(|p| (p.0, p.1.clone())).collect();
    (got != want).then(|| format!("the picks are {got:?}, not {want:?}"))
}

/// Big Top: the full-gauge smash played before and after the area bonus, every area opened before
/// `up_2` of one length and radius (at least one), every area opened after it longer and wider
/// than that (at least one), the spirit raised to its top level after `up_1`.
fn big_top_miss(r: &YoYoReach) -> Option<String> {
    let [t_style, t_up1, t_up2, _] = pick_ticks(r);
    let spent = |lo: u32, hi: u32| {
        r.gauge_spent
            .iter()
            .any(|(t, s)| (lo..hi).contains(t) && s.as_deref() == Some("big_top"))
    };
    if !spent(t_style, t_up2) {
        return Some(format!(
            "no gauge spend before up_2 (tick {t_up2}): {:?}",
            r.gauge_spent
        ));
    }
    if !spent(t_up2, u32::MAX) {
        return Some(format!(
            "no gauge spend after up_2 (tick {t_up2}): {:?}",
            r.gauge_spent
        ));
    }
    let before: Vec<(u32, i32)> = r
        .openings
        .iter()
        .filter(|o| (t_style..t_up2).contains(&o.0))
        .map(|o| (o.1, o.2))
        .collect();
    let after: Vec<(u32, i32)> = r
        .openings
        .iter()
        .filter(|o| o.0 >= t_up2)
        .map(|o| (o.1, o.2))
        .collect();
    let Some(&base) = before.first() else {
        return Some(format!(
            "no area opens before up_2 (tick {t_up2}): {:?}",
            r.openings
        ));
    };
    if let Some(odd) = before.iter().find(|&&p| p != base) {
        return Some(format!(
            "an area opened before up_2 has {odd:?}, not the base's {base:?}"
        ));
    }
    if after.is_empty() {
        return Some(format!("no area opens after up_2 (tick {t_up2})"));
    }
    if !after.iter().any(|&(t, rad)| t > base.0 && rad > base.1) {
        return Some(format!(
            "no area opened after up_2 (tick {t_up2}) is longer and wider than the base's {base:?}: {after:?}"
        ));
    }
    if let Some(odd) = after.iter().find(|&&(t, rad)| t <= base.0 || rad <= base.1) {
        return Some(format!(
            "an area opened after up_2 (tick {t_up2}) has {odd:?}, not past the base's {base:?}"
        ));
    }
    let Some(top) = r.spirit_max else {
        return Some("the style shows no spirit".into());
    };
    if !r.spirit_raised.iter().any(|&(t, l)| t >= t_up1 && l == top) {
        return Some(format!(
            "the spirit never reaches level {top} after up_1 (tick {t_up1}): {:?}",
            r.spirit_raised
        ));
    }
    None
}

/// The four segments between the picks and the run's end.
fn segments(r: &YoYoReach) -> [(u32, u32); 4] {
    let [a, b, c, d] = pick_ticks(r);
    [(a, b), (b, c), (c, d), (d, u32::MAX)]
}

/// Counter Snap: a taken counter in each of the four segments, each with a window at most
/// `window_ticks` before it and an evade before the window.
fn counter_snap_miss(r: &YoYoReach) -> Option<String> {
    for (i, (lo, hi)) in segments(r).into_iter().enumerate() {
        if !r.taken.iter().any(|&(t, _)| (lo..hi).contains(&t)) {
            return Some(format!(
                "no counter taken in segment {i} ({lo}..{hi}): {:?}",
                r.taken
            ));
        }
    }
    for &(t, window_ticks) in &r.taken {
        let Some(&w) = r
            .windows
            .iter()
            .rev()
            .find(|&&w| w <= t && t - w <= window_ticks)
        else {
            return Some(format!(
                "the counter taken at tick {t} has no window in the {window_ticks} ticks before it: {:?}",
                r.windows
            ));
        };
        if !r.evaded.iter().any(|&e| e <= w && w - e <= EVADE_LOOKBACK) {
            return Some(format!(
                "the window of tick {w} has no evade in the {EVADE_LOOKBACK} ticks before it: {:?}",
                r.evaded
            ));
        }
    }
    refund_miss(r).or_else(|| fill_miss(r))
}

/// Whether a counter was taken at most `PAY_WITHIN` ticks before tick `t`.
fn take_before(r: &YoYoReach, t: u32) -> bool {
    r.taken
        .iter()
        .any(|&(take, _)| take <= t && t - take <= PAY_WITHIN)
}

/// The capstone's refund (`refund_evade` is the only source of an `EvadeRefunded` in this style):
/// none before the capstone, one at or after it, each belonging to a take.
fn refund_miss(r: &YoYoReach) -> Option<String> {
    let t_cap = pick_ticks(r)[3];
    if let Some(t) = r.refunds.iter().find(|&&t| t < t_cap) {
        return Some(format!(
            "an evade refund at tick {t} falls before the capstone (tick {t_cap}): refund before the capstone"
        ));
    }
    if !r.refunds.iter().any(|&t| t >= t_cap) {
        return Some(format!(
            "no evade refund after the capstone (tick {t_cap}): {:?}",
            r.refunds
        ));
    }
    r.refunds.iter().find(|&&t| !take_before(r, t)).map(|t| {
        format!(
            "refund with no counter take in the {PAY_WITHIN} ticks before tick {t}: {:?}",
            r.taken
        )
    })
}

/// Up 2's fill: the source, not the stacks' level, proves `fill_size_stacks` fired. No counter
/// gain before up 2, one at or after it, each at the cap and belonging to a take.
fn fill_miss(r: &YoYoReach) -> Option<String> {
    let t_up2 = pick_ticks(r)[2];
    let fills: Vec<_> = r
        .size_gains
        .iter()
        .filter(|g| g.1 == SizeStackSource::Counter)
        .collect();
    if let Some(g) = fills.iter().find(|g| g.0 < t_up2) {
        return Some(format!(
            "a counter size gain at tick {} falls before up_2 (tick {t_up2}): size fill before up_2",
            g.0
        ));
    }
    if fills.is_empty() {
        return Some(format!(
            "no counter size fill after up_2 (tick {t_up2}): {:?}",
            r.size_gains
        ));
    }
    if let Some(g) = fills.iter().find(|g| g.2 < g.3) {
        return Some(format!(
            "the counter fill at tick {} holds {} of {} stacks: fill below the cap",
            g.0, g.2, g.3
        ));
    }
    fills.iter().find(|g| !take_before(r, g.0)).map(|g| {
        format!(
            "fill with no counter take in the {PAY_WITHIN} ticks before tick {}: {:?}",
            g.0, r.taken
        )
    })
}

/// Echo String: a repeat hit in each of the four segments, none before the style's first combo
/// step, and after the capstone a depth 5 step with at least `CAPSTONE_REPEATS` repeat ticks in
/// the `REPEAT_WITHIN` ticks after it.
fn echo_string_miss(r: &YoYoReach) -> Option<String> {
    let [_, _, _, t_cap] = pick_ticks(r);
    for (i, (lo, hi)) in segments(r).into_iter().enumerate() {
        if !r.repeats.iter().any(|t| (lo..hi).contains(t)) {
            return Some(format!(
                "no repeat hit in segment {i} ({lo}..{hi}): {:?}",
                r.repeats.len()
            ));
        }
    }
    let first_step = r.steps.first().map(|s| s.0);
    if let (Some(&rep), step) = (r.repeats.first(), first_step)
        && step.is_none_or(|s| rep < s)
    {
        return Some(format!(
            "a repeat hit at tick {rep} comes before the first combo step ({step:?})"
        ));
    }
    let landed = |from: u32| {
        r.repeats
            .iter()
            .filter(|&&t| t >= from && t <= from + REPEAT_WITHIN)
            .count()
    };
    let deep: Vec<_> = r
        .steps
        .iter()
        .filter(|&&(t, d)| t >= t_cap && d == 5)
        .collect();
    if deep.is_empty() {
        return Some(format!(
            "no depth 5 combo step after the capstone (tick {t_cap})"
        ));
    }
    if !deep.iter().any(|&&(t, _)| landed(t) >= CAPSTONE_REPEATS) {
        return Some(format!(
            "no depth 5 step after the capstone (tick {t_cap}) has {CAPSTONE_REPEATS} repeat ticks within {REPEAT_WITHIN} ticks of it: {deep:?}"
        ));
    }
    None
}

/// The promise as a panic, for the corpus tests and the seed search.
pub(crate) fn assert_yoyo_big_top(case: &Path) {
    if let Some(miss) = yoyo_miss(case, "big_top") {
        panic!("{miss}");
    }
}

pub(crate) fn assert_yoyo_counter_snap(case: &Path) {
    if let Some(miss) = yoyo_miss(case, "counter_snap") {
        panic!("{miss}");
    }
}

pub(crate) fn assert_yoyo_echo_string(case: &Path) {
    if let Some(miss) = yoyo_miss(case, "echo_string") {
        panic!("{miss}");
    }
}

fn case(name: &str) -> std::path::PathBuf {
    let dir = runs_dir().join(name);
    assert!(dir.is_dir(), "the case `{name}` is not in the corpus");
    dir
}

const STYLES: [(&str, &str); 3] = [
    ("yo_yo_big_top", "big_top"),
    ("yo_yo_counter_snap", "counter_snap"),
    ("yo_yo_echo_string", "echo_string"),
];

#[test]
fn the_yo_yo_cases_are_what_their_names_say() {
    for (name, _) in STYLES {
        case(name);
    }
    for (name, style) in STYLES {
        assert_eq!(yoyo_miss(&case(name), style), None, "{name}");
    }
}

#[test]
fn the_yo_yo_promises_separate_the_styles() {
    for (name, _) in STYLES {
        for (_, other) in STYLES.iter().filter(|(n, _)| *n != name) {
            let miss = yoyo_miss(&case(name), other).expect("not this style");
            assert!(
                miss.contains("styles unlocked"),
                "{name} as {other}: {miss}"
            );
        }
    }
}

#[test]
fn the_yo_yo_promises_refuse_a_hammer_run() {
    // `hammer_titan` is a giant_hammer run and `time_limit` a giant_sword run: the weapon is
    // the first predicate.
    for (name, weapon) in [
        ("hammer_titan", "giant_hammer"),
        ("time_limit", "giant_sword"),
    ] {
        for (_, style) in STYLES {
            let miss = yoyo_miss(&case(name), style).expect("no Yo-Yo run");
            assert!(miss.contains("giant_yo_yo"), "{miss}");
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

fn big_top_kept() -> YoYoReach {
    YoYoReach {
        picks: picks(),
        gauge_spent: vec![(150, Some("big_top".into())), (350, Some("big_top".into()))],
        spirit_raised: vec![(250, 1), (260, 3)],
        spirit_max: Some(3),
        openings: vec![(150, 180, 80), (160, 180, 80), (350, 240, 96)],
        ..YoYoReach::default()
    }
}

fn counter_snap_kept() -> YoYoReach {
    YoYoReach {
        picks: picks(),
        evaded: vec![110, 210, 310, 410],
        windows: vec![112, 212, 312, 412],
        taken: vec![(120, 30), (220, 34), (320, 34), (420, 34)],
        refunds: vec![422],
        size_gains: vec![
            (122, SizeStackSource::Hit, 1, 3),
            (322, SizeStackSource::Counter, 3, 3),
            (422, SizeStackSource::Counter, 3, 3),
        ],
        ..YoYoReach::default()
    }
}

fn echo_string_kept() -> YoYoReach {
    YoYoReach {
        picks: picks(),
        repeats: vec![120, 220, 320, 410, 418, 426, 434],
        steps: vec![(100, 1), (402, 5)],
        ..YoYoReach::default()
    }
}

fn miss_of(miss: Option<String>, want: &str) {
    let m = miss.expect("a miss");
    assert!(m.contains(want), "{m}");
}

#[test]
fn the_big_top_promise_names_each_missed_predicate() {
    assert_eq!(big_top_miss(&big_top_kept()), None);
    let mut r = big_top_kept();
    r.gauge_spent.truncate(1);
    miss_of(big_top_miss(&r), "no gauge spend after up_2");
    let mut r = big_top_kept();
    r.gauge_spent.remove(0);
    miss_of(big_top_miss(&r), "no gauge spend before up_2");
    let mut r = big_top_kept();
    r.openings[2] = (350, 180, 80);
    miss_of(big_top_miss(&r), "longer and wider");
    let mut r = big_top_kept();
    r.openings.truncate(2);
    miss_of(big_top_miss(&r), "no area opens after up_2");
    let mut r = big_top_kept();
    r.openings[1] = (160, 200, 80);
    miss_of(big_top_miss(&r), "an area opened before up_2");
    let mut r = big_top_kept();
    r.spirit_raised = vec![(250, 1), (150, 3)];
    miss_of(big_top_miss(&r), "the spirit never reaches level 3");
    let mut r = big_top_kept();
    r.spirit_max = None;
    miss_of(big_top_miss(&r), "shows no spirit");
}

#[test]
fn the_counter_snap_promise_names_each_missed_predicate() {
    assert_eq!(counter_snap_miss(&counter_snap_kept()), None);
    let mut r = counter_snap_kept();
    r.taken.pop();
    miss_of(counter_snap_miss(&r), "no counter taken in segment 3");
    let mut r = counter_snap_kept();
    r.windows.remove(1);
    miss_of(counter_snap_miss(&r), "has no window");
    let mut r = counter_snap_kept();
    r.evaded.remove(2);
    miss_of(counter_snap_miss(&r), "has no evade");
    // The capstone's refund.
    let mut r = counter_snap_kept();
    r.refunds = vec![350, 422];
    miss_of(counter_snap_miss(&r), "refund before the capstone");
    let mut r = counter_snap_kept();
    r.refunds.clear();
    miss_of(counter_snap_miss(&r), "no evade refund after the capstone");
    let mut r = counter_snap_kept();
    r.refunds = vec![430];
    miss_of(counter_snap_miss(&r), "refund with no counter take");
    // Up 2's fill, by its source.
    let mut r = counter_snap_kept();
    r.size_gains
        .insert(0, (250, SizeStackSource::Counter, 3, 3));
    miss_of(counter_snap_miss(&r), "size fill before up_2");
    let mut r = counter_snap_kept();
    r.size_gains.retain(|g| g.1 != SizeStackSource::Counter);
    r.size_gains.push((330, SizeStackSource::Hit, 3, 3));
    miss_of(counter_snap_miss(&r), "no counter size fill after up_2");
    let mut r = counter_snap_kept();
    r.size_gains[1].2 = 2;
    miss_of(counter_snap_miss(&r), "fill below the cap");
    let mut r = counter_snap_kept();
    r.size_gains[1].0 = 340;
    miss_of(counter_snap_miss(&r), "fill with no counter take");
}

#[test]
fn the_echo_string_promise_names_each_missed_predicate() {
    assert_eq!(echo_string_miss(&echo_string_kept()), None);
    let mut r = echo_string_kept();
    r.repeats.retain(|t| !(200..300).contains(t));
    miss_of(echo_string_miss(&r), "no repeat hit in segment 1");
    let mut r = echo_string_kept();
    r.steps = vec![(150, 1), (402, 5)];
    miss_of(echo_string_miss(&r), "before the first combo step");
    let mut r = echo_string_kept();
    r.steps = vec![(100, 1), (402, 4)];
    miss_of(echo_string_miss(&r), "no depth 5 combo step");
    let mut r = echo_string_kept();
    r.repeats.truncate(5);
    miss_of(echo_string_miss(&r), "repeat ticks within");
}

#[test]
fn a_big_top_area_opened_before_up_2_keeps_the_base_length() {
    let r = yoyo_reach_at(&case("yo_yo_big_top"));
    let t_up2 = pick_ticks(&r)[2];
    let before: Vec<u32> = r
        .openings
        .iter()
        .filter(|o| o.0 < t_up2)
        .map(|o| o.1)
        .collect();
    let after: Vec<u32> = r
        .openings
        .iter()
        .filter(|o| o.0 >= t_up2)
        .map(|o| o.1)
        .collect();
    assert!(!before.is_empty() && !after.is_empty(), "{:?}", r.openings);
    assert!(before.iter().all(|t| *t == before[0]), "{before:?}");
    assert!(after.iter().all(|t| *t > before[0]), "{before:?} {after:?}");
}
