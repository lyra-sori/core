//! The reaction table at work (ADR-SIM-5 points 2 and 9, ADR-SIM-9 points 3 to 5): a friendly hit
//! of a listed element on a foe that holds an aura of another element looks up the ordered pair
//! (`StatusTable::reaction`); a row with effects sets off its `burst`, `status` and `knockback`
//! effects in the same hit and ends the aura (unless `keeps_held`). A reaction's burst applies no
//! element (its shot is a `chain` shot, which `aura::hit` ignores), so reactions never chain. At
//! most `MAX_REACTIONS_PER_TICK` run a tick; a capped one acts as a hit inside its cooldown. A
//! run with no aura row never gets here.

use super::Shot;
use super::aura::Laid;
use super::collide::overlaps;
use super::entity::{Applier, RowTiming, Who};
use super::kills::damageable;
use super::state::MoveOrder;
use super::state::{PlayerIdx, State, StatusKind};
use super::status_bursts::MAX_STATUS_BURST_TARGETS;
use super::world::World;
use super::world::status_table::{Effect, ReactionRt, StatusWhich};
use crate::event::DomainEvent;
use crate::fixed::{Fx, Point};

/// Most reactions that run in one tick, run-wide (ADR-SIM-5's list of caps). The first hits of the
/// tick's fixed order fire; a reaction past it acts like a hit inside its cooldown.
pub(super) const MAX_REACTIONS_PER_TICK: u8 = 16;
/// How long a reaction's knockback order runs, in ticks (the length of the shipped knockbacks).
const KNOCKBACK_TICKS: u32 = 8;

/// The hit that sets a reaction off.
pub(super) struct Fire<'a> {
    pub me: PlayerIdx,
    pub shot: &'a Shot,
    /// The aura's holder (the boss for a boss part's hit).
    pub holder: Who,
    /// The foe the hit landed on (a boss part stays a part).
    pub target: Who,
    /// The damage the hit dealt.
    pub dealt: u32,
    /// The aura row's table index, the cooldown to set and its class.
    pub aura_row: u8,
    pub cell: u8,
    pub class: usize,
}

/// Whether the hit forces its reaction through the owner's cooldown (`reaction_force`): a combo
/// hit of a player who is up, no rune's, that the style's selector names (`steps`, with
/// `min_presses` presses before the last; or `full_gauge` while the owner's full-gauge attack
/// runs), at the spirit level `min_spirit` asks. Cold: `aura::hit` asks only for a hit inside its
/// cooldown on a pair with effects.
pub(super) fn forced(stage: &World, s: &State, me: PlayerIdx, b: &Shot) -> bool {
    let Some(g) = stage.reaction_of(s, me).and_then(|g| g.force.as_ref()) else {
        return false;
    };
    if !b.combo || b.rune.is_some() || !s.players[me].is_up() {
        return false;
    }
    let c = &s.players[me].combo;
    let selected = match &g.steps {
        Some(r) => {
            r.names(c.path, c.depth, c.dash) && u32::from(c.depth) > u32::from(g.min_presses)
        }
        None => {
            g.full_gauge
                && s.runs
                    .iter()
                    .any(|r| super::hit_boxes::is_full_gauge_run(stage, s, me, r))
        }
    };
    // The spirit level counts only for a style that names a spirit (as `player::spirit_level_of`
    // reads it; that function is private to the player module).
    selected
        && (g.min_spirit == 0
            || (stage.spirit_of(s, me).is_some()
                && s.players[me].combat.spirit_level >= g.min_spirit))
}

/// Sets off `row` for `fire`: counts it, starts the owner's cooldown, ends the aura unless the row
/// keeps it, then runs the effects in listed order. Past the tick's cap it does nothing.
pub(super) fn react(
    stage: &World,
    s: &mut State,
    fire: Fire<'_>,
    row: &ReactionRt,
    events: &mut Vec<DomainEvent>,
) -> Laid {
    if s.scratch.reactions >= MAX_REACTIONS_PER_TICK {
        return Laid::Capped;
    }
    s.scratch.reactions += 1;
    let owner = fire.me;
    if let Some(store) = holder_store(s, fire.holder) {
        store.aura_cooldown[owner.get()][fire.class] = fire.cell;
        if !row.keeps_held {
            store.content.retain(|c| c.row != fire.aura_row);
        }
    }
    events.push(DomainEvent::Reaction {
        id: row.id.clone(),
        target: s.id_of(fire.holder),
        source: s.players.id(owner),
    });
    super::player::reaction_fill(stage, s, owner, events);
    for effect in &row.effects {
        match effect {
            Effect::Burst {
                radius_px,
                damage_pct,
            } => burst(stage, s, &fire, *radius_px, *damage_pct, events),
            Effect::Status {
                which,
                ticks,
                value_pct,
            } => status(stage, s, &fire, (*which, *ticks, *value_pct), events),
            Effect::Knockback { .. } => {}
        }
    }
    for effect in &row.effects {
        if let Effect::Knockback { distance_px } = effect {
            knockback(stage, s, &fire, row, *distance_px);
        }
    }
    if let Some(damage) = stage.reaction_of(s, owner).and_then(|g| g.poise) {
        let (list, n) = reached(stage, s, &fire, row);
        for &j in &list[..n] {
            super::stun::flinch(stage, s, j, damage, fire.shot.owner, events);
        }
    }
    Laid::Reacted
}

