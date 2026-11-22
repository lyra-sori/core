//! `StepRef::names`: whether a reference names the combo step a path and depth reach, with no
//! allocation. The path holds one bit a press from bit 0 (1 for a smash).

use super::{StepGroup, StepRef};
use crate::event::Press::{Main as A, Smash as B};

fn path(p: &[crate::event::Press]) -> StepRef {
    StepRef::Path(p.to_vec())
}

/// S1: a path names its own step only.
#[test]
fn a_path_names_its_own_step_only() {
    let aa = path(&[A, A]);
    assert!(aa.names(0b00, 2, false));
    assert!(!aa.names(0b01, 2, false));
    assert!(!aa.names(0b00, 3, false));
    assert!(path(&[A, A, A, A, A, B]).names(0b10_0000, 6, false));
}

/// S1: the groups name the A-only steps and the smash steps; depth 0 and the dash branch are none.
#[test]
fn a_group_names_its_members() {
    let smashes = StepRef::Group(StepGroup::Smashes);
    assert!(smashes.names(0b1, 1, false));
    assert!(smashes.names(0b10_0000, 6, false));
    assert!(!smashes.names(0, 2, false));
    let normals = StepRef::Group(StepGroup::Normals);
    for d in 1..=5 {
        assert!(normals.names(0, d, false), "depth {d}");
    }
    assert!(!normals.names(0b1, 1, false));
    assert!(!normals.names(0, 6, false));
    assert!(!normals.names(0, 0, false));
    assert!(!path(&[A]).names(0, 0, false));
}

/// S1: a combo on the dash branch is named by no path and no group.
#[test]
fn the_dash_branch_is_named_by_nothing() {
    assert!(!path(&[A, A]).names(0, 2, true));
    assert!(!StepRef::Group(StepGroup::Normals).names(0, 1, true));
    assert!(!StepRef::Group(StepGroup::Smashes).names(0b1, 1, true));
}
