//! The weapon gauge, spirit and the giant trigger of the player's tick.

use super::{TRIGGER_RING_SLOT, last_press_smash};
use crate::event::DomainEvent;
use crate::expertise::Gauge;
use crate::id::EntityId;
use crate::limits::STEP_FLAG_OUTER_PAID;
use crate::sim::state::{PlayerCombat, PlayerIdx, PlayerState, State};
use crate::sim::{World, attacks, levels};

/// What a friendly combo swing of one tick did, as the gauge reads it.
#[derive(Clone, Copy)]
pub(in crate::sim) struct Hits {
    /// The enemies the swing's hit boxes hit this tick, rehits included.
    pub n: u32,
    /// The on-hit runes that fired from this tick's combo hits.
    pub fired: u32,
    /// An enemy beyond half of the step's reach was hit this tick and the step's outer-half
    /// bonus is not yet paid.
    pub outer: bool,
    /// The swing is the full-gauge attack, which never fills.
    pub full_attack: bool,
}

/// A friendly combo swing of player `owner`'s hit enemies this tick: a normal (A) step fills the
/// weapon gauge its style grants (`normal_fill`: `per_step`, the outer-half bonus, `per_hit`,
/// `per_rune`), a smash step by `smash_fill` (`per_smash_hit` to `smash_cap`). A downed player,
/// the full-gauge attack and a style without a gauge fill nothing.
pub(in crate::sim) fn gauge_from_hits(
    stage: &World,
    s: &mut State,
    owner: EntityId,
    hits: Hits,
    events: &mut Vec<DomainEvent>,
) {
    let Some(me) = s.players.of_id(owner) else {
        return;
    };
    let p = &s.players[me];
    if hits.n == 0 || !p.is_up() {
        return;
    }
    let Some(g) = stage.gauge_of(s, me) else {
        return;
    };
    let added = if last_press_smash(&p.combo) {
        smash_fill(g, p, hits)
    } else {
        normal_fill(g, &mut s.players[me].combat, hits)
    };
    if added == 0 {
        return;
    }
    // The step's cap measures the hits' own fill; the spirit scales what lands on the bar.
    s.players[me].combat.gauge_step_fill += added;
    let room = g.max.saturating_sub(s.players[me].combat.weapon_gauge);
    let landed = scaled(stage, s, me, added).min(room);
    if landed == 0 {
        return;
    }
    s.players[me].combat.weapon_gauge += landed;
    gauge_filled(events, stage, s, me, landed);
}

/// A ram pulse of `me`'s ride damaged `foes` foes: the weapon gauge gains `per_ram_hit` for each,
/// at most `ram_cap` of them, held to `max` (a `GaugeFilled` with what was added). The pulse is no
/// step, so the step's own fill and caps are not read or changed. Nothing for no foe, a style with
/// no gauge or no `per_ram_hit`, or a full gauge.
pub(in crate::sim) fn ram_fill(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    foes: u32,
    events: &mut Vec<DomainEvent>,
) {
    let Some(g) = stage.gauge_of(s, me) else {
        return;
    };
    let room = g.max.saturating_sub(s.players[me].combat.weapon_gauge);
    let want = u64::from(foes.min(g.ram_cap)) * u64::from(g.per_ram_hit);
    let base = u32::try_from(want.min(u64::from(room))).unwrap_or(room);
    let added = scaled(stage, s, me, base).min(room);
    if added == 0 {
        return;
    }
    s.players[me].combat.weapon_gauge += added;
    gauge_filled(events, stage, s, me, added);
}

/// `added`, a fill the gauge kind makes on its own, at the spirit level `me` holds: `gauge_fill_pct`
/// percent of it, floored (no minimum: a fill that scales to 0 adds nothing). The caller scales
/// after the source's own caps and holds the result to the bar's room. The cull's and counter's
/// percent-of-the-bar fills and `sweep_refund` never come here. One bool read without a spirit.
pub(in crate::sim) fn scaled(stage: &World, s: &State, me: PlayerIdx, added: u32) -> u32 {
    if !stage.has_spirit {
        return added;
    }
    let level = s.players[me].combat.spirit_level;
    let pct = stage
        .spirit_of(s, me)
        .and_then(|g| g.fx(level))
        .map_or(0, |fx| fx.gauge_fill_pct);
    if pct == 0 || pct == 100 {
        return added;
    }
    u32::try_from(u64::from(added) * u64::from(pct) / 100).unwrap_or(u32::MAX)
}

