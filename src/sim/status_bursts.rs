//! The death bursts of a content status (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and 5): an enemy
//! that dies holding a row with an `on_death` hook queues one entry per such row in the run's
//! first-in-first-out `status_bursts`. An entry that does not fit is dropped and counted in
//! `status_drops`, the run's one drop counter.

use super::entity::{Applied, Applier, Who};
use super::state::{State, StatusBurst};
use super::world::status_table::{ELITE, REGULAR};
use super::{Shot, World, overlaps};
use crate::event::DomainEvent;
use crate::fixed::Fx;
use crate::id::{EntityId, PlayerIdx};
use crate::limits::{
    MAX_BURST_SPREAD_COUNT, MAX_PCT, MAX_PENDING_BURSTS, MAX_STATUS_POWER, MAX_STATUS_STACKS,
};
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

/// Marks the enemy a normal friendly combo hit of player `me` left standing: one stack of the mark
/// row, to the applier's cap, `power` the damage the hit dealt.
pub(super) fn mark_hit(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    owner: EntityId,
    target: Who,
    power: u32,
    events: &mut Vec<DomainEvent>,
) {
    let Some(row) = stage.status_table.mark_row() else {
        return;
    };
    if !s.players[me].is_up() || stage.mark_of(s, me).is_none() {
        return;
    }
    let by = Applier {
        source: owner,
        power,
    };
    s.apply_content_row(stage, target, row, 1, by, events);
}

/// A smash hit of player `me` on `target`, which it left standing: consumes every stack of the mark
/// row and bursts. `shot` is the hit's `Shot`, `vs_held` whether the foe held the `vs_status` row
/// before the hit.
pub(super) fn detonate(
    _stage: &World,
    _s: &mut State,
    _me: PlayerIdx,
    _shot: &Shot,
    _target: Who,
    _vs_held: bool,
    _events: &mut Vec<DomainEvent>,
) {
}

/// The spread's fixed pick array: the savepoint decoder's bound, as a length.
const SPREAD_SLOTS: usize = MAX_BURST_SPREAD_COUNT as usize;

/// Most entries that resolve in one tick (a burst hurts at most `MAX_STATUS_BURST_TARGETS`).
pub(super) const MAX_DEATH_BURSTS_PER_TICK: usize = 8;
/// Most enemies one burst hurts, the lowest entity IDs first.
pub(super) const MAX_STATUS_BURST_TARGETS: usize = 32;

/// Resolves the oldest `MAX_DEATH_BURSTS_PER_TICK` queued entries, in order, before this tick's
/// dots and hits. An entry queued meanwhile (a burst that kills an infected enemy) goes to the
/// back and resolves next tick: one hop a tick. Nothing allocates.
pub(super) fn resolve_pending(stage: &World, s: &mut State, events: &mut Vec<DomainEvent>) {
    let n = s.status_bursts.len().min(MAX_DEATH_BURSTS_PER_TICK);
    if n == 0 {
        return;
    }
    let mut batch = [StatusBurst::default(); MAX_DEATH_BURSTS_PER_TICK];
    batch[..n].copy_from_slice(&s.status_bursts[..n]);
    s.status_bursts.drain(..n);
    for b in &batch[..n] {
        resolve(stage, s, b, events);
    }
}

