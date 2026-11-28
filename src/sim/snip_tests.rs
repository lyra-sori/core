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

/// Plays the snip swing to its wind-up, lets `mutate` change the run, then plays it out.
fn mutated(mutate: impl FnOnce(&mut State), n: u32) -> Rig {
    let mut r = elites(&setup(vec![phase(300, snip(), false)]), n);
    r.walk("B", 0);
    mutate(st(&mut r.e));
    r.idle(12);
    r
}

#[test]
fn a_swing_that_is_not_a_combo_swing_puts_none() {
    // Control: the same run, untouched, snips.
    let mut r = mutated(|_| {}, 1);
    assert_eq!(applied(&r), 1, "control");
    assert_eq!(statuses(&mut r, 0).len(), 1);
    // A run of another slot of the owner (a skill's, a spawned attack's) is not the combo.
    let mut r = mutated(|s| s.runs[0].slot = 7, 1);
    assert!(r.damages_of(0).len() == 1, "the swing still hits");
    assert_eq!(applied(&r), 0);
    assert!(statuses(&mut r, 0).is_empty());
    // A rune's run: its slot is the rune's place.
    let mut r = mutated(|s| s.runs[0].slot = crate::sim::runes::FIRST_SLOT, 1);
    assert!(!r.damages_of(0).is_empty(), "the swing still hits");
    assert_eq!(applied(&r), 0);
    assert!(statuses(&mut r, 0).is_empty());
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
fn a_fifth_snip_leaves_the_stacks_at_the_cap_of_five() {
    // One phase that lands again every 2 ticks (`rehit_ticks`): each landing is a snip.
    for ticks in [10u32, 14] {
        let mut p = phase(300, snip(), false);
        p["ticks"] = json!(ticks);
        p["rehit_ticks"] = json!(2);
        let mut r = elites(&setup(vec![p]), 1);
        r.walk("B", 30);
        let landed = applied(&r);
        assert!(landed >= 5, "{landed} snips landed");
        if ticks == 14 {
            assert!(landed > 5, "a sixth snip landed: {landed}");
        }
        let got = statuses(&mut r, 0);
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0].0, got[0].1),
            (u16::try_from(SNIP).unwrap(), 5),
            "5 stacks at most"
        );
    }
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
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
    let (mut a, mut b) = (
        elites(&setup(vec![phase(300, snip(), false)]), 1),
        elites(&setup(vec![phase(300, snip(), false)]), 1),
    );
    a.walk("B", 12);
    b.walk("B", 12);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
}

// ---- repeat_poise ----

/// A smash attack of one wide circle that deals no poise of its own (so only a repeat can
/// flinch), then a repeat of 50 percent on the smash steps, `after` ticks later.
fn repeating(kinds: Vec<Value>) -> Setup {
    let hit = json!({ "inline": [
        { "kind": "wind_up", "ticks": 2 },
        { "kind": "active", "ticks": 2, "type": "slash", "damage": 200, "poise_damage": 1,
          "hit_box": { "type": "circle", "radius": 20_000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 4 }] });
    Setup::new(kinds)
        .smash_effect(Value::Null)
        .rule("flinch_ticks", json!(20))
        .rule("flinch_immune_ticks", json!(0))
        .attack("B", hit)
}

fn repeat_kind() -> Value {
    json!({ "type": "repeat", "step": "smashes", "after_ticks": 10, "repeat_pct": 50,
            "anchor": "hit_list" })
}

fn poise_kind(n: u32) -> Value {
    json!({ "type": "repeat_poise", "poise_damage": n })
}

/// A rig of `n` foes (elites when `elite`) whose def has `poise`.
fn poised(setup: &Setup, n: u32, elite: bool, poise: u32) -> Rig {
    let mut r = rig(setup, n);
    if elite {
        for i in 0..n as usize {
            make_elite(&mut r, i);
        }
    }
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let def = state.enemies[0].def;
    std::sync::Arc::make_mut(world).defs.agent_mut(def).poise = Some(poise);
    r
}

fn flinched(r: &Rig) -> bool {
    flinched_in(&r.log.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>())
}

fn flinched_in(log: &[DomainEvent]) -> bool {
    log.iter().any(|e| {
        matches!(e, DomainEvent::StatusApplied { status, .. }
            if *status == crate::sim::snapshot::FLINCH_ID.clone())
    })
}

/// Plays the smash and the ticks to just after the combo hit, then `after` ticks of the repeat.
fn play(r: &mut Rig) {
    r.walk("B", 1);
    r.idle(30);
}

#[test]
fn a_repeat_flinches_a_foe_whose_poise_it_reaches() {
    let own = || vec![repeat_kind(), poise_kind(100)];
    // Equal reaches; one more does not.
    for (poise, expect) in [(100, true), (101, false)] {
        let mut r = poised(&repeating(own()), 1, true, poise);
        play(&mut r);
        assert_eq!(flinched(&r), expect, "poise {poise}");
        assert!(r.damages_of(0).len() >= 2, "the repeat hit it");
    }
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(99)]),
        1,
        true,
        100,
    );
    play(&mut r);
    assert!(!flinched(&r), "99 does not reach 100");
    let r0 = poised(&repeating(own()), 1, true, 100);
    let Run::V2 { world, .. } = &r0.e.run() else {
        panic!("the live rules")
    };
    assert!(world.has_repeat_poise);
}

