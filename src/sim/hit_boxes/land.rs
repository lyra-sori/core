//! The pass and the orb clear of the hit-box pass.

use crate::attack::PhaseKind;
use crate::event::{DomainEvent, HitKind};
use crate::fixed::Fx;
use crate::limits::STEP_FLAG_OUTER_PAID;
use crate::sim::state::{PlayerIdx, State};

use super::{
    Line, Source, Swing, active_swings, covers, hit_companions_side, hit_enemy_side,
    hit_players_side, hits_of, sort_swings, zone_swings,
};
use crate::sim::World;
use crate::sim::grid::Grid;
use crate::sim::scratch::{RunEnd, Scratch};
use crate::sim::{Blame, Shot, enemy_grid, hurt_player};

/// Every active hit box hurts what it covers. `grid` is the enemy grid, built here if a
/// friendly hit box needs it and left for the orbs after.
// Kept out of `sim::step`, so the tick-cost gate measures the rules, not the inliner
// (ADR-SIM-5).
#[inline(never)]
pub(in crate::sim) fn resolve(
    stage: &World,
    s: &mut State,
    grid: &mut Option<Grid>,
    events: &mut Vec<DomainEvent>,
) {
    let mut swings = std::mem::take(&mut s.scratch.swings);
    let mut found = std::mem::take(&mut s.scratch.found);
    let mut bits = std::mem::take(&mut s.scratch.found_bits);
    if stage.has_drags {
        drop_carried(stage, s, events);
    }
    active_swings(stage, s, &mut swings);
    sort_swings(&mut swings);
    // The zones land after the hit boxes, in the order they were placed.
    zone_swings(s, &mut swings);
    if !s.orbs.is_empty() {
        for me in s.players.indices() {
            break_orbs(stage, s, me, &swings, events);
        }
        if stage.has_gauge && stage.tuning.orb_clear_radius > 0 {
            clear_orbs(stage, s, events);
        }
    }
    land(stage, s, grid, &swings, (&mut bits, &mut found), events);
    if swings.iter().any(|w| w.once) {
        super::attacks::retain_runs(s, |r| r.homing.is_none() || r.hits.is_empty());
        s.move_index.rebuild(stage, &s.runs);
    }
    s.scratch.swings = swings;
    s.scratch.found = found;
    s.scratch.found_bits = bits;
}

/// Puts enemy `id` in `me`'s carried list (ascending, at most `cap` and `MAX_DRAGGED`) unless the
/// list holds it, is full, or a lower player index already carries it; a higher index's hold is
/// taken over (ADR-SIM-9: the lowest player wins a contest). Cold: only a drag grant gets here.
#[inline(never)]
pub(in crate::sim) fn drag_join(s: &mut State, me: PlayerIdx, id: crate::id::EntityId, cap: u8) {
    let n = id.0;
    if s.players[me].dragged.binary_search(&n).is_ok() {
        return;
    }
    if s.players
        .indices()
        .any(|o| o.get() < me.get() && s.players[o].dragged.binary_search(&n).is_ok())
    {
        return;
    }
    let room = usize::from(cap.min(crate::limits::MAX_DRAGGED));
    if s.players[me].dragged.len() >= room {
        return;
    }
    for o in s.players.indices().filter(|o| o.get() > me.get()) {
        if let Ok(at) = s.players[o].dragged.binary_search(&n) {
            s.players[o].dragged.remove(at);
        }
    }
    let list = &mut s.players[me].dragged;
    list.push(n);
    let mut k = list.len() - 1;
    while k > 0 && list[k - 1] > list[k] {
        list.swap(k - 1, k);
        k -= 1;
    }
}

