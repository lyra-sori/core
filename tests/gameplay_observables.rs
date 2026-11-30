//! The gameplay observables pin (ADR-SIM-7). One digest per case over everything a
//! player or the app can read from a run: the events of every tick, the outcome, the snapshot
//! (every tick of a stage case, every `SNAPSHOT_STRIDE`-th tick and the last of a run or bench
//! case), then the ledger and the kill tally at the end. It leaves out the state hash and the
//! savepoint bytes only: `hashes.bin`, `final_hash`, `bench_pins.toml` and the savepoint pin hold
//! those. A change of how entities are numbered must leave every digest as it is, and a change
//! that moves one without adding an observable is a gameplay change.
//!
//! Entity IDs are compared through `map`: the live rules number the player slots 0 to 2 and the
//! other entities from 3, so an ID of 3 or more is mapped down by `ID_GAP` (the gap of a party of
//! one) to the number it had when the slots were not reserved. Every ID is an `EntityId`, whose
//! `Debug` text is `EntityId(n)`, so one pass over the text of each value finds all of them.
//!
//! On a mismatch the test prints every computed digest. A new case directory without a pin
//! fails; there is no switch that rewrites the pins.

use std::fmt::{Debug, Write as _};
use std::path::Path;

use sha2::{Digest, Sha256};
use stella_rain_core::bench_fixtures::worst_minute_case::{Run, input_at};
use stella_rain_core::bench_fixtures::{self, Case, hit_case, time_limit_case, worst_case};
use stella_rain_core::engine::Engine;
use stella_rain_core::input::Input;
use stella_rain_core::replay::Replay;
use stella_rain_core::run_replay::RunReplay;
use stella_rain_core::statuses::{BUILTIN_IDS, Statuses};
use stella_rain_core::validate::parse_and_validate;

use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::current_dir;
use crate::corpus_pins::{case_dirs, case_pack, run_case_pack};

/// How many entity numbers the player slots reserve beyond the one slot a solo party holds.
const ID_GAP: u32 = 2;
/// The snapshot is digested on every this-many-th tick of a run or bench case, and on the last.
const SNAPSHOT_STRIDE: u32 = 30;
/// The ticks a bench tick case plays after its warm-up.
const BENCH_TICKS: u32 = 120;
/// The ticks of the dense minute case.
const MINUTE_PLAYED: u32 = 600;

/// An entity ID as the pre-reservation numbering had it.
fn map(n: u32) -> u32 {
    if n < 3 { n } else { n - ID_GAP }
}

/// `text` with every `EntityId(n)` rewritten to `EntityId(map(n))`: the numbers the version 2
/// rules gave an entity before the player slots were reserved.
pub(crate) fn rewrite_ids(text: &str) -> String {
    const TAG: &str = "EntityId(";
    let mut rest = text;
    let mut mapped = String::new();
    while let Some(at) = rest.find(TAG) {
        let (before, tail) = rest.split_at(at + TAG.len());
        mapped.push_str(before);
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        let n: u32 = tail[..digits].parse().expect("an EntityId holds a number");
        write!(mapped, "{}", map(n)).expect("a String takes writes");
        rest = &tail[digits..];
    }
    mapped.push_str(rest);
    mapped
}

