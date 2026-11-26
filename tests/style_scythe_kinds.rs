//! The Scythe's dormant style kinds (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): `status_apply`,
//! `status_tune`, the smash effects `apply_row` and `harvest`, the gauge fill `per_soul`, four
//! `giant_trigger` effects and the `counter` start, and the counter effect `harvest_on_kill`. These
//! tests pin their bounds and once-per rules; the pack guard that refuses them until their rule
//! ships is tested below the validators. Test code only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{Expertise, StyleKind};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn parse_at(v: &Value, sim_version: u32) -> Result<Expertise, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Expertise::parse(v.to_string().as_bytes(), versions)
}

/// The expertise file with the first style naming `own`, and its upgrade_1 level naming `later`.
fn file_with(own: Vec<Value>, later: Option<Vec<Value>>) -> Value {
    let mut file: Value = crate::before::expertise_file();
    file["weapons"][0]["styles"][0]["kinds"] = json!(own);
    if let Some(kinds) = later {
        let level = &mut file["weapons"][0]["styles"][0]["upgrade_1"][0];
        level["effect"] = json!("none");
        level.as_object_mut().unwrap().remove("amount");
        level["kinds"] = json!(kinds);
    }
    file
}

/// The style names `kind` alone.
fn alone(kind: Value) -> Value {
    file_with(vec![kind], None)
}

