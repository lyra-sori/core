//! The Bike's gauge half, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the gauge
//! fills `per_ram_hit` with `ram_cap`, the restating gauge, and the style kind `segment_burst`
//! with its effects `sweep_refund` and `full_burst`. These tests pin their bounds (read from the
//! schema, never by text), the once-per rules, the pack guard that refuses them until their rule
//! ships and the views. Test code only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{DormantName, Expertise, StyleKind, StyleKindName};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";
const U2: &str = "$.weapons[0].styles[0].upgrade_2[0].kinds";

fn spend() -> Value {
    json!({ "type": "full_smash", "attack": { "preset": { "id": "slash", "args": [] } } })
}

/// A gauge of 100 with the step fill 3 and the step cap 5, the ram fill given.
fn gauge(per_ram_hit: u32, ram_cap: u32) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 3, "step_cap": 5,
        "spend": spend() });
    if per_ram_hit != 0 {
        g["per_ram_hit"] = json!(per_ram_hit);
    }
    if ram_cap != 0 {
        g["ram_cap"] = json!(ram_cap);
    }
    g
}

fn burst(segments: u32, effects: Vec<Value>) -> Value {
    json!({ "type": "segment_burst", "segments": segments, "radius_px": 48, "damage_pct": 30,
        "damage_type": "strike", "effects": effects })
}

fn refund(segments: u32) -> Value {
    json!({ "type": "sweep_refund", "segments": segments })
}

fn full_burst() -> Value {
    json!({ "type": "full_burst", "radius_px": 120, "damage_pct": 150 })
}

fn with(mut v: Value, key: &str, value: Value) -> Value {
    v[key] = value;
    v
}

fn parse_at(v: &Value, sim_version: u32) -> Result<Expertise, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Expertise::parse(v.to_string().as_bytes(), versions)
}

/// The first style naming `levels[i]` at its level i (style, upgrade 1, upgrade 2, capstone); a
/// level given as `None` stays as the file has it.
fn path_with(levels: [Option<Vec<Value>>; 4]) -> Value {
    let mut file: Value = crate::before::expertise_file();
    let style = &mut file["weapons"][0]["styles"][0];
    for (i, kinds) in levels.into_iter().enumerate() {
        let Some(kinds) = kinds else { continue };
        if i == 0 {
            style["kinds"] = json!(kinds);
            continue;
        }
        let field = ["", "upgrade_1", "upgrade_2", "capstone"][i];
        let level = &mut style[field][0];
        level["effect"] = json!("none");
        level.as_object_mut().unwrap().remove("amount");
        level["kinds"] = json!(kinds);
    }
    file
}

fn alone(kinds: Vec<Value>) -> Value {
    path_with([Some(kinds), None, None, None])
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

fn schema_of<T: schemars::JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap()
}

fn bound(schema: &Value, field: &str, which: &str) -> u64 {
    let props = &schema["properties"][field];
    props[which]
        .as_u64()
        .unwrap_or_else(|| panic!("no {which} on {field}: {props}"))
}

fn expertise_schema() -> Value {
    schema_of::<stella_rain_core::expertise::ExpertiseFile>()
}

fn kind_schema(tag: &str) -> Value {
    expertise_schema()["$defs"]["StyleKind"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["properties"]["type"]["const"] == tag)
        .unwrap_or_else(|| panic!("no kind {tag}"))
        .clone()
}

fn effect_schema(tag: &str) -> Value {
    expertise_schema()["$defs"]["SegmentEffect"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["properties"]["type"]["const"] == tag)
        .unwrap_or_else(|| panic!("no effect {tag}"))
        .clone()
}

// ---- Round trips and schema ----

#[test]
fn the_names_round_trip_and_absent_fills_stay_absent() {
    for kind in [
        gauge(1, 5),
        gauge(0, 0),
        burst(5, vec![]),
        burst(5, vec![refund(1)]),
        burst(5, vec![refund(1), full_burst()]),
    ] {
        let k: StyleKind = serde_json::from_value(kind.clone()).expect("parses");
        assert_eq!(serde_json::to_value(&k).unwrap(), kind);
    }
    let plain: StyleKind = serde_json::from_value(gauge(0, 0)).unwrap();
    let out = serde_json::to_value(&plain).unwrap();
    assert!(out.get("per_ram_hit").is_none());
    assert!(out.get("ram_cap").is_none());
}