/// A reaction `react` counted for `me`'s hit: the weapon gauge gains the style gauge's
/// `per_reaction`, held to the bar's room (a `GaugeFilled` with what was added). It is no step
/// fill: it ignores `step_cap` and adds nothing to `gauge_step_fill`. Nothing for a downed owner,
/// a style with no gauge or no `per_reaction`, a full bar, or while the owner's full-gauge
/// attack runs (as the smash fill never fills). Cold, like every gauge event.
#[cold]
#[inline(never)]
pub(in crate::sim) fn reaction_fill(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    if !s.players[me].is_up() {
        return;
    }
    let Some(g) = stage.gauge_of(s, me) else {
        return;
    };
    let (max, per_reaction) = (g.max, g.per_reaction);
    if per_reaction == 0
        || s.runs
            .iter()
            .any(|r| crate::sim::hit_boxes::is_full_gauge_run(stage, s, me, r))
    {
        return;
    }
    let room = max.saturating_sub(s.players[me].combat.weapon_gauge);
    let added = scaled(stage, s, me, per_reaction.min(room)).min(room);
    if added > 0 {
        s.players[me].combat.weapon_gauge += added;
        gauge_filled(events, stage, s, me, added);
    }
}

/// What a normal step's hits add this tick, inside the step's cap and the gauge's `max`.
fn normal_fill(g: &Gauge, c: &mut PlayerCombat, hits: Hits) -> u32 {
    let (fill, have) = (c.gauge_step_fill, c.weapon_gauge);
    let room = g
        .step_cap
        .saturating_sub(fill)
        .min(g.max.saturating_sub(have));
    if room == 0 {
        return 0;
    }
    let mut first = if fill == 0 { g.per_step } else { 0 };
    // The outer-half bonus, once to a step: the flag records that the step's chance is spent,
    // whether or not the cap clips what it adds.
    if hits.outer && c.step_flags & STEP_FLAG_OUTER_PAID == 0 {
        first += outer_bonus(g);
        c.step_flags |= STEP_FLAG_OUTER_PAID;
    }
    let want = u64::from(first) + u64::from(hits.n) * u64::from(g.per_hit);
    // The order of a tick's fills: `per_step`, then `per_hit` for each, then `per_rune` for each
    // rune that fired, each clipped to what room is left.
    let want = want.min(u64::from(room));
    let runes = (u64::from(hits.fired) * u64::from(g.per_rune)).min(u64::from(room) - want);
    u32::try_from(want + runes).unwrap_or(room)
}

/// `outer_half_pct` percent of `per_step`, floored (as the damage fill floors).
fn outer_bonus(g: &Gauge) -> u32 {
    u32::try_from(u64::from(g.per_step) * u64::from(g.outer_half_pct) / 100).unwrap_or(u32::MAX)
}

/// What a smash step's hits add this tick: `per_smash_hit` for each enemy hit, up to `smash_cap`
/// for the step (the "wave": one smash step, whose fill is `gauge_step_fill`, zeroed where the
/// step starts) and the gauge's `max`. The step's cap does not apply to a smash and `smash_cap`
/// does not apply to a normal step. The full-gauge attack never fills.
fn smash_fill(g: &Gauge, p: &PlayerState, hits: Hits) -> u32 {
    if hits.full_attack {
        return 0;
    }
    let room = g
        .smash_cap
        .saturating_sub(p.combat.gauge_step_fill)
        .min(g.max.saturating_sub(p.combat.weapon_gauge));
    let want = u64::from(hits.n) * u64::from(g.per_smash_hit);
    u32::try_from(want.min(u64::from(room))).unwrap_or(room)
}

/// The weapon gauge of `me` gained `added`; the event holds the value after and whether it is
/// full, both read from the state. Cold: the benched packs name no gauge, so the callers gain
/// one call on a branch no bench takes.
#[cold]
#[inline(never)]
pub(super) fn gauge_filled(
    events: &mut Vec<DomainEvent>,
    stage: &World,
    s: &State,
    me: PlayerIdx,
    added: u32,
) {
    let value = s.players[me].combat.weapon_gauge;
    let max = stage.gauge_of(s, me).map_or(0, |g| g.max);
    events.push(DomainEvent::GaugeFilled {
        player: me,
        amount: added,
        value,
        full: value >= max,
        style: stage.style_of(s, me).cloned(),
    });
}

/// The full-gauge smash of `me` spent `amount`. Cold, as `gauge_filled`.
#[cold]
#[inline(never)]
fn gauge_spent(
    events: &mut Vec<DomainEvent>,
    stage: &World,
    s: &State,
    me: PlayerIdx,
    amount: u32,
) {
    events.push(DomainEvent::GaugeSpent {
        player: me,
        amount,
        style: stage.style_of(s, me).cloned(),
    });
}

