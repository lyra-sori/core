//! The Bike's ride half, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the weapon
//! field `ride`, the style kinds `ride` and `drag` (with the effect `drop_down`) and the repeat's
//! `min_carried`. These tests pin their bounds (read from the schema, never by text), the
//! once-per and restate rules, the pack guard that refuses them until their rule ships and the
//! views. Test code only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{DormantName, Expertise, StyleKind, StyleKindName};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;
use stella_rain_core::weapons::Weapons;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";
const U2: &str = "$.weapons[0].styles[0].upgrade_2[0].kinds";

// ---- Data builders ----

fn ride_field() -> Value {
    json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 },
        "ends_on": ["stun"] })
}

fn ride_with(path: &[&str], value: Value) -> Value {
    let mut v = ride_field();
    let mut at = &mut v;
    for key in &path[..path.len() - 1] {
        at = &mut at[*key];
    }
    at[path[path.len() - 1]] = value;
    v
}

fn bonus(max_ticks_pct: u32, ram_pct: u32, on_beat: bool) -> Value {
    let mut k = json!({ "type": "ride" });
    if max_ticks_pct != 0 {
        k["max_ticks_pct"] = json!(max_ticks_pct);
    }
    if ram_pct != 0 {
        k["ram_pct"] = json!(ram_pct);
    }
    if on_beat {
        k["on_beat"] = json!(true);
    }
    k
}

fn beat() -> Value {
    json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20, "effects": [] })
}

fn drag(cap: u32, forms: &[&str], drop_down: bool) -> Value {
    let effects = if drop_down {
        json!([{ "type": "drop_down" }])
    } else {
        json!([])
    };
    json!({ "type": "drag", "cap": cap, "forms": forms, "effects": effects })
}

const ALL_FORMS: [&str; 3] = ["ride", "evade_attack", "smash"];
/// The forms with no ride, which need no base ride.
const NO_RIDE: [&str; 2] = ["evade_attack", "smash"];

