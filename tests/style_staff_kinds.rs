//! The Staff's cycle, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the weapon field
//! `element_cycle` and the style kind `element_of`. These tests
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
}

#[test]
fn there_are_thirty_four_kinds_and_the_newest_is_element_of() {
    let tags: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
    // An intended pin of the closed list: the five reaction kinds follow `element_of`.
    assert_eq!(tags.len(), 41);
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
fn a_stage_weapon_naming_the_cycle_needs_version_two_and_then_loads() {
    let found = stage_issues(&inline_stage(1));
    assert!(
        found
            .iter()
            .any(|(p, m)| p == STAGE_CYCLE && m.contains("needs sim_version 2")),
        "{found:?}"
    );
    // The cycle's rule has shipped: no guard speaks at version 2.
    assert!(
        stella_rain_core::validate::validate(&inline_stage(2)).is_ok(),
        "{:?}",
        stella_rain_core::validate::validate(&inline_stage(2))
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
    valid(&alone(vec![of_steps(json!("cycle"), path(6))]));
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
fn the_kinds_at_version_one_are_refused_at_the_kinds_list() {
    {
        let kinds = vec![of_steps(json!({ "fixed": "geo" }), json!("normals"))];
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

#[test]
fn this_tasks_two_names_have_shipped_and_are_listed_once() {
    for tag in ["weapon.element_cycle", "element_of"] {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        assert!(found[0].shipped(), "{tag}");
    }
}

#[test]
fn a_pack_naming_each_loads() {
    let (w, _) = hammer_weapons(Some(values_cycle()));
    let mut pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    pack["weapons"] = w;
    assert_eq!(pack_issues(&pack), Vec::new());
    // A kind with a fixed source needs no cycle.
    let pack = hammer_pack([
        vec![of_steps(json!({ "fixed": "geo" }), json!("normals"))],
        vec![],
        vec![],
        vec![],
    ]);
    assert_eq!(pack_issues(&pack), Vec::new());
    // The cycle source needs the cycle on the base tree (the cross-check), and no guard names it
    // any more: the closed list the guard walks finds nothing in it.
    let kind: StyleKind = serde_json::from_value(of_gauge(json!("cycle"))).unwrap();
    assert_eq!(
        DormantName::located(&kind)
            .into_iter()
            .map(|(n, at)| (n.tag(), n.message(), at))
            .collect::<Vec<_>>(),
        vec![]
    );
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
/// grants before the pack's own guard. A pack the check passes and that names no dormant name
/// loads.
fn check_issues(pack: &Value) -> Vec<(String, String)> {
    export_issues(pack)
        .into_iter()
        .filter(|(_, m)| !m.contains("not built yet"))
        .collect()
}

/// Every issue the export finds, the guard's included.
fn export_issues(pack: &Value) -> Vec<(String, String)> {
    let mut files = stella_rain_core::pack::ContentFiles::bundled().clone();
    for slot in ["weapons", "expertise"] {
        assert!(files.insert(slot, serde_json::to_vec(&pack[slot]).unwrap()));
    }
    match files.export() {
        Err(PackError::File {
            error: Error::Invalid(issues),
            ..
        }) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Err(e) => panic!("expected a file refusal, got {e:?}"),
        Ok(_) => Vec::new(),
    }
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
fn the_views_show_the_naming_at_upgrade_2() {
    let along = views_along([
        vec![],
        vec![],
        vec![gauge(), of_gauge(json!("cycle"))],
        vec![],
    ]);
    let v = &along[2][1];
    assert_eq!(v["source"], "cycle", "{v}");
    assert_eq!(v["full_gauge"], true, "{v}");
    assert!(v.get("steps").is_none(), "{v}");
}

#[test]
fn a_restating_level_shows_only_its_own_source_and_selector() {
    let along = views_along([
        vec![gauge(), of_steps(json!("last_smash"), json!("normals"))],
        vec![],
        vec![of_gauge(json!("cycle"))],
        vec![of_steps(
            json!({ "fixed": "geo" }),
            json!(["main", "smash"]),
        )],
    ]);
    let first = &along[0][1];
    assert_eq!(first["source"], "last_smash", "{first}");
    assert_eq!(first["steps"], "normals", "{first}");
    assert!(first.get("full_gauge").is_none(), "{first}");
    // Nothing of the earlier naming shows: its `steps` is not carried over.
    let second = &along[2][0];
    assert_eq!(second["source"], "cycle", "{second}");
    assert_eq!(second["full_gauge"], true, "{second}");
    assert!(second.get("steps").is_none(), "{second}");
    let third = &along[3][0];
    assert_eq!(third["source"], json!({ "fixed": "geo" }), "{third}");
    assert_eq!(third["steps"], json!(["main", "smash"]), "{third}");
    assert!(third.get("full_gauge").is_none(), "{third}");
}

#[test]
fn a_level_with_no_kinds_prints_no_key_of_the_new_names() {
    let along = views_along([vec![], vec![], vec![], vec![]]);
    for (i, v) in along.iter().enumerate() {
        // The style level prints an empty list, an upgrade with no kinds none at all.
        assert!(v == &json!([]) || v.is_null(), "level {i}: {v}");
    }
    // A level naming a neutral kind prints that kind alone: the same bytes as it ever did.
    let neutral = json!({ "type": "down_bonus_pct", "pct": 1 });
    let along = views_along([vec![neutral.clone()], vec![], vec![], vec![]]);
    assert_eq!(along[0], json!([{ "type": "down_bonus_pct", "pct": 1 }]));
    let text = along
        .to_vec()
        .iter()
        .map(Value::to_string)
        .collect::<String>();
    for key in ["element_of", "source", "full_gauge"] {
        assert!(!text.contains(key), "{key} printed: {text}");
    }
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

/// A tick after load of a run whose style names `element_of` at every level allocates and frees
/// as the same run naming none on every tick, and an idle tick nothing (T1b): no fold is read per
/// tick. Both runs take all four tree points and play the same script, which lands hits and fills
/// the gauge. (A base tree naming the cycle cannot load through the pack, so the field is the
/// weapon's own dormancy run in the library's tests.) The fixed grant on B from the root deals Geo,
/// so the hits differ in `damage_type` and the allocations do not.
#[test]
fn a_run_naming_element_of_allocates_as_one_naming_none() {
    use stella_rain_core::attack::DamageType;
    use stella_rain_core::event::DomainEvent;
    let _ = play_script([vec![part_gauge()], vec![], vec![], vec![]]);
    let none = play_script([vec![part_gauge()], vec![], vec![], vec![]]);
    // The last level's naming replaces the earlier ones, so the one the script reaches goes last.
    let named = play_script([
        vec![
            part_gauge(),
            of_steps(json!("last_smash"), json!("normals")),
        ],
        vec![of_gauge(json!("cycle"))],
        vec![of_steps(json!("cycle"), json!("smashes"))],
        vec![of_steps(json!({ "fixed": "geo" }), json!(["smash"]))],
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
    assert_eq!(named.levels[0][1]["source"], "last_smash");
    assert_eq!(named.levels[1][0]["source"], "cycle");
    assert_eq!(named.levels[3][0]["source"], json!({ "fixed": "geo" }));
    assert_eq!(
        named.levels[3][0]["steps"],
        json!(["smash"]),
        "B from the root"
    );
    assert_eq!(none.levels[0].as_array().map(Vec::len), Some(1));
    // The shipped rule runs: the grant on B from the root deals Geo, where the same run naming
    // none deals the weapon's own types. Nothing else differs but the damage that type moves.
    let types = |run: &Played| {
        run.events
            .iter()
            .filter_map(|e| match e {
                DomainEvent::Hit { damage_type, .. } => Some(*damage_type),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(named.hashes.len(), none.hashes.len(), "a hash every tick");
    let (n, o) = (types(&named), types(&none));
    assert_eq!(n.len(), o.len(), "the same hits");
    assert!(
        n.contains(&Some(DamageType::Geo)),
        "the named run deals Geo"
    );
    assert!(
        !o.contains(&Some(DamageType::Geo)),
        "the other run never does"
    );
    assert_ne!(n, o, "the named run's hits differ in damage_type");
    assert_eq!(
        n.iter().zip(&o).filter(|(a, b)| a != b).count(),
        n.iter().filter(|t| **t == Some(DamageType::Geo)).count(),
        "only the Geo hits differ"
    );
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

// ---- The repeat's element and the cross-checks ----

fn repeat_spirit(entry: Value) -> Value {
    json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "smash_repeat", "repeats": [entry] }], []] })
}

fn next_entry() -> Value {
    json!({ "after_ticks": 20, "repeat_pct": 20, "element": "next" })
}

fn plain_entry() -> Value {
    json!({ "after_ticks": 20, "repeat_pct": 20 })
}

const SPIRIT_TAIL: &str = "levels[1][0].repeats[0].element";

#[test]
fn the_repeat_element_round_trips_and_absent_stays_absent() {
    for entry in [next_entry(), plain_entry()] {
        let kind: StyleKind = serde_json::from_value(repeat_spirit(entry.clone())).unwrap();
        let out = serde_json::to_value(&kind).unwrap();
        assert_eq!(out["levels"][1][0]["repeats"][0], entry, "{out}");
    }
    let e = expertise_schema();
    let one = e["$defs"]["RepeatElement"]["oneOf"].as_array().unwrap();
    assert_eq!(one.len(), 1, "{one:?}");
    assert_eq!(one[0]["const"], "next", "{one:?}");
    assert_eq!(
        e["$defs"]["SmashRepeat"]["properties"]["element"]["anyOf"],
        json!([{ "$ref": "#/$defs/RepeatElement" }, { "type": "null" }])
    );
}

/// The parser reports no path, only the line and column the value ends at: the error is pinned
/// as no earlier than the offending token in the text, and the typed read gives its exact words.
fn parse_refusal(entry: Value, token: &str, words: &str) {
    let file = alone(vec![gauge(), repeat_spirit(entry.clone())]);
    let text = file.to_string();
    let at = text
        .find(token)
        .unwrap_or_else(|| panic!("{token} not in the file"));
    match parse_at(&file, 2) {
        Err(Error::Parse { line, column }) => {
            assert_eq!(line, 1, "{token}");
            // The reader reports the end of the block it read, never before the token.
            assert!(
                column >= at + token.len(),
                "{token}: column {column} before the token"
            );
        }
        other => panic!("{token}: expected a parse refusal, got {other:?}"),
    }
    let err = serde_json::from_value::<StyleKind>(repeat_spirit(entry)).unwrap_err();
    assert!(err.to_string().starts_with(words), "{token}: {err}");
}

#[test]
fn the_repeat_element_is_the_closed_value_next() {
    valid(&alone(vec![gauge(), repeat_spirit(next_entry())]));
    let with = |element: &str| json!({ "after_ticks": 20, "repeat_pct": 20, "element": element });
    parse_refusal(
        with("prev"),
        "\"prev\"",
        "unknown variant `prev`, expected `next`",
    );
    // An element is `next` alone: a source is not a repeat's value.
    parse_refusal(
        with("cycle"),
        "\"cycle\"",
        "unknown variant `cycle`, expected `next`",
    );
    // An unknown key on a repeat entry is refused whole.
    parse_refusal(
        json!({ "after_ticks": 20, "repeat_pct": 20, "elements": "next" }),
        "\"elements\"",
        "unknown field `elements`, expected one of `after_ticks`, `repeat_pct`, `min_charge_level`, `element`",
    );
}

#[test]
fn a_restated_spirit_replaces_or_keeps_the_repeat_element() {
    // Upgrade 1 lists smash_repeat at index 1 without `element`: the place has none.
    let again = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "smash_repeat", "repeats": [plain_entry()] }]] });
    valid(&path_with([
        Some(vec![gauge(), repeat_spirit(next_entry())]),
        Some(vec![again]),
        None,
        None,
    ]));
    // Upgrade 1 lists only damage_pct at index 1: the earlier smash_repeat stays.
    let other = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "damage_pct", "pct": 10 }]] });
    valid(&path_with([
        Some(vec![gauge(), repeat_spirit(next_entry())]),
        Some(vec![other]),
        None,
        None,
    ]));
}

