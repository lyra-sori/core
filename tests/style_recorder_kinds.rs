//! The Recorder's dormant tempo kinds (ADR-SIM-9 points 3 to 7, ADR-SVC-1, ADR-CONT-1): the style
//! kinds `beat`, `accent` and `stored_finisher` and the tempo effect `on_beat_only`. These tests
//! pin their bounds and once-per rules, the pack guard that refuses them until their rule ships,
//! the pack's step cross-check and the views. Test code only: the numbers are test values.

use serde_json::{Value, json};
use stella_rain_core::expertise::{DormantName, Expertise};
use stella_rain_core::pack::{Pack, PackError};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

const K0: &str = "$.weapons[0].styles[0].kinds";
const U1: &str = "$.weapons[0].styles[0].upgrade_1[0].kinds";

fn beat() -> Value {
    json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20,
        "effects": [ { "type": "song_ticks", "ticks": 60 }, { "type": "song_below" } ] })
}

/// A beat that names no song effect: the pack's songs cross-check leaves it to the guard.
fn beat_plain() -> Value {
    with(beat(), "effects", json!([]))
}

fn accent() -> Value {
    json!({ "type": "accent", "every": 4, "counts": "on_beat", "range_pct": 60,
        "stagger_pct": 100,
        "effects": [ { "type": "spin", "radius_px": 48, "damage_pct": 50,
            "damage_type": "strike" } ] })
}

fn tempo(effects: Vec<Value>) -> Value {
    json!({ "type": "combo_tempo_pct", "max_stacks": 3, "effects": effects })
}

fn stored() -> Value {
    json!({ "type": "stored_finisher",
        "step": ["main","main","main","main","main","smash"], "slots": 2,
        "counter_lull": true, "song_pct": 50, "with_full_gauge": true })
}

/// A stored finisher naming neither unbuilt field nor a song.
fn stored_bare() -> Value {
    json!({ "type": "stored_finisher",
        "step": ["main","main","main","main","main","smash"], "slots": 2 })
}

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn with(mut v: Value, key: &str, value: Value) -> Value {
    v[key] = value;
    v
}

fn without(mut v: Value, key: &str) -> Value {
    v.as_object_mut().unwrap().remove(key);
    v
}

fn parse_at(v: &Value, sim_version: u32) -> Result<Expertise, Error> {
    let versions = Versions {
        sim_version,
        ..Versions::CURRENT
    };
    Expertise::parse(v.to_string().as_bytes(), versions)
}

/// The expertise file with the first style naming `own`, and its upgrade_1 level naming `later`.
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

fn beat_with(period: u32, window: u32, snap: u32) -> Value {
    json!({ "type": "beat", "period_ticks": period, "window_ticks": window,
        "snap_ticks": snap, "on_beat_pct": 20, "effects": [] })
}

#[test]
fn the_kinds_round_trip() {
    for kind in [
        beat(),
        accent(),
        stored(),
        tempo(vec![
            json!({ "type": "speed_pct", "pct": 5 }),
            json!({ "type": "on_beat_only" }),
        ]),
    ] {
        let k: stella_rain_core::expertise::StyleKind =
            serde_json::from_value(kind.clone()).expect("parses");
        assert_eq!(serde_json::to_value(&k).unwrap(), kind);
    }
    // Unset optionals are absent.
    for (kind, keys) in [
        (
            without(without(accent(), "range_pct"), "stagger_pct"),
            vec!["range_pct", "stagger_pct"],
        ),
        (
            without(
                without(without(stored(), "counter_lull"), "song_pct"),
                "with_full_gauge",
            ),
            vec!["counter_lull", "song_pct", "with_full_gauge"],
        ),
    ] {
        let k: stella_rain_core::expertise::StyleKind =
            serde_json::from_value(kind).expect("parses");
        let out = serde_json::to_value(&k).unwrap();
        for key in keys {
            assert!(out.get(key).is_none(), "{key} serialised: {out}");
        }
    }
}

