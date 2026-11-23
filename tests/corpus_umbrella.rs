//! The three Umbrella run cases, `umbrella_rune_bloom`, `umbrella_parry_plunge` and
//! `umbrella_rain_dance` (ADR-SIM-7, ADR-SIM-9): the solo run corpus plays `giant_umbrella` with
//! each of three styles locked in the setup, and these promises read the picks and each style's
//! visible effect from the replay and its re-simulated events, never from the seed. The promise
//! is `umbrella_miss`: the first predicate a run misses, as a message; `promise` in
//! `corpus_seeds.rs` and the tests below use it. The numbers a promise compares with (the gauge's
//! fills, the spin's length and radius) are read from the bundled pack, never typed here.

use crate::common;
use crate::common::run::UMBRELLA_TICKS;
use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::{case_content, runs_dir};
use serde_json::Value;
use std::fs;
use std::path::Path;
use stella_rain_core::attack::ZoneShape;
use stella_rain_core::engine::Outcome;
use stella_rain_core::event::DomainEvent;
use stella_rain_core::input::EquipAction;
use stella_rain_core::run_replay::{self, RunReplay};
use stella_rain_core::rune::Rune;
use stella_rain_core::snapshot::ExpertiseOfferKind;

const WEAPON: &str = "giant_umbrella";
/// How far before a window's opening the evade that earned it may have started (ticks): the
/// near miss falls within the evade's perfect window, a few ticks after the press.
const EVADE_LOOKBACK: u32 = 60;
/// A repeat after a depth 5 step falls within this many ticks of it.
const REPEAT_WITHIN: u32 = 40;
/// The repeats of the capstone's fifth step that must land within `REPEAT_WITHIN`.
const CAPSTONE_REPEATS: usize = 4;
/// The spin's own hit lands this close (ticks) to the tick its area opens.
const OPENING_HIT_WITHIN: u32 = 2;
/// A rune's attack lands this many ticks after the fill or the opening that set it off (its
/// one-tick lag).
const RUNE_LAG: u32 = 1;
/// Ticks a payout may follow its counter's take: measured on the blessed Yo-Yo and Parry Plunge
/// cases, the largest gap between a `CounterBonusTaken` and the `EvadeRefunded` it paid was 2.
const PAY_WITHIN: u32 = 5;
/// The depth of the step the capstone's `rune_surge` entry `["main", "main"]` names.
const CAPSTONE_DEPTH: u8 = 2;

/// One lingering area that opened: its tick, whole length, radius (1/256 pixel), whether it
/// follows its owner and the spirit's level when it opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Opening {
    pub tick: u32,
    pub ticks: u32,
    pub radius: i32,
    pub follows_owner: bool,
    pub spirit: u8,
}

/// What an Umbrella run did, read by re-simulating it. A tick is the engine's tick after the step
/// whose events are read; a pick's tick is the one it was taken at.
#[derive(Default, Clone)]
pub(crate) struct UmbrellaReach {
    /// Each `TreePick`: the offer's kind, the id at the taken option and the tick it was taken at.
    pub picks: Vec<(ExpertiseOfferKind, String, u32)>,
    /// Each `GaugeSpent`: its tick and the style that owns the gauge.
    pub gauge_spent: Vec<(u32, Option<String>)>,
    /// Each lingering area that opened.
    pub openings: Vec<Opening>,
    /// The ticks of a player's landed hit that is no repeat and no rune's.
    pub hits: Vec<u32>,
    /// The ticks of a player's `explosion` hit that is no repeat.
    pub rune_hits: Vec<u32>,
    /// The ticks at which the `explosion` rune stood ready (`cooldown_left == 0`).
    pub ready: Vec<u32>,
    /// Each `GaugeFilled` of the style: its tick and amount.
    pub fills: Vec<(u32, u32)>,
    /// Each `PerfectEvade`.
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
    /// Each `RuneFireSpent`: its tick, the runes it fired, the depth of the last `ComboStep`
    /// before it and the spirit level at its tick.
    pub fire_spends: Vec<(u32, u32, u8, u8)>,
    /// The spirit's top level, once the style shows a spirit.
    pub spirit_max: Option<u8>,
}