#[test]
fn the_repeat_element_at_version_one_is_refused_with_the_kind() {
    let issues = issues_of(&alone(vec![gauge(), repeat_spirit(next_entry())]), 1);
    assert!(
        issues
            .iter()
            .any(|(p, m)| p.starts_with(K0) && m.contains("need sim_version 2")),
        "{issues:?}"
    );
}

#[test]
fn the_repeat_element_is_dormant_and_located_at_its_entry() {
    let found: Vec<_> = DormantName::ALL
        .iter()
        .filter(|n| n.tag() == "smash_repeat.element")
        .collect();
    assert_eq!(found.len(), 1);
    assert!(!found[0].shipped(), "flip this when its rule ships");
    // An intended pin of the closed list: the reactions' seven names and the Starfall kinds'
    // two follow it.
    assert_eq!(DormantName::ALL.len(), 43);
    assert_eq!(
        DormantName::ALL[DormantName::ALL.len() - 10].tag(),
        "smash_repeat.element"
    );
    assert_eq!(DormantName::ALL.last().unwrap().tag(), "smash_linger");
    let kind: StyleKind = serde_json::from_value(repeat_spirit(next_entry())).unwrap();
    assert_eq!(
        DormantName::located(&kind)
            .into_iter()
            .map(|(n, at)| (n.tag(), n.message(), at))
            .collect::<Vec<_>>(),
        vec![(
            "smash_repeat.element",
            "the field element is not built yet",
            format!(".{SPIRIT_TAIL}")
        )]
    );
    // A spirit naming no element raises none; a second entry names its own place.
    let kind: StyleKind = serde_json::from_value(repeat_spirit(plain_entry())).unwrap();
    assert!(DormantName::located(&kind).is_empty());
    let two = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [{ "type": "smash_repeat", "repeats": [plain_entry(), next_entry()] }]] });
    let kind: StyleKind = serde_json::from_value(two).unwrap();
    assert_eq!(
        DormantName::located(&kind)
            .into_iter()
            .map(|(_, at)| at)
            .collect::<Vec<_>>(),
        vec![".levels[0][0].repeats[1].element".to_owned()]
    );
}

