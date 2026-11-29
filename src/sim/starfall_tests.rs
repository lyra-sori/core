//! The Staff's `crescendo` (ADR-SIM-9 points 5 to 7): each combo smash reads the A presses of its
//! combo path into a wider burst, a longer aura and a larger stagger fill. A child of
//! `down_tests`, using its rig; every number is a test value, not content.

use super::aura_tests::{ALL, Src, idle, setup_with, shot_of, with};
use super::*;
use crate::attack::{DamageType, ZoneShape};
use crate::sim::entity::Who;
use crate::sim::state::{Linger, LingerAnchor};
use crate::sim::world::CrescendoGrant;

fn crescendo(burst: u32, aura: u32, stagger: u32, stop: u32) -> Value {
    json!({ "type": "crescendo", "burst_pct": burst, "aura_pct": aura,
        "stagger_pct": stagger, "hit_stop_ticks": stop })
}

/// A smash with one circle box of 100 px, a stagger of 25, of `element`.
fn smash_attack(element: Option<&str>) -> Value {
    let mut phase = json!({ "kind": "active", "ticks": 3, "damage": 1000, "stagger": 25,
        "hit_box": { "type": "circle", "radius": 25_600,
                     "offset": { "forward": 0, "right": 0 } } });
    if let Some(e) = element {
        phase["type"] = json!(e);
    }
    json!({ "inline": [phase, { "kind": "recovery", "ticks": 10 }] })
}

/// A setup whose every smash step the tests press is the attack above, the level 0 kinds named.
fn setup(kinds: Vec<Value>, element: Option<&str>) -> Setup {
    let mut s = Setup::new(kinds).unchecked();
    for p in ["B", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB"] {
        s = s.attack(p, smash_attack(element));
    }
    s
}

/// The aura row of the aura tests: ticks 300, every cooldown 60 (the area's 30).
fn aura_table() -> Vec<Value> {
    let mut a = json!({ "id": "aura", "targets": ALL, "stack_cap": 1, "ticks": 300 });
    a["aura"] = json!({
        "elements": ["pyro", "hydro", "electro", "cryo", "dendro"],
        "apply_cooldowns": { "normals": 60, "smashes": 60, "area": 30 }
    });
    vec![a]
}

/// `width_pct` of player 0's combo run once `presses` are walked (the last starts the run).
fn width_of(r: &mut Rig, presses: &str) -> u32 {
    r.walk(presses, 0);
    let s = st(&mut r.e);
    let me = s.players.id(slot(0));
    s.runs
        .iter()
        .find(|x| x.owner == me && x.slot == 0)
        .map(|x| x.width_pct)
        .expect("the combo run")
}

fn width_in(kinds: Vec<Value>, presses: &str) -> u32 {
    width_of(&mut rig(&setup(kinds, None), 1), presses)
}

#[test]
fn held_at_scales_each_total_by_the_presses_and_holds_each_cap() {
    let a = CrescendoGrant {
        burst_pct: 10,
        aura_pct: 30,
        stagger_pct: 30,
        hit_stop_ticks: 2,
    };
    let g = |n, b: CrescendoGrant| {
        let h = b.held_at(n);
        (h.burst_pct, h.aura_pct, h.stagger_pct, h.hit_stop_ticks)
    };
    assert_eq!(g(0, a), (0, 0, 0, 0));
    assert_eq!(g(1, a), (10, 30, 30, 2));
    assert_eq!(g(4, a), (40, 120, 120, 8));
    assert_eq!(g(5, a), (50, 150, 150, 10));
    let b = CrescendoGrant {
        burst_pct: 25,
        aura_pct: 250,
        stagger_pct: 250,
        hit_stop_ticks: 7,
    };
    assert_eq!(g(4, b), (100, 1000, 1000, 28));
    assert_eq!(g(5, b), (100, 1000, 1000, 30));
}

#[test]
fn the_burst_widens_a_smash_by_its_presses() {
    let k = || vec![crescendo(10, 0, 0, 0)];
    let none = width_in(Vec::new(), "B");
    assert_eq!(width_in(k(), "B"), none, "n = 0 changes nothing");
    let mut r = rig(&setup(k(), None), 1);
    assert_eq!(width_of(&mut r, "AB"), none + 10);
    let mut r = rig(&setup(k(), None), 1);
    assert_eq!(width_of(&mut r, "AAAAB"), none + 40);
}

#[test]
fn the_burst_total_is_held_at_its_cap() {
    let k = vec![crescendo(25, 0, 0, 0)];
    let none = width_in(Vec::new(), "B");
    assert_eq!(width_in(k.clone(), "AAAAB"), none + 100);
    assert_eq!(width_in(k, "AAAAAB"), none + 100, "125 held to 100");
}

#[test]
fn a_normal_step_takes_no_burst() {
    let k = vec![crescendo(10, 0, 0, 0)];
    let none = width_in(Vec::new(), "AAAA");
    assert_eq!(width_in(k, "AAAA"), none);
}

#[test]
fn a_foe_at_the_burst_edge_is_missed_before_and_hit_after() {
    // 100 px circle: a foe 150 px out is outside it at n = 0 and inside it at 10 percent x 4.
    let hit_at = |presses: &str, kinds: Vec<Value>| {
        let mut r = rig(&setup(kinds, None), 1);
        r.at = vec![150];
        r.walk(presses, 30);
        r.dealt > 0
    };
    let k = || vec![crescendo(20, 0, 0, 0)];
    assert!(!hit_at("B", k()));
    assert!(hit_at("AAAAB", k()));
}

/// The gauge an elite holds after one smash of `presses`.
fn gauge_after(kinds: Vec<Value>, presses: &str) -> u32 {
    let mut r = elite_rig(&setup(kinds, None), 1, 10_000);
    r.walk(presses, 30);
    elite_gauge(&mut r, 0).0
}

#[test]
fn the_stagger_fill_grows_by_its_presses_truncated() {
    let k = || vec![crescendo(0, 0, 30, 0)];
    assert_eq!(gauge_after(Vec::new(), "AAAAB"), 25);
    assert_eq!(gauge_after(k(), "B"), 25);
    assert_eq!(gauge_after(k(), "AAAAB"), 25 * 220 / 100);
    assert_eq!(gauge_after(k(), "AAAAAB"), 25 * 250 / 100);
}

#[test]
fn a_normal_step_fills_no_more() {
    // The normal step names a stagger of 25 itself, so the scaling arm is the only thing that
    // could move it: 25 stays 25 with the grant (30 x 3 A presses would make it 25 * 190 / 100).
    let gauge = |kinds: Vec<Value>| {
        let s = setup(kinds, None).attack("AAAA", smash_attack(None));
        let mut r = elite_rig(&s, 1, 10_000);
        r.walk("AAAA", 30);
        elite_gauge(&mut r, 0).0
    };
    assert_eq!(gauge(Vec::new()), 25);
    assert_eq!(gauge(vec![crescendo(0, 0, 30, 0)]), 25);
}

/// The ticks the pyro aura holds on the foe after a smash of `presses`, and its event length.
fn aura_setup(kinds: Vec<Value>, ticks: u32, element: &str) -> Setup {
    let mut a = aura_table();
    a[0]["ticks"] = json!(ticks);
    let mut s = setup_with(a, kinds);
    for p in ["B", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB"] {
        s = s.attack(p, smash_attack(Some(element)));
    }
    s
}

/// What the pyro aura on the foe holds after a smash of `presses`: its length and the length the
/// `StatusApplied` event reported.
fn aura_after(kinds: Vec<Value>, ticks: u32, presses: &str) -> (u32, u32) {
    let mut r = rig(&aura_setup(kinds, ticks, "pyro"), 1);
    r.walk(presses, 2);
    let c = st(&mut r.e).enemies[0]
        .statuses
        .content
        .iter()
        .next()
        .cloned()
        .expect("laid");
    let ev = r
        .log
        .iter()
        .find_map(|(_, e)| match e {
            DomainEvent::StatusApplied {
                status,
                duration_ticks,
                ..
            } if status.as_str() == "aura" => Some(*duration_ticks),
            _ => None,
        })
        .expect("the lay's event");
    (c.total, ev)
}

#[test]
fn the_aura_a_smash_lays_lasts_longer_by_its_presses() {
    let k = || vec![crescendo(0, 30, 0, 0)];
    assert_eq!(aura_after(k(), 300, "B"), (300, 300));
    assert_eq!(aura_after(k(), 300, "AAAAB"), (660, 660));
    assert_eq!(aura_after(k(), 300, "AAAAAB"), (750, 750));
}

#[test]
fn the_aura_length_is_held_at_the_status_bound() {
    // 250 x 4 presses is held to 1,000 percent: 18,000 x 11 would pass the 36,000 bound.
    assert_eq!(
        aura_after(vec![crescendo(0, 250, 0, 0)], 18_000, "AAAAB").0,
        36_000
    );
}

#[test]
fn the_aura_length_rounds_a_bonus_up() {
    assert_eq!(
        aura_after(vec![crescendo(0, 30, 0, 0)], 7, "AB").0,
        10,
        "7 + ceil(2.1)"
    );
}