/// Re-simulates the case in `case` (a verified run) and reads what it did. Panics when the run
/// does not verify or is not a run: `umbrella_miss` checks that first.
pub(crate) fn umbrella_reach_at(case: &Path) -> UmbrellaReach {
    let content = case_content(case).unwrap();
    let replay = RunReplay::from_bytes(&fs::read(case.join("run.replay")).unwrap()).unwrap();
    let mut engine = run_steps::start(&replay, &content);
    let mut r = UmbrellaReach::default();
    let mut prev: Vec<u32> = Vec::new();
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
        let spirit = me.spirit.as_ref().map_or(0, |sp| sp.level);
        if let Some(sp) = &me.spirit {
            r.spirit_max.get_or_insert(sp.max_level);
        }
        let mut depth = r.steps.last().map_or(0, |&(_, d)| d);
        if let Some(c) = me.counter {
            window_ticks = c.window_ticks;
        }
        if me
            .runes
            .iter()
            .any(|v| v.rune == Rune::Explosion && v.cooldown_left == 0)
        {
            r.ready.push(tick);
        }
        // An area is new when no area of the previous tick has one more tick left: a player's
        // area follows it, so its place says nothing.
        let mut now = Vec::new();
        for l in &s.lingers {
            now.push(l.ticks_left);
            let fresh = l.ticks_left + 1 >= l.ticks && !prev.contains(&(l.ticks_left + 1));
            if fresh && let ZoneShape::Circle { radius } = l.shape {
                r.openings.push(Opening {
                    tick,
                    ticks: l.ticks,
                    radius: radius.0,
                    follows_owner: l.follows_owner,
                    spirit,
                });
            }
        }
        prev = now;
        for e in engine.events() {
            match e {
                DomainEvent::GaugeSpent { style, .. } => r
                    .gauge_spent
                    .push((tick, style.as_ref().map(|s| s.as_str().to_string()))),
                DomainEvent::GaugeFilled { amount, style, .. }
                    if style.as_ref().map(|s| s.as_str()) == Some("rune_bloom") =>
                {
                    r.fills.push((tick, *amount));
                }
                DomainEvent::PerfectEvade { .. } => r.evaded.push(tick),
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
                DomainEvent::Hit {
                    repeat: false,
                    player: Some(_),
                    rune,
                    ..
                } => {
                    let list = match rune {
                        None => &mut r.hits,
                        Some(Rune::Explosion) => &mut r.rune_hits,
                        Some(_) => continue,
                    };
                    if list.last() != Some(&tick) {
                        list.push(tick);
                    }
                }
                DomainEvent::ComboStep { depth: d, .. } => {
                    r.steps.push((tick, *d));
                    depth = *d;
                }
                DomainEvent::EvadeRefunded { .. } => r.refunds.push(tick),
                DomainEvent::RuneFireSpent { fired, .. } => {
                    r.fire_spends.push((tick, *fired, depth, spirit));
                }
                _ => {}
            }
        }
    }
    r
}

/// The pick ticks of a reach whose picks are the four of the promise.
fn pick_ticks(r: &UmbrellaReach) -> [u32; 4] {
    [r.picks[0].2, r.picks[1].2, r.picks[2].2, r.picks[3].2]
}

/// The numbers of Rune Bloom's gauge and spin in the bundled pack.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Numbers {
    pub per_step: u32,
    pub per_rune: u32,
    /// The spin's wind-up, the ticks from the press to the area's opening.
    pub wind_up: u32,
    pub ticks: u32,
    pub radius: i32,
    pub rate_ticks: u32,
}

/// A pack number that is a `u32`.
fn num(v: &Value) -> u32 {
    u32::try_from(v.as_u64().expect("a number")).expect("a u32")
}

