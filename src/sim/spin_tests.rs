//! The accent's spin ring (ADR-SIM-9 points 3 to 7, ADR-SIM-5, ADR-SIM-3, ADR-SVC-1): at the
//! first landed hit of an accent step `step_flags` bit 9 is set and every foe inside the grant's
//! radius takes the grant's percent of that hit's damage, once a step. A child of `down_tests`,
//! on `beat_tests`' rig (period 30, window 4, snap 6, `on_beat_pct` 20, accent `every` 2,
//! `range_pct` 60, `stagger_pct` 0, spin 48 px at 50%); every number is a test value, not
//! content. The worlds are built without the pack check.

use super::beat_tests::{PERIOD, accent_kind, beat_kind, setup_of, spin_effect};
use super::*;

/// Bit 9 of `step_flags`, the step's "ring done" (replaced by the limits constant once it exists).
const RING_DONE: u16 = crate::limits::STEP_FLAG_RING_DONE;
const ACCENT_BITS: u16 = (1 << 6) | (1 << 7);

fn kinds_with(effects: Vec<Value>) -> Vec<Value> {
    vec![beat_kind(PERIOD, 4, 6, 20), accent_kind(2, 60, 0, effects)]
}

/// A rig whose next on-beat press is an accent step (one on-beat step is counted), foes standing
/// `at` pixels ahead of the player (negative: behind it).
fn accent_rig(kinds: Vec<Value>, at: &[i32]) -> Rig {
    let foes = u32::try_from(at.len()).expect("a few foes");
    let mut r = rig(&setup_of(kinds), foes);
    r.at = at.to_vec();
    r.idle(200);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    r
}

/// Presses the accent step on the beat and lets it play out; the log index it started at.
fn play_step(r: &mut Rig) -> usize {
    let from = r.press_at(PERIOD, 0, false);
    r.idle(40);
    from
}

/// The `Hit` events (not repeats) of the log from `from` on, as target and damage.
fn hits(r: &mut Rig, from: usize) -> Vec<(EntityId, u32)> {
    let player = r.player_id();
    r.log[from..]
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                source,
                target,
                damage,
                repeat: false,
                ..
            } if *source == player => Some((*target, *damage)),
            _ => None,
        })
        .collect()
}

/// What the rig reads: the on-beat accent swing's own damage (`w.damage`, the on-beat bonus in it)
/// is 1,392; the foe takes 1,670 of it after its Weak match-up against the slash, and the ring (a
/// strike, no match-up) is 50% of 1,392.
const SWING: u32 = 1_392;
const LANDED: u32 = 1_670;
const RING: u32 = 696;

impl Rig {
    fn player_id(&mut self) -> EntityId {
        st(&mut self.e).players.id(ME)
    }
}

/// The landed damage of the first hit, read from the same step in a world whose accent names no spin.
fn swing_damage(at: &[i32]) -> u32 {
    let mut r = accent_rig(kinds_with(vec![]), at);
    let from = play_step(&mut r);
    hits(&mut r, from)[0].1
}

fn ring_of(d: u32, pct: u32) -> u32 {
    u32::try_from((u64::from(d) * u64::from(pct) / 100).max(1)).unwrap_or(u32::MAX)
}

/// R1: the first landed hit of an accent step sets bit 9 and the ring follows that hit, around
/// the player; a step that is no accent leaves the bit clear and rings nothing.
#[test]
fn the_first_landed_hit_of_an_accent_step_rings() {
    let (d, ring) = (swing_damage(&[10, -30]), RING);
    assert_eq!((d, ring_of(SWING, 50)), (LANDED, RING));
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    let (front, behind) = (r.foes[0], r.foes[1]);
    let from = play_step(&mut r);
    assert!(
        r.flags
            .iter()
            .any(|f| f & (ACCENT_BITS | RING_DONE) == ACCENT_BITS | RING_DONE),
        "bits 6, 7 and 9 after the first hit"
    );
    assert_eq!(
        hits(&mut r, from),
        vec![(front, d), (front, ring), (behind, ring)],
        "the swing's hit, then the ring over both foes"
    );
    // The first on-beat step is no accent.
    let mut p = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    st(&mut p.e).players[ME].combat.accent_count = 0;
    let from = play_step(&mut p);
    assert!(p.flags.iter().all(|f| f & RING_DONE == 0));
    assert_eq!(hits(&mut p, from), vec![(p.foes[0], LANDED)]);
}

/// R2: a swing that lands nothing sets no bit and rings nothing.
#[test]
fn a_miss_rings_nothing() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[FAR, -30]);
    let from = play_step(&mut r);
    assert!(hits(&mut r, from).is_empty());
    assert!(r.flags.iter().all(|f| f & RING_DONE == 0));
}