#[test]
fn a_normal_step_lays_the_plain_length() {
    let mut s = aura_setup(vec![crescendo(0, 30, 0, 0)], 300, "pyro");
    s = s.attack(
        "AAAA",
        json!({ "inline": [{ "kind": "active", "ticks": 3, "damage": 1000, "type": "pyro",
        "hit_box": { "type": "circle", "radius": 25_600, "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 10 }] }),
    );
    let mut r = rig(&s, 1);
    r.walk("AAAA", 2);
    let c = st(&mut r.e).enemies[0]
        .statuses
        .content
        .iter()
        .next()
        .cloned()
        .expect("laid");
    assert_eq!(c.total, 300);
}

/// The every-tick record of a script of presses: the events and the hash after each tick.
fn played(setup: &Setup, presses: &[&str]) -> (Vec<(u32, DomainEvent)>, Vec<u64>) {
    let mut r = elite_rig(setup, 1, 10_000);
    r.trace = Some(Vec::new());
    r.idle(80);
    for p in presses {
        r.reset_combo();
        r.walk(p, 120);
    }
    (r.log, r.trace.unwrap_or_default())
}

const SCRIPT: [&str; 4] = ["B", "AAAAB", "AB", "AAAAAB"];

#[test]
fn a_crescendo_naming_only_the_stop_moves_nothing() {
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &SCRIPT);
    let stop = played(
        &aura_setup(vec![crescendo(0, 0, 0, 30)], 300, "pyro"),
        &SCRIPT,
    );
    assert!(none.0 == stop.0, "the same events");
    assert_eq!(none.1, stop.1, "the same hash every tick");
}

#[test]
fn a_crescendo_with_no_a_press_before_a_smash_moves_nothing() {
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &["B", "B"]);
    let named = played(
        &aura_setup(vec![crescendo(25, 250, 250, 7)], 300, "pyro"),
        &["B", "B"],
    );
    assert!(none.0 == named.0, "the same events");
    assert_eq!(none.1, named.1, "the same hash every tick");
}

#[test]
fn a_crescendo_with_a_press_before_a_smash_moves_the_run() {
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &SCRIPT);
    let named = played(
        &aura_setup(vec![crescendo(10, 30, 30, 2)], 300, "pyro"),
        &SCRIPT,
    );
    assert!(none.0 != named.0, "the events differ (the aura length)");
    let first = none.1.iter().zip(&named.1).position(|(a, b)| a != b);
    assert!(first.is_some(), "the hash moves");
}

#[test]
fn the_encore_wave_presses_do_not_count_for_the_burst() {
    // An encore window running with a wave of 3 presses: the burst still counts the path's four.
    let encore = json!({ "type": "encore", "step": ["main", "main", "main", "main", "main", "smash"],
        "skip_presses": 3, "ticks": 300, "speed_pct": 25, "wave_presses": 3 });
    let kinds = vec![crescendo(10, 0, 0, 0), encore];
    let none = width_in(Vec::new(), "B");
    let mut r = rig(&setup(kinds, None), 1);
    st(&mut r.e).players[slot(0)].combat.encore_ticks = 200;
    assert_eq!(width_of(&mut r, "AAAAB"), none + 40, "not 70");
}

/// Player 0's combo set to `path` (a smash last) and `aura::hit` run on enemy 0 with `element`:
/// the lay's outcome, the event and the state of the aura slot.
fn smash_lay(
    r: &mut Rig,
    path_bits: u32,
    depth: u8,
    element: DamageType,
) -> (Option<crate::sim::aura::Laid>, Vec<DomainEvent>) {
    with(r, |w, s| {
        let mut b = shot_of(s, 0, None, Who::Enemy(0), Some(element), Src::Smash, 700);
        s.players[slot(0)].combo.path = path_bits;
        s.players[slot(0)].combo.depth = depth;
        b.combo = true;
        let mut ev = Vec::new();
        let got = crate::sim::aura::hit(w, s, slot(0), &b, Who::Enemy(0), 700, &mut ev);
        (got, ev)
    })
}

#[test]
fn a_second_smash_on_the_same_aura_refreshes_and_another_element_replaces_at_the_long_length() {
    // AAAAB: path 0b10000, depth 5, four A presses: 300 + 360 = 660 on all three lays.
    let mut table = aura_table();
    table[0]["aura"]["apply_cooldowns"]["smashes"] = json!(1);
    let s = setup_with(table, vec![crescendo(0, 30, 0, 0)]);
    let mut r = rig(&s, 1);
    let laid = |r: &mut Rig, element| {
        let (got, ev) = smash_lay(r, 0b10000, 5, element);
        let c = st(&mut r.e).enemies[0].statuses.content[0];
        let ticks = ev.iter().find_map(|e| match e {
            DomainEvent::StatusApplied { duration_ticks, .. } => Some(*duration_ticks),
            _ => None,
        });
        (got, c.ticks_left, c.total, ticks)
    };
    assert_eq!(
        laid(&mut r, DamageType::Pyro),
        (Some(crate::sim::aura::Laid::Pushed), 660, 660, Some(660))
    );
    // Age the slot: a refresh must put the full length back, not leave the old count.
    with(&mut r, |_, s| {
        s.enemies[0].statuses.content[0].ticks_left = 100
    });
    idle(&mut r, 2);
    let first = laid(&mut r, DamageType::Pyro);
    assert_eq!(
        first,
        (Some(crate::sim::aura::Laid::Refreshed), 660, 660, Some(660))
    );
    with(&mut r, |_, s| {
        s.enemies[0].statuses.content[0].ticks_left = 100
    });
    idle(&mut r, 2);
    let (got, ..) = (laid(&mut r, DamageType::Hydro), ());
    assert_eq!(
        got,
        (
            Some(crate::sim::aura::Laid::Replaced { held: 3 }),
            660,
            660,
            Some(660)
        )
    );
}

#[test]
fn the_spirits_extra_presses_do_not_count_for_the_burst() {
    // A spirit level with 3 extra presses is standing: the burst still counts the path's four.
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200,
        "levels": [[{ "type": "extra_presses", "presses": 3 }]] });
    let kinds = vec![crescendo(10, 0, 0, 0), spirit];
    let none = width_in(Vec::new(), "B");
    let mut r = rig(&setup(kinds, None), 1);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.spirit_level = 1;
        c.spirit_decay = 1_200;
    }
    assert_eq!(width_of(&mut r, "AAAAB"), none + 40, "not 70");
}

#[test]
fn a_pulls_resisted_fill_is_not_scaled_by_the_presses() {
    // The elite resists the pull whole: the pull's row (7) is added once, never scaled; the
    // smash's own fill of 25 is (30 percent a press).
    let gauge = |kinds: Vec<Value>, presses: &str| {
        let s = setup(kinds, None)
            .rule("stagger_values", json!({ "pull": 7 }))
            .smash_effect(json!({ "type": "pull", "distance": 0, "ticks": 1 }));
        let mut r = elite_rig(&s, 1, 10_000);
        r.walk(presses, 30);
        elite_gauge(&mut r, 0).0
    };
    let k = || vec![crescendo(0, 0, 30, 0)];
    assert_eq!(gauge(Vec::new(), "AAAAB"), 25 + 7);
    assert_eq!(gauge(k(), "B"), 25 + 7);
    assert_eq!(gauge(k(), "AB"), 25 * 130 / 100 + 7, "n = 1");
    assert_eq!(
        gauge(k(), "AAAAB"),
        25 * 220 / 100 + 7,
        "n = 4: not 7 x 2.2"
    );
}

