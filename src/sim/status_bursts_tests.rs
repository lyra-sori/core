//! The death bursts of a content status and the run's shared drop counter (ADR-SIM-5 points 2
//! and 9, ADR-SIM-9 points 3 and 5, ADR-SAVE-4). A child of `down_tests`, on its rig; every
//! number is a test value, not content.

use super::*;

// ---- A. The counter and the format ----

#[test]
fn a_fresh_run_has_dropped_nothing() {
    let mut r = rig(&Setup::new(vec![]), 1);
    assert_eq!(st(&mut r.e).status_drops, 0);
}

#[test]
fn the_counter_is_part_of_the_hash() {
    let mut a = rig(&Setup::new(vec![]), 1);
    let mut b = rig(&Setup::new(vec![]), 1);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
    st(&mut b.e).status_drops = 1;
    assert_ne!(a.e.state_hash(), b.e.state_hash(), "0 against 1");
    st(&mut a.e).status_drops = 1;
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "1 against 1");
}

#[test]
fn the_counter_survives_a_savepoint_and_hashes_alike() {
    let setup = Setup::new(vec![]);
    let mut a = rig(&setup, 1);
    st(&mut a.e).status_drops = 7;
    let mut b = restored_rig(&a, &setup);
    assert_eq!(st(&mut b.e).status_drops, 7);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
}
