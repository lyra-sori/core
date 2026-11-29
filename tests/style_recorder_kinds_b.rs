//! The Recorder's second dormant set (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the
//! base-tree field `songs`, the gauge field `per_song`, the style kinds `mark_cap` and
//! `mark_spread` and the rules key `stagger_values.sleep`. These tests pin their bounds (read from
//! the schema, never by text), their once-per rules, the pack guard that refuses them until their
//! rule ships and the cross-checks against the base tree. Test code only: the numbers are test
//! values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{DormantName, Expertise, StyleKind};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::rules::Rules;
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;
use stella_rain_core::weapons::Weapons;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";

pub(crate) fn songs() -> Value {
    json!({ "reach_px": 160,
        "attack": { "step": ["main","main","smash"], "ticks": 600, "pct": 20 },
        "speed": { "step": ["main","main","main","smash"], "ticks": 600, "pct": 15 },
        "regen": { "step": ["main","main","main","main","main","smash"],
                   "ticks": 600, "pct": 1 } })
}

fn mark_cap() -> Value {
    json!({ "type": "mark_cap", "cap": 5, "effects": [
        { "type": "doom", "delay_ticks": 60, "pct": 50 },
        { "type": "vs_status", "row": "sleep", "pct": 50 },
        { "type": "kill_marks", "radius": 64, "stacks": 2 } ] })
}

fn cap_of(cap: u32) -> Value {
    json!({ "type": "mark_cap", "cap": cap, "effects": [] })
}

fn spread() -> Value {
    json!({ "type": "mark_spread", "count": 2, "radius": 48 })
}

pub(crate) fn gauge_with(per_song: Option<u32>) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "step_cap": 20,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } });
    if let Some(p) = per_song {
        g["per_song"] = json!(p);
    }
    g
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

fn file_with(own: Vec<Value>, later: Option<Vec<Value>>) -> Value {
    let mut file: Value = crate::before::expertise_file();
    file["weapons"][0]["styles"][0]["kinds"] = json!(own);
    if let Some(kinds) = later {
        let level = &mut file["weapons"][0]["styles"][0]["upgrade_1"][0];
        level["effect"] = json!("none");
        level.as_object_mut().unwrap().remove("amount");
        level["kinds"] = json!(kinds);
    }
    file
}

fn alone(kind: Value) -> Value {
    file_with(vec![kind], None)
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

fn parse_error(file: &Value) {
    assert!(
        matches!(parse_at(file, 2), Err(Error::Parse { .. })),
        "expected a parse error"
    );
}

/// A bound of the schema property: its `maximum` or `minimum`, read as a number.
fn schema_of<T: schemars::JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap()
}

fn bound(schema: &Value, field: &str, which: &str) -> u64 {
    let props = &schema["properties"][field];
    props[which]
        .as_u64()
        .unwrap_or_else(|| panic!("no {which} on {field}: {props}"))
}

/// A named definition of the whole file's schema (no new type is named here).
fn def(file: &Value, name: &str) -> Value {
    file["$defs"][name].clone()
}