/// Whether `me` is carrying this tick: the ride runs, or the owner's evade attack (a combo run of a
/// path that began in the dash branch) has a hit-box active phase not yet finished. Read where the
/// carry is made (the end of `player::update`) and where the list is dropped (`resolve`), after
/// the tick's release, `ends_on` and press have run, so a press of A or B hands the ride's list
/// to the swing with no gap. A style with no drag, a downed or an out player carries nobody.
pub(in crate::sim) fn carrying(stage: &World, s: &State, me: PlayerIdx) -> bool {
    let p = &s.players[me];
    if !p.is_up() || stage.drag_of(s, me).is_none() {
        return false;
    }
    if p.combat.ride_left > 0 {
        return true;
    }
    let owner = s.players.id(me);
    p.combo.dash
        && s.runs.iter().any(|r| {
            r.owner == owner
                && r.slot == crate::sim::player::COMBO_SLOT
                && (r.phase as usize..super::attacks::phase_count(stage, r)).any(|i| {
                    let phase = super::attacks::phase(stage, r, i);
                    phase.kind == PhaseKind::Active && phase.hit_box().is_some()
                })
        })
}

/// Moves each enemy `me` carries by the rider's displacement of this tick (`from` is where the
/// rider stood at the start of `update`), held to the map. Only while `carrying`: on the tick a
/// ride ends the rider walks off alone and the foes stay where the tick before left them.
#[inline(never)]
pub(in crate::sim) fn carry_dragged(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    from: crate::fixed::Point,
) {
    if !carrying(stage, s, me) {
        return;
    }
    let at = s.players[me].at;
    let (dx, dy) = (Fx(at.x.0 - from.x.0), Fx(at.y.0 - from.y.0));
    for k in 0..s.players[me].dragged.len() {
        let n = s.players[me].dragged[k];
        if let Some(crate::sim::entity::Who::Enemy(i)) = s.find(crate::id::EntityId(n)) {
            let e = &mut s.enemies[i];
            e.at = stage.map().clamp(crate::fixed::Point {
                x: e.at.x.saturating_add(dx),
                y: e.at.y.saturating_add(dy),
            });
        }
    }
}

/// The top of the hit pass: each carried list loses the enemies that are dead or gone, and is
/// dropped, the foes where they stand, when its player is no longer carrying; with `drop_down`,
/// an up rider knocks each living one down (the rules' knockdown, C09). Cold: runs only when a
/// style names a drag, and does nothing for an empty list.
#[inline(never)]
fn drop_carried(stage: &World, s: &mut State, events: &mut Vec<DomainEvent>) {
    for me in s.players.indices() {
        if s.players[me].dragged.is_empty() {
            continue;
        }
        let mut list = s.players[me].dragged;
        list.retain(|n| {
            matches!(s.find(crate::id::EntityId(*n)),
                Some(crate::sim::entity::Who::Enemy(i)) if s.enemies[i].hp > 0)
        });
        s.players[me].dragged = list;
        if carrying(stage, s, me) {
            continue;
        }
        let knock = s.players[me].is_up()
            && stage.has_down
            && stage.drag_of(s, me).is_some_and(|g| g.drop_down);
        if knock {
            for k in 0..list.len() {
                if let Some(crate::sim::entity::Who::Enemy(i)) =
                    s.find(crate::id::EntityId(list[k]))
                {
                    super::stun::knock_down(stage, s, me, i, events);
                }
            }
        }
        s.players[me].dragged.clear();
    }
}

