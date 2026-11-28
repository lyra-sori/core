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

/// The kinds this part added keep their places: `segment_burst` is still the 31st and
/// `mark_spread` the one before it. The kinds named after them (the ride's) only add to the end,
/// so the total moved from 31 to 32 and the count itself is pinned beside them, in
/// `style_bike_kinds_b`.
#[test]
fn the_newest_kind_of_this_part_is_still_where_it_was() {
    let tags: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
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

fn stored_with_gauge() -> Value {
    json!({ "type": "stored_finisher", "step": ["main","main","main","main","main","smash"],
        "slots": 2, "with_full_gauge": true })
}

#[test]
fn a_stored_finisher_reading_the_gauge_sees_a_gauge_restated_at_an_earlier_level() {
    let need = "the field reads the weapon gauge: the style names a gauge at or before the level";
    // The gauge is named at the style level and restated at upgrade 1: upgrade 2 sees it.
    let file = path_with([
        Some(vec![gauge(1, 5)]),
        Some(vec![gauge(2, 5)]),
        Some(vec![stored_with_gauge()]),
        None,
    ]);
    let issues = issues_of(&file, 2);
    assert!(!issues.iter().any(|(_, m)| m.contains(need)), "{issues:?}");
    // The same stored finisher with no gauge at any level is refused: the check above bites.
    let none = path_with([Some(vec![]), None, Some(vec![stored_with_gauge()]), None]);
    refused_at(&none, &format!("{U2}[0].with_full_gauge"), need);
}

#[test]
fn a_restating_gauge_that_differs_in_any_other_fill_is_refused_at_that_field() {
    let at = format!("{U1}[0]");
    for (key, value) in [
        ("from_damage_pct", 10),
        ("per_rune", 1),
        ("per_song", 1),
        ("outer_half_pct", 10),
    ] {
        refused_at(
            &two_levels(gauge(1, 5), with(gauge(2, 5), key, json!(value))),
            &format!("{at}.{key}"),
            "restates the first naming's value 0 (found",
        );
    }
    // The smash fill is named with its cap: each is refused at its own path.
    let later = with(
        with(gauge(2, 5), "per_smash_hit", json!(1)),
        "smash_cap",
        json!(2),
    );
    let file = two_levels(gauge(1, 5), later);
    refused_at(
        &file,
        &format!("{at}.per_smash_hit"),
        "restates the first naming's value 0 (found 1)",
    );
    refused_at(
        &file,
        &format!("{at}.smash_cap"),
        "restates the first naming's value 0 (found 2)",
    );
    // The first naming's own fill, repeated, is accepted.
    let first = with(gauge(1, 5), "per_rune", json!(1));
    valid(&two_levels(
        first.clone(),
        with(gauge(2, 5), "per_rune", json!(1)),
    ));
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
fn the_segment_burst_has_shipped_and_the_ram_fill_has_not() {
    for (tag, shipped) in [("gauge.per_ram_hit", false), ("segment_burst", true)] {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}: listed once");
        assert_eq!(found[0].shipped(), shipped, "{tag}");
    }
    // An intended pin of the closed list: the Staff's reactions add names after the Bike's.
    assert_eq!(DormantName::ALL.len(), 43, "the count of the closed list");
}

#[test]
fn a_pack_naming_one_of_them_is_refused_at_its_path() {
    let pack = hammer_pack(vec![gauge(1, 5)]);
    let at = hammer_at(&pack);
    // A ram fill needs a base tree that names a ride, and that check comes before the guard's
    // own refusal, which is read off the closed list the pack's guard walks.
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[0].per_ram_hit"),
        "the weapon's base tree names no ride",
    );
    let g: StyleKind = serde_json::from_value(gauge(1, 5)).expect("a gauge");
    assert_eq!(
        DormantName::located(&g)
            .into_iter()
            .map(|(n, at)| (n.message(), at))
            .collect::<Vec<_>>(),
        vec![(
            "the field per_ram_hit is not built yet",
            ".per_ram_hit".to_owned()
        )]
    );
    // A shipped kind is no longer refused: the same pack, naming the burst and its effects, loads.
    let pack = hammer_pack(vec![gauge(0, 0), burst(5, vec![refund(1), full_burst()])]);
    assert_eq!(pack_issues(&pack), Vec::<(String, String)>::new());
}

