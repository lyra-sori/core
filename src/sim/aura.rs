//! The enemy aura (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and 5): a friendly hit of a listed
//! element lays, refreshes or replaces the one aura slot of the foe it hits, at most once per
//! attacker, per source class and per cooldown.

use super::Shot;
use super::entity::Who;
use super::state::{PlayerIdx, State};
use super::world::World;
use crate::event::DomainEvent;

/// What a lay did to the foe's aura slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Laid {
    Pushed,
    Refreshed,
    /// The held aura had another element (`held` is its variant code).
    Replaced {
        held: u8,
    },
    /// The six content places were full: nothing was laid and no cooldown set.
    Dropped,
}

pub(super) fn hit(
    _stage: &World,
    _s: &mut State,
    _me: PlayerIdx,
    _b: &Shot,
    _target: Who,
    _dealt: u32,
    _events: &mut Vec<DomainEvent>,
) -> Option<Laid> {
    None
}

pub(super) fn tick(_s: &mut State) {}