/// Reads `Numbers` from the bundled expertise file.
pub(crate) fn bundled_numbers() -> Numbers {
    let file: Value = serde_json::from_slice(common::bundled_file("expertise")).unwrap();
    let weapon = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Umbrella is in the bundled expertise");
    let style = weapon["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "rune_bloom")
        .expect("Rune Bloom is in the bundled pack");
    let gauge = style["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["type"] == "gauge")
        .expect("Rune Bloom has a gauge");
    let phases = gauge["spend"]["attack"]["inline"].as_array().unwrap();
    let wind_up = phases
        .iter()
        .filter(|p| p["kind"] == "wind_up")
        .map(|p| num(&p["ticks"]))
        .sum();
    let linger = phases
        .iter()
        .find_map(|p| p.get("linger"))
        .expect("the spin opens an area");
    Numbers {
        per_step: num(&gauge["per_step"]),
        per_rune: num(&gauge["per_rune"]),
        wind_up,
        ticks: num(&linger["ticks"]),
        radius: i32::try_from(linger["shape"]["radius"].as_i64().unwrap()).unwrap(),
        rate_ticks: num(&linger["rate_ticks"]),
    }
}

/// The first predicate the case in `case` misses of the promise of the Umbrella style `style`
/// (`rune_bloom`, `parry_plunge` or `rain_dance`), or `None`. Each predicate reads the replay
/// and the re-simulated state, never the seed; the weapon is the first.
pub(crate) fn umbrella_miss(case: &Path, style: &str) -> Option<String> {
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
    let rune = replay.setup.starting_rune.as_ref().map(|r| r.as_str());
    if let Some(miss) = starting_rune_miss(style, rune) {
        return Some(miss);
    }
    let content = match case_content(case) {
        Ok(c) => c,
        Err(e) => return Some(format!("the case has no content: {e}")),
    };
    let v = match run_replay::verify_run_with(&bytes, &content) {
        Ok(v) => v,
        Err(e) => return Some(format!("the run does not verify: {e:?}")),
    };
    if v.outcome != Outcome::Running || v.ticks != UMBRELLA_TICKS {
        return Some(format!(
            "the run ends {:?} at {}, not Running at {UMBRELLA_TICKS}",
            v.outcome, v.ticks
        ));
    }
    let r = umbrella_reach_at(case);
    picks_miss(&r, style).or_else(|| match style {
        "rune_bloom" => rune_bloom_miss(&r, &bundled_numbers()),
        "parry_plunge" => parry_plunge_miss(&r),
        "rain_dance" => rain_dance_miss(&r),
        other => panic!("no Umbrella promise for the style `{other}`"),
    })
}

/// Rune Bloom starts with the `explosion` rune; the other styles start with none.
fn starting_rune_miss(style: &str, rune: Option<&str>) -> Option<String> {
    let want = (style == "rune_bloom").then_some("explosion");
    (rune != want).then(|| format!("the starting rune is {rune:?}, not {want:?}"))
}

/// The four picks of a style, in order: `Style`, `Upgrade` `_up_1`, `Upgrade` `_up_2`, `Capstone`
/// `_cap`.
fn picks_miss(r: &UmbrellaReach, style: &str) -> Option<String> {
    let want = [
        (ExpertiseOfferKind::Style, style.to_string()),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_1")),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_2")),
        (ExpertiseOfferKind::Capstone, format!("{style}_cap")),
    ];
    let got: Vec<_> = r.picks.iter().map(|p| (p.0, p.1.clone())).collect();
    (got != want).then(|| format!("the picks are {got:?}, not {want:?}"))
}

/// Rune Bloom, from `from` on: the spin opens its area, every area is the pack's spin area, and
/// the spin's opening fire fires; the gauge takes a rune's fill.
fn spin_miss(r: &UmbrellaReach, n: &Numbers, from: u32) -> Option<String> {
    let spent: Vec<u32> = r
        .gauge_spent
        .iter()
        .filter(|(t, s)| *t >= from && s.as_deref() == Some("rune_bloom"))
        .map(|(t, _)| *t)
        .collect();
    if spent.is_empty() {
        return Some(format!(
            "no gauge spend at or after tick {from}: {:?}",
            r.gauge_spent
        ));
    }
    let theirs: Vec<&Opening> = r.openings.iter().filter(|o| o.tick >= from).collect();
    for &t in &spent {
        if !theirs
            .iter()
            .any(|o| o.tick >= t && o.tick <= t + n.wind_up + RUNE_LAG + 1)
        {
            return Some(format!(
                "the spin of tick {t} opens no area within its wind-up of {}: {:?}",
                n.wind_up,
                theirs.iter().map(|o| o.tick).collect::<Vec<_>>()
            ));
        }
    }
    if let Some(odd) = theirs
        .iter()
        .find(|o| (o.ticks, o.radius, o.follows_owner) != (n.ticks, n.radius, true))
    {
        return Some(format!(
            "an area opened at tick {} is {:?}, not the spin's (ticks {}, radius {}, following)",
            odd.tick,
            (odd.ticks, odd.radius, odd.follows_owner),
            n.ticks,
            n.radius
        ));
    }
    None
}

