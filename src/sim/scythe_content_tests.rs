//! The Giant Scythe's bundled style kinds on the in-crate rig (`down_tests`): the soul and its
//! heal, the cull of the full-gauge slash, the reaper form, Veliona's counter state and
//! Contagion's row. The kinds and the numbers are read from the bundled pack, not written here;
//! the rig plays them over its own tree and foes. Test code only: no rule is changed.

use super::*;
use crate::pack::Pack;

fn pack_file() -> Value {
    serde_json::from_slice(Pack::BUNDLED).expect("the bundled pack")
}

fn style(id: &str) -> Value {
    pack_file()["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == "giant_scythe")
        .expect("the Scythe's expertise")["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("style {id}"))
        .clone()
}

/// The style's own kinds and its three levels as the pack names them, the harvest smash on the
/// base, the pack's soul heal as the rules' key.
fn bundled(id: &str) -> Setup {
    let s = style(id);
    let mut setup = Setup::new(s["kinds"].as_array().unwrap().clone())
        .smash_effect(json!({ "type": "harvest" }))
        .rule("harvest_heal_pct", json!(1))
        .unchecked();
    for (i, field) in ["upgrade_1", "upgrade_2", "capstone"].iter().enumerate() {
        setup = setup.level(i, s[field][0]["kinds"].as_array().unwrap().clone());
    }
    setup
}

/// A plain Scythe: the harvest smash and the key, no style.
fn plain_scythe() -> Setup {
    Setup::new(vec![])
        .smash_effect(json!({ "type": "harvest" }))
        .rule("harvest_heal_pct", json!(1))
        .unchecked()
}

/// Where the foes stand, in pixels ahead.
const AT_X: i32 = 40;

fn max_hp_of_lead(r: &mut Rig) -> u32 {
    st(&mut r.e).players[ME].max_hp
}

fn heal_amounts(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Healed { amount, .. } => Some(*amount),
            _ => None,
        })
        .collect()
}

fn soul_fills(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::GaugeFilled { amount, .. } => Some(*amount),
            _ => None,
        })
        .collect()
}

fn started(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::TriggerStarted { ticks, .. } => Some(*ticks),
            _ => None,
        })
        .collect()
}

/// An arena where the lead has 1,000 maximum and 500 hit points, one foe at 1 hit point that a
/// smash kills.
fn kill_with(setup: &Setup, presses: &str, state: Option<u16>) -> Rig {
    let mut r = harvest_tests::arena(setup, 1, &[1], 1);
    if let Some(t) = state {
        st(&mut r.e).players[ME].combat.giant_trigger = t;
    }
    r.play_keep(&[0], presses, 10);
    r
}

#[test]
fn a_smash_kill_heals_one_percent_of_the_maximum_and_a_normal_kill_nothing() {
    let mut r = kill_with(&plain_scythe(), "B", None);
    assert_eq!(max_hp_of_lead(&mut r), 1_000);
    assert_eq!(heal_amounts(&r), [10]);
    assert!(soul_fills(&r).is_empty(), "no bar, no fill");
    let r = kill_with(&plain_scythe(), "A", None);
    assert!(heal_amounts(&r).is_empty());
}

#[test]
fn death_trance_raises_five_on_a_soul_and_two_on_a_step() {
    let r = kill_with(&bundled("death_trance"), "B", None);
    assert_eq!(heal_amounts(&r), [10]);
    assert_eq!(soul_fills(&r), [5]);
    // A normal kill: no soul. The step's own fill is the bar's `per_step` (2).
    let r = kill_with(&bundled("death_trance"), "A", None);
    assert!(heal_amounts(&r).is_empty());
    assert_eq!(soul_fills(&r), [2]);
}

#[test]
fn veliona_souls_heal_fifty_percent_more_only_in_the_state() {
    let s = bundled("veliona");
    let inside = kill_with(&s, "B", Some(200));
    assert_eq!(heal_amounts(&inside), [15]);
    let outside = kill_with(&s, "B", None);
    assert_eq!(heal_amounts(&outside), [10]);
}

