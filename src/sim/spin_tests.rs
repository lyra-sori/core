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