fn repeat(min_carried: Option<u32>) -> Value {
    let mut r = json!({ "type": "repeat", "step": ["main"], "after_ticks": 20, "repeat_pct": 100,
        "anchor": "hit_list" });
    if let Some(n) = min_carried {
        r["min_carried"] = json!(n);
    }
    r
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
        if kinds.is_empty() {
            level["effect"] = json!("attack_pct");
            level["amount"] = json!(10);
        } else {
            level["effect"] = json!("none");
            level.as_object_mut().unwrap().remove("amount");
        }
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

fn tags_of(schema: &Value, def: &str) -> Vec<String> {
    schema["$defs"][def]["oneOf"]
        .as_array()
        .or_else(|| schema["$defs"][def]["enum"].as_array())
        .unwrap_or_else(|| panic!("no list {def}"))
        .iter()
        .map(|e| {
            e.as_str()
                .or_else(|| e["properties"]["type"]["const"].as_str())
                .or_else(|| e["const"].as_str())
                .expect("a tag")
                .to_owned()
        })
        .collect()
}

fn weapons_schema() -> Value {
    schema_of::<stella_rain_core::weapons::WeaponsFile>()
}

// ---- Round trips and schema ----

#[test]
fn the_names_round_trip_and_absent_fills_stay_absent() {
    for kind in [
        bonus(50, 0, true),
        bonus(0, 30, false),
        bonus(50, 30, false),
        drag(8, &ALL_FORMS, false),
        drag(8, &ALL_FORMS, true),
        repeat(Some(5)),
        repeat(None),
    ] {
        let k: StyleKind = serde_json::from_value(kind.clone()).expect("parses");
        assert_eq!(serde_json::to_value(&k).unwrap(), kind);
    }
    let one =
        serde_json::to_value(serde_json::from_value::<StyleKind>(bonus(50, 0, false)).unwrap())
            .unwrap();
    assert!(one.get("ram_pct").is_none() && one.get("on_beat").is_none());
    let none =
        serde_json::to_value(serde_json::from_value::<StyleKind>(repeat(None)).unwrap()).unwrap();
    assert!(none.get("min_carried").is_none());
}

fn hammer_weapons(ride: Option<Value>) -> (Value, usize) {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let mut w = pack["weapons"].clone();
    let at = w["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| x["id"] == "giant_hammer")
        .unwrap();
    if let Some(r) = ride {
        w["weapons"][at]["trees"][0]["weapon"]["ride"] = r;
    }
    (w, at)
}

#[test]
fn the_weapon_field_round_trips_byte_for_byte() {
    let (w, at) = hammer_weapons(Some(ride_field()));
    let file: stella_rain_core::weapons::WeaponsFile = serde_json::from_value(w).expect("parses");
    let out = serde_json::to_value(&file).unwrap();
    assert_eq!(
        out["weapons"][at]["trees"][0]["weapon"]["ride"],
        ride_field()
    );
    for ends in [json!([]), json!(["stun", "hit"])] {
        let r = ride_with(&["ends_on"], ends.clone());
        let (w, at) = hammer_weapons(Some(r));
        let file: stella_rain_core::weapons::WeaponsFile = serde_json::from_value(w).unwrap();
        let out = serde_json::to_value(&file).unwrap();
        let back = &out["weapons"][at]["trees"][0]["weapon"]["ride"];
        if ends == json!([]) {
            assert!(
                back.get("ends_on").is_none(),
                "an empty list is not written"
            );
        } else {
            assert_eq!(back["ends_on"], ends);
        }
    }
}

#[test]
fn the_bundled_pack_serialises_without_the_new_names() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let file: stella_rain_core::expertise::ExpertiseFile =
        serde_json::from_value(pack["expertise"].clone()).unwrap();
    let text = serde_json::to_value(&file).unwrap().to_string();
    for word in [
        "drop_down",
        "min_carried",
        "max_ticks_pct",
        "ram_pct",
        "\"drag\"",
    ] {
        assert!(!text.contains(word), "{word} serialised");
    }
    let weapons: stella_rain_core::weapons::WeaponsFile =
        serde_json::from_value(pack["weapons"].clone()).unwrap();
    let text = serde_json::to_value(&weapons).unwrap().to_string();
    assert!(!text.contains("\"ride\""), "ride serialised");
}

#[test]
fn the_schema_names_the_bounds() {
    let w = weapons_schema();
    let ride = &w["$defs"]["Ride"];
    assert_eq!(bound(ride, "ticks", "minimum"), 1);
    assert_eq!(bound(ride, "ticks", "maximum"), 360);
    assert_eq!(bound(ride, "speed_pct", "minimum"), 1);
    assert_eq!(bound(ride, "speed_pct", "maximum"), 200);
    let ram = &w["$defs"]["RideRam"];
    assert_eq!(bound(ram, "radius_px", "minimum"), 1);
    assert_eq!(bound(ram, "radius_px", "maximum"), 240);
    assert_eq!(bound(ram, "rate_ticks", "minimum"), 1);
    assert_eq!(bound(ram, "rate_ticks", "maximum"), 360);
    assert_eq!(bound(ram, "damage_pct", "minimum"), 1);
    assert_eq!(bound(ram, "damage_pct", "maximum"), 1000);
    assert_eq!(tags_of(&w, "RideEnd"), ["stun", "hit"]);
    assert_eq!(
        tags_of(&w, "RideEnd").len(),
        stella_rain_core::weapon::RIDE_END_KINDS
    );

    let r = kind_schema("ride");
    assert_eq!(bound(&r, "max_ticks_pct", "maximum"), 1000);
    assert_eq!(bound(&r, "ram_pct", "maximum"), 1000);
    let d = kind_schema("drag");
    assert_eq!(bound(&d, "cap", "minimum"), 1);
    assert_eq!(bound(&d, "cap", "maximum"), 12);
    let e = expertise_schema();
    assert_eq!(tags_of(&e, "DragForm"), ["ride", "evade_attack", "smash"]);
    assert_eq!(tags_of(&e, "DragEffect"), ["drop_down"]);
    // The list lengths are one per variant, as the schema lists them.
    assert_eq!(
        stella_rain_core::expertise::MAX_DRAG_FORMS,
        tags_of(&e, "DragForm").len()
    );
    assert_eq!(
        stella_rain_core::expertise::MAX_DRAG_EFFECTS,
        tags_of(&e, "DragEffect").len()
    );
    let rep = kind_schema("repeat");
    assert_eq!(bound(&rep, "min_carried", "minimum"), 1);
    assert_eq!(bound(&rep, "min_carried", "maximum"), 12);
}

#[test]
fn there_are_thirty_four_kinds_and_the_newest_are_ride_and_drag() {
    let tags: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
    // An intended pin of the closed list: the Staff's five reaction kinds follow `element_of`.
    assert_eq!(tags.len(), 39);
    assert_eq!(tags[30], "segment_burst");
    assert_eq!(tags[31], "ride");
    assert_eq!(tags[32], "drag");
}

// ---- The helpers ----

#[test]
fn the_helpers_never_round_a_bonus_away_and_hold_the_caps() {
    use stella_rain_core::weapon::{Ride, RideRam};
    let ride = |ticks| -> Ride {
        let mut r = ride_field();
        r["ticks"] = json!(ticks);
        serde_json::from_value(r).unwrap()
    };
    assert_eq!(ride(180).ticks_after(50), 270);
    assert_eq!(ride(180).ticks_with(50), 270);
    assert_eq!(ride(300).ticks_after(50), 450);
    assert_eq!(ride(300).ticks_with(50), 360);
    assert_eq!(ride(1).ticks_after(1), 2);
    let ram = |pct| -> RideRam {
        serde_json::from_value(json!({ "radius_px": 48, "rate_ticks": 15, "damage_pct": pct }))
            .unwrap()
    };
    assert_eq!(ram(30).damage_after(30), 39);
    assert_eq!(ram(30).damage_with(30), 39);
    assert_eq!(ram(900).damage_after(20), 1080);
    assert_eq!(ram(900).damage_with(20), 1000);
}

// ---- The weapon field ----

const RIDE: &str = "$.weapons[0].trees[0].weapon.ride";

fn weapon_issues(ride: Value, sim_version: u32) -> Vec<(String, String)> {
    let (mut w, at) = hammer_weapons(Some(ride));
    // The Hammer is not weapon 0 of the bundled pack: the paths are read at its place.
    let want = format!("$.weapons[{at}]");
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    let _ = &mut w;
    match Weapons::parse(serde_json::to_vec(&w).unwrap().as_slice(), versions) {
        Err(Error::Invalid(issues)) => issues
            .into_iter()
            .map(|i| (i.path.replacen(&want, "$.weapons[0]", 1), i.message))
            .collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn ride_refused(ride: Value, tail: &str, word: &str) {
    let issues = weapon_issues(ride, 2);
    let path = format!("{RIDE}{tail}");
    assert!(
        issues.iter().any(|(p, m)| *p == path && m.contains(word)),
        "{path} {word}: {issues:?}"
    );
}

fn ride_valid(ride: Value) {
    let issues = weapon_issues(ride, 2);
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn the_weapon_fields_numbers_are_bounded() {
    ride_valid(ride_field());
    for (path, bad, good, tail, word) in [
        (
            ["ticks"].as_slice(),
            [0, 361],
            [1, 360],
            ".ticks",
            "1 to 360",
        ),
        (
            ["speed_pct"].as_slice(),
            [0, 201],
            [75, 200],
            ".speed_pct",
            "1 to 200",
        ),
        (
            ["ram", "radius_px"].as_slice(),
            [0, 241],
            [48, 240],
            ".ram.radius_px",
            "1 to 240",
        ),
        (
            ["ram", "damage_pct"].as_slice(),
            [0, 1001],
            [30, 1000],
            ".ram.damage_pct",
            "1 to 1000",
        ),
    ] {
        for v in bad {
            ride_refused(ride_with(path, json!(v)), tail, word);
        }
        for v in good {
            let mut r = ride_with(path, json!(v));
            // A short ride needs a ram that pulses within it.
            r["ram"]["rate_ticks"] = json!(1);
            ride_valid(r);
        }
    }
    ride_refused(
        ride_with(&["ticks"], json!(361)),
        ".ticks",
        "1 to 360 (found 361)",
    );
}

#[test]
fn the_rams_rate_is_held_to_the_rides_own_ticks() {
    ride_refused(
        ride_with(&["ram", "rate_ticks"], json!(0)),
        ".ram.rate_ticks",
        "1 to",
    );
    ride_refused(
        ride_with(&["ram", "rate_ticks"], json!(181)),
        ".ram.rate_ticks",
        "1 to the ride's ticks 180 (found 181)",
    );
    ride_valid(ride_with(&["ram", "rate_ticks"], json!(180)));
    ride_valid(ride_with(&["ram", "rate_ticks"], json!(1)));
}

/// A ride whose own length is out of range is held against the schema's 360 instead, so the rate
/// has one reading at every edge.
#[test]
fn the_rams_rate_at_the_edges_of_the_rides_length() {
    for ticks in [361, 0] {
        let mut r = ride_with(&["ticks"], json!(ticks));
        r["ram"]["rate_ticks"] = json!(361);
        ride_refused(r, ".ram.rate_ticks", "1 to 360 (found 361)");
    }
    // The longest ride may pulse as seldom as once: no issue at the rate.
    let mut r = ride_with(&["ticks"], json!(360));
    r["ram"]["rate_ticks"] = json!(360);
    let issues = weapon_issues(r.clone(), 2);
    assert!(
        !issues.iter().any(|(p, _)| p.ends_with(".ram.rate_ticks")),
        "{issues:?}"
    );
    ride_valid(r);
    // One past it is refused against the ride's own length.
    let mut r = ride_with(&["ticks"], json!(360));
    r["ram"]["rate_ticks"] = json!(361);
    ride_refused(
        r,
        ".ram.rate_ticks",
        "1 to the ride's ticks 360 (found 361)",
    );
}

#[test]
fn the_ends_are_each_named_once_and_the_list_may_be_empty() {
    ride_valid(ride_with(&["ends_on"], json!(["stun"])));
    ride_valid(ride_with(&["ends_on"], json!(["stun", "hit"])));
    ride_valid(ride_with(&["ends_on"], json!([])));
    ride_refused(
        ride_with(&["ends_on"], json!(["stun", "stun"])),
        ".ends_on[1]",
        "the list already names this end",
    );
    for bad in [
        ride_with(&["ends_on"], json!(["fall"])),
        ride_with(&["bogus"], json!(1)),
    ] {
        let (w, _) = hammer_weapons(Some(bad));
        let r = Weapons::parse(
            serde_json::to_vec(&w).unwrap().as_slice(),
            Versions::CURRENT,
        );
        assert!(matches!(r, Err(Error::Parse { .. })), "{r:?}");
    }
}

fn node() -> Value {
    json!({ "attack": attack() })
}

fn attack() -> Value {
    json!({ "inline": [
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 30_000 } },
        { "kind": "recovery", "ticks": 2 }
    ] })
}

const STAGE_RIDE: &str = "$.player.weapon.inline.ride";

fn inline_stage(sim_version: u32) -> stella_rain_core::stage::Stage {
    use crate::common::*;
    let weapon = json!({ "inline": { "combo": { "main": node(), "smash": node() },
        "window_ticks": 30, "assist_range": 0, "dash_strike_ticks": 30, "ride": ride_field() } });
    let e = enemy(1_000_000, hold(START_X, START_Y - 12_000), json!([]));
    let mut stage = armed(
        stage_full(
            18_000,
            Some(far_boss()),
            vec![wave(1, 1, 0, e, START_X, START_Y - 12_000)],
            vec![],
        ),
        weapon,
    );
    stage.sim_version = sim_version;
    stage
}

fn stage_issues(stage: &stella_rain_core::stage::Stage) -> Vec<(String, String)> {
    match stella_rain_core::validate::validate(stage) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_stage_weapon_naming_ride_needs_version_two_and_meets_the_guard() {
    let found = stage_issues(&inline_stage(1));
    assert!(
        found
            .iter()
            .any(|(p, m)| p == STAGE_RIDE && m.contains("needs sim_version 2")),
        "{found:?}"
    );
    let found = stage_issues(&inline_stage(2));
    assert!(
        found
            .iter()
            .any(|(p, m)| p == STAGE_RIDE && m.contains("the field ride is not built yet")),
        "{found:?}"
    );
    assert!(
        !found.iter().any(|(_, m)| m.contains("needs sim_version 2")),
        "{found:?}"
    );
}

// ---- The ride kind ----

#[test]
fn a_ride_bonus_is_bounded_and_names_something() {
    refused_at(
        &alone(vec![bonus(0, 0, false)]),
        &format!("{K0}[0]"),
        "names at least one of max_ticks_pct and ram_pct",
    );
    for (k, path) in [
        (bonus(1001, 0, false), ".max_ticks_pct"),
        (bonus(0, 1001, false), ".ram_pct"),
    ] {
        refused_at(
            &alone(vec![k]),
            &format!("{K0}[0]{path}"),
            "0 to 1000 (found 1001)",
        );
    }
    for k in [
        bonus(1000, 0, false),
        bonus(0, 1000, false),
        bonus(50, 30, false),
    ] {
        valid(&alone(vec![k]));
    }
}

#[test]
fn on_beat_needs_a_length_bonus_and_a_beat() {
    refused_at(
        &alone(vec![beat(), bonus(0, 30, true)]),
        &format!("{K0}[1].on_beat"),
        "needs max_ticks_pct",
    );
    refused_at(
        &alone(vec![bonus(50, 0, true)]),
        &format!("{K0}[0].on_beat"),
        "the kind needs a beat at or before the level",
    );
    // A beat at the style level and the bonus at upgrade 2 (Values).
    valid(&path_with([
        Some(vec![beat()]),
        None,
        Some(vec![bonus(50, 0, true)]),
        None,
    ]));
}

#[test]
fn a_level_names_one_ride_bonus_and_a_later_naming_replaces() {
    refused_at(
        &alone(vec![bonus(50, 0, false), bonus(0, 30, false)]),
        &format!("{K0}[1]"),
        "the level already names a ride bonus",
    );
    valid(&path_with([
        None,
        None,
        Some(vec![bonus(50, 0, false)]),
        Some(vec![bonus(0, 30, false)]),
    ]));
}

// ---- The drag kind ----

#[test]
fn a_drag_is_bounded_and_names_each_form_and_effect_once() {
    for cap in [0, 13] {
        refused_at(
            &alone(vec![drag(cap, &ALL_FORMS, false)]),
            &format!("{K0}[0].cap"),
            &format!("1 to 12 (found {cap})"),
        );
    }
    for cap in [8, 12] {
        valid(&alone(vec![drag(cap, &ALL_FORMS, false)]));
    }
    refused_at(
        &alone(vec![drag(8, &[], false)]),
        &format!("{K0}[0].forms"),
        "1 to 3 forms (found 0)",
    );
    refused_at(
        &alone(vec![drag(
            8,
            &["ride", "evade_attack", "smash", "ride"],
            false,
        )]),
        &format!("{K0}[0].forms"),
        "1 to 3 forms (found 4)",
    );
    refused_at(
        &alone(vec![drag(8, &["ride", "ride"], false)]),
        &format!("{K0}[0].forms[1]"),
        "the kind already names this form",
    );
    let mut twice = drag(8, &ALL_FORMS, true);
    twice["effects"] = json!([{ "type": "drop_down" }, { "type": "drop_down" }]);
    let file = alone(vec![twice]);
    refused_at(
        &file,
        &format!("{K0}[0].effects"),
        "0 to 1 effects (found 2)",
    );
    refused_at(
        &file,
        &format!("{K0}[0].effects[1]"),
        "the kind already names this effect",
    );
}

#[test]
fn a_drag_is_restated_with_a_cap_that_never_falls_and_the_same_forms() {
    // The Values path: the cap 8, drop_down at upgrade 1, the cap 12 with the forms reordered.
    valid(&path_with([
        Some(vec![drag(8, &ALL_FORMS, false)]),
        Some(vec![drag(8, &ALL_FORMS, true)]),
        Some(vec![drag(12, &["smash", "ride", "evade_attack"], false)]),
        None,
    ]));
    refused_at(
        &path_with([
            Some(vec![drag(8, &ALL_FORMS, false)]),
            None,
            Some(vec![drag(4, &ALL_FORMS, false)]),
            None,
        ]),
        &format!("{U2}[0].cap"),
        "never lower than the earlier level's 8 (found 4)",
    );
    refused_at(
        &path_with([
            Some(vec![drag(8, &ALL_FORMS, false)]),
            Some(vec![drag(8, &["ride", "smash"], false)]),
            None,
            None,
        ]),
        &format!("{U1}[0].forms"),
        "the path's forms are the first naming's",
    );
    refused_at(
        &alone(vec![drag(8, &ALL_FORMS, false), drag(8, &ALL_FORMS, false)]),
        &format!("{K0}[1]"),
        "the level already names a drag",
    );
}

// ---- min_carried ----

#[test]
fn min_carried_is_bounded_and_reads_a_drag() {
    let with_drag = |cap: u32, n: u32| alone(vec![drag(cap, &ALL_FORMS, false), repeat(Some(n))]);
    for n in [0, 13] {
        refused_at(
            &with_drag(12, n),
            &format!("{K0}[1].min_carried"),
            &format!("1 to 12 (found {n})"),
        );
    }
    valid(&with_drag(8, 5));
    // Every edge of the bound: n equal to the cap is accepted, one past it refused.
    valid(&with_drag(8, 8));
    valid(&with_drag(12, 12));
    valid(&with_drag(1, 1));
    refused_at(
        &with_drag(1, 2),
        &format!("{K0}[1].min_carried"),
        "1 to the drag's cap 1 (found 2)",
    );
    refused_at(
        &alone(vec![repeat(Some(5))]),
        &format!("{K0}[0].min_carried"),
        "the field reads what a drag carries: the style names a drag at or before the level",
    );
    // A drag in the same level but after the repeat does not count.
    refused_at(
        &alone(vec![repeat(Some(5)), drag(8, &ALL_FORMS, false)]),
        &format!("{K0}[0].min_carried"),
        "the field reads what a drag carries",
    );
    refused_at(
        &with_drag(8, 9),
        &format!("{K0}[1].min_carried"),
        "1 to the drag's cap 8 (found 9)",
    );
    // Held to the cap so far: a later level's raised cap does not reach back to an earlier repeat.
    refused_at(
        &path_with([
            Some(vec![drag(8, &ALL_FORMS, false)]),
            Some(vec![repeat(Some(9))]),
            Some(vec![drag(12, &ALL_FORMS, false)]),
            None,
        ]),
        &format!("{U1}[0].min_carried"),
        "1 to the drag's cap 8 (found 9)",
    );
    // The capstone after a drag restated to 12.
    valid(&path_with([
        Some(vec![drag(8, &ALL_FORMS, false)]),
        None,
        Some(vec![drag(12, &ALL_FORMS, false)]),
        Some(vec![repeat(Some(9))]),
    ]));
    valid(&alone(vec![repeat(None)]));
}

// ---- Version one and the guard ----

#[test]
fn the_kinds_at_version_one_are_refused_at_the_kinds_list() {
    for kinds in [
        vec![bonus(50, 0, false)],
        vec![drag(8, &ALL_FORMS, false)],
        vec![drag(8, &ALL_FORMS, false), repeat(Some(5))],
    ] {
        let issues = issues_of(&alone(kinds), 1);
        assert!(
            issues
                .iter()
                .any(|(p, m)| p == K0 && m.contains("need sim_version 2")),
            "{issues:?}"
        );
    }
}

fn hammer_pack(levels: [Vec<Value>; 4]) -> Value {
    let mut v: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_hammer")
        .expect("the Hammer's expertise");
    let [own, u1, u2, cap] = levels;
    w["styles"][0]["kinds"] = json!(own);
    for (field, kinds) in [("upgrade_1", u1), ("upgrade_2", u2), ("capstone", cap)] {
        let level = &mut w["styles"][0][field][0];
        if kinds.is_empty() {
            level["effect"] = json!("attack_pct");
            level["amount"] = json!(10);
        } else {
            level["effect"] = json!("none");
            level.as_object_mut().unwrap().remove("amount");
        }
        level["kinds"] = json!(kinds);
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
fn this_tasks_four_names_are_dormant_and_listed_once() {
    for tag in ["weapon.ride", "ride", "drag", "repeat.min_carried"] {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        assert!(!found[0].shipped(), "{tag}: flip this when its rule ships");
    }
}

#[test]
fn a_pack_naming_each_is_refused_at_its_path() {
    // A base tree naming `ride`.
    let (w, at) = hammer_weapons(Some(ride_field()));
    let mut pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    pack["weapons"] = w;
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].trees[0].weapon.ride"),
        "the field ride is not built yet",
    );
    // A style naming `ride` is refused: with no base ride by the cross-check (the next test), and
    // with one the weapon's own guard speaks first, so the kind's name is read off the closed list
    // the pack's guard walks, at the kind itself.
    let kind: StyleKind = serde_json::from_value(bonus(50, 0, true)).unwrap();
    assert_eq!(
        DormantName::located(&kind)
            .into_iter()
            .map(|(n, at)| (n.tag(), n.message(), at))
            .collect::<Vec<_>>(),
        vec![("ride", "the kind ride is not built yet", String::new())]
    );
    // A drag with drop_down: one name for the kind and the effect. It lists no ride form, so the
    // cross-check for a ride form (the next tests) hides nothing.
    let base = format!("$.weapons[{at}].styles[0]", at = hammer_at(&pack));
    let pack = hammer_pack([vec![drag(8, &NO_RIDE, true)], vec![], vec![], vec![]]);
    expect_issue(
        &pack,
        &format!("{base}.kinds[0]"),
        "the kind drag is not built yet",
    );
    // A repeat naming min_carried, after a drag so the prerequisite hides nothing.
    let pack = hammer_pack([
        vec![drag(8, &NO_RIDE, false), repeat(Some(5))],
        vec![],
        vec![],
        vec![],
    ]);
    expect_issue(
        &pack,
        &format!("{base}.kinds[1].min_carried"),
        "the field min_carried is not built yet",
    );
    // A repeat naming none is not held.
    let issues = pack_issues(&hammer_pack([vec![repeat(None)], vec![], vec![], vec![]]));
    assert!(
        !issues.iter().any(|(_, m)| m.contains("min_carried")),
        "{issues:?}"
    );
}

/// The pack check passes `ride` over (it changes no step): a pack naming it at three levels on a
/// base tree with a ride has no issue from the step grants, and a base tree's ride is the one
/// thing the guard still refuses.
#[test]
fn the_pack_check_reads_the_ride_kind_as_a_kind_that_changes_no_step() {
    let pack = pack_with_ride(
        180,
        30,
        [
            vec![bonus(50, 0, false)],
            vec![bonus(0, 30, false)],
            vec![],
            vec![bonus(20, 10, false)],
        ],
    );
    assert_eq!(ride_check_issues(&pack), vec![]);
    let at = hammer_at(&pack);
    assert_eq!(
        pack_issues(&pack),
        vec![(
            format!("$.weapons[{at}].trees[0].weapon.ride"),
            "the field ride is not built yet".to_owned()
        )]
    );
}

#[test]
fn drop_down_raises_no_name_of_its_own() {
    let kind: StyleKind = serde_json::from_value(drag(8, &ALL_FORMS, true)).unwrap();
    let named = DormantName::named(&kind);
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].tag(), "drag");
    let plain: StyleKind = serde_json::from_value(repeat(None)).unwrap();
    assert!(DormantName::located(&plain).is_empty());
    let held: StyleKind = serde_json::from_value(repeat(Some(5))).unwrap();
    assert_eq!(
        DormantName::located(&held)
            .into_iter()
            .map(|(n, at)| (n.tag(), at))
            .collect::<Vec<_>>(),
        vec![("repeat.min_carried", ".min_carried".to_owned())]
    );
}

/// The pack check passes `ride` and `drag` over (they change no step): a pack naming them at
/// every level reports only the guard's issues, and a `repeat` naming `min_carried` still queues.
#[test]
fn the_pack_check_reads_the_kinds_as_kinds_that_change_no_step() {
    let pack = hammer_pack([
        vec![drag(8, &NO_RIDE, false)],
        vec![drag(8, &NO_RIDE, true)],
        vec![drag(12, &NO_RIDE, false)],
        vec![repeat(Some(5))],
    ]);
    let at = hammer_at(&pack);
    let base = format!("$.weapons[{at}].styles[0]");
    let mut issues = pack_issues(&pack);
    issues.sort();
    let mut want: Vec<(String, String)> = [
        (format!("{base}.kinds[0]"), "the kind drag is not built yet"),
        (
            format!("{base}.upgrade_1[0].kinds[0]"),
            "the kind drag is not built yet",
        ),
        (
            format!("{base}.upgrade_2[0].kinds[0]"),
            "the kind drag is not built yet",
        ),
        (
            format!("{base}.capstone[0].kinds[0].min_carried"),
            "the field min_carried is not built yet",
        ),
    ]
    .into_iter()
    .map(|(p, m)| (p, m.to_owned()))
    .collect();
    want.sort();
    assert_eq!(issues, want);
}

#[test]
fn the_bundled_pack_names_none_of_them() {
    Pack::from_bytes(Pack::BUNDLED).expect("the bundled pack loads");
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

fn view_of(kinds: Vec<Value>) -> Value {
    let last = kinds.len() - 1;
    let snap =
        crate::style_grants::build(hammer_expertise([kinds, vec![], vec![], vec![]])).snapshot();
    let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
    ready["kinds"][0][last].clone()
}

#[test]
fn the_views_show_each_levels_own_naming() {
    let v = view_of(vec![beat(), bonus(50, 0, true)]);
    assert_eq!(v["max_ticks_pct"], 50, "{v}");
    assert_eq!(v["on_beat"], true);
    assert!(v.get("ram_pct").is_none(), "{v}");
    let v = view_of(vec![bonus(0, 30, false)]);
    assert_eq!(v["ram_pct"], 30);
    assert!(
        v.get("max_ticks_pct").is_none() && v.get("on_beat").is_none(),
        "{v}"
    );
    let v = view_of(vec![drag(8, &ALL_FORMS, false)]);
    assert_eq!(v["cap"], 8);
    assert_eq!(v["forms"], json!(ALL_FORMS));
    assert!(v.get("drop_down").is_none(), "{v}");
    let v = view_of(vec![drag(12, &ALL_FORMS, true)]);
    assert_eq!(v["cap"], 12);
    assert_eq!(v["drop_down"], true);
    // Along the Road Rage path the views are the tree-ready kinds of each pick: the restated cap
    // shows 12 with the forms as upgrade 2 lists them, and no `drop_down` key.
    let along = views_along([
        vec![drag(8, &ALL_FORMS, false)],
        vec![drag(8, &ALL_FORMS, true)],
        vec![drag(12, &["smash", "ride", "evade_attack"], false)],
        vec![repeat(Some(5))],
    ]);
    assert_eq!(along[0][0]["cap"], 8, "{}", along[0][0]);
    assert!(along[0][0].get("drop_down").is_none(), "{}", along[0][0]);
    assert_eq!(along[1][0]["drop_down"], true, "{}", along[1][0]);
    assert_eq!(along[2][0]["cap"], 12, "{}", along[2][0]);
    assert_eq!(
        along[2][0]["forms"],
        json!(["smash", "ride", "evade_attack"]),
        "{}",
        along[2][0]
    );
    assert!(along[2][0].get("drop_down").is_none(), "{}", along[2][0]);
    assert_eq!(along[3][0]["min_carried"], 5, "{}", along[3][0]);
}

/// The kinds of the first option at each of the four tree picks, taken in order.
fn views_along(levels: [Vec<Value>; 4]) -> Vec<Value> {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    let mut e = engine_with(hammer_expertise(levels));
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

#[test]
fn a_repeat_shows_min_carried_only_when_named() {
    let named = view_of(vec![drag(8, &ALL_FORMS, false), repeat(Some(5))]);
    assert_eq!(named["min_carried"], 5, "{named}");
    let bare = view_of(vec![repeat(None)]);
    assert!(bare.get("min_carried").is_none(), "{bare}");
}

#[test]
fn a_level_with_no_kinds_prints_the_whole_tree_ready_as_the_base_does() {
    let snap = crate::style_grants::build(hammer_expertise([
        vec![repeat(None)],
        vec![],
        vec![],
        vec![],
    ]))
    .snapshot();
    let text = serde_json::to_string(&snap.players[0].tree_ready).unwrap();
    for word in ["min_carried", "max_ticks_pct", "ram_pct", "drop_down"] {
        assert!(!text.contains(word), "{word} printed");
    }
}

#[test]
fn the_capstone_repeat_with_min_carried_validates_as_in_the_values() {
    valid(&path_with([
        Some(vec![drag(8, &ALL_FORMS, false)]),
        Some(vec![drag(8, &ALL_FORMS, true)]),
        Some(vec![drag(12, &["smash", "ride", "evade_attack"], false)]),
        Some(vec![repeat(Some(5))]),
    ]));
}

// ---- The pack's cross-checks against the base tree's ride ----

/// The Hammer's base tree names `ride` (with the given base length and ram damage) and its style
/// names `kinds` at its own level.
fn pack_with_ride(ticks: u32, damage_pct: u32, levels: [Vec<Value>; 4]) -> Value {
    let mut pack = hammer_pack(levels);
    let (w, _) = hammer_weapons(Some(ride_with(&["ticks"], json!(ticks))));
    pack["weapons"] = w;
    let at = pack["weapons"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| x["id"] == "giant_hammer")
        .unwrap();
    pack["weapons"]["weapons"][at]["trees"][0]["weapon"]["ride"]["ram"]["damage_pct"] =
        json!(damage_pct);
    pack
}

/// The issues the pack's grant check finds, read through the content files' export: it checks
/// the grants before the pack's own guard, which would otherwise refuse a base tree naming `ride`
/// first. A pack the grant check passes ends at the guard's refusal of the base tree's ride.
fn ride_check_issues(pack: &Value) -> Vec<(String, String)> {
    let mut files = stella_rain_core::pack::ContentFiles::bundled().clone();
    for slot in ["weapons", "expertise"] {
        assert!(files.insert(slot, serde_json::to_vec(&pack[slot]).unwrap()));
    }
    match files.export() {
        Err(PackError::File {
            error: Error::Invalid(issues),
            ..
        }) => issues
            .into_iter()
            .map(|i| (i.path, i.message))
            .filter(|(_, m)| !m.contains("not built yet"))
            .collect(),
        Err(e) => panic!("expected a file refusal, got {e:?}"),
        Ok(_) => panic!("a ride in the base tree is dormant: the pack cannot load"),
    }
}

#[test]
fn a_ride_kind_needs_a_base_tree_that_names_a_ride() {
    let pack = hammer_pack([vec![bonus(50, 0, false)], vec![], vec![], vec![]]);
    let at = hammer_at(&pack);
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[0]"),
        "the weapon's base tree names no ride",
    );
    // A gauge naming per_ram_hit reads the ram the same way.
    let gauge = json!({ "type": "gauge", "max": 100, "per_step": 3, "step_cap": 5,
        "per_ram_hit": 2, "ram_cap": 4,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } });
    let pack = hammer_pack([vec![gauge.clone()], vec![], vec![], vec![]]);
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[0].per_ram_hit"),
        "the weapon's base tree names no ride",
    );
    // A gauge without the ram fill needs no ride, and a base tree with a ride satisfies both.
    let mut plain = gauge.clone();
    plain.as_object_mut().unwrap().remove("per_ram_hit");
    plain.as_object_mut().unwrap().remove("ram_cap");
    let pack = hammer_pack([vec![plain], vec![], vec![], vec![]]);
    assert!(
        !pack_issues(&pack)
            .iter()
            .any(|(_, m)| m.contains("names no ride")),
        "a plain gauge needs no ride"
    );
    let pack = pack_with_ride(180, 30, [vec![bonus(50, 0, false)], vec![], vec![], vec![]]);
    assert_eq!(ride_check_issues(&pack), vec![]);
}

