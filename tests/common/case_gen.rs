//! The per-style run cases (ADR-SIM-3, ADR-SIM-7): one row of `STYLE_CASES` a style, and
//! `generate` builds the case from it: the setup (the weapon with one style unlocked), the
//! building bot and its steering, and the commands. The seed search and the generic part of the
//! promise (weapon, locked style, Running at the ticks, the four picks) come from the row too; the
//! effect promise of a style is the row's `effect`, written by hand against the pack's numbers.

use crate::common::run_steps::{self, RunSteps, Step};
use crate::corpus::{RunDefinition, case_content, runs_dir};
use std::fs;
use std::path::Path;
use stella_rain_core::engine::{Engine, Outcome};
use stella_rain_core::input::EquipAction;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::{self, RunReplay};
use stella_rain_core::snapshot::ExpertiseOfferKind;

/// How a case's bot is steered.
#[derive(Clone, Copy)]
pub enum Steer {
    /// The shared run input (`run_input`).
    Shared,
    /// `steer_bot::combo_input`: combos steered to depth 5.
    Combo,
    /// `steer_bot::charge_input(level)`, the level read from the pack.
    Charge(fn() -> u8),
    /// `steer_bot::counter_input`: the bot also presses into an open counter window.
    Counter,
    /// `steer_bot::stored_input`: combos to depth 5, the sixth step stored, a lone smash releases.
    Stored,
}

/// A style's effect promise, read from the replay and the content it ran on.
pub type Effect = fn(&RunReplay, &RunContent) -> Option<String>;

/// One style's run case.
#[derive(Clone, Copy)]
pub struct StyleCase {
    pub name: &'static str,
    pub weapon: &'static str,
    pub style: &'static str,
    pub ticks: u32,
    pub steer: Steer,
    /// The world seed, found by `search_style_case_seeds`.
    pub seed: u64,
    /// The building bot's seed, found with it.
    pub bot_seed: u64,
    /// The style's effect promise; `None` while only the generic promise is written.
    pub effect: Option<Effect>,
}

pub const STYLE_CASES: &[StyleCase] = &[
    StyleCase {
        name: "scissors_cutting_edge",
        weapon: "giant_scissors",
        style: "cutting_edge",
        ticks: crate::common::run::SCISSORS_TICKS,
        steer: Steer::Shared,
        seed: 2,
        bot_seed: 4,
        effect: Some(crate::corpus_scissors::cutting_edge_effect),
    },
    StyleCase {
        name: "scissors_twin_blades",
        weapon: "giant_scissors",
        style: "twin_blades",
        ticks: crate::common::run::SCISSORS_TICKS,
        steer: Steer::Combo,
        seed: 1,
        bot_seed: 1,
        effect: Some(crate::corpus_scissors::twin_blades_effect),
    },
    StyleCase {
        name: "scissors_cross_cut",
        weapon: "giant_scissors",
        style: "cross_cut",
        ticks: crate::common::run::SCISSORS_TICKS,
        steer: Steer::Shared,
        seed: 1,
        bot_seed: 13,
        effect: Some(crate::corpus_scissors::cross_cut_effect),
    },
    StyleCase {
        name: "scythe_death_trance",
        weapon: "giant_scythe",
        style: "death_trance",
        ticks: crate::common::run::SCYTHE_TICKS,
        steer: Steer::Shared,
        seed: 1,
        bot_seed: 1,
        effect: Some(crate::corpus_scythe::death_trance_effect),
    },
    StyleCase {
        name: "scythe_veliona",
        weapon: "giant_scythe",
        style: "veliona",
        ticks: crate::common::run::SCYTHE_TICKS,
        steer: Steer::Counter,
        seed: 1,
        bot_seed: 1,
        effect: Some(crate::corpus_scythe::veliona_effect),
    },
    StyleCase {
        name: "scythe_contagion",
        weapon: "giant_scythe",
        style: "contagion",
        ticks: crate::common::run::SCYTHE_TICKS,
        steer: Steer::Shared,
        seed: 3,
        bot_seed: 11,
        effect: Some(crate::corpus_scythe::contagion_effect),
    },
    StyleCase {
        name: "recorder_stocked_song",
        weapon: "giant_recorder",
        style: "stocked_song",
        ticks: crate::common::run::RECORDER_TICKS,
        steer: Steer::Stored,
        seed: 1,
        bot_seed: 1,
        effect: Some(crate::corpus_recorder::stocked_song_effect),
    },
    StyleCase {
        name: "recorder_beat",
        weapon: "giant_recorder",
        style: "beat",
        ticks: crate::common::run::RECORDER_TICKS,
        steer: Steer::Shared,
        seed: 1,
        bot_seed: 12,
        effect: Some(crate::corpus_recorder::beat_effect),
    },
    StyleCase {
        name: "recorder_doom_notes",
        weapon: "giant_recorder",
        style: "doom_notes",
        ticks: crate::common::run::RECORDER_TICKS,
        steer: Steer::Shared,
        seed: 2,
        bot_seed: 3,
        effect: Some(crate::corpus_recorder::doom_notes_effect),
    },
];

