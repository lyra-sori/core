//! The Staff's cycle, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the weapon field
//! `element_cycle`, the style kind `element_of` and the spirit repeat's `element`. These tests
//! pin their bounds (read from the schema, never by text), the once-per and restate rules, the
//! pack cross-checks against the base tree, the guard that refuses them until their rule ships
//! and the views. Test code only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{DormantName, Expertise, StyleKind, StyleKindName};
use stella_rain_core::limits::MAX_CYCLE_LEN;
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;
use stella_rain_core::weapons::Weapons;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";
const U2: &str = "$.weapons[0].styles[0].upgrade_2[0].kinds";

const SEVEN: [&str; 7] = ["pyro", "hydro", "electro", "cryo", "anemo", "geo", "dendro"];

// ---- Data builders ----

fn cycle_field(elements: &[&str]) -> Value {
    json!({ "elements": elements })
}

fn values_cycle() -> Value {
    cycle_field(&["pyro", "hydro", "electro", "cryo"])
}

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 3, "step_cap": 5,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn of_steps(source: Value, steps: Value) -> Value {
    json!({ "type": "element_of", "source": source, "steps": steps })
}

fn of_gauge(source: Value) -> Value {
    json!({ "type": "element_of", "source": source, "full_gauge": true })
}

fn spirit_with(entry: Value) -> Value {
    json!({ "type": "spirit", "decay_ticks": 1200, "levels": [[], [entry], []] })
}

fn smash_repeat(element: Option<&str>) -> Value {
    let mut r = json!({ "after_ticks": 20, "repeat_pct": 20 });
    if let Some(e) = element {
        r["element"] = json!(e);
    }
    json!({ "type": "smash_repeat", "repeats": [r] })
}

fn parse_at(v: &Value, sim_version: u32) -> Result<Expertise, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Expertise::parse(v.to_string().as_bytes(), versions)
}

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

fn expertise_schema() -> Value {
    schema_of::<stella_rain_core::expertise::ExpertiseFile>()
}

fn weapons_schema() -> Value {
    schema_of::<stella_rain_core::weapons::WeaponsFile>()
}

fn def_list(schema: &Value, def: &str) -> Vec<Value> {
    schema["$defs"][def]["oneOf"]
        .as_array()
        .or_else(|| schema["$defs"][def]["enum"].as_array())
        .unwrap_or_else(|| panic!("no list {def}"))
        .clone()
}

// ---- Round trips and schema ----

fn hammer_weapons(cycle: Option<Value>) -> (Value, usize) {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let mut w = pack["weapons"].clone();
    let at = w["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| x["id"] == "giant_hammer")
        .unwrap();
    if let Some(c) = cycle {
        w["weapons"][at]["trees"][0]["weapon"]["element_cycle"] = c;
    }
    (w, at)
}

#[test]
fn the_weapon_field_round_trips_byte_for_byte() {
    let (w, at) = hammer_weapons(Some(values_cycle()));
    let file: stella_rain_core::weapons::WeaponsFile = serde_json::from_value(w).expect("parses");
    let out = serde_json::to_value(&file).unwrap();
    assert_eq!(
        out["weapons"][at]["trees"][0]["weapon"]["element_cycle"],
        values_cycle()
    );
}

#[test]
fn the_kinds_round_trip_and_absent_fills_stay_absent() {
    for k in [
        of_steps(json!("last_smash"), json!("normals")),
        of_gauge(json!("cycle")),
        of_steps(json!({ "fixed": "geo" }), json!(["main", "smash"])),
        spirit_with(smash_repeat(Some("next")).clone()),
        spirit_with(smash_repeat(None)),
    ] {
        let kind: StyleKind = serde_json::from_value(k.clone()).unwrap();
        assert_eq!(serde_json::to_value(&kind).unwrap(), k);
    }
    let steps = serde_json::to_value(
        serde_json::from_value::<StyleKind>(of_steps(json!("cycle"), json!("normals"))).unwrap(),
    )
    .unwrap();
    assert!(steps.get("full_gauge").is_none(), "{steps}");
    let gauge = serde_json::to_value(
        serde_json::from_value::<StyleKind>(of_gauge(json!("cycle"))).unwrap(),
    )
    .unwrap();
    assert!(gauge.get("steps").is_none(), "{gauge}");
    let plain = serde_json::to_value(
        serde_json::from_value::<StyleKind>(spirit_with(smash_repeat(None))).unwrap(),
    )
    .unwrap();
    assert!(!plain.to_string().contains("element"), "{plain}");
    // A weapon naming no cycle serialises without the key.
    let (w, at) = hammer_weapons(None);
    let file: stella_rain_core::weapons::WeaponsFile = serde_json::from_value(w).unwrap();
    let out = serde_json::to_value(&file).unwrap();
    assert!(
        out["weapons"][at]["trees"][0]["weapon"]
            .get("element_cycle")
            .is_none()
    );
}

#[test]
fn the_bundled_pack_serialises_without_the_new_names() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let file: stella_rain_core::expertise::ExpertiseFile =
        serde_json::from_value(pack["expertise"].clone()).unwrap();
    let mut text = serde_json::to_value(&file).unwrap().to_string();
    let weapons: stella_rain_core::weapons::WeaponsFile =
        serde_json::from_value(pack["weapons"].clone()).unwrap();
    text += &serde_json::to_value(&weapons).unwrap().to_string();
    for word in ["element_cycle", "element_of", "\"element\""] {
        assert!(!text.contains(word), "{word} serialised");
    }
}