#[test]
fn the_schema_names_the_bounds() {
    let schema = serde_json::to_value(schemars::schema_for!(
        stella_rain_core::expertise::StyleKind
    ))
    .unwrap();
    let kinds = schema["oneOf"].as_array().unwrap();
    let kind = |tag: &str| {
        kinds
            .iter()
            .find(|k| k["properties"]["type"]["const"] == tag)
            .unwrap_or_else(|| panic!("no kind {tag}"))
            .clone()
    };
    let max = |v: &Value| v["maximum"].as_u64().unwrap();
    let beat = kind("beat");
    assert_eq!(max(&beat["properties"]["period_ticks"]), 120);
    assert_eq!(max(&beat["properties"]["on_beat_pct"]), 1000);
    assert_eq!(max(&kind("accent")["properties"]["every"]), 8);
    assert_eq!(max(&kind("stored_finisher")["properties"]["slots"]), 2);
    let effects = serde_json::to_value(schemars::schema_for!(
        stella_rain_core::expertise::BeatEffect
    ))
    .unwrap();
    let song = effects["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["properties"]["type"]["const"] == "song_ticks")
        .expect("the song_ticks effect");
    assert_eq!(max(&song["properties"]["ticks"]), 3600);
}

#[test]
fn beat_is_bounded() {
    let at = format!("{K0}[0]");
    for period in [2, 121] {
        refused_at(
            &alone(beat_with(period, 1, 0)),
            &format!("{at}.period_ticks"),
            "3 to 120",
        );
    }
    valid(&alone(beat_with(3, 1, 0)));
    valid(&alone(beat_with(120, 1, 0)));
    refused_at(
        &alone(beat_with(30, 0, 0)),
        &format!("{at}.window_ticks"),
        "1 to",
    );
    refused_at(
        &alone(beat_with(30, 15, 0)),
        &format!("{at}.window_ticks"),
        "below half the period",
    );
    valid(&alone(beat_with(30, 14, 0)));
    refused_at(
        &alone(beat_with(30, 4, 15)),
        &format!("{at}.snap_ticks"),
        "below half the period",
    );
    valid(&alone(beat_with(30, 14, 14)));
    for pct in [0, 1001] {
        refused_at(
            &alone(with(beat(), "on_beat_pct", json!(pct))),
            &format!("{at}.on_beat_pct"),
            "1 to 1000",
        );
    }
    for ticks in [0, 3601] {
        refused_at(
            &alone(with(
                beat(),
                "effects",
                json!([{ "type": "song_ticks", "ticks": ticks }]),
            )),
            &format!("{at}.effects[0].ticks"),
            "1 to 3600",
        );
    }
    refused_at(
        &alone(with(
            beat(),
            "effects",
            json!([{ "type": "song_below" }, { "type": "song_below" }]),
        )),
        &format!("{at}.effects[1]"),
        "already names this effect",
    );
    refused_at(
        &alone(with(
            beat(),
            "effects",
            json!([
            { "type": "song_ticks", "ticks": 1 }, { "type": "song_below" },
            { "type": "song_below" }]),
        )),
        &format!("{at}.effects"),
        "0 to 2",
    );
    parse_error(&alone(with(beat(), "effects", json!([{ "type": "nope" }]))));
    parse_error(&alone(with(beat(), "extra", json!(1))));
    let mut two = file_with(vec![beat(), beat()], None);
    two["weapons"][0]["styles"][0]["kinds"][1]["period_ticks"] = json!(24);
    refused_at(&two, &format!("{K0}[1]"), "already names a beat");
    // sim_version 1 refuses any kind.
    let issues = issues_of(&alone(beat()), 1);
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("kinds need sim_version 2"))
    );
    // A beat at three levels is accepted, each level validating alone.
    let mut file = file_with(
        vec![beat()],
        Some(vec![with(beat(), "period_ticks", json!(24))]),
    );
    file["weapons"][0]["styles"][0]["upgrade_2"][0]["effect"] = json!("none");
    file["weapons"][0]["styles"][0]["upgrade_2"][0]
        .as_object_mut()
        .unwrap()
        .remove("amount");
    file["weapons"][0]["styles"][0]["upgrade_2"][0]["kinds"] =
        json!([with(beat(), "period_ticks", json!(20))]);
    valid(&file);
    // A level names it once more only in a different level: twice in one is refused (above).
}

