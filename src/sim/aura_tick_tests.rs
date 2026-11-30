//! The aura countdown (ADR-SIM-5 point 2, ADR-SIM-6): `aura::count_down` takes a tick off the
//! twelve cooldown cells of every enemy and the boss, and a store whose cells are all zero is left
//! as it is. These tests pin what the cells do, tick by tick, on every path that writes them, so a
//! cheaper way of finding "nothing counts down" cannot move an outcome. A child of `down_tests`,
//! on `aura_tests`' helpers; every number is a test value, not content.

use super::aura_tests::{
    HYDRO, PYRO, Src, aura_of, cells_of, hit, hit_as, id_of, idle, pub_row_aura, put_slot,
    setup_with, slot_of, table_of, with,
};
use super::reaction_tests::{reactions, reactions_fired, rows};
use super::*;
use crate::attack::DamageType;
use crate::sim::aura::count_down;
use crate::sim::entity::Who;
use crate::sim::state::{Linger, StatusStore};

type Cells = [[u8; 4]; 3];

/// What the countdown is: every cell loses one, down to zero.
fn reference(c: Cells) -> Cells {
    c.map(|row| row.map(|x| x.saturating_sub(1)))
}

fn store_with(c: Cells) -> StatusStore {
    StatusStore {
        aura_cooldown: c,
        ..StatusStore::default()
    }
}

fn counted(c: Cells) -> Cells {
    let mut s = store_with(c);
    count_down(&mut s);
    s.aura_cooldown
}

fn only(row: usize, col: usize, v: u8) -> Cells {
    let mut c = [[0u8; 4]; 3];
    c[row][col] = v;
    c
}

fn aura_setup() -> Setup {
    setup_with(table_of(pub_row_aura(), 0), vec![])
}

fn set_cells(r: &mut Rig, who: Who, c: Cells) {
    let s = st(&mut r.e);
    match who {
        Who::Enemy(i) => s.enemies[i].statuses.aura_cooldown = c,
        Who::Boss => s.boss.as_mut().expect("a boss").statuses.aura_cooldown = c,
        Who::BossPart(i) => {
            s.boss.as_mut().expect("a boss").parts[i]
                .statuses
                .aura_cooldown = c
        }
        _ => panic!("no cells there"),
    }
}

// ---- 1. The countdown is the old loop, cell by cell ----

#[test]
fn a_zero_store_stays_zero_and_a_live_one_loses_one_per_cell() {
    assert_eq!(counted([[0; 4]; 3]), [[0; 4]; 3]);
    assert_eq!(
        counted([[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]]),
        [[0, 1, 2, 3], [4, 5, 6, 7], [8, 9, 10, 11]]
    );
    assert_eq!(
        counted([[0, 0, 0, 255], [0; 4], [0, 254, 0, 0]]),
        [[0, 0, 0, 254], [0; 4], [0, 253, 0, 0]]
    );
}

#[test]
fn a_store_whose_only_live_cell_is_the_last_of_the_last_row_is_counted() {
    assert_eq!(counted(only(2, 3, 2)), only(2, 3, 1));
    assert_eq!(counted(only(2, 3, 1)), [[0; 4]; 3]);
}

#[test]
fn each_cell_alone_at_each_value_equals_the_reference() {
    for row in 0..3 {
        for col in 0..4 {
            for v in [0u8, 1, 2, 127, 128, 129, 254, 255] {
                let c = only(row, col, v);
                let got = counted(c);
                assert_eq!(got, reference(c), "cell [{row}][{col}] = {v}");
                assert_eq!(got[row][col], v.saturating_sub(1));
            }
        }
    }
}

proptest::proptest! {
    #[test]
    fn any_cells_equal_the_reference(
        c in proptest::array::uniform3(proptest::array::uniform4(proptest::prelude::any::<u8>()))
    ) {
        proptest::prop_assert_eq!(counted(c), reference(c));
    }
}

#[test]
fn counting_down_touches_nothing_but_the_cells() {
    let mut s = store_with(only(1, 1, 5));
    let before = format!("{:?}", store_with([[0; 4]; 3]).content);
    count_down(&mut s);
    assert_eq!(format!("{:?}", s.content), before);
    assert_eq!(s.aura_cooldown, only(1, 1, 4));
}