/// Player `me` lost `lost` hit points to a hit: the gauge gains `max * lost * pct / (max_hp *
/// 100)`, to `max` at most, when the player is still up. The step cap does not hold it.
pub(in crate::sim) fn gauge_from_damage(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    lost: u32,
    events: &mut Vec<DomainEvent>,
) {
    let p = &s.players[me];
    if lost == 0 || !p.is_up() {
        return;
    }
    let Some(g) = stage.gauge_of(s, me) else {
        return;
    };
    if g.from_damage_pct == 0 {
        return;
    }
    let share = u64::from(g.max) * u64::from(lost) * u64::from(g.from_damage_pct)
        / (u64::from(p.max_hp.max(1)) * 100);
    let room = g.max.saturating_sub(p.combat.weapon_gauge);
    let base = u32::try_from(share.min(u64::from(room))).unwrap_or(room);
    let added = scaled(stage, s, me, base).min(room);
    s.players[me].combat.weapon_gauge += added;
    if added > 0 {
        gauge_filled(events, stage, s, me, added);
    }
}

/// Whether player `me`'s weapon gauge is full. The kinds that read the gauge go through it.
pub(in crate::sim) fn gauge_full(stage: &World, s: &State, me: PlayerIdx) -> bool {
    stage
        .gauge_of(s, me)
        .is_some_and(|g| s.players[me].combat.weapon_gauge >= g.max)
}

/// The spirit level of `me` rose to `level`. Cold, as `gauge_filled`.
#[cold]
#[inline(never)]
fn spirit_raised(events: &mut Vec<DomainEvent>, me: PlayerIdx, level: u8) {
    events.push(DomainEvent::SpiritRaised { player: me, level });
}

/// The spirit level of `me` fell to `level`. Cold, as `gauge_filled`.
#[cold]
#[inline(never)]
fn spirit_fell(events: &mut Vec<DomainEvent>, me: PlayerIdx, level: u8) {
    events.push(DomainEvent::SpiritFell { player: me, level });
}

/// The full-gauge smash of `me` raises its spirit level by the style's `raise_per_smash` (one when
/// it names none), to its style's top, and restarts the countdown; the event says the level
/// reached, only when the level changed (ADR-SIM-9).
fn spirit_raise(stage: &World, s: &mut State, me: PlayerIdx, events: &mut Vec<DomainEvent>) {
    let Some(g) = stage.spirit_of(s, me) else {
        return;
    };
    let (top, decay, raise) = (
        u8::try_from(g.levels.len()).unwrap_or(u8::MAX),
        g.decay_ticks,
        g.raise_per_smash,
    );
    let c = &mut s.players[me].combat;
    let level = c.spirit_level.saturating_add(raise).min(top);
    let changed = level != c.spirit_level;
    c.spirit_level = level;
    c.spirit_decay = decay;
    if changed {
        spirit_raised(events, me, level);
    }
}

/// A smash step restarts the countdown of a player holding a level.
pub(super) fn spirit_restart(stage: &World, s: &mut State, me: PlayerIdx) {
    if s.players[me].combat.spirit_level == 0 {
        return;
    }
    if let Some(g) = stage.spirit_of(s, me) {
        s.players[me].combat.spirit_decay = g.decay_ticks;
    }
}

/// `me`'s full-gauge smash started its giant trigger: it runs the grant's ticks from now (a second
/// one while it runs starts the count again) (ADR-SIM-9).
pub(super) fn trigger_start(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    let Some(g) = stage.trigger_of(s, me) else {
        return;
    };
    s.players[me].combat.giant_trigger = g.ticks;
    s.players[me].combat.harvest_extended = 0;
    trigger_started(events, me, g.ticks);
}

/// Whether `me`'s giant trigger is started by `source`.
pub(super) fn trigger_starts_from(
    stage: &World,
    s: &State,
    me: PlayerIdx,
    source: crate::expertise::TriggerStart,
) -> bool {
    stage.trigger_of(s, me).is_some_and(|g| g.start == source)
}

/// One tick of the giant trigger: it ends on the tick it reaches 0, and a trigger that names
/// `end_ring` then plays its ring.
pub(super) fn trigger_tick(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    let c = &mut s.players[me].combat;
    if c.giant_trigger == 0 {
        return;
    }
    c.giant_trigger -= 1;
    if c.giant_trigger == 0 {
        c.harvest_extended = 0;
        trigger_ended(events, me);
        trigger_ring(stage, s, me, events);
    }
}

