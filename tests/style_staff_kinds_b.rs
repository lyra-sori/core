//! The Staff's reactions, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the gauge fill
//! `per_reaction`, the spirit effect `gauge_fill_pct` and the style kinds `reaction_force`,
//! `reaction_pct`, `aura_cooldown_pct`, `reaction_stagger_pct` and `reaction_poise`. These tests pin
//! their bounds (read from the schema, never by text), the once-per-level and restate rules, the
//! guard that refuses them until their rule ships, the pack's step reach and the views. Test code
//! only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{DormantName, Expertise, StyleKind, StyleKindName};
use stella_rain_core::limits::{MAX_PCT, MAX_SPIRIT_LEVEL};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::validate::limits::{MAX_COMBO_DEPTH, MAX_POISE_DAMAGE};
use stella_rain_core::version::Versions;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";
const U2: &str = "$.weapons[0].styles[0].upgrade_2[0].kinds";
const CAP: &str = "$.weapons[0].styles[0].capstone[0].kinds";

const NEW_TAGS: [&str; 5] = [
    "reaction_force",
    "reaction_pct",
    "aura_cooldown_pct",
    "reaction_stagger_pct",
    "reaction_poise",
];

// ---- Data builders ----

fn gauge_with(per_reaction: u32) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 3, "step_cap": 5,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } });
    if per_reaction != 0 {
        g["per_reaction"] = json!(per_reaction);
    }
    g
}

fn gauge() -> Value {
    gauge_with(5)
}

fn spirit_with(levels: Value) -> Value {
    json!({ "type": "spirit", "decay_ticks": 1200, "levels": levels })
}

fn fill(pct: u32) -> Value {
    json!({ "type": "gauge_fill_pct", "pct": pct })
}

fn values_spirit() -> Value {
    spirit_with(json!([[], [], [fill(200)]]))
}

fn plain_spirit() -> Value {
    spirit_with(json!([[], [], []]))
}

fn reaction_pct(pct: u32) -> Value {
    json!({ "type": "reaction_pct", "pct": pct })
}

fn stagger_pct(pct: u32) -> Value {
    json!({ "type": "reaction_stagger_pct", "pct": pct })
}

fn poise(damage: u32) -> Value {
    json!({ "type": "reaction_poise", "damage": damage })
}

fn aura(class: &str, pct: u32) -> Value {
    json!({ "type": "aura_cooldown_pct", "class": class, "pct": pct })
}

fn force_gauge() -> Value {
    json!({ "type": "reaction_force", "full_gauge": true })
}

fn force_steps(steps: Value) -> Value {
    json!({ "type": "reaction_force", "steps": steps })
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

/// Refused at exactly this path with exactly this message.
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

/// The `oneOf` entry of a definition whose `type` is `tag`.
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

// ---- Round trips and schema ----

#[test]
fn the_names_round_trip_and_absent_fills_stay_absent() {
    for k in [
        gauge(),
        values_spirit(),
        reaction_pct(30),
        aura("normals", 50),
        stagger_pct(300),
        poise(20),
        force_gauge(),
        json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 }),
        json!({ "type": "reaction_force",
                "steps": ["main", "main", "main", "main", "main", "smash"], "min_presses": 5 }),
        force_steps(json!("normals")),
    ] {
        let kind: StyleKind = serde_json::from_value(k.clone()).unwrap();
        assert_eq!(serde_json::to_value(&kind).unwrap(), k);
    }
    let out = |k: Value| serde_json::to_value(serde_json::from_value::<StyleKind>(k).unwrap());
    let g = out(gauge_with(0)).unwrap();
    assert!(g.get("per_reaction").is_none(), "{g}");
    let f = out(force_steps(json!("normals"))).unwrap();
    for key in ["full_gauge", "min_spirit", "min_presses"] {
        assert!(f.get(key).is_none(), "{key}: {f}");
    }
    let f = out(force_gauge()).unwrap();
    for key in ["steps", "min_spirit", "min_presses"] {
        assert!(f.get(key).is_none(), "{key}: {f}");
    }
}