#[test]
fn a_hit_that_is_no_combo_hit_during_a_live_smash_combo_fills_nothing() {
    // AAAAB stands (four presses, a smash last), but the swing that lands is another slot's run
    // (a rune's or a skill's attack), carrying the same phase fill of 25 and the rules' fill of a
    // smash step: it is no combo hit and fills nothing, where the combo's own swing fills 55.
    let wound = json!({ "inline": [
        { "kind": "wind_up", "ticks": 6 },
        { "kind": "active", "ticks": 3, "damage": 1000, "stagger": 25,
          "hit_box": { "type": "circle", "radius": 25_600,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 10 }] });
    let run = |other_slot: bool| {
        let s = setup(vec![crescendo(0, 0, 30, 0)], None).attack("AAAAB", wound.clone());
        let mut r = elite_rig(&s, 1, 10_000);
        {
            // The rules' fill of a smash step, which a non-combo swing would take as well.
            let Run::V2 { world, .. } = r.e.run_mut() else {
                panic!("the live rules");
            };
            std::sync::Arc::make_mut(world).tuning.stagger_smash = 20;
        }
        r.walk("AAAAB", 0);
        if other_slot {
            let other = crate::sim::player::COMBO_SLOT.wrapping_add(1);
            with(&mut r, |_, s| {
                let me = s.players.id(slot(0));
                for x in s.runs.iter_mut().filter(|x| x.owner == me) {
                    x.slot = other;
                }
            });
        }
        let before = r.dealt;
        r.idle(40);
        (elite_gauge(&mut r, 0).0, r.dealt > before)
    };
    assert_eq!(
        run(false),
        (25 * 220 / 100, true),
        "the control: the combo's swing"
    );
    assert_eq!(
        run(true),
        (0, true),
        "the other slot's swing hurts and fills nothing"
    );
}

/// The gauge of an elite after AAAAB with the counter's and the accent's fill factors stamped on
/// the smash step: a wind-up gives the tick to stamp them in.
fn composed_gauge(crescendo_pct: u32) -> u32 {
    let counter =
        crate::sim::counter_tests::counter_kind(json!([{ "type": "stagger_pct", "pct": 150 }]));
    let accent = super::beat_tests::accent_kind(4, 0, 30, vec![]);
    let mut kinds = vec![super::beat_tests::beat_kind(30, 4, 6, 20), counter, accent];
    if crescendo_pct > 0 {
        kinds.push(crescendo(0, 0, crescendo_pct, 0));
    }
    let wound = json!({ "inline": [
        { "kind": "wind_up", "ticks": 6 },
        { "kind": "active", "ticks": 3, "damage": 1000, "stagger": 25,
          "hit_box": { "type": "circle", "radius": 25_600,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 10 }] });
    let s = setup(kinds, None).attack("AAAAB", wound);
    let mut r = elite_rig(&s, 1, 10_000);
    r.walk("AAAAB", 0);
    {
        let c = &mut st(&mut r.e).players[ME].combat;
        c.step_flags |= crate::limits::STEP_FLAG_ACCENT;
        c.counter_bonus_step = 1;
    }
    r.idle(40);
    elite_gauge(&mut r, 0).0
}

#[test]
fn the_other_fill_factors_compose_after_the_crescendo_each_truncated() {
    // 25 x 220 / 100 = 55, x 150 / 100 = 82 (82.5), x 130 / 100 = 106 (106.6).
    assert_eq!(composed_gauge(30), 106);
    // The factors alone: 25 x 150 / 100 = 37, x 130 / 100 = 48.
    assert_eq!(composed_gauge(0), 48);
}

/// `width_pct` of the widest run player 0 holds (the combo's, or the full-gauge attack's).
fn any_width(r: &mut Rig) -> Option<u32> {
    let s = st(&mut r.e);
    let me = s.players.id(slot(0));
    s.runs
        .iter()
        .filter(|x| x.owner == me)
        .map(|x| x.width_pct)
        .max()
}

/// The width of the smash pressed as a dash strike after `before` presses, `kinds` named.
fn dash_width(kinds: Vec<Value>, before: &str) -> u32 {
    let mut r = rig(&setup(kinds, None), 1);
    r.walk(before, 0);
    st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
    // The first press the step in progress lets through starts the dash branch from its own root.
    for _ in 0..100 {
        r.tick(press(true));
        r.tick(Input::default());
        if st(&mut r.e).players[ME].combo.dash {
            break;
        }
    }
    assert!(st(&mut r.e).players[ME].combo.dash, "a dash step");
    assert_eq!(st(&mut r.e).players[ME].combo.depth, 1, "its own root");
    any_width(&mut r).expect("the dash smash's run")
}

#[test]
fn a_dash_smash_restarts_the_count_at_its_own_root() {
    let k = || vec![crescendo(10, 0, 0, 0)];
    let none = dash_width(Vec::new(), "AAA");
    assert_eq!(
        dash_width(k(), "AAA"),
        none,
        "three A presses before it do not count"
    );
    assert_eq!(dash_width(k(), "AAAA"), none);
}

#[test]
fn the_full_gauge_attack_takes_the_burst_of_the_path_it_was_pressed_on() {
    // The full-gauge attack is a smash press through the same `strike_in` as `press_factor`: the
    // four A presses before it count (40), and a normal step's press after them takes none.
    let width = |kinds: Vec<Value>, gauge: bool| {
        let mut s = setup(kinds, None);
        s.own.push(full_gauge_kind());
        let mut r = rig(&s, 1);
        r.walk("AAAA", 0);
        if gauge {
            st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
            for _ in 0..100 {
                r.tick(press(true));
                if st(&mut r.e).players[ME].combat.weapon_gauge == 0 {
                    break;
                }
            }
            assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 0, "spent");
        }
        any_width(&mut r).expect("a run")
    };
    let none = width(Vec::new(), true);
    assert_eq!(width(vec![crescendo(10, 0, 0, 0)], true), none + 40);
    // The same path with no smash pressed: the AAAA normal step takes none.
    assert_eq!(
        width(vec![crescendo(10, 0, 0, 0)], false),
        width(Vec::new(), false)
    );
}

#[test]
fn a_later_levels_crescendo_replaces_the_earlier_at_the_swing() {
    let s = setup(Vec::new(), None)
        .level(0, vec![crescendo(10, 30, 30, 2)])
        .level(1, vec![crescendo(12, 40, 40, 2)])
        .level(2, vec![crescendo(12, 40, 40, 2)]);
    for k in 0..4usize {
        let mut r = rig(&s, 1);
        places(&mut r, k);
        // No place taken: none; the first level's 10 x 4; a later level's 12 x 4 replaces it whole.
        let want = [0, 40, 48, 48][k];
        assert_eq!(width_of(&mut r, "AAAAB"), want, "{k} places taken");
    }
}

#[test]
fn a_style_naming_crescendo_with_totals_of_zero_moves_no_swing() {
    // A style naming crescendo with only a hit stop carries the none-world's width on every swing.
    for p in ["B", "AB", "AAB", "AAAAB", "AAAAAB", "AAAA"] {
        assert_eq!(
            width_in(vec![crescendo(0, 0, 0, 30)], p),
            width_in(Vec::new(), p),
            "{p}"
        );
    }
}

// ---- smash_linger: the area a combo smash leaves ----

fn linger_kind(steps: Value, ticks: u32, rate: u32, pct: u32) -> Value {
    json!({ "type": "smash_linger", "steps": steps, "ticks": ticks, "rate_ticks": rate,
        "damage_pct": pct })
}

/// The kind of the plan's test values: ticks 60, rate 15, 50 percent, on the listed smash steps.
fn stars(steps: &[&str]) -> Value {
    linger_kind(
        json!(steps.iter().map(|p| path(p)).collect::<Vec<_>>()),
        60,
        15,
        50,
    )
}

fn lingers(r: &mut Rig) -> Vec<Linger> {
    st(&mut r.e).lingers.iter().copied().collect()
}

/// The areas standing after `presses` are walked with `tail` ticks after the last.
fn areas_after(kinds: Vec<Value>, presses: &str, tail: u32) -> Vec<Linger> {
    let mut r = rig(&setup(kinds, None), 1);
    r.walk(presses, tail);
    lingers(&mut r)
}

#[test]
fn a_listed_smash_leaves_one_area_with_the_numbers_of_the_grant_and_the_swing() {
    let mut r = rig(&setup(vec![stars(&["AAAAB"])], Some("pyro")), 1);
    r.at = vec![FAR];
    r.walk("AAAAB", 0);
    let l = lingers(&mut r);
    assert_eq!(l.len(), 1, "it opens with no foe in reach");
    let l = l[0];
    assert!(matches!(l.anchor, LingerAnchor::Place { .. }));
    assert_eq!((l.ticks, l.rate_ticks, l.damage_pct), (60, 15, 50));
    assert_eq!(
        (l.ticks_left, l.next_pulse),
        (59, 14),
        "the opening tick is counted"
    );
    assert!(matches!(l.shape, ZoneShape::Circle { .. }));
    assert_eq!(l.damage_type, Some(DamageType::Pyro));
    assert_eq!(l.pull, Fx(0));
    assert!(!l.cuts_orbs);
    assert_eq!(l.proc_pct, None);
    assert_eq!(st(&mut r.e).players[ME].combat.rune_fire_owed, 0);
}

#[test]
fn only_the_listed_smash_steps_leave_an_area() {
    let k = || vec![stars(&["AAAAB", "AAAAAB"])];
    assert_eq!(areas_after(k(), "AAAB", 0).len(), 0, "not listed");
    assert_eq!(areas_after(k(), "AB", 0).len(), 0);
    assert_eq!(areas_after(k(), "B", 0).len(), 0);
    assert_eq!(
        areas_after(k(), "AAAAAB", 0).len(),
        1,
        "the second listed step"
    );
    assert_eq!(areas_after(k(), "AAAA", 0).len(), 0, "a normal step");
    let group = || vec![stars(&["B", "AB", "AAB", "AAAB"])];
    assert_eq!(
        areas_after(group(), "B", 0).len(),
        1,
        "a depth-1 B is listable"
    );
    assert_eq!(areas_after(group(), "AAB", 0).len(), 1);
    assert_eq!(areas_after(group(), "AAAA", 0).len(), 0, "never a normal");
}

#[test]
fn a_dash_smash_leaves_no_area() {
    let mut r = rig(&setup(vec![stars(&["B", "AB", "AAB", "AAAB"])], None), 1);
    r.reset_combo();
    st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
    r.tick(Input::default());
    r.tick(press(true));
    assert!(
        st(&mut r.e).players[ME].combo.dash,
        "the smash is a dash step"
    );
    r.idle(10);
    assert_eq!(lingers(&mut r).len(), 0);
}

#[test]
fn the_full_gauge_attack_leaves_no_area() {
    let mut s = setup(vec![stars(&["B", "AB", "AAB", "AAAB"])], None);
    s.own.push(full_gauge_kind());
    let mut r = rig(&s, 1);
    st(&mut r.e).players[ME].combat.weapon_gauge = 1000;
    r.tick(Input::default());
    r.tick(press(true));
    r.idle(4);
    assert_eq!(
        st(&mut r.e).players[ME].combat.weapon_gauge,
        0,
        "the gauge was spent"
    );
    assert_eq!(lingers(&mut r).len(), 0);
}

#[test]
fn a_smash_opens_one_area_at_its_first_active_phase_only() {
    // A wind-up of 12 ticks, the press tick the first: the area opens 11 ticks after it.
    let wound = json!({ "inline": [
        { "kind": "wind_up", "ticks": 12 },
        { "kind": "active", "ticks": 2, "damage": 1000,
          "hit_box": { "type": "circle", "radius": 25_600,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 3 },
        { "kind": "active", "ticks": 2, "damage": 1000,
          "hit_box": { "type": "circle", "radius": 25_600,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 10 }] });
    let s = setup(vec![stars(&["B"])], None).attack("B", wound);
    let mut r = rig(&s, 1);
    r.at = vec![FAR];
    r.tick(Input::default());
    r.tick(press(true));
    let mut waited = 0;
    while lingers(&mut r).is_empty() {
        r.tick(Input::default());
        waited += 1;
        assert!(waited < 40, "it never opens");
    }
    assert_eq!(waited, 11, "the press tick is the wind-up's first of 12");
    r.idle(12);
    assert_eq!(
        lingers(&mut r).len(),
        1,
        "the second active phase opens no other"
    );
}

#[test]
fn a_smash_phase_with_no_hit_box_leaves_no_area() {
    let boxless = json!({ "inline": [
        { "kind": "active", "ticks": 3, "damage": 1000 }, { "kind": "recovery", "ticks": 10 }] });
    let s = setup(vec![stars(&["B"])], None).attack("B", boxless);
    let mut r = rig(&s, 1);
    r.walk("B", 5);
    assert_eq!(lingers(&mut r).len(), 0);
}

fn radius_of(l: &Linger) -> i32 {
    match l.shape {
        ZoneShape::Circle { radius } | ZoneShape::Arc { radius, .. } => radius.0,
        ZoneShape::Line { length, .. } => length.0,
    }
}

#[test]
fn the_area_takes_the_smashes_burst_as_its_circle() {
    // 100 px circle: 25_600 units. Crescendo burst 10 x 4 presses widens it by 40 percent.
    let plain = areas_after(vec![stars(&["AAAAB"])], "AAAAB", 0);
    assert_eq!(radius_of(&plain[0]), 25_600);
    let wide = areas_after(vec![stars(&["AAAAB"]), crescendo(10, 0, 0, 0)], "AAAAB", 0);
    assert_eq!(radius_of(&wide[0]), 25_600 * 140 / 100);
    let bonus = json!({ "type": "area_bonus", "range_pct": 50 });
    let both = areas_after(
        vec![stars(&["AAAAB"]), crescendo(10, 0, 0, 0), bonus],
        "AAAAB",
        0,
    );
    assert_eq!(radius_of(&both[0]), 25_600 * 140 / 100 * 150 / 100);
}

#[test]
fn the_area_takes_the_element_the_smash_took_and_keeps_it() {
    let s =
        setup(vec![stars(&["B"])], None).element_cycle(json!({ "elements": ["pyro", "hydro"] }));
    let mut r = rig(&s, 1);
    r.walk("B", 0);
    r.reset_combo();
    r.walk("B", 0);
    let types: Vec<_> = lingers(&mut r).iter().map(|l| l.damage_type).collect();
    assert_eq!(types, vec![Some(DamageType::Pyro), Some(DamageType::Hydro)]);
}

#[test]
fn a_typeless_smash_with_no_cycle_leaves_a_neutral_area() {
    let l = areas_after(vec![stars(&["B"])], "B", 0);
    assert_eq!(l[0].damage_type, None);
}

#[test]
fn the_area_pulses_for_a_percent_of_the_swing_on_each_rate() {
    let mut r = rig(
        &setup(vec![stars(&["B"])], None).attack(
            "B",
            json!({ "inline": [
        { "kind": "active", "ticks": 1, "damage": 1000,
          "hit_box": { "type": "circle", "radius": 25_600,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 5 }] }),
        ),
        1,
    );
    r.at = vec![FAR];
    r.walk("B", 0);
    let dmg = lingers(&mut r)[0].damage;
    r.at = vec![REACH];
    let before = r.dealt;
    r.idle(80);
    // Four pulses of damage x 50 / 100 on the 15th, 30th, 45th and 60th tick of the life.
    assert_eq!(r.dealt - before, u64::from(dmg * 50 / 100) * 4);
    assert!(lingers(&mut r).is_empty(), "gone after the last pulse");
}

#[test]
fn an_owner_holds_four_smash_areas_and_the_fifth_is_dropped() {
    let k = || vec![linger_kind(json!([path("B")]), 600, 15, 50)];
    let mut r = rig(&setup(k(), None), 1);
    for _ in 0..5 {
        r.walk("B", 0);
        r.reset_combo();
    }
    assert_eq!(lingers(&mut r).len(), 4);
}

#[test]
fn a_run_of_another_slot_of_the_owner_leaves_no_area() {
    // The smash's own run opens the area; the same run read as a skill's or rune's (another slot)
    // while the combo stands on the listed smash opens none.
    let mut r = rig(&setup(vec![stars(&["AAAAB"])], None), 1);
    r.walk("AAAAB", 0);
    let other = crate::sim::player::COMBO_SLOT.wrapping_add(1);
    with(&mut r, |w, s| {
        let i = s
            .runs
            .iter()
            .position(|x| crate::sim::attacks::is_combo(s, x))
            .expect("the smash's run");
        s.lingers.clear();
        s.runs[i].slot = other;
        crate::sim::zones::open_smash_linger(w, s, i);
        assert_eq!(s.lingers.len(), 0, "another slot");
        s.runs[i].slot = crate::sim::player::COMBO_SLOT;
        crate::sim::zones::open_smash_linger(w, s, i);
        assert_eq!(s.lingers.len(), 1, "the control: the combo run");
    });
}

fn shaped_smash(hit_box: Value) -> Setup {
    let phase = json!({ "kind": "active", "ticks": 3, "damage": 1000, "hit_box": hit_box });
    let attack = json!({ "inline": [phase, { "kind": "recovery", "ticks": 10 }] });
    setup(vec![stars(&["B", "AAAAB"]), crescendo(25, 0, 0, 0)], None)
        .attack("B", attack.clone())
        .attack("AAAAB", attack)
}

#[test]
fn the_area_holds_to_the_largest_radius_and_takes_an_arcs_radius_and_a_lines_length() {
    let at = json!({ "forward": 0, "right": 0 });
    let area = |hit_box: Value, presses: &str| {
        let mut r = rig(&shaped_smash(hit_box), 1);
        r.walk(presses, 0);
        lingers(&mut r)[0].shape
    };
    // A lone B takes no burst: the plain reach of each shape.
    assert_eq!(
        area(
            json!({ "type": "arc", "radius": 20_000, "half_angle": 4_096, "offset": at }),
            "B"
        ),
        ZoneShape::Circle { radius: Fx(20_000) }
    );
    assert_eq!(
        area(
            json!({ "type": "line", "length": 30_000, "width": 5_000, "offset": at }),
            "B"
        ),
        ZoneShape::Circle { radius: Fx(30_000) }
    );
    // A radius near the bound widened by the burst of four presses (100 percent) is held to it.
    assert_eq!(
        area(
            json!({ "type": "circle", "radius": 60_000, "offset": at }),
            "AAAAB"
        ),
        ZoneShape::Circle {
            radius: Fx(crate::validate::limits::MAX_RADIUS)
        }
    );
}

/// The area of a Pyro smash `B` left by the stars (aura row kept), a plain value to pulse with.
fn pyro_area(table: Vec<Value>) -> Linger {
    let kinds = vec![stars(&["B"])];
    let s = setup_with(table, kinds).attack("B", smash_attack(Some("pyro")));
    let mut r = rig(&s, 1);
    r.at = vec![FAR];
    r.walk("B", 0);
    lingers(&mut r)[0]
}

/// One pulse of `l` on `target`, `dealt` 700, laid by `lay_area` alone.
fn pulse_lay(r: &mut Rig, l: &Linger, target: Who) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let mut ev = Vec::new();
        crate::sim::aura::lay_area(w, s, slot(0), l, target, 700, &mut ev);
        ev
    })
}

#[test]
fn a_pulse_refreshes_a_held_pyro_aura_with_the_owner_as_its_source() {
    let l = pyro_area(aura_table());
    assert_eq!(l.damage_type, Some(DamageType::Pyro));
    let mut r = rig(&setup_with(aura_table(), Vec::new()), 1);
    let me = super::aura_tests::id_of(&mut r, 0);
    super::aura_tests::put_slot(
        &mut r,
        Who::Enemy(0),
        super::aura_tests::slot_of(8, 3, EntityId(9_999), 100, 5),
    );
    let ev = pulse_lay(&mut r, &l, Who::Enemy(0));
    let held = st(&mut r.e).enemies[0].statuses.content[0];
    assert_eq!(
        (
            held.variant,
            held.ticks_left,
            held.total,
            held.source,
            held.power
        ),
        (3, 300, 300, me, 700),
        "Pyro's index, the row's full length again, the owner, the pulse's damage"
    );
    assert_eq!(
        st(&mut r.e).enemies[0].statuses.content.len(),
        1,
        "refreshed, not pushed"
    );
    assert_eq!(
        st(&mut r.e).enemies[0].statuses.aura_cooldown[0][3],
        30,
        "the area's cell"
    );
    let applied: Vec<_> = ev
        .iter()
        .filter_map(|e| match e {
            DomainEvent::StatusApplied {
                duration_ticks,
                source,
                ..
            } => Some((*duration_ticks, *source)),
            _ => None,
        })
        .collect();
    assert_eq!(applied, vec![(300, Some(me))]);
}

#[test]
fn a_pulse_on_a_boss_part_lays_on_the_boss() {
    let l = pyro_area(aura_table());
    let s = setup_with(aura_table(), Vec::new());
    let mut r = boss_rig(&s, 16, 1, 0, 0);
    let ev = pulse_lay(&mut r, &l, Who::BossPart(0));
    let boss = st(&mut r.e).boss.clone().expect("a boss");
    assert_eq!(boss.statuses.content.len(), 1);
    assert_eq!(
        (
            boss.statuses.content[0].variant,
            boss.statuses.aura_cooldown[0][3]
        ),
        (3, 30)
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e, DomainEvent::StatusApplied { target, .. } if *target == boss.id))
    );
}