#[test]
fn the_same_style_without_the_kind_never_flinches_from_a_repeat() {
    let mut r = poised(&repeating(vec![repeat_kind()]), 1, true, 100);
    let Run::V2 { world, .. } = &r.e.run() else {
        panic!("the live rules")
    };
    assert!(!world.has_repeat_poise);
    play(&mut r);
    assert!(r.damages_of(0).len() >= 2, "the repeat hit it");
    assert!(!flinched(&r), "a repeat deals no poise damage");
}

#[test]
fn a_regular_enemy_flinches_the_same_way() {
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(100)]),
        1,
        false,
        100,
    );
    play(&mut r);
    assert!(flinched(&r));
}

#[test]
fn the_flat_poise_takes_no_breaker_factor() {
    let breaker = json!({ "type": "breaker", "effects": [{ "type": "poise_pct", "pct": 200 }] });
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(60), breaker]),
        1,
        false,
        100,
    );
    play(&mut r);
    assert!(!flinched(&r), "60 flat, not 120");
}

#[test]
fn a_repeat_that_kills_flinches_nothing() {
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(100)]),
        1,
        false,
        100,
    );
    r.walk("B", 1);
    r.idle(3);
    assert!(!flinched(&r), "the combo hit did not flinch");
    r.hps = vec![5];
    r.idle(30);
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::Died { .. }))
    );
    assert!(!flinched(&r));
}

#[test]
fn flinch_refuses_what_it_refuses_for_a_repeat_too() {
    // Control: untouched, the same run flinches.
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(100)]),
        1,
        true,
        100,
    );
    play(&mut r);
    assert!(flinched(&r), "control");
    // Control for the staggered case: stagger armed, nothing staggered, still flinches.
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(100)]),
        1,
        true,
        100,
    );
    super::arm_stagger(&mut r.e, 1_000_000);
    play(&mut r);
    assert!(flinched(&r), "control with stagger armed");
    for which in 0..4 {
        let mut r = poised(
            &repeating(vec![repeat_kind(), poise_kind(100)]),
            1,
            true,
            100,
        );
        if which == 2 {
            super::arm_stagger(&mut r.e, 1_000_000);
        }
        r.walk("B", 1);
        r.idle(3);
        let me = st(&mut r.e).players.id(ME);
        let e = &mut st(&mut r.e).enemies[0];
        match which {
            0 => e.control.knocked_down = 1_000,
            1 => e.control.flinch_immune = 1_000,
            // A staggered elite.
            2 => e.elite.as_mut().expect("an elite").stagger.staggered = 1_000,
            // A stunned enemy.
            _ => e.statuses.push(crate::sim::state::StatusState {
                kind: StatusKind::Stun,
                source: me,
                remaining: 1_000,
                total: 1_000,
                stacks: 1,
                value_pct: 0,
                dot: None,
            }),
        }
        r.idle(30);
        assert!(!flinched(&r), "case {which}");
    }
}

#[test]
fn a_downed_owner_s_repeat_deals_no_poise() {
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(100)]),
        1,
        true,
        100,
    );
    r.walk("B", 1);
    r.idle(3);
    st(&mut r.e).players[ME].hp = 0;
    r.idle(30);
    assert!(!flinched(&r));
}

