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
    let schema = serde_json::to_value(schemars::schema_for!(
        stella_rain_core::expertise::ExpertiseFile
    ))
    .unwrap();
    // The properties of the variant or kind tagged `tag`, wherever the schema holds it.
    fn props<'a>(v: &'a Value, tag: &str) -> Option<&'a Value> {
        match v {
            Value::Object(m) => {
                if let Some(p) = m.get("properties") {
                    if p["type"]["const"] == tag {
                        return Some(p);
                    }
                }
                m.values().find_map(|x| props(x, tag))
            }
            Value::Array(a) => a.iter().find_map(|x| props(x, tag)),
            _ => None,
        }
    }
    // (tag, field, minimum, maximum): `None` where the schema names no such side.
    let bounds: [(&str, &str, Option<u64>, Option<u64>); 17] = [
        ("status_apply", "stacks", None, Some(10)),
        ("status_tune", "stack_cap", None, Some(10)),
        ("status_tune", "ticks_pct", None, Some(1000)),
        ("status_tune", "spread_count", None, Some(4)),
        ("status_tune", "burst_pct", None, Some(1000)),
        ("status_tune", "burst_soul", None, Some(32)),
        ("apply_row", "stacks", None, Some(10)),
        ("speed_pct", "pct", Some(1), Some(800)),
        ("harvest_extend", "ticks", Some(1), Some(300)),
        ("harvest_extend", "max_ticks", Some(1), Some(300)),
        ("rally", "add_pct", Some(1), Some(100)),
        ("rally", "ticks", Some(1), Some(600)),
        ("rally", "regain_pct", Some(1), Some(1000)),
        ("soul_heal_pct", "pct", Some(101), Some(1000)),
        ("status_apply", "row", None, None),
        ("status_tune", "row", None, None),
        ("harvest_on_kill", "type", None, None),
    ];
    for (tag, field, min, max) in bounds {
        let p = props(&schema, tag).unwrap_or_else(|| panic!("{tag} missing from the schema"));
        let f = &p[field];
        assert!(f.is_object(), "{tag}.{field} missing from the schema");
        if let Some(min) = min {
            assert_eq!(f["minimum"], min, "{tag}.{field} minimum");
        }
        if let Some(max) = max {
            assert_eq!(f["maximum"], max, "{tag}.{field} maximum");
        }
    }
    // The gauge's fill and the trigger's start are named too.
    let text = schema.to_string();
    for needle in ["per_soul", "counter", "full_gauge"] {
        assert!(text.contains(needle), "{needle} missing from the schema");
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
            "1 to 10",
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
    // A fifth, on a later level, is refused for the cap itself, not for a repeated row.
    let four: Vec<Value> = (0..4)
        .map(|i| with(apply(), "row", json!(format!("row_{i}"))))
        .collect();
    let fifth = vec![with(apply(), "row", json!("row_4"))];
    let capped = file_with(four, Some(fifth));
    refused_at(&capped, &format!("{U1}[0]"), "at most 4 status_apply kinds");
    let issues = issues_of(&capped, 2);
    assert!(
        !issues.iter().any(|(_, m)| m.contains("already applies")),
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
    // Each older effect beside `harvest_on_kill` is read without an out-of-range index and valid.
    for e in &older {
        valid(&alone(counter(vec![e.clone(), harvest.clone()])));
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
    assert_eq!(issues.len(), 1, "the length is the only issue: {issues:?}");
    assert!(
        issues[0].0 == format!("{K0}[0].effects") && issues[0].1.contains("10 effects"),
        "{issues:?}"
    );
}

// ---- The pack check: the dormant guard, the row cross-checks, the start-aware trigger ----

use stella_rain_core::expertise::DormantName;
use stella_rain_core::pack::{Pack, PackError};

/// The pack with the Giant Recorder's content switched off: no smash row on its tree and no kinds
/// on its styles' levels, so a test that builds its own statuses table does not meet the `mark`
/// and `sleep` rows it names.
fn without_the_recorders_rows(v: &mut Value) {
    for w in v["weapons"]["weapons"].as_array_mut().unwrap() {
        if w["id"] == "giant_recorder" {
            for t in w["trees"].as_array_mut().unwrap() {
                t["weapon"].as_object_mut().unwrap().remove("smash");
            }
        }
    }
    for w in v["expertise"]["weapons"].as_array_mut().unwrap() {
        if w["weapon"] == "giant_recorder" {
            for style in w["styles"].as_array_mut().unwrap() {
                style["effect"] = json!("attack_pct");
                style["amount"] = json!(10);
                style["kinds"] = json!([]);
                for field in ["upgrade_1", "upgrade_2", "capstone"] {
                    let level = &mut style[field][0];
                    level["effect"] = json!("attack_pct");
                    level["amount"] = json!(10);
                    level["kinds"] = json!([]);
                }
            }
        }
    }
}

/// The Hammer's style (index 0) naming `kinds` alone, every upgrade level naming none.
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

/// The same pack with the eight built-in statuses rows and then `infection`, holding every field a
/// tune reads, and `plain`: any content row the bundled pack holds is dropped first.
fn with_infection(mut v: Value) -> Value {
    without_the_recorders_rows(&mut v);
    v["statuses"]["rows"].as_array_mut().unwrap().truncate(8);
    v["statuses"]["rows"].as_array_mut().unwrap().push(json!({
        "id": "infection", "targets": ["regular"], "stack_cap": 5, "ticks": 600,
        "on_death": {
            "burst": { "radius": 64, "damage_pct": 100 },
            "spread": { "count": 2, "radius": 64, "stacks": 1 } },
        "vulnerable_pct": 120,
        "pulse": { "every_ticks": 60, "damage_pct": 10, "targets": ["regular"] },
    }));
    v["statuses"]["rows"].as_array_mut().unwrap().push(json!({
        "id": "plain", "targets": ["regular"], "stack_cap": 5, "ticks": 600 }));
    v
}

fn issues_in(v: &Value, file: &str) -> Vec<(String, String)> {
    match Pack::from_bytes(&serde_json::to_vec(v).unwrap()) {
        Ok(_) => Vec::new(),
        Err(PackError::File {
            file: f,
            error: Error::Invalid(issues),
        }) if f == file => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Err(e) => panic!("expected a {file} refusal or a load, got {e:?}"),
    }
}

fn pack_has(v: &Value, path: &str, word: &str) {
    let issues = issues_in(v, "expertise");
    assert!(
        issues.iter().any(|(p, m)| p == path && m.contains(word)),
        "{path} {word}: {issues:?}"
    );
}

fn pack_lacks(v: &Value, word: &str) {
    let issues = issues_in(v, "expertise");
    assert!(
        !issues.iter().any(|(_, m)| m.contains(word)),
        "{word}: {issues:?}"
    );
}

fn smash_effect(effect: Value) -> Value {
    json!({ "type": "smash_effect", "effect": effect })
}

#[test]
fn only_the_shipped_names_are_shipped_and_every_name_is_listed_once() {
    assert_eq!(DormantName::ALL.len(), 43);
    for (i, a) in DormantName::ALL.iter().enumerate() {
        // The harvest soul, the status row engine with its death bursts, the reaper form and the
        // shared beat and the stored finisher have shipped.
        let ships = matches!(
            a.tag(),
            "status_apply"
                | "status_tune"
                | "smash_effect.apply_row"
                | "smash_effect.harvest"
                | "gauge.per_soul"
                | "beat"
                | "accent"
                | "accent.spin"
                | "stored_finisher"
                | "stored_finisher.counter_lull"
                | "stored_finisher.with_full_gauge"
                | "combo_tempo_pct.on_beat_only"
                | "giant_trigger.speed_pct"
                | "giant_trigger.harvest_extend"
                | "giant_trigger.rally"
                | "giant_trigger.soul_heal_pct"
                | "giant_trigger.start_counter"
                | "counter_bonus.harvest_on_kill"
                | "stagger_values.sleep"
                | "segment_burst"
                | "mark_cap"
                | "mark_spread"
                | "weapon.songs"
                | "gauge.per_song"
                | "beat.song_ticks"
                | "beat.song_below"
                | "weapon.ride"
                | "ride"
                | "aura_cooldown_pct"
                | "drag"
                | "repeat.min_carried"
                | "reaction_force"
                | "reaction_pct"
                | "reaction_stagger_pct"
                | "reaction_poise"
                | "weapon.element_cycle"
                | "element_of"
                | "smash_repeat.element"
                | "gauge.per_reaction"
                | "spirit.gauge_fill_pct"
                | "crescendo"
                | "smash_linger"
        );
        assert_eq!(
            a.shipped(),
            ships,
            "{}: flip its expected entry here when its rule ships",
            a.tag()
        );
        for b in &DormantName::ALL[i + 1..] {
            assert_ne!(a.tag(), b.tag());
        }
    }
    let tags: Vec<_> = DormantName::ALL.iter().map(|n| n.tag()).collect();
    assert_eq!(
        tags,
        [
            "status_apply",
            "status_tune",
            "beat",
            "accent",
            "stored_finisher",
            "combo_tempo_pct.on_beat_only",
            "weapon.songs",
            "gauge.per_song",
            "mark_cap",
            "mark_spread",
            "stagger_values.sleep",
            "smash_effect.harvest",
            "smash_effect.apply_row",
            "gauge.per_soul",
            "giant_trigger.speed_pct",
            "giant_trigger.harvest_extend",
            "giant_trigger.rally",
            "giant_trigger.soul_heal_pct",
            "giant_trigger.start_counter",
            "counter_bonus.harvest_on_kill",
            "beat.song_ticks",
            "beat.song_below",
            "accent.spin",
            "stored_finisher.counter_lull",
            "stored_finisher.with_full_gauge",
            "gauge.per_ram_hit",
            "segment_burst",
            "weapon.ride",
            "ride",
            "drag",
            "repeat.min_carried",
            "weapon.element_cycle",
            "element_of",
            "smash_repeat.element",
            "gauge.per_reaction",
            "spirit.gauge_fill_pct",
            "reaction_force",
            "reaction_pct",
            "aura_cooldown_pct",
            "reaction_stagger_pct",
            "reaction_poise",
            "crescendo",
            "smash_linger",
        ]
    );
}

/// The shipped kinds load when the table holds the row they name; a row the table lacks is still
/// refused at `.row`.
#[test]
fn a_pack_naming_the_shipped_kinds_with_a_table_row_loads() {
    let apply_row = smash_effect(json!({ "type": "apply_row", "row": "infection", "stacks": 1 }));
    for kind in [apply(), apply_row] {
        let pack = with_infection(hammer_pack(vec![kind]));
        Pack::from_bytes(&serde_json::to_vec(&pack).unwrap()).expect("the pack loads");
    }
    let k = "$.weapons[0].styles[0].kinds[0].row";
    let missing = with(apply(), "row", json!("no_such_row"));
    let pack = with_infection(hammer_pack(vec![missing]));
    let issues = issues_in(&pack, "expertise");
    assert!(
        issues
            .iter()
            .any(|(p, m)| p.ends_with(".kinds[0].row") && m.contains("not a content row")),
        "{k}: {issues:?}"
    );
}

/// The harvest soul has shipped: the effect and the gauge's `per_soul` load at `sim_version` 2
/// in a style level.
#[test]
fn the_harvest_effect_and_per_soul_load_in_a_style() {
    for kind in [
        smash_effect(json!({ "type": "harvest" })),
        with(gauge(), "per_soul", json!(5)),
    ] {
        let pack = hammer_pack(vec![kind]);
        pack_lacks(&pack, "is not built yet");
    }
}

/// The reaper form's six names have shipped: each loads at `sim_version` 2 in a style level, and a
/// trigger that starts from a counter loads with its counter bonus and no gauge.
#[test]
fn the_reaper_forms_names_load_in_a_style() {
    let effects = [
        json!({ "type": "speed_pct", "pct": 20 }),
        json!({ "type": "harvest_extend", "ticks": 12, "max_ticks": 300 }),
        json!({ "type": "rally", "add_pct": 50, "ticks": 180, "regain_pct": 100 }),
        json!({ "type": "soul_heal_pct", "pct": 150 }),
    ];
    for effect in effects {
        let pack = hammer_pack(vec![trigger(vec![effect]), gauge()]);
        pack_lacks(&pack, "is not built yet");
    }
    let pack = hammer_pack(vec![
        with(
            trigger(vec![json!({ "type": "super_armour" })]),
            "start",
            json!("counter"),
        ),
        counter(vec![json!({ "type": "damage_pct", "pct": 10 })]),
    ]);
    pack_lacks(&pack, "is not built yet");
    let pack = hammer_pack(vec![counter(vec![
        json!({ "type": "damage_pct", "pct": 10 }),
        json!({ "type": "harvest_on_kill" }),
    ])]);
    pack_lacks(&pack, "is not built yet");
}

/// Both smash effects have shipped, so a base tree's `smash` naming either loads (the table is
/// not known to the weapons file; `apply_row`'s row is checked where a style names it).
#[test]
fn a_base_trees_smash_naming_a_shipped_effect_loads() {
    let mut v: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    for effect in [
        json!({ "type": "apply_row", "row": "lull", "stacks": 1 }),
        json!({ "type": "harvest" }),
    ] {
        v["weapons"]["weapons"][0]["trees"][0]["weapon"]["smash"] = effect;
        let issues = issues_in(&v, "weapons");
        assert!(
            !issues.iter().any(|(_, m)| m.contains("is not built yet")),
            "{issues:?}"
        );
    }
}

/// A stage's inline weapon naming a shipped effect is accepted at `sim_version` 2; a stage's
/// inline weapon is not cross-checked against the statuses table (an unknown row applies nothing).
#[test]
fn a_stages_inline_weapon_naming_a_shipped_effect_loads() {
    use crate::common::*;
    let weapon = |effect: Value| {
        json!({ "inline": {
            "combo": { "smash": { "attack": { "preset": { "id": "slash" } } } },
            "window_ticks": 30, "assist_range": 0, "smash": effect,
        } })
    };
    for effect in [
        json!({ "type": "harvest" }),
        json!({ "type": "apply_row", "row": "lull", "stacks": 1 }),
    ] {
        let mut stage = armed(
            stage_full(600, Some(far_boss()), vec![], vec![]),
            weapon(effect.clone()),
        );
        stage.sim_version = 2;
        let got = stella_rain_core::validate::validate(&stage);
        assert!(got.is_ok(), "{effect}: {got:?}");
    }
}

#[test]
fn the_bundled_pack_names_no_dormant_kind() {
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

#[test]
fn the_row_cross_checks_read_the_statuses_table() {
    let k = |tail: &str| {
        let pack = hammer_pack(vec![]);
        let at = pack["expertise"]["weapons"]
            .as_array()
            .unwrap()
            .iter()
            .position(|w| w["weapon"] == "giant_hammer")
            .unwrap();
        format!("$.weapons[{at}].styles[0].kinds[0]{tail}")
    };
    let not_content = "not a content row of the statuses table";
    // A missing row, a built-in (index 0) and `stun` are no content rows.
    for row in ["lull", "atk_up", "stun"] {
        let kind = with(apply(), "row", json!(row));
        pack_has(
            &with_infection(hammer_pack(vec![kind])),
            &k(".row"),
            not_content,
        );
        let kind = smash_effect(json!({ "type": "apply_row", "row": row, "stacks": 1 }));
        pack_has(
            &with_infection(hammer_pack(vec![kind])),
            &k(".effect.row"),
            not_content,
        );
    }
    // The table's content row is accepted: only the guard's issue stays.
    let accepted = with_infection(hammer_pack(vec![apply()]));
    pack_lacks(&accepted, "content row");
    // A tune reads the row's own hooks.
    let tune_of = |row: &str, field: &str, value: Value| {
        let mut t = json!({ "type": "status_tune", "row": row });
        t[field] = value;
        vec![with(apply(), "row", json!(row)), t]
    };
    for (field, value, tail) in [
        ("spread_count", json!(2), ".spread_count"),
        ("burst_soul", json!(5), ".burst_soul"),
        ("vulnerable_pct", json!(true), ".vulnerable_pct"),
        ("pulse", json!(true), ".pulse"),
    ] {
        let at = {
            let t = k(tail);
            t.replace("kinds[0]", "kinds[1]")
        };
        pack_has(
            &with_infection(hammer_pack(tune_of("plain", field, value.clone()))),
            &at,
            "the row has no",
        );
        pack_lacks(
            &with_infection(hammer_pack(tune_of("infection", field, value))),
            "the row has no",
        );
    }
    // A tune of a row nobody applies is dead data.
    let lone = vec![json!({ "type": "status_tune", "row": "infection", "spread_count": 2 })];
    pack_has(
        &with_infection(hammer_pack(lone)),
        &k(""),
        "nothing applies the row",
    );
    // An `apply_row` smash effect of the row applies it.
    let applied = vec![
        smash_effect(json!({ "type": "apply_row", "row": "infection", "stacks": 1 })),
        json!({ "type": "status_tune", "row": "infection", "spread_count": 2 }),
    ];
    pack_lacks(
        &with_infection(hammer_pack(applied)),
        "nothing applies the row",
    );
}

#[test]
fn a_status_apply_steps_selector_must_reach_a_step() {
    let kind = with(apply(), "steps", json!(["smash", "smash"]));
    let pack = with_infection(hammer_pack(vec![kind]));
    let issues = issues_in(&pack, "expertise");
    assert!(
        issues.iter().any(|(p, _)| p.ends_with(".steps")),
        "{issues:?}"
    );
}

#[test]
fn a_counter_trigger_needs_a_counter_bonus_not_a_gauge() {
    let counter_trigger = with(
        trigger(vec![json!({ "type": "super_armour" })]),
        "start",
        json!("counter"),
    );
    let bonus = counter(vec![json!({ "type": "damage_pct", "pct": 10 })]);
    pack_lacks(
        &hammer_pack(vec![bonus.clone(), counter_trigger.clone()]),
        "nothing starts it",
    );
    pack_has(
        &hammer_pack(vec![counter_trigger.clone()]),
        &{
            let p = hammer_pack(vec![]);
            let at = p["expertise"]["weapons"]
                .as_array()
                .unwrap()
                .iter()
                .position(|w| w["weapon"] == "giant_hammer")
                .unwrap();
            format!("$.weapons[{at}].styles[0].kinds[0]")
        },
        "nothing starts it: the style names no counter bonus",
    );
    // A gauge does not start a counter trigger.
    let issues = issues_in(&hammer_pack(vec![gauge(), counter_trigger]), "expertise");
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("nothing starts it: the style names no counter bonus")),
        "{issues:?}"
    );
    // A trigger with no start still needs the gauge (today's rule).
    let plain = trigger(vec![json!({ "type": "super_armour" })]);
    let issues = issues_in(&hammer_pack(vec![plain]), "expertise");
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("nothing starts it: the style names no full-smash gauge")),
        "{issues:?}"
    );
}

