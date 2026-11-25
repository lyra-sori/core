//! An active phase's `vulnerable { pct, ticks }` (ADR-SIM-9 points 5 to 7, ADR-SVC-1): the
//! field's wire form, its bounds and the phases and attacks that may name it. The rule it drives
//! is tested in `src/sim/snip_tests.rs`. Every number is a test value, not content.

use serde_json::{Value, json};
use stella_rain_core::attack::{AttackPhase, MAX_PHASE_VULNERABLE_TICKS};
use stella_rain_core::attack_presets::AttackPresets;
use stella_rain_core::stage::Stage;
use stella_rain_core::validate::{self, Error};
use stella_rain_core::version::Versions;

use crate::common::on_hit::*;
use crate::common::*;

fn smashing(phases: Value) -> Value {
    json!({ "inline": {
        "combo": { "smash": { "attack": { "inline": phases } } },
        "window_ticks": 30,
        "assist_range": 0,
    } })
}

/// A hit phase of the main character's with a `line` box; `extra` keys are laid over it.
fn snip_phase(extra: Value) -> Value {
    let mut p = json!({ "kind": "active", "ticks": 8, "type": "pierce", "damage": 300,
        "hit_box": { "type": "line", "offset": { "forward": 0, "right": 0 },
                     "angle": 0, "length": 24_576, "width": 6_144 },
        "vulnerable": { "pct": 20, "ticks": 120 } });
    for (k, v) in extra.as_object().unwrap() {
        if v.is_null() {
            p.as_object_mut().unwrap().remove(k);
        } else {
            p[k] = v.clone();
        }
    }
    p
}

fn stage_of(version: u32, weapon: Value) -> Stage {
    let mut stage = armed(stage_full(900, Some(far_boss()), vec![], vec![]), weapon);
    stage.sim_version = version;
    stage
}

fn issues(stage: &Stage) -> Vec<(String, String)> {
    match validate::validate(stage) {
        Err(Error::Invalid(list)) => list.into_iter().map(|i| (i.path, i.message)).collect(),
        Ok(_) => Vec::new(),
        other => panic!("not refused as invalid: {other:?}"),
    }
}

fn vulnerable_issues(stage: &Stage) -> Vec<(String, String)> {
    issues(stage)
        .into_iter()
        .filter(|(p, _)| p.contains(".vulnerable"))
        .collect()
}

fn of_phase(phase: Value) -> Vec<(String, String)> {
    vulnerable_issues(&stage_of(2, smashing(json!([phase]))))
}

#[test]
fn a_phase_with_the_field_round_trips_and_one_without_keeps_no_key() {
    let with = snip_phase(json!({}));
    let p: AttackPhase = serde_json::from_value(with.clone()).expect("parses");
    assert_eq!(p.vulnerable.map(|v| (v.pct, v.ticks)), Some((20, 120)));
    assert_eq!(serde_json::to_value(&p).unwrap(), with);
    let without = snip_phase(json!({ "vulnerable": null }));
    let p: AttackPhase = serde_json::from_value(without).expect("parses");
    assert!(p.vulnerable.is_none());
    let text = serde_json::to_string(&p).unwrap();
    assert!(!text.contains("vulnerable"), "{text}");
}

#[test]
fn the_field_takes_two_required_known_keys() {
    for bad in [
        json!({ "pct": 20 }),
        json!({ "pct": 20, "ticks": 5, "extra": 1 }),
    ] {
        let p = serde_json::from_value::<AttackPhase>(snip_phase(json!({ "vulnerable": bad })));
        assert!(p.is_err());
    }
}

#[test]
fn pct_and_ticks_are_bounded() {
    let max = i64::from(MAX_PHASE_VULNERABLE_TICKS);
    assert_eq!(max, 300);
    for (pct, ticks) in [(1, 1), (1_000, 300)] {
        let found = of_phase(snip_phase(
            json!({ "vulnerable": { "pct": pct, "ticks": ticks } }),
        ));
        assert!(found.is_empty(), "{pct} {ticks}: {found:?}");
    }
    for (pct, ticks, key) in [
        (0, 120, "pct"),
        (1_001, 120, "pct"),
        (20, 0, "ticks"),
        (20, 301, "ticks"),
    ] {
        let found = of_phase(snip_phase(
            json!({ "vulnerable": { "pct": pct, "ticks": ticks } }),
        ));
        assert_eq!(found.len(), 1, "{pct} {ticks}: {found:?}");
        assert!(
            found[0]
                .0
                .ends_with(&format!(".phases[0].vulnerable.{key}"))
                || found[0].0.ends_with(&format!("[0].vulnerable.{key}")),
            "{found:?}"
        );
    }
}

