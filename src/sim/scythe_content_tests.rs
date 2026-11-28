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