// ---- 2. Every countdown reaches zero on the same tick ----

fn assert_counts(r: &mut Rig, who: Who, start: Cells, ticks: u32) {
    set_cells(r, who, start);
    let mut want = start;
    for t in 1..=ticks {
        r.tick(Input::default());
        want = reference(want);
        assert_eq!(cells_of(r, who), want, "{who:?} after tick {t}");
    }
}

#[test]
fn one_cell_set_by_hand_reaches_zero_on_its_own_tick_at_every_position() {
    let mut r = rig(&aura_setup(), 1);
    for v in [1u8, 2, 60, 255] {
        for row in 0..3 {
            for col in 0..4 {
                set_cells(&mut r, Who::Enemy(0), only(row, col, v));
                for t in 1..=u32::from(v) + 3 {
                    r.tick(Input::default());
                    let want = u8::try_from(u32::from(v).saturating_sub(t)).unwrap();
                    assert_eq!(
                        cells_of(&mut r, Who::Enemy(0)),
                        only(row, col, want),
                        "[{row}][{col}] from {v}, tick {t}"
                    );
                }
            }
        }
    }
}

#[test]
fn all_twelve_cells_count_down_together_against_the_reference() {
    let mut r = rig(&aura_setup(), 1);
    assert_counts(
        &mut r,
        Who::Enemy(0),
        [[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]],
        14,
    );
    assert_counts(
        &mut r,
        Who::Enemy(0),
        [[60, 255, 1, 30], [2, 128, 129, 254], [3, 127, 4, 5]],
        258,
    );
}

#[test]
fn the_boss_counts_down_cell_by_cell_and_a_boss_part_does_not() {
    let mut r = boss_rig(&aura_setup(), 16, 1, 0, 0);
    set_cells(&mut r, Who::BossPart(0), only(0, 0, 1));
    assert_counts(
        &mut r,
        Who::Boss,
        [[3, 1, 0, 9], [0, 0, 2, 0], [255, 0, 0, 1]],
        6,
    );
    assert_eq!(
        cells_of(&mut r, Who::BossPart(0)),
        only(0, 0, 1),
        "never counted"
    );
}

#[test]
fn a_companions_cell_is_not_counted_either() {
    let mut r = rig(&aura_setup(), 1);
    let mut c = st(&mut r.e).enemies[0].clone();
    c.statuses.aura_cooldown = only(0, 0, 1);
    let s = st(&mut r.e);
    let mine = s.companions.len();
    s.companions.push(c);
    idle(&mut r, 5);
    let s = st(&mut r.e);
    assert_eq!(s.companions.len(), mine + 1);
    assert_eq!(s.companions[mine].statuses.aura_cooldown, only(0, 0, 1));
}

// ---- 3. Every write path, then the ticks it runs ----

/// After a lay, the cell `[row][col]` holds `start` and each tick takes one off; the aura's own
/// clock runs beside it.
fn run_down(r: &mut Rig, who: Who, row: usize, col: usize, start: u8, aura_ticks: u32) {
    assert_eq!(cells_of(r, who), only(row, col, start), "just laid");
    for t in 1..=300u32 {
        r.tick(Input::default());
        let want = u8::try_from(u32::from(start).saturating_sub(t)).unwrap();
        assert_eq!(cells_of(r, who), only(row, col, want), "tick {t}");
        let held = aura_of(r, who);
        if t < aura_ticks {
            assert_eq!(held[0].ticks_left, aura_ticks - t, "aura, tick {t}");
        } else {
            assert!(held.is_empty(), "aura gone at tick {t}");
        }
    }
}

#[test]
fn a_normal_lay_a_smash_lay_and_an_area_pulse_each_count_their_own_cell_down() {
    let who = Who::Enemy(0);
    let mut r = rig(&aura_setup(), 1);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    run_down(&mut r, who, 0, 0, 60, 300);

    let mut r = rig(&aura_setup(), 1);
    hit(&mut r, 0, who, PYRO, Src::Smash, 1000);
    run_down(&mut r, who, 0, 1, 60, 300);

    let mut r = rig(&aura_setup(), 1);
    let area = Linger {
        damage_type: Some(DamageType::Pyro),
        ..Linger::default()
    };
    with(&mut r, |w, s| {
        crate::sim::aura::lay_area(w, s, slot(0), &area, who, 700, &mut Vec::new());
    });
    run_down(&mut r, who, 0, 3, 30, 300);
}