#[test]
fn the_bundled_pack_serialises_without_the_new_names() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let file: stella_rain_core::expertise::ExpertiseFile =
        serde_json::from_value(pack["expertise"].clone()).unwrap();
    let text = serde_json::to_value(&file).unwrap().to_string();
    for word in ["per_ram_hit", "ram_cap", "segment_burst", "sweep_refund"] {
        assert!(!text.contains(word), "{word} serialised");
    }
}

#[test]
fn the_schema_names_the_bounds() {
    let gauge_schema = kind_schema("gauge");
    assert_eq!(bound(&gauge_schema, "ram_cap", "maximum"), 32);
    assert_eq!(bound(&gauge_schema, "ram_cap", "minimum"), 0);
    let b = kind_schema("segment_burst");
    assert_eq!(bound(&b, "segments", "minimum"), 2);
    assert_eq!(bound(&b, "segments", "maximum"), 5);
    assert_eq!(bound(&b, "radius_px", "minimum"), 1);
    assert_eq!(bound(&b, "radius_px", "maximum"), 240);
    assert_eq!(bound(&b, "damage_pct", "minimum"), 1);
    assert_eq!(bound(&b, "damage_pct", "maximum"), 1000);
    let r = effect_schema("sweep_refund");
    assert_eq!(bound(&r, "segments", "minimum"), 1);
    assert_eq!(bound(&r, "segments", "maximum"), 5);
    let f = effect_schema("full_burst");
    assert_eq!(bound(&f, "radius_px", "minimum"), 1);
    assert_eq!(bound(&f, "radius_px", "maximum"), 240);
    assert_eq!(bound(&f, "damage_pct", "minimum"), 1);
    assert_eq!(bound(&f, "damage_pct", "maximum"), 1000);
    assert_eq!(
        expertise_schema()["$defs"]["SegmentEffect"]["oneOf"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn there_are_thirty_one_kinds_and_the_newest_is_segment_burst() {
    let tags: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
    assert_eq!(tags.len(), 31);
    assert_eq!(tags[30], "segment_burst");
    assert_eq!(tags[29], "mark_spread");
}

// ---- The gauge's ram fill ----

#[test]
fn the_ram_fill_is_held_to_the_bar_and_the_cap_to_a_pulse() {
    let at = format!("{K0}[0]");
    valid(&alone(vec![gauge(1, 5)]));
    valid(&alone(vec![gauge(100, 5)]));
    valid(&alone(vec![gauge(1, 32)]));
    refused_at(
        &alone(vec![gauge(101, 5)]),
        &format!("{at}.per_ram_hit"),
        "0 to the gauge's max 100 (found 101)",
    );
    refused_at(
        &alone(vec![gauge(1, 33)]),
        &format!("{at}.ram_cap"),
        "1 to 32 (found 33)",
    );
    refused_at(
        &alone(vec![gauge(1, 0)]),
        &format!("{at}.ram_cap"),
        "needs ram_cap",
    );
    refused_at(
        &alone(vec![gauge(0, 5)]),
        &format!("{at}.ram_cap"),
        "needs per_ram_hit",
    );
}

// ---- The restating gauge ----

fn two_levels(first: Value, later: Value) -> Value {
    path_with([Some(vec![first]), Some(vec![later]), None, None])
}

#[test]
fn a_later_level_restates_the_gauge_with_only_the_ram_fill_changed() {
    valid(&two_levels(gauge(1, 5), gauge(2, 5)));
    valid(&two_levels(gauge(1, 5), gauge(2, 8)));
    // Three levels, each restating.
    valid(&path_with([
        Some(vec![gauge(1, 5)]),
        Some(vec![gauge(2, 5)]),
        Some(vec![gauge(3, 5)]),
        None,
    ]));
}

#[test]
fn a_restating_gauge_that_differs_elsewhere_is_refused_at_the_field() {
    let first = gauge(1, 5);
    let at = format!("{U1}[0]");
    refused_at(
        &two_levels(first.clone(), with(gauge(2, 5), "max", json!(200))),
        &format!("{at}.max"),
        "the path's gauge max is the first naming's 100",
    );
    let mut other = gauge(2, 5);
    other["spend"]["attack"] = json!({ "preset": { "id": "stab", "args": [] } });
    refused_at(
        &two_levels(first.clone(), other),
        &format!("{at}.spend"),
        "restates the first naming's value",
    );
    for (key, value) in [
        ("per_step", 4),
        ("step_cap", 6),
        ("per_hit", 1),
        ("per_soul", 1),
    ] {
        refused_at(
            &two_levels(first.clone(), with(gauge(2, 5), key, json!(value))),
            &format!("{at}.{key}"),
            "restates the first naming's value",
        );
    }
}

#[test]
fn a_restating_gauge_names_the_ram_fill() {
    refused_at(
        &two_levels(gauge(1, 5), gauge(0, 0)),
        &format!("{U1}[0]"),
        "a restating gauge names per_ram_hit",
    );
}

#[test]
fn a_level_names_one_gauge_and_the_restate_keeps_the_gauge_for_the_kinds_that_read_it() {
    refused_at(
        &alone(vec![gauge(1, 5), gauge(2, 5)]),
        &format!("{K0}[1]"),
        "the level already names a gauge",
    );
    // A cull that reads the gauge is satisfied by a gauge restated at an earlier level.
    let cull = json!({ "type": "cull", "threshold": { "pct": 5 }, "full_gauge": true,
        "effects": [] });
    let file = path_with([
        Some(vec![gauge(1, 5)]),
        Some(vec![gauge(2, 5)]),
        Some(vec![cull.clone()]),
        None,
    ]);
    let issues = issues_of(&file, 2);
    assert!(
        !issues.iter().any(|(_, m)| m.contains("weapon gauge")),
        "{issues:?}"
    );
    // The same cull with no gauge at any level is refused: the check above bites.
    let none = path_with([Some(vec![]), None, Some(vec![cull]), None]);
    refused_at(&none, &format!("{U2}[0]"), "weapon gauge");
}

// ---- segment_burst ----

fn with_gauge(kind: Value) -> Value {
    alone(vec![gauge(0, 0), kind])
}

#[test]
fn a_segment_burst_is_bounded() {
    let at = format!("{K0}[1]");
    valid(&with_gauge(burst(5, vec![])));
    valid(&with_gauge(burst(2, vec![])));
    for segments in [0, 1, 6] {
        refused_at(
            &with_gauge(burst(segments, vec![])),
            &format!("{at}.segments"),
            "2 to 5",
        );
    }
    refused_at(
        &with_gauge(burst(1, vec![])),
        &format!("{at}.segments"),
        "2 to 5 (found 1)",
    );
    for (key, ok, bad) in [
        ("radius_px", [48, 240], [0, 241]),
        ("damage_pct", [30, 1000], [0, 1001]),
    ] {
        for v in ok {
            valid(&with_gauge(with(burst(5, vec![]), key, json!(v))));
        }
        for v in bad {
            refused_at(
                &with_gauge(with(burst(5, vec![]), key, json!(v))),
                &format!("{at}.{key}"),
                "1 to",
            );
        }
    }
}

#[test]
fn the_effects_are_bounded_and_named_once() {
    let at = format!("{K0}[1]");
    valid(&with_gauge(burst(5, vec![refund(1), full_burst()])));
    refused_at(
        &with_gauge(burst(5, vec![refund(1), full_burst(), refund(2)])),
        &format!("{at}.effects"),
        "0 to 2 effects (found 3)",
    );
    refused_at(
        &with_gauge(burst(5, vec![refund(1), refund(2)])),
        &format!("{at}.effects[1]"),
        "the kind already names this effect",
    );
    for segments in [0, 6] {
        refused_at(
            &with_gauge(burst(5, vec![refund(segments)])),
            &format!("{at}.effects[0].segments"),
            "1 to",
        );
    }
    valid(&with_gauge(burst(5, vec![refund(5)])));
    valid(&with_gauge(burst(2, vec![refund(2)])));
    refused_at(
        &with_gauge(burst(2, vec![refund(3)])),
        &format!("{at}.effects[0].segments"),
        "1 to the kind's segments 2 (found 3)",
    );
    for (key, ok, bad) in [
        ("radius_px", [120, 240], [0, 241]),
        ("damage_pct", [150, 1000], [0, 1001]),
    ] {
        for v in ok {
            valid(&with_gauge(burst(
                5,
                vec![with(full_burst(), key, json!(v))],
            )));
        }
        for v in bad {
            refused_at(
                &with_gauge(burst(5, vec![with(full_burst(), key, json!(v))])),
                &format!("{at}.effects[0].{key}"),
                "1 to",
            );
        }
    }
}

#[test]
fn a_segment_burst_needs_a_gauge_at_or_before_its_level() {
    let need = "the kind reads the weapon gauge: the style names a gauge at or before the level";
    refused_at(&alone(vec![burst(5, vec![])]), &format!("{K0}[0]"), need);
    refused_at(
        &alone(vec![burst(5, vec![]), gauge(0, 0)]),
        &format!("{K0}[0]"),
        need,
    );
    valid(&alone(vec![gauge(0, 0), burst(5, vec![])]));
    // A gauge at an earlier level serves a later one.
    valid(&path_with([
        Some(vec![gauge(0, 0)]),
        None,
        Some(vec![burst(5, vec![])]),
        None,
    ]));
}

#[test]
fn a_segment_burst_is_restated_at_every_level_with_the_first_segments() {
    valid(&path_with([
        Some(vec![gauge(0, 0), burst(5, vec![])]),
        None,
        Some(vec![burst(5, vec![refund(1)])]),
        Some(vec![burst(5, vec![full_burst()])]),
    ]));
    refused_at(
        &alone(vec![gauge(0, 0), burst(5, vec![]), burst(5, vec![])]),
        &format!("{K0}[2]"),
        "the level already names a segment burst",
    );
    refused_at(
        &path_with([
            Some(vec![gauge(0, 0), burst(5, vec![])]),
            None,
            Some(vec![burst(4, vec![])]),
            None,
        ]),
        &format!("{U2}[0].segments"),
        "the path's segments is the first naming's 5",
    );
}

// ---- Version one and the guard ----

#[test]
fn the_kinds_at_version_one_are_refused_at_the_kinds_list() {
    for kinds in [vec![gauge(0, 0), burst(5, vec![])], vec![gauge(1, 5)]] {
        let issues = issues_of(&alone(kinds), 1);
        assert!(
            issues
                .iter()
                .any(|(p, m)| p == K0 && m.contains("need sim_version 2")),
            "{issues:?}"
        );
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

fn hammer_at(pack: &Value) -> usize {
    pack["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_hammer")
        .unwrap()
}

fn pack_issues(v: &Value) -> Vec<(String, String)> {
    match Pack::from_bytes(&serde_json::to_vec(v).unwrap()) {
        Ok(_) => Vec::new(),
        Err(PackError::File {
            error: Error::Invalid(issues),
            ..
        }) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Err(e) => panic!("expected a file refusal or a load, got {e:?}"),
    }
}

fn expect_issue(pack: &Value, path: &str, message: &str) {
    let issues = pack_issues(pack);
    assert!(
        issues.iter().any(|(p, m)| p == path && m.contains(message)),
        "{path} {message}: {issues:?}"
    );
}

#[test]
fn this_tasks_two_names_are_dormant_and_listed_once() {
    for tag in ["gauge.per_ram_hit", "segment_burst"] {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        assert!(!found[0].shipped(), "{tag}: flip this when its rule ships");
    }
}

#[test]
fn a_pack_naming_one_of_them_is_refused_at_its_path() {
    let pack = hammer_pack(vec![gauge(1, 5)]);
    let at = hammer_at(&pack);
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[0].per_ram_hit"),
        "the field per_ram_hit is not built yet",
    );
    // The kind's own prerequisite refusal would hide the guard at kinds[0]: name a gauge first.
    let pack = hammer_pack(vec![gauge(0, 0), burst(5, vec![refund(1), full_burst()])]);
    let at = hammer_at(&pack);
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[1]"),
        "the kind segment_burst is not built yet",
    );
}

#[test]
fn the_effects_raise_no_name_of_their_own_and_a_plain_gauge_is_not_held() {
    let kind: StyleKind =
        serde_json::from_value(burst(5, vec![refund(1), full_burst()])).expect("a kind");
    assert_eq!(DormantName::named(&kind).len(), 1);
    assert_eq!(DormantName::named(&kind)[0].tag(), "segment_burst");
    let g: StyleKind = serde_json::from_value(gauge(1, 5)).expect("a gauge");
    assert_eq!(
        DormantName::located(&g)
            .into_iter()
            .map(|(n, at)| (n.tag(), at))
            .collect::<Vec<_>>(),
        vec![("gauge.per_ram_hit", ".per_ram_hit".to_owned())]
    );
    let plain: StyleKind = serde_json::from_value(gauge(0, 0)).expect("a gauge");
    assert!(DormantName::located(&plain).is_empty());
}

#[test]
fn the_bundled_pack_names_none_of_them() {
    Pack::from_bytes(Pack::BUNDLED).expect("the bundled pack loads");
}

#[test]
fn a_restated_gauge_reports_a_bad_spend_once() {
    // The spend is the Hammer's own first step: the pack check refuses it, once, at the first
    // naming (the restate rule makes every later spend equal to it).
    let same = json!({ "inline": [
        { "kind": "wind_up", "ticks": 6 },
        { "hit_box": { "offset": { "forward": 0, "right": 0 }, "radius": 8192, "type": "circle" },
          "kind": "active", "ticks": 4, "type": "strike" },
        { "kind": "recovery", "ticks": 14 } ] });
    let mut first = gauge(1, 5);
    first["spend"]["attack"] = same.clone();
    let mut later = gauge(2, 5);
    later["spend"]["attack"] = same;
    let mut pack = hammer_pack(vec![first]);
    let at = hammer_at(&pack);
    let level = &mut pack["expertise"]["weapons"][at]["styles"][0]["upgrade_1"][0];
    level["effect"] = json!("none");
    level.as_object_mut().unwrap().remove("amount");
    level["kinds"] = json!([later]);
    let issues = pack_issues(&pack);
    let same_as: Vec<_> = issues
        .iter()
        .filter(|(_, m)| m.contains("the same as an attack of the base tree"))
        .collect();
    assert_eq!(same_as.len(), 1, "{issues:?}");
    assert_eq!(
        same_as[0].0,
        format!("$.weapons[{at}].styles[0].kinds[0].spend.attack")
    );
}

// ---- Views ----

fn hammer_expertise(levels: [Vec<Value>; 4]) -> Expertise {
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
    let [own, u1, u2, cap] = levels;
    if own.is_empty() {
        w["styles"][0]["effect"] = json!("attack_pct");
        w["styles"][0]["amount"] = json!(10);
    }
    w["styles"][0]["kinds"] = json!(own);
    for (field, kinds) in [("upgrade_1", u1), ("upgrade_2", u2), ("capstone", cap)] {
        let level = &mut w["styles"][0][field][0];
        level["effect"] = json!("attack_pct");
        level["amount"] = json!(10);
        level["kinds"] = json!(kinds);
    }
    Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("the expertise")
}

/// The first level's kinds as the snapshot serialises them.
fn view_of(kinds: Vec<Value>) -> Value {
    let snap =
        crate::style_grants::build(hammer_expertise([kinds, vec![], vec![], vec![]])).snapshot();
    let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
    ready["kinds"][0].clone()
}

fn view_text(kinds: Vec<Value>) -> String {
    let snap =
        crate::style_grants::build(hammer_expertise([kinds, vec![], vec![], vec![]])).snapshot();
    let ready = snap.players[0].tree_ready.as_ref().unwrap();
    serde_json::to_string(&ready.kinds[0]).unwrap()
}

#[test]
fn the_gauge_view_shows_the_ram_fill_and_the_burst_its_numbers() {
    let all = view_of(vec![gauge(1, 5), burst(5, vec![])]);
    assert_eq!(
        all[0],
        json!({ "type": "gauge", "max": 100, "spend": "full_smash",
            "fills": [{ "type": "per_ram_hit", "amount": 1, "cap": 5 }] })
    );
    assert_eq!(
        all[1],
        json!({ "type": "segment_burst", "segments": 5, "radius_px": 48, "damage_pct": 30,
            "damage_type": "strike" })
    );
}

#[test]
fn each_level_shows_its_own_naming_of_the_burst() {
    let with_both = view_of(vec![gauge(0, 0), burst(5, vec![refund(1), full_burst()])]);
    assert_eq!(
        with_both[1],
        json!({ "type": "segment_burst", "segments": 5, "radius_px": 48, "damage_pct": 30,
            "damage_type": "strike", "sweep_refund": 1,
            "full_burst": { "radius_px": 120, "damage_pct": 150 } })
    );
    let refund_only = view_of(vec![gauge(0, 0), burst(5, vec![refund(1)])]);
    assert_eq!(refund_only[1]["sweep_refund"], json!(1));
    assert!(refund_only[1].get("full_burst").is_none());
    let burst_only = view_of(vec![gauge(0, 0), burst(5, vec![full_burst()])]);
    assert!(burst_only[1].get("sweep_refund").is_none());
    assert_eq!(
        burst_only[1]["full_burst"],
        json!({ "radius_px": 120, "damage_pct": 150 })
    );
}

#[test]
fn a_gauge_with_no_ram_fill_prints_the_bases_bytes() {
    let base = r#"[{"type":"gauge","max":100,"spend":"full_smash"}]"#;
    let g = with(gauge(0, 0), "per_step", json!(0));
    assert_eq!(view_text(vec![g]), base);
}

#[test]
fn a_level_with_no_kinds_prints_as_the_base_does() {
    assert_eq!(view_text(vec![]), "[]");
    assert_eq!(view_of(vec![]), json!([]));
}

// ---- Allocations ----

/// The Hammer run of `style_grants::build` with the expertise given.
fn engine_with(expertise: Expertise) -> stella_rain_core::engine::Engine {
    use crate::common::equip::{Parts, equipped_in};
    use crate::common::*;
    let far = START_Y - 90_000;
    let mut w = wave(
        1,
        1,
        0,
        enemy(1_000_000, hold(START_X, far), json!([])),
        START_X,
        far,
    );
    w["expertise"] = json!({ "hit": 0, "kill": 10 });
    let mut stage = armed(
        stage_full(18_000, Some(far_boss()), vec![w], vec![]),
        json!({ "preset": { "id": "giant_hammer" } }),
    );
    stage.sim_version = 2;
    let parts = Parts {
        expertise: Some(expertise),
        expertise_points: 550,
        ..Parts::default()
    };
    let file = json!({ "rarities": crate::common::rarities(), "rewards": [
        { "id": "reach", "rarity": "common", "effect": "range_pct", "amount": 30, "limit": 2 }
    ] });
    let mut e = equipped_in(&stage, file, parts, &[], 1);
    e.step(&[idle(), Default::default(), Default::default()]);
    e
}

/// A tick after load of a run whose style names the Bike's gauge half at every level allocates and
/// frees as the same run naming none on every tick, and an idle tick nothing (T1b): no fold is
/// read per tick.
#[test]
fn a_run_naming_the_bikes_gauge_half_allocates_as_one_naming_none() {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let run = |levels: [Vec<Value>; 4]| {
        let mut e = engine_with(hammer_expertise(levels));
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
    let none = run([vec![gauge(0, 0)], vec![], vec![], vec![]]);
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let named = run([
        vec![gauge(1, 5), burst(5, vec![])],
        vec![gauge(2, 5)],
        vec![burst(5, vec![refund(1)])],
        vec![burst(5, vec![full_burst()])],
    ]);
    assert_eq!(named.1, none.1, "the same hash every tick");
    assert_eq!(named.0, none.0, "the same allocations every tick");
    let idle = &named.0[named.0.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
}
