//! Reading and changing the entities of a run by `Who`: the main character, the boss, a
//! companion or an enemy. Statuses and aggro live here too, since every kind of entity has
//! them.

use super::World;
use super::world::status_table::{BOSS, ELITE, REGULAR};
use crate::event::DomainEvent;
use crate::fixed::Point;
use crate::id::EntityId;
use crate::limits::MAX_STATUS_TICKS;
use crate::rewards::MAX_TYPE_BONUS_PCT;
use crate::rune::Rune;
use crate::sim::state::PlayerIdx;
use crate::sim::state::{Builtins, ContentStatus, DotState, State, StatusKind, StatusState};
use crate::statuses::MAX_ROW_STACK_CAP;

use super::{MAX_AGGRO, Shot};

/// An entity of the run, by place. Indexes are into `State::companions`, `State::enemies` and
/// the boss's parts, and stay valid within a tick: nothing is removed until the collision step
/// ends (a broken part keeps its place with 0 hit points).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    Player(PlayerIdx),
    Boss,
    BossPart(usize),
    Companion(usize),
    Enemy(usize),
}

/// Bounds on the percent a kind of status can add up to.
const MAX_BONUS_PCT: u32 = 1000;
const MAX_SLOW_PCT: u32 = 90;

impl State {
    /// The entity numbers this party leaves empty (`id::id_gap`): 2 for a party of one.
    pub(crate) fn id_gap(&self) -> u32 {
        crate::id::id_gap(self.players.len())
    }

    /// The number a roll or an angle reads for the entity `id`: its number without the empty
    /// player slots, so a party of one rolls as it did before the slots were reserved
    /// (ADR-SIM-7).
    ///
    /// The gap is the count in force: when a join or leave changes the party, every live
    /// enemy's key moves by one per slot gained or lost, and its next crit roll and push angle
    /// read the new key; enemies spawned later are keyed by the count then. A pure function of
    /// the presence mask, so a replay and every peer agree (ADR-SIM-8).
    #[inline]
    pub(crate) fn roll_key(&self, id: EntityId) -> u32 {
        crate::id::to_compact(id, self.id_gap())
    }

