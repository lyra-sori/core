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
//!   player's friendly area that an active phase leaves behind; it counts inside the same cap. The
//!   owner's style may lengthen it, widen it and set its proc as it opens (the area bonus,
//!   `World::area_of`); the entry keeps those numbers. An opening that names `opens_with_runes`
//!   also owes the owner's step one rune fire (`PlayerCombat::rune_fire_owed`), for a combo run
//!   only; a pulse never spends it.
//!
//! What it does not do yet: a zone has no combo credit or smash of its own; a friendly zone
//! hurts as a plain hit.

use crate::attack::{HitBox, LingerAt, LingerNode, MatchUp, ZoneShape};
use crate::event::DomainEvent;
use crate::fixed::{Fx, Point};
use crate::id::EntityId;
use crate::limits::{MAX_LINGER_TARGETS, MAX_LINGERS_ALIVE, MAX_LINGERS_PER_OWNER};
use crate::sim::state::{Dir, Linger, LingerAnchor, PlayerIdx, State, StatusKind, ZoneState};

use super::damage::{Landing, land};
use super::entity::{Who, status_pct};
use super::scratch::Scratch;
use super::{MAX_ZONES_ALIVE, World, attacks, count, levels};

/// Opens the lingering area that the active phase run `i` has just begun names (ADR-SIM-9 points
/// 3 and 4). Every number is the node's, the phase's or the run's, resolved here and kept: the
/// opening step's damage (atk-up and type bonus fixed at the attack's start) and the phase's
/// damage type are read once, and the shape is the node's own (a wider run does not widen it)
/// unless the owner's style names an area bonus, which is resolved here too.
/// A `place` area stands on the centre of the phase's hit box now; a `player` one follows its
/// owner. Nothing opens for a run whose owner is no player or is out, for a phase that deals
/// nothing, or when `MAX_LINGERS_ALIVE`, `MAX_LINGERS_PER_OWNER` or, with the zones, the zone cap
/// is reached: the area is dropped, never replacing an older one, in the order the runs begin
/// their phases. An area whose node names `opens_with_runes` also makes its owner's step owe one
/// rune fire (`PlayerCombat::rune_fire_owed`), when the run is a combo run.
pub(super) fn open_linger(world: &World, s: &mut State, i: usize) {
    let r = &s.runs[i];
    let p = super::attacks::phase(world, r, r.phase as usize);
    let Some(node) = p.linger.as_ref() else {
        return;
    };
    open_from_node(world, s, i, node);
}

/// The opening both a phase's `linger` node and a style's own areas share: the owner, the caps,
/// the damage, the anchor, the style's area bonus and the push, for the node `node` of run `i`'s
/// current phase (the rules of `open_linger`, unchanged).
pub(super) fn open_from_node(world: &World, s: &mut State, i: usize, node: &LingerNode) {
    let r = &s.runs[i];
    let p = super::attacks::phase(world, r, r.phase as usize);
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
    let damage = super::attacks::phase_damage(world, s, r);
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
    // The style's area bonus, resolved here and kept: a later pick changes nothing inside an open
    // area. With none the numbers are the node's own.
    let (ticks, shape, proc_pct) = match world.area_of(s, me) {
        None => (node.ticks, node.shape, node.proc_pct),
        Some(g) => (
            node.ticks_with(g.ticks_pct),
            node.shape_with(g.range_pct),
            g.proc_pct.or(node.proc_pct),
        ),
    };
    let linger = Linger {
        owner,
        anchor,
        ticks_left: narrow(ticks),
        ticks: narrow(ticks),
        next_pulse: narrow(node.rate_ticks),
        rate_ticks: narrow(node.rate_ticks),
        damage,
        damage_pct: narrow(node.damage_pct),
        shape,
        pull: node.pull.unwrap_or_default(),
        cuts_orbs: node.cuts_orbs,
        proc_pct: proc_pct.map(narrow),
        damage_type: super::element::type_of(world, s, r, p.damage_type),
    };
    // Cannot overflow: the check above refused an opening at `MAX_LINGERS_ALIVE`.
    s.lingers.push(linger);
    // The opening's fire: the owner's step owes one rune fire, spent at its first landed combo
    // hit. Only an area that opened owes, and only for a run whose hits are combo hits (the
    // end ring's run owes nothing: no combo hit can spend it). The flag is a bound-1 byte, so an
    // opening while a fire is owed (a spirit's surge, a second area) leaves it at 1.
    if node.opens_with_runes && super::attacks::is_combo(s, &s.runs[i]) {
        s.players[me].combat.rune_fire_owed = 1;
    }
}

