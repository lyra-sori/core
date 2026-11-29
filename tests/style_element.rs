//! The element cycle's allocations: a run whose weapon names the cycle allocates and frees
//! what the same run naming none does on every tick, and an idle tick allocates nothing. The
//! cycle's rule runs (the hashes differ); no state is added to the run.

use serde_json::{Value, json};
use stella_rain_core::input::Input;

fn attack() -> Value {
    json!({ "inline": [
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 30_000 } },
        { "kind": "recovery", "ticks": 2 }] })
}

fn stage(cycle: bool) -> stella_rain_core::stage::Stage {
    use crate::common::*;
    let node = || json!({ "attack": attack() });
    let mut inline = json!({ "combo": { "main": node(), "smash": node() },
        "window_ticks": 30, "assist_range": 0, "dash_strike_ticks": 30 });
    if cycle {
        inline["element_cycle"] = json!({ "elements": ["pyro", "hydro", "electro", "cryo"] });
    }
    let e = enemy(1_000_000, hold(START_X, START_Y - 12_000), json!([]));
    let mut stage = armed(
        stage_full(
            18_000,
            Some(far_boss()),
            vec![wave(1, 1, 0, e, START_X, START_Y - 12_000)],
            vec![],
        ),
        json!({ "inline": inline }),
    );
    stage.sim_version = 2;
    stage
}

/// The allocation counts and the state hash of every tick of a script of A, B, AB and B presses,
/// each 40 ticks apart.
fn play(cycle: bool) -> Vec<(String, u64)> {
    let mut e = crate::common::engine(&stage(cycle));
    let mut out = Vec::new();
    let mut tick = |e: &mut stella_rain_core::engine::Engine, input: Input| {
        let counts = crate::alloc::counted3(|| {
            e.step(&[input, Input::default(), Input::default()]);
        });
        out.push((format!("{counts:?}"), e.state_hash()));
    };
    for _ in 0..80 {
        tick(&mut e, Input::default());
    }
    for presses in ["A", "B", "AB", "B"] {
        for p in presses.chars() {
            tick(
                &mut e,
                Input {
                    main: p == 'A',
                    smash: p == 'B',
                    ..Input::default()
                },
            );
            for _ in 0..40 {
                tick(&mut e, Input::default());
            }
        }
        for _ in 0..120 {
            tick(&mut e, Input::default());
        }
    }
    out
}

#[test]
fn a_weapon_naming_the_cycle_allocates_as_one_naming_none() {
    let _ = play(false);
    let none = play(false);
    let named = play(true);
    assert_eq!(none.len(), named.len());
    let first = none.iter().zip(&named).position(|(a, b)| a.0 != b.0);
    assert_eq!(
        first.map(|i| (i, &none[i].0, &named[i].0)),
        None,
        "the same allocations every tick"
    );
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    let idle = &named[named.len() - 120..];
    assert!(
        idle.iter().all(|c| c.0 == zero),
        "an idle tick allocates nothing"
    );
    assert!(
        none.iter().zip(&named).any(|(a, b)| a.1 != b.1),
        "the rule ran: the hashes differ"
    );
}

// ---- element_of, played in both selectors ----

fn part_gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 20, "step_cap": 20,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn of_steps(source: Value, steps: Value) -> Value {
    json!({ "type": "element_of", "source": source, "steps": steps })
}

fn of_gauge(source: Value) -> Value {
    json!({ "type": "element_of", "source": source, "full_gauge": true })
}