// ---- repeat_poise: the anchors, the grant read at the deal, the boss ----

fn place_repeat_kind() -> Value {
    json!({ "type": "repeat", "step": "smashes", "after_ticks": 10, "repeat_pct": 50,
            "anchor": "place" })
}

/// Plays the smash until its repeat is queued, and no further.
fn until_queued(r: &mut Rig) {
    r.walk("B", 0);
    for _ in 0..30 {
        if !st(&mut r.e).repeats.is_empty() {
            return;
        }
        r.idle(1);
    }
    panic!("no repeat was queued");
}

#[test]
fn a_place_anchored_repeat_and_a_hit_list_one_each_deal_the_poise() {
    for (anchor, kind) in [("hit_list", repeat_kind()), ("place", place_repeat_kind())] {
        let mut r = poised(&repeating(vec![kind, poise_kind(100)]), 1, true, 100);
        play(&mut r);
        assert!(r.damages_of(0).len() >= 2, "{anchor}: the repeat hit it");
        assert!(flinched(&r), "{anchor}");
        let mut r = poised(&repeating(vec![place_repeat_kind()]), 1, true, 100);
        play(&mut r);
        assert!(!flinched(&r), "{anchor}: without the kind, none");
    }
}

#[test]
fn the_grant_is_read_at_the_deal() {
    // The kind sits in the style's first upgrade: no place taken, no grant.
    let setup = repeating(vec![repeat_kind()]).level(0, vec![poise_kind(100)]);
    // Queued without the grant, a pick before the deal gives it.
    let mut r = poised(&setup, 1, true, 100);
    until_queued(&mut r);
    assert!(!flinched(&r));
    let g = st(&mut r.e)
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("expertise");
    g.path = vec![1u8].into_iter().collect();
    r.idle(30);
    assert!(flinched(&r), "a pick between queue and deal is honoured");
    // Queued with the grant, a path that no longer holds it takes it away at the deal.
    let mut r = poised(&setup, 1, true, 100);
    st(&mut r.e)
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("expertise")
        .path = vec![1u8].into_iter().collect();
    until_queued(&mut r);
    st(&mut r.e)
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("expertise")
        .path
        .clear();
    r.idle(30);
    assert!(!flinched(&r), "the grant is gone at the deal");
}

#[test]
fn the_boss_and_a_boss_part_take_no_flinch_from_a_repeat() {
    for part in [false, true] {
        let setup = repeating(vec![repeat_kind(), poise_kind(100)]);
        let mut r = boss_rig(&setup, 24, 1, 0, 0);
        r.boss.as_mut().unwrap().part = part;
        let id = st(&mut r.e).boss.as_ref().expect("a boss").id;
        play(&mut r);
        let hits = r
            .log
            .iter()
            .filter(|(_, e)| matches!(e, DomainEvent::Hit { target, .. } if *target == id))
            .count();
        assert!(
            hits >= 2 || part,
            "the repeat hit the boss (part {part}): {hits}"
        );
        assert!(r.hurt > 0, "(part {part})");
        assert!(!flinched(&r), "part {part}");
    }
}

/// The event log and final hash of a repeat-heavy run (a hit-list and a place repeat on the
/// smash, a foe whose poise 100 any flinch would show on) of `setup`.
fn repeat_run(setup: &Setup) -> (bool, Vec<DomainEvent>, u64) {
    let mut r = poised(setup, 2, true, 100);
    play(&mut r);
    r.idle(30);
    let Run::V2 { world, .. } = r.e.run() else {
        panic!("the live rules")
    };
    let flag = world.has_repeat_poise;
    (
        flag,
        r.log.iter().map(|(_, e)| e.clone()).collect(),
        r.e.state_hash(),
    )
}

#[test]
fn a_style_with_no_repeat_poise_plays_as_before() {
    let both = || vec![repeat_kind(), place_repeat_kind()];
    let (flag, log, hash) = repeat_run(&repeating(both()));
    assert!(!flag, "no kind, no grant");
    assert!(log.len() > 10 && !flinched_in(&log), "a repeat-heavy run");
    // The same run twice is the same run.
    let again = repeat_run(&repeating(both()));
    assert_eq!((&log, hash), (&again.1, again.2));
    // The kind named where the run never takes it (the first upgrade, no place taken) turns the
    // flag on and changes nothing the run does: the same log and the same hash.
    let named = repeating(both()).level(0, vec![poise_kind(100)]);
    let (flag, named_log, named_hash) = repeat_run(&named);
    assert!(flag, "the kind is in the pack");
    assert_eq!(named_log, log, "the same events");
    assert_eq!(named_hash, hash, "the same final hash");
}