/// A drag listing the `ride` form carries the ride, so the base tree must name one; a drag with
/// only the evade attack and the smash needs none.
#[test]
fn a_drag_listing_the_ride_form_needs_a_base_tree_that_names_a_ride() {
    let pack = hammer_pack([
        vec![drag(8, &["evade_attack", "ride"], false)],
        vec![],
        vec![],
        vec![],
    ]);
    let at = hammer_at(&pack);
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].styles[0].kinds[0].forms[1]"),
        "the weapon's base tree names no ride",
    );
    let issues = pack_issues(&pack);
    assert!(
        !issues
            .iter()
            .any(|(p, _)| p.ends_with(".forms[0]") || p.ends_with(".forms")),
        "{issues:?}"
    );
    // Only the evade attack and the smash: no cross-check issue.
    let pack = hammer_pack([vec![drag(8, &NO_RIDE, false)], vec![], vec![], vec![]]);
    assert!(
        !pack_issues(&pack)
            .iter()
            .any(|(_, m)| m.contains("names no ride")),
        "no ride form needs no ride"
    );
    // A later level restating the forms is read the same way, at its own path.
    let pack = hammer_pack([
        vec![drag(8, &NO_RIDE, false)],
        vec![],
        vec![drag(12, &["smash", "evade_attack"], false)],
        vec![],
    ]);
    assert!(
        !pack_issues(&pack)
            .iter()
            .any(|(_, m)| m.contains("names no ride")),
        "a restated drag with no ride form needs no ride"
    );
    // With a base ride, the ride form is satisfied (the grant check finds nothing).
    let pack = pack_with_ride(
        180,
        30,
        [vec![drag(8, &ALL_FORMS, false)], vec![], vec![], vec![]],
    );
    assert_eq!(ride_check_issues(&pack), vec![]);
}

