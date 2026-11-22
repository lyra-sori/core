//! The Yo-Yo in the bundled pack: its registry entry, its plain base tree, its three styles with
//! their kinds, the Star Chart rows and the text of its twelve IDs. Every test reads the bundled
//! content, never the content from before the weapons moved.

use crate::common;
use serde_json::{Value, json};
use stella_rain_core::attack::{LingerNode, ZoneShape};
use stella_rain_core::engine::Engine;
use stella_rain_core::expertise::{Expertise, MAX_STEP_REPEATS, StyleKind};
use stella_rain_core::input::Input;
use stella_rain_core::pack::{self, Pack};
use stella_rain_core::registry::{ENTRIES, Kind, find};
use stella_rain_core::run_setup::RunSetup;
use stella_rain_core::weapons::Weapons;

const WEAPON: &str = "giant_yo_yo";
const STYLES: [&str; 3] = ["big_top", "counter_snap", "echo_string"];

fn bundled(name: &str) -> Value {
    serde_json::from_slice(common::bundled_file(name)).expect(name)
}

fn yo_yo_tree() -> Value {
    let file = bundled("weapons");
    let weapon = file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == WEAPON)
        .expect("the Yo-Yo is in the weapons file")
        .clone();
    assert_eq!(weapon["trees"].as_array().unwrap().len(), 1);
    assert_eq!(weapon["trees"][0]["id"], "giant_yo_yo_base");
    weapon["trees"][0]["weapon"].clone()
}

fn yo_yo_expertise() -> Value {
    let file = bundled("expertise");
    file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Yo-Yo is in the expertise file")
        .clone()
}