/// Opens the stars a combo smash leaves (the Staff's `smash_linger`), as run `i` begins a phase:
/// one `place` area at the first active phase of a combo smash the style lists, hit or miss. The
/// area is a circle of the reach of the phase's hit box as this run builds it (widened by the
/// run's range and the burst), in the element the run takes, pulsing for the grant's percent of
/// the swing's damage; every rule of a node's area applies through `open_from_node`. A dash
/// smash, the full-gauge attack, a normal step and every run that is no player's combo run open
/// nothing.
pub(super) fn open_smash_linger(world: &World, s: &mut State, i: usize) {
    let r = &s.runs[i];
    if !attacks::is_combo(s, r) {
        return;
    }
    let Some(me) = s.players.of_id(r.owner) else {
        return;
    };
    let Some(g) = world.starfall_of(s, me).and_then(|g| g.linger.as_ref()) else {
        return;
    };
    let c = &s.players[me].combo;
    if !super::player::last_press_smash(c)
        || !g.steps.iter().any(|x| x.names(c.path, c.depth, c.dash))
        || super::hit_boxes::is_full_gauge_run(world, s, me, r)
    {
        return;
    }
    // Only the run's first active phase: none of the phases before this one is active.
    let kind = |k: usize| attacks::phase(world, r, k).kind;
    let at = r.phase as usize;
    if kind(at) != crate::attack::PhaseKind::Active
        || (0..at).any(|k| kind(k) == crate::attack::PhaseKind::Active)
    {
        return;
    }
    let Some(shape) = attacks::phase(world, r, at).hit_box().map(star_shape) else {
        return;
    };
    let node = LingerNode {
        anchor: LingerAt::Place,
        ticks: g.ticks,
        rate_ticks: g.rate_ticks,
        shape,
        damage_pct: g.damage_pct,
        pull: None,
        cuts_orbs: false,
        proc_pct: None,
        opens_with_runes: false,
    };
    open_from_node(world, s, i, &node);
}

/// The round area of a hit box: its circle's or arc's radius or its line's length, held to
/// `MAX_RADIUS` (the half angle and the line's width are dropped).
fn star_shape(h: &HitBox) -> ZoneShape {
    let reach = match h {
        HitBox::Circle { radius, .. } | HitBox::Arc { radius, .. } => radius.0,
        HitBox::Line { length, .. } => length.0,
    };
    ZoneShape::Circle {
        radius: Fx(reach.clamp(1, crate::validate::limits::MAX_RADIUS)),
    }
}