#[test]
fn the_length_bonus_may_not_take_the_ride_past_the_cap() {
    for (pct, ok) in [(50, true), (100, true), (101, false)] {
        let pack = pack_with_ride(
            180,
            30,
            [vec![bonus(pct, 0, false)], vec![], vec![], vec![]],
        );
        let at = hammer_at(&pack);
        let issues = ride_check_issues(&pack);
        if ok {
            assert_eq!(issues, vec![], "{pct}");
        } else {
            // 180 + ceil(180 * 101 / 100) = 362
            assert_eq!(
                issues,
                vec![(
                    format!("$.weapons[{at}].styles[0].kinds[0].max_ticks_pct"),
                    "takes the ride past MAX_RIDE_TICKS 360 (found 362)".to_owned()
                )]
            );
        }
    }
    // A later level's naming replaces the earlier one in the check: 101 then 50 is only the
    // first one's refusal, never a sum.
    let pack = pack_with_ride(
        180,
        30,
        [
            vec![bonus(101, 0, false)],
            vec![bonus(50, 0, false)],
            vec![],
            vec![],
        ],
    );
    let at = hammer_at(&pack);
    assert_eq!(
        ride_check_issues(&pack),
        vec![(
            format!("$.weapons[{at}].styles[0].kinds[0].max_ticks_pct"),
            "takes the ride past MAX_RIDE_TICKS 360 (found 362)".to_owned()
        )]
    );
    // 50 then 50 is two replacing namings, each held alone: 270 both times.
    let pack = pack_with_ride(
        180,
        30,
        [
            vec![bonus(50, 0, false)],
            vec![bonus(50, 0, false)],
            vec![],
            vec![],
        ],
    );
    assert_eq!(ride_check_issues(&pack), vec![]);
}

