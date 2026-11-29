//! The base tree's songs (ADR-SIM-5 point 9, ADR-SIM-7, ADR-SIM-9 points 3 to 6): a smash path a
//! combo step finishes plays its song at the step's last active tick, for the singer and every
//! up player within reach. The full-gauge soundwave, in the combo slot or as the side run of a
//! joined stored release, plays every song the tree names, once each, by name and never by the
//! combo's path, so the stored smash that follows a joined release keeps its own path check and
//! no song plays twice. Dormant until a base tree names songs: the callers test `World::songs`
//! first, so a run naming none reads nothing here.

use super::{COMBO_SLOT, FULL_GAUGE_SLOT, step_at};
use crate::event::DomainEvent;
use crate::fixed::Fx;
use crate::limits::{MAX_SONG_TICKS, STEP_FLAG_ON_BEAT, STEP_FLAG_STORED_RELEASE};
use crate::sim::World;
use crate::sim::loadout::REGEN_TICKS;
use crate::sim::state::{PlayerIdx, State};

/// Which of the three songs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Attack,
    Speed,
    Regen,
}

/// A run has just ended its last `active` phase. A combo run of an up player, outside the dash
/// branch, whose step has no hold and which is not the full-gauge attack, plays the song its path
/// names; the full-gauge attack, in either slot, plays every named song (`soundwave_songs`).
/// Cold: the caller has checked `World::songs`.
#[inline(never)]
pub(in crate::sim) fn song_check(
    world: &World,
    s: &mut State,
    run: usize,
    events: &mut Vec<DomainEvent>,
) {
    let Some(songs) = world.songs().copied() else {
        return;
    };
    let r = &s.runs[run];
    if r.slot != COMBO_SLOT && r.slot != FULL_GAUGE_SLOT {
        return;
    }
    let Some(me) = s.players.of_id(r.owner) else {
        return;
    };
    if !s.players[me].is_up() {
        return;
    }
    // The soundwave is told from a combo step by its attack, and from the stored smash that
    // joins it by its slot: it neither reads the dash branch nor a step's hold.
    if crate::sim::hit_boxes::is_full_gauge_run(world, s, me, r) {
        soundwave_songs(world, s, me, &songs);
        return;
    }
    if r.slot != COMBO_SLOT {
        return;
    }
    let p = &s.players[me];
    if p.combo.dash {
        return;
    }
    let Some(main) = world.weapon_of(s, me) else {
        return;
    };
    if step_at(main, &p.combo).is_none_or(|step| step.hold.is_some()) {
        return;
    }
    let (path, depth, flags) = (p.combo.path, p.combo.depth, p.combat.step_flags);
    // The beat lengthens the songs of an on-beat step (and may add the song below), a stored
    // release's `song_pct` lengthens them after it; each is read from the singer's own grants.
    let on_beat = flags & STEP_FLAG_ON_BEAT != 0;
    let beat = world.beat_of(s, me).copied().filter(|_| on_beat);
    let extra = beat.map_or(0, |b| u64::from(b.song_ticks));
    let pct = if flags & STEP_FLAG_STORED_RELEASE != 0 {
        world.stored_of(s, me).map_or(0, |g| u64::from(g.song_pct))
    } else {
        0
    };
    let length = |ticks: u16| -> u16 {
        let mut len = u64::from(ticks) + extra;
        if pct > 0 {
            len = len * (100 + pct) / 100;
        }
        u16::try_from(len.min(u64::from(MAX_SONG_TICKS))).unwrap_or(MAX_SONG_TICKS)
    };
    let all = [
        (Kind::Attack, songs.attack),
        (Kind::Speed, songs.speed),
        (Kind::Regen, songs.regen),
    ];
    let mut own_depth = None;
    for (kind, grant) in all {
        if let Some(g) = grant.filter(|g| g.path == path && g.depth == depth) {
            play(s, me, songs.reach_px, kind, length(g.ticks));
            fill(world, s, me, events);
            own_depth = Some(g.depth);
        }
    }
    // `song_below`: a step that played a song also plays the song of the greatest depth below
    // it, once (not a chain).
    let Some(own) = own_depth.filter(|_| beat.is_some_and(|b| b.song_below)) else {
        return;
    };
    let below = all
        .into_iter()
        .filter_map(|(kind, g)| g.filter(|g| g.depth < own).map(|g| (kind, g)))
        .max_by_key(|(_, g)| g.depth);
    if let Some((kind, g)) = below {
        play(s, me, songs.reach_px, kind, length(g.ticks));
        fill(world, s, me, events);
    }
}

/// The full-gauge soundwave of `me` has ended its last `active` phase: every song the tree names
/// plays, attack then speed then regen, each for its `ticks` (plus the beat's `song_ticks` when
/// the step is on the beat, clamped). Never the stored release's `song_pct`, never `song_below`
/// (all three already play), and no `per_song` fill: the wave has just spent the gauge.
fn soundwave_songs(
    world: &World,
    s: &mut State,
    me: PlayerIdx,
    songs: &crate::sim::world::SongsGrant,
) {
    let on_beat = s.players[me].combat.step_flags & STEP_FLAG_ON_BEAT != 0;
    let extra = world
        .beat_of(s, me)
        .filter(|_| on_beat)
        .map_or(0, |b| u64::from(b.song_ticks));
    for (kind, grant) in [
        (Kind::Attack, songs.attack.map(|g| g.ticks)),
        (Kind::Speed, songs.speed.map(|g| g.ticks)),
        (Kind::Regen, songs.regen.map(|g| g.ticks)),
    ] {
        if let Some(ticks) = grant {
            let len = (u64::from(ticks) + extra).min(u64::from(MAX_SONG_TICKS));
            let len = u16::try_from(len).unwrap_or(MAX_SONG_TICKS);
            play(s, me, songs.reach_px, kind, len);
        }
    }
}