#[test]
fn accent_is_bounded_and_needs_a_beat() {
    let at = format!("{K0}[1]");
    let with_beat = |a: Value| file_with(vec![beat(), a], None);
    valid(&with_beat(accent()));
    for every in [1, 9] {
        refused_at(
            &with_beat(with(accent(), "every", json!(every))),
            &format!("{at}.every"),
            "2 to 8",
        );
    }
    for every in [2, 8] {
        valid(&with_beat(with(accent(), "every", json!(every))));
    }
    parse_error(&with_beat(with(accent(), "counts", json!("always"))));
    refused_at(
        &with_beat(with(accent(), "range_pct", json!(u32::MAX))),
        &format!("{at}.range_pct"),
        "0 to",
    );
    refused_at(
        &with_beat(with(accent(), "stagger_pct", json!(1001))),
        &format!("{at}.stagger_pct"),
        "0 to 1000",
    );
    let spin = |radius: u32, pct: u32| {
        with_beat(with(
            accent(),
            "effects",
            json!([{ "type": "spin", "radius_px": radius,
            "damage_pct": pct, "damage_type": "strike" }]),
        ))
    };
    refused_at(&spin(0, 50), &format!("{at}.effects[0].radius_px"), "1 to");
    refused_at(
        &spin(100_000, 50),
        &format!("{at}.effects[0].radius_px"),
        "1 to",
    );
    refused_at(
        &spin(48, 0),
        &format!("{at}.effects[0].damage_pct"),
        "1 to 1000",
    );
    refused_at(
        &spin(48, 1001),
        &format!("{at}.effects[0].damage_pct"),
        "1 to 1000",
    );
    parse_error(&with_beat(with(
        accent(),
        "effects",
        json!([{ "type": "spin",
        "radius_px": 48, "damage_pct": 50, "damage_type": "nope" }]),
    )));
    // Needs a beat at or before its level.
    refused_at(&alone(accent()), &format!("{K0}[0]"), "needs a beat");
    refused_at(
        &file_with(vec![accent(), beat()], None),
        &format!("{K0}[0]"),
        "needs a beat",
    );
    valid(&file_with(vec![beat()], Some(vec![accent()])));
    refused_at(
        &file_with(vec![], Some(vec![accent()])),
        &format!("{U1}[0]"),
        "needs a beat",
    );
}

#[test]
fn on_beat_only_joins_the_tempo_effects_and_never_panics() {
    let speed = json!({ "type": "speed_pct", "pct": 5 });
    let only = json!({ "type": "on_beat_only" });
    valid(&file_with(
        vec![beat(), tempo(vec![speed.clone(), only.clone()])],
        None,
    ));
    refused_at(
        &file_with(vec![tempo(vec![speed.clone(), only.clone()])], None),
        &format!("{K0}[0].effects[1]"),
        "needs a beat",
    );
    refused_at(
        &file_with(
            vec![
                beat(),
                tempo(vec![speed.clone(), only.clone(), only.clone()]),
            ],
            None,
        ),
        &format!("{K0}[1].effects[2]"),
        "already names this effect",
    );
    let five = [
        speed.clone(),
        json!({ "type": "keep_on_smash" }),
        json!({ "type": "super_armour_at_full" }),
        json!({ "type": "range_pct_at_full", "pct": 10 }),
        json!({ "type": "carry_at_full" }),
    ];
    let mut six = five.to_vec();
    six.push(only.clone());
    let issues = issues_of(&file_with(vec![beat(), tempo(six)], None), 2);
    assert_eq!(
        issues,
        [(
            format!("{K0}[1].effects"),
            "1 to 5 effects (found 6)".to_string()
        )],
        "only the length is refused"
    );
    let mut four = five[..4].to_vec();
    four.push(only);
    valid(&file_with(vec![beat(), tempo(four)], None));
}

