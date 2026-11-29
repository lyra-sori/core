//! `gauge_fill_pct`: a spirit level that names it makes the gauge's own fills at that level that
//! percent of what they would be (floored, after each source's own caps, then held to the bar's
//! room). A child of `down_tests` on its rig; the sources are driven where they live, one call
//! each, and every number is a test value. "Gauge" is `weapon_gauge`.

use super::aura_tests::{idle, with};
use super::reaction_fill_tests::{filled, spend};
use super::*;
use crate::input::Input;
use crate::sim::World;
use crate::sim::entity::Who;
use serde_json::{Value, json};

fn gauge(fields: Value) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "step_cap": 100, "spend": spend() });
    for (k, v) in fields.as_object().into_iter().flatten() {
        g[k] = v.clone();
    }
    g
}

/// A spirit of three levels naming `pct` at level 3 only (levels do not inherit); `None` names
/// no `gauge_fill_pct` at all.
fn spirit(pct: Option<u32>) -> Value {
    let top = pct.map_or_else(Vec::new, |p| {
        vec![json!({ "type": "gauge_fill_pct", "pct": p })]
    });
    json!({ "type": "spirit", "decay_ticks": 600, "levels": [[], [], top] })
}

/// A rig of `players` players with a gauge of `fields` and the spirit; `level` is held by
/// player 0 (the countdown stays 0, so it holds).
fn rig_p(fields: Value, spirit_kind: Option<Value>, level: u8, players: u8) -> Rig {
    let mut kinds = vec![gauge(fields)];
    kinds.extend(spirit_kind);
    let setup = Setup::new(kinds).smash_effect(Value::Null).unchecked();
    let mut r = rig_party(&setup, 1, players);
    r.at = vec![FAR];
    st(&mut r.e).players[slot(0)].combat.spirit_level = level;
    r
}

/// `(gauge, step fill)` of player `i`.
fn state_of(r: &mut Rig, i: u8) -> (u32, u32) {
    let c = &st(&mut r.e).players[slot(i)].combat;
    (c.weapon_gauge, c.gauge_step_fill)
}

fn set_gauge(r: &mut Rig, i: u8, v: u32) {
    st(&mut r.e).players[slot(i)].combat.weapon_gauge = v;
}

/// Player `i`'s combo stands at a normal (path 0) or smash (path 1) first press.
fn stand_at(s: &mut State, i: u8, smash: bool) {
    let c = &mut s.players[slot(i)].combo;
    c.path = u32::from(smash);
    c.depth = 1;
}

/// A swing of player `i` hit `n` enemies: the events.
fn swing(r: &mut Rig, i: u8, smash: bool, n: u32) -> Vec<DomainEvent> {
    with(r, |w, s| {
        stand_at(s, i, smash);
        let owner = s.players.id(slot(i));
        let hits = crate::sim::player::Hits {
            n,
            fired: 0,
            outer: false,
            full_attack: false,
        };
        let mut ev = Vec::new();
        crate::sim::player::gauge_from_hits(w, s, owner, hits, &mut ev);
        ev
    })
}

/// Gauge A: `per_step` 10, `per_hit` 2, `step_cap` 12.
fn a_fields() -> Value {
    json!({ "per_step": 10, "per_hit": 2, "step_cap": 12 })
}

/// One normal step hitting one enemy on Gauge A at `level`, the spirit naming `pct`.
type Fill = (u32, u32, bool);

fn step_a(pct: Option<u32>, level: u8) -> (Vec<Fill>, (u32, u32)) {
    let mut r = rig_p(a_fields(), Some(spirit(pct)), level, 1);
    let ev = swing(&mut r, 0, false, 1);
    (filled(&ev), state_of(&mut r, 0))
}