/// The end ring: the first ring of the style's full-gauge smash, once, in `TRIGGER_RING_SLOT`,
/// scaled by `me`'s range as the smash is. Free: no gauge, no wind-up, no combo slot, no
/// trigger. Only for a player who is up; a down ends the trigger through `trigger_end`, which
/// plays nothing. Nothing happens if the style has no ring or the slot is busy.
fn trigger_ring(stage: &World, s: &mut State, me: PlayerIdx, events: &mut Vec<DomainEvent>) {
    if !s.players[me].is_up() {
        return;
    }
    let Some(ring) = stage.ring_of(s, me) else {
        return;
    };
    let strike = attacks::Strike {
        bonus_pct: 0,
        speed_pct: 0,
        range_pct: levels::range_pct(s, me),
        smash: None,
        damage_pct: None,
    };
    let facing = s.players[me].facing;
    let damage = levels::attack(s, me, stage.player.atk);
    attacks::start_player(
        stage,
        s,
        me,
        TRIGGER_RING_SLOT,
        facing,
        ring,
        damage,
        strike,
        events,
    );
}

/// A down ends the giant trigger at once.
pub(super) fn trigger_end(s: &mut State, me: PlayerIdx, events: &mut Vec<DomainEvent>) {
    let c = &mut s.players[me].combat;
    if c.giant_trigger > 0 {
        c.giant_trigger = 0;
        c.harvest_extended = 0;
        trigger_ended(events, me);
    }
}

/// The factor, in percent, on a soul's heal: the running giant trigger's `soul_heal_pct`, 100
/// while no trigger runs or it names none. Cold: only a soul asks.
#[cold]
#[inline(never)]
pub(in crate::sim) fn trigger_soul_pct(stage: &World, s: &State, me: PlayerIdx) -> u64 {
    if stage.has_trigger && s.players[me].combat.giant_trigger > 0 {
        stage
            .trigger_of(s, me)
            .map_or(100, |g| u64::from(g.soul_heal_pct))
    } else {
        100
    }
}

/// The attack speed percent `me`'s running giant trigger adds: 0 while no trigger runs or it names
/// none.
pub(super) fn trigger_speed_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if stage.has_trigger && s.players[me].combat.giant_trigger > 0 {
        stage.trigger_of(s, me).map_or(0, |g| g.speed_pct)
    } else {
        0
    }
}

/// One soul lengthens `me`'s running giant trigger by the grant's `harvest_extend` ticks: at most
/// what is left of `max_ticks` in all since the state last started (a restart starts the budget
/// again), and never past `MAX_TRIGGER_TICKS`. Nothing while no trigger
/// runs or it names none. Cold: only a soul calls it.
#[cold]
#[inline(never)]
pub(in crate::sim) fn trigger_extend(stage: &World, s: &mut State, me: PlayerIdx) {
    if !stage.has_trigger || s.players[me].combat.giant_trigger == 0 {
        return;
    }
    let Some((ticks, max_ticks)) = stage.trigger_of(s, me).and_then(|g| g.harvest_extend) else {
        return;
    };
    let c = &mut s.players[me].combat;
    let add = ticks
        .min(max_ticks.saturating_sub(c.harvest_extended))
        .min(crate::limits::MAX_TRIGGER_TICKS.saturating_sub(c.giant_trigger));
    c.giant_trigger += add;
    c.harvest_extended += add;
}

/// Whether `me`'s giant trigger runs and names super armour: the one more condition of
/// `super_armour`.
pub(super) fn trigger_armoured(stage: &World, s: &State, me: PlayerIdx) -> bool {
    stage.has_trigger
        && s.players[me].combat.giant_trigger > 0
        && stage.trigger_of(s, me).is_some_and(|g| g.super_armour)
}

/// The movement percent `me`'s running giant trigger gives a held hold: 0 while no trigger runs
/// or it names no `hold_move_pct`.
pub(super) fn trigger_hold_pct(stage: &World, s: &State, me: PlayerIdx) -> i64 {
    if stage.has_trigger && s.players[me].combat.giant_trigger > 0 {
        stage
            .trigger_of(s, me)
            .map_or(0, |g| i64::from(g.hold_move_pct))
    } else {
        0
    }
}

/// `me`'s giant trigger started, running `ticks`. Cold: a run with no trigger never calls it.
#[cold]
#[inline(never)]
fn trigger_started(events: &mut Vec<DomainEvent>, me: PlayerIdx, ticks: u16) {
    events.push(DomainEvent::TriggerStarted {
        player: me,
        ticks: u32::from(ticks),
    });
}