/// The cage beams, then every swing, one after another over the runs the pass collected them
/// from.
pub(super) fn land(
    stage: &World,
    s: &mut State,
    grid: &mut Option<Grid>,
    swings: &[Swing],
    (bits, found): (&mut Vec<u64>, &mut Vec<usize>),
    events: &mut Vec<DomainEvent>,
) {
    // A run that ends in the pass (a player down, a hold broken, a stun) is ended after the
    // last swing, so the places the swings hold stay valid (ADR-SIM-7).
    s.scratch.ends_pinned = Some(s.runs.len());
    if s.next_orb_group > 0 {
        // A beam's `last_hit` is shared, so a beam hurts at most one player per `rehit_ticks`,
        // the lowest slot first.
        for me in s.players.indices() {
            cage_beams(stage, s, me, events);
        }
    }
    let (gauge, tempo, size) = (stage.has_gauge, stage.has_tempo, stage.has_size_stacks);
    for w in swings {
        if w.friendly {
            let grid = grid.get_or_insert_with(|| enemy_grid(stage, s));
            debug_assert_eq!(
                s.scratch.rune_fires, 0,
                "a swing starts with no rune counted"
            );
            hit_enemy_side(stage, s, grid, w, (bits, found), events);
            if (gauge || tempo || size) && w.combo {
                // The enemies this swing hit now, each counted once: the weapon gauge's fill,
                // the combo tempo's stack and a smash's size stack.
                let tick = s.tick;
                let n = u32::try_from(hits_of(s, w).iter().filter(|h| h.1 == tick).count())
                    .unwrap_or(u32::MAX);
                if gauge {
                    let hits = super::player::Hits {
                        n,
                        outer: outer_hit(stage, s, w),
                        full_attack: is_full_attack(stage, s, w),
                        fired: std::mem::take(&mut s.scratch.rune_fires),
                    };
                    super::player::gauge_from_hits(stage, s, w.owner, hits, events);
                }
                if tempo {
                    super::player::tempo_from_hits(stage, s, w.owner, n, events);
                }
                if size {
                    size_stack_hit(stage, s, w, n, events);
                }
            }
            if stage.tuning.sweep_min_enemies > 0 && w.combo {
                sweep_from_hits(stage, s, w, events);
            }
        } else {
            hit_players_side(stage, s, w, events);
            hit_companions_side(stage, s, w, events);
        }
    }
    apply_ends(stage, s);
}

/// The combo swing `w` hit `n` targets this tick: a smash step's size stack. The full-gauge
/// attack is the vortex's opening, not a smash hit, and adds none (it is told apart here, where
/// the run is at hand). Cold: only for a run whose weapon names size stacks.
#[inline(never)]
fn size_stack_hit(
    stage: &World,
    s: &mut State,
    w: &super::swings::Swing,
    n: u32,
    events: &mut Vec<DomainEvent>,
) {
    let Some(me) = s.players.of_id(w.owner) else {
        return;
    };
    let Source::Run(i) = w.source else {
        return;
    };
    let full = is_full_gauge_run(stage, s, me, &s.runs[i]);
    super::player::size_from_hits(stage, s, me, n, full, events);
}

/// Whether the combo swing `w` hit, this tick, an enemy beyond half of its step's reach, while
/// its player's gauge names `outer_half_pct`, the step is a normal one and its bonus is not yet
/// paid (`STEP_FLAG_OUTER_PAID` clear). Cold: it looks the run's phase up a second time, on each
/// hitting tick of such a step until the bonus is paid, and a pack with no such gauge returns at
/// the first test. A target is its centre, whoever it is (an enemy, an elite, the boss or a part).
#[inline(never)]
fn outer_hit(stage: &World, s: &State, w: &super::swings::Swing) -> bool {
    let Some(me) = s.players.of_id(w.owner) else {
        return false;
    };
    let p = &s.players[me];
    if p.combat.step_flags & STEP_FLAG_OUTER_PAID != 0
        || super::player::last_press_smash(&p.combo)
        || !stage
            .gauge_of(s, me)
            .is_some_and(|g| g.outer_half_pct > 0 && g.per_step > 0)
    {
        return false;
    }
    let Source::Run(i) = w.source else {
        return false;
    };
    let r = &s.runs[i];
    let phase = super::attacks::phase(stage, r, r.phase as usize);
    let (Some(h), Some(owner)) = (phase.hit_box(), s.find(r.owner)) else {
        return false;
    };
    let from = super::swings::origin_of(s, r, h, owner);
    let tick = s.tick;
    hits_of(s, w)
        .iter()
        .filter(|hit| hit.1 == tick)
        .any(|hit| centre_of(s, hit.0).is_some_and(|at| super::swings::outer_half(h, from, at)))
}