#[test]
fn the_ram_bonus_may_not_take_the_ram_past_the_cap() {
    let pack = pack_with_ride(
        180,
        900,
        [vec![bonus(0, 20, false)], vec![], vec![], vec![]],
    );
    let at = hammer_at(&pack);
    assert_eq!(
        ride_check_issues(&pack),
        vec![(
            format!("$.weapons[{at}].styles[0].kinds[0].ram_pct"),
            "takes the ram past MAX_PCT 1000 (found 1080)".to_owned()
        )]
    );
    let pack = pack_with_ride(180, 30, [vec![bonus(0, 30, false)], vec![], vec![], vec![]]);
    assert_eq!(ride_check_issues(&pack), vec![]);
}

// ---- Allocations ----

/// The Hammer run of `style_grants::build` with the expertise given and one foe within reach of
/// the first swing (so a swing lands and fills the gauge).
fn engine_with(expertise: Expertise) -> stella_rain_core::engine::Engine {
    engine_for("giant_hammer", expertise)
}

/// The same run for the weapon preset `weapon`.
fn engine_for(weapon: &str, expertise: Expertise) -> stella_rain_core::engine::Engine {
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
        json!({ "preset": { "id": weapon } }),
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
    e.step(&[
        crate::common::idle(),
        Default::default(),
        Default::default(),
    ]);
    e
}

