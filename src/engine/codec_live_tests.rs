//! The live (`sim_version` 2) counterpart of the state half of `codec_tests`: the savepoint
//! codec of `sim::state_codec` for the live state. Each value round-trips, every field reaches
//! the bytes, and no input makes a decode panic. The live `Streams`, `StarField` and `Players`
//! have no codec of their own (the state's encoder writes them in place), so the checks of
//! those, and every field check, run on the bytes of the whole state. The frozen file guards
//! version 1 and is not edited. Of the star offers `Offers` keeps `set_counts` alone.

use super::hash_coverage_live_tests::{Perturb, engine, live_full_state};
use super::run::live::*;
use super::{Engine, Input, Outcome};
use crate::fixed::Fx;
use crate::hash::{StableHash, StateHasher};
use crate::id::{EntityId, PlayerIdx};
use crate::kinds::KindTable;
use crate::rewards::Rarity;
use crate::run_stats::{StatEffect, StunRules};
use crate::savepoint::testing::{from_bytes, round_trip, to_bytes};
use crate::savepoint::{Decode, DecodeError, Encode, Reader};
use crate::sim::equipment::{EquipSlot, Equipment};
use std::fmt::Debug;
use std::sync::Arc;

fn hash_of<T: StableHash>(v: &T) -> u64 {
    let mut h = StateHasher::new();
    v.stable_hash(&mut h);
    h.finish()
}

/// As `round_trip`, and the decoded value hashes as the original.
fn round_trip_hashed<T: Encode + Decode + StableHash + PartialEq + Debug>(v: &T) {
    round_trip(v);
    let back: T = from_bytes(&to_bytes(v)).unwrap();
    assert_eq!(hash_of(&back), hash_of(v));
}

/// A decode of every proper prefix of `v`'s bytes, and of the bytes with each one set to 0xff,
/// is an `Ok` or an `Err`; a panic fails the test.
fn never_panics<T: Encode + Decode>(v: &T) {
    let bytes = to_bytes(v);
    for n in 0..bytes.len() {
        assert!(
            from_bytes::<T>(&bytes[..n]).is_err(),
            "a prefix of {n} bytes decoded"
        );
    }
    for i in 0..bytes.len() {
        let mut flipped = bytes.clone();
        flipped[i] = 0xff;
        let _ = from_bytes::<T>(&flipped);
    }
}

/// The savepoint bytes of the whole state.
fn bytes(s: &State) -> Vec<u8> {
    to_bytes(s)
}

/// The state in `bytes`, over `fresh`, all bytes read.
fn decoded(bytes: &[u8], fresh: &State) -> Result<State, DecodeError> {
    let mut r = Reader::new(bytes);
    let s = State::decode_over(&mut r, fresh)?;
    r.finish()?;
    Ok(s)
}

/// One state type: `get` finds a value of it in the base state, and every field of it, listed,
/// must change the bytes of the whole state when perturbed. A field in `rebuilt` is not saved
/// (it comes from the fresh engine or is derived): perturbing it must leave the bytes as they
/// are. A field in `skip` is perturbed by the test itself, as it cannot change alone. Every
/// field is in one of the lists, or the invocation does not compile.
macro_rules! each_field_moves_the_encoding {
    (
        $failures:ident, $base:ident, $ty:ident, $get:expr,
        fields: [$($f:ident),* $(,)?]
        $(, rebuilt: [$($r:ident),* $(,)?])?
        $(, skip: [$($k:ident),* $(,)?])? $(,)?
    ) => {{
        #[allow(dead_code, unused_variables)]
        fn all_listed(t: &$ty) {
            let $ty { $($f: _,)* $($($r: _,)*)? $($($k: _,)*)? } = t;
        }
        let get: fn(&mut State) -> &mut $ty = $get;
        let base_bytes = bytes(&$base);
        $(
            let mut s = $base.clone();
            Perturb::perturb(&mut get(&mut s).$f);
            if bytes(&s) == base_bytes {
                $failures.push(format!(
                    "{}.{} does not move the encoding",
                    stringify!($ty),
                    stringify!($f)
                ));
            }
        )*
        $($(
            let mut s = $base.clone();
            Perturb::perturb(&mut get(&mut s).$r);
            if bytes(&s) != base_bytes {
                $failures.push(format!(
                    "{}.{} is listed as rebuilt but moves the encoding",
                    stringify!($ty),
                    stringify!($r)
                ));
            }
        )*)?
    }};
}

/// The full state of the hash test's probe, with the one value the decode refuses put right:
/// a stat set value of `MaxHp` (its hit points live in the totals).
fn base() -> State {
    let mut s = live_full_state(&engine());
    s.players
        .career_mut(PlayerIdx::SOLO)
        .progress
        .as_mut()
        .unwrap()
        .set_tenths[StatEffect::MaxHp as usize] = 0;
    s
}

fn career(s: &State) -> &Career {
    s.players.career(PlayerIdx::SOLO)
}

fn solo(s: &State) -> &PlayerState {
    &s.players[PlayerIdx::SOLO]
}

#[test]
fn the_attack_side_types_of_the_full_state_round_trip() {
    let s = base();
    round_trip_hashed(&s.tasks[0]);
    round_trip_hashed(&s.tasks[0].frames[0]);
    round_trip_hashed(&s.tasks[0].base[0]);
    round_trip_hashed(&s.runs[0]);
    round_trip_hashed(&s.orbs[0]);
    round_trip_hashed(&s.orbs[0].link.unwrap());
    round_trip_hashed(s.orbs[0].hook.as_ref().unwrap());
    round_trip_hashed(&s.zones[0]);
    round_trip_hashed(&s.orbs[0].dir);
    for aim in [Aim::Entity(EntityId(4)), Aim::Fixed(Dir { x: 3, y: -4 })] {
        round_trip_hashed(&aim);
    }
    for origin in [
        Origin::Owner,
        Origin::At(crate::fixed::Point {
            x: Fx(1),
            y: Fx(-2),
        }),
    ] {
        round_trip_hashed(&origin);
    }
    let pull = Pull {
        distance: -3,
        ticks: 4,
    };
    for smash in [
        Smash::Pull(pull),
        Smash::Knockback(pull),
        Smash::Bleed,
        Smash::Stun { ticks: 5 },
        Smash::Reap {
            stacks: 6,
            boss_pct: 50,
        },
    ] {
        round_trip_hashed(&smash);
    }
}

/// `Smash::Reap` is tag 4 (tags 0 to 3 keep their bytes); both numbers move the encoding and the
/// hash; tag 5 is refused.
#[test]
fn the_reap_smash_has_its_own_tag() {
    let reap = |stacks, boss_pct| Smash::Reap { stacks, boss_pct };
    assert_eq!(to_bytes(&reap(6, 50)), [4, 6, 0, 0, 0, 50, 0, 0, 0]);
    assert_eq!(
        from_bytes::<Smash>(&[4, 6, 0, 0, 0, 50, 0, 0, 0]),
        Ok(reap(6, 50))
    );
    assert!(from_bytes::<Smash>(&[5, 0, 0, 0, 0, 0, 0, 0, 0]).is_err());
    assert_eq!(to_bytes(&Smash::Bleed), [2]);
    assert_eq!(to_bytes(&Smash::Stun { ticks: 5 }), [3, 5, 0, 0, 0]);
    assert_ne!(to_bytes(&reap(6, 50)), to_bytes(&reap(7, 50)));
    assert_ne!(to_bytes(&reap(6, 50)), to_bytes(&reap(6, 51)));
    assert_ne!(hash_of(&reap(6, 50)), hash_of(&reap(7, 50)));
    assert_ne!(hash_of(&reap(6, 50)), hash_of(&reap(6, 51)));
}

#[test]
fn a_cut_or_damaged_attack_side_value_never_panics_a_decode() {
    let s = base();
    never_panics(&s.tasks[0]);
    never_panics(&s.runs[0]);
    never_panics(&s.orbs[0]);
    never_panics(&s.zones[0]);
}