fn culls(setup: &Setup, taken: usize, share_permille: u32, bar: u32, elite: bool) -> bool {
    let mut r = crowd(setup, 1, &[permille(share_permille)], bar);
    r.at = vec![AT_X];
    places(&mut r, taken);
    if elite {
        make_elite(&mut r, 0);
    }
    r.walk("B", 40);
    !culled(&r).is_empty()
}

#[test]
fn the_full_gauge_slash_culls_strictly_below_fifteen_percent() {
    let s = bundled("death_trance");
    assert!(culls(&s, 0, 149, 100, false), "14.9 percent");
    assert!(!culls(&s, 0, 150, 100, false), "15.0 is not below");
    assert!(!culls(&s, 0, 151, 100, false), "15.1 percent");
}

#[test]
fn the_cull_needs_the_full_bar_a_regular_enemy_and_the_slash() {
    let s = bundled("death_trance");
    assert!(culls(&s, 0, 100, 100, false), "control");
    assert!(
        !culls(&s, 0, 100, 99, false),
        "one short of the bar: the B plays"
    );
    assert!(!culls(&s, 0, 100, 100, true), "an elite is never culled");
    // A normal step, even at a full bar, culls nothing.
    let mut r = crowd(&s, 1, &[permille(100)], 100);
    r.at = vec![AT_X];
    r.walk("A", 40);
    assert!(culled(&r).is_empty());
}

#[test]
fn the_spend_starts_the_form_for_six_hundred_ticks_and_nine_hundred_after_the_first_upgrade() {
    let s = bundled("death_trance");
    let spend = |taken: usize| {
        let mut r = crowd(&s, 1, &[permille(500)], 100);
        r.at = vec![AT_X];
        places(&mut r, taken);
        r.walk("B", 40);
        started(&r)
    };
    assert_eq!(spend(0), [600]);
    assert_eq!(spend(1), [900]);
    assert_eq!(spend(3), [900]);
}

#[test]
fn a_counter_starts_veliona_state_for_three_hundred_ticks_and_the_capstone_for_four_eighty() {
    let s = bundled("veliona");
    let take = |taken: usize| {
        let mut r = harvest_tests::arena(&s, 1, &[10_000_000], 1);
        places(&mut r, taken);
        let c = &mut st(&mut r.e).players[ME];
        c.combat.counter_window = 30;
        c.combo.dash_strike_left = 1_000;
        r.tick_keep(&[0], press(false));
        started(&r)
    };
    assert_eq!(take(0), [300]);
    assert_eq!(take(3), [480]);
    // No window, no state.
    let mut r = harvest_tests::arena(&s, 1, &[10_000_000], 1);
    st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
    r.tick_keep(&[0], press(false));
    assert!(started(&r).is_empty());
}

fn applied(r: &Rig) -> Vec<(u16, u32)> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::StatusApplied {
                status,
                stacks,
                duration_ticks,
                ..
            } if status.as_str() == "infection" => Some((*stacks, *duration_ticks)),
            _ => None,
        })
        .collect()
}

fn bursts(r: &Rig) -> Vec<(u32, u32)> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::StatusBurst { radius, spread, .. } => {
                Some((u32::try_from(*radius).unwrap(), u32::from(*spread)))
            }
            _ => None,
        })
        .collect()
}

fn infect(taken: usize, presses: &str) -> Rig {
    let s = bundled("contagion");
    let mut r = crowd(&s, 1, &[permille(500), permille(500)], 0);
    r.at = vec![AT_X, AT_X - 8];
    places(&mut r, taken);
    r.walk(presses, 40);
    r
}

#[test]
fn a_smash_that_leaves_foes_standing_infects_each_and_a_normal_hit_none() {
    let r = infect(0, "B");
    assert_eq!(applied(&r), [(1, 300), (1, 300)]);
    assert!(applied(&infect(0, "A")).is_empty());
    // A smash that kills puts no row on the dead.
    let s = bundled("contagion");
    let mut r = crowd(&s, 1, &[1], 0);
    r.at = vec![AT_X];
    r.walk("B", 40);
    assert!(applied(&r).is_empty());
}

