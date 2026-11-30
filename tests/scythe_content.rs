//! The Giant Scythe in the bundled pack: its registry entry, its plain base tree at the attack
//! speed retune's x1.5 tempo with the `harvest` smash and no hold, its three styles, the
//! `infection` row, the rules key the soul's heal reads, the Star Chart rows and the text of its
//! IDs (ADR-CONT-1, ADR-CONT-2, ADR-SIM-9). Every test reads the bundled content.

use crate::common;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use stella_rain_core::engine::{Engine, Outcome};
use stella_rain_core::event::DomainEvent;
use stella_rain_core::expertise::{DormantName, Expertise, StyleKind};
use stella_rain_core::id::PlayerIdx;
use stella_rain_core::input::EquipAction;
use stella_rain_core::input::Input;
use stella_rain_core::pack::{self, Pack};
use stella_rain_core::registry::{ENTRIES, Kind, find};
use stella_rain_core::run_setup::RunSetup;
use stella_rain_core::statuses::Statuses;
use stella_rain_core::text::{TextSet, TextTable};

const WEAPON: &str = "giant_scythe";
const STYLES: [&str; 3] = ["death_trance", "veliona", "contagion"];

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
        .expect("the Scythe in the weapons file")
        .clone();
    assert_eq!(weapon["trees"].as_array().unwrap().len(), 1);
    assert_eq!(weapon["trees"][0]["id"], "giant_scythe_base");
    weapon["trees"][0]["weapon"].clone()
}

