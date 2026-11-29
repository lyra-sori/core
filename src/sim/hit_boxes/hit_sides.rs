//! What a landed swing does to each target, in the hit-box pass.

use crate::event::{DomainEvent, HitKind};
use crate::id::EntityId;
use crate::sim::state::PlayerIdx;
use crate::sim::state::{Smash, State};
use crate::sim::world::AttackIndex;

use super::{Source, Swing, covers};
use crate::sim::World;
use crate::sim::entity::Who;
use crate::sim::grid::Grid;
use crate::sim::{Blame, Culprit, Shot, damage, hurt_player};

/// The targets the swing has hit, by ID.
pub(super) fn hits_of<'a>(s: &'a State, w: &Swing) -> &'a [(EntityId, u32)] {
    match w.source {
        Source::Run(i) => &s.runs[i].hits,
        Source::Zone(i) => &s.zones[i].hits,
    }
}

/// Whether the swing may hit `target` now, and if so, counts the hit.
fn take_hit(s: &mut State, w: &Swing, target: EntityId) -> bool {
    let tick = s.tick;
    let hits = match w.source {
        Source::Run(i) => &mut s.runs[i].hits,
        Source::Zone(i) => &mut s.zones[i].hits,
    };
    if w.once && !hits.is_empty() {
        return false;
    }
    match hits.binary_search_by_key(&target.0, |h| h.0.0) {
        Ok(i) => {
            let again = w
                .rehit_ticks
                .is_some_and(|k| tick >= hits[i].1.saturating_add(k));
            if again {
                hits[i].1 = tick;
            }
            again
        }
        Err(i) => {
            // The first hit of a run or a zone takes a list that has a room already, if one is
            // waiting: only the runs and zones that hit hold one, so the pool settles at the
            // most that hit at once and a steady tick allocates nothing (T1b).
            if hits.capacity() == 0 {
                *hits = s.scratch.take_hit_list();
            }
            hits.insert(i, (target, tick));
            true
        }
    }
}

fn shot(w: &Swing) -> Shot {
    Shot {
        at: w.area.centre,
        owner: w.owner,
        friendly: w.friendly,
        damage: w.damage,
        damage_type: w.damage_type,
        breaks_charge: w.breaks_charge,
        smash: w.smash,
        combo: w.combo,
        rune: w.rune,
        chain: false,
        dot: false,
    }
}

/// A player's own combo swing has hit the boss, or a part, while it is staggered: the step's flag
/// the encore's boss clause reads at the step's last active phase end. Called as the hit lands,
/// before that hit's own stagger fill, so a hit that itself staggers the boss does not count. A
/// companion's, a rune's and a skill's swing are not the player's combo swing. Cold: the caller
/// has checked `World::has_encore`.
#[inline(never)]
fn encore_boss_stamp(s: &mut State, w: &Swing) {
    if !w.combo || !crate::sim::stun::is_staggered(s, Who::Boss) {
        return;
    }
    let Some(me) = s.players.of_id(w.owner) else {
        return;
    };
    s.players[me].combat.step_flags |= crate::limits::STEP_FLAG_BOSS_STAGGERED;
}

/// A player's own combo swing of a knockdown step (its flag, stamped at the step's start) hit
/// regular enemy `i`: the knockdown lands, a fresh one carrying the rules' length. A companion's
/// swing has no player owner and a downed player's is refused inside. Cold: the caller has checked
/// `World::has_down_grant` and `has_down`.
#[inline(never)]
fn down_hit(stage: &World, s: &mut State, w: &Swing, i: usize, events: &mut Vec<DomainEvent>) {
    let Some(owner) = s.players.of_id(w.owner) else {
        return;
    };
    if s.players[owner].combat.step_flags & crate::limits::STEP_FLAG_KNOCKDOWN == 0 {
        return;
    }
    let after = stage.down_of(s, owner).map_or(0, |g| g.vulnerable_after);
    super::stun::land_knock_down(stage, s, owner, i, after, events);
}