#[test]
fn the_bundled_pack_serialises_without_the_new_names() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let file: stella_rain_core::expertise::ExpertiseFile =
        serde_json::from_value(pack["expertise"].clone()).unwrap();
    let text = serde_json::to_value(&file).unwrap().to_string();
    for word in [
        "per_reaction",
        "reaction_force",
        "reaction_pct",
        "aura_cooldown_pct",
        "reaction_stagger_pct",
        "reaction_poise",
    ] {
        assert!(!text.contains(word), "{word} serialised");
    }
    // The spirit effect shares its tag with the cull's and the counter's, which the bundled pack
    // does name: read the spirits only.
    for w in &file.weapons {
        for s in &w.styles {
            for k in &s.kinds {
                if let StyleKind::Spirit(sp) = k {
                    let text = serde_json::to_string(sp).unwrap();
                    assert!(!text.contains("gauge_fill_pct"), "{text}");
                }
            }
        }
    }
}

#[test]
fn the_schema_names_the_bounds() {
    let e = expertise_schema();
    // The gauge's fields sit inline in the `gauge` kind's entry.
    let g = &variant(&e, "StyleKind", "gauge");
    assert!(g["properties"].get("per_reaction").is_some(), "{g}");
    assert!(
        g["required"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r != "per_reaction")
    );
    let spirit = variant(&e, "SpiritEffect", "gauge_fill_pct");
    assert_eq!(bound(&spirit, "pct", "minimum"), 1, "{spirit}");
    assert_eq!(
        bound(&spirit, "pct", "maximum"),
        u64::from(MAX_PCT),
        "{spirit}"
    );
    // The cull's and the counter's effects of the same tag are their own and keep their bound.
    for def in ["CullEffect", "CounterEffect"] {
        let own = variant(&e, def, "gauge_fill_pct");
        assert_eq!(bound(&own, "pct", "maximum"), 100, "{def}: {own}");
    }
    let tags: Vec<String> = def_list(&e, "AuraClass")
        .iter()
        .map(|c| c["const"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(tags, ["normals", "smashes", "rune", "area"]);
    let kind = |tag: &str| variant(&e, "StyleKind", tag);
    assert_eq!(
        bound(&kind("reaction_pct"), "pct", "maximum"),
        u64::from(MAX_PCT)
    );
    assert_eq!(bound(&kind("reaction_stagger_pct"), "pct", "minimum"), 1);
    assert_eq!(
        bound(&kind("aura_cooldown_pct"), "pct", "maximum"),
        u64::from(MAX_PCT)
    );
    let p = kind("reaction_poise");
    assert_eq!(bound(&p, "damage", "minimum"), 1);
    assert_eq!(bound(&p, "damage", "maximum"), u64::from(MAX_POISE_DAMAGE));
}

#[test]
fn there_are_thirty_nine_kinds_and_the_newest_five_are_the_reactions() {
    let tags: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
    // An intended pin of the closed list: the five reaction kinds follow `element_of`.
    assert_eq!(tags.len(), 41);
    assert_eq!(tags[33], "element_of");
    assert_eq!(tags[34..39], NEW_TAGS);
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
    assert_eq!(schema[34..39], NEW_TAGS);
}

// ---- Bounds ----

#[test]
fn per_reaction_is_zero_to_the_gauges_max() {
    valid(&alone(vec![gauge_with(0)]));
    valid(&alone(vec![gauge_with(100)]));
    refused(
        &alone(vec![gauge_with(101)]),
        &format!("{K0}[0].per_reaction"),
        "0 to the gauge's max 100 (found 101)",
    );
}

#[test]
fn a_restating_gauge_repeats_per_reaction() {
    let restate = |per_reaction: u32| {
        let mut g = gauge_with(per_reaction);
        g["per_ram_hit"] = json!(4);
        g["ram_cap"] = json!(3);
        g
    };
    let file = path_with([Some(vec![gauge()]), Some(vec![restate(6)]), None, None]);
    refused(
        &file,
        &format!("{U1}[0].per_reaction"),
        "restates the first naming's value 5 (found 6)",
    );
    valid(&path_with([
        Some(vec![gauge()]),
        Some(vec![restate(5)]),
        None,
        None,
    ]));
    // A restatement that drops it is a different value too.
    refused(
        &path_with([Some(vec![gauge()]), Some(vec![restate(0)]), None, None]),
        &format!("{U1}[0].per_reaction"),
        "restates the first naming's value 5 (found 0)",
    );
}

#[test]
fn a_spirit_fill_is_one_to_the_most_percent() {
    valid(&alone(vec![gauge(), values_spirit()]));
    for pct in [1, 1000] {
        valid(&alone(vec![
            gauge(),
            spirit_with(json!([[], [], [fill(pct)]])),
        ]));
    }
    for (pct, found) in [(0, 0), (1001, 1001)] {
        refused(
            &alone(vec![gauge(), spirit_with(json!([[], [], [fill(pct)]]))]),
            &format!("{K0}[1].levels[2][0].pct"),
            &format!("1 to 1000 (found {found})"),
        );
    }
    refused(
        &alone(vec![
            gauge(),
            spirit_with(json!([[], [], [fill(200), fill(100)]])),
        ]),
        &format!("{K0}[1].levels[2][1]"),
        "the level already names this effect",
    );
}

#[test]
fn the_cull_and_the_counter_keep_their_own_fill_bound() {
    let cull = json!({ "type": "cull", "threshold": { "pct": 10 }, "steps": "smashes",
        "effects": [{ "type": "gauge_fill_pct", "pct": 150 }] });
    let issues = issues_of(&alone(vec![gauge(), cull]), 2);
    assert!(
        issues
            .iter()
            .any(|(p, m)| p.contains("effects[0]") && m.contains("1 to 100")),
        "{issues:?}"
    );
    let counter = json!({ "type": "counter_bonus", "window_ticks": 30, "effects": [
        { "type": "refund_evade" }, { "type": "gauge_fill_pct", "pct": 150 }] });
    let issues = issues_of(&alone(vec![gauge(), counter]), 2);
    assert!(
        issues
            .iter()
            .any(|(p, m)| p.contains("effects[") && m.contains("1 to 100")),
        "{issues:?}"
    );
}

#[test]
fn a_restating_spirit_replaces_or_keeps_the_fill() {
    let upgrade = spirit_with(json!([[], [], [fill(300)]]));
    valid(&path_with([
        Some(vec![gauge(), values_spirit()]),
        Some(vec![upgrade]),
        None,
        None,
    ]));
    let only_damage = spirit_with(json!([[], [], [{ "type": "damage_pct", "pct": 5 }]]));
    valid(&path_with([
        Some(vec![gauge(), values_spirit()]),
        Some(vec![only_damage]),
        None,
        None,
    ]));
}

#[test]
fn the_scalar_kinds_are_one_to_their_most() {
    for (make, key) in [
        (reaction_pct as fn(u32) -> Value, "pct"),
        (stagger_pct, "pct"),
        (poise, "damage"),
    ] {
        let most = if key == "pct" {
            MAX_PCT
        } else {
            MAX_POISE_DAMAGE
        };
        assert_eq!(most, 1000);
        valid(&alone(vec![make(1)]));
        valid(&alone(vec![make(most)]));
        for bad in [0, most + 1] {
            refused(
                &alone(vec![make(bad)]),
                &format!("{K0}[0].{key}"),
                &format!("1 to 1000 (found {bad})"),
            );
        }
    }
    for class in ["normals", "smashes", "rune", "area"] {
        valid(&alone(vec![aura(class, 50)]));
    }
    for bad in [0, 1001] {
        refused(
            &alone(vec![aura("rune", bad)]),
            &format!("{K0}[0].pct"),
            &format!("1 to 1000 (found {bad})"),
        );
    }
}

#[test]
fn the_parser_refuses_an_unknown_key_kind_or_class() {
    for bad in [
        json!({ "type": "reaction_pct", "percent": 30 }),
        json!({ "type": "reaction_burst", "pct": 30 }),
        json!({ "type": "aura_cooldown_pct", "class": "beam", "pct": 50 }),
        json!({ "type": "reaction_force", "full_gauge": true, "min_press": 2 }),
    ] {
        assert!(
            serde_json::from_value::<StyleKind>(bad.clone()).is_err(),
            "{bad}"
        );
        assert!(matches!(
            parse_at(&alone(vec![bad]), 2),
            Err(Error::Parse { .. })
        ));
    }
}

// ---- Restate rules ----

#[test]
fn a_level_names_each_scalar_kind_once_and_every_level_may() {
    for (make, word) in [
        (reaction_pct as fn(u32) -> Value, "reaction_pct"),
        (stagger_pct, "reaction_stagger_pct"),
    ] {
        refused(
            &alone(vec![make(30), make(40)]),
            &format!("{K0}[1]"),
            &format!("the level already names a {word}"),
        );
        valid(&path_with([
            Some(vec![make(30)]),
            None,
            Some(vec![make(50)]),
            Some(vec![make(70)]),
        ]));
    }
    refused(
        &alone(vec![poise(20), poise(30)]),
        &format!("{K0}[1]"),
        "the level already names a reaction_poise",
    );
    valid(&path_with([
        Some(vec![poise(20)]),
        Some(vec![poise(30)]),
        None,
        None,
    ]));
    // Infusion's pair.
    valid(&path_with([
        None,
        Some(vec![reaction_pct(30)]),
        Some(vec![aura("normals", 50)]),
        Some(vec![stagger_pct(300), poise(20)]),
    ]));
}

#[test]
fn a_cooldown_is_once_a_class_a_level() {
    refused(
        &alone(vec![aura("normals", 50), aura("normals", 25)]),
        &format!("{K0}[1]"),
        "the level already names a cooldown for this class",
    );
    valid(&alone(vec![aura("normals", 50), aura("smashes", 25)]));
    valid(&path_with([
        Some(vec![aura("normals", 50)]),
        Some(vec![aura("normals", 25), aura("area", 80)]),
        None,
        None,
    ]));
}

// ---- reaction_force ----

#[test]
fn a_force_names_one_selector() {
    refused(
        &alone(vec![json!({ "type": "reaction_force" })]),
        &format!("{K0}[0]"),
        "names one of steps and full_gauge",
    );
    refused(
        &alone(vec![
            gauge(),
            json!({ "type": "reaction_force", "steps": "normals", "full_gauge": true }),
        ]),
        &format!("{K0}[1]"),
        "names one of steps and full_gauge, not both",
    );
}

#[test]
fn a_forced_path_is_one_to_six_presses() {
    let path = |n: usize| json!(vec!["main"; n]);
    assert_eq!(MAX_COMBO_DEPTH, 6);
    for n in [1, 6] {
        valid(&alone(vec![force_steps(path(n))]));
    }
    for n in [0, 7] {
        refused(
            &alone(vec![force_steps(path(n))]),
            &format!("{K0}[0].steps"),
            &format!("1 to 6 presses (found {n})"),
        );
    }
    for group in ["normals", "smashes"] {
        valid(&alone(vec![force_steps(json!(group))]));
    }
}

#[test]
fn the_full_gauge_needs_a_gauge_before_it() {
    let text = "the kind reads the weapon gauge: the style names a gauge at or before the level";
    refused(&alone(vec![force_gauge()]), &format!("{K0}[0]"), text);
    valid(&alone(vec![gauge(), force_gauge()]));
    refused(
        &alone(vec![force_gauge(), gauge()]),
        &format!("{K0}[0]"),
        text,
    );
    valid(&path_with([
        Some(vec![gauge()]),
        None,
        None,
        Some(vec![force_gauge()]),
    ]));
}

#[test]
fn a_spirit_condition_needs_a_spirit_before_it() {
    let with = |n: u32| json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": n });
    let text = "the kind needs a spirit at or before the level";
    for n in 1..=u32::from(MAX_SPIRIT_LEVEL) {
        valid(&alone(vec![gauge(), values_spirit(), with(n)]));
    }
    for n in [0, 4] {
        refused(
            &alone(vec![gauge(), values_spirit(), with(n)]),
            &format!("{K0}[2].min_spirit"),
            &format!("1 to 3 (found {n})"),
        );
    }
    refused(
        &alone(vec![gauge(), with(3)]),
        &format!("{K0}[1].min_spirit"),
        text,
    );
    refused(
        &alone(vec![gauge(), with(3), values_spirit()]),
        &format!("{K0}[1].min_spirit"),
        text,
    );
    valid(&path_with([
        Some(vec![gauge(), values_spirit()]),
        None,
        None,
        Some(vec![with(3)]),
    ]));
}

#[test]
fn a_press_condition_needs_steps_and_one_to_five_presses() {
    let with = |n: u32| json!({ "type": "reaction_force", "steps": "normals", "min_presses": n });
    for n in 1..=5 {
        valid(&alone(vec![with(n)]));
    }
    for n in [0, 6] {
        refused(
            &alone(vec![with(n)]),
            &format!("{K0}[0].min_presses"),
            &format!("1 to 5 (found {n})"),
        );
    }
    refused(
        &alone(vec![
            gauge(),
            json!({ "type": "reaction_force", "full_gauge": true, "min_presses": 2 }),
        ]),
        &format!("{K0}[1].min_presses"),
        "needs steps: the full-gauge attack has no presses",
    );
}

#[test]
fn a_force_is_once_a_level_and_a_later_one_replaces() {
    refused(
        &alone(vec![
            force_steps(json!("normals")),
            force_steps(json!("smashes")),
        ]),
        &format!("{K0}[1]"),
        "the level already names a reaction_force",
    );
    valid(&path_with([
        Some(vec![force_steps(json!("normals"))]),
        None,
        Some(vec![force_steps(json!("smashes"))]),
        Some(vec![force_steps(json!(["main", "smash"]))]),
    ]));
    let _ = (U2, CAP);
}

#[test]
fn the_values_pair_is_valid() {
    valid(&alone(vec![
        gauge(),
        values_spirit(),
        json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 }),
    ]));
    valid(&alone(vec![json!({ "type": "reaction_force",
        "steps": ["main", "main", "main", "main", "main", "smash"], "min_presses": 5 })]));
}