#[test]
fn the_schema_names_the_bounds() {
    let w = weapons_schema();
    let elements = &w["$defs"]["ElementCycle"]["properties"]["elements"];
    assert_eq!(elements["minItems"], 1, "{elements}");
    assert_eq!(elements["maxItems"], u64::from(MAX_CYCLE_LEN), "{elements}");
    assert_eq!(elements["maxItems"], 4);
    // The items are every DamageType tag: ten, so the schema alone does not exclude `slash`.
    let items = &w["$defs"]["ElementCycle"]["properties"]["elements"]["items"];
    let name = items["$ref"].as_str().unwrap().rsplit('/').next().unwrap();
    assert_eq!(def_list(&w, name).len(), 10);
    let e = expertise_schema();
    let source = def_list(&e, "ElementSource");
    assert_eq!(source.len(), 3, "{source:?}");
    let tags: Vec<String> = source
        .iter()
        .map(|s| {
            s.as_str()
                .map(str::to_owned)
                .or_else(|| s["const"].as_str().map(str::to_owned))
                .or_else(|| s["required"][0].as_str().map(str::to_owned))
                .unwrap()
        })
        .collect();
    assert_eq!(tags, ["cycle", "last_smash", "fixed"]);
    let repeat = def_list(&e, "RepeatElement");
    assert_eq!(repeat, vec![json!("next")]);
}

#[test]
fn there_are_thirty_four_kinds_and_the_newest_is_element_of() {
    let tags: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
    assert_eq!(tags.len(), 34);
    assert_eq!(tags[31], "ride");
    assert_eq!(tags[32], "drag");
    assert_eq!(tags[33], "element_of");
}

// ---- The weapon field ----

const CYCLE: &str = "$.weapons[0].trees[0].weapon.element_cycle";