fn issues_of(file: &Value, sim_version: u32) -> Vec<(String, String)> {
    match parse_at(file, sim_version) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn valid(file: &Value) {
    let issues = issues_of(file, 2);
    assert!(issues.is_empty(), "expected valid, got {issues:?}");
}

fn refused_at(file: &Value, path: &str, word: &str) {
    let issues = issues_of(file, 2);
    assert!(
        issues.iter().any(|(p, m)| p == path && m.contains(word)),
        "{path} {word}: {issues:?}"
    );
}

fn parse_error(file: &Value) {
    assert!(
        matches!(parse_at(file, 2), Err(Error::Parse { .. })),
        "expected a parse error"
    );
}

fn apply() -> Value {
    json!({ "type": "status_apply", "row": "infection", "on": "smash_hit", "steps": "smashes",
        "stacks": 1 })
}

fn tune() -> Value {
    json!({ "type": "status_tune", "row": "infection", "spread_count": 3,
        "vulnerable_pct": true, "burst_soul": 5 })
}

fn trigger(effects: Vec<Value>) -> Value {
    json!({ "type": "giant_trigger", "ticks": 600, "effects": effects })
}

fn counter(effects: Vec<Value>) -> Value {
    json!({ "type": "counter_bonus", "window_ticks": 30, "effects": effects })
}

fn with(mut v: Value, key: &str, value: Value) -> Value {
    v[key] = value;
    v
}

/// Every example of the plan parses and writes back the same JSON; unset optionals are absent.
#[test]
fn the_kinds_round_trip() {
    let all = [
        apply(),
        json!({ "type": "status_apply", "row": "infection", "on": "counter", "stacks": 2 }),
        tune(),
        json!({ "type": "status_tune", "row": "infection", "stack_cap": 4, "ticks_pct": 150,
            "burst_pct": 80, "pulse": true }),
        json!({ "type": "smash_effect", "effect": { "type": "apply_row", "row": "lull",
            "stacks": 1 } }),
        json!({ "type": "smash_effect", "effect": { "type": "harvest" } }),
        json!({ "type": "gauge", "max": 100, "per_soul": 5, "step_cap": 20,
            "spend": { "type": "full_smash",
                       "attack": { "preset": { "id": "slash", "args": [] } } } }),
        json!({ "type": "giant_trigger", "ticks": 600, "start": "counter", "effects": [
            { "type": "speed_pct", "pct": 20 },
            { "type": "harvest_extend", "ticks": 12, "max_ticks": 300 },
            { "type": "rally", "add_pct": 50, "ticks": 180, "regain_pct": 100 },
            { "type": "soul_heal_pct", "pct": 150 } ] }),
        counter(vec![json!({ "type": "harvest_on_kill" })]),
    ];
    for kind in all {
        let parsed: StyleKind = serde_json::from_value(kind.clone()).expect("the kind parses");
        assert_eq!(serde_json::to_value(&parsed).unwrap(), kind);
    }
    // An unset optional, a false flag and a zero fill are absent keys.
    let parsed: StyleKind = serde_json::from_value(
        json!({ "type": "status_tune", "row": "x1", "pulse": false, "stack_cap": 2 }),
    )
    .unwrap();
    let written = serde_json::to_value(&parsed).unwrap();
    assert!(written.get("pulse").is_none(), "{written}");
    let parsed: StyleKind = serde_json::from_value(gauge()).unwrap();
    assert!(
        serde_json::to_value(&parsed)
            .unwrap()
            .get("per_soul")
            .is_none()
    );
    let parsed: StyleKind =
        serde_json::from_value(trigger(vec![json!({ "type": "super_armour" })])).unwrap();
    assert!(
        serde_json::to_value(&parsed)
            .unwrap()
            .get("start")
            .is_none()
    );
}

/// The schema names each new bound.
#[test]
fn the_schema_names_the_bounds() {
    let schema = serde_json::to_string(&schemars::schema_for!(
        stella_rain_core::expertise::ExpertiseFile
    ))
    .unwrap();
    for needle in [
        "status_apply",
        "status_tune",
        "apply_row",
        "harvest_extend",
        "soul_heal_pct",
        "harvest_on_kill",
        "per_soul",
    ] {
        assert!(schema.contains(needle), "{needle} missing from the schema");
    }
}

#[test]
fn status_apply_is_bounded() {
    let at = format!("{K0}[0]");
    valid(&alone(apply()));
    for stacks in [1, 10] {
        valid(&alone(with(apply(), "stacks", json!(stacks))));
    }
    for stacks in [0, 11] {
        refused_at(
            &alone(with(apply(), "stacks", json!(stacks))),
            &format!("{at}.stacks"),
            "between 1 and 10",
        );
    }
    refused_at(
        &alone(with(apply(), "row", json!("Bad Id"))),
        &format!("{at}.row"),
        "",
    );
    let counter_steps = json!({ "type": "status_apply", "row": "infection", "on": "counter",
        "steps": "smashes", "stacks": 1 });
    refused_at(&alone(counter_steps), &format!("{at}.steps"), "one step");
    let normal_smashes = with(
        with(apply(), "on", json!("normal_hit")),
        "steps",
        json!("smashes"),
    );
    refused_at(
        &alone(normal_smashes),
        &format!("{at}.steps"),
        "selects no hit",
    );
    parse_error(&alone(with(apply(), "on", json!("sometimes"))));
    parse_error(&alone(with(apply(), "extra", json!(1))));
    assert!(
        issues_of(&alone(apply()), 1)
            .iter()
            .any(|(_, m)| m.contains("sim_version 2")),
        "needs sim_version 2"
    );
}

#[test]
fn status_apply_is_once_per_row_and_hit_and_at_most_four() {
    let dup = file_with(vec![apply(), apply()], None);
    refused_at(&dup, &format!("{K0}[1]"), "already applies");
    let five: Vec<Value> = (0..5)
        .map(|i| with(apply(), "row", json!(format!("row_{i}"))))
        .collect();
    let issues = issues_of(&file_with(five, None), 2);
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("already applies") || m.contains("at most 4")),
        "{issues:?}"
    );
    let four: Vec<Value> = (0..4)
        .map(|i| with(apply(), "row", json!(format!("row_{i}"))))
        .collect();
    valid(&file_with(four, None));
}

#[test]
fn status_tune_is_bounded() {
    let at = format!("{K0}[0]");
    let only_row = json!({ "type": "status_tune", "row": "infection" });
    refused_at(&alone(only_row), &at, "tunes nothing");
    for (key, lo, hi) in [
        ("spread_count", 1, 4),
        ("stack_cap", 1, 10),
        ("ticks_pct", 1, 1000),
        ("burst_pct", 1, 1000),
        ("burst_soul", 2, 32),
    ] {
        let one = |n: u32| json!({ "type": "status_tune", "row": "infection", key: n });
        valid(&alone(one(lo)));
        valid(&alone(one(hi)));
        refused_at(&alone(one(lo - 1)), &format!("{at}.{key}"), "");
        refused_at(&alone(one(hi + 1)), &format!("{at}.{key}"), "");
    }
    refused_at(
        &file_with(vec![tune(), tune()], None),
        &format!("{K0}[1]"),
        "already",
    );
    valid(&file_with(
        vec![tune()],
        Some(vec![
            json!({ "type": "status_tune", "row": "infection", "pulse": true }),
        ]),
    ));
    let _ = U1;
}