#[test]
fn the_death_of_an_infected_enemy_bursts_and_spreads() {
    let mut r = infect(0, "B");
    assert!(bursts(&r).is_empty());
    st(&mut r.e).enemies[0].hp = 1;
    r.hps[0] = 1;
    r.idle(120);
    r.reset_combo();
    r.walk("A", 40);
    let b = bursts(&r);
    assert_eq!(b.len(), 1, "{b:?}");
    assert_eq!(b[0].0, 12_288, "48 px in Fx");
}

/// The world of a bundled `trial` run of `weapon` with `styles` unlocked (`None`: the default).
fn trial_world(weapon: &str, styles: Option<&[&str]>) -> std::sync::Arc<crate::sim::World> {
    let run = crate::run_setup::RunSetup {
        mode: "trial".into(),
        weapon: weapon.into(),
        sim_version: 2,
        unlocked_styles: styles.map(|s| s.iter().map(|s| (*s).into()).collect()),
        ..crate::run_setup::RunSetup::default()
    };
    let e = crate::engine::Engine::start(&run).expect("a trial run");
    let Run::V2 { world, .. } = e.run() else {
        panic!("the live rules");
    };
    world.clone()
}

#[test]
fn the_status_row_gate_is_per_weapon() {
    let sword = trial_world("giant_sword", None);
    assert!(!sword.has_status_table);
    assert!(!sword.has_status_row);
    assert!(!sword.has_harvest);
    // The gate reads the weapon's whole expertise, not the picked style: every Scythe world has
    // it on, with each style unlocked and with none.
    for styles in [
        Some(&["death_trance"][..]),
        Some(&["veliona"][..]),
        Some(&["contagion"][..]),
        Some(&[][..]),
        None,
    ] {
        let w = trial_world("giant_scythe", styles);
        assert!(w.has_status_table, "{styles:?}");
        assert!(w.has_status_row, "{styles:?}");
        assert!(w.has_harvest, "{styles:?}");
        assert_eq!(w.tuning.harvest_heal_pct, 1, "{styles:?}");
    }
    assert_eq!(sword.tuning.harvest_heal_pct, 1);
}

// ---- The reaper form, as Death Trance names it ----

/// Death Trance with `taken` upgrades, the form running `state` ticks when it is `Some`.
fn form_rig(taken: usize, foes: &[u32], state: Option<u16>) -> Rig {
    let mut r = harvest_tests::arena(&bundled("death_trance"), 1, foes, 5);
    places(&mut r, taken);
    if let Some(t) = state {
        st(&mut r.e).players[ME].combat.giant_trigger = t;
    }
    r
}

/// Whether the first normal step hits a foe `d` px ahead, the form running when `state`.
fn step_hits(d: i32, state: bool) -> bool {
    let mut r = rig(&bundled("death_trance"), 1);
    r.at = vec![d];
    if state {
        st(&mut r.e).players[ME].combat.giant_trigger = 600;
    }
    r.tick(press(false));
    r.idle(60);
    r.dealt > 0
}

