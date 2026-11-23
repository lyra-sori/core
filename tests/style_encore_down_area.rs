//! The Wave 3 style kinds that are only typed here (ADR-SIM-9 points 3 and 4, ADR-SIM-5,
//! ADR-SVC-1): `encore`, `knockdown_steps`, `down_bonus_pct` and `area_bonus` are bounded,
//! validated against the base tree, viewed, and loaded by the pack check. Test code only: the numbers are test values, not
//! content.

use serde_json::{Value, json};
use stella_rain_core::expertise::{Expertise, StyleKind};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

use crate::style_grants::build;

const K0: &str = "$.weapons[0].styles[0].kinds";
const MAIN5: [&str; 5] = ["main"; 5];

fn encore() -> Value {
    json!({ "type": "encore", "step": ["main", "main", "main", "main", "main", "smash"],
        "skip_presses": 2, "ticks": 180, "speed_pct": 25, "wave_presses": 1 })
}

fn encore_with(key: &str, value: Value) -> Value {
    let mut e = encore();
    e[key] = value;
    e
}

fn knockdown(steps: Value) -> Value {
    json!({ "type": "knockdown_steps", "steps": steps, "vulnerable_after": 60,
        "second_hit": { "steps": ["smashes"], "pct": 50 } })
}

fn down_bonus(pct: u32) -> Value {
    json!({ "type": "down_bonus_pct", "pct": pct })
}

fn area() -> Value {
    json!({ "type": "area_bonus", "ticks_pct": 33, "range_pct": 20, "proc_pct": 100 })
}

fn parse_at(v: &Value, sim_version: u32) -> Result<Expertise, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Expertise::parse(v.to_string().as_bytes(), versions)
}

/// The expertise file with the first style naming `own`, and its upgrade_1, upgrade_2 and
/// capstone levels naming `levels` (`None`: as the fixture has it).
fn file_with(own: Vec<Value>, levels: [Option<Vec<Value>>; 3]) -> Value {
    let mut file: Value = crate::before::expertise_file();
    file["weapons"][0]["styles"][0]["kinds"] = json!(own);
    for (field, kinds) in ["upgrade_1", "upgrade_2", "capstone"].iter().zip(levels) {
        if let Some(kinds) = kinds {
            let level = &mut file["weapons"][0]["styles"][0][field][0];
            level["effect"] = json!("none");
            level.as_object_mut().unwrap().remove("amount");
            level["kinds"] = json!(kinds);
        }
    }
    file
}

fn own(kinds: Vec<Value>) -> Value {
    file_with(kinds, [None, None, None])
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

fn field(kind: Value, key: &str, value: Value, name: &str) -> (Value, String) {
    let mut kind = kind;
    kind[key] = value;
    (kind, format!("{K0}[0].{name}"))
}

/// K1: the four kinds across the levels of one style parse and serialize back to the same JSON.
#[test]
fn the_four_kinds_round_trip() {
    for kind in [
        encore(),
        knockdown(json!(["smashes"])),
        down_bonus(50),
        area(),
    ] {
        let parsed: StyleKind = serde_json::from_value(kind.clone()).expect("the kind parses");
        assert_eq!(serde_json::to_value(&parsed).unwrap(), kind);
    }
    valid(&file_with(
        vec![encore(), knockdown(json!(["smashes"]))],
        [Some(vec![down_bonus(50)]), Some(vec![area()]), None],
    ));
    // An absent optional is absent in the output.
    let bare = json!({ "type": "encore", "step": ["main"], "skip_presses": 1, "ticks": 60,
        "speed_pct": 10 });
    let parsed: StyleKind = serde_json::from_value(bare.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), bare);
}

