//! The Scythe's dormant kinds (ADR-SIM-9 points 3 to 7, ADR-SVC-1): their folds into the grants,
//! every number clamped again at the fold, and the world's status accessor. Nothing reads a fold
//! yet, so a style naming them plays as one naming none (the dormancy test below). The tests are a
//! child of `down_tests` and use its rig; every number is a test value, not content.

use super::*;
use crate::expertise::{CounterBonus, GiantTrigger, StatusApplyOn, StyleKind, TriggerStart};
use crate::sim::world::{
    CounterGrant, TriggerGrant, clamped, counter_fold, status_fold, trigger_fold,
};
use crate::statuses::{StatusRow, Statuses};

fn trigger_of(v: Value) -> GiantTrigger {
    let mut v = v;
    v.as_object_mut().expect("a kind").remove("type");
    serde_json::from_value(v).expect("a giant trigger")
}

fn trig(ticks: u32, effects: Vec<Value>) -> GiantTrigger {
    trigger_of(json!({ "type": "giant_trigger", "ticks": ticks, "effects": effects }))
}

#[test]
fn the_trigger_folds_over_levels() {
    let mut g = TriggerGrant::none();
    trigger_fold(
        &mut g,
        &trig(
            600,
            vec![
                json!({ "type": "speed_pct", "pct": 20 }),
                json!({ "type": "rally", "add_pct": 50, "ticks": 180, "regain_pct": 100 }),
            ],
        ),
    );
    trigger_fold(
        &mut g,
        &trig(
            900,
            vec![json!({ "type": "harvest_extend", "ticks": 12, "max_ticks": 300 })],
        ),
    );
    assert_eq!(g.ticks, 900);
    assert_eq!(g.speed_pct, 20);
    let rally = g.rally.expect("the rally stays");
    assert_eq!(
        (rally.add_pct, rally.ticks, rally.regain_pct),
        (50, 180, 100)
    );
    assert_eq!(g.harvest_extend, Some((12, 300)));
    assert_eq!(g.soul_heal_pct, 100);
    assert_eq!(g.start, TriggerStart::FullGauge);
    // A level naming speed_pct again replaces it; soul_heal_pct 150 folds to 150.
    trigger_fold(
        &mut g,
        &trig(
            900,
            vec![
                json!({ "type": "speed_pct", "pct": 30 }),
                json!({ "type": "soul_heal_pct", "pct": 150 }),
            ],
        ),
    );
    assert_eq!((g.speed_pct, g.soul_heal_pct), (30, 150));
}

#[test]
fn the_trigger_start_stays_through_a_later_level() {
    let mut g = TriggerGrant::none();
    let mut first = trig(600, vec![json!({ "type": "super_armour" })]);
    first.start = Some(TriggerStart::Counter);
    trigger_fold(&mut g, &first);
    assert_eq!(g.start, TriggerStart::Counter);
    trigger_fold(&mut g, &trig(700, vec![]));
    assert_eq!((g.ticks, g.start), (700, TriggerStart::Counter));
}

#[test]
fn the_trigger_clamps_out_of_range_numbers() {
    let mut g = TriggerGrant::none();
    trigger_fold(
        &mut g,
        &trig(
            600,
            vec![
                json!({ "type": "harvest_extend", "ticks": 999, "max_ticks": 999 }),
                json!({ "type": "rally", "add_pct": 500, "ticks": 9999, "regain_pct": 99999 }),
                json!({ "type": "soul_heal_pct", "pct": 5 }),
                json!({ "type": "speed_pct", "pct": 99999 }),
            ],
        ),
    );
    assert_eq!(g.harvest_extend, Some((300, 300)));
    let rally = g.rally.expect("a rally");
    assert_eq!((rally.add_pct, rally.ticks), (100, 600));
    assert_eq!(rally.regain_pct, crate::limits::MAX_PCT);
    assert_eq!(g.soul_heal_pct, 101);
    assert_eq!(g.speed_pct, crate::run_stats::MAX_ATTACK_SPEED_PCT);
    // `ticks` never passes `max_ticks`.
    let mut g = TriggerGrant::none();
    trigger_fold(
        &mut g,
        &trig(
            600,
            vec![json!({ "type": "harvest_extend", "ticks": 999, "max_ticks": 5 })],
        ),
    );
    assert_eq!(g.harvest_extend, Some((5, 5)));
}