/// The farthest foe (px ahead) the first step reaches, to the pixel.
fn step_reach(state: bool) -> i32 {
    let (mut lo, mut hi) = (40, 600);
    assert!(step_hits(lo, state) && !step_hits(hi, state));
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if step_hits(mid, state) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// The rig plays the Sword's first step: its arc's radius plus forward offset, in px.
fn rig_step_reach_px() -> i32 {
    let w = pack_file()["weapons"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "giant_sword")
        .unwrap()
        .clone();
    let phase = &w["trees"][0]["weapon"]["combo"]["main"]["attack"]["inline"][1]["hit_box"];
    let (r, o) = (
        phase["radius"].as_i64().unwrap(),
        phase["offset"]["forward"].as_i64().unwrap(),
    );
    i32::try_from((r + o) / 256).unwrap()
}

/// A hit of `damage` on player `i`, as the hit pass reports it: the hit points it took.
fn hurt(r: &mut Rig, i: u8, damage: u32) -> u32 {
    use crate::sim::{Blame, Culprit, Shot, hurt_player};
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let before = state.players[slot(i)].hp;
    let shot = Shot {
        at: state.players[slot(i)].at,
        owner: EntityId(99),
        friendly: false,
        damage,
        damage_type: None,
        breaks_charge: false,
        smash: None,
        combo: false,
        rune: None,
        chain: false,
        dot: false,
    };
    let by = Blame {
        kind: crate::event::HitKind::Attack,
        by: Culprit::Run(crate::sim::world::AttackIndex(0)),
    };
    let mut events = Vec::new();
    hurt_player(world, state, slot(i), shot, by, &mut events);
    let after = state.players[slot(i)].hp;
    for e in events {
        r.log.push((r.ticks, e));
    }
    before - after
}

fn rally_of(r: &mut Rig, i: u8) -> (u32, u16) {
    let c = &st(&mut r.e).players[slot(i)].combat;
    (c.rally, c.rally_ticks)
}

fn gained(r: &Rig) -> usize {
    r.log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::RallyGained { .. }))
        .count()
}

#[test]
fn the_form_reaches_forty_percent_farther_has_armour_and_is_faster() {
    // Range: the arc grows x140/100, so the reach grows by 40 percent of the arc's own length,
    // within the pixel the search resolves.
    let (plain, form) = (step_reach(false), step_reach(true));
    let want = rig_step_reach_px() * 40 / 100;
    assert!(
        ((form - plain) - want).abs() <= 1,
        "{plain} -> {form}, want +{want}"
    );
    // Super armour: only while the form runs.
    let armoured = |state: Option<u16>| {
        let mut r = form_rig(0, &[harvest_tests::MAX], state);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        crate::sim::player::super_armour(world, state, slot(0))
    };
    assert!(!armoured(None));
    assert!(armoured(Some(600)));
    // Speed: +20 percent shortens the first step, a step already running keeps its length.
    let len = |state: bool| {
        let mut r = rig(&bundled("death_trance"), 1);
        r.tick(press(false));
        if state {
            st(&mut r.e).players[ME].combat.giant_trigger = 600;
        }
        let mut n = 1;
        while st(&mut r.e).players[ME].combo.running && n < 300 {
            r.tick(Input::default());
            n += 1;
        }
        n
    };
    let first_len = |state: bool| {
        let mut r = rig(&bundled("death_trance"), 1);
        if state {
            st(&mut r.e).players[ME].combat.giant_trigger = 600;
        }
        r.tick(press(false));
        let mut n = 1;
        while st(&mut r.e).players[ME].combo.running && n < 300 {
            r.tick(Input::default());
            n += 1;
        }
        n
    };
    let plain_len = first_len(false);
    assert!(first_len(true) < plain_len, "the form is faster");
    assert_eq!(len(true), plain_len, "a running step keeps its speed");
}

#[test]
fn the_extension_adds_twelve_a_soul_and_stops_at_three_hundred() {
    let mut r = form_rig(2, &[1], Some(600));
    let mut steps = Vec::new();
    for _ in 0..26 {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        crate::sim::player::trigger_extend(world, state, ME);
        steps.push(st(&mut r.e).players[ME].combat.harvest_extended);
    }
    assert_eq!(steps[0], 12);
    assert_eq!(steps[24], 300, "25 souls x 12");
    assert_eq!(steps[25], 300, "the 26th adds nothing");
    assert_eq!(steps[23], 288);
}