#[test]
fn a_refresh_after_the_cooldown_and_a_replacement_restart_the_cell() {
    let who = Who::Enemy(0);
    let mut r = rig(&aura_setup(), 1);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    idle(&mut r, 60);
    assert_eq!(cells_of(&mut r, who), [[0; 4]; 3]);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    assert_eq!(aura_of(&mut r, who)[0].ticks_left, 300, "refreshed");
    idle(&mut r, 1);
    assert_eq!(cells_of(&mut r, who), only(0, 0, 59));
    idle(&mut r, 59);
    assert_eq!(cells_of(&mut r, who), [[0; 4]; 3]);
    // Another element, no pair in the plain table's reactions: replaces the aura.
    let mut r = rig(&aura_setup(), 1);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    idle(&mut r, 60);
    hit(&mut r, 0, who, HYDRO, Src::Normal, 1000);
    assert_eq!(aura_of(&mut r, who)[0].variant, 4, "replaced");
    run_down(&mut r, who, 0, 0, 60, 300);
}

#[test]
fn the_second_player_has_its_own_cells_counted_on_their_own() {
    let who = Who::Enemy(0);
    let mut r = rig_party(&aura_setup(), 1, 2);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    idle(&mut r, 20);
    hit(&mut r, 1, who, PYRO, Src::Smash, 1000);
    assert_eq!(
        cells_of(&mut r, who),
        [[40, 0, 0, 0], [0, 60, 0, 0], [0; 4]]
    );
    idle(&mut r, 1);
    assert_eq!(
        cells_of(&mut r, who),
        [[39, 0, 0, 0], [0, 59, 0, 0], [0; 4]]
    );
    idle(&mut r, 39);
    assert_eq!(cells_of(&mut r, who), [[0; 4], [0, 20, 0, 0], [0; 4]]);
}

fn reaction_setup(kinds: Vec<Value>) -> Setup {
    Setup::new(kinds)
        .status_rows(rows())
        .reactions(reactions())
        .unchecked()
}

#[test]
fn a_reaction_restarts_the_cell_and_a_forced_one_does_too() {
    let who = Who::Enemy(0);
    // A plain reaction: Hydro on a Pyro aura once the cooldown ran out.
    let mut r = rig(&reaction_setup(vec![]), 1);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    idle(&mut r, 61);
    let ev = hit(&mut r, 0, who, HYDRO, Src::Normal, 1000);
    assert_eq!(reactions_fired(&ev).len(), 1);
    assert!(aura_of(&mut r, who).is_empty(), "the aura ended");
    assert_eq!(cells_of(&mut r, who), only(0, 0, 60));
    for t in 1..=61u32 {
        r.tick(Input::default());
        let want = u8::try_from(60u32.saturating_sub(t)).unwrap();
        assert_eq!(cells_of(&mut r, who), only(0, 0, want), "tick {t}");
    }
    // A forced one: the style forces normals through the running cooldown.
    let kinds = vec![json!({ "type": "reaction_force", "steps": "normals" })];
    let mut r = rig(&reaction_setup(kinds), 1);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    idle(&mut r, 10);
    assert_eq!(cells_of(&mut r, who), only(0, 0, 50));
    let ev = hit(&mut r, 0, who, HYDRO, Src::Normal, 1000);
    assert_eq!(reactions_fired(&ev).len(), 1, "forced through the cell");
    assert_eq!(
        cells_of(&mut r, who),
        only(0, 0, 60),
        "restarted by the force"
    );
    for t in 1..=60u32 {
        r.tick(Input::default());
        let want = u8::try_from(60u32.saturating_sub(t)).unwrap();
        assert_eq!(cells_of(&mut r, who), only(0, 0, want), "tick {t}");
    }
}