#[test]
fn stored_finisher_is_bounded() {
    let at = format!("{K0}[0]");
    let plain = |step: Value| json!({ "type": "stored_finisher", "step": step, "slots": 2 });
    valid(&file_with(vec![plain(json!(["main", "smash"]))], None));
    refused_at(
        &alone(plain(json!("smashes"))),
        &format!("{at}.step"),
        "names one path",
    );
    refused_at(
        &alone(plain(json!(["smash"]))),
        &format!("{at}.step"),
        "2 to",
    );
    refused_at(
        &alone(plain(json!([
            "main", "main", "main", "main", "main", "main", "smash"
        ]))),
        &format!("{at}.step"),
        "2 to",
    );
    refused_at(
        &alone(plain(json!(["main", "main"]))),
        &format!("{at}.step"),
        "stores a smash path",
    );
    for slots in [0, 3] {
        refused_at(
            &alone(with(plain(json!(["main", "smash"])), "slots", json!(slots))),
            &format!("{at}.slots"),
            "1 to 2",
        );
    }
    for pct in [0, 1001] {
        refused_at(
            &alone(with(
                plain(json!(["main", "smash"])),
                "song_pct",
                json!(pct),
            )),
            &format!("{at}.song_pct"),
            "1 to 1000",
        );
    }
    // with_full_gauge needs a gauge at or before its level.
    let full = with(
        plain(json!(["main", "smash"])),
        "with_full_gauge",
        json!(true),
    );
    refused_at(
        &alone(full.clone()),
        &format!("{at}.with_full_gauge"),
        "gauge",
    );
    valid(&file_with(vec![gauge(), full], None));
    // A later level states the same step, slots no lower.
    let first = plain(json!(["main", "smash"]));
    refused_at(
        &file_with(
            vec![first.clone()],
            Some(vec![plain(json!(["main", "main", "smash"]))]),
        ),
        &format!("{U1}[0].step"),
        "the path's stored step",
    );
    refused_at(
        &file_with(
            vec![first.clone()],
            Some(vec![with(first.clone(), "slots", json!(1))]),
        ),
        &format!("{U1}[0].slots"),
        "never lower",
    );
    valid(&file_with(
        vec![with(first.clone(), "slots", json!(1))],
        Some(vec![with(
            with(first.clone(), "slots", json!(2)),
            "song_pct",
            json!(50),
        )]),
    ));
    refused_at(
        &file_with(vec![first.clone(), first], None),
        &format!("{K0}[1]"),
        "already names a stored finisher",
    );
}

// ---- The pack check ----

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