#[test]
fn the_form_carries_its_own_rally_and_no_rally_outside_it() {
    let rally = |state: Option<u16>| {
        let mut r = form_rig(2, &[harvest_tests::MAX], state);
        let lost = hurt(&mut r, 0, 100);
        (lost, gained(&r), rally_of(&mut r, 0))
    };
    let (lost, events, held) = rally(Some(600));
    assert!(lost > 0);
    assert_eq!(events, 1);
    assert_eq!(held, (lost * 50 / 100, 180));
    assert_eq!(rally(None).1, 0, "outside the form: none");
    // Before the second upgrade the form names no rally.
    let mut r = form_rig(1, &[harvest_tests::MAX], Some(600));
    hurt(&mut r, 0, 100);
    assert_eq!(gained(&r), 0);
    // A combo hit inside the form wins back what it can.
    let mut r = form_rig(2, &[harvest_tests::MAX], Some(600));
    {
        let c = &mut st(&mut r.e).players[ME];
        c.max_hp = 1_000_000;
        c.hp = 500;
        c.combat.rally = 900_000;
        c.combat.rally_ticks = 180;
    }
    r.play_keep(&[0], "A", 10);
    let won = r
        .log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::RallyWon { .. }))
        .count();
    assert!(won > 0, "RallyWon inside the form");
    let mut r = form_rig(2, &[harvest_tests::MAX], None);
    {
        let c = &mut st(&mut r.e).players[ME];
        c.max_hp = 1_000_000;
        c.hp = 500;
    }
    r.play_keep(&[0], "A", 10);
    assert!(
        !r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::RallyWon { .. })),
        "none outside"
    );
}

fn veliona_take(taken: usize, window_on: bool, smash: bool, d: i32) -> Rig {
    let mut r = rig(&bundled("veliona"), 1);
    r.at = vec![d];
    places(&mut r, taken);
    let c = &mut st(&mut r.e).players[ME];
    c.combat.counter_window = if window_on { 30 } else { 0 };
    c.combo.dash_strike_left = 1_000;
    r.tick(press(smash));
    r.idle(120);
    r
}

fn counter_kill(taken: usize) -> Rig {
    let mut r = harvest_tests::arena(&bundled("veliona"), 1, &[1], 1);
    places(&mut r, taken);
    let c = &mut st(&mut r.e).players[ME];
    c.combat.counter_window = 30;
    c.combo.dash_strike_left = 1_000;
    r.tick_keep(&[0], press(false));
    for _ in 0..60 {
        r.tick_keep(&[0], Input::default());
    }
    r
}

/// Whether a dash-branch press `k` ticks after the evade opened the window (`window` ticks, counting
/// down each tick) takes the counter.
fn takes_after(taken: usize, window: u16, k: u32) -> bool {
    let mut r = rig(&bundled("veliona"), 1);
    places(&mut r, taken);
    let c = &mut st(&mut r.e).players[ME];
    c.combat.counter_window = window;
    c.combo.dash_strike_left = 1_000;
    r.idle(k);
    r.tick_keep(&[0], press(false));
    r.log
        .iter()
        .any(|(_, e)| matches!(e, DomainEvent::CounterBonusTaken { .. }))
}

fn window_of(level: &str) -> u16 {
    let kinds = if level == "kinds" {
        style("veliona")["kinds"].clone()
    } else {
        style("veliona")[level][0]["kinds"].clone()
    };
    let k = kinds
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["type"] == "counter_bonus")
        .unwrap()
        .clone();
    u16::try_from(k["window_ticks"].as_u64().unwrap()).unwrap()
}

#[test]
fn the_counter_window_is_thirty_ticks_and_thirty_four_after_the_first_upgrade() {
    assert_eq!((window_of("kinds"), window_of("upgrade_1")), (30, 34));
    assert!(takes_after(0, 30, 29), "29 ticks after");
    assert!(!takes_after(0, 30, 31), "31 ticks after");
    assert!(takes_after(1, 34, 33), "33 with the first upgrade");
    assert!(!takes_after(1, 34, 35), "35 with the first upgrade");
}