/// `me`'s giant trigger ended. Cold, as `trigger_started`.
#[cold]
#[inline(never)]
fn trigger_ended(events: &mut Vec<DomainEvent>, me: PlayerIdx) {
    events.push(DomainEvent::TriggerEnded { player: me });
}

/// One tick of the countdown: at 0 the level drops by one and, while above 0, counts again.
pub(super) fn spirit_tick(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    if s.players[me].combat.spirit_decay == 0 {
        return;
    }
    let again = stage.spirit_of(s, me).map_or(0, |g| g.decay_ticks);
    let c = &mut s.players[me].combat;
    c.spirit_decay -= 1;
    if c.spirit_decay > 0 {
        return;
    }
    c.spirit_level = c.spirit_level.saturating_sub(1);
    let level = c.spirit_level;
    if level > 0 {
        c.spirit_decay = again;
    }
    spirit_fell(events, me, level);
}

/// The spirit level of `me`, 0 when its style has none: the kinds that read the level go
/// through it.
#[allow(dead_code)] // read by the kinds that build on the level, not yet built
pub(in crate::sim) fn spirit_level_of(stage: &World, s: &State, me: PlayerIdx) -> u8 {
    if stage.spirit_of(s, me).is_some() {
        s.players[me].combat.spirit_level
    } else {
        0
    }
}

/// The extra bleed stacks a smash hit of `me` adds at its level.
pub(in crate::sim) fn spirit_bleed_stacks(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if !stage.has_spirit {
        return 0;
    }
    let level = s.players[me].combat.spirit_level;
    stage
        .spirit_of(s, me)
        .and_then(|g| g.fx(level))
        .map_or(0, |fx| fx.bleed_stacks)
}

/// Whether a stored release at a full gauge plays the full-gauge soundwave too: the style's
/// stored finisher names `with_full_gauge` (the pack check gives such a style a gauge). Cold: the
/// caller has checked the gauge is full.
#[inline(never)]
pub(super) fn joins_full_gauge(stage: &World, s: &State, me: PlayerIdx) -> bool {
    stage.has_stored && stage.stored_of(s, me).is_some_and(|g| g.with_full_gauge)
}

/// A B step taken at a full gauge: spends it and plays the style's full-gauge attack in `slot`
/// in place of the step's own, which starts no charge and no hold (a stored release plays it in
/// the side slot and goes on to its stored smash). True when it played. The one place a kind
/// that reacts to a spent gauge adds its line.
pub(super) fn spend_gauge(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    aim: bool,
    slot: u8,
    events: &mut Vec<DomainEvent>,
) -> bool {
    if !gauge_full(stage, s, me) {
        return false;
    }
    let Some(crate::expertise::Gauge {
        spend: crate::expertise::GaugeSpend::FullSmash { attack },
        ..
    }) = stage.gauge_of(s, me)
    else {
        return false;
    };
    let spent = s.players[me].combat.weapon_gauge;
    s.players[me].combat.weapon_gauge = 0;
    s.players[me].combat.restart_step();
    // The full-gauge attack is a step on or off the beat too, stamped after the wipe above.
    if stage.has_beat {
        super::stamp_beat(stage, s, me);
    }
    let c = &mut s.players[me];
    // No hold begins after it (`begins_hold`).
    c.combo.released = true;
    gauge_spent(events, stage, s, me, spent);
    if stage.has_spirit {
        // The raise is at the press, so the smash's own hits carry the new level.
        spirit_raise(stage, s, me, events);
    }
    super::chain::strike_in(stage, s, me, slot, attack, 0, aim, events);
    if stage.has_trigger
        && trigger_starts_from(stage, s, me, crate::expertise::TriggerStart::FullGauge)
    {
        // After the slam's own attack began: the first slam carries none of the state's range or
        // damage (a restart's, made while it runs, does: `strike` reads the field).
        trigger_start(stage, s, me, events);
    }
    true
}