#[test]
fn a_pulse_that_finds_the_six_places_full_counts_one_drop_and_lays_nothing() {
    let mut table = aura_table();
    for i in 1..=6 {
        table.push(super::aura_tests::row(&format!("f{i}"), 100, &ALL));
    }
    let l = pyro_area(table.clone());
    let mut r = rig(&setup_with(table, Vec::new()), 1);
    let me = super::aura_tests::id_of(&mut r, 0);
    for row in 9..15 {
        super::aura_tests::put_slot(
            &mut r,
            Who::Enemy(0),
            super::aura_tests::slot_of(row, 0, me, 100, 1),
        );
    }
    let drops = st(&mut r.e).status_drops;
    let ev = pulse_lay(&mut r, &l, Who::Enemy(0));
    assert_eq!(st(&mut r.e).status_drops, drops + 1);
    assert!(ev.is_empty(), "no event");
    assert_eq!(
        st(&mut r.e).enemies[0].statuses.aura_cooldown,
        [[0; 4]; 3],
        "no cell set"
    );
}

/// The areas standing after the run of a lone listed smash `B` is held at its opening phase,
/// with `prep` run on the world and state first (it may clear and refill `lingers` and `zones`)
/// and the opening asked for again by hand: the count of areas then.
fn reopened(setup: &Setup, players: u8, prep: impl FnOnce(&mut State, Linger)) -> usize {
    let mut r = rig_party(setup, 1, players);
    r.at = vec![FAR];
    r.walk("B", 0);
    // The template of an area: the one the plain smash opens (a wind-up smash opens none yet).
    let first = {
        let mut t = rig(&stars_b(), 1);
        t.at = vec![FAR];
        t.walk("B", 0);
        lingers(&mut t)[0]
    };
    with(&mut r, |w, s| {
        s.lingers.clear();
        prep(s, first);
        let i = s
            .runs
            .iter()
            .position(|x| crate::sim::attacks::is_combo(s, x))
            .expect("the smash's run");
        crate::sim::zones::open_smash_linger(w, s, i);
        s.lingers.len()
    })
}