/// A player's own combo swing of a knockdown step hit `target`, an elite, the boss or a part,
/// which resists the knockdown: the rules' knockdown value fills its gauge, once per landed hit
/// (a knockback smash's own resisted fill already holds it). Cold: the caller has checked
/// `World::has_stagger` and `has_down_grant`.
#[inline(never)]
fn knockdown_fill(
    stage: &World,
    s: &mut State,
    w: &Swing,
    target: Who,
    events: &mut Vec<DomainEvent>,
) {
    if !w.combo || !stage.has_down || matches!(w.smash, Some(Smash::Knockback(_))) {
        return;
    }
    let Some(owner) = s.players.of_id(w.owner) else {
        return;
    };
    if s.players[owner].combat.step_flags & crate::limits::STEP_FLAG_KNOCKDOWN == 0 {
        return;
    }
    let resists = match target {
        Who::Enemy(i) => s.enemies[i].elite.is_some() && s.enemies[i].hp > 0,
        _ => true,
    };
    if resists {
        super::stun::fill(
            stage,
            s,
            target,
            owner,
            stage.tuning.stagger_down,
            w.damage,
            events,
        );
    }
}

/// The percent of a swing's damage the second hit deals, when the swing is a player's own combo
/// swing of a second-hit step (its flag, stamped at the step's start). Cold: the caller has
/// checked `World::has_down_grant`.
#[inline(never)]
fn second_hit_scale(stage: &World, s: &State, w: &Swing) -> Option<u32> {
    let owner = s.players.of_id(w.owner)?;
    if s.players[owner].combat.step_flags & crate::limits::STEP_FLAG_SECOND_HIT == 0 {
        return None;
    }
    stage
        .down_of(s, owner)
        .map(|g| g.second_pct)
        .filter(|p| *p > 0)
}

/// The second hit on regular enemy `i`, down or inside its knockdown's window: `pct` percent of
/// the swing's damage (at least 1 when the swing deals any), through `damage`, so the down bonus
/// and `vulnerable` apply as to any smash hit on a downed enemy.
#[inline(never)]
fn second_hit(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    w: &Swing,
    i: usize,
    pct: u32,
    events: &mut Vec<DomainEvent>,
) {
    if w.damage == 0 {
        return;
    }
    let mut hit = shot(w);
    let scaled = u64::from(w.damage) * u64::from(pct) / 100;
    hit.damage = u32::try_from(scaled.max(1)).unwrap_or(u32::MAX);
    damage(stage, s, me, hit, Who::Enemy(i), events);
}

/// The cull's plan for a player's own combo swing `w` about to hit enemy `i`: none when the
/// owner is not a present player who is up, or the cull selects nothing. Cold: the caller has
/// checked `World::has_cull` and `w.combo`.
#[inline(never)]
fn cull_hook(
    stage: &World,
    s: &State,
    me: PlayerIdx,
    w: &Swing,
    i: usize,
) -> Option<crate::sim::player::CullPlan> {
    let owner = s.players.of_id(w.owner)?;
    if owner != me || !s.players[me].is_up() {
        return None;
    }
    let Source::Run(r) = w.source else {
        return None;
    };
    let full = super::is_full_gauge_run(stage, s, me, &s.runs[r]);
    crate::sim::player::cull_plan(stage, s, me, full, w.damage, i)
}

/// A player's own combo swing `w` has left enemy `i` dead (the hit's, or the cull's finish): one
/// soul for its owner when the owner is a present player who is up and the smash of its live combo
/// is `harvest`. A rune's run has no `combo`, a zone's swing is `Source::Zone`, a repeat never
/// reaches the hit pass. Cold: the caller has checked `World::has_harvest` or
/// `has_harvest_on_kill`, `w.combo`
/// and the enemy's 0 hit points.
#[inline(never)]
fn harvest_hook(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    w: &Swing,
    events: &mut Vec<DomainEvent>,
) {
    if s.players.of_id(w.owner) != Some(me) || !matches!(w.source, Source::Run(_)) {
        return;
    }
    // One soul a kill, whichever source names it.
    let smash = stage.has_harvest && crate::sim::player::harvest_smash(stage, s, me);
    let counter = stage.has_harvest_on_kill
        && crate::sim::player::counter_taken(stage, s, me).is_some_and(|g| g.harvest_on_kill);
    if smash || counter {
        crate::sim::kills::raise_soul(stage, s, me, events);
    }
}