/// Opens the ram of `me`'s ride, on the tick the dash's last step has run with the ride still on:
/// a circle of the ride's `radius_px` that follows the rider (`LingerAnchor::Ride`), pulsing every
/// `rate_ticks` for `damage_pct` of the weapon's A-step damage (raised by the style's `ram_pct`),
/// with no pull, no orb cut and no proc. Its length is the ride's remaining ticks and it keeps
/// them in step with the ride (`deal_lingers`), with `ticks` at least its `rate_ticks`. It counts inside `MAX_LINGERS_ALIVE`,
/// `MAX_LINGERS_PER_OWNER` and the zone cap; one a cap refuses is dropped, and the ride goes on
/// without it. Nothing opens for a ride no weapon names or an A step that deals nothing.
pub(super) fn open_ride_ram(world: &World, s: &mut State, me: PlayerIdx) {
    let (Some(g), Ok(owner)) = (world.ride(), u8::try_from(me.get())) else {
        return;
    };
    let left = s.players[me].combat.ride_left;
    let held = s.lingers.iter().filter(|l| l.owner == owner).count();
    if left == 0
        || s.lingers.len() >= MAX_LINGERS_ALIVE
        || held >= MAX_LINGERS_PER_OWNER
        || count(&s.zones) + count(&s.lingers) >= MAX_ZONES_ALIVE
    {
        return;
    }
    let Some((damage, damage_type)) = ride_ram_damage(world, s, me) else {
        return;
    };
    // The style's ram bonus, read as the ram opens and kept in the entry.
    let pct = world.ride_bonus_of(s, me).map_or(0, |b| b.ram_pct);
    let damage_pct = world
        .weapon()
        .and_then(|w| w.ride.as_ref())
        .map_or(g.ram.damage_pct, |r| r.ram.damage_with(pct))
        .clamp(1, crate::limits::MAX_PCT);
    let narrow = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
    s.lingers.push(Linger {
        owner,
        anchor: LingerAnchor::Ride,
        ticks_left: left,
        // At least one pulse's rate, as a decoded area must hold: a ride that has fewer ticks
        // left than the ram's rate keeps `ticks_left` at the ride's, below `ticks`.
        ticks: left.max(g.ram.rate_ticks),
        next_pulse: g.ram.rate_ticks,
        rate_ticks: g.ram.rate_ticks,
        damage,
        damage_pct: narrow(damage_pct),
        shape: crate::attack::ZoneShape::Circle {
            radius: Fx::px(i32::from(g.ram.radius_px)),
        },
        pull: Fx(0),
        cuts_orbs: false,
        proc_pct: None,
        damage_type,
    });
}

/// The damage `me`'s weapon's A step deals per hit, and its damage type, as a run of it would fix
/// them as it starts: the first active phase's own damage or the attack's base, at 100 percent,
/// raised by the atk-up and by the type bonus held for the phase's type. None when the weapon has
/// no A step, the step no phase, or the damage is 0.
fn ride_ram_damage(
    world: &World,
    s: &State,
    me: PlayerIdx,
) -> Option<(u32, Option<crate::attack::DamageType>)> {
    let step = world.weapon_of(s, me)?.combo.get(false)?;
    let index = world.attack_index(&step.attack, None);
    let phases = &world.attacks[usize::from(index.0)].phases;
    let phase = phases
        .iter()
        .find(|p| p.kind == crate::attack::PhaseKind::Active)
        .or(phases.first())?;
    let owner = Who::Player(me);
    let atk_up = status_pct(s.statuses(owner), StatusKind::AtkUp)
        .saturating_add(super::player::attack_pct(world, s, owner, me));
    let held = &s.players[me].type_bonus_pct;
    let types = held
        .iter()
        .any(|pct| *pct > 0)
        .then(|| attacks::capped_type_bonus(&s.match_ups, held));
    let damage = attacks::swing_damage(
        phase,
        phase.damage_type,
        levels::attack(s, me, world.player.atk),
        100,
        atk_up,
        types.as_ref(),
        world.tuning.defence_k,
    );
    (damage > 0).then_some((damage, phase.damage_type))
}

/// Every lingering area goes on by a tick, after the repeats and before the hit boxes land: its
/// owner is checked (an entry is dropped, with no pulse, when the owner is absent or out, and a
/// `player` entry also when the owner is downed; a `place` entry keeps pulsing for a downed
/// owner, as a queued repeat does), `ticks_left` and `next_pulse` run down, the area pulses when
/// `next_pulse` reaches 0 and is gone after that tick's pulse when `ticks_left` does. So an area
/// of 60 ticks at a rate of 15 pulses on the 15th, 30th, 45th and 60th tick of its life, the
/// opening tick counted. A ride-anchored area (a ram) does not count down on its own: it is dropped,
/// with no pulse, when its owner's `ride_left` is 0, and else its `ticks_left` is set to
/// `ride_left`; after a pulse it adds `per_ram_hit` to the owner's gauge for the foes it damaged
/// (`player::ram_fill`). Called only when an area stands.
pub(super) fn deal_lingers(stage: &World, s: &mut State, events: &mut Vec<DomainEvent>) {
    // The list is copied out (16 x 60 bytes) so that a pulse can change the rest of the state.
    let mut queue = s.lingers;
    s.lingers.clear();
    queue.retain_mut(|l| {
        let owner = PlayerIdx::new(l.owner).filter(|me| s.players.is_present(*me));
        let Some(me) = owner.filter(|me| !s.players[*me].is_out()) else {
            return false;
        };
        if l.anchor == LingerAnchor::Player && s.players[me].is_downed() {
            return false;
        }
        if l.anchor == LingerAnchor::Ride {
            // A ram stands only while its owner's ride runs, and its ticks are the ride's.
            let left = s.players[me].combat.ride_left;
            if left == 0 {
                return false;
            }
            l.ticks_left = left;
        } else {
            l.ticks_left = l.ticks_left.saturating_sub(1);
        }
        l.next_pulse = l.next_pulse.saturating_sub(1);
        if l.next_pulse == 0 {
            l.next_pulse = l.rate_ticks;
            let foes = pulse(stage, s, me, l, events);
            if l.anchor == LingerAnchor::Ride {
                super::player::ram_fill(stage, s, me, foes, events);
            }
        }
        l.ticks_left > 0
    });
    // Anything opened meanwhile goes after the kept entries. A pulse opens none today
    // (`open_linger` runs only from the attack runs), so this is empty; the kept entries and the
    // new ones together stay within the cap only because of that.
    for l in &s.lingers {
        queue.push(*l);
    }
    s.lingers = queue;
}