    /// The boss that is on the field, or was the last: its definition as it came (a `time_limit`
    /// boss is moved to the main character and scaled when it comes).
    pub(super) fn boss_def<'a>(&self, stage: &'a World) -> Option<&'a crate::stage::Boss> {
        self.boss.as_ref().map(|b| &stage.boss(b.boss).boss)
    }

    pub(super) fn boss_pair<'a>(
        &'a self,
        stage: &'a World,
    ) -> Option<(&'a crate::stage::Boss, &'a crate::sim::state::BossState)> {
        self.boss.as_ref().map(|b| (&stage.boss(b.boss).boss, b))
    }

    pub(super) fn boss_state(&self) -> &crate::sim::state::BossState {
        self.boss
            .as_ref()
            .expect("Who::Boss only exists while there is a boss")
    }

    pub(super) fn id_of(&self, who: Who) -> EntityId {
        match who {
            Who::Player(i) => self.players.id(i),
            Who::Boss => self.boss_state().id,
            Who::BossPart(i) => self.boss_state().parts[i].id,
            Who::Companion(i) => self.companions[i].id,
            Who::Enemy(i) => self.enemies[i].id,
        }
    }

    pub(super) fn at(&self, who: Who) -> Point {
        match who {
            Who::Player(i) => self.players[i].at,
            Who::Boss => self.boss_state().at,
            // Where the part is: the boss's place and the part's offset (the stage has it).
            Who::BossPart(i) => self.part_at(i),
            Who::Companion(i) => self.companions[i].at,
            Who::Enemy(i) => self.enemies[i].at,
        }
    }

    pub(super) fn hp(&self, who: Who) -> u32 {
        match who {
            Who::Player(i) => self.players[i].hp,
            Who::Boss => self.boss_state().hp,
            Who::BossPart(i) => self.boss_state().parts[i].hp,
            Who::Companion(i) => self.companions[i].hp,
            Who::Enemy(i) => self.enemies[i].hp,
        }
    }

    pub(super) fn hp_mut(&mut self, who: Who) -> &mut u32 {
        match who {
            Who::Player(i) => &mut self.players[i].hp,
            Who::Boss => &mut self.boss.as_mut().expect("a boss").hp,
            Who::BossPart(i) => &mut self.boss.as_mut().expect("a boss").parts[i].hp,
            Who::Companion(i) => &mut self.companions[i].hp,
            Who::Enemy(i) => &mut self.enemies[i].hp,
        }
    }

    pub(super) fn defence(&self, who: Who) -> u32 {
        match who {
            Who::Player(i) => self.players[i].defence,
            Who::Boss => self.boss_state().defence,
            Who::BossPart(i) => self.boss_state().parts[i].defence,
            Who::Companion(i) => self.companions[i].defence,
            Who::Enemy(i) => self.enemies[i].defence,
        }
    }

    pub(super) fn max_hp(&self, who: Who) -> u32 {
        match who {
            Who::Player(i) => self.players[i].max_hp,
            Who::Boss => self.boss_state().max_hp,
            Who::BossPart(i) => self.boss_state().parts[i].max_hp,
            Who::Companion(i) => self.companions[i].max_hp,
            Who::Enemy(i) => self.enemies[i].max_hp,
        }
    }

    /// Where part `i` of the boss is: the boss's place plus the part's offset.
    fn part_at(&self, i: usize) -> Point {
        let b = self.boss_state();
        let offset = b.parts[i].offset;
        Point {
            x: b.at.x.saturating_add(offset.x),
            y: b.at.y.saturating_add(offset.y),
        }
    }

    /// Aggro belongs to allies; everything else has none.
    pub(super) fn aggro(&self, who: Who) -> u32 {
        match who {
            Who::Player(i) => self.players[i].aggro,
            Who::Companion(i) => self.companions[i].aggro,
            Who::Boss | Who::BossPart(_) | Who::Enemy(_) => 0,
        }
    }

    pub(super) fn statuses(&self, who: Who) -> &[StatusState] {
        match who {
            Who::Player(i) => &self.players[i].statuses,
            Who::Boss => &self.boss_state().statuses,
            Who::BossPart(i) => &self.boss_state().parts[i].statuses,
            Who::Companion(i) => &self.companions[i].statuses,
            Who::Enemy(i) => &self.enemies[i].statuses,
        }
    }

    pub(super) fn statuses_mut(&mut self, who: Who) -> &mut Builtins {
        match who {
            Who::Player(i) => &mut self.players[i].statuses,
            Who::Boss => &mut self.boss.as_mut().expect("a boss").statuses,
            Who::BossPart(i) => &mut self.boss.as_mut().expect("a boss").parts[i].statuses,
            Who::Companion(i) => &mut self.companions[i].statuses,
            Who::Enemy(i) => &mut self.enemies[i].statuses,
        }
    }

    /// The main character and the companions are allies; enemies and the boss are not.
    pub(super) fn is_ally(who: Who) -> bool {
        matches!(who, Who::Player(_) | Who::Companion(_))
    }

    pub(super) fn is_alive(&self, who: Who) -> bool {
        self.hp(who) > 0
    }

    /// The entity with this ID, if it is still around.
    pub(super) fn find(&self, id: EntityId) -> Option<Who> {
        if let Some(i) = self.players.of_id(id) {
            return Some(Who::Player(i));
        }
        if self.boss.as_ref().is_some_and(|b| b.id == id) {
            return Some(Who::Boss);
        }
        if let Some(i) = self
            .boss
            .iter()
            .flat_map(|b| &b.parts)
            .position(|p| p.id == id && p.hp > 0)
        {
            return Some(Who::BossPart(i));
        }
        if let Some(i) = self.companions.iter().position(|c| c.id == id) {
            return Some(Who::Companion(i));
        }
        // Enemies are kept in ascending ID order (`enemies_in_id_order`), so a binary search
        // finds one in about 9 steps among 500.
        self.enemies
            .binary_search_by_key(&id, |e| e.id)
            .ok()
            .map(Who::Enemy)
    }

    /// The ally with this entity ID, if it is still around.
    pub(super) fn find_ally(&self, id: EntityId) -> Option<Who> {
        if let Some(i) = self.players.of_id(id) {
            return Some(Who::Player(i));
        }
        self.companions
            .iter()
            .position(|c| c.id == id)
            .map(Who::Companion)
    }

    /// Adds to an ally's aggro (ADR-SIM-4), up to a cap. Others have none to raise.
    pub(super) fn raise_aggro(&mut self, id: EntityId, amount: u32) {
        let slot = match self.find_ally(id) {
            Some(Who::Player(me)) => &mut self.players[me].aggro,
            Some(Who::Companion(i)) => &mut self.companions[i].aggro,
            _ => return,
        };
        *slot = slot.saturating_add(amount).min(MAX_AGGRO);
    }

    /// Applies a status, or adds a stack and refreshes the duration if it is already there.
    pub(super) fn add_status(
        &mut self,
        target: Who,
        kind: StatusKind,
        source: EntityId,
        value_pct: u16,
        duration: u32,
        events: &mut Vec<DomainEvent>,
    ) {
        // The kind's row of the statuses file holds the stacks and the longest an application lasts.
        let row = self.status_rows[kind as usize];
        let duration = duration.min(row.ticks);
        let list = self.statuses_mut(target);
        let stacks = match list.iter_mut().find(|s| s.kind == kind) {
            Some(s) => {
                s.stacks = (s.stacks + 1).min(u16::from(row.stack_cap));
                if duration > s.remaining {
                    s.total = duration;
                }
                s.remaining = s.remaining.max(duration);
                s.source = source;
                s.value_pct = value_pct;
                s.stacks
            }
            None => {
                list.push(StatusState {
                    kind,
                    source,
                    remaining: duration,
                    total: duration,
                    stacks: 1,
                    value_pct,
                    dot: None,
                });
                1
            }
        };
        events.push(DomainEvent::StatusApplied {
            target: self.id_of(target),
            status: kind.id(),
            stacks,
            duration_ticks: duration,
            source: self.players.of_id(source).map(|i| self.players.id(i)),
        });
    }
}