fn kind_schema(tag: &str) -> Value {
    def(
        &schema_of::<stella_rain_core::expertise::ExpertiseFile>(),
        "StyleKind",
    )["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["properties"]["type"]["const"] == tag)
        .unwrap_or_else(|| panic!("no kind {tag}"))
        .clone()
}

// ---- Round trips and schema ----

#[test]
fn the_names_round_trip() {
    for kind in [mark_cap(), spread(), cap_of(3)] {
        let k: StyleKind = serde_json::from_value(kind.clone()).expect("parses");
        assert_eq!(serde_json::to_value(&k).unwrap(), kind);
    }
    // `songs` round trips inside the weapons file, an unnamed song absent.
    let one = json!({ "reach_px": 0,
        "speed": { "step": ["main","main","main","smash"], "ticks": 1, "pct": 1 } });
    for named in [songs(), one] {
        let w: stella_rain_core::weapons::WeaponsFile =
            serde_json::from_value(weapons_with(Some(named.clone()))).expect("parses");
        let out = serde_json::to_value(&w).unwrap();
        let at = hammer_at_weapons();
        assert_eq!(out["weapons"][at]["trees"][0]["weapon"]["songs"], named);
    }
}

#[test]
fn a_file_naming_none_of_them_serialises_as_before() {
    // The bundled pack without the Recorder's content: no weapon names songs, no rule a sleep.
    let mut pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    pack["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .retain(|w| w["id"] != "giant_recorder");
    pack["rules"]["stagger_values"]
        .as_object_mut()
        .unwrap()
        .remove("sleep");
    let weapons: stella_rain_core::weapons::WeaponsFile =
        serde_json::from_value(pack["weapons"].clone()).unwrap();
    let out = serde_json::to_value(&weapons).unwrap();
    assert!(!out.to_string().contains("songs"), "songs serialised");
    let rules: stella_rain_core::rules::RulesFile =
        serde_json::from_value(pack["rules"].clone()).unwrap();
    let out = serde_json::to_value(&rules).unwrap();
    assert!(out["stagger_values"].get("sleep").is_none());
    let g: stella_rain_core::expertise::StyleKind =
        serde_json::from_value(gauge_with(None)).unwrap();
    let out = serde_json::to_value(&g).unwrap();
    assert!(out.get("per_song").is_none());
}

#[test]
fn the_schema_names_the_bounds() {
    let weapons = schema_of::<stella_rain_core::weapons::WeaponsFile>();
    let songs = def(&weapons, "Songs");
    assert_eq!(bound(&songs, "reach_px", "maximum"), 160);
    for (song, def_name, pct) in [
        ("attack", "AttackSong", 1000),
        ("speed", "SpeedSong", 800),
        ("regen", "RegenSong", 10),
    ] {
        assert!(songs["properties"][song].is_object(), "{song}");
        let d = def(&weapons, def_name);
        assert_eq!(bound(&d, "ticks", "maximum"), 3600, "{song}");
        assert_eq!(bound(&d, "pct", "maximum"), pct, "{song}");
        assert_eq!(bound(&d, "pct", "minimum"), 1, "{song}");
    }
    let cap = kind_schema("mark_cap");
    assert_eq!(bound(&cap, "cap", "maximum"), 10);
    assert_eq!(bound(&cap, "cap", "minimum"), 1);
    let sp = kind_schema("mark_spread");
    assert_eq!(bound(&sp, "count", "maximum"), 4);
    assert_eq!(bound(&sp, "radius", "maximum"), 128);
    let effects = def(
        &schema_of::<stella_rain_core::expertise::ExpertiseFile>(),
        "MarkEffect",
    );
    let effect = |tag: &str| {
        effects["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["properties"]["type"]["const"] == tag)
            .unwrap_or_else(|| panic!("no effect {tag}"))
            .clone()
    };
    assert_eq!(bound(&effect("doom"), "delay_ticks", "maximum"), 120);
    assert_eq!(bound(&effect("doom"), "pct", "maximum"), 1000);
    assert_eq!(bound(&effect("vs_status"), "pct", "maximum"), 1000);
    assert_eq!(bound(&effect("kill_marks"), "radius", "maximum"), 128);
    assert_eq!(bound(&effect("kill_marks"), "stacks", "maximum"), 10);
    let stagger = def(
        &schema_of::<stella_rain_core::rules::RulesFile>(),
        "StaggerValues",
    );
    assert_eq!(bound(&stagger, "sleep", "minimum"), 1);
    assert_eq!(bound(&stagger, "sleep", "maximum"), 10_000);
}

// ---- songs (a weapons file on the bundled Hammer's tree) ----

pub(crate) fn weapons_with(songs: Option<Value>) -> Value {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let mut w = pack["weapons"].clone();
    let at = w["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| x["id"] == "giant_hammer")
        .unwrap();
    if let Some(s) = songs {
        w["weapons"][at]["trees"][0]["weapon"]["songs"] = s;
    }
    w
}

fn hammer_at_weapons() -> usize {
    let w = weapons_with(None);
    w["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| x["id"] == "giant_hammer")
        .unwrap()
}

fn weapon_issues(w: &Value, sim_version: u32) -> Vec<(String, String)> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    match Weapons::parse(serde_json::to_vec(w).unwrap().as_slice(), versions) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("expected a refusal or a parse, got {e:?}"),
    }
}

fn songs_refused(s: Value, tail: &str, word: &str) {
    let at = hammer_at_weapons();
    let path = format!("$.weapons[{at}].trees[0].weapon.songs{tail}");
    let issues = weapon_issues(&weapons_with(Some(s)), 2);
    assert!(
        issues.iter().any(|(p, m)| *p == path && m.contains(word)),
        "{path} {word}: {issues:?}"
    );
}

fn songs_valid(s: Value) {
    let issues = weapon_issues(&weapons_with(Some(s)), 2);
    assert!(issues.is_empty(), "expected valid, got {issues:?}");
}

#[test]
fn songs_are_bounded() {
    songs_valid(songs());
    for reach in [0, 160] {
        songs_valid(with(songs(), "reach_px", json!(reach)));
    }
    songs_refused(
        with(songs(), "reach_px", json!(161)),
        ".reach_px",
        "0 to 160",
    );
    let song = |name: &str, step: Value, ticks: u32, pct: u32| {
        let mut s = songs();
        s[name] = json!({ "step": step, "ticks": ticks, "pct": pct });
        s
    };
    let aab = json!(["main", "main", "smash"]);
    let aaab = json!(["main", "main", "main", "smash"]);
    for ticks in [0, 3601] {
        songs_refused(
            song("attack", aab.clone(), ticks, 20),
            ".attack.ticks",
            "1 to",
        );
    }
    for (name, step, max) in [
        ("attack", aab.clone(), 1000),
        ("speed", aaab.clone(), 800),
        (
            "regen",
            json!(["main", "main", "main", "main", "main", "smash"]),
            10,
        ),
    ] {
        songs_valid(song(name, step.clone(), 1, max));
        songs_valid(song(name, step.clone(), 3600, 1));
        songs_refused(
            song(name, step.clone(), 600, 0),
            &format!(".{name}.pct"),
            "1 to",
        );
        songs_refused(
            song(name, step, 600, max + 1),
            &format!(".{name}.pct"),
            &format!("1 to {max}"),
        );
    }
    songs_refused(json!({}), "", "names at least one song");
    songs_refused(json!({ "reach_px": 160 }), "", "names at least one song");
}

#[test]
fn a_song_step_is_one_path_ending_in_a_smash_on_the_tree() {
    let one =
        |step: Value| json!({ "reach_px": 0, "attack": { "step": step, "ticks": 60, "pct": 5 } });
    songs_refused(one(json!("smashes")), ".attack.step", "names one path");
    songs_refused(
        one(json!(["main", "main"])),
        ".attack.step",
        "ends in a smash",
    );
    songs_refused(
        one(json!([
            "main", "main", "main", "main", "main", "main", "smash"
        ])),
        ".attack.step",
        "1 to",
    );
    songs_refused(
        one(json!(["smash", "main", "smash"])),
        ".attack.step",
        "no such step in the weapon's combo",
    );
    let mut dup = songs();
    dup["speed"]["step"] = dup["attack"]["step"].clone();
    songs_refused(dup, ".speed.step", "a path plays one song");
    // An unknown key or song is a parse error.
    let at = hammer_at_weapons();
    for bad in [
        with(songs(), "bass", json!({})),
        with(songs(), "reach", json!(1)),
    ] {
        let w = weapons_with(Some(bad));
        let _ = at;
        let r = Weapons::parse(
            serde_json::to_vec(&w).unwrap().as_slice(),
            Versions::CURRENT,
        );
        assert!(matches!(r, Err(Error::Parse { .. })), "{r:?}");
    }
}

// ---- sim_version 1 ----

fn attack() -> Value {
    json!({ "inline": [
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 30_000 } },
        { "kind": "recovery", "ticks": 2 }
    ] })
}

fn node(a_presses: u32) -> Value {
    let mut next = json!({ "smash": { "attack": attack() } });
    if a_presses < 5 {
        next["main"] = node(a_presses + 1);
    }
    json!({ "attack": attack(), "next": next })
}

/// Where the inline weapon's `songs` sits in a stage.
const STAGE_SONGS: &str = "$.player.weapon.inline.songs";

fn inline_stage(songs: Value, sim_version: u32) -> stella_rain_core::stage::Stage {
    use crate::common::*;
    let weapon = json!({ "inline": { "combo": { "main": node(1), "smash": { "attack": attack() } },
        "window_ticks": 30, "assist_range": 0, "dash_strike_ticks": 30, "songs": songs } });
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
fn a_stage_weapon_naming_songs_needs_version_two_and_loads_at_two() {
    let found = stage_issues(&inline_stage(songs(), 1));
    assert!(
        found
            .iter()
            .any(|(p, m)| p == STAGE_SONGS && m.contains("needs sim_version 2")),
        "{found:?}"
    );
    // At version 2 the stage loads: no guard issue, no version issue.
    stella_rain_core::validate::validate(&inline_stage(songs(), 2)).expect("the stage loads");
}

#[test]
fn rules_at_version_one_refuse_sleep_at_the_whole_key() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let mut rules = pack["rules"].clone();
    rules["stagger_values"]["sleep"] = json!(30);
    let versions = Versions {
        sim_version: 1,
        ..Versions::CURRENT
    };
    let Err(Error::Invalid(issues)) =
        Rules::parse(serde_json::to_vec(&rules).unwrap().as_slice(), versions)
    else {
        panic!("expected a refusal")
    };
    assert!(
        issues
            .iter()
            .any(|i| i.path == "$.stagger_values" && i.message.contains("needs sim_version 2")),
        "{issues:?}"
    );
    assert!(!issues.iter().any(|i| i.path.ends_with(".sleep")));
}

#[test]
fn the_kinds_at_version_one_are_refused_at_the_kinds_list() {
    // Base trees and style kinds are validated at the live version only, so version one is
    // tested where it is validated: the style's `kinds` list.
    for kind in [mark_cap(), spread(), gauge_with(Some(5))] {
        let issues = issues_of(&alone(kind), 1);
        assert!(
            issues
                .iter()
                .any(|(p, m)| p == K0 && m.contains("need sim_version 2")),
            "{issues:?}"
        );
    }
}

// ---- per_song, sleep ----

#[test]
fn per_song_is_held_to_the_bar() {
    let at = format!("{K0}[0]");
    valid(&alone(gauge_with(Some(0))));
    valid(&alone(gauge_with(Some(100))));
    refused_at(
        &alone(gauge_with(Some(101))),
        &format!("{at}.per_song"),
        "max 100",
    );
    // A `max` out of range reads its own issue only.
    let bad = with(gauge_with(Some(5)), "max", json!(10_001));
    let issues = issues_of(&alone(bad), 2);
    assert!(
        issues.iter().any(|(p, _)| p == &format!("{at}.max")),
        "{issues:?}"
    );
    assert!(
        !issues.iter().any(|(p, _)| p.ends_with("per_song")),
        "{issues:?}"
    );
}

fn rules_issues(sleep: u32) -> Vec<(String, String)> {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let mut rules = pack["rules"].clone();
    rules["stagger_values"]["sleep"] = json!(sleep);
    match Rules::parse(
        serde_json::to_vec(&rules).unwrap().as_slice(),
        Versions::CURRENT,
    ) {
        Err(Error::Invalid(issues)) => issues.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        Err(e) => panic!("{e:?}"),
    }
}

#[test]
fn sleep_is_one_to_the_stagger_cap() {
    for sleep in [0, 10_001] {
        let issues = rules_issues(sleep);
        assert!(
            issues.iter().any(|(p, _)| p == "$.stagger_values.sleep"),
            "{sleep}: {issues:?}"
        );
    }
    for sleep in [1, 10_000] {
        assert!(rules_issues(sleep).is_empty(), "{sleep}");
    }
}

// ---- mark_cap ----

#[test]
fn mark_cap_is_bounded() {
    let at = format!("{K0}[0]");
    valid(&alone(mark_cap()));
    for cap in [0, 11] {
        refused_at(&alone(cap_of(cap)), &format!("{at}.cap"), "1 to 10");
    }
    for cap in [1, 10] {
        valid(&alone(cap_of(cap)));
    }
    let eff = |e: Vec<Value>| json!({ "type": "mark_cap", "cap": 5, "effects": e });
    let doom = json!({ "type": "doom", "delay_ticks": 60, "pct": 50 });
    let vs = json!({ "type": "vs_status", "row": "sleep", "pct": 50 });
    let kill = json!({ "type": "kill_marks", "radius": 64, "stacks": 2 });
    refused_at(
        &alone(eff(vec![
            doom.clone(),
            vs.clone(),
            kill.clone(),
            doom.clone(),
        ])),
        &format!("{at}.effects"),
        "0 to 3",
    );
    refused_at(
        &alone(eff(vec![doom.clone(), doom.clone()])),
        &format!("{at}.effects[1]"),
        "already names this effect",
    );
    let e = |i: usize| format!("{at}.effects[{i}]");
    for (v, f, w) in [
        (
            with(doom.clone(), "delay_ticks", json!(0)),
            "delay_ticks",
            "1 to",
        ),
        (
            with(doom.clone(), "delay_ticks", json!(121)),
            "delay_ticks",
            "1 to",
        ),
        (with(doom.clone(), "pct", json!(0)), "pct", "1 to"),
        (with(doom.clone(), "pct", json!(1001)), "pct", "1 to"),
        (with(vs.clone(), "pct", json!(0)), "pct", "1 to"),
        (with(vs.clone(), "pct", json!(1001)), "pct", "1 to"),
        (
            with(vs.clone(), "row", json!("Bad Row")),
            "row",
            "not a valid ID",
        ),
        (with(kill.clone(), "radius", json!(0)), "radius", "1 to"),
        (with(kill.clone(), "radius", json!(129)), "radius", "1 to"),
        (with(kill.clone(), "stacks", json!(0)), "stacks", "1 to"),
        (with(kill.clone(), "stacks", json!(11)), "stacks", "1 to"),
    ] {
        refused_at(&alone(eff(vec![v])), &format!("{}.{f}", e(0)), w);
    }
    parse_error(&alone(eff(vec![json!({ "type": "wail" })])));
    parse_error(&alone(with(mark_cap(), "extra", json!(1))));
    // Two in a level; three levels with the cap never falling.
    refused_at(
        &file_with(vec![cap_of(3), cap_of(3)], None),
        &format!("{K0}[1]"),
        "already names a mark cap",
    );
    valid(&file_with(vec![cap_of(3)], Some(vec![cap_of(4)])));
    refused_at(
        &file_with(vec![cap_of(4)], Some(vec![cap_of(3)])),
        &format!("{U1}[0].cap"),
        "never lower than the earlier level's",
    );
}

#[test]
fn mark_spread_is_bounded_and_needs_a_mark_cap() {
    let at = format!("{K0}[1]");
    let own = |s: Value| file_with(vec![cap_of(3), s], None);
    valid(&own(spread()));
    for (k, v, w) in [
        ("count", 0, "1 to 4"),
        ("count", 5, "1 to 4"),
        ("radius", 0, "1 to"),
        ("radius", 129, "1 to"),
    ] {
        refused_at(&own(with(spread(), k, json!(v))), &format!("{at}.{k}"), w);
    }
    refused_at(&alone(spread()), &format!("{K0}[0]"), "needs a mark_cap");
    // After it in the same level is refused; an earlier level is enough.
    refused_at(
        &file_with(vec![spread(), cap_of(3)], None),
        &format!("{K0}[0]"),
        "needs a mark_cap",
    );
    valid(&file_with(vec![cap_of(3)], Some(vec![spread()])));
    refused_at(
        &file_with(vec![cap_of(3), spread(), spread()], None),
        &format!("{K0}[2]"),
        "already names a mark spread",
    );
    valid(&file_with(vec![cap_of(3), spread()], Some(vec![spread()])));
}

// ---- The pack: the guard and the cross-checks ----

/// The pack with the Giant Recorder's content switched off: no smash row on its tree and no kinds
/// on its styles' levels, so a test that builds its own statuses table does not meet the `mark`
/// and `sleep` rows it names.
fn without_the_recorders_rows(v: &mut Value) {
    for w in v["weapons"]["weapons"].as_array_mut().unwrap() {
        if w["id"] == "giant_recorder" {
            for t in w["trees"].as_array_mut().unwrap() {
                t["weapon"].as_object_mut().unwrap().remove("smash");
            }
        }
    }
    for w in v["expertise"]["weapons"].as_array_mut().unwrap() {
        if w["weapon"] == "giant_recorder" {
            for style in w["styles"].as_array_mut().unwrap() {
                style["effect"] = json!("attack_pct");
                style["amount"] = json!(10);
                style["kinds"] = json!([]);
                for field in ["upgrade_1", "upgrade_2", "capstone"] {
                    let level = &mut style[field][0];
                    level["effect"] = json!("attack_pct");
                    level["amount"] = json!(10);
                    level["kinds"] = json!([]);
                }
            }
        }
    }
}

fn hammer_pack(kinds: Vec<Value>) -> Value {
    let mut v: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    // The eight built-in rows and the Scythe's `infection`: a test pushes the rows it names itself.
    without_the_recorders_rows(&mut v);
    v["statuses"]["rows"].as_array_mut().unwrap().truncate(9);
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

fn pack_error(v: &Value) -> Option<(&'static str, Vec<(String, String)>)> {
    match Pack::from_bytes(&serde_json::to_vec(v).unwrap()) {
        Ok(_) => None,
        Err(PackError::File {
            file,
            error: Error::Invalid(issues),
        }) => Some((
            file,
            issues.into_iter().map(|i| (i.path, i.message)).collect(),
        )),
        Err(e) => panic!("expected a file refusal or a load, got {e:?}"),
    }
}

fn expect_issue(pack: &Value, file: &str, path: &str, message: &str) {
    let (f, issues) = pack_error(pack).expect("the pack is refused");
    assert_eq!(f, file, "{issues:?}");
    assert!(
        issues.iter().any(|(p, m)| p == path && m.contains(message)),
        "{path} {message}: {issues:?}"
    );
}

fn with_songs(mut pack: Value) -> Value {
    let at = pack["weapons"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|x| x["id"] == "giant_hammer")
        .unwrap();
    pack["weapons"]["weapons"][at]["trees"][0]["weapon"]["songs"] = songs();
    pack
}

#[test]
fn the_four_song_names_have_shipped_and_are_listed_once() {
    for tag in [
        "weapon.songs",
        "gauge.per_song",
        "beat.song_ticks",
        "beat.song_below",
        "mark_cap",
        "mark_spread",
    ] {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        assert!(found[0].shipped(), "{tag}");
    }
}

#[test]
fn the_sleep_value_has_shipped_and_is_listed_once() {
    let found: Vec<_> = DormantName::ALL
        .iter()
        .filter(|n| n.tag() == "stagger_values.sleep")
        .collect();
    assert_eq!(found.len(), 1);
    assert!(found[0].shipped());
}

#[test]
fn a_pack_naming_the_sleep_value_loads() {
    let mut pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    pack["rules"]["stagger_values"]["sleep"] = json!(30);
    Pack::from_bytes(&serde_json::to_vec(&pack).unwrap()).expect("the pack loads");
}

#[test]
fn a_pack_naming_the_built_ride_field_loads() {
    // The base tree's `ride` was the next dormant field of the weapons file; its rule has shipped.
    let mut pack = hammer_pack(vec![gauge_with(None)]);
    let at = hammer_at(&pack);
    pack["weapons"]["weapons"][at]["trees"][0]["weapon"]["ride"] = json!({ "ticks": 180,
        "speed_pct": 75, "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 },
        "ends_on": ["stun"] });
    Pack::from_bytes(&serde_json::to_vec(&pack).unwrap()).expect("the pack loads");
}

#[test]
fn the_bundled_pack_loads_with_the_recorder_kinds() {
    Pack::from_bytes(Pack::BUNDLED).expect("the bundled pack loads");
}

#[test]
fn vs_status_names_a_content_row_of_the_statuses_table() {
    let kind = |row: &str| {
        json!({ "type": "mark_cap", "cap": 3, "effects": [
        { "type": "vs_status", "row": row, "pct": 50 } ] })
    };
    for row in ["no_such_row", "burn"] {
        let pack = hammer_pack(vec![kind(row)]);
        let at = hammer_at(&pack);
        expect_issue(
            &pack,
            "expertise",
            &format!("$.weapons[{at}].styles[0].kinds[0].effects[0].row"),
            "not a content row of the statuses table",
        );
    }
}

#[test]
fn song_numbers_need_a_base_tree_that_names_songs() {
    let beat = json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20,
        "effects": [ { "type": "song_ticks", "ticks": 60 }, { "type": "song_below" } ] });
    let stored = json!({ "type": "stored_finisher",
        "step": ["main","main","main","main","main","smash"], "slots": 2, "song_pct": 50 });
    let k = |at: usize, tail: &str| format!("$.weapons[{at}].styles[0].kinds{tail}");
    let cases = [
        (vec![beat.clone()], "[0].effects[0]"),
        (vec![beat.clone()], "[0].effects[1]"),
        (vec![stored.clone()], "[0].song_pct"),
        (vec![gauge_with(Some(5))], "[0].per_song"),
    ];
    for (kinds, tail) in cases {
        let pack = hammer_pack(kinds);
        let at = hammer_at(&pack);
        expect_issue(
            &pack,
            "expertise",
            &k(at, tail),
            "the weapon's base tree names no songs",
        );
    }
}

