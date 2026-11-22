//! The Wave 3 content items outside a style that are only typed here (ADR-SIM-9 points 3 and 4,
//! ADR-SIM-5, ADR-SVC-1): the base tree's `size_stacks` and `press_factor`, the attack phase's
//! `linger` node and the rules' `sweep_min_enemies`. Each is bounded by its validator and refused
//! by the pack check as unshipped until its rule lands. Test code only: the numbers are test
//! values, not content.

use serde_json::{Value, json};
use stella_rain_core::attack::AttackPhase;
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::registry;
use stella_rain_core::rules::Rules;
use stella_rain_core::validate::{Error, Issue, validate_attack};
use stella_rain_core::version::Versions;
use stella_rain_core::weapon::ContentFieldName;
use stella_rain_core::weapons::Weapons;

const TREE: &str = "$.weapons[0].trees[0].weapon";

fn pack() -> Value {
    serde_json::from_slice(Pack::BUNDLED).unwrap()
}

fn weapons_file() -> Value {
    pack()["weapons"].clone()
}

fn tree(v: &mut Value) -> &mut Value {
    &mut v["weapons"][0]["trees"][0]["weapon"]
}

fn parse_weapons(v: &Value, sim_version: u32) -> Result<Weapons, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Weapons::parse(v.to_string().as_bytes(), versions)
}

