//! The style kind `smash_damage_pct` (ADR-SIM-9, ADR-SVC-1, ADR-SIM-5): bounded, once per style
//! path, `sim_version` 2 only, viewed, and needing no rule of the pack. Test code only: the
//! numbers are test values, not content.

use serde_json::{Value, json};
use stella_rain_core::expertise::Expertise;
use stella_rain_core::limits::MAX_PCT;
use stella_rain_core::pack::{Pack, PackError};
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

/// The bundled pack with the Hammer's first style naming `kinds` and no upgrade naming any.
fn hammer_pack(kinds: Vec<Value>) -> Value {
    let mut v: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_hammer")
        .expect("the Hammer's expertise");
    w["styles"][0]["kinds"] = json!(kinds);
    for field in ["upgrade_1", "upgrade_2", "capstone"] {
        let level = &mut w["styles"][0][field][0];
        level["effect"] = json!("attack_pct");
        level["amount"] = json!(10);
        level["kinds"] = json!([]);
    }
    v
}

/// The pack with the rules naming no `down_ticks` (and none of the keys that need it).
fn without_down_ticks(mut v: Value) -> Value {
    let rules = v["rules"].as_object_mut().unwrap();
    rules.remove("down_ticks");
    rules.remove("down_bonus_pct");
    for table in ["vulnerable_pcts", "stagger_values"] {
        rules[table].as_object_mut().unwrap().remove("knockdown");
    }
    v
}

/// The issues of the Hammer's expertise rows: the bundled Tuna names down kinds that carry their
/// own refusal once the rules lose `down_ticks`, and those are not what this test reads.
fn hammer_issues(v: &Value) -> Vec<(String, String)> {
    let at = v["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_hammer")
        .expect("the Hammer's expertise");
    let prefix = format!("$.weapons[{at}].");
    match Pack::from_bytes(&serde_json::to_vec(v).unwrap()) {
        Ok(_) => Vec::new(),
        Err(PackError::File {
            file: "expertise",
            error: Error::Invalid(issues),
        }) => issues
            .into_iter()
            .map(|i| (i.path, i.message))
            .filter(|(p, _)| p.starts_with(&prefix))
            .collect(),
        Err(e) => panic!("expected an expertise refusal or a load, got {e:?}"),
    }
}

#[test]
fn the_kind_needs_no_rule_of_the_pack() {
    // The control: a down kind on the same style is refused without `down_ticks`.
    let control = without_down_ticks(hammer_pack(vec![
        json!({ "type": "down_bonus_pct", "pct": 50 }),
    ]));
    assert!(
        hammer_issues(&control)
            .iter()
            .any(|(_, m)| m.contains("down_ticks")),
        "{:?}",
        hammer_issues(&control)
    );
    // The smash percent is accepted with the rules naming none of the down keys.
    let pack = without_down_ticks(hammer_pack(vec![smash(6)]));
    assert_eq!(hammer_issues(&pack), []);
    assert!(pack["rules"].get("down_ticks").is_none());
}

const LEVELS: [&str; 4] = ["kinds", "upgrade_1", "upgrade_2", "capstone"];

/// The style's four levels: those in `named` name the kind, the rest name nothing.
fn naming(named: &[usize]) -> Value {
    let mut file: Value = crate::before::expertise_file();
    let style = &mut file["weapons"][0]["styles"][0];
    for (i, field) in LEVELS.iter().enumerate() {
        let kinds = if named.contains(&i) {
            json!([smash(6 + u32::try_from(i).unwrap())])
        } else {
            json!([])
        };
        if i == 0 {
            style["kinds"] = kinds;
            continue;
        }
        let level = &mut style[field][0];
        if named.contains(&i) {
            level["effect"] = json!("none");
            level.as_object_mut().unwrap().remove("amount");
        } else {
            level["effect"] = json!("attack_pct");
            level["amount"] = json!(10);
        }
        level["kinds"] = kinds;
    }
    file
}

/// The path of the kind a level names.
fn path_of(level: usize) -> String {
    match level {
        0 => format!("{K0}[0]"),
        i => format!("$.weapons[0].styles[0].{}[0].kinds[0]", LEVELS[i]),
    }
}

const TWICE: &str = "the style already sets the smash damage";

#[test]
fn one_level_alone_may_name_it() {
    assert_eq!(issues_of(&naming(&[]), 2), []);
    for level in 0..4 {
        assert_eq!(issues_of(&naming(&[level]), 2), [], "level {level}");
    }
}

#[test]
fn any_two_levels_of_a_path_are_refused_at_the_later_one() {
    for (first, later) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
        assert_eq!(
            issues_of(&naming(&[first, later]), 2),
            [(path_of(later), TWICE.to_string())],
            "levels {first} and {later}"
        );
    }
}

#[test]
fn every_level_after_the_first_naming_is_refused() {
    let want: Vec<(String, String)> = (1..4).map(|l| (path_of(l), TWICE.to_string())).collect();
    assert_eq!(issues_of(&naming(&[0, 1, 2, 3]), 2), want);
}

#[test]
fn another_style_of_the_weapon_names_its_own() {
    let mut file = naming(&[0]);
    file["weapons"][0]["styles"][1]["kinds"] = json!([smash(9)]);
    assert_eq!(issues_of(&file, 2), []);
}