/// R3: once a step: a swing that lands on three foes rings once, and the next accent step rings
/// again.
#[test]
fn the_ring_lands_once_a_step_and_again_the_next() {
    let (d, ring) = (swing_damage(&[10, 12, -30]), RING);
    assert_eq!(d, LANDED);
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, 12, -30]);
    let (a, b, c) = (r.foes[0], r.foes[1], r.foes[2]);
    let from = play_step(&mut r);
    assert_eq!(
        hits(&mut r, from),
        vec![(a, d), (a, ring), (b, ring), (c, ring), (b, d)]
    );
    // Two on-beat steps later the count is at the cap again.
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    let from = play_step(&mut r);
    assert_eq!(
        hits(&mut r, from).iter().filter(|h| h.1 == ring).count(),
        3,
        "the next accent step rings again"
    );
}

/// R4: the boss takes the swing and the ring; an invulnerable boss takes neither.
#[test]
fn the_boss_takes_the_ring() {
    let mut r = boss_rig(&setup_of(kinds_with(vec![spin_effect()])), 24, 0, 0, 0);
    r.idle(200);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    let boss = st(&mut r.e).boss.as_ref().expect("a boss").id;
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert_eq!(h.len(), 2, "{h:?}");
    assert!(h.iter().all(|x| x.0 == boss));
    assert_eq!(h[1].1, ring_of(h[0].1, 50));
    assert!(r.flags.iter().any(|f| f & RING_DONE != 0));
}

/// R6: the edge of the ring counts, a pixel past it does not; a shrine takes nothing.
#[test]
fn the_ring_reaches_by_edge() {
    let probe = |at: i32| {
        let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, at]);
        let far = r.foes[1];
        let from = play_step(&mut r);
        hits(&mut r, from).iter().any(|h| h.0 == far)
    };
    let reach = (0..120).rev().find(|&k| probe(-k)).expect("some reach");
    assert!(reach >= 30, "reach {reach}");
    assert!(!probe(-(reach + 1)));
}

/// R8: the ring is a percent of the landing swing's damage, at least 1.
#[test]
fn the_ring_is_a_percent_of_the_swing() {
    for (d, want) in [(1, 1), (99, 49), (100, 50), (101, 50)] {
        assert_eq!(ring_of(d, 50), want);
    }
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert_eq!((h[0].1, h[1].1), (LANDED, RING));
    let mut big = kinds_with(vec![json!({ "type": "spin", "radius_px": 48,
        "damage_pct": 1000, "damage_type": "strike" })]);
    let mut r = accent_rig(std::mem::take(&mut big), &[10, -30]);
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert_eq!(h[1].1, 13_920);
}

/// R11: the world differs from the first landed hit of the accent step and not before.
#[test]
fn the_world_differs_from_the_ring_on() {
    let play = |effects: Vec<Value>| {
        let mut r = accent_rig(kinds_with(effects), &[10, -30]);
        let from = play_step(&mut r);
        (
            hits(&mut r, from),
            r.e.state_hash(),
            format!("{:?}", st(&mut r.e).rng),
        )
    };
    let (h, hash, rng) = play(vec![spin_effect()]);
    let (plain_h, plain_hash, plain_rng) = play(vec![]);
    assert_ne!(h, plain_h);
    assert_ne!(hash, plain_hash);
    assert_eq!(rng, plain_rng, "no draw on any stream");
}

/// R12 and F1: a savepoint taken the tick after the ring (bits 6, 7 and 9 set) restores to a
/// copy that hashes alike every tick of 40 more, at the format `interim` holds.
#[test]
fn a_savepoint_on_the_rings_step_restores_the_same_run() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 20);
    let setup = setup_of(kinds_with(vec![spin_effect()]));
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    play_step(&mut r);
    let flags = r.flags_now();
    assert_eq!(flags & (ACCENT_BITS | RING_DONE), ACCENT_BITS | RING_DONE);
    let mut b = restored_rig(&r, &setup);
    assert_eq!(b.flags_now(), flags);
    assert_eq!(r.e.state_hash(), b.e.state_hash());
    for tick in 0..40 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

/// F2: the mask refuses what lies above it and takes every bit below.
#[test]
fn a_step_flags_value_above_the_mask_is_refused() {
    assert_eq!(crate::limits::MAX_STEP_FLAGS, 1023);
    let r = accent_rig(kinds_with(vec![spin_effect()]), &[10]);
    let setup = setup_of(kinds_with(vec![spin_effect()]));
    let decode = |flags: u16| {
        let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10]);
        st(&mut r.e).players[ME].combat.step_flags = flags;
        let bytes = crate::savepoint::encode_state(&r.e);
        let fresh = {
            let content = setup.content();
            let run = RunSetup {
                mode: "time_limit".into(),
                weapon: "giant_sword".into(),
                seed: 20_261_123,
                ..RunSetup::default()
            };
            Engine::start_party_with(&run, &content, 1).expect("a run")
        };
        crate::savepoint::decode_state(&bytes, &fresh).map(|_| ())
    };
    drop(r);
    assert!(decode(1023).is_ok());
    let err = decode(1024).expect_err("bit 10 is past the mask");
    assert!(
        format!("{err:?}").contains("step_flags past its mask"),
        "{err:?}"
    );
}