/// K2: each bound of the encore, one pair per bound; the naming rules.
#[test]
fn the_encore_is_bounded() {
    let cases: [(&str, u32, u32, u32, u32); 4] = [
        ("skip_presses", 0, 5, 1, 4),
        ("ticks", 0, 1801, 1, 1800),
        ("speed_pct", 0, 801, 1, 800),
        ("wave_presses", 0, 17, 1, 16),
    ];
    for (key, lo, hi, ok_lo, ok_hi) in cases {
        for bad in [lo, hi] {
            let (kind, at) = field(encore(), key, json!(bad), key);
            refused_at(&own(vec![kind]), &at, "");
        }
        for good in [ok_lo, ok_hi] {
            valid(&own(vec![encore_with(key, json!(good))]));
        }
    }
    let seven = json!(["main", "main", "main", "main", "main", "main", "smash"]);
    refused_at(
        &own(vec![encore_with("step", seven)]),
        &format!("{K0}[0].step"),
        "1 to 6 presses",
    );
    let mut missing = encore();
    missing.as_object_mut().unwrap().remove("ticks");
    parse_error(&own(vec![missing]));
    parse_error(&own(vec![encore_with("extra", json!(1))]));
    refused_at(
        &own(vec![encore(), encore()]),
        &format!("{K0}[1]"),
        "already names an encore",
    );
    valid(&file_with(
        vec![encore()],
        [Some(vec![encore()]), None, None],
    ));
}

/// K3: the knockdown steps' bounds and the once-per-step rules.
#[test]
fn the_knockdown_is_bounded() {
    let at = format!("{K0}[0]");
    refused_at(&own(vec![knockdown(json!([]))]), &format!("{at}.steps"), "");
    let seven = json!(vec!["smashes"; 7]);
    refused_at(&own(vec![knockdown(seven)]), &format!("{at}.steps"), "");
    for (key, bad) in [("vulnerable_after", 0), ("vulnerable_after", 301)] {
        let mut k = knockdown(json!(["smashes"]));
        k[key] = json!(bad);
        refused_at(&own(vec![k]), &format!("{at}.{key}"), "");
    }
    let mut k = knockdown(json!(["smashes"]));
    k["vulnerable_after"] = json!(300);
    valid(&own(vec![k]));
    // A later level may list no step when it names an effect, and none when it names nothing.
    let later = |k: Value| {
        file_with(
            vec![knockdown(json!(["smashes"]))],
            [Some(vec![k]), None, None],
        )
    };
    valid(&later(
        json!({ "type": "knockdown_steps", "steps": [], "vulnerable_after": 30 }),
    ));
    refused_at(
        &later(json!({ "type": "knockdown_steps", "steps": [] })),
        "$.weapons[0].styles[0].upgrade_1[0].kinds[0]",
        "names nothing",
    );
    // A group and a member of it in one level share a member.
    refused_at(
        &own(vec![knockdown(json!([
            "smashes",
            ["main", "main", "smash"]
        ]))]),
        &format!("{at}.steps[1]"),
        "already listed",
    );
    // An earlier level's member listed again at a later level.
    refused_at(
        &later(knockdown(json!(["smashes"]))),
        "$.weapons[0].styles[0].upgrade_1[0].kinds[0].steps[0]",
        "already listed",
    );
    valid(&own(vec![knockdown(json!(["normals", "smashes"]))]));
}

fn second_hit(steps: Value, pct: u32) -> Value {
    json!({ "steps": steps, "pct": pct })
}

fn knockdown_with(steps: Value, hit: Option<Value>) -> Value {
    let mut k = json!({ "type": "knockdown_steps", "steps": steps });
    if let Some(h) = hit {
        k["second_hit"] = h;
    }
    k
}

const AAAB: [&str; 4] = ["main", "main", "main", "smash"];
const AAAAB: [&str; 5] = ["main", "main", "main", "main", "smash"];
const AAAAAB: [&str; 6] = ["main", "main", "main", "main", "main", "smash"];

/// Y1: the second hit's type parses, serializes back and shows in the view; the old key is gone.
#[test]
fn the_second_hit_round_trips_and_the_old_key_is_refused() {
    let kind = knockdown_with(json!([AAAAAB]), Some(second_hit(json!([AAAAAB]), 50)));
    let parsed: StyleKind = serde_json::from_value(kind.clone()).expect("the kind parses");
    assert_eq!(serde_json::to_value(&parsed).unwrap(), kind);
    let bare = knockdown_with(json!([AAAAAB]), None);
    let parsed: StyleKind = serde_json::from_value(bare.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), bare);
    assert!(
        serde_json::to_value(&parsed)
            .unwrap()
            .get("second_hit")
            .is_none()
    );
    let mut old = knockdown_with(json!([AAAAAB]), None);
    old["second_hit_pct"] = json!(50);
    assert!(serde_json::from_value::<StyleKind>(old.clone()).is_err());
    parse_error(&own(vec![old]));
    // The view carries `second_hit` with its steps and pct, and no `second_hit_pct`.
    let shown = knockdown(json!(["smashes"]));
    assert_eq!(
        shown["second_hit"],
        json!({ "steps": ["smashes"], "pct": 50 })
    );
    assert!(shown.get("second_hit_pct").is_none());
}