fn counter_with(effects: Vec<Value>) -> CounterBonus {
    serde_json::from_value(json!({ "window_ticks": 30, "effects": effects }))
        .expect("a counter bonus")
}

#[test]
fn the_counter_folds_harvest_on_kill_and_pays_nothing_for_it() {
    let mut g = CounterGrant::none();
    counter_fold(
        &mut g,
        &counter_with(vec![json!({ "type": "harvest_on_kill" })]),
    );
    assert!(g.harvest_on_kill);
    assert!(!g.pays());
    counter_fold(&mut g, &counter_with(vec![]));
    assert!(g.harvest_on_kill);
}

#[test]
fn the_gauge_clamps_per_soul_to_the_bar() {
    let gauge = |per_soul: u32| -> crate::expertise::Gauge {
        serde_json::from_value(json!({ "max": 100, "per_soul": per_soul, "step_cap": 100,
            "spend": { "type": "full_smash", "attack": { "preset": { "id": "slash", "args": [] } } } }))
        .expect("a gauge")
    };
    assert_eq!(clamped(&gauge(5)).per_soul, 5);
    assert_eq!(clamped(&gauge(5_000)).per_soul, 100);
}

/// The bundled table and a ninth row, `infection`.
fn table() -> Vec<StatusRow> {
    let mut rows = Statuses::bundled().rows().to_vec();
    rows.push(
        serde_json::from_value(json!({ "id": "infection", "targets": ["regular"],
            "stack_cap": 5, "ticks": 600 }))
        .expect("a row"),
    );
    rows.push(
        serde_json::from_value(json!({ "id": "lull", "targets": ["regular"],
            "stack_cap": 5, "ticks": 600 }))
        .expect("a row"),
    );
    rows
}

fn kind(v: Value) -> StyleKind {
    serde_json::from_value(v).expect("a style kind")
}

fn apply(row: &str, stacks: u32) -> StyleKind {
    kind(json!({ "type": "status_apply", "row": row, "on": "smash_hit", "stacks": stacks }))
}

#[test]
fn a_status_apply_folds_to_the_table_index() {
    let rows = table();
    let mut g = None;
    status_fold(&mut g, &apply("infection", 3), &rows);
    let grant = g.expect("a grant");
    assert_eq!(grant.applies.len(), 1);
    let a = &grant.applies[0];
    assert_eq!((a.row, a.stacks, a.on), (8, 3, StatusApplyOn::SmashHit));
    assert!(a.steps.is_none());
}

#[test]
fn a_status_apply_of_a_missing_or_built_in_row_is_skipped_and_stacks_clamp() {
    let rows = table();
    let mut g = None;
    status_fold(&mut g, &apply("nope", 1), &rows);
    status_fold(&mut g, &apply("stun", 1), &rows);
    assert!(g.as_ref().is_none_or(|g| g.applies.is_empty()));
    status_fold(&mut g, &apply("infection", 99), &rows);
    assert_eq!(g.expect("a grant").applies[0].stacks, 10);
}

#[test]
fn a_status_apply_of_the_same_row_and_hit_folds_once() {
    let rows = table();
    let mut g = None;
    status_fold(&mut g, &apply("infection", 1), &rows);
    status_fold(&mut g, &apply("infection", 4), &rows);
    let grant = g.expect("a grant");
    assert_eq!(grant.applies.len(), 1);
    assert_eq!(grant.applies[0].stacks, 1);
}

#[test]
fn a_status_apply_keeps_its_steps_as_written() {
    let rows = table();
    let mut g = None;
    status_fold(
        &mut g,
        &kind(
            json!({ "type": "status_apply", "row": "infection", "on": "smash_hit",
            "steps": "smashes", "stacks": 1 }),
        ),
        &rows,
    );
    assert_eq!(
        g.expect("a grant").applies[0].steps,
        Some(crate::expertise::StepRef::Group(
            crate::expertise::StepGroup::Smashes
        ))
    );
}