#[test]
fn a_hit_inside_the_cooldown_sets_no_cell_and_the_cell_keeps_its_own_clock() {
    let who = Who::Enemy(0);
    let mut r = rig(&reaction_setup(vec![]), 1);
    hit(&mut r, 0, who, PYRO, Src::Normal, 1000);
    idle(&mut r, 10);
    let ev = hit(&mut r, 0, who, HYDRO, Src::Normal, 1000);
    assert!(reactions_fired(&ev).is_empty(), "held by the cell");
    assert_eq!(cells_of(&mut r, who), only(0, 0, 50));
    idle(&mut r, 1);
    assert_eq!(cells_of(&mut r, who), only(0, 0, 49));
}

#[test]
fn a_cell_of_255_holds_254_ticks_and_the_aura_ageing_out_leaves_the_cell_to_its_clock() {
    let who = Who::Enemy(0);
    let mut r = rig(&aura_setup(), 1);
    set_cells(&mut r, who, only(1, 2, 255));
    let me = id_of(&mut r, 0);
    put_slot(&mut r, who, slot_of(8, 3, me, 3, 700));
    idle(&mut r, 3);
    assert!(aura_of(&mut r, who).is_empty(), "aged out on tick 3");
    assert_eq!(
        cells_of(&mut r, who),
        only(1, 2, 252),
        "its own clock goes on"
    );
    idle(&mut r, 251);
    assert_eq!(cells_of(&mut r, who), only(1, 2, 1));
    idle(&mut r, 1);
    assert_eq!(cells_of(&mut r, who), [[0; 4]; 3]);
}

// ---- 4. Death, despawn, restore and rollback with live cells ----

#[test]
fn a_new_enemy_takes_a_dead_ones_slot_with_no_cells_and_the_others_keep_counting() {
    let mut r = rig(&aura_setup(), 2);
    set_cells(&mut r, Who::Enemy(0), only(0, 0, 40));
    set_cells(&mut r, Who::Enemy(1), only(0, 1, 30));
    idle(&mut r, 5);
    // Enemy 0 is removed (as a kill's retain does); a fresh one is pushed.
    let s = st(&mut r.e);
    let gone = s.enemies.remove(0);
    let mut fresh = gone.clone();
    fresh.id = EntityId(s.next_id);
    s.next_id += 1;
    fresh.statuses = StatusStore::default();
    s.enemies.push(fresh.clone());
    r.foes = s.enemies.iter().map(|e| e.id).collect();
    idle(&mut r, 5);
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        only(0, 1, 20),
        "the standing one"
    );
    assert_eq!(cells_of(&mut r, Who::Enemy(1)), [[0; 4]; 3], "the new one");
}

fn restored_pair(a: &Rig, setup: &Setup) -> Rig {
    restored_rig(a, setup)
}

#[test]
fn a_restore_counts_down_the_same_tick_for_tick_and_the_same_hash() {
    for (lead_in, start) in [(0u32, 5u8), (4, 5), (5, 5), (0, 1)] {
        let setup = aura_setup();
        let mut a = rig(&setup, 2);
        set_cells(&mut a, Who::Enemy(0), only(0, 0, start));
        set_cells(
            &mut a,
            Who::Enemy(1),
            [[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 7]],
        );
        idle(&mut a, lead_in);
        let mut b = restored_pair(&a, &setup);
        assert_eq!(
            a.e.state_hash(),
            b.e.state_hash(),
            "restored, lead-in {lead_in}"
        );
        for t in 1..=12u32 {
            a.tick(Input::default());
            b.tick(Input::default());
            assert_eq!(
                a.e.state_hash(),
                b.e.state_hash(),
                "lead-in {lead_in}, tick {t}"
            );
            assert_eq!(
                cells_of(&mut a, Who::Enemy(0)),
                cells_of(&mut b, Who::Enemy(0))
            );
            assert_eq!(
                cells_of(&mut a, Who::Enemy(1)),
                cells_of(&mut b, Who::Enemy(1))
            );
        }
    }
}