fn stars_b() -> Setup {
    setup(vec![stars(&["B"])], None)
}

#[test]
fn the_area_caps_drop_the_opening_on_each_side_of_their_bound() {
    use crate::limits::{MAX_LINGERS_ALIVE, MAX_LINGERS_PER_OWNER, MAX_ZONES_ALIVE};
    // 16 alive (of other owners): dropped; 15: it opens as the 16th.
    let fill = |n: usize| {
        move |s: &mut State, l: Linger| {
            for k in 0..n {
                let mut x = l;
                x.owner = 1 + u8::try_from(k % 2).unwrap();
                assert!(s.lingers.try_push(x));
            }
        }
    };
    let alive = usize::try_from(MAX_LINGERS_ALIVE).unwrap();
    assert_eq!(MAX_LINGERS_ALIVE, 16);
    assert_eq!(
        reopened(&stars_b(), 1, fill(alive)),
        alive,
        "the 17th is dropped"
    );
    assert_eq!(
        reopened(&stars_b(), 1, fill(alive - 1)),
        alive,
        "the 16th opens"
    );
    // The owner's four: the fifth is dropped, the fourth opens.
    let own = |n: usize| {
        move |s: &mut State, l: Linger| {
            for _ in 0..n {
                assert!(s.lingers.try_push(l));
            }
        }
    };
    assert_eq!(MAX_LINGERS_PER_OWNER, 4);
    assert_eq!(reopened(&stars_b(), 1, own(4)), 4, "the fifth is dropped");
    assert_eq!(reopened(&stars_b(), 1, own(3)), 4, "the fourth opens");
    // Two players count apart: another owner's four never block this one's first.
    let other = |s: &mut State, l: Linger| {
        for _ in 0..4 {
            let mut x = l;
            x.owner = 1;
            assert!(s.lingers.try_push(x));
        }
    };
    assert_eq!(
        reopened(&stars_b(), 2, other),
        5,
        "owner 1's four do not count for owner 0"
    );
    // 128 zones and areas: dropped; 127: it opens.
    let zones = |n: usize| {
        move |s: &mut State, _: Linger| {
            s.zones = (0..n).map(|_| crate::sim::linger_tests::zone(s)).collect();
        }
    };
    let cap = usize::try_from(MAX_ZONES_ALIVE).unwrap();
    assert_eq!(reopened(&stars_b(), 1, zones(cap)), 0);
    assert_eq!(reopened(&stars_b(), 1, zones(cap - 1)), 1);
}

#[test]
fn a_wind_up_phase_with_a_hit_box_opens_nothing() {
    let boxed = |kind: &str, damage: u32| {
        json!({ "kind": kind, "ticks": 3, "damage": damage,
            "hit_box": { "type": "circle", "radius": 25_600,
                         "offset": { "forward": 0, "right": 0 } } })
    };
    let control = stars_b().attack(
        "B",
        json!({ "inline": [boxed("active", 1000), { "kind": "recovery", "ticks": 10 }] }),
    );
    assert_eq!(reopened(&control, 1, |_, _| {}), 1, "the control");
    // The run stands at its wind-up (phase 0, a hit box named): no area, though a box is there.
    let wound = stars_b().attack(
        "B",
        json!({ "inline": [boxed("wind_up", 1000), boxed("active", 1000),
            { "kind": "recovery", "ticks": 10 }] }),
    );
    assert_eq!(
        reopened(&wound, 1, |_, _| {}),
        0,
        "a wind-up phase opens none"
    );
}

#[test]
fn a_downed_owners_area_keeps_pulsing_and_an_out_owners_is_gone() {
    let play = |hp: u32, out: bool| {
        let mut r = rig_party(&stars_b(), 1, 2);
        r.at = vec![FAR];
        r.walk("B", 6);
        with(&mut r, |_, s| {
            s.players[slot(0)].hp = hp;
            s.players[slot(0)].out = out;
        });
        r.at = vec![REACH];
        let before = r.dealt;
        r.idle(20);
        (r.dealt - before, lingers(&mut r).len())
    };
    let dmg = {
        let mut r = rig_party(&stars_b(), 1, 2);
        r.walk("B", 0);
        lingers(&mut r)[0].damage * 50 / 100
    };
    assert_eq!(
        play(1_000_000, false),
        (u64::from(dmg), 1),
        "the control: one pulse in 20 ticks"
    );
    assert_eq!(play(0, false), (u64::from(dmg), 1), "downed: it pulses on");
    assert_eq!(play(0, true), (0, 0), "out: no pulse and the area is gone");
}

// ---- the area lay: a pulse lays the aura of its element under the class area ----

/// The `StatusApplied` aura events after a Pyro smash `B` that leaves the stars and 80 ticks:
/// the smash's own lay and the pulses'.
fn aura_lays(kinds: Vec<Value>, table: Vec<Value>) -> Vec<(u32, DomainEvent)> {
    let mut kinds = kinds;
    kinds.push(stars(&["B"]));
    let mut s = setup_with(table, kinds);
    s = s.attack("B", smash_attack(Some("pyro")));
    let mut r = rig(&s, 1);
    r.walk("B", 80);
    r.log
        .into_iter()
        .filter(|(_, e)| matches!(e, DomainEvent::StatusApplied { status, .. } if status.as_str() == "aura"))
        .collect()
}

fn pct(class: &str, pct: u32) -> Value {
    json!({ "type": "aura_cooldown_pct", "class": class, "pct": pct })
}

#[test]
fn the_pulses_lay_the_aura_under_the_area_cooldown() {
    // The smash lays at its hit (cell smashes 60); the area's cell is its own 30: the pulse at
    // the 15th tick of the life lays, the next two find the cell running, the 45th lays again.
    let lays = aura_lays(Vec::new(), aura_table());
    assert_eq!(lays.len(), 3, "the smash and two pulses");
    let ticks: Vec<u32> = lays.iter().map(|(t, _)| *t).collect();
    assert_eq!(ticks[2] - ticks[1], 30);
    for (_, e) in &lays {
        if let DomainEvent::StatusApplied {
            duration_ticks,
            source,
            ..
        } = e
        {
            assert_eq!(*duration_ticks, 300, "the row's length");
            assert!(source.is_some(), "the owner laid it");
        }
    }
}

