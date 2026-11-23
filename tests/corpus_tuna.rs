//! The two Giant Tuna run cases, `tuna_spring_tide` and `tuna_encore` (ADR-SIM-7, ADR-SIM-9): the
//! solo run corpus plays `giant_tuna` with one style locked in the setup, and these promises read
//! the picks and the style's visible effect from the replay and its re-simulated events and
//! snapshots, never from the seed. The promise is `tuna_miss`: the first predicate a run misses, as
//! a message; `promise` in `corpus_seeds.rs` and the tests below use it. The numbers a promise
//! compares with are read from the bundled pack, never typed here.
//!
//! Spring Tide's third wave has no label of its own: it is the second `smash_repeat` entry of the
//! capstone's top spirit level, so it shows as two repeat-hit ticks `gap` apart inside one release.
//! Encore's deeper start is a first combo step deeper than 1 after a reset, and its speed shows
//! only as the window that carries it (`EncoreView`).

use crate::common;
use crate::common::run::TUNA_TICKS;
use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::{case_content, runs_dir};
use serde_json::Value;
use std::fs;
use std::path::Path;
use stella_rain_core::engine::Outcome;
use stella_rain_core::event::DomainEvent;
use stella_rain_core::input::EquipAction;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::{self, RunReplay};
use stella_rain_core::snapshot::ExpertiseOfferKind;

const WEAPON: &str = "giant_tuna";
/// The ticks after the swing that sets a sweep within which the encore's window shows ready:
/// measured on nine runs, the longest lag was 6.
const WINDOW_WITHIN: u32 = 12;

/// One charged release: its tick, level and the spirit's level at that tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Release {
    pub tick: u32,
    pub level: u8,
    pub spirit: u8,
}

/// What a Tuna run did, read by re-simulating it. A tick is the engine's tick after the step whose
/// events are read; a pick's tick is the one it was taken at.
#[derive(Default, Clone)]
pub(crate) struct TunaReach {
    /// Each `TreePick`: the offer's kind, the id at the taken option and the tick it was taken at.
    pub picks: Vec<(ExpertiseOfferKind, String, u32)>,
    /// Each `GaugeSpent`: its tick and the style that owns the gauge.
    pub gauge_spent: Vec<(u32, Option<String>)>,
    /// Each `SpiritRaised`: its tick and the level it rose to.
    pub raised: Vec<(u32, u8)>,
    /// The spirit's top level, once the style shows a spirit.
    pub spirit_max: Option<u8>,
    /// Each `ChargeReleased`.
    pub releases: Vec<Release>,
    /// The ticks of a player's delayed repeat hit.
    pub repeats: Vec<u32>,
    /// Each `SweepSet`: its tick, crowd count and the depth of the last `ComboStep` before it.
    pub sweeps: Vec<(u32, u32, u8)>,
    /// Each tick whose snapshot has the encore ready: its tick and the window's whole length.
    pub windows: Vec<(u32, u32)>,
    /// Each combo's first step (the first `ComboStep` of the run or after a `ComboReset`): its
    /// tick, depth and whether the encore was ready on the tick before.
    pub starts: Vec<(u32, u8, bool)>,
}

/// Re-simulates `replay` (a verified run) with its `content` and reads what it did.
pub(crate) fn tuna_reach_of(replay: &RunReplay, content: &RunContent) -> TunaReach {
    let mut engine = run_steps::start(replay, content);
    let mut r = TunaReach::default();
    let (mut fresh, mut depth, mut was_ready) = (true, 0u8, false);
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
        let spirit = me.spirit.as_ref().map_or(0, |sp| sp.level);
        if let Some(sp) = &me.spirit {
            r.spirit_max.get_or_insert(sp.max_level);
        }
        for e in engine.events() {
            match e {
                DomainEvent::GaugeSpent { style, .. } => r
                    .gauge_spent
                    .push((tick, style.as_ref().map(|s| s.as_str().to_string()))),
                DomainEvent::SpiritRaised { level, .. } => r.raised.push((tick, *level)),
                DomainEvent::ChargeReleased { level, .. } => r.releases.push(Release {
                    tick,
                    level: *level,
                    spirit,
                }),
                DomainEvent::Hit {
                    repeat: true,
                    player: Some(_),
                    ..
                } if r.repeats.last() != Some(&tick) => r.repeats.push(tick),
                DomainEvent::SweepSet { count, .. } => r.sweeps.push((tick, *count, depth)),
                DomainEvent::ComboReset => {
                    fresh = true;
                    depth = 0;
                }
                DomainEvent::ComboStep { depth: d, .. } => {
                    if fresh {
                        r.starts.push((tick, *d, was_ready));
                        fresh = false;
                    }
                    depth = *d;
                }
                _ => {}
            }
        }
        was_ready = me.encore.is_some_and(|v| v.ready);
        if let Some(v) = me.encore
            && v.ready
        {
            r.windows.push((tick, v.ticks));
        }
    }
    r
}