#[test]
fn a_pack_naming_the_repeat_element_meets_the_guard_with_a_cycle() {
    let mut pack = hammer_pack([
        vec![gauge(), repeat_spirit(next_entry())],
        vec![],
        vec![],
        vec![],
    ]);
    let (w, _) = hammer_weapons(Some(values_cycle()));
    pack["weapons"] = w;
    // With the cycle on the base tree the cross-check is satisfied (it names no issue), and the
    // export fails on the repeat element's guard alone, at its entry: the cycle's rule has
    // shipped, the repeat's has not.
    assert_eq!(
        export_issues(&pack),
        vec![(
            format!(
                "$.weapons[{}].styles[0].kinds[1].levels[1][0].repeats[0].element",
                hammer_at(&pack)
            ),
            "the field element is not built yet".to_owned()
        )]
    );
}

#[test]
fn the_pack_check_still_queues_the_repeats_of_a_spirit_naming_an_element() {
    // The element changes no step and adds no entry: only the guard speaks.
    let pack = hammer_pack([
        vec![gauge(), repeat_spirit(next_entry())],
        vec![],
        vec![],
        vec![],
    ]);
    let base = format!("$.weapons[{}].styles[0].kinds[1]", hammer_at(&pack));
    let mut here: Vec<_> = pack_issues(&pack)
        .into_iter()
        .filter(|(p, _)| p.starts_with(&base))
        .collect();
    here.sort();
    // The exact set: the cross-check alone, at the entry's element (this base tree names no cycle;
    // the grant check ends the load before the guard), and nothing from a step check.
    assert_eq!(
        here,
        vec![(format!("{base}.{SPIRIT_TAIL}"), NO_CYCLE.to_owned())]
    );
}