#[test]
fn the_counter_deals_double_and_stuns_forty_five_ticks_and_the_state_adds_twenty_percent() {
    let with = veliona_take(0, true, true, 40);
    let without = veliona_take(0, false, true, 40);
    // +100 percent from the counter and +20 from the state it starts, on the same swing.
    assert_eq!(with.dealt, without.dealt * 220 / 100);
    let tick_of =
        |r: &Rig, f: fn(&DomainEvent) -> bool| r.log.iter().find(|(_, e)| f(e)).map(|(t, _)| *t);
    let hit = tick_of(&with, |e| matches!(e, DomainEvent::Hit { .. })).expect("the hit");
    let ended = tick_of(&with, |e| matches!(e, DomainEvent::StunEnded { .. })).expect("the stun");
    assert_eq!(ended - hit, 45);
    assert!(tick_of(&without, |e| matches!(e, DomainEvent::StunEnded { .. })).is_none());
    // The state alone (no counter) adds the 20 percent to a smash.
    let mut r = rig(&bundled("veliona"), 1);
    r.at = vec![40];
    st(&mut r.e).players[ME].combat.giant_trigger = 300;
    r.tick(press(true));
    r.idle(120);
    assert_eq!(r.dealt, without.dealt * 120 / 100);
}

#[test]
fn only_the_second_upgrade_makes_a_counter_kill_raise_a_soul() {
    assert!(heal_amounts(&counter_kill(1)).is_empty());
    assert_eq!(
        heal_amounts(&counter_kill(2)),
        [15],
        "150 percent of 1 percent of 1,000"
    );
}

#[test]
fn only_the_capstone_refunds_the_evade_and_runs_the_state_four_eighty() {
    let recovering = |taken: usize| {
        let mut r = harvest_tests::arena(&bundled("veliona"), 1, &[10_000_000], 1);
        places(&mut r, taken);
        let c = &mut st(&mut r.e).players[ME];
        c.evade_recovering = vec![400];
        c.combat.counter_window = 30;
        c.combo.dash_strike_left = 1_000;
        r.tick_keep(&[0], press(false));
        for _ in 0..40 {
            r.tick_keep(&[0], Input::default());
        }
        (st(&mut r.e).players[ME].evade_recovering.len(), started(&r))
    };
    assert_eq!(recovering(2), (1, vec![300]));
    assert_eq!(recovering(3), (0, vec![480]));
}

// ---- Contagion's burst, its spread, the tuned row and the elite pulse ----

/// How many foes hold the `infection` row (a Contagion world's only content row).
fn infected(r: &mut Rig) -> Vec<bool> {
    st(&mut r.e)
        .enemies
        .iter()
        .map(|e| !e.statuses.content.is_empty())
        .collect()
}

/// Contagion with `taken` upgrades: foe 0 alone takes the smash (the rest stand far off), then
/// `others` foes stand within the burst's 48 px of it, nearest first, and a normal hit kills foe 0.
fn burst_scene(taken: usize, others: usize) -> Rig {
    let s = bundled("contagion");
    let mut r = crowd(&s, 1, &vec![permille(500); others + 1], 0);
    r.at = std::iter::once(AT_X)
        .chain(std::iter::repeat_n(FAR, others))
        .collect();
    places(&mut r, taken);
    r.walk("B", 40);
    assert_eq!(applied(&r), [(1, 300)], "only foe 0 was in reach");
    r.at = (0..=others)
        .map(|k| AT_X + 10 + 5 * i32::try_from(k).unwrap())
        .collect();
    r.at[0] = AT_X;
    r.hps[0] = 1;
    r.idle(2);
    r.reset_combo();
    r.walk("A", 40);
    r
}