#[test]
fn with_songs_the_song_numbers_pass_the_cross_check_and_the_pack_loads() {
    let stored = json!({ "type": "stored_finisher",
        "step": ["main","main","main","main","main","smash"], "slots": 2, "song_pct": 50 });
    let pack = with_songs(hammer_pack(vec![stored]));
    assert!(pack_error(&pack).is_none(), "{:?}", pack_error(&pack));
}

/// A base tree naming songs, a style naming a beat with both song effects, a stored finisher
/// with `song_pct` and a gauge with `per_song`: the pack loads.
#[test]
fn a_pack_naming_songs_a_beat_effect_and_a_song_pct_loads() {
    let beat = json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20,
        "effects": [ { "type": "song_ticks", "ticks": 60 }, { "type": "song_below" } ] });
    let stored = json!({ "type": "stored_finisher",
        "step": ["main","main","main","main","main","smash"], "slots": 2, "song_pct": 50 });
    let pack = with_songs(hammer_pack(vec![gauge_with(Some(5)), beat, stored]));
    assert!(pack_error(&pack).is_none(), "{:?}", pack_error(&pack));
}

// ---- Views ----

pub(crate) fn hammer_expertise(kinds: Vec<Value>) -> Expertise {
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
    if kinds.is_empty() {
        // A level with no kinds needs a stat of its own.
        w["styles"][0]["effect"] = json!("attack_pct");
        w["styles"][0]["amount"] = json!(10);
    }
    w["styles"][0]["kinds"] = json!(kinds);
    for field in ["upgrade_1", "upgrade_2", "capstone"] {
        let level = &mut w["styles"][0][field][0];
        level["effect"] = json!("attack_pct");
        level["amount"] = json!(10);
        level["kinds"] = json!([]);
    }
    Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("the expertise")
}