fn hammer_at(pack: &Value) -> usize {
    pack["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .position(|w| w["weapon"] == "giant_hammer")
        .unwrap()
}

#[test]
fn the_beat_names_the_spin_and_the_song_names_ship() {
    for (tag, ships) in [
        ("beat", true),
        ("accent", true),
        ("combo_tempo_pct.on_beat_only", true),
        ("stored_finisher", true),
        ("stored_finisher.counter_lull", true),
        ("stored_finisher.with_full_gauge", true),
        ("beat.song_ticks", true),
        ("beat.song_below", true),
        ("accent.spin", true),
    ] {
        let found: Vec<_> = DormantName::ALL.iter().filter(|n| n.tag() == tag).collect();
        assert_eq!(found.len(), 1, "{tag}");
        assert_eq!(
            found[0].shipped(),
            ships,
            "{tag}: flip this when its rule ships"
        );
    }
}

#[test]
fn a_pack_naming_an_unbuilt_effect_or_kind_is_refused_at_its_path() {
    let cases = [
        // A song effect is refused at its own path: first by the songs cross-check (the base
        // tree names no songs), and the guard's own names are asserted below.
        (vec![beat()], "[0].effects[0]", "names no songs"),
        (vec![beat()], "[0].effects[1]", "names no songs"),
    ];
    for (kinds, tail, message) in cases {
        let pack = hammer_pack(kinds);
        let at = hammer_at(&pack);
        let path = format!("$.weapons[{at}].styles[0].kinds{tail}");
        let issues = pack_issues(&pack);
        assert!(
            issues
                .iter()
                .any(|(p, m)| *p == path && m.contains(message)),
            "{path} {message}: {issues:?}"
        );
    }
}

/// A stored finisher naming the two flags as asked, and no song.
fn stored_with(lull: bool, full_gauge: bool) -> Value {
    let mut k = stored_bare();
    if lull {
        k["counter_lull"] = json!(true);
    }
    if full_gauge {
        k["with_full_gauge"] = json!(true);
    }
    k
}

/// The pack with a sleep row at the end of its statuses table.
fn with_sleep_row(mut pack: Value) -> Value {
    without_the_recorders_rows(&mut pack);
    pack["statuses"]["rows"].as_array_mut().unwrap().truncate(9);
    pack["statuses"]["rows"].as_array_mut().unwrap().push(
        json!({ "id": "sleep", "targets": ["regular"], "stack_cap": 1, "ticks": 180,
            "control": { "type": "sleep", "breaks_on_hit": true } }),
    );
    pack
}

/// P1 to P4: `counter_lull` needs a sleep row in the statuses table; `with_full_gauge` ships
/// with its gauge check alone.
#[test]
fn counter_lull_needs_a_sleep_row_and_with_full_gauge_loads() {
    let path = |pack: &Value, tail: &str| {
        format!("$.weapons[{}].styles[0].kinds[1]{tail}", hammer_at(pack))
    };
    // P1: no sleep row, refused at the field.
    let pack = hammer_pack(vec![gauge(), stored_with(true, false)]);
    let issues = pack_issues(&pack);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].0, path(&pack, ".counter_lull"));
    assert!(issues[0].1.contains("needs a sleep row"), "{}", issues[0].1);
    // P2: the same pack with a sleep row loads.
    assert_eq!(pack_issues(&with_sleep_row(pack)), vec![]);
    // P3: `with_full_gauge` with a gauge loads (it was refused as not built yet).
    let pack = hammer_pack(vec![gauge(), stored_with(false, true)]);
    assert_eq!(pack_issues(&pack), vec![]);
    // P4: both and no sleep row: only the lull is refused.
    let pack = hammer_pack(vec![gauge(), stored_with(true, true)]);
    let issues = pack_issues(&pack);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].0, path(&pack, ".counter_lull"));
    assert_eq!(pack_issues(&with_sleep_row(pack)), vec![]);
}

/// The guard names no song effect any more, nor the spin: they ship.
#[test]
fn the_guard_names_no_song_effect_now_they_ship() {
    let kind = |v: Value| -> stella_rain_core::expertise::StyleKind {
        serde_json::from_value(v).expect("a style kind")
    };
    let located = |v: Value| -> Vec<(DormantName, String)> { DormantName::located(&kind(v)) };
    assert!(located(beat()).is_empty(), "the song effects ship");
    assert!(located(accent()).is_empty(), "the spin ships");
    assert_eq!(DormantName::ALL.len(), 43);
    assert!(located(stored()).is_empty(), "both fields ship");
    assert!(located(stored_bare()).is_empty(), "the kind ships");
    assert!(located(beat_plain()).is_empty());
    assert!(located(with(accent(), "effects", json!([]))).is_empty());
    assert!(
        located(tempo(vec![json!({ "type": "on_beat_only" })])).is_empty(),
        "on_beat_only ships"
    );
}