const NO_CYCLE: &str = "the weapon's base tree names no element_cycle";

fn style_at(pack: &Value) -> String {
    format!("$.weapons[{}].styles[0]", hammer_at(pack))
}

#[test]
fn a_cycle_or_last_smash_source_needs_a_base_tree_that_names_the_cycle() {
    for source in [json!("cycle"), json!("last_smash")] {
        // The style level.
        let levels = || {
            [
                vec![gauge(), of_gauge(source.clone())],
                vec![],
                vec![],
                vec![],
            ]
        };
        let pack = pack_with_cycle(None, levels());
        assert!(
            check_issues(&pack).contains(&(
                format!("{}.kinds[1].source", style_at(&pack)),
                NO_CYCLE.to_owned()
            )),
            "{source}: {:?}",
            check_issues(&pack)
        );
        let pack = pack_with_cycle(Some(values_cycle()), levels());
        assert_eq!(check_issues(&pack), vec![], "{source}");
        // A later level (upgrade 2, after the style level's gauge).
        let late = || {
            [
                vec![gauge()],
                vec![],
                vec![of_steps(source.clone(), json!("normals"))],
                vec![],
            ]
        };
        let pack = pack_with_cycle(None, late());
        assert!(
            check_issues(&pack).contains(&(
                format!("{}.upgrade_2[0].kinds[0].source", style_at(&pack)),
                NO_CYCLE.to_owned()
            )),
            "{source}: {:?}",
            check_issues(&pack)
        );
        let pack = pack_with_cycle(Some(values_cycle()), late());
        assert_eq!(check_issues(&pack), vec![], "{source}");
    }
}