fn weapon_issues(v: &Value, sim_version: u32) -> Vec<(String, String)> {
    match parse_weapons(v, sim_version) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn weapons_with(field: &str, value: Value) -> Value {
    let mut v = weapons_file();
    tree(&mut v)[field] = value;
    v
}

fn stacks(pct: u32, max: u32, ticks: u32) -> Value {
    json!({ "pct_per_stack": pct, "max_stacks": max, "ticks": ticks })
}

fn refused_at(v: &Value, path: &str) {
    let issues = weapon_issues(v, 2);
    assert!(issues.iter().any(|(p, _)| p == path), "{path}: {issues:?}");
}

/// F1: both base fields round-trip; a tree naming neither writes neither key.
#[test]
fn the_base_fields_round_trip() {
    let mut v = weapons_file();
    tree(&mut v)["size_stacks"] = stacks(20, 3, 300);
    tree(&mut v)["press_factor"] = json!({ "pct_per_press": 25 });
    let parsed = parse_weapons(&v, 2).expect("the weapons parse");
    let out: Value = serde_json::to_value(&parsed.list()[0].trees[0].weapon).unwrap();
    assert_eq!(out["size_stacks"], stacks(20, 3, 300));
    assert_eq!(out["press_factor"], json!({ "pct_per_press": 25 }));
    let plain = serde_json::to_value(&Weapons::bundled().list()[0].trees[0].weapon).unwrap();
    assert!(plain.get("size_stacks").is_none() && plain.get("press_factor").is_none());
}

/// F2: each bound of the two fields, one pair per bound; the stacks' product.
#[test]
fn the_base_fields_are_bounded() {
    let at = format!("{TREE}.size_stacks");
    for (key, bad, good) in [
        ("pct_per_stack", [0, 101], 100),
        ("max_stacks", [0, 9], 8),
        ("ticks", [0, 1801], 1800),
    ] {
        for b in bad {
            let mut s = stacks(10, 3, 300);
            s[key] = json!(b);
            refused_at(&weapons_with("size_stacks", s), &format!("{at}.{key}"));
        }
        let mut s = stacks(10, 3, 300);
        s[key] = json!(good);
        // The product of the other two keeps within 100 for the top of `pct_per_stack` only
        // with one stack.
        if key == "pct_per_stack" {
            s["max_stacks"] = json!(1);
        }
        assert!(
            weapon_issues(&weapons_with("size_stacks", s), 2)
                .iter()
                .all(|(p, _)| !p.starts_with(&at)),
            "{key}"
        );
    }
    let over = weapon_issues(&weapons_with("size_stacks", stacks(40, 3, 300)), 2);
    assert!(
        over.iter().any(|(p, m)| p == &format!("{at}.pct_per_stack")
            && m.contains("times max_stacks, at most 100")),
        "{over:?}"
    );
    assert!(
        weapon_issues(&weapons_with("size_stacks", stacks(33, 3, 300)), 2).is_empty(),
        "33 times 3 fits"
    );
    for bad in [0, 1001] {
        refused_at(
            &weapons_with("press_factor", json!({ "pct_per_press": bad })),
            &format!("{TREE}.press_factor.pct_per_press"),
        );
    }
    assert!(
        weapon_issues(
            &weapons_with("press_factor", json!({ "pct_per_press": 1000 })),
            2
        )
        .is_empty()
    );
    for (field, value) in [
        (
            "size_stacks",
            json!({ "pct_per_stack": 20, "max_stacks": 3, "ticks": 300, "x": 1 }),
        ),
        ("press_factor", json!({ "pct_per_press": 25, "x": 1 })),
    ] {
        assert!(
            matches!(
                parse_weapons(&weapons_with(field, value), 2),
                Err(Error::Parse { .. })
            ),
            "{field}"
        );
    }
}

fn circle(px: i32) -> Value {
    json!({ "type": "circle", "radius": px * 256 })
}

fn node() -> Value {
    json!({ "anchor": "place", "ticks": 180, "rate_ticks": 15, "shape": circle(80),
        "damage_pct": 30, "pull": 8 * 256, "cuts_orbs": true, "proc_pct": 30 })
}

/// A node that names the rider whose rule is not in core yet.
fn runes_node() -> Value {
    node_with("opens_with_runes", json!(true))
}

fn node_with(key: &str, value: Value) -> Value {
    let mut n = node();
    n[key] = value;
    n
}

/// The weapons file with `linger` on the first tree's AA step's active phase (inline).
fn weapons_with_node(node: Value) -> Value {
    let mut v = weapons_file();
    tree(&mut v)["combo"]["main"]["attack"]["inline"][1]["linger"] = node;
    v
}

const NODE_AT: &str = "combo.main.attack.inline[1].linger";

fn node_issues(n: Value) -> Vec<(String, String)> {
    weapon_issues(&weapons_with_node(n), 2)
}

fn node_refused(n: Value, key: &str) {
    let issues = node_issues(n);
    let want = format!("{TREE}.{NODE_AT}{key}");
    assert!(issues.iter().any(|(p, _)| p == &want), "{want}: {issues:?}");
}

/// L1: the node round-trips; `anchor` `player` parses; a phase without it writes no key.
#[test]
fn the_node_round_trips() {
    for anchor in ["place", "player"] {
        let n = node_with("anchor", json!(anchor));
        let parsed = parse_weapons(&weapons_with_node(n.clone()), 2).expect("the node parses");
        let out = serde_json::to_value(&parsed.list()[0].trees[0].weapon).unwrap();
        assert_eq!(out["combo"]["main"]["attack"]["inline"][1]["linger"], n);
    }
    let plain = serde_json::to_value(&Weapons::bundled().list()[0].trees[0].weapon).unwrap();
    assert!(
        plain["combo"]["main"]["attack"]["inline"][1]
            .get("linger")
            .is_none()
    );
}

/// L2: each bound of the node, one pair per bound.
#[test]
fn the_node_is_bounded() {
    let max_pull = 420 * 256;
    for (key, bad, good) in [
        ("ticks", vec![0, 1801], 1800),
        ("rate_ticks", vec![0, 181], 180),
        ("damage_pct", vec![0, 1001], 1000),
        ("pull", vec![0, 255, max_pull + 1], max_pull),
        ("proc_pct", vec![0, 101], 100),
    ] {
        for b in bad {
            node_refused(node_with(key, json!(b)), &format!(".{key}"));
        }
        assert!(
            node_issues(node_with(key, json!(good))).is_empty(),
            "{key} at its top"
        );
    }
    node_refused(node_with("shape", circle(0)), ".shape.radius");
    for (key, value) in [("anchor", json!("sky")), ("extra", json!(1))] {
        assert!(
            matches!(
                parse_weapons(&weapons_with_node(node_with(key, value)), 2),
                Err(Error::Parse { .. })
            ),
            "{key}"
        );
    }
}

/// L3: where the node may stand.
#[test]
fn the_node_stands_on_a_players_active_phase_at_version_2() {
    // A wind-up phase.
    let mut v = weapons_file();
    tree(&mut v)["combo"]["main"]["attack"]["inline"][0]["linger"] = node();
    let issues = weapon_issues(&v, 2);
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("only an active phase opens a lingering area")),
        "{issues:?}"
    );
    // A recovery phase.
    let mut v = weapons_file();
    tree(&mut v)["combo"]["main"]["attack"]["inline"][2]["linger"] = node();
    assert!(
        weapon_issues(&v, 2)
            .iter()
            .any(|(_, m)| m.contains("only an active phase opens a lingering area"))
    );
    // An enemy's or the boss's attack (the validator reads it as a foe's).
    let phases: Vec<AttackPhase> = serde_json::from_value(json!([
        { "kind": "active", "ticks": 3, "type": "strike", "hit_box":
            { "type": "circle", "offset": { "forward": 0, "right": 0 }, "radius": 8192 },
          "linger": node() }
    ]))
    .expect("the phase parses");
    let found: Vec<Issue> = validate_attack(&phases, 0, registry::ENTRIES).unwrap_err();
    assert!(
        found.iter().any(|i| i
            .message
            .contains("a main character's or an ally's attack only")),
        "{found:?}"
    );
    // sim_version 1: a stage's inline weapon is validated at the stage's own version.
    let weapon = json!({ "inline": {
        "combo": { "main": { "attack": { "inline": [
            { "kind": "active", "ticks": 3, "type": "strike",
              "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                  "radius": 8192 },
              "linger": node() }
        ] } } },
        "window_ticks": 10, "assist_range": 0 } });
    let mut stage = crate::common::armed(crate::common::stage_with(600, None, vec![]), weapon);
    stage.sim_version = 1;
    let old = match stella_rain_core::validate::validate(&stage) {
        Err(Error::Invalid(issues)) => issues,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert!(
        old.iter()
            .any(|i| i.path.ends_with("linger") && i.message.contains("needs sim_version 2")),
        "{old:?}"
    );
}