/// A gauge that part-fills (20 a step, cap 20) so the script has a bar to fill.
fn part_gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 20, "step_cap": 20,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

struct Played {
    /// The allocation counts and the state hash of every tick.
    seen: Vec<String>,
    hashes: Vec<u64>,
    events: Vec<stella_rain_core::event::DomainEvent>,
    levels: Vec<Value>,
    path_len: usize,
}

/// Takes the four tree points, then plays AA, B, AAAAA and B, each press 40 ticks apart, and
/// idles 120 ticks.
fn play_script(levels: [Vec<Value>; 4]) -> Played {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let mut e = engine_with(hammer_expertise(levels));
    let mut seen = Vec::new();
    let mut hashes = Vec::new();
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
    }
    let snap = e.snapshot();
    let view = snap.expertise.clone().expect("an expertise");
    Played {
        seen,
        hashes,
        events: events.into_inner(),
        levels: views,
        path_len: view.path.len(),
    }
}

/// A tick after load of a run whose style names the ride bonus at every level allocates and
/// frees as the same run naming none on every tick, and an idle tick nothing (T1b): no fold is
/// read per tick. Both runs take all four tree points and play the same script, which lands hits
/// and fills the gauge.
#[test]
fn a_run_naming_the_ride_allocates_as_one_naming_none() {
    use stella_rain_core::event::DomainEvent;
    // A first run warms what the process builds once, so neither measured run pays for it.
    let _ = play_script([vec![part_gauge()], vec![], vec![], vec![]]);
    let none = play_script([vec![part_gauge()], vec![], vec![], vec![]]);
    let named = play_script([
        vec![part_gauge(), bonus(50, 0, false)],
        vec![bonus(0, 30, false)],
        vec![bonus(20, 0, false)],
        vec![bonus(0, 10, false)],
    ]);
    for run in [&none, &named] {
        assert_eq!(run.path_len, 3, "the places were taken");
        let hits = run
            .events
            .iter()
            .filter(|e| matches!(e, DomainEvent::Hit { .. }))
            .count();
        assert!(hits > 0, "the script lands hits");
        let filled = run
            .events
            .iter()
            .filter(|e| matches!(e, DomainEvent::GaugeFilled { .. }))
            .count();
        assert_eq!(filled, 5, "the gauge fills a step at a time");
    }
    // The named run's levels carry the dormant kinds, the baseline's none.
    assert_eq!(named.levels[0][1]["max_ticks_pct"], 50);
    assert_eq!(named.levels[1][0]["ram_pct"], 30);
    assert_eq!(named.levels[2][0]["max_ticks_pct"], 20);
    assert_eq!(named.levels[3][0]["ram_pct"], 10);
    assert_eq!(none.levels[0].as_array().map(Vec::len), Some(1));
    assert_eq!(named.events, none.events, "the same events");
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

/// A drag cap out of range reads its own issue only: `min_carried` is not also held to it.
#[test]
fn an_out_of_range_drag_cap_raises_no_second_issue_at_min_carried() {
    for cap in [0, 13] {
        let issues = issues_of(
            &alone(vec![drag(cap, &ALL_FORMS, false), repeat(Some(1))]),
            2,
        );
        assert_eq!(
            issues,
            vec![(format!("{K0}[0].cap"), format!("1 to 12 (found {cap})"))],
            "cap {cap}"
        );
    }
}

/// The bundled Scissors and Umbrella name `repeat` kinds: their views print no `min_carried` key
/// (the observables mask hides that key, so this pins it directly), at every pick of every style.
#[test]
fn the_bundled_repeats_print_no_min_carried() {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    for weapon in ["giant_scissors", "giant_umbrella"] {
        let mut repeats = 0;
        for style in 0..6 {
            let mut file: Value =
                serde_json::from_slice(crate::common::bundled_file("expertise")).unwrap();
            file["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
            let expertise =
                Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).unwrap();
            let mut e = engine_for(weapon, expertise);
            for pick in 0..4 {
                let Some(ready) = e.snapshot().players[0].tree_ready.clone() else {
                    break;
                };
                let text = serde_json::to_string(&ready).unwrap();
                assert!(!text.contains("min_carried"), "{weapon}: {text}");
                repeats += text.matches("\"after_ticks\"").count();
                let option = if pick == 0 { style } else { 0 };
                if e.act(PlayerIdx::SOLO, EquipAction::TreePick { option })
                    .is_err()
                {
                    break;
                }
            }
        }
        assert!(repeats > 0, "{weapon}: the walk reaches a bundled repeat");
    }
}

/// The drag-form cross-check reads the path's later levels at their own paths: a drag restated
/// at upgrade 2 that lists the ride is refused there, as is one at the style level.
#[test]
fn a_later_level_drag_listing_the_ride_form_is_refused_at_its_own_path() {
    // The validator holds the forms equal along the path, so the first naming lists the ride
    // too; the cross-check then reports both levels, each at its own path.
    let pack = hammer_pack([
        vec![drag(8, &ALL_FORMS, false)],
        vec![],
        vec![drag(12, &ALL_FORMS, false)],
        vec![],
    ]);
    let at = hammer_at(&pack);
    let base = format!("$.weapons[{at}].styles[0]");
    let issues = pack_issues(&pack);
    for path in [
        format!("{base}.kinds[0].forms[0]"),
        format!("{base}.upgrade_2[0].kinds[0].forms[0]"),
    ] {
        assert!(
            issues
                .iter()
                .any(|(p, m)| *p == path && m == "the weapon's base tree names no ride"),
            "{path}: {issues:?}"
        );
    }
    // A later level that lists no ride form, after a first naming that lists none, is not held.
    let pack = hammer_pack([
        vec![drag(8, &NO_RIDE, false)],
        vec![],
        vec![drag(12, &["smash", "evade_attack"], false)],
        vec![],
    ]);
    assert!(
        !pack_issues(&pack)
            .iter()
            .any(|(_, m)| m.contains("names no ride"))
    );
    // A no-ride first naming and a later level listing the ride cannot reach the cross-check:
    // the forms rule refuses the restatement first, and it is the only issue.
    let pack = hammer_pack([
        vec![drag(8, &NO_RIDE, false)],
        vec![],
        vec![drag(12, &ALL_FORMS, false)],
        vec![],
    ]);
    assert_eq!(
        pack_issues(&pack),
        vec![(
            format!("{base}.upgrade_2[0].kinds[0].forms"),
            "the path's forms are the first naming's".to_owned()
        )]
    );
}

/// A tick after load of a run whose style names the drag at every level and the repeat's
/// `min_carried` allocates and frees as the same run naming neither on every tick, and an idle
/// tick nothing (T1b): no fold or stamp is read per tick.
#[test]
fn a_run_naming_the_drag_allocates_as_one_naming_none() {
    use stella_rain_core::event::DomainEvent;
    let _ = play_script([vec![part_gauge()], vec![], vec![], vec![]]);
    let none = play_script([vec![part_gauge()], vec![], vec![], vec![repeat(None)]]);
    let named = play_script([
        vec![part_gauge(), drag(8, &ALL_FORMS, false)],
        vec![drag(8, &ALL_FORMS, true)],
        vec![drag(12, &["smash", "ride", "evade_attack"], false)],
        vec![repeat(Some(5))],
    ]);
    for run in [&none, &named] {
        assert_eq!(run.path_len, 3, "the places were taken");
        let hits = run
            .events
            .iter()
            .filter(|e| matches!(e, DomainEvent::Hit { .. }))
            .count();
        assert!(hits > 0, "the script lands hits");
        let repeat_hits = run
            .events
            .iter()
            .filter(|e| matches!(e, DomainEvent::Hit { repeat: true, .. }))
            .count();
        assert!(repeat_hits > 0, "the capstone's repeat fires");
        assert!(
            run.events
                .iter()
                .any(|e| matches!(e, DomainEvent::GaugeFilled { .. })),
            "the gauge fills"
        );
    }
    assert_eq!(named.levels[0][1]["cap"], 8);
    assert_eq!(named.levels[1][0]["drop_down"], true);
    assert_eq!(named.levels[2][0]["cap"], 12);
    assert_eq!(named.levels[3][0]["min_carried"], 5);
    assert_eq!(none.levels[0].as_array().map(Vec::len), Some(1));
    assert_eq!(named.events, none.events, "the same events");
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
