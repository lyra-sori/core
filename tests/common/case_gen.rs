//! The per-style run cases (ADR-SIM-3, ADR-SIM-7): one row of `STYLE_CASES` a style, and
//! `generate` builds the case from it: the setup (the weapon with one style unlocked), the
//! building bot and its steering, and the commands. The seed search and the generic part of the
//! promise (weapon, locked style, Running at the ticks, the four picks) come from the row too; the
//! effect promise of a style is the row's `effect`, written by hand against the pack's numbers.

use crate::corpus::RunDefinition;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::RunReplay;

/// How a case's bot is steered.
#[derive(Clone, Copy)]
pub enum Steer {
    /// The shared run input (`run_input`).
    Shared,
    /// `steer_bot::combo_input`: combos steered to depth 5.
    Combo,
    /// `steer_bot::charge_input(level)`, the level read from the pack.
    Charge(fn() -> u8),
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
        seed: 1,
        bot_seed: 11,
        effect: Some(crate::corpus_scissors::cutting_edge_effect),
    },
    StyleCase {
        name: "scissors_twin_blades",
        weapon: "giant_scissors",
        style: "twin_blades",
        ticks: crate::common::run::SCISSORS_TICKS,
        steer: Steer::Combo,
        seed: 1,
        bot_seed: 3,
        effect: Some(crate::corpus_scissors::twin_blades_effect),
    },
    StyleCase {
        name: "scissors_cross_cut",
        weapon: "giant_scissors",
        style: "cross_cut",
        ticks: crate::common::run::SCISSORS_TICKS,
        steer: Steer::Shared,
        seed: 1,
        bot_seed: 1,
        effect: Some(crate::corpus_scissors::cross_cut_effect),
    },
];

/// The case of `row`, built from its seeds.
pub fn generate(row: &StyleCase) -> RunDefinition {
    use crate::common::equip_run::equipment_setup;
    use crate::common::run::limited_setup;
    use crate::party_bot::PartyBot;
    use crate::run_play::{play_equipment_run_from, play_equipment_run_with};
    use crate::steer_bot::{charge_input, combo_input};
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
        Steer::Charge(level) => {
            let input = charge_input(level());
            play_equipment_run_with(&setup, bundled, row.ticks, input, &bot)
        }
    };
    (row.name, setup, None, commands)
}

/// The first predicate the case in `case` misses of `row`'s promise, or `None`.
pub fn style_case_miss(case: &std::path::Path, row: &StyleCase) -> Option<String> {
    crate::corpus_scissors::scissors_miss(case, row.style)
}