/// The accent's spin ring: a player's own combo swing has just landed a hit (all of it resolved:
/// damage, cull, harvest, fills, flinch) on a step that is an accent and has not rung yet. The
/// step's ring bit is set before anything is dealt, so the ring's own hits and every later hit
/// of the step ring nothing more. A rune's, a skill's, a zone's or a companion's swing, a
/// downed or absent owner and a zero-damage swing start nothing. Cold: the caller has checked
/// `World::has_accent`.
#[inline(never)]
fn spin_hook(
    stage: &World,
    s: &mut State,
    w: &Swing,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    use crate::limits::{STEP_FLAG_ACCENT, STEP_FLAG_RING_DONE};
    if !w.combo || w.damage == 0 || s.players.of_id(w.owner) != Some(me) || !s.players[me].is_up() {
        return;
    }
    let flags = s.players[me].combat.step_flags;
    if flags & STEP_FLAG_ACCENT == 0 || flags & STEP_FLAG_RING_DONE != 0 {
        return;
    }
    if stage.accent_of(s, me).is_none_or(|a| a.spin.is_none()) {
        return;
    }
    s.players[me].combat.step_flags |= STEP_FLAG_RING_DONE;
    crate::sim::player::spin_ring(stage, s, me, w.damage, events);
}

/// A player's own combo swing has just landed a hit (all of it resolved) on a step of a style that
/// names `segment_burst`, and the step has not decided yet: a smash step spends the whole segments
/// the gauge holds as bursts round `at`, the target the hit landed on (`player::segments_land`),
/// which sets the step's bit before anything is dealt, so the step's later hits spend nothing; the
/// burnout adds its one burst round the player (`player::full_burst_land`), once. A
/// normal step, a rune's, a skill's, a zone's or a companion's swing, a downed or absent owner and
/// a zero-damage swing start nothing. Cold: the caller has checked `World::has_segments`.
#[inline(never)]
fn segment_hook(
    stage: &World,
    s: &mut State,
    w: &Swing,
    me: PlayerIdx,
    at: crate::fixed::Point,
    events: &mut Vec<DomainEvent>,
) {
    use crate::limits::STEP_FLAG_SEGMENTS_DONE;
    if !w.combo
        || w.damage == 0
        || !matches!(w.source, Source::Run(_))
        || s.players.of_id(w.owner) != Some(me)
        || !s.players[me].is_up()
        || s.players[me].combat.step_flags & STEP_FLAG_SEGMENTS_DONE != 0
        || stage.segment_of(s, me).is_none()
    {
        return;
    }
    let Source::Run(place) = w.source else {
        return;
    };
    // The burnout is told by its compiled attack: the Bike's gauge names no `per_smash_hit`, so
    // `Hits.full_attack` cannot tell it.
    if super::land::is_full_gauge_run(stage, s, me, &s.runs[place]) {
        crate::sim::player::full_burst_land(stage, s, me, w.damage, events);
    } else if crate::sim::player::last_press_smash(&s.players[me].combo) {
        crate::sim::player::segments_land(stage, s, me, at, w.damage, events);
    }
}

/// The hooks a landed hit runs once it has resolved, behind one test of the two flags so that a run
/// naming neither pays one branch: the accent's spin ring and the segment burst. Cold.
#[inline(never)]
fn hit_hooks(
    stage: &World,
    s: &mut State,
    w: &Swing,
    me: PlayerIdx,
    at: crate::fixed::Point,
    events: &mut Vec<DomainEvent>,
) {
    if stage.has_accent {
        spin_hook(stage, s, w, me, events);
    }
    if stage.has_segments {
        segment_hook(stage, s, w, me, at, events);
    }
}