/// A smash step's first landed hit, with the weapon gauge below full: every whole segment the
/// gauge holds (`floor(gauge * segments / max)`, never the whole bar) is spent as one burst round
/// `at`, the impact. The spend is `ceil(owed * max / segments)`, so it is never more than the gauge
/// and always leaves less than one segment; `GaugeSpent` says the amount. The caller has checked
/// the player, the swing and the step's bit; this sets the bit whether or not anything is spent,
/// so a step decides once. A burst is `hit_damage` (the landing swing's own damage) times the
/// grant's percent, at least 1. Cold: the caller has checked `World::has_segments`.
pub(in crate::sim) fn segments_land(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    at: crate::fixed::Point,
    hit_damage: u32,
    events: &mut Vec<DomainEvent>,
) {
    let Some(grant) = stage.segment_of(s, me).copied() else {
        return;
    };
    s.players[me].combat.step_flags |= crate::limits::STEP_FLAG_SEGMENTS_DONE;
    let Some(gauge) = stage.gauge_of(s, me) else {
        return;
    };
    let (max, live) = (
        u64::from(gauge.max),
        u64::from(s.players[me].combat.weapon_gauge),
    );
    let parts = u64::from(grant.segments);
    if max == 0 || live >= max || parts == 0 {
        return;
    }
    let owed = (live * parts / max).min(parts - 1);
    if owed == 0 {
        return;
    }
    let spend = u32::try_from((owed * max).div_ceil(parts))
        .unwrap_or(u32::MAX)
        .min(s.players[me].combat.weapon_gauge);
    s.players[me].combat.weapon_gauge -= spend;
    gauge_spent(events, stage, s, me, spend);
    for _ in 0..owed {
        burst(
            stage,
            s,
            me,
            (at, grant.radius_px, grant.damage_type),
            (hit_damage, grant.damage_pct),
            events,
        );
    }
}

/// The burnout's first landed hit (the full-gauge attack of a style that names `segment_burst`):
/// sets the step's bit and, when the grant names `full_burst`, adds one burst round the player of
/// that percent of the landing swing's damage, in the grant's damage type. A burnout never spends
/// segments (the press zeroed the gauge). Cold: the caller has checked `World::has_segments`.
pub(in crate::sim) fn full_burst_land(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    hit_damage: u32,
    events: &mut Vec<DomainEvent>,
) {
    let Some(grant) = stage.segment_of(s, me).copied() else {
        return;
    };
    s.players[me].combat.step_flags |= crate::limits::STEP_FLAG_SEGMENTS_DONE;
    let Some(fb) = grant.full_burst else {
        return;
    };
    let at = s.players[me].at;
    burst(
        stage,
        s,
        me,
        (at, fb.radius_px, grant.damage_type),
        (hit_damage, fb.damage_pct),
        events,
    );
}

/// The crowd sweep was set this tick by player `me`'s combo swing (the caller has kept out the
/// full-gauge attack and a downed player): a smash step or a dash-branch step (the evade attack)
/// gives back the grant's `sweep_refund` segments, `ceil(segments * max / grant segments)` of the
/// gauge held to the room, once a swing. A normal step that sweeps refunds nothing. The ceiling
/// keeps the derived count rising (a floor can fail to raise it). Cold: the caller has checked
/// `World::has_segments`.
pub(in crate::sim) fn sweep_refund(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    let Some(grant) = stage.segment_of(s, me).copied() else {
        return;
    };
    let Some(back) = grant.sweep_refund else {
        return;
    };
    let combo = &s.players[me].combo;
    if !(last_press_smash(combo) || combo.dash) {
        return;
    }
    let Some(gauge) = stage.gauge_of(s, me) else {
        return;
    };
    let parts = u64::from(grant.segments).max(1);
    let share = (u64::from(back) * u64::from(gauge.max)).div_ceil(parts);
    let room = gauge.max.saturating_sub(s.players[me].combat.weapon_gauge);
    let added = u32::try_from(share).unwrap_or(u32::MAX).min(room);
    if added == 0 {
        return;
    }
    s.players[me].combat.weapon_gauge += added;
    gauge_filled(events, stage, s, me, added);
}

