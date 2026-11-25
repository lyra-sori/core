//! The `cull` style kind (ADR-SIM-9 points 4 to 7, ADR-SIM-5 point 9, ADR-CONT-1 point 3): a
//! smash, or the full-gauge attack, finishes a regular enemy below a share of its maximum hit
//! points. These tests pin the kind's bounds, its stacking and prerequisite rules, its views and
//! the `Culled` event's wire form. Test code only: the numbers are test values, not content.

use serde_json::{Value, json};
use stella_rain_core::event::DomainEvent;
use stella_rain_core::expertise::{Expertise, StyleKind};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

use crate::style_grants::build;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn cull() -> Value {
    json!({ "type": "cull", "threshold": { "max_pct": 20 }, "steps": "smashes",
        "full_gauge": true,
        "effects": [
            { "type": "elite_bonus", "below_pct": 30, "bonus_pct": 50 },
            { "type": "x_elite_pct", "pct": 100 },
            { "type": "gauge_fill_pct", "pct": 2 },
            { "type": "x_vulnerable_pct", "pct": 30 },
            { "type": "kill_vulnerable", "radius_px": 48, "pct": 20, "ticks": 120 } ] })
}

/// A cull with the fixed share and the full-gauge attack, no step selector and no effect.
fn fixed() -> Value {
    json!({ "type": "cull", "threshold": { "pct": 15 }, "full_gauge": true, "effects": [] })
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

/// The style names the gauge, then `kind`.
fn own(kind: Value) -> Value {
    file_with(vec![gauge(), kind], None)
}

fn valid(file: &Value) {
    if let Err(e) = parse_at(file, 2) {
        panic!("expected valid, got {e:?}");
    }
}

fn issues_of(file: &Value) -> Vec<(String, String)> {
    match parse_at(file, 2) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn refused_at(file: &Value, path: &str, word: &str) {
    let issues = issues_of(file);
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

/// `cull` with `key` set to `value`.
fn with(key: &str, value: Value) -> Value {
    let mut c = cull();
    c[key] = value;
    c
}

/// `cull` with its effects replaced by the one `effect`.
fn effect(effect: Value) -> Value {
    with("effects", json!([effect]))
}

/// C1: the kind parses and writes back the same JSON; the flag and the optionals are absent when
/// not named.
#[test]
fn the_kind_round_trips() {
    for kind in [
        cull(),
        fixed(),
        json!({ "type": "cull", "steps": "smashes", "effects": [] }),
        json!({ "type": "cull", "threshold": { "max_pct": 1 }, "steps": ["main", "smash"],
            "effects": [{ "type": "x_elite_pct", "pct": 5 }] }),
    ] {
        let parsed: StyleKind = serde_json::from_value(kind.clone()).expect("the kind parses");
        assert_eq!(serde_json::to_value(&parsed).unwrap(), kind);
    }
    // A false flag is written as an absent key.
    let parsed: StyleKind = serde_json::from_value(
        json!({ "type": "cull", "threshold": { "pct": 15 }, "steps": "smashes",
            "full_gauge": false, "effects": [] }),
    )
    .unwrap();
    let written = serde_json::to_value(&parsed).unwrap();
    assert!(written.get("full_gauge").is_none(), "{written}");
    valid(&own(cull()));
    valid(&own(fixed()));
}

/// C2: every number of the kind is bounded, each refused at its own path.
#[test]
fn every_number_is_bounded() {
    let at = format!("{K0}[1]");
    for (kind, path, lo, hi) in [
        (
            with("threshold", json!({ "max_pct": 0 })),
            "threshold",
            1,
            50,
        ),
        (with("threshold", json!({ "pct": 0 })), "threshold", 1, 50),
    ] {
        refused_at(&own(kind), &format!("{at}.{path}"), "1 to 50");
        let _ = (lo, hi);
    }
    refused_at(
        &own(with("threshold", json!({ "max_pct": 51 }))),
        &format!("{at}.threshold"),
        "1 to 50",
    );
    refused_at(
        &own(with("threshold", json!({ "pct": 51 }))),
        &format!("{at}.threshold"),
        "1 to 50",
    );
    valid(&own(with("threshold", json!({ "max_pct": 1 }))));
    valid(&own(with("threshold", json!({ "max_pct": 50 }))));
    valid(&own(with("threshold", json!({ "pct": 1 }))));
    valid(&own(with("threshold", json!({ "pct": 50 }))));
    let cases = [
        (json!({ "type": "x_vulnerable_pct", "pct": 0 }), "pct"),
        (json!({ "type": "x_vulnerable_pct", "pct": 51 }), "pct"),
        (
            json!({ "type": "elite_bonus", "below_pct": 0, "bonus_pct": 5 }),
            "below_pct",
        ),
        (
            json!({ "type": "elite_bonus", "below_pct": 101, "bonus_pct": 5 }),
            "below_pct",
        ),
        (
            json!({ "type": "elite_bonus", "below_pct": 5, "bonus_pct": 0 }),
            "bonus_pct",
        ),
        (
            json!({ "type": "elite_bonus", "below_pct": 5, "bonus_pct": 1001 }),
            "bonus_pct",
        ),
        (json!({ "type": "x_elite_pct", "pct": 0 }), "pct"),
        (json!({ "type": "x_elite_pct", "pct": 1001 }), "pct"),
        (json!({ "type": "gauge_fill_pct", "pct": 0 }), "pct"),
        (json!({ "type": "gauge_fill_pct", "pct": 101 }), "pct"),
        (
            json!({ "type": "kill_vulnerable", "radius_px": 0, "pct": 5, "ticks": 5 }),
            "radius_px",
        ),
        (
            json!({ "type": "kill_vulnerable", "radius_px": 241, "pct": 5, "ticks": 5 }),
            "radius_px",
        ),
        (
            json!({ "type": "kill_vulnerable", "radius_px": 5, "pct": 0, "ticks": 5 }),
            "pct",
        ),
        (
            json!({ "type": "kill_vulnerable", "radius_px": 5, "pct": 1001, "ticks": 5 }),
            "pct",
        ),
        (
            json!({ "type": "kill_vulnerable", "radius_px": 5, "pct": 5, "ticks": 0 }),
            "ticks",
        ),
        (
            json!({ "type": "kill_vulnerable", "radius_px": 5, "pct": 5, "ticks": 301 }),
            "ticks",
        ),
    ];
    for (e, key) in cases {
        refused_at(&own(effect(e)), &format!("{at}.effects[0].{key}"), " to ");
    }
    for ok in [
        json!({ "type": "x_vulnerable_pct", "pct": 50 }),
        json!({ "type": "elite_bonus", "below_pct": 100, "bonus_pct": 1000 }),
        json!({ "type": "gauge_fill_pct", "pct": 100 }),
        json!({ "type": "kill_vulnerable", "radius_px": 240, "pct": 1000, "ticks": 300 }),
    ] {
        valid(&own(effect(ok)));
    }
}

/// C3: unknown keys, a missing number and two threshold forms are parse errors.
#[test]
fn the_shape_is_strict() {
    parse_error(&own(with("extra", json!(1))));
    parse_error(&own(with("threshold", json!({ "pct": 15, "max_pct": 20 }))));
    parse_error(&own(with("threshold", json!({}))));
    parse_error(&own(effect(json!({ "type": "x_elite_pct" }))));
    parse_error(&own(effect(json!({ "type": "unknown" }))));
}

/// C4: an effect once a kind, at most five, naming rules over the path.
#[test]
fn the_effects_and_the_path_rules() {
    let at = format!("{K0}[1]");
    let twice = with(
        "effects",
        json!([{ "type": "x_elite_pct", "pct": 5 }, { "type": "x_elite_pct", "pct": 6 }]),
    );
    refused_at(
        &own(twice),
        &format!("{at}.effects[1]"),
        "already names this effect",
    );
    let mut six = cull()["effects"].as_array().unwrap().clone();
    six.push(json!({ "type": "x_elite_pct", "pct": 5 }));
    refused_at(
        &own(with("effects", json!(six))),
        &format!("{at}.effects"),
        "",
    );
    // A first naming needs a threshold, and a selector.
    let mut no_threshold = cull();
    no_threshold.as_object_mut().unwrap().remove("threshold");
    refused_at(&own(no_threshold.clone()), &format!("{at}.threshold"), "");
    let mut no_selector = cull();
    let o = no_selector.as_object_mut().unwrap();
    o.remove("steps");
    o.remove("full_gauge");
    refused_at(&own(no_selector), &at, "names nothing to cull on");
    // A later level may leave the threshold out, and may list effects only.
    valid(&file_with(
        vec![gauge(), fixed()],
        Some(vec![json!({ "type": "cull",
            "effects": [{ "type": "gauge_fill_pct", "pct": 2 }] })]),
    ));
    valid(&file_with(
        vec![gauge(), fixed()],
        Some(vec![
            json!({ "type": "cull", "threshold": { "pct": 20 }, "effects": [] }),
        ]),
    ));
    // A normal step, or the group of them, is no smash.
    refused_at(
        &own(with("steps", json!(["main", "main"]))),
        &format!("{at}.steps"),
        "a cull rides smash steps",
    );
    refused_at(
        &own(with("steps", json!("normals"))),
        &format!("{at}.steps"),
        "a cull rides smash steps",
    );
    // The kind once a level.
    refused_at(
        &file_with(vec![gauge(), cull(), cull()], None),
        &format!("{K0}[2]"),
        "the level already names a cull",
    );
    // At the next level the kind is named again, and it counts against the level's kinds.
    valid(&file_with(
        vec![gauge(), cull()],
        Some(vec![json!({ "type": "cull", "effects": [] })]),
    ));
    let five = vec![
        gauge(),
        cull(),
        json!({ "type": "down_bonus_pct", "pct": 5 }),
        json!({ "type": "smash_damage_pct", "pct": 110 }),
        json!({ "type": "combo_tempo_pct", "max_stacks": 2, "effects": [] }),
    ];
    refused_at(&file_with(five, None), K0, "");
    let _ = U1;
}

/// C5: what the kind reads needs the style's gauge, with a full-smash spend.
#[test]
fn the_kind_needs_the_gauge_it_reads() {
    let at = format!("{K0}[0]");
    let alone = |k: Value| file_with(vec![k], None);
    refused_at(&alone(cull()), &at, "gauge");
    refused_at(&alone(fixed()), &at, "gauge");
    // A fixed share with a `steps` selector and no full-gauge attack reads no gauge at all.
    valid(&alone(
        json!({ "type": "cull", "threshold": { "pct": 15 }, "steps": "smashes",
        "effects": [] }),
    ));
    // `max_pct` and the gauge effects need a gauge at or before the level.
    for e in [
        json!({ "type": "gauge_fill_pct", "pct": 2 }),
        json!({ "type": "x_elite_pct", "pct": 2 }),
        json!({ "type": "x_vulnerable_pct", "pct": 2 }),
    ] {
        let k = json!({ "type": "cull", "threshold": { "pct": 15 }, "steps": "smashes",
            "effects": [e] });
        refused_at(&alone(k.clone()), &format!("{K0}[0]"), "gauge");
        valid(&own(k));
    }
    // The gauge named at a later level than the kind is no gauge before it.
    refused_at(&file_with(vec![cull()], Some(vec![gauge()])), &at, "gauge");
    // The gauge may come at an earlier level.
    valid(&file_with(vec![gauge()], Some(vec![cull()])));
}

/// C6: `sim_version` 1 refuses the kind at `.kinds`.
#[test]
fn the_kind_needs_version_2() {
    match parse_at(&own(cull()), 1) {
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

/// C7: a pack naming the kind loads with every other rules key at its bundled value; a step that
/// is no step of the weapon's base tree is refused at the pack check.
#[test]
fn the_pack_reads_the_steps_against_the_tree() {
    let ok = hammer_pack(vec![gauge(), cull()]);
    let issues = pack_issues(&ok);
    assert!(issues.is_empty(), "{issues:?}");
    let missing = with("steps", json!(["smash", "smash"]));
    let issues = pack_issues(&hammer_pack(vec![gauge(), missing]));
    assert!(
        issues.iter().any(|(p, m)| p == &format!("{K0}[1].steps")
            && m.contains("no such step in the weapon's base tree")),
        "{issues:?}"
    );
}

/// C8: the tree-ready view of a level carries the kind's own JSON.
#[test]
fn the_views_carry_the_kind() {
    let mut file = own(cull());
    file["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    let e = build(parse_at(&file, 2).expect("valid"));
    let snap = e.snapshot();
    let ready =
        serde_json::to_value(snap.players[0].tree_ready.as_ref().expect("a point")).unwrap();
    assert_eq!(ready["kinds"][0][1], cull(), "{ready}");
    let stats = serde_json::to_value(snap.players[0].weapon_stats.as_ref().unwrap()).unwrap();
    assert_eq!(stats["trees"][0]["grants"][0]["kinds"][1], cull());
}

/// C9: the event reads from its tagged form and writes the same form back.
#[test]
fn the_wire_form_of_culled() {
    let wire = json!({ "type": "Culled", "data": { "player": "first", "target": 7,
        "at": { "x": 256, "y": 512 } } });
    let event: DomainEvent = serde_json::from_value(wire.clone()).expect("the event parses");
    assert_eq!(serde_json::to_value(&event).unwrap(), wire);
    assert!(format!("{event:?}").contains("Culled"), "{event:?}");
}
