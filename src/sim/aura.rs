//! The enemy aura (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and 5): a friendly hit of a listed
//! element lays, refreshes or replaces the one aura slot of the foe it hits, at most once per
//! attacker, per source class and per cooldown. The state is the foe's content slot and its
//! `aura_cooldown` cells (`state/status.rs`); the row is `StatusTable::aura`. A run whose table has
//! no aura row never gets here: one bool test a hit and one a tick.

use super::Shot;
use super::entity::Who;
use super::state::{ContentStatus, PlayerIdx, State, StatusStore};
use super::world::World;
use super::world::status_table::{BOSS, ELITE, REGULAR};
use crate::event::DomainEvent;
use crate::expertise::AuraClass;
use crate::rune::RuneKind;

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
    /// An inert reaction row met the held aura: nothing changed, no cooldown set.
    Kept,
    /// A reaction fired: its effects ran, the aura ended unless the row keeps it, the hit's
    /// element was not laid.
    Reacted,
    /// A reaction past the tick's cap: nothing changed, as for a hit inside its cooldown.
    Capped,
}

/// The store a foe's aura lives in: an enemy's, or the boss's for the boss and its parts.
fn store_of(s: &mut State, holder: Who) -> Option<&mut StatusStore> {
    match holder {
        Who::Enemy(i) => Some(&mut s.enemies[i].statuses),
        Who::Boss | Who::BossPart(_) => s.boss.as_mut().map(|b| &mut b.statuses),
        Who::Player(_) | Who::Companion(_) => None,
    }
}

/// The class of a hit, none for one that never lays (an orb, a zone, a skill).
fn class_of(s: &State, me: PlayerIdx, b: &Shot) -> Option<AuraClass> {
    // An on-hit rune's own attack; a damage-over-time rune's hit (the reap burst) is none.
    if b.rune.is_some_and(|r| r.kind() == RuneKind::OnHit) {
        return Some(AuraClass::Rune);
    }
    if !b.combo {
        return None;
    }
    if super::player::last_press_smash(&s.players[me].combo) {
        Some(AuraClass::Smashes)
    } else {
        Some(AuraClass::Normals)
    }
}

/// Where an aura of a hit on `target` is held, the kind of foe it is and whether it stands.
fn holder_of(s: &State, target: Who) -> Option<(Who, u8, bool)> {
    Some(match target {
        Who::Enemy(i) => (
            target,
            if s.enemies[i].elite.is_some() {
                ELITE
            } else {
                REGULAR
            },
            s.is_alive(target),
        ),
        // A boss part's hit lands on the boss, which must stand.
        Who::Boss | Who::BossPart(_) => (
            Who::Boss,
            BOSS,
            s.boss.as_ref().is_some_and(|boss| boss.hp > 0),
        ),
        Who::Player(_) | Who::Companion(_) => return None,
    })
}

/// A friendly hit `b` of player `me` that dealt `dealt` on `target`: lays, refreshes or replaces
/// the aura of the foe it hit, unless a check fails (a plain hit, fail closed) or the owner's
/// cooldown for the hit's class is running. Returns what it did to the slot.
pub(super) fn hit(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    b: &Shot,
    target: Who,
    dealt: u32,
    events: &mut Vec<DomainEvent>,
) -> Option<Laid> {
    if !b.friendly || b.dot || b.chain {
        return None;
    }
    let class = class_of(s, me, b)?;
    lay(stage, s, me, b, class, target, dealt, events)
}

/// A pulse of the lingering area `l` of player `me` that dealt `dealt` on `target`: lays the aura
/// of the area's element under the class `area`, through the same checks, cooldown and reaction
/// as a swing's hit. The pulse is no combo hit, so it never forces a reaction through the
/// cooldown. Nothing happens for an area with no element or a table with no aura row.
pub(super) fn lay_area(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    l: &super::state::Linger,
    target: Who,
    dealt: u32,
    events: &mut Vec<DomainEvent>,
) {
    if !stage.status_table.has_aura() {
        return;
    }
    let b = Shot {
        at: s.at(target),
        owner: s.players.id(me),
        friendly: true,
        damage: dealt,
        damage_type: l.damage_type,
        breaks_charge: false,
        smash: None,
        combo: false,
        rune: None,
        chain: false,
        dot: false,
    };
    lay(stage, s, me, &b, AuraClass::Area, target, dealt, events);
}