#[test]
fn the_smash_effects_are_bounded() {
    let at = format!("{K0}[0].effect");
    let apply_row = |stacks: u32| {
        json!({ "type": "smash_effect", "effect": { "type": "apply_row", "row": "lull",
            "stacks": stacks } })
    };
    valid(&alone(apply_row(1)));
    valid(&alone(apply_row(10)));
    for stacks in [0, 11] {
        refused_at(
            &alone(apply_row(stacks)),
            &format!("{at}.stacks"),
            "between 1 and 10",
        );
    }
    valid(&alone(
        json!({ "type": "smash_effect", "effect": { "type": "harvest" } }),
    ));
    parse_error(&alone(
        json!({ "type": "smash_effect", "effect": { "type": "harvest", "x": 1 } }),
    ));
    refused_at(
        &file_with(
            vec![
                json!({ "type": "smash_effect", "effect": { "type": "harvest" } }),
                apply_row(1),
            ],
            None,
        ),
        &format!("{K0}[1]"),
        "already sets the smash effect",
    );
}

#[test]
fn per_soul_is_held_to_the_bar() {
    let with_soul = |n: u32| {
        let mut g = gauge();
        g["per_soul"] = json!(n);
        g
    };
    valid(&alone(with_soul(0)));
    valid(&alone(with_soul(100)));
    refused_at(&alone(with_soul(101)), &format!("{K0}[0].per_soul"), "");
}

#[test]
fn the_trigger_additions_are_bounded() {
    let at = format!("{K0}[0].effects[0]");
    let one = |e: Value| alone(trigger(vec![e]));
    for (effect, key, good, bad) in [
        (
            json!({ "type": "speed_pct", "pct": 1 }),
            "pct",
            [1, 800],
            [0, 801],
        ),
        (
            json!({ "type": "soul_heal_pct", "pct": 1 }),
            "pct",
            [101, 1000],
            [100, 1001],
        ),
    ] {
        for g in good {
            valid(&one(with(effect.clone(), key, json!(g))));
        }
        for b in bad {
            refused_at(
                &one(with(effect.clone(), key, json!(b))),
                &format!("{at}.{key}"),
                "",
            );
        }
    }
    let extend = |ticks: u32, max_ticks: u32| {
        one(json!({ "type": "harvest_extend", "ticks": ticks, "max_ticks": max_ticks }))
    };
    valid(&extend(1, 300));
    valid(&extend(12, 12));
    refused_at(&extend(0, 300), &format!("{at}.ticks"), "");
    refused_at(&extend(301, 301), &format!("{at}.ticks"), "");
    refused_at(&extend(12, 301), &format!("{at}.max_ticks"), "");
    refused_at(&extend(13, 12), &format!("{at}.ticks"), "max_ticks");
    let rally = |add: u32, ticks: u32, regain: u32| {
        one(json!({ "type": "rally", "add_pct": add, "ticks": ticks, "regain_pct": regain }))
    };
    valid(&rally(1, 1, 1));
    valid(&rally(100, 600, 1000));
    refused_at(&rally(0, 180, 100), &format!("{at}.add_pct"), "");
    refused_at(&rally(101, 180, 100), &format!("{at}.add_pct"), "");
    refused_at(&rally(50, 0, 100), &format!("{at}.ticks"), "");
    refused_at(&rally(50, 601, 100), &format!("{at}.ticks"), "");
    refused_at(&rally(50, 180, 0), &format!("{at}.regain_pct"), "");
    refused_at(&rally(50, 180, 1001), &format!("{at}.regain_pct"), "");
}