/// The lowest `MAX_LINGER_TARGETS` entity IDs offered, kept sorted in a fixed array: an offer past
/// the bound drops the largest, and nothing allocates.
struct Targets {
    len: usize,
    items: [(EntityId, Who); MAX_LINGER_TARGETS],
}

impl Targets {
    fn new() -> Targets {
        Targets {
            len: 0,
            items: [(EntityId(0), Who::Boss); MAX_LINGER_TARGETS],
        }
    }

    fn offer(&mut self, id: EntityId, who: Who) {
        let at = self.items[..self.len].partition_point(|(held, _)| *held < id);
        if at >= MAX_LINGER_TARGETS {
            return;
        }
        let end = self.len.min(MAX_LINGER_TARGETS - 1);
        self.items.copy_within(at..end, at + 1);
        self.items[at] = (id, who);
        self.len = (self.len + 1).min(MAX_LINGER_TARGETS);
    }
}

/// One pulse of `l`: the breakable enemy orbs inside the shape go when the area `cuts_orbs`; the
/// foes inside it (regular enemies, elites, the boss and its parts, never an ally or an orb) are
/// found first, the lowest IDs up to `MAX_LINGER_TARGETS`, and each in ID order takes
/// `max(1, damage * damage_pct / 100)` through the vulnerability, the match-up of the entry's type
/// and the defence, then `damage::land` (so the party damage percent, the kill credit and the
/// aggro are any hit's). A pulse gives no combo credit: no gauge (a ram's fill is `deal_lingers`'s,
/// from the count this returns), tempo, rally, spirit, crit,
/// echo or flinch, and no stagger, except that a ram whose style names the drag's ride form
/// carries a regular enemy it damages and fills the pull's stagger value of an elite, a part and
/// the boss, once a pulse. A target left standing is pulled `pull` px toward the centre when it
/// is a regular enemy (an elite, a part and the boss resist), then fires the owner's ready runes
/// when the area has a `proc_pct`. Returns how many foes it damaged.
fn pulse(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    l: &Linger,
    events: &mut Vec<DomainEvent>,
) -> u32 {
    let (centre, facing) = match l.anchor {
        LingerAnchor::Place { at, facing } => (at, facing),
        LingerAnchor::Player | LingerAnchor::Ride => (s.at(Who::Player(me)), Dir::UP),
    };
    let area = super::hit_boxes::zone_area(&l.shape, centre, facing);
    if l.cuts_orbs && !s.orbs.is_empty() {
        let orb_radius = stage.tuning.orb_radius;
        s.orbs.retain(|b| {
            if !b.breakable || !area.covers(b.at, orb_radius) {
                return true;
            }
            events.push(DomainEvent::OrbBroken {
                owner: b.owner,
                at: b.at,
                player: Some(me),
            });
            false
        });
    }
    let mut targets = Targets::new();
    if let Some((def, boss)) = s.boss_pair(stage) {
        if boss.invulnerable == 0 {
            if boss.hp > 0 && area.covers(boss.at, def.radius.0) {
                targets.offer(s.id_of(Who::Boss), Who::Boss);
            }
            for (i, part) in boss.parts.iter().enumerate() {
                let who = Who::BossPart(i);
                if part.hp > 0 && area.covers(s.at(who), part.radius) {
                    targets.offer(s.id_of(who), who);
                }
            }
        }
    }
    for (i, en) in s.enemies.iter().enumerate() {
        if en.hp > 0
            && !en.hidden()
            && en.shrine.is_none()
            && area.covers(en.at, stage.defs.agent(en.def).radius.0)
        {
            targets.offer(en.id, Who::Enemy(i));
        }
    }
    let base =
        u32::try_from(u64::from(l.damage) * u64::from(l.damage_pct) / 100).unwrap_or(u32::MAX);
    let base = if l.damage > 0 { base.max(1) } else { 0 };
    let source = s.players.id(me);
    // A ram of a style whose drag names the ride form: the cap its pulses carry up to.
    let ride_cap = if l.anchor == LingerAnchor::Ride && stage.has_drags {
        stage.drag_of(s, me).filter(|g| g.ride).map(|g| g.cap)
    } else {
        None
    };
    // The foes this pulse damages (a ram's gauge fill counts them).
    let mut damaged = 0u32;
    for &(id, who) in &targets.items[..targets.len] {
        if s.hp(who) == 0 || !super::damageable(s, who) {
            continue;
        }
        let vulnerable = super::entity::vulnerable_of(stage, s, who);
        let match_up =
            super::profile(stage, s, who).map_or(MatchUp::None, |p| p.match_up(l.damage_type));
        let dealt = super::entity::scale_damage(
            base,
            0,
            0,
            vulnerable,
            s.match_ups.pct(match_up),
            s.defence(who),
            stage.tuning.defence_k,
        );
        let how = Landing {
            dot: false,
            id,
            source,
            damage_type: l.damage_type,
            match_up,
            rune: None,
            crit: false,
            echo: false,
            repeat: false,
            buffed_by: None,
        };
        damaged += 1;
        if land(stage, s, me, who, dealt, how, events).dead {
            continue;
        }
        // The area's element laid under the class `area`, behind one bool test.
        super::aura::lay_area(stage, s, me, l, who, dealt, events);
        if let Some(cap) = ride_cap {
            match who {
                Who::Enemy(i) if s.enemies[i].elite.is_none() => {
                    super::hit_boxes::drag_join(s, me, id, cap);
                }
                // An elite, a part and the boss resist: the pull's stagger value, once a pulse.
                _ => super::stun::fill(
                    stage,
                    s,
                    who,
                    me,
                    stage.tuning.stagger_values[1],
                    dealt,
                    events,
                ),
            }
        }
        if let Who::Enemy(i) = who {
            if l.pull.0 > 0 && s.enemies[i].elite.is_none() {
                pull_toward(stage, s, i, centre, l.pull);
            }
        }
        if let Some(proc) = l.proc_pct {
            if !s.players[me].runes.is_empty() {
                let at = s.at(who);
                super::runes::on_hit(stage, s, me, id, at, events, Some(proc));
            }
        }
    }
    damaged
}

/// Moves enemy `i` `pull` toward `centre`, never past it, held to the map (the move of the stage
/// skill's pull, for one displacement).
fn pull_toward(stage: &World, s: &mut State, i: usize, centre: Point, pull: Fx) {
    let e = &mut s.enemies[i];
    let dx = i64::from(centre.x.0) - i64::from(e.at.x.0);
    let dy = i64::from(centre.y.0) - i64::from(e.at.y.0);
    // Both are within the map and its margin, so the squares fit in 64 bits.
    let dist = i64::try_from((dx * dx + dy * dy).unsigned_abs().isqrt())
        .expect("the root of a sum that fits i64 fits i64");
    if dist == 0 {
        return;
    }
    let step = dist.min(i64::from(pull.0));
    e.at = stage.map().clamp(Point {
        x: e.at.x.saturating_add(Fx::from_wide(dx * step / dist)),
        y: e.at.y.saturating_add(Fx::from_wide(dy * step / dist)),
    });
}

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
