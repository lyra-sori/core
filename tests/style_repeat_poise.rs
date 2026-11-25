//! The `repeat_poise` style kind (ADR-SIM-9 points 4 to 7, ADR-CONT-1 point 3): a rider on the
//! style's repeats that gives them poise damage. These tests pin its bounds, its once-per-path
//! and prerequisite rules and its wire form. Test code only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{Expertise, StyleKind};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";

fn repeat() -> Value {
    json!({ "type": "repeat", "step": ["main"], "after_ticks": 10, "repeat_pct": 50,
        "anchor": "hit_list" })
}

fn poise(n: u32) -> Value {
    json!({ "type": "repeat_poise", "poise_damage": n })
}

fn parse_at(v: &Value, sim_version: u32) -> Result<Expertise, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Expertise::parse(v.to_string().as_bytes(), versions)
}

fn file_with(own: Vec<Value>, up1: Option<Vec<Value>>) -> Value {
    let mut file: Value = crate::before::expertise_file();
    file["weapons"][0]["styles"][0]["kinds"] = json!(own);
    if let Some(kinds) = up1 {
        let level = &mut file["weapons"][0]["styles"][0]["upgrade_1"][0];
        level["effect"] = json!("none");
        level.as_object_mut().unwrap().remove("amount");
        level["kinds"] = json!(kinds);
    }
    file
}

fn issues_of(file: &Value) -> Vec<(String, String)> {
    match parse_at(file, 2) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn valid(file: &Value) {
    if let Err(e) = parse_at(file, 2) {
        panic!("expected valid, got {e:?}");
    }
}

#[test]
fn the_kind_round_trips() {
    let kind = poise(100);
    let parsed: StyleKind = serde_json::from_value(kind.clone()).expect("the kind parses");
    assert_eq!(serde_json::to_value(&parsed).unwrap(), kind);
    valid(&file_with(vec![repeat(), kind], None));
}

#[test]
fn poise_damage_is_bounded_and_required() {
    for n in [0, 1_001] {
        let issues = issues_of(&file_with(vec![repeat(), poise(n)], None));
        assert!(
            issues
                .iter()
                .any(|(p, _)| p == &format!("{K0}[1].poise_damage")),
            "{n}: {issues:?}"
        );
    }
    for n in [1, 1_000] {
        valid(&file_with(vec![repeat(), poise(n)], None));
    }
    for bad in [
        json!({ "type": "repeat_poise" }),
        json!({ "type": "repeat_poise", "poise_damage": 5, "extra": 1 }),
    ] {
        let file = file_with(vec![repeat(), bad], None);
        assert!(matches!(parse_at(&file, 2), Err(Error::Parse { .. })));
    }
}

#[test]
fn the_kind_is_named_once_per_path() {
    let file = file_with(vec![repeat(), poise(100)], Some(vec![poise(50)]));
    let issues = issues_of(&file);
    assert!(
        issues
            .iter()
            .any(|(p, m)| p == &format!("{U1}[0]") && m.contains("already deals poise")),
        "{issues:?}"
    );
    let twice = file_with(vec![repeat(), poise(100), poise(50)], None);
    assert!(
        issues_of(&twice)
            .iter()
            .any(|(p, m)| p == &format!("{K0}[2]") && m.contains("already deals poise"))
    );
}

#[test]
fn the_kind_needs_version_2() {
    match parse_at(&file_with(vec![repeat(), poise(100)], None), 1) {
        Err(Error::Invalid(issues)) => assert!(issues.iter().any(|i| i.path == K0), "{issues:?}"),
        other => panic!("{other:?}"),
    }
}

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

fn pack_issues(v: &Value) -> Vec<(String, String)> {
    match Pack::from_bytes(&serde_json::to_vec(v).unwrap()) {
        Ok(_) => Vec::new(),
        Err(PackError::File {
            file: "expertise",
            error: Error::Invalid(issues),
        }) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Err(e) => panic!("expected an expertise refusal or a load, got {e:?}"),
    }
}

#[test]
fn the_pack_needs_a_repeat_to_close() {
    let issues = pack_issues(&hammer_pack(vec![poise(100)]));
    assert!(
        issues
            .iter()
            .any(|(p, m)| p == &format!("{K0}[0]") && m.contains("nothing closes")),
        "{issues:?}"
    );
    let issues = pack_issues(&hammer_pack(vec![repeat(), poise(100)]));
    assert!(issues.is_empty(), "{issues:?}");
}
