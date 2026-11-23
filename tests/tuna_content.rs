//! The Giant Tuna in the bundled pack: its registry entry, its plain base tree with the earthquake
//! ring, its three styles with their kinds, the Star Chart rows and the text of its twelve IDs. Every
//! test reads the bundled content, never the content from before the weapons moved.

use crate::common;
use serde_json::{Value, json};
use stella_rain_core::engine::{Engine, Outcome};
use stella_rain_core::event::DomainEvent;
use stella_rain_core::expertise::Expertise;
use stella_rain_core::input::Input;
use stella_rain_core::pack::{self, Pack};
use stella_rain_core::registry::{ENTRIES, Kind, find};
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::RunRecorder;
use stella_rain_core::run_setup::RunSetup;
use stella_rain_core::snapshot::EntityKind;
use stella_rain_core::weapons::Weapons;

const WEAPON: &str = "giant_tuna";
const STYLES: [&str; 3] = ["spring_tide", "encore", "down_specialist"];

fn bundled(name: &str) -> Value {
    serde_json::from_slice(common::bundled_file(name)).expect(name)
}

fn weapon_entry(file: &Value, key: &str, id: &str) -> Value {
    file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w[key] == id)
        .unwrap_or_else(|| panic!("{id} is in the file"))
        .clone()
}

fn tuna_tree() -> Value {
    let weapon = weapon_entry(&bundled("weapons"), "id", WEAPON);
    assert_eq!(weapon["trees"].as_array().unwrap().len(), 1);
    assert_eq!(weapon["trees"][0]["id"], "giant_tuna_base");
    weapon["trees"][0]["weapon"].clone()
}

fn tuna_expertise() -> Value {
    weapon_entry(&bundled("expertise"), "weapon", WEAPON)
}