#[test]
fn the_area_cooldown_percent_scales_the_cell_of_the_pulses() {
    // 200 percent: cell 60, only the pulse at 15 lays (the one at 60 is 45 later); 150 percent:
    // cell 45, the pulses at 15 and 60 lay; 50 percent: cell 15, every pulse lays.
    assert_eq!(aura_lays(vec![pct("area", 200)], aura_table()).len(), 1 + 1);
    assert_eq!(aura_lays(vec![pct("area", 150)], aura_table()).len(), 1 + 2);
    assert_eq!(aura_lays(vec![pct("area", 50)], aura_table()).len(), 1 + 4);
    // A percent that scales the cell to 0 holds it at 1: still a lay per pulse.
    assert_eq!(aura_lays(vec![pct("area", 1)], aura_table()).len(), 1 + 4);
}

#[test]
fn a_pulse_lays_nothing_for_an_element_the_row_does_not_list() {
    let mut t = aura_table();
    t[0]["aura"]["elements"] = json!(["hydro", "electro", "cryo", "dendro"]);
    assert_eq!(
        aura_lays(Vec::new(), t).len(),
        0,
        "pyro is unlisted: the smash lays none either"
    );
    let mut s = setup_with(aura_table(), vec![stars(&["B"])]).attack("B", smash_attack(None));
    s = s.unchecked();
    let mut r = rig(&s, 1);
    r.walk("B", 80);
    assert!(
        !r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::StatusApplied { status, .. } if status.as_str() == "aura")),
        "a typeless smash's stars lay nothing"
    );
}

#[test]
fn a_pulse_lays_nothing_on_a_foe_the_rows_mask_excludes() {
    let mut t = aura_table();
    t[0]["targets"] = json!(["elite"]);
    assert_eq!(
        aura_lays(Vec::new(), t).len(),
        0,
        "the foe is a regular enemy"
    );
}

#[test]
fn a_table_with_no_aura_row_leaves_the_pulses_damage_and_lays_nothing() {
    let play = |table: Vec<Value>| {
        let mut s = setup_with(table, vec![stars(&["B"])]);
        s = s.attack("B", smash_attack(Some("pyro")));
        let mut r = rig(&s, 1);
        r.trace = Some(Vec::new());
        r.walk("B", 80);
        (r.dealt, r.log.len(), r.trace.take().unwrap())
    };
    let none = play(Vec::new());
    let with_row = play(aura_table());
    assert_eq!(none.0, with_row.0, "the same damage");
    assert!(none.1 < with_row.1, "only the row's world has the lays");
}

// ---- the area lay over a held aura of another element ----

/// A world of the aura row and the one pair `vaporize` (Pyro held, Hydro hit, either order),
/// whose only effect is a burst.
fn vaporizing(kinds: Vec<Value>) -> Setup {
    setup_with(aura_table(), kinds).reactions(vec![super::reaction_tests::reaction(
        "vaporize",
        ("pyro", "hydro"),
        true,
        vec![super::reaction_tests::burst(0, 150)],
        false,
    )])
}

/// The area of a Hydro smash `B` the stars leave in `setup`.
fn hydro_area(setup: Setup) -> Linger {
    let mut r = rig(&setup.attack("B", smash_attack(Some("hydro"))), 1);
    r.at = vec![FAR];
    r.walk("B", 0);
    lingers(&mut r)[0]
}

/// A rig with a Pyro aura held by enemy 0 (laid by player 0).
fn holding_pyro(setup: &Setup) -> Rig {
    let mut r = rig(setup, 1);
    let me = super::aura_tests::id_of(&mut r, 0);
    super::aura_tests::put_slot(
        &mut r,
        Who::Enemy(0),
        super::aura_tests::slot_of(8, 3, me, 100, 5),
    );
    r
}

#[test]
fn a_hydro_pulse_over_a_pyro_aura_sets_off_the_pair_under_the_area_class() {
    let s = vaporizing(vec![stars(&["B"])]);
    let l = hydro_area(s.clone());
    assert_eq!(l.damage_type, Some(DamageType::Hydro));
    let mut r = holding_pyro(&s);
    let ev = pulse_lay(&mut r, &l, Who::Enemy(0));
    let fired = super::reaction_tests::reactions_fired(&ev);
    assert_eq!(fired.len(), 1, "one reaction");
    assert_eq!(fired[0].0, "vaporize");
    assert_eq!(fired[0].2, super::aura_tests::id_of(&mut r, 0), "the owner");
    assert!(
        super::aura_tests::aura_of(&mut r, Who::Enemy(0)).is_empty(),
        "the aura is spent"
    );
    assert_eq!(
        super::aura_tests::cells_of(&mut r, Who::Enemy(0)),
        [[0, 0, 0, 30], [0; 4], [0; 4]],
        "only the area's cell of the owner, the row's 30"
    );
    assert_eq!(
        st(&mut r.e).scratch.reactions,
        1,
        "counted in the tick's cap"
    );
}

#[test]
fn a_pulse_inside_its_cell_never_forces_the_pair_through_the_cooldown() {
    // The style's `reaction_force` names the owner's normals and the owner stands on one; a combo
    // hit inside its cooldown then reacts (the control), a pulse does not.
    let force = json!({ "type": "reaction_force", "steps": "normals" });
    let s = vaporizing(vec![stars(&["B"]), force]);
    let l = hydro_area(s.clone());
    let prepared = || {
        let mut r = holding_pyro(&s);
        with(&mut r, |_, st| {
            let c = &mut st.players[slot(0)].combo;
            c.path = 0;
            c.depth = 1;
            st.enemies[0].statuses.aura_cooldown[0][3] = 10;
            st.enemies[0].statuses.aura_cooldown[0][0] = 10;
        });
        r
    };
    let mut r = prepared();
    let ev = pulse_lay(&mut r, &l, Who::Enemy(0));
    assert!(ev.is_empty(), "the cell runs: nothing");
    assert_eq!(
        super::aura_tests::aura_of(&mut r, Who::Enemy(0))[0].variant,
        3,
        "the Pyro aura stays"
    );
    assert_eq!(
        super::aura_tests::cells_of(&mut r, Who::Enemy(0))[0][3],
        10,
        "the cell is as it was"
    );
    // The control: the same hit as a combo hit is forced through.
    let mut r = prepared();
    let ev = with(&mut r, |w, st| {
        let mut b = shot_of(
            st,
            0,
            None,
            Who::Enemy(0),
            Some(DamageType::Hydro),
            Src::Normal,
            700,
        );
        b.combo = true;
        let mut ev = Vec::new();
        crate::sim::aura::hit(w, st, slot(0), &b, Who::Enemy(0), 700, &mut ev);
        ev
    });
    assert_eq!(
        super::reaction_tests::reactions_fired(&ev).len(),
        1,
        "the combo hit is forced through its own running cell"
    );
}

// ---- every lingering area lays its element: a node's place area, a spin and a ride's ram ----

/// Anchors an area of `ty` at the foe's place in a world with (`aura`) or without the aura row,
/// pulses it once and returns the foe's aura variants, the events and the state hash.
fn anchored_pulse(
    anchor: LingerAnchor,
    ty: Option<DamageType>,
    aura: bool,
) -> (Vec<u8>, Vec<DomainEvent>, u64) {
    use crate::sim::linger_tests::{HERE, crowd, linger, pulse};
    let (mut w, mut s) = crowd(1, 1);
    if aura {
        w.status_table = crate::sim::world::StatusTable::with_reactions(
            &super::aura_tests::rows_of(aura_table()),
            &[],
        );
    }
    s.players[slot(0)].at = HERE;
    s.players[slot(0)].combat.ride_left = 100;
    let mut l = linger(0, anchor, 60, 3, 1_000, 50);
    l.damage_type = ty;
    s.lingers.push(l);
    let mut ev = Vec::new();
    for _ in 0..3 {
        ev.extend(pulse(&w, &mut s));
    }
    let held = s.enemies[0]
        .statuses
        .content
        .iter()
        .map(|c| c.variant)
        .collect();
    (held, ev, crate::sim::state_hash(&s))
}