fn style(id: &str) -> Value {
    yo_yo_expertise()["styles"]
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
fn the_registry_introduces_the_yo_yo_at_version_2_and_the_others_stay_at_1() {
    assert_eq!(find(ENTRIES, Kind::Weapon, WEAPON).unwrap().introduced, 2);
    for id in ["giant_hammer", "giant_sword"] {
        assert_eq!(
            find(ENTRIES, Kind::Weapon, id).unwrap().introduced,
            1,
            "{id}"
        );
    }
}

#[test]
fn the_weapons_file_holds_the_yo_yo_with_a_plain_base_tree() {
    let w = Weapons::parse(
        common::bundled_file("weapons"),
        stella_rain_core::version::Versions::CURRENT,
    )
    .expect("the bundled weapons parse");
    let ids: Vec<_> = w.ids().map(|i| i.as_str()).collect();
    // In registry order (sorted by ID): the Umbrella comes before the Yo-Yo.
    assert_eq!(
        ids,
        [
            "giant_hammer",
            "giant_sword",
            "giant_umbrella",
            "giant_yo_yo"
        ]
    );

    let t = yo_yo_tree();
    assert_eq!(
        t["size_stacks"],
        json!({ "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 })
    );
    assert_eq!(
        t["smash"],
        json!({ "type": "pull", "distance": 10240, "ticks": 8 })
    );
    assert_eq!(t["window_ticks"], 20);
    assert_eq!(t["dash_strike_ticks"], 12);

    // ADR-SIM-9: the plain base holds no charge and no hold on any step; Big Top grants the B charge.
    fn walk(s: &Value, at: &str) {
        assert!(s.get("charge").is_none(), "charge on {at}");
        assert!(s.get("hold").is_none(), "hold on {at}");
        for key in ["main", "smash"] {
            if let Some(n) = s["next"].get(key) {
                walk(n, &format!("{at}{key}"));
            }
        }
    }
    walk(&t["combo"]["main"], "A");
    walk(&t["combo"]["smash"], "B");
    for key in ["main", "smash"] {
        assert!(t["dash"][key].is_object(), "dash.{key}");
        assert!(t["dash"][key].get("charge").is_none());
        assert!(t["dash"][key].get("hold").is_none());
    }
    assert!(t.get("press_factor").is_none());
}

#[test]
fn the_five_throws_strike_out_and_back_with_the_planned_reach() {
    let t = yo_yo_tree();
    // (path, radius px, forward reach px)
    let want = [
        ("A", 28, 48),
        ("AA", 28, 56),
        ("AAA", 32, 64),
        ("AAAA", 36, 64),
        ("AAAAA", 40, 72),
    ];
    for (path, radius, reach) in want {
        let a = actives(step(&t, path));
        assert_eq!(a.len(), 2, "{path} has two active phases");
        for phase in a {
            assert_eq!(phase["hit_box"]["type"], "circle", "{path}");
            assert_eq!(phase["hit_box"]["radius"], radius * 256, "{path}");
            assert_eq!(phase["hit_box"]["offset"]["forward"], reach * 256, "{path}");
            assert_eq!(phase["hit_box"]["offset"]["right"], 0, "{path}");
            assert_eq!(phase["type"], "strike", "{path}");
            assert!(phase.get("damage").is_none(), "{path} uses the base attack");
        }
    }
}

#[test]
fn the_six_smashes_carry_their_damage_and_the_dash_branch_is_there_for_the_counter() {
    let t = yo_yo_tree();
    let want = [
        ("B", 16000),
        ("AB", 18000),
        ("AAB", 22000),
        ("AAAB", 26000),
        ("AAAAB", 32000),
        ("AAAAAB", 42000),
    ];
    for (path, damage) in want {
        let a = actives(step(&t, path));
        assert_eq!(a.len(), 1, "{path}");
        assert_eq!(a[0]["damage"], damage, "{path}");
    }
    // The counter bonus needs the dash branch and `fill_size_stacks` needs the base's size stacks;
    // the pack check sees neither the run's perfect evade nor the dash branch.
    assert!(t["dash"]["main"]["attack"]["inline"].is_array());
    assert!(t["dash"]["smash"]["attack"]["inline"].is_array());
    assert!(t["size_stacks"].is_object());
}

#[test]
fn the_expertise_holds_three_styles_with_one_choice_per_level() {
    let e = yo_yo_expertise();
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
    // Kind names per level, exactly the plan's table.
    let level = |id: &str, l: &str| kinds(&option(&style(id), l));
    assert_eq!(
        kinds(&style("big_top")),
        ["replace_step", "gauge", "spirit"]
    );
    assert_eq!(level("big_top", "upgrade_1"), ["spirit"]);
    assert_eq!(level("big_top", "upgrade_2"), ["area_bonus"]);
    assert_eq!(level("big_top", "capstone"), ["spirit"]);
    assert_eq!(kinds(&style("counter_snap")), ["counter_bonus"]);
    for l in ["upgrade_1", "upgrade_2", "capstone"] {
        assert_eq!(level("counter_snap", l), ["counter_bonus"], "{l}");
    }
    assert_eq!(
        kinds(&style("echo_string")),
        ["smash_effect", "repeat", "repeat"]
    );
    assert_eq!(level("echo_string", "upgrade_1"), ["repeat_range_pct"]);
    assert_eq!(level("echo_string", "upgrade_2"), ["repeat_size_stack"]);
    assert_eq!(level("echo_string", "capstone"), ["repeat", "repeat"]);
}

#[test]
fn every_kind_and_effect_a_yo_yo_option_names_is_shipped_and_the_pack_loads() {
    let ex = Expertise::bundled();
    let w = ex
        .weapons()
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the Yo-Yo's expertise");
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
    // Big Top 6, Counter Snap 4, Echo String 7.
    assert_eq!(seen, 17, "kinds named");
    assert!(
        Pack::bundled()
            .content()
            .expertise()
            .weapon(&w.weapon)
            .is_some()
    );
}

#[test]
fn big_top_charges_the_smash_and_its_full_gauge_vortex_lingers() {
    let s = style("big_top");
    let k = s["kinds"].as_array().unwrap();
    let grant = &k[0];
    assert_eq!(grant["step"], json!(["smash"]));
    let charge = &grant["grant"]["charge"];
    assert_eq!(charge["max_ticks"], 90);
    assert_eq!(charge["levels"].as_array().unwrap().len(), 2);

    let gauge = &k[1];
    for (key, v) in [
        ("max", 100),
        ("per_step", 3),
        ("step_cap", 4),
        ("outer_half_pct", 50),
    ] {
        assert_eq!(gauge[key], v, "{key}");
    }
    assert_eq!(gauge["spend"]["type"], "full_smash");
    let vortex = &gauge["spend"]["attack"];
    // The full-gauge attack differs from every base attack.
    let tree = yo_yo_tree();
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
    assert!(base.iter().all(|a| a != vortex));
    let lingers: Vec<_> = vortex["inline"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p.get("linger"))
        .collect();
    assert_eq!(lingers.len(), 1);
    assert_eq!(
        *lingers[0],
        json!({
            "anchor": "place", "ticks": 180, "rate_ticks": 15,
            "shape": { "type": "circle", "radius": 20480 },
            "damage_pct": 20, "pull": 2048
        })
    );

    let spirit = &k[2];
    assert_eq!(spirit["decay_ticks"], 1200);
    assert_eq!(
        spirit["levels"],
        json!([
            [{ "type": "size_stack_cap", "stacks": 1 }],
            [{ "type": "size_stack_ticks_pct", "pct": 50 }],
            [{ "type": "normal_pull", "distance": 2048, "ticks": 8 }]
        ])
    );
    assert_eq!(option(&s, "upgrade_1")["kinds"][0]["decay_ticks"], 1800);
    assert_eq!(
        option(&s, "upgrade_2")["kinds"][0],
        json!({ "type": "area_bonus", "ticks_pct": 33, "range_pct": 20 })
    );
    let cap = &option(&s, "capstone")["kinds"][0];
    assert_eq!(cap["decay_ticks"], 1800);
    assert_eq!(
        cap["levels"][2],
        json!([{ "type": "size_stacks_per_hit", "stacks": 2 }])
    );

    // The area bonus through AREA-BONUS's helpers: 180 ticks become 240 and 80 px become 96 px.
    let node: LingerNode = serde_json::from_value(lingers[0].clone()).unwrap();
    assert_eq!(node.ticks_with(33), 240);
    assert_eq!(
        node.shape_with(20),
        ZoneShape::Circle {
            radius: stella_rain_core::fixed::Fx(24576)
        }
    );
}

#[test]
fn counter_snap_widens_its_window_and_adds_one_effect_at_a_time() {
    let s = style("counter_snap");
    let main = &s["kinds"][0];
    assert_eq!(main["window_ticks"], 30);
    assert_eq!(
        main["effects"],
        json!([
            { "type": "damage_pct", "pct": 100 },
            { "type": "stagger_pct", "pct": 300 },
            { "type": "stun_ticks", "ticks": 45 },
            { "type": "pull_round", "radius_px": 96, "ticks": 8 }
        ])
    );
    let up1 = &option(&s, "upgrade_1")["kinds"][0];
    assert_eq!(
        (up1["window_ticks"].clone(), up1["effects"].clone()),
        (json!(34), json!([]))
    );
    assert_eq!(
        option(&s, "upgrade_2")["kinds"][0]["effects"],
        json!([{ "type": "fill_size_stacks" }])
    );
    assert_eq!(
        option(&s, "capstone")["kinds"][0]["effects"],
        json!([{ "type": "refund_evade" }])
    );
}

#[test]
fn echo_string_bleeds_and_repeats_along_the_throw() {
    let s = style("echo_string");
    assert_eq!(s["kinds"][0]["effect"], json!({ "type": "bleed" }));
    for (i, (after, pct)) in [(8, 50), (16, 40)].into_iter().enumerate() {
        let r = &s["kinds"][1 + i];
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
        json!({ "type": "repeat_size_stack" })
    );
    // AAAAA folds the two normals repeats and the capstone's two into four, the most a step holds.
    let cap = option(&s, "capstone");
    for (i, after) in [24, 32].into_iter().enumerate() {
        let r = &cap["kinds"][i];
        assert_eq!(r["step"], json!(["main", "main", "main", "main", "main"]));
        assert_eq!(r["after_ticks"], after);
        assert_eq!(r["repeat_pct"], 40);
    }
    let folded = s["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .chain(cap["kinds"].as_array().unwrap())
        .filter(|k| k["type"] == "repeat")
        .count();
    assert_eq!(folded, MAX_STEP_REPEATS);
    assert!(Pack::bundled().content().expertise().weapons().len() >= 3);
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
    let ids: Vec<String> = yo_yo_expertise()["styles"]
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
fn a_solo_time_limit_run_and_a_trial_with_the_yo_yo_step_600_ticks() {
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