/// Y2: the second hit's bounds.
#[test]
fn the_second_hit_is_bounded() {
    let at = format!("{K0}[0].second_hit");
    let with = |hit: Value| own(vec![knockdown_with(json!(["smashes"]), Some(hit))]);
    for bad in [0, 1001] {
        refused_at(
            &with(second_hit(json!(["smashes"]), bad)),
            &format!("{at}.pct"),
            "",
        );
    }
    for good in [1, 1000] {
        valid(&with(second_hit(json!(["smashes"]), good)));
    }
    refused_at(&with(second_hit(json!([]), 50)), &format!("{at}.steps"), "");
    let seven = json!(vec!["smashes"; 7]);
    refused_at(&with(second_hit(seven, 50)), &format!("{at}.steps"), "");
    let long = json!(["main", "main", "main", "main", "main", "main", "smash"]);
    refused_at(
        &with(second_hit(json!([long]), 50)),
        &format!("{at}.steps[0]"),
        "",
    );
    refused_at(
        &with(second_hit(json!(["smashes", AAB()]), 50)),
        &format!("{at}.steps[1]"),
        "already listed",
    );
}

#[allow(non_snake_case)]
fn AAB() -> Value {
    json!(["main", "main", "smash"])
}

/// Y3: each second-hit step is one the style's folded knockdown steps list.
#[test]
fn a_second_hit_step_is_a_knockdown_step() {
    let word = "the step is not a knockdown step of the style";
    let at = format!("{K0}[0].second_hit.steps[0]");
    let kd = |steps: Value, hit: Value| own(vec![knockdown_with(steps, Some(hit))]);
    refused_at(
        &kd(json!([AAAAAB]), second_hit(json!([AAAB]), 50)),
        &at,
        word,
    );
    // A group with one unlisted member.
    refused_at(
        &kd(json!([AAAAAB]), second_hit(json!(["smashes"]), 50)),
        &at,
        word,
    );
    valid(&kd(json!([AAAAAB]), second_hit(json!([AAAAAB]), 50)));
    valid(&kd(json!(["smashes"]), second_hit(json!([AAB()]), 50)));
    valid(&kd(json!(["smashes"]), second_hit(json!(["smashes"]), 50)));
}

/// Y4: a later level's second hit over an earlier level's list.
#[test]
fn a_later_level_may_name_a_second_hit_over_an_earlier_list() {
    let later = |k: Value| {
        file_with(
            vec![knockdown_with(json!([AAAAAB, AAAAB]), None)],
            [Some(vec![k]), None, None],
        )
    };
    let at = "$.weapons[0].styles[0].upgrade_1[0].kinds[0]";
    valid(&later(knockdown_with(
        json!([]),
        Some(second_hit(json!([AAAAAB]), 50)),
    )));
    // A step only this level's own list adds.
    valid(&later(knockdown_with(
        json!([AAAB]),
        Some(second_hit(json!([AAAB]), 50)),
    )));
    // A step no level lists.
    refused_at(
        &later(knockdown_with(
            json!([]),
            Some(second_hit(json!([AAAB]), 50)),
        )),
        &format!("{at}.second_hit.steps[0]"),
        "the step is not a knockdown step of the style",
    );
    refused_at(&later(knockdown_with(json!([]), None)), at, "names nothing");
}

/// Y6: nothing names the old key.
#[test]
fn nothing_names_the_old_second_hit_key() {
    for dir in ["src", "tests", "content"] {
        for hit in grep_old_key(std::path::Path::new(dir)) {
            // This file names the key to refuse it, in Y1 only.
            assert!(hit.ends_with("style_encore_down_area.rs"), "{hit}");
        }
    }
    assert!(!String::from_utf8_lossy(Pack::BUNDLED).contains("second_hit_pct"));
}

fn grep_old_key(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let needle = ["second_hit", "_pct"].concat();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(grep_old_key(&path));
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            if text.contains(&needle) {
                out.push(path.display().to_string());
            }
        }
    }
    out
}