#[test]
fn a_fixed_source_needs_no_cycle() {
    let pack = pack_with_cycle(
        None,
        [
            vec![of_steps(json!({ "fixed": "geo" }), json!("normals"))],
            vec![],
            vec![],
            vec![],
        ],
    );
    assert!(
        !check_issues(&pack).iter().any(|(_, m)| m == NO_CYCLE),
        "{:?}",
        check_issues(&pack)
    );
}

#[test]
fn a_repeat_element_needs_a_base_tree_that_names_the_cycle() {
    // The style level.
    let pack = pack_with_cycle(
        None,
        [
            vec![gauge(), repeat_spirit(next_entry())],
            vec![],
            vec![],
            vec![],
        ],
    );
    assert!(
        check_issues(&pack).contains(&(
            format!("{}.kinds[1].{SPIRIT_TAIL}", style_at(&pack)),
            NO_CYCLE.to_owned()
        )),
        "{:?}",
        check_issues(&pack)
    );
    // Restated at upgrade 1.
    let pack = pack_with_cycle(
        None,
        [
            vec![gauge()],
            vec![repeat_spirit(next_entry())],
            vec![],
            vec![],
        ],
    );
    assert!(
        check_issues(&pack).contains(&(
            format!("{}.upgrade_1[0].kinds[0].{SPIRIT_TAIL}", style_at(&pack)),
            NO_CYCLE.to_owned()
        )),
        "{:?}",
        check_issues(&pack)
    );
    // An entry naming no element needs none, and a base tree with the cycle accepts each.
    let pack = pack_with_cycle(
        None,
        [
            vec![gauge(), repeat_spirit(plain_entry())],
            vec![],
            vec![],
            vec![],
        ],
    );
    assert!(!pack_issues(&pack).iter().any(|(_, m)| m == NO_CYCLE));
    for levels in [
        [
            vec![gauge(), repeat_spirit(next_entry())],
            vec![],
            vec![],
            vec![],
        ],
        [
            vec![gauge()],
            vec![repeat_spirit(next_entry())],
            vec![],
            vec![],
        ],
    ] {
        let pack = pack_with_cycle(Some(values_cycle()), levels);
        assert_eq!(check_issues(&pack), vec![]);
    }
}

