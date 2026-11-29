//! The element a combo run's hits take (ADR-SIM-5, ADR-SIM-9 points 4 to 6): the base tree's
//! cycle moves on at each combo smash's first active tick, and a style's `element_of` gives the
//! hits of the steps it selects an element by its source. The row is
//! `PlayerCombat::element_cycle`; the element a run takes is derived from it, never stored.
//! A world that names neither the cycle nor `element_of` never gets here: one bool test.

use super::state::{AttackRun, PlayerIdx, State};
use super::world::World;
use crate::attack::{DamageType, PhaseKind};

impl World {
    /// Whether the world names an element cycle or some style names `element_of`.
    #[inline(always)]
    pub(super) fn names_elements(&self) -> bool {
        self.element_cycle().is_some() || self.has_element_of
    }
}

/// The cycle's list, read as a place: the row held to the list's length, so a row restored past a
/// shorter list never panics.
fn place(row: u8, len: usize) -> usize {
    usize::from(row) % len
}

/// What decides whether a combo run moves the cycle and which element it takes.
struct Reading {
    me: PlayerIdx,
    /// The run moves the cycle on at its first active tick: a combo smash, or a step whose
    /// `element_of` source is the cycle.
    advances: bool,
    /// A fixed element the player's `element_of` gives the run, if it selects it that way.
    fixed: Option<DamageType>,
    /// The run takes the cycle's element (its own or the last smash's).
    from_cycle: bool,
}

/// What player-owned combo run `r` is, for the cycle; none for every other run.
fn read(world: &World, s: &State, r: &AttackRun) -> Option<Reading> {
    if !super::attacks::is_combo(s, r) {
        return None;
    }
    let me = s.players.of_id(r.owner)?;
    let full = super::hit_boxes::is_full_gauge_run(world, s, me, r);
    let combo = &s.players[me].combo;
    let base_smash = !full && super::player::last_press_smash(combo);
    let selected = selected(world, s, me, full);
    let has_cycle = world.element_cycle().is_some();
    let fixed = match selected {
        Some(crate::expertise::ElementSource::Fixed(t)) => Some(t),
        _ => None,
    };
    let source_cycle = matches!(
        selected,
        Some(crate::expertise::ElementSource::Cycle | crate::expertise::ElementSource::LastSmash)
    );
    Some(Reading {
        me,
        advances: has_cycle
            && (base_smash || matches!(selected, Some(crate::expertise::ElementSource::Cycle))),
        fixed,
        from_cycle: has_cycle && fixed.is_none() && (base_smash || source_cycle),
    })
}

/// The source of the player's `element_of` if it selects the step the combo stands at: a path or
/// group names a combo step (never a dash step, never the full-gauge attack), `full_gauge` names
/// the full-gauge attack and nothing else.
fn selected(
    world: &World,
    s: &State,
    me: PlayerIdx,
    full: bool,
) -> Option<crate::expertise::ElementSource> {
    let grant = world.element_of(s, me)?;
    let hit = if grant.full_gauge {
        full
    } else {
        let c = &s.players[me].combo;
        !full && grant.steps.as_ref()?.names(c.path, c.depth, c.dash)
    };
    hit.then_some(grant.source)
}

/// Moves the cycle on if run `i` begins its first active phase as an advancing run: no earlier
/// phase of the attack is active, so a second active phase after a gap never moves it again.
#[inline(always)]
pub(super) fn advance(world: &World, s: &mut State, i: usize) {
    if world.names_elements() {
        advance_run(world, s, i);
    }
}

#[inline(never)]
fn advance_run(world: &World, s: &mut State, i: usize) {
    let r = &s.runs[i];
    let kind = |k: usize| super::attacks::phase(world, r, k).kind;
    let at = r.phase as usize;
    if kind(at) != PhaseKind::Active || (0..at).any(|k| kind(k) == PhaseKind::Active) {
        return;
    }
    let Some(read) = read(world, s, r).filter(|x| x.advances) else {
        return;
    };
    let Some(cycle) = world.element_cycle() else {
        return;
    };
    let len = cycle.elements.len();
    let row = &mut s.players[read.me].combat.element_cycle;
    // `len` is 1 to `MAX_CYCLE_LEN`, so the new row is below it and below 256.
    *row = u8::try_from((place(*row, len) + 1) % len).unwrap_or(0);
}