impl State {
    /// Puts the `stun` status on an enemy for `ticks`. It does not stack: a stun
    /// on a stunned enemy keeps the longer of the two remainders.
    pub(super) fn add_stun(
        &mut self,
        target: Who,
        source: EntityId,
        ticks: u32,
        events: &mut Vec<DomainEvent>,
    ) {
        let list = self.statuses_mut(target);
        match list.iter_mut().find(|s| s.kind == StatusKind::Stun) {
            Some(s) => {
                if ticks > s.remaining {
                    s.total = ticks;
                }
                s.remaining = s.remaining.max(ticks);
                s.source = source;
            }
            None => list.push(StatusState {
                kind: StatusKind::Stun,
                source,
                remaining: ticks,
                total: ticks,
                stacks: 1,
                value_pct: 0,
                dot: None,
            }),
        }
        events.push(DomainEvent::StatusApplied {
            target: self.id_of(target),
            status: StatusKind::Stun.id(),
            stacks: 1,
            duration_ticks: ticks,
            source: self.players.of_id(source).map(|i| self.players.id(i)),
        });
    }
}

impl State {
    /// Applies a damage-over-time status of `kind`, or adds a stack to the one there,
    /// up to `max_stacks`: one status of a kind per entity, its stacks shared. Either way its
    /// duration starts again and `dot`, with the multipliers of its source fixed now, replaces
    /// what was there; but its tick timer runs on, so reapplying never puts a tick off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_dot(
        &mut self,
        target: Who,
        kind: StatusKind,
        source: EntityId,
        dot: DotState,
        duration: u32,
        max_stacks: u16,
        events: &mut Vec<DomainEvent>,
    ) {
        let target_id = self.id_of(target);
        let event_source = self.players.of_id(source).map(|i| self.players.id(i));
        self.add_dot_known(
            target,
            target_id,
            kind,
            source,
            event_source,
            dot,
            duration,
            max_stacks,
            events,
        );
    }

    /// `add_dot` for a caller that already holds `target`'s ID and the event's `source` (the
    /// present player's number `source` stands for, none when it is no present player): the same
    /// status and the same one `StatusApplied`, without the two lookups.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_dot_known(
        &mut self,
        target: Who,
        target_id: EntityId,
        kind: StatusKind,
        source: EntityId,
        event_source: Option<EntityId>,
        mut dot: DotState,
        duration: u32,
        max_stacks: u16,
        events: &mut Vec<DomainEvent>,
    ) {
        let list = self.statuses_mut(target);
        let stacks = match list.iter_mut().find(|s| s.kind == kind) {
            Some(s) => {
                if let Some(old) = s.dot {
                    dot.next_in = old.next_in;
                }
                s.stacks = s.stacks.saturating_add(1).min(max_stacks);
                s.remaining = duration;
                s.total = duration;
                s.source = source;
                s.dot = Some(dot);
                s.stacks
            }
            None => {
                list.push(StatusState {
                    kind,
                    source,
                    remaining: duration,
                    total: duration,
                    stacks: 1,
                    value_pct: 0,
                    dot: Some(dot),
                });
                1
            }
        };
        events.push(DomainEvent::StatusApplied {
            target: target_id,
            status: kind.id(),
            stacks,
            duration_ticks: duration,
            source: event_source,
        });
    }
}

/// What putting a content row on an entity came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Applied {
    /// The row stands on the target now (new, or refreshed).
    Put,
    /// A seventh row with six held: nothing was written (ADR-SIM-5 point 2).
    Dropped,
    /// The target cannot hold it: not in the row's targets, an ally, dead or not damageable.
    NotThere,
    /// The target is stunned, down, immune or already asleep (or the hard-control list refused the
    /// lull): nothing was written or counted.
    Refused,
    /// An elite, a boss part or the boss resisted a lull: it filled the stagger gauge instead.
    Resisted,
}

/// The length and the value a reaction's `status` effect gives a content row it applies, in place
/// of the row's own ticks and the applier's tune.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowTiming {
    pub ticks: u32,
    pub value_pct: Option<u32>,
}

/// Who put a content row on an entity and how hard the hit that did it was.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Applier {
    pub source: EntityId,
    /// The damage the hit dealt.
    pub power: u32,
}

impl State {
    /// The content slots of an enemy or the boss; none for anyone else (a player, a companion and
    /// a boss part hold none, the decoder refuses them).
    fn content_mut(
        &mut self,
        who: Who,
    ) -> Option<&mut crate::inline::InlineVec<ContentStatus, { crate::limits::MAX_CONTENT_SLOTS }>>
    {
        match who {
            Who::Enemy(i) => Some(&mut self.enemies[i].statuses.content),
            Who::Boss => self.boss.as_mut().map(|b| &mut b.statuses.content),
            Who::Player(_) | Who::Companion(_) | Who::BossPart(_) => None,
        }
    }

    /// The kind of foe a row's `targets` and a pulse's name `who` as: an elite, any other enemy,
    /// the boss. None for an ally and a boss part (a part's rows are the boss's).
    fn row_kind(&self, who: Who) -> Option<u8> {
        match who {
            Who::Enemy(i) if self.enemies[i].elite.is_some() => Some(ELITE),
            Who::Enemy(_) => Some(REGULAR),
            Who::Boss => Some(BOSS),
            Who::Player(_) | Who::Companion(_) | Who::BossPart(_) => None,
        }
    }

