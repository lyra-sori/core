//! The style kind `smash_damage_pct` (ADR-SIM-9, ADR-SVC-1, ADR-SIM-5): bounded, once per style
//! path, `sim_version` 2 only, viewed, and needing no rule of the pack. Test code only: the
//! numbers are test values, not content.

use serde_json::{Value, json};
use stella_rain_core::expertise::Expertise;
use stella_rain_core::limits::MAX_PCT;
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

const K0: &str = "$.weapons[0].styles[0].kinds";

fn smash(pct: u32) -> Value {
    json!({ "type": "smash_damage_pct", "pct": pct })
}

fn parse_at(v: &Value, sim_version: u32) -> Result<Expertise, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Expertise::parse(v.to_string().as_bytes(), versions)
}

fn own(kinds: Vec<Value>) -> Value {
    let mut file: Value = crate::before::expertise_file();
    file["weapons"][0]["styles"][0]["kinds"] = json!(kinds);
    file
}

fn issues_of(file: &Value, sim_version: u32) -> Vec<(String, String)> {
    match parse_at(file, sim_version) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn refused_at(file: &Value, sim_version: u32, path: &str, word: &str) {
    let issues = issues_of(file, sim_version);
    assert!(
        issues.iter().any(|(p, m)| p == path && m.contains(word)),
        "{path} {word}: {issues:?}"
    );
}

#[test]
fn the_kind_parses_and_round_trips() {
    let ex = parse_at(&own(vec![smash(6)]), 2).expect("valid");
    let kinds = &ex.weapons()[0].styles[0].kinds;
    assert_eq!(kinds.len(), 1);
    assert_eq!(serde_json::to_value(&kinds[0]).unwrap(), smash(6));
    let plain =
        serde_json::to_string(&parse_at(&own(vec![]), 2).unwrap().weapons()[0].styles[0]).unwrap();
    assert!(!plain.contains("smash_damage_pct"));
}

#[test]
fn the_percent_is_one_to_the_cap() {
    for pct in [1, 6, 100, MAX_PCT] {
        assert!(issues_of(&own(vec![smash(pct)]), 2).is_empty(), "{pct}");
    }
    for pct in [0, MAX_PCT + 1] {
        refused_at(&own(vec![smash(pct)]), 2, &format!("{K0}[0].pct"), "1 to");
    }
}

#[test]
fn an_unknown_key_and_a_missing_percent_are_parse_errors() {
    for bad in [
        json!({ "type": "smash_damage_pct", "pct": 6, "extra": 1 }),
        json!({ "type": "smash_damage_pct" }),
    ] {
        assert!(
            matches!(parse_at(&own(vec![bad]), 2), Err(Error::Parse { .. })),
            "a parse error"
        );
    }
}

#[test]
fn a_second_kind_in_one_path_is_refused() {
    refused_at(
        &own(vec![smash(6), smash(7)]),
        2,
        &format!("{K0}[1]"),
        "the style already sets the smash damage",
    );
    let mut file = own(vec![smash(6)]);
    let level = &mut file["weapons"][0]["styles"][0]["upgrade_1"][0];
    level["effect"] = json!("none");
    level.as_object_mut().unwrap().remove("amount");
    level["kinds"] = json!([smash(7)]);
    let issues = issues_of(&file, 2);
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("the style already sets the smash damage")),
        "{issues:?}"
    );
}

#[test]
fn the_kind_is_version_2_only() {
    refused_at(&own(vec![smash(6)]), 1, K0, "");
    assert!(issues_of(&own(vec![smash(6)]), 2).is_empty());
}

#[test]
fn the_kind_counts_against_the_level_cap() {
    // Five different kinds: the cap is the only thing wrong with the level.
    let five = vec![
        smash(6),
        json!({ "type": "down_bonus_pct", "pct": 50 }),
        json!({ "type": "knockdown_steps", "steps": [["main", "smash"]] }),
        json!({ "type": "area_bonus", "ticks_pct": 10 }),
        json!({ "type": "encore", "step": ["main", "smash"], "skip_presses": 1, "ticks": 60,
                "speed_pct": 10, "wave_presses": 1 }),
    ];
    let issues = issues_of(&own(five.clone()), 2);
    assert!(
        issues.iter().any(|(p, _)| p == K0),
        "five kinds name a level cap issue at {K0}: {issues:?}"
    );
    assert!(
        issues_of(&own(five[..4].to_vec()), 2)
            .iter()
            .all(|(p, _)| p != K0)
    );
}

#[test]
fn the_tree_ready_view_carries_the_kind() {
    let mut file: Value = crate::before::expertise_file();
    file["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    for w in file["weapons"].as_array_mut().unwrap() {
        if w["weapon"] != "giant_hammer" {
            continue;
        }
        w["base"] = json!([]);
        for s in w["styles"].as_array_mut().unwrap() {
            s["stats"] = json!([]);
        }
        w["styles"][0]["kinds"] = json!([smash(6)]);
    }
    let ex = Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("valid");
    let e = crate::style_grants::build(ex);
    let snap = e.snapshot();
    let ready =
        serde_json::to_value(snap.players[0].tree_ready.as_ref().expect("a point")).unwrap();
    assert_eq!(ready["kinds"][0], json!([smash(6)]));
}
