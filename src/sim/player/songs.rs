//! The base tree's songs (ADR-SIM-5 point 9, ADR-SIM-7, ADR-SIM-9 points 3 to 5): a smash path a
//! combo step finishes plays its song at the step's last active tick, for the singer and every
//! up player within reach. Dormant until a base tree names songs: the callers test
//! `World::songs` first, so a run naming none reads nothing here.

use super::{COMBO_SLOT, step_at};
use crate::fixed::Fx;
use crate::sim::World;
use crate::sim::state::{PlayerIdx, State};

/// Which of the three songs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Attack,
    Speed,
    Regen,
}

/// A combo run of an up player, outside the dash branch, whose step has no hold and which is not
/// the full-gauge attack, has just ended its last `active` phase: the song its path names plays.
/// Cold: the caller has checked `World::songs`.
#[inline(never)]
pub(in crate::sim) fn song_check(world: &World, s: &mut State, run: usize) {
    let Some(songs) = world.songs().copied() else {
        return;
    };
    let r = &s.runs[run];
    if r.slot != COMBO_SLOT {
        return;
    }
    let Some(me) = s.players.of_id(r.owner) else {
        return;
    };
    let p = &s.players[me];
    if !p.is_up() || p.combo.dash {
        return;
    }
    let Some(main) = world.weapon_of(s, me) else {
        return;
    };
    if step_at(main, &p.combo).is_none_or(|step| step.hold.is_some()) {
        return;
    }
    if crate::sim::hit_boxes::is_full_gauge_run(world, s, me, r) {
        return;
    }
    let (path, depth) = (p.combo.path, p.combo.depth);
    for (kind, grant) in [
        (Kind::Attack, songs.attack),
        (Kind::Speed, songs.speed),
        (Kind::Regen, songs.regen),
    ] {
        if let Some(g) = grant.filter(|g| g.path == path && g.depth == depth) {
            play(s, me, songs.reach_px, kind, g.ticks);
        }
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

/// The percent the attack song adds to every attack `owner` starts: nothing yet.
pub(in crate::sim) fn attack_pct(
    _world: &World,
    _s: &State,
    _owner: crate::sim::entity::Who,
    _me: PlayerIdx,
) -> u32 {
    0
}

/// The percent the speed song adds to `me`'s attack speed: nothing yet.
pub(super) fn speed_pct(_world: &World, _s: &State, _me: PlayerIdx) -> u32 {
    0
}

/// One tick of `me`'s timers: nothing yet.
pub(super) fn songs_tick(
    _world: &World,
    _s: &mut State,
    _me: PlayerIdx,
    _events: &mut Vec<crate::event::DomainEvent>,
) {
}

/// A down ends `me`'s own songs: nothing yet.
pub(super) fn songs_clear(_s: &mut State, _me: PlayerIdx) {}