/// The numbers of the Tuna's two styles in the bundled pack.
#[derive(Clone, Debug)]
pub(crate) struct Numbers {
    /// The capstone's second `smash_repeat` entry: its `min_charge_level`.
    pub charge_level: u8,
    /// The ticks between the capstone's first and second repeat entries.
    pub gap: u32,
    /// The encore's step length.
    pub step_len: u8,
    /// The encore's `skip_presses` and `ticks` for the style, `up_1`, `up_2` and the capstone.
    pub encore: [(u8, u32); 4],
    /// The crowd that sets the sweep.
    pub sweep_min: u32,
}

fn num(v: &Value) -> u32 {
    u32::try_from(v.as_u64().expect("a number")).expect("a u32")
}

fn small(v: &Value) -> u8 {
    u8::try_from(num(v)).expect("a u8")
}

/// Reads `Numbers` from the bundled expertise and rules files.
pub(crate) fn bundled_numbers() -> Numbers {
    let file: Value = serde_json::from_slice(common::bundled_file("expertise")).unwrap();
    let weapon = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Tuna is in the bundled expertise");
    let style = |id: &str| -> &Value {
        weapon["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap_or_else(|| panic!("{id} is in the bundled pack"))
    };
    let kind = |v: &Value, ty: &str| -> Value {
        v["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["type"] == ty)
            .unwrap_or_else(|| panic!("no `{ty}` kind"))
            .clone()
    };
    let cap = kind(&style("spring_tide")["capstone"][0], "spirit");
    let repeats = cap["levels"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|l| l.as_array().unwrap())
        .find(|e| e["type"] == "smash_repeat")
        .expect("the capstone repeats a smash")["repeats"]
        .as_array()
        .unwrap()
        .clone();
    let (first, second) = (&repeats[0], &repeats[1]);
    let enc = style("encore");
    let phases = [
        kind(enc, "encore"),
        kind(&enc["upgrade_1"][0], "encore"),
        kind(&enc["upgrade_2"][0], "encore"),
        kind(&enc["capstone"][0], "encore"),
    ];
    let rules: Value = serde_json::from_slice(common::bundled_file("rules")).unwrap();
    Numbers {
        charge_level: small(&second["min_charge_level"]),
        gap: num(&second["after_ticks"]) - num(&first["after_ticks"]),
        step_len: u8::try_from(phases[0]["step"].as_array().unwrap().len()).unwrap(),
        encore: [0, 1, 2, 3].map(|i| (small(&phases[i]["skip_presses"]), num(&phases[i]["ticks"]))),
        sweep_min: num(&rules["sweep_min_enemies"]),
    }
}

/// The first predicate the case in `case` misses of the promise of the Tuna style `style`
/// (`spring_tide` or `encore`), or `None`. Each predicate reads the replay and the re-simulated
/// state, never the seed; the weapon is the first.
pub(crate) fn tuna_miss(case: &Path, style: &str) -> Option<String> {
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
    if v.outcome != Outcome::Running || v.ticks != TUNA_TICKS {
        return Some(format!(
            "the run ends {:?} at {}, not Running at {TUNA_TICKS}",
            v.outcome, v.ticks
        ));
    }
    let r = tuna_reach_of(&replay, &content);
    picks_miss(&r, style).or_else(|| match style {
        "spring_tide" => spring_tide_miss(&r, &bundled_numbers()),
        "encore" => encore_miss(&r, &bundled_numbers()),
        other => panic!("no Tuna promise for the style `{other}`"),
    })
}

/// The four picks of a style, in order: `Style`, `Upgrade` `_up_1`, `Upgrade` `_up_2`, `Capstone`
/// `_cap`.
fn picks_miss(r: &TunaReach, style: &str) -> Option<String> {
    let want = [
        (ExpertiseOfferKind::Style, style.to_string()),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_1")),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_2")),
        (ExpertiseOfferKind::Capstone, format!("{style}_cap")),
    ];
    let got: Vec<_> = r.picks.iter().map(|p| (p.0, p.1.clone())).collect();
    (got != want).then(|| format!("the picks are {got:?}, not {want:?}"))
}