/// The boss, its parts and the enemies, in entity-ID order. An invulnerable boss shields its
/// parts, as it does from orbs.
pub(super) fn hit_enemy_side(
    stage: &World,
    s: &mut State,
    grid: &Grid,
    w: &Swing,
    (bits, found): (&mut Vec<u64>, &mut Vec<usize>),
    events: &mut Vec<DomainEvent>,
) {
    // The player who made the swing; a companion's swing is the run's first player's (the stage's
    // companions belong to no player).
    let me = super::hitter(s, w.owner);
    // The drag form this swing is of (its cap, 0 for none) and whether it is the smash form.
    let (drag, drag_smash) = if stage.has_drags && w.combo {
        drag_form(stage, s, me)
    } else {
        (0, false)
    };
    let mut snapped = 0u8;
    if let Some((def, boss)) = s.boss_pair(stage) {
        if boss.invulnerable == 0 {
            let (id, at, radius) = (boss.id, boss.at, def.radius.0);
            if boss.hp > 0 && covers(w, at, radius) && take_hit(s, w, id) {
                if stage.has_encore {
                    encore_boss_stamp(s, w);
                }
                let c = counterable(stage, s, me, w, id);
                damage(stage, s, me, shot(w), Who::Boss, events);
                super::stun::counter_bonus_stun(
                    stage,
                    s,
                    me,
                    (Who::Boss, w.combo),
                    c,
                    w.damage,
                    events,
                );
                if stage.has_stagger {
                    stagger_by(stage, s, me, w, Who::Boss, events);
                    resisted_move_fills(stage, s, me, w, (Who::Boss, drag), events);
                    if stage.has_down_grant {
                        knockdown_fill(stage, s, w, Who::Boss, events);
                    }
                }
                if stage.has_accent | stage.has_segments {
                    hit_hooks(stage, s, w, me, at, events);
                }
            }
            let parts = s.boss.as_ref().map_or(0, |b| b.parts.len());
            for i in 0..parts {
                let Some(part) = s.boss.as_ref().map(|b| &b.parts[i]) else {
                    break;
                };
                let (id, hp, radius) = (part.id, part.hp, part.radius);
                if hp > 0 && covers(w, s.at(Who::BossPart(i)), radius) && take_hit(s, w, id) {
                    if stage.has_encore {
                        encore_boss_stamp(s, w);
                    }
                    let owner = s.boss_state().id;
                    let c = counterable(stage, s, me, w, owner);
                    // The breaker's factor on a smash step's hit on a part.
                    let mut part_shot = shot(w);
                    part_shot.damage =
                        super::player::breaker_part(stage, s, me, w.combo, part_shot.damage);
                    damage(stage, s, me, part_shot, Who::BossPart(i), events);
                    super::stun::counter_bonus_stun(
                        stage,
                        s,
                        me,
                        (Who::BossPart(i), w.combo),
                        c,
                        w.damage,
                        events,
                    );
                    if stage.has_stagger {
                        stagger_by(stage, s, me, w, Who::BossPart(i), events);
                        resisted_move_fills(stage, s, me, w, (Who::BossPart(i), drag), events);
                        if stage.has_down_grant {
                            knockdown_fill(stage, s, w, Who::BossPart(i), events);
                        }
                    }
                    if stage.has_accent | stage.has_segments {
                        let at = s.at(Who::BossPart(i));
                        hit_hooks(stage, s, w, me, at, events);
                    }
                }
            }
        }
    }
    grid.within(w.area.centre, w.area.radius, bits, found);
    // A swing that never hits a target again (a zone, or a hit box with no `rehit_ticks`) passes
    // over the ones it has hit with nothing else to find out, so those are told from its hit
    // list, sorted by ID like `found`, with a cursor that only moves forward. A cursor that has
    // gone past a target only sends it down the full path, which decides alone.
    // A player's own combo swing of a second-hit step: the percent its hits on a downed enemy
    // deal again, once per landing of the swing's hit list.
    let second = if stage.has_down_grant && w.combo {
        second_hit_scale(stage, s, w)
    } else {
        None
    };
    let hit_once = w.rehit_ticks.is_none() && !w.once;
    let mut seen = 0;
    for &i in found.iter() {
        let e = &s.enemies[i];
        let (id, at, hp) = (e.id, e.at, e.hp);
        if hit_once {
            let hits = hits_of(s, w);
            while seen < hits.len() && hits[seen].0.0 < id.0 {
                seen += 1;
            }
            if hits.get(seen).is_some_and(|h| h.0 == id) {
                continue;
            }
        }
        let radius = stage.defs.agent(e.def).radius.0;
        // The first landing of this swing on the enemy, and whether it is down before the hit's
        // own knockdown (the state is read before the hit).
        let (first_landing, was_down) = match second {
            Some(_) => (
                !hits_of(s, w).iter().any(|h| h.0 == id),
                super::stun::exposed(e),
            ),
            None => (false, false),
        };
        // A shrine is not hurt, nor a mimic in disguise: the hit passes through them.
        if hp > 0
            && e.shrine.is_none()
            && !e.hidden()
            && covers(w, at, radius)
            && take_hit(s, w, id)
        {
            let c = counterable(stage, s, me, w, id);
            // The cull reads the enemy before the hit's own damage lands, and finishes it after.
            let plan = if stage.has_cull && w.combo {
                cull_hook(stage, s, me, w, i)
            } else {
                None
            };
            let mut hit = shot(w);
            if let Some(p) = &plan {
                hit.damage = p.damage;
            }
            damage(stage, s, me, hit, Who::Enemy(i), events);
            if let Some(p) = plan {
                crate::sim::player::cull_after(stage, s, me, p, i, events);
            }
            // The harvest: a smash kill of the owner's own combo, by the hit or by the cull.
            if (stage.has_harvest || stage.has_harvest_on_kill) && w.combo && s.enemies[i].hp == 0 {
                harvest_hook(stage, s, me, w, events);
            }
            // The snip: an elite the hit left standing takes the phase's `vulnerable`, after the
            // hit's own damage and before the steps below, so a later one sees it.
            if let (true, Some(v)) = (w.combo, w.vulnerable) {
                crate::sim::stun::snip_vulnerable(s, me, i, v, events);
            }
            if let Some(pct) = second {
                if first_landing && was_down && s.enemies[i].hp > 0 {
                    second_hit(stage, s, me, w, i, pct, events);
                }
            }
            if w.combo
                && w.smash.is_none()
                && s.players[me].combat.step_flags & crate::limits::STEP_FLAG_NORMAL_PULL != 0
            {
                normal_pull_hit(stage, s, me, i);
            }
            // The style's knockdown runs before the base smash's, whatever that is.
            if w.combo && stage.has_down_grant && stage.has_down {
                down_hit(stage, s, w, i, events);
            }
            match w.smash {
                Some(Smash::Pull(pull)) => super::pull_enemy(stage, s, me, i, pull),
                Some(Smash::Knockback(push)) => {
                    super::knock_enemy(stage, s, me, i, push);
                    // C09: the knockback also knocks a regular enemy down, when the rules name it.
                    if stage.has_down {
                        super::stun::knock_down(stage, s, me, i, events);
                    }
                }
                _ => {}
            }
            if drag != 0 {
                let centre = w.area.centre;
                drag_hit(stage, s, me, i, (drag, drag_smash), (centre, &mut snapped));
            }
            // C05: the smash that hit it in a counterable wind-up counters the attack, after the
            // smash's own stun, pull and knockback have landed.
            super::stun::counter_bonus_stun(
                stage,
                s,
                me,
                (Who::Enemy(i), w.combo),
                c,
                w.damage,
                events,
            );
            // C03, C04: a combo hit fills an elite's gauge, and a pull or a knockback it resists
            // fills it more.
            if stage.has_stagger {
                stagger_by(stage, s, me, w, Who::Enemy(i), events);
                resisted_move_fills(stage, s, me, w, (Who::Enemy(i), drag), events);
                if stage.has_down_grant {
                    knockdown_fill(stage, s, w, Who::Enemy(i), events);
                }
            }
            // C02: a combo hit that deals the enemy's poise makes it flinch; a smash's own stun
            // (applied inside `damage`) has already won.
            if w.combo
                && stage.tuning.flinch_ticks > 0
                && stage.defs.agent(s.enemies[i].def).poise.is_some()
            {
                flinch_by(stage, s, me, i, w, events);
            }
            if stage.has_accent | stage.has_segments {
                hit_hooks(stage, s, w, me, at, events);
            }
        }
    }
}