#[test]
fn the_trigger_names_each_effect_once_and_never_panics() {
    let all = [
        json!({ "type": "range_pct", "pct": 10 }),
        json!({ "type": "smash_pct", "pct": 10 }),
        json!({ "type": "super_armour" }),
        json!({ "type": "rally_pct", "pct": 150 }),
        json!({ "type": "hold_move_pct", "pct": 50 }),
        json!({ "type": "end_ring" }),
        json!({ "type": "speed_pct", "pct": 20 }),
        json!({ "type": "harvest_extend", "ticks": 12, "max_ticks": 300 }),
        json!({ "type": "rally", "add_pct": 50, "ticks": 180, "regain_pct": 100 }),
        json!({ "type": "soul_heal_pct", "pct": 150 }),
    ];
    // Every pair of effects is read without an out-of-range index.
    for a in &all {
        for b in &all {
            let _ = issues_of(&alone(trigger(vec![a.clone(), b.clone()])), 2);
        }
    }
    refused_at(
        &alone(trigger(vec![all[6].clone(), all[6].clone()])),
        &format!("{K0}[0].effects[1]"),
        "already names this effect",
    );
    // The budget is a design bound: six effects pass, a seventh is refused.
    let six = vec![
        all[0].clone(),
        all[1].clone(),
        all[2].clone(),
        all[6].clone(),
        all[7].clone(),
        all[9].clone(),
    ];
    valid(&alone(trigger(six.clone())));
    let mut seven = six;
    seven.push(all[8].clone());
    refused_at(
        &alone(trigger(seven)),
        &format!("{K0}[0].effects"),
        "1 to 6 effects",
    );
    refused_at(
        &alone(trigger(vec![all[3].clone(), all[8].clone()])),
        &format!("{K0}[0]"),
        "rally",
    );
}

#[test]
fn the_trigger_start_is_the_paths() {
    let counter_start = with(
        trigger(vec![json!({ "type": "super_armour" })]),
        "start",
        json!("counter"),
    );
    valid(&alone(counter_start.clone()));
    let later_same =
        json!({ "type": "giant_trigger", "ticks": 700, "start": "counter", "effects": [] });
    valid(&file_with(
        vec![counter_start.clone()],
        Some(vec![later_same]),
    ));
    let later_other =
        json!({ "type": "giant_trigger", "ticks": 700, "start": "full_gauge", "effects": [] });
    refused_at(
        &file_with(vec![counter_start.clone()], Some(vec![later_other])),
        &format!("{U1}[0].start"),
        "starts from a counter",
    );
    let ticks_only = json!({ "type": "giant_trigger", "ticks": 700, "effects": [] });
    valid(&file_with(vec![counter_start], Some(vec![ticks_only])));
}

#[test]
fn harvest_on_kill_joins_every_counter_effect() {
    let older = [
        json!({ "type": "damage_pct", "pct": 10 }),
        json!({ "type": "stagger_pct", "pct": 150 }),
        json!({ "type": "stun_ticks", "ticks": 30 }),
        json!({ "type": "advance", "distance": 512 }),
        json!({ "type": "refund_evade" }),
        json!({ "type": "gauge_fill_pct", "pct": 5 }),
        json!({ "type": "pull_round", "radius_px": 64, "ticks": 20 }),
        json!({ "type": "fill_size_stacks" }),
        json!({ "type": "clear_bullets", "radius_px": 64 }),
        json!({ "type": "fire_runes" }),
    ];
    let harvest = json!({ "type": "harvest_on_kill" });
    for e in &older {
        let _ = issues_of(&alone(counter(vec![e.clone(), harvest.clone()])), 2);
    }
    valid(&alone(counter(vec![harvest.clone()])));
    refused_at(
        &alone(counter(vec![harvest.clone(), harvest.clone()])),
        &format!("{K0}[0].effects[1]"),
        "already names this effect",
    );
    // Eleven effects are refused for the length alone.
    let mut eleven = older.to_vec();
    eleven.push(harvest);
    let issues = issues_of(&alone(counter(eleven)), 2);
    assert!(
        issues
            .iter()
            .any(|(p, m)| p == &format!("{K0}[0].effects") && m.contains("10 effects")),
        "{issues:?}"
    );
}
