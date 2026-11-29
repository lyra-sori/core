//! The element a combo run's hits take (ADR-SIM-5, ADR-SIM-9 points 4 to 6): the base tree's
//! cycle moves on at each combo smash's first active tick, and a style's `element_of` gives the
//! hits of the steps it selects an element by its source. The row is
//! `PlayerCombat::element_cycle`; the element a run takes is derived from it, never stored.
//! A world that names neither the cycle nor `element_of` never gets here: one bool test.

use super::state::{AttackRun, State};
use super::world::World;
use crate::attack::DamageType;

impl World {
    /// Whether the world names an element cycle or some style names `element_of`.
    pub(super) fn names_elements(&self) -> bool {
        self.element_cycle().is_some() || self.has_element_of
    }
}

/// Moves the cycle on if run `i` begins its first active phase as an advancing run.
pub(super) fn advance(_world: &World, _s: &mut State, _i: usize) {}

/// The element run `r` takes, if any.
pub(super) fn run_element(_world: &World, _s: &State, _r: &AttackRun) -> Option<DamageType> {
    None
}
