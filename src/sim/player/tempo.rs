//! Tempo of the player's tick.

use super::last_press_smash;
use crate::event::DomainEvent;
use crate::id::EntityId;
use crate::limits::{STEP_FLAG_ACCENT, STEP_FLAG_ON_BEAT};
use crate::sim::World;
use crate::sim::entity::Who;
use crate::sim::state::{PlayerIdx, State};

/// Where `me`'s own beat is now: the ticks since its anchor, modulo the period (`period` is at
/// least 3, `beat_fold` holds it). A step that starts reads it as the player's update sees the
/// tick (ADR-SIM-9).
fn beat_phase(s: &State, me: PlayerIdx, period: u16) -> u16 {
    beat_phase_at(s.tick, s.players[me].combat.beat_anchor, period)
}

/// The phase of a beat counted from `anchor`, read at run tick `tick`: the ticks since the anchor,
/// modulo the period. The snapshot reads it at the next tick, as a step that starts after the
/// snapshot would.
pub(in crate::sim) fn beat_phase_at(tick: u32, anchor: u32, period: u16) -> u16 {
    let ticks = tick.saturating_sub(anchor);
    // The remainder is below the period, a `u16`.
    u16::try_from(ticks % u32::from(period.max(1))).unwrap_or(0)
}

/// Whether a step that starts now is on the beat: its phase is 0 to `window` ticks after the
/// beat, both ends in. None after one bool test for a run that names no beat.
pub(super) fn beat_on(stage: &World, s: &State, me: PlayerIdx) -> bool {
    stage
        .beat_of(s, me)
        .is_some_and(|b| beat_phase(s, me, b.period) <= b.window)
}

/// Whether a press taken now waits for the next beat: the `snap` ticks before it (the beat's own
/// tick is not among them). None after one bool test for a run that names no beat.
pub(super) fn beat_holds(stage: &World, s: &State, me: PlayerIdx) -> bool {
    stage.beat_of(s, me).is_some_and(|b| {
        b.snap > 0 && beat_phase(s, me, b.period) >= b.period.saturating_sub(b.snap)
    })
}

/// The percent an on-beat step adds to every hit it deals (additive, as the spirit's and the
/// counter's terms are), 0 for a step that is not on the beat.
pub(super) fn beat_bonus_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if s.players[me].combat.step_flags & STEP_FLAG_ON_BEAT == 0 {
        return 0;
    }
    stage.beat_of(s, me).map_or(0, |b| b.on_beat_pct)
}

/// The percent an accent step widens the box its attack starts with, 0 for any other step.
pub(super) fn accent_range_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if s.players[me].combat.step_flags & STEP_FLAG_ACCENT == 0 {
        return 0;
    }
    stage.accent_of(s, me).map_or(0, |a| a.range_pct)
}

/// The percent an accent step adds to every stagger fill it credits (100 doubles it), 0 for any
/// other step. None after one bool test for a run that names no accent.
pub(in crate::sim) fn accent_stagger_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if !stage.has_accent || s.players[me].combat.step_flags & STEP_FLAG_ACCENT == 0 {
        return 0;
    }
    stage.accent_of(s, me).map_or(0, |a| a.stagger_pct)
}

/// `me`'s beat and count start over: at a style pick and at every tick the player is not up, so
/// the beat counts from the tick of the stand to within one tick.
pub(in crate::sim) fn beat_restart(s: &mut State, me: PlayerIdx) {
    let tick = s.tick;
    let c = &mut s.players[me].combat;
    c.beat_anchor = tick;
    c.accent_count = 0;
}

/// Whether the combo of `me` ends on a smash pressed at full stacks and its tempo carries them:
/// the smash is the last press, the stacks are full (a smash below full has ended them at the
/// press, and a smash's own hits add none) and the grant names `carry_at_full`.
pub(super) fn tempo_carries(stage: &World, s: &State, me: PlayerIdx) -> bool {
    stage.has_tempo
        && stage.tempo_of(s, me).is_some_and(|g| {
            g.carry_at_full
                && last_press_smash(&s.players[me].combo)
                && s.players[me].combat.combo_tempo == g.max_stacks
        })
}

/// The combo tempo of `me` ends: the stacks go to 0 and `TempoLost` says so, once. None after one
/// bool test for a run that names no combo tempo (ADR-SIM-9).
pub(in crate::sim) fn tempo_lose(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    if !stage.has_tempo {
        return;
    }
    let c = &mut s.players[me].combat;
    if c.combo_tempo > 0 {
        c.combo_tempo = 0;
        tempo_lost(events, me);
    }
}

/// A hit taken by `me`: the stacks end (`tempo_lose`), unless the tempo's own armour shelters them,
/// and at the idle root the carry's timer (`ComboState::window_left`) ends with them, in the tick
/// the hit lands: the next tick's `combo` would drop it anyway with no stacks, but the snapshot of
/// this tick must not show a carry. Mid-combo, charging or holding, `window_left` is the combo's
/// own window and a hit leaves it. None after one bool test for a run that names no combo tempo.
pub(in crate::sim) fn tempo_hit(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    if !stage.has_tempo || tempo_armoured(stage, s, me) {
        return;
    }
    tempo_lose(stage, s, me, events);
    let combo = &mut s.players[me].combo;
    if combo.depth == 0 && combo.charge.is_none() && combo.hold.is_none() {
        combo.window_left = 0;
    }
}