#[test]
fn a_normal_step_is_scaled_after_its_cap_and_the_cap_measures_the_unscaled_fill() {
    // base 12 (per_step 10 + per_hit 2, held by step_cap 12)
    assert_eq!(
        step_a(None, 3),
        (vec![(12, 12, false)], (12, 12)),
        "unnamed"
    );
    assert_eq!(
        step_a(Some(200), 2),
        (vec![(12, 12, false)], (12, 12)),
        "level 2"
    );
    assert_eq!(
        step_a(Some(200), 0),
        (vec![(12, 12, false)], (12, 12)),
        "level 0"
    );
    assert_eq!(
        step_a(Some(100), 3),
        (vec![(12, 12, false)], (12, 12)),
        "100"
    );
    assert_eq!(
        step_a(Some(200), 3),
        (vec![(24, 24, false)], (24, 12)),
        "200"
    );
    assert_eq!(
        step_a(Some(150), 3),
        (vec![(18, 18, false)], (18, 12)),
        "150"
    );
    assert_eq!(step_a(Some(50), 3), (vec![(6, 6, false)], (6, 12)), "50");
    assert_eq!(
        step_a(Some(1), 3),
        (vec![], (0, 12)),
        "1: nothing, no event, cap spent"
    );
    assert_eq!(
        step_a(Some(1000), 3),
        (vec![(100, 100, true)], (100, 12)),
        "1000"
    );
}

#[test]
fn a_world_with_no_spirit_scales_nothing() {
    let mut r = rig_p(a_fields(), None, 3, 1);
    let ev = swing(&mut r, 0, false, 1);
    assert_eq!(
        (filled(&ev), state_of(&mut r, 0)),
        (vec![(12, 12, false)], (12, 12))
    );
}

#[test]
fn a_second_hit_of_the_step_adds_nothing_at_any_percent() {
    for pct in [50, 100, 200, 1000] {
        let mut r = rig_p(a_fields(), Some(spirit(Some(pct))), 3, 1);
        swing(&mut r, 0, false, 1);
        let before = state_of(&mut r, 0);
        let ev = swing(&mut r, 0, false, 1);
        assert_eq!(
            (filled(&ev), state_of(&mut r, 0)),
            (vec![], before),
            "pct {pct}"
        );
    }
}

#[test]
fn the_scaled_fill_is_held_to_the_room() {
    let mut r = rig_p(a_fields(), Some(spirit(Some(200))), 3, 1);
    set_gauge(&mut r, 0, 90);
    let ev = swing(&mut r, 0, false, 1);
    assert_eq!(filled(&ev), [(10, 100, true)]);
    assert_eq!(
        state_of(&mut r, 0),
        (100, 10),
        "the cap measures what the hits added"
    );
}

#[test]
fn a_capped_step_doubles_and_the_next_step_doubles_again() {
    let fields = json!({ "per_step": 3, "step_cap": 3 });
    let mut r = rig_p(fields, Some(spirit(Some(200))), 3, 1);
    let ev = swing(&mut r, 0, false, 1);
    assert_eq!(filled(&ev), [(6, 6, false)], "6, not 3");
    st(&mut r.e).players[slot(0)].combat.gauge_step_fill = 0;
    let ev = swing(&mut r, 0, false, 1);
    assert_eq!(filled(&ev), [(6, 12, false)]);
}

#[test]
fn a_smash_wave_is_scaled_after_its_cap() {
    let fields = json!({ "per_smash_hit": 4, "smash_cap": 8 });
    let mut r = rig_p(fields.clone(), Some(spirit(Some(100))), 3, 1);
    assert_eq!(filled(&swing(&mut r, 0, true, 3)), [(8, 8, false)]);
    let mut r = rig_p(fields, Some(spirit(Some(200))), 3, 1);
    assert_eq!(filled(&swing(&mut r, 0, true, 3)), [(16, 16, false)]);
    assert_eq!(state_of(&mut r, 0), (16, 8));
}

