//! The Giant Recorder in the bundled pack: its registry entry, its plain base tree at the attack
//! speed retune's x1.5 tempo with the `sleep` smash and the three songs, its three styles, the
//! `mark` and `sleep` rows, the rules key the lull reads, the Star Chart rows, the text of its IDs
//! and the two timing constraints of the full-gauge soundwave (ADR-CONT-1, ADR-CONT-2,
//! ADR-SIM-9). Every test reads the bundled content.

use crate::common;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use stella_rain_core::engine::{Engine, Outcome};
use stella_rain_core::expertise::{DormantName, Expertise};
use stella_rain_core::input::Input;
use stella_rain_core::pack::{self, Pack};
use stella_rain_core::registry::{ENTRIES, Kind, find};
use stella_rain_core::run_setup::RunSetup;
use stella_rain_core::statuses::Statuses;
use stella_rain_core::text::{TextSet, TextTable};

const WEAPON: &str = "giant_recorder";
const STYLES: [&str; 3] = ["stocked_song", "beat", "doom_notes"];

fn bundled(name: &str) -> Value {
    serde_json::from_slice(common::bundled_file(name)).expect(name)
}

fn tree() -> Value {
    let file = bundled("weapons");
    let weapon = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == WEAPON)
        .expect("the Recorder in the weapons file")
        .clone();
    assert_eq!(weapon["trees"].as_array().unwrap().len(), 1);
    assert_eq!(weapon["trees"][0]["id"], "giant_recorder_base");
    weapon["trees"][0]["weapon"].clone()
}

fn expertise() -> Value {
    bundled("expertise")["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Recorder in the expertise file")
        .clone()
}

fn style(id: &str) -> Value {
    expertise()["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("style {id}"))
        .clone()
}

fn level(style: &Value, which: &str) -> Value {
    let list = style[which].as_array().unwrap();
    assert_eq!(list.len(), 1, "{which} holds one choice");
    list[0].clone()
}

/// `"AAB"`: two A presses and a B.
fn step<'a>(tree: &'a Value, path: &str) -> &'a Value {
    let mut at = &tree["combo"];
    for (i, c) in path.chars().enumerate() {
        let key = if c == 'A' { "main" } else { "smash" };
        at = if i == 0 { &at[key] } else { &at["next"][key] };
        assert!(at.is_object(), "step {path}");
    }
    at
}

fn phases(step: &Value) -> Vec<Value> {
    step["attack"]["inline"].as_array().expect("inline").clone()
}

fn ticks_of(step: &Value) -> [u64; 3] {
    let p = phases(step);
    assert_eq!(p.len(), 3, "wind_up, one active, recovery");
    [
        p[0]["ticks"].as_u64().unwrap(),
        p[1]["ticks"].as_u64().unwrap(),
        p[2]["ticks"].as_u64().unwrap(),
    ]
}

fn active(step: &Value) -> Value {
    phases(step)[1].clone()
}

/// The shipped tick of a placeholder tick: three halves, rounded down after one half is added.
fn shipped(t: u64) -> u64 {
    (3 * t).div_ceil(2)
}

fn walk_plain(s: &Value, at: &str) {
    for key in ["charge", "hold", "size_stacks", "press_factor", "ride"] {
        assert!(s.get(key).is_none(), "{key} on {at}");
    }
    for key in ["main", "smash"] {
        if let Some(n) = s["next"].get(key) {
            walk_plain(n, &format!("{at}{key}"));
        }
    }
}