#[test]
fn the_effects_raise_no_name_of_their_own_and_a_plain_gauge_is_not_held() {
    let kind: StyleKind =
        serde_json::from_value(burst(5, vec![refund(1), full_burst()])).expect("a kind");
    // Shipped, the burst and its effects hold no dormant name; the name itself is still the one
    // the closed list reports for the kind (`found` before the shipped ones are dropped).
    assert!(DormantName::named(&kind).is_empty());
    assert_eq!(
        DormantName::ALL
            .iter()
            .filter(|n| n.tag() == "segment_burst")
            .count(),
        1
    );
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

/// The pack check passes a `segment_burst` over (it changes no step) and, its rule shipped, the
/// guard no longer refuses it: a pack naming one at every level, with each effect, loads clean.
#[test]
fn a_pack_naming_a_segment_burst_at_every_level_loads() {
    let mut pack = hammer_pack(vec![gauge(0, 0), burst(5, vec![])]);
    let at = hammer_at(&pack);
    for (field, kinds) in [
        ("upgrade_1", vec![burst(5, vec![refund(1)])]),
        ("upgrade_2", vec![burst(5, vec![full_burst()])]),
        ("capstone", vec![burst(5, vec![refund(2), full_burst()])]),
    ] {
        let level = &mut pack["expertise"]["weapons"][at]["styles"][0][field][0];
        level["effect"] = json!("none");
        level.as_object_mut().unwrap().remove("amount");
        level["kinds"] = json!(kinds);
    }
    assert_eq!(pack_issues(&pack), Vec::<(String, String)>::new());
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
        { "kind": "wind_up", "ticks": 9 },
        { "hit_box": { "offset": { "forward": 0, "right": 0 }, "radius": 8192, "type": "circle" },
          "kind": "active", "ticks": 6, "type": "strike" },
        { "kind": "recovery", "ticks": 21 } ] });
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

/// The kinds the first option of each level shows in `tree_ready`, level by level: the style
/// level before any pick, then upgrade 1, upgrade 2 and the capstone after each `TreePick`.
fn level_views(levels: [Vec<Value>; 4]) -> Vec<Value> {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    let mut e = crate::style_grants::build(hammer_expertise(levels));
    let mut views = Vec::new();
    for _ in 0..4 {
        let snap = e.snapshot();
        let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
        views.push(ready["kinds"][0].clone());
        e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
            .expect("a pick");
    }
    views
}

fn burst_view(sweep_refund: Option<u32>, full_burst: Option<(u32, u32)>) -> Value {
    let mut v = json!({ "type": "segment_burst", "segments": 5, "radius_px": 48,
        "damage_pct": 30, "damage_type": "strike" });
    if let Some(n) = sweep_refund {
        v["sweep_refund"] = json!(n);
    }
    if let Some((radius_px, damage_pct)) = full_burst {
        v["full_burst"] = json!({ "radius_px": radius_px, "damage_pct": damage_pct });
    }
    v
}

#[test]
fn each_level_shows_its_own_naming_in_its_own_view() {
    let views = level_views([
        vec![gauge(1, 5), burst(5, vec![])],
        vec![gauge(2, 5)],
        vec![burst(5, vec![refund(1)])],
        vec![burst(5, vec![full_burst()])],
    ]);
    let fill = |amount: u32| {
        json!({ "type": "gauge", "max": 100, "spend": "full_smash",
            "fills": [{ "type": "per_ram_hit", "amount": amount, "cap": 5 }] })
    };
    // The style level: the gauge's first naming and a burst with no effect.
    assert_eq!(views[0], json!([fill(1), burst_view(None, None)]));
    // Upgrade 1: the restated gauge shows its own, doubled, ram fill.
    assert_eq!(views[1], json!([fill(2)]));
    // Upgrade 2: the refund, and no full_burst key.
    assert_eq!(views[2], json!([burst_view(Some(1), None)]));
    assert!(views[2][0].get("full_burst").is_none());
    // The capstone: the full burst, and no sweep_refund key.
    assert_eq!(views[3], json!([burst_view(None, Some((120, 150)))]));
    assert!(views[3][0].get("sweep_refund").is_none());
}

