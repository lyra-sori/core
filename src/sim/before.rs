//! The bundled content as it stood before the weapons' content moved: the placeholder styles
//! `crush quake bulwark` / `edge tempo reach`, the base trees' AAA charge and hold, the level
//! table with the style at level 3, no `try_styles`, no Star Chart style rows. A hand test that
//! patches or reads the bundled styles or base trees reads this copy instead, so it holds on
//! today's content and on the content that replaces it. Test code only: nothing here is content
//! and nothing reads a generated set. `pack_value` applies five patches to `Pack::BUNDLED`, each a
//! no-op on a pack that already has the old content (ADR-CONT-3, ADR-SIM-9, ADR-SIM-3).

use crate::engine::Engine;
use crate::expertise::Expertise;
use crate::pack::Pack;
use crate::run_content::RunContent;
use crate::run_setup::RunSetup;
use crate::validate::Error;
use serde_json::{Value, json};
use std::sync::OnceLock;

/// `content/expertise.json` before the move: the bytes of its placeholder styles.
pub(crate) const EXPERTISE: &[u8] = include_bytes!("../../tests/fixtures/expertise_before.json");

/// The pack's `introduced.expertise` table for those IDs, each at the pack's own `sim_version`
/// (a new ID must carry it, whether or not the bundled table lists the ID).
const INTRODUCED_EXPERTISE: &[u8] =
    include_bytes!("../../tests/fixtures/introduced_expertise_before.json");

/// Each weapon's AAA step's `charge` (Sword) or `hold` (Hammer) as `content/weapons.json` has it
/// before the move.
const WEAPONS_AAA: &[u8] = include_bytes!("../../tests/fixtures/weapons_aaa_before.json");

fn json_of(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("a fixture is JSON")
}

/// Appends to `old`, in `bundled`'s order, a clone of its `template` entry under each `weapon`
/// ID that `bundled` holds and `old` lacks. An entry `old` has is never replaced. A new weapon
/// thus needs no fixture entry: the old content gives it the placeholder entry the old Sword has.
fn append_lacking(old: &mut Vec<Value>, bundled: &[Value], template: &str) {
    let has = |list: &[Value], id: &str| list.iter().any(|e| e["weapon"] == id);
    for entry in bundled {
        let id = entry["weapon"].as_str().expect("a weapon ID");
        if has(old, id) {
            continue;
        }
        let mut copy = old
            .iter()
            .find(|e| e["weapon"] == template)
            .unwrap_or_else(|| panic!("the old content has no {template} to copy for {id}"))
            .clone();
        copy["weapon"] = json!(id);
        old.push(copy);
    }
}

/// The old expertise file, with each weapon the bundle holds and the old content lacks given the
/// old Sword's entry.
pub(crate) fn expertise_file() -> Value {
    let mut file = json_of(EXPERTISE);
    let bundled = json_of(Pack::BUNDLED);
    let bundled = bundled["expertise"]["weapons"].as_array().expect("a list");
    append_lacking(
        file["weapons"].as_array_mut().expect("a list"),
        bundled,
        "giant_sword",
    );
    file
}

/// The old `introduced.expertise` rows, completed the same way.
fn introduced_rows() -> Value {
    let mut rows = json_of(INTRODUCED_EXPERTISE);
    let bundled = json_of(Pack::BUNDLED);
    let bundled = bundled["introduced"]["expertise"]
        .as_array()
        .expect("a list");
    append_lacking(rows.as_array_mut().expect("a list"), bundled, "giant_sword");
    rows
}

/// The bundled pack as JSON with the old content patched in.
pub(crate) fn pack_value() -> Value {
    let mut v: Value = json_of(Pack::BUNDLED);
    v["expertise"] = expertise_file();
    let sim_version = v["sim_version"].clone();
    let mut introduced = introduced_rows();
    for weapon in introduced.as_array_mut().expect("a list").iter_mut() {
        for id in weapon["ids"].as_array_mut().expect("a list").iter_mut() {
            id["sim_version"] = sim_version.clone();
        }
    }
    v["introduced"]["expertise"] = introduced;
    let aaa = json_of(WEAPONS_AAA);
    for weapon in v["weapons"]["weapons"].as_array_mut().expect("a list") {
        let id = weapon["id"].as_str().expect("an ID").to_owned();
        let step =
            &mut weapon["trees"][0]["weapon"]["combo"]["main"]["next"]["main"]["next"]["main"];
        let step = step.as_object_mut().expect("the AAA step");
        step.remove("charge");
        step.remove("hold");
        if let Some(own) = aaa[&id].as_object() {
            step.extend(own.clone());
        }
    }
    for mode in ["trial", "time_limit", "tutorial"] {
        let m = &mut v["modes"][mode];
        m["level_table"] = json!({ "style": 3, "upgrades": [6, 9], "capstone": 10 });
        m.as_object_mut().expect("a mode").remove("try_styles");
    }
    v["star_chart"]
        .as_object_mut()
        .expect("the star chart")
        .remove("styles");
    v
}

/// `pack_value` as the bytes of a pack.
pub(crate) fn pack_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| serde_json::to_vec(&pack_value()).expect("the pack serialises"))
}

/// `pack_value` as a loaded pack.
pub(crate) fn pack() -> &'static Pack {
    static PACK: OnceLock<Pack> = OnceLock::new();
    PACK.get_or_init(|| Pack::from_bytes(pack_bytes()).expect("the old-content pack loads"))
}