/// Whether `w` is the full-gauge attack of its player, which never fills. Told only for a gauge
/// that names `per_smash_hit` (the one fill a smash press could otherwise draw from its own
/// spend), so a pack without it pays one test.
fn is_full_attack(stage: &World, s: &State, w: &Swing) -> bool {
    let Some(me) = s.players.of_id(w.owner) else {
        return false;
    };
    let Source::Run(i) = w.source else {
        return false;
    };
    stage.gauge_of(s, me).is_some_and(|g| g.per_smash_hit > 0)
        && is_full_gauge_run(stage, s, me, &s.runs[i])
}

/// Where the target `id` stands: a boss part is found by its ID even when this tick's hit has
/// just broken it, as the enemies of a tick stay in place until the dead are removed.
fn centre_of(s: &State, id: crate::id::EntityId) -> Option<crate::fixed::Point> {
    let part = s
        .boss
        .iter()
        .flat_map(|b| &b.parts)
        .position(|p| p.id == id);
    match part {
        Some(i) => Some(s.at(crate::sim::entity::Who::BossPart(i))),
        None => s.find(id).map(|who| s.at(who)),
    }
}

/// The crowd sweep (ADR-SIM-9 points 3 and 4): a combo swing records each distinct regular enemy
/// or elite its hit boxes hit, across all its phases, in its player's `sweep_hits` (ascending, at
/// most `MAX_SWEEP_COUNT`), and sets the sweep once, when the record's length reaches the rules'
/// `sweep_min_enemies`. The record is emptied on the swing's first boxed active tick, before that
/// tick's hits go in. The full-gauge attack, an on-hit rune's run, a skill's, a zone's and a
/// downed player's swing are not swings of the sweep, and leave the record as it was: it holds the
/// last swing's enemies until the next swing begins or the player goes down. Kept out of `land` so the common path pays
/// one test.
#[inline(never)]
fn sweep_from_hits(stage: &World, s: &mut State, w: &Swing, events: &mut Vec<DomainEvent>) {
    let Source::Run(place) = w.source else {
        return;
    };
    let Some(me) = s.players.of_id(w.owner) else {
        return;
    };
    if !s.players[me].is_up() || is_full_gauge_run(stage, s, me, &s.runs[place]) {
        return;
    }
    if s.runs[place].tick == 0 && swing_begins(stage, &s.runs[place]) {
        s.players[me].sweep_hits.clear();
    }
    let tick = s.tick;
    let before = u32::try_from(s.players[me].sweep_hits.len()).unwrap_or(u32::MAX);
    for k in 0..s.runs[place].hits.len() {
        let (id, stamp) = s.runs[place].hits[k];
        let part = s
            .boss
            .as_ref()
            .is_some_and(|b| b.id == id || b.parts.iter().any(|p| p.id == id));
        if stamp != tick || part {
            continue;
        }
        let record = &mut s.players[me].sweep_hits;
        if let Err(at) = record.binary_search_by_key(&id.0, |e| e.0) {
            if record.len() >= usize::from(crate::limits::MAX_SWEEP_COUNT) {
                break;
            }
            record.insert(at, id);
        }
    }
    let (after, key) = (
        u32::try_from(s.players[me].sweep_hits.len()).unwrap_or(u32::MAX),
        stage.tuning.sweep_min_enemies,
    );
    if before < key && key <= after {
        events.push(DomainEvent::SweepSet {
            player: me,
            count: after,
        });
        if stage.has_segments {
            super::player::sweep_refund(stage, s, me, events);
        }
    }
}

/// Whether run `r`, on its phase's first tick, begins its swing: no earlier phase of its attack
/// is active with a hit box. Not `first_active`: after a gap, a later group of active phases
/// still belongs to the same swing.
fn swing_begins(stage: &World, r: &super::state::AttackRun) -> bool {
    (0..r.phase as usize).all(|i| {
        let p = super::attacks::phase(stage, r, i);
        !(p.kind == PhaseKind::Active && p.hit_box().is_some())
    })
}