fn smash_damage(r: &Rig) -> u32 {
    r.log
        .iter()
        .find_map(|(_, e)| match e {
            DomainEvent::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .expect("the smash's hit")
}

#[test]
fn the_burst_spreads_the_row_to_the_two_nearest_foes_and_to_three_with_the_first_upgrade() {
    // Four foes stand within 48 px of the dead one and hold no row: the nearest ones take it.
    assert_eq!(infected(&mut burst_scene(0, 4)), [true, true, false, false]);
    assert_eq!(infected(&mut burst_scene(1, 4)), [true, true, true, false]);
    let b = bursts(&burst_scene(0, 4));
    assert_eq!(b, [(12_288, 2)]);
    assert_eq!(bursts(&burst_scene(1, 4)), [(12_288, 3)]);
}

#[test]
fn the_burst_deals_thirty_percent_of_the_smash_to_the_foes_around() {
    let r = burst_scene(0, 4);
    let dealt = r
        .log
        .iter()
        .find_map(|(_, e)| match e {
            DomainEvent::StatusBurst { damage, hit, .. } => Some((*damage, *hit)),
            _ => None,
        })
        .expect("the burst");
    assert_eq!(dealt, (smash_damage(&r) * 30 / 100, 4));
}

#[test]
fn the_row_adds_twenty_percent_vulnerable_only_from_the_second_upgrade() {
    let vulnerable = |taken: usize| {
        let mut r = infect(taken, "B");
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let held = state.enemies[0].statuses.content.len();
        assert_eq!(held, 1, "the foe holds the row");
        crate::sim::entity::vulnerable_of(world, state, crate::sim::entity::Who::Enemy(0))
    };
    assert_eq!(vulnerable(0), 0);
    assert_eq!(vulnerable(1), 0);
    assert_eq!(vulnerable(2), 20);
    assert_eq!(vulnerable(3), 20);
}

#[test]
fn a_burst_that_hurt_five_foes_raises_one_soul_and_one_that_hurt_four_does_not() {
    // Foe 0 dies by a normal hit: no soul of its own, so a heal can only be the burst's.
    assert_eq!(
        bursts(&burst_scene(2, 5)),
        [(12_288, 3)],
        "up_1 stays in the path"
    );
    // The rig keeps the lead at full hit points, so the heal itself is 0: the event is the soul.
    assert_eq!(soul_heals(&burst_scene(2, 5)).len(), 1, "five hurt");
    assert!(soul_heals(&burst_scene(2, 4)).is_empty(), "four hurt");
    assert!(soul_heals(&burst_scene(1, 5)).is_empty(), "no upgrade 2");
}

fn soul_heals(r: &Rig) -> Vec<u32> {
    heal_amounts(r)
}

/// The Hit ticks on each of two foes after the smash: an elite and a regular enemy, both
/// infected, nothing else swinging.
fn pulses_of(taken: usize) -> (Vec<u32>, Vec<u32>) {
    let s = bundled("contagion");
    let mut r = crowd(&s, 1, &[permille(500), permille(500)], 0);
    r.at = vec![AT_X, AT_X - 8];
    make_elite(&mut r, 0);
    places(&mut r, taken);
    r.walk("B", 40);
    assert_eq!(applied(&r).len(), 2, "both foes are infected");
    let (elite, regular) = {
        let foes = &st(&mut r.e).enemies;
        (foes[0].id, foes[1].id)
    };
    let from = r.log.len();
    r.idle(200);
    let ticks = |id: EntityId| {
        r.log[from..]
            .iter()
            .filter_map(|(t, e)| match e {
                DomainEvent::Hit { target, .. } if *target == id => Some(*t),
                _ => None,
            })
            .collect::<Vec<u32>>()
    };
    (ticks(elite), ticks(regular))
}

#[test]
fn the_capstone_pulses_an_infected_elite_every_sixty_ticks_and_a_regular_foe_never() {
    let (elite, regular) = pulses_of(3);
    assert!(elite.len() >= 3, "{elite:?}");
    assert!(elite.windows(2).all(|w| w[1] - w[0] == 60), "{elite:?}");
    assert!(regular.is_empty(), "{regular:?}");
    for taken in [0, 1, 2] {
        assert!(
            pulses_of(taken).0.is_empty(),
            "before the capstone: {taken}"
        );
    }
}
