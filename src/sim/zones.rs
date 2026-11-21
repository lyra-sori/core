//! Zones (core Z1, DS10): areas that a `zone` node of an attack places and that do not move.
//! A zone warns for its wind-up ticks (the snapshot shows it), then hurts for its active ticks,
//! then is gone. Placed on tick T with a wind-up of W, it warns on ticks T to T + W - 1 and is
//! active from T + W for its active ticks; a wind-up of 0 hurts on the tick it is placed.
//! A `warn_only` zone (Z3a-4) has no active ticks: it warns on ticks T to T + W - 1 (W at least
//! 1), is removed by the advance of tick T + W, and never hurts.
//!
//! - A zone hurts each target at most once, when it first overlaps one while active. What
//!   hurts is decided with the hit boxes' (`hit_boxes`): a friendly zone hurts the boss, its
//!   parts and the enemies, an enemy's the main character and the companions.
//! - A zone is not tied to its placer: it stays when the placer dies or a boss leaves the phase
//!   that placed it, until its time is up or a phase's `clear_zones` removes the enemy ones.
//! - At most `MAX_ZONES_ALIVE` are alive; one placed over the cap is dropped, in the order the
//!   nodes are carried out, so which are dropped is deterministic.
//!
//! - A lingering area (`State.lingers`, opened by `open_linger` and pulsed by `deal_lingers`) is a
//!   player's friendly area that an active phase leaves behind; it counts inside the same cap.
//!
//! What it does not do yet: a zone has no combo credit or smash of its own; a friendly zone
//! hurts as a plain hit.

use crate::attack::{HitBox, LingerAt};
use crate::event::DomainEvent;
use crate::limits::{MAX_LINGERS_ALIVE, MAX_LINGERS_PER_OWNER};
use crate::sim::state::{Linger, LingerAnchor, State, ZoneState};

use super::scratch::Scratch;
use super::{MAX_ZONES_ALIVE, World, count};

/// Opens the lingering area that the active phase run `i` has just begun names (ADR-SIM-9 points
/// 3 and 4). Every number is the node's, the phase's or the run's, resolved here and kept: the
/// opening step's damage (atk-up and type bonus fixed at the attack's start) and the phase's
/// damage type are read once, and the shape is the node's own (a wider run does not widen it).
/// A `place` area stands on the centre of the phase's hit box now; a `player` one follows its
/// owner. Nothing opens for a run whose owner is no player or is out, for a phase that deals
/// nothing, or when `MAX_LINGERS_ALIVE`, `MAX_LINGERS_PER_OWNER` or, with the zones, the zone cap
/// is reached: the area is dropped, never replacing an older one, in the order the runs begin
/// their phases.
pub(super) fn open_linger(world: &World, s: &mut State, i: usize) {
    let r = &s.runs[i];
    let p = super::attacks::phase(world, r, r.phase as usize);
    let Some(node) = p.linger.as_ref() else {
        return;
    };
    let Some(me) = s
        .players
        .of_id(r.owner)
        .filter(|me| !s.players[*me].is_out())
    else {
        return;
    };
    let Ok(owner) = u8::try_from(me.get()) else {
        return;
    };
    let held = s.lingers.iter().filter(|l| l.owner == owner).count();
    if s.lingers.len() >= MAX_LINGERS_ALIVE
        || held >= MAX_LINGERS_PER_OWNER
        || count(&s.zones) + count(&s.lingers) >= MAX_ZONES_ALIVE
    {
        return;
    }
    let damage = super::attacks::phase_damage(world, r);
    if damage == 0 {
        return;
    }
    let anchor = match node.anchor {
        LingerAt::Player => LingerAnchor::Player,
        LingerAt::Place => {
            let (Some(h), Some(at)) = (p.hit_box(), s.find(r.owner)) else {
                return;
            };
            let from = super::hit_boxes::origin_of(s, r, h, at);
            let (HitBox::Circle { offset, .. }
            | HitBox::Arc { offset, .. }
            | HitBox::Line { offset, .. }) = h;
            LingerAnchor::Place {
                at: super::hit_boxes::centre(from, r.facing, offset.forward.0, offset.right.0),
                facing: r.facing,
            }
        }
    };
    let narrow = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
    let linger = Linger {
        owner,
        anchor,
        ticks_left: narrow(node.ticks),
        ticks: narrow(node.ticks),
        next_pulse: narrow(node.rate_ticks),
        rate_ticks: narrow(node.rate_ticks),
        damage,
        damage_pct: narrow(node.damage_pct),
        shape: node.shape.clone(),
        pull: node.pull.unwrap_or_default(),
        cuts_orbs: node.cuts_orbs,
        proc_pct: node.proc_pct.map(narrow),
        damage_type: p.damage_type,
    };
    s.lingers.push(linger);
}

/// Pulses the lingering areas (stub, no behaviour yet).
pub(super) fn deal_lingers(_stage: &World, _s: &mut State, _events: &mut Vec<DomainEvent>) {}

/// Places `zone`, unless there are `MAX_ZONES_ALIVE` already. A zone's hit list comes from, and
/// goes back to, the pool of the attack runs' (`Scratch::take_hit_list`), so that a steady tick
/// allocates nothing when an enemy's zone hurts the main character (T1b).
pub(super) fn place(s: &mut State, zone: ZoneState) {
    // The lingering areas count inside the cap (ADR-SIM-5 point 9).
    if count(&s.zones) + count(&s.lingers) >= MAX_ZONES_ALIVE {
        Scratch::recycle_hits(&mut s.scratch.hit_lists, zone.hits);
        return;
    }
    s.zones.push(zone);
}

/// Every zone goes on by a tick: its warning runs down, then its hurting, and it is gone when
/// both have. Called before the attacks are carried out, so a zone placed this tick is not
/// advanced until the next.
pub(super) fn advance(s: &mut State) {
    let pool = &mut s.scratch.hit_lists;
    s.zones.retain_mut(|z| {
        if z.wind_left > 0 {
            z.wind_left -= 1;
        } else {
            z.active_left = z.active_left.saturating_sub(1);
        }
        let alive = z.wind_left > 0 || z.active_left > 0;
        if !alive {
            Scratch::recycle_hits(pool, std::mem::take(&mut z.hits));
        }
        alive
    });
}