fn anchors() -> [(&'static str, LingerAnchor); 3] {
    [
        (
            "a node's place area",
            crate::sim::linger_tests::place(crate::sim::linger_tests::HERE),
        ),
        ("a player-anchored spin", LingerAnchor::Player),
        ("a ride's ram", LingerAnchor::Ride),
    ]
}

#[test]
fn a_place_area_a_spin_and_a_ram_of_an_element_lay_it_under_the_area_class() {
    for (name, anchor) in anchors() {
        let (held, ev, _) = anchored_pulse(anchor, Some(DamageType::Pyro), true);
        assert_eq!(held, vec![3], "{name}: Pyro's index is laid");
        assert!(
            ev.iter().any(|e| matches!(
                e,
                DomainEvent::StatusApplied {
                    duration_ticks: 300,
                    ..
                }
            )),
            "{name}: the row's length"
        );
    }
}

#[test]
fn the_same_three_areas_typeless_lay_nothing_and_equal_the_world_with_no_row() {
    for (name, anchor) in anchors() {
        let with_row = anchored_pulse(anchor, None, true);
        let no_row = anchored_pulse(anchor, None, false);
        assert!(with_row.0.is_empty(), "{name}: nothing laid");
        assert_eq!(with_row.1, no_row.1, "{name}: the same events");
        assert_eq!(with_row.2, no_row.2, "{name}: the same hash");
        assert!(
            with_row
                .1
                .iter()
                .any(|e| matches!(e, DomainEvent::Hit { .. })),
            "{name}: it did pulse"
        );
    }
}

// ---- the opening and the pulses, pinned to their numbers ----

/// A smash `B` of one active tick (so a foe set in reach after the opening is not the swing's)
/// whose circle of 100 px sits `forward` units ahead; its damage is `damage`.
fn one_tick_smash(damage: u32, forward: i32) -> Value {
    json!({ "inline": [
        { "kind": "active", "ticks": 1, "damage": damage,
          "hit_box": { "type": "circle", "radius": 25_600,
                       "offset": { "forward": forward, "right": 0 } } },
        { "kind": "recovery", "ticks": 5 }] })
}

#[test]
fn the_area_opens_at_the_centre_of_the_box_with_the_swings_damage_facing_and_widened_reach() {
    // Press AB: n = 1, burst 30 widens the 100 px circle to 130 px (33_280). The box sits 40 px
    // (10_240 units) ahead of the player.
    let s = setup(vec![stars(&["AB"]), crescendo(30, 0, 0, 0)], None)
        .attack("AB", one_tick_smash(1_000, 10_240));
    let mut r = rig(&s, 1);
    r.at = vec![FAR];
    r.walk("AB", 0);
    let (at, facing) = {
        let st = st(&mut r.e);
        let run = st.runs.iter().find(|x| x.slot == 0).expect("the run");
        (st.players[slot(0)].at, run.facing)
    };
    let l = lingers(&mut r);
    assert_eq!(l.len(), 1);
    let l = l[0];
    assert_eq!(l.damage, 1_000, "the swing's damage");
    assert_eq!(
        radius_of(&l),
        33_280,
        "130 px: 100 widened by the burst's 30"
    );
    let LingerAnchor::Place {
        at: centre,
        facing: f,
    } = l.anchor
    else {
        panic!("a place anchor");
    };
    assert_eq!(f, facing, "the run's facing");
    let scale = i64::from(crate::trig::SCALE);
    // The widening scales the offset with the radius: 40 px x 130 / 100 = 52 px.
    let along = i64::from(10_240 * 130 / 100);
    assert_eq!(
        (i64::from(centre.x.0), i64::from(centre.y.0)),
        (
            i64::from(at.x.0) + i64::from(facing.x) * along / scale,
            i64::from(at.y.0) + i64::from(facing.y) * along / scale
        ),
        "the box centre 52 px (the widened offset) ahead of the player along the facing"
    );
}

/// The damage dealt on each tick after the opening, `n` ticks, by an area of `damage` swing damage
/// (ticks 60, rate 15, 50 percent, an extra `kinds` named) on a foe that stays in reach.
fn pulse_ticks(damage: u32, kinds: Vec<Value>, n: u32) -> Vec<(u32, u64)> {
    let mut all = vec![stars(&["B"])];
    all.extend(kinds);
    let mut r = rig(&setup(all, None).attack("B", one_tick_smash(damage, 0)), 1);
    r.at = vec![FAR];
    r.walk("B", 0);
    r.at = vec![REACH];
    let mut out = Vec::new();
    for k in 1..=n {
        let before = r.dealt;
        r.idle(1);
        if r.dealt > before {
            // The opening tick is the first of the life.
            out.push((k + 1, r.dealt - before));
        }
    }
    out
}

#[test]
fn the_pulses_fall_on_the_fifteenth_thirtieth_forty_fifth_and_sixtieth_tick_of_the_life() {
    assert_eq!(
        pulse_ticks(1_000, Vec::new(), 90),
        vec![(15, 500), (30, 500), (45, 500), (60, 500)],
        "four pulses of 500 and nothing after the sixtieth tick"
    );
}

#[test]
fn a_pulse_of_a_swing_of_damage_one_deals_one_not_zero() {
    // 1 x 50 / 100 truncates to 0; a pulse deals at least 1.
    assert_eq!(
        pulse_ticks(1, Vec::new(), 90),
        vec![(15, 1), (30, 1), (45, 1), (60, 1)]
    );
}

#[test]
fn the_areas_ticks_pct_doubles_its_life_to_eight_pulses_and_its_range_widens_the_circle() {
    let bonus = json!({ "type": "area_bonus", "ticks_pct": 100, "range_pct": 50 });
    let pulses = pulse_ticks(1_000, vec![bonus.clone()], 150);
    let ticks: Vec<u32> = pulses.iter().map(|p| p.0).collect();
    assert_eq!(
        ticks,
        vec![15, 30, 45, 60, 75, 90, 105, 120],
        "ticks 120, eight pulses"
    );
    assert!(pulses.iter().all(|p| p.1 == 500));
    // Range 30 before the bonus (burst 30 at AB), 130 px x 1.5 = 195 px.
    let s = setup(vec![stars(&["AB"]), crescendo(30, 0, 0, 0), bonus], None);
    let l = areas_after(s_kinds(&s), "AB", 0);
    assert_eq!((l[0].ticks, radius_of(&l[0])), (120, 33_280 * 150 / 100));
    assert_eq!(radius_of(&l[0]), 49_920, "195 px");
}

fn s_kinds(_: &Setup) -> Vec<Value> {
    vec![
        stars(&["AB"]),
        crescendo(30, 0, 0, 0),
        json!({ "type": "area_bonus", "ticks_pct": 100, "range_pct": 50 }),
    ]
}

#[test]
fn a_later_levels_smash_linger_replaces_the_earlier_and_an_open_area_keeps_its_numbers() {
    let first = linger_kind(json!([path("B")]), 60, 15, 50);
    let later = linger_kind(json!([path("B")]), 90, 10, 20);
    let s = setup(Vec::new(), None)
        .level(0, vec![first])
        .level(1, vec![later]);
    let numbers = |k: usize| {
        let mut r = rig(&s, 1);
        places(&mut r, k);
        r.at = vec![FAR];
        r.walk("B", 0);
        let l = lingers(&mut r)[0];
        (l.ticks, l.rate_ticks, l.damage_pct)
    };
    assert_eq!(numbers(1), (60, 15, 50), "the first level's");
    assert_eq!(numbers(2), (90, 10, 20), "the later level's, whole");
    // An open area keeps its own when a later place is taken.
    let mut r = rig(&s, 1);
    places(&mut r, 1);
    r.at = vec![FAR];
    r.walk("B", 0);
    places(&mut r, 2);
    r.idle(3);
    let l = lingers(&mut r)[0];
    assert_eq!((l.ticks, l.rate_ticks, l.damage_pct), (60, 15, 50));
}

// ---- dormancy and path-ran proofs: every log entry and the hash after every tick ----

/// The events and the hash after every tick of `drive` on an elite rig of `setup`, 80 ticks in.
fn trace_of(setup: &Setup, drive: impl FnOnce(&mut Rig)) -> (Vec<(u32, DomainEvent)>, Vec<u64>) {
    let mut r = elite_rig(setup, 1, 10_000);
    r.trace = Some(Vec::new());
    r.idle(80);
    drive(&mut r);
    (r.log, r.trace.unwrap_or_default())
}

/// A smash pressed as a dash strike after three A presses (its own root restarts the count).
fn dash_drive(r: &mut Rig) {
    r.walk("AAA", 0);
    st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
    for _ in 0..100 {
        r.tick(press(true));
        r.tick(Input::default());
        if st(&mut r.e).players[ME].combo.dash {
            break;
        }
    }
    assert!(st(&mut r.e).players[ME].combo.dash, "a dash step");
    r.idle(120);
}

/// The full-gauge attack pressed after four A presses.
fn gauge_drive(r: &mut Rig) {
    r.walk("AAAA", 0);
    st(&mut r.e).players[ME].combat.weapon_gauge = 1_000;
    for _ in 0..100 {
        r.tick(press(true));
        if st(&mut r.e).players[ME].combat.weapon_gauge == 0 {
            break;
        }
    }
    assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 0, "spent");
    r.idle(120);
}

fn same_run(a: &(Vec<(u32, DomainEvent)>, Vec<u64>), b: &(Vec<(u32, DomainEvent)>, Vec<u64>)) {
    assert!(a.0 == b.0, "the same events");
    assert_eq!(a.1.len(), b.1.len());
    assert_eq!(a.1, b.1, "the same hash every tick");
}

/// The areas standing at the end of `drive`.
fn standing_after(setup: &Setup, drive: impl FnOnce(&mut Rig)) -> usize {
    let mut r = elite_rig(setup, 1, 10_000);
    r.idle(80);
    drive(&mut r);
    lingers(&mut r).len()
}