/// The element run `r` takes, if any. An advancing run that has not reached its first active
/// phase yet (its wind-up) reads the element it is about to take; every other run reads the
/// cycle's previous place, which is the run's own once it has advanced.
#[inline(never)]
pub(super) fn run_element(world: &World, s: &State, r: &AttackRun) -> Option<DamageType> {
    if !world.names_elements() {
        return None;
    }
    let read = read(world, s, r)?;
    if read.fixed.is_some() {
        return read.fixed;
    }
    if !read.from_cycle {
        return None;
    }
    let cycle = world.element_cycle()?;
    let len = cycle.elements.len();
    let row = place(s.players[read.me].combat.element_cycle, len);
    let moved = {
        let kind = |k: usize| super::attacks::phase(world, r, k).kind;
        (0..=r.phase as usize).any(|k| kind(k) == PhaseKind::Active)
    };
    let at = if read.advances && !moved {
        row
    } else {
        (row + len - 1) % len
    };
    cycle.elements.get(at).copied()
}

/// The damage type a hit of run `r` is dealt in: the run's element, else the phase's own. The
/// gate is inlined, the reading is not: a world naming neither pays one test.
#[inline(always)]
pub(super) fn type_of(
    world: &World,
    s: &State,
    r: &AttackRun,
    own: Option<DamageType>,
) -> Option<DamageType> {
    if !world.names_elements() {
        return own;
    }
    run_element(world, s, r).or(own)
}

/// The byte a queued repeat stores for the element it deals: 0 is none, else the type's index plus
/// one (`DamageType::ALL` has 10 entries, so the byte is 1 to 10).
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "read by the queue and the deal")
)]
pub(super) fn stored(ty: DamageType) -> u8 {
    u8::try_from(ty.index() + 1).unwrap_or(0)
}

/// The type a stored byte names: none for 0 and for a byte past `DamageType::ALL`, so a state
/// that holds an unknown byte deals the phase's own type and never panics.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "read by the queue and the deal")
)]
pub(super) fn from_stored(n: u8) -> Option<DamageType> {
    DamageType::ALL.get(usize::from(n).checked_sub(1)?).copied()
}

/// The list's element at `row`, read as a place (`row % len`); none for an empty list.
fn at_row(elements: &[DamageType], row: u8) -> Option<DamageType> {
    if elements.is_empty() {
        return None;
    }
    elements.get(place(row, elements.len())).copied()
}

/// The element after the one the smash that is queuing took: the cycle's place the row stands at
/// once the smash has moved it on. None when the world names no cycle.
#[expect(dead_code, reason = "read by the queue and the deal")]
pub(super) fn next_after_advance(world: &World, s: &State, me: PlayerIdx) -> Option<DamageType> {
    let cycle = world.element_cycle()?;
    at_row(&cycle.elements, s.players[me].combat.element_cycle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use DamageType as T;

    #[test]
    fn the_stored_byte_is_the_index_plus_one() {
        assert_eq!(stored(T::Pyro), 4);
        assert_eq!(stored(T::Hydro), 5);
        assert_eq!(stored(T::Electro), 6);
        assert_eq!(stored(T::Cryo), 7);
        assert_eq!(stored(T::Geo), 9);
        assert_eq!(from_stored(0), None);
        assert_eq!(from_stored(4), Some(T::Pyro));
        assert_eq!(from_stored(10), Some(T::Dendro));
        assert_eq!(from_stored(11), None);
        assert_eq!(from_stored(255), None);
        for ty in T::ALL {
            assert_eq!(from_stored(stored(ty)), Some(ty));
        }
    }

    #[test]
    fn the_next_element_is_read_modulo_the_list() {
        let four = [T::Pyro, T::Hydro, T::Electro, T::Cryo];
        assert_eq!(at_row(&four, 0), Some(T::Pyro));
        assert_eq!(at_row(&four, 1), Some(T::Hydro));
        assert_eq!(at_row(&four, 2), Some(T::Electro));
        assert_eq!(at_row(&four, 3), Some(T::Cryo));
        assert_eq!(at_row(&four, 9), Some(T::Hydro));
        assert_eq!(at_row(&[T::Geo], 0), Some(T::Geo));
        assert_eq!(at_row(&[T::Geo], 200), Some(T::Geo));
        assert_eq!(at_row(&[], 3), None);
    }
}