/// The pick ticks of a reach whose picks are the four of the promise.
fn pick_ticks(r: &TunaReach) -> [u32; 4] {
    [r.picks[0].2, r.picks[1].2, r.picks[2].2, r.picks[3].2]
}

/// Whether the repeat ticks of the release `i` (those from it up to the next release) hold two
/// ticks exactly `gap` apart, and whether they hold any.
fn repeats_of(r: &TunaReach, i: usize, gap: u32) -> (bool, bool) {
    let from = r.releases[i].tick;
    let to = r.releases.get(i + 1).map_or(u32::MAX, |n| n.tick);
    let ticks: Vec<u32> = r
        .repeats
        .iter()
        .copied()
        .filter(|&t| t >= from && t < to)
        .collect();
    let pair = ticks.iter().any(|a| ticks.contains(&(a + gap)));
    (!ticks.is_empty(), pair)
}

/// Spring Tide: the gauge pays and the spirit tops out; a charged release at the top level before
/// and after the capstone; before it a repeat tick but never the pair; after it the pair.
fn spring_tide_miss(r: &TunaReach, n: &Numbers) -> Option<String> {
    let [t_style, _, _, t_cap] = pick_ticks(r);
    let Some(top) = r.spirit_max else {
        return Some("the style never shows a spirit".into());
    };
    if !r
        .gauge_spent
        .iter()
        .any(|(t, s)| *t >= t_style && s.as_deref() == Some("spring_tide"))
    {
        return Some("no gauge spend of spring_tide after the style pick".into());
    }
    if !r.raised.iter().any(|&(t, l)| t >= t_style && l == top) {
        return Some(format!(
            "the spirit never rises to its top level {top} after the style pick"
        ));
    }
    if !r.releases.iter().any(|x| x.level >= n.charge_level) {
        return Some(format!("no release at level {} or above", n.charge_level));
    }
    let tops: Vec<usize> = (0..r.releases.len())
        .filter(|&i| r.releases[i].spirit == top && r.releases[i].level >= n.charge_level)
        .collect();
    let before: Vec<usize> = tops
        .iter()
        .copied()
        .filter(|&i| r.releases[i].tick < t_cap)
        .collect();
    let after: Vec<usize> = tops
        .iter()
        .copied()
        .filter(|&i| r.releases[i].tick >= t_cap)
        .collect();
    if before.is_empty() {
        return Some(format!(
            "no release at level {} or above at the top spirit level before the capstone",
            n.charge_level
        ));
    }
    if after.is_empty() {
        return Some(format!(
            "no release at level {} or above at the top spirit level after the capstone",
            n.charge_level
        ));
    }
    let seen: Vec<(bool, bool)> = before.iter().map(|&i| repeats_of(r, i, n.gap)).collect();
    if seen.iter().any(|&(_, pair)| pair) {
        return Some(format!(
            "a release before the capstone has two repeat ticks {} apart",
            n.gap
        ));
    }
    if !seen.iter().any(|&(any, _)| any) {
        return Some(
            "no release at the top spirit level before the capstone has a repeat tick".into(),
        );
    }
    if !after.iter().any(|&i| repeats_of(r, i, n.gap).1) {
        return Some(format!(
            "no release after the capstone has two repeat ticks {} apart",
            n.gap
        ));
    }
    None
}

/// The four phases the picks cut a run into: from the style pick, `up_1`, `up_2` and the capstone.
fn phases(r: &TunaReach) -> [(u32, u32); 4] {
    let [a, b, c, d] = pick_ticks(r);
    [(a, b), (b, c), (c, d), (d, u32::MAX)]
}

