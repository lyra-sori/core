//! The Umbrella in the bundled pack: its registry entry, its plain base tree, its three styles with
//! their kinds and the spin, the Star Chart rows and the text of its twelve IDs. Every test reads the bundled
//! content, never the content from before the weapons moved.

use crate::common;
use serde_json::{Value, json};
use stella_rain_core::engine::Engine;
use stella_rain_core::event::Press;
use stella_rain_core::expertise::{Expertise, MAX_STEP_REPEATS, StyleKind};
use stella_rain_core::input::Input;
use stella_rain_core::pack::{self, Pack};
use stella_rain_core::registry::{ENTRIES, Kind, find};
use stella_rain_core::run_setup::RunSetup;
use stella_rain_core::weapon::ContentFieldName;
use stella_rain_core::weapons::Weapons;

const WEAPON: &str = "giant_umbrella";
const STYLES: [&str; 3] = ["rune_bloom", "parry_plunge", "rain_dance"];

fn bundled(name: &str) -> Value {
    serde_json::from_slice(common::bundled_file(name)).expect(name)
}

fn umbrella_tree() -> Value {
    let file = bundled("weapons");
    let weapon = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == WEAPON)
        .expect("the Umbrella is in the weapons file")
        .clone();
    assert_eq!(weapon["trees"].as_array().unwrap().len(), 1);
    assert_eq!(weapon["trees"][0]["id"], "giant_umbrella_base");
    weapon["trees"][0]["weapon"].clone()
}

fn umbrella_expertise() -> Value {
    let file = bundled("expertise");
    file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Umbrella is in the expertise file")
        .clone()
}

fn style(id: &str) -> Value {
    umbrella_expertise()["styles"]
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

#[test]
fn the_registry_introduces_the_umbrella_at_version_2_and_the_older_weapons_keep_their_version() {
    assert_eq!(find(ENTRIES, Kind::Weapon, WEAPON).unwrap().introduced, 2);
    assert_eq!(
        find(ENTRIES, Kind::Weapon, "giant_yo_yo")
            .unwrap()
            .introduced,
        2
    );
    for id in ["giant_hammer", "giant_sword"] {
        assert_eq!(
            find(ENTRIES, Kind::Weapon, id).unwrap().introduced,
            1,
            "{id}"
        );
    }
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

fn no_element(v: &Value) {
    match v {
        Value::Object(m) => {
            if let Some(t) = m.get("type").and_then(Value::as_str) {
                assert!(!matches!(t, "fire" | "ice" | "poison" | "lightning"), "{t}");
            }
            if m.get("kind").is_some_and(|k| k == "active") {
                assert!(
                    m["type"] == "pierce" || m["type"] == "strike",
                    "{}",
                    m["type"]
                );
            }
            assert!(m.get("element").is_none());
            m.values().for_each(no_element);
        }
        Value::Array(a) => a.iter().for_each(no_element),
        _ => {}
    }
}

/// How many `active` phases a value holds, however deep.
fn count_actives(v: &Value) -> usize {
    match v {
        Value::Object(m) => {
            usize::from(m.get("kind").is_some_and(|k| k == "active"))
                + m.values().map(count_actives).sum::<usize>()
        }
        Value::Array(a) => a.iter().map(count_actives).sum(),
        _ => 0,
    }
}

#[test]
fn no_attack_of_any_style_names_an_element() {
    // The charge levels (and the second level's two phases) of Rune Bloom's AA, and its
    // `full_smash` spin: the only attacks the styles carry. Counted, so a walk that
    // reached none of them cannot pass.
    let mut seen = 0;
    for id in STYLES {
        let s = style(id);
        no_element(&s);
        seen += count_actives(&s);
    }
    // Charge level 1 (1 phase), level 2 (2 phases), the spin (1 phase).
    assert_eq!(seen, 4, "active phases the styles carry");
    assert_eq!(count_actives(&style("rune_bloom")), 4);
}

#[test]
fn the_weapons_file_lists_the_umbrella_in_registry_order_and_its_base_tree_is_plain() {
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
            "giant_umbrella",
            "giant_yo_yo"
        ]
    );

    let t = umbrella_tree();
    for key in ["smash", "size_stacks", "press_factor", "charge", "hold"] {
        assert!(t.get(key).is_none(), "{key}");
    }
    assert_eq!(t["window_ticks"], 36);
    assert_eq!(t["dash_strike_ticks"], 10);
    // ADR-SIM-9: the plain base holds no charge and no hold on any step.
    walk_plain(&t["combo"]["main"], "A");
    walk_plain(&t["combo"]["smash"], "B");
    // The counter's carrier is the dash branch, which the pack check cannot see.
    for key in ["main", "smash"] {
        assert!(t["dash"][key]["attack"]["inline"].is_array(), "dash.{key}");
        walk_plain(&t["dash"][key], key);
    }
    no_element(&t);
}