// ---- The views ----

/// The kinds of the Hammer's first style's own level as the snapshot's tree-ready view prints
/// them: the file is parsed alone (the pack guard does not run), so the views can show each kind.
fn hammer_expertise(kinds: Vec<Value>) -> Expertise {
    let mut file: Value = serde_json::from_slice(crate::common::bundled_file("expertise")).unwrap();
    file["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    let w = file["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_hammer")
        .unwrap();
    w["base"] = json!([]);
    for s in w["styles"].as_array_mut().unwrap() {
        s["stats"] = json!([]);
    }
    w["styles"][0]["kinds"] = json!(kinds);
    for field in ["upgrade_1", "upgrade_2", "capstone"] {
        let level = &mut w["styles"][0][field][0];
        level["effect"] = json!("attack_pct");
        level["amount"] = json!(10);
        level["kinds"] = json!([]);
    }
    Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("the expertise")
}

fn view_of(kinds: Vec<Value>) -> Value {
    let expertise = hammer_expertise(kinds);
    let snap = crate::style_grants::build(expertise).snapshot();
    let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
    ready["kinds"][0].clone()
}

#[test]
fn the_views_print_the_new_kinds() {
    assert_eq!(
        view_of(vec![apply()]),
        json!([{ "on": "smash_hit", "row": "infection", "stacks": 1, "steps": "smashes",
            "type": "status_apply" }])
    );
    // A tune prints only the fields it names.
    assert_eq!(
        view_of(vec![tune()]),
        json!([{ "burst_soul": 5, "row": "infection", "spread_count": 3,
            "type": "status_tune", "vulnerable_pct": true }])
    );
    assert_eq!(
        view_of(vec![smash_effect(json!({ "type": "harvest" }))]),
        json!([{ "effect": "harvest", "type": "smash_effect" }])
    );
    assert_eq!(
        view_of(vec![smash_effect(
            json!({ "type": "apply_row", "row": "lull", "stacks": 1 })
        )]),
        json!([{ "effect": "apply_row", "type": "smash_effect" }])
    );
    // A fill of per_soul shows only when non-zero.
    assert_eq!(
        view_of(vec![with(gauge(), "per_soul", json!(5))]),
        json!([{ "fills": [{ "amount": 5, "type": "per_soul" }], "max": 100,
            "spend": "full_smash", "type": "gauge" }])
    );
    assert_eq!(
        view_of(vec![gauge()]),
        json!([{ "max": 100, "spend": "full_smash", "type": "gauge" }])
    );
    assert_eq!(
        view_of(vec![counter(vec![json!({ "type": "harvest_on_kill" })])]),
        json!([{ "effects": [{ "type": "harvest_on_kill" }], "type": "counter_bonus",
            "window_ticks": 30 }])
    );
}

#[test]
fn the_trigger_view_carries_the_new_fields_and_keeps_its_old_shape() {
    let named = trigger(vec![
        json!({ "type": "speed_pct", "pct": 20 }),
        json!({ "type": "soul_heal_pct", "pct": 150 }),
        json!({ "type": "harvest_extend", "ticks": 12, "max_ticks": 300 }),
        json!({ "type": "rally", "add_pct": 50, "ticks": 180, "regain_pct": 100 }),
    ]);
    let seen = view_of(vec![with(named, "start", json!("counter"))]);
    let t = &seen[0];
    assert_eq!(t["speed_pct"], 20);
    assert_eq!(t["soul_heal_pct"], 150);
    assert_eq!(
        t["harvest_extend"],
        json!({ "ticks": 12, "max_ticks": 300 })
    );
    assert_eq!(
        t["rally"],
        json!({ "add_pct": 50, "ticks": 180, "regain_pct": 100 })
    );
    assert_eq!(t["start"], "counter");
    // A trigger naming none of them prints none of the five keys: the JSON is the old shape.
    let plain = view_of(vec![trigger(vec![json!({ "type": "super_armour" })])]);
    assert_eq!(
        plain,
        json!([{ "end_ring": false, "hold_move_pct": 0, "rally_pct": 0, "range_pct": 0,
            "smash_pct": 0, "super_armour": true, "ticks": 600, "type": "giant_trigger" }])
    );
}

/// A tune is applied only by what the path has at or before its level: an `apply_row` smash effect
/// the capstone names does not apply the row for a tune of the style's own level.
#[test]
fn a_later_levels_apply_row_does_not_apply_an_earlier_tune() {
    let tune_only = vec![json!({ "type": "status_tune", "row": "infection", "spread_count": 2 })];
    let mut pack = with_infection(hammer_pack(tune_only));
    let w = pack["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_hammer")
        .unwrap();
    w["styles"][0]["capstone"][0]["kinds"] = json!([smash_effect(
        json!({ "type": "apply_row", "row": "infection", "stacks": 1 })
    )]);
    let at = pack["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_hammer")
        .unwrap();
    pack_has(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[0]"),
        "nothing applies the row",
    );
}

/// A group selector that reaches no step of the base tree is refused at `.steps`, as a `cull`'s
/// is: the Hammer's tree here has no normal step, so `normals` names none.
#[test]
fn a_steps_group_naming_no_step_of_the_tree_is_refused() {
    let kind = with(
        with(apply(), "on", json!("normal_hit")),
        "steps",
        json!("normals"),
    );
    let mut pack = with_infection(hammer_pack(vec![kind]));
    let hammer = pack["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_hammer")
        .unwrap();
    hammer["trees"][0]["weapon"]["combo"]
        .as_object_mut()
        .unwrap()
        .remove("main");
    let at = pack["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_hammer")
        .unwrap();
    pack_has(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[0].steps"),
        "no such step in the weapon's base tree",
    );
}

/// A stage's inline weapon naming `harvest` or `apply_row` at `sim_version` 1 is refused, at its
/// `smash`, for needing `sim_version` 2 (the validator's arms, which the dormant guard sits beside).
#[test]
fn the_smash_effects_need_sim_version_2_in_a_stage_weapon() {
    use crate::common::*;
    let weapon = |effect: Value| {
        json!({ "inline": {
            "combo": { "smash": { "attack": { "preset": { "id": "slash" } } } },
            "window_ticks": 30, "assist_range": 0, "smash": effect,
        } })
    };
    for (effect, word) in [
        (json!({ "type": "harvest" }), "harvest needs sim_version 2"),
        (
            json!({ "type": "apply_row", "row": "lull", "stacks": 1 }),
            "apply_row needs sim_version 2",
        ),
    ] {
        let mut stage = armed(
            stage_full(600, Some(far_boss()), vec![], vec![]),
            weapon(effect),
        );
        stage.sim_version = 1;
        let Err(Error::Invalid(issues)) = stella_rain_core::validate::validate(&stage) else {
            panic!("the stage is refused");
        };
        assert!(
            issues.iter().any(|i| i.path.starts_with("$.player.weapon")
                && i.path.ends_with(".smash")
                && i.message.contains(word)),
            "{word}: {issues:?}"
        );
        // And at version 2 the same weapon loads: both effects have shipped.
        stage.sim_version = 2;
        let got = stella_rain_core::validate::validate(&stage);
        assert!(got.is_ok(), "{word}: {got:?}");
    }
}

/// A tick after load allocates and frees what it did without the dormant kinds, and an idle tick
/// nothing (T1b): nothing a fold holds is read per tick. The kinds are built without the pack
/// check; the style is picked as a player would (`TreePick`), then a script presses and idles.
/// (A `harvest` smash effect would replace the Hammer's own base effect, so it sits in the
/// simulation test, which removes the base's.)
#[test]
fn a_style_naming_the_dormant_kinds_allocates_as_one_naming_none() {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let run = |kinds: Vec<Value>| {
        let mut e = crate::style_grants::build(hammer_expertise(kinds));
        e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
            .expect("a pick");
        let mut seen = Vec::new();
        let mut hashes = Vec::new();
        let mut tick = |e: &mut stella_rain_core::engine::Engine, input: Input| {
            let counts = crate::alloc::counted3(|| {
                e.step(&[input, Input::default(), Input::default()]);
            });
            seen.push(format!("{counts:?}"));
            hashes.push(e.state_hash());
        };
        for _ in 0..80 {
            tick(&mut e, Input::default());
        }
        for _ in 0..4 {
            tick(
                &mut e,
                Input {
                    main: true,
                    ..Input::default()
                },
            );
            for _ in 0..20 {
                tick(&mut e, Input::default());
            }
            tick(
                &mut e,
                Input {
                    smash: true,
                    ..Input::default()
                },
            );
            for _ in 0..30 {
                tick(&mut e, Input::default());
            }
        }
        for _ in 0..120 {
            tick(&mut e, Input::default());
        }
        (seen, hashes)
    };
    let (none_seen, none_hashes) = run(vec![gauge()]);
    let named = run(vec![with(gauge(), "per_soul", json!(5)), apply(), tune()]);
    assert_eq!(named.1, none_hashes, "the same hash every tick");
    assert_eq!(named.0, none_seen, "the same allocations every tick");
    let idle = &named.0[named.0.len() - 120..];
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
}

/// `status_tune` has shipped: a pack naming it of a row the table holds, with a row that applies
/// it, loads; the cross-check refusals of a row's own hooks stay, each at its path.
#[test]
fn a_pack_naming_status_tune_loads() {
    let pack = with_infection(hammer_pack(vec![apply(), tune()]));
    assert_eq!(
        issues_in(&pack, "expertise"),
        Vec::<(String, String)>::new()
    );
    assert!(Pack::from_bytes(&serde_json::to_vec(&pack).unwrap()).is_ok());
    // A tune of `plain`, which has no `on_death`, no vulnerability and no pulse.
    let plain = |field: &str, value: Value| {
        let mut t = json!({ "type": "status_tune", "row": "plain" });
        t[field] = value;
        with_infection(hammer_pack(vec![with(apply(), "row", json!("plain")), t]))
    };
    for (field, value, tail) in [
        ("spread_count", json!(2), ".spread_count"),
        ("burst_soul", json!(5), ".burst_soul"),
        ("vulnerable_pct", json!(true), ".vulnerable_pct"),
        ("pulse", json!(true), ".pulse"),
    ] {
        let issues = issues_in(&plain(field, value), "expertise");
        let at = format!("$.weapons[0].styles[0].kinds[1]{tail}");
        assert!(
            issues
                .iter()
                .any(|(p, m)| p.ends_with(&format!("kinds[1]{tail}"))
                    && m.contains("the row has no")),
            "{at}: {issues:?}"
        );
        assert!(
            !issues.iter().any(|(_, m)| m.contains("not built yet")),
            "{issues:?}"
        );
    }
    // A tune of a row nothing applies is dead data.
    let lone = with_infection(hammer_pack(vec![json!({
        "type": "status_tune", "row": "infection", "spread_count": 2 })]));
    let issues = issues_in(&lone, "expertise");
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("nothing applies the row")),
        "{issues:?}"
    );
}