fn refused_at_field(found: &[(String, String)], message: &str) {
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].0.ends_with(".vulnerable"), "{found:?}");
    assert!(found[0].1.contains(message), "{found:?}");
}

#[test]
fn only_an_active_phase_with_a_box_of_a_main_characters_attack_may_name_it() {
    let wind_up = json!({ "kind": "wind_up", "ticks": 3, "damage": 0,
        "vulnerable": { "pct": 20, "ticks": 120 } });
    refused_at_field(&of_phase(wind_up), "only an active phase with a hit box");
    let no_box = snip_phase(json!({ "hit_box": null }));
    refused_at_field(&of_phase(no_box), "only an active phase with a hit box");
    refused_at_field(
        &vulnerable_issues(&stage_of(1, smashing(json!([snip_phase(json!({}))])))),
        "needs sim_version 2",
    );
    // An enemy's attack.
    let rules = json!([{ "when": always(), "target": "player", "cooldown_ticks": 0,
        "do": { "type": "attack", "attack": { "inline": [snip_phase(json!({}))] } } }]);
    let e = enemy(1000, hold(START_X, NEAR_Y), rules);
    let mut stage = stage_of(2, quiet_weapon());
    stage.waves = vec![serde_json::from_value(wave(1, 1, 0, e, START_X, NEAR_Y)).unwrap()];
    refused_at_field(&vulnerable_issues(&stage), "main character's or an ally's");
}

#[test]
fn a_preset_phase_naming_it_is_refused() {
    let mut file: Value = serde_json::from_slice(bundled_file("attack_presets")).unwrap();
    let phases = file["presets"][0]["phases"].as_array_mut().unwrap();
    let at = 0;
    phases[at]["vulnerable"] = json!({ "pct": 20, "ticks": 120 });
    match AttackPresets::parse(file.to_string().as_bytes(), Versions::CURRENT) {
        Err(Error::Invalid(list)) => assert!(
            list.iter().any(|i| i.path.ends_with(".vulnerable")),
            "{list:?}"
        ),
        other => panic!("not refused: {:?}", other.map(|_| ())),
    }
}

#[test]
fn the_schema_names_the_bounds() {
    let schema = serde_json::to_value(schemars::schema_for!(AttackPhase)).unwrap();
    let text = schema.to_string();
    assert!(text.contains("\"vulnerable\""), "{text}");
    let def = &schema["$defs"]["PhaseVulnerable"]["properties"];
    assert_eq!(def["pct"]["minimum"], 1);
    assert_eq!(def["pct"]["maximum"], 1_000);
    assert_eq!(def["ticks"]["minimum"], 1);
    assert_eq!(def["ticks"]["maximum"], 300);
}

// ---- No allocation ----

/// 600 ticks of a stage whose ten elites hold 32 px ahead of the main character, whose weapon's
/// one attack names the snip on its active phase and is pressed every 7 ticks: each tick's
/// allocator counts and how many `vulnerable` statuses were put.
fn snip_run() -> (Vec<crate::alloc::Allocs>, usize) {
    use stella_rain_core::event::DomainEvent;
    use stella_rain_core::input::Input;

    let ahead = START_Y - 8_192;
    let waves: Vec<_> = (0..1)
        .map(|_| {
            let mut e = enemy(10_000_000, hold(START_X, ahead), json!([]));
            e["elite"] = json!({ "range": 1 });
            wave(1, 10, 1, e, START_X, ahead)
        })
        .collect();
    let attack = json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "damage": 1,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 24_576 },
          "vulnerable": { "pct": 20, "ticks": 120 } },
        { "kind": "recovery", "ticks": 2 }] });
    let mut stage = armed(
        stage_full(18_000, Some(far_boss()), waves, vec![]),
        weapon_ref(attack),
    );
    stage.sim_version = 2;
    let mut e = engine(&stage);
    let (mut ticks, mut snips) = (Vec::new(), 0);
    for tick in 1..=600u32 {
        let input = Input {
            main: tick % 7 == 0,
            ..Input::default()
        };
        ticks.push(crate::alloc::counted3(|| {
            e.step(&[input, Default::default(), Default::default()])
        }));
        snips += e
            .events()
            .iter()
            .filter(|ev| {
                matches!(ev, DomainEvent::StatusApplied { status, .. }
                    if status.as_str() == "vulnerable")
            })
            .count();
    }
    (ticks, snips)
}

/// T1b: a snip calls the allocator never after load. A guard, not a driver: the status goes into
/// the elite's own store and the event into the tick's own buffer. A run goes first: the first
/// one of a process builds shared IDs.
#[test]
fn a_snip_adds_no_allocation_after_load() {
    drop(snip_run());
    let (ticks, snips) = snip_run();
    let zero = crate::alloc::counted3(|| ());
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != zero)
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(snips >= 10, "only {snips} snips landed");
}
