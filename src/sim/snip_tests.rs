//! The snip: an active phase's `vulnerable { pct, ticks }` puts the `vulnerable` status on an
//! elite a player's own combo hit lands on and leaves standing (ADR-SIM-9 points 4 to 7,
//! ADR-SVC-1). Every number is a test value, not content. The tests are a child of `down_tests`
//! and play on its rig.

use super::*;

const SNIP: u32 = 20;
const SNIP_TICKS: u32 = 120;

/// A line box from the player down the facing: 96 px long, 24 px wide.
fn line() -> Value {
    json!({ "type": "line", "offset": { "forward": 0, "right": 0 }, "angle": 0,
            "length": 24_576, "width": 6_144 })
}

fn phase(damage: u32, vulnerable: Option<(u32, u32)>, keeps: bool) -> Value {
    let mut p = json!({ "kind": "active", "ticks": 2, "type": "pierce", "damage": damage,
        "hit_box": line() });
    if let Some((pct, ticks)) = vulnerable {
        p["vulnerable"] = json!({ "pct": pct, "ticks": ticks });
    }
    if keeps {
        p["keeps_hits"] = json!(true);
    }
    p
}

/// A wind-up, then `phases` apart by a tick of recovery.
fn attack(phases: Vec<Value>) -> Value {
    let mut all = vec![json!({ "kind": "wind_up", "ticks": 2 })];
    for (i, p) in phases.into_iter().enumerate() {
        if i > 0 {
            all.push(json!({ "kind": "recovery", "ticks": 1 }));
        }
        all.push(p);
    }
    all.push(json!({ "kind": "recovery", "ticks": 4 }));
    json!({ "inline": all })
}

fn setup(phases: Vec<Value>) -> Setup {
    Setup::new(vec![]).attack("B", attack(phases))
}

fn snip() -> Option<(u32, u32)> {
    Some((SNIP, SNIP_TICKS))
}

/// The foe `i`'s `vulnerable` status: `(value_pct, stacks, remaining, source)`.
fn statuses(r: &mut Rig, i: usize) -> Vec<(u16, u16, u32, EntityId)> {
    st(&mut r.e).enemies[i]
        .statuses
        .iter()
        .filter(|x| x.kind == StatusKind::Vulnerable)
        .map(|x| (x.value_pct, x.stacks, x.remaining, x.source))
        .collect()
}

fn applied(r: &Rig) -> usize {
    r.log
        .iter()
        .filter(|(_, e)| {
            matches!(e, DomainEvent::StatusApplied { status, .. }
                if *status == StatusKind::Vulnerable.id())
        })
        .count()
}

fn elites(setup: &Setup, n: u32) -> Rig {
    let mut r = rig(setup, n);
    for i in 0..n as usize {
        make_elite(&mut r, i);
    }
    r
}

#[test]
fn an_elite_the_snip_leaves_standing_is_vulnerable() {
    let mut r = elites(&setup(vec![phase(300, snip(), false)]), 1);
    r.walk("B", 12);
    let me = st(&mut r.e).players.id(ME);
    let got = statuses(&mut r, 0);
    assert_eq!(got.len(), 1, "{got:?}");
    let (pct, stacks, remaining, source) = got[0];
    assert_eq!((pct, stacks, source), (20, 1, me));
    assert!(
        remaining <= SNIP_TICKS && remaining + 20 >= SNIP_TICKS,
        "{remaining}"
    );
    assert_eq!(applied(&r), 1);
}

#[test]
fn the_snips_own_hit_carries_no_bonus_and_the_next_one_does() {
    let with = setup(vec![phase(300, snip(), false), phase(300, None, false)]);
    let mut r = elites(&with, 1);
    r.walk("B", 12);
    let d = r.damages_of(0);
    let mut p = elites(
        &setup(vec![phase(300, None, false), phase(300, None, false)]),
        1,
    );
    p.walk("B", 12);
    let plain = p.damages_of(0);
    assert_eq!(d.len(), 2);
    assert_eq!(d[0], plain[0], "the snip's own hit");
    assert_eq!(plain[0], plain[1]);
    assert!(d[1].abs_diff(plain[1] * 120 / 100) <= 1, "{d:?} {plain:?}");
}