fn ring_of_radius(radius: u32) -> Vec<Value> {
    kinds_with(vec![
        json!({ "type": "spin", "radius_px": radius, "damage_pct": 50,
        "damage_type": "strike" }),
    ])
}

/// How far behind the player a foe is still rung, in whole pixels.
fn ring_reach(kinds: &[Value]) -> i32 {
    // Ascending, to the first miss: far behind the player the arena's edge would pull the foe in.
    let rung = |k: i32| {
        let mut r = accent_rig(kinds.to_vec(), &[10, -k]);
        let far = r.foes[1];
        let from = play_step(&mut r);
        hits(&mut r, from).iter().any(|h| h.0 == far)
    };
    let mut k = 20;
    assert!(rung(k), "a foe at {k} px is rung");
    while rung(k + 1) {
        k += 1;
        assert!(k < 600, "never out of reach");
    }
    k
}

/// R9: the grant's radius is the reach (the edge counts, the foe's own radius adds), and 240 is the
/// most (the validator refuses more, the fold clamps as well).
#[test]
fn the_rings_reach_follows_the_grant_and_is_clamped() {
    let base = ring_reach(&ring_of_radius(48));
    assert_eq!(ring_reach(&ring_of_radius(80)), base + 32);
    assert_eq!(ring_reach(&ring_of_radius(240)), base + 192);
}

/// R5: the first landed hit on a boss part rings, and the ring hits what is inside it.
#[test]
fn a_boss_part_hit_rings() {
    let mut r = boss_rig(&setup_of(kinds_with(vec![spin_effect()])), 24, 1, 0, 0);
    r.boss = Some(BossMode {
        px: 24,
        stagger: 0,
        part: true,
        shield: 0,
    });
    r.idle(200);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    let part = st(&mut r.e).boss.as_ref().expect("a boss").parts[0].id;
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert_eq!(h.len(), 2, "{h:?}");
    assert!(h.iter().all(|x| x.0 == part), "{h:?}");
    assert_eq!(h[1].1, ring_of(h[0].1, 50));
    assert!(r.flags.iter().any(|f| f & RING_DONE != 0));
}

/// R4: an invulnerable boss takes neither the swing nor the ring, and rings nothing.
#[test]
fn an_invulnerable_boss_is_not_rung() {
    let mut r = boss_rig(&setup_of(kinds_with(vec![spin_effect()])), 24, 1, 0, 1_000);
    r.idle(200);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    let from = play_step(&mut r);
    assert!(hits(&mut r, from).is_empty());
    assert!(r.flags.iter().all(|f| f & RING_DONE == 0));
}

/// R6: a shrine and a hidden mimic take nothing, an elite takes the ring.
#[test]
fn a_shrine_and_a_mimic_take_nothing_and_an_elite_does() {
    use crate::sim::state::{EliteState, ShrineState, Stagger};
    let play = |what: &str| {
        let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
        let (front, behind) = (r.foes[0], r.foes[1]);
        {
            let s = st(&mut r.e);
            let e = &mut s.enemies[1];
            match what {
                "shrine" => {
                    e.shrine = Some(Box::new(ShrineState {
                        fight: None,
                        guardians: vec![],
                    }))
                }
                _ => {
                    let at = e.at;
                    e.elite = Some(EliteState {
                        home: at,
                        called: false,
                        boss_call: Default::default(),
                        disguised: what == "mimic",
                        stagger: Stagger::default(),
                    });
                }
            }
        }
        let from = play_step(&mut r);
        (front, behind, hits(&mut r, from))
    };
    for what in ["shrine", "mimic"] {
        let (front, _, h) = play(what);
        assert_eq!(h, vec![(front, LANDED), (front, RING)], "{what}");
    }
    let (front, behind, h) = play("elite");
    assert_eq!(h, vec![(front, LANDED), (front, RING), (behind, RING)]);
}

/// R7: a foe at 0 hit points takes nothing and starts nothing; a first hit that kills its target
/// still rings, and the dead target takes none.
#[test]
fn a_dead_foe_is_skipped_and_a_killing_first_hit_still_rings() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    r.hps = vec![BIG, 0];
    let front = r.foes[0];
    let from = play_step(&mut r);
    assert_eq!(hits(&mut r, from), vec![(front, LANDED), (front, RING)]);

    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    r.hps = vec![100, BIG];
    let (front, behind) = (r.foes[0], r.foes[1]);
    let from = play_step(&mut r);
    assert_eq!(
        hits(&mut r, from),
        vec![(front, LANDED), (behind, RING), (behind, LANDED)],
        "the killed target takes no ring; the swing goes on to the second foe"
    );
    assert!(r.flags.iter().any(|f| f & RING_DONE != 0));
}