#[test]
fn the_cross_check_names_each_unsatisfied_repeat_entry() {
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [{ "type": "smash_repeat", "repeats": [plain_entry(), next_entry(), next_entry()] }]] });
    let pack = pack_with_cycle(None, [vec![gauge(), spirit], vec![], vec![], vec![]]);
    let base = style_at(&pack);
    let found: Vec<_> = check_issues(&pack)
        .into_iter()
        .filter(|(_, m)| m == NO_CYCLE)
        .map(|(p, _)| p)
        .collect();
    assert_eq!(
        found,
        vec![
            format!("{base}.kinds[1].levels[0][0].repeats[1].element"),
            format!("{base}.kinds[1].levels[0][0].repeats[2].element"),
        ]
    );
}

#[test]
fn the_repeat_element_views_show_each_levels_own_entry() {
    let spirit = repeat_spirit(next_entry());
    let v = view_of(vec![gauge(), spirit]);
    let repeat = &v["effects"][0]["effect"]["repeats"][0];
    assert_eq!(repeat["element"], "next", "{v}");
    assert_eq!(repeat["after_ticks"], 20);
    // A plain entry prints no key: the Base's bytes.
    let v = view_of(vec![gauge(), repeat_spirit(plain_entry())]);
    let repeat = &v["effects"][0]["effect"]["repeats"][0];
    assert!(repeat.get("element").is_none(), "{v}");
    // The restated place shows its own entry.
    let again = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "smash_repeat", "repeats": [plain_entry()] }]] });
    let along = views_along([
        vec![gauge(), repeat_spirit(next_entry())],
        vec![again],
        vec![],
        vec![],
    ]);
    let first = &along[0][1]["effects"][0]["effect"]["repeats"][0];
    assert_eq!(first["element"], "next", "{first}");
    let second = &along[1][0]["effects"][0]["effect"]["repeats"][0];
    assert!(second.get("element").is_none(), "{second}");
}

#[test]
fn a_repeat_prints_the_text_it_printed_before_the_element_existed() {
    let snap = crate::style_grants::build(hammer_expertise([
        vec![gauge(), repeat_spirit(plain_entry())],
        vec![],
        vec![],
        vec![],
    ]))
    .snapshot();
    let ready = snap.players[0].tree_ready.as_ref().unwrap();
    let text = format!("{:?}", ready.kinds[0]);
    assert!(
        text.contains(
            "SmashRepeatView { after_ticks: 20, repeat_pct: 20, min_charge_level: None }"
        ),
        "{text}"
    );
    assert!(!text.contains("element"), "{text}");
}

#[test]
fn a_repeat_naming_the_element_prints_it_after_the_old_fields() {
    let snap = crate::style_grants::build(hammer_expertise([
        vec![gauge(), repeat_spirit(next_entry())],
        vec![],
        vec![],
        vec![],
    ]))
    .snapshot();
    let ready = snap.players[0].tree_ready.as_ref().unwrap();
    let text = format!("{:?}", ready.kinds[0]);
    assert!(
        text.contains(
            "SmashRepeatView { after_ticks: 20, repeat_pct: 20, min_charge_level: None, \
             element: Next }"
        ),
        "{text}"
    );
}

#[test]
fn the_repeat_element_view_at_upgrade_2() {
    let along = views_along([
        vec![gauge()],
        vec![],
        vec![repeat_spirit(next_entry())],
        vec![],
    ]);
    let repeat = &along[2][0]["effects"][0]["effect"]["repeats"][0];
    assert_eq!(repeat["element"], "next", "{}", along[2]);
    assert_eq!(repeat["after_ticks"], 20);
}