#[test]
fn every_attack_side_field_moves_the_encoding() {
    let base = base();
    let mut failures: Vec<String> = Vec::new();

    each_field_moves_the_encoding!(failures, base, AttackTask, |s| &mut s.tasks[0],
        fields: [owner, program, base, origin, aim, friendly, damage, damage_type, breaks_charge, smash, combo, age, wait_left, frames, parent_dir, last_dir, spot]);
    each_field_moves_the_encoding!(failures, base, AttackRun, |s| &mut s.runs[0],
        fields: [owner, slot, attack, speed_pct, width_pct, phase, tick, facing, aim, friendly, ranged, base, atk_up_pct, damage_pct, type_bonus_pct, age, hits, smash, at, throw, homing, spot]);
    each_field_moves_the_encoding!(failures, base, Frame, |s| &mut s.tasks[0].frames[0],
        fields: [idx, loop_i, loop_n, param, offset]);
    each_field_moves_the_encoding!(failures, base, PathStep, |s| &mut s.tasks[0].base[0],
        fields: [node, then]);
    each_field_moves_the_encoding!(failures, base, Pull, |s| match s.orbs[0].smash.as_mut().unwrap() { Smash::Pull(p) => p, _ => unreachable!() },
        fields: [distance, ticks]);
    each_field_moves_the_encoding!(failures, base, OrbState, |s| &mut s.orbs[0],
        fields: [at, vx, vy, dir, style, owner, damage, damage_type, breaks_charge, smash, combo, hook, breakable, life, stop, link, program]);
    each_field_moves_the_encoding!(failures, base, OrbLink, |s| s.orbs[0].link.as_mut().unwrap(),
        fields: [group, slot, of, width, damage, rehit_ticks, last_hit]);
    each_field_moves_the_encoding!(failures, base, Hook, |s| s.orbs[0].hook.as_mut().unwrap(),
        fields: [program, path, left, owner, aim, damage, damage_type, breaks_charge, smash, combo]);
    each_field_moves_the_encoding!(failures, base, ZoneState, |s| &mut s.zones[0],
        fields: [owner, friendly, shape, at, dir, wind_left, active_left, wind_ticks, active_ticks, damage, damage_type, breaks_charge, warn_only, hits, program]);
    each_field_moves_the_encoding!(failures, base, Dir, |s| &mut s.players[PlayerIdx::SOLO].facing,
        fields: [x, y]);

    assert!(
        failures.is_empty(),
        "{} fields are not saved:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_agent_boss_and_status_types_of_the_full_state_round_trip() {
    let s = base();
    let agent = &s.enemies[0];
    round_trip_hashed(agent);
    round_trip_hashed(&agent.key);
    round_trip_hashed(&agent.order.unwrap());
    round_trip_hashed(&agent.rules[0]);
    round_trip_hashed(&agent.elite.unwrap());
    round_trip_hashed(&agent.leave.unwrap());
    round_trip_hashed(agent.shrine.as_deref().unwrap());
    round_trip_hashed(&agent.statuses);
    let boss = s.boss.as_ref().unwrap();
    round_trip_hashed(boss);
    round_trip_hashed(&boss.parts[0]);
    let status = solo(&s).statuses[0];
    round_trip_hashed(&status);
    round_trip_hashed(&status.dot.unwrap());
    round_trip_hashed(&s.echoes[0]);
    round_trip_hashed(&s.repeats[0]);
    round_trip_hashed(&s.lingers[0]);
    round_trip_hashed(&s.status_bursts[0]);
    round_trip_hashed(&s.enemies[0].statuses.content[0]);
    for kind in StatusKind::ALL {
        round_trip_hashed(&kind);
    }
    for source in [
        AgentSource::Companion,
        AgentSource::Wave,
        AgentSource::Summoned,
        AgentSource::BossRule,
        AgentSource::Guardian,
        AgentSource::Escort,
    ] {
        round_trip_hashed(&source);
    }
}

#[test]
fn a_cut_or_damaged_agent_or_boss_never_panics_a_decode() {
    let s = base();
    never_panics(&s.enemies[0]);
    never_panics(s.boss.as_ref().unwrap());
    never_panics(&s.echoes[0]);
    never_panics(&s.repeats[0]);
    never_panics(&s.lingers[0]);
}

#[test]
fn the_longest_legal_lists_round_trip_and_one_more_is_refused() {
    let s = base();
    let id = |n: u32| EntityId(n);

    let mut shrine = s.enemies[0].shrine.clone().unwrap();
    shrine.guardians = (0..16).map(id).collect();
    round_trip(&*shrine);
    shrine.guardians.push(id(16));
    assert_eq!(
        from_bytes::<ShrineState>(&to_bytes(&*shrine)),
        Err(DecodeError::Invalid("list too long"))
    );

    let mut boss = s.boss.clone().unwrap();
    let part = boss.parts[0].clone();
    boss.parts = vec![part.clone(); 8];
    round_trip(&boss);
    boss.parts.push(part);
    assert_eq!(
        from_bytes::<BossState>(&to_bytes(&boss)),
        Err(DecodeError::Invalid("list too long"))
    );

    let mut run = s.runs[0].clone();
    run.hits = (0..500).map(|n| (id(n), n)).collect();
    round_trip(&run);
    run.hits.push((id(500), 500));
    assert_eq!(
        from_bytes::<AttackRun>(&to_bytes(&run)),
        Err(DecodeError::Invalid("list too long"))
    );

    let mut zone = s.zones[0].clone();
    zone.hits = (0..500).map(|n| (id(n), n)).collect();
    round_trip(&zone);
    zone.hits.push((id(500), 500));
    assert!(from_bytes::<ZoneState>(&to_bytes(&zone)).is_err());

    // The path lists are inline, four steps at most: no more, no fewer.
    let mut task = s.tasks[0].clone();
    let step = task.base[0];
    task.base = std::iter::repeat_n(step, 4).collect();
    round_trip(&task);
    let mut hook = s.orbs[0].hook.clone().unwrap();
    hook.path = std::iter::repeat_n(step, 4).collect();
    round_trip(&hook);
    let steps: crate::inline::InlineVec<PathStep, 4> = std::iter::repeat_n(step, 4).collect();
    round_trip(&steps);
    let mut five = to_bytes(&steps);
    five[0] = 5;
    five.extend(to_bytes(&step));
    assert_eq!(
        from_bytes::<crate::inline::InlineVec<PathStep, 4>>(&five),
        Err(DecodeError::Invalid("list too long"))
    );

    // The inline lists hold as many as their type: no more, no fewer.
    let rule = s.enemies[0].rules[0];
    let rules: Rules = std::iter::repeat_n(rule, 8).collect();
    round_trip(&rules);
    let status = solo(&s).statuses[0];
    let statuses: Builtins = std::iter::repeat_n(status, StatusKind::COUNT).collect();
    round_trip(&statuses);
    let frame = s.tasks[0].frames[0];
    let frames: Frames = std::iter::repeat_n(frame, 8).collect();
    round_trip(&frames);
    let mut nine = to_bytes(&frames);
    nine[0] = 9;
    nine.extend(to_bytes(&frame));
    assert_eq!(
        from_bytes::<Frames>(&nine),
        Err(DecodeError::Invalid("list too long"))
    );
}

#[test]
fn every_agent_boss_and_status_field_moves_the_encoding() {
    let base = base();
    let mut failures: Vec<String> = Vec::new();

    each_field_moves_the_encoding!(failures, base, BossState, |s| s.boss.as_mut().unwrap(),
        fields: [id, boss, origin, no_call, kind, at, hp, max_hp, defence, statuses, phase, phase_age, invulnerable, step, wait_left, order, rules, parts, elites_called, age, stagger]);
    each_field_moves_the_encoding!(failures, base, Stagger, |s| &mut s.boss.as_mut().unwrap().stagger,
        fields: [gauge, breaks, drain, staggered, total]);
    each_field_moves_the_encoding!(failures, base, PartState, |s| &mut s.boss.as_mut().unwrap().parts[0],
        fields: [id, name, kind, hp, max_hp, defence, offset, radius, statuses]);
    each_field_moves_the_encoding!(failures, base, AgentKey, |s| &mut s.enemies[0].key,
        fields: [source, index, rule]);
    each_field_moves_the_encoding!(failures, base, AgentState, |s| &mut s.enemies[0],
        fields: [id, def, kind, key, at, hp, max_hp, defence, age, rules, statuses, aggro, order, orbit_angle, crowded, burst, stun_immune, control, elite, leave, shrine]);
    each_field_moves_the_encoding!(failures, base, FoeControl, |s| &mut s.enemies[0].control,
        fields: [flinch, flinch_immune, hard_controls, hard_control_reset, knocked_down]);
    each_field_moves_the_encoding!(failures, base, ShrineState, |s| s.enemies[0].shrine.as_deref_mut().unwrap(),
        fields: [fight, guardians]);
    each_field_moves_the_encoding!(failures, base, LeaveState, |s| s.enemies[0].leave.as_mut().unwrap(),
        fields: [disturbed, go]);
    each_field_moves_the_encoding!(failures, base, EliteState, |s| s.enemies[0].elite.as_mut().unwrap(),
        fields: [home, called, boss_call, disguised, stagger]);
    each_field_moves_the_encoding!(failures, base, Stagger, |s| &mut s.enemies[0].elite.as_mut().unwrap().stagger,
        fields: [gauge, breaks, drain, staggered, total]);
    each_field_moves_the_encoding!(failures, base, MoveOrder, |s| s.enemies[0].order.as_mut().unwrap(),
        fields: [to, ticks_left]);
    each_field_moves_the_encoding!(failures, base, RuleState, |s| &mut s.enemies[0].rules[0],
        fields: [cooldown_left, charges_left, fired]);
    each_field_moves_the_encoding!(failures, base, StatusState, |s| &mut s.players[PlayerIdx::SOLO].statuses[0],
        fields: [kind, source, remaining, total, stacks, value_pct, dot]);
    each_field_moves_the_encoding!(failures, base, StatusStore, |s| &mut s.enemies[0].statuses,
        fields: [builtin, content, aura_cooldown, exposed]);
    each_field_moves_the_encoding!(failures, base, ContentStatus, |s| &mut s.enemies[0].statuses.content[0],
        fields: [row, stacks, variant, source, ticks_left, total, value_pct, next_pulse, power]);
    each_field_moves_the_encoding!(failures, base, DotState, |s| s.players[PlayerIdx::SOLO].statuses[0].dot.as_mut().unwrap(),
        fields: [damage, damage_type, atk_up_pct, type_bonus_pct, interval, next_in]);
    each_field_moves_the_encoding!(failures, base, Repeat, |s| &mut s.repeats[0],
        fields: [owner, due, percent, proc_pct, anchor, attack, phase, damage, width_pct, bleed, stack_given, queued, from_burst, element]);
    each_field_moves_the_encoding!(failures, base, StatusBurst, |s| &mut s.status_bursts[0],
        fields: [applier, row, at, power, radius, damage_pct, spread_count, spread_radius, spread_stacks]);
    each_field_moves_the_encoding!(failures, base, Linger, |s| &mut s.lingers[0],
        fields: [owner, anchor, ticks_left, ticks, next_pulse, rate_ticks, damage, damage_pct, shape, pull, cuts_orbs, proc_pct, damage_type]);
    each_field_moves_the_encoding!(failures, base, Echo, |s| &mut s.echoes[0],
        fields: [source, target, damage, damage_type]);

    assert!(
        failures.is_empty(),
        "{} fields are not saved:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The live state saves four generator words after the tick, `spawn, attack, loot, horde`; the
/// offer generator is each career's, in its player's block.
#[test]
fn the_streams_are_four_words_in_order() {
    let mut s = base();
    s.rng = Streams::new(7);
    let words = [
        s.rng.spawn.state(),
        s.rng.attack.state(),
        s.rng.loot.state(),
        s.rng.horde.state(),
    ];
    for (i, w) in words.iter().enumerate() {
        assert!(!words[..i].contains(w), "the four streams differ");
    }
    // The tick is a `u32`; the streams follow it; the outcome byte follows them.
    let mut expected = Vec::new();
    for w in words {
        expected.extend_from_slice(&w.to_le_bytes());
    }
    assert_eq!(expected.len(), 32);
    s.outcome = Outcome::Failed;
    let b = bytes(&s);
    assert_eq!(b[..4], s.tick.to_le_bytes());
    assert_eq!(b[4..36], expected[..]);
    assert_eq!(b[36], 2, "the outcome follows the fourth word");

    let base = base();
    let mut failures: Vec<String> = Vec::new();
    each_field_moves_the_encoding!(failures, base, Streams, |s| &mut s.rng,
        fields: [spawn, attack, loot, horde]);
    assert!(failures.is_empty(), "{failures:?}");
}

/// A live run, not a built state: a few hundred ticks of the bundled `time_limit` mode with its
/// waves, and at every tick each entity-side value the engine holds round-trips, and so does the
/// whole state. A short run does not reach every type (`base` covers the rest); the kinds seen
/// are counted below.
#[test]
fn the_values_of_a_live_run_round_trip_at_every_tick() {
    let mut e: Engine = super::live_support::live_bundled_run("normal", 7);
    let fresh = e.run.live().clone();
    // agents, parts and bosses, tasks, runs, orbs, zones, echoes
    let mut seen = [0usize; 7];
    for _ in 0..900 {
        e.step(&[Input::default(), Default::default(), Default::default()]);
        let s = e.run.live();
        let saved = bytes(s);
        let back = decoded(&saved, &fresh).expect("the state decodes");
        assert_eq!(bytes(&back), saved);
        assert_eq!(hash_of(&back), hash_of(s));
        for a in s.companions.iter().chain(&s.enemies) {
            round_trip_hashed(a);
            seen[0] += 1;
        }
        if let Some(b) = &s.boss {
            round_trip_hashed(b);
            seen[1] += 1;
        }
        for t in &s.tasks {
            round_trip_hashed(t);
            seen[2] += 1;
        }
        for r in &s.runs {
            round_trip_hashed(r);
            seen[3] += 1;
        }
        for o in &s.orbs {
            round_trip_hashed(o);
            seen[4] += 1;
        }
        for z in &s.zones {
            round_trip_hashed(z);
            seen[5] += 1;
        }
        for x in &s.echoes {
            round_trip_hashed(x);
            seen[6] += 1;
        }
    }
    println!("seen: agents, bosses, tasks, runs, orbs, zones, echoes = {seen:?}");
    assert!(seen[0] > 0, "the run holds agents");
}

#[test]
fn the_player_side_types_of_the_full_state_round_trip() {
    let s = base();
    let p = solo(&s);
    round_trip_hashed(p);
    round_trip_hashed(&p.combo);
    round_trip_hashed(p.dash.as_ref().unwrap());
    round_trip_hashed(p.skill.as_ref().unwrap());
    round_trip_hashed(p.pull.as_ref().unwrap());
    round_trip_hashed(p.shield.as_ref().unwrap());
    round_trip_hashed(&p.orbits[0]);
    round_trip_hashed(&p.runes[0]);
    never_panics(p);
}

#[test]
fn a_player_list_past_its_cap_is_refused() {
    // The most the evade can recover at once, the orbits and the runes a run can hold.
    let mut p = solo(&base()).clone();
    p.evade_recovering = vec![1; 4];
    assert_eq!(
        from_bytes::<PlayerState>(&to_bytes(&p)),
        Err(DecodeError::Invalid("list too long"))
    );
    let mut p = solo(&base()).clone();
    p.orbits = vec![p.orbits[0]; 5];
    assert_eq!(
        from_bytes::<PlayerState>(&to_bytes(&p)),
        Err(DecodeError::Invalid("list too long"))
    );
    let mut p = solo(&base()).clone();
    p.runes = vec![p.runes[0]; 8];
    assert_eq!(
        from_bytes::<PlayerState>(&to_bytes(&p)),
        Err(DecodeError::Invalid("list too long"))
    );
}

#[test]
fn the_progression_types_of_the_full_state_round_trip() {
    let s = base();
    // `stats` and the horde's times are content, left empty by the decode: the originals are
    // put back before the comparison, as `decode_state` does.
    let p = career(&s).progress.as_ref().unwrap();
    let mut back: Progress = from_bytes(&to_bytes(p)).unwrap();
    assert!(back.stats.is_empty());
    back.stats = p.stats.clone();
    assert_eq!(&back, p);
    assert_eq!(hash_of(&back), hash_of(p));
    let h = s.horde.as_ref().unwrap();
    let mut back: Horde = from_bytes(&to_bytes(h)).unwrap();
    assert!(back.boss_ticks.is_empty() && back.no_call_ticks.is_empty());
    assert!(back.mid_boss_hp_pct.is_empty());
    (back.boss_ticks, back.no_call_ticks, back.mid_boss_hp_pct) = (
        h.boss_ticks.clone(),
        h.no_call_ticks.clone(),
        h.mid_boss_hp_pct.clone(),
    );
    assert_eq!(&back, h);
    assert_eq!(hash_of(&back), hash_of(h));

    // The star field has no codec of its own: the whole state carries it.
    let f = s.stars.as_ref().unwrap();
    let fresh = engine().run.live().clone();
    let saved = bytes(&s);
    let back = decoded(&saved, &fresh).expect("the full state decodes");
    assert_eq!(bytes(&back), saved);
    assert_eq!(hash_of(&back), hash_of(&s));
    let g = back.stars.as_ref().unwrap();
    assert_eq!(
        (g.misses, &g.on_map, g.rarity, g.rune_pool, &g.pool),
        (f.misses, &f.on_map, f.rarity, f.rune_pool, &f.pool)
    );
    round_trip_hashed(&f.on_map[0]);
    round_trip_hashed(&s.heal_pickups.as_ref().unwrap()[0]);
    let e = career(&s).expertise.as_ref().unwrap();
    round_trip(e);
    let o = career(&s).offers.as_ref().unwrap();
    round_trip_hashed(o);
    never_panics(e);
    never_panics(o);
}

/// The star field's bytes, found in the state's: the `Option` tag, `misses`, `on_map`,
/// `rarity`, `rune_pool`, `pool`, in that order, written out by hand below; and the tail of
/// the offers (`set_counts`) the same way.
#[test]
fn the_star_field_has_its_layout_and_its_caps() {
    let mut s = base();
    {
        let f = s.stars.as_mut().unwrap();
        f.on_map.clear();
        f.pool.clear();
        f.misses = 1;
        f.rarity = (Rarity::Uncommon, Rarity::Epic);
        f.rune_pool = 5;
    }
    let with = bytes(&s);
    // Without the field, and without the offers that go with it: the bytes are the same up to
    // the field's `Option` tag.
    let mut none = s.clone();
    none.stars = None;
    none.players.career_mut(PlayerIdx::SOLO).offers = None;
    let without = bytes(&none);
    let at = with
        .iter()
        .zip(&without)
        .position(|(a, b)| a != b)
        .expect("the field is saved");
    let expected = [
        1, // Some
        1, 0, 0, 0, // misses
        0, 0, 0, 0, // on_map
        1, 3, // rarity
        5, // rune_pool
        0, 0, 0, 0, // pool
    ];
    assert_eq!(with[at..at + expected.len()], expected);

    // The caps: 64 stars on the map, 192 places in the pool.
    let fresh = engine().run.live().clone();
    let mut s = base();
    let star = s.stars.as_ref().unwrap().on_map[0];
    s.stars.as_mut().unwrap().on_map = vec![star; 64];
    assert!(decoded(&bytes(&s), &fresh).is_ok());
    s.stars.as_mut().unwrap().on_map = vec![star; 65];
    assert_eq!(
        decoded(&bytes(&s), &fresh).err(),
        Some(DecodeError::Invalid("list too long"))
    );
    let mut s = base();
    s.stars.as_mut().unwrap().pool = vec![0; 192];
    assert!(decoded(&bytes(&s), &fresh).is_ok());
    s.stars.as_mut().unwrap().pool = vec![0; 193];
    assert_eq!(
        decoded(&bytes(&s), &fresh).err(),
        Some(DecodeError::Invalid("list too long"))
    );

    // The offers: the engine's own value with `set_counts` set.
    let mut offers = career(&base()).offers.clone().unwrap();
    offers.set_counts = vec![3];
    let tail = [1, 0, 0, 0, 3]; // set_counts
    let b = to_bytes(&offers);
    assert_eq!(b, tail);
    round_trip(&offers);
    let mut o = offers.clone();
    o.set_counts = vec![0; 192];
    round_trip(&o);
    o.set_counts = vec![0; 193];
    assert_eq!(
        from_bytes::<Offers>(&to_bytes(&o)),
        Err(DecodeError::Invalid("list too long"))
    );
}

// ---- The perturbation of the types the hash test does not cover ----

impl Perturb for StunRules {
    fn perturb(&mut self) {
        self.immune_ticks.perturb();
    }
}

impl Perturb for Arc<KindTable> {
    fn perturb(&mut self) {
        let ids: Vec<crate::id::ContentId> = self
            .ids()
            .iter()
            .cloned()
            .chain([crate::id::ContentId::from("zz_other")])
            .collect();
        *self = Arc::new(KindTable::from_ids(&ids, crate::kinds::MAX_KINDS).unwrap());
    }
}

/// The scratch buffers, the match-up table and the runes have no way to change one number from
/// here; they are content or buffers (`decode_state` takes them from the fresh engine), so
/// their perturbation is no change, and listing them under `rebuilt` is the compile-time half
/// of the check.
impl Perturb for crate::sim::Scratch {
    fn perturb(&mut self) {}
}

impl Perturb for crate::match_ups::MatchUps {
    fn perturb(&mut self) {}
}

impl Perturb for Arc<crate::runes::Runes> {
    fn perturb(&mut self) {}
}

#[test]
fn every_saved_field_of_the_state_moves_the_encoding() {
    let base = base();
    let mut failures: Vec<String> = Vec::new();
    each_field_moves_the_encoding!(failures, base, State, |s| s,
        fields: [tick, rng, outcome, players, boss, companions, enemies, tasks, runs, ranged_cooling, orbs, zones, spawned, next_id, next_orb_group, heal_pickups, max_attack_speed_pct, enemy_attack_damage, max_rune_haste_pct, horde, hp_pct, damage_pct, crit_seed, echoes, repeats, lingers, status_bursts, status_drops],
        rebuilt: [scratch, kinds, move_index, match_ups, runes, stun, status_rows],
        // `stars` and each career's `offers` are saved together: perturbed as a pair below.
        skip: [stars]);
    each_field_moves_the_encoding!(failures, base, PlayerState, |s| &mut s.players[PlayerIdx::SOLO],
        fields: [at, hp, max_hp, defence, invulnerable, facing, target, evade_charges, evade_recovering, held, combo, dash, skill, pull, shield, orbits, range_pct, rune_haste_pct, pickup_radius_pct, skill_cooldown_pct, kill_heal, kill_heal_every, kills_counted, crit_chance_pct, crit_damage_pct, echo_hit_pct, burst_pct, burst_radius, burst_depth, burst_depth_extra, type_bonus_pct, runes, aggro, statuses, down_ticks, revive_hold, out, combat, sweep_hits, dragged, stored]);
    each_field_moves_the_encoding!(failures, base, Career, |s| s.players.career_mut(PlayerIdx::SOLO),
        fields: [progress, offer, expertise, stardust, regen, equipment],
        skip: [offers]);
    each_field_moves_the_encoding!(failures, base, Equipment, |s| &mut s.players.career_mut(PlayerIdx::SOLO).equipment,
        fields: [inventory, slots, lumine, starlight, tree_points]);
    each_field_moves_the_encoding!(failures, base, EquipSlot, |s| &mut s.players.career_mut(PlayerIdx::SOLO).equipment.slots[0],
        fields: [kind, held, level, expertise]);
    each_field_moves_the_encoding!(failures, base, PlayerCombat, |s| &mut s.players[PlayerIdx::SOLO].combat,
        fields: [perfect_window, perfect_slow, perfect_cooldown, weapon_gauge, gauge_step_fill, rally, rally_ticks, spirit_level, spirit_decay, counter_window, combo_tempo, giant_trigger, ranged_grace, counter_bonus_step, counter_payout, size_stacks, size_ticks, rune_fire_owed, encore_ticks, encore_ready, step_flags, ride_left, ride_total, accent_count, song_attack_ticks, song_speed_ticks, song_regen_ticks, song_attack_source, song_speed_source, song_regen_source, beat_anchor, element_cycle, harvest_extended]);
    each_field_moves_the_encoding!(failures, base, ComboState, |s| &mut s.players[PlayerIdx::SOLO].combo,
        fields: [path, depth, dash, buffered, running, window_left, dash_strike_left, charge, hold, released, hand, auto_path, auto_depth, levels, auto_levels, charge_auto]);
    each_field_moves_the_encoding!(failures, base, SkillSlot, |s| s.players[PlayerIdx::SOLO].skill.as_mut().unwrap(),
        fields: [index, level, cooldown_left]);
    each_field_moves_the_encoding!(failures, base, OrbitState, |s| &mut s.players[PlayerIdx::SOLO].orbits[0],
        fields: [reward, orbs, round, cooldown_left, angle]);
    each_field_moves_the_encoding!(failures, base, HeldRune, |s| &mut s.players[PlayerIdx::SOLO].runes[0],
        fields: [rune, cooldown_left]);
    each_field_moves_the_encoding!(failures, base, PullState, |s| s.players[PlayerIdx::SOLO].pull.as_mut().unwrap(),
        fields: [at, radius, strength, ticks_left]);
    each_field_moves_the_encoding!(failures, base, ShieldState, |s| s.players[PlayerIdx::SOLO].shield.as_mut().unwrap(),
        fields: [amount, ticks_left]);
    each_field_moves_the_encoding!(failures, base, DashState, |s| s.players[PlayerIdx::SOLO].dash.as_mut().unwrap(),
        fields: [dir, done, left]);
    each_field_moves_the_encoding!(failures, base, Progress, |s| s.players.career_mut(PlayerIdx::SOLO).progress.as_mut().unwrap(),
        fields: [level, xp, priority, spent, totals, set_tenths],
        rebuilt: [stats]);
    each_field_moves_the_encoding!(failures, base, StarField, |s| s.stars.as_mut().unwrap(),
        fields: [misses, on_map, rarity, rune_pool, pool]);
    each_field_moves_the_encoding!(failures, base, StarState, |s| &mut s.stars.as_mut().unwrap().on_map[0],
        fields: [id, at, rarity]);
    each_field_moves_the_encoding!(failures, base, HealPickup, |s| &mut s.heal_pickups.as_mut().unwrap()[0],
        fields: [id, at]);
    each_field_moves_the_encoding!(failures, base, ExpertiseGauge, |s| s.players.career_mut(PlayerIdx::SOLO).expertise.as_mut().unwrap(),
        fields: [level, points, next, range_pct, style, path]);
    each_field_moves_the_encoding!(failures, base, Horde, |s| s.horde.as_mut().unwrap(),
        fields: [spawned, used, held],
        rebuilt: [boss_ticks, no_call_ticks, mid_boss_hp_pct]);

    // The pair: the star field and the careers' offers are saved together; dropping both moves
    // the bytes.
    let mut s = base.clone();
    s.stars = None;
    s.players.career_mut(PlayerIdx::SOLO).offers = None;
    if bytes(&s) == bytes(&base) {
        failures.push("State.stars with Career.offers does not move the encoding".into());
    }
    // The offers: `set_counts`, on the engine's own value.
    let mut s = base.clone();
    let offers = s.players.career_mut(PlayerIdx::SOLO).offers.as_mut();
    offers.unwrap().set_counts.perturb();
    if bytes(&s) == bytes(&base) {
        failures.push("Offers.set_counts does not move the encoding".into());
    }
    assert!(
        failures.is_empty(),
        "{} fields:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Each cap of the enemy combat fields (ADR-SIM-5 point 9): the value at the cap decodes and
/// round-trips, one past it is refused, and a fresh agent holds zero.
#[test]
fn the_enemy_combat_fields_are_bounded_at_decode() {
    use crate::limits::*;
    use crate::sim::state::{FoeControl, Stagger};
    let at_cap = FoeControl {
        flinch: MAX_FLINCH_TICKS,
        flinch_immune: MAX_FLINCH_IMMUNE_TICKS,
        hard_controls: MAX_CONTROL_REPEATS,
        hard_control_reset: MAX_CONTROL_RESET_TICKS,
        knocked_down: MAX_DOWN_TICKS,
    };
    round_trip(&at_cap);
    let refused = |f: &dyn Fn(&mut FoeControl)| {
        let mut c = at_cap;
        f(&mut c);
        assert!(matches!(
            from_bytes::<FoeControl>(&to_bytes(&c)),
            Err(DecodeError::Invalid(_))
        ));
    };
    refused(&|c| c.flinch += 1);
    refused(&|c| c.flinch_immune += 1);
    refused(&|c| c.hard_controls += 1);
    refused(&|c| c.hard_control_reset += 1);
    refused(&|c| c.knocked_down += 1);

    let at_cap = Stagger {
        gauge: MAX_STAGGER,
        breaks: MAX_STAGGER_BREAKS,
        drain: MAX_STAGGER_DRAIN_TICKS,
        staggered: MAX_STAGGERED_TICKS,
        total: MAX_STAGGERED_TICKS,
    };
    round_trip(&at_cap);
    let refused = |f: &dyn Fn(&mut Stagger)| {
        let mut c = at_cap;
        f(&mut c);
        assert!(matches!(
            from_bytes::<Stagger>(&to_bytes(&c)),
            Err(DecodeError::Invalid(_))
        ));
    };
    refused(&|c| c.gauge += 1);
    refused(&|c| c.breaks += 1);
    refused(&|c| c.drain += 1);
    refused(&|c| c.staggered += 1);
    refused(&|c| c.total += 1);
    assert_eq!(Stagger::default().total, 0);

    let fresh = engine();
    let s = fresh.run.live();
    for a in s.enemies.iter().chain(&s.companions) {
        assert_eq!(a.control, FoeControl::default());
    }
}

/// The bytes of one `FoeControl` block: its five fields (the knockdown's window lives in the
/// status store from format 19).
fn foe_control_block(knocked_down: u16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(0u16.to_le_bytes()); // flinch
    b.extend(0u16.to_le_bytes()); // flinch_immune
    b.push(0); // hard_controls
    b.extend(0u16.to_le_bytes()); // hard_control_reset
    b.extend(knocked_down.to_le_bytes());
    b
}

/// A foe's control block is nine bytes: the window left it for the status store (ADR-SAVE-4).
#[test]
fn an_encoded_default_foe_control_is_nine_bytes() {
    use crate::sim::state::FoeControl;
    assert_eq!(to_bytes(&FoeControl::default()).len(), 9);
    assert_eq!(to_bytes(&FoeControl::default()), foe_control_block(0));
}

/// The window is held to `MAX_EXPOSED_TICKS` in the store and never below the knockdown it
/// extends, which `AgentState::decode` checks across the two blocks; a boss and a part hold none
/// (ADR-SIM-5 point 9).
#[test]
fn the_exposed_window_is_bounded_in_the_store_and_against_the_knockdown() {
    use crate::sim::state::{AgentState, StatusStore};
    let store = |exposed: u16| StatusStore {
        exposed,
        ..StatusStore::default()
    };
    // The store alone: the cap, with the window's two bytes last.
    let at_cap = store(480);
    round_trip_hashed(&at_cap);
    assert_eq!(
        to_bytes(&at_cap)[to_bytes(&at_cap).len() - 2..],
        480u16.to_le_bytes()
    );
    let refused = |bytes: Vec<u8>, what: &str| match from_bytes::<StatusStore>(&bytes) {
        Err(DecodeError::Invalid(m)) => assert!(m.contains(what), "{m}"),
        other => panic!("not refused as {what}: {other:?}"),
    };
    refused(to_bytes(&store(481)), "exposed past its bound");
    // An agent: the window below the knockdown is refused, at it is not.
    let agent = |down: u16, exposed: u16| {
        let mut s = base();
        s.enemies[0].control.knocked_down = down;
        s.enemies[0].statuses.exposed = exposed;
        s.enemies[0].clone()
    };
    match from_bytes::<AgentState>(&to_bytes(&agent(5, 4))) {
        Err(DecodeError::Invalid(m)) => assert!(m.contains("exposed below knocked_down"), "{m}"),
        other => panic!("not refused: {other:?}"),
    }
    round_trip_hashed(&agent(5, 5));
    round_trip_hashed(&agent(0, 480));
    // A boss and a part hold none.
    let mut s = base();
    s.boss.as_mut().unwrap().statuses.exposed = 1;
    assert!(
        from_bytes::<crate::sim::state::BossState>(&to_bytes(s.boss.as_ref().unwrap())).is_err()
    );
    let mut s = base();
    s.boss.as_mut().unwrap().parts[0].statuses.exposed = 1;
    assert!(
        from_bytes::<crate::sim::state::PartState>(&to_bytes(&s.boss.as_ref().unwrap().parts[0]))
            .is_err()
    );
}

/// Each cap of the player combat fields: the value at the cap decodes and round-trips, one past
/// it is refused; a rally above the player's own maximum is refused too.
#[test]
fn the_player_combat_fields_are_bounded_at_decode() {
    use crate::limits::*;
    use crate::sim::state::PlayerCombat;
    let at_cap = PlayerCombat {
        perfect_window: MAX_PERFECT_WINDOW_TICKS,
        perfect_slow: MAX_PERFECT_SLOW_TICKS,
        perfect_cooldown: MAX_PERFECT_COOLDOWN_TICKS,
        weapon_gauge: MAX_WEAPON_GAUGE,
        gauge_step_fill: MAX_WEAPON_GAUGE,
        rally: MAX_RALLY,
        rally_ticks: MAX_RALLY_TICKS,
        spirit_level: MAX_SPIRIT_LEVEL,
        spirit_decay: MAX_SPIRIT_DECAY_TICKS,
        counter_window: MAX_COUNTER_WINDOW_TICKS,
        combo_tempo: MAX_TEMPO_STACKS,
        giant_trigger: MAX_TRIGGER_TICKS,
        ranged_grace: MAX_RANGED_GRACE_TICKS,
        counter_bonus_step: MAX_COUNTER_BONUS_STEP,
        counter_payout: MAX_COUNTER_PAYOUT,
        size_stacks: MAX_SIZE_STACKS,
        size_ticks: MAX_SIZE_TICKS,
        rune_fire_owed: MAX_RUNE_FIRE_OWED,
        encore_ticks: MAX_ENCORE_TICKS,
        encore_ready: MAX_ENCORE_READY,
        step_flags: MAX_STEP_FLAGS,
        ride_left: MAX_RIDE_TICKS,
        ride_total: MAX_RIDE_TICKS,
        accent_count: MAX_ACCENT_EVERY,
        song_attack_ticks: MAX_SONG_TICKS,
        song_speed_ticks: MAX_SONG_TICKS,
        song_regen_ticks: MAX_SONG_TICKS,
        song_attack_source: MAX_PLAYERS - 1,
        song_speed_source: MAX_PLAYERS - 1,
        song_regen_source: MAX_PLAYERS - 1,
        beat_anchor: 0,
        element_cycle: MAX_CYCLE_LEN - 1,
        harvest_extended: MAX_HARVEST_EXTEND_TICKS,
    };
    round_trip(&at_cap);
    let refused = |f: &dyn Fn(&mut PlayerCombat)| {
        let mut c = at_cap;
        f(&mut c);
        assert!(matches!(
            from_bytes::<PlayerCombat>(&to_bytes(&c)),
            Err(DecodeError::Invalid(_))
        ));
    };
    refused(&|c| c.perfect_window += 1);
    refused(&|c| c.perfect_slow += 1);
    refused(&|c| c.perfect_cooldown += 1);
    refused(&|c| c.weapon_gauge += 1);
    refused(&|c| c.gauge_step_fill += 1);
    refused(&|c| c.rally += 1);
    refused(&|c| c.rally_ticks += 1);
    refused(&|c| c.spirit_level += 1);
    refused(&|c| c.spirit_decay += 1);
    refused(&|c| c.counter_window += 1);
    refused(&|c| c.combo_tempo += 1);
    refused(&|c| c.giant_trigger += 1);
    refused(&|c| c.ranged_grace += 1);
    refused(&|c| c.counter_bonus_step += 1);
    refused(&|c| c.counter_bonus_step = 255);
    refused(&|c| c.counter_payout += 1);
    refused(&|c| c.counter_payout = 255);
    refused(&|c| c.size_stacks += 1);
    refused(&|c| c.size_ticks += 1);
    refused(&|c| c.rune_fire_owed += 1);
    refused(&|c| c.rune_fire_owed = 255);
    refused(&|c| c.encore_ticks += 1);
    refused(&|c| c.encore_ready += 1);
    refused(&|c| c.encore_ready = 255);
    // A mask, not a cap: any bit outside `MAX_STEP_FLAGS` is refused, a valid bit beside it too.
    assert_eq!(MAX_STEP_FLAGS, 2047);
    for bad in [2048u16, 1 << 11, 2049, 0x8000, 0xFFFF] {
        refused(&|c| c.step_flags = bad);
    }
    for ok in 0..=2047u16 {
        let mut c = at_cap;
        c.step_flags = ok;
        round_trip(&c);
    }
    for bit in 0..9 {
        let mut c = at_cap;
        c.step_flags = 1 << bit;
        round_trip_hashed(&c);
    }
    // The flags are two bytes; only they differ between a set and a clear block.
    let (mut set, mut clear) = (at_cap, at_cap);
    (set.step_flags, clear.step_flags) = (STEP_FLAG_OUTER_PAID, 0);
    let (a, b) = (to_bytes(&set), to_bytes(&clear));
    assert_eq!(a.len(), b.len());
    let flags_at = a.len() - 21;
    assert_eq!(a[..flags_at - 2], b[..flags_at - 2]);
    assert_eq!(a[flags_at..], b[flags_at..]);
    assert_eq!((a[flags_at - 2], b[flags_at - 2]), (1, 0));
    assert_ne!(hash_of(&set), hash_of(&clear));
    round_trip_hashed(&set);

    let mut p = solo(&base()).clone();
    p.combat.rally = p.max_hp;
    round_trip(&p);
    p.combat.rally = p.max_hp + 1;
    assert_eq!(
        from_bytes::<PlayerState>(&to_bytes(&p)),
        Err(DecodeError::Invalid("rally past its bound"))
    );

    let fresh = engine();
    assert_eq!(
        fresh.run.live().players[PlayerIdx::SOLO].combat,
        PlayerCombat::default()
    );
    assert_eq!(
        fresh.run.live().players[PlayerIdx::SOLO]
            .combat
            .counter_bonus_step,
        0
    );
    assert_eq!(
        fresh.run.live().players[PlayerIdx::SOLO]
            .combat
            .counter_payout,
        0
    );
}

/// The queue and its entries are bounded at decode: a `Repeat` at its caps round-trips, an owner
/// of `MAX_PLAYERS`, a percent past `MAX_PCT`, a hit list past `MAX_REPEAT_TARGETS` and a queue
/// past `MAX_REPEATS_QUEUED` are each refused; the place anchor round-trips; a fresh state's
/// queue is empty.
#[test]
fn the_repeat_queue_is_bounded_at_decode() {
    use crate::limits::*;
    use crate::sim::state::{MAX_PLAYERS, Repeat, RepeatAnchor};
    let pct = u16::try_from(MAX_PCT).unwrap();
    let targets = u32::try_from(MAX_REPEAT_TARGETS).unwrap();
    let place = Repeat {
        owner: MAX_PLAYERS - 1,
        due: 9,
        percent: pct,
        proc_pct: Some(u16::try_from(crate::expertise::MAX_PROC_PCT).unwrap()),
        anchor: RepeatAnchor::Place {
            at: crate::fixed::Point::default(),
            facing: crate::sim::state::Dir::UP,
        },
        attack: crate::sim::AttackIndex(3),
        phase: 2,
        damage: u32::MAX,
        width_pct: crate::rewards::MAX_RANGE_PCT,
        bleed: 3,
        stack_given: MAX_STACK_GIVEN,
        queued: 9,
        from_burst: MAX_FROM_BURST,
        element: 0,
    };
    round_trip_hashed(&place);
    let full = Repeat {
        anchor: RepeatAnchor::HitList((0..targets).map(EntityId).collect()),
        ..place
    };
    round_trip_hashed(&full);
    let refused = |r: &Repeat| {
        assert!(matches!(
            from_bytes::<Repeat>(&to_bytes(r)),
            Err(DecodeError::Invalid(_))
        ));
    };
    refused(&Repeat {
        owner: MAX_PLAYERS,
        ..place
    });
    refused(&Repeat {
        percent: pct + 1,
        ..place
    });
    refused(&Repeat {
        proc_pct: Some(u16::try_from(crate::expertise::MAX_PROC_PCT).unwrap() + 1),
        ..place
    });
    refused(&Repeat {
        width_pct: crate::rewards::MAX_RANGE_PCT + 1,
        ..place
    });
    // `stack_given`, `queued`, `from_burst` and `element` come after `bleed`: the element byte is
    // the last, and the bleed byte is the eighth from the end.
    let placed = to_bytes(&Repeat {
        element: 4,
        ..place
    });
    assert_eq!(placed[placed.len() - 8], 3);
    assert_eq!(placed[placed.len() - 7], 1);
    assert_eq!(
        placed[placed.len() - 6..placed.len() - 2],
        9u32.to_le_bytes()
    );
    assert_eq!(placed[placed.len() - 2], 1);
    assert_eq!(placed[placed.len() - 1], 4);
    refused(&Repeat {
        stack_given: MAX_STACK_GIVEN + 1,
        ..place
    });
    refused(&Repeat {
        stack_given: 255,
        ..place
    });
    refused(&Repeat {
        queued: place.due + 1,
        ..place
    });
    round_trip_hashed(&Repeat { queued: 0, ..place });
    round_trip_hashed(&Repeat {
        bleed: 255,
        ..place
    });
    // No factor round-trips too.
    round_trip_hashed(&Repeat {
        proc_pct: None,
        ..place
    });
    // A hit list of one past the cap: the bytes are written by hand (the type holds no more).
    let mut bytes = to_bytes(&full);
    let at = 1 + 4 + 2 + (1 + 2) + 1;
    bytes[at..at + 4].copy_from_slice(&(targets + 1).to_le_bytes());
    bytes.splice(at + 4..at + 4, 0u32.to_le_bytes());
    assert!(matches!(
        from_bytes::<Repeat>(&bytes),
        Err(DecodeError::Invalid(_))
    ));

    let mut s = base();
    s.repeats = vec![place; MAX_REPEATS_QUEUED];
    let fresh = engine();
    assert!(decoded(&bytes_of(&s), fresh.run.live()).is_ok());
    s.repeats.push(place);
    assert!(matches!(
        decoded(&bytes_of(&s), fresh.run.live()),
        Err(DecodeError::Invalid(_))
    ));
    assert!(fresh.run.live().repeats.is_empty());
}

/// The lingering areas are bounded at decode: an entry at its caps round-trips, each field one
/// past its bound is refused, as are a queue past `MAX_LINGERS_ALIVE` and more than
/// `MAX_LINGERS_PER_OWNER` entries of one owner. A fresh state holds none, and every Wave 3 field
/// is zero.
#[test]
fn the_linger_queue_is_bounded_at_decode() {
    use crate::attack::ZoneShape;
    use crate::fixed::Point;
    use crate::limits::*;
    use crate::sim::state::{Dir, Linger, LingerAnchor, MAX_PLAYERS};
    let max_proc = u16::try_from(crate::expertise::MAX_PROC_PCT).unwrap();
    let max_radius = crate::validate::limits::MAX_RADIUS;
    let at_cap = Linger {
        owner: MAX_PLAYERS - 1,
        anchor: LingerAnchor::Place {
            at: Point::default(),
            facing: Dir::UP,
        },
        ticks_left: MAX_LINGER_TICKS,
        ticks: MAX_LINGER_TICKS,
        next_pulse: MAX_LINGER_TICKS,
        rate_ticks: MAX_LINGER_TICKS,
        damage: u32::MAX,
        damage_pct: u16::try_from(MAX_PCT).unwrap(),
        shape: ZoneShape::Line {
            length: Fx(max_radius),
            width: Fx(max_radius),
        },
        pull: Fx(MAX_LINGER_PULL_PX * crate::fixed::UNITS_PER_PX),
        cuts_orbs: true,
        proc_pct: Some(max_proc),
        damage_type: Some(crate::attack::DamageType::ALL[crate::attack::DamageType::ALL.len() - 1]),
    };
    round_trip_hashed(&at_cap);
    round_trip_hashed(&Linger {
        anchor: LingerAnchor::Player,
        proc_pct: None,
        shape: ZoneShape::Circle { radius: Fx(1) },
        rate_ticks: 1,
        next_pulse: 1,
        pull: Fx(0),
        ..at_cap
    });
    let refused = |l: &Linger| {
        assert!(matches!(
            from_bytes::<Linger>(&to_bytes(l)),
            Err(DecodeError::Invalid(_))
        ));
    };
    let with = |f: &dyn Fn(&mut Linger)| {
        let mut l = at_cap;
        f(&mut l);
        l
    };
    refused(&with(&|l| l.owner = MAX_PLAYERS));
    refused(&with(&|l| l.ticks_left += 1));
    refused(&with(&|l| l.ticks += 1));
    refused(&with(&|l| l.next_pulse += 1));
    refused(&with(&|l| l.rate_ticks += 1));
    refused(&with(&|l| l.rate_ticks = 0));
    refused(&with(&|l| l.damage_pct += 1));
    refused(&with(&|l| {
        l.pull = Fx(MAX_LINGER_PULL_PX * crate::fixed::UNITS_PER_PX + 1)
    }));
    refused(&with(&|l| l.proc_pct = Some(max_proc + 1)));
    refused(&with(&|l| {
        l.shape = ZoneShape::Circle {
            radius: Fx(max_radius + 1),
        }
    }));
    refused(&with(&|l| {
        l.shape = ZoneShape::Line {
            length: Fx(max_radius),
            width: Fx(max_radius + 1),
        }
    }));
    // An anchor tag past the two, written by hand: the anchor's tag follows the owner byte.
    let mut bytes = to_bytes(&at_cap);
    bytes[1] = 2;
    assert!(matches!(
        from_bytes::<Linger>(&bytes),
        Err(DecodeError::Invalid(_))
    ));

    let fresh = engine();
    let mut s = base();
    let owned = |owner: u8| Linger { owner, ..at_cap };
    s.lingers = (0..MAX_LINGERS_PER_OWNER).map(|_| owned(0)).collect();
    assert!(decoded(&bytes_of(&s), fresh.run.live()).is_ok());
    s.lingers.push(owned(0));
    assert!(matches!(
        decoded(&bytes_of(&s), fresh.run.live()),
        Err(DecodeError::Invalid(_))
    ));
    // The whole queue: four owners' worth is more than the slots; one owner short of the cap each.
    s.lingers = (0..MAX_LINGERS_ALIVE)
        .map(|n| owned(u8::try_from(n % usize::from(MAX_PLAYERS)).unwrap()))
        .collect();
    // The queue is inline and cannot hold a 17th: patch the saved bytes of 16 areas to say 17 and
    // add one more entry, so decode meets a queue over the cap.
    let full = bytes_of(&s);
    s.lingers.pop();
    let short = bytes_of(&s);
    let entry = full.len() - short.len();
    let at = full.iter().zip(&short).position(|(a, b)| a != b).unwrap();
    let mut over = full.clone();
    over[at] = u8::try_from(MAX_LINGERS_ALIVE + 1).unwrap();
    let one = full[at + 4..at + 4 + entry].to_vec();
    let end = at + 4 + entry * MAX_LINGERS_ALIVE;
    over.splice(end..end, one);
    assert!(matches!(
        decoded(&over, fresh.run.live()),
        Err(DecodeError::Invalid(_))
    ));
    // A fresh state: no area and every new field zero.
    assert!(fresh.run.live().lingers.is_empty());
    let c = &fresh.run.live().players[PlayerIdx::SOLO].combat;
    assert_eq!(
        (
            c.size_stacks,
            c.size_ticks,
            c.rune_fire_owed,
            c.encore_ticks,
            c.encore_ready
        ),
        (0, 0, 0, 0, 0)
    );
    assert!(
        fresh.run.live().players[PlayerIdx::SOLO]
            .sweep_hits
            .is_empty()
    );
}

/// The relations between a lingering area's fields are checked at decode, each border accepted and
/// one past it refused: the age against the length, the next pulse against the rate, a positive
/// damage, a place anchor's facing and position, a following area's shape, the owner against the
/// presence mask and the zones and areas together against the zone cap (ADR-SAVE-4, ADR-SIM-5).
#[test]
fn a_lingering_areas_fields_agree_with_each_other_at_decode() {
    use crate::attack::ZoneShape;
    use crate::fixed::Point;
    use crate::limits::*;
    use crate::sim::state::{Dir, Linger, LingerAnchor};
    use crate::trig;
    use crate::validate::limits::{FIELD_MARGIN, MAX_MAP_SIDE, MAX_RADIUS};
    let place = |at: Point, facing: Dir| LingerAnchor::Place { at, facing };
    let valid = Linger {
        owner: 0,
        anchor: place(Point::default(), Dir::UP),
        ticks_left: 10,
        ticks: 10,
        next_pulse: 5,
        rate_ticks: 5,
        damage: 100,
        damage_pct: 50,
        shape: ZoneShape::Circle { radius: Fx(256) },
        pull: Fx(0),
        cuts_orbs: false,
        proc_pct: None,
        damage_type: None,
    };
    round_trip_hashed(&valid);
    round_trip_hashed(&Linger {
        damage_type: Some(crate::attack::DamageType::ALL[0]),
        ..valid
    });
    let with = |f: &dyn Fn(&mut Linger)| {
        let mut l = valid;
        f(&mut l);
        l
    };
    let ok = |l: &Linger| round_trip_hashed(l);
    let refused = |l: &Linger| {
        assert!(matches!(
            from_bytes::<Linger>(&to_bytes(l)),
            Err(DecodeError::Invalid(_))
        ));
    };
    refused(&with(&|l| l.ticks_left = 0));
    refused(&with(&|l| l.ticks_left = l.ticks + 1));
    ok(&with(&|l| l.ticks_left = 1));
    refused(&with(&|l| {
        l.ticks = 0;
        l.ticks_left = 0;
    }));
    refused(&with(&|l| l.rate_ticks = l.ticks + 1));
    ok(&with(&|l| {
        l.rate_ticks = l.ticks;
        l.next_pulse = l.ticks
    }));
    refused(&with(&|l| l.next_pulse = 0));
    refused(&with(&|l| l.next_pulse = l.rate_ticks + 1));
    refused(&with(&|l| l.damage = 0));
    let scale = trig::SCALE;
    let facing = |x, y| Dir { x, y };
    ok(&with(&|l| {
        l.anchor = place(Point::default(), facing(scale, 0))
    }));
    refused(&with(&|l| {
        l.anchor = place(Point::default(), facing(scale + 1, 0))
    }));
    refused(&with(&|l| {
        l.anchor = place(Point::default(), facing(0, -scale - 1))
    }));
    // The extremes of the integer are refused, not an overflow.
    refused(&with(&|l| {
        l.anchor = place(Point::default(), facing(i32::MIN, i32::MAX))
    }));
    let high = MAX_MAP_SIDE + FIELD_MARGIN + MAX_RADIUS;
    let low = -(FIELD_MARGIN + MAX_RADIUS);
    let at = |x, y| Point { x: Fx(x), y: Fx(y) };
    ok(&with(&|l| l.anchor = place(at(high, high), Dir::UP)));
    ok(&with(&|l| l.anchor = place(at(low, low), Dir::UP)));
    refused(&with(&|l| l.anchor = place(at(high + 1, 0), Dir::UP)));
    refused(&with(&|l| l.anchor = place(at(0, high + 1), Dir::UP)));
    refused(&with(&|l| l.anchor = place(at(low - 1, 0), Dir::UP)));
    refused(&with(&|l| l.anchor = place(at(0, low - 1), Dir::UP)));
    // A following area is a circle.
    ok(&with(&|l| l.anchor = LingerAnchor::Player));
    refused(&with(&|l| {
        l.anchor = LingerAnchor::Player;
        l.shape = ZoneShape::Arc {
            radius: Fx(256),
            half_angle: 10,
        }
    }));
    refused(&with(&|l| {
        l.anchor = LingerAnchor::Player;
        l.shape = ZoneShape::Line {
            length: Fx(256),
            width: Fx(256),
        }
    }));
    // The owner against the presence mask, and the zone cap over zones and areas together.
    let fresh = engine();
    let mut s = base();
    s.lingers = [Linger { owner: 1, ..valid }].into_iter().collect();
    assert!(matches!(
        decoded(&bytes_of(&s), fresh.run.live()),
        Err(DecodeError::Invalid(_))
    ));
    let cap = usize::try_from(MAX_ZONES_ALIVE).unwrap();
    let zone = s
        .zones
        .first()
        .or_else(|| fresh.run.live().zones.first())
        .cloned()
        .expect("the base state holds a zone");
    s.zones = vec![zone; cap - 2];
    s.lingers = std::iter::repeat_n(valid, 2).collect();
    assert!(decoded(&bytes_of(&s), fresh.run.live()).is_ok());
    s.zones.push(s.zones[0].clone());
    assert!(matches!(
        decoded(&bytes_of(&s), fresh.run.live()),
        Err(DecodeError::Invalid(_))
    ));
}

/// A short ride's ram (5 ticks of ride left, 10 of rate) decodes in a full state: the ride's 5 as
/// `ticks_left`, the rate as `ticks`. Red against a decoder that held `ticks` to the ride's ticks left
/// (a mutation that refuses `rate_ticks` past `ticks_left`, which I ran: `expect("decodes")` fails).
#[test]
fn a_short_rides_ram_decodes_in_a_full_state() {
    use crate::attack::ZoneShape;
    use crate::sim::state::{Linger, LingerAnchor};
    let fresh = engine();
    let mut s = base();
    s.lingers = [Linger {
        owner: 0,
        anchor: LingerAnchor::Ride,
        ticks_left: 5,
        ticks: 10,
        next_pulse: 10,
        rate_ticks: 10,
        damage: 100,
        damage_pct: 30,
        shape: ZoneShape::Circle { radius: Fx(256) },
        pull: Fx(0),
        cuts_orbs: false,
        proc_pct: None,
        damage_type: None,
    }]
    .into_iter()
    .collect();
    s.players[PlayerIdx::SOLO].combat.ride_left = 5;
    let back = decoded(&bytes_of(&s), fresh.run.live()).expect("decodes");
    let l = back.lingers[0];
    assert_eq!((l.ticks_left, l.ticks, l.rate_ticks), (5, 10, 10));
    assert_eq!(l.anchor, LingerAnchor::Ride);
}

fn bytes_of(s: &State) -> Vec<u8> {
    bytes(s)
}

/// A ride-bound area: tag 2 round-trips, hashes apart from the same entry on the player, is a
/// circle, and a tag past it is refused; a state holding one decodes only while its owner's ride
/// runs.
#[test]
fn a_ride_anchored_linger_round_trips_and_needs_its_owners_ride() {
    use crate::attack::ZoneShape;
    use crate::sim::state::{Linger, LingerAnchor};
    let ram = Linger {
        owner: 0,
        anchor: LingerAnchor::Ride,
        ticks_left: 10,
        ticks: 12,
        next_pulse: 5,
        rate_ticks: 5,
        damage: 100,
        damage_pct: 30,
        shape: ZoneShape::Circle { radius: Fx(256) },
        pull: Fx(0),
        cuts_orbs: false,
        proc_pct: None,
        damage_type: None,
    };
    round_trip_hashed(&ram);
    let on_player = Linger {
        anchor: LingerAnchor::Player,
        ..ram
    };
    assert_ne!(hash_of(&ram), hash_of(&on_player), "tag 2, not tag 1");
    assert_eq!(*to_bytes(&ram.anchor).as_slice(), [2u8]);
    assert!(from_bytes::<LingerAnchor>(&[3u8]).is_err(), "tag 3");
    assert!(from_bytes::<LingerAnchor>(&[255u8]).is_err(), "tag 255");
    for shape in [
        ZoneShape::Arc {
            radius: Fx(256),
            half_angle: 10,
        },
        ZoneShape::Line {
            length: Fx(256),
            width: Fx(256),
        },
    ] {
        assert!(matches!(
            from_bytes::<Linger>(&to_bytes(&Linger { shape, ..ram })),
            Err(DecodeError::Invalid(_))
        ));
    }
    let fresh = engine();
    let mut s = base();
    s.lingers = [ram].into_iter().collect();
    s.players[PlayerIdx::SOLO].combat.ride_left = 0;
    assert!(
        matches!(
            decoded(&bytes_of(&s), fresh.run.live()),
            Err(DecodeError::Invalid(_))
        ),
        "no ride: refused"
    );
    s.players[PlayerIdx::SOLO].combat.ride_left = 9;
    assert!(
        matches!(
            decoded(&bytes_of(&s), fresh.run.live()),
            Err(DecodeError::Invalid(_))
        ),
        "the ram's ticks_left 10 is not the ride's 9"
    );
    s.players[PlayerIdx::SOLO].combat.ride_left = 10;
    let back = decoded(&bytes_of(&s), fresh.run.live()).expect("a ride runs");
    assert_eq!(back.lingers[0].anchor, LingerAnchor::Ride);
}

/// A downed enemy round-trips through the savepoint codec and hashes as it did.
#[test]
fn a_knocked_down_enemy_round_trips_with_an_equal_hash() {
    let mut s = base();
    s.enemies[0].control.knocked_down = 17;
    s.enemies[0].statuses.exposed = 17;
    round_trip_hashed(&s.enemies[0]);
}

/// A foe standing inside its knockdown's window round-trips with the window and an equal hash.
#[test]
fn an_exposed_enemy_round_trips_with_an_equal_hash() {
    let mut s = base();
    s.enemies[0].control.knocked_down = 3;
    s.enemies[0].statuses.exposed = 63;
    round_trip_hashed(&s.enemies[0]);
}

/// A staggered elite round-trips through the savepoint codec with both stagger fields and an
/// equal hash.
#[test]
fn a_staggered_elite_round_trips_with_both_stagger_fields() {
    let mut s = base();
    let g = &mut s.enemies[0].elite.as_mut().unwrap().stagger;
    g.staggered = 70;
    g.total = 120;
    round_trip_hashed(&s.enemies[0]);
    let back: AgentState = from_bytes(&to_bytes(&s.enemies[0])).unwrap();
    let g = back.elite.as_ref().unwrap().stagger;
    assert_eq!((g.staggered, g.total), (70, 120));
}

/// T3: the repeat bleed is status tag 7, in the bytes and in the hash; the first undefined tag is 8.
#[test]
fn the_repeat_bleed_is_status_tag_seven() {
    assert_eq!(to_bytes(&StatusKind::Stun), [6]);
    assert_eq!(to_bytes(&StatusKind::RepeatBleed), [7]);
    assert_eq!(
        from_bytes::<StatusKind>(&[7]).unwrap(),
        StatusKind::RepeatBleed
    );
    assert!(from_bytes::<StatusKind>(&[8]).is_err());
    assert_ne!(
        hash_of(&StatusKind::RepeatBleed),
        hash_of(&StatusKind::Stun)
    );
}

use crate::limits::MAX_SWEEP_COUNT as SWEEP_CAP;

/// A solo player holding `ids` as the swing's hit record.
fn with_record(ids: &[u32]) -> PlayerState {
    let mut p = solo(&base()).clone();
    p.sweep_hits = ids.iter().map(|&n| EntityId(n)).collect();
    p
}

fn ascending(len: u32) -> Vec<u32> {
    (0..len)
        .map(|i| u32::from(crate::id::MAX_PLAYERS) + i)
        .collect()
}

#[test]
fn the_swing_record_round_trips_and_takes_four_bytes_an_id() {
    let empty = to_bytes(&with_record(&[]));
    for len in [0u32, 1, u32::from(SWEEP_CAP)] {
        let p = with_record(&ascending(len));
        round_trip_hashed(&p);
        assert_eq!(to_bytes(&p).len(), empty.len() + 4 * len as usize);
    }
    // The whole state carries the record at the cap.
    let mut s = base();
    s.players[PlayerIdx::SOLO].sweep_hits = ascending(u32::from(SWEEP_CAP))
        .into_iter()
        .map(EntityId)
        .collect();
    let back = decoded(&bytes(&s), &base()).unwrap();
    assert_eq!(bytes(&back), bytes(&s));
    assert_eq!(solo(&back).sweep_hits, solo(&s).sweep_hits);
}

#[test]
fn the_swing_record_is_refused_unless_sorted_distinct_and_in_range() {
    let refused = |ids: &[u32]| {
        assert!(
            matches!(
                from_bytes::<PlayerState>(&to_bytes(&with_record(ids))),
                Err(DecodeError::Invalid(_))
            ),
            "{ids:?} decoded"
        );
    };
    refused(&ascending(u32::from(SWEEP_CAP) + 1));
    refused(&[5, 4]);
    refused(&[4, 4]);
    refused(&[2]);
    refused(&[crate::id::MAX_ENTITY_NUMBER]);
    refused(&[4, crate::id::MAX_ENTITY_NUMBER]);
    // The edges decode.
    let ok = with_record(&[3, crate::id::MAX_ENTITY_NUMBER - 1]);
    round_trip(&ok);
}

#[test]
fn a_lingering_areas_damage_type_round_trips_over_the_closed_list_and_refuses_the_rest() {
    use crate::attack::DamageType;
    let mut l = base().lingers[0];
    l.damage_type = None;
    round_trip_hashed(&l);
    let none_len = to_bytes(&l).len();
    for t in DamageType::ALL {
        l.damage_type = Some(t);
        round_trip_hashed(&l);
        assert_eq!(to_bytes(&l).len(), none_len + 1);
    }
    // A tag past 1, and a type byte past the closed list, are refused.
    l.damage_type = None;
    let mut b = to_bytes(&l);
    *b.last_mut().unwrap() = 2;
    assert!(matches!(
        from_bytes::<crate::sim::state::Linger>(&b),
        Err(DecodeError::Invalid(_))
    ));
    l.damage_type = Some(DamageType::Slash);
    let mut b = to_bytes(&l);
    *b.last_mut().unwrap() = u8::try_from(DamageType::ALL.len()).unwrap();
    assert!(matches!(
        from_bytes::<crate::sim::state::Linger>(&b),
        Err(DecodeError::Invalid(_))
    ));
}

/// The bounds of a burst's and a content status's fields (ADR-SVC-1, ADR-SIM-5 point 9): each is
/// held at its cap and refused one past it; a content row is refused below the built-ins, at the
/// table's size, and twice in one store; `ticks_left` past `total` is refused. The boss's own
/// store holds content by design (a part's hit puts its rows there), so it is not refused.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    reason = "each value is a cap or one past it, which fits its field"
)]
fn a_burst_and_a_content_status_are_held_to_their_caps() {
    use crate::limits::*;
    let fresh = engine();
    let live = fresh.run.live();
    let refused = |s: &State| decoded(&bytes_of(s), live).is_err();

    // Each burst field: (name, the cap, how to set it).
    type Set = fn(&mut StatusBurst, u64);
    let burst_caps: [(&str, u64, Set); 7] = [
        ("row", (MAX_STATUS_TABLE_ROWS - 1) as u64, |b, v| {
            b.row = v as u8
        }),
        ("spread_count", u64::from(MAX_BURST_SPREAD_COUNT), |b, v| {
            b.spread_count = v as u8
        }),
        (
            "spread_radius",
            u64::from(crate::rewards::MAX_BURST_RADIUS_PX),
            |b, v| b.spread_radius = v as u16,
        ),
        ("spread_stacks", u64::from(MAX_STATUS_STACKS), |b, v| {
            b.spread_stacks = v as u8
        }),
        ("power", u64::from(MAX_STATUS_POWER), |b, v| {
            b.power = v as u32
        }),
        (
            "at.x",
            crate::validate::limits::MAX_MAP_SIDE as u64
                + (crate::validate::limits::FIELD_MARGIN + crate::validate::limits::MAX_RADIUS)
                    as u64,
            |b, v| b.at.x = crate::fixed::Fx(v as i32),
        ),
        (
            "at.y",
            crate::validate::limits::MAX_MAP_SIDE as u64
                + (crate::validate::limits::FIELD_MARGIN + crate::validate::limits::MAX_RADIUS)
                    as u64,
            |b, v| b.at.y = crate::fixed::Fx(v as i32),
        ),
    ];
    for (name, cap, set) in burst_caps {
        let mut s = base();
        set(&mut s.status_bursts[0], cap);
        assert!(!refused(&s), "burst {name} at its cap {cap}");
        set(&mut s.status_bursts[0], cap + 1);
        assert!(refused(&s), "burst {name} one past its cap");
    }
    // A burst row below the built-ins.
    let mut s = base();
    s.status_bursts[0].row = u8::try_from(MAX_BUILTIN_SLOTS - 1).unwrap();
    assert!(refused(&s), "burst row below the built-ins");
    s.status_bursts[0].row = u8::try_from(MAX_BUILTIN_SLOTS).unwrap();
    assert!(!refused(&s), "burst row on the first content row");

    // A content status: each field at its cap, then one past.
    type SetC = fn(&mut ContentStatus, u64);
    let content_caps: [(&str, u64, SetC); 5] = [
        ("row", (MAX_STATUS_TABLE_ROWS - 1) as u64, |c, v| {
            c.row = v as u8
        }),
        ("stacks", u64::from(MAX_STATUS_STACKS), |c, v| {
            c.stacks = v as u8
        }),
        ("value_pct", u64::from(MAX_PCT), |c, v| {
            c.value_pct = v as u16
        }),
        ("total", u64::from(MAX_STATUS_TICKS), |c, v| {
            c.total = v as u32
        }),
        ("ticks_left", u64::from(MAX_STATUS_TICKS), |c, v| {
            c.ticks_left = v as u32
        }),
    ];
    for (name, cap, set) in content_caps {
        let mut s = base();
        s.enemies[0].statuses.content[0].total = MAX_STATUS_TICKS;
        set(&mut s.enemies[0].statuses.content[0], cap);
        assert!(!refused(&s), "content {name} at its cap {cap}");
        set(&mut s.enemies[0].statuses.content[0], cap + 1);
        assert!(refused(&s), "content {name} one past its cap");
    }
    // Ticks left past the total; equal is held.
    let mut s = base();
    let c = &mut s.enemies[0].statuses.content[0];
    c.total = 6;
    c.ticks_left = 6;
    assert!(!refused(&s), "ticks_left equal to total");
    s.enemies[0].statuses.content[0].ticks_left = 7;
    assert!(refused(&s), "ticks_left past total");
    // A duplicate row in one store; a second row is held.
    let mut s = base();
    let first = s.enemies[0].statuses.content[0];
    s.enemies[0].statuses.content.push(ContentStatus {
        row: first.row + 1,
        ..first
    });
    assert!(!refused(&s), "two content statuses on two rows");
    s.enemies[0].statuses.content[1].row = first.row;
    assert!(refused(&s), "a duplicate content row");
    // The boss's own store holds content by design.
    let mut s = base();
    let first = s.enemies[0].statuses.content[0];
    s.boss.as_mut().unwrap().statuses.content.push(first);
    assert!(!refused(&s), "content on the boss's own store");
}

/// The refusals of the status store and the burst queue (ADR-SIM-5 point 9, ADR-SAVE-4).
#[test]
fn the_status_store_and_the_burst_queue_refuse_what_is_past_their_bounds() {
    let fresh = engine();
    let live = fresh.run.live();
    let refused = |s: &State| decoded(&bytes_of(s), live).is_err();
    assert!(!refused(&base()), "the base state decodes");

    // A queue of 501 bursts, a radius or a percent one past its bound.
    let mut s = base();
    let burst = s.status_bursts[0];
    s.status_bursts = vec![burst; crate::limits::MAX_PENDING_BURSTS];
    assert!(!refused(&s));
    s.status_bursts.push(burst);
    assert!(refused(&s), "501 bursts");
    let mut s = base();
    s.status_bursts[0].radius = u16::try_from(crate::rewards::MAX_BURST_RADIUS_PX + 1).unwrap();
    assert!(refused(&s), "burst radius one past");
    let mut s = base();
    s.status_bursts[0].damage_pct = u16::try_from(crate::limits::MAX_PCT + 1).unwrap();
    assert!(refused(&s), "burst damage_pct one past");

    // The content list: the cap of entries decodes, one past it (the length prefix says 7 and
    // a seventh entry follows) is refused as a list too long.
    let entry = base().enemies[0].statuses.content[0];
    let cap = crate::limits::MAX_CONTENT_SLOTS;
    let list: crate::inline::InlineVec<ContentStatus, { crate::limits::MAX_CONTENT_SLOTS }> =
        std::iter::repeat_n(entry, cap).collect();
    round_trip(&list);
    let mut seven = to_bytes(&list);
    seven[0] = u8::try_from(cap + 1).unwrap();
    seven.extend(to_bytes(&entry));
    assert_eq!(
        from_bytes::<crate::inline::InlineVec<ContentStatus, { crate::limits::MAX_CONTENT_SLOTS }>>(
            &seven
        ),
        Err(DecodeError::Invalid("list too long")),
        "7 content entries, one past the cap of 6"
    );

    // A content row below the built-ins.
    let mut s = base();
    s.enemies[0].statuses.content[0].row = 7;
    assert!(refused(&s), "content row of 7");
    // Content on a player, a companion and a boss part; a cooldown on each.
    let content = s.enemies[0].statuses.content[0];
    let mut s = base();
    s.enemies[0].statuses.content[0].row = 9;
    s.companions[0]
        .statuses
        .content
        .push(ContentStatus { row: 9, ..content });
    assert!(refused(&s), "content on a companion");
    let mut s = base();
    s.companions[0].statuses.aura_cooldown[0][0] = 1;
    assert!(refused(&s), "a cooldown on a companion");
    // A player holds neither, by type (`BuiltinStore`): there is nothing to refuse.
    let mut s = base();
    s.boss.as_mut().unwrap().parts[0]
        .statuses
        .content
        .push(ContentStatus { row: 9, ..content });
    assert!(refused(&s), "content on a boss part");
    let mut s = base();
    s.boss.as_mut().unwrap().parts[0].statuses.aura_cooldown[1][1] = 1;
    assert!(refused(&s), "a cooldown on a boss part");
}

/// Each scalar row of the player's mode state is held to its cap at decode: the value at the cap
/// round-trips with an equal hash, one past it is refused ("<field> past its bound").
#[test]
fn a_scalar_row_past_its_cap_is_refused() {
    use crate::limits::*;
    use crate::sim::state::PlayerCombat;
    let at_cap = PlayerCombat {
        ride_left: MAX_RIDE_TICKS,
        ride_total: MAX_RIDE_TICKS,
        accent_count: MAX_ACCENT_EVERY,
        song_attack_ticks: MAX_SONG_TICKS,
        song_speed_ticks: MAX_SONG_TICKS,
        song_regen_ticks: MAX_SONG_TICKS,
        song_attack_source: 2,
        song_speed_source: 2,
        song_regen_source: 2,
        element_cycle: MAX_CYCLE_LEN - 1,
        harvest_extended: MAX_HARVEST_EXTEND_TICKS,
        ..PlayerCombat::default()
    };
    round_trip_hashed(&at_cap);
    let refused = |f: &dyn Fn(&mut PlayerCombat), what: &str| {
        let mut c = at_cap;
        f(&mut c);
        match from_bytes::<PlayerCombat>(&to_bytes(&c)) {
            Err(DecodeError::Invalid(m)) => assert!(m.contains(what), "{m}"),
            other => panic!("not refused as {what}: {other:?}"),
        }
    };
    refused(&|c| c.ride_left += 1, "ride_left past its bound");
    refused(&|c| c.ride_total += 1, "ride_total past its bound");
    refused(&|c| c.accent_count += 1, "accent_count past its bound");
    refused(
        &|c| c.song_attack_ticks += 1,
        "song_attack_ticks past its bound",
    );
    refused(
        &|c| c.song_speed_ticks += 1,
        "song_speed_ticks past its bound",
    );
    refused(
        &|c| c.song_regen_ticks += 1,
        "song_regen_ticks past its bound",
    );
    refused(
        &|c| c.harvest_extended += 1,
        "harvest_extended past its bound",
    );
    refused(
        &|c| c.element_cycle = MAX_CYCLE_LEN,
        "element_cycle past its bound",
    );
    refused(
        &|c| c.song_attack_source = 3,
        "song_attack_source past its bound",
    );
    refused(
        &|c| c.song_speed_source = 3,
        "song_speed_source past its bound",
    );
    refused(
        &|c| c.song_regen_source = 3,
        "song_regen_source past its bound",
    );
    for field in 0..3 {
        refused(
            &|c| match field {
                0 => c.song_attack_ticks = u16::MAX,
                1 => c.song_speed_ticks = u16::MAX,
                _ => c.song_regen_ticks = u16::MAX,
            },
            "past its bound",
        );
    }
    // A non-zero source with a zero timer is accepted.
    let mut idle = at_cap;
    idle.song_attack_ticks = 0;
    round_trip_hashed(&idle);
}

/// The two lists of the player's mode state are refused out of range, as the swing's record is.
#[test]
fn a_list_row_is_refused_out_of_range() {
    use crate::sim::state::StoredStep;
    let with = |dragged: &[u32], stored: &[StoredStep]| {
        let mut p = solo(&base()).clone();
        p.dragged = dragged.iter().copied().collect();
        p.stored = stored.iter().copied().collect();
        p
    };
    let step = |path: u32, depth: u8, song: u8| StoredStep { path, depth, song };
    let refused = |dragged: &[u32], stored: &[StoredStep]| {
        assert!(
            matches!(
                from_bytes::<PlayerState>(&to_bytes(&with(dragged, stored))),
                Err(DecodeError::Invalid(_))
            ),
            "{dragged:?} {stored:?}"
        );
    };
    let ok = |dragged: &[u32], stored: &[StoredStep]| round_trip_hashed(&with(dragged, stored));
    let twelve: Vec<u32> = (3..15).collect();
    ok(&twelve, &[step(0b100000, 6, 2), step(1, 1, 0)]);
    ok(&[], &[]);
    refused(&[5, 4], &[]);
    refused(&[5, 5], &[]);
    refused(&[2], &[]);
    refused(&[1 << 24], &[]);
    refused(&[], &[step(1, 0, 0)]);
    refused(&[], &[step(1, 7, 0)]);
    refused(&[], &[step(0b1000000, 6, 0)]);
    refused(&[], &[step(1, 1, 3)]);
    // The lists' capacities are checked on the bytes: 13 entries and 3 stored steps.
    let mut p = with(&twelve, &[]);
    let mut bytes = to_bytes(&p);
    let at = bytes.len() - 8 - 4 * 12;
    bytes[at..at + 4].copy_from_slice(&13u32.to_le_bytes());
    bytes.splice(at + 4 + 48..at + 4 + 48, 99u32.to_le_bytes());
    assert!(matches!(
        from_bytes::<PlayerState>(&bytes),
        Err(DecodeError::Invalid(_))
    ));
    p.stored = [step(1, 1, 0); 2].into_iter().collect();
    let mut bytes = to_bytes(&p);
    let at = bytes.len() - 2 * 6;
    bytes[at - 4..at].copy_from_slice(&3u32.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 0, 0, 1, 0]);
    assert!(matches!(
        from_bytes::<PlayerState>(&bytes),
        Err(DecodeError::Invalid(_))
    ));
}

/// `from_burst` is a flag after `queued`: 2 is refused, 0 and 1 round-trip at one length.
#[test]
fn a_repeat_from_burst_past_its_bound_is_refused() {
    use crate::sim::state::{Repeat, RepeatAnchor};
    let repeat = |from_burst: u8| Repeat {
        element: 0,
        owner: 0,
        due: 9,
        percent: 50,
        proc_pct: None,
        anchor: RepeatAnchor::HitList(Default::default()),
        attack: crate::sim::AttackIndex(0),
        phase: 0,
        damage: 10,
        width_pct: 0,
        bleed: 0,
        stack_given: 0,
        queued: 0,
        from_burst,
    };
    assert_eq!(
        from_bytes::<Repeat>(&to_bytes(&repeat(2))),
        Err(DecodeError::Invalid("repeat from_burst past its bound"))
    );
    round_trip_hashed(&repeat(1));
    round_trip_hashed(&repeat(0));
    assert_eq!(to_bytes(&repeat(0)).len(), to_bytes(&repeat(1)).len());
    assert_ne!(hash_of(&repeat(0)), hash_of(&repeat(1)));
}

/// The player block ends `sweep_hits`, then `dragged`, then `stored`, each a `u32` length and its
/// items: with a hit record and both new lists empty the block ends the record's bytes and
/// `00 00 00 00` twice; with every list filled the three tails follow in that order, a stored
/// step as `path` (`u32`), `depth` and `song` (a byte each) (ADR-SIM-3, ADR-SAVE-4).
#[test]
fn the_player_block_ends_sweep_hits_dragged_stored_in_that_order() {
    use crate::sim::state::StoredStep;
    let mut p = solo(&base()).clone();
    p.sweep_hits = [5u32].into_iter().map(EntityId).collect();
    p.dragged.clear();
    p.stored.clear();
    let mut want = Vec::new();
    want.extend(1u32.to_le_bytes());
    want.extend(5u32.to_le_bytes());
    want.extend([0u8; 4]);
    want.extend([0u8; 4]);
    let got = to_bytes(&p);
    assert_eq!(&got[got.len() - want.len()..], &want[..], "empty lists");

    p.dragged = [3u32, 4].into_iter().collect();
    p.stored = [StoredStep {
        path: 0b101,
        depth: 3,
        song: 2,
    }]
    .into_iter()
    .collect();
    let mut want = Vec::new();
    want.extend(1u32.to_le_bytes());
    want.extend(5u32.to_le_bytes());
    want.extend(2u32.to_le_bytes());
    want.extend(3u32.to_le_bytes());
    want.extend(4u32.to_le_bytes());
    want.extend(1u32.to_le_bytes());
    want.extend(0b101u32.to_le_bytes());
    want.extend([3u8, 2u8]);
    let got = to_bytes(&p);
    assert_eq!(&got[got.len() - want.len()..], &want[..], "filled lists");
}

/// `element` is the repeat's last field: 0 (none), a place of `DamageType::ALL` + 1 and the bound
/// itself round-trip (bytes and hash); the bound is the number of damage types.
#[test]
fn a_repeat_element_round_trips_and_moves_the_hash() {
    use crate::attack::DamageType;
    use crate::limits::MAX_REPEAT_ELEMENT;
    use crate::sim::state::{Repeat, RepeatAnchor};
    let place = Repeat {
        owner: 0,
        due: 9,
        percent: 50,
        proc_pct: None,
        anchor: RepeatAnchor::HitList(Default::default()),
        attack: crate::sim::AttackIndex(0),
        phase: 0,
        damage: 10,
        width_pct: 0,
        bleed: 0,
        stack_given: 0,
        queued: 0,
        from_burst: 0,
        element: 0,
    };
    for element in [0, 1, 4, MAX_REPEAT_ELEMENT] {
        let r = Repeat { element, ..place };
        round_trip_hashed(&r);
        assert_eq!(
            from_bytes::<Repeat>(&to_bytes(&r)).unwrap().element,
            element
        );
        assert_eq!(*to_bytes(&r).last().unwrap(), element);
    }
    assert_eq!(
        to_bytes(&Repeat {
            element: 0,
            ..place
        })
        .len(),
        to_bytes(&Repeat {
            element: 4,
            ..place
        })
        .len()
    );
    assert_ne!(
        hash_of(&Repeat {
            element: 0,
            ..place
        }),
        hash_of(&Repeat {
            element: 4,
            ..place
        })
    );
    assert_eq!(
        MAX_REPEAT_ELEMENT,
        u8::try_from(DamageType::ALL.len()).unwrap()
    );
    assert_eq!(MAX_REPEAT_ELEMENT, 10);
}

/// The element is held at decode: the bound and 0 load, one past it and 255 are refused.
#[test]
fn a_repeat_element_past_its_bound_is_refused() {
    use crate::limits::MAX_REPEAT_ELEMENT;
    use crate::sim::state::{Repeat, RepeatAnchor};
    let repeat = |element: u8| Repeat {
        owner: 0,
        due: 9,
        percent: 50,
        proc_pct: None,
        anchor: RepeatAnchor::HitList(Default::default()),
        attack: crate::sim::AttackIndex(0),
        phase: 0,
        damage: 10,
        width_pct: 0,
        bleed: 0,
        stack_given: 0,
        queued: 0,
        from_burst: 0,
        element,
    };
    assert!(from_bytes::<Repeat>(&to_bytes(&repeat(0))).is_ok());
    assert!(from_bytes::<Repeat>(&to_bytes(&repeat(MAX_REPEAT_ELEMENT))).is_ok());
    for bad in [MAX_REPEAT_ELEMENT + 1, 255] {
        assert_eq!(
            from_bytes::<Repeat>(&to_bytes(&repeat(bad))),
            Err(DecodeError::Invalid("repeat element past its bound"))
        );
    }
}