/// R7: a knocked-down foe is a landed hit, starts the ring and takes it. The rules' down bonus is a
/// smash step's term (`stun::down_bonus`), and the ring is no combo hit, so it takes the plain
/// number.
#[test]
fn a_knocked_down_foe_starts_the_ring_and_takes_it() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    {
        let s = st(&mut r.e);
        s.enemies[0].statuses.exposed = 600;
        s.enemies[1].statuses.exposed = 600;
    }
    let (front, behind) = (r.foes[0], r.foes[1]);
    let from = play_step(&mut r);
    assert_eq!(
        hits(&mut r, from),
        vec![(front, LANDED), (front, RING), (behind, RING)]
    );
}

/// R7: a player who is down when the hit lands rings nothing.
#[test]
fn a_downed_player_rings_nothing() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    let from = r.press_at(PERIOD, 0, false);
    st(&mut r.e).players[ME].out = true;
    r.idle(40);
    let h = hits(&mut r, from);
    assert!(r.flags.iter().all(|f| f & RING_DONE == 0), "{:?}", r.flags);
    assert!(h.iter().all(|x| x.1 != RING), "{h:?}");
    assert!(!h.is_empty(), "the swing still landed: {h:?}");
}

/// R10: a ring kill is the player's, the ring neither crits nor echoes, and it gives no tempo
/// stack.
#[test]
fn a_ring_kill_is_credited_and_gives_no_tempo() {
    let mut kinds = kinds_with(vec![spin_effect()]);
    kinds.push(super::beat_tests::tempo_kind(false));
    let mut r = accent_rig(kinds, &[10, -30]);
    r.hps = vec![BIG, 100];
    let behind = r.foes[1];
    let player = r.player_id();
    let from = play_step(&mut r);
    let died: Vec<_> = r.log[from..]
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Died { entity, killer, .. } if *entity == behind => Some(*killer),
            _ => None,
        })
        .collect();
    assert_eq!(died, vec![Some(player)]);
    let ring_hit = r.log[from..].iter().find_map(|(_, e)| match e {
        DomainEvent::Hit {
            target,
            crit,
            echo,
            rune,
            damage,
            ..
        } if *target == behind => Some((*crit, *echo, *rune, *damage)),
        _ => None,
    });
    assert_eq!(ring_hit, Some((false, false, None, RING)));
    let spin_stacks = r.tempo_raised();
    let mut p = accent_rig(
        {
            let mut k = kinds_with(vec![]);
            k.push(super::beat_tests::tempo_kind(false));
            k
        },
        &[10, -30],
    );
    play_step(&mut p);
    assert_eq!(spin_stacks, p.tempo_raised(), "the ring adds no stack");
}

// ---- Tests that close the review's gaps ----

/// The log tick of the first player `Hit` from `from` on.
fn first_hit_tick(r: &mut Rig, from: usize) -> usize {
    let player = r.player_id();
    r.log[from..]
        .iter()
        .find_map(|(t, e)| match e {
            DomainEvent::Hit {
                source,
                repeat: false,
                ..
            } if *source == player => Some(*t as usize),
            _ => None,
        })
        .expect("a landed hit")
}

/// R1 and R12: `step_flags` is exactly bits 6, 7 and 9 on the tick of the first landed hit and the
/// tick after (the ring and its bit land in the hit's own tick).
#[test]
fn the_flags_are_exactly_704_from_the_first_hit() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    let from = play_step(&mut r);
    let t = first_hit_tick(&mut r, from);
    assert_eq!(r.flags[t - 2] & RING_DONE, 0, "clear the tick before");
    assert_eq!(r.flags[t - 1], 704, "on the tick of the hit");
    assert_eq!(r.flags[t], 704, "and the tick after");
}

/// R8: the real ring at hit damage 1, 99, 100 and 101 and 50% deals 1, 49, 50, 50 to each foe in
/// range, in order.
#[test]
fn the_ring_function_deals_the_truncated_percent_with_a_floor_of_one() {
    for (d, want) in [(1, 1), (99, 49), (100, 50), (101, 50)] {
        let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
        let (a, b) = (r.foes[0], r.foes[1]);
        let mut events = Vec::new();
        {
            let Run::V2 { world, state } = r.e.run_mut() else {
                panic!("the live rules");
            };
            crate::sim::player::spin_ring(world, state, ME, d, &mut events);
        }
        let dealt: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                DomainEvent::Hit { target, damage, .. } => Some((*target, *damage)),
                _ => None,
            })
            .collect();
        assert_eq!(dealt, vec![(a, want), (b, want)], "hit damage {d}");
    }
}

/// R8: a swing of zero damage rings nothing and leaves bit 9 clear.
#[test]
fn a_swing_of_no_damage_rings_nothing() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        std::sync::Arc::make_mut(world).stage.player.atk = 0;
    }
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert!(h.iter().all(|x| x.1 == 0), "the swing deals nothing: {h:?}");
    assert!(r.flags.iter().all(|f| f & RING_DONE == 0));
}

/// R7: the only target at 0 hit points is no landed hit: no ring, bit 9 clear.
#[test]
fn the_only_target_at_zero_hit_points_starts_no_ring() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10]);
    r.hps = vec![0];
    let from = play_step(&mut r);
    assert!(hits(&mut r, from).is_empty());
    assert!(r.flags.iter().all(|f| f & RING_DONE == 0));
}