    /// Puts `stacks` stacks of the content row at table index `row` on `target` (a boss part's
    /// row goes on the boss), applied `by` a source with the hit's power (ADR-SIM-5 point 2, ADR-SIM-9
    /// point 3): the stacks rise to the cap, a refresh restarts the timer and takes the new source
    /// and power, at most six rows stand in the order applied and a seventh is dropped.
    pub(super) fn apply_content_row(
        &mut self,
        stage: &World,
        target: Who,
        row: u8,
        stacks: u8,
        by: Applier,
        events: &mut Vec<DomainEvent>,
    ) -> Applied {
        self.apply_content_row_for(stage, target, row, stacks, by, None, events)
    }

    /// `apply_content_row` with a `timing` (a reaction's `status` effect): the duration is the
    /// timing's ticks held to `1..=MAX_STATUS_TICKS` and the slot's `value_pct` is its value (0 for
    /// none), in place of the row's ticks and the applier's tune of them.
    #[allow(
        clippy::too_many_arguments,
        reason = "the old signature plus the timing"
    )]
    pub(super) fn apply_content_row_for(
        &mut self,
        stage: &World,
        target: Who,
        row: u8,
        stacks: u8,
        by: Applier,
        timing: Option<RowTiming>,
        events: &mut Vec<DomainEvent>,
    ) -> Applied {
        let Applier { source, power } = by;
        let Some(def) = stage.status_table.get(row) else {
            return Applied::NotThere;
        };
        let target = if matches!(target, Who::BossPart(_)) {
            Who::Boss
        } else {
            target
        };
        if !super::kills::damageable(self, target) || !self.is_alive(target) {
            return Applied::NotThere;
        }
        let Some(kind) = self.row_kind(target) else {
            return Applied::NotThere;
        };
        // A lull aimed at an elite, a boss part or the boss sleeps nothing: the value of
        // `stagger_values.sleep` goes into its stagger gauge instead (before the targets test: a
        // sleep row lists regular enemies alone).
        if def.control.is_some() && kind != REGULAR {
            if let Some(me) = self.players.of_id(source) {
                super::stun::fill(
                    stage,
                    self,
                    target,
                    me,
                    stage.tuning.stagger_sleep,
                    power,
                    events,
                );
            }
            return Applied::Resisted;
        }
        if def.targets & kind == 0 {
            return Applied::NotThere;
        }
        // The applier's own tune of this row (a style's `status_tune`), read now: the cap and the
        // length of this application.
        let tune = self
            .players
            .of_id(source)
            .and_then(|me| stage.status_of(self, me))
            .and_then(|g| g.tunes.iter().find(|t| t.row == row));
        // The mark row's cap is the applier's `mark_cap` unless a tune names one.
        let grant_cap = (stage.status_table.mark_row() == Some(row))
            .then(|| {
                let me = self.players.of_id(source)?;
                stage.mark_of(self, me).map(|g| g.cap)
            })
            .flatten();
        let cap = tune
            .and_then(|t| t.stack_cap)
            .or(grant_cap)
            .unwrap_or(def.stack_cap)
            .clamp(1, MAX_ROW_STACK_CAP);
        let ticks = tune
            .and_then(|t| t.ticks_pct)
            .map_or(u64::from(def.ticks), |pct| {
                u64::from(def.ticks) * u64::from(pct) / 100
            });
        let duration = match timing {
            Some(t) => t.ticks,
            None => u32::try_from(ticks).unwrap_or(u32::MAX),
        }
        .clamp(1, MAX_STATUS_TICKS);
        let value_pct = timing
            .and_then(|t| t.value_pct)
            .map_or(0, |v| u16::try_from(v).unwrap_or(u16::MAX));
        let sleeps = def.control.is_some();
        if let (true, Who::Enemy(i)) = (sleeps, target) {
            if super::stun::sleep_refused(stage, &self.enemies[i]) {
                return Applied::Refused;
            }
            if self.enemies[i].statuses.content.len() >= crate::limits::MAX_CONTENT_SLOTS {
                self.status_drops = self.status_drops.saturating_add(1);
                return Applied::Dropped;
            }
        }
        let duration = match (sleeps, target) {
            (true, Who::Enemy(i)) => {
                match super::stun::land_sleep(stage, &mut self.enemies[i], duration) {
                    Some(landed) => landed,
                    None => return Applied::Refused,
                }
            }
            _ => duration,
        };
        let first_pulse = def
            .pulse
            .map_or(0, |p| u16::try_from(p.every_ticks).unwrap_or(u16::MAX));
        let id = def.id.clone();
        let target_id = self.id_of(target);
        let event_source = self.players.of_id(source).map(|i| self.players.id(i));
        let Some(list) = self.content_mut(target) else {
            return Applied::NotThere;
        };
        let held = match list.iter_mut().find(|c| c.row == row) {
            Some(c) => {
                // A stack count above this cap (another player's higher tune) stays.
                c.stacks = c.stacks.max(c.stacks.saturating_add(stacks).min(cap));
                c.ticks_left = duration;
                c.total = duration;
                c.source = source;
                c.power = power;
                if timing.is_some() {
                    c.value_pct = value_pct;
                }
                c.stacks
            }
            None => {
                let stacks = stacks.clamp(1, cap);
                let fresh = ContentStatus {
                    row,
                    stacks,
                    variant: 0,
                    source,
                    ticks_left: duration,
                    total: duration,
                    value_pct,
                    next_pulse: first_pulse,
                    power,
                };
                if !list.try_push(fresh) {
                    // The seventh row: counted in the run's one shared drop counter, whoever
                    // applied it (a hit or a spread copy).
                    self.status_drops = self.status_drops.saturating_add(1);
                    return Applied::Dropped;
                }
                stacks
            }
        };
        if let (true, Who::Enemy(i)) = (sleeps, target) {
            super::stun::slept(stage, self, i, events);
        }
        events.push(DomainEvent::StatusApplied {
            target: target_id,
            status: id,
            stacks: u16::from(held),
            duration_ticks: duration,
            source: event_source,
        });
        Applied::Put
    }
}

