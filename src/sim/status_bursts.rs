//! The death bursts of a content status (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and 5): an enemy
//! that dies holding a row with an `on_death` hook queues one entry per such row in the run's
//! first-in-first-out `status_bursts`. An entry that does not fit is dropped and counted in
//! `status_drops`, the run's one drop counter.

use super::World;
use super::state::{State, StatusBurst};
use crate::limits::{MAX_PCT, MAX_PENDING_BURSTS, MAX_STATUS_POWER, MAX_STATUS_STACKS};
use crate::statuses::MAX_SPREAD_COUNT;

/// Queues the burst entries of enemy `i`, which has just fallen to 0 hit points from a hit or the
/// cull. Its content slots still stand. One entry per slot whose row has `on_death`, in slot
/// order; the slot's source must still be in the party (an applier who is out has the entry
/// dropped, not counted). Every number is fixed now: the holder is gone at resolution.
#[cold]
#[inline(never)]
pub(super) fn queue_death_bursts(stage: &World, s: &mut State, i: usize) {
    let at = s.enemies[i].at;
    let held = s.enemies[i].statuses.content.len();
    for k in 0..held {
        let Some(c) = s.enemies[i].statuses.content.get(k).copied() else {
            break;
        };
        let Some(hook) = stage.status_table.get(c.row).and_then(|r| r.on_death) else {
            continue;
        };
        let Some(me) = s.players.of_id(c.source) else {
            continue;
        };
        let tune = stage
            .status_of(s, me)
            .and_then(|g| g.tunes.iter().find(|t| t.row == c.row));
        let mut entry = StatusBurst {
            applier: c.source,
            row: c.row,
            at,
            power: c.power.min(MAX_STATUS_POWER),
            ..StatusBurst::default()
        };
        if let Some(b) = hook.burst {
            entry.radius = u16::try_from(b.radius_px).unwrap_or(u16::MAX);
            let pct = tune.and_then(|t| t.burst_pct).map_or(b.damage_pct, |t| {
                u32::try_from(u64::from(b.damage_pct) * u64::from(t) / 100).unwrap_or(u32::MAX)
            });
            entry.damage_pct = u16::try_from(pct.min(MAX_PCT)).unwrap_or(u16::MAX);
        }
        if let Some(sp) = hook.spread {
            entry.spread_count = tune
                .and_then(|t| t.spread_count)
                .unwrap_or(sp.count)
                .min(MAX_SPREAD_COUNT);
            entry.spread_radius = u16::try_from(sp.radius_px).unwrap_or(u16::MAX);
            entry.spread_stacks = sp.stacks.unwrap_or(c.stacks).min(MAX_STATUS_STACKS);
        }
        if s.status_bursts.len() >= MAX_PENDING_BURSTS {
            s.status_drops = s.status_drops.saturating_add(1);
        } else {
            s.status_bursts.push(entry);
        }
    }
}
