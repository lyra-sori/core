//! The Staff's Starfall kinds, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the style
//! kinds `crescendo` and `smash_linger`. These tests pin their bounds (read from the schema, never
//! by text), the once-per-level and restate rules, the guard that refuses them until their rule
//! ships, the pack's step reach and the views. Test code only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{
    DormantName, Expertise, MAX_HIT_STOP_TICKS, StyleKind, StyleKindName,
};
use stella_rain_core::limits::{MAX_LINGER_TICKS, MAX_LINGERS_PER_OWNER, MAX_PCT};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::rewards::MAX_RANGE_PCT;
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

const K0: &str = "$.weapons[0].styles[0].kinds";

const NEW_TAGS: [&str; 2] = ["crescendo", "smash_linger"];

const AAAB: [&str; 4] = ["main", "main", "main", "smash"];
const AAAAB: [&str; 5] = ["main", "main", "main", "main", "smash"];
const AAAAAB: [&str; 6] = ["main", "main", "main", "main", "main", "smash"];

// ---- Data builders ----

pub(crate) fn crescendo(burst: u32, aura: u32, stagger: u32, stop: u32) -> Value {
    let mut k = json!({ "type": "crescendo" });
    for (key, v) in [
        ("burst_pct", burst),
        ("aura_pct", aura),
        ("stagger_pct", stagger),
        ("hit_stop_ticks", stop),
    ] {
        if v != 0 {
            k[key] = json!(v);
        }
    }
    k
}

fn values_crescendo() -> Value {
    crescendo(10, 30, 30, 2)
}

pub(crate) fn linger(steps: Value, ticks: u32, rate: u32, damage: u32) -> Value {
    json!({ "type": "smash_linger", "steps": steps, "ticks": ticks,
        "rate_ticks": rate, "damage_pct": damage })
}

fn values_linger() -> Value {
    linger(json!([AAAAB, AAAAAB]), 60, 15, 50)
}

fn with(mut k: Value, key: &str, v: Value) -> Value {
    k[key] = v;
    k
}

// ---- Shared helpers (copied from the reactions' tests) ----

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

fn refused(file: &Value, path: &str, message: &str) {
    let issues = issues_of(file, 2);
    assert!(
        issues.contains(&(path.to_owned(), message.to_owned())),
        "{path} {message}: {issues:?}"
    );
}

fn schema_of<T: schemars::JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap()
}

fn expertise_schema() -> Value {
    schema_of::<stella_rain_core::expertise::ExpertiseFile>()
}

fn def_list(schema: &Value, def: &str) -> Vec<Value> {
    schema["$defs"][def]["oneOf"]
        .as_array()
        .or_else(|| schema["$defs"][def]["enum"].as_array())
        .unwrap_or_else(|| panic!("no list {def}"))
        .clone()
}

fn variant(schema: &Value, def: &str, tag: &str) -> Value {
    def_list(schema, def)
        .into_iter()
        .find(|v| v["properties"]["type"]["const"] == tag)
        .unwrap_or_else(|| panic!("{def} has no {tag}"))
}

fn bound(v: &Value, key: &str, which: &str) -> u64 {
    v["properties"][key][which]
        .as_u64()
        .unwrap_or_else(|| panic!("{key} {which}: {v}"))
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
        // A pack that loads has no issue: a test of a refusal compares against the non-empty list.
        Ok(_) => Vec::new(),
    }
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

pub(crate) fn hammer_expertise(levels: [Vec<Value>; 4]) -> Expertise {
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

fn engine_with(expertise: Expertise) -> stella_rain_core::engine::Engine {
    crate::style_grants::build(expertise)
}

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

// ---- Round trips and schema ----

#[test]
fn the_names_round_trip_and_zero_fields_stay_absent() {
    for k in [
        values_crescendo(),
        crescendo(12, 40, 40, 2),
        crescendo(0, 0, 0, 5),
        crescendo(0, 7, 0, 0),
        values_linger(),
    ] {
        let kind: StyleKind = serde_json::from_value(k.clone()).unwrap();
        assert_eq!(serde_json::to_value(&kind).unwrap(), k);
    }
    let kind: StyleKind = serde_json::from_value(crescendo(0, 0, 9, 0)).unwrap();
    let out = serde_json::to_value(&kind).unwrap();
    assert_eq!(out, json!({ "type": "crescendo", "stagger_pct": 9 }));
}

#[test]
fn the_bundled_pack_serialises_without_the_new_names() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let file: stella_rain_core::expertise::ExpertiseFile =
        serde_json::from_value(pack["expertise"].clone()).unwrap();
    let text = serde_json::to_value(&file).unwrap().to_string();
    for word in ["crescendo", "smash_linger"] {
        assert!(!text.contains(word), "{word} serialised");
    }
}