fn cold<R>(
    r: &mut Rig,
    f: impl FnOnce(&World, &mut State, &mut Vec<DomainEvent>) -> R,
) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let mut ev = Vec::new();
        f(w, s, &mut ev);
        ev
    })
}

#[test]
fn a_ram_pulse_is_scaled_after_its_cap() {
    let fields = json!({ "per_ram_hit": 3, "ram_cap": 5 });
    for (pct, foes, want) in [(100, 3, 9), (200, 3, 18), (100, 7, 15), (200, 7, 30)] {
        let mut r = rig_p(fields.clone(), Some(spirit(Some(pct))), 3, 1);
        let ev = cold(&mut r, |w, s, ev| {
            crate::sim::player::ram_fill(w, s, slot(0), foes, ev);
        });
        assert_eq!(filled(&ev), [(want, want, false)], "{pct} {foes}");
    }
}

#[test]
fn a_damage_fill_is_scaled() {
    let fields = json!({ "from_damage_pct": 50 });
    for (pct, lost, want) in [(100, 10, 5), (200, 10, 10), (100, 40, 20), (200, 40, 40)] {
        let mut r = rig_p(fields.clone(), Some(spirit(Some(pct))), 3, 1);
        st(&mut r.e).players[slot(0)].max_hp = 100;
        st(&mut r.e).players[slot(0)].hp = 100;
        let ev = cold(&mut r, |w, s, ev| {
            crate::sim::player::gauge_from_damage(w, s, slot(0), lost, ev);
        });
        assert_eq!(filled(&ev), [(want, want, false)], "{pct} {lost}");
    }
}

fn soul(per_soul: u32, pct: u32) -> Vec<(u32, u32, bool)> {
    let mut r = rig_p(
        json!({ "per_soul": per_soul }),
        Some(spirit(Some(pct))),
        3,
        1,
    );
    let ev = cold(&mut r, |w, s, ev| {
        crate::sim::player::harvest_fill(w, s, slot(0), ev);
    });
    filled(&ev)
}

#[test]
fn a_soul_is_scaled() {
    assert_eq!(soul(4, 100), [(4, 4, false)]);
    assert_eq!(soul(4, 200), [(8, 8, false)]);
}

#[test]
fn a_scaled_fill_floors_and_has_no_minimum() {
    assert_eq!(soul(3, 150), [(4, 4, false)], "4.5 floors to 4");
    assert_eq!(soul(3, 50), [(1, 1, false)], "1.5 floors to 1");
    assert_eq!(soul(1, 50), [], "0.5 floors to 0: no event");
}

#[test]
fn a_reaction_is_scaled() {
    for (pct, want) in [(100, 5), (200, 10)] {
        let mut r = super::reaction_fill_tests::rig_k(
            vec![super::reaction_fill_tests::gauge(5), spirit(Some(pct))],
            1,
            1,
        );
        st(&mut r.e).players[slot(0)].combat.spirit_level = 3;
        let ev = super::reaction_fill_tests::vaporize(&mut r, 0);
        assert_eq!(filled(&ev), [(want, want, false)], "{pct}");
    }
}

// ---- a song ----

fn songs_json() -> Value {
    json!({ "reach_px": 160,
        "attack": { "step": ["main","main","smash"], "ticks": 600, "pct": 20 } })
}

fn sung(pct: u32) -> Vec<(u32, u32, bool)> {
    let kinds = vec![gauge(json!({ "per_song": 6 })), spirit(Some(pct))];
    let setup = Setup::new(kinds).songs(songs_json()).unchecked();
    let mut r = rig_party(&setup, 1, 1);
    r.at = vec![FAR];
    st(&mut r.e).companions.clear();
    st(&mut r.e).players[ME].combat.spirit_level = 3;
    r.lead = 0;
    r.walk_for(&[0], "AAB", 0);
    for _ in 0..300 {
        if r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::GaugeFilled { .. }))
        {
            break;
        }
        r.tick_who(&[0], Input::default());
    }
    let evs: Vec<DomainEvent> = r.log.iter().map(|(_, e)| e.clone()).collect();
    filled(&evs)
}