/// Ends the runs that ended during the pass, in the order they were asked for, among the runs
/// that existed when it began: a run a hit started in the pass is not touched.
pub(in crate::sim) fn apply_ends(stage: &World, s: &mut State) {
    let pinned = s.scratch.ends_pinned.take().unwrap_or(s.runs.len());
    if s.scratch.ends_pending.is_empty() {
        return;
    }
    let ends = std::mem::take(&mut s.scratch.ends_pending);
    let (tick, mut at) = (s.tick, 0);
    s.runs.retain_mut(|r| {
        let place = at;
        at += 1;
        let ended = place < pinned
            && ends.iter().any(|e| match *e {
                RunEnd::Slot(owner, slot) => r.owner == owner && r.slot == slot,
                RunEnd::All(owner) | RunEnd::Cancel(owner) => r.owner == owner,
            });
        if ended {
            // A cancel cools a channelled run's token, once however many ends asked.
            let cancelled = ends.contains(&RunEnd::Cancel(r.owner));
            if let Some(pool) = cancelled
                .then(|| super::attacks::cancelled_token(stage, r))
                .flatten()
            {
                super::attacks::cool_into(&mut s.ranged_cooling, tick, stage, pool);
            }
            Scratch::recycle_hits(&mut s.scratch.hit_lists, std::mem::take(&mut r.hits));
        }
        !ended
    });
    s.move_index.rebuild(stage, &s.runs);
    let mut ends = ends;
    ends.clear();
    s.scratch.ends_pending = ends;
}

/// A breakable enemy orb that a hit box of the main character covers is removed, with no burst,
/// and reported once (core Z2, C24). It is gone before the orbs land, so it hurts nobody this
/// tick.
pub(super) fn break_orbs(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    swings: &[Swing],
    events: &mut Vec<DomainEvent>,
) {
    let owner = s.players.id(me);
    let mine = |w: &&Swing| w.friendly && w.owner == owner;
    s.orbs.retain(|b| {
        if !b.breakable {
            return true;
        }
        let hit = swings
            .iter()
            .filter(mine)
            .any(|w| covers(w, b.at, stage.tuning.orb_radius));
        if hit {
            events.push(DomainEvent::OrbBroken {
                owner: b.owner,
                at: b.at,
                player: Some(me),
            });
        }
        !hit
    });
}

/// The full-gauge smash's clear: on the first active tick of a player's full-gauge attack every
/// breakable orb within the run rules' `orb_clear_radius` of that player's centre (edge included)
/// is removed, with the same event as a broken orb and no burst. The attack is told by its
/// compiled index, which the pack check keeps apart from every attack of the base tree. One
/// player's clear is the party's. Zones and unbreakable orbs stay.
fn clear_orbs(stage: &World, s: &mut State, events: &mut Vec<DomainEvent>) {
    for me in s.players.indices() {
        let starting = s
            .runs
            .iter()
            .any(|r| is_full_gauge_run(stage, s, me, r) && r.tick == 0 && first_active(stage, r));
        if !starting {
            continue;
        }
        break_orbs_within(s, me, stage.tuning.orb_clear_radius.into(), events);
    }
}

/// Removes every breakable orb whose centre is within `radius` (1/256 px, edge included) of
/// player `me`'s centre, one `OrbBroken` each and no burst. The one loop of the full-gauge clear
/// and of a counter's bullet clear. Zones and unbreakable orbs stay.
pub(in crate::sim) fn break_orbs_within(
    s: &mut State,
    me: PlayerIdx,
    radius: i64,
    events: &mut Vec<DomainEvent>,
) {
    let from = s.players[me].at;
    s.orbs.retain(|b| {
        let (dx, dy) = (
            i64::from(b.at.x.0) - i64::from(from.x.0),
            i64::from(b.at.y.0) - i64::from(from.y.0),
        );
        let cleared = b.breakable && dx * dx + dy * dy <= radius * radius;
        if cleared {
            events.push(DomainEvent::OrbBroken {
                owner: b.owner,
                at: b.at,
                player: Some(me),
            });
        }
        !cleared
    });
}