/// A `status` effect: on the aura's holder only (a boss part is no target), with the trigger as
/// the source and the hit's damage as the power. A stun is the engine's own (the elite's share, the
/// boss's whole resist into its gauge), `slow` and `vulnerable` are the built-in statuses, a
/// content row is applied as any row is, with the effect's ticks and value.
fn status(
    stage: &World,
    s: &mut State,
    fire: &Fire<'_>,
    (which, ticks, value_pct): (StatusWhich, u32, Option<u32>),
    events: &mut Vec<DomainEvent>,
) {
    // A burst listed before this effect may have killed the holder: a corpse takes no status.
    if !s.is_alive(fire.holder) {
        return;
    }
    let source = fire.shot.owner;
    let value = u16::try_from(value_pct.unwrap_or(0)).unwrap_or(u16::MAX);
    match which {
        StatusWhich::Stun => {
            super::stun::apply(stage, s, fire.holder, source, ticks, events);
            extra_stagger(stage, s, fire, events);
        }
        StatusWhich::Slow => {
            s.add_status(fire.holder, StatusKind::Slow, source, value, ticks, events)
        }
        StatusWhich::Vulnerable => {
            s.add_status(
                fire.holder,
                StatusKind::Vulnerable,
                source,
                value,
                ticks,
                events,
            );
        }
        StatusWhich::Row(row) => {
            let by = Applier {
                source,
                power: fire.dealt,
            };
            let timing = RowTiming { ticks, value_pct };
            s.apply_content_row_for(stage, fire.holder, row, 1, by, Some(timing), events);
        }
    }
}

/// `reaction_stagger_pct`: the stun's own fill of an elite or the boss (`stagger_values.stun` times
/// the share it resisted) is raised to `pct` percent by one more fill right after it. Each fill goes
/// through `stun::fill` on its own (its counter, accent and breaker factors and the refill list,
/// each truncating), so the two sum to the scaled value only where those are neutral, and to within a
/// point of truncation then. A percent of 100 or less adds nothing; a regular enemy fills
/// no gauge.
fn extra_stagger(stage: &World, s: &mut State, fire: &Fire<'_>, events: &mut Vec<DomainEvent>) {
    let Some(pct) = stage
        .reaction_of(s, fire.me)
        .and_then(|g| g.stagger_pct)
        .filter(|p| *p > 100)
    else {
        return;
    };
    let resisted = match fire.holder {
        Who::Boss | Who::BossPart(_) => 100,
        Who::Enemy(i) if s.enemies[i].elite.is_some() => {
            100u32.saturating_sub(s.stun.elite_pct.min(100))
        }
        _ => return,
    };
    let value = stage.tuning.stagger_values[0].saturating_mul(resisted) / 100;
    let more = value.saturating_mul(pct - 100) / 100;
    super::stun::fill(stage, s, fire.holder, fire.me, more, fire.dealt, events);
}

/// The regular enemies a reaction reached, at most `MAX_STATUS_BURST_TARGETS`, in entity-ID order:
/// those within the row's widest burst radius of the holder's point (the target alone for a row
/// with no burst, or only radius 0), alive after the effects.
fn reached(
    stage: &World,
    s: &State,
    fire: &Fire<'_>,
    row: &ReactionRt,
) -> ([usize; MAX_STATUS_BURST_TARGETS], usize) {
    let widest = row
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Burst { radius_px, .. } => Some(*radius_px),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let radius = i32::try_from(i64::from(widest) * i64::from(Fx::px(1).0)).unwrap_or(i32::MAX);
    let at = s.at(fire.holder);
    let mut out = [0usize; MAX_STATUS_BURST_TARGETS];
    let mut n = 0;
    for (j, e) in s.enemies.iter().enumerate() {
        if n == MAX_STATUS_BURST_TARGETS {
            break;
        }
        let is_target = Who::Enemy(j) == fire.target;
        let near = widest > 0 && overlaps(at, radius, e.at, stage.defs.agent(e.def).radius.0);
        if e.hp == 0 || e.elite.is_some() || !damageable(s, Who::Enemy(j)) || !(is_target || near) {
            continue;
        }
        out[n] = j;
        n += 1;
    }
    (out, n)
}