#[test]
fn a_song_is_scaled() {
    assert_eq!(sung(100), [(6, 6, false)]);
    assert_eq!(sung(200), [(12, 12, false)]);
}

// ---- what is not scaled ----

#[test]
fn a_counters_payout_is_not_scaled() {
    for pct in [100, 200] {
        let kinds = vec![
            gauge(json!({})),
            crate::sim::counter_tests::counter_kind(
                json!([{ "type": "gauge_fill_pct", "pct": 20 }]),
            ),
            spirit(Some(pct)),
        ];
        let setup = Setup::new(kinds).smash_effect(Value::Null).unchecked();
        let mut r = rig_party(&setup, 1, 1);
        r.at = vec![FAR];
        st(&mut r.e).players[slot(0)].combat.spirit_level = 3;
        let ev = cold(&mut r, |w, s, ev| {
            let g = w.counter_of(s, slot(0)).expect("a counter").clone();
            crate::sim::player::counter_pay(w, s, slot(0), &g, (Who::Enemy(0), 0), ev);
        });
        assert_eq!(filled(&ev), [(20, 20, false)], "pct {pct}");
    }
}

#[test]
fn a_culls_fill_is_not_scaled() {
    for pct in [100, 200] {
        let cull = json!({ "type": "cull", "threshold": { "max_pct": 20 }, "steps": "smashes",
            "effects": [{ "type": "gauge_fill_pct", "pct": 2 }] });
        let setup = Setup::new(vec![gauge(json!({})), cull, spirit(Some(pct))])
            .smash_effect(Value::Null)
            .unchecked();
        let mut r = rig_party(&setup, 1, 1);
        r.at = vec![FAR];
        st(&mut r.e).players[slot(0)].combat.spirit_level = 3;
        st(&mut r.e).enemies[0].max_hp = 1_000_000;
        st(&mut r.e).enemies[0].hp = 10;
        set_gauge(&mut r, 0, 50);
        let ev = cold(&mut r, |w, s, ev| {
            stand_at(s, 0, true);
            let plan =
                crate::sim::player::cull_plan(w, s, slot(0), false, 1000, 0).expect("culled");
            crate::sim::player::cull_after(w, s, slot(0), plan, 0, ev);
        });
        assert_eq!(filled(&ev), [(2, 52, false)], "pct {pct}");
    }
}

#[test]
fn a_sweep_refund_is_not_scaled() {
    for pct in [100, 200] {
        let seg = json!({ "type": "segment_burst", "segments": 5, "radius_px": 48,
            "damage_pct": 30, "damage_type": "strike",
            "effects": [{ "type": "sweep_refund", "segments": 1 }] });
        let setup = Setup::new(vec![gauge(json!({})), seg, spirit(Some(pct))])
            .smash_effect(Value::Null)
            .unchecked();
        let mut r = rig_party(&setup, 1, 1);
        r.at = vec![FAR];
        st(&mut r.e).players[slot(0)].combat.spirit_level = 3;
        let ev = cold(&mut r, |w, s, ev| {
            stand_at(s, 0, true);
            crate::sim::player::sweep_refund(w, s, slot(0), ev);
        });
        assert_eq!(
            filled(&ev),
            [(20, 20, false)],
            "ceil(1 * 100 / 5), pct {pct}"
        );
    }
}

// ---- players and levels ----