/// Rune Bloom's opening fire: an opening at spirit level 1 or 2 whose own hit landed, then a rune
/// hit within the first pulse's window while the rune stood on its cooldown on every tick up to
/// it (a ready rune would fire anyway; this one cannot).
fn opening_fire_miss(r: &UmbrellaReach, n: &Numbers) -> Option<String> {
    let candidates: Vec<&Opening> = r
        .openings
        .iter()
        .filter(|o| (1..3).contains(&o.spirit))
        .filter(|o| {
            r.hits
                .iter()
                .any(|&h| h.abs_diff(o.tick) <= OPENING_HIT_WITHIN)
        })
        .collect();
    if candidates.is_empty() {
        return Some(format!(
            "no area opened at spirit level 1 or 2 with its own hit landed: {:?}",
            r.openings
        ));
    }
    let fired = candidates.iter().any(|o| {
        r.rune_hits
            .iter()
            .filter(|&&h| h >= o.tick && h <= o.tick + n.rate_ticks + RUNE_LAG)
            .any(|&h| !r.ready.iter().any(|&t| t >= o.tick && t <= h))
    });
    (!fired).then(|| {
        format!(
            "no rune fired from a not-ready rune after an opening at {:?}: hits {:?}",
            candidates.iter().map(|o| o.tick).collect::<Vec<_>>(),
            r.rune_hits
        )
    })
}

/// Rune Bloom's `per_rune` fill, from `from` on: a gauge fill of `per_rune` or `per_step +
/// per_rune` followed within the rune's lag by a rune hit that is no repeat.
fn fill_miss(r: &UmbrellaReach, n: &Numbers, from: u32) -> Option<String> {
    let paid = |amount: u32| amount == n.per_rune || amount == n.per_step + n.per_rune;
    let ok = r.fills.iter().any(|&(t, amount)| {
        t >= from
            && paid(amount)
            && r.rune_hits
                .iter()
                .any(|&h| h >= t.saturating_sub(RUNE_LAG) && h <= t + RUNE_LAG)
    });
    (!ok).then(|| {
        format!(
            "no gauge fill of {} or {} with a rune hit beside it at or after tick {from}: {:?}",
            n.per_rune,
            n.per_step + n.per_rune,
            r.fills
        )
    })
}

/// Rune Bloom: the spin, its opening fire and the `per_rune` fill, all of which survive the area
/// bonus of `up_2`.
fn rune_bloom_miss(r: &UmbrellaReach, n: &Numbers) -> Option<String> {
    let [t_style, _, t_up2, _] = {
        let p = pick_ticks(r);
        [p[0], p[1], p[2], p[3]]
    };
    spin_miss(r, n, t_style)
        .or_else(|| opening_fire_miss(r, n))
        .or_else(|| fill_miss(r, n, t_style))
        .or_else(|| spin_miss(r, n, t_up2).map(|m| format!("after up_2: {m}")))
        .or_else(|| fill_miss(r, n, t_up2).map(|m| format!("after up_2: {m}")))
        .or_else(|| capstone_fire_miss(r))
}

/// The capstone's owed fire (the level 3 surge's entry `["main", "main"]`): a `RuneFireSpent` at
/// or after the capstone at that step's depth with the spirit at its top level that fired a rune,
/// and none like it before the capstone (the surge lists only `AAAAAB` until then). The charge
/// level is not read: the shared bot taps the AA step and the rule fires at the step whatever the
/// charge.
fn capstone_fire_miss(r: &UmbrellaReach) -> Option<String> {
    let t_cap = pick_ticks(r)[3];
    let Some(top) = r.spirit_max else {
        return Some("the style shows no spirit".to_string());
    };
    let at_step: Vec<_> = r
        .fire_spends
        .iter()
        .filter(|&&(_, _, depth, level)| depth == CAPSTONE_DEPTH && level == top)
        .collect();
    if let Some(&&(t, ..)) = at_step.iter().find(|s| s.0 < t_cap) {
        return Some(format!(
            "an owed fire at depth {CAPSTONE_DEPTH} at the top level was spent at tick {t}, before the capstone (tick {t_cap}): fire before the capstone"
        ));
    }
    let after: Vec<_> = at_step.iter().filter(|s| s.0 >= t_cap).collect();
    if after.is_empty() {
        return Some(format!(
            "no owed fire spent at the capstone (tick {t_cap}) at depth {CAPSTONE_DEPTH} with the spirit at level {top}: {:?}",
            r.fire_spends
        ));
    }
    if after.iter().all(|s| s.1 == 0) {
        return Some(format!(
            "no rune fired by the capstone's owed fire after tick {t_cap}: {after:?}"
        ));
    }
    None
}

/// The four segments between the picks and the run's end.
fn segments(r: &UmbrellaReach) -> [(u32, u32); 4] {
    let [a, b, c, d] = pick_ticks(r);
    [(a, b), (b, c), (c, d), (d, u32::MAX)]
}