/// R2: a swing that finds nobody rings nothing, and a foe that steps into reach while the step's
/// box is still active gets the swing and then the ring: the step rings on a later landing.
#[test]
fn a_foe_arriving_after_a_miss_gets_the_ring_on_the_later_landing() {
    let mut late = None;
    for wait in 1..30u32 {
        let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[FAR]);
        let from = r.press_at(PERIOD, 0, false);
        for _ in 0..wait {
            r.tick(Input::default());
        }
        assert!(
            r.flags.iter().all(|f| f & RING_DONE == 0),
            "no ring while nothing is hit (waited {wait})"
        );
        r.at = vec![10];
        r.idle(40);
        let h = hits(&mut r, from);
        if !h.is_empty() {
            late = Some((wait, h, r.foes[0]));
            break;
        }
    }
    let (wait, h, foe) = late.expect("some wait finds the foe while the box is active");
    assert_eq!(h, vec![(foe, LANDED), (foe, RING)], "after waiting {wait}");
}

/// R7: when the owner is absent from the run a swing's landing rings nothing. Player 1 presses the
/// accent step; the control run keeps it and rings, the other has it leave at once.
#[test]
fn a_player_who_has_left_rings_nothing() {
    let play = |leaves: bool| {
        let setup = setup_of(kinds_with(vec![spin_effect()]));
        let mut r = rig_party(&setup, 2, 2);
        r.lead = 1;
        r.at = vec![10, -30];
        r.idle(200);
        st(&mut r.e).players[slot(1)].combat.accent_count = 1;
        r.align_for(PERIOD, 0);
        let from = r.log.len();
        r.tick_who(&[1], press(false));
        if leaves {
            r.e.leave(slot(1)).expect("player 1 leaves");
            r.lead = 0;
        }
        for _ in 0..40 {
            r.tick(Input::default());
        }
        r.log[from..]
            .iter()
            .filter(|(_, e)| {
                matches!(
                    e,
                    DomainEvent::Hit {
                        damage_type: Some(crate::attack::DamageType::Strike),
                        ..
                    }
                )
            })
            .count()
    };
    assert_eq!(play(false), 2, "the control rings both foes");
    assert_eq!(play(true), 0, "no ring after the owner left");
}

/// A boss rig with one regular foe 30 px behind the player, the way `boss_rig` keeps the boss.
fn boss_and_foe(shield: u32, parts: usize, stagger: u16) -> (Rig, EntityId) {
    let kinds = kinds_with(vec![spin_effect()]);
    let model = st(&mut rig(&setup_of(kinds.clone()), 1).e).enemies[0].clone();
    let mut r = boss_rig(&setup_of(kinds), 24, parts, stagger, shield);
    r.idle(200);
    r.reset_combo();
    let s = st(&mut r.e);
    s.players[ME].combat.accent_count = 1;
    let mut foe = model;
    foe.id = EntityId(s.next_id);
    s.next_id += 1;
    foe.hp = BIG;
    foe.max_hp = BIG;
    foe.defence = 0;
    let id = foe.id;
    s.enemies.push(foe);
    r.foes.push(id);
    r.at.push(-30);
    (r, id)
}

fn boss_id(r: &mut Rig) -> EntityId {
    st(&mut r.e).boss.as_ref().expect("a boss").id
}

/// R4: a foe 30 px behind takes the ring alongside the boss: the swing on the boss, then the ring
/// over the boss and the foe.
#[test]
fn a_foe_behind_takes_the_ring_with_the_boss() {
    let (mut r, foe) = boss_and_foe(0, 0, 0);
    let boss = boss_id(&mut r);
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert_eq!(h.len(), 3, "{h:?}");
    assert_eq!((h[0].0, h[1].0, h[2].0), (boss, boss, foe));
    // The swing's own damage is 1,392; the boss takes 1,113 of it and 556 of the ring (its own
    // match-up and defence through `damage`), the foe the plain 696.
    assert_eq!((h[0].1, h[1].1, h[2].1), (1_113, 556, RING));
}

/// R4: a staggered boss takes the swing and the ring like any other (the ring skips only an
/// invulnerable or dead boss).
#[test]
fn a_staggered_boss_takes_the_ring() {
    let (mut r, _) = boss_and_foe(0, 0, 100);
    let boss = boss_id(&mut r);
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert_eq!(h.iter().filter(|x| x.0 == boss).count(), 2, "{h:?}");
}

/// R4: an invulnerable boss and its parts take neither the swing nor the ring; the foe behind is
/// not a landed hit, so nothing rings.
#[test]
fn an_invulnerable_boss_shields_its_parts_and_rings_nothing() {
    let (mut r, _) = boss_and_foe(1_000, 2, 0);
    let from = play_step(&mut r);
    assert!(hits(&mut r, from).is_empty());
    assert!(r.flags.iter().all(|f| f & RING_DONE == 0));
}