#[test]
fn the_schema_names_the_bounds() {
    let e = expertise_schema();
    let c = &variant(&e, "StyleKind", "crescendo");
    let min = |v: &Value, key: &str| v["properties"][key].get("minimum").cloned();
    assert_eq!(
        bound(c, "burst_pct", "maximum"),
        u64::from(MAX_RANGE_PCT),
        "{c}"
    );
    assert_eq!(bound(c, "aura_pct", "maximum"), u64::from(MAX_PCT));
    assert_eq!(bound(c, "stagger_pct", "maximum"), u64::from(MAX_PCT));
    assert_eq!(
        bound(c, "hit_stop_ticks", "maximum"),
        u64::from(MAX_HIT_STOP_TICKS)
    );
    for key in ["burst_pct", "aura_pct", "stagger_pct", "hit_stop_ticks"] {
        assert!(min(c, key).is_none_or(|m| m == 0), "{key}: {c}");
    }
    let s = &variant(&e, "StyleKind", "smash_linger");
    assert_eq!(bound(s, "ticks", "minimum"), 1, "{s}");
    assert_eq!(
        bound(s, "ticks", "maximum"),
        u64::from(MAX_LINGER_TICKS),
        "{s}"
    );
    assert_eq!(bound(s, "rate_ticks", "minimum"), 1);
    assert_eq!(
        bound(s, "rate_ticks", "maximum"),
        u64::from(MAX_LINGER_TICKS)
    );
    assert_eq!(bound(s, "damage_pct", "minimum"), 1);
    assert_eq!(bound(s, "damage_pct", "maximum"), u64::from(MAX_PCT));
    assert_eq!(MAX_HIT_STOP_TICKS, 30);
}