/// The first level's kinds as the snapshot serialises them.
fn view_of(kinds: Vec<Value>) -> Value {
    let snap = crate::style_grants::build(hammer_expertise(kinds)).snapshot();
    let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
    ready["kinds"][0].clone()
}

fn view_text(kinds: Vec<Value>) -> String {
    let snap = crate::style_grants::build(hammer_expertise(kinds)).snapshot();
    let ready = snap.players[0].tree_ready.as_ref().unwrap();
    serde_json::to_string(&ready.kinds[0]).unwrap()
}

#[test]
fn the_views_print_the_new_kinds_with_only_named_fields() {
    let all = view_of(vec![mark_cap(), spread()]);
    assert_eq!(
        all[0],
        json!({ "type": "mark_cap", "cap": 5,
            "doom": { "delay_ticks": 60, "pct": 50 },
            "vs_status": { "row": "sleep", "pct": 50 },
            "kill_marks": { "radius": 64, "stacks": 2 } })
    );
    assert_eq!(
        all[1],
        json!({ "type": "mark_spread", "count": 2, "radius": 48 })
    );
    // Only the named effects show.
    let bare = with(mark_cap(), "effects", json!([]));
    assert_eq!(
        view_of(vec![bare])[0],
        json!({ "type": "mark_cap", "cap": 5 })
    );
    let doom_only = with(
        mark_cap(),
        "effects",
        json!([{ "type": "doom", "delay_ticks": 30, "pct": 80 }]),
    );
    assert_eq!(
        view_of(vec![doom_only])[0],
        json!({ "type": "mark_cap", "cap": 5, "doom": { "delay_ticks": 30, "pct": 80 } })
    );
}