/// G2: a pack whose accent names the spin loads at `sim_version` 2 in a style level and is
/// refused at `sim_version` 1; the ranges and a second spin are refused.
#[test]
fn a_pack_naming_the_spin_loads_at_sim_version_2() {
    let issues = pack_issues(&hammer_pack(vec![beat_plain(), accent()]));
    assert!(issues.is_empty(), "{issues:?}");
    let issues = issues_of(&file_with(vec![beat_plain(), accent()], None), 1);
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("kinds need sim_version 2")),
        "{issues:?}"
    );
    let twice = with(
        accent(),
        "effects",
        json!([
            { "type": "spin", "radius_px": 48, "damage_pct": 50, "damage_type": "strike" },
            { "type": "spin", "radius_px": 40, "damage_pct": 40, "damage_type": "strike" }
        ]),
    );
    let issues = pack_issues(&hammer_pack(vec![beat_plain(), twice]));
    assert!(
        issues
            .iter()
            .any(|(p, m)| p.ends_with(".effects") && m.contains("0 to 1 effects (found 2)")),
        "{issues:?}"
    );
}

#[test]
fn a_beat_an_accent_and_on_beat_only_load_when_they_name_no_song_or_spin() {
    let plain_beat = beat_plain();
    let plain_accent = with(accent(), "effects", json!([]));
    for kinds in [
        vec![plain_beat.clone()],
        vec![plain_beat.clone(), plain_accent],
        vec![
            plain_beat,
            tempo(vec![
                json!({ "type": "speed_pct", "pct": 5 }),
                json!({ "type": "on_beat_only" }),
            ]),
        ],
    ] {
        let issues = pack_issues(&hammer_pack(kinds));
        assert!(issues.is_empty(), "{issues:?}");
    }
}

/// A plain stored finisher loads at `sim_version` 2 on a step the base tree has, and
/// `sim_version` 1 still refuses it.
#[test]
fn a_plain_stored_finisher_loads_and_sim_version_1_refuses_it() {
    let issues = pack_issues(&hammer_pack(vec![stored_bare()]));
    assert!(issues.is_empty(), "{issues:?}");
    valid(&alone(stored_bare()));
    let issues = issues_of(&alone(stored_bare()), 1);
    assert!(
        issues
            .iter()
            .any(|(_, m)| m.contains("kinds need sim_version 2")),
        "{issues:?}"
    );
}

#[test]
fn the_bundled_pack_loads_with_the_recorder_kinds() {
    Pack::from_bytes(Pack::BUNDLED).expect("the bundled pack loads");
}

#[test]
fn a_stored_step_must_reach_a_step_of_the_base_tree() {
    // The Hammer's tree holds AAAAAB; a path off the tree is refused at `.step`.
    let off = json!({ "type": "stored_finisher", "step": ["smash", "main", "smash"], "slots": 1 });
    let pack = hammer_pack(vec![off]);
    let at = hammer_at(&pack);
    let issues = pack_issues(&pack);
    assert!(
        issues.iter().any(
            |(p, m)| *p == format!("$.weapons[{at}].styles[0].kinds[0].step")
                && m.contains("no such step in the weapon's base tree")
        ),
        "{issues:?}"
    );
    let on = json!({ "type": "stored_finisher",
        "step": ["main","main","main","main","main","smash"], "slots": 1 });
    let issues = pack_issues(&hammer_pack(vec![on]));
    assert!(
        !issues.iter().any(|(_, m)| m.contains("no such step")),
        "{issues:?}"
    );
}

// ---- The views ----

fn hammer_expertise(kinds: Vec<Value>) -> Expertise {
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
    w["styles"][0]["kinds"] = json!(kinds);
    for field in ["upgrade_1", "upgrade_2", "capstone"] {
        let level = &mut w["styles"][0][field][0];
        level["effect"] = json!("attack_pct");
        level["amount"] = json!(10);
        level["kinds"] = json!([]);
    }
    Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("the expertise")
}

