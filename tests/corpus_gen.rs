//! The per-style case generator (`tests/common/case_gen.rs`) rebuilds the blessed Scissors cases
//! byte for byte: the replay and `case.json` it records from a table row are the files in
//! `tests/corpus/current/runs/`.

use crate::common::case_gen::{STYLE_CASES, Steer, StyleCase, generate, style_case_miss};
use crate::common::run::SCISSORS_TICKS;
use crate::corpus::{equipment_run_definition, runs_dir};
use crate::corpus_seeds::write_candidate;
use std::fs;
use std::path::PathBuf;

fn scratch(test: &str) -> PathBuf {
    let tree = crate::data_root::target_dir().join("corpus-gen").join(test);
    let _ = fs::remove_dir_all(&tree);
    fs::create_dir_all(&tree).unwrap();
    tree
}

/// `row` recorded into `tree` as the bless writes it, compared with the blessed `file`.
fn same_as_blessed(tree: &std::path::Path, row: &StyleCase, file: &str) -> bool {
    let dir = write_candidate(tree, &generate(row));
    fs::read(dir.join(file)).unwrap() == fs::read(runs_dir().join(row.name).join(file)).unwrap()
}

#[test]
fn the_generator_reproduces_the_blessed_scissors_replays() {
    let tree = scratch("replays");
    for row in STYLE_CASES {
        assert!(same_as_blessed(&tree, row, "run.replay"), "{}", row.name);
    }
}

#[test]
fn the_generator_reproduces_the_blessed_case_json() {
    let tree = scratch("case_json");
    for row in STYLE_CASES {
        assert!(same_as_blessed(&tree, row, "case.json"), "{}", row.name);
    }
}

#[test]
fn the_generated_definitions_equal_the_hand_arm() {
    for row in STYLE_CASES {
        let by_hand = equipment_run_definition(row.name, row.seed, row.bot_seed);
        let generated = generate(row);
        assert_eq!(generated.0, by_hand.0, "{} name", row.name);
        assert_eq!(generated.1, by_hand.1, "{} setup", row.name);
        assert_eq!(generated.2, by_hand.2, "{} pack", row.name);
        assert_eq!(generated.3, by_hand.3, "{} commands", row.name);
    }
}

#[test]
fn every_generated_case_keeps_its_promise() {
    for row in STYLE_CASES {
        assert_eq!(
            style_case_miss(&runs_dir().join(row.name), row),
            None,
            "{}",
            row.name
        );
    }
}

#[test]
fn the_style_table_names_each_blessed_scissors_case_once() {
    let mut names: Vec<&str> = STYLE_CASES.iter().map(|r| r.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), STYLE_CASES.len(), "a name twice");
    let mut dirs: Vec<String> = fs::read_dir(runs_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with("scissors_"))
        .collect();
    dirs.sort();
    assert_eq!(names, dirs);
    let file: serde_json::Value =
        serde_json::from_slice(crate::common::bundled_file("expertise")).unwrap();
    for row in STYLE_CASES {
        let weapon = file["weapons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["weapon"] == row.weapon)
            .unwrap_or_else(|| panic!("{} is not in the pack's weapons", row.weapon));
        assert!(
            weapon["styles"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["id"] == row.style),
            "{} has no style {}",
            row.weapon,
            row.style
        );
        assert_eq!(row.ticks, SCISSORS_TICKS, "{}", row.name);
    }
}

#[test]
fn a_hand_setup_difference_is_a_byte_difference() {
    let tree = scratch("differences");
    let twin = STYLE_CASES
        .iter()
        .find(|r| r.name == "scissors_twin_blades")
        .unwrap();
    let other_bot = StyleCase {
        bot_seed: twin.bot_seed + 1,
        ..*twin
    };
    let shared = StyleCase {
        steer: Steer::Shared,
        ..*twin
    };
    for (what, row) in [("bot seed", other_bot), ("steering", shared)] {
        assert!(!same_as_blessed(&tree, &row, "run.replay"), "{what}");
    }
}