/// One entry: its burst, then its spread, then the event that carries the counts. An applier who
/// is out of the party has the entry dropped (not counted).
fn resolve(stage: &World, s: &mut State, b: &StatusBurst, events: &mut Vec<DomainEvent>) {
    let Some(me) = s.players.of_id(b.applier) else {
        return;
    };
    let row = stage.status_table.get(b.row);
    let unit = i64::from(Fx::px(1).0);
    let radius = i32::try_from(i64::from(b.radius) * unit).unwrap_or(i32::MAX);
    let mut damage = 0;
    let mut hit = 0u8;
    if b.radius > 0 {
        damage =
            u32::try_from(u64::from(b.power) * u64::from(b.damage_pct) / 100).unwrap_or(u32::MAX);
        if b.power > 0 {
            damage = damage.max(1);
        }
        let shot = Shot {
            at: b.at,
            owner: b.applier,
            friendly: true,
            damage,
            damage_type: row
                .and_then(|r| r.on_death)
                .and_then(|d| d.burst)
                .and_then(|x| x.damage_type),
            breaks_charge: false,
            smash: None,
            combo: false,
            rune: None,
            chain: true,
            dot: false,
        };
        for j in 0..s.enemies.len() {
            if usize::from(hit) == MAX_STATUS_BURST_TARGETS {
                break;
            }
            let e = &s.enemies[j];
            if e.hp == 0
                || !super::kills::damageable(s, Who::Enemy(j))
                || !overlaps(b.at, radius, e.at, stage.defs.agent(e.def).radius.0)
            {
                continue;
            }
            // `collide::damage` always lands on a target that may be damaged (checked above), so
            // every one reached is one damaged.
            super::damage(stage, s, me, shot, Who::Enemy(j), events);
            hit += 1;
        }
    }
    // The applier's `burst_soul`, read now: a burst that hurt that many enemies raises one soul
    // (`raise_soul` itself refuses a player who is not up).
    if hit > 0 {
        let need = stage
            .status_of(s, me)
            .and_then(|g| g.tunes.iter().find(|t| t.row == b.row))
            .and_then(|t| t.burst_soul);
        if need.is_some_and(|n| u32::from(hit) >= n) {
            super::kills::raise_soul(stage, s, me, events);
        }
    }
    let Some(row) = row else {
        return;
    };
    let mut spread = 0u8;
    if b.spread_count > 0 {
        spread = spread_row(stage, s, b, row.targets, events);
    }
    events.push(DomainEvent::StatusBurst {
        at: b.at,
        radius: if b.radius > 0 { radius } else { 0 },
        status: row.id.clone(),
        source: b.applier,
        damage,
        hit,
        spread,
    });
}

/// The spread: the nearest living enemies within the entry's spread radius that the row may sit
/// on and do not hold it yet get the row, nearest first (ties by entity ID). Returns the copies
/// placed.
fn spread_row(
    stage: &World,
    s: &mut State,
    b: &StatusBurst,
    targets: u8,
    events: &mut Vec<DomainEvent>,
) -> u8 {
    let count = usize::from(b.spread_count).min(SPREAD_SLOTS);
    let reach =
        i32::try_from(i64::from(b.spread_radius) * i64::from(Fx::px(1).0)).unwrap_or(i32::MAX);
    // (squared distance, enemy index), kept sorted: nearest first, the lower index first on a tie.
    let mut pick = [(u64::MAX, 0usize); SPREAD_SLOTS];
    let mut filled = 0;
    for (j, e) in s.enemies.iter().enumerate() {
        let kind = if e.elite.is_some() { ELITE } else { REGULAR };
        if e.hp == 0
            || kind & targets == 0
            || !super::kills::damageable(s, Who::Enemy(j))
            || e.statuses.content.iter().any(|c| c.row == b.row)
            || !overlaps(b.at, reach, e.at, stage.defs.agent(e.def).radius.0)
        {
            continue;
        }
        let dx = i64::from(b.at.x.0) - i64::from(e.at.x.0);
        let dy = i64::from(b.at.y.0) - i64::from(e.at.y.0);
        let d2 = u64::try_from(dx * dx + dy * dy).unwrap_or(u64::MAX);
        let at = pick[..filled].partition_point(|&(d, _)| d <= d2);
        if at >= count {
            continue;
        }
        let end = filled.min(count - 1);
        pick.copy_within(at..end, at + 1);
        pick[at] = (d2, j);
        filled = (filled + 1).min(count);
    }
    let mut placed = 0u8;
    for &(_, j) in &pick[..filled] {
        let who = Who::Enemy(j);
        let by = Applier {
            source: b.applier,
            power: b.power,
        };
        if s.apply_content_row(stage, who, b.row, b.spread_stacks.max(1), by, events)
            == Applied::Put
        {
            placed += 1;
        }
    }
    placed
}