fn view_of(kinds: Vec<Value>) -> Value {
    let snap = crate::style_grants::build(hammer_expertise(kinds)).snapshot();
    let ready = serde_json::to_value(snap.players[0].tree_ready.as_ref().unwrap()).unwrap();
    ready["kinds"][0].clone()
}

/// The first level's kinds as the view struct serialises them, text and key order as printed.
fn view_text(kinds: Vec<Value>) -> String {
    let snap = crate::style_grants::build(hammer_expertise(kinds)).snapshot();
    let ready = snap.players[0].tree_ready.as_ref().unwrap();
    serde_json::to_string(&ready.kinds[0]).unwrap()
}

/// The view of the second kind of a style that names `first` then `kind`.
fn second_view(first: Value, kind: Value) -> Value {
    view_of(vec![first, kind])[1].clone()
}

#[test]
fn the_views_print_the_new_kinds_with_only_named_fields() {
    assert_eq!(
        view_of(vec![beat()])[0],
        json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
            "on_beat_pct": 20, "song_ticks": 60, "song_below": true })
    );
    assert_eq!(
        view_of(vec![with(beat(), "effects", json!([]))])[0],
        json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
            "on_beat_pct": 20 })
    );
    assert_eq!(
        second_view(beat(), accent()),
        json!({ "type": "accent", "every": 4, "range_pct": 60, "stagger_pct": 100,
            "spin": { "radius_px": 48, "damage_pct": 50, "damage_type": "strike" } })
    );
    let bare = without(
        without(with(accent(), "effects", json!([])), "range_pct"),
        "stagger_pct",
    );
    assert_eq!(
        second_view(beat(), bare),
        json!({ "type": "accent", "every": 4 })
    );
    assert_eq!(
        second_view(gauge(), stored()),
        json!({ "type": "stored_finisher",
            "step": ["main","main","main","main","main","smash"], "slots": 2,
            "counter_lull": true, "song_pct": 50, "with_full_gauge": true })
    );
    let named = tempo(vec![
        json!({ "type": "speed_pct", "pct": 5 }),
        json!({ "type": "on_beat_only" }),
    ]);
    assert_eq!(second_view(beat(), named)["on_beat_only"], true);
    // A level naming none of the new things prints the Base's JSON byte for byte (no new key, the
    // old key order).
    assert_eq!(
        view_text(vec![tempo(vec![json!({ "type": "speed_pct", "pct": 5 })])]),
        r#"[{"type":"combo_tempo_pct","max_stacks":3,"pct_per_stack":5,"armour_at_full":false,"range_pct_at_full":0,"carry_at_full":false}]"#
    );
    // A tempo that does not name it keeps its old JSON: no new key.
    let plain = view_of(vec![tempo(vec![json!({ "type": "speed_pct", "pct": 5 })])]);
    assert!(plain[0].get("on_beat_only").is_none(), "{plain}");
}