#[test]
fn smash_linger_on_steps_the_script_never_presses_moves_nothing() {
    let named = || aura_setup(vec![stars(&["AAAAAB"])], 300, "pyro");
    let script = ["B", "AAAAB", "AB", "AAB"];
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &script);
    same_run(&none, &played(&named(), &script));
    // The same script with the listed step pressed does open an area.
    assert_eq!(
        standing_after(&named(), |r| {
            r.reset_combo();
            r.walk("AAAAAB", 1);
        }),
        1,
        "the rule is reached"
    );
}

#[test]
fn smash_linger_on_steps_pressed_only_as_a_dash_smash_or_the_full_gauge_attack_moves_nothing() {
    // Four listed steps (the grant's cap): B for the dash's own root, AAAAB for the full-gauge
    // attack's path.
    let kinds = || vec![stars(&["B", "AB", "AAB", "AAAAB"])];
    let build = |k: Vec<Value>| {
        let mut s = aura_setup(k, 300, "pyro");
        s.own.push(full_gauge_kind());
        s
    };
    for (n, drive) in [dash_drive as fn(&mut Rig), gauge_drive]
        .into_iter()
        .enumerate()
    {
        let none = trace_of(&build(Vec::new()), drive);
        let named = trace_of(&build(kinds()), drive);
        if none.0 != named.0 {
            let extra: Vec<_> = named
                .0
                .iter()
                .filter(|e| !none.0.contains(e))
                .take(3)
                .collect();
            panic!("drive {n}: {extra:?}");
        }
        same_run(&none, &named);
        assert_eq!(standing_after(&build(kinds()), drive), 0, "no area stands");
    }
    // The control: the same names do open an area for a plain combo smash.
    assert_eq!(
        standing_after(&build(kinds()), |r| r.walk("AAAAB", 1)),
        1,
        "the rule is reached by a plain smash"
    );
}

#[test]
fn the_kinds_in_a_world_with_no_aura_row_lay_nothing_and_the_rest_runs_on() {
    let plain = |k: Vec<Value>| setup(k, Some("pyro"));
    let script = ["B", "AAAAB", "AB", "AAAAAB"];
    // A crescendo that only lengthens the aura (nothing else to read) moves nothing with no row.
    same_run(
        &played(&plain(Vec::new()), &script),
        &played(&plain(vec![crescendo(0, 250, 0, 0)]), &script),
    );
    // The stars still open and pulse, but no aura is laid: their events add only Hits.
    let none = played(&plain(Vec::new()), &script);
    let named = played(&plain(vec![stars(&["AAAAB"])]), &script);
    assert!(
        none.0.iter().all(|e| named.0.contains(e)),
        "nothing of the none-world is lost"
    );
    let extras: Vec<_> = named.0.iter().filter(|e| !none.0.contains(e)).collect();
    assert!(!extras.is_empty());
    assert!(
        extras
            .iter()
            .all(|(_, e)| matches!(e, DomainEvent::Hit { .. })),
        "only the area's hits, no StatusApplied: {extras:?}"
    );
}

/// The variant name of an event (`Hit`, `StatusApplied`, ...).
fn variant(e: &DomainEvent) -> String {
    let d = format!("{e:?}");
    d.split([' ', '(', '{']).next().unwrap_or("").to_string()
}

/// The events of `named` the none-world's run lacks, after checking it lost none of its own.
fn extras(
    none: &(Vec<(u32, DomainEvent)>, Vec<u64>),
    named: &(Vec<(u32, DomainEvent)>, Vec<u64>),
) -> Vec<(u32, DomainEvent)> {
    assert!(
        none.0.iter().all(|e| named.0.contains(e)),
        "nothing of the none-world is lost"
    );
    named
        .0
        .iter()
        .filter(|e| !none.0.contains(e))
        .cloned()
        .collect()
}

#[test]
fn the_area_differs_from_the_none_world_from_its_opening_and_by_its_hits_and_lays_alone() {
    let opened = std::cell::Cell::new(0usize);
    let named = trace_of(
        &aura_setup(vec![stars(&["AAAAB"])], 300, "pyro"),
        |r: &mut Rig| {
            r.reset_combo();
            r.walk("B", 120);
            r.reset_combo();
            r.walk("AAAAB", 0);
            assert_eq!(lingers(r).len(), 1, "the area stands at the press tick");
            opened.set(r.trace.as_ref().expect("a trace").len());
            r.idle(120);
        },
    );
    let none = trace_of(&aura_setup(Vec::new(), 300, "pyro"), |r: &mut Rig| {
        r.reset_combo();
        r.walk("B", 120);
        r.reset_combo();
        r.walk("AAAAB", 0);
        r.idle(120);
    });
    let first = none.1.iter().zip(&named.1).position(|(a, b)| a != b);
    assert_eq!(
        first,
        Some(opened.get() - 1),
        "the hash moves at the opening tick and not before"
    );
    let extra = extras(&none, &named);
    let kinds: std::collections::BTreeSet<String> = extra.iter().map(|(_, e)| variant(e)).collect();
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        vec!["Hit".to_string(), "StatusApplied".to_string()],
        "only the area's hits and the aura its pulses lay"
    );
    let first_extra = extra.iter().map(|(t, _)| *t).min().expect("extras");
    assert!(
        u32::try_from(opened.get()).expect("small") + 13 < first_extra,
        "no extra event before the first pulse"
    );
}

#[test]
fn a_crescendo_with_a_press_before_the_smash_differs_by_hits_stagger_and_lay_alone() {
    let script = ["B", "AAAAB", "AB", "AAAAAB"];
    let none = played(&aura_setup(Vec::new(), 300, "pyro"), &script);
    let named = played(
        &aura_setup(vec![crescendo(10, 30, 30, 2)], 300, "pyro"),
        &script,
    );
    let differing = |a: &[(u32, DomainEvent)], b: &[(u32, DomainEvent)]| -> Vec<String> {
        let set: std::collections::BTreeSet<String> = a
            .iter()
            .filter(|e| !b.contains(e))
            .map(|(_, e)| variant(e))
            .collect();
        set.into_iter().collect()
    };
    let lay = vec!["StatusApplied".to_string()];
    assert_eq!(differing(&none.0, &named.0), lay, "only the aura's lay");
    assert_eq!(differing(&named.0, &none.0), lay, "only the aura's lay");
    // Each outcome alone: the burst and the stagger move the state (the run's width, the gauge)
    // and no event; the aura moves its lay's event and the state.
    for (burst, aura, stagger) in [(10, 0, 0), (0, 0, 30), (0, 30, 0)] {
        let one = played(
            &aura_setup(vec![crescendo(burst, aura, stagger, 0)], 300, "pyro"),
            &script,
        );
        assert_eq!(
            one.0 == none.0,
            aura == 0,
            "events differ for the aura alone: {burst} {aura} {stagger}"
        );
        assert_ne!(one.1, none.1, "the hash moves: {burst} {aura} {stagger}");
    }
}

// ---- savepoints ----

/// A savepoint of `a` restored as a second rig; both tick `ticks` more on `idle` input and agree
/// on the hash and the events of every tick.
fn restored_agrees(a: &mut Rig, setup: &Setup, ticks: u32) {
    let mut b = restored_rig(a, setup);
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "the restore");
    assert_eq!(lingers(a).len(), lingers(&mut b).len());
    let from = a.log.len();
    for t in 0..ticks {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {t}");
    }
    let (la, lb): (Vec<_>, Vec<_>) = (
        a.log[from..].iter().map(|(_, e)| e.clone()).collect(),
        b.log.iter().map(|(_, e)| e.clone()).collect(),
    );
    assert!(la == lb, "the same events");
}

#[test]
fn a_savepoint_at_the_areas_opening_mid_life_and_last_pulse_restores_equal() {
    let s = aura_setup(vec![stars(&["B"]), crescendo(10, 30, 30, 2)], 300, "pyro")
        .attack("B", one_tick_smash(1_000, 0));
    // Ticks after the opening: 0 (the opening), 30 (mid-life), 58 (the next tick is the last pulse).
    for after in [0u32, 30, 58] {
        let mut a = rig(&s, 1);
        a.at = vec![FAR];
        a.walk("B", 0);
        a.at = vec![REACH];
        a.idle(after);
        assert_eq!(lingers(&mut a).len(), 1, "the area stands {after} ticks in");
        restored_agrees(&mut a, &s, 120);
        assert!(lingers(&mut a).is_empty(), "and is gone by tick 120");
    }
}

#[test]
fn a_savepoint_taken_mid_smash_of_a_crescendo_restores_equal() {
    let s = aura_setup(vec![crescendo(10, 30, 30, 2)], 300, "pyro");
    let mut a = rig(&s, 1);
    a.walk("AAAAB", 0);
    restored_agrees(&mut a, &s, 120);
}

#[test]
fn with_no_aura_row_the_pulses_leave_the_drops_and_the_cells_as_without_the_stars() {
    let play = |kinds: Vec<Value>| {
        let s = setup(kinds, Some("pyro"));
        let mut r = rig(&s, 1);
        r.walk("B", 80);
        let st = st(&mut r.e);
        (
            st.status_drops,
            st.enemies[0].statuses.aura_cooldown,
            st.enemies[0].statuses.content.len(),
        )
    };
    let none = play(Vec::new());
    assert_eq!(none, (0, [[0; 4]; 3], 0));
    assert_eq!(play(vec![stars(&["B"])]), none);
}