#[test]
fn status_tunes_lay_over_by_field_and_stay_one_per_row() {
    let rows = table();
    let mut g = None;
    status_fold(
        &mut g,
        &kind(json!({ "type": "status_tune", "row": "infection", "spread_count": 2 })),
        &rows,
    );
    status_fold(
        &mut g,
        &kind(
            json!({ "type": "status_tune", "row": "infection", "spread_count": 3,
            "vulnerable_pct": true }),
        ),
        &rows,
    );
    status_fold(
        &mut g,
        &kind(json!({ "type": "status_tune", "row": "lull", "pulse": true })),
        &rows,
    );
    let grant = g.expect("a grant");
    assert_eq!(grant.tunes.len(), 2);
    let t = &grant.tunes[0];
    assert_eq!(t.row, 8);
    assert_eq!(t.spread_count, Some(3));
    assert!(t.vulnerable_pct && !t.pulse);
    assert!(grant.tunes[1].pulse);
    // A later level that does not name a flag keeps it on.
    let mut g2 = Some(grant);
    status_fold(
        &mut g2,
        &kind(json!({ "type": "status_tune", "row": "infection", "stack_cap": 4 })),
        &rows,
    );
    let t = &g2.expect("a grant").tunes[0];
    assert!(t.vulnerable_pct);
    assert_eq!((t.stack_cap, t.spread_count), (Some(4), Some(3)));
}

#[test]
fn the_world_has_a_status_row_only_when_a_style_names_one() {
    let mut r = rig(&Setup::new(vec![]), 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_status_row);
    assert!(world.status_of(state, ME).is_none());
}

// ---- No outcome moves ----

/// A gauge that fills on the first normal step and a full-gauge attack that reaches the rig's
/// foes; `per_soul` added when named.
fn fed_gauge(per_soul: Option<u32>) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } });
    if let Some(n) = per_soul {
        g["per_soul"] = json!(n);
    }
    g
}

/// What a played script leaves: the events, the final hash, the rng streams, and how often the
/// giant trigger started and a counter bonus was taken.
struct Played {
    log: Vec<(u32, DomainEvent)>,
    hash: u64,
    rng: String,
    triggers: usize,
    counters: usize,
}

/// A fixed script: fill the gauge, spend it on the full-gauge smash, take a counter (the window
/// opened by hand, then the dash-branch step pressed), two more combos and a smash, then idle. The
/// run is then written to a savepoint and restored: the copy hashes alike and, played on, hashes
/// alike every tick.
fn play(setup: &Setup) -> Played {
    let mut r = rig(setup, 2);
    r.walk("AB", 60);
    r.reset_combo();
    r.walk("AAB", 60);
    r.reset_combo();
    {
        let p = &mut st(&mut r.e).players[slot(0)];
        p.combat.counter_window = 30;
        p.combo.dash_strike_left = 1_000;
    }
    r.tick(press(false));
    st(&mut r.e).players[slot(0)].combo.dash_strike_left = 0;
    r.idle(60);
    r.reset_combo();
    r.walk("AB", 120);
    let mut b = restored_rig(&r, setup);
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..40 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored, tick {tick}");
    }
    let count = |f: fn(&DomainEvent) -> bool| r.log.iter().filter(|(_, e)| f(e)).count();
    Played {
        triggers: count(|e| matches!(e, DomainEvent::TriggerStarted { .. })),
        counters: count(|e| matches!(e, DomainEvent::CounterBonusTaken { .. })),
        hash: r.e.state_hash(),
        rng: format!("{:?}", st(&mut r.e).rng),
        log: r.log,
    }
}

/// The same events, hash and streams: nothing a dormant kind names moved a thing.
fn same(named: &Played, none: &Played) {
    assert_eq!(named.log, none.log, "the same events");
    assert_eq!(named.hash, none.hash, "the same final hash");
    assert_eq!(named.rng, none.rng, "the same streams");
    assert_eq!(
        (named.triggers, named.counters),
        (none.triggers, none.counters)
    );
}