/// `text` with `, offer: None` put back before the closing ` }` of every `ProgressView { .. }`
/// that has no top-level `offer:` field: the field left the snapshot, and the digests were
/// recorded when it was there.
pub(crate) fn restore_removed_fields(text: &str) -> String {
    const TAG: &str = "ProgressView {";
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(TAG) {
        let (before, tail) = rest.split_at(at + TAG.len());
        out.push_str(before);
        // Find the matching `}`, noting whether a top-level `offer:` field is there.
        let (mut depth, mut quoted, mut escaped) = (1u32, false, false);
        let mut end = tail.len();
        for (i, c) in tail.char_indices() {
            if quoted {
                match (escaped, c) {
                    (true, _) => escaped = false,
                    (false, '\\') => escaped = true,
                    (false, '"') => quoted = false,
                    _ => {}
                }
                continue;
            }
            match c {
                '"' => quoted = true,
                '{' | '[' | '(' => depth += 1,
                '}' | ']' | ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let body = &tail[..end];
        let has_offer = body.starts_with(" offer: ") || {
            let (mut depth, mut found) = (0u32, false);
            let bytes = body.as_bytes();
            for (i, b) in bytes.iter().enumerate() {
                match b {
                    b'{' | b'[' | b'(' => depth += 1,
                    b'}' | b']' | b')' => depth = depth.saturating_sub(1),
                    b',' if depth == 0 && body[i..].starts_with(", offer: ") => found = true,
                    _ => {}
                }
            }
            found
        };
        out.push_str(body.strip_suffix(' ').unwrap_or(body));
        if !has_offer {
            out.push_str(", offer: None");
        }
        if body.ends_with(' ') {
            out.push(' ');
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// `text` without the fields added to views, while they are empty (every added feature is
/// dormant): `TreeReadyView.kinds`, `TreeStatsView.grants` (the style kinds) and
/// `threat_colour` of `AttackView` and `ZoneView` (the threat colours), `gauge`,
/// `spirit`, `counter`, `tempo`, `trigger`, `rally` and `perfect_evade` of `PlayerView` (the weapon gauge, the spirit level, the counter window, the combo tempo, the giant trigger, the rally and the perfect evade), `stagger` and
/// `stagger_max` of `EntityView` (the stagger gauge), `max_hp` of a `PlayerView` and `out_ticks`,
/// `revive_hold_ticks` and `revive_range` of a `DownView` (derived reads of existing state and constants), and `repeat: false` of a `Hit` event (the
/// step repeat), `counterable: false` of an `AttackView` and `super_armour` of a `PlayerView`
/// (the counter and super armour; the armour flag is derived from the charge and the running
/// smash step, so it reads true in a shipped run while a smash swings, whichever value, it is
/// no gameplay: only a `breaks_charge` hit reads it, and no shipped phase has one). The digests were
/// recorded before the fields existed, and an empty one changes no gameplay. `OrbBroken`'s
/// `player`, the last field of the one event that has one, is dropped too: it names who broke
/// the orb, and the event's other fields and the tick it comes on are still digested. A view that names
/// a kind or a colour keeps its field and so moves the digest.
pub(crate) fn drop_empty_added_fields(text: &str) -> String {
    let text = text
        .replace(", kinds: [] }", " }")
        .replace(", counterable: false }", " }")
        .replace(", super_armour: false", "")
        .replace(", super_armour: true", "")
        .replace(", grants: [] }", " }")
        // The gauge kind's extra fills, empty while no style names one.
        .replace(", fills: [] }", " }")
        // The spirit kind's raise and extra effects, empty while no style names one.
        .replace(", raise_per_smash: None, effects: [] }", " }")
        .replace(", threat_colour: None }", " }")
        .replace(", repeat: false, player:", ", player:")
        .replace(", stagger: None, stagger_max: None }", " }")
        // Wave 3: the size and encore views and the lingering areas, absent while their state is
        // zero, as it is in every pinned case.
        .replace(", size: None, encore: None", "")
        // The Recorder's views (the beat, the accent's top, the stored places) and a content row's
        // stacks, empty while no style names them and no content row is held.
        .replace(", beat: None", "")
        .replace(", stored_slots: 0", "")
        .replace(", accent_every: 0", "")
        .replace(", stacks: 0 }", " }")
        // The player's mode-state views (ride, songs, stored steps, accent count, element cycle,
        // dragged foes): absent while their rows are zero, as they are in every pinned case.
        .replace(
            ", ride: None, songs: None, stored: 0, accent_count: 0, element_cycle: 0, dragged: []",
            "",
        )
        .replace(", lingers: []", "")
        .replace(
            ", gauge: None, spirit: None, counter: None, tempo: None, trigger: None, rally: None, perfect_evade: None",
            "",
        )
        // A giant trigger view's five fields (speed, soul heal, harvest extension, own rally,
        // start), at their defaults where the kind names none. Matched as one run: `rally` is
        // also a player view's key, which stays printed.
        .replace(
            ", speed_pct: 0, soul_heal_pct: 0, harvest_extend: None, rally: None, start: FullGauge",
            "",
        )
        .replace(", player: Some(First) }", " }")
        .replace(", player: Some(Second) }", " }")
        .replace(", player: Some(Third) }", " }");
    let text = drop_empty_counter_effects(&text);
    // Derived reads of existing state and constants, by key and never by value.
    [
        "max_hp",
        "out_ticks",
        "revive_hold_ticks",
        "revive_range",
        // The tempo view's flag for a stack only on a beat (the Recorder's `on_beat_only`).
        "on_beat_only",
        // The repeat view's condition on what the swing carries (no bundled repeat names one).
        "min_carried",
    ]
    .iter()
    .fold(text, |text, key| drop_field(&text, key))
}

/// Removes the empty `effects` list the counter bonus view prints after its window
/// (`CounterBonus { window_ticks: 30, effects: [] }`); no other view is touched.
fn drop_empty_counter_effects(text: &str) -> String {
    let head = "CounterBonus { window_ticks: ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(head) {
        let after = at + head.len();
        let digits = rest[after..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len() - after);
        let end = after + digits;
        out.push_str(&rest[..end]);
        rest = &rest[end..];
        if let Some(tail) = rest.strip_prefix(", effects: [] }") {
            out.push_str(" }");
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// Removes every `, <key>: <value>` from a `Debug` text, the value running to the next `,` or
/// closing brace outside any parentheses, brackets or braces of its own (`Fx(12288)` holds some).
fn drop_field(text: &str, key: &str) -> String {
    let needle = format!(", {key}: ");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(&needle) {
        out.push_str(&rest[..at]);
        let value = &rest[at + needle.len()..];
        let mut depth = 0u32;
        let mut end = value.len();
        for (i, c) in value.char_indices() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                '}' if depth == 0 => {
                    // Keep the space before a closing brace of the struct itself.
                    end = value[..i].trim_end().len();
                    break;
                }
                '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        rest = &value[end..];
    }
    out.push_str(rest);
    out
}

/// O1: the mask removes a trigger view's five default fields and nothing around them.
#[test]
fn the_mask_removes_the_trigger_views_defaults() {
    let before = "GiantTrigger { ticks: 600, range_pct: 0, smash_pct: 0, rally_pct: 0, hold_move_pct: 0, end_ring: false }, rally: None }";
    let after = "GiantTrigger { ticks: 600, range_pct: 0, smash_pct: 0, rally_pct: 0, hold_move_pct: 0, end_ring: false, speed_pct: 0, soul_heal_pct: 0, harvest_extend: None, rally: None, start: FullGauge }, rally: None }";
    assert_eq!(drop_empty_added_fields(after), before);
    // A trigger that names one of them keeps the whole run printed.
    let named = "end_ring: false, speed_pct: 20, soul_heal_pct: 0, harvest_extend: None, rally: None, start: FullGauge }";
    assert_eq!(drop_empty_added_fields(named), named);
}

/// O1: the mask removes the tempo view's `on_beat_only` and leaves its other fields.
#[test]
fn the_mask_removes_the_tempo_views_on_beat_only() {
    let before = "ComboTempoPct { max_stacks: 3, pct_per_stack: 5, armour_at_full: false, range_pct_at_full: 0, carry_at_full: false }, X";
    let after = "ComboTempoPct { max_stacks: 3, pct_per_stack: 5, armour_at_full: false, range_pct_at_full: 0, carry_at_full: false, on_beat_only: false }, X";
    assert_eq!(drop_empty_added_fields(after), before);
}

/// The mask removes the repeat view's `min_carried` and leaves its other fields.
#[test]
fn the_mask_removes_the_repeat_views_min_carried() {
    let before =
        "Repeat { step: S, after_ticks: 20, repeat_pct: 50, anchor: HitList, proc_pct: None }, X";
    let after = "Repeat { step: S, after_ticks: 20, repeat_pct: 50, anchor: HitList, proc_pct: None, min_carried: None }, X";
    assert_eq!(drop_empty_added_fields(after), before);
}

/// O1: the mask removes the new view fields and leaves the text as the Base printed it.
#[test]
fn the_mask_removes_the_new_view_fields() {
    let before = "PlayerView { at: P, hp: 1000, radius: Fx(5), out: false }, DownView { ticks_left: 1200, revive_hold: 0 }";
    let after = "PlayerView { at: P, hp: 1000, max_hp: 1000, radius: Fx(5), out: false }, DownView { ticks_left: 1200, revive_hold: 0, out_ticks: 1200, revive_hold_ticks: 180, revive_range: Fx(12288) }";
    assert_eq!(
        drop_empty_added_fields(after),
        drop_empty_added_fields(before)
    );
    assert_eq!(drop_empty_added_fields(before), before);
    // Wave 3: the empty views and the empty lingers list print nothing.
    assert_eq!(
        drop_empty_added_fields("rally: None, size: None, encore: None, perfect_evade: None }"),
        "rally: None, perfect_evade: None }"
    );
    // The mode-state views print nothing at zero.
    assert_eq!(
        drop_empty_added_fields(
            "rally: None, size: None, encore: None, ride: None, songs: None, stored: 0, accent_count: 0, element_cycle: 0, dragged: [], perfect_evade: None }"
        ),
        "rally: None, perfect_evade: None }"
    );
    // The gauge view's empty fills list prints nothing.
    assert_eq!(
        drop_empty_added_fields("Gauge { max: 100, spend: FullSmash, fills: [] }"),
        "Gauge { max: 100, spend: FullSmash }"
    );
    assert_eq!(
        drop_empty_added_fields(
            "Spirit { max_level: 3, decay_ticks: 1200, raise_per_smash: None, effects: [] }"
        ),
        "Spirit { max_level: 3, decay_ticks: 1200 }"
    );
    assert_eq!(
        drop_empty_added_fields("CounterBonus { window_ticks: 30, effects: [] }"),
        "CounterBonus { window_ticks: 30 }"
    );
    assert_eq!(
        drop_empty_added_fields("entities: [], lingers: [], zones: []"),
        "entities: [], zones: []"
    );
}

/// Feeds `text` to `sha` with its entity IDs mapped.
fn feed_mapped(sha: &mut Sha256, text: &str) {
    let text = drop_empty_added_fields(text);
    sha.update(rewrite_ids(&restore_removed_fields(&text)).as_bytes());
    sha.update(b"\n");
}

fn feed(sha: &mut Sha256, value: &impl Debug) {
    feed_mapped(sha, &format!("{value:?}"));
}

/// What one tick adds to the digest.
fn observe_tick(sha: &mut Sha256, engine: &Engine, snapshot: bool) {
    observe_tick_with(sha, engine, snapshot, false, false);
}

/// The ID of every content row of the bundled statuses table: what `strip_content` removes.
fn content_row_ids() -> Vec<String> {
    Statuses::bundled()
        .rows()
        .iter()
        .map(|r| r.id.as_str().to_owned())
        .filter(|id| !BUILTIN_IDS.contains(&id.as_str()))
        .collect()
}

/// `observe_tick`; with `strip_content` the snapshot is digested without the content rows of the
/// statuses table in each entity's `statuses`, as it read before they were shown.
fn observe_tick_with(
    sha: &mut Sha256,
    engine: &Engine,
    snapshot: bool,
    strip_content: bool,
    strip_views: bool,
) {
    sha.update(engine.tick().to_le_bytes());
    feed(sha, &engine.events());
    feed(sha, &engine.outcome());
    if snapshot {
        let mut view = engine.snapshot();
        if strip_content {
            let ids = content_row_ids();
            for entity in &mut view.entities {
                entity
                    .statuses
                    .retain(|s| !ids.iter().any(|id| id == s.id.as_str()));
            }
        }
        if strip_views {
            // The Recorder's views and a content row's stacks, as they read before they were shown.
            for player in &mut view.players {
                player.beat = None;
                player.accent_every = 0;
                player.stored_slots = 0;
            }
            for entity in &mut view.entities {
                for status in &mut entity.statuses {
                    status.stacks = 0;
                }
            }
        }
        feed(sha, &view);
    }
}

/// What the end of a case adds.
fn observe_end(sha: &mut Sha256, engine: &Engine) {
    feed(sha, engine.ledger());
    sha.update(engine.tally().kills().to_le_bytes());
}

fn hex16(sha: Sha256) -> String {
    sha.finalize()[..8]
        .iter()
        .fold(String::new(), |mut hex, b| {
            write!(hex, "{b:02x}").expect("a String takes writes");
            hex
        })
}

fn sampled(tick: u32, last: bool) -> bool {
    last || tick % SNAPSHOT_STRIDE == 0
}

fn bench_tick_case(case: fn() -> Case, input_of: fn(u32) -> Input) -> String {
    let Case { mut engine, .. } = case();
    let mut sha = Sha256::new();
    for i in 0..BENCH_TICKS {
        let input = input_of(engine.tick() + 1);
        engine.step(&[input, Default::default(), Default::default()]);
        observe_tick(
            &mut sha,
            &engine,
            sampled(engine.tick(), i + 1 == BENCH_TICKS),
        );
    }
    observe_end(&mut sha, &engine);
    hex16(sha)
}

fn minute_case() -> String {
    let mut run = Run::fast_forwarded(0);
    let mut sha = Sha256::new();
    for i in 0..MINUTE_PLAYED {
        let input = input_at(run.engine.tick());
        run.engine
            .step(&[input, Default::default(), Default::default()]);
        observe_tick(
            &mut sha,
            &run.engine,
            sampled(run.engine.tick(), i + 1 == MINUTE_PLAYED),
        );
    }
    observe_end(&mut sha, &run.engine);
    hex16(sha)
}

/// A case's name and the function that plays it.
type Named = (&'static str, fn() -> String);

fn bench_digests() -> Vec<(String, String)> {
    let cases: Vec<Named> = vec![
        ("worst_tick", || {
            bench_tick_case(bench_fixtures::worst_tick, worst_case::input)
        }),
        ("hit_tick", || {
            bench_tick_case(bench_fixtures::hit_tick, hit_case::input)
        }),
        ("hit_tick_spread", || {
            bench_tick_case(bench_fixtures::hit_tick_spread, hit_case::input)
        }),
        ("time_limit_tick", || {
            bench_tick_case(bench_fixtures::time_limit_tick, time_limit_case::input)
        }),
        ("worst_minute", minute_case),
    ];
    in_parallel(cases)
}

fn in_parallel(cases: Vec<Named>) -> Vec<(String, String)> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = cases
            .iter()
            .map(|(name, run)| (name, scope.spawn(run)))
            .collect();
        handles
            .into_iter()
            .map(|(name, handle)| {
                (
                    format!("bench/{name}"),
                    handle.join().expect("the case runs"),
                )
            })
            .collect()
    })
}

fn stage_digest(case: &Path) -> String {
    let name = case.file_name().unwrap().to_string_lossy().into_owned();
    let stage_bytes = std::fs::read(case.join("stage.json")).expect("stage.json");
    let stage = parse_and_validate(&stage_bytes).expect("the stage parses");
    let recorded = Replay::from_bytes(&std::fs::read(case.join("run.replay")).expect("run.replay"))
        .expect("the replay parses");
    let inputs = recorded.unpack_inputs(stage.length_ticks).expect("inputs");
    let pack = case_pack(case).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut engine = Engine::new_with(&stage, pack.content()).expect("the stage starts");
    let mut sha = Sha256::new();
    for input in &inputs {
        engine.step(&[*input, Default::default(), Default::default()]);
        observe_tick(&mut sha, &engine, true);
    }
    observe_end(&mut sha, &engine);
    hex16(sha)
}

fn run_digest(case: &Path) -> String {
    run_digest_with(case, false, false)
}

fn run_digest_with(case: &Path, strip_content: bool, strip_views: bool) -> String {
    let name = case.file_name().unwrap().to_string_lossy().into_owned();
    let bytes = std::fs::read(case.join("run.replay")).expect("run.replay");
    let recorded = RunReplay::from_bytes(&bytes).expect("the run replay parses");
    let pack = run_case_pack(case, &bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut engine = run_steps::start(&recorded, pack.content());
    let steps = RunSteps::of(&recorded);
    let played = steps.ticks;
    let mut sha = Sha256::new();
    for step in steps.steps() {
        if engine.tick() >= played {
            break;
        }
        run_steps::apply(&mut engine, step);
        if matches!(step, Step::Tick(_)) {
            observe_tick_with(
                &mut sha,
                &engine,
                sampled(engine.tick(), engine.tick() == played),
                strip_content,
                strip_views,
            );
        }
    }
    observe_end(&mut sha, &engine);
    hex16(sha)
}

fn dir_digests(sub: &str, digest: fn(&Path) -> String) -> Vec<(String, String)> {
    let dirs = case_dirs(&current_dir().join(sub));
    assert!(!dirs.is_empty(), "no cases in {sub}");
    std::thread::scope(|scope| {
        let handles: Vec<_> = dirs
            .iter()
            .map(|dir| {
                let name = dir.file_name().unwrap().to_string_lossy().into_owned();
                (format!("{sub}/{name}"), scope.spawn(move || digest(dir)))
            })
            .collect();
        handles
            .into_iter()
            .map(|(name, h)| (name, h.join().expect("the case runs")))
            .collect()
    })
}

/// The pins: first 16 hex of the digest, one per case. Set from the first run on the code before
/// the entity numbers moved; they are hand-written and move only with a new observable.
/// Sixteen rows moved once the bundled rules named `sweep_min_enemies` 5: the digest of every
/// tick's events gains `SweepSet`; with those events left out, the old digests came back (checked
/// by hand when they moved).
const PINS: &[(&str, &str)] = &[
    ("bench/hit_tick", "4fb89292b0cb8ceb"),
    ("bench/hit_tick_spread", "2eb243b4be8e2859"),
    ("bench/time_limit_tick", "5b8f3c48230f2bed"),
    ("bench/worst_minute", "ae7bfb19e267e455"),
    ("bench/worst_tick", "1628ea5ad702e902"),
    ("runs/easy", "ea4ce6f3146fb9e0"),
    ("runs/elites", "97df92d7987c70c4"),
    ("runs/hammer_breaker", "a2fbfa576533cfa0"),
    ("runs/hammer_momentum", "9530e374f0b3ec5c"),
    ("runs/hammer_titan", "5fa396b164658209"),
    ("runs/rainy", "11fcbd139f7c5542"),
    ("runs/recorder_beat", "92b404f384845151"),
    ("runs/recorder_doom_notes", "81af19e8bcf2a88e"),
    ("runs/recorder_stocked_song", "918b2dc9105a9e03"),
    ("runs/scissors_cross_cut", "e4ae90b127ef296a"),
    ("runs/scissors_cutting_edge", "f8037c24cb39c4ec"),
    ("runs/scissors_twin_blades", "ebecc485eff1c8fc"),
    ("runs/scythe_contagion", "9eedd8560988233e"),
    ("runs/scythe_death_trance", "5654095812f31d5f"),
    ("runs/scythe_veliona", "8800f272e839d424"),
    ("runs/stage_skill", "bdddc89440b70fae"),
    ("runs/time_limit", "bfb51b4d3a0ad20f"),
    ("runs/time_limit_kill", "81591fc7f0c21734"),
    ("runs/time_limit_overtime", "abeaee3a624914d1"),
    ("runs/trial", "c974fe783cf5db23"),
    ("runs/trial_kinds", "b852808ae61d80ee"),
    ("runs/tuna_down_specialist", "7ad764ddb2ca88fa"),
    ("runs/tuna_encore", "7dcac60e2f531b26"),
    ("runs/tuna_spring_tide", "41fb81881eeff481"),
    ("runs/tutorial", "51eb4e5fce5ebee7"),
    ("runs/tutorial_opening", "165385a755dc881d"),
    ("runs/umbrella_parry_plunge", "a4a799c5f1a6b8a3"),
    ("runs/umbrella_rain_dance", "3009fde1ff89fe67"),
    ("runs/umbrella_rune_bloom", "df1f636bdb498155"),
    ("runs/yo_yo_big_top", "26c5149616cc778e"),
    ("runs/yo_yo_counter_snap", "964ab5ac6ff2ee29"),
    ("runs/yo_yo_echo_string", "efff4d3e9f511a9d"),
    ("stages/agents", "9eba992e81c1061d"),
    ("stages/assist", "bc7ec48a962a8b7c"),
    ("stages/boss", "d0a4b766d2a70ea4"),
    ("stages/clear", "2049a1bd5f2073e3"),
    ("stages/dash", "b4e48c58d746ce2d"),
    ("stages/evade", "7ae1ea0434b63872"),
    ("stages/fail", "d131ada2820d1aa9"),
    ("stages/landscape", "295a2b596497a93c"),
    ("stages/leash_edge", "0592ca55c4027b9f"),
    ("stages/melee", "436402cd43c7c7e1"),
    ("stages/orb_cage", "b5d7930fd7e34671"),
    ("stages/orbs", "9895492022635383"),
    ("stages/ranged_cap", "089be77e0e72f7d1"),
    ("stages/timeout", "ff31edf8c0ebd0ed"),
    ("stages/warn_anchor", "caf50889a40491ad"),
    ("stages/zones", "3267106e794011ca"),
];

fn check(computed: Vec<(String, String)>) {
    let mut wrong = String::new();
    for (name, digest) in &computed {
        match PINS.iter().find(|(pinned, _)| pinned == name) {
            Some((_, pin)) if pin == digest => {}
            Some((_, pin)) => {
                writeln!(wrong, "  {name}: pinned {pin}, computed {digest}").unwrap();
            }
            None => writeln!(wrong, "  {name}: no pin, computed {digest}").unwrap(),
        }
    }
    let mut all = String::new();
    for (name, digest) in &computed {
        writeln!(all, "    (\"{name}\", \"{digest}\"),").unwrap();
    }
    assert!(
        wrong.is_empty(),
        "the gameplay observables moved:\n{wrong}computed:\n{all}"
    );
}

#[test]
fn the_bench_cases_observables_are_pinned() {
    check(bench_digests());
}

#[test]
fn the_corpus_stage_cases_observables_are_pinned() {
    check(dir_digests("stages", stage_digest));
}

#[test]
fn the_corpus_run_cases_observables_are_pinned() {
    check(dir_digests("runs", run_digest));
}

#[test]
fn every_pin_names_a_case() {
    let mut names: Vec<String> = bench_names();
    for sub in ["stages", "runs"] {
        for dir in case_dirs(&current_dir().join(sub)) {
            names.push(format!(
                "{sub}/{}",
                dir.file_name().unwrap().to_string_lossy()
            ));
        }
    }
    for (pinned, _) in PINS {
        assert!(names.iter().any(|n| n == pinned), "{pinned} is not a case");
    }
}

fn bench_names() -> Vec<String> {
    [
        "worst_tick",
        "hit_tick",
        "hit_tick_spread",
        "time_limit_tick",
        "worst_minute",
    ]
    .iter()
    .map(|n| format!("bench/{n}"))
    .collect()
}

#[test]
fn the_id_map_leaves_the_slots_and_moves_the_rest_by_the_gap() {
    assert_eq!(map(0), 0);
    assert_eq!(map(2), 2);
    assert_eq!(map(3), 3 - ID_GAP);
    let before = format!("x EntityId({}) y Some(EntityId(0))", 3 + ID_GAP);
    assert_eq!(rewrite_ids(&before), "x EntityId(3) y Some(EntityId(0))");
}

#[test]
fn the_removed_offer_field_is_restored_for_the_digest() {
    let without = "a ProgressView { level: 1, xp: 0, xp_next: 5, spent: [] } b";
    assert_eq!(
        restore_removed_fields(without),
        "a ProgressView { level: 1, xp: 0, xp_next: 5, spent: [], offer: None } b"
    );
    let with = "a ProgressView { level: 1, xp: 0, xp_next: 5, spent: [], offer: None } b";
    assert_eq!(restore_removed_fields(with), with);
    let open = "ProgressView { level: 1, spent: [], offer: Some(OfferView { kind: Star }) }";
    assert_eq!(restore_removed_fields(open), open);
    assert_eq!(restore_removed_fields("no view here"), "no view here");
}

/// The Scythe's Contagion digest moved only because the snapshot now shows the content rows of
/// the statuses table: digested without them, the case reads as it did before (`301199e7121d1fb3`).
#[test]
fn the_scythe_contagion_digest_moved_only_by_the_content_rows_shown() {
    let case = current_dir().join("runs/scythe_contagion");
    assert_eq!(run_digest_with(&case, true, true), "301199e7121d1fb3");
    assert_ne!(run_digest_with(&case, false, true), "301199e7121d1fb3");
}

/// The four cases whose digests moved when the snapshot began to show the beat, the accent's top,
/// the stored places and a content row's stacks: digested with those views removed, each reads as
/// its previous pin, and with them it reads as its new one. New observables, not a gameplay change.
#[test]
fn the_recorder_and_scythe_digests_moved_only_by_the_views_shown() {
    for (name, before, after) in [
        ("recorder_beat", "1e90991511db1d29", "92b404f384845151"),
        (
            "recorder_doom_notes",
            "e379d470c754645e",
            "81af19e8bcf2a88e",
        ),
        (
            "recorder_stocked_song",
            "82153a46eda7d0c9",
            "918b2dc9105a9e03",
        ),
        ("scythe_contagion", "6333081ca75f0d12", "9eedd8560988233e"),
    ] {
        let case = current_dir().join("runs").join(name);
        assert_eq!(
            run_digest_with(&case, false, true),
            before,
            "{name} without the views"
        );
        assert_eq!(
            run_digest_with(&case, false, false),
            after,
            "{name} with them"
        );
    }
}