/// (path, arc radius, half angle, damage, placeholder wind_up/active/recovery before the x1.5
/// retune, shipped wind_up/active/recovery).
type Row = (&'static str, u64, u64, Option<u64>, [u64; 3], [u64; 3]);
const STEPS: [Row; 11] = [
    ("A", 10240, 11520, None, [8, 4, 14], [12, 6, 21]),
    ("AA", 11264, 11520, None, [8, 4, 15], [12, 6, 23]),
    ("AAA", 12288, 11520, None, [9, 4, 16], [14, 6, 24]),
    ("AAAA", 13312, 11520, None, [10, 5, 18], [15, 8, 27]),
    ("AAAAA", 14336, 11520, None, [12, 5, 22], [18, 8, 33]),
    ("B", 12288, 15360, Some(9000), [12, 4, 20], [18, 6, 30]),
    ("AB", 13312, 15360, Some(10000), [13, 4, 22], [20, 6, 33]),
    ("AAB", 14336, 15360, Some(12000), [14, 4, 24], [21, 6, 36]),
    ("AAAB", 15360, 15360, Some(14000), [15, 5, 26], [23, 8, 39]),
    ("AAAAB", 16384, 15360, Some(17000), [16, 5, 28], [24, 8, 42]),
    (
        "AAAAAB",
        18432,
        15360,
        Some(22000),
        [18, 5, 32],
        [27, 8, 48],
    ),
];

#[test]
fn the_registry_introduces_the_recorder_at_version_2_between_the_hammer_and_the_scissors() {
    let e = find(ENTRIES, Kind::Weapon, WEAPON).expect("the Recorder in the registry");
    assert_eq!(e.kind, Kind::Weapon);
    assert_eq!(e.introduced, 2);
    assert_eq!(e.args, 0);
    let ids: Vec<&str> = ENTRIES
        .iter()
        .filter(|e| e.kind == Kind::Weapon)
        .map(|e| e.id)
        .collect();
    let at = ids.iter().position(|i| *i == WEAPON).unwrap();
    assert_eq!(ids[at - 1], "giant_hammer");
    assert_eq!(ids[at + 1], "giant_scissors");
    // The rows are no registry entries (a stage skill's status would validate and apply nothing).
    for row in ["mark", "sleep"] {
        for kind in [Kind::Status, Kind::Weapon] {
            assert!(find(ENTRIES, kind, row).is_none(), "{row}");
        }
    }
}

#[test]
fn the_weapons_file_lists_the_recorder_second_and_its_tree_holds_no_charge_hold_or_ride() {
    let file = bundled("weapons");
    let ids: Vec<&str> = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids[..3], ["giant_hammer", WEAPON, "giant_scissors"]);
    let t = tree();
    walk_plain(&t["combo"], "");
    for key in ["charge", "hold", "size_stacks", "press_factor", "ride"] {
        assert!(t.get(key).is_none(), "{key} on the tree");
    }
    assert_eq!(
        t["smash"],
        json!({ "type": "apply_row", "row": "sleep", "stacks": 1 })
    );
    assert_eq!(t["window_ticks"], 36);
    assert_eq!(t["dash_strike_ticks"], 10);
    assert_eq!(t["assist_range"], 40960);
    assert_eq!(
        t["songs"],
        json!({ "reach_px": 160,
            "attack": { "step": ["main","main","smash"], "ticks": 600, "pct": 20 },
            "speed": { "step": ["main","main","main","smash"], "ticks": 600, "pct": 15 },
            "regen": { "step": ["main","main","main","main","main","smash"],
                       "ticks": 600, "pct": 1 } })
    );
}

#[test]
fn the_steps_are_the_shipped_tempo_table_and_are_three_halves_of_the_placeholders() {
    let t = tree();
    for (path, radius, half, damage, placeholder, shipped_ticks) in STEPS {
        let s = step(&t, path);
        assert_eq!(ticks_of(s), shipped_ticks, "{path}");
        for (i, p) in placeholder.iter().enumerate() {
            assert_eq!(shipped(*p), shipped_ticks[i], "{path} phase {i}");
        }
        let a = active(s);
        assert_eq!(a["type"], "strike", "{path}: every attack is Strike");
        assert_eq!(a["hit_box"]["type"], "arc", "{path}");
        assert_eq!(a["hit_box"]["radius"], radius, "{path}");
        assert_eq!(a["hit_box"]["half_angle"], half, "{path}");
        assert_eq!(
            a["hit_box"]["offset"],
            json!({ "forward": 0, "right": 0 }),
            "{path}"
        );
        assert_eq!(a.get("damage").and_then(Value::as_u64), damage, "{path}");
        assert!(a.get("advance").is_none(), "{path}");
    }
    // The dash branch: a thrust and a smash thrust, no advance.
    let dash = &t["dash"];
    for (key, placeholder, circle, fwd, damage) in [
        ("main", [4u64, 4, 12], 4096u64, 8192u64, None),
        ("smash", [8, 4, 16], 6144, 8192, Some(11000u64)),
    ] {
        let s = &dash[key];
        let want = placeholder.map(shipped);
        assert_eq!(ticks_of(s), want, "dash {key}");
        let a = active(s);
        assert_eq!(a["type"], "strike");
        assert_eq!(
            a["hit_box"],
            json!({ "type": "circle", "radius": circle,
            "offset": { "forward": fwd, "right": 0 } })
        );
        assert_eq!(a.get("damage").and_then(Value::as_u64), damage);
        assert!(a.get("advance").is_none());
    }
    assert_eq!(ticks_of(&dash["main"]), [6, 6, 18]);
    assert_eq!(ticks_of(&dash["smash"]), [12, 6, 24]);
}