#[test]
fn the_five_normals_thrust_and_sweep_with_the_planned_shapes_and_timings() {
    let t = umbrella_tree();
    // (path, type, wind_up, active, recovery, shape)
    let want = [
        (
            "A",
            "pierce",
            6,
            4,
            10,
            json!({"type":"line","length":14336,"width":4096,"offset":{"forward":0,"right":0},"angle":0}),
        ),
        (
            "AA",
            "pierce",
            6,
            4,
            12,
            json!({"type":"line","length":16384,"width":4096,"offset":{"forward":0,"right":0},"angle":0}),
        ),
        (
            "AAA",
            "strike",
            8,
            5,
            14,
            json!({"type":"arc","radius":14336,"half_angle":16384,"offset":{"forward":2048,"right":0}}),
        ),
        (
            "AAAA",
            "pierce",
            8,
            4,
            14,
            json!({"type":"line","length":18432,"width":5120,"offset":{"forward":0,"right":0},"angle":0}),
        ),
        (
            "AAAAA",
            "strike",
            10,
            6,
            18,
            json!({"type":"arc","radius":18432,"half_angle":24576,"offset":{"forward":2048,"right":0}}),
        ),
    ];
    for (path, ty, wind, active, rec, shape) in want {
        let s = step(&t, path);
        let p = phases(s);
        assert_eq!(p.len(), 3, "{path}");
        assert_eq!(
            (p[0]["kind"].clone(), p[0]["ticks"].clone()),
            (json!("wind_up"), json!(wind)),
            "{path}"
        );
        assert_eq!(p[1]["type"], ty, "{path}");
        assert_eq!(p[1]["ticks"], active, "{path}");
        assert_eq!(p[1]["hit_box"], shape, "{path}");
        assert!(p[1].get("damage").is_none(), "{path} uses the base attack");
        assert_eq!(
            (p[2]["kind"].clone(), p[2]["ticks"].clone()),
            (json!("recovery"), json!(rec)),
            "{path}"
        );
    }
}