/// The percent more damage `who` takes from statuses: the built-in `vulnerable`'s (value times
/// stacks) plus every content row on it whose `vulnerable_pct` the slot's source tunes on (flat,
/// not per stack; a boss part reads the boss's rows), the sum held to `MAX_BONUS_PCT`. A row that
/// no style tunes on is inert (ADR-SIM-9 point 3). `status_tune` is still dormant (a pack naming it
/// is refused), so only a world built without the pack check reaches a tuned read today.
pub(super) fn vulnerable_of(stage: &World, s: &State, who: Who) -> u32 {
    let base = status_pct(s.statuses(who), StatusKind::Vulnerable);
    if !stage.has_status_table {
        return base;
    }
    let content = match who {
        Who::Enemy(i) => &s.enemies[i].statuses.content,
        Who::Boss | Who::BossPart(_) => match &s.boss {
            Some(b) => &b.statuses.content,
            None => return base,
        },
        Who::Player(_) | Who::Companion(_) => return base,
    };
    let mut sum = base;
    for c in content.iter() {
        let Some(pct) = stage.status_table.get(c.row).and_then(|r| r.vulnerable_pct) else {
            continue;
        };
        if tuned_on(stage, s, c.source, c.row, |t| t.vulnerable_pct) {
            sum = sum.saturating_add(pct);
        }
    }
    sum.min(MAX_BONUS_PCT)
}

/// Whether the style of the player `source` names (a present player) tunes `row` with a flag on.
fn tuned_on(
    stage: &World,
    s: &State,
    source: EntityId,
    row: u8,
    flag: impl Fn(&crate::sim::world::StatusTuneGrant) -> bool,
) -> bool {
    s.players
        .of_id(source)
        .and_then(|me| stage.status_of(s, me))
        .is_some_and(|g| g.tunes.iter().any(|t| t.row == row && flag(t)))
}

/// The damage-over-time statuses tick, in step 6 before any hit lands: on the boss,
/// its unbroken parts, then the enemies in entity-ID order. Each counts down to its next tick,
/// and on it deals its damage a stack times its stacks, raised by the multipliers fixed when it
/// was last applied, then as a hit by its source of its type (`damage`): the target's
/// vulnerability, match-up and defence at the tick, no combo step's, so it gives no expertise,
/// fires no rune and applies no status. While the boss is invulnerable, the tick does it and
/// its parts no harm. Then its duration runs down, and at 0 it is gone. One that ends the
/// entity, or finds it already at 0 hit points (a broken part), goes with it.
pub(super) fn tick_dots(stage: &World, s: &mut State, events: &mut Vec<DomainEvent>) {
    // The death bursts queued by earlier ticks resolve first, oldest first.
    super::status_bursts::resolve_pending(stage, s, events);
    if s.boss.as_ref().is_some_and(|b| b.hp > 0) {
        tick_dots_of(stage, s, Who::Boss, events);
        let parts = s.boss.as_ref().map_or(0, |b| b.parts.len());
        for i in 0..parts {
            tick_dots_of(stage, s, Who::BossPart(i), events);
        }
    }
    for i in 0..s.enemies.len() {
        tick_dots_of(stage, s, Who::Enemy(i), events);
    }
}

fn tick_dots_of(stage: &World, s: &mut State, who: Who, events: &mut Vec<DomainEvent>) {
    tick_builtin_dots(stage, s, who, events);
    if stage.has_status_table {
        tick_pulses(stage, s, who, events);
    }
}

/// A content row's pulse (ADR-SIM-9 point 3): while the row stands its countdown runs, and at 0
/// it starts over; when the slot's source tunes the pulse on and the holder's kind is in the
/// pulse's targets it also hurts the holder for the row's `damage_pct` of the slot's power (at
/// least 1 while there is any), as the source's damage-over-time hit: vulnerability, match-up and
/// defence apply, no crit, no echo, no rune. An invulnerable boss absorbs it as it absorbs a dot.
fn tick_pulses(stage: &World, s: &mut State, who: Who, events: &mut Vec<DomainEvent>) {
    let absorbed = matches!(who, Who::Boss) && s.boss.as_ref().is_some_and(|b| b.invulnerable > 0);
    let Some(kind) = s.row_kind(who) else {
        return;
    };
    let mut i = 0;
    while s.is_alive(who) {
        let Some(c) = s.content_mut(who).and_then(|l| l.get(i).copied()) else {
            break;
        };
        i += 1;
        let Some(pulse) = stage.status_table.get(c.row).and_then(|r| r.pulse) else {
            continue;
        };
        let next = c.next_pulse.saturating_sub(1);
        let due = next == 0;
        let next = if due {
            u16::try_from(pulse.every_ticks.max(1)).unwrap_or(u16::MAX)
        } else {
            next
        };
        if let Some(list) = s.content_mut(who) {
            list[i - 1].next_pulse = next;
        }
        if !due
            || absorbed
            || pulse.targets & kind == 0
            || !tuned_on(stage, s, c.source, c.row, |t| t.pulse)
        {
            continue;
        }
        let base = u32::try_from(u64::from(c.power) * u64::from(pulse.damage_pct) / 100)
            .unwrap_or(u32::MAX);
        let shot = Shot {
            at: s.at(who),
            owner: c.source,
            friendly: true,
            damage: if c.power > 0 { base.max(1) } else { 0 },
            damage_type: None,
            breaks_charge: false,
            smash: None,
            combo: false,
            rune: None,
            chain: false,
            dot: true,
        };
        let me = super::hitter(s, c.source);
        super::damage(stage, s, me, shot, who, events);
    }
}