/// A savepoint written before the snip lands and one written after it each restore to the same
/// hash and, played on, to the same hash every tick and the same `vulnerable` status: the status
/// is in the existing status list, so the format moves nothing.
#[test]
fn a_savepoint_before_and_after_a_snip_restores_the_same_run() {
    let s = setup(vec![phase(300, snip(), false)]);
    // Before: the wind-up, no snip yet.
    let mut a = elites(&s, 1);
    a.walk("B", 0);
    assert!(statuses(&mut a, 0).is_empty(), "no snip yet");
    let mut b = restored_rig(&a, &s);
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "restored before");
    for tick in 0..40 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "before, tick {tick}");
    }
    let want = statuses(&mut a, 0);
    assert_eq!(want.len(), 1, "the snip landed after the restore");
    assert_eq!(
        statuses(&mut b, 0),
        want,
        "and the restored run's status matches"
    );
    // After: the status is in the saved state.
    let mut c = restored_rig(&a, &s);
    assert_eq!(a.e.state_hash(), c.e.state_hash(), "restored after");
    assert_eq!(statuses(&mut c, 0), want, "the status is restored");
    for tick in 0..40 {
        a.tick(Input::default());
        c.tick(Input::default());
        assert_eq!(a.e.state_hash(), c.e.state_hash(), "after, tick {tick}");
    }
    assert_eq!(statuses(&mut c, 0), statuses(&mut a, 0));
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
}

/// Runs the repeat's smash with a copy of the player's run held in its wind-up as the foe's own
/// running attack; returns, for the first tick the foe flinched, `control.flinch` there and
/// whether the foe's run was still going, and whether it still was at the end.
fn flinch_with_a_run(poise: u32) -> (Option<(u16, bool)>, bool) {
    let mut r = poised(
        &repeating(vec![repeat_kind(), poise_kind(100)]),
        1,
        true,
        poise,
    );
    r.walk("B", 1);
    let (foe, mut run) = {
        let s = st(&mut r.e);
        (s.enemies[0].id, s.runs[0].clone())
    };
    run.owner = foe;
    run.friendly = false;
    run.slot = crate::sim::player::COMBO_SLOT + 1;
    run.phase = 0;
    run.tick = 0;
    run.hits.clear();
    st(&mut r.e).runs.push(run);
    let held = |r: &mut Rig| {
        let s = st(&mut r.e);
        if let Some(x) = s.runs.iter_mut().find(|x| x.owner == foe) {
            x.phase = 0;
            x.tick = 0;
        }
    };
    let mut at_flinch = None;
    for _ in 0..40 {
        held(&mut r);
        let seen = r.log.len();
        r.idle(1);
        let flinching = r.log[seen..].iter().any(|(_, e)| {
            matches!(e, DomainEvent::StatusApplied { status, .. }
                if *status == crate::sim::snapshot::FLINCH_ID.clone())
        });
        if flinching && at_flinch.is_none() {
            let s = st(&mut r.e);
            at_flinch = Some((
                s.enemies[0].control.flinch,
                s.runs.iter().any(|x| x.owner == foe),
            ));
        }
    }
    let going = st(&mut r.e).runs.iter().any(|x| x.owner == foe);
    (at_flinch, going)
}

/// A repeat's flinch is the rules' `flinch_ticks` (20 here) and ends the foe's running attack;
/// a repeat that does not reach the poise leaves the attack running.
#[test]
fn a_repeats_flinch_lasts_the_rules_ticks_and_cancels_the_running_attack() {
    let (at_flinch, going) = flinch_with_a_run(100);
    let (ticks, run_left) = at_flinch.expect("the repeat flinched the foe");
    assert_eq!(ticks, 20, "control.flinch is the rules' flinch_ticks");
    assert!(!run_left, "its running attack is gone at once");
    assert!(!going);
    let (at_flinch, going) = flinch_with_a_run(101);
    assert!(at_flinch.is_none(), "poise 101 is not reached");
    assert!(going, "control: the held attack keeps running");
}