#[test]
fn a_burst_naming_both_effects_shows_both() {
    let both = view_of(vec![gauge(0, 0), burst(5, vec![refund(1), full_burst()])]);
    assert_eq!(both[1], burst_view(Some(1), Some((120, 150))));
}

/// The Base's bytes for the same gauge with no ram fill, printed by `interim` before this change.
const BASE_GAUGE_VIEW: &str = r#"[{"type":"gauge","max":100,"spend":"full_smash"}]"#;

#[test]
fn a_gauge_with_no_ram_fill_prints_the_bases_bytes() {
    assert_eq!(view_text(vec![gauge(0, 0)]), BASE_GAUGE_VIEW);
    // A ram fill named as 0 is no fill: the same bytes.
    let zero = with(
        with(gauge(0, 0), "per_ram_hit", json!(0)),
        "ram_cap",
        json!(0),
    );
    assert_eq!(view_text(vec![zero]), BASE_GAUGE_VIEW);
}

/// The Base's `tree_ready` of the bundled Hammer with a no-kinds style level, printed by `interim`
/// before this change: the whole value, so a level that names none prints it byte for byte.
const BASE_TREE_READY: &str = r#"{"kind":"style","level":1,"held":4,"options":["titan_trigger","momentum","breaker"],"kinds":[[],[{"type":"replace_step","step":["main","main","main"],"grant":"hold"},{"type":"combo_tempo_pct","max_stacks":5,"pct_per_stack":4,"armour_at_full":true,"range_pct_at_full":0,"carry_at_full":false}],[{"type":"replace_step","step":["smash"],"grant":"charge"},{"type":"smash_effect","effect":"knockback"},{"type":"breaker","stagger_pct":200,"poise_pct":200,"part_break_pct":0,"stagger_ticks_pct":0}]]}"#;

#[test]
fn a_level_with_no_kinds_prints_the_whole_tree_ready_as_the_base_does() {
    let snap =
        crate::style_grants::build(hammer_expertise([vec![], vec![], vec![], vec![]])).snapshot();
    let text = serde_json::to_string(&snap.players[0].tree_ready).unwrap();
    assert_eq!(text, BASE_TREE_READY);
    assert_eq!(view_text(vec![]), "[]");
}

// ---- Allocations ----