/// One song was played: the singer's weapon gauge rises by the style gauge's `per_song`, never
/// past its `max`. It is no step fill: it ignores `step_cap` and adds nothing to
/// `gauge_step_fill`. The event only when something was added.
fn fill(world: &World, s: &mut State, me: PlayerIdx, events: &mut Vec<DomainEvent>) {
    let Some(g) = world.gauge_of(s, me) else {
        return;
    };
    let (max, per_song) = (g.max, g.per_song);
    let room = max.saturating_sub(s.players[me].combat.weapon_gauge);
    let added = super::scaled(world, s, me, per_song.min(room)).min(room);
    if added > 0 {
        s.players[me].combat.weapon_gauge += added;
        super::gauge_filled(events, world, s, me, added);
    }
}

/// `me` sings `kind` for `ticks`: its own timer and every other up player's within `reach_px`
/// (inclusive, measured now between positions) is set to `ticks`, its source to `me`. A replay
/// restarts a timer, whatever it held.
fn play(s: &mut State, me: PlayerIdx, reach_px: u16, kind: Kind, ticks: u16) {
    let reach = i64::from(reach_px) * i64::from(Fx::px(1).0);
    let from = s.players[me].at;
    let source = u8::try_from(me.get()).unwrap_or(0);
    for other in s.players.indices() {
        if other != me {
            let p = &s.players[other];
            let dx = i64::from(p.at.x.0) - i64::from(from.x.0);
            let dy = i64::from(p.at.y.0) - i64::from(from.y.0);
            if !p.is_up() || dx * dx + dy * dy > reach * reach {
                continue;
            }
        }
        let c = &mut s.players[other].combat;
        let (timer, src) = match kind {
            Kind::Attack => (&mut c.song_attack_ticks, &mut c.song_attack_source),
            Kind::Speed => (&mut c.song_speed_ticks, &mut c.song_speed_source),
            Kind::Regen => (&mut c.song_regen_ticks, &mut c.song_regen_source),
        };
        *timer = ticks;
        *src = source;
    }
}

/// The percent the attack song adds to every attack `owner` starts: the song's percent while
/// the main character's own attack timer runs, nothing for any other attacker. Read when the
/// run starts, so it is fixed for that run.
pub(in crate::sim) fn attack_pct(
    world: &World,
    s: &State,
    owner: crate::sim::entity::Who,
    me: PlayerIdx,
) -> u32 {
    if owner != crate::sim::entity::Who::Player(me) || s.players[me].combat.song_attack_ticks == 0 {
        return 0;
    }
    world.songs().and_then(|g| g.attack).map_or(0, |g| g.pct)
}

/// The percent the speed song adds to `me`'s attack speed while its timer runs.
pub(super) fn speed_pct(world: &World, s: &State, me: PlayerIdx) -> u32 {
    if s.players[me].combat.song_speed_ticks == 0 {
        return 0;
    }
    world.songs().and_then(|g| g.speed).map_or(0, |g| g.pct)
}

/// One tick of `me`'s timers, for a downed player too: the regen song heals an up player a
/// percent of its most hit points on the global second (read before this tick's countdown), and
/// each timer falls by 1, its source cleared on the tick it reaches 0. Cold: the caller has
/// checked `World::songs`.
#[inline(never)]
pub(super) fn songs_tick(
    world: &World,
    s: &mut State,
    me: PlayerIdx,
    events: &mut Vec<DomainEvent>,
) {
    let c = &s.players[me].combat;
    let pulse = c.song_regen_ticks > 0 && s.tick % REGEN_TICKS == 0;
    let source = c.song_regen_source;
    let c = &mut s.players[me].combat;
    for (timer, src) in [
        (&mut c.song_attack_ticks, &mut c.song_attack_source),
        (&mut c.song_speed_ticks, &mut c.song_speed_source),
        (&mut c.song_regen_ticks, &mut c.song_regen_source),
    ] {
        if *timer > 0 {
            *timer -= 1;
            if *timer == 0 {
                *src = 0;
            }
        }
    }
    if !pulse {
        return;
    }
    let Some(pct) = world
        .songs()
        .and_then(|g| g.regen)
        .map(|g| u64::from(g.pct))
    else {
        return;
    };
    let p = &mut s.players[me];
    if !p.is_up() || p.hp >= p.max_hp {
        return;
    }
    let want = u32::try_from((u64::from(p.max_hp) * pct / 100).max(1)).unwrap_or(u32::MAX);
    let amount = want.min(p.max_hp - p.hp);
    p.hp += amount;
    // A singer that has left gives no support: the receiver is the source then (and a singer
    // that healed itself is the receiver already).
    let singer = PlayerIdx::new(source)
        .filter(|g| s.players.is_present(*g))
        .unwrap_or(me);
    events.push(DomainEvent::Healed {
        target: s.players.id(me),
        amount,
        source: Some(s.players.id(singer)),
    });
}

/// A down ends the songs `me` was hearing, its own three timers and sources; the ones it sang
/// for others run out.
pub(super) fn songs_clear(s: &mut State, me: PlayerIdx) {
    let c = &mut s.players[me].combat;
    c.song_attack_ticks = 0;
    c.song_speed_ticks = 0;
    c.song_regen_ticks = 0;
    c.song_attack_source = 0;
    c.song_speed_source = 0;
    c.song_regen_source = 0;
}