fn weapon_issues(cycle: Value, sim_version: u32) -> Vec<(String, String)> {
    let (w, at) = hammer_weapons(Some(cycle));
    let want = format!("$.weapons[{at}]");
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    match Weapons::parse(serde_json::to_vec(&w).unwrap().as_slice(), versions) {
        Err(Error::Invalid(issues)) => issues
            .into_iter()
            .map(|i| (i.path.replacen(&want, "$.weapons[0]", 1), i.message))
            .collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn cycle_refused(elements: &[&str], tail: &str, word: &str) {
    let issues = weapon_issues(cycle_field(elements), 2);
    let path = format!("{CYCLE}{tail}");
    assert!(
        issues.iter().any(|(p, m)| *p == path && m.contains(word)),
        "{path} {word}: {issues:?}"
    );
}

fn cycle_valid(elements: &[&str]) {
    let issues = weapon_issues(cycle_field(elements), 2);
    assert!(issues.is_empty(), "{elements:?}: {issues:?}");
}

#[test]
fn the_cycle_is_one_to_four_elements() {
    cycle_refused(&[], ".elements", "1 to 4 elements (found 0)");
    cycle_valid(&["pyro"]);
    cycle_valid(&["pyro", "hydro", "electro", "cryo"]);
    cycle_refused(
        &["pyro", "hydro", "electro", "cryo", "anemo"],
        ".elements",
        "1 to 4 elements (found 5)",
    );
    for e in SEVEN {
        cycle_valid(&[e]);
    }
}

#[test]
fn the_cycle_holds_elements_not_attack_types_and_none_twice() {
    for t in ["slash", "pierce", "strike"] {
        cycle_refused(&[t], ".elements[0]", "an element, not an attack type");
    }
    cycle_refused(
        &["pyro", "slash"],
        ".elements[1]",
        "an element, not an attack type",
    );
    cycle_refused(
        &["pyro", "pyro"],
        ".elements[1]",
        "the cycle already names this element",
    );
    cycle_refused(
        &["pyro", "hydro", "pyro"],
        ".elements[2]",
        "the cycle already names this element",
    );
    cycle_valid(&["anemo", "geo", "dendro", "pyro"]);
}

#[test]
fn an_unknown_element_or_key_is_the_parsers() {
    for bad in [
        json!({ "elements": ["plasma"] }),
        json!({ "elements": ["pyro"], "extra": 1 }),
    ] {
        let (w, _) = hammer_weapons(Some(bad));
        let r = Weapons::parse(
            serde_json::to_vec(&w).unwrap().as_slice(),
            Versions::CURRENT,
        );
        assert!(r.is_err());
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

const STAGE_CYCLE: &str = "$.player.weapon.inline.element_cycle";

fn inline_stage(sim_version: u32) -> stella_rain_core::stage::Stage {
    use crate::common::*;
    let weapon = json!({ "inline": { "combo": { "main": node(), "smash": node() },
        "window_ticks": 30, "assist_range": 0, "dash_strike_ticks": 30,
        "element_cycle": values_cycle() } });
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
fn a_stage_weapon_naming_the_cycle_needs_version_two_and_meets_the_guard() {
    let found = stage_issues(&inline_stage(1));
    assert!(
        found
            .iter()
            .any(|(p, m)| p == STAGE_CYCLE && m.contains("needs sim_version 2")),
        "{found:?}"
    );
    let found = stage_issues(&inline_stage(2));
    assert!(
        found.iter().any(
            |(p, m)| p == STAGE_CYCLE && m.contains("the field element_cycle is not built yet")
        ),
        "{found:?}"
    );
    assert!(
        !found.iter().any(|(_, m)| m.contains("needs sim_version 2")),
        "{found:?}"
    );
}

// ---- The kinds ----

#[test]
fn a_fixed_source_is_an_element() {
    for t in ["slash", "pierce", "strike"] {
        let f = alone(vec![of_steps(json!({ "fixed": t }), json!("normals"))]);
        refused_at(
            &f,
            &format!("{K0}[0].source"),
            "an element, not an attack type",
        );
    }
    for e in SEVEN {
        valid(&alone(vec![of_steps(
            json!({ "fixed": e }),
            json!("normals"),
        )]));
    }
    valid(&alone(vec![of_steps(json!("cycle"), json!("normals"))]));
    valid(&alone(vec![of_steps(
        json!("last_smash"),
        json!("smashes"),
    )]));
}

#[test]
fn one_selector_names_the_place() {
    let neither = json!({ "type": "element_of", "source": "cycle" });
    refused_at(
        &alone(vec![neither]),
        &format!("{K0}[0]"),
        "names one of steps and full_gauge",
    );
    let both = json!({ "type": "element_of", "source": "cycle", "steps": "normals",
        "full_gauge": true });
    let f = alone(vec![gauge(), both]);
    refused_at(
        &f,
        &format!("{K0}[1]"),
        "names one of steps and full_gauge, not both",
    );
}

#[test]
fn a_selected_path_is_one_to_six_presses() {
    let path = |n: usize| json!(vec!["main"; n]);
    refused_at(
        &alone(vec![of_steps(json!("cycle"), path(0))]),
        &format!("{K0}[0].steps"),
        "1 to 6 presses (found 0)",
    );
    valid(&alone(vec![of_steps(json!("cycle"), path(1))]));
    refused_at(
        &alone(vec![of_steps(json!("cycle"), path(7))]),
        &format!("{K0}[0].steps"),
        "1 to 6 presses (found 7)",
    );
    for g in ["normals", "smashes"] {
        valid(&alone(vec![of_steps(json!("cycle"), json!(g))]));
    }
}

#[test]
fn full_gauge_needs_a_gauge_at_or_before_the_level() {
    let text = "the kind reads the weapon gauge: the style names a gauge at or before the level";
    refused_at(
        &alone(vec![of_gauge(json!("cycle"))]),
        &format!("{K0}[0]"),
        text,
    );
    valid(&alone(vec![gauge(), of_gauge(json!("cycle"))]));
    refused_at(
        &alone(vec![of_gauge(json!("cycle")), gauge()]),
        &format!("{K0}[0]"),
        text,
    );
    valid(&path_with([
        Some(vec![gauge()]),
        None,
        Some(vec![of_gauge(json!("cycle"))]),
        None,
    ]));
}

#[test]
fn a_level_names_one_element_of_and_every_level_may() {
    let f = alone(vec![
        of_steps(json!("cycle"), json!("normals")),
        of_steps(json!("last_smash"), json!("normals")),
    ]);
    refused_at(
        &f,
        &format!("{K0}[1]"),
        "the level already names an element_of",
    );
    valid(&path_with([
        Some(vec![of_steps(json!("last_smash"), json!("normals"))]),
        None,
        Some(vec![gauge(), of_gauge(json!("cycle"))]),
        Some(vec![of_steps(
            json!({ "fixed": "geo" }),
            json!(["main", "smash"]),
        )]),
    ]));
}

#[test]
fn smash_repeat_element_is_a_closed_value_and_restates_by_index() {
    valid(&alone(vec![spirit_with(smash_repeat(Some("next")))]));
    let mut bad = smash_repeat(Some("next"));
    bad["repeats"][0]["element"] = json!("prev");
    assert!(parse_at(&alone(vec![spirit_with(bad)]), 2).is_err());
    // Restated at upgrade 1 listing smash_repeat at index 1 without `element`, then at upgrade 2
    // listing other effects only: both accepted.
    valid(&path_with([
        Some(vec![spirit_with(smash_repeat(Some("next")))]),
        Some(vec![spirit_with(smash_repeat(None))]),
        Some(vec![json!({ "type": "spirit", "decay_ticks": 1200,
            "levels": [[], [{ "type": "damage_pct", "pct": 10 }], []] })]),
        None,
    ]));
}

#[test]
fn the_kinds_at_version_one_are_refused_at_the_kinds_list() {
    for kinds in [
        vec![of_steps(json!({ "fixed": "geo" }), json!("normals"))],
        vec![spirit_with(smash_repeat(Some("next")))],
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

// ---- The guard and the pack ----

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
fn this_tasks_three_names_are_dormant_and_listed_once() {
    for tag in ["weapon.element_cycle", "element_of", "smash_repeat.element"] {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        assert!(!found[0].shipped(), "{tag}: flip this when its rule ships");
    }
}

#[test]
fn a_pack_naming_each_is_refused_at_its_path() {
    let (w, at) = hammer_weapons(Some(values_cycle()));
    let mut pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    pack["weapons"] = w;
    expect_issue(
        &pack,
        &format!("$.weapons[{at}].trees[0].weapon.element_cycle"),
        "the field element_cycle is not built yet",
    );
    // A kind with a fixed source needs no cycle: the guard speaks alone.
    let pack = hammer_pack([
        vec![of_steps(json!({ "fixed": "geo" }), json!("normals"))],
        vec![],
        vec![],
        vec![],
    ]);
    let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
    expect_issue(
        &pack,
        &format!("{base}.kinds[0]"),
        "the kind element_of is not built yet",
    );
    // The cycle source and the repeat's element cannot reach the pack's guard (a base tree with
    // the cycle meets the weapon's guard first, one without meets the cross-check): each name is
    // read off the closed list the guard walks.
    let kind: StyleKind = serde_json::from_value(of_gauge(json!("cycle"))).unwrap();
    assert_eq!(
        DormantName::located(&kind)
            .into_iter()
            .map(|(n, at)| (n.tag(), n.message(), at))
            .collect::<Vec<_>>(),
        vec![(
            "element_of",
            "the kind element_of is not built yet",
            String::new()
        )]
    );
    let kind: StyleKind = serde_json::from_value(spirit_with(smash_repeat(Some("next")))).unwrap();
    assert_eq!(
        DormantName::located(&kind)
            .into_iter()
            .map(|(n, at)| (n.tag(), n.message(), at))
            .collect::<Vec<_>>(),
        vec![(
            "smash_repeat.element",
            "the field element is not built yet",
            ".levels[1][0].repeats[0].element".to_owned()
        )]
    );
    let kind: StyleKind = serde_json::from_value(spirit_with(smash_repeat(None))).unwrap();
    assert!(DormantName::located(&kind).is_empty());
}

#[test]
fn the_pack_check_reads_element_of_as_a_kind_that_changes_no_step() {
    let pack = hammer_pack([
        vec![of_steps(json!({ "fixed": "geo" }), json!("normals"))],
        vec![of_steps(json!({ "fixed": "pyro" }), json!("normals"))],
        vec![],
        vec![of_steps(json!({ "fixed": "cryo" }), json!("normals"))],
    ]);
    let issues = pack_issues(&pack);
    let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
    for path in [
        format!("{base}.kinds[0]"),
        format!("{base}.upgrade_1[0].kinds[0]"),
        format!("{base}.capstone[0].kinds[0]"),
    ] {
        let here: Vec<_> = issues.iter().filter(|(p, _)| *p == path).collect();
        assert!(
            here.iter().all(|(_, m)| m.contains("not built yet")),
            "{path}: {here:?}"
        );
    }
}

#[test]
fn the_bundled_pack_names_none_of_them() {
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

// ---- The cross-checks ----

fn pack_with_cycle(cycle: Option<Value>, levels: [Vec<Value>; 4]) -> Value {
    let mut pack = hammer_pack(levels);
    let (w, _) = hammer_weapons(cycle);
    pack["weapons"] = w;
    pack
}

/// The issues the pack's grant check finds, read through the content files' export: it checks the
/// grants before the pack's own guard, which would otherwise refuse a base tree naming the cycle
/// first. A pack the grant check passes ends at a guard refusal, never `Ok`.
fn check_issues(pack: &Value) -> Vec<(String, String)> {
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
        Ok(_) => panic!("the dormant names cannot load"),
    }
}

const NO_CYCLE: &str = "the weapon's base tree names no element_cycle";

#[test]
fn a_cycle_or_last_smash_source_needs_a_base_tree_with_a_cycle() {
    let kinds = |s: Value| [vec![gauge(), of_gauge(s)], vec![], vec![], vec![]];
    for source in [json!("cycle"), json!("last_smash")] {
        let pack = pack_with_cycle(None, kinds(source.clone()));
        let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
        let got = check_issues(&pack);
        assert!(
            got.contains(&(format!("{base}.kinds[1].source"), NO_CYCLE.to_owned())),
            "{source}: {got:?}"
        );
        let pack = pack_with_cycle(Some(values_cycle()), kinds(source));
        assert_eq!(check_issues(&pack), vec![]);
    }
    // A fixed source needs none.
    let pack = pack_with_cycle(None, kinds(json!({ "fixed": "geo" })));
    assert_eq!(check_issues(&pack), vec![]);
}

#[test]
fn the_cross_check_reads_a_later_level_too() {
    let pack = pack_with_cycle(
        None,
        [
            vec![gauge()],
            vec![],
            vec![of_gauge(json!("cycle"))],
            vec![],
        ],
    );
    let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
    assert!(check_issues(&pack).contains(&(
        format!("{base}.upgrade_2[0].kinds[0].source"),
        NO_CYCLE.to_owned()
    )));
    let pack = pack_with_cycle(
        Some(values_cycle()),
        [
            vec![gauge()],
            vec![],
            vec![of_gauge(json!("cycle"))],
            vec![],
        ],
    );
    assert_eq!(check_issues(&pack), vec![]);
}

#[test]
fn a_spirit_repeat_element_needs_a_base_tree_with_a_cycle() {
    let spirit = spirit_with(smash_repeat(Some("next")));
    let pack = pack_with_cycle(None, [vec![spirit.clone()], vec![], vec![], vec![]]);
    let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
    assert!(check_issues(&pack).contains(&(
        format!("{base}.kinds[0].levels[1][0].repeats[0].element"),
        NO_CYCLE.to_owned()
    )));
    let pack = pack_with_cycle(None, [vec![], vec![spirit.clone()], vec![], vec![]]);
    assert!(check_issues(&pack).contains(&(
        format!("{base}.upgrade_1[0].kinds[0].levels[1][0].repeats[0].element"),
        NO_CYCLE.to_owned()
    )));
    let pack = pack_with_cycle(Some(values_cycle()), [vec![spirit], vec![], vec![], vec![]]);
    assert_eq!(check_issues(&pack), vec![]);
    // A repeat naming no element needs no cycle.
    let pack = pack_with_cycle(
        None,
        [
            vec![spirit_with(smash_repeat(None))],
            vec![],
            vec![],
            vec![],
        ],
    );
    assert_eq!(check_issues(&pack), vec![]);
}

#[test]
fn a_selected_step_must_reach_the_base_tree() {
    let pack = pack_with_cycle(
        None,
        [
            vec![of_steps(
                json!({ "fixed": "geo" }),
                json!(["main", "main", "main", "main", "main", "main"]),
            )],
            vec![],
            vec![],
            vec![],
        ],
    );
    let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
    assert!(
        check_issues(&pack).contains(&(
            format!("{base}.kinds[0].steps"),
            "no such step in the weapon's base tree".to_owned()
        )),
        "{:?}",
        check_issues(&pack)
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

fn view_of(kinds: Vec<Value>) -> Value {
    let last = kinds.len() - 1;
    let snap =
        crate::style_grants::build(hammer_expertise([kinds, vec![], vec![], vec![]])).snapshot();
    let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
    ready["kinds"][0][last].clone()
}

#[test]
fn the_views_show_each_levels_own_naming() {
    let v = view_of(vec![of_steps(json!("last_smash"), json!("normals"))]);
    assert_eq!(v["source"], "last_smash", "{v}");
    assert_eq!(v["steps"], "normals");
    assert!(v.get("full_gauge").is_none(), "{v}");
    let v = view_of(vec![gauge(), of_gauge(json!("cycle"))]);
    assert_eq!(v["source"], "cycle", "{v}");
    assert_eq!(v["full_gauge"], true);
    assert!(v.get("steps").is_none(), "{v}");
    let v = view_of(vec![of_steps(
        json!({ "fixed": "geo" }),
        json!(["main", "smash"]),
    )]);
    assert_eq!(v["source"], json!({ "fixed": "geo" }), "{v}");
}

fn repeats_of(v: &Value) -> Vec<Value> {
    fn walk(v: &Value, out: &mut Vec<Value>) {
        match v {
            Value::Object(m) => {
                if let Some(Value::Array(r)) = m.get("repeats")
                    && m.get("type").is_none_or(|t| t == "smash_repeat")
                {
                    out.extend(r.iter().filter(|e| e.get("after_ticks").is_some()).cloned());
                }
                m.values().for_each(|c| walk(c, out));
            }
            Value::Array(a) => a.iter().for_each(|c| walk(c, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(v, &mut out);
    out
}

#[test]
fn a_spirit_view_shows_the_repeats_element_only_when_named() {
    let v = view_of(vec![spirit_with(smash_repeat(Some("next")))]);
    let r = repeats_of(&v);
    assert_eq!(r.len(), 1, "{v}");
    assert_eq!(r[0]["element"], "next", "{v}");
    let v = view_of(vec![spirit_with(smash_repeat(None))]);
    let r = repeats_of(&v);
    assert_eq!(r.len(), 1, "{v}");
    assert!(r[0].get("element").is_none(), "{v}");
    // The Base's Debug text for a repeat with no element is what the digests read.
    let view: stella_rain_core::snapshot::SmashRepeatView =
        serde_json::from_value(r[0].clone()).unwrap();
    assert_eq!(
        format!("{view:?}"),
        "SmashRepeatView { after_ticks: 20, repeat_pct: 20, min_charge_level: None }"
    );
}
