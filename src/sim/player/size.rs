//! The size stacks (ADR-SIM-9 points 3 and 4): a landed smash step adds one stack at its first
//! hit, the stacks last `ticks` and end together, and while they stand every hit box a combo step
//! builds is wider. The numbers come from `World::size_stacks_of`, never a second copy.

use crate::event::{DomainEvent, SizeStackSource};
use crate::limits::{MAX_SIZE_STACKS, MAX_SIZE_TICKS, STEP_FLAG_STACK_GIVEN};
use crate::sim::World;
use crate::sim::state::{PlayerIdx, State};

use super::last_press_smash;

/// A friendly combo swing of player `me` hit `n` targets this tick. A smash step that is not the
/// full-gauge attack adds one stack at its first landed hit, once per step (the step's flag), up
/// to the weapon's cap, and restarts the timer, at the cap too. A downed or out player adds none.
/// Cold: called only for a run whose weapon names size stacks.
#[inline(never)]
pub(in crate::sim) fn size_from_hits(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    n: u32,
    full_attack: bool,
    events: &mut Vec<DomainEvent>,
) {
    let p = &s.players[me];
    if n == 0
        || full_attack
        || !p.is_up()
        || p.combat.step_flags & STEP_FLAG_STACK_GIVEN != 0
        || !last_press_smash(&p.combo)
    {
        return;
    }
    let Some(numbers) = stage.size_stacks_of(s, me) else {
        return;
    };
    let cap = u8::try_from(numbers.max_stacks.min(u32::from(MAX_SIZE_STACKS))).unwrap_or(u8::MAX);
    let c = &mut s.players[me].combat;
    let per_hit = u8::try_from(numbers.per_hit.min(u32::from(MAX_SIZE_STACKS))).unwrap_or(u8::MAX);
    c.size_stacks = c.size_stacks.saturating_add(per_hit).min(cap);
    c.size_ticks = u16::try_from(numbers.ticks.min(u32::from(MAX_SIZE_TICKS))).unwrap_or(u16::MAX);
    c.step_flags |= STEP_FLAG_STACK_GIVEN;
    gained(s, me, SizeStackSource::Hit, events);
}

/// Pushes the gain that has just set player `me`'s stacks and timer.
fn gained(s: &State, me: PlayerIdx, source: SizeStackSource, events: &mut Vec<DomainEvent>) {
    let c = &s.players[me].combat;
    events.push(DomainEvent::SizeStacksGained {
        player: me,
        source,
        stacks: u32::from(c.size_stacks),
        ticks: u32::from(c.size_ticks),
    });
}

/// A repeat of player `me` hit in the outer half of its throw's reach: adds one stack (not the
/// level's per-hit number), held to the effective cap, and restarts the timer, at the cap too. A
/// downed or out owner, or a weapon with no size stacks, adds none. True when it added. Cold:
/// called at most once a throw.
#[inline(never)]
pub(in crate::sim) fn size_from_repeat(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) -> bool {
    if !s.players[me].is_up() {
        return false;
    }
    let Some(numbers) = stage.size_stacks_of(s, me) else {
        return false;
    };
    let cap = u8::try_from(numbers.max_stacks.min(u32::from(MAX_SIZE_STACKS))).unwrap_or(u8::MAX);
    let c = &mut s.players[me].combat;
    c.size_stacks = c.size_stacks.saturating_add(1).min(cap);
    c.size_ticks = u16::try_from(numbers.ticks.min(u32::from(MAX_SIZE_TICKS))).unwrap_or(u16::MAX);
    gained(s, me, SizeStackSource::Repeat, events);
    true
}

/// A taken counter's payout fills player `me`'s size stacks: the stacks go to the effective cap
/// and the timer to the effective length (`size_stacks_of`, so a spirit level's fold applies),
/// restarting a running timer, at the cap too. It adds no fold of its own and does not set the
/// step's stack-given flag: a counter's fill is not a smash hit. A downed or out player, or a
/// weapon with no size stacks, fills nothing. Cold: once a taken counter.
#[inline(never)]
pub(in crate::sim) fn fill_size_stacks(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    if !s.players[me].is_up() {
        return;
    }
    let Some(numbers) = stage.size_stacks_of(s, me) else {
        return;
    };
    let cap = u8::try_from(numbers.max_stacks.min(u32::from(MAX_SIZE_STACKS))).unwrap_or(u8::MAX);
    let c = &mut s.players[me].combat;
    c.size_stacks = cap;
    c.size_ticks = u16::try_from(numbers.ticks.min(u32::from(MAX_SIZE_TICKS))).unwrap_or(u16::MAX);
    gained(s, me, SizeStackSource::Counter, events);
}

/// One tick of the stacks' timer, run for a downed or out player too: held stacks and timer are
/// first held to the numbers of the spirit level the player has now (a level that fell, or a
/// style change, never leaves more than the cap or a longer timer), then when the timer reaches
/// 0 every stack is gone at once. One compare when none are held.
pub(in crate::sim) fn size_tick(stage: &World, s: &mut State, me: PlayerIdx) {
    if s.players[me].combat.size_ticks == 0 {
        return;
    }
    if let Some(n) = stage.size_stacks_of(s, me) {
        let c = &mut s.players[me].combat;
        c.size_stacks = c
            .size_stacks
            .min(u8::try_from(n.max_stacks).unwrap_or(u8::MAX));
        // At least 1: a length of 0 (an unvalidated weapon) would underflow the countdown below.
        c.size_ticks = c
            .size_ticks
            .min(u16::try_from(n.ticks).unwrap_or(u16::MAX).max(1));
    }
    let c = &mut s.players[me].combat;
    c.size_ticks -= 1;
    if c.size_ticks == 0 {
        c.size_stacks = 0;
    }
}

/// The percent the stacks held now widen a combo step that starts: stacks times `pct_per_stack`,
/// 0 with none held. The sum with the other range terms is held to `MAX_RANGE_PCT` where the box
/// is built.
pub(in crate::sim) fn size_range_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    let stacks = u32::from(s.players[me].combat.size_stacks);
    if stacks == 0 {
        return 0;
    }
    stage
        .size_stacks_of(s, me)
        .map_or(0, |n| stacks.saturating_mul(n.pct_per_stack))
}