/// How the holder's list stands for the dot pass, from one look at it.
#[derive(PartialEq)]
enum DotsLook {
    /// No status holds a dot.
    None,
    /// Every dot only counts down this tick: its `next_in` and its `remaining` are both above 1.
    Quiet,
    /// A dot is due or ends this tick.
    Due,
}

fn look_at_dots(s: &State, who: Who) -> DotsLook {
    let mut any = false;
    for st in s.statuses(who).iter() {
        if let Some(dot) = st.dot {
            if dot.next_in <= 1 || st.remaining <= 1 {
                return DotsLook::Due;
            }
            any = true;
        }
    }
    if any { DotsLook::Quiet } else { DotsLook::None }
}

fn tick_builtin_dots(stage: &World, s: &mut State, who: Who, events: &mut Vec<DomainEvent>) {
    match look_at_dots(s, who) {
        DotsLook::None => return,
        // What the loop below does for such a list when the holder stands: no damage, no
        // removal, each dot one tick closer to its tick and its end, a status with no dot left
        // as it is. A dead holder takes the loop, which strips its dots.
        DotsLook::Quiet if s.is_alive(who) => {
            for st in s.statuses_mut(who).iter_mut() {
                if let Some(dot) = st.dot.as_mut() {
                    dot.next_in -= 1;
                    st.remaining -= 1;
                }
            }
            return;
        }
        DotsLook::Quiet | DotsLook::Due => {}
    }
    let absorbed = matches!(who, Who::Boss | Who::BossPart(_))
        && s.boss.as_ref().is_some_and(|b| b.invulnerable > 0);
    let mut i = 0;
    while i < s.statuses(who).len() && s.is_alive(who) {
        let st = s.statuses(who)[i];
        let Some(mut dot) = st.dot else {
            i += 1;
            continue;
        };
        dot.next_in = dot.next_in.saturating_sub(1);
        let due = dot.next_in == 0;
        if due {
            dot.next_in = dot.interval.max(1);
        }
        let remaining = st.remaining.saturating_sub(1);
        let list = s.statuses_mut(who);
        list[i].dot = Some(dot);
        list[i].remaining = remaining;
        if due && !absorbed {
            let base = dot.damage.saturating_mul(u32::from(st.stacks));
            let shot = Shot {
                at: s.at(who),
                owner: st.source,
                friendly: true,
                damage: scale_damage(
                    base,
                    dot.atk_up_pct,
                    dot.type_bonus_pct,
                    0,
                    0,
                    0,
                    stage.tuning.defence_k,
                ),
                damage_type: dot.damage_type,
                breaks_charge: false,
                smash: None,
                combo: false,
                rune: Rune::of_dot(st.kind),
                chain: false,
                dot: true,
            };
            // The player who applied the stack last (`StatusState.source`); a source that is no
            // present player is the run's first.
            let me = super::hitter(s, st.source);
            super::damage(stage, s, me, shot, who, events);
        }
        if remaining == 0 {
            s.statuses_mut(who).remove(i);
        } else {
            i += 1;
        }
    }
    if !s.is_alive(who) {
        s.statuses_mut(who).retain(|st| st.dot.is_none());
    }
}

/// Enemies are in ascending entity-ID order, which `State::find` relies on: spawns and summons
/// push new IDs at the end, and removal keeps the order. Checked after every tick in debug builds.
pub(super) fn enemies_in_id_order(s: &State) -> bool {
    s.enemies.windows(2).all(|w| w[0].id < w[1].id)
}

/// The percent that the statuses of `kind` add up to (value times stacks), within its cap.
pub(super) fn status_pct(statuses: &[StatusState], kind: StatusKind) -> u32 {
    let sum: u32 = statuses
        .iter()
        .filter(|s| s.kind == kind)
        .map(|s| u32::from(s.value_pct) * u32::from(s.stacks))
        .sum();
    sum.min(if kind == StatusKind::Slow {
        MAX_SLOW_PCT
    } else {
        MAX_BONUS_PCT
    })
}

/// Percent of its speed an entity keeps, after slowing.
pub(super) fn speed_pct(statuses: &[StatusState]) -> i64 {
    100 - i64::from(status_pct(statuses, StatusKind::Slow))
}