/// R4: an invulnerable boss does not take a ring another foe's hit starts, and nor do its parts.
#[test]
fn a_ring_started_elsewhere_skips_an_invulnerable_boss_and_its_parts() {
    let (mut r, foe) = boss_and_foe(1_000, 2, 0);
    // Only the foe is in reach of the swing: stand it ahead and the boss behind.
    r.boss = None;
    {
        let s = st(&mut r.e);
        let b = s.boss.as_mut().expect("a boss");
        b.invulnerable = 1_000;
        b.hp = BIG;
    }
    r.at = vec![10];
    r.foes = vec![foe];
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert_eq!(h, vec![(foe, LANDED), (foe, RING)]);
}

/// R4: a boss at 0 hit points is skipped.
#[test]
fn a_dead_boss_takes_nothing() {
    let (mut r, foe) = boss_and_foe(0, 0, 0);
    r.boss = None;
    let boss = boss_id(&mut r);
    st(&mut r.e).boss.as_mut().expect("a boss").hp = 0;
    r.at = vec![10];
    r.foes = vec![foe];
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    assert!(h.iter().all(|x| x.0 != boss), "{h:?}");
    assert_eq!(h, vec![(foe, LANDED), (foe, RING)]);
}

/// R5: the boss body and two parts inside the ring: the ring goes body, then parts by index, each
/// once, before the swing's own hits on the parts.
#[test]
fn the_ring_goes_body_then_parts_by_index_each_once() {
    let mut r = boss_rig(&setup_of(kinds_with(vec![spin_effect()])), 24, 2, 0, 0);
    r.idle(200);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    let boss = boss_id(&mut r);
    let parts: Vec<EntityId> = st(&mut r.e)
        .boss
        .as_ref()
        .expect("a boss")
        .parts
        .iter()
        .map(|p| p.id)
        .collect();
    let from = play_step(&mut r);
    let h = hits(&mut r, from);
    let order: Vec<EntityId> = h.iter().map(|x| x.0).collect();
    assert_eq!(
        order,
        vec![boss, boss, parts[0], parts[1], parts[0], parts[1]],
        "swing on the body, the ring over body and parts, then the swing's hits on the parts"
    );
    assert_eq!(
        (h[1].1, h[2].1, h[3].1),
        (556, RING, RING),
        "body, then the parts"
    );
}

/// R6: the grant's 48 px reaches this far behind (the foe's own radius adds), pinned.
#[test]
fn the_reach_of_48_px_is_pinned() {
    assert_eq!(ring_reach(&ring_of_radius(48)), 62);
}

/// R9: the Bike's ring, 80 px at 60%: it reaches 32 px farther than the 48 px one (94 px), deals
/// 60% of 1,392, and misses a foe at 100 px (a foe at 70 px is rung).
#[test]
fn an_80_px_ring_at_60_percent_reaches_94_and_deals_835() {
    let kinds = kinds_with(vec![
        json!({ "type": "spin", "radius_px": 80, "damage_pct": 60,
        "damage_type": "strike" }),
    ]);
    assert_eq!(ring_reach(&kinds), 94);
    let probe = |at: i32| {
        let mut r = accent_rig(kinds.clone(), &[10, at]);
        let far = r.foes[1];
        let from = play_step(&mut r);
        hits(&mut r, from)
            .into_iter()
            .find(|h| h.0 == far)
            .map(|h| h.1)
    };
    assert_eq!(probe(-70), Some(835));
    assert_eq!(probe(-100), None);
}

/// R9: `radius_px` 1,000 and `damage_pct` 5,000 fold to 240 and 1,000 (the validator refuses
/// them first, so the fold is run by hand), and 240 reaches 254 px: a foe at 254 is rung and one
/// at 255 is not.
#[test]
fn a_ring_folded_from_1000_px_is_the_240_px_ring() {
    let accent: crate::expertise::Accent = serde_json::from_value(json!({
        "every": 2, "counts": "on_beat", "range_pct": 60, "stagger_pct": 0,
        "effects": [{ "type": "spin", "radius_px": 1000, "damage_pct": 5000,
                      "damage_type": "strike" }] }))
    .expect("an accent");
    let mut g = None;
    crate::sim::world::accent_fold(&mut g, &accent);
    let ring = g.expect("a grant").spin.expect("a ring");
    assert_eq!((ring.radius_px, ring.damage_pct), (240, 1_000));
    assert_eq!(ring_reach(&ring_of_radius(240)), 254);
}