#[test]
fn every_name_is_refused_at_version_one_with_the_kinds() {
    for kinds in [
        vec![reaction_pct(30)],
        vec![stagger_pct(300)],
        vec![poise(20)],
        vec![aura("rune", 50)],
        vec![force_steps(json!("normals"))],
        vec![gauge()],
        vec![gauge(), values_spirit()],
    ] {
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
        Ok(_) => panic!("the dormant names cannot load"),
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

const SEVEN_TAGS: [&str; 7] = [
    "gauge.per_reaction",
    "spirit.gauge_fill_pct",
    "reaction_force",
    "reaction_pct",
    "aura_cooldown_pct",
    "reaction_stagger_pct",
    "reaction_poise",
];

#[test]
fn the_seven_names_are_dormant_and_listed_once_at_the_end() {
    for tag in SEVEN_TAGS {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        // `aura_cooldown_pct` ships with the aura's application cooldown; the other six wait.
        assert_eq!(
            found[0].shipped(),
            tag == "aura_cooldown_pct",
            "{tag}: flip this when its rule ships"
        );
    }
    let n = DormantName::ALL.len();
    let tail: Vec<&str> = DormantName::ALL[n - 9..n - 2]
        .iter()
        .map(|d| d.tag())
        .collect();
    assert_eq!(tail, SEVEN_TAGS);
    assert_eq!(n, 43);
    assert_eq!(DormantName::ALL[n - 10].tag(), "smash_repeat.element");
}

#[test]
fn a_pack_naming_each_is_refused_at_its_path_alone() {
    let cases: [(Vec<Value>, &str, &str); 7] = [
        (
            vec![gauge()],
            ".kinds[0].per_reaction",
            "the field per_reaction is not built yet",
        ),
        (
            vec![gauge_with(0), values_spirit()],
            ".kinds[1].levels[2][0]",
            "the effect gauge_fill_pct is not built yet",
        ),
        (
            vec![
                gauge_with(0),
                plain_spirit(),
                json!({ "type": "reaction_force",
                "full_gauge": true, "min_spirit": 3 }),
            ],
            ".kinds[2]",
            "the kind reaction_force is not built yet",
        ),
        (
            vec![force_steps(json!("normals"))],
            ".kinds[0]",
            "the kind reaction_force is not built yet",
        ),
        (
            vec![reaction_pct(30)],
            ".kinds[0]",
            "the kind reaction_pct is not built yet",
        ),
        (
            vec![stagger_pct(300)],
            ".kinds[0]",
            "the kind reaction_stagger_pct is not built yet",
        ),
        (
            vec![poise(20)],
            ".kinds[0]",
            "the kind reaction_poise is not built yet",
        ),
    ];
    for (kinds, tail, message) in cases {
        let pack = hammer_pack([kinds, vec![], vec![], vec![]]);
        let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
        assert_eq!(
            export_issues(&pack),
            vec![(format!("{base}{tail}"), message.to_owned())],
        );
    }
}

#[test]
fn located_lists_the_name_and_its_tail() {
    let located = |k: Value| {
        let kind: StyleKind = serde_json::from_value(k).unwrap();
        DormantName::located(&kind)
            .into_iter()
            .map(|(n, at)| (n.tag(), at))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        located(gauge()),
        vec![("gauge.per_reaction", ".per_reaction".to_owned())]
    );
    assert!(located(gauge_with(0)).is_empty());
    assert_eq!(
        located(values_spirit()),
        vec![("spirit.gauge_fill_pct", ".levels[2][0]".to_owned())]
    );
    assert!(located(plain_spirit()).is_empty());
    // `smash_repeat.element` locates as it did.
    let repeat = spirit_with(json!([[{ "type": "smash_repeat", "repeats": [
        { "after_ticks": 20, "repeat_pct": 20, "element": "next" }] }, fill(150)]]));
    assert_eq!(
        located(repeat),
        vec![
            (
                "smash_repeat.element",
                ".levels[0][0].repeats[0].element".to_owned()
            ),
            ("spirit.gauge_fill_pct", ".levels[0][1]".to_owned()),
        ]
    );
    for (k, tag) in [
        (reaction_pct(30), "reaction_pct"),
        (stagger_pct(300), "reaction_stagger_pct"),
        (poise(20), "reaction_poise"),
        (force_gauge(), "reaction_force"),
    ] {
        assert_eq!(located(k), vec![(tag, String::new())]);
    }
}

#[test]
fn a_pack_naming_aura_cooldown_pct_loads_and_the_other_six_stay_refused() {
    for class in ["normals", "smashes", "rune", "area"] {
        let pack = hammer_pack([vec![aura(class, 50)], vec![], vec![], vec![]]);
        assert_eq!(pack_issues(&pack), vec![], "{class}");
    }
    // Located lists unshipped names only: the shipped one has no tail to point at.
    let kind: StyleKind = serde_json::from_value(aura("area", 90)).unwrap();
    assert!(DormantName::located(&kind).is_empty());
    for tag in SEVEN_TAGS.iter().filter(|t| **t != "aura_cooldown_pct") {
        let n = DormantName::ALL.iter().find(|n| n.tag() == *tag).unwrap();
        assert!(!n.shipped(), "{tag} is still refused");
    }
}

#[test]
fn the_bundled_pack_names_none_of_them() {
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

#[test]
fn the_pack_check_reads_the_kinds_as_kinds_that_change_no_step() {
    let pack = hammer_pack([
        vec![
            reaction_pct(30),
            stagger_pct(300),
            poise(20),
            aura("normals", 50),
        ],
        vec![force_steps(json!("normals"))],
        vec![],
        vec![reaction_pct(40)],
    ]);
    let issues = pack_issues(&pack);
    assert!(!issues.is_empty());
    assert!(
        issues.iter().all(|(_, m)| m.contains("not built yet")),
        "{issues:?}"
    );
}

#[test]
fn a_forced_step_must_reach_the_base_tree() {
    let pack = hammer_pack([
        vec![force_steps(json!([
            "main", "main", "main", "main", "main", "main"
        ]))],
        vec![],
        vec![],
        vec![],
    ]);
    let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
    assert!(
        export_issues(&pack).contains(&(
            format!("{base}.kinds[0].steps"),
            "no such step in the weapon's base tree".to_owned()
        )),
        "{:?}",
        export_issues(&pack)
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

fn engine_with(expertise: Expertise) -> stella_rain_core::engine::Engine {
    crate::style_grants::build(expertise)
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
fn the_views_show_the_gauge_fill_and_the_spirit_effect() {
    let along = views_along([vec![gauge(), values_spirit()], vec![], vec![], vec![]]);
    let g = &along[0][0];
    assert_eq!(
        g["fills"],
        json!([{ "type": "per_reaction", "amount": 5 }]),
        "{g}"
    );
    let s = &along[0][1];
    assert_eq!(
        s["effects"],
        json!([{ "level": 3, "effect": { "type": "gauge_fill_pct", "pct": 200 } }]),
        "{s}"
    );
}

#[test]
fn the_views_show_each_levels_own_naming() {
    let along = views_along([
        vec![gauge(), values_spirit()],
        vec![reaction_pct(30)],
        vec![aura("normals", 50)],
        vec![
            stagger_pct(300),
            poise(20),
            json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 }),
        ],
    ]);
    assert_eq!(along[1][0], json!({ "type": "reaction_pct", "pct": 30 }));
    assert_eq!(
        along[2][0],
        json!({ "type": "aura_cooldown_pct", "class": "normals", "pct": 50 })
    );
    assert_eq!(
        along[3][0],
        json!({ "type": "reaction_stagger_pct", "pct": 300 })
    );
    assert_eq!(
        along[3][1],
        json!({ "type": "reaction_poise", "damage": 20 })
    );
    assert_eq!(
        along[3][2],
        json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 })
    );
}

#[test]
fn a_forced_steps_view_prints_its_press_condition_and_no_gauge_key() {
    let along = views_along([
        vec![json!({ "type": "reaction_force",
            "steps": ["main", "main", "main", "main", "main", "smash"], "min_presses": 5 })],
        vec![],
        vec![],
        vec![],
    ]);
    assert_eq!(
        along[0][0],
        json!({ "type": "reaction_force",
            "steps": ["main", "main", "main", "main", "main", "smash"], "min_presses": 5 })
    );
}

#[test]
fn a_level_with_no_kinds_prints_no_key_of_the_new_names() {
    let along = views_along([vec![], vec![], vec![], vec![]]);
    for (i, v) in along.iter().enumerate() {
        assert!(v == &json!([]) || v.is_null(), "level {i}: {v}");
    }
    let neutral = json!({ "type": "down_bonus_pct", "pct": 1 });
    let along = views_along([vec![neutral], vec![], vec![], vec![]]);
    assert_eq!(along[0], json!([{ "type": "down_bonus_pct", "pct": 1 }]));
}

/// The first tree pick's kinds of the bundled Sword, as the public snapshot prints them.
fn bundled_sword_ready(expertise: Expertise) -> Value {
    let snap = engine_for("giant_sword", expertise).snapshot();
    serde_json::to_value(
        snap.players[0]
            .tree_ready
            .as_ref()
            .expect("a pick is ready"),
    )
    .unwrap()
}

fn bundled_expertise_bytes() -> &'static [u8] {
    crate::common::bundled_file("expertise")
}

#[test]
fn the_bundled_gauges_print_as_they_did() {
    let expertise = Expertise::parse(bundled_expertise_bytes(), Versions::CURRENT).unwrap();
    let snap = engine_for("giant_sword", expertise).snapshot();
    let ready = snap.players[0]
        .tree_ready
        .as_ref()
        .expect("a pick is ready");
    // The text `gameplay_observables` pins: an empty fills list, no new field.
    let gauges: Vec<String> = ready
        .kinds
        .iter()
        .flatten()
        .map(|k| format!("{k:?}"))
        .filter(|k| k.starts_with("Gauge {"))
        .collect();
    assert!(!gauges.is_empty(), "the Sword's first style names a gauge");
    assert!(
        gauges
            .iter()
            .all(|g| g == "Gauge { max: 100, spend: FullSmash, fills: [] }"),
        "{gauges:?}"
    );
}

#[test]
fn the_bundled_pack_prints_the_same_view_through_a_round_trip() {
    // Reading the bundled expertise and writing it back prints the same bytes, and the snapshot
    // built from either is byte for byte the same with none of the new keys in it.
    let file: stella_rain_core::expertise::ExpertiseFile =
        serde_json::from_slice(bundled_expertise_bytes()).unwrap();
    let again = serde_json::to_vec(&file).unwrap();
    let direct = Expertise::parse(bundled_expertise_bytes(), Versions::CURRENT).unwrap();
    let round = Expertise::parse(&again, Versions::CURRENT).unwrap();
    let (direct, round) = (bundled_sword_ready(direct), bundled_sword_ready(round));
    assert_eq!(direct.to_string(), round.to_string());
    let text = direct.to_string();
    for key in [
        "per_reaction",
        "gauge_fill_pct",
        "reaction_force",
        "reaction_pct",
        "aura_cooldown_pct",
        "reaction_stagger_pct",
        "reaction_poise",
        "min_spirit",
        "min_presses",
    ] {
        assert!(!text.contains(key), "{key} printed: {text}");
    }
}

// ---- Allocations ----

/// The Hammer run with the expertise given and one foe within reach of the first swing (so a
/// swing lands and fills the gauge).
fn alloc_engine(expertise: Expertise) -> stella_rain_core::engine::Engine {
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

/// A gauge that part-fills (20 a step, cap 20), optionally with the reactions' fill.
fn part_gauge(per_reaction: u32) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 20, "step_cap": 20,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } });
    if per_reaction != 0 {
        g["per_reaction"] = json!(per_reaction);
    }
    g
}