/// A style naming every dormant kind plays as one naming none: no state, hash or event moves
/// (ADR-SIM-9 point 5). The dormant kinds are built without the pack check, which refuses them.
/// Each scenario shows the rules it sits beside do fire, so the comparison is never vacuous.
#[test]
fn a_style_naming_the_dormant_kinds_plays_as_one_naming_none() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 19);
    let status_tune = json!({ "type": "status_tune", "row": "infection", "spread_count": 3,
        "vulnerable_pct": true, "burst_soul": 5 });
    let harvest = json!({ "type": "smash_effect", "effect": { "type": "harvest" } });
    let none = Setup::new(vec![fed_gauge(None)]).smash_effect(Value::Null);
    let named = Setup::new(vec![fed_gauge(Some(5)), harvest, status_tune])
        .smash_effect(Value::Null)
        .unchecked();
    let base = play(&none);
    assert!(!base.log.is_empty(), "the script does something");
    same(&play(&named), &base);

    // The trigger's and the counter's dormant effects, beside the effects that run: the full-gauge
    // trigger starts and the counter is taken.
    let live = |extra: Vec<Value>| {
        let mut effects = vec![json!({ "type": "range_pct", "pct": 10 })];
        effects.extend(extra);
        json!({ "type": "giant_trigger", "ticks": 600, "effects": effects })
    };
    let bonus = |extra: Vec<Value>| {
        let mut effects = vec![json!({ "type": "damage_pct", "pct": 10 })];
        effects.extend(extra);
        json!({ "type": "counter_bonus", "window_ticks": 30, "effects": effects })
    };
    let none =
        Setup::new(vec![fed_gauge(None), live(vec![]), bonus(vec![])]).smash_effect(Value::Null);
    let named = Setup::new(vec![
        fed_gauge(None),
        live(vec![
            json!({ "type": "speed_pct", "pct": 20 }),
            json!({ "type": "harvest_extend", "ticks": 12, "max_ticks": 300 }),
            json!({ "type": "rally", "add_pct": 50, "ticks": 180, "regain_pct": 100 }),
            json!({ "type": "soul_heal_pct", "pct": 150 }),
        ]),
        bonus(vec![json!({ "type": "harvest_on_kill" })]),
    ])
    .smash_effect(Value::Null)
    .unchecked();
    let base = play(&none);
    assert!(base.triggers > 0, "the full-gauge trigger starts");
    assert!(base.counters > 0, "the counter bonus is taken");
    same(&play(&named), &base);

    // A trigger that names `start: counter`, with no gauge to start it, and `harvest_on_kill`:
    // the counter is taken and nothing starts the trigger, as before the start existed.
    let counter_start = |start: bool, extra: Vec<Value>| {
        let mut t = live(vec![]);
        if start {
            t["start"] = json!("counter");
        }
        Setup::new(vec![t, bonus(extra)])
            .smash_effect(Value::Null)
            .unchecked()
    };
    let base = play(&counter_start(false, vec![]));
    assert!(base.counters > 0, "the counter bonus is taken");
    assert_eq!(base.triggers, 0, "no gauge starts the trigger");
    same(
        &play(&counter_start(
            true,
            vec![json!({ "type": "harvest_on_kill" })],
        )),
        &base,
    );
}

/// `status_apply` and the `apply_row` smash have shipped, but a row the table lacks (a pack that
/// names no content row, here built unchecked) gives them nothing to put on anyone: the style
/// plays as one naming none.
#[test]
fn a_style_naming_a_row_the_table_lacks_plays_as_one_naming_none() {
    let status_apply = json!({ "type": "status_apply", "row": "infection", "on": "smash_hit",
        "steps": "smashes", "stacks": 1 });
    let apply_row = json!({ "type": "smash_effect",
        "effect": { "type": "apply_row", "row": "lull", "stacks": 2 } });
    let none = Setup::new(vec![fed_gauge(None)]).smash_effect(Value::Null);
    let base = play(&none);
    assert!(!base.log.is_empty(), "the script does something");
    for kind in [status_apply, apply_row] {
        let named = Setup::new(vec![fed_gauge(None), kind])
            .smash_effect(Value::Null)
            .unchecked();
        same(&play(&named), &base);
    }
}

#[test]
fn the_bundled_pack_names_no_content_row() {
    assert_eq!(
        crate::statuses::Statuses::bundled().rows().len(),
        crate::limits::MAX_BUILTIN_SLOTS
    );
    let r = rig(&Setup::new(vec![]), 1);
    let Run::V2 { world, .. } = r.e.run() else {
        panic!("the live rules");
    };
    assert!(!world.has_status_table && !world.has_status_row);
}