/// The Hammer's base tree names the cycle (the pack refuses that, so the weapons file goes in
/// the run's parts), one foe within reach of the first swing, the style's first level naming `kinds`.
fn hammer_run(kinds: Vec<Value>) -> stella_rain_core::engine::Engine {
    use crate::common::equip::{Parts, equipped_in};
    use crate::common::*;
    use stella_rain_core::pack::Pack;
    use stella_rain_core::version::Versions;
    let pack: Value = serde_json::from_slice(Pack::BUNDLED).unwrap();
    let mut weapons = pack["weapons"].clone();
    let w = weapons["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_hammer")
        .unwrap();
    w["trees"][0]["weapon"]["element_cycle"] =
        json!({ "elements": ["pyro", "hydro", "electro", "cryo"] });
    let weapons = stella_rain_core::weapons::Weapons::parse(
        weapons.to_string().as_bytes(),
        Versions::CURRENT,
    )
    .expect("the weapons");
    let near = START_Y - 4_000;
    let mut wv = wave(
        1,
        1,
        0,
        enemy(1_000_000, hold(START_X, near), json!([])),
        START_X,
        near,
    );
    wv["expertise"] = json!({ "hit": 0, "kill": 10 });
    let mut stage = armed(
        stage_full(18_000, Some(far_boss()), vec![wv], vec![]),
        json!({ "preset": { "id": "giant_hammer" } }),
    );
    stage.sim_version = 2;
    let parts = Parts {
        expertise: Some(crate::style_recorder_kinds_b::hammer_expertise(kinds)),
        weapons: Some(weapons),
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

struct Played {
    seen: Vec<String>,
    hashes: Vec<u64>,
    types: Vec<Option<stella_rain_core::attack::DamageType>>,
}

/// Takes the style, then plays AA, AB, B, AAAAA and a B at a full gauge (the beam), each press 40
/// ticks apart, and idles 120 ticks.
fn play_styled(kinds: Vec<Value>) -> Played {
    use stella_rain_core::event::DomainEvent;
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    let mut e = hammer_run(kinds);
    e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
        .expect("a pick");
    let (mut seen, mut hashes, mut types) = (Vec::new(), Vec::new(), Vec::new());
    let mut tick = |e: &mut stella_rain_core::engine::Engine, input: Input| {
        let counts = crate::alloc::counted3(|| {
            e.step(&[input, Input::default(), Input::default()]);
        });
        seen.push(format!("{counts:?}"));
        hashes.push(e.state_hash());
        for ev in e.events() {
            if let DomainEvent::Hit { damage_type, .. } = ev {
                types.push(*damage_type);
            }
        }
    };
    for _ in 0..80 {
        tick(&mut e, Input::default());
    }
    for presses in ["AA", "AB", "B", "AAAAA", "B"] {
        for p in presses.chars() {
            tick(
                &mut e,
                Input {
                    main: p == 'A',
                    smash: p == 'B',
                    ..Input::default()
                },
            );
            for _ in 0..40 {
                tick(&mut e, Input::default());
            }
        }
        for _ in 0..120 {
            tick(&mut e, Input::default());
        }
    }
    Played {
        seen,
        hashes,
        types,
    }
}

/// A style naming `element_of` in each selector (a step path AB, the normals, the full-gauge
/// attack) on a weapon naming the cycle allocates and frees what the style naming none does on
/// every tick, an idle tick allocates nothing, and the hits differ in `damage_type`.
#[test]
fn element_of_allocates_as_one_naming_none_through_ab_the_normals_and_the_beam() {
    use stella_rain_core::attack::DamageType as T;
    let _ = play_styled(vec![part_gauge()]);
    let none = play_styled(vec![part_gauge()]);
    let zero = "Allocs { allocs: 0, reallocs: 0, frees: 0 }";
    for (what, source, grant, lacks) in [
        (
            "AB, fixed geo",
            "geo",
            of_steps(json!({ "fixed": "geo" }), json!(["main", "smash"])),
            T::Geo,
        ),
        (
            "the normals, cycle",
            "cycle",
            of_steps(json!("cycle"), json!("normals")),
            T::Electro,
        ),
        (
            "the beam, fixed geo",
            "geo",
            of_gauge(json!({ "fixed": "geo" })),
            T::Geo,
        ),
        (
            "the beam, cycle",
            "cycle",
            of_gauge(json!("cycle")),
            T::Electro,
        ),
    ] {
        let named = play_styled(vec![part_gauge(), grant]);
        assert_eq!(named.seen.len(), none.seen.len(), "{what}");
        let first = named.seen.iter().zip(&none.seen).position(|(a, b)| a != b);
        assert_eq!(
            first.map(|i| (i, &named.seen[i], &none.seen[i])),
            None,
            "{what}: the same allocations every tick"
        );
        let idle = &named.seen[named.seen.len() - 120..];
        assert!(
            idle.iter().all(|c| c == zero),
            "{what}: an idle tick allocates nothing"
        );
        assert_eq!(named.types.len(), none.types.len(), "{what}: the same hits");
        assert!(
            named.types.contains(&Some(lacks)),
            "{what}: the named run deals {lacks:?}: {:?}",
            named.types
        );
        assert!(
            !none.types.contains(&Some(lacks)),
            "{what}: the other run never does"
        );
        // A cycle source moves the row, which is state; a fixed type is in the hits only.
        if source == "cycle" {
            assert!(
                named.hashes.iter().zip(&none.hashes).any(|(a, b)| a != b),
                "{what}: the row moved"
            );
        }
    }
}