/// C05: the attack of `owner` that a combo hit of `me`'s counters, if it does: the rules flag some
/// phase, the swing is a combo hit of a smash step of an up player (not a rune's, an echo's or a
/// zone's), and `owner` is in a counterable wind-up. Read before the hit, so that a target the
/// hit kills is not countered. One flag read when no phase is flagged.
#[inline(always)]
fn counterable(
    stage: &World,
    s: &State,
    me: PlayerIdx,
    w: &Swing,
    owner: EntityId,
) -> Option<AttackIndex> {
    if !stage.has_counter {
        return None;
    }
    counterable_slow(stage, s, me, w, owner)
}

#[inline(never)]
fn counterable_slow(
    stage: &World,
    s: &State,
    me: PlayerIdx,
    w: &Swing,
    owner: EntityId,
) -> Option<AttackIndex> {
    if w.combo
        && w.rune.is_none()
        && s.players[me].is_up()
        && super::player::last_press_smash(&s.players[me].combo)
    {
        super::attacks::counterable_run(stage, s, owner)
    } else {
        None
    }
}

/// C03: a combo hit of `me`'s adds the stagger its phase names, else the rules' for a smash step,
/// to the gauge of `target` (the boss, one of its parts or an elite), when it is still alive.
/// Rune hits, echoes, bursts, damage-over-time ticks, orbs and zones are no combo hit.
fn stagger_by(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    w: &Swing,
    target: Who,
    events: &mut Vec<DomainEvent>,
) {
    // A part that this hit broke still fills its boss's gauge: the fill tests the boss alive.
    let alive = matches!(target, Who::BossPart(_)) || s.is_alive(target);
    if !stage.has_stagger || !w.combo || !alive {
        return;
    }
    let value = w
        .stagger
        .unwrap_or(if super::player::last_press_smash(&s.players[me].combo) {
            stage.tuning.stagger_smash
        } else {
            0
        });
    // The Staff's crescendo enlarges a combo smash's own fill, before the fill's other factors.
    let value = match super::player::crescendo_held(stage, s, me) {
        Some(held) => u32::try_from(
            u64::from(value) * u64::from(100u32.saturating_add(held.stagger_pct)) / 100,
        )
        .unwrap_or(u32::MAX),
        None => value,
    };
    super::stun::fill(stage, s, target, me, value, w.damage, events);
}