/// A tick after load allocates and frees what it did without the new kinds, and an idle tick
/// nothing (T1b): the beat and the stored finisher are read but allocate nothing, and the stored
/// finisher's store and release each run in the script. The kinds are built without the pack check; the style is picked as a player would (`TreePick`), then a script presses and idles.
#[test]
fn a_style_naming_the_recorder_kinds_allocates_as_one_naming_none() {
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let run = |kinds: Vec<Value>| {
        let mut e = crate::style_grants::build(hammer_expertise(kinds));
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
        // A lone B from neutral: a plain smash for a style without the stored finisher, the
        // release of the AB its presses above stored for one with it.
        for _ in 0..80 {
            tick(&mut e, Input::default());
        }
        tick(
            &mut e,
            Input {
                smash: true,
                ..Input::default()
            },
        );
        for _ in 0..40 {
            tick(&mut e, Input::default());
        }
        for _ in 0..120 {
            tick(&mut e, Input::default());
        }
        (seen, hashes)
    };
    let speed = tempo(vec![json!({ "type": "speed_pct", "pct": 5 })]);
    let (none_seen, none_hashes) = run(vec![gauge(), speed.clone()]);
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    // A level names at most four kinds: two styles split the new ones.
    let with_beat = vec![
        gauge(),
        beat(),
        accent(),
        tempo(vec![
            json!({ "type": "speed_pct", "pct": 5 }),
            json!({ "type": "on_beat_only" }),
        ]),
    ];
    // The stored finisher is read: AB stored at the script's finishing press (no gauge, so no
    // spend), released by the lone B. Its world hashes differently, yet allocates alike.
    let (plain_seen, plain_hashes) = run(vec![speed.clone()]);
    let ab = json!({ "type": "stored_finisher", "step": ["main", "smash"], "slots": 2 });
    let named = run(vec![speed, ab]);
    assert_ne!(
        named.1, plain_hashes,
        "the stored world is not the plain one"
    );
    assert_eq!(named.0, plain_seen, "the same allocations every tick");
    let idle = &named.0[named.0.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
    // The beat is read: its world hashes differently (the anchor is set at the pick), yet every
    // tick allocates what the world naming none does and an idle tick allocates nothing.
    let named = run(with_beat);
    assert_ne!(named.1, none_hashes, "the beat world is not the plain one");
    assert_eq!(named.0, none_seen, "the same allocations every tick");
    let idle = &named.0[named.0.len() - 120..];
    assert!(
        idle.iter().all(|c| c == zero),
        "an idle tick allocates nothing: {:?}",
        idle.iter().find(|c| *c != zero)
    );
}

/// A release of the stored `AAAAAB` allocates nothing on its own (T1b): the six presses store the
/// path (the snapshot shows one slot), the combo runs out, and the tick of a lone B from neutral
/// plays the stored smash at depth 6 with no `Main` step, empties the slot, and allocates and frees
/// nothing (as an idle tick of the same world, the one before it).
#[test]
fn the_release_of_a_stored_aaaaab_allocates_nothing() {
    use stella_rain_core::event::{DomainEvent, Press};
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::{EquipAction, Input};
    let mut e = crate::style_grants::build(hammer_expertise(vec![stored_bare()]));
    e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
        .expect("a pick");
    let held = |e: &stella_rain_core::engine::Engine| e.snapshot().players[0].stored;
    let step = |e: &mut stella_rain_core::engine::Engine, input: Input| {
        crate::alloc::counted3(|| {
            e.step(&[input, Input::default(), Input::default()]);
        })
    };
    for _ in 0..80 {
        step(&mut e, Input::default());
    }
    assert_eq!(held(&e), 0);
    for _ in 0..5 {
        step(
            &mut e,
            Input {
                main: true,
                ..Input::default()
            },
        );
        for _ in 0..30 {
            step(&mut e, Input::default());
        }
    }
    step(
        &mut e,
        Input {
            smash: true,
            ..Input::default()
        },
    );
    assert_eq!(held(&e), 1, "the finishing press stored the path");
    // The combo runs out: no window left, back at the root.
    for _ in 0..300 {
        step(&mut e, Input::default());
    }
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let idle = step(&mut e, Input::default());
    assert_eq!(format!("{idle:?}"), zero, "an idle tick");
    assert_eq!(held(&e), 1, "the slot waits");
    let release = step(
        &mut e,
        Input {
            smash: true,
            ..Input::default()
        },
    );
    let steps: Vec<_> = e
        .events()
        .iter()
        .filter_map(|ev| match ev {
            DomainEvent::ComboStep { press, depth } => Some((*press, *depth)),
            _ => None,
        })
        .collect();
    assert_eq!(steps, [(Press::Smash, 6)], "the release tick ran");
    assert_eq!(held(&e), 0, "and emptied the slot");
    assert_eq!(format!("{release:?}"), zero, "the release tick");
}