/// K4: the down bonus and the area bonus.
#[test]
fn the_down_bonus_and_the_area_bonus_are_bounded() {
    for bad in [0, 1001] {
        refused_at(&own(vec![down_bonus(bad)]), &format!("{K0}[0].pct"), "");
    }
    valid(&own(vec![down_bonus(1)]));
    valid(&own(vec![down_bonus(1000)]));
    refused_at(
        &own(vec![down_bonus(50), down_bonus(60)]),
        &format!("{K0}[1]"),
        "already sets the down bonus",
    );
    refused_at(
        &file_with(
            vec![down_bonus(50)],
            [Some(vec![down_bonus(60)]), None, None],
        ),
        "$.weapons[0].styles[0].upgrade_1[0].kinds[0]",
        "already sets the down bonus",
    );
    refused_at(
        &own(vec![json!({ "type": "area_bonus" })]),
        &format!("{K0}[0]"),
        "names no effect",
    );
    for (key, bad, good) in [
        ("ticks_pct", [0, 1001], 1000),
        ("range_pct", [0, 101], 100),
        ("proc_pct", [0, 101], 100),
    ] {
        for b in bad {
            refused_at(
                &own(vec![json!({ "type": "area_bonus", key: b })]),
                &format!("{K0}[0].{key}"),
                "",
            );
        }
        valid(&own(vec![json!({ "type": "area_bonus", key: good })]));
    }
    valid(&file_with(vec![area()], [Some(vec![area()]), None, None]));
}

