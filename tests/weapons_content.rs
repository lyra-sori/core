//! The weapon trees are content (WP1): `content/weapons.json` holds what `presets` held as Rust
//! constants, and a pack carries the file.

use crate::common;
use serde_json::{Value, json};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay;
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;
use stella_rain_core::weapons::{MAX_TREES, MAX_WEAPONS, Weapons};

/// Every tree of every weapon as `presets::weapon_tree` gave it before the move
/// (`{weapon: {tree: definition}}`).
const BEFORE: &str = include_str!("fixtures/weapons_before.json");

/// The AAA step of a weapon's base tree in the `BEFORE` shape.
fn aaa<'a>(v: &'a mut Value, weapon: &str) -> &'a mut serde_json::Map<String, Value> {
    v[weapon][format!("{weapon}_base")]["combo"]["main"]["next"]["main"]["next"]["main"]
        .as_object_mut()
        .unwrap()
}

/// Every `{"preset": {"id", "args"}}` in `v` becomes `{"inline": <that preset's phases>}`.
fn expand_presets(v: &mut Value) {
    match v {
        Value::Object(map) => {
            if let Some(p) = map.get("preset") {
                let id = p["id"].as_str().expect("a preset id").to_string();
                assert_eq!(
                    p["args"],
                    json!([]),
                    "the bundled presets take no arguments"
                );
                map.remove("preset");
                map.insert("inline".to_string(), preset_phases(&id));
            } else {
                map.values_mut().for_each(expand_presets);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(expand_presets),
        _ => {}
    }
}

#[test]
fn the_bundled_weapons_file_holds_the_hammer_and_sword_trees_as_before() {
    let bytes = std::fs::read(crate::data_root::data_root().join("content/weapons.json"))
        .expect("content/weapons.json");
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    let mut before: Value = serde_json::from_str(BEFORE).unwrap();
    // The plain base trees: the Sword's AAA charge and the Hammer's AAA hold moved into the
    // styles `spirit_blade` and `momentum`, which grant the same values (checked below).
    let moved_charge = aaa(&mut before, "giant_sword")
        .remove("charge")
        .expect("a charge");
    let moved_hold = aaa(&mut before, "giant_hammer")
        .remove("hold")
        .expect("a hold");
    // The Sword's and the Hammer's steps are inline copies of the presets they named: expand each
    // preset of the old tree the same way, so the compare still proves its steps, keys and branches.
    expand_presets(&mut before["giant_sword"]);
    expand_presets(&mut before["giant_hammer"]);
    let mut now = serde_json::Map::new();
    // The weapons the old file held: a weapon the old content never had (the Yo-Yo, the Umbrella) is
    // read by `yo_yo_content` and `umbrella_content`, not matched against `BEFORE`.
    for weapon in file["weapons"].as_array().expect("a weapons list") {
        if before.get(weapon["id"].as_str().unwrap()).is_none() {
            continue;
        }
        let mut trees = serde_json::Map::new();
        for tree in weapon["trees"].as_array().expect("a trees list") {
            trees.insert(
                tree["id"].as_str().unwrap().to_string(),
                tree["weapon"].clone(),
            );
        }
        now.insert(weapon["id"].as_str().unwrap().to_string(), trees.into());
    }
    stella_rain_core::pack::compare_json_values(&before, &Value::Object(now.clone()), "$")
        .expect("structural match");

    // The removed values are what the styles grant (the fixture compares by structure, its tick
    // numbers being older than the content's).
    let expertise: Value = serde_json::from_slice(
        &std::fs::read(crate::data_root::data_root().join("content/expertise.json"))
            .expect("content/expertise.json"),
    )
    .unwrap();
    let grant = |style: &str, key: &str| -> Value {
        let found = expertise["weapons"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|w| w["styles"].as_array().unwrap())
            .find(|s| s["id"] == style)
            .unwrap_or_else(|| panic!("style {style}"));
        found["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["type"] == "replace_step" && k["step"] == json!(["main", "main", "main"]))
            .unwrap_or_else(|| panic!("{style} replaces AAA"))["grant"][key]
            .clone()
    };
    stella_rain_core::pack::compare_json_values(
        &moved_charge,
        &grant("spirit_blade", "charge"),
        "$",
    )
    .expect("spirit_blade grants the Sword's charge");
    stella_rain_core::pack::compare_json_values(&moved_hold, &grant("momentum", "hold"), "$")
        .expect("momentum grants the Hammer's hold");

    // Mutating a number still matches structurally
    let mut numeric_mutated = Value::Object(now.clone());
    numeric_mutated["giant_hammer"]["giant_hammer_base"]["assist_range"] = json!(99999);
    assert!(
        stella_rain_core::pack::compare_json_values(&before, &numeric_mutated, "$").is_ok(),
        "mutating numbers must succeed under numbers-only comparison"
    );

    // Mutating a structural key fails
    let mut key_mutated = Value::Object(now);
    key_mutated["giant_hammer"]["giant_hammer_base"]
        .as_object_mut()
        .unwrap()
        .remove("assist_range");
    assert!(
        stella_rain_core::pack::compare_json_values(&before, &key_mutated, "$").is_err(),
        "mutating structural keys must fail under numbers-only comparison"
    );
}

#[test]
fn a_pack_without_weapons_is_refused() {
    let mut v: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    assert!(v.as_object_mut().unwrap().remove("weapons").is_some());
    let bytes = serde_json::to_vec(&v).unwrap();
    assert!(Pack::from_bytes(&bytes).is_err());
}

fn bundled_file() -> Value {
    serde_json::from_slice(
        &std::fs::read(crate::data_root::data_root().join("content/weapons.json")).unwrap(),
    )
    .unwrap()
}

fn refused(v: &Value) -> Vec<String> {
    match Weapons::parse(v.to_string().as_bytes(), Versions::CURRENT) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| i.path).collect(),
        other => panic!("not refused as Invalid: {:?}", other.map(|_| ())),
    }
}

#[test]
fn the_bundled_file_is_what_the_bundled_pack_holds() {
    let w = Weapons::parse(common::bundled_file("weapons"), Versions::CURRENT).unwrap();
    assert_eq!(&w, Weapons::bundled());
    let ids: Vec<_> = w.ids().map(|i| i.as_str()).collect();
    assert_eq!(
        ids,
        [
            "giant_hammer",
            "giant_scissors",
            "giant_scythe",
            "giant_sword",
            "giant_tuna",
            "giant_umbrella",
            "giant_yo_yo"
        ]
    );
}

#[test]
fn the_counts_are_bounded_and_ids_are_unique_and_registered() {
    let mut v = bundled_file();
    v["weapons"][1]["id"] = json!("giant_hammer");
    assert_eq!(refused(&v), ["$.weapons[1].id"]);
    let mut v = bundled_file();
    v["weapons"][0]["id"] = json!("no_such_weapon");
    assert_eq!(refused(&v), ["$.weapons[0].id"]);
    let mut v = bundled_file();
    v["weapons"][0]["trees"] = json!([]);
    assert_eq!(refused(&v), ["$.weapons[0].trees"]);
    let mut v = bundled_file();
    let tree = v["weapons"][0]["trees"][0].clone();
    v["weapons"][0]["trees"] = json!(vec![tree; MAX_TREES + 1]);
    assert!(refused(&v).contains(&"$.weapons[0].trees".to_string()));
    let mut v = bundled_file();
    v["weapons"] = json!([]);
    assert_eq!(refused(&v), ["$.weapons"]);
    let mut v = bundled_file();
    let entry = v["weapons"][0].clone();
    v["weapons"] = json!(vec![entry; MAX_WEAPONS + 1]);
    assert!(refused(&v).contains(&"$.weapons".to_string()));
}

#[test]
fn a_tree_is_checked_as_a_stage_s_inline_weapon_is() {
    let mut v = bundled_file();
    v["weapons"][0]["trees"][0]["weapon"]["combo"]["main"]["attack"] =
        json!({"preset": {"id": "no_such_preset"}});
    let paths = refused(&v);
    assert_eq!(paths.len(), 1, "{paths:?}");
    assert!(
        paths[0].starts_with("$.weapons[0].trees[0].weapon.combo"),
        "{paths:?}"
    );
    let mut v = bundled_file();
    v["weapons"][0]["trees"][0]["id"] = json!("Not A Tree");
    assert_eq!(refused(&v), ["$.weapons[0].trees[0].id"]);
}

#[test]
fn a_pack_with_more_weapons_than_the_budget_is_refused_before_its_files_are_read() {
    let mut v: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let entry = v["weapons"]["weapons"][0].clone();
    v["weapons"]["weapons"] = json!(vec![entry; MAX_WEAPONS + 1]);
    match Pack::from_bytes(&serde_json::to_vec(&v).unwrap()) {
        Err(PackError::Budget { path, .. }) => assert_eq!(path, "$.weapons.weapons"),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

#[test]
fn a_run_made_with_other_weapons_does_not_verify_against_this_pack() {
    let a = RunContent::bundled().clone();
    let mut v = bundled_file();
    v["weapons"][0]["trees"][0]["weapon"]["window_ticks"] = json!(21);
    let b = a
        .clone()
        .with_weapons(Weapons::parse(v.to_string().as_bytes(), Versions::CURRENT).unwrap());
    assert_ne!(
        run_replay::content_sha256_with("trial", &a),
        run_replay::content_sha256_with("trial", &b)
    );
}

/// T1: a weapon has exactly one base tree (ADR-SIM-9 point 2).
#[test]
fn a_weapon_has_exactly_one_base_tree() {
    assert_eq!(MAX_TREES, 1);
    let mut v = bundled_file();
    let mut second = v["weapons"][0]["trees"][0].clone();
    second["id"] = json!("giant_hammer_other");
    v["weapons"][0]["trees"] = json!([v["weapons"][0]["trees"][0].clone(), second]);
    assert_eq!(refused(&v), ["$.weapons[0].trees"]);
    let err = Weapons::parse(v.to_string().as_bytes(), Versions::CURRENT).unwrap_err();
    assert!(
        format!("{err:?}").contains("exactly one base tree (found 2)"),
        "{err:?}"
    );
}

/// T1: a pack with two trees on a weapon is refused by the budget, before its files are read.
#[test]
fn a_pack_with_two_trees_on_a_weapon_is_refused_before_its_files_are_read() {
    let mut v: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let tree = v["weapons"]["weapons"][0]["trees"][0].clone();
    v["weapons"]["weapons"][0]["trees"] = json!([tree.clone(), tree]);
    match Pack::from_bytes(&serde_json::to_vec(&v).unwrap()) {
        Err(PackError::Budget { path, .. }) => assert_eq!(path, "$.weapons.weapons[0].trees"),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

// --- The Sword's tempo ------------------------------------------------------------------------

/// The sword's 13 player steps: name, path of `main`/`smash` keys from the tree's root, and the
/// wind-up, active and recovery ticks before the move to 1.5 times (the table of the retune).
/// A step of the table: name, path, ticks before and ticks after.
type SwordStep = (&'static str, &'static [&'static str], [u64; 3], [u64; 3]);

const SWORD_STEPS: [SwordStep; 13] = [
    ("A", &["combo", "main"], [4, 3, 10], [6, 5, 15]),
    ("AA", &["combo", "main", "main"], [4, 3, 10], [6, 5, 15]),
    (
        "AAA",
        &["combo", "main", "main", "main"],
        [6, 3, 12],
        [9, 5, 18],
    ),
    (
        "AAAA",
        &["combo", "main", "main", "main", "main"],
        [4, 3, 10],
        [6, 5, 15],
    ),
    (
        "AAAAA",
        &["combo", "main", "main", "main", "main", "main"],
        [6, 3, 12],
        [9, 5, 18],
    ),
    ("B", &["combo", "smash"], [4, 3, 10], [6, 5, 15]),
    ("AB", &["combo", "main", "smash"], [6, 3, 12], [9, 5, 18]),
    (
        "AAB",
        &["combo", "main", "main", "smash"],
        [10, 5, 18],
        [15, 8, 27],
    ),
    (
        "AAAB",
        &["combo", "main", "main", "main", "smash"],
        [13, 4, 23],
        [20, 6, 35],
    ),
    (
        "AAAAB",
        &["combo", "main", "main", "main", "main", "smash"],
        [13, 5, 20],
        [20, 8, 30],
    ),
    (
        "AAAAAB",
        &["combo", "main", "main", "main", "main", "main", "smash"],
        [15, 5, 28],
        [23, 8, 42],
    ),
    ("dash main", &["dash", "main"], [6, 3, 12], [9, 5, 18]),
    ("dash smash", &["dash", "smash"], [4, 3, 10], [6, 5, 15]),
];

/// The step at `path` of the bundled sword tree: `main`/`smash` below the root's `combo` or `dash`
/// go through each step's `next`.
fn sword_step(path: &[&str]) -> Value {
    let file = bundled_file();
    let sword = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "giant_sword")
        .expect("the sword");
    let mut at = &sword["trees"][0]["weapon"][path[0]];
    for (i, key) in path[1..].iter().enumerate() {
        if i > 0 {
            at = &at["next"];
        }
        at = &at[*key];
    }
    // The first element of `path` is `combo` or `dash`, whose own `main`/`smash` is the step.
    at["attack"].clone()
}

fn phase_ticks(attack: &Value) -> [u64; 3] {
    let phases = attack["inline"].as_array().expect("an inline step");
    assert_eq!(phases.len(), 3);
    [0, 1, 2].map(|i| phases[i]["ticks"].as_u64().unwrap())
}

fn preset_phases(id: &str) -> Value {
    let file: Value = serde_json::from_slice(
        &std::fs::read(crate::data_root::data_root().join("content/attack_presets.json")).unwrap(),
    )
    .unwrap();
    file["presets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("preset {id}"))["phases"]
        .clone()
}

/// What each of the nine steps named before the retune.
const SWORD_PRESET_STEPS: [(&str, &str); 9] = [
    ("A", "slash"),
    ("AA", "slash"),
    ("AAA", "thrust"),
    ("AAAA", "slash"),
    ("AAAAA", "thrust"),
    ("B", "slash"),
    ("AB", "thrust"),
    ("dash main", "thrust"),
    ("dash smash", "slash"),
];

/// A step's phases with every `ticks` set to `ticks` (to compare all the other fields).
fn without_ticks(phases: &Value) -> Value {
    let mut v = phases.clone();
    for p in v.as_array_mut().unwrap() {
        p["ticks"] = json!(0);
    }
    v
}

#[test]
fn the_sword_steps_are_inline_copies_of_the_presets_they_used() {
    for (name, path, _, _) in SWORD_STEPS {
        let step = sword_step(path);
        assert!(step.get("preset").is_none(), "{name} still names a preset");
        assert!(step.get("inline").is_some(), "{name} is not inline");
    }
    // The nine former preset steps equal their preset in every field but the ticks the retune
    // moved (the kind, the hit box and the damage type are the preset's).
    for (name, id) in SWORD_PRESET_STEPS {
        let (_, path, _, _) = SWORD_STEPS.iter().find(|s| s.0 == name).unwrap();
        let step = sword_step(path);
        assert_eq!(
            without_ticks(&step["inline"]),
            without_ticks(&preset_phases(id)),
            "{name} is not {id}'s copy"
        );
    }
    // The presets the enemies and the creator's stages use keep their speed.
    assert_eq!(
        phase_ticks(&json!({"inline": preset_phases("slash")})),
        [4, 3, 10]
    );
    assert_eq!(
        phase_ticks(&json!({"inline": preset_phases("thrust")})),
        [6, 3, 12]
    );
    // What the retune leaves alone.
    let file = bundled_file();
    let tree = &file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "giant_sword")
        .unwrap()["trees"][0]["weapon"];
    assert_eq!(tree["window_ticks"], json!(36));
    assert_eq!(tree["dash_strike_ticks"], json!(10));
    assert_eq!(tree["assist_range"], json!(40960));
    assert_eq!(tree["smash"], json!({"type": "bleed"}));
}

#[test]
fn the_sword_steps_are_the_tempo_table() {
    for (name, path, before, after) in SWORD_STEPS {
        let ticks = phase_ticks(&sword_step(path));
        assert_eq!(ticks, after, "{name}");
        assert_eq!(
            after,
            before.map(|t| (3 * t).div_ceil(2)), // (3t + 1) / 2, rounding half up
            "{name} is 1.5 times its old ticks"
        );
    }
}

// --- The Hammer's tempo -----------------------------------------------------------------------

/// The hammer's 13 player steps: name, path, and the wind-up, active and recovery ticks before the
/// move to 1.5 times and after it (the same table as the Sword's, `SwordStep`).
const HAMMER_STEPS: [SwordStep; 13] = [
    ("A", &["combo", "main"], [6, 4, 14], [9, 6, 21]),
    ("AA", &["combo", "main", "main"], [6, 5, 14], [9, 8, 21]),
    (
        "AAA",
        &["combo", "main", "main", "main"],
        [8, 6, 20],
        [12, 9, 30],
    ),
    (
        "AAAA",
        &["combo", "main", "main", "main", "main"],
        [8, 6, 20],
        [12, 9, 30],
    ),
    (
        "AAAAA",
        &["combo", "main", "main", "main", "main", "main"],
        [10, 6, 24],
        [15, 9, 36],
    ),
    ("B", &["combo", "smash"], [12, 4, 20], [18, 6, 30]),
    ("AB", &["combo", "main", "smash"], [14, 4, 22], [21, 6, 33]),
    (
        "AAB",
        &["combo", "main", "main", "smash"],
        [12, 4, 22],
        [18, 6, 33],
    ),
    (
        "AAAB",
        &["combo", "main", "main", "main", "smash"],
        [16, 5, 26],
        [24, 8, 39],
    ),
    (
        "AAAAB",
        &["combo", "main", "main", "main", "main", "smash"],
        [18, 5, 28],
        [27, 8, 42],
    ),
    (
        "AAAAAB",
        &["combo", "main", "main", "main", "main", "main", "smash"],
        [22, 6, 30],
        [33, 9, 45],
    ),
    ("dash main", &["dash", "main"], [2, 3, 8], [3, 5, 12]),
    ("dash smash", &["dash", "smash"], [12, 4, 20], [18, 6, 30]),
];

fn hammer_tree() -> Value {
    let file = bundled_file();
    file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "giant_hammer")
        .expect("the hammer")["trees"][0]["weapon"]
        .clone()
}

/// The step at `path` of the bundled hammer tree (as `sword_step`).
fn hammer_step(path: &[&str]) -> Value {
    let tree = hammer_tree();
    let mut at = &tree[path[0]];
    for (i, key) in path[1..].iter().enumerate() {
        if i > 0 {
            at = &at["next"];
        }
        at = &at[*key];
    }
    at["attack"].clone()
}

#[test]
fn the_hammer_steps_are_inline_copies_of_the_slam_they_used() {
    for (name, path, _, _) in HAMMER_STEPS {
        let step = hammer_step(path);
        assert!(step.get("preset").is_none(), "{name} still names a preset");
        assert!(step.get("inline").is_some(), "{name} is not inline");
    }
    // B and the dash smash are the `slam` preset's copy in every field but the ticks.
    for name in ["B", "dash smash"] {
        let (_, path, _, _) = HAMMER_STEPS.iter().find(|s| s.0 == name).unwrap();
        assert_eq!(
            without_ticks(&hammer_step(path)["inline"]),
            without_ticks(&preset_phases("slam")),
            "{name} is not slam's copy"
        );
    }
    // The enemies' and the creator's `slam` keeps its speed.
    assert_eq!(
        phase_ticks(&json!({"inline": preset_phases("slam")})),
        [12, 4, 20]
    );
    // What the retune leaves alone.
    let tree = hammer_tree();
    assert_eq!(tree["window_ticks"], json!(24));
    assert_eq!(tree["dash_strike_ticks"], json!(10));
    assert_eq!(tree["assist_range"], json!(32768));
    assert_eq!(tree["smash"], json!({"type": "stun", "ticks": 30}));
}

#[test]
fn the_hammer_steps_are_the_tempo_table() {
    for (name, path, before, after) in HAMMER_STEPS {
        assert_eq!(phase_ticks(&hammer_step(path)), after, "{name}");
        assert_eq!(
            after,
            before.map(|t| (3 * t).div_ceil(2)), // (3t + 1) / 2, rounding half up
            "{name} is 1.5 times its old ticks"
        );
    }
}

/// The phase ticks of an inline attack, in order (a wind-up, actives, a recovery).
fn all_ticks(attack: &Value) -> Vec<u64> {
    attack["inline"]
        .as_array()
        .expect("an inline attack")
        .iter()
        .map(|p| p["ticks"].as_u64().unwrap())
        .collect()
}

#[test]
fn the_hammers_style_attacks_and_rewards_keep_their_speed() {
    let file: Value = serde_json::from_slice(
        &std::fs::read(crate::data_root::data_root().join("content/expertise.json")).unwrap(),
    )
    .unwrap();
    let hammer = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == "giant_hammer")
        .expect("the hammer's styles");
    let style = |id: &str| {
        hammer["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap_or_else(|| panic!("style {id}"))
    };
    let titan = style("titan_trigger");
    let ring = &titan["kinds"][1]["spend"]["attack"];
    assert_eq!(titan["kinds"][1]["spend"]["type"], json!("full_smash"));
    assert_eq!(all_ticks(ring), [20, 3, 3, 3, 24]);
    // The AAA hold: its loop and release, in Titan's second upgrade and in Momentum.
    let titan_hold = &titan["upgrade_2"][0]["kinds"][1]["grant"]["hold"];
    let momentum_hold = &style("momentum")["kinds"][0]["grant"]["hold"];
    for hold in [titan_hold, momentum_hold] {
        assert_eq!(all_ticks(&hold["loop"]), [8]);
        assert_eq!(all_ticks(&hold["release"]), [10, 5, 24]);
    }
    // The Breaker's two charge levels.
    let levels = &style("breaker")["kinds"][0]["grant"]["charge"]["levels"];
    assert_eq!(all_ticks(&levels[0]["attack"]), [14, 5, 24]);
    assert_eq!(all_ticks(&levels[1]["attack"]), [18, 5, 28]);
    // The attack-speed rewards.
    for id in ["titan_trigger", "momentum"] {
        let by_level: Vec<u64> = style(id)["stats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["effect"] == "attack_speed_pct")
            .unwrap()["by_level"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        assert_eq!(
            by_level,
            [20, 40, 60, 80, 100, 120, 140, 160, 180, 200],
            "{id}"
        );
    }
}

// --- The Scissors' and the Tuna's tempo ---------------------------------------------------------

/// One player step: name, path in the tree, and every phase's ticks before the move to 1.5 times
/// and after it. A smash holds four or five phases, so the tables are slices (not `SwordStep`).
type TempoStep = (
    &'static str,
    &'static [&'static str],
    &'static [u64],
    &'static [u64],
);

/// The giant scissors' 13 player steps (the A chain, the six smashes, the dash main and smash).
const SCISSORS_STEPS: [TempoStep; 13] = [
    ("A", &["combo", "main"], &[8, 5, 14], &[12, 8, 21]),
    ("AA", &["combo", "main", "main"], &[8, 5, 15], &[12, 8, 23]),
    (
        "AAA",
        &["combo", "main", "main", "main"],
        &[9, 5, 16],
        &[14, 8, 24],
    ),
    (
        "AAAA",
        &["combo", "main", "main", "main", "main"],
        &[10, 5, 18],
        &[15, 8, 27],
    ),
    (
        "AAAAA",
        &["combo", "main", "main", "main", "main", "main"],
        &[12, 6, 22],
        &[18, 9, 33],
    ),
    ("B", &["combo", "smash"], &[12, 4, 3, 20], &[18, 6, 5, 30]),
    (
        "AB",
        &["combo", "main", "smash"],
        &[13, 4, 3, 22],
        &[20, 6, 5, 33],
    ),
    (
        "AAB",
        &["combo", "main", "main", "smash"],
        &[14, 4, 3, 24],
        &[21, 6, 5, 36],
    ),
    (
        "AAAB",
        &["combo", "main", "main", "main", "smash"],
        &[15, 4, 3, 26],
        &[23, 6, 5, 39],
    ),
    (
        "AAAAB",
        &["combo", "main", "main", "main", "main", "smash"],
        &[16, 5, 3, 28],
        &[24, 8, 5, 42],
    ),
    (
        "AAAAAB",
        &["combo", "main", "main", "main", "main", "main", "smash"],
        &[18, 5, 3, 32],
        &[27, 8, 5, 48],
    ),
    ("dash main", &["dash", "main"], &[4, 5, 12], &[6, 8, 18]),
    ("dash smash", &["dash", "smash"], &[8, 4, 16], &[12, 6, 24]),
];

/// The giant tuna's 13 player steps.
const TUNA_STEPS: [TempoStep; 13] = [
    ("A", &["combo", "main"], &[6, 4, 10], &[9, 6, 15]),
    ("AA", &["combo", "main", "main"], &[6, 4, 12], &[9, 6, 18]),
    (
        "AAA",
        &["combo", "main", "main", "main"],
        &[8, 5, 14],
        &[12, 8, 21],
    ),
    (
        "AAAA",
        &["combo", "main", "main", "main", "main"],
        &[8, 5, 14],
        &[12, 8, 21],
    ),
    (
        "AAAAA",
        &["combo", "main", "main", "main", "main", "main"],
        &[10, 6, 18],
        &[15, 9, 27],
    ),
    (
        "B",
        &["combo", "smash"],
        &[10, 3, 3, 3, 16],
        &[15, 5, 5, 5, 24],
    ),
    (
        "AB",
        &["combo", "main", "smash"],
        &[11, 3, 3, 3, 18],
        &[17, 5, 5, 5, 27],
    ),
    (
        "AAB",
        &["combo", "main", "main", "smash"],
        &[12, 3, 3, 3, 20],
        &[18, 5, 5, 5, 30],
    ),
    (
        "AAAB",
        &["combo", "main", "main", "main", "smash"],
        &[13, 3, 3, 3, 22],
        &[20, 5, 5, 5, 33],
    ),
    (
        "AAAAB",
        &["combo", "main", "main", "main", "main", "smash"],
        &[14, 3, 3, 3, 24],
        &[21, 5, 5, 5, 36],
    ),
    (
        "AAAAAB",
        &["combo", "main", "main", "main", "main", "main", "smash"],
        &[16, 3, 3, 3, 28],
        &[24, 5, 5, 5, 42],
    ),
    ("dash main", &["dash", "main"], &[4, 5, 12], &[6, 8, 18]),
    ("dash smash", &["dash", "smash"], &[6, 6, 16], &[9, 9, 24]),
];

/// The giant yo-yo's 13 player steps (the A chain, the six smashes, the dash main and smash).
const YO_YO_STEPS: [TempoStep; 13] = [
    ("A", &["combo", "main"], &[6, 4, 4, 10], &[9, 6, 6, 15]),
    (
        "AA",
        &["combo", "main", "main"],
        &[6, 4, 4, 10],
        &[9, 6, 6, 15],
    ),
    (
        "AAA",
        &["combo", "main", "main", "main"],
        &[8, 4, 4, 14],
        &[12, 6, 6, 21],
    ),
    (
        "AAAA",
        &["combo", "main", "main", "main", "main"],
        &[8, 4, 4, 12],
        &[12, 6, 6, 18],
    ),
    (
        "AAAAA",
        &["combo", "main", "main", "main", "main", "main"],
        &[8, 4, 4, 14],
        &[12, 6, 6, 21],
    ),
    ("B", &["combo", "smash"], &[10, 4, 16], &[15, 6, 24]),
    (
        "AB",
        &["combo", "main", "smash"],
        &[10, 4, 18],
        &[15, 6, 27],
    ),
    (
        "AAB",
        &["combo", "main", "main", "smash"],
        &[12, 4, 20],
        &[18, 6, 30],
    ),
    (
        "AAAB",
        &["combo", "main", "main", "main", "smash"],
        &[14, 6, 22],
        &[21, 9, 33],
    ),
    (
        "AAAAB",
        &["combo", "main", "main", "main", "main", "smash"],
        &[14, 6, 24],
        &[21, 9, 36],
    ),
    (
        "AAAAAB",
        &["combo", "main", "main", "main", "main", "main", "smash"],
        &[16, 6, 28],
        &[24, 9, 42],
    ),
    ("dash main", &["dash", "main"], &[4, 6, 12], &[6, 9, 18]),
    ("dash smash", &["dash", "smash"], &[6, 6, 16], &[9, 9, 24]),
];

/// The giant umbrella's 13 player steps (the A chain, the six smashes, the dash main and smash).
/// `AAAAB` is a thrust with two active phases.
const UMBRELLA_STEPS: [TempoStep; 13] = [
    ("A", &["combo", "main"], &[6, 4, 10], &[9, 6, 15]),
    ("AA", &["combo", "main", "main"], &[6, 4, 12], &[9, 6, 18]),
    (
        "AAA",
        &["combo", "main", "main", "main"],
        &[8, 5, 14],
        &[12, 8, 21],
    ),
    (
        "AAAA",
        &["combo", "main", "main", "main", "main"],
        &[8, 4, 14],
        &[12, 6, 21],
    ),
    (
        "AAAAA",
        &["combo", "main", "main", "main", "main", "main"],
        &[10, 6, 18],
        &[15, 9, 27],
    ),
    ("B", &["combo", "smash"], &[10, 4, 16], &[15, 6, 24]),
    (
        "AB",
        &["combo", "main", "smash"],
        &[10, 6, 18],
        &[15, 9, 27],
    ),
    (
        "AAB",
        &["combo", "main", "main", "smash"],
        &[12, 4, 20],
        &[18, 6, 30],
    ),
    (
        "AAAB",
        &["combo", "main", "main", "main", "smash"],
        &[14, 6, 22],
        &[21, 9, 33],
    ),
    (
        "AAAAB",
        &["combo", "main", "main", "main", "main", "smash"],
        &[14, 4, 4, 24],
        &[21, 6, 6, 36],
    ),
    (
        "AAAAAB",
        &["combo", "main", "main", "main", "main", "main", "smash"],
        &[16, 6, 28],
        &[24, 9, 42],
    ),
    ("dash main", &["dash", "main"], &[4, 6, 12], &[6, 9, 18]),
    ("dash smash", &["dash", "smash"], &[6, 6, 16], &[9, 9, 24]),
];

#[test]
fn the_umbrella_steps_are_the_old_ticks() {
    let tree = weapon_tree("giant_umbrella");
    for (name, path, before, _) in UMBRELLA_STEPS {
        let step = tree_step(&tree, path);
        assert!(
            step.get("preset").is_none(),
            "giant_umbrella {name} names a preset"
        );
        assert_eq!(all_ticks(&step), *before, "giant_umbrella {name}");
    }
}

#[test]
fn the_umbrella_steps_are_the_tempo_table() {
    let tree = weapon_tree("giant_umbrella");
    for (name, path, before, after) in UMBRELLA_STEPS {
        let step = tree_step(&tree, path);
        assert!(
            step.get("preset").is_none(),
            "giant_umbrella {name} names a preset"
        );
        assert_eq!(all_ticks(&step), *after, "giant_umbrella {name}");
        let scaled: Vec<u64> = before.iter().map(|t| (3 * t).div_ceil(2)).collect(); // (3t + 1) / 2
        assert_eq!(
            *after, scaled,
            "giant_umbrella {name} is 1.5 times its old ticks"
        );
    }
}

#[test]
fn the_umbrella_tree_keeps_what_the_retune_leaves_alone() {
    let tree = weapon_tree("giant_umbrella");
    assert_eq!(tree["window_ticks"], json!(36));
    assert_eq!(tree["dash_strike_ticks"], json!(10));
    assert_eq!(tree["assist_range"], json!(40960));
    let mut keys: Vec<&str> = tree
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "assist_range",
            "combo",
            "dash",
            "dash_strike_ticks",
            "window_ticks"
        ]
    );
    for (name, path, _, _) in UMBRELLA_STEPS {
        let step = tree_step(&tree, path);
        let moves = step["inline"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p.get("move_pct").is_some())
            .count();
        assert_eq!(moves, 0, "{name} has a move_pct");
    }
    // Nothing but phase ticks moved: the entry with every inline phase's ticks zeroed.
    let mut entry = weapon_entry("giant_umbrella");
    fn zero(v: &mut Value) {
        match v {
            Value::Object(map) => {
                if let Some(Value::Array(phases)) = map.get_mut("inline") {
                    for p in phases {
                        p["ticks"] = json!(0);
                    }
                }
                map.values_mut().for_each(zero);
            }
            Value::Array(items) => items.iter_mut().for_each(zero),
            _ => {}
        }
    }
    zero(&mut entry);
    assert_eq!(digest16(&entry), "bff101b7eb60fa7b");
}

#[test]
fn the_umbrella_styles_keep_their_attacks_and_rewards_at_their_speed() {
    let file: Value = serde_json::from_slice(
        &std::fs::read(crate::data_root::data_root().join("content/expertise.json")).unwrap(),
    )
    .unwrap();
    let weapon = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == "giant_umbrella")
        .expect("the umbrella's styles");
    let ids: Vec<&str> = weapon["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["rune_bloom", "parry_plunge", "rain_dance"]);
    let charge = "kinds/0/grant/charge/levels";
    let mut found = Vec::new();
    for style in weapon["styles"].as_array().unwrap() {
        inline_attacks(style, style["id"].as_str().unwrap(), &mut found);
    }
    found.sort();
    let mut want: Vec<(String, Vec<u64>)> = vec![
        (format!("rune_bloom/{charge}/0/attack"), vec![10, 5, 18]),
        (format!("rune_bloom/{charge}/1/attack"), vec![15, 5, 5, 25]),
        ("rune_bloom/kinds/1/spend/attack".into(), vec![12, 4, 20]),
    ];
    want.sort();
    assert_eq!(found, want, "the umbrella's style attacks");
    let slow: Vec<u64> = (1..=10).map(|n| n * 30).collect();
    let fast: Vec<u64> = (1..=10).map(|n| n * 100).collect();
    let rewards = [
        ("rune_bloom", slow.clone()),
        ("parry_plunge", fast),
        ("rain_dance", slow),
    ];
    for (style_id, reward) in rewards {
        let style = weapon["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == style_id)
            .unwrap();
        let by_level: Vec<u64> = style["stats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["effect"] == "attack_speed_pct")
            .unwrap_or_else(|| panic!("{style_id} has an attack-speed reward"))["by_level"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        assert_eq!(by_level, reward, "{style_id}");
    }
}

/// The first 16 hex digits of the SHA-256 of a JSON value's serialization.
fn digest16(value: &Value) -> String {
    let sum = stella_rain_core::content_hash::sha256(&serde_json::to_vec(value).unwrap());
    sum.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// A bundled weapon's whole entry.
fn weapon_entry(id: &str) -> Value {
    bundled_file()["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == id)
        .unwrap_or_else(|| panic!("weapon {id}"))
        .clone()
}

#[test]
fn the_yo_yo_steps_are_the_tempo_table() {
    let tree = weapon_tree("giant_yo_yo");
    for (name, path, before, after) in YO_YO_STEPS {
        let step = tree_step(&tree, path);
        assert!(
            step.get("preset").is_none(),
            "giant_yo_yo {name} names a preset"
        );
        assert_eq!(all_ticks(&step), *after, "giant_yo_yo {name}");
        let scaled: Vec<u64> = before.iter().map(|t| (3 * t).div_ceil(2)).collect(); // (3t + 1) / 2
        assert_eq!(
            *after, scaled,
            "giant_yo_yo {name} is 1.5 times its old ticks"
        );
    }
}

#[test]
fn the_yo_yo_tree_keeps_what_the_retune_leaves_alone() {
    let tree = weapon_tree("giant_yo_yo");
    assert_eq!(tree["window_ticks"], json!(20));
    assert_eq!(tree["dash_strike_ticks"], json!(12));
    assert_eq!(tree["assist_range"], json!(40960));
    assert_eq!(
        tree["size_stacks"],
        json!({"max_stacks": 3, "pct_per_stack": 20, "ticks": 300})
    );
    assert_eq!(
        tree["smash"],
        json!({"type": "pull", "distance": 10240, "ticks": 8})
    );
    // `move_pct` is a percentage: exactly [50] in the seven smash steps, absent elsewhere.
    for (name, path, _, _) in YO_YO_STEPS {
        let step = tree_step(&tree, path);
        let moves: Vec<u64> = step["inline"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.get("move_pct").map(|m| m.as_u64().unwrap()))
            .collect();
        let is_smash = path.last() == Some(&"smash");
        assert_eq!(moves, if is_smash { vec![50] } else { vec![] }, "{name}");
    }
    // Nothing but phase ticks moved: the entry with every inline phase's ticks zeroed.
    let mut entry = weapon_entry("giant_yo_yo");
    fn zero(v: &mut Value) {
        match v {
            Value::Object(map) => {
                if let Some(Value::Array(phases)) = map.get_mut("inline") {
                    for p in phases {
                        p["ticks"] = json!(0);
                    }
                }
                map.values_mut().for_each(zero);
            }
            Value::Array(items) => items.iter_mut().for_each(zero),
            _ => {}
        }
    }
    zero(&mut entry);
    let digest = digest16(&entry);
    assert_eq!(digest, "d7677b0b0380db59");
}

#[test]
fn the_other_six_weapons_are_byte_identical() {
    let pins = [
        ("giant_hammer", "d8900a219c07e13f"),
        ("giant_sword", "360ab771ccdb7691"),
        ("giant_scissors", "0232ed33df6cc11b"),
        ("giant_tuna", "a4ae0f829c59b770"),
        ("giant_scythe", "fdfed4bd2e0b6262"),
        ("giant_umbrella", "7f5461ae909393c3"),
    ];
    for (id, pin) in pins {
        assert_eq!(digest16(&weapon_entry(id)), pin, "{id}");
    }
}

/// The base tree of the bundled weapon `id`.
fn weapon_tree(id: &str) -> Value {
    bundled_file()["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == id)
        .unwrap_or_else(|| panic!("weapon {id}"))["trees"][0]["weapon"]
        .clone()
}

/// The attack of the step at `path` of `tree` (as `hammer_step`).
fn tree_step(tree: &Value, path: &[&str]) -> Value {
    let mut at = &tree[path[0]];
    for (i, key) in path[1..].iter().enumerate() {
        if i > 0 {
            at = &at["next"];
        }
        at = &at[*key];
    }
    at["attack"].clone()
}

const TEMPO_WEAPONS: [(&str, &[TempoStep; 13]); 2] = [
    ("giant_scissors", &SCISSORS_STEPS),
    ("giant_tuna", &TUNA_STEPS),
];

#[test]
fn the_scissors_and_tuna_steps_are_the_tempo_table() {
    for (id, steps) in TEMPO_WEAPONS {
        let tree = weapon_tree(id);
        for (name, path, before, after) in steps {
            let step = tree_step(&tree, path);
            assert!(step.get("preset").is_none(), "{id} {name} names a preset");
            assert_eq!(all_ticks(&step), *after, "{id} {name}");
            let scaled: Vec<u64> = before.iter().map(|t| (3 * t).div_ceil(2)).collect(); // (3t + 1) / 2
            assert_eq!(*after, scaled, "{id} {name} is 1.5 times its old ticks");
        }
    }
}

#[test]
fn the_scissors_and_tuna_trees_keep_what_the_retune_leaves_alone() {
    let scissors = weapon_tree("giant_scissors");
    assert_eq!(scissors["window_ticks"], json!(40));
    assert_eq!(scissors["dash_strike_ticks"], json!(12));
    assert_eq!(scissors["assist_range"], json!(40960));
    let tuna = weapon_tree("giant_tuna");
    assert_eq!(tuna["window_ticks"], json!(36));
    assert_eq!(tuna["dash_strike_ticks"], json!(10));
    assert_eq!(tuna["assist_range"], json!(40960));
    assert_eq!(tuna["press_factor"], json!({"pct_per_press": 25}));
}

/// Every inline attack under `at`, as its path from the style and its phase ticks.
fn inline_attacks(at: &Value, path: &str, out: &mut Vec<(String, Vec<u64>)>) {
    match at {
        Value::Object(map) => {
            if map.get("inline").is_some_and(Value::is_array) {
                out.push((path.to_string(), all_ticks(at)));
            }
            for (k, v) in map {
                inline_attacks(v, &format!("{path}/{k}"), out);
            }
        }
        Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                inline_attacks(v, &format!("{path}/{i}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn the_scissors_and_tuna_styles_keep_their_attacks_and_rewards_at_their_speed() {
    let file: Value = serde_json::from_slice(
        &std::fs::read(crate::data_root::data_root().join("content/expertise.json")).unwrap(),
    )
    .unwrap();
    let charge = "kinds/0/grant/charge/levels";
    // weapon, its styles in order with the attack-speed reward's ten values, and every inline
    // attack its styles hold (path from the style, ticks)
    let slow: [u64; 10] = [30, 60, 90, 120, 150, 180, 210, 240, 270, 300];
    let fast: [u64; 10] = [100, 200, 300, 400, 500, 600, 700, 800, 900, 1000];
    #[allow(clippy::type_complexity)]
    let cases: [(&str, [(&str, [u64; 10]); 3], Vec<(String, Vec<u64>)>); 2] = [
        (
            "giant_scissors",
            [
                ("cutting_edge", slow),
                ("twin_blades", fast),
                ("cross_cut", slow),
            ],
            vec![(
                "cutting_edge/kinds/0/spend/attack".into(),
                vec![14, 3, 3, 24],
            )],
        ),
        (
            "giant_tuna",
            [
                ("spring_tide", slow),
                ("encore", fast),
                ("down_specialist", slow),
            ],
            vec![
                (
                    format!("spring_tide/{charge}/0/attack"),
                    vec![10, 3, 3, 3, 18],
                ),
                (
                    format!("spring_tide/{charge}/1/attack"),
                    vec![15, 3, 3, 3, 25],
                ),
                (
                    "spring_tide/kinds/1/spend/attack".into(),
                    vec![12, 3, 3, 3, 3, 3, 3, 20],
                ),
            ],
        ),
    ];
    for (id, styles, attacks) in cases {
        let weapon = file["weapons"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["weapon"] == id)
            .unwrap_or_else(|| panic!("{id}'s styles"));
        let ids: Vec<&str> = weapon["styles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, styles.map(|s| s.0), "{id}'s styles");
        let mut found = Vec::new();
        for style in weapon["styles"].as_array().unwrap() {
            inline_attacks(style, style["id"].as_str().unwrap(), &mut found);
        }
        found.sort();
        let mut want = attacks;
        want.sort();
        assert_eq!(found, want, "{id}'s style attacks");
        for (style_id, reward) in styles {
            let style = weapon["styles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["id"] == style_id)
                .unwrap();
            let by_level: Vec<u64> = style["stats"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["effect"] == "attack_speed_pct")
                .unwrap_or_else(|| panic!("{style_id} has an attack-speed reward"))["by_level"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap())
                .collect();
            assert_eq!(by_level, reward, "{style_id}");
        }
    }
}

#[test]
fn the_yo_yo_styles_keep_their_attacks_and_rewards_at_their_speed() {
    let file: Value = serde_json::from_slice(
        &std::fs::read(crate::data_root::data_root().join("content/expertise.json")).unwrap(),
    )
    .unwrap();
    let weapon = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == "giant_yo_yo")
        .expect("the yo-yo's styles");
    let ids: Vec<&str> = weapon["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["big_top", "counter_snap", "echo_string"]);
    let charge = "kinds/0/grant/charge/levels";
    let mut found = Vec::new();
    for style in weapon["styles"].as_array().unwrap() {
        inline_attacks(style, style["id"].as_str().unwrap(), &mut found);
    }
    found.sort();
    let mut want: Vec<(String, Vec<u64>)> = vec![
        (format!("big_top/{charge}/0/attack"), vec![10, 5, 20]),
        (format!("big_top/{charge}/1/attack"), vec![10, 40, 20]),
        ("big_top/kinds/1/spend/attack".into(), vec![12, 4, 20]),
    ];
    want.sort();
    assert_eq!(found, want, "the yo-yo's style attacks");
    let slow: Vec<u64> = (1..=10).map(|n| n * 30).collect();
    let fast: Vec<u64> = (1..=10).map(|n| n * 100).collect();
    let rewards = [
        ("big_top", slow.clone()),
        ("counter_snap", fast),
        ("echo_string", slow),
    ];
    for (style_id, reward) in rewards {
        let style = weapon["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == style_id)
            .unwrap();
        let by_level: Vec<u64> = style["stats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["effect"] == "attack_speed_pct")
            .unwrap_or_else(|| panic!("{style_id} has an attack-speed reward"))["by_level"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        assert_eq!(by_level, reward, "{style_id}");
    }
}