/// Whether `me`'s stacks are full in a held hold and its tempo names the armour: the combo tempo's
/// condition of `super_armour`, and the one armour that shelters the stacks from a hit.
pub(in crate::sim) fn tempo_armoured(stage: &World, s: &State, me: PlayerIdx) -> bool {
    stage.has_tempo
        && s.players[me].combo.hold.is_some()
        && stage
            .tempo_of(s, me)
            .is_some_and(|g| g.hold_armour && s.players[me].combat.combo_tempo == g.max_stacks)
}

/// The attack speed the stacks of `me` give, in percent, before the run's cap: 0 after one bool
/// test for a run that names no combo tempo. The one place a later kind that reads the stacks
/// adds its line.
#[inline]
pub(in crate::sim) fn tempo_speed_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if !stage.has_tempo {
        return 0;
    }
    stage.tempo_of(s, me).map_or(0, |g| {
        u32::from(s.players[me].combat.combo_tempo) * g.speed_pct
    })
}

/// The percent the stacks add to the range of an attack the combo starts: the kind's
/// `range_pct_at_full` while the stacks are full, else 0.
pub(in crate::sim) fn tempo_range_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if !stage.has_tempo {
        return 0;
    }
    stage.tempo_of(s, me).map_or(0, |g| {
        if s.players[me].combat.combo_tempo == g.max_stacks {
            g.range_pct_at_full
        } else {
            0
        }
    })
}

/// A smash step is pressed: the stacks end, unless the style keeps them and they are full.
/// Called after the smash's own attack started, so that attack took the speed of the stacks
/// held at the press.
pub(super) fn tempo_on_smash(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    if !stage.has_tempo {
        return;
    }
    let Some(g) = stage.tempo_of(s, me) else {
        return;
    };
    if g.keep_on_smash && s.players[me].combat.combo_tempo == g.max_stacks {
        return;
    }
    tempo_lose(stage, s, me, events);
}

/// A friendly swing of player `owner`'s combo hit `n` enemies this tick: a step that hit adds one
/// stack to the combo tempo its style grants, up to `max_stacks`, however many it hit. A smash,
/// a downed player and a style without a tempo add none; with `on_beat_only` a step off the
/// beat adds none either.
pub(in crate::sim) fn tempo_from_hits(
    stage: &World,
    s: &mut State,
    owner: EntityId,
    n: u32,
    events: &mut Vec<DomainEvent>,
) {
    let Some(me) = s.players.of_id(owner) else {
        return;
    };
    let p = &s.players[me];
    if n == 0 || !p.is_up() || last_press_smash(&p.combo) {
        return;
    }
    let Some(g) = stage.tempo_of(s, me) else {
        return;
    };
    // A tempo that counts only the beat gets no stack from a step off it, whatever it hit.
    if g.on_beat_only && p.combat.step_flags & STEP_FLAG_ON_BEAT == 0 {
        return;
    }
    let max = g.max_stacks;
    let c = &mut s.players[me].combat;
    if c.combo_tempo < max {
        c.combo_tempo += 1;
        tempo_raised(events, me, c.combo_tempo);
    }
}

/// `me`'s stacks rose to `stacks`. Cold: the benched packs name no combo tempo.
#[cold]
#[inline(never)]
fn tempo_raised(events: &mut Vec<DomainEvent>, me: PlayerIdx, stacks: u8) {
    events.push(DomainEvent::TempoRaised {
        player: me,
        stacks: u32::from(stacks),
    });
}

/// `me`'s stacks ended. Cold, as `tempo_raised` is.
#[cold]
#[inline(never)]
fn tempo_lost(events: &mut Vec<DomainEvent>, me: PlayerIdx) {
    events.push(DomainEvent::TempoLost { player: me });
}

/// The accent's spin ring, landed at the first landed hit of an accent step (the caller has set
/// the step's ring bit and checked that `me` is up and owns the swing): every foe inside the
/// grant's radius around the player takes the grant's percent of `hit_damage`, the landing
/// swing's own damage, at least 1 and one number for all. The boss, then its parts by index,
/// then the enemies in entity-ID order; an invulnerable boss shields its parts, a shrine and a
/// hidden mimic take nothing and a foe at 0 hit points is skipped. The shot is the player's own
/// non-combo damage, as a kill burst's is: it neither crits nor echoes and fills no stagger
/// gauge, tempo stack or counter. No draw, no allocation.
pub(in crate::sim) fn spin_ring(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    hit_damage: u32,
    events: &mut Vec<DomainEvent>,
) {
    let Some(spin) = stage.accent_of(s, me).and_then(|a| a.spin) else {
        return;
    };
    let radius = i64::from(spin.radius_px) * i64::from(crate::fixed::Fx::px(1).0);
    let radius = i32::try_from(radius).unwrap_or(i32::MAX);
    let centre = s.players[me].at;
    let amount = u32::try_from(u64::from(hit_damage) * u64::from(spin.damage_pct) / 100)
        .unwrap_or(u32::MAX)
        .max(1);
    let shot = crate::sim::Shot {
        at: centre,
        owner: s.players.id(me),
        friendly: true,
        damage: amount,
        damage_type: Some(spin.damage_type),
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