#[test]
fn there_are_forty_one_kinds_and_the_newest_two_are_starfalls() {
    let tags: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
    // An intended pin of the closed list: the two Starfall kinds follow `reaction_poise`.
    assert_eq!(tags.len(), 41);
    assert_eq!(tags[38], "reaction_poise");
    assert_eq!(tags[39..], NEW_TAGS);
    let e = expertise_schema();
    let schema: Vec<String> = def_list(&e, "StyleKind")
        .iter()
        .map(|v| {
            v["properties"]["type"]["const"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(schema[39..], NEW_TAGS);
}

// ---- crescendo ----

#[test]
fn a_crescendo_names_at_least_one_number() {
    refused(
        &alone(vec![json!({ "type": "crescendo" })]),
        &format!("{K0}[0]"),
        "names at least one of burst_pct, aura_pct, stagger_pct and hit_stop_ticks",
    );
    for k in [
        crescendo(1, 0, 0, 0),
        crescendo(0, 1, 0, 0),
        crescendo(0, 0, 1, 0),
        crescendo(0, 0, 0, 1),
        values_crescendo(),
        crescendo(12, 40, 40, 2),
    ] {
        valid(&alone(vec![k]));
    }
}

#[test]
fn each_crescendo_number_is_bounded_on_both_sides() {
    let most = [
        ("burst_pct", MAX_RANGE_PCT),
        ("aura_pct", MAX_PCT),
        ("stagger_pct", MAX_PCT),
        ("hit_stop_ticks", MAX_HIT_STOP_TICKS),
    ];
    for (key, cap) in most {
        for ok in [0, cap] {
            // Another number is named so that a 0 is not the all-zero refusal.
            let other = if key == "aura_pct" {
                "stagger_pct"
            } else {
                "aura_pct"
            };
            let k = with(
                with(json!({ "type": "crescendo" }), other, json!(1)),
                key,
                json!(ok),
            );
            valid(&alone(vec![k]));
        }
        let k = with(json!({ "type": "crescendo" }), key, json!(cap + 1));
        refused(
            &alone(vec![k]),
            &format!("{K0}[0].{key}"),
            &format!("0 to {cap} (found {})", cap + 1),
        );
    }
    assert_eq!(MAX_RANGE_PCT, 100);
    assert_eq!(MAX_PCT, 1000);
}

#[test]
fn a_level_names_a_crescendo_once_and_a_later_level_replaces_it() {
    refused(
        &alone(vec![values_crescendo(), crescendo(0, 5, 0, 0)]),
        &format!("{K0}[1]"),
        "the level already names a crescendo",
    );
    valid(&path_with([
        Some(vec![values_crescendo()]),
        Some(vec![crescendo(12, 40, 40, 2)]),
        Some(vec![]),
        Some(vec![crescendo(0, 0, 0, 3)]),
    ]));
}

#[test]
fn the_parser_refuses_an_unknown_key_and_a_negative_number() {
    for k in [
        with(values_crescendo(), "percent", json!(5)),
        with(values_crescendo(), "burst_pct", json!(-1)),
        with(values_linger(), "shape", json!("circle")),
        with(values_linger(), "ticks", json!(-5)),
    ] {
        assert!(
            serde_json::from_value::<StyleKind>(k.clone()).is_err(),
            "{k}"
        );
    }
}

// ---- smash_linger ----

fn paths(n: usize) -> Value {
    let all = [
        json!(AAAAB),
        json!(AAAAAB),
        json!(["main", "main", "main", "smash"]),
        json!(["main", "main", "smash"]),
        json!(["main", "smash"]),
    ];
    json!(all[..n])
}

fn linger_at(steps: Value) -> Value {
    linger(steps, 60, 15, 50)
}

#[test]
fn a_linger_names_one_to_the_owner_cap_of_steps() {
    assert_eq!(MAX_LINGERS_PER_OWNER, 4);
    for n in [1, 4] {
        valid(&alone(vec![linger_at(paths(n))]));
    }
    refused(
        &alone(vec![linger_at(json!([]))]),
        &format!("{K0}[0].steps"),
        "1 to 4 steps (found 0)",
    );
    refused(
        &alone(vec![linger_at(paths(5))]),
        &format!("{K0}[0].steps"),
        "1 to 4 steps (found 5)",
    );
}

#[test]
fn the_cap_counts_a_group_by_its_members() {
    refused(
        &alone(vec![linger_at(json!(["smashes"]))]),
        &format!("{K0}[0].steps"),
        "at most 4 steps in all, a group counted by its members (found 6)",
    );
    // Two paths and the group of members: 2 + 6 is over, however many entries.
    let issues = issues_of(&alone(vec![linger_at(json!([AAAAB, "smashes"]))]), 2);
    assert!(
        issues.iter().any(|(p, m)| p == &format!("{K0}[0].steps")
            && m.starts_with("at most 4 steps in all")),
        "{issues:?}"
    );
}

#[test]
fn an_entry_is_one_to_six_presses_and_a_smash_step() {
    let at = format!("{K0}[0].steps[0]");
    refused(
        &alone(vec![linger_at(json!([[]]))]),
        &at,
        "1 to 6 presses (found 0)",
    );
    refused(
        &alone(vec![linger_at(json!([[
            "main", "main", "main", "main", "main", "main", "smash"
        ]]))]),
        &at,
        "1 to 6 presses (found 7)",
    );
    valid(&alone(vec![linger_at(json!([["smash"]]))]));
    valid(&alone(vec![linger_at(json!([AAAAAB]))]));
    for bad in [
        json!(["main", "main"]),
        json!("normals"),
        json!(["main", "smash", "main"]),
    ] {
        refused(
            &alone(vec![linger_at(json!([bad]))]),
            &at,
            "a smash_linger rides smash steps",
        );
    }
}

#[test]
fn a_step_is_listed_once() {
    let at = format!("{K0}[0].steps[1]");
    refused(
        &alone(vec![linger_at(json!([AAAAB, AAAAB]))]),
        &at,
        "the step is already listed",
    );
    // A path and a group holding it: both groups are over the 4-member cap alone (5 and 6
    // members), so the cap is refused at `steps` too; the duplicate is its own issue at the
    // later entry, whichever comes first.
    let at0 = format!("{K0}[0].steps");
    refused(
        &alone(vec![linger_at(json!([AAAAB, "smashes"]))]),
        &at,
        "the step is already listed",
    );
    refused(
        &alone(vec![linger_at(json!(["smashes", AAAAB]))]),
        &at,
        "the step is already listed",
    );
    let issues = issues_of(&alone(vec![linger_at(json!([AAAAB, "smashes"]))]), 2);
    assert!(
        issues
            .iter()
            .any(|(p, m)| p == &at0 && m.starts_with("at most 4 steps in all")),
        "{issues:?}"
    );
    // Without the group the same list has no duplicate issue: the arm alone makes it.
    let issues = issues_of(&alone(vec![linger_at(json!([AAAAB, AAAAAB]))]), 2);
    assert!(
        issues.iter().all(|(p, _)| p != &at0),
        "no cap issue: {issues:?}"
    );
}

#[test]
fn ticks_rate_and_damage_are_bounded_on_both_sides() {
    let at = |key: &str| format!("{K0}[0].{key}");
    valid(&alone(vec![linger(paths(1), 1, 1, 1)]));
    valid(&alone(vec![linger(paths(1), 1800, 1800, 1000)]));
    refused(
        &alone(vec![linger(paths(1), 0, 1, 50)]),
        &at("ticks"),
        "1 to 1800 (found 0)",
    );
    refused(
        &alone(vec![linger(paths(1), 1801, 15, 50)]),
        &at("ticks"),
        "1 to 1800 (found 1801)",
    );
    refused(
        &alone(vec![linger(paths(1), 60, 0, 50)]),
        &at("rate_ticks"),
        "1 to 60 (found 0)",
    );
    valid(&alone(vec![linger(paths(1), 60, 60, 50)]));
    refused(
        &alone(vec![linger(paths(1), 60, 61, 50)]),
        &at("rate_ticks"),
        "1 to 60 (found 61)",
    );
    refused(
        &alone(vec![linger(paths(1), 1800, 1801, 50)]),
        &at("rate_ticks"),
        "1 to 1800 (found 1801)",
    );
    refused(
        &alone(vec![linger(paths(1), 60, 15, 0)]),
        &at("damage_pct"),
        "1 to 1000 (found 0)",
    );
    refused(
        &alone(vec![linger(paths(1), 60, 15, 1001)]),
        &at("damage_pct"),
        "1 to 1000 (found 1001)",
    );
}

#[test]
fn a_level_names_a_linger_once_and_a_later_level_replaces_it() {
    refused(
        &alone(vec![values_linger(), linger(paths(1), 5, 5, 5)]),
        &format!("{K0}[1]"),
        "the level already names a smash_linger",
    );
    valid(&path_with([
        None,
        Some(vec![values_linger()]),
        Some(vec![linger(paths(1), 5, 5, 5)]),
        Some(vec![linger(paths(2), 9, 3, 7)]),
    ]));
}

#[test]
fn the_values_pair_is_valid() {
    valid(&path_with([
        Some(vec![values_crescendo()]),
        Some(vec![crescendo(12, 40, 40, 2)]),
        Some(vec![values_linger()]),
        None,
    ]));
}

#[test]
fn every_name_is_refused_at_version_one_with_the_kinds() {
    for kinds in [vec![values_crescendo()], vec![values_linger()]] {
        let issues = issues_of(&alone(kinds.clone()), 1);
        assert!(
            issues
                .iter()
                .any(|(p, m)| p.starts_with(K0) && m.contains("need sim_version 2")),
            "{kinds:?}: {issues:?}"
        );
    }
}

// ---- The guard and the pack ----

#[test]
fn the_names_have_shipped_and_are_listed_once_at_the_end() {
    for tag in NEW_TAGS {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        assert!(found[0].shipped(), "{tag}: shipped with its rule");
    }
    let n = DormantName::ALL.len();
    let tail: Vec<&str> = DormantName::ALL[n - 2..].iter().map(|d| d.tag()).collect();
    assert_eq!(tail, NEW_TAGS);
    assert_eq!(n, 43);
    assert_eq!(DormantName::ALL[n - 3].tag(), "reaction_poise");
}

#[test]
fn a_pack_naming_each_loads() {
    for kind in [values_crescendo(), values_linger()] {
        let pack = hammer_pack([vec![kind], vec![], vec![], vec![]]);
        assert_eq!(export_issues(&pack), vec![]);
        assert_eq!(pack_issues(&pack), vec![]);
    }
}

#[test]
fn located_lists_nothing_for_a_shipped_name() {
    for k in [values_crescendo(), values_linger()] {
        let kind: StyleKind = serde_json::from_value(k).unwrap();
        // A shipped name has no tail to point at.
        assert!(DormantName::located(&kind).is_empty());
    }
}

#[test]
fn the_bundled_pack_names_neither() {
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

#[test]
fn the_pack_check_reads_the_kinds_as_kinds_that_change_no_step() {
    let pack = hammer_pack([
        vec![values_crescendo()],
        vec![values_linger()],
        vec![],
        vec![crescendo(0, 0, 0, 3)],
    ]);
    assert_eq!(pack_issues(&pack), vec![]);
}

#[test]
fn a_linger_step_must_reach_the_base_tree() {
    // A path of presses the tree lacks (a smash ends a combo) is refused at its entry.
    let lacking = json!(["smash", "smash", "smash", "smash", "smash", "smash"]);
    let pack = hammer_pack([
        vec![linger_at(json!([AAAAB, lacking]))],
        vec![],
        vec![],
        vec![],
    ]);
    let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
    let issues = export_issues(&pack);
    assert!(
        issues.contains(&(
            format!("{base}.kinds[0].steps[1]"),
            "no such step in the weapon's base tree".to_owned()
        )),
        "{issues:?}"
    );
    assert!(
        !issues.iter().any(|(p, _)| p.ends_with("steps[0]")),
        "AAAAB is in the tree: {issues:?}"
    );
}

// ---- Views ----

/// A level naming neither kind shows the views it showed before the kinds existed: a hammer path
/// naming only a kind of the older list gives the same JSON whether or not the pack could name the
/// new ones, and none of the new names appears in it.
#[test]
fn a_level_with_neither_kind_shows_the_views_of_before() {
    let area = json!({ "type": "area_bonus", "ticks_pct": 10 });
    let plain = views_along([vec![area.clone()], vec![], vec![], vec![]]);
    assert_eq!(plain[0][0], area, "the older kind's view");
    for later in &plain[1..] {
        assert!(later.is_null(), "an empty level shows no kind: {later}");
    }
    let text = serde_json::to_string(&plain).unwrap();
    for word in ["crescendo", "smash_linger"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
    // The same pack again, with the new kinds at the capstone alone: the levels before it
    // read exactly the same.
    let with_new = views_along([vec![area], vec![], vec![], vec![crescendo(0, 0, 9, 0)]]);
    assert_eq!(plain[..3], with_new[..3]);
}

#[test]
fn the_views_show_each_levels_own_naming() {
    let along = views_along([
        vec![values_crescendo()],
        vec![crescendo(12, 40, 40, 2)],
        vec![values_linger()],
        vec![crescendo(0, 0, 9, 0)],
    ]);
    assert_eq!(
        along[0][0],
        json!({ "type": "crescendo", "burst_pct": 10, "aura_pct": 30,
            "stagger_pct": 30, "hit_stop_ticks": 2 })
    );
    assert_eq!(
        along[1][0],
        json!({ "type": "crescendo", "burst_pct": 12, "aura_pct": 40,
            "stagger_pct": 40, "hit_stop_ticks": 2 })
    );
    assert_eq!(
        along[2][0],
        json!({ "type": "smash_linger", "steps": [AAAAB, AAAAAB],
            "ticks": 60, "rate_ticks": 15, "damage_pct": 50 })
    );
    assert_eq!(
        along[3][0],
        json!({ "type": "crescendo", "stagger_pct": 9 })
    );
}

// ---- Allocations ----

/// The Hammer run with the expertise given and one foe within reach of the first swing (so a
/// swing lands and fills the gauge).
pub(crate) fn alloc_engine(expertise: Expertise) -> stella_rain_core::engine::Engine {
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

struct Played {
    /// The allocation counts of every tick.
    seen: Vec<String>,
    hashes: Vec<u64>,
    /// Whether each tick pushed no event.
    quiet: Vec<bool>,
    events: Vec<stella_rain_core::event::DomainEvent>,
    levels: Vec<Value>,
    path_len: usize,
}

/// Takes the four tree points, then plays AA, B, AAAAB and AAAAAB, each press 40 ticks apart, and
/// idles 120 ticks.
fn play_script(levels: [Vec<Value>; 4]) -> Played {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let mut e = alloc_engine(hammer_expertise(levels));
    let mut seen = Vec::new();
    let mut hashes = Vec::new();
    let mut quiet = Vec::new();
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
        quiet.push(e.events().is_empty());
        events.borrow_mut().extend(e.events().iter().cloned());
    };
    for _ in 0..80 {
        tick(&mut e, Input::default());
    }
    events.borrow_mut().clear();
    for presses in ["AA", "B", "AAAAB", "AAAAAB"] {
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
        quiet,
        events: events.into_inner(),
        levels: views,
        path_len: view.path.len(),
    }
}

/// A tick after load of a run whose style names both kinds allocates and frees as the same run
/// naming neither on every tick, and an idle tick nothing (T1b): no fold is read per tick. Both
/// runs take all four tree points and play the same script, which lands hits on AAAAB and AAAAAB.
/// The kinds act on nothing here: the crescendo names only its presentation number and the stars
/// list a smash (AAAB) the script never presses, so no outcome reads either.
#[test]
fn a_run_naming_the_starfall_kinds_allocates_as_one_naming_neither() {
    use stella_rain_core::event::DomainEvent;
    let area = json!({ "type": "area_bonus", "ticks_pct": 10 });
    // A first run warms what a first run allocates once (lazy tables), as the reactions' twin does.
    let _ = play_script([
        vec![json!({ "type": "down_bonus_pct", "pct": 1 })],
        vec![],
        vec![],
        vec![],
    ]);
    let none = play_script([
        vec![json!({ "type": "down_bonus_pct", "pct": 1 })],
        vec![area.clone()],
        vec![area.clone()],
        vec![],
    ]);
    let unpressed = linger(json!([AAAB]), 60, 15, 50);
    let named = play_script([
        vec![crescendo(0, 0, 0, 2)],
        vec![crescendo(0, 0, 0, 2)],
        vec![unpressed],
        vec![],
    ]);
    for run in [&none, &named] {
        assert_eq!(run.path_len, 3, "the places were taken");
        let hits = run
            .events
            .iter()
            .filter(|e| matches!(e, DomainEvent::Hit { .. }))
            .count();
        assert!(hits > 0, "the script lands hits");
    }
    assert_eq!(named.levels[2][0]["type"], "smash_linger");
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

/// A run whose kinds act (the stars list AAAAB and AAAAAB, which the script presses, and the
/// crescendo widens them) allocates nothing on a tick that pushes no event, and nothing on 120
/// idle ticks: the areas and the lay run in the world's own buffers.
#[test]
fn a_run_where_the_starfall_kinds_act_allocates_nothing_on_a_quiet_tick() {
    use stella_rain_core::event::DomainEvent;
    let none = play_script([
        vec![json!({ "type": "down_bonus_pct", "pct": 1 })],
        vec![],
        vec![],
        vec![],
    ]);
    let acting = play_script([
        vec![crescendo(10, 30, 30, 2)],
        vec![crescendo(10, 30, 30, 2)],
        vec![values_linger()],
        vec![],
    ]);
    assert_ne!(acting.hashes, none.hashes, "the kinds act: the runs differ");
    assert!(
        acting
            .events
            .iter()
            .filter(|e| matches!(e, DomainEvent::Hit { .. }))
            .count()
            > none
                .events
                .iter()
                .filter(|e| matches!(e, DomainEvent::Hit { .. }))
                .count(),
        "the stars add hits"
    );
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let loud: Vec<_> = acting
        .seen
        .iter()
        .zip(&acting.quiet)
        .filter(|(c, quiet)| **quiet && *c != zero)
        .collect();
    assert!(
        loud.is_empty(),
        "a quiet tick allocates: {:?}",
        loud.first()
    );
    let idle = &acting.seen[acting.seen.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing"
    );
}