fn style(id: &str) -> Value {
    tuna_expertise()["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("style {id}"))
        .clone()
}

/// The one option of an upgrade or capstone level.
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

/// Walks `main`/`smash` presses from the root of the combo tree: `"AAB"` is two A presses and a B.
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

fn actives(step: &Value) -> Vec<Value> {
    phases(step)
        .into_iter()
        .filter(|p| p["kind"] == "active")
        .collect()
}

/// A path as the file writes it: `"AAB"` is `["main","main","smash"]`.
fn path(p: &str) -> Value {
    Value::Array(
        p.chars()
            .map(|c| json!(if c == 'A' { "main" } else { "smash" }))
            .collect(),
    )
}

#[test]
fn the_registry_introduces_the_tuna_at_version_2_before_the_umbrella() {
    assert_eq!(find(ENTRIES, Kind::Weapon, WEAPON).unwrap().introduced, 2);
    for id in ["giant_hammer", "giant_sword"] {
        assert_eq!(
            find(ENTRIES, Kind::Weapon, id).unwrap().introduced,
            1,
            "{id}"
        );
    }
    for id in ["giant_umbrella", "giant_yo_yo"] {
        assert_eq!(
            find(ENTRIES, Kind::Weapon, id).unwrap().introduced,
            2,
            "{id}"
        );
    }
    let at = |id: &str| {
        ENTRIES
            .iter()
            .position(|e| e.kind == Kind::Weapon && e.id == id)
            .unwrap()
    };
    assert!(at(WEAPON) < at("giant_umbrella"));
    assert!(at("giant_sword") < at(WEAPON));
}

fn walk_plain(s: &Value, at: &str) {
    assert!(s.get("charge").is_none(), "charge on {at}");
    assert!(s.get("hold").is_none(), "hold on {at}");
    for key in ["main", "smash"] {
        if let Some(n) = s["next"].get(key) {
            walk_plain(n, &format!("{at}{key}"));
        }
    }
}

#[test]
fn the_weapons_file_lists_the_tuna_in_registry_order_and_its_base_tree_is_plain() {
    let w = Weapons::parse(
        common::bundled_file("weapons"),
        stella_rain_core::version::Versions::CURRENT,
    )
    .expect("the bundled weapons parse");
    let ids: Vec<_> = w.ids().map(|i| i.as_str()).collect();
    assert_eq!(
        ids,
        [
            "giant_hammer",
            "giant_sword",
            "giant_tuna",
            "giant_umbrella",
            "giant_yo_yo"
        ]
    );
    let t = tuna_tree();
    for key in ["smash", "size_stacks", "charge", "hold"] {
        assert!(t.get(key).is_none(), "{key}");
    }
    assert_eq!(t["press_factor"], json!({ "pct_per_press": 25 }));
    assert_eq!(t["window_ticks"], 36);
    assert_eq!(t["dash_strike_ticks"], 10);
    // ADR-SIM-9: the plain base holds no charge and no hold on any step.
    walk_plain(&t["combo"]["main"], "A");
    walk_plain(&t["combo"]["smash"], "B");
    for key in ["main", "smash"] {
        assert_eq!(
            t["dash"][key]["attack"]["inline"][1]["type"], "slash",
            "{key}"
        );
        walk_plain(&t["dash"][key], key);
    }
}

#[test]
fn the_five_normals_carry_the_planned_shapes_and_timings() {
    let t = tuna_tree();
    let l = |len: u32, w: u32| json!({"type":"line","length":len,"width":w,"offset":{"forward":0,"right":0},"angle":0});
    let want = [
        ("A", 6, 4, 10, l(14336, 3584)),
        ("AA", 6, 4, 12, l(16384, 3584)),
        (
            "AAA",
            8,
            5,
            14,
            json!({"type":"circle","radius":12288,"offset":{"forward":6144,"right":0}}),
        ),
        (
            "AAAA",
            8,
            5,
            14,
            json!({"type":"arc","radius":16384,"half_angle":20480,"offset":{"forward":2048,"right":0}}),
        ),
        (
            "AAAAA",
            10,
            6,
            18,
            json!({"type":"arc","radius":20480,"half_angle":24576,"offset":{"forward":2048,"right":0}}),
        ),
    ];
    for (p, wind, active, rec, shape) in want {
        let ph = phases(step(&t, p));
        assert_eq!(ph.len(), 3, "{p}");
        assert_eq!(
            (&ph[0]["kind"], &ph[0]["ticks"]),
            (&json!("wind_up"), &json!(wind)),
            "{p}"
        );
        assert_eq!(ph[1]["type"], "strike", "{p}");
        assert_eq!(ph[1]["ticks"], active, "{p}");
        assert_eq!(ph[1]["hit_box"], shape, "{p}");
        assert!(ph[1].get("damage").is_none(), "{p} uses the base attack");
        assert_eq!(
            (&ph[2]["kind"], &ph[2]["ticks"]),
            (&json!("recovery"), &json!(rec)),
            "{p}"
        );
    }
}

#[test]
fn the_six_smashes_are_growing_geo_rings_that_hit_each_enemy_once() {
    let t = tuna_tree();
    // (path, outer radius in px, wind_up, recovery)
    let want = [
        ("B", 72, 10, 16),
        ("AB", 90, 11, 18),
        ("AAB", 108, 12, 20),
        ("AAAB", 126, 13, 22),
        ("AAAAB", 144, 14, 24),
        ("AAAAAB", 168, 16, 28),
    ];
    for (p, outer, wind, rec) in want {
        let ph = phases(step(&t, p));
        assert_eq!(ph.len(), 5, "{p}: wind-up, three rings, recovery");
        assert_eq!(
            (&ph[0]["kind"], &ph[0]["ticks"]),
            (&json!("wind_up"), &json!(wind)),
            "{p}"
        );
        assert_eq!(
            (&ph[4]["kind"], &ph[4]["ticks"]),
            (&json!("recovery"), &json!(rec)),
            "{p}"
        );
        let rings = actives(step(&t, p));
        let radii: Vec<u64> = rings
            .iter()
            .map(|r| r["hit_box"]["radius"].as_u64().unwrap())
            .collect();
        let px = outer * 256;
        assert_eq!(radii, [px / 3, px * 2 / 3, px], "{p}");
        assert!(radii.windows(2).all(|w| w[0] < w[1]), "{p} grows");
        for (i, r) in rings.iter().enumerate() {
            assert_eq!(r["type"], "geo", "{p}");
            assert_eq!(r["damage"], 16000, "{p}");
            assert_eq!(r["ticks"], 3, "{p}");
            assert_eq!(r["hit_box"]["type"], "circle", "{p}");
            assert_eq!(
                r["hit_box"]["offset"],
                json!({"forward":0,"right":0}),
                "{p}"
            );
            if i == 0 {
                assert!(r.get("keeps_hits").is_none(), "{p} first ring");
            } else {
                assert_eq!(r["keeps_hits"], true, "{p} ring {i}");
            }
        }
    }
    assert_eq!(t["dash"]["main"]["attack"]["inline"][1]["type"], "slash");
    assert_eq!(t["dash"]["smash"]["attack"]["inline"][1]["type"], "slash");
}

fn no_element(v: &Value) {
    match v {
        Value::Object(m) => {
            if m.get("kind").is_some_and(|k| k == "active") {
                let t = m["type"].as_str().unwrap();
                assert!(matches!(t, "strike" | "geo" | "slash"), "{t}");
            }
            assert!(m.get("element").is_none());
            m.values().for_each(no_element);
        }
        Value::Array(a) => a.iter().for_each(no_element),
        _ => {}
    }
}

#[test]
fn the_tuna_names_no_element_beyond_geo_strike_and_slash() {
    no_element(&tuna_tree());
    no_element(&tuna_expertise());
    let text = serde_json::to_string(&json!([tuna_tree(), tuna_expertise()])).unwrap();
    for t in ["pyro", "hydro", "electro", "cryo", "anemo", "dendro"] {
        assert!(!text.to_lowercase().contains(t), "{t}");
    }
}

#[test]
fn the_expertise_holds_three_styles_one_choice_per_level_and_the_umbrellas_common_and_base() {
    let e = tuna_expertise();
    let ids: Vec<_> = e["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, STYLES);
    for id in STYLES {
        let s = style(id);
        assert_eq!(option(&s, "upgrade_1")["id"], format!("{id}_up_1"));
        assert_eq!(option(&s, "upgrade_2")["id"], format!("{id}_up_2"));
        assert_eq!(option(&s, "capstone")["id"], format!("{id}_cap"));
    }
    let umbrella = weapon_entry(&bundled("expertise"), "weapon", "giant_umbrella");
    assert_eq!(e["common"], umbrella["common"]);
    assert_eq!(e["base"], umbrella["base"]);
    let level = |id: &str, l: &str| kinds(&option(&style(id), l));
    assert_eq!(
        kinds(&style("spring_tide")),
        ["replace_step", "gauge", "spirit"]
    );
    for l in ["upgrade_1", "upgrade_2", "capstone"] {
        assert_eq!(level("spring_tide", l), ["spirit"], "{l}");
        assert_eq!(level("encore", l), ["encore"], "{l}");
        assert_eq!(level("down_specialist", l), ["knockdown_steps"], "{l}");
    }
    assert_eq!(kinds(&style("encore")), ["encore"]);
    assert_eq!(
        kinds(&style("down_specialist")),
        ["knockdown_steps", "down_bonus_pct", "smash_damage_pct"]
    );
}

#[test]
fn the_tuna_names_sixteen_kinds_and_the_pack_loads_its_tree_and_styles() {
    let ex = Expertise::bundled();
    let w = ex
        .weapons()
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the Tuna's expertise");
    let mut per_style = vec![];
    for s in &w.styles {
        per_style.push(
            s.kinds
                .iter()
                .chain(s.upgrade_1.iter().flat_map(|o| o.kinds.iter()))
                .chain(s.upgrade_2.iter().flat_map(|o| o.kinds.iter()))
                .chain(s.capstone.iter().flat_map(|o| o.kinds.iter()))
                .count(),
        );
    }
    // Spring Tide 6, Encore 4, Down Specialist 6 (the smash damage percent is the sixth).
    assert_eq!(per_style, [6, 4, 6]);
    assert_eq!(per_style.iter().sum::<usize>(), 16);

    let content = Pack::bundled().content();
    let weapons = content.weapons();
    let trees: Vec<_> = weapons.tree_ids(WEAPON).map(|t| t.as_str()).collect();
    assert_eq!(trees, ["giant_tuna_base"], "one tree");
    assert!(weapons.tree(WEAPON, Some("giant_tuna_base")).is_some());
    let loaded = content.expertise().weapon(&WEAPON.into()).expect("loaded");
    let ids: Vec<_> = loaded.styles.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, STYLES);
}

#[test]
fn spring_tide_charges_every_smash_fills_a_gauge_and_raises_the_spirit() {
    let s = style("spring_tide");
    let k = s["kinds"].as_array().unwrap();
    // The grant: the group of smashes, two charge levels, each ring three `keeps_hits` phases.
    assert_eq!(k[0]["step"], "smashes");
    let charge = &k[0]["grant"]["charge"];
    assert_eq!(charge["max_ticks"], 90);
    let levels = charge["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 2);
    assert_eq!(levels[0]["at_ticks"], 30);
    assert_eq!(levels[1]["at_ticks"], 60);
    for l in levels {
        assert_eq!(l["perfect_pct"], 50);
        let rings = actives(&json!({ "attack": l["attack"] }));
        assert_eq!(rings.len(), 3);
        assert!(rings[0].get("keeps_hits").is_none());
        assert_eq!(rings[1]["keeps_hits"], true);
        assert_eq!(rings[2]["keeps_hits"], true);
        assert!(rings.iter().all(|r| r["type"] == "geo"));
    }
    let gauge = &k[1];
    for (key, v) in [
        ("max", 100),
        ("per_step", 3),
        ("step_cap", 3),
        ("per_smash_hit", 1),
        ("smash_cap", 10),
    ] {
        assert_eq!(gauge[key], v, "{key}");
    }
    assert_eq!(gauge["spend"]["type"], "full_smash");
    // The surge differs from every base attack, has the 8 phases the cap allows and three rings.
    let surge = &gauge["spend"]["attack"];
    assert_eq!(surge["inline"].as_array().unwrap().len(), 8);
    let tree = tuna_tree();
    let mut base = vec![
        tree["combo"]["smash"]["attack"].clone(),
        tree["dash"]["main"]["attack"].clone(),
        tree["dash"]["smash"]["attack"].clone(),
    ];
    for p in [
        "A", "AA", "AAA", "AAAA", "AAAAA", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB",
    ] {
        base.push(step(&tree, p)["attack"].clone());
    }
    assert!(base.iter().all(|a| a != surge));
    let forwards: Vec<u64> = actives(&json!({ "attack": surge }))
        .iter()
        .map(|a| a["hit_box"]["offset"]["forward"].as_u64().unwrap())
        .collect();
    assert_eq!(forwards, [20480, 20480, 40960, 40960, 61440, 61440]);

    let spirit = &k[2];
    assert_eq!(spirit["decay_ticks"], 1200);
    let lv = spirit["levels"].as_array().unwrap();
    assert_eq!(lv[0], json!([{ "type": "extra_presses", "presses": 1 }]));
    assert_eq!(
        lv[1],
        json!([{ "type": "extra_presses", "presses": 2 }, { "type": "range_pct", "pct": 20 }])
    );
    assert_eq!(
        lv[2],
        json!([
            { "type": "extra_presses", "presses": 3 },
            { "type": "smash_repeat", "repeats": [{ "after_ticks": 20, "repeat_pct": 60 }] }
        ])
    );
    let up1 = &option(&s, "upgrade_1")["kinds"][0];
    assert_eq!(up1["decay_ticks"], 1800);
    let up2 = &option(&s, "upgrade_2")["kinds"][0];
    assert_eq!(
        (&up2["decay_ticks"], &up2["raise_per_smash"]),
        (&json!(1800), &json!(2))
    );
    let cap = &option(&s, "capstone")["kinds"][0];
    assert_eq!(cap["decay_ticks"], 1800);
    assert_eq!(
        cap["levels"][2],
        json!([{ "type": "smash_repeat", "repeats": [
            { "after_ticks": 20, "repeat_pct": 60 },
            { "after_ticks": 40, "repeat_pct": 60, "min_charge_level": 2 }
        ] }])
    );
}

#[test]
fn encore_enters_the_finishing_smash_deeper_and_the_rules_name_the_crowd() {
    let s = style("encore");
    let want = [
        (s["kinds"][0].clone(), 2, 180, false),
        (option(&s, "upgrade_1")["kinds"][0].clone(), 3, 180, false),
        (option(&s, "upgrade_2")["kinds"][0].clone(), 3, 300, false),
        (option(&s, "capstone")["kinds"][0].clone(), 3, 300, true),
    ];
    for (k, skip, ticks, wave) in want {
        assert_eq!(k["step"], path("AAAAAB"));
        assert_eq!(k["skip_presses"], skip);
        assert_eq!(k["ticks"], ticks);
        assert_eq!(k["speed_pct"], 25);
        if wave {
            assert_eq!(k["wave_presses"], 1);
        } else {
            assert!(k.get("wave_presses").is_none());
        }
    }
    assert_eq!(bundled("rules")["sweep_min_enemies"], 5);
}

#[test]
fn down_specialist_knocks_down_the_deep_smashes_and_adds_a_second_hit_at_the_capstone() {
    let s = style("down_specialist");
    assert_eq!(
        s["kinds"][0],
        json!({ "type": "knockdown_steps", "steps": [path("AAAB"), path("AAAAB"), path("AAAAAB")] })
    );
    assert_eq!(
        s["kinds"][1],
        json!({ "type": "down_bonus_pct", "pct": 50 })
    );
    assert_eq!(
        s["kinds"][2],
        json!({ "type": "smash_damage_pct", "pct": 6 })
    );
    assert_eq!(
        option(&s, "upgrade_1")["kinds"][0],
        json!({ "type": "knockdown_steps", "steps": [path("AAB")] })
    );
    assert_eq!(
        option(&s, "upgrade_2")["kinds"][0],
        json!({ "type": "knockdown_steps", "steps": [], "vulnerable_after": 60 })
    );
    assert_eq!(
        option(&s, "capstone")["kinds"][0],
        json!({ "type": "knockdown_steps", "steps": [],
                "second_hit": { "steps": [path("AAAAAB")], "pct": 50 } })
    );
    // `down_bonus_pct` and `smash_damage_pct` only at the style level.
    for l in ["upgrade_1", "upgrade_2", "capstone"] {
        for name in ["down_bonus_pct", "smash_damage_pct"] {
            assert!(
                !kinds(&option(&s, l)).contains(&name.to_string()),
                "{l} {name}"
            );
        }
    }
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
        .expect("the style rows");
    let rows: Vec<_> = row["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["id"].as_str().unwrap(), s["price"].as_u64().unwrap()))
        .collect();
    assert_eq!(rows, STYLES.map(|s| (s, 25000)));
    let ids: Vec<String> = tuna_expertise()["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_string())
        .collect();
    for (id, _) in rows {
        assert!(ids.iter().any(|i| i == id), "{id}");
    }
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
fn the_twelve_ids_have_english_and_korean_text_and_are_introduced_at_version_2() {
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
fn a_solo_time_limit_run_and_a_trial_with_the_tuna_step_600_ticks() {
    for mode in ["time_limit", "trial"] {
        let setup = RunSetup {
            mode: mode.into(),
            weapon: WEAPON.into(),
            sim_version: 2,
            ..RunSetup::default()
        };
        let mut e = Engine::start(&setup).unwrap_or_else(|err| panic!("{mode}: {err:?}"));
        for _ in 0..600 {
            e.step(&[Input::default(), Input::default(), Input::default()]);
        }
        assert_eq!(e.tick(), 600, "{mode}");
    }
}

/// Down Specialist's smashes leave a regular enemy standing, so its knockdown lands on a living
/// one (the style's `smash_damage_pct`): per world the knockdowns on an enemy that had hit points
/// before the step, counted from a combo bot's play. The bounds are test bounds, not content.
#[test]
fn a_down_specialist_smash_knocks_a_living_regular_enemy_down_early() {
    use crate::party_bot::PartyBot;
    use crate::steer_bot::combo_input;
    for seed in 1..=3u64 {
        let setup = common::equip_run::equipment_setup(RunSetup {
            seed,
            weapon: WEAPON.into(),
            unlocked_styles: Some(vec!["down_specialist".into()]),
            ..common::run::time_limit_setup()
        });
        let mut rec = RunRecorder::start_with(&setup, RunContent::bundled()).unwrap();
        let bot = PartyBot::building(1);
        let (mut downs, mut first) = (0u32, None);
        for tick in 0..1500u32 {
            let alive: Vec<_> = rec
                .engine()
                .snapshot()
                .entities
                .iter()
                .filter(|e| e.kind == EntityKind::Enemy && !e.elite && e.hp > 0)
                .map(|e| e.id)
                .collect();
            let mut input = combo_input(rec.engine(), tick);
            input.action = bot.action(rec.engine(), 0, tick);
            rec.step(&[input, Default::default(), Default::default()])
                .unwrap();
            for e in rec.engine().events() {
                if let DomainEvent::StatusApplied {
                    status,
                    source: Some(_),
                    target,
                    ..
                } = e
                    && status.as_str() == "knocked_down"
                    && alive.contains(target)
                {
                    downs += 1;
                    first.get_or_insert(tick);
                }
            }
        }
        assert!(
            downs >= 8,
            "world {seed}: {downs} knockdowns on a living regular enemy in 1500 ticks"
        );
        assert!(
            first.is_some_and(|t| t <= 800),
            "world {seed}: the first knockdown at {first:?}"
        );
        assert_eq!(rec.engine().outcome(), Outcome::Running, "world {seed}");
    }
}

#[test]
fn the_other_two_tuna_styles_keep_their_smash_damage() {
    let named = |style: &Value| -> Vec<(String, Value)> {
        let mut found = vec![];
        let mut all = vec![style["kinds"].clone()];
        for l in ["upgrade_1", "upgrade_2", "capstone"] {
            for o in style[l].as_array().unwrap() {
                all.push(o["kinds"].clone());
            }
        }
        for list in all {
            for k in list.as_array().unwrap() {
                if k["type"] == "smash_damage_pct" {
                    found.push((style["id"].as_str().unwrap().to_string(), k.clone()));
                }
            }
        }
        found
    };
    assert!(named(&style("spring_tide")).is_empty());
    assert!(named(&style("encore")).is_empty());
    let down = named(&style("down_specialist"));
    assert_eq!(
        down,
        [(
            "down_specialist".to_string(),
            json!({ "type": "smash_damage_pct", "pct": 6 })
        )]
    );
    assert_eq!(
        style("down_specialist")["kinds"][2],
        json!({ "type": "smash_damage_pct", "pct": 6 }),
        "at the style's own level"
    );
    let file = bundled("expertise");
    for w in file["weapons"].as_array().unwrap() {
        if w["weapon"] == WEAPON {
            continue;
        }
        assert!(
            !w.to_string().contains("smash_damage_pct"),
            "{}",
            w["weapon"]
        );
    }
    // The rings still deal 16000 (the six smashes' test reads the shape).
    let tree = tuna_tree().to_string();
    assert!(tree.contains("16000"));
}