/// `base` damage, raised by the attacker's atk-up and type bonus and by the target's
/// vulnerability (percent each), changed by the hit's match-up (`match_up_pct`, -100 to 100),
/// then reduced to `K / (K + defence)` of it, in that order, truncating
/// toward zero at each step in 64 bits. A hit with any damage at all does at least 1. `defence_k`
/// is `K`: a defence of `K` halves a hit (`rules.json`'s `defence_k`, 100 at the design
/// values, scaled with the damage and the defences so a defence keeps its share).
pub(super) fn scale_damage(
    base: u32,
    atk_up_pct: u32,
    type_bonus_pct: u32,
    vulnerable_pct: u32,
    match_up_pct: i64,
    defence: u32,
    defence_k: u64,
) -> u32 {
    // Callers hold atk-up and vulnerability to `MAX_BONUS_PCT` and the type bonus to
    // `MAX_TYPE_BONUS_PCT`; the clamp keeps 64 bits enough whatever reaches here.
    let type_bonus = u64::from(type_bonus_pct.min(MAX_TYPE_BONUS_PCT));
    let raised = u64::from(base) * u64::from(100 + atk_up_pct) / 100 * (100 + type_bonus) / 100
        * u64::from(100 + vulnerable_pct)
        / 100;
    // The table holds the percent to -100 and 100 (`MAX_MATCH_UP_PCT`); the clamp keeps the
    // factor from 0 to 200 whatever reaches here.
    let factor = (100 + match_up_pct.clamp(-100, 100)).unsigned_abs();
    let scaled = raised * factor / 100 * defence_k / (defence_k + u64::from(defence));
    u32::try_from(scaled)
        .unwrap_or(u32::MAX)
        .max(u32::from(base > 0))
}

/// What the per-tick status step reads of the rules for an enemy's flinch and hard controls.
#[derive(Clone, Copy)]
pub(super) struct ControlTick {
    /// The ticks of immunity a flinch's end starts.
    pub flinch_immune_ticks: u16,
    /// Whether a hard-control list is named: a stun's end then starts no immunity of its own.
    pub own_immunity: bool,
}

impl ControlTick {
    pub(super) fn of(tuning: &super::world::Tuning) -> ControlTick {
        ControlTick {
            flinch_immune_ticks: tuning.flinch_immune_ticks,
            own_immunity: tuning.control_repeat_len > 0,
        }
    }
}

/// Statuses run out and aggro fades, once per tick. Damage-over-time statuses run out as they
/// tick instead (`tick_dots`); whether there is one on anyone is returned, so a tick without
/// one skips that pass.
pub(super) fn tick_statuses_and_aggro(
    s: &mut State,
    aggro_decay: u32,
    control: ControlTick,
    events: &mut Vec<DomainEvent>,
) -> bool {
    fn age(list: &mut Builtins) -> bool {
        let mut dots = false;
        for st in list.iter_mut() {
            if st.dot.is_some() {
                dots = true;
            } else {
                st.remaining = st.remaining.saturating_sub(1);
            }
        }
        list.retain(|st| st.dot.is_some() || st.remaining > 0);
        dots
    }
    /// The content rows: one tick off each, the spent ones removed and the rest closing up in
    /// order. True while one lives, so the dots pass runs for its pulse.
    fn age_content(
        list: &mut crate::inline::InlineVec<ContentStatus, { crate::limits::MAX_CONTENT_SLOTS }>,
    ) -> bool {
        if list.is_empty() {
            return false;
        }
        list.retain_mut(|c| {
            c.ticks_left = c.ticks_left.saturating_sub(1);
            c.ticks_left > 0
        });
        !list.is_empty()
    }
    // Every present player ages, up or not: a downed player's clocks run.
    let mut dots = false;
    for me in s.players.indices() {
        dots |= age(&mut s.players[me].statuses);
        s.players[me].aggro = s.players[me].aggro.saturating_sub(aggro_decay);
    }
    if let Some(b) = &mut s.boss {
        dots |= age(&mut b.statuses);
        dots |= age_content(&mut b.statuses.content);
        for part in &mut b.parts {
            dots |= age(&mut part.statuses);
        }
    }
    for c in &mut s.companions {
        dots |= age(&mut c.statuses);
        c.aggro = c.aggro.saturating_sub(aggro_decay);
    }
    // An enemy's immunity counts down, and a stun that runs out starts it.
    // With a hard-control list named the immunity is the list's (`stun::apply`), not this one.
    let immune = (!control.own_immunity).then_some(s.stun.immune_ticks);
    for e in &mut s.enemies {
        e.stun_immune = e.stun_immune.saturating_sub(1);
        let stunned = super::stun::stunned(&e.statuses);
        dots |= age(&mut e.statuses);
        dots |= age_content(&mut e.statuses.content);
        if stunned && !super::stun::stunned(&e.statuses) {
            if let Some(ticks) = immune {
                e.stun_immune = ticks;
            }
            events.push(DomainEvent::StunEnded { target: e.id });
        }
        // Flinch and hard-control counters, all zero (and so skipped) until a rule writes them.
        // `hard_controls` is never set without `hard_control_reset`, so three reads tell whether
        // anything counts down.
        let c = &mut e.control;
        if c.flinch | c.flinch_immune | c.hard_control_reset != 0 {
            c.flinch_immune = c.flinch_immune.saturating_sub(1);
            if c.flinch > 0 {
                c.flinch -= 1;
                if c.flinch == 0 {
                    c.flinch_immune = control.flinch_immune_ticks;
                    events.push(DomainEvent::FlinchEnded { target: e.id });
                }
            }
            if c.hard_control_reset > 0 {
                c.hard_control_reset -= 1;
                if c.hard_control_reset == 0 {
                    c.hard_controls = 0;
                }
            }
        }
    }
    // A queued death burst makes the dots pass run, so `tick_dots` resolves it.
    dots || !s.status_bursts.is_empty()
}