/// Encore: in each phase a crowd sweep set during the encore's finishing step, the window it
/// opens with the phase's length, and a combo that starts `skip_presses` deep; and never a deep
/// start without a ready window.
fn encore_miss(r: &TunaReach, n: &Numbers) -> Option<String> {
    for (i, &(from, to)) in phases(r).iter().enumerate() {
        let (skip, ticks) = n.encore[i];
        let swept: Vec<u32> = r
            .sweeps
            .iter()
            .filter(|&&(t, c, d)| t >= from && t < to && c >= n.sweep_min && d == n.step_len)
            .map(|s| s.0)
            .collect();
        if swept.is_empty() {
            return Some(format!(
                "no sweep of {} or more during a depth {} step in phase {i} ({from}..{to})",
                n.sweep_min, n.step_len
            ));
        }
        let opened = swept.iter().any(|&s| {
            r.windows
                .iter()
                .any(|&(t, w)| t >= s && t <= s + WINDOW_WITHIN && w == ticks)
        });
        if !opened {
            return Some(format!(
                "no ready window of {ticks} ticks within {WINDOW_WITHIN} ticks of a sweep in phase {i}"
            ));
        }
        let want = skip + 1;
        if !r
            .starts
            .iter()
            .any(|&(t, d, _)| t >= from && t < to && d == want)
        {
            return Some(format!("no combo starts at depth {want} in phase {i}"));
        }
    }
    r.starts
        .iter()
        .find(|&&(_, d, ready)| d > 1 && !ready)
        .map(|&(t, d, _)| format!("a combo starts at depth {d} at tick {t} with no ready window"))
}

/// The promise as a panic, for the corpus tests and the seed search.
pub(crate) fn assert_tuna_spring_tide(case: &Path) {
    if let Some(miss) = tuna_miss(case, "spring_tide") {
        panic!("{miss}");
    }
}

pub(crate) fn assert_tuna_encore(case: &Path) {
    if let Some(miss) = tuna_miss(case, "encore") {
        panic!("{miss}");
    }
}

fn case(name: &str) -> std::path::PathBuf {
    let dir = runs_dir().join(name);
    assert!(dir.is_dir(), "the case `{name}` is not in the corpus");
    dir
}

const STYLES: [(&str, &str); 2] = [
    ("tuna_spring_tide", "spring_tide"),
    ("tuna_encore", "encore"),
];

#[test]
fn the_tuna_cases_are_what_their_names_say() {
    for (name, _) in STYLES {
        case(name);
    }
    for (name, style) in STYLES {
        assert_eq!(tuna_miss(&case(name), style), None, "{name}");
    }
}

#[test]
fn the_tuna_promises_separate_the_styles() {
    for (name, _) in STYLES {
        for (_, other) in STYLES.iter().filter(|(n, _)| *n != name) {
            let miss = tuna_miss(&case(name), other).expect("not this style");
            assert!(
                miss.contains("styles unlocked"),
                "{name} as {other}: {miss}"
            );
        }
    }
}