/// K5: the new kinds count against `MAX_LEVEL_KINDS`; they need sim_version 2.
#[test]
fn the_kinds_count_and_need_version_2() {
    let five = vec![
        encore(),
        knockdown(json!(["smashes"])),
        down_bonus(50),
        area(),
        json!({ "type": "combo_tempo_pct", "max_stacks": 2, "effects": [] }),
    ];
    refused_at(&own(five), K0, "");
    for kind in [
        encore(),
        knockdown(json!(["smashes"])),
        down_bonus(5),
        area(),
    ] {
        match parse_at(&own(vec![kind]), 1) {
            Err(Error::Invalid(issues)) => {
                assert!(issues.iter().any(|i| i.path == K0), "{issues:?}")
            }
            other => panic!("{other:?}"),
        }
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
    // The encore needs the crowd sweep's key.
    v["rules"]["sweep_min_enemies"] = json!(5);
    v
}

/// The encore without `wave_presses` (a plain encore, with no wave of presses).
fn plain_encore() -> Value {
    let mut e = encore();
    e.as_object_mut().unwrap().remove("wave_presses");
    e
}

/// The pack with the rules naming no `sweep_min_enemies`.
fn without_sweep_key(mut v: Value) -> Value {
    v["rules"]
        .as_object_mut()
        .unwrap()
        .remove("sweep_min_enemies");
    v
}

/// The pack with the rules naming no `down_ticks` (and none of the keys that need it).
fn without_down_ticks(mut v: Value) -> Value {
    let rules = v["rules"].as_object_mut().unwrap();
    rules.remove("down_ticks");
    rules.remove("down_bonus_pct");
    for table in ["vulnerable_pcts", "stagger_values"] {
        rules[table].as_object_mut().unwrap().remove("knockdown");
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

/// The issues at the Hammer-pack's own style path. The bundled pack's other rows stay in it, and
/// the Tuna's bundled `knockdown_steps`, `down_bonus_pct` and `encore` carry their own refusals once
/// a test removes a rules key; those are not what the Hammer-pack's tests read.
fn hammer_issues(v: &Value) -> Vec<(String, String)> {
    let at = v["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_hammer")
        .expect("the Hammer's expertise");
    let prefix = format!("$.weapons[{at}].");
    pack_issues(v)
        .into_iter()
        .filter(|(p, _)| p.starts_with(&prefix))
        .collect()
}

fn pack_has(v: &Value, path: &str, word: &str) -> bool {
    pack_issues(v)
        .iter()
        .any(|(p, m)| p == path && m.contains(word))
}

fn loads_clean(v: &Value) {
    let issues = pack_issues(v);
    assert!(issues.is_empty(), "{issues:?}");
}

/// K6: the pack check reads each step against the weapon's base tree.
#[test]
fn the_pack_reads_the_steps_against_the_tree() {
    let at = format!("{K0}[0]");
    let lacks = "no such step in the weapon's base tree";
    let missing = encore_with("step", json!(["smash", "main"]));
    assert!(pack_has(
        &hammer_pack(vec![missing]),
        &format!("{at}.step"),
        lacks
    ));
    let ok = encore_with("step", json!(MAIN5));
    let ok = encore_with_skip(ok, 4);
    loads_clean(&hammer_pack(vec![ok]));
    // A chain that is three deep: skip_presses 3 would need a step four deep.
    let mut shallow = hammer_pack(vec![encore_with_skip(
        encore_with("step", json!(["main"])),
        3,
    )]);
    for w in shallow["weapons"]["weapons"].as_array_mut().unwrap() {
        if w["id"] == "giant_hammer" {
            let main =
                &mut w["trees"][0]["weapon"]["combo"]["main"]["next"]["main"]["next"]["main"];
            main.as_object_mut().unwrap().remove("next");
        }
    }
    assert!(pack_has(
        &shallow,
        &format!("{at}.skip_presses"),
        "no step 4 presses deep"
    ));
    // A knockdown entry naming a missing step, and a group with a member the tree has.
    let gone = json!([["smash", "main"]]);
    let k = knockdown_with(gone.clone(), Some(second_hit(gone, 50)));
    assert!(pack_has(
        &hammer_pack(vec![k]),
        &format!("{at}.steps[0]"),
        lacks
    ));
    loads_clean(&hammer_pack(vec![knockdown_with(json!(["normals"]), None)]));
}

fn encore_with_skip(kind: Value, skip: u32) -> Value {
    let mut kind = kind;
    kind["skip_presses"] = json!(skip);
    kind
}

/// K7: the knockdown kinds need the rules' `down_ticks`.
#[test]
fn the_down_kinds_need_the_rules_down_ticks() {
    let kinds = vec![knockdown(json!(["smashes"])), down_bonus(50)];
    let word = "needs the rules' down_ticks";
    let without = without_down_ticks(hammer_pack(kinds.clone()));
    assert!(pack_has(&without, &format!("{K0}[0]"), word));
    assert!(pack_has(&without, &format!("{K0}[1]"), word));
    let with = hammer_pack(kinds);
    assert!(
        !pack_issues(&with).iter().any(|(_, m)| m.contains(word)),
        "{:?}",
        pack_issues(&with)
    );
    let neither = without_down_ticks(hammer_pack(vec![encore(), area()]));
    assert!(
        !hammer_issues(&neither)
            .iter()
            .any(|(_, m)| m.contains(word))
    );
}

/// K8: the views carry each kind compactly; an optional not named is an absent key.
#[test]
fn the_views_carry_the_kinds() {
    let view = |kinds: Vec<Value>| {
        let mut f: Value = crate::before::expertise_file();
        f["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
        let w = f["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["weapon"] == "giant_hammer")
            .unwrap();
        w["base"] = json!([]);
        for st in w["styles"].as_array_mut().unwrap() {
            st["stats"] = json!([]);
        }
        w["styles"][0]["kinds"] = json!(kinds);
        let expertise = parse_at(&f, 2).expect("the expertise");
        let snap = build(expertise).snapshot();
        let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
        ready["kinds"][0].clone()
    };
    assert_eq!(
        view(vec![
            encore(),
            knockdown(json!(["smashes"])),
            down_bonus(50),
            area()
        ]),
        json!([
            { "type": "encore",
              "step": ["main", "main", "main", "main", "main", "smash"],
              "skip_presses": 2, "ticks": 180, "speed_pct": 25, "wave_presses": 1 },
            { "type": "knockdown_steps", "steps": ["smashes"], "vulnerable_after": 60,
              "second_hit": { "steps": ["smashes"], "pct": 50 } },
            { "type": "down_bonus_pct", "pct": 50 },
            { "type": "area_bonus", "ticks_pct": 33, "range_pct": 20, "proc_pct": 100 }
        ])
    );
    let bare = view(vec![
        json!({ "type": "encore", "step": ["main"], "skip_presses": 1, "ticks": 60,
            "speed_pct": 10 }),
        json!({ "type": "knockdown_steps", "steps": ["smashes"] }),
        json!({ "type": "area_bonus", "range_pct": 5 }),
    ]);
    assert_eq!(
        bare,
        json!([
            { "type": "encore", "step": ["main"], "skip_presses": 1, "ticks": 60,
              "speed_pct": 10 },
            { "type": "knockdown_steps", "steps": ["smashes"] },
            { "type": "area_bonus", "range_pct": 5 }
        ])
    );
}

/// E1: the area bonus loads over a weapon that names a lingering area, and is refused, as a rule,
/// over one that names none.
#[test]
fn the_area_bonus_needs_a_lingering_area() {
    let no_area = hammer_pack(vec![area()]);
    let issues = pack_issues(&no_area);
    assert!(
        pack_has(
            &no_area,
            &format!("{K0}[0]"),
            "the weapon names no lingering area"
        ),
        "{issues:?}"
    );
    let mut with_area = hammer_pack(vec![area()]);
    let hammer = with_area["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_hammer")
        .expect("the Hammer");
    hammer["trees"][0]["weapon"]["combo"]["main"]["attack"]["inline"][1]["linger"] = json!({
        "anchor": "place", "ticks": 180, "rate_ticks": 15, "damage_pct": 100,
        "shape": { "type": "circle", "radius": 80 * 256 } });
    assert!(
        pack_issues(&with_area).is_empty(),
        "{:?}",
        pack_issues(&with_area)
    );
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

/// P1: an encore needs the rules' `sweep_min_enemies`; the refusal comes with the style check's
/// own issues.
#[test]
fn the_encore_needs_the_rules_sweep_min_enemies() {
    let word = "the kind encore needs the rules' sweep_min_enemies";
    let without = without_sweep_key(hammer_pack(vec![plain_encore()]));
    assert!(pack_has(&without, &format!("{K0}[0]"), word));
    let with = hammer_pack(vec![plain_encore()]);
    assert!(pack_issues(&with).is_empty(), "{:?}", pack_issues(&with));
    assert!(Pack::from_bytes(&serde_json::to_vec(&with).unwrap()).is_ok());
    // A bad step and no key: both are reported.
    let bad = without_sweep_key(hammer_pack(vec![encore_with(
        "step",
        json!(["smash", "main"]),
    )]));
    assert!(pack_has(&bad, &format!("{K0}[0].step"), "no such step"));
    assert!(pack_has(&bad, &format!("{K0}[0]"), word));
    // A style naming no encore needs no key: the Hammer's styles name none, so with the key
    // removed the only refusals are the Tuna's own encore (its four levels), at the Tuna's path.
    let mut bundled: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    assert_eq!(bundled["rules"].get("sweep_min_enemies"), Some(&json!(5)));
    assert!(Pack::from_bytes(&serde_json::to_vec(&bundled).unwrap()).is_ok());
    let tuna = bundled["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_tuna")
        .expect("the Tuna's expertise");
    let tuna_encore = format!("$.weapons[{tuna}].styles[1].");
    bundled = without_sweep_key(bundled);
    let issues = pack_issues(&bundled);
    assert!(!issues.is_empty(), "the Tuna's encore needs the key");
    for (path, message) in &issues {
        assert!(path.starts_with(&tuna_encore), "{path}: {message}");
        assert!(message.contains(word), "{path}: {message}");
    }
    bundled["rules"]["sweep_min_enemies"] = json!(5);
    assert!(Pack::from_bytes(&serde_json::to_vec(&bundled).unwrap()).is_ok());
}

/// The bundled pack, with a style naming the plain Encore and the bundled rules as they are,
/// loads: the key the kind needs is in the bundled rules.
#[test]
fn the_bundled_pack_loads_with_a_style_that_names_the_encore() {
    let bundled: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let mut v = hammer_pack(vec![plain_encore()]);
    v["rules"] = bundled["rules"].clone();
    assert!(pack_issues(&v).is_empty(), "{:?}", pack_issues(&v));
    assert!(Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).is_ok());
}

/// P2: the kind loads (with the key); the bundled pack's styles name no encore.
#[test]
fn the_encore_kind_loads() {
    let v = hammer_pack(vec![plain_encore()]);
    assert!(Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).is_ok());
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
}

/// P4: an encore at the style's level and again at a place loads; twice in one level is refused.
#[test]
fn an_encore_may_be_restated_at_a_place_but_not_twice_in_a_level() {
    let mut v = hammer_pack(vec![plain_encore()]);
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_hammer")
        .unwrap();
    let level = &mut w["styles"][0]["upgrade_1"][0];
    level["effect"] = json!("none");
    level.as_object_mut().unwrap().remove("amount");
    level["kinds"] = json!([plain_encore()]);
    assert!(pack_issues(&v).is_empty(), "{:?}", pack_issues(&v));
    let twice = hammer_pack(vec![plain_encore(), plain_encore()]);
    assert!(pack_has(
        &twice,
        &format!("{K0}[1]"),
        "already names an encore"
    ));
}

/// E1, the effect: `wave_presses` is shipped with the encore, so the pack that names it loads.
#[test]
fn the_encore_wave_presses_effect_loads() {
    let v = hammer_pack(vec![encore()]);
    assert!(pack_issues(&v).is_empty(), "{:?}", pack_issues(&v));
    assert!(Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).is_ok());
}

/// P1: the knockdown steps kind loads (the bundled rules name `down_ticks`); its effects are still
/// refused until they ship; the bundled pack names the kind only in the Tuna's entry.
#[test]
fn the_knockdown_kind_loads() {
    let plain = knockdown_with(json!(["smashes"]), None);
    let v = hammer_pack(vec![plain]);
    assert!(Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).is_ok());
    assert!(pack_issues(&v).is_empty(), "{:?}", pack_issues(&v));
    assert!(Pack::from_bytes(Pack::BUNDLED).is_ok());
    let bundled: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    for w in bundled["expertise"]["weapons"].as_array().unwrap() {
        let names = w.to_string().contains("knockdown_steps");
        assert_eq!(names, w["weapon"] == "giant_tuna", "{}", w["weapon"]);
    }
}

/// P3: the down bonus kind loads with `down_ticks` and is refused without; twice in one style is
/// refused as before.
#[test]
fn the_down_bonus_kind_loads() {
    let v = hammer_pack(vec![down_bonus(50)]);
    assert!(Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).is_ok());
    assert!(pack_issues(&v).is_empty(), "{:?}", pack_issues(&v));
    let without = without_down_ticks(hammer_pack(vec![down_bonus(50)]));
    assert!(pack_has(
        &without,
        &format!("{K0}[0]"),
        "the kind down_bonus_pct needs the rules' down_ticks"
    ));
    refused_at(
        &own(vec![down_bonus(50), down_bonus(60)]),
        &format!("{K0}[1]"),
        "already sets the down bonus",
    );
}

fn without_vulnerable_pct(mut v: Value) -> Value {
    v["rules"]["vulnerable_pcts"]
        .as_object_mut()
        .unwrap()
        .remove("knockdown");
    v
}

fn after(steps: Value) -> Value {
    json!({ "type": "knockdown_steps", "steps": steps, "vulnerable_after": 60 })
}

/// P4: `vulnerable_after` needs the rules' `vulnerable_pcts.knockdown`; the refusal comes with the
/// style check's own issues.
#[test]
fn vulnerable_after_needs_the_rules_vulnerable_pct() {
    let word = "the effect vulnerable_after needs the rules' vulnerable_pcts.knockdown";
    let kind = after(json!(["smashes"]));
    let without = without_vulnerable_pct(hammer_pack(vec![kind.clone()]));
    assert!(
        pack_has(&without, &format!("{K0}[0]"), word),
        "{:?}",
        pack_issues(&without)
    );
    let with = hammer_pack(vec![kind]);
    assert!(pack_issues(&with).is_empty(), "{:?}", pack_issues(&with));
    // A bad step and no percent: both are reported.
    let bad = without_vulnerable_pct(hammer_pack(vec![after(json!([["smash", "main"]]))]));
    assert!(pack_has(&bad, &format!("{K0}[0].steps[0]"), "no such step"));
    assert!(pack_has(&bad, &format!("{K0}[0]"), word));
    // The kind without the effect needs no percent.
    let plain = without_vulnerable_pct(hammer_pack(vec![knockdown_with(json!(["smashes"]), None)]));
    assert!(
        hammer_issues(&plain).is_empty(),
        "{:?}",
        hammer_issues(&plain)
    );
}

/// P5: `vulnerable_after` and `second_hit` load; the other effects are still refused (E1).
#[test]
fn the_knockdown_effects_load() {
    let v = hammer_pack(vec![after(json!(["smashes"]))]);
    assert!(Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).is_ok());
    let both = hammer_pack(vec![knockdown(json!(["smashes"]))]);
    assert!(pack_issues(&both).is_empty(), "{:?}", pack_issues(&both));
    assert!(Pack::from_bytes(&serde_json::to_vec(&both).unwrap()).is_ok());
}