/// One burst round `at`: every foe inside `radius_px` takes `hit_damage * pct / 100` (at least 1,
/// one number for all) in `damage_type`. The boss, then its parts by index, then the enemies in
/// entity-ID order; an invulnerable boss shields its parts, a shrine and a hidden mimic take
/// nothing and a foe at 0 hit points is skipped (so a foe an earlier burst killed is not hit
/// again). The shot is the player's own non-combo damage, as the spin ring's is: it neither crits
/// nor echoes and fills no stagger gauge, tempo stack, gauge or sweep. No draw, no allocation.
fn burst(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    (centre, radius_px, damage_type): (crate::fixed::Point, u16, crate::attack::DamageType),
    (hit_damage, pct): (u32, u32),
    events: &mut Vec<DomainEvent>,
) {
    use crate::sim::entity::Who;
    let radius = i64::from(radius_px) * i64::from(crate::fixed::Fx::px(1).0);
    let radius = i32::try_from(radius).unwrap_or(i32::MAX);
    let amount = u32::try_from(u64::from(hit_damage) * u64::from(pct) / 100)
        .unwrap_or(u32::MAX)
        .max(1);
    let shot = crate::sim::Shot {
        at: centre,
        owner: s.players.id(me),
        friendly: true,
        damage: amount,
        damage_type: Some(damage_type),
        breaks_charge: false,
        smash: None,
        combo: false,
        rune: None,
        chain: true,
        dot: false,
    };
    if let Some((def, boss)) = s.boss_pair(stage) {
        if boss.invulnerable == 0 {
            let (hp, at, body) = (boss.hp, boss.at, def.radius.0);
            if hp > 0 && crate::sim::collide::overlaps(centre, radius, at, body) {
                crate::sim::damage(stage, s, me, shot, Who::Boss, events);
            }
            let parts = s.boss.as_ref().map_or(0, |b| b.parts.len());
            for i in 0..parts {
                let Some(part) = s.boss.as_ref().map(|b| &b.parts[i]) else {
                    break;
                };
                let (hp, size) = (part.hp, part.radius);
                if hp > 0
                    && crate::sim::collide::overlaps(centre, radius, s.at(Who::BossPart(i)), size)
                {
                    crate::sim::damage(stage, s, me, shot, Who::BossPart(i), events);
                }
            }
        }
    }
    for i in 0..s.enemies.len() {
        let e = &s.enemies[i];
        if e.hp == 0
            || e.shrine.is_some()
            || e.hidden()
            || !crate::sim::collide::overlaps(
                centre,
                radius,
                e.at,
                stage.defs.agent(e.def).radius.0,
            )
        {
            continue;
        }
        crate::sim::damage(stage, s, me, shot, Who::Enemy(i), events);
    }
}

/// What the cull decided about one enemy before the hit that reaches it lands.
#[derive(Clone, Copy)]
pub(in crate::sim) struct CullPlan {
    /// The hit's damage, raised for an elite (`elite_bonus`, `x_elite_pct`).
    pub damage: u32,
    /// The enemy is finished once the hit has landed.
    culled: bool,
}

/// Whether the enemy `i` has a `Vulnerable` status. With `cull_make_vulnerable`, the only places
/// the cull names the status API.
fn cull_vulnerable(s: &State, i: usize) -> bool {
    crate::sim::entity::status_pct(
        s.statuses(crate::sim::entity::Who::Enemy(i)),
        crate::sim::state::StatusKind::Vulnerable,
    ) > 0
}

/// Makes enemy `j` vulnerable at `pct` percent for `ticks`, as a skill's `Vulnerable` does.
fn cull_make_vulnerable(
    s: &mut State,
    me: PlayerIdx,
    j: usize,
    (pct, ticks): (u32, u32),
    events: &mut Vec<DomainEvent>,
) {
    let source = s.players.id(me);
    s.add_status(
        crate::sim::entity::Who::Enemy(j),
        crate::sim::state::StatusKind::Vulnerable,
        source,
        u16::try_from(pct).unwrap_or(u16::MAX),
        ticks,
        events,
    );
}

/// A selected hit of `me`'s combo swing (`full`: it is the full-gauge attack) is about to land on
/// the standing enemy `i`. Read before the hit: an elite takes its percents more (`elite_bonus`,
/// `x_elite_pct`), a regular enemy whose hit points are below the share of its maximum is culled.
/// `None` when the hit is not selected or changes nothing. Cold: only a style that names a cull
/// calls it (the caller has checked `World::has_cull`).
#[inline(never)]
pub(in crate::sim) fn cull_plan(
    stage: &World,
    s: &State,
    me: PlayerIdx,
    full: bool,
    damage: u32,
    i: usize,
) -> Option<CullPlan> {
    let g = stage.cull_of(s, me)?;
    let c = &s.players[me].combo;
    if !(full && g.full_gauge || g.steps.iter().any(|r| r.names(c.path, c.depth, c.dash))) {
        return None;
    }
    let e = &s.enemies[i];
    let (hp, max_hp) = (u64::from(e.hp), u64::from(e.max_hp));
    let vulnerable = full && cull_vulnerable(s, i);
    if e.elite.is_some() {
        let mut bonus = 0;
        if let Some((below, more)) = g.elite_bonus {
            if hp * 100 < max_hp * u64::from(below) {
                bonus += more;
            }
        }
        if vulnerable {
            bonus += g.x_elite_pct.unwrap_or(0);
        }
        if bonus == 0 {
            return None;
        }
        let scaled = u64::from(damage) * u64::from(100 + bonus) / 100;
        return Some(CullPlan {
            damage: u32::try_from(scaled).unwrap_or(u32::MAX),
            culled: false,
        });
    }
    let (fixed, share) = match g.threshold? {
        crate::expertise::CullThreshold::MaxPct(m) => (false, m),
        crate::expertise::CullThreshold::Pct(p) => (true, p),
    };
    let share = u64::from(match g.x_vulnerable_pct {
        Some(x) if vulnerable => share.max(x),
        _ => share,
    });
    // The share, with no rounding: `hp * max * 100 < max_hp * bar * share`; a fixed share is the
    // bar's own (`bar == max`). The full-gauge attack reads the bar as full, the press zeroed it.
    let (max, bar) = if fixed {
        (1, 1)
    } else {
        let gauge = stage.gauge_of(s, me)?;
        let live = s.players[me].combat.weapon_gauge;
        (
            u64::from(gauge.max),
            u64::from(if full { gauge.max } else { live }),
        )
    };
    (hp * max * 100 < max_hp * bar * share).then_some(CullPlan {
        damage,
        culled: true,
    })
}