/// Parry Plunge: a counter taken at or after the style's pick, and every counter the run takes
/// (before the pick too) has a window at most `window_ticks` before it and a perfect evade before
/// the window.
fn parry_plunge_miss(r: &UmbrellaReach) -> Option<String> {
    let t_style = pick_ticks(r)[0];
    if !r.taken.iter().any(|&(t, _)| t >= t_style) {
        return Some(format!(
            "no counter taken at or after tick {t_style}: {:?}",
            r.taken
        ));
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
                "the window of tick {w} has no perfect evade in the {EVADE_LOOKBACK} ticks before it: {:?}",
                r.evaded
            ));
        }
    }
    refund_miss(r)
}

/// The capstone's refund (`refund_evade`): none before the capstone, each belonging to a take, a
/// counter taken at or after the capstone with a refund at or after it, and every such counter
/// paid within `PAY_WITHIN` ticks.
fn refund_miss(r: &UmbrellaReach) -> Option<String> {
    let t_cap = pick_ticks(r)[3];
    if let Some(t) = r.refunds.iter().find(|&&t| t < t_cap) {
        return Some(format!(
            "an evade refund at tick {t} falls before the capstone (tick {t_cap}): refund before the capstone"
        ));
    }
    if let Some(t) = r.refunds.iter().find(|&&t| {
        !r.taken
            .iter()
            .any(|&(take, _)| take <= t && t - take <= PAY_WITHIN)
    }) {
        return Some(format!(
            "refund with no counter take in the {PAY_WITHIN} ticks before tick {t}: {:?}",
            r.taken
        ));
    }
    if !r.taken.iter().any(|&(take, _)| take >= t_cap) {
        return Some(format!(
            "no counter taken at or after the capstone (tick {t_cap}): {:?}",
            r.taken
        ));
    }
    if !r.refunds.iter().any(|&t| t >= t_cap) {
        return Some(format!(
            "no evade refund at or after the capstone (tick {t_cap}): {:?}",
            r.refunds
        ));
    }
    r.taken
        .iter()
        .filter(|&&(take, _)| take >= t_cap)
        .find(|&&(take, _)| {
            !r.refunds
                .iter()
                .any(|&t| t >= take && t - take <= PAY_WITHIN)
        })
        .map(|&(take, _)| {
            format!(
                "the counter taken at tick {take}, after the capstone, has no evade refund in the {PAY_WITHIN} ticks after it: {:?}",
                r.refunds
            )
        })
}