#[test]
fn the_six_smashes_carry_their_damage_and_the_double_thrust_has_two_phases() {
    let t = umbrella_tree();
    let want = [
        ("B", 14000),
        ("AB", 18000),
        ("AAB", 22000),
        ("AAAB", 26000),
        ("AAAAB", 32000),
        ("AAAAAB", 42000),
    ];
    for (path, damage) in want {
        let total: u64 = actives(step(&t, path))
            .iter()
            .map(|a| a["damage"].as_u64().unwrap())
            .sum();
        assert_eq!(total, damage, "{path}");
    }
    assert_eq!(actives(step(&t, "AAAAB")).len(), 2);
    // Each phase on its own: a sum of 32000 would also hold for 20000 and 12000.
    let phase_damage: Vec<u64> = actives(step(&t, "AAAAB"))
        .iter()
        .map(|a| a["damage"].as_u64().unwrap())
        .collect();
    assert_eq!(phase_damage, [16000, 16000], "AAAAB's two phases");
    for path in ["B", "AB", "AAB", "AAAB", "AAAAAB"] {
        assert_eq!(actives(step(&t, path)).len(), 1, "{path}");
    }
    let types: Vec<_> = ["B", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB"]
        .iter()
        .map(|p| {
            actives(step(&t, p))[0]["type"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(
        types,
        ["pierce", "strike", "pierce", "strike", "pierce", "strike"]
    );
    assert!(t["dash"]["main"].is_object() && t["dash"]["smash"].is_object());
}

#[test]
fn the_expertise_holds_three_styles_with_one_choice_per_level() {
    let e = umbrella_expertise();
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
    let level = |id: &str, l: &str| kinds(&option(&style(id), l));
    assert_eq!(
        kinds(&style("rune_bloom")),
        ["replace_step", "gauge", "spirit"]
    );
    assert_eq!(level("rune_bloom", "upgrade_1"), ["spirit"]);
    assert_eq!(level("rune_bloom", "upgrade_2"), ["area_bonus"]);
    assert_eq!(level("rune_bloom", "capstone"), ["spirit"]);
    assert_eq!(
        kinds(&style("parry_plunge")),
        ["smash_effect", "counter_bonus"]
    );
    for l in ["upgrade_1", "upgrade_2", "capstone"] {
        assert_eq!(level("parry_plunge", l), ["counter_bonus"], "{l}");
    }
    assert_eq!(kinds(&style("rain_dance")), ["repeat", "repeat"]);
    assert_eq!(level("rain_dance", "upgrade_1"), ["repeat_range_pct"]);
    assert_eq!(level("rain_dance", "upgrade_2"), ["repeat_proc_pct"]);
    assert_eq!(level("rain_dance", "capstone"), ["repeat", "repeat"]);
}

#[test]
fn every_kind_and_effect_an_umbrella_option_names_is_shipped_and_the_pack_loads() {
    assert!(ContentFieldName::LingerOpensWithRunes.shipped());
    let ex = Expertise::bundled();
    let w = ex
        .weapons()
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the Umbrella's expertise");
    let mut seen = 0;
    for s in &w.styles {
        let all = s
            .kinds
            .iter()
            .chain(s.upgrade_1.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.upgrade_2.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.capstone.iter().flat_map(|o| o.kinds.iter()));
        for k in all {
            seen += 1;
            assert!(k.name().shipped(), "{} {:?}", s.id, k.name());
            for (name, at) in StyleKind::effects(k) {
                assert!(name.shipped(), "{} {:?} {at}", s.id, name);
            }
        }
    }
    // Rune Bloom 6, Parry Plunge 5, Rain Dance 6.
    assert_eq!(seen, 17, "kinds named");
}

#[test]
fn the_loaded_pack_resolves_the_umbrellas_tree_and_its_three_styles() {
    let content = Pack::bundled().content();
    let weapons = content.weapons();
    let trees: Vec<_> = weapons.tree_ids(WEAPON).map(|t| t.as_str()).collect();
    assert_eq!(trees, ["giant_umbrella_base"], "one tree");
    assert!(weapons.tree(WEAPON, None).is_some(), "the first tree");
    assert!(
        weapons.tree(WEAPON, Some("giant_umbrella_base")).is_some(),
        "the base tree by id"
    );
    let ex = content
        .expertise()
        .weapon(&WEAPON.into())
        .expect("the Umbrella's expertise in the loaded pack");
    let ids: Vec<_> = ex.styles.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, STYLES, "three styles, in order");
    // Kinds at the style level, then one option at each of the three levels above it.
    let kinds_of = |id: &str| {
        let s = ex.styles.iter().find(|s| s.id.as_str() == id).unwrap();
        assert_eq!(
            (s.upgrade_1.len(), s.upgrade_2.len(), s.capstone.len()),
            (1, 1, 1),
            "{id}"
        );
        s.kinds.len()
    };
    assert_eq!(STYLES.map(kinds_of), [3, 2, 2]);
}

#[test]
fn rune_bloom_charges_the_second_strike_and_its_spin_opens_with_the_runes() {
    let s = style("rune_bloom");
    let k = s["kinds"].as_array().unwrap();
    let grant = &k[0];
    assert_eq!(grant["step"], json!(["main", "main"]));
    let charge = &grant["grant"]["charge"];
    assert_eq!(charge["max_ticks"], 90);
    let levels = charge["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 2);
    assert_eq!(levels[0]["at_ticks"], 20);
    assert_eq!(levels[1]["at_ticks"], 50);
    for l in levels {
        assert_eq!(l["perfect_pct"], 50);
    }
    assert_eq!(actives(&json!({ "attack": levels[1]["attack"] })).len(), 2);

    let gauge = &k[1];
    for (key, v) in [
        ("max", 100),
        ("per_step", 3),
        ("per_rune", 2),
        ("step_cap", 5),
    ] {
        assert_eq!(gauge[key], v, "{key}");
    }
    assert!(gauge.get("outer_half_pct").is_none());
    assert_eq!(gauge["spend"]["type"], "full_smash");
    let spin = &gauge["spend"]["attack"];
    let tree = umbrella_tree();
    let mut base = vec![
        tree["combo"]["smash"]["attack"].clone(),
        tree["dash"]["main"]["attack"].clone(),
        tree["dash"]["smash"]["attack"].clone(),
    ];
    for path in [
        "A", "AA", "AAA", "AAAA", "AAAAA", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB",
    ] {
        base.push(step(&tree, path)["attack"].clone());
    }
    assert!(base.iter().all(|a| a != spin));
    let lingers: Vec<_> = spin["inline"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p.get("linger"))
        .collect();
    assert_eq!(lingers.len(), 1);
    assert_eq!(
        *lingers[0],
        json!({
            "anchor": "player", "ticks": 180, "rate_ticks": 20,
            "shape": { "type": "circle", "radius": 18432 },
            "damage_pct": 30, "cuts_orbs": true, "proc_pct": 30,
            "opens_with_runes": true
        })
    );

    let aaaaab = json!(["main", "main", "main", "main", "main", "smash"]);
    let spirit = &k[2];
    assert_eq!(spirit["decay_ticks"], 1200);
    assert_eq!(
        spirit["levels"],
        json!([
            [{ "type": "rune_cooldown_pct", "pct": 33 }],
            [{ "type": "rune_cooldown_pct", "pct": 100 }],
            [
                { "type": "rune_cooldown_pct", "pct": 100 },
                { "type": "rune_surge", "steps": [aaaaab] }
            ]
        ])
    );
    assert_eq!(option(&s, "upgrade_1")["kinds"][0]["decay_ticks"], 1800);
    assert_eq!(
        option(&s, "upgrade_2")["kinds"][0],
        json!({ "type": "area_bonus", "proc_pct": 100 })
    );
    let cap = &option(&s, "capstone")["kinds"][0];
    assert_eq!(cap["decay_ticks"], 1800);
    assert_eq!(
        cap["levels"][2],
        json!([{ "type": "rune_surge", "steps": [aaaaab, ["main", "main"]] }])
    );
}

#[test]
fn parry_plunge_knocks_back_and_widens_its_window_adding_one_effect_at_a_time() {
    let s = style("parry_plunge");
    assert_eq!(
        s["kinds"][0],
        json!({ "type": "smash_effect",
                "effect": { "type": "knockback", "distance": 8192, "ticks": 8 } })
    );
    let main = &s["kinds"][1];
    assert_eq!(main["window_ticks"], 30);
    assert_eq!(
        main["effects"],
        json!([
            { "type": "damage_pct", "pct": 100 },
            { "type": "stagger_pct", "pct": 300 },
            { "type": "stun_ticks", "ticks": 45 },
            { "type": "clear_bullets", "radius_px": 96 }
        ])
    );
    let up1 = &option(&s, "upgrade_1")["kinds"][0];
    assert_eq!(
        (up1["window_ticks"].clone(), up1["effects"].clone()),
        (json!(34), json!([]))
    );
    let up2 = &option(&s, "upgrade_2")["kinds"][0];
    assert_eq!(up2["window_ticks"], 34);
    assert_eq!(up2["effects"], json!([{ "type": "fire_runes" }]));
    let cap = &option(&s, "capstone")["kinds"][0];
    assert_eq!(cap["window_ticks"], 34);
    assert_eq!(cap["effects"], json!([{ "type": "refund_evade" }]));
}

#[test]
fn rain_dance_repeats_every_normal_and_the_capstone_adds_two_on_the_fifth() {
    let s = style("rain_dance");
    for (i, (after, pct)) in [(8, 50), (16, 40)].into_iter().enumerate() {
        let r = &s["kinds"][i];
        assert_eq!(r["step"], "normals");
        assert_eq!(r["after_ticks"], after);
        assert_eq!(r["repeat_pct"], pct);
        assert_eq!(r["anchor"], "place");
        assert_eq!(r["proc_pct"], 30);
    }
    assert_eq!(
        option(&s, "upgrade_1")["kinds"][0],
        json!({ "type": "repeat_range_pct", "pct": 20 })
    );
    assert_eq!(
        option(&s, "upgrade_2")["kinds"][0],
        json!({ "type": "repeat_proc_pct", "proc_pct": 50 })
    );
    // The up 2 stamp does not reach the capstone's repeats (`RepeatProcPct`'s doc): they keep 30.
    let cap = option(&s, "capstone");
    for (i, (after, pct)) in [(24, 30), (32, 20)].into_iter().enumerate() {
        let r = &cap["kinds"][i];
        assert_eq!(r["step"], json!(["main", "main", "main", "main", "main"]));
        assert_eq!(r["after_ticks"], after);
        assert_eq!(r["repeat_pct"], pct);
        assert_eq!(r["anchor"], "place");
        assert_eq!(r["proc_pct"], 30);
    }
}

#[test]
fn rain_dance_folds_aaaaa_to_four_repeats_in_the_loaded_pack() {
    // The fold, read from the loaded pack: the repeats a style's path puts on one step are those of
    // its style level and its three upgrade levels whose `step` names that step (a group names each
    // normal). AAAAA gets the normals' two and the capstone's two: four, the most a step holds.
    let loaded = Pack::bundled()
        .content()
        .expertise()
        .weapon(&WEAPON.into())
        .expect("the Umbrella's expertise in the loaded pack")
        .styles
        .iter()
        .find(|s| s.id.as_str() == "rain_dance")
        .expect("rain_dance in the loaded pack");
    // One option per level, so summing every option of a level is the one a player takes.
    for level in [&loaded.upgrade_1, &loaded.upgrade_2, &loaded.capstone] {
        assert_eq!(level.len(), 1);
    }
    let repeats_on = |presses: &[Press]| {
        loaded
            .kinds
            .iter()
            .chain(
                [&loaded.upgrade_1, &loaded.upgrade_2, &loaded.capstone]
                    .into_iter()
                    .flat_map(|l| l.iter().flat_map(|o| o.kinds.iter())),
            )
            .filter(|k| matches!(k, StyleKind::Repeat { step, .. } if step.members().iter().any(|m| m == presses)))
            .count()
    };
    assert_eq!(
        repeats_on(&[Press::Main; 5]),
        4,
        "AAAAA folds to four repeats"
    );
    assert_eq!(repeats_on(&[Press::Main; 5]), MAX_STEP_REPEATS);
    for n in 1..5 {
        assert_eq!(
            repeats_on(&vec![Press::Main; n]),
            2,
            "{n} presses: the normals' two"
        );
    }
    assert_eq!(
        repeats_on(&[Press::Main, Press::Smash]),
        0,
        "no smash repeats"
    );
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
    let ids: Vec<String> = umbrella_expertise()["styles"]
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
fn a_solo_time_limit_run_and_a_trial_with_the_umbrella_step_600_ticks() {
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