#[test]
fn a_clone_from_of_live_cells_into_an_engine_that_held_none_counts_down_like_a_straight_run() {
    let setup = aura_setup();
    let mut straight = rig(&setup, 2);
    set_cells(
        &mut straight,
        Who::Enemy(0),
        [[3, 0, 9, 0], [0, 1, 0, 0], [0; 4]],
    );
    let mut twin = rig(&setup, 2);
    // The twin held nothing; the straight run's state is copied over it, as a rollback restore does.
    assert_eq!(cells_of(&mut twin, Who::Enemy(0)), [[0; 4]; 3]);
    let copy = st(&mut straight.e).clone();
    st(&mut twin.e).clone_from(&copy);
    assert_eq!(straight.e.state_hash(), twin.e.state_hash());
    for t in 1..=12u32 {
        straight.tick(Input::default());
        twin.tick(Input::default());
        assert_eq!(straight.e.state_hash(), twin.e.state_hash(), "tick {t}");
        assert_eq!(
            cells_of(&mut twin, Who::Enemy(0)),
            cells_of(&mut straight, Who::Enemy(0))
        );
    }
    assert_eq!(cells_of(&mut twin, Who::Enemy(0)), [[0; 4]; 3]);
    assert_eq!(
        cells_of(&mut twin, Who::Enemy(1)),
        [[0; 4]; 3],
        "stays zero"
    );
}

// ---- 5. The same script with and without the early-out ----

struct Reference;
impl Reference {
    fn on() -> Self {
        crate::sim::aura::REFERENCE_COUNT_DOWN.set(true);
        Reference
    }
}
impl Drop for Reference {
    fn drop(&mut self) {
        crate::sim::aura::REFERENCE_COUNT_DOWN.set(false);
    }
}

struct Played {
    log: Vec<(u64, Vec<String>)>,
    live_ticks: u32,
    idle_ticks: u32,
    reactions: usize,
    laid: usize,
}

fn script() -> Played {
    let mut r = rig_party(&setup_reactions(), 2, 2);
    let mut p = Played {
        log: Vec::new(),
        live_ticks: 0,
        idle_ticks: 0,
        reactions: 0,
        laid: 0,
    };
    for t in 0..600u32 {
        let mut ev = Vec::new();
        if t < 200 {
            let hits = [
                (t % 10 == 0, 0, Who::Enemy(0), DamageType::Pyro, Src::Normal),
                (
                    t % 10 == 3,
                    1,
                    Who::Enemy(0),
                    DamageType::Hydro,
                    Src::Normal,
                ),
                (
                    t % 25 == 5,
                    0,
                    Who::Enemy(1),
                    DamageType::Electro,
                    Src::Smash,
                ),
                (t % 40 == 7, 1, Who::Enemy(1), DamageType::Pyro, Src::Normal),
            ];
            for (on, who, target, el, src) in hits {
                if on {
                    ev.extend(hit_as(&mut r, who, None, target, Some(el), src, 1000));
                }
            }
        }
        r.tick(Input::default());
        ev.extend(r.e.events().iter().cloned());
        p.reactions += reactions_fired(&ev).len();
        p.laid += ev
            .iter()
            .filter(|e| matches!(e, DomainEvent::StatusApplied { .. }))
            .count();
        let any_live = st(&mut r.e)
            .enemies
            .iter()
            .any(|e| e.statuses.aura_cooldown.iter().flatten().any(|c| *c != 0));
        if any_live {
            p.live_ticks += 1;
        } else {
            p.idle_ticks += 1;
        }
        p.log.push((
            r.e.state_hash(),
            ev.iter().map(|e| format!("{e:?}")).collect(),
        ));
    }
    p
}

fn setup_reactions() -> Setup {
    reaction_setup(vec![])
}

#[test]
fn the_script_plays_alike_with_and_without_the_early_out_and_really_lays_auras() {
    let with_early_out = script();
    let plain = {
        let _on = Reference::on();
        script()
    };
    assert_eq!(with_early_out.log.len(), 600);
    assert_eq!(
        with_early_out.log, plain.log,
        "every tick's hash and events"
    );
    assert!(with_early_out.laid >= 1, "auras were laid");
    assert!(with_early_out.reactions >= 1, "a reaction fired");
    assert!(with_early_out.live_ticks >= 100, "ticks with a live cell");
    assert!(with_early_out.idle_ticks >= 100, "ticks with none");
    assert_eq!(with_early_out.live_ticks, plain.live_ticks);
}