#[test]
fn only_the_player_at_the_level_is_scaled_and_a_fall_to_level_2_stops_it() {
    let mut r = rig_p(a_fields(), Some(spirit(Some(200))), 3, 2);
    let (a, b) = (swing(&mut r, 0, false, 1), swing(&mut r, 1, false, 1));
    assert_eq!(
        (filled(&a), filled(&b)),
        (vec![(24, 24, false)], vec![(12, 12, false)])
    );
    let mut r = rig_p(a_fields(), Some(spirit(Some(200))), 3, 1);
    st(&mut r.e).players[slot(0)].combat.spirit_decay = 1;
    idle(&mut r, 1);
    assert_eq!(st(&mut r.e).players[slot(0)].combat.spirit_level, 2);
    st(&mut r.e).players[slot(0)].combat.gauge_step_fill = 0;
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 0;
    let ev = swing(&mut r, 0, false, 1);
    assert_eq!(filled(&ev), [(12, 12, false)]);
}

#[test]
fn a_spirit_with_no_gauge_and_a_gauge_with_no_fills_add_nothing() {
    let setup = Setup::new(vec![spirit(Some(200))])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig_party(&setup, 1, 1);
    r.at = vec![FAR];
    st(&mut r.e).players[slot(0)].combat.spirit_level = 3;
    let ev = swing(&mut r, 0, false, 1);
    assert_eq!(filled(&ev), []);
    let mut r = rig_p(json!({}), Some(spirit(Some(200))), 3, 1);
    let ev = swing(&mut r, 0, false, 1);
    assert_eq!(filled(&ev), []);
}

// ---- dormancy ----

/// 600 ticks of one script in which the gauge fills: a normal press every 20 ticks and a smash
/// every 100, a foe in reach. The spirit level is put back to `hold` after every tick (and before
/// the first), so the two worlds meet the same level; the state hash and every event of every
/// tick come back.
fn script(spirit_kind: Option<Value>, hold: u8) -> Vec<(u64, Vec<String>)> {
    let mut kinds = vec![gauge(json!({ "per_step": 10, "per_hit": 2, "step_cap": 12,
        "per_smash_hit": 3, "smash_cap": 9 }))];
    kinds.extend(spirit_kind);
    let setup = Setup::new(kinds).smash_effect(Value::Null).unchecked();
    let mut r = rig_party(&setup, 1, 1);
    r.at = vec![REACH];
    r.place();
    let mut log = Vec::new();
    for t in 0..600u32 {
        st(&mut r.e).players[slot(0)].combat.spirit_level = hold;
        let input = match t % 20 {
            1 if t % 100 == 41 => press(true),
            1 => press(false),
            _ => Input::default(),
        };
        r.tick(input);
        let text = r.e.events().iter().map(|e| format!("{e:?}")).collect();
        log.push((r.e.state_hash(), text));
    }
    log
}

fn fills_in(log: &[(u64, Vec<String>)], amount: u32) -> bool {
    let needle = format!("amount: {amount},");
    log.iter().any(|(_, ev)| {
        ev.iter()
            .any(|e| e.contains("GaugeFilled") && e.contains(&needle))
    })
}

#[test]
fn the_percent_changes_no_tick_below_its_level_and_doubles_the_fills_at_it() {
    let base = script(Some(spirit(None)), 0);
    assert_eq!(base.len(), 600);
    assert!(
        fills_in(&base, 12),
        "the script's steps fill 12 (it reaches the rule)"
    );
    for hold in [0, 1, 2] {
        let (named, unnamed) = (
            script(Some(spirit(Some(200))), hold),
            script(Some(spirit(None)), hold),
        );
        assert_eq!(
            named, unnamed,
            "held at level {hold}: every tick's hash and event"
        );
    }
    // The arm that must differ: held at level 3.
    let (named, unnamed) = (
        script(Some(spirit(Some(200))), 3),
        script(Some(spirit(None)), 3),
    );
    assert_ne!(named, unnamed);
    assert!(
        fills_in(&named, 24) && !fills_in(&unnamed, 24),
        "the fills are doubled"
    );
    // 100 reads as unscaled, at the level.
    assert_eq!(
        script(Some(spirit(Some(100))), 3),
        unnamed,
        "100 equals the unnamed world"
    );
}

// ---- the room, the player and the level, outside `gauge_from_hits` ----