/// The refusal pattern of a kind whose rule has not shipped stays covered after `segment_burst`
/// left the list: a gauge naming `per_ram_hit`, refused at the field.
#[test]
fn a_pack_naming_a_dormant_kind_is_refused_at_its_path() {
    let mut ram = gauge();
    ram["per_ram_hit"] = json!(5);
    ram["ram_cap"] = json!(2);
    let kind: StyleKind = serde_json::from_value(ram).expect("a gauge");
    assert_eq!(
        DormantName::located(&kind)
            .into_iter()
            .map(|(n, at)| (n.message(), at))
            .collect::<Vec<_>>(),
        vec![(
            "the field per_ram_hit is not built yet",
            ".per_ram_hit".to_owned()
        )]
    );
}

/// The detonate hook's `radius` is validated by the statuses file (0 to 128) but nothing reads
/// it: a pack naming a nonzero one is refused at the field, 0 and absent load.
#[test]
fn a_pack_whose_statuses_name_a_detonate_radius_is_refused_at_the_field() {
    let mark = |radius: Option<u32>| {
        let mut v = with_infection(hammer_pack(vec![apply()]));
        let mut row = json!({
            "id": "mark", "targets": ["regular", "elite", "boss"], "stack_cap": 3, "ticks": 300,
            "detonate": { "by": "smash_hit", "pct_per_stack": 20, "boss_pct": 100 } });
        if let Some(r) = radius {
            row["detonate"]["radius"] = json!(r);
        }
        v["statuses"]["rows"].as_array_mut().unwrap().push(row);
        v
    };
    let rows = |v: &Value| v["statuses"]["rows"].as_array().unwrap().len() - 1;
    for radius in [1, 48, 128] {
        let pack = mark(Some(radius));
        let at = format!("$.rows[{}].detonate.radius", rows(&pack));
        let found = issues_in(&pack, "statuses");
        assert_eq!(
            found,
            vec![(at, "the field radius is not built yet".to_string())],
            "radius {radius}"
        );
    }
    for radius in [None, Some(0)] {
        assert!(
            issues_in(&mark(radius), "statuses").is_empty(),
            "{radius:?} loads"
        );
        assert!(Pack::from_bytes(&serde_json::to_vec(&mark(radius)).unwrap()).is_ok());
    }
}