/// The pack's run content.
pub(crate) fn content() -> &'static RunContent {
    pack().content()
}

/// The old styles, parsed.
pub(crate) fn expertise() -> &'static Expertise {
    content().expertise()
}

/// `Engine::start` on the old content.
pub(crate) fn start(setup: &RunSetup) -> Result<Engine, Error> {
    Engine::start_with(setup, content())
}

/// A stage's weapon holding the old base tree of `id` inline, as the weapons file stores it.
#[allow(dead_code)] // only the integration copy (tests/before.rs) calls it; the two copies keep the same text
pub(crate) fn inline_weapon(id: &str) -> Value {
    let v = pack_value();
    let weapon = v["weapons"]["weapons"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|w| w["id"] == id)
        .unwrap_or_else(|| panic!("no weapon {id}"));
    json!({ "inline": weapon["trees"][0]["weapon"] })
}

#[cfg(test)]
mod reader_tests {
    use super::*;

    fn entry(id: &str, marker: &str) -> Value {
        json!({ "weapon": id, "styles": [marker] })
    }

    fn row(id: &str, marker: &str) -> Value {
        json!({ "weapon": id, "ids": [marker] })
    }

    fn ids(list: &[Value]) -> Vec<String> {
        list.iter()
            .map(|e| e["weapon"].as_str().expect("an ID").to_owned())
            .collect()
    }

    #[test]
    fn a_weapon_only_the_bundle_holds_gets_the_sword_s_entry() {
        let bundled = [
            entry("giant_hammer", "b"),
            entry("giant_sword", "b"),
            entry("giant_tuna", "b"),
        ];
        let mut old = vec![entry("giant_hammer", "h"), entry("giant_sword", "s")];
        append_lacking(&mut old, &bundled, "giant_sword");
        assert_eq!(ids(&old), ["giant_hammer", "giant_sword", "giant_tuna"]);
        assert_eq!(old[0], entry("giant_hammer", "h"));
        assert_eq!(old[1], entry("giant_sword", "s"));
        assert_eq!(old[2], entry("giant_tuna", "s"));

        let bundled = [row("giant_sword", "b"), row("giant_tuna", "b")];
        let mut old = vec![row("giant_sword", "s")];
        append_lacking(&mut old, &bundled, "giant_sword");
        assert_eq!(old, [row("giant_sword", "s"), row("giant_tuna", "s")]);
    }

    #[test]
    fn a_weapon_the_old_content_has_is_never_replaced() {
        let bundled = [entry("giant_hammer", "bundled"), entry("giant_sword", "b")];
        let mut old = vec![entry("giant_hammer", "h"), entry("giant_sword", "s")];
        append_lacking(&mut old, &bundled, "giant_sword");
        assert_eq!(old, [entry("giant_hammer", "h"), entry("giant_sword", "s")]);
    }

    #[test]
    fn a_second_missing_weapon_is_appended_in_the_bundle_s_order() {
        let bundled = [
            entry("giant_sword", "b"),
            entry("giant_tuna", "b"),
            entry("giant_orca", "b"),
        ];
        let mut old = vec![entry("giant_sword", "s")];
        append_lacking(&mut old, &bundled, "giant_sword");
        assert_eq!(ids(&old), ["giant_sword", "giant_tuna", "giant_orca"]);
        assert_eq!(old[1], entry("giant_tuna", "s"));
        assert_eq!(old[2], entry("giant_orca", "s"));
    }

    #[test]
    fn the_reader_lists_the_bundled_weapons_exactly() {
        let bundled: Value = json_of(Pack::BUNDLED);
        let sorted = |v: &Value| {
            let mut ids = ids(v.as_array().expect("a list"));
            ids.sort();
            ids
        };
        let expertise = expertise_file();
        let held = sorted(&expertise["weapons"]);
        assert_eq!(held, sorted(&bundled["expertise"]["weapons"]));
        assert!(held.windows(2).all(|w| w[0] != w[1]), "no duplicate ID");
        let rows = introduced_rows();
        let held = sorted(&rows);
        assert_eq!(held, sorted(&bundled["introduced"]["expertise"]));
        assert!(held.windows(2).all(|w| w[0] != w[1]), "no duplicate ID");
        pack();
    }

    #[test]
    fn the_fixtures_hold_only_the_old_weapons() {
        let old = ["giant_hammer", "giant_sword"];
        let raw = json_of(EXPERTISE);
        assert_eq!(ids(raw["weapons"].as_array().expect("a list")), old);
        let raw_rows = json_of(INTRODUCED_EXPERTISE);
        assert_eq!(ids(raw_rows.as_array().expect("a list")), old);

        let bundled = json_of(Pack::BUNDLED);
        let file = expertise_file();
        let rows = introduced_rows();
        let find = |list: &Value, id: &str| {
            list.as_array()
                .expect("a list")
                .iter()
                .find(|e| e["weapon"] == id)
                .unwrap_or_else(|| panic!("no entry for {id}"))
                .clone()
        };
        for (list, own) in [
            (&bundled["expertise"]["weapons"], &file["weapons"]),
            (&bundled["introduced"]["expertise"], &rows),
        ] {
            let sword = find(own, "giant_sword");
            for id in ids(list.as_array().expect("a list")) {
                if !old.contains(&id.as_str()) {
                    let mut want = sword.clone();
                    want["weapon"] = json!(id);
                    assert_eq!(find(own, &id), want, "{id} gets the Sword's entry");
                }
            }
        }
    }
}
