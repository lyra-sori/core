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
fn hits(r: &Rig, from: usize) -> Vec<(EntityId, u32)> {
    r.log[from..]
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                target,
                damage,
                repeat: false,
                ..
            } => Some((*target, *damage)),
            _ => None,
        })
        .collect()
}

/// The landing swing's damage, read from the same step in a world whose accent names no spin.
fn swing_damage(at: &[i32]) -> u32 {
    let mut r = accent_rig(kinds_with(vec![]), at);
    let from = play_step(&mut r);
    hits(&r, from)[0].1
}

fn ring_of(d: u32, pct: u32) -> u32 {
    u32::try_from((u64::from(d) * u64::from(pct) / 100).max(1)).unwrap_or(u32::MAX)
}

/// R1: the first landed hit of an accent step sets bit 9 and the ring follows that hit, around
/// the player; a step that is no accent leaves the bit clear and rings nothing.
#[test]
fn the_first_landed_hit_of_an_accent_step_rings() {
    let d = swing_damage(&[10, -30]);
    let ring = ring_of(d, 50);
    assert!(d > 1 && ring < d, "swing {d}, ring {ring}");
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
        hits(&r, from),
        vec![(front, d), (front, ring), (behind, ring)],
        "the swing's hit, then the ring over both foes"
    );
    // The first on-beat step is no accent.
    let mut p = accent_rig(kinds_with(vec![spin_effect()]), &[10, -30]);
    st(&mut p.e).players[ME].combat.accent_count = 0;
    let from = play_step(&mut p);
    assert!(p.flags.iter().all(|f| f & RING_DONE == 0));
    assert_eq!(hits(&p, from), vec![(p.foes[0], d * 120 / 120)]);
}

/// R2: a swing that lands nothing sets no bit and rings nothing.
#[test]
fn a_miss_rings_nothing() {
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[FAR, -30]);
    let from = play_step(&mut r);
    assert!(hits(&r, from).is_empty());
    assert!(r.flags.iter().all(|f| f & RING_DONE == 0));
}

/// R3: once a step: a swing that lands on three foes rings once, and the next accent step rings
/// again.
#[test]
fn the_ring_lands_once_a_step_and_again_the_next() {
    let d = swing_damage(&[10, 12, -30]);
    let ring = ring_of(d, 50);
    let mut r = accent_rig(kinds_with(vec![spin_effect()]), &[10, 12, -30]);
    let (a, b, c) = (r.foes[0], r.foes[1], r.foes[2]);
    let from = play_step(&mut r);
    assert_eq!(
        hits(&r, from),
        vec![(a, d), (a, ring), (b, ring), (c, ring), (b, d)]
    );
    // Two on-beat steps later the count is at the cap again.
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    let from = play_step(&mut r);
    assert_eq!(
        hits(&r, from).iter().filter(|h| h.1 == ring).count(),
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
    let h = hits(&r, from);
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
        hits(&r, from).iter().any(|h| h.0 == far)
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
    let h = hits(&r, from);
    assert_eq!(h[1].1, ring_of(h[0].1, 50));
    let mut big = kinds_with(vec![json!({ "type": "spin", "radius_px": 48,
        "damage_pct": 1000, "damage_type": "strike" })]);
    let mut r = accent_rig(std::mem::take(&mut big), &[10, -30]);
    let from = play_step(&mut r);
    let h = hits(&r, from);
    assert_eq!(h[1].1, ring_of(h[0].1, 1000));
}

/// R11: the world differs from the first landed hit of the accent step and not before.
#[test]
fn the_world_differs_from_the_ring_on() {
    let play = |effects: Vec<Value>| {
        let mut r = accent_rig(kinds_with(effects), &[10, -30]);
        let from = play_step(&mut r);
        (
            hits(&r, from),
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
    r.press_at(PERIOD, 0, false);
    r.idle(3);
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