/// C04: the pull or the knockback of a smash that hit `target`, an elite, the boss or a part,
/// which resists it whole, fills its gauge by the rules' value of that kind.
fn resisted_move_fills(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    w: &Swing,
    (target, drag): (Who, u8),
    events: &mut Vec<DomainEvent>,
) {
    let value = match w.smash {
        Some(Smash::Pull(_)) => stage.tuning.stagger_values[1],
        // A knockback that would have knocked a regular enemy down adds the knockdown's value.
        Some(Smash::Knockback(_)) => {
            stage.tuning.stagger_values[2]
                + if stage.has_down {
                    stage.tuning.stagger_down
                } else {
                    0
                }
        }
        // A drag form's hit carries a regular enemy and is resisted whole like a pull.
        _ if drag != 0 => stage.tuning.stagger_values[1],
        _ => return,
    };
    let resists = match target {
        Who::Enemy(i) => s.enemies[i].elite.is_some() && s.enemies[i].hp > 0,
        _ => true,
    };
    if w.combo && resists {
        super::stun::fill(stage, s, target, me, value, w.damage, events);
    }
}

/// The poise damage of a combo hit of `me`'s: the phase's own, else the rules' for the press kind
/// (an A step or a smash step, read from the combo the running step still names). A downed or
/// out player's hit deals none.
fn flinch_by(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    i: usize,
    w: &Swing,
    events: &mut Vec<DomainEvent>,
) {
    if !s.players[me].is_up() {
        return;
    }
    let poise_damage =
        w.poise_damage
            .unwrap_or(if super::player::last_press_smash(&s.players[me].combo) {
                stage.tuning.poise_damage_b
            } else {
                stage.tuning.poise_damage_a
            });
    let poise_damage = super::player::breaker_poise(stage, s, me, poise_damage);
    let source = s.players.id(me);
    super::stun::flinch(stage, s, i, poise_damage, source, events);
}