/// The Hammer run of `style_grants::build` with the expertise given and one foe within reach of
/// the first swing (so a swing lands, fills the gauge, and the full-gauge attack hits).
fn engine_with(expertise: Expertise) -> stella_rain_core::engine::Engine {
    use crate::common::equip::{Parts, equipped_in};
    use crate::common::*;
    let near = START_Y - 4_000;
    let mut w = wave(
        1,
        1,
        0,
        enemy(1_000_000, hold(START_X, near), json!([])),
        START_X,
        near,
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

/// A gauge that part-fills (20 a step, cap 20), with the ram fill given.
fn part_gauge(ram: Option<(u32, u32)>) -> Value {
    let mut g = with(gauge(0, 0), "per_step", json!(20));
    g["step_cap"] = json!(20);
    if let Some((hit, cap)) = ram {
        g["per_ram_hit"] = json!(hit);
        g["ram_cap"] = json!(cap);
    }
    g
}

struct Run {
    /// The allocation counts and the state hash of every tick.
    seen: Vec<String>,
    hashes: Vec<u64>,
    /// The events of each script part, and the gauge after it.
    parts: Vec<Vec<stella_rain_core::event::DomainEvent>>,
    gauges: Vec<u32>,
    /// The kinds each level showed before its pick, and the path taken in the end.
    levels: Vec<Value>,
    path_len: usize,
    style_taken: bool,
}

/// Takes the four tree points, then plays AA, B (below full), AAAAA and B (the gauge is full: the
/// full-gauge attack), each press 40 ticks apart, and idles 120 ticks.
fn play_script(levels: [Vec<Value>; 4]) -> Run {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let mut e = engine_with(hammer_expertise(levels));
    let mut seen = Vec::new();
    let mut hashes = Vec::new();
    let mut parts = Vec::new();
    let mut gauges = Vec::new();
    let mut views = Vec::new();
    for _ in 0..4 {
        let snap = e.snapshot();
        let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
        views.push(ready["kinds"][0].clone());
        e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
            .expect("a pick");
    }
    let events = std::cell::RefCell::new(Vec::new());
    let mut tick = |e: &mut stella_rain_core::engine::Engine, input: Input| {
        let counts = crate::alloc::counted3(|| {
            e.step(&[input, Input::default(), Input::default()]);
        });
        seen.push(format!("{counts:?}"));
        hashes.push(e.state_hash());
        events.borrow_mut().extend(e.events().iter().cloned());
    };
    for _ in 0..80 {
        tick(&mut e, Input::default());
    }
    events.borrow_mut().clear();
    for presses in ["AA", "B", "AAAAA", "B"] {
        for p in presses.chars() {
            tick(
                &mut e,
                Input {
                    main: p == 'A',
                    smash: p == 'B',
                    ..Input::default()
                },
            );
            for _ in 0..40 {
                tick(&mut e, Input::default());
            }
        }
        for _ in 0..120 {
            tick(&mut e, Input::default());
        }
        parts.push(std::mem::take(&mut *events.borrow_mut()));
        gauges.push(
            e.snapshot().players[0]
                .gauge
                .as_ref()
                .expect("a gauge")
                .value,
        );
    }
    let snap = e.snapshot();
    let view = snap.expertise.clone().expect("an expertise");
    Run {
        seen,
        hashes,
        parts,
        gauges,
        levels: views,
        path_len: view.path.len(),
        style_taken: view.style.is_some(),
    }
}

/// A tick after load of a run whose style names the Bike's gauge half at two levels allocates and
/// frees as the same run naming none on every tick, and an idle tick nothing (T1b): no fold is
/// read per tick. Both runs take all four tree points, reach the same places and play the script
/// that reaches the dormant paths: AA fills 40, B below full spends nothing, AAAAA fills the bar,
/// B plays the full-gauge attack.
#[test]
fn a_run_naming_the_bikes_gauge_half_allocates_as_one_naming_none() {
    use stella_rain_core::event::{DomainEvent, Press};
    // A first run warms what the process builds once (a lazily built table in the first smash), so
    // neither measured run pays for it.
    let _ = play_script([vec![part_gauge(None)], vec![], vec![], vec![]]);
    let none = play_script([vec![part_gauge(None)], vec![], vec![], vec![]]);
    // The segment burst is read now: its allocation is `a_run_playing_the_segment_burst_...`; this
    // run names the gauge half alone.
    let named = play_script([
        vec![part_gauge(Some((1, 5)))],
        vec![with(part_gauge(Some((2, 5))), "per_rune", json!(0))],
        vec![],
        vec![],
    ]);
    // Both runs took the style and the three places of its path.
    for run in [&none, &named] {
        assert!(run.style_taken);
        assert_eq!(run.path_len, 3, "the places were taken");
    }
    // The named run's levels carry the dormant kind (the grant the world folds from it).
    assert_eq!(named.levels[0][0]["fills"][0]["type"], "per_ram_hit");
    assert_eq!(named.levels[1][0]["fills"][0]["amount"], 2);
    assert_eq!(none.levels[0].as_array().map(Vec::len), Some(1));
    // The script reached the dormant paths: the gauge after each part, the below-full B, the
    // full-gauge attack.
    for run in [&none, &named] {
        assert_eq!(run.gauges, [40, 40, 100, 0]);
        let filled: Vec<(u32, bool)> = run
            .parts
            .iter()
            .flatten()
            .filter_map(|e| match e {
                DomainEvent::GaugeFilled { value, full, .. } => Some((*value, *full)),
                _ => None,
            })
            .collect();
        assert_eq!(
            filled,
            [
                (20, false),
                (40, false),
                (60, false),
                (80, false),
                (100, true)
            ]
        );
        let steps = |part: usize| -> Vec<(Press, u8)> {
            run.parts[part]
                .iter()
                .filter_map(|e| match e {
                    DomainEvent::ComboStep { press, depth } => Some((*press, *depth)),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(steps(0), [(Press::Main, 1), (Press::Main, 2)]);
        assert_eq!(steps(1), [(Press::Smash, 1)], "the B below full");
        assert!(
            run.parts[1]
                .iter()
                .all(|e| !matches!(e, DomainEvent::GaugeSpent { .. })),
            "a B below full spends nothing"
        );
        assert_eq!(
            steps(2),
            [
                (Press::Main, 1),
                (Press::Main, 2),
                (Press::Main, 3),
                (Press::Main, 4),
                (Press::Main, 5)
            ]
        );
        // A normal hit lands on each step of AAAAA.
        let mut hits = [0usize; 5];
        let mut at = 0usize;
        for e in &run.parts[2] {
            match e {
                DomainEvent::ComboStep { depth, .. } => at = usize::from(*depth),
                DomainEvent::Hit { repeat: false, .. } if (1..=5).contains(&at) => {
                    hits[at - 1] += 1;
                }
                _ => {}
            }
        }
        assert!(hits.iter().all(|&n| n > 0), "a hit on each step: {hits:?}");
        let spent: Vec<u32> = run.parts[3]
            .iter()
            .filter_map(|e| match e {
                DomainEvent::GaugeSpent { amount, .. } => Some(*amount),
                _ => None,
            })
            .collect();
        assert_eq!(
            spent,
            [100],
            "the full-gauge attack plays once, in the last B"
        );
    }
    assert_eq!(named.hashes, none.hashes, "the same hash every tick");
    let first = named.seen.iter().zip(&none.seen).position(|(a, b)| a != b);
    assert_eq!(
        first.map(|i| (i, &named.seen[i], &none.seen[i])),
        None,
        "the same allocations every tick"
    );
    assert_eq!(named.seen.len(), none.seen.len());
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let idle = &named.seen[named.seen.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
}

/// A run whose style names the segment burst with both effects allocates and frees as the same run
/// naming none on every tick before the first landed B (no fold is read per tick), an idle tick
/// nothing (T1b), and the script reaches the rule: the B below full spends its segments.
#[test]
fn a_run_playing_the_segment_burst_allocates_nothing_when_idle() {
    use stella_rain_core::event::DomainEvent;
    let _ = play_script([vec![part_gauge(None)], vec![], vec![], vec![]]);
    let none = play_script([vec![part_gauge(None)], vec![], vec![], vec![]]);
    let live = play_script([
        vec![part_gauge(None), burst(5, vec![refund(1), full_burst()])],
        vec![],
        vec![],
        vec![],
    ]);
    assert_eq!(live.seen.len(), none.seen.len());
    let spent = |run: &Run, part: usize| -> Vec<u32> {
        run.parts[part]
            .iter()
            .filter_map(|e| match e {
                DomainEvent::GaugeSpent { amount, .. } => Some(*amount),
                _ => None,
            })
            .collect()
    };
    assert_eq!(spent(&none, 1), Vec::<u32>::new());
    assert_eq!(
        spent(&live, 1),
        [40],
        "the B below full spends its two segments"
    );
    // 80 idle ticks, then AA and its tail: 2 * 41 + 120 ticks, before the first B is pressed.
    let before = 80 + 2 * 41 + 120;
    assert_eq!(
        (0..before).find(|&i| live.seen[i] != none.seen[i]),
        None,
        "the same allocations on every tick before the first B"
    );
    assert_eq!(live.hashes[..before], none.hashes[..before]);
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let idle = &live.seen[live.seen.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
    let busy: Vec<(usize, &String)> = live
        .seen
        .iter()
        .enumerate()
        .skip(before)
        .filter(|(_, c)| *c != zero)
        .collect();
    assert!(
        busy.is_empty(),
        "no tick allocates, the spend's and the bursts' included: {busy:?}"
    );
}