type Src = fn(&mut Rig, u8) -> Vec<Fill>;

fn by_soul(r: &mut Rig, i: u8) -> Vec<Fill> {
    filled(&cold(r, |w, s, ev| {
        crate::sim::player::harvest_fill(w, s, slot(i), ev);
    }))
}

fn by_reaction(r: &mut Rig, i: u8) -> Vec<Fill> {
    filled(&cold(r, |w, s, ev| {
        crate::sim::player::reaction_fill(w, s, slot(i), ev);
    }))
}

fn by_ram(r: &mut Rig, i: u8) -> Vec<Fill> {
    filled(&cold(r, |w, s, ev| {
        crate::sim::player::ram_fill(w, s, slot(i), 1, ev);
    }))
}

fn by_damage(r: &mut Rig, i: u8) -> Vec<Fill> {
    st(&mut r.e).players[slot(i)].max_hp = 100;
    filled(&cold(r, |w, s, ev| {
        crate::sim::player::gauge_from_damage(w, s, slot(i), 10, ev);
    }))
}

/// Each source with its gauge fields and the unscaled amount it adds on an empty bar.
fn sources() -> Vec<(&'static str, Src, Value, u32)> {
    vec![
        ("soul", by_soul, json!({ "per_soul": 10 }), 10),
        ("reaction", by_reaction, json!({ "per_reaction": 7 }), 7),
        ("ram", by_ram, json!({ "per_ram_hit": 6, "ram_cap": 5 }), 6),
        ("damage", by_damage, json!({ "from_damage_pct": 50 }), 5),
    ]
}

#[test]
fn a_scaled_fill_is_held_to_the_room_in_every_source() {
    // The gauge at 90 (98 for the reaction): the doubled fill passes the room and lands as the
    // room. Doubled, the soul's 10 is 20, the reaction's 7 is 14, the ram's 6 is 12, the damage's 5
    // is 10 (the damage case starts at 96, so its room is 4).
    for (name, src, fields, _) in sources() {
        let (start, room) = match name {
            "reaction" => (98, 2),
            "damage" => (96, 4),
            _ => (90, 10),
        };
        let mut r = rig_p(fields, Some(spirit(Some(200))), 3, 1);
        set_gauge(&mut r, 0, start);
        assert_eq!(src(&mut r, 0), [(room, 100, true)], "{name}");
        assert_eq!(state_of(&mut r, 0).0, 100, "{name}");
    }
}

#[test]
fn a_scaled_fill_goes_to_the_player_at_the_level_in_every_source() {
    // Only player 0 at level 3, then only player 1: the other gets the unscaled amount.
    for (name, src, fields, base) in sources() {
        for scaled_one in [0u8, 1] {
            let mut r = rig_p(fields.clone(), Some(spirit(Some(200))), 0, 2);
            st(&mut r.e).players[slot(0)].combat.spirit_level = 0;
            st(&mut r.e).players[slot(scaled_one)].combat.spirit_level = 3;
            let other = 1 - scaled_one;
            assert_eq!(
                src(&mut r, other),
                [(base, base, false)],
                "{name}: player {other} is unscaled"
            );
            let mut r = rig_p(fields.clone(), Some(spirit(Some(200))), 0, 2);
            st(&mut r.e).players[slot(scaled_one)].combat.spirit_level = 3;
            assert_eq!(
                src(&mut r, scaled_one),
                [(base * 2, base * 2, false)],
                "{name}: player {scaled_one} is doubled"
            );
        }
    }
}

#[test]
fn a_scaled_fill_needs_the_level_in_every_source() {
    for (name, src, fields, base) in sources() {
        for level in [0u8, 1, 2] {
            let mut r = rig_p(fields.clone(), Some(spirit(Some(200))), level, 1);
            assert_eq!(
                src(&mut r, 0),
                [(base, base, false)],
                "{name} at level {level}"
            );
        }
    }
}