/// Rain Dance: a repeat hit in each of the four segments, none before the style's first combo
/// step, and after the capstone a depth 5 step with at least `CAPSTONE_REPEATS` repeat ticks in
/// the `REPEAT_WITHIN` ticks after it.
fn rain_dance_miss(r: &UmbrellaReach) -> Option<String> {
    let [_, _, _, t_cap] = pick_ticks(r);
    for (i, (lo, hi)) in segments(r).into_iter().enumerate() {
        if !r.repeats.iter().any(|t| (lo..hi).contains(t)) {
            return Some(format!(
                "no repeat hit in segment {i} ({lo}..{hi}): {:?}",
                r.repeats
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
pub(crate) fn assert_umbrella_rune_bloom(case: &Path) {
    if let Some(miss) = umbrella_miss(case, "rune_bloom") {
        panic!("{miss}");
    }
}

pub(crate) fn assert_umbrella_parry_plunge(case: &Path) {
    if let Some(miss) = umbrella_miss(case, "parry_plunge") {
        panic!("{miss}");
    }
}

pub(crate) fn assert_umbrella_rain_dance(case: &Path) {
    if let Some(miss) = umbrella_miss(case, "rain_dance") {
        panic!("{miss}");
    }
}

fn case(name: &str) -> std::path::PathBuf {
    let dir = runs_dir().join(name);
    assert!(dir.is_dir(), "the case `{name}` is not in the corpus");
    dir
}

const STYLES: [(&str, &str); 3] = [
    ("umbrella_rune_bloom", "rune_bloom"),
    ("umbrella_parry_plunge", "parry_plunge"),
    ("umbrella_rain_dance", "rain_dance"),
];

#[test]
fn the_umbrella_cases_are_what_their_names_say() {
    for (name, _) in STYLES {
        case(name);
    }
    for (name, style) in STYLES {
        assert_eq!(umbrella_miss(&case(name), style), None, "{name}");
    }
}

#[test]
fn the_umbrella_promises_separate_the_styles() {
    for (name, _) in STYLES {
        for (_, other) in STYLES.iter().filter(|(n, _)| *n != name) {
            let miss = umbrella_miss(&case(name), other).expect("not this style");
            assert!(
                miss.contains("styles unlocked"),
                "{name} as {other}: {miss}"
            );
        }
    }
}

#[test]
fn the_umbrella_promises_refuse_another_weapon_run() {
    // The weapon is the first predicate.
    for (name, weapon) in [
        ("hammer_titan", "giant_hammer"),
        ("time_limit", "giant_sword"),
        ("yo_yo_big_top", "giant_yo_yo"),
    ] {
        for (_, style) in STYLES {
            let miss = umbrella_miss(&case(name), style).expect("no Umbrella run");
            assert!(miss.contains(WEAPON), "{miss}");
            assert!(miss.contains(weapon), "{miss}");
        }
    }
}

#[test]
fn only_rune_bloom_starts_with_a_rune() {
    assert_eq!(starting_rune_miss("rune_bloom", Some("explosion")), None);
    assert_eq!(starting_rune_miss("parry_plunge", None), None);
    assert_eq!(starting_rune_miss("rain_dance", None), None);
    for (style, rune) in [
        ("rune_bloom", None),
        ("rune_bloom", Some("thunder")),
        ("parry_plunge", Some("explosion")),
    ] {
        let miss = starting_rune_miss(style, rune).expect("a miss");
        assert!(miss.contains("starting rune"), "{miss}");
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

fn numbers() -> Numbers {
    bundled_numbers()
}

/// An opening of the spin at `tick` at spirit level `spirit`.
fn opening(n: &Numbers, tick: u32, spirit: u8) -> Opening {
    Opening {
        tick,
        ticks: n.ticks,
        radius: n.radius,
        follows_owner: true,
        spirit,
    }
}

/// A Rune Bloom run that keeps the promise: a spin before and after `up_2`, the opening's own hit
/// landed, the rune fired at a not-ready rune, and a `per_rune` fill with a rune hit after each.
fn rune_bloom_kept() -> UmbrellaReach {
    let n = numbers();
    let spin = |t: u32| t + n.wind_up;
    UmbrellaReach {
        picks: picks(),
        gauge_spent: vec![
            (150, Some("rune_bloom".into())),
            (350, Some("rune_bloom".into())),
        ],
        openings: vec![opening(&n, spin(150), 1), opening(&n, spin(350), 1)],
        hits: vec![spin(150), spin(350)],
        rune_hits: vec![spin(150) + 1, spin(350) + 1, 130, 390],
        // Ready before and between, never inside a spin's window.
        ready: vec![120, 250, 400],
        fills: vec![(130, n.per_rune), (390, n.per_step + n.per_rune)],
        // The capstone's owed fire, at the AA step with the spirit at its top level.
        fire_spends: vec![(450, 2, 2, 3)],
        spirit_max: Some(3),
        ..UmbrellaReach::default()
    }
}

fn parry_plunge_kept() -> UmbrellaReach {
    UmbrellaReach {
        picks: picks(),
        // The last take is after the capstone, with its refund.
        evaded: vec![110, 210, 410],
        windows: vec![112, 212, 412],
        taken: vec![(120, 30), (220, 34), (420, 34)],
        refunds: vec![422],
        ..UmbrellaReach::default()
    }
}

fn rain_dance_kept() -> UmbrellaReach {
    UmbrellaReach {
        picks: picks(),
        repeats: vec![120, 220, 320, 410, 418, 426, 434],
        steps: vec![(100, 1), (402, 5)],
        ..UmbrellaReach::default()
    }
}

#[track_caller]
fn miss_of(miss: Option<String>, want: &str) {
    let m = miss.expect("a miss");
    assert!(m.contains(want), "{m}");
}

#[test]
fn the_rune_bloom_promise_names_each_missed_predicate() {
    let n = numbers();
    assert_eq!(rune_bloom_miss(&rune_bloom_kept(), &n), None);
    let mut r = rune_bloom_kept();
    r.gauge_spent.clear();
    miss_of(rune_bloom_miss(&r, &n), "no gauge spend");
    let mut r = rune_bloom_kept();
    r.openings.remove(0);
    miss_of(rune_bloom_miss(&r, &n), "opens no area");
    let mut r = rune_bloom_kept();
    r.openings[0].ticks += 1;
    miss_of(rune_bloom_miss(&r, &n), "not the spin's");
    let mut r = rune_bloom_kept();
    r.openings[0].follows_owner = false;
    miss_of(rune_bloom_miss(&r, &n), "not the spin's");
    // The rune ready on one tick of each opening's window: a normal fire, not the spin's.
    let mut r = rune_bloom_kept();
    r.ready.extend([n.wind_up + 150 + 1, n.wind_up + 350]);
    miss_of(rune_bloom_miss(&r, &n), "no rune fired from a not-ready");
    // A rune hit with no opening fire to explain it: only the combo hits fired.
    let mut r = rune_bloom_kept();
    r.rune_hits = vec![130, 390];
    miss_of(rune_bloom_miss(&r, &n), "no rune fired from a not-ready");
    // A per_step-only fill is no rune fill.
    let mut r = rune_bloom_kept();
    r.fills = vec![(130, n.per_step), (390, n.per_step)];
    miss_of(rune_bloom_miss(&r, &n), "no gauge fill");
    // No spin and no fill after up_2.
    let mut r = rune_bloom_kept();
    r.gauge_spent.truncate(1);
    miss_of(rune_bloom_miss(&r, &n), "after up_2: no gauge spend");
    let mut r = rune_bloom_kept();
    r.fills.truncate(1);
    miss_of(rune_bloom_miss(&r, &n), "after up_2: no gauge fill");
    // The capstone's owed fire. The shared bot taps the AA step, so the charge level is not read:
    // the rule fires at the step whatever the charge.
    let mut r = rune_bloom_kept();
    r.fire_spends.clear();
    miss_of(
        rune_bloom_miss(&r, &n),
        "no owed fire spent at the capstone",
    );
    let mut r = rune_bloom_kept();
    r.spirit_max = None;
    miss_of(rune_bloom_miss(&r, &n), "shows no spirit");
    let mut r = rune_bloom_kept();
    r.fire_spends = vec![(450, 0, 2, 3)];
    miss_of(rune_bloom_miss(&r, &n), "no rune fired");
    // The AAAAAB surge and the opening are not the capstone's: depth 3, and a level below the top.
    let mut r = rune_bloom_kept();
    r.fire_spends = vec![(450, 2, 3, 3)];
    miss_of(
        rune_bloom_miss(&r, &n),
        "no owed fire spent at the capstone",
    );
    let mut r = rune_bloom_kept();
    r.fire_spends = vec![(450, 2, 2, 2)];
    miss_of(
        rune_bloom_miss(&r, &n),
        "no owed fire spent at the capstone",
    );
    let mut r = rune_bloom_kept();
    r.fire_spends.insert(0, (350, 1, 2, 3));
    miss_of(rune_bloom_miss(&r, &n), "fire before the capstone");
}

#[test]
fn the_opening_fire_counts_only_an_opening_whose_own_hit_landed() {
    let n = numbers();
    let mut r = rune_bloom_kept();
    assert_eq!(opening_fire_miss(&r, &n), None);
    // No landed hit beside either opening: the fire may come from a pulse, which the open rule
    // of the rune fire may or may not count, so the promise reads no such opening.
    r.hits.clear();
    miss_of(opening_fire_miss(&r, &n), "own hit landed");
    // An opening at spirit level 3 has a second owed source: not read.
    let mut r = rune_bloom_kept();
    for o in &mut r.openings {
        o.spirit = 3;
    }
    miss_of(opening_fire_miss(&r, &n), "spirit level 1 or 2");
}

#[test]
fn the_parry_plunge_promise_names_each_missed_predicate() {
    assert_eq!(parry_plunge_miss(&parry_plunge_kept()), None);
    let mut r = parry_plunge_kept();
    r.taken.clear();
    miss_of(parry_plunge_miss(&r), "no counter taken");
    let mut r = parry_plunge_kept();
    r.windows.remove(1);
    miss_of(parry_plunge_miss(&r), "has no window");
    let mut r = parry_plunge_kept();
    r.evaded.remove(0);
    miss_of(parry_plunge_miss(&r), "has no perfect evade");
    // A window that opened before the style was picked does not count as a taken counter.
    let mut r = parry_plunge_kept();
    r.taken = vec![(90, 30)];
    miss_of(parry_plunge_miss(&r), "no counter taken");
    // The capstone's refund: a counter taken at or after the capstone, paid within `PAY_WITHIN`.
    let mut r = parry_plunge_kept();
    r.taken.truncate(2);
    r.refunds.clear();
    miss_of(
        parry_plunge_miss(&r),
        "no counter taken at or after the capstone",
    );
    let mut r = parry_plunge_kept();
    r.refunds.clear();
    miss_of(
        parry_plunge_miss(&r),
        "no evade refund at or after the capstone",
    );
    // Two takes after the capstone, one refund: the per-take predicate.
    let mut r = parry_plunge_kept();
    r.evaded.push(510);
    r.windows.push(512);
    r.taken.push((520, 34));
    miss_of(parry_plunge_miss(&r), "has no evade refund");
    let mut r = parry_plunge_kept();
    r.refunds = vec![122, 422];
    miss_of(parry_plunge_miss(&r), "refund before the capstone");
    let mut r = parry_plunge_kept();
    r.refunds = vec![430];
    miss_of(parry_plunge_miss(&r), "refund with no counter take");
}

#[test]
fn the_rain_dance_promise_names_each_missed_predicate() {
    assert_eq!(rain_dance_miss(&rain_dance_kept()), None);
    let mut r = rain_dance_kept();
    r.repeats.retain(|t| !(200..300).contains(t));
    miss_of(rain_dance_miss(&r), "no repeat hit in segment 1");
    let mut r = rain_dance_kept();
    r.steps = vec![(150, 1), (402, 5)];
    miss_of(rain_dance_miss(&r), "before the first combo step");
    let mut r = rain_dance_kept();
    r.steps = vec![(100, 1), (402, 4)];
    miss_of(rain_dance_miss(&r), "no depth 5 combo step");
    let mut r = rain_dance_kept();
    r.repeats.truncate(5);
    miss_of(rain_dance_miss(&r), "repeat ticks within");
}

#[test]
fn the_combo_input_reaches_depth_5_on_the_umbrella() {
    use crate::party_bot::PartyBot;
    use stella_rain_core::input::Input;
    use stella_rain_core::run_content::RunContent;
    use stella_rain_core::run_replay::RunRecorder;
    use stella_rain_core::run_setup::RunSetup;
    for world in 1..=3 {
        let setup = RunSetup {
            seed: world,
            weapon: WEAPON.into(),
            unlocked_styles: Some(vec!["rain_dance".into()]),
            ..crate::common::run::time_limit_setup()
        };
        let bot = PartyBot::building(1);
        let mut rec = RunRecorder::start_with(&setup, RunContent::bundled()).unwrap();
        let mut deep = false;
        for _ in 0..3_000 {
            let t = rec.engine().tick();
            let mut input = crate::steer_bot::combo_input(rec.engine(), t);
            input.action = bot.action(rec.engine(), 0, t);
            rec.step(&[input, Input::default(), Input::default()])
                .unwrap();
            deep |= rec
                .engine()
                .events()
                .iter()
                .any(|e| matches!(e, DomainEvent::ComboStep { depth: 5, .. }));
        }
        assert!(deep, "no depth 5 step in 3,000 ticks of world {world}");
    }
}

/// `counter_input` takes a counter at or after tick 2,400 on the Umbrella, which the shared bot
/// never does (it evades only before then).
#[test]
fn the_counter_input_takes_a_counter_on_the_umbrella() {
    use crate::party_bot::PartyBot;
    use stella_rain_core::input::Input;
    use stella_rain_core::run_content::RunContent;
    use stella_rain_core::run_replay::RunRecorder;
    use stella_rain_core::run_setup::RunSetup;
    for world in 1..=2 {
        let setup = RunSetup {
            seed: world,
            weapon: WEAPON.into(),
            unlocked_styles: Some(vec!["parry_plunge".into()]),
            ..crate::common::run::time_limit_setup()
        };
        let bot = PartyBot::building(1);
        let mut rec = RunRecorder::start_with(&setup, RunContent::bundled()).unwrap();
        let mut late = false;
        for _ in 0..6_000 {
            let t = rec.engine().tick();
            let mut input = crate::steer_bot::counter_input(rec.engine(), t);
            input.action = bot.action(rec.engine(), 0, t);
            rec.step(&[input, Input::default(), Input::default()])
                .unwrap();
            late |= rec.engine().tick() >= 2_400
                && rec
                    .engine()
                    .events()
                    .iter()
                    .any(|e| matches!(e, DomainEvent::CounterBonusTaken { .. }));
        }
        assert!(
            late,
            "no counter taken at tick 2,400 or later in 6,000 ticks of world {world}"
        );
    }
}