#[test]
fn a_gauge_naming_per_song_shows_the_fill() {
    assert_eq!(
        view_of(vec![gauge_with(Some(5))]),
        json!([{ "fills": [{ "amount": 5, "type": "per_song" }], "max": 100,
            "spend": "full_smash", "type": "gauge" }])
    );
}

#[test]
fn a_level_naming_none_of_them_prints_as_the_base_does() {
    // A gauge with no per_song, and the same gauge with `per_song` 0, print the Base's bytes.
    let base = r#"[{"type":"gauge","max":100,"spend":"full_smash"}]"#;
    assert_eq!(view_text(vec![gauge_with(None)]), base);
    assert_eq!(view_text(vec![gauge_with(Some(0))]), base);
}

// ---- Allocations ----

/// The Hammer run of `style_grants::build` with the weapons and rules files of the run given.
pub(crate) fn engine_with(
    expertise: Expertise,
    weapons: Weapons,
    rules: Rules,
) -> stella_rain_core::engine::Engine {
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
        weapons: Some(weapons),
        rules: Some(rules),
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

/// A tick after load of a run whose base tree names songs, whose rules name `sleep` and whose
/// style names the new kinds allocates and frees as the same run naming none on every tick, and
/// an idle tick nothing (T1b): no fold is read per tick.
#[test]
fn a_run_naming_the_second_recorder_set_allocates_as_one_naming_none() {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let rules_with = |sleep: Option<u32>| {
        let mut r = pack["rules"].clone();
        if let Some(s) = sleep {
            r["stagger_values"]["sleep"] = json!(s);
        }
        Rules::parse(r.to_string().as_bytes(), Versions::CURRENT).expect("the rules")
    };
    let weapons_of = |songs: Option<Value>| {
        Weapons::parse(
            weapons_with(songs).to_string().as_bytes(),
            Versions::CURRENT,
        )
        .expect("the weapons")
    };
    let run = |kinds: Vec<Value>, songs: Option<Value>, sleep: Option<u32>| {
        let mut e = engine_with(
            hammer_expertise(kinds),
            weapons_of(songs),
            rules_with(sleep),
        );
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
    let (none_seen, none_hashes) = run(vec![gauge_with(None)], None, None);
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let named = run(
        vec![gauge_with(Some(5)), mark_cap(), spread()],
        Some(songs()),
        Some(30),
    );
    assert_eq!(named.1, none_hashes, "the same hash every tick");
    assert_eq!(named.0, none_seen, "the same allocations every tick");
    let idle = &named.0[named.0.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
}

// ---- Guard and view gaps ----

/// A gauge's `per_ram_hit` is still refused by the style guard at the field, with the exact
/// message (the ride is unbuilt).
#[test]
fn a_gauge_naming_per_ram_hit_is_refused_by_the_style_guard_at_the_field() {
    let mut g = gauge_with(None);
    g["per_ram_hit"] = json!(5);
    let kind: StyleKind = serde_json::from_value(g).expect("a gauge");
    assert_eq!(
        DormantName::located(&kind),
        vec![(DormantName::GaugePerRamHit, ".per_ram_hit".to_owned())]
    );
    assert_eq!(
        DormantName::GaugePerRamHit.message(),
        "the field per_ram_hit is not built yet"
    );
    assert_eq!(DormantName::GaugePerRamHit.tag(), "gauge.per_ram_hit");
    // A gauge that names no per_ram_hit is not held by it, and per_song ships.
    let plain: StyleKind = serde_json::from_value(gauge_with(Some(5))).expect("a gauge");
    assert!(DormantName::located(&plain).is_empty());
}

/// A level that names no kinds at all prints the Base's bytes: an empty list.
#[test]
fn a_level_with_no_kinds_prints_as_the_base_does() {
    assert_eq!(view_text(vec![]), "[]");
    assert_eq!(view_of(vec![]), json!([]));
}

// ---- The shipped marks ----

fn with_rows(mut pack: Value, mark: bool) -> Value {
    without_the_recorders_rows(&mut pack);
    let rows = pack["statuses"]["rows"].as_array_mut().unwrap();
    rows.truncate(9);
    let all = json!(["regular", "elite", "boss"]);
    if mark {
        rows.push(
            json!({ "id": "mark", "targets": all, "stack_cap": 3, "ticks": 300,
            "detonate": { "by": "smash_hit", "pct_per_stack": 20, "boss_pct": 100 },
            "on_death": { "spread": { "count": 2, "radius": 48, "stacks": "carry" } } }),
        );
    }
    rows.push(
        json!({ "id": "sleep", "targets": ["regular"], "stack_cap": 1, "ticks": 180,
        "control": { "type": "sleep", "breaks_on_hit": true } }),
    );
    pack
}

#[test]
fn a_pack_naming_the_marks_loads_with_or_without_a_detonate_row() {
    for mark in [true, false] {
        let pack = with_rows(hammer_pack(vec![mark_cap(), spread()]), mark);
        Pack::from_bytes(&serde_json::to_vec(&pack).unwrap())
            .unwrap_or_else(|e| panic!("mark row {mark}: {e:?}"));
    }
    // The missing-row check waits for the content that adds the row.
    let alone = with_rows(hammer_pack(vec![cap_of(5)]), true);
    Pack::from_bytes(&serde_json::to_vec(&alone).unwrap()).expect("mark_cap alone loads");
}

#[test]
fn the_marks_still_refuse_a_vs_status_row_the_table_lacks() {
    let pack = hammer_pack(vec![mark_cap(), spread()]);
    let at = hammer_at(&pack);
    // No `sleep` row in the bundled table: the effect's row is refused at its path.
    expect_issue(
        &pack,
        "expertise",
        &format!("$.weapons[{at}].styles[0].kinds[0].effects[1].row"),
        "not a content row of the statuses table",
    );
    // A built-in row is no better.
    let kind = json!({ "type": "mark_cap", "cap": 3, "effects": [
        { "type": "vs_status", "row": "burn", "pct": 50 } ] });
    let pack = with_rows(hammer_pack(vec![kind]), true);
    expect_issue(
        &pack,
        "expertise",
        &format!("$.weapons[{at}].styles[0].kinds[0].effects[0].row"),
        "not a content row of the statuses table",
    );
}

#[test]
fn the_rules_name_none_of_the_mark_keys() {
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let keys: Vec<&String> = pack["rules"]
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with("mark_"))
        .collect();
    assert!(keys.is_empty(), "{keys:?}");
    for key in [
        "mark_max_stacks",
        "mark_ticks",
        "mark_burst_pct",
        "mark_boss_pct",
    ] {
        let mut pack = pack.clone();
        pack["rules"][key] = json!(5);
        assert!(
            Pack::from_bytes(&serde_json::to_vec(&pack).unwrap()).is_err(),
            "{key} is an unknown field"
        );
    }
}