/// Whether `r` is player `me`'s full-gauge attack, told by its compiled index (a combo-slot run
/// of that player; the pack check keeps the index apart from every attack of the base tree).
pub(in crate::sim) fn is_full_gauge_run(
    stage: &World,
    s: &State,
    me: PlayerIdx,
    r: &super::state::AttackRun,
) -> bool {
    // The cheap tests first: most runs of a tick are not this player's combo run.
    // The soundwave of a joined stored release runs in the side slot.
    if r.owner != s.players.id(me)
        || (r.slot != super::player::COMBO_SLOT && r.slot != super::player::FULL_GAUGE_SLOT)
    {
        return false;
    }
    let Some(crate::expertise::Gauge {
        spend: crate::expertise::GaugeSpend::FullSmash { attack },
        ..
    }) = stage.gauge_of(s, me)
    else {
        return false;
    };
    r.attack == stage.attack_index(attack, None)
}

/// Whether `r` is in the first active phase of its attack (the one that clears its hit list).
fn first_active(stage: &World, r: &super::state::AttackRun) -> bool {
    let kind = |i: usize| super::attacks::phase(stage, r, i).kind;
    kind(r.phase as usize) == PhaseKind::Active
        && (r.phase == 0 || kind(r.phase as usize - 1) != PhaseKind::Active)
}

/// The beams of the orbs' cages hurt the main character (Z3a-3), a beam at most once per its
/// `rehit_ticks`; an orb broken just above is gone, and its beams with it. Each beam is a line
/// from one orb to its neighbour, tested like a hit box line; its last hit is kept on the orb it
/// starts from.
pub(super) fn cage_beams(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    for i in 0..s.orbs.len() {
        let p = &s.players[me];
        // An invulnerable player is only looked at while a perfect-evade window is open: the tick
        // cost of every other evade stays what it was.
        if p.hp == 0 || (p.invulnerable > 0 && p.combat.perfect_window == 0) {
            return;
        }
        let Some(j) = super::beam_to(&s.orbs, i) else {
            continue;
        };
        let (from, to) = (&s.orbs[i], &s.orbs[j]);
        let from_program = from.program;
        let Some(link) = from.link else {
            continue;
        };
        if link.last_hit.is_some_and(|t| s.tick - t < link.rehit_ticks) {
            continue;
        }
        let dx = i64::from(to.at.x.0) - i64::from(from.at.x.0);
        let dy = i64::from(to.at.y.0) - i64::from(from.at.y.0);
        let length = i32::try_from((dx * dx + dy * dy).unsigned_abs().isqrt()).unwrap_or(i32::MAX);
        let line = Line::new(super::attacks::normalize(dx, dy), Fx(length), link.width);
        let d = (
            i128::from(p.at.x.0) - i128::from(from.at.x.0),
            i128::from(p.at.y.0) - i128::from(from.at.y.0),
        );
        if !line.touches(d, stage.tuning.player_radius) {
            continue;
        }
        if p.invulnerable > 0 {
            // The beam is stopped by the invulnerability: a near miss, or nothing at all.
            if p.combat.perfect_window > 0 {
                super::player::near_miss(stage, s, me, events);
            }
            return;
        }
        let shot = Shot {
            at: p.at,
            owner: from.owner,
            friendly: false,
            damage: link.damage,
            damage_type: from.damage_type,
            breaks_charge: from.breaks_charge,
            smash: None,
            combo: false,
            rune: None,
            chain: false,
            dot: false,
        };
        if let Some(l) = s.orbs[i].link.as_mut() {
            l.last_hit = Some(s.tick);
        }
        let by = Blame::of_program(HitKind::Link, from_program);
        hurt_player(stage, s, me, super::aided(stage, s, shot), by, events);
    }
}