fn expertise() -> Value {
    bundled("expertise")["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Scythe in the expertise file")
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

fn option(style: &Value, level: &str) -> Value {
    let list = style[level].as_array().unwrap();
    assert_eq!(list.len(), 1, "{level} holds one choice");
    list[0].clone()
}

fn kinds(v: &Value) -> Vec<String> {
    v["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["type"].as_str().unwrap().to_string())
        .collect()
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

fn walk_plain(s: &Value, at: &str) {
    for key in ["charge", "hold", "size_stacks", "press_factor", "songs"] {
        assert!(s.get(key).is_none(), "{key} on {at}");
    }
    for key in ["main", "smash"] {
        if let Some(n) = s["next"].get(key) {
            walk_plain(n, &format!("{at}{key}"));
        }
    }
}

/// (path, arc radius, damage, placeholder wind_up/active/recovery before the x1.5 retune,
/// shipped wind_up/active/recovery).
type Row = (&'static str, u64, Option<u64>, [u64; 3], [u64; 3]);
const STEPS: [Row; 11] = [
    ("A", 12288, None, [10, 5, 16], [15, 8, 24]),
    ("AA", 13312, None, [10, 5, 17], [15, 8, 26]),
    ("AAA", 14336, None, [11, 5, 18], [17, 8, 27]),
    ("AAAA", 15360, None, [12, 6, 20], [18, 9, 30]),
    ("AAAAA", 16384, None, [14, 6, 24], [21, 9, 36]),
    ("B", 13312, Some(12000), [14, 4, 22], [21, 6, 33]),
    ("AB", 14336, Some(14000), [15, 4, 24], [23, 6, 36]),
    ("AAB", 15360, Some(16000), [16, 4, 26], [24, 6, 39]),
    ("AAAB", 16384, Some(19000), [17, 5, 28], [26, 8, 42]),
    ("AAAAB", 17408, Some(23000), [18, 5, 30], [27, 8, 45]),
    ("AAAAAB", 18432, Some(30000), [20, 5, 34], [30, 8, 51]),
];

#[test]
fn the_registry_introduces_the_scythe_at_version_2_between_the_scissors_and_the_sword() {
    assert_eq!(find(ENTRIES, Kind::Weapon, WEAPON).unwrap().introduced, 2);
    let weapons: Vec<_> = ENTRIES
        .iter()
        .filter(|e| e.kind == Kind::Weapon)
        .map(|e| e.id)
        .collect();
    let mut sorted = weapons.clone();
    sorted.sort();
    assert_eq!(weapons, sorted);
    let at = |id| weapons.iter().position(|w| *w == id).unwrap();
    assert!(at("giant_scissors") < at(WEAPON) && at(WEAPON) < at("giant_sword"));
    assert!(
        find(ENTRIES, Kind::Status, "infection").is_none(),
        "a status row has no registry entry"
    );
}

#[test]
fn the_weapons_file_lists_the_scythe_third_and_its_base_tree_holds_no_hold() {
    let file = bundled("weapons");
    let ids: Vec<_> = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        ids,
        [
            "giant_hammer",
            "giant_recorder",
            "giant_scissors",
            "giant_scythe",
            "giant_sword",
            "giant_tuna",
            "giant_umbrella",
            "giant_yo_yo"
        ]
    );
    let t = tree();
    assert_eq!(t["window_ticks"], 40);
    assert_eq!(t["dash_strike_ticks"], 12);
    assert_eq!(t["assist_range"], 40960);
    assert_eq!(t["smash"], json!({ "type": "harvest" }));
    walk_plain(&t["combo"], "combo");
    for key in ["main", "smash"] {
        walk_plain(&t["dash"][key], "dash");
    }
}

#[test]
fn the_steps_are_the_shipped_tempo_table_and_are_three_halves_of_the_placeholders() {
    let t = tree();
    for (path, radius, damage, placeholder, shipped) in STEPS {
        let s = step(&t, path);
        assert_eq!(ticks_of(s), shipped, "{path}");
        assert_eq!(
            placeholder.map(|n| (3 * n).div_ceil(2)),
            shipped,
            "{path} is (3t+1)/2 of the placeholder"
        );
        let a = active(s);
        assert_eq!(a["type"], "slash", "{path}");
        assert_eq!(a["hit_box"]["type"], "arc", "{path}");
        assert_eq!(a["hit_box"]["radius"], radius, "{path}");
        assert_eq!(a["hit_box"]["half_angle"], 34560, "{path}: 135 degrees");
        assert_eq!(a["hit_box"]["offset"], json!({ "forward": 0, "right": 0 }));
        assert_eq!(a.get("damage").and_then(Value::as_u64), damage, "{path}");
        assert!(a.get("vulnerable").is_none() && a.get("keeps_hits").is_none());
        assert!(s["attack"].get("preset").is_none(), "{path}: inline");
    }
    // The dash's two steps (placeholder 4/5/12 and 8/4/16) slide 32 px on the active phase.
    for (key, shipped, radius, damage) in [
        ("main", [6, 8, 18], 12288, None),
        ("smash", [12, 6, 24], 14336, Some(14000)),
    ] {
        let s = &t["dash"][key];
        assert_eq!(ticks_of(s), shipped, "dash {key}");
        let a = active(s);
        assert_eq!(a["advance"], 8192, "dash {key}");
        assert_eq!(a["hit_box"]["radius"], radius);
        assert_eq!(a.get("damage").and_then(Value::as_u64), damage);
        assert!(phases(s)[0].get("advance").is_none(), "not on the wind-up");
    }
}

#[test]
fn the_style_attacks_and_rewards_keep_their_speed() {
    let dt = style("death_trance");
    let hold = &dt["kinds"][0]["grant"]["hold"];
    assert_eq!(hold["loop"]["inline"][0]["ticks"], 8);
    let rel = hold["release"]["inline"].as_array().unwrap();
    let t: Vec<_> = rel.iter().map(|p| p["ticks"].as_u64().unwrap()).collect();
    assert_eq!(t, [10, 5, 24]);
    let x = dt["kinds"][1]["spend"]["attack"]["inline"]
        .as_array()
        .unwrap();
    let t: Vec<_> = x.iter().map(|p| p["ticks"].as_u64().unwrap()).collect();
    assert_eq!(t, [14, 4, 22]);
    let stats = |id: &str| style(id)["stats"].clone();
    let sword = |id: &str| {
        bundled("expertise")["weapons"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|w| w["styles"].as_array().unwrap().clone())
            .find(|s| s["id"] == id)
            .unwrap()["stats"]
            .clone()
    };
    assert_eq!(stats("death_trance"), sword("spirit_blade"));
    assert_eq!(stats("veliona"), sword("foresight_counter"));
    assert_eq!(stats("contagion"), sword("judgement_cut"));
}

#[test]
fn only_death_trance_names_a_hold_and_the_kinds_per_level_are_the_planned_ones() {
    let e = expertise();
    let ids: Vec<_> = e["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, STYLES);
    let levels = ["kinds", "upgrade_1", "upgrade_2", "capstone"];
    let want: [[&[&str]; 4]; 3] = [
        [
            &["replace_step", "gauge", "giant_trigger", "cull"],
            &["giant_trigger"],
            &["giant_trigger"],
            &["giant_trigger"],
        ],
        [
            &["counter_bonus", "giant_trigger"],
            &["counter_bonus"],
            &["counter_bonus"],
            &["counter_bonus", "giant_trigger"],
        ],
        [
            &["status_apply"],
            &["status_tune"],
            &["status_tune"],
            &["status_tune"],
        ],
    ];
    for (s, rows) in STYLES.iter().zip(want) {
        let st = style(s);
        assert_eq!(st["effect"], "none");
        for (level, kinds_want) in levels.iter().zip(rows) {
            let k = if *level == "kinds" {
                kinds(&st)
            } else {
                kinds(&option(&st, level))
            };
            assert_eq!(k, kinds_want, "{s} {level}");
        }
        let text = serde_json::to_string(&st).unwrap();
        assert_eq!(text.contains("\"hold\""), *s == "death_trance", "{s}");
        for banned in ["charge_sooner", "smash_effect", "step_scale"] {
            assert!(!text.contains(banned), "{s} names {banned}");
        }
    }
    let tuna = bundled("expertise")["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == "giant_tuna")
        .unwrap()
        .clone();
    assert_eq!(e["common"], tuna["common"]);
    assert_eq!(e["base"], tuna["base"]);
    assert_eq!(e["common"].as_array().unwrap().len(), 5);
}

#[test]
fn death_trance_carries_the_planned_numbers() {
    let dt = style("death_trance");
    let hold = &dt["kinds"][0];
    assert_eq!(hold["step"], json!(["main", "main", "main"]));
    assert_eq!(hold["grant"]["hold"]["max_ticks"], 180);
    assert_eq!(hold["grant"]["hold"]["move_pct"], 50);
    let g = &dt["kinds"][1];
    assert_eq!(
        (
            g["max"].clone(),
            g["per_step"].clone(),
            g["per_soul"].clone()
        ),
        (json!(100), json!(2), json!(5))
    );
    assert_eq!(
        (g["from_damage_pct"].clone(), g["step_cap"].clone()),
        (json!(100), json!(4))
    );
    let x = &g["spend"]["attack"]["inline"][1];
    assert_eq!(x["type"], "slash");
    assert_eq!(x["hit_box"]["radius"], 28672);
    assert_eq!(x["damage"], 24000);
    assert_eq!(dt["kinds"][3]["threshold"], json!({ "pct": 15 }));
    assert_eq!(dt["kinds"][3]["full_gauge"], true);
    let trig = |v: &Value| (v["ticks"].clone(), v["effects"].clone());
    assert_eq!(
        trig(&dt["kinds"][2]),
        (
            json!(600),
            json!([{"type":"range_pct","pct":40},{"type":"super_armour"},{"type":"speed_pct","pct":20}])
        )
    );
    assert!(dt["kinds"][2].get("start").is_none());
    assert_eq!(
        trig(&option(&dt, "upgrade_1")["kinds"][0]),
        (json!(900), json!([]))
    );
    assert_eq!(
        trig(&option(&dt, "upgrade_2")["kinds"][0]),
        (
            json!(900),
            json!([{"type":"harvest_extend","ticks":12,"max_ticks":300},
                   {"type":"rally","add_pct":50,"ticks":180,"regain_pct":100}])
        )
    );
    assert_eq!(
        trig(&option(&dt, "capstone")["kinds"][0]),
        (json!(900), json!([{"type":"end_ring"}]))
    );
}

#[test]
fn veliona_and_contagion_carry_the_planned_numbers() {
    let ve = style("veliona");
    assert_eq!(
        ve["kinds"][0],
        json!({"type":"counter_bonus","window_ticks":30,"effects":[
            {"type":"damage_pct","pct":100},{"type":"stagger_pct","pct":300},
            {"type":"stun_ticks","ticks":45}]})
    );
    assert_eq!(
        ve["kinds"][1],
        json!({"type":"giant_trigger","ticks":300,"start":"counter","effects":[
            {"type":"smash_pct","pct":20},{"type":"soul_heal_pct","pct":150}]})
    );
    assert_eq!(
        option(&ve, "upgrade_1")["kinds"][0],
        json!({"type":"counter_bonus","window_ticks":34,"effects":[]})
    );
    assert_eq!(
        option(&ve, "upgrade_2")["kinds"][0]["effects"],
        json!([{"type":"advance","distance":16384},{"type":"harvest_on_kill"}])
    );
    let cap = option(&ve, "capstone");
    assert_eq!(cap["kinds"][0]["effects"], json!([{"type":"refund_evade"}]));
    assert_eq!(
        cap["kinds"][1],
        json!({"type":"giant_trigger","ticks":480,"effects":[]})
    );
    let co = style("contagion");
    assert_eq!(
        co["kinds"][0],
        json!({"type":"status_apply","row":"infection","on":"smash_hit","stacks":1})
    );
    let tune = |level: &str| option(&co, level)["kinds"][0].clone();
    assert_eq!(
        tune("upgrade_1"),
        json!({"type":"status_tune","row":"infection","spread_count":3})
    );
    assert_eq!(
        tune("upgrade_2"),
        json!({"type":"status_tune","row":"infection","vulnerable_pct":true,"burst_soul":5})
    );
    assert_eq!(
        tune("capstone"),
        json!({"type":"status_tune","row":"infection","pulse":true})
    );
}

#[test]
fn the_loaded_pack_folds_the_levels() {
    let ex = Expertise::bundled();
    let w = ex
        .weapons()
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the Scythe's expertise");
    assert_eq!(w.styles.len(), 3);
    assert_eq!(w.common.len() + 12, 17);
    let count = |s: &stella_rain_core::expertise::Style| -> usize {
        s.kinds
            .iter()
            .chain(s.upgrade_1.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.upgrade_2.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.capstone.iter().flat_map(|o| o.kinds.iter()))
            .filter(|k| !matches!(k, StyleKind::Cull(_)))
            .count()
    };
    // Death Trance 4 + 1 + 1 + 1 less the cull = 6, Veliona 2 + 1 + 1 + 2 = 6, Contagion 4.
    assert_eq!(w.styles.iter().map(count).collect::<Vec<_>>(), [6, 6, 4]);
}

#[test]
fn the_pack_holds_the_infection_row_and_the_soul_heal_key() {
    let s = Statuses::bundled();
    assert_eq!(
        s.rows().len(),
        11,
        "eight built-ins, infection, mark and sleep"
    );
    let rows = bundled("statuses");
    assert_eq!(
        rows["rows"][8],
        json!({ "id": "infection", "targets": ["regular","elite","boss"], "stack_cap": 1,
            "ticks": 300,
            "on_death": { "burst": { "radius": 48, "damage_pct": 30 },
                          "spread": { "count": 2, "radius": 48, "stacks": 1 } },
            "pulse": { "every_ticks": 60, "damage_pct": 30, "targets": ["elite","boss"] },
            "vulnerable_pct": 20 })
    );
    assert_eq!(rows["rows"].as_array().unwrap().len(), 11);
    let rules = bundled("rules");
    assert_eq!(rules["harvest_heal_pct"], 1);
    assert!(common::bundled_file("rules").len() < 4096);
}

#[test]
fn the_star_chart_sells_the_weapon_and_each_style() {
    let chart = bundled("star_chart");
    let weapon = chart["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == WEAPON)
        .expect("the weapon row");
    assert_eq!(weapon["price"], 12000);
    let row = chart["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["weapon"] == WEAPON)
        .expect("the style row");
    let rows: Vec<_> = row["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["id"].as_str().unwrap(), s["price"].as_u64().unwrap()))
        .collect();
    assert_eq!(rows, STYLES.map(|s| (s, 25000)));
    assert_eq!(chart["styles"].as_array().unwrap().len(), 8);
    assert_eq!(chart["weapons"].as_array().unwrap().len(), 7);
}

fn twelve_ids() -> Vec<String> {
    STYLES
        .iter()
        .flat_map(|s| {
            [
                (*s).to_string(),
                format!("{s}_up_1"),
                format!("{s}_up_2"),
                format!("{s}_cap"),
            ]
        })
        .collect()
}

#[test]
fn the_ids_have_text_in_both_languages_and_are_introduced_at_2() {
    for locale in ["en", "ko"] {
        let path = crate::data_root::data_root().join(format!("content/text.{locale}.json"));
        let table: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        for id in twelve_ids() {
            let e = &table[format!("expertise/{id}")];
            let title = e["title"]
                .as_str()
                .unwrap_or_else(|| panic!("{locale} {id} title"));
            let desc = e["description"]
                .as_str()
                .unwrap_or_else(|| panic!("{locale} {id} description"));
            assert!(
                !title.is_empty() && title.chars().count() <= 32,
                "{locale} {id}"
            );
            assert!(
                !desc.is_empty() && desc.chars().count() <= 160,
                "{locale} {id}"
            );
        }
        let w = &table["weapons/giant_scythe"];
        assert!(
            w["title"].as_str().is_some_and(|t| !t.is_empty()),
            "{locale}"
        );
        assert!(w.get("description").is_none(), "{locale}: title only");
        let s = &table["statuses/infection"];
        for key in ["title", "description"] {
            assert!(
                s[key].as_str().is_some_and(|t| !t.is_empty()),
                "{locale} {key}"
            );
        }
        assert!(s["title"].as_str().unwrap().chars().count() <= 32);
        assert!(s["description"].as_str().unwrap().chars().count() <= 160);
        assert_eq!(table.as_object().unwrap().len(), 279, "{locale}");
    }
    let file: pack::PackFile = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let w = file
        .introduced
        .expertise
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the weapon in the introduced table");
    for id in twelve_ids() {
        let e = w
            .ids
            .iter()
            .find(|e| e.id.as_str() == id)
            .unwrap_or_else(|| panic!("{id}"));
        assert_eq!(e.sim_version, 2, "{id}");
    }
}

#[test]
fn the_file_sizes_stay_under_their_caps() {
    for (name, cap) in [
        ("expertise", 262_144),
        ("weapons", 524_288),
        ("statuses", 32_768),
        ("star_chart", 16_384),
        ("rules", 4_096),
    ] {
        assert!(common::bundled_file(name).len() < cap, "{name}");
    }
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
fn a_solo_run_a_trial_and_a_party_with_the_scythe_step() {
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

/// A trial run with `style` the only one unlocked and picked at the first offer (`None`: no style
/// unlocked, none picked); `main` pressed three times, the third held for 200 ticks. Returns the
/// events of every tick.
fn three_presses_with(style: Option<&str>) -> Vec<DomainEvent> {
    let mut s = setup("trial");
    s.unlocked_styles = Some(style.iter().map(|s| (*s).into()).collect());
    let mut e = Engine::start(&s).expect("a trial");
    let me = PlayerIdx::new(0).unwrap();
    // 550 points reach the first tree point on the next tick (the level rises by the rules' own
    // path); the tick is spent idle.
    e.script_expertise(me, 550).expect("points");
    e.step(&[Input::default(); 3]);
    if style.is_some() {
        e.act(me, EquipAction::TreePick { option: 0 })
            .expect("the style is picked at the first offer");
    }
    let mut events = Vec::new();
    for t in 2..=401u32 {
        // Presses at ticks 1, 60 and 120 (a step is at most 66 ticks, the window is 40); the
        // third is held to the end.
        let main = matches!(t, 2..=4 | 60..=62) || t >= 120;
        e.step(&[
            Input {
                main,
                ..Input::default()
            },
            Input::default(),
            Input::default(),
        ]);
        events.extend(e.events().iter().cloned());
    }
    events
}

#[test]
fn only_death_trance_names_a_hold_in_play() {
    for style in [
        Some("death_trance"),
        Some("veliona"),
        Some("contagion"),
        None,
    ] {
        let events = three_presses_with(style);
        let released = events
            .iter()
            .filter(|e| matches!(e, DomainEvent::HoldReleased { .. }))
            .count();
        let third = events
            .iter()
            .any(|e| matches!(e, DomainEvent::ComboStep { depth: 3, .. }));
        assert!(third, "{style:?} plays a third step");
        if style == Some("death_trance") {
            assert!(released >= 1, "Death Trance releases its hold: {style:?}");
        } else {
            assert_eq!(released, 0, "{style:?} holds nothing");
        }
    }
}

/// Every object key and string value in `v`.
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
fn the_scythe_names_no_unshipped_dormant_name() {
    let mut named = BTreeSet::new();
    words(&tree(), &mut named);
    words(&expertise(), &mut named);
    words(&bundled("statuses")["rows"][8], &mut named);
    let mut checked = 0;
    for name in DormantName::ALL.into_iter().filter(|n| !n.shipped()) {
        // `kind.field` is named by its field; a bare tag is the kind or effect itself.
        let word = name.tag().rsplit('.').next().unwrap();
        assert!(!named.contains(word), "the Scythe names `{}`", name.tag());
        checked += 1;
    }
    assert_eq!(
        checked,
        DormantName::ALL
            .into_iter()
            .filter(|n| !n.shipped())
            .count(),
        "every unshipped name is checked"
    );
}

#[test]
fn the_infection_row_has_no_reactions_and_the_text_keys_equal_the_shown_keys() {
    assert!(Statuses::bundled().reactions().is_empty());
    let want: BTreeSet<String> = TextTable::shown_keys(Pack::bundled()).into_iter().collect();
    assert_eq!(want.len(), 279);
    for locale in ["en", "ko"] {
        let table = TextSet::bundled().table(locale).expect(locale);
        let got: BTreeSet<String> = table.entries().keys().cloned().collect();
        assert_eq!(
            got.difference(&want).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "{locale}: keys nothing shows"
        );
        assert_eq!(
            want.difference(&got).collect::<Vec<_>>(),
            Vec::<&String>::new(),
            "{locale}: shown keys without text"
        );
    }
}

#[test]
fn the_chart_has_twenty_four_style_rows_across_eight_weapons() {
    let chart = bundled("star_chart");
    let rows = chart["styles"].as_array().unwrap();
    assert_eq!(rows.len(), 8);
    let styles: usize = rows
        .iter()
        .map(|r| r["styles"].as_array().unwrap().len())
        .sum();
    assert_eq!(styles, 24);
}