/// The lay of a hit `b` of class `class`, after `hit` found the class: the same checks, the
/// cooldown of the class, and the reaction or the aura itself.
#[allow(clippy::too_many_arguments)]
fn lay(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    b: &Shot,
    class: AuraClass,
    target: Who,
    dealt: u32,
    events: &mut Vec<DomainEvent>,
) -> Option<Laid> {
    let rt = *stage.status_table.aura()?;
    if !b.friendly || b.dot || b.chain {
        return None;
    }
    // A companion's shot lays none: the owner is a present player.
    let owner = s.players.of_id(b.owner)?;
    let (holder, kind, standing) = holder_of(s, target)?;
    if !standing || !super::kills::damageable(s, target) || rt.targets & kind == 0 {
        return None;
    }
    let element = b.damage_type.filter(|e| rt.lays(*e))?;
    let base = match class {
        AuraClass::Normals => rt.normals,
        AuraClass::Smashes => rt.smashes,
        AuraClass::Area => rt.area,
        // The firing rune's own cooldown, not shortened by Rune Haste, held to a cell's 255.
        AuraClass::Rune => {
            let entry = s.runes.on_hit(b.rune?)?;
            u8::try_from(entry.cooldown_ticks).unwrap_or(u8::MAX)
        }
    };
    // The owner's style may scale this class's cooldown: scaled before the clamp, truncated.
    let cell = match stage
        .reaction_of(s, owner)
        .and_then(|g| g.aura_cooldown_pct[class.index()])
    {
        Some(pct) => {
            u8::try_from((u64::from(base) * u64::from(pct) / 100).clamp(1, 255)).unwrap_or(u8::MAX)
        }
        None => base.max(1),
    };
    // The Staff's crescendo lengthens the aura a combo smash lays, a bonus rounded up and the
    // total held to the bound a savepoint decodes.
    let ticks = match class {
        AuraClass::Smashes => match super::player::crescendo_held(stage, s, me) {
            Some(held) => {
                let bonus = (u64::from(rt.ticks) * u64::from(held.aura_pct)).div_ceil(100);
                u32::try_from(u64::from(rt.ticks) + bonus)
                    .unwrap_or(u32::MAX)
                    .min(crate::limits::MAX_STATUS_TICKS)
            }
            None => rt.ticks,
        },
        _ => rt.ticks,
    };
    let id = stage.status_table.get(rt.row)?.id.clone();
    let variant = u8::try_from(element.index()).ok()?;
    let target_id = s.id_of(holder);
    let owner_id = s.players.id(owner);
    let store = store_of(s, holder)?;
    let cooling = store.aura_cooldown[owner.get()][class.index()] != 0;
    // The held aura's element meets the hit's: a row of the table, or none.
    let held = store
        .content
        .iter()
        .find(|c| c.row == rt.row)
        .map(|c| c.variant);
    let pair = held
        .and_then(|v| crate::attack::DamageType::ALL.get(usize::from(v)).copied())
        .filter(|h| *h != element)
        .and_then(|h| stage.status_table.reaction(h, element));
    let forced =
        cooling && pair.is_some_and(|p| !p.inert) && super::reactions::forced(stage, s, me, b);
    if cooling && !forced {
        return None;
    }
    if let Some(row) = pair {
        if row.inert {
            return Some(Laid::Kept);
        }
        return Some(super::reactions::react(
            stage,
            s,
            super::reactions::Fire {
                me,
                shot: b,
                holder,
                target,
                dealt,
                aura_row: rt.row,
                cell,
                class: class.index(),
            },
            row,
            events,
        ));
    }
    let store = store_of(s, holder)?;
    let laid = match store.content.iter_mut().find(|c| c.row == rt.row) {
        Some(c) => {
            let held = c.variant;
            c.stacks = 1;
            c.variant = variant;
            c.ticks_left = ticks;
            c.total = ticks;
            c.source = b.owner;
            c.power = dealt;
            if held == variant {
                Laid::Refreshed
            } else {
                Laid::Replaced { held }
            }
        }
        None => {
            let fresh = ContentStatus {
                row: rt.row,
                stacks: 1,
                variant,
                source: b.owner,
                ticks_left: ticks,
                total: ticks,
                value_pct: 0,
                next_pulse: 0,
                power: dealt,
            };
            if store.content.try_push(fresh) {
                Laid::Pushed
            } else {
                Laid::Dropped
            }
        }
    };
    if laid == Laid::Dropped {
        // Counted in the run's one shared drop counter, as a row that finds no place is.
        s.status_drops = s.status_drops.saturating_add(1);
        return Some(laid);
    }
    store.aura_cooldown[owner.get()][class.index()] = cell;
    events.push(DomainEvent::StatusApplied {
        target: target_id,
        status: id,
        stacks: 1,
        duration_ticks: ticks,
        source: Some(owner_id),
    });
    Some(laid)
}

// Test seam: while set on this thread, `count_down` runs the plain loop alone, so a test can
// play one script with and without the early-out and compare every tick.
#[cfg(test)]
thread_local! {
    pub(super) static REFERENCE_COUNT_DOWN: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// One store's cooldown cells lose a tick, down to ready (0).
pub(super) fn count_down(store: &mut StatusStore) {
    #[cfg(test)]
    if REFERENCE_COUNT_DOWN.get() {
        for cell in store.aura_cooldown.iter_mut().flatten() {
            *cell = cell.saturating_sub(1);
        }
        return;
    }
    // Reads the twelve cells the loop below reads: a store with every cell at zero is left
    // untouched. That is no change of outcome: `saturating_sub(1)` of zero is zero, and the hash,
    // the savepoint (its flag is "any cell is non-zero") and the copy go by cell value, so a
    // skipped write of zeros cannot show. Only "is every byte zero" is asked of each row, so the
    // byte order of the load does not matter (x86_64 and arm64 agree).
    let live = store
        .aura_cooldown
        .iter()
        .fold(0u32, |any, row| any | u32::from_ne_bytes(*row));
    if live == 0 {
        return;
    }
    for cell in store.aura_cooldown.iter_mut().flatten() {
        *cell = cell.saturating_sub(1);
    }
}

/// Every cooldown cell of every enemy and the boss loses a tick, down to ready (0); the tick's
/// reaction count starts again at 0.
pub(super) fn tick(s: &mut State) {
    s.scratch.reactions = 0;
    for e in &mut s.enemies {
        count_down(&mut e.statuses);
    }
    if let Some(boss) = s.boss.as_mut() {
        count_down(&mut boss.statuses);
    }
}