#[test]
fn the_tuna_promises_refuse_another_weapon_run() {
    for (name, weapon) in [
        ("umbrella_rain_dance", "giant_umbrella"),
        ("hammer_titan", "giant_hammer"),
        ("yo_yo_big_top", "giant_yo_yo"),
    ] {
        for (_, style) in STYLES {
            let miss = tuna_miss(&case(name), style).expect("no Tuna run");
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

fn release(tick: u32, level: u8, spirit: u8) -> Release {
    Release {
        tick,
        level,
        spirit,
    }
}

/// A Spring Tide run that keeps the promise: a spend and a raise to the top (3), a top-level
/// release at level `L` before the capstone with one repeat tick, one after it with the pair.
fn spring_tide_kept() -> TunaReach {
    let n = bundled_numbers();
    let l = n.charge_level;
    TunaReach {
        picks: picks(),
        gauge_spent: vec![(150, Some("spring_tide".into()))],
        raised: vec![(160, 1), (170, 2), (180, 3)],
        spirit_max: Some(3),
        releases: vec![release(250, l, 3), release(500, l, 3)],
        repeats: vec![270, 520, 520 + n.gap],
        ..TunaReach::default()
    }
}

#[test]
fn the_spring_tide_promise_names_each_missed_predicate() {
    let n = bundled_numbers();
    let l = n.charge_level;
    assert_eq!(spring_tide_miss(&spring_tide_kept(), &n), None);
    let mut r = spring_tide_kept();
    r.spirit_max = None;
    miss_of(spring_tide_miss(&r, &n), "never shows a spirit");
    let mut r = spring_tide_kept();
    r.gauge_spent.clear();
    miss_of(spring_tide_miss(&r, &n), "no gauge spend");
    let mut r = spring_tide_kept();
    r.raised.truncate(2);
    miss_of(spring_tide_miss(&r, &n), "never rises to its top level");
    let mut r = spring_tide_kept();
    r.releases = vec![release(250, l - 1, 3), release(500, l - 1, 3)];
    miss_of(spring_tide_miss(&r, &n), "no release at level");
    let mut r = spring_tide_kept();
    r.releases = vec![release(250, l, 2), release(500, l, 3)];
    miss_of(spring_tide_miss(&r, &n), "before the capstone");
    let mut r = spring_tide_kept();
    r.releases = vec![release(250, l, 3), release(500, l, 2)];
    miss_of(spring_tide_miss(&r, &n), "after the capstone");
    let mut r = spring_tide_kept();
    r.repeats = vec![270, 270 + n.gap, 520, 520 + n.gap];
    miss_of(
        spring_tide_miss(&r, &n),
        "before the capstone has two repeat",
    );
    let mut r = spring_tide_kept();
    r.repeats = vec![520, 520 + n.gap];
    miss_of(spring_tide_miss(&r, &n), "has a repeat tick");
    let mut r = spring_tide_kept();
    r.repeats = vec![270, 520];
    miss_of(
        spring_tide_miss(&r, &n),
        "after the capstone has two repeat",
    );
}

#[test]
fn the_third_wave_is_a_pair_of_repeat_ticks_of_one_release() {
    let n = bundled_numbers();
    let l = n.charge_level;
    // Two repeat ticks `gap` apart that straddle two releases are not a pair.
    let mut r = spring_tide_kept();
    let next = 520 + n.gap / 2;
    r.releases = vec![release(250, l, 3), release(500, l, 3), release(next, l, 3)];
    r.repeats = vec![270, 521, 521 + n.gap];
    assert!(521 + n.gap > next && 521 < next);
    miss_of(
        spring_tide_miss(&r, &n),
        "after the capstone has two repeat",
    );
}

/// An Encore run that keeps the promise: per phase a sweep during a finishing step, its ready
/// window, and a deep start; every deep start with a ready window.
fn encore_kept() -> TunaReach {
    let n = bundled_numbers();
    let mut r = TunaReach {
        picks: picks(),
        ..TunaReach::default()
    };
    for (i, base) in [150u32, 250, 350, 450].into_iter().enumerate() {
        let (skip, ticks) = n.encore[i];
        r.sweeps.push((base, n.sweep_min, n.step_len));
        r.windows.push((base + 5, ticks));
        r.starts.push((base + 20, skip + 1, true));
    }
    r
}

#[test]
fn the_encore_promise_names_each_missed_predicate() {
    let n = bundled_numbers();
    assert_eq!(encore_miss(&encore_kept(), &n), None);
    let mut r = encore_kept();
    r.sweeps.remove(2);
    miss_of(encore_miss(&r, &n), "no sweep of");
    let mut r = encore_kept();
    r.sweeps[1].2 = n.step_len - 1;
    miss_of(encore_miss(&r, &n), "during a depth");
    let mut r = encore_kept();
    r.sweeps[3].1 = n.sweep_min - 1;
    miss_of(encore_miss(&r, &n), "no sweep of");
    let mut r = encore_kept();
    r.windows[0].1 += 1;
    miss_of(encore_miss(&r, &n), "no ready window");
    let mut r = encore_kept();
    r.starts[2].1 += 1;
    miss_of(encore_miss(&r, &n), "no combo starts at depth");
    let mut r = encore_kept();
    r.starts.push((460, 3, false));
    miss_of(encore_miss(&r, &n), "with no ready window");
}