/// R9: the ring's damage type reaches the `Hit` and its match-up applies: pyro goes through the match-up
/// as `damage` says.
#[test]
fn the_rings_damage_type_reaches_the_hit_with_its_match_up() {
    let play = |ty: &str| {
        let kinds = kinds_with(vec![json!({ "type": "spin", "radius_px": 48,
            "damage_pct": 50, "damage_type": ty })]);
        let mut r = accent_rig(kinds, &[10, -30]);
        let behind = r.foes[1];
        let from = play_step(&mut r);
        r.log[from..]
            .iter()
            .find_map(|(_, e)| match e {
                DomainEvent::Hit {
                    target,
                    damage,
                    damage_type,
                    match_up,
                    repeat: false,
                    ..
                } if *target == behind => Some((*damage, *damage_type, *match_up)),
                _ => None,
            })
            .expect("the ring's hit")
    };
    let fire = play("pyro");
    assert_eq!(fire.1, Some(crate::attack::DamageType::Pyro));
    let strike = play("strike");
    assert_eq!(
        strike,
        (
            RING,
            Some(crate::attack::DamageType::Strike),
            crate::attack::MatchUp::None
        )
    );
    assert_eq!(
        fire,
        (
            RING,
            Some(crate::attack::DamageType::Pyro),
            crate::attack::MatchUp::None
        )
    );
    // The foe is Weak to a slash: the match-up lifts 696 to 835 and the hit says so.
    assert_eq!(
        play("slash"),
        (
            835,
            Some(crate::attack::DamageType::Slash),
            crate::attack::MatchUp::Weak
        )
    );
}

fn xp_now(r: &mut Rig) -> (u32, u32) {
    let p = st(&mut r.e)
        .players
        .career(ME)
        .progress
        .as_ref()
        .expect("progress");
    (p.level, p.xp)
}

/// R10: a ring kill is the player's: every ring `Hit` names the player, and the kill's experience
/// is given exactly once (the same as the same foe killed by the swing, no more).
#[test]
fn a_ring_kill_gives_its_experience_once_and_every_ring_hit_names_the_player() {
    let gained = |at: Vec<i32>, hps: Vec<u32>, kinds: Vec<Value>| {
        let mut r = accent_rig(kinds, &at);
        r.hps = hps;
        let player = r.player_id();
        let before = xp_now(&mut r);
        let from = play_step(&mut r);
        let after = xp_now(&mut r);
        assert_eq!(before.0, after.0, "no level moved the count");
        let named = r.log[from..].iter().all(|(_, e)| match e {
            DomainEvent::Hit { player: p, .. } => *p == Some(player),
            _ => true,
        });
        assert!(named, "every Hit names the player");
        (after.1 - before.1, r.log[from..].len())
    };
    // The swing kills the foe in front (no ring in this world): the reward of one such kill.
    let (swing, _) = gained(vec![10, FAR], vec![100, BIG], kinds_with(vec![]));
    assert!(swing > 0, "a kill gives experience");
    // The ring kills the foe behind, the swing only hurts the front one: the same reward, once.
    let (ring, _) = gained(
        vec![10, -30],
        vec![BIG, 100],
        kinds_with(vec![spin_effect()]),
    );
    assert_eq!(ring, swing);
}

/// R10: the ring fills no stagger gauge: a smash accent step on the boss leaves the same gauge
/// with the spin as without it, while the ring's hit lands on the boss.
#[test]
fn the_ring_fills_no_stagger_gauge() {
    let play = |effects: Vec<Value>| {
        let mut r = boss_rig(&setup_of(kinds_with(effects)), 24, 0, 0, 0);
        {
            let Run::V2 { world, .. } = r.e.run_mut() else {
                panic!("the live rules");
            };
            std::sync::Arc::make_mut(world).tuning.stagger_smash = 20;
        }
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.accent_count = 1;
        let from = r.press_at(PERIOD, 0, true);
        r.idle(40);
        let rings = r.log[from..]
            .iter()
            .filter(|(_, e)| {
                matches!(
                    e,
                    DomainEvent::Hit {
                        damage_type: Some(crate::attack::DamageType::Strike),
                        ..
                    }
                )
            })
            .count();
        (boss_gauge(&mut r), rings)
    };
    let (plain, none) = play(vec![]);
    let (spin, rings) = play(vec![spin_effect()]);
    assert_eq!(none, 0);
    assert_eq!(rings, 1, "the ring hit the boss once");
    assert!(plain > 0, "the smash fills the gauge");
    assert_eq!(spin, plain, "the ring added no fill");
}