/// Whether a kill by `me`'s combo swing right now is a harvested one: the live combo's last press
/// is a smash and the player's effective weapon (the base's, or the style's copy) names the smash
/// effect `harvest`. Cold: the caller has checked `World::has_harvest`.
#[inline(never)]
pub(in crate::sim) fn harvest_smash(stage: &World, s: &State, me: PlayerIdx) -> bool {
    last_press_smash(&s.players[me].combo)
        && stage
            .weapon_of(s, me)
            .and_then(|w| w.smash.as_ref())
            .is_some_and(|e| matches!(e, crate::weapon::SmashEffect::Harvest {}))
}

/// One soul fills `me`'s weapon gauge by the style gauge's `per_soul`, up to its `max`, never
/// past it. It is no step fill: it ignores `step_cap` and `smash_cap` and adds nothing to
/// `gauge_step_fill`. Cold, like every gauge event.
#[cold]
#[inline(never)]
pub(in crate::sim) fn harvest_fill(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    let Some(g) = stage.gauge_of(s, me) else {
        return;
    };
    let (max, per_soul) = (g.max, g.per_soul);
    let room = max.saturating_sub(s.players[me].combat.weapon_gauge);
    let added = scaled(stage, s, me, per_soul.min(room)).min(room);
    if added > 0 {
        s.players[me].combat.weapon_gauge += added;
        gauge_filled(events, stage, s, me, added);
    }
}

/// The hit of `plan` has landed on enemy `i`: a culled one that the hit left standing is finished,
/// `Culled` is pushed, and the killer's gauge fill and the crowd's vulnerability follow.
#[inline(never)]
pub(in crate::sim) fn cull_after(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    plan: CullPlan,
    i: usize,
    events: &mut Vec<DomainEvent>,
) {
    if !plan.culled {
        return;
    }
    if s.enemies[i].hp > 0 {
        crate::sim::damage::cull_kill(stage, s, me, i, events);
    }
    let (target, at) = (s.enemies[i].id, s.enemies[i].at);
    events.push(DomainEvent::Culled {
        player: me,
        target,
        at,
    });
    let Some(g) = stage.cull_of(s, me) else {
        return;
    };
    let (fill, mark) = (g.gauge_fill_pct, g.kill_vulnerable);
    if let (Some(pct), Some(gauge)) = (fill, stage.gauge_of(s, me)) {
        let max = gauge.max;
        let want = u32::try_from(u64::from(max) * u64::from(pct) / 100).unwrap_or(max);
        let c = &mut s.players[me].combat;
        let added = want.min(max.saturating_sub(c.weapon_gauge));
        if added > 0 {
            c.weapon_gauge += added;
            gauge_filled(events, stage, s, me, added);
        }
    }
    if let Some((radius_px, pct, ticks)) = mark {
        let radius = i32::try_from(i64::from(radius_px) * i64::from(crate::fixed::Fx::px(1).0))
            .unwrap_or(i32::MAX);
        for j in 0..s.enemies.len() {
            let e = &s.enemies[j];
            if j != i
                && e.hp > 0
                && e.shrine.is_none()
                && !e.hidden()
                && crate::sim::collide::overlaps(at, radius, e.at, stage.defs.agent(e.def).radius.0)
            {
                cull_make_vulnerable(s, me, j, (pct, ticks), events);
            }
        }
    }
}