fn wave() -> Value {
    style("stocked_song")["kinds"][0]["spend"]["attack"].clone()
}

#[test]
fn the_style_attacks_keep_their_speed() {
    let w = wave();
    assert_eq!(
        w,
        json!({ "inline": [
            { "kind": "wind_up", "ticks": 14 },
            { "kind": "active", "ticks": 4, "type": "strike", "damage": 20000,
              "hit_box": { "type": "circle", "radius": 40960,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 22 } ] })
    );
}

fn stepref() -> Value {
    json!(["main", "main", "main", "main", "main", "smash"])
}

fn stored(extra: Value) -> Value {
    let mut k = json!({ "type": "stored_finisher", "step": stepref(), "slots": 1 });
    for (key, v) in extra.as_object().unwrap() {
        k[key] = v.clone();
    }
    k
}

fn beat(effects: Value) -> Value {
    json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20, "effects": effects })
}

fn marks(effects: Value) -> Value {
    json!({ "type": "mark_cap", "cap": 5, "effects": effects })
}

#[test]
fn the_styles_name_exactly_the_planned_kinds_at_each_level() {
    let all = |s: &Value| -> [Value; 4] {
        [
            s["kinds"].clone(),
            level(s, "upgrade_1")["kinds"].clone(),
            level(s, "upgrade_2")["kinds"].clone(),
            level(s, "capstone")["kinds"].clone(),
        ]
    };
    let gauge = json!({ "type": "gauge", "max": 100, "per_step": 3, "step_cap": 3, "per_song": 5,
        "spend": { "type": "full_smash", "attack": wave() } });
    let s = style("stocked_song");
    assert_eq!(
        all(&s),
        [
            json!([gauge, stored(json!({}))]),
            json!([stored(json!({ "counter_lull": true }))]),
            json!([stored(json!({ "slots": 2, "song_pct": 50 }))]),
            json!([stored(json!({ "slots": 2, "with_full_gauge": true }))]),
        ]
    );
    let s = style("beat");
    assert_eq!(
        all(&s),
        [
            json!([beat(json!([]))]),
            json!([{ "type": "accent", "every": 4, "counts": "on_beat", "range_pct": 60,
                     "stagger_pct": 100, "effects": [] }]),
            json!([beat(json!([{ "type": "song_ticks", "ticks": 60 }]))]),
            json!([beat(json!([{ "type": "song_below" }]))]),
        ]
    );
    let s = style("doom_notes");
    assert_eq!(
        all(&s),
        [
            json!([marks(json!([])), { "type": "mark_spread", "count": 2, "radius": 48 }]),
            json!([marks(
                json!([{ "type": "doom", "delay_ticks": 60, "pct": 50 }])
            )]),
            json!([marks(
                json!([{ "type": "vs_status", "row": "sleep", "pct": 50 }])
            )]),
            json!([marks(
                json!([{ "type": "kill_marks", "radius": 64, "stacks": 2 }])
            )]),
        ]
    );
    for id in STYLES {
        let s = style(id);
        assert_eq!(s["effect"], "none", "{id}");
        for (which, suffix) in [
            ("upgrade_1", "_up_1"),
            ("upgrade_2", "_up_2"),
            ("capstone", "_cap"),
        ] {
            let l = level(&s, which);
            assert_eq!(l["id"], format!("{id}{suffix}"));
            assert_eq!(l["effect"], "none");
        }
        for k in all(&s) {
            assert!(
                k.as_array().unwrap().len() <= 4,
                "{id}: at most four kinds a level"
            );
        }
    }
    let notes = style("doom_notes");
    assert_eq!(
        level(&notes, "upgrade_1")["kinds"][0]["effects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn each_style_takes_the_stats_of_its_type_and_the_weapon_the_common_rows() {
    let all = bundled("expertise");
    let weapons = all["weapons"].as_array().unwrap();
    let sword = weapons
        .iter()
        .find(|w| w["weapon"] == "giant_sword")
        .unwrap();
    let sword_style = |id: &str| -> Value {
        sword["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap()["stats"]
            .clone()
    };
    assert_eq!(style("stocked_song")["stats"], sword_style("spirit_blade"));
    assert_eq!(style("beat")["stats"], sword_style("foresight_counter"));
    assert_eq!(style("doom_notes")["stats"], sword_style("judgement_cut"));
    let rec = expertise();
    for w in weapons {
        assert_eq!(w["common"], rec["common"], "{}", w["weapon"]);
        assert_eq!(w["base"], rec["base"], "{}", w["weapon"]);
    }
    let order: Vec<&str> = weapons
        .iter()
        .map(|w| w["weapon"].as_str().unwrap())
        .collect();
    assert_eq!(order[..3], ["giant_hammer", WEAPON, "giant_scissors"]);
}

#[test]
fn the_loaded_pack_folds_the_levels() {
    let ex = Expertise::bundled();
    let w = ex
        .weapons()
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the Recorder's expertise");
    assert_eq!(w.styles.len(), 3);
    assert_eq!(w.common.len() + 12, 17);
    let count = |s: &stella_rain_core::expertise::Style| -> usize {
        s.kinds
            .iter()
            .chain(s.upgrade_1.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.upgrade_2.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.capstone.iter().flat_map(|o| o.kinds.iter()))
            .count()
    };
    // Stocked Song 2 + 1 + 1 + 1, Beat 1 + 1 + 1 + 1, Doom Notes 2 + 1 + 1 + 1.
    assert_eq!(w.styles.iter().map(count).collect::<Vec<_>>(), [5, 4, 5]);
}

#[test]
fn counter_lull_slots_two_song_pct_and_with_full_gauge_come_in_order() {
    let s = style("stocked_song");
    let levels = [
        s["kinds"][1].clone(),
        level(&s, "upgrade_1")["kinds"][0].clone(),
        level(&s, "upgrade_2")["kinds"][0].clone(),
        level(&s, "capstone")["kinds"][0].clone(),
    ];
    let has = |k: &Value, f: &str| k.get(f).is_some();
    assert_eq!(
        levels
            .iter()
            .map(|k| has(k, "counter_lull"))
            .collect::<Vec<_>>(),
        [false, true, false, false],
        "counter_lull from upgrade 1 only"
    );
    assert_eq!(
        levels
            .iter()
            .map(|k| k["slots"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 1, 2, 2]
    );
    assert_eq!(
        levels
            .iter()
            .map(|k| has(k, "song_pct"))
            .collect::<Vec<_>>(),
        [false, false, true, false]
    );
    assert_eq!(
        levels
            .iter()
            .map(|k| has(k, "with_full_gauge"))
            .collect::<Vec<_>>(),
        [false, false, false, true]
    );
}

/// Follow-up 1 of the soundwave: the wave's songs play before the stored smash's, so the stored
/// release's longer regen is written last and survives.
#[test]
fn the_wave_ends_its_last_active_phase_before_the_stored_smash_and_fits_inside_it() {
    let t = tree();
    let w = phases(&json!({ "attack": wave() }));
    let stored_step = step(&t, "AAAAAB");
    let s = phases(stored_step);
    let (w_wind, w_act) = (
        w[0]["ticks"].as_u64().unwrap(),
        w[1]["ticks"].as_u64().unwrap(),
    );
    let (s_wind, s_act) = (
        s[0]["ticks"].as_u64().unwrap(),
        s[1]["ticks"].as_u64().unwrap(),
    );
    assert_eq!((w_wind + w_act, s_wind + s_act), (18, 35));
    assert!(w_wind + w_act < s_wind + s_act);
    let total = |p: &[Value]| p.iter().map(|x| x["ticks"].as_u64().unwrap()).sum::<u64>();
    assert_eq!((total(&w), total(&s)), (40, 83));
    assert!(total(&w) <= total(&s));
}

/// Follow-up 2 of the soundwave: a run has one style, and no bundled style names both a beat and a
/// stored finisher, so the wave never reads an on-beat flag; the wave is the style's only
/// `full_smash` and differs from every attack of the base tree.
#[test]
fn no_bundled_style_names_a_beat_with_a_stored_finisher_and_the_wave_is_its_own_attack() {
    let all = bundled("expertise");
    let mut checked = 0;
    for w in all["weapons"].as_array().unwrap() {
        for s in w["styles"].as_array().unwrap() {
            let mut names = BTreeSet::new();
            let mut push = |k: &Value| {
                names.insert(k["type"].as_str().unwrap().to_string());
            };
            s["kinds"].as_array().unwrap().iter().for_each(&mut push);
            for f in ["upgrade_1", "upgrade_2", "capstone"] {
                for o in s[f].as_array().unwrap() {
                    o["kinds"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .for_each(&mut push);
                }
            }
            assert!(
                !(names.contains("beat") && names.contains("stored_finisher")),
                "{} names a beat and a stored finisher",
                s["id"]
            );
            if names.contains("stored_finisher") {
                assert_eq!(w["weapon"], WEAPON);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 1, "the Recorder's Stocked Song alone stores");
    let w = wave();
    let t = tree();
    for (path, ..) in STEPS {
        assert_ne!(step(&t, path)["attack"], w, "{path}");
    }
    for key in ["main", "smash"] {
        assert_ne!(t["dash"][key]["attack"], w, "dash {key}");
    }
    let s = style("stocked_song");
    let mut full = 0;
    for k in std::iter::once(&s["kinds"])
        .chain(["upgrade_1", "upgrade_2", "capstone"].map(|f| &s[f][0]["kinds"]))
    {
        full += k
            .as_array()
            .unwrap()
            .iter()
            .filter(|k| k["spend"]["type"] == "full_smash")
            .count();
    }
    assert_eq!(full, 1, "the wave is the only full_smash");
}

/// Follow-up of the counter's lull: the bundled counterable wind-ups are the elite slam preset and
/// the elite and boss entries of the mode files, never a wave's regular enemy; the upgrade names
/// the lull and the table holds a sleep row.
#[test]
fn counter_lull_lands_on_nothing_a_run_meets_and_the_table_holds_its_sleep_row() {
    fn counterable(v: &Value, at: &str, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    if k == "counterable" && x == &json!(true) {
                        out.push(at.to_string());
                    }
                    counterable(x, &format!("{at}/{k}"), out);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    counterable(x, &format!("{at}/{i}"), out);
                }
            }
            _ => {}
        }
    }
    let root = crate::data_root::data_root();
    let read = |p: &str| -> Value {
        serde_json::from_slice(&std::fs::read(root.join(p)).unwrap()).unwrap()
    };
    let mut hits = Vec::new();
    counterable(&read("content/attack_presets.json"), "presets", &mut hits);
    assert!(
        hits.iter()
            .all(|h| h.contains("elite_slam") || h.starts_with("presets")),
        "{hits:?}"
    );
    for mode in ["trial", "tutorial", "time_limit"] {
        let mut h = Vec::new();
        counterable(&read(&format!("modes/{mode}.json")), mode, &mut h);
        assert!(h.iter().all(|p| !p.contains("waves")), "{mode}: {h:?}");
    }
    let lull = level(&style("stocked_song"), "upgrade_1");
    assert_eq!(lull["kinds"][0]["counter_lull"], true);
    assert!(
        Statuses::bundled()
            .rows()
            .iter()
            .any(|r| r.id.as_str() == "sleep")
    );
}

#[test]
fn the_pack_holds_the_mark_and_sleep_rows_and_the_sleep_stagger_key() {
    let s = Statuses::bundled();
    assert_eq!(
        s.rows().len(),
        11,
        "eight built-ins, infection, mark and sleep"
    );
    assert!(s.reactions().is_empty());
    let rows = bundled("statuses");
    let all = rows["rows"].as_array().unwrap();
    assert_eq!(all.len(), 11);
    assert_eq!(all[8]["id"], "infection");
    assert_eq!(
        all[9],
        json!({ "id": "mark", "targets": ["regular","elite","boss"], "stack_cap": 3, "ticks": 300,
            "detonate": { "by": "smash_hit", "pct_per_stack": 20, "boss_pct": 100 },
            "on_death": { "spread": { "count": 2, "radius": 48, "stacks": "carry" } } })
    );
    assert_eq!(
        all[10],
        json!({ "id": "sleep", "targets": ["regular"], "stack_cap": 1, "ticks": 180,
            "control": { "type": "sleep", "breaks_on_hit": true } })
    );
    assert_eq!(
        all.iter().filter(|r| r.get("detonate").is_some()).count(),
        1
    );
    assert_eq!(rows["reactions"], json!([]));
    let rules = bundled("rules");
    assert_eq!(rules["stagger_values"]["sleep"], 30);
    assert!(common::bundled_file("rules").len() < 4096);
}

#[test]
fn the_star_chart_sells_the_weapon_and_each_style() {
    let chart = bundled("star_chart");
    let weapons = chart["weapons"].as_array().unwrap();
    assert_eq!(weapons.len(), 7);
    assert_eq!(weapons[6], json!({ "id": WEAPON, "price": 12000 }));
    let rows = chart["styles"].as_array().unwrap();
    assert_eq!(rows.len(), 8);
    assert_eq!(
        rows[7],
        json!({ "weapon": WEAPON, "styles": [
            { "id": "stocked_song", "price": 25000 },
            { "id": "beat", "price": 25000 },
            { "id": "doom_notes", "price": 25000 } ] })
    );
    assert!(
        rows.iter()
            .all(|r| r["styles"].as_array().unwrap().len() == 3)
    );
}

fn fifteen_keys() -> Vec<String> {
    let mut keys: Vec<String> = STYLES
        .iter()
        .flat_map(|s| {
            [
                format!("expertise/{s}"),
                format!("expertise/{s}_up_1"),
                format!("expertise/{s}_up_2"),
                format!("expertise/{s}_cap"),
            ]
        })
        .collect();
    keys.extend(["statuses/mark", "statuses/sleep", "weapons/giant_recorder"].map(String::from));
    keys
}

#[test]
fn the_ids_have_text_in_both_languages_and_are_introduced_at_2() {
    for locale in ["en", "ko"] {
        let path = crate::data_root::data_root().join(format!("content/text.{locale}.json"));
        let table: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        for key in fifteen_keys() {
            let e = &table[&key];
            let title = e["title"]
                .as_str()
                .unwrap_or_else(|| panic!("{locale} {key} title"));
            assert!(
                !title.is_empty() && title.chars().count() <= 32,
                "{locale} {key}"
            );
            if key == "weapons/giant_recorder" {
                assert!(e.get("description").is_none(), "{locale}: title only");
            } else {
                let desc = e["description"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{locale} {key} description"));
                assert!(
                    !desc.is_empty() && desc.chars().count() <= 160,
                    "{locale} {key}"
                );
            }
        }
        assert_eq!(table.as_object().unwrap().len(), 279, "{locale}");
    }
    assert_eq!(fifteen_keys().len(), 15);
    let file: pack::PackFile = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let w = file
        .introduced
        .expertise
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the weapon in the introduced table");
    for key in fifteen_keys()
        .iter()
        .filter_map(|k| k.strip_prefix("expertise/"))
    {
        let e = w
            .ids
            .iter()
            .find(|e| e.id.as_str() == key)
            .unwrap_or_else(|| panic!("{key}"));
        assert_eq!(e.sim_version, 2, "{key}");
    }
}

/// The digit runs of a text, in order: `"1 second, 30 percent"` is `["1", "30"]`.
fn digit_runs(text: &str) -> Vec<String> {
    let mut runs = Vec::new();
    let mut run = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            run.push(c);
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

fn locale_table(locale: &str) -> Value {
    let path = crate::data_root::data_root().join(format!("content/text.{locale}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn every_recorder_text_carries_the_same_numbers_in_english_and_korean() {
    let (en, ko) = (locale_table("en"), locale_table("ko"));
    let mut with_numbers = 0;
    for key in fifteen_keys() {
        for field in ["title", "description"] {
            let (e, k) = (&en[&key][field], &ko[&key][field]);
            if e.is_null() && k.is_null() {
                continue;
            }
            let (e, k) = (e.as_str().unwrap(), k.as_str().unwrap());
            assert_eq!(
                digit_runs(e),
                digit_runs(k),
                "{key} {field}: en {e:?} against ko {k:?}"
            );
            with_numbers += usize::from(!digit_runs(e).is_empty());
        }
    }
    assert_eq!(with_numbers, 5, "the texts that carry numbers");
}

#[test]
fn the_text_keys_equal_the_shown_keys() {
    let want: BTreeSet<String> = TextTable::shown_keys(Pack::bundled()).into_iter().collect();
    assert_eq!(want.len(), 279);
    for locale in ["en", "ko"] {
        let table = TextSet::bundled().table(locale).expect(locale);
        let got: BTreeSet<String> = table.entries().keys().cloned().collect();
        assert_eq!(
            got.difference(&want).count(),
            0,
            "{locale}: keys nothing shows"
        );
        assert_eq!(
            want.difference(&got).count(),
            0,
            "{locale}: shown keys without text"
        );
    }
}

#[test]
fn the_file_sizes_stay_under_their_caps() {
    for (name, cap) in [
        (
            "expertise",
            stella_rain_core::expertise::MAX_EXPERTISE_BYTES,
        ),
        ("weapons", 524_288),
        ("statuses", 32_768),
        ("star_chart", 16_384),
        ("rules", 4_096),
    ] {
        assert!(common::bundled_file(name).len() < cap, "{name}");
    }
}

fn words(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                out.insert(k.clone());
                words(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| words(v, out)),
        Value::String(s) => {
            out.insert(s.clone());
        }
        _ => {}
    }
}

#[test]
fn the_recorder_names_no_unshipped_dormant_name() {
    let mut named = BTreeSet::new();
    words(&tree(), &mut named);
    words(&expertise(), &mut named);
    words(&bundled("statuses")["rows"][9], &mut named);
    words(&bundled("statuses")["rows"][10], &mut named);
    let mut checked = 0;
    let unshipped = DormantName::ALL
        .into_iter()
        .filter(|n| !n.shipped())
        .count();
    for name in DormantName::ALL.into_iter().filter(|n| !n.shipped()) {
        let word = name.tag().rsplit('.').next().unwrap();
        assert!(!named.contains(word), "the Recorder names `{}`", name.tag());
        checked += 1;
    }
    assert_eq!(checked, unshipped, "every unshipped name is checked");
}

fn setup(mode: &str) -> RunSetup {
    RunSetup {
        mode: mode.into(),
        weapon: WEAPON.into(),
        sim_version: 2,
        ..RunSetup::default()
    }
}

#[test]
fn a_solo_run_a_trial_and_a_party_take_the_recorders_step_and_each_style_stays_running() {
    let idle = || [Input::default(), Input::default(), Input::default()];
    for mode in ["time_limit", "trial"] {
        let mut e = Engine::start(&setup(mode)).unwrap_or_else(|err| panic!("{mode}: {err:?}"));
        for _ in 0..600 {
            e.step(&idle());
        }
        assert_eq!(e.tick(), 600, "{mode}");
        assert_eq!(e.outcome(), Outcome::Running, "{mode}");
        for style in STYLES {
            let mut s = setup(mode);
            s.unlocked_styles = Some(vec![style.into()]);
            let mut e = Engine::start(&s).unwrap_or_else(|err| panic!("{mode} {style}: {err:?}"));
            for _ in 0..600 {
                e.step(&idle());
            }
            assert_eq!(e.tick(), 600, "{mode} {style}");
            assert_eq!(e.outcome(), Outcome::Running, "{mode} {style}");
        }
    }
    let mut e = Engine::start_party(&setup("time_limit"), 3).expect("a party of three");
    for _ in 0..300 {
        e.step(&idle());
    }
    assert_eq!(e.tick(), 300);
    assert_eq!(e.outcome(), Outcome::Running);
}