struct Played {
    /// The allocation counts of every tick.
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
    let mut e = alloc_engine(hammer_expertise(levels));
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

/// A tick after load of a run whose style names all seven names allocates and frees as the same run
/// naming none on every tick, and an idle tick nothing (T1b): no fold is read per tick. Both runs
/// take all four tree points and play the same script, which lands hits, fills the gauge and spends
/// it. Passes at once: nothing reads a grant.
#[test]
fn a_run_naming_the_reactions_allocates_as_one_naming_none() {
    use stella_rain_core::event::DomainEvent;
    let spirit = |extra: Option<Value>| {
        let mut level = vec![json!({ "type": "damage_pct", "pct": 1 })];
        level.extend(extra);
        spirit_with(json!([[], [], level]))
    };
    let neutral = json!({ "type": "down_bonus_pct", "pct": 1 });
    let area = json!({ "type": "area_bonus", "ticks_pct": 10 });
    let _ = play_script([vec![part_gauge(0)], vec![], vec![], vec![]]);
    let none = play_script([
        vec![part_gauge(0), spirit(None), neutral],
        vec![area.clone()],
        vec![area.clone()],
        vec![area],
    ]);
    let named = play_script([
        vec![part_gauge(20), spirit(Some(fill(200))), reaction_pct(30)],
        vec![aura("normals", 50)],
        vec![stagger_pct(300), poise(20)],
        vec![json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 })],
    ]);
    for run in [&none, &named] {
        assert_eq!(run.path_len, 3, "the places were taken");
        let count = |f: fn(&DomainEvent) -> bool| run.events.iter().filter(|e| f(e)).count();
        assert!(
            count(|e| matches!(e, DomainEvent::Hit { .. })) > 0,
            "the script lands hits"
        );
        assert!(
            count(|e| matches!(e, DomainEvent::GaugeSpent { .. })) > 0,
            "the gauge is spent"
        );
    }
    assert_eq!(
        named.levels[0][2],
        json!({ "type": "reaction_pct", "pct": 30 })
    );
    assert_eq!(
        named.levels[0][0]["fills"],
        json!([{ "type": "per_reaction", "amount": 20 }])
    );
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

// ---- The bundled pack ----

#[test]
fn the_bundled_pack_bytes_are_unchanged() {
    // The bundled pack's SHA-256 is the one `tests/pack_pins.toml` holds.
    let pins = include_str!("pack_pins.toml");
    let want = pins
        .lines()
        .find_map(|l| l.strip_prefix("pack_sha256 = \""))
        .and_then(|l| l.strip_suffix('"'))
        .expect("the pack's pin");
    let sha = stella_rain_core::content_hash::sha256(Pack::BUNDLED);
    let got: String = sha.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(got, want);
}

// ---- reaction_force's reach, the accepting side ----

#[test]
fn a_forced_step_the_base_tree_has_meets_the_guard_alone() {
    for steps in [
        json!(["main", "main"]),
        json!(["main", "smash"]),
        json!("normals"),
    ] {
        let pack = hammer_pack([vec![force_steps(steps.clone())], vec![], vec![], vec![]]);
        let base = format!("$.weapons[{}].styles[0]", hammer_at(&pack));
        assert_eq!(
            export_issues(&pack),
            vec![(
                format!("{base}.kinds[0]"),
                "the kind reaction_force is not built yet".to_owned()
            )],
            "{steps}"
        );
    }
}