#[cfg(test)]
mod tests {
    use crate::rewards::MAX_TYPE_BONUS_PCT;

    /// `K` of the bundled `rules.json`: 100 x `DAMAGE_SCALE`.
    const K: u64 = 10_000;

    fn scale_damage(
        base: u32,
        atk_up_pct: u32,
        type_bonus_pct: u32,
        vulnerable_pct: u32,
        match_up_pct: i64,
        defence: u32,
    ) -> u32 {
        super::scale_damage(
            base,
            atk_up_pct,
            type_bonus_pct,
            vulnerable_pct,
            match_up_pct,
            defence,
            K,
        )
    }

    #[test]
    fn the_defence_k_bound_keeps_the_64_bit_steps_from_overflowing() {
        // `rules.json` bounds `defence_k` to 1,000,000; the widest hit the clamps let through
        // would panic here (overflow checks are on) if a step passed 64 bits.
        let dealt = super::scale_damage(
            u32::MAX,
            super::MAX_BONUS_PCT,
            MAX_TYPE_BONUS_PCT,
            super::MAX_BONUS_PCT,
            100,
            u32::MAX,
            1_000_000,
        );
        assert!(dealt > 0);
        assert_eq!(
            super::scale_damage(10, 0, 0, 0, 0, 1_000_000, 1_000_000),
            5,
            "a defence of K halves a hit, whatever K is"
        );
    }

    #[test]
    fn a_match_up_scales_after_vulnerability_and_before_defence() {
        assert_eq!(scale_damage(10, 0, 0, 0, 20, 0), 12);
        assert_eq!(scale_damage(10, 0, 0, 0, -20, 0), 8);
        // A defence of K halves the hit (K = 10,000 after the scale).
        assert_eq!(scale_damage(10, 0, 0, 50, 20, 10_000), 9);
        assert_eq!(scale_damage(10, 0, 0, 0, 0, 0), 10);
    }

    #[test]
    fn damage_saturates_and_never_falls_below_1() {
        // Every multiplier at its cap, weak at the table's cap: saturated to 32 bits.
        assert_eq!(scale_damage(u32::MAX, 1000, 0, 1000, 100, 0), u32::MAX);
        // A match-up past the table's cap is held to it.
        assert_eq!(scale_damage(10, 0, 0, 0, i64::MAX, 0), 20);
        assert_eq!(scale_damage(10, 0, 0, 0, i64::MIN, 0), 1);
        assert_eq!(scale_damage(10, 0, 0, 0, -100, 0), 1);
        assert_eq!(scale_damage(0, 0, 0, 0, 100, 0), 0);
        // The type bonus at its cap and past it, with everything else at its cap too.
        assert_eq!(scale_damage(u32::MAX, 1000, 1000, 1000, 100, 0), u32::MAX);
        assert_eq!(scale_damage(10, 0, u32::MAX, 0, 0, 0), 110);
    }

    #[test]
    fn a_percentage_of_a_scaled_hit_is_not_rounded_away() {
        // At the design values +5% of 10 is 10 (10.5 cut), and +25% of 1 is 1; at the
        // scaled values the same percentages are whole numbers.
        assert_eq!(scale_damage(10, 5, 0, 0, 0, 0), 10);
        assert_eq!(scale_damage(1_000, 5, 0, 0, 0, 0), 1_050);
        assert_eq!(scale_damage(1, 25, 0, 0, 0, 0), 1);
        assert_eq!(scale_damage(100, 25, 0, 0, 0, 0), 125);
    }

    #[test]
    fn a_type_bonus_raises_with_the_atk_up_and_multiplies_with_the_match_up() {
        // An example: Pyro +50 against a target strong against Pyro, 1.5 × 0.8.
        assert_eq!(scale_damage(100, 0, 50, 0, -20, 0), 120);
        // After the atk-up, truncated at each step: 7 × 1.5 = 10, × 1.5 = 15.
        assert_eq!(scale_damage(7, 50, 50, 0, 0, 0), 15);
        assert_eq!(scale_damage(10, 0, 0, 0, 0, 0), 10);
    }

    #[test]
    fn the_largest_hit_the_bounds_allow_stays_below_the_32_bit_limit() {
        // The damage scale makes the 32-bit limit 100 times nearer, so
        // the largest base damage the validator allows, with the atk-up, the type bonus and the
        // vulnerability at their caps and the match-up at its cap, is held below it: that hit
        // is dealt whole, not saturated.
        use crate::validate::limits::MAX_DAMAGE;
        assert_eq!(MAX_DAMAGE, 1_000_000, "10,000 at the design values, x100");
        let hit = scale_damage(
            MAX_DAMAGE,
            super::MAX_BONUS_PCT,
            MAX_TYPE_BONUS_PCT,
            super::MAX_BONUS_PCT,
            100,
            0,
        );
        let exact = u64::from(MAX_DAMAGE) * 11 * 11 * 11 * 2;
        assert_eq!(u64::from(hit), exact);
        assert!(exact < u64::from(u32::MAX), "{exact} of {}", u32::MAX);
        // The same hit twice over would saturate: the margin is under a factor of 2.
        assert!(exact * 2 > u64::from(u32::MAX));
    }
}