/// A `knockback` effect: each regular enemy reached is ordered `distance_px` further along the
/// line from the holder's point through its own, over `KNOCKBACK_TICKS`, ending inside the map; the
/// target itself (on the holder's point) is pushed away from the trigger's player instead. A
/// zero-length line pushes nothing. Elites, parts and the boss resist.
fn knockback(stage: &World, s: &mut State, fire: &Fire<'_>, row: &ReactionRt, distance_px: u32) {
    let (list, n) = reached(stage, s, fire, row);
    let holder_at = s.at(fire.holder);
    let player_at = s.players[fire.me].at;
    let step = i64::from(distance_px) * i64::from(Fx::px(1).0);
    for &j in &list[..n] {
        let e = &s.enemies[j];
        let from = if Who::Enemy(j) == fire.holder {
            player_at
        } else {
            holder_at
        };
        let (dx, dy) = (
            i64::from(e.at.x.0) - i64::from(from.x.0),
            i64::from(e.at.y.0) - i64::from(from.y.0),
        );
        let len = i64::try_from((dx * dx + dy * dy).unsigned_abs().isqrt()).unwrap_or(i64::MAX);
        if len == 0 {
            continue;
        }
        let toward =
            |at: Fx, d: i64| Fx(i32::try_from(i64::from(at.0) + d * step / len).unwrap_or(at.0));
        let goal = stage.map().clamp(Point {
            x: toward(e.at.x, dx),
            y: toward(e.at.y, dy),
        });
        s.enemies[j].order = Some(MoveOrder {
            to: goal,
            ticks_left: KNOCKBACK_TICKS,
        });
    }
}

fn holder_store(s: &mut State, holder: Who) -> Option<&mut super::state::StatusStore> {
    match holder {
        Who::Enemy(i) => Some(&mut s.enemies[i].statuses),
        Who::Boss | Who::BossPart(_) => s.boss.as_mut().map(|b| &mut b.statuses),
        Who::Player(_) | Who::Companion(_) => None,
    }
}

/// A burst: `dealt * damage_pct / 100`, at least 1 while `dealt` is above 0, through
/// `collide::damage` as a chain shot of the trigger's element. Radius 0 hurts the target alone; a
/// radius hurts the target and every other regular enemy or elite whose circle meets the burst
/// circle at the holder's point, in entity-ID order, at most `MAX_STATUS_BURST_TARGETS` counting
/// the target when it is an enemy.
fn burst(
    stage: &World,
    s: &mut State,
    fire: &Fire<'_>,
    radius_px: u32,
    damage_pct: u32,
    events: &mut Vec<DomainEvent>,
) {
    let mut damage = u64::from(fire.dealt) * u64::from(damage_pct) / 100;
    // `reaction_pct`: x (100 + pct) / 100, truncated, on bursts only.
    if let Some(more) = stage.reaction_of(s, fire.me).and_then(|g| g.pct) {
        damage = damage * (100 + u64::from(more)) / 100;
    }
    let mut damage = u32::try_from(damage).unwrap_or(u32::MAX);
    if fire.dealt > 0 {
        damage = damage.max(1);
    }
    let shot = Shot {
        at: s.at(fire.holder),
        owner: fire.shot.owner,
        friendly: true,
        damage,
        damage_type: fire.shot.damage_type,
        breaks_charge: false,
        smash: None,
        combo: false,
        rune: None,
        chain: true,
        dot: false,
    };
    super::damage(stage, s, fire.me, shot, fire.target, events);
    if radius_px == 0 {
        return;
    }
    let radius = i32::try_from(i64::from(radius_px) * i64::from(Fx::px(1).0)).unwrap_or(i32::MAX);
    let mut hit = usize::from(matches!(fire.target, Who::Enemy(_)));
    for j in 0..s.enemies.len() {
        if hit >= MAX_STATUS_BURST_TARGETS {
            break;
        }
        if Who::Enemy(j) == fire.target {
            continue;
        }
        let e = &s.enemies[j];
        if e.hp == 0
            || !damageable(s, Who::Enemy(j))
            || !overlaps(shot.at, radius, e.at, stage.defs.agent(e.def).radius.0)
        {
            continue;
        }
        super::damage(stage, s, fire.me, shot, Who::Enemy(j), events);
        hit += 1;
    }
}