/// R11: the two worlds are equal in every event and every hash up to the tick of the first landed
/// hit, and differ from it on; the equal stretch is not empty (the press and the wind-up).
#[test]
fn the_worlds_agree_until_the_first_landed_hit_and_differ_from_it() {
    let run = |effects: Vec<Value>| {
        let mut r = accent_rig(kinds_with(effects), &[10, -30]);
        r.press_at(PERIOD, 0, false);
        let pressed = r.ticks;
        let mut per_tick = Vec::new();
        let from = r.log.len();
        for _ in 0..30 {
            r.tick(Input::default());
            per_tick.push(r.e.state_hash());
        }
        (per_tick, pressed, r.log[from..].to_vec())
    };
    let (ha, pressed, la) = run(vec![spin_effect()]);
    let (hb, _, lb) = run(vec![]);
    let first = ha
        .iter()
        .zip(&hb)
        .position(|(a, b)| a != b)
        .expect("they differ");
    assert!(first >= 1, "the worlds agree for {first} ticks first");
    let first_hit = la
        .iter()
        .find(|(_, e)| matches!(e, DomainEvent::Hit { .. }))
        .map(|(t, _)| *t)
        .expect("a hit");
    assert_eq!(la.first(), lb.first());
    let upto = |l: &[(u32, DomainEvent)]| {
        l.iter()
            .filter(|(t, _)| *t < first_hit)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(upto(&la), upto(&lb), "events agree before the first hit");
    assert_eq!(
        pressed as usize + 1 + first,
        first_hit as usize,
        "the hashes part at the first hit's own tick"
    );
}

/// F1: a savepoint file of the run on the ring's step (`step_flags` 704): its format word is the
/// current `SAVEPOINT_FORMAT` (bytes 4..8), the file parses, the state in it restores to a copy
/// whose hashes agree for 40 ticks, and saving the copy again gives the same payload bytes.
#[test]
fn the_savepoint_file_of_the_rings_step_keeps_the_format_and_round_trips() {
    use crate::savepoint::{SAVEPOINT_FORMAT, Savepoint, decode_state, encode_state};
    let setup = setup_of(kinds_with(vec![spin_effect()]));
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    let from = play_step(&mut r);
    let t = first_hit_tick(&mut r, from);
    assert_eq!(r.flags[t], 704);
    assert_eq!(st(&mut r.e).players[ME].combat.step_flags, 704);
    let replay = {
        let run = RunSetup {
            mode: "time_limit".into(),
            weapon: "giant_sword".into(),
            seed: 20_261_123,
            ..RunSetup::default()
        };
        crate::run_replay::RunRecorder::start_with(&run, &setup.content())
            .expect("a recorder")
            .replay()
    };
    let bytes = crate::savepoint::save(&r.e, &replay);
    assert_eq!(&bytes[4..8], &SAVEPOINT_FORMAT.to_le_bytes());
    let file = Savepoint::from_bytes(&bytes).expect("the file parses");
    assert_eq!(file.header().format, SAVEPOINT_FORMAT);
    let mut b = restored_rig(&r, &setup);
    assert_eq!(b.flags_now(), 704);
    assert_eq!(
        encode_state(&b.e),
        encode_state(&r.e),
        "saving the copy again"
    );
    let fresh = {
        let content = setup.content();
        let run = RunSetup {
            mode: "time_limit".into(),
            weapon: "giant_sword".into(),
            seed: 20_261_123,
            ..RunSetup::default()
        };
        Engine::start_party_with(&run, &content, 1).expect("a run")
    };
    assert!(decode_state(&encode_state(&r.e), &fresh).is_ok());
    for tick in 0..40 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

/// R3: a held accent step loops its swing over 120 ticks and rings exactly once: with four foes
/// inside the ring (three in front, one behind) the ring hits number four, not four per loop;
/// bit 9 stays set from the first ring through the later loops and the release; a fresh step
/// clears it.
#[test]
fn a_held_accent_step_rings_once_not_once_per_loop() {
    let setup = setup_of(kinds_with(vec![spin_effect()])).with("A", "hold", hold_of());
    let mut r = rig(&setup, 4);
    r.at = vec![10, 12, 14, -30];
    r.idle(200);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    r.align_for(PERIOD, 0);
    let from = r.log.len();
    for _ in 0..20 {
        r.tick(press(false));
    }
    r.idle(100);
    let player = r.player_id();
    let rings = r.log[from..]
        .iter()
        .filter(|(_, e)| {
            matches!(
                e,
                DomainEvent::Hit {
                    source,
                    damage_type: Some(crate::attack::DamageType::Strike),
                    ..
                } if *source == player
            )
        })
        .count();
    assert_eq!(rings, 4, "one ring over four foes in 120 ticks of a hold");
    let swings = r.log[from..]
        .iter()
        .filter(|(_, e)| {
            matches!(
                e,
                DomainEvent::Hit {
                    source,
                    target,
                    damage_type,
                    ..
                } if *source == player
                    && *target == r.foes[0]
                    && *damage_type != Some(crate::attack::DamageType::Strike)
            )
        })
        .count();
    assert!(
        swings >= 2,
        "the hold looped: {swings} swing hits on one foe"
    );
    let ring_tick = r.log[from..]
        .iter()
        .find_map(|(t, e)| match e {
            DomainEvent::Hit {
                damage_type: Some(crate::attack::DamageType::Strike),
                ..
            } => Some(*t as usize),
            _ => None,
        })
        .expect("a ring hit");
    let step_end = r.flags.len().min(ring_tick + 100);
    assert!(
        r.flags[ring_tick - 1..step_end]
            .iter()
            .all(|f| f & RING_DONE != 0),
        "bit 9 stays set through the loops and the release"
    );
    // A fresh step: the count is back at 0, the next on-beat step is no accent and starts clear.
    r.reset_combo();
    r.press_at(PERIOD, 0, false);
    assert_eq!(r.flags_now() & RING_DONE, 0, "a fresh step clears bit 9");
}