/// The case of `row`, built from its seeds.
pub fn generate(row: &StyleCase) -> RunDefinition {
    use crate::common::equip_run::equipment_setup;
    use crate::common::run::limited_setup;
    use crate::party_bot::PartyBot;
    use crate::run_play::{play_equipment_run_from, play_equipment_run_with};
    use crate::steer_bot::{charge_input, combo_input, counter_input, stored_input};
    use stella_rain_core::run_setup::RunSetup;
    // The bot's one-option `Style` offer takes the unlocked style, whatever the seeds.
    let setup = equipment_setup(RunSetup {
        weapon: row.weapon.into(),
        unlocked_styles: Some(vec![row.style.into()]),
        ..limited_setup(row.seed)
    });
    let bot = PartyBot::building(row.bot_seed);
    let bundled = RunContent::bundled();
    let commands = match row.steer {
        Steer::Shared => play_equipment_run_from(&setup, row.ticks, &bot),
        Steer::Combo => play_equipment_run_with(&setup, bundled, row.ticks, combo_input, &bot),
        Steer::Counter => play_equipment_run_with(&setup, bundled, row.ticks, counter_input, &bot),
        Steer::Stored => play_equipment_run_with(&setup, bundled, row.ticks, stored_input, &bot),
        Steer::Charge(level) => {
            let input = charge_input(level());
            play_equipment_run_with(&setup, bundled, row.ticks, input, &bot)
        }
    };
    (row.name, setup, None, commands)
}

/// One pick of the run: the offer's kind, the id taken and the tick it was taken at.
pub type Pick = (ExpertiseOfferKind, String, u32);

/// The tree pick `step` makes, read from `engine` before the step is applied: at an
/// `EquipAction::TreePick` the offer's option, else `None`.
pub fn read_pick(engine: &Engine, step: &Step) -> Option<Pick> {
    if let Step::Actions(actions) = step
        && let Some(EquipAction::TreePick { option }) = actions[0]
    {
        let ready = engine.snapshot().players[0]
            .tree_ready
            .clone()
            .expect("a tree pick is made at an offer");
        let id = ready.options[option as usize].as_str().to_string();
        return Some((ready.kind, id, engine.tick()));
    }
    None
}

/// Every pick of the run `replay`, re-simulated on `content`.
fn picks_of(replay: &RunReplay, content: &RunContent) -> Vec<Pick> {
    let mut engine = run_steps::start(replay, content);
    let mut picks = Vec::new();
    for step in RunSteps::of(replay).steps() {
        picks.extend(read_pick(&engine, step));
        run_steps::apply(&mut engine, step);
    }
    picks
}

/// The four picks of a style, in order: `Style`, `Upgrade` `_up_1`, `Upgrade` `_up_2`, `Capstone`
/// `_cap`.
fn picks_miss(picks: &[Pick], style: &str) -> Option<String> {
    let want = [
        (ExpertiseOfferKind::Style, style.to_string()),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_1")),
        (ExpertiseOfferKind::Upgrade, format!("{style}_up_2")),
        (ExpertiseOfferKind::Capstone, format!("{style}_cap")),
    ];
    let got: Vec<_> = picks.iter().map(|p| (p.0, p.1.clone())).collect();
    (got != want).then(|| format!("the picks are {got:?}, not {want:?}"))
}

/// The first predicate the case in `case` misses of `row`'s promise, or `None`: the weapon, the
/// one style unlocked, the run verifying and ending Running at the row's ticks, the four picks,
/// then the style's effect. Each reads the replay and the re-simulated state, never the seed.
pub fn style_case_miss(case: &Path, row: &StyleCase) -> Option<String> {
    let bytes = fs::read(case.join("run.replay")).unwrap();
    let replay = RunReplay::from_bytes(&bytes).unwrap();
    if replay.setup.weapon.as_str() != row.weapon {
        return Some(format!(
            "the weapon is {}, not {}",
            replay.setup.weapon.as_str(),
            row.weapon
        ));
    }
    let style = row.style;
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
    if v.outcome != Outcome::Running || v.ticks != row.ticks {
        return Some(format!(
            "the run ends {:?} at {}, not Running at {}",
            v.outcome, v.ticks, row.ticks
        ));
    }
    picks_miss(&picks_of(&replay, &content), style)
        .or_else(|| row.effect.and_then(|effect| effect(&replay, &content)))
}

fn case(name: &str) -> std::path::PathBuf {
    let dir = runs_dir().join(name);
    assert!(dir.is_dir(), "the case `{name}` is not in the corpus");
    dir
}

#[test]
fn the_generated_cases_are_in_the_corpus_and_checked() {
    for row in STYLE_CASES {
        let dir = case(row.name);
        let replay = RunReplay::from_bytes(&fs::read(dir.join("run.replay")).unwrap()).unwrap();
        assert_eq!(replay.ticks, row.ticks, "{}", row.name);
        // One set of hashes every 60th tick (ADR-SIM-3).
        assert_eq!(
            replay.checkpoints.len(),
            16 * (row.ticks / 60) as usize,
            "{}",
            row.name
        );
        assert_eq!(style_case_miss(&dir, row), None, "{}", row.name);
    }
}

#[test]
fn the_style_promises_separate_the_styles() {
    for row in STYLE_CASES {
        for other in STYLE_CASES
            .iter()
            .filter(|o| o.weapon == row.weapon && o.name != row.name)
        {
            let miss = style_case_miss(&case(row.name), other).expect("not this style");
            assert!(
                miss.contains("styles unlocked"),
                "{} as {}: {miss}",
                row.name,
                other.name
            );
        }
    }
}

#[test]
fn the_style_promises_refuse_another_weapon_run() {
    for (name, weapon) in [
        ("tuna_encore", "giant_tuna"),
        ("hammer_titan", "giant_hammer"),
        ("umbrella_rain_dance", "giant_umbrella"),
    ] {
        for row in STYLE_CASES {
            let miss = style_case_miss(&case(name), row).expect("no run of this weapon");
            assert!(miss.contains(row.weapon), "{miss}");
            assert!(miss.contains(weapon), "{miss}");
        }
    }
}