/// Every player in the party that the swing covers, in slot order, unless it is invulnerable:
/// each is hurt once.
pub(super) fn hit_players_side(
    stage: &World,
    s: &mut State,
    w: &Swing,
    events: &mut Vec<DomainEvent>,
) {
    for me in s.players.indices() {
        let id = s.players.id(me);
        let p = &s.players[me];
        if p.invulnerable > 0 {
            if p.combat.perfect_window > 0 && covers(w, p.at, stage.tuning.player_radius) {
                super::player::near_miss(stage, s, me, events);
            }
            continue;
        }
        if p.hp > 0 && covers(w, p.at, stage.tuning.player_radius) && take_hit(s, w, id) {
            let by = match w.source {
                Source::Run(i) => Blame {
                    kind: HitKind::Attack,
                    by: Culprit::Run(s.runs[i].attack),
                },
                Source::Zone(i) => Blame::of_program(HitKind::Zone, s.zones[i].program),
            };
            hurt_player(stage, s, me, super::aided(stage, s, shot(w)), by, events);
        }
    }
}

/// The companions in ID order, each hurt once however many players there are.
pub(super) fn hit_companions_side(
    stage: &World,
    s: &mut State,
    w: &Swing,
    events: &mut Vec<DomainEvent>,
) {
    for i in 0..s.companions.len() {
        let c = &s.companions[i];
        let (id, at, hp) = (c.id, c.at, c.hp);
        let radius = stage.defs.agent(c.def).radius.0;
        if hp > 0 && covers(w, at, radius) && take_hit(s, w, id) {
            // An enemy's hit on a companion reads no player (it neither crits nor echoes).
            damage(
                stage,
                s,
                PlayerIdx::SOLO,
                super::aided(stage, s, shot(w)),
                Who::Companion(i),
                events,
            );
        }
    }
}

/// A normal step stamped with the pull bit hit regular enemy `i`: it is drawn toward its player
/// by the spirit's numbers (`SpiritGrant::normal_pull_at`), as a smash's pull draws it. An elite
/// is not pulled and the boss and its parts have no arm here; none of them takes the stagger a
/// smash's pull gives (this hit is not a smash). Cold: only a step with the bit set.
#[inline(never)]
fn normal_pull_hit(stage: &World, s: &mut State, me: PlayerIdx, i: usize) {
    let level = s.players[me].combat.spirit_level;
    if let Some(pull) = stage.spirit_of(s, me).and_then(|g| g.normal_pull_at(level)) {
        super::pull_enemy(stage, s, me, i, pull);
    }
}

/// The drag form player `me`'s combo swing is of, as (cap, smash form): the evade attack (a path
/// that began in the dash branch) when the grant names it, else a smash step when it names the
/// smash; (0, false) for none, for a style with no drag and for a player who is not up.
#[inline(never)]
fn drag_form(stage: &World, s: &State, me: PlayerIdx) -> (u8, bool) {
    let Some(g) = stage.drag_of(s, me).filter(|_| s.players[me].is_up()) else {
        return (0, false);
    };
    let c = &s.players[me].combo;
    if c.dash && g.evade_attack {
        (g.cap, false)
    } else if crate::sim::player::last_press_smash(c) && g.smash {
        (g.cap, true)
    } else {
        (0, false)
    }
}

/// A drag form's hit on enemy `i`, after its damage: a living regular enemy joins the carried
/// list (evade attack) or, for the smash form, snaps to the swing's impact point with no move
/// order left, at most `cap` of them a landing pass. An elite and a dead enemy are left alone.
#[inline(never)]
fn drag_hit(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    i: usize,
    (cap, smash): (u8, bool),
    (centre, snapped): (crate::fixed::Point, &mut u8),
) {
    let e = &mut s.enemies[i];
    if e.hp == 0 || e.elite.is_some() {
        return;
    }
    if !smash {
        let id = e.id;
        super::drag_join(s, me, id, cap);
    } else if *snapped < cap {
        *snapped += 1;
        e.at = stage.map().clamp(centre);
        e.order = None;
    }
}
