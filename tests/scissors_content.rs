//! The Giant Scissors in the bundled pack: its registry entry, its plain base tree with the snip
//! as the second active phase of every smash, its three styles, the Star Chart rows and the text
//! of its twelve IDs and of the six weapon names (ADR-CONT-1, ADR-CONT-2, ADR-SIM-9). Every test
//! reads the bundled content.

use crate::common;
use serde_json::Value;
use stella_rain_core::engine::Engine;
use stella_rain_core::event::Press;
use stella_rain_core::expertise::{Expertise, MAX_STEP_REPEATS, StyleKind};
use stella_rain_core::input::Input;
use stella_rain_core::pack::{self, Pack};
use stella_rain_core::registry::{ENTRIES, Kind, find};
use stella_rain_core::run_setup::RunSetup;
use stella_rain_core::weapons::Weapons;

const WEAPON: &str = "giant_scissors";
const STYLES: [&str; 3] = ["cutting_edge", "twin_blades", "cross_cut"];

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
        .expect("the Scissors in the weapons file")
        .clone();
    assert_eq!(weapon["trees"].as_array().unwrap().len(), 1);
    assert_eq!(weapon["trees"][0]["id"], "giant_scissors_base");
    weapon["trees"][0]["weapon"].clone()
}

fn expertise() -> Value {
    bundled("expertise")["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Scissors in the expertise file")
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

fn actives(step: &Value) -> Vec<Value> {
    phases(step)
        .into_iter()
        .filter(|p| p["kind"] == "active")
        .collect()
}

fn walk_plain(s: &Value, at: &str) {
    for key in ["charge", "hold", "smash", "size_stacks", "press_factor"] {
        if key == "smash" {
            continue;
        }
        assert!(s.get(key).is_none(), "{key} on {at}");
    }
    for key in ["main", "smash"] {
        if let Some(n) = s["next"].get(key) {
            walk_plain(n, &format!("{at}{key}"));
        }
    }
}

#[test]
fn the_registry_introduces_the_scissors_at_version_2_between_the_hammer_and_the_sword() {
    assert_eq!(find(ENTRIES, Kind::Weapon, WEAPON).unwrap().introduced, 2);
    for id in ["giant_hammer", "giant_sword"] {
        assert_eq!(
            find(ENTRIES, Kind::Weapon, id).unwrap().introduced,
            1,
            "{id}"
        );
    }
    let weapons: Vec<_> = ENTRIES
        .iter()
        .filter(|e| e.kind == Kind::Weapon)
        .map(|e| e.id)
        .collect();
    let mut sorted = weapons.clone();
    sorted.sort();
    assert_eq!(weapons, sorted);
    let at = |id| weapons.iter().position(|w| *w == id).unwrap();
    assert!(at("giant_hammer") < at(WEAPON) && at(WEAPON) < at("giant_sword"));
}

#[test]
fn the_weapons_file_lists_the_scissors_second_and_its_base_tree_is_plain() {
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
    for key in ["smash", "size_stacks", "press_factor", "charge", "hold"] {
        assert!(t.get(key).is_none(), "{key}");
    }
    assert_eq!(t["window_ticks"], 40);
    assert_eq!(t["dash_strike_ticks"], 12);
    assert_eq!(t["assist_range"], 40960);
    walk_plain(&t["combo"]["main"], "A");
    walk_plain(&t["combo"]["smash"], "B");
    for key in ["main", "smash"] {
        assert!(t["dash"][key]["attack"]["inline"].is_array(), "dash.{key}");
        walk_plain(&t["dash"][key], key);
    }
}

#[test]
fn the_five_normals_slash_with_the_planned_shapes_and_carry_no_damage() {
    // (path, wind_up, radius, half_angle, active, recovery)
    let want = [
        ("A", 12, 10240, 20480, 8, 21),
        ("AA", 12, 11264, 20480, 8, 23),
        ("AAA", 14, 12288, 20480, 8, 24),
        ("AAAA", 15, 13312, 20480, 8, 27),
        ("AAAAA", 18, 14336, 24576, 9, 33),
    ];
    let t = tree();
    for (path, wind, radius, half, active, recovery) in want {
        let s = step(&t, path);
        let p = phases(s);
        assert_eq!(p.len(), 3, "{path}");
        assert_eq!(p[0]["kind"], "wind_up");
        assert_eq!(p[0]["ticks"], wind, "{path}");
        assert_eq!(p[1]["kind"], "active");
        assert_eq!(p[1]["type"], "slash", "{path}");
        assert_eq!(p[1]["ticks"], active, "{path}");
        assert!(p[1].get("damage").is_none(), "{path} has no damage key");
        assert_eq!(p[1]["hit_box"]["type"], "arc");
        assert_eq!(p[1]["hit_box"]["radius"], radius, "{path}");
        assert_eq!(p[1]["hit_box"]["half_angle"], half, "{path}");
        assert_eq!(p[1]["hit_box"]["offset"]["forward"], 2048);
        assert_eq!(p[2]["kind"], "recovery");
        assert_eq!(p[2]["ticks"], recovery, "{path}");
    }
}

#[test]
fn each_smash_sweeps_then_snips_and_only_the_snip_makes_the_elite_vulnerable() {
    // (path, wind_up, sweep ticks, radius, half_angle, d, snip ticks, length, width, s, recovery)
    let want = [
        ("B", 18, 6, 11264, 20480, 10000, 5, 14336, 4096, 16000, 30),
        ("AB", 20, 6, 12288, 20480, 12000, 5, 15360, 4096, 20000, 33),
        ("AAB", 21, 6, 13312, 20480, 14000, 5, 16384, 5120, 22000, 36),
        (
            "AAAB", 23, 6, 14336, 22528, 16000, 5, 17408, 5120, 26000, 39,
        ),
        (
            "AAAAB", 24, 8, 15360, 22528, 20000, 5, 18432, 6144, 32000, 42,
        ),
        (
            "AAAAAB", 27, 8, 16384, 24576, 26000, 5, 20480, 6144, 42000, 48,
        ),
    ];
    let t = tree();
    for (path, wind, st, r, half, d, nt, len, width, s, rec) in want {
        let p = phases(step(&t, path));
        assert_eq!(p.len(), 4, "{path}");
        assert_eq!(p[0]["ticks"], wind, "{path}");
        let (sweep, snip) = (&p[1], &p[2]);
        assert_eq!(sweep["type"], "slash");
        assert_eq!(sweep["ticks"], st, "{path}");
        assert_eq!(sweep["damage"], d, "{path}");
        assert_eq!(sweep["hit_box"]["type"], "arc");
        assert_eq!(sweep["hit_box"]["radius"], r, "{path}");
        assert_eq!(sweep["hit_box"]["half_angle"], half, "{path}");
        assert!(sweep.get("vulnerable").is_none(), "{path} sweep");
        assert_eq!(snip["type"], "pierce");
        assert_eq!(snip["ticks"], nt, "{path}");
        assert_eq!(snip["damage"], s, "{path}");
        assert!(s > d, "{path}: the snip is the largest damage");
        assert_eq!(snip["hit_box"]["type"], "line");
        assert_eq!(snip["hit_box"]["length"], len, "{path}");
        assert_eq!(snip["hit_box"]["width"], width, "{path}");
        assert_eq!(snip["hit_box"]["angle"], 0);
        assert!(snip.get("keeps_hits").is_none(), "{path}: its own hit list");
        assert!(snip.get("poise_damage").is_none(), "{path}");
        assert_eq!(snip["vulnerable"]["pct"], 20, "{path}");
        assert_eq!(snip["vulnerable"]["ticks"], 120, "{path}");
        assert_eq!(p[3]["ticks"], rec, "{path}");
    }
    // The dash: a closed thrust on A, a snip on B.
    let dash_main = actives(&t["dash"]["main"]);
    assert_eq!(dash_main.len(), 1);
    assert_eq!(dash_main[0]["type"], "pierce");
    assert!(dash_main[0].get("vulnerable").is_none());
    let dash_smash = actives(&t["dash"]["smash"]);
    assert_eq!(dash_smash.len(), 1);
    assert_eq!(dash_smash[0]["type"], "pierce");
    assert_eq!(dash_smash[0]["damage"], 14000);
    assert_eq!(dash_smash[0]["vulnerable"]["pct"], 20);
    assert_eq!(dash_smash[0]["vulnerable"]["ticks"], 120);
    // No other phase of the tree names the field.
    let text = serde_json::to_string(&t).unwrap();
    assert_eq!(text.matches("\"vulnerable\"").count(), 7);
}

#[test]
fn the_x_is_two_crossing_lines_and_the_second_keeps_the_first_ones_hits() {
    let x = &style("cutting_edge")["kinds"][0]["spend"]["attack"]["inline"];
    let p = x.as_array().unwrap();
    assert_eq!(p.len(), 4);
    assert_eq!(p[0]["ticks"], 14);
    for (i, right, angle) in [(1, -11585, -11520), (2, 11585, 11520)] {
        assert_eq!(p[i]["kind"], "active");
        assert_eq!(p[i]["type"], "slash");
        assert_eq!(p[i]["damage"], 30000);
        assert_eq!(p[i]["ticks"], 3);
        let b = &p[i]["hit_box"];
        assert_eq!(b["type"], "line");
        assert_eq!(b["length"], 32768);
        assert_eq!(b["width"], 4096);
        assert_eq!(b["offset"]["forward"], -1345);
        assert_eq!(b["offset"]["right"], right);
        assert_eq!(b["angle"], angle);
    }
    assert!(p[1].get("keeps_hits").is_none());
    assert_eq!(p[2]["keeps_hits"], true);
    assert_eq!(p[3]["ticks"], 24);
}

#[test]
fn the_expertise_holds_three_styles_with_the_planned_kinds_per_level() {
    let e = expertise();
    let ids: Vec<_> = e["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, STYLES);
    for id in STYLES {
        let s = style(id);
        assert_eq!(s["effect"], "none");
        assert_eq!(option(&s, "upgrade_1")["id"], format!("{id}_up_1"));
        assert_eq!(option(&s, "upgrade_2")["id"], format!("{id}_up_2"));
        assert_eq!(option(&s, "capstone")["id"], format!("{id}_cap"));
    }
    let lv = |id: &str, l: &str| kinds(&option(&style(id), l));
    assert_eq!(kinds(&style("cutting_edge")), ["gauge", "cull"]);
    for l in ["upgrade_1", "upgrade_2", "capstone"] {
        assert_eq!(lv("cutting_edge", l), ["cull"], "{l}");
    }
    assert_eq!(kinds(&style("twin_blades")), ["repeat", "proc_factor"]);
    assert_eq!(lv("twin_blades", "upgrade_1"), ["repeat"]);
    assert_eq!(lv("twin_blades", "upgrade_2"), ["repeat_range_pct"]);
    assert_eq!(lv("twin_blades", "capstone"), ["repeat", "repeat"]);
    assert_eq!(kinds(&style("cross_cut")), ["repeat"]);
    assert_eq!(lv("cross_cut", "upgrade_1"), ["repeat_breaks_orbs"]);
    assert_eq!(lv("cross_cut", "upgrade_2"), ["repeat_poise"]);
    assert_eq!(lv("cross_cut", "capstone"), ["repeat"]);
    let text = serde_json::to_string(&e).unwrap();
    for banned in [
        "replace_step",
        "step_scale",
        "smash_effect",
        "charge_sooner",
    ] {
        assert!(!text.contains(banned), "{banned}");
    }
    assert_eq!(e["common"], expertise_of("giant_tuna")["common"]);
    assert_eq!(e["base"], expertise_of("giant_tuna")["base"]);
}

fn expertise_of(weapon: &str) -> Value {
    bundled("expertise")["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == weapon)
        .unwrap()
        .clone()
}

#[test]
fn each_style_carries_the_stats_of_the_same_type_of_the_other_weapons() {
    for (id, like) in [
        ("cutting_edge", ("giant_sword", "spirit_blade")),
        ("twin_blades", ("giant_sword", "foresight_counter")),
        ("cross_cut", ("giant_sword", "judgement_cut")),
    ] {
        let other = expertise_of(like.0)["styles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == like.1)
            .unwrap()["stats"]
            .clone();
        assert_eq!(style(id)["stats"], other, "{id}");
    }
}

#[test]
fn the_loaded_pack_holds_seventeen_ids_and_cutting_edge_names_five_cull_effects() {
    let ex = Expertise::bundled();
    let w = ex
        .weapons()
        .iter()
        .find(|w| w.weapon.as_str() == WEAPON)
        .expect("the Scissors' expertise");
    let mut seen = 0;
    for s in &w.styles {
        let all = s
            .kinds
            .iter()
            .chain(s.upgrade_1.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.upgrade_2.iter().flat_map(|o| o.kinds.iter()))
            .chain(s.capstone.iter().flat_map(|o| o.kinds.iter()));
        seen += all.count();
    }
    // Cutting Edge 5, Twin Blades 6, Cross-cut 4.
    assert_eq!(seen, 15, "kinds named");
    assert_eq!(w.common.len() + 12, 17);
}

#[test]
fn twin_blades_folds_aaaaa_to_four_repeats_in_the_loaded_pack() {
    let loaded = Pack::bundled()
        .content()
        .expertise()
        .weapon(&WEAPON.into())
        .expect("the Scissors' expertise in the loaded pack")
        .styles
        .iter()
        .find(|s| s.id.as_str() == "twin_blades")
        .expect("twin_blades in the loaded pack");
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
    assert_eq!(repeats_on(&[Press::Main; 5]), MAX_STEP_REPEATS);
    assert_eq!(repeats_on(&[Press::Main; 4]), 2);
    assert_eq!(repeats_on(&[Press::Main, Press::Smash]), 0);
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
    assert_eq!(chart["styles"].as_array().unwrap().len(), 7);
    assert_eq!(chart["weapons"].as_array().unwrap().len(), 6);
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
fn the_twelve_ids_and_six_weapon_names_have_text_in_both_languages_and_are_introduced_at_2() {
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
        for w in [
            "giant_hammer",
            "giant_scissors",
            "giant_sword",
            "giant_tuna",
            "giant_umbrella",
            "giant_yo_yo",
        ] {
            let e = &table[format!("weapons/{w}")];
            let title = e["title"]
                .as_str()
                .unwrap_or_else(|| panic!("{locale} {w}"));
            assert!(
                !title.is_empty() && title.chars().count() <= 32,
                "{locale} {w}"
            );
            assert!(e.get("description").is_none(), "{locale} {w}: title only");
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
fn a_solo_time_limit_run_and_a_trial_with_the_scissors_step_600_ticks() {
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

/// The B smash of the bundled base tree against an elite and a regular enemy standing on the
/// facing axis: the elite 54 pixels ahead (inside the snip's 56, past the sweep's 46) and the
/// regular one 20 pixels ahead (inside both). Returns each one's statuses after `ticks`.
type Statuses = Vec<(String, u32)>;

fn snip_run(ticks: u32, presses: &[u32]) -> (Statuses, Statuses) {
    use common::{START_X, START_Y};
    use serde_json::json;
    use stella_rain_core::snapshot::EntityKind;
    const ELITE_Y: i32 = START_Y - 13_824;
    const REGULAR_Y: i32 = START_Y - 5_120;
    let mut elite = common::enemy(1_000_000, common::hold(START_X, ELITE_Y), json!([]));
    elite["elite"] = json!({ "range": 262_144 });
    let regular = common::enemy(1_000_000, common::hold(START_X, REGULAR_Y), json!([]));
    let waves = vec![
        common::wave(1, 1, 0, elite, START_X, ELITE_Y),
        common::wave(1, 1, 0, regular, START_X, REGULAR_Y),
    ];
    let mut stage = common::armed(
        common::stage_full(18_000, Some(common::far_boss()), waves, vec![]),
        json!({ "inline": tree() }),
    );
    stage.sim_version = 2;
    let mut e = common::bundled_engine(&stage);
    for _ in 0..ticks {
        let smash = presses.contains(&e.tick());
        e.step(&[
            Input {
                smash,
                ..Input::default()
            },
            Input::default(),
            Input::default(),
        ]);
    }
    let statuses = |elite: bool| {
        let snap = e.snapshot();
        let en: Vec<_> = snap
            .entities
            .iter()
            .filter(|x| x.kind == EntityKind::Enemy && x.elite == elite && x.hp > 0)
            .collect();
        assert_eq!(en.len(), 1, "elite={elite}");
        en[0]
            .statuses
            .iter()
            .map(|s| (s.id.as_str().to_string(), s.total))
            .collect::<Vec<_>>()
    };
    (statuses(true), statuses(false))
}

#[test]
fn the_snip_makes_an_elite_vulnerable_for_120_ticks_and_a_regular_enemy_not() {
    let (elite, regular) = snip_run(60, &[10]);
    assert!(
        elite
            .iter()
            .any(|(id, total)| id == "vulnerable" && *total == 120),
        "elite statuses {elite:?}"
    );
    assert!(
        regular.iter().all(|(id, _)| id != "vulnerable"),
        "regular statuses {regular:?}"
    );
    // Without a press nothing happens.
    let (elite, _) = snip_run(60, &[]);
    assert!(elite.iter().all(|(id, _)| id != "vulnerable"), "{elite:?}");
}

// ---- Runs on the bundled pack: an equipped solo run with the Scissors, foes holding still on
// the facing axis (ahead = up the screen), and the picks of one style. ----

use stella_rain_core::event::DomainEvent;
use stella_rain_core::id::{EntityId, PlayerIdx};
use stella_rain_core::input::EquipAction;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::snapshot::EntityKind;

#[derive(Clone, Copy)]
struct Foe {
    elite: bool,
    /// Pixels ahead of the player, and to its right.
    ahead: i32,
    right: i32,
    poise: Option<u32>,
}

fn foe(elite: bool, ahead: i32, right: i32) -> Foe {
    Foe {
        elite,
        ahead,
        right,
        poise: None,
    }
}

/// A run with the Scissors on a stage of `foes` (a million hit points each), the first `picks`
/// tree points of `style` taken.
fn rig(foes: &[Foe], style: Option<&str>, picks: usize) -> Engine {
    use common::{START_X, START_Y};
    use serde_json::json;
    let waves = foes
        .iter()
        .map(|f| {
            let (x, y) = (START_X + f.right * 256, START_Y - f.ahead * 256);
            let mut e = common::enemy(1_000_000, common::hold(x, y), json!([]));
            if f.elite {
                e["elite"] = json!({ "range": 262_144 });
            }
            if let Some(p) = f.poise {
                e["poise"] = json!(p);
            }
            let mut w = common::wave(1, 1, 0, e, x, y);
            w["expertise"] = json!({ "hit": 0, "kill": 10 });
            w
        })
        .collect();
    let mut stage = common::armed(
        common::stage_full(18_000, Some(common::far_boss()), waves, vec![]),
        json!({ "preset": { "id": WEAPON } }),
    );
    stage.sim_version = 2;
    let setup = RunSetup {
        mode: "trial".into(),
        weapon: WEAPON.into(),
        sim_version: 2,
        unlocked_styles: style.map(|s| vec![s.into()]),
        ..RunSetup::default()
    };
    let mut e =
        Engine::new_equipped(&stage, RunContent::bundled(), &setup).expect("the run starts");
    e.script_expertise(PlayerIdx::SOLO, 550).expect("points");
    for _ in 0..picks.max(1) {
        e.step(&[Input::default(), Input::default(), Input::default()]);
        if picks > 0 {
            e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
                .expect("a pick");
        }
    }
    e
}

/// Steps `ticks` ticks with `input_at(tick)` for the player; every event with its tick.
fn drive(e: &mut Engine, ticks: u32, input_at: impl Fn(u32) -> Input) -> Vec<(u32, DomainEvent)> {
    let mut log = Vec::new();
    for t in 0..ticks {
        e.step(&[input_at(t), Input::default(), Input::default()]);
        log.extend(e.events().iter().map(|ev| (t, ev.clone())));
    }
    log
}

fn press(at: &'static [u32], smash: bool) -> impl Fn(u32) -> Input {
    move |t| {
        let on = at.contains(&t);
        Input {
            main: on && !smash,
            smash: on && smash,
            ..Input::default()
        }
    }
}

/// The enemies of the run, nearest to each of `foes`' spawn points, in `foes` order.
fn ids_of(e: &Engine, foes: &[Foe]) -> Vec<EntityId> {
    use common::{START_X, START_Y};
    let snap = e.snapshot();
    foes.iter()
        .map(|f| {
            let (x, y) = (START_X + f.right * 256, START_Y - f.ahead * 256);
            snap.entities
                .iter()
                .filter(|v| v.kind == EntityKind::Enemy && v.elite == f.elite)
                .min_by_key(|v| (v.at.x.0 - x).abs() + (v.at.y.0 - y).abs())
                .expect("the foe")
                .id
        })
        .collect()
}

fn statuses(e: &Engine, id: EntityId) -> Vec<String> {
    e.snapshot()
        .entities
        .iter()
        .find(|v| v.id == id)
        .expect("the foe")
        .statuses
        .iter()
        .map(|s| s.id.as_str().to_string())
        .collect()
}

fn vulnerable_stacks(e: &Engine, id: EntityId) -> usize {
    statuses(e, id)
        .iter()
        .filter(|s| *s == "vulnerable")
        .count()
}

/// Every damaging hit of the player on `id`: `(tick, damage, repeat)`.
fn hits_on(log: &[(u32, DomainEvent)], id: EntityId) -> Vec<(u32, u32, bool)> {
    log.iter()
        .filter_map(|(t, ev)| match ev {
            DomainEvent::Hit {
                target,
                damage,
                repeat,
                player: Some(_),
                ..
            } if *target == id => Some((*t, *damage, *repeat)),
            _ => None,
        })
        .collect()
}

/// The `stacks` each `vulnerable` application on `id` reports, in order: a status is one row in
/// the snapshot, its stacks are counted in `StatusApplied`.
fn vulnerable_applied(log: &[(u32, DomainEvent)], id: EntityId) -> Vec<u16> {
    log.iter()
        .filter_map(|(_, ev)| match ev {
            DomainEvent::StatusApplied {
                target,
                status,
                stacks,
                ..
            } if *target == id && status.as_str() == "vulnerable" => Some(*stacks),
            _ => None,
        })
        .collect()
}

#[test]
fn a_second_b_on_the_same_elite_gives_two_stacks_of_vulnerable() {
    let foes = [foe(true, 54, 0)];
    let mut e = rig(&foes, None, 0);
    let id = ids_of(&e, &foes)[0];
    let mut log = drive(&mut e, 70, press(&[10], true));
    assert_eq!(vulnerable_applied(&log, id), [1]);
    // The first B ends 39 ticks after it starts; the second starts from the root.
    log.extend(drive(&mut e, 60, press(&[0], true)));
    assert_eq!(vulnerable_applied(&log, id), [1, 2]);
    assert_eq!(vulnerable_stacks(&e, id), 1, "one row holds both stacks");
}

#[test]
fn an_elite_the_sweep_hits_outside_the_snip_takes_no_vulnerable() {
    // 20 px ahead and 36 to the side: inside the sweep's arc (44 px, 80 degrees), outside the
    // snip's line (16 px wide).
    let foes = [foe(true, 20, 36)];
    let mut e = rig(&foes, None, 0);
    let id = ids_of(&e, &foes)[0];
    let log = drive(&mut e, 70, press(&[10], true));
    assert!(
        !hits_on(&log, id).is_empty(),
        "the sweep must reach it: {log:?}"
    );
    assert_eq!(vulnerable_stacks(&e, id), 0, "{:?}", statuses(&e, id));
}

#[test]
fn the_dash_b_makes_an_elite_in_the_line_vulnerable() {
    let foes = [foe(true, 60, 0)];
    let mut e = rig(&foes, None, 0);
    let id = ids_of(&e, &foes)[0];
    // The evade and the smash on one tick: the dash strike.
    let dash = |t| Input {
        evade: t == 10,
        smash: t == 10,
        ..Input::default()
    };
    drive(&mut e, 60, dash);
    assert_eq!(vulnerable_stacks(&e, id), 1, "{:?}", statuses(&e, id));
}

#[test]
fn cross_cut_level_9_shows_the_repeat_poise_view_in_the_weapon_stats() {
    use stella_rain_core::snapshot::StyleKindView;
    let e = rig(&[foe(false, 400, 0)], None, 0);
    let snap = e.snapshot();
    let stats = snap.players[0].weapon_stats.as_ref().expect("weapon stats");
    let tree = stats
        .trees
        .iter()
        .find(|t| t.style.as_str() == "cross_cut")
        .expect("the tree");
    let up2 = tree
        .grants
        .iter()
        .find(|g| g.option.as_str() == "cross_cut_up_2")
        .expect("the grant of level 9");
    assert_eq!(
        up2.kinds,
        [StyleKindView::RepeatPoise { poise_damage: 100 }]
    );
}

#[test]
fn cutting_edge_level_10_lists_five_cull_effects_and_a_fifth_repeat_is_refused() {
    use stella_rain_core::expertise::{CullEffect, StyleKind};
    let w = Expertise::bundled().weapon(&WEAPON.into()).unwrap();
    let s = w
        .styles
        .iter()
        .find(|s| s.id.as_str() == "cutting_edge")
        .unwrap();
    let effects: Vec<&CullEffect> = s
        .kinds
        .iter()
        .chain(
            [&s.upgrade_1, &s.upgrade_2, &s.capstone]
                .into_iter()
                .flat_map(|l| l.iter().flat_map(|o| o.kinds.iter())),
        )
        .filter_map(|k| match k {
            StyleKind::Cull(c) => Some(c.effects.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(effects.len(), 5, "{effects:?}");
    // Each of the five variants exactly once.
    let count = |pick: fn(&CullEffect) -> bool| effects.iter().filter(|e| pick(e)).count();
    assert_eq!(count(|e| matches!(e, CullEffect::EliteBonus { .. })), 1);
    assert_eq!(count(|e| matches!(e, CullEffect::XElitePct { .. })), 1);
    assert_eq!(count(|e| matches!(e, CullEffect::GaugeFillPct { .. })), 1);
    assert_eq!(count(|e| matches!(e, CullEffect::XVulnerablePct { .. })), 1);
    assert_eq!(count(|e| matches!(e, CullEffect::KillVulnerable { .. })), 1);

    // A fifth repeat on AAAAA: Twin Blades' second upgrade names one more on the normals.
    let mut file: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let weapons = file["expertise"]["weapons"].as_array_mut().unwrap();
    let w = weapons.iter_mut().find(|w| w["weapon"] == WEAPON).unwrap();
    let tb = w["styles"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s["id"] == "twin_blades")
        .unwrap();
    tb["upgrade_2"][0]["kinds"] = serde_json::json!([{ "type": "repeat", "step": "normals",
        "after_ticks": 30, "repeat_pct": 30, "anchor": "place", "proc_pct": 50 }]);
    match Pack::from_bytes(&serde_json::to_vec(&file).unwrap()) {
        Err(pack::PackError::File {
            file: "expertise",
            error: stella_rain_core::validate::Error::Invalid(issues),
        }) => assert!(
            issues
                .iter()
                .any(|i| i.message.contains("at most 4 repeats")),
            "{issues:?}"
        ),
        other => panic!("a fifth repeat is not refused: {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_three_player_party_with_the_scissors_steps_300_ticks() {
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: WEAPON.into(),
        sim_version: 2,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party(&setup, 3).expect("a party of three");
    for _ in 0..300 {
        e.step(&[Input::default(), Input::default(), Input::default()]);
    }
    assert_eq!(e.tick(), 300);
}

// ---- The X ----

fn x_phases() -> Value {
    style("cutting_edge")["kinds"][0]["spend"]["attack"]["inline"].clone()
}

/// Whether the point `(ahead, right)`, in 1/256 pixel from the player, lies inside the `line`
/// box (offset, angle, length, width). Only the X's two 45 degree angles are handled: the
/// direction is `(cos, -sin)` in `(ahead, right)` (a positive angle turns toward -x, to the left
/// when facing up), 46341/65536 each, and the box starts at its
/// offset and runs `length` along it.
fn in_line(point: (i64, i64), line: &Value) -> bool {
    let n = |v: &Value| v.as_i64().unwrap();
    let angle = n(&line["angle"]);
    assert_eq!(angle.abs(), 45 * 256, "only the X's 45 degrees");
    const C: i64 = 46_341;
    let (dx, dy) = (C, if angle > 0 { -C } else { C });
    let (px, py) = (n(&line["offset"]["forward"]), n(&line["offset"]["right"]));
    let (vx, vy) = ((point.0 - px) * 65_536, (point.1 - py) * 65_536);
    let along = vx * dx + vy * dy;
    let across = vx * dy - vy * dx;
    let scale = 65_536 * 65_536;
    (0..=n(&line["length"]) * scale).contains(&along)
        && across.abs() <= n(&line["width"]) * scale / 2
}

#[test]
fn the_x_crossing_is_covered_by_both_lines_and_the_square_around_it_by_neither() {
    let p = x_phases();
    let (a, b) = (&p[1]["hit_box"], &p[2]["hit_box"]);
    let px = 256_i64;
    // The crossing, 40 px ahead.
    assert!(in_line((40 * px, 0), a), "line A");
    assert!(in_line((40 * px, 0), b), "line B");
    // The far ends are 90 degrees apart.
    assert_eq!(
        (a["angle"].as_i64().unwrap() - b["angle"].as_i64().unwrap()).abs(),
        90 * 256
    );
    // A point 40 px ahead and 40 px aside is inside the 128-px square and on neither line.
    for point in [
        (40 * px, 40 * px),
        (40 * px, -40 * px),
        (80 * px, 0),
        (0, 0),
    ] {
        assert!(!in_line(point, a) && !in_line(point, b), "{point:?}");
    }
    // A point on one line only: 16 px along A past the crossing.
    let on_a = (40 * px + 11 * px, 11 * px);
    assert!(in_line(on_a, a) && !in_line(on_a, b));
}

fn x_hits(phases: Value) -> usize {
    use common::{START_X, START_Y};
    use serde_json::json;
    let (x, y) = (START_X, START_Y - 40 * 256);
    let waves = vec![common::wave(
        1,
        1,
        0,
        common::enemy(1_000_000, common::hold(x, y), json!([])),
        x,
        y,
    )];
    let weapon = json!({ "inline": {
        "combo": { "smash": { "attack": { "inline": phases } } },
        "window_ticks": 30, "assist_range": 0 } });
    let mut stage = common::armed(
        common::stage_full(900, Some(common::far_boss()), waves, vec![]),
        weapon,
    );
    stage.sim_version = 2;
    let mut e = common::bundled_engine(&stage);
    let log = drive(&mut e, 60, |t| Input {
        smash: t == 2,
        ..Input::default()
    });
    log.iter()
        .filter(|(_, ev)| {
            matches!(
                ev,
                DomainEvent::Hit {
                    player: Some(_),
                    ..
                }
            )
        })
        .count()
}

#[test]
fn the_crossing_takes_exactly_one_hit_from_the_x_and_two_without_keeps_hits() {
    assert_eq!(x_hits(x_phases()), 1);
    // The control: without `keeps_hits` on the second line the same enemy is hit twice.
    let mut p = x_phases();
    p[2].as_object_mut().unwrap().remove("keeps_hits").unwrap();
    assert_eq!(x_hits(p), 2);
}