#[test]
fn a_regular_enemy_the_boss_and_a_part_take_none() {
    let mut r = rig(&setup(vec![phase(300, snip(), false)]), 1);
    r.walk("B", 12);
    assert!(statuses(&mut r, 0).is_empty());
    assert_eq!(applied(&r), 0);
    for part in [false, true] {
        let mut r = boss_rig(&setup(vec![phase(300, snip(), false)]), 24, 1, 0, 0);
        r.boss.as_mut().unwrap().part = part;
        r.walk("B", 12);
        assert!(r.hurt > 0, "the boss (part {part}) is hit");
        let b = st(&mut r.e).boss.as_ref().expect("a boss");
        let any = b.statuses.iter().any(|x| x.kind == StatusKind::Vulnerable)
            || b.parts
                .iter()
                .any(|p| p.statuses.iter().any(|x| x.kind == StatusKind::Vulnerable));
        assert!(!any, "part {part}");
    }
}

#[test]
fn an_elite_the_hit_kills_gets_none() {
    let mut r = elites(&setup(vec![phase(300, snip(), false)]), 1);
    r.hps = vec![1];
    r.walk("B", 12);
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::Died { .. }))
    );
    assert_eq!(applied(&r), 0);
}

#[test]
fn a_downed_player_puts_none() {
    use crate::attack::PhaseVulnerable;
    let mut r = elites(&setup(vec![phase(300, snip(), false)]), 1);
    let v = PhaseVulnerable {
        pct: 20,
        ticks: 120,
    };
    let s = st(&mut r.e);
    let mut events = Vec::new();
    s.players[ME].hp = 0;
    crate::sim::stun::snip_vulnerable(s, ME, 0, v, &mut events);
    assert!(events.is_empty() && s.enemies[0].statuses.is_empty());
    s.players[ME].hp = 10;
    crate::sim::stun::snip_vulnerable(s, ME, 0, v, &mut events);
    assert_eq!(events.len(), 1, "an up player puts it");
    // The numbers clamp again: an unvalidated pct and ticks cannot overflow.
    let huge = PhaseVulnerable {
        pct: u32::MAX,
        ticks: u32::MAX,
    };
    crate::sim::stun::snip_vulnerable(s, ME, 0, huge, &mut events);
    let x = s.enemies[0]
        .statuses
        .iter()
        .find(|x| x.kind == StatusKind::Vulnerable)
        .unwrap();
    assert_eq!((x.value_pct, x.remaining), (1_000, 300));
}

#[test]
fn a_second_snip_stacks_like_any_vulnerable() {
    let two = setup(vec![
        phase(300, snip(), false),
        phase(300, Some((30, 60)), false),
    ]);
    let mut r = elites(&two, 1);
    r.walk("B", 12);
    let got = statuses(&mut r, 0);
    assert_eq!(got.len(), 1);
    let (pct, stacks, remaining, _) = got[0];
    assert_eq!(
        (pct, stacks),
        (30, 2),
        "the new percent replaces, a stack is added"
    );
    assert!(remaining > 60, "the longer duration stays: {remaining}");
    assert_eq!(applied(&r), 2);
}

#[test]
fn a_snip_on_a_stunned_elite_replaces_the_percent_and_adds_a_stack() {
    let mut r = elites(&setup(vec![phase(300, snip(), false)]), 1);
    let (id, me) = {
        let s = st(&mut r.e);
        (s.enemies[0].id, s.players.id(ME))
    };
    let s = st(&mut r.e);
    s.enemies[0].statuses.push(crate::sim::state::StatusState {
        kind: StatusKind::Vulnerable,
        source: me,
        remaining: 30,
        total: 30,
        stacks: 1,
        value_pct: 50,
        dot: None,
    });
    let _ = id;
    r.walk("B", 12);
    let got = statuses(&mut r, 0);
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].0, got[0].1), (20, 2));
}

#[test]
fn the_sweep_and_the_snip_are_two_hit_lists_unless_the_snip_keeps_its_hits() {
    let two = |keeps| setup(vec![phase(100, None, false), phase(300, snip(), keeps)]);
    let mut r = elites(&two(false), 1);
    r.walk("B", 12);
    assert_eq!(r.damages_of(0).len(), 2);
    assert_eq!(applied(&r), 1);
    let mut r = elites(&two(true), 1);
    r.walk("B", 12);
    assert_eq!(r.damages_of(0).len(), 1);
    assert_eq!(applied(&r), 0, "the snip phase hits nothing new");
}

#[test]
fn a_snip_draws_no_rng_and_changes_no_format() {
    let mut r = elites(&setup(vec![phase(300, snip(), false)]), 1);
    let before = st(&mut r.e).rng.states();
    r.walk("B", 12);
    assert_eq!(applied(&r), 1);
    assert_eq!(st(&mut r.e).rng.states(), before);
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 18);
    let (mut a, mut b) = (
        elites(&setup(vec![phase(300, snip(), false)]), 1),
        elites(&setup(vec![phase(300, snip(), false)]), 1),
    );
    a.walk("B", 12);
    b.walk("B", 12);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
}