/// A pack's refusals of the weapons file (`file: "weapons"`) or the rules file, as
/// `(path, message)`.
fn pack_issues(v: &Value, file: &str) -> Vec<(String, String)> {
    match Pack::from_bytes(&serde_json::to_vec(v).unwrap()) {
        Ok(_) => Vec::new(),
        Err(PackError::File {
            file: f,
            error: Error::Invalid(issues),
        }) if f == file => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Err(e) => panic!("expected a {file} refusal or a load, got {e:?}"),
    }
}

fn gated(v: &Value, file: &str, path: &str, field: &str) {
    let issues = pack_issues(v, file);
    assert!(
        issues
            .iter()
            .any(|(p, m)| p == path && m.contains(&format!("the field {field} is not shipped yet"))),
        "{path}: {issues:?}"
    );
}

/// L4: the pack accepts a lingering node wherever an attack of a base tree stands (a step's, a
/// charge level's and a hold's) and on a style's full-gauge attack or granted attack, and refuses
/// the node that names `opens_with_runes` at the same places: a base tree's at the tree, through
/// `Weapon::named_fields`, a style kind's at the kind, in the expertise file.
#[test]
fn the_pack_accepts_a_node_on_any_attack_and_refuses_the_rune_rider() {
    for (n, refused) in [(node(), false), (runes_node(), true)] {
        let active = |linger: bool| {
            let mut p = json!({ "kind": "active", "ticks": 3, "type": "strike",
                "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                    "radius": 8192 } });
            if linger {
                p["linger"] = n.clone();
            }
            p
        };
        let check = |v: &Value, file: &str, path: &str| {
            if refused {
                gated(v, file, path, "opens_with_runes");
            } else {
                assert!(pack_issues(v, file).is_empty(), "{path}");
            }
        };
        let tree_at = format!("{TREE}.linger");
        // A step's attack.
        let mut v = pack();
        v["weapons"]["weapons"][0]["trees"][0]["weapon"]["combo"]["main"]["attack"]["inline"][1]
            ["linger"] = n.clone();
        check(&v, "weapons", &tree_at);
        // A charge level's attack.
        let mut v = pack();
        v["weapons"]["weapons"][0]["trees"][0]["weapon"]["combo"]["main"]["charge"] = json!({
            "levels": [{ "at_ticks": 10, "attack": { "inline": [active(true)] } }],
            "max_ticks": 40 });
        check(&v, "weapons", &tree_at);
        // A hold's loop attack.
        let mut v = pack();
        v["weapons"]["weapons"][0]["trees"][0]["weapon"]["combo"]["smash"]["hold"] = json!({
            "loop": { "inline": [active(true)] },
            "release": { "inline": [active(false)] }, "max_ticks": 60 });
        check(&v, "weapons", &tree_at);
        // A style's full-gauge attack, and a granted charge's attack.
        let mut v = pack();
        let hammer = v["expertise"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["weapon"] == "giant_hammer")
            .unwrap();
        let kinds = hammer["styles"][0]["kinds"].as_array_mut().unwrap();
        let at = kinds.iter().position(|k| k["type"] == "gauge").unwrap();
        kinds[at]["spend"]["attack"]["inline"][1]["linger"] = n.clone();
        check(
            &v,
            "expertise",
            &format!("$.weapons[0].styles[0].kinds[{at}]"),
        );
        let mut v = pack();
        let hammer = v["expertise"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["weapon"] == "giant_hammer")
            .unwrap();
        hammer["styles"][0]["kinds"] = json!([{ "type": "replace_step", "step": ["main"],
            "grant": { "charge": { "levels": [
                { "at_ticks": 10, "attack": { "inline": [active(true)] } }], "max_ticks": 40 } } }]);
        for field in ["upgrade_1", "upgrade_2", "capstone"] {
            let level = &mut hammer["styles"][0][field][0];
            level["effect"] = json!("attack_pct");
            level["amount"] = json!(10);
            level["kinds"] = json!([]);
        }
        check(&v, "expertise", "$.weapons[0].styles[0].kinds[0]");
    }
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

fn rules_file() -> Value {
    crate::common::dormant_rules_value()
}

fn parse_rules(v: &Value, sim_version: u32) -> Result<Rules, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Rules::parse(v.to_string().as_bytes(), versions)
}

fn rule_paths(r: Result<Rules, Error>) -> Vec<(String, String)> {
    match r {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("{e:?}"),
    }
}

/// R1: the key's bounds, its version and its accessor.
#[test]
fn the_sweep_key_is_bounded() {
    let with = |n: u64| {
        let mut v = rules_file();
        v["sweep_min_enemies"] = json!(n);
        v
    };
    parse_rules(&with(5), 2).expect("5 loads");
    for bad in [0, 501] {
        let issues = rule_paths(parse_rules(&with(bad), 2));
        assert!(
            issues.iter().any(|(p, _)| p == "$.sweep_min_enemies"),
            "{bad}: {issues:?}"
        );
    }
    assert!(parse_rules(&with(500), 2).is_ok());
    assert!(parse_rules(&with(1), 2).is_ok());
    let old = rule_paths(parse_rules(&with(5), 1));
    assert!(
        old.iter()
            .any(|(p, m)| p == "$.sweep_min_enemies" && m.contains("needs sim_version 2")),
        "{old:?}"
    );
}

/// E2: the pack check lets the shipped base fields and the key load.
#[test]
fn the_pack_loads_the_shipped_fields_and_the_key() {
    // `size_stacks` and `press_factor` are shipped: a pack names them and loads.
    let mut v = pack();
    tree(&mut v["weapons"])["size_stacks"] = stacks(20, 3, 300);
    assert!(pack_issues(&v, "weapons").is_empty());
    let mut v = pack();
    tree(&mut v["weapons"])["press_factor"] = json!({ "pct_per_press": 25 });
    assert!(pack_issues(&v, "weapons").is_empty());
    // `sweep_min_enemies` is shipped too: a pack naming it loads.
    let mut v = pack();
    v["rules"]["sweep_min_enemies"] = json!(5);
    assert!(pack_issues(&v, "rules").is_empty());
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

/// F3: `repeat_size_stack` finds the field on the base tree: a pack whose tree names it has no
/// "no size-stack field" issue, the same style on a tree without it has.
#[test]
fn repeat_size_stack_finds_the_base_field() {
    let word = "the weapon's base tree has no size-stack field";
    let style = |v: &mut Value| {
        let hammer = v["expertise"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["weapon"] == "giant_hammer")
            .unwrap();
        hammer["styles"][0]["kinds"] = json!([
            { "type": "repeat", "step": ["main"], "after_ticks": 10, "repeat_pct": 50,
              "anchor": "place" },
            { "type": "repeat_size_stack" }
        ]);
        for field in ["upgrade_1", "upgrade_2", "capstone"] {
            let level = &mut hammer["styles"][0][field][0];
            level["effect"] = json!("attack_pct");
            level["amount"] = json!(10);
            level["kinds"] = json!([]);
        }
    };
    let issues = |v: &Value| match Pack::from_bytes(&serde_json::to_vec(v).unwrap()) {
        Err(PackError::File {
            file: "expertise",
            error: Error::Invalid(issues),
        }) => issues
            .into_iter()
            .map(|i| i.message)
            .collect::<Vec<String>>(),
        other => panic!("expected an expertise refusal, got {other:?}"),
    };
    let mut without = pack();
    style(&mut without);
    assert!(issues(&without).iter().any(|m| m.contains(word)));
    let mut with = pack();
    style(&mut with);
    tree(&mut with["weapons"])["size_stacks"] = stacks(20, 3, 300);
    // The rider's rule is in: with the field on the tree and a place repeat the pack loads.
    assert!(
        Pack::from_bytes(&serde_json::to_vec(&with).unwrap()).is_ok(),
        "the style with the field loads"
    );
}

/// R1, the accessor: absent is dormant, named is the number.
#[test]
fn the_sweep_accessor_reads_the_key() {
    let mut v = rules_file();
    assert_eq!(parse_rules(&v, 2).unwrap().sweep_min_enemies(), None);
    v["sweep_min_enemies"] = json!(5);
    assert_eq!(parse_rules(&v, 2).unwrap().sweep_min_enemies(), Some(5));
}

/// M: the one unshipped field is the rune rider, and the tags are unique (the test a rule task
/// edits when it flips an arm of `ContentFieldName::shipped`).
#[test]
fn the_unshipped_field_is_the_rune_rider() {
    use stella_rain_core::weapon::ContentFieldName::{LingerOpensWithRunes, WeaponSizeStacks};
    let unshipped: Vec<_> = ContentFieldName::ALL
        .into_iter()
        .filter(|n| !n.shipped())
        .collect();
    assert_eq!(unshipped, [LingerOpensWithRunes]);
    assert!(WeaponSizeStacks.shipped());
    assert!(ContentFieldName::RulesSweepMinEnemies.shipped());
    assert!(ContentFieldName::PhaseLinger.shipped());
    let mut tags: Vec<&str> = ContentFieldName::ALL.iter().map(|n| n.tag()).collect();
    tags.sort_unstable();
    tags.dedup();
    assert_eq!(tags.len(), ContentFieldName::ALL.len());
}

/// M: a tag of the named-fields helper and of each rules and weapon name is a property of the
/// schema of its own type.
#[test]
fn the_weapon_and_rules_tags_are_schema_properties() {
    let props = |schema: schemars::Schema| -> Vec<String> {
        serde_json::to_value(schema).unwrap()["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    assert!(
        props(schemars::schema_for!(stella_rain_core::weapon::Weapon))
            .contains(&"size_stacks".into())
    );
    assert!(
        props(schemars::schema_for!(stella_rain_core::weapon::Weapon))
            .contains(&"press_factor".into())
    );
    assert!(
        props(schemars::schema_for!(stella_rain_core::rules::RulesFile))
            .contains(&"sweep_min_enemies".into())
    );
    assert!(
        props(schemars::schema_for!(stella_rain_core::attack::LingerNode))
            .contains(&"opens_with_runes".into())
    );
}

// ---- the area's anchors, the rider and the shipped node ----

/// A node that names no rider the sim does not play.
fn plain() -> Value {
    node()
}

fn plain_with(key: &str, value: Value) -> Value {
    let mut n = plain();
    n[key] = value;
    n
}

fn arc(px: i32) -> Value {
    json!({ "type": "arc", "radius": px * 256, "half_angle": 45 * 64 })
}

fn line() -> Value {
    json!({ "type": "line", "length": 80 * 256, "width": 16 * 256 })
}

fn messages(issues: &[(String, String)]) -> Vec<&str> {
    issues.iter().map(|(_, m)| m.as_str()).collect()
}

/// T14: a following area is a circle; a placed one may be any shape.
#[test]
fn a_following_area_is_a_circle_and_a_placed_one_any_shape() {
    let player = |shape: Value| node_issues(plain_with("shape", shape).tap_anchor("player"));
    assert!(player(circle(80)).is_empty());
    for shape in [arc(80), line()] {
        let issues = player(shape);
        assert!(
            messages(&issues).contains(&"a following area is a circle"),
            "{issues:?}"
        );
    }
    assert!(node_issues(plain_with("shape", arc(80))).is_empty());
    assert!(node_issues(plain_with("shape", line())).is_empty());
}

trait TapAnchor {
    fn tap_anchor(self, anchor: &str) -> Value;
}

impl TapAnchor for Value {
    fn tap_anchor(mut self, anchor: &str) -> Value {
        self["anchor"] = json!(anchor);
        self
    }
}

/// T14: a placed area stands where the phase's hit box is, so a phase with none refuses it; a
/// following area needs none.
#[test]
fn a_placed_area_needs_the_phases_hit_box() {
    let mut v = weapons_with_node(plain());
    tree(&mut v)["combo"]["main"]["attack"]["inline"][1]
        .as_object_mut()
        .unwrap()
        .remove("hit_box");
    let issues = weapon_issues(&v, 2);
    assert!(
        messages(&issues).contains(&"a place anchor needs the phase's hit box"),
        "{issues:?}"
    );
    let mut v = weapons_with_node(plain().tap_anchor("player"));
    tree(&mut v)["combo"]["main"]["attack"]["inline"][1]
        .as_object_mut()
        .unwrap()
        .remove("hit_box");
    assert!(!messages(&weapon_issues(&v, 2)).contains(&"a place anchor needs the phase's hit box"));
}

/// T14: a node on a phase that also keeps its hits is accepted.
#[test]
fn a_node_on_a_phase_that_keeps_hits_is_accepted() {
    let mut v = weapons_with_node(plain());
    tree(&mut v)["combo"]["main"]["attack"]["inline"][1]["keeps_hits"] = json!(true);
    assert!(
        weapon_issues(&v, 2).is_empty(),
        "{:?}",
        weapon_issues(&v, 2)
    );
}

/// T14: the node is shipped; the rider that opens with a fire of the runes is not, in a stage's
/// inline weapon (at `inline.linger`) and in a pack, at a step, a charge level, a hold, a style's
/// full-gauge attack and a granted attack.
#[test]
fn the_node_ships_and_the_rune_rider_is_refused_everywhere() {
    use stella_rain_core::weapon::ContentFieldName;
    assert!(ContentFieldName::PhaseLinger.shipped());
    // A pack: a step.
    let mut v = pack();
    v["weapons"]["weapons"][0]["trees"][0]["weapon"]["combo"]["main"]["attack"]["inline"][1]["linger"] =
        plain();
    assert!(pack_issues(&v, "weapons").is_empty());
    let mut v = pack();
    v["weapons"]["weapons"][0]["trees"][0]["weapon"]["combo"]["main"]["attack"]["inline"][1]["linger"] =
        runes_node();
    gated(&v, "weapons", &format!("{TREE}.linger"), "opens_with_runes");
    // A stage's inline weapon, at the stage's version.
    let weapon = |n: Value| {
        json!({ "inline": {
            "combo": { "main": { "attack": { "inline": [
                { "kind": "active", "ticks": 3, "type": "strike",
                  "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                      "radius": 8192 },
                  "linger": n }
            ] } } },
            "window_ticks": 10, "assist_range": 0 } })
    };
    let check = |n: Value, version: u32| {
        let mut stage =
            crate::common::armed(crate::common::stage_with(600, None, vec![]), weapon(n));
        stage.sim_version = version;
        match stella_rain_core::validate::validate(&stage) {
            Ok(_) => Vec::new(),
            Err(Error::Invalid(issues)) => {
                issues.into_iter().map(|i| (i.path, i.message)).collect()
            }
            Err(e) => panic!("{e:?}"),
        }
    };
    assert!(check(plain(), 2).is_empty());
    let refused = check(runes_node(), 2);
    assert!(
        refused.iter().any(|(p, m)| p.ends_with("inline.linger")
            && m.contains("the field opens_with_runes is not shipped yet")),
        "{refused:?}"
    );
    for n in [plain(), runes_node()] {
        assert!(
            check(n, 1)
                .iter()
                .any(|(_, m)| m.contains("needs sim_version 2"))
        );
    }
}
