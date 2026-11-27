//! The stored finisher (ADR-SIM-9 points 3 to 7, ADR-SIM-5, ADR-SIM-3, ADR-SVC-1): the slots a
//! path's finishing press fills, the lone B from neutral that releases the oldest, `step_flags`
//! bit 8, the combo that ends with it, the full gauge that keeps the slot, and the clears at a
//! down and a style change. A child of `down_tests`, using its rig on the Sword; every number is a
//! test value. The worlds are built without the pack check, so a test of a rule never depends on
//! the guard.

use super::recorder_kinds_tests::{fed_gauge, take_a_hit};
use super::*;
use crate::limits::{STEP_FLAG_ON_BEAT, STEP_FLAG_STORED_RELEASE};
use crate::sim::state::StoredStep;

fn stored_kind(slots: u32) -> Value {
    json!({ "type": "stored_finisher", "step": ["main", "main", "smash"], "slots": slots })
}

fn setup(slots: u32) -> Setup {
    Setup::new(vec![stored_kind(slots)])
        .smash_effect(Value::Null)
        .unchecked()
}

fn with_factor(mut s: Setup) -> Setup {
    s.factor = Some(10);
    s
}

fn step(path: u32, depth: u8) -> StoredStep {
    StoredStep {
        path,
        depth,
        song: 0,
    }
}

/// `AAB` in the bit form of a combo path.
fn aab() -> StoredStep {
    step(0b100, 3)
}

fn beat_kind() -> Value {
    json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4,
        "snap_ticks": 6, "on_beat_pct": 20, "effects": [] })
}

fn accent_kind(every: u32) -> Value {
    json!({ "type": "accent", "every": every, "counts": "on_beat", "range_pct": 0,
        "stagger_pct": 100, "effects": [] })
}

fn encore_kind() -> Value {
    json!({ "type": "encore", "step": ["main", "main", "smash"], "skip_presses": 2,
        "ticks": 180, "speed_pct": 25 })
}

/// A gauge that never fills within a test.
fn slow_gauge() -> Value {
    let mut g = fed_gauge();
    g["per_step"] = json!(1);
    g
}

impl Rig {
    fn stored(&mut self) -> Vec<StoredStep> {
        st(&mut self.e).players[ME].stored.to_vec()
    }

    fn stored_of(&mut self, i: u8) -> Vec<StoredStep> {
        st(&mut self.e).players[slot(i)].stored.to_vec()
    }

    fn give(&mut self, steps: &[StoredStep]) {
        let stored = &mut st(&mut self.e).players[ME].stored;
        stored.clear();
        for s in steps {
            stored.push(*s);
        }
    }

    fn combo_steps(&self) -> Vec<(Press, u8)> {
        self.steps.clone()
    }

    fn hits_from(&self, from: usize) -> Vec<u32> {
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    damage,
                    repeat: false,
                    ..
                } => Some(*damage),
                _ => None,
            })
            .collect()
    }

    fn count(&self, f: fn(&DomainEvent) -> bool) -> usize {
        self.log.iter().filter(|(_, e)| f(e)).count()
    }

    fn bits(&mut self) -> u16 {
        st(&mut self.e).players[ME].combat.step_flags
    }

    fn combo(&mut self) -> crate::sim::state::ComboState {
        st(&mut self.e).players[ME].combo
    }

    /// A lone B from the root, by hand, after the combo has gone back there.
    fn lone_b(&mut self) -> usize {
        self.reset_combo();
        self.idle(1);
        let from = self.log.len();
        self.tick(press(true));
        from
    }

    /// Runs the step out (the tail of a swing) with no input.
    fn finish(&mut self) {
        self.idle(120);
    }
}

fn gauge_spent(e: &DomainEvent) -> bool {
    matches!(e, DomainEvent::GaugeSpent { .. })
}

fn combo_reset_event(e: &DomainEvent) -> bool {
    matches!(e, DomainEvent::ComboReset)
}

/// T1: the finishing press of the path stores it, by hand or by auto; any other press stores
/// nothing; the dash branch's B stores nothing even where its path equals.
#[test]
fn the_finishing_press_of_the_path_stores_it() {
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.walk("AAB", 0);
    assert_eq!(r.stored(), vec![aab()]);

    for presses in ["AB", "AAAAB"] {
        let mut r = rig(&setup(2), 1);
        r.idle(60);
        r.walk(presses, 0);
        assert_eq!(r.stored(), vec![], "{presses}");
    }

    // Auto mode: its combo is AAB; the third press stores the same.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    {
        let c = &mut st(&mut r.e).players[ME].combo;
        c.auto_path = 0b100;
        c.auto_depth = 3;
    }
    let auto = Input {
        auto: true,
        ..Input::default()
    };
    for _ in 0..200 {
        r.tick(auto);
    }
    assert!(
        r.combo_steps().contains(&(Press::Smash, 3)),
        "auto played the B of AAB: {:?}",
        r.combo_steps()
    );
    assert_eq!(r.stored()[0], aab());

    // The dash branch: a B pressed in it, its path being 0b1 at depth 1, stores nothing.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.reset_combo();
    st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
    r.tick(press(true));
    assert_eq!(r.stored(), vec![]);
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0);
}

/// T2: the slots a style has, the replace of the oldest, and a hand-built longer list.
#[test]
fn the_slots_hold_the_grants_count_and_a_new_path_replaces_the_oldest() {
    for (slots, held) in [(2, 2), (1, 1)] {
        let mut r = rig(&setup(slots), 1);
        r.idle(60);
        for _ in 0..3 {
            r.walk("AAB", 0);
            r.reset_combo();
        }
        assert_eq!(r.stored().len(), held, "slots {slots}");
    }
    // The oldest goes first: the entries are told apart by their song byte, kept as stored.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[step(0b100, 3), step(0b100, 3)]);
    st(&mut r.e).players[ME].stored[0].song = 1;
    r.walk("AAB", 0);
    assert_eq!(r.stored(), vec![step(0b100, 3), step(0b100, 3)]);
    // A hand-built list of 2 under 1 slot is trimmed to the one place by the next store.
    let mut r = rig(&setup(1), 1);
    r.idle(60);
    r.give(&[step(0b10, 2), step(0b10, 2)]);
    r.walk("AAB", 0);
    assert_eq!(r.stored(), vec![aab()]);
}

/// T3: the finishing press that spends the gauge stores nothing; one that does not, stores.
#[test]
fn a_spent_finishing_press_stores_nothing() {
    let mut r = rig(
        &Setup::new(vec![stored_kind(2), fed_gauge()])
            .smash_effect(Value::Null)
            .unchecked(),
        1,
    );
    r.idle(60);
    r.walk("AAB", 0);
    assert_eq!(r.count(gauge_spent), 1);
    assert_eq!(r.stored(), vec![]);

    let mut r = rig(
        &Setup::new(vec![stored_kind(2), slow_gauge()])
            .smash_effect(Value::Null)
            .unchecked(),
        1,
    );
    r.idle(60);
    r.walk("AAB", 0);
    assert_eq!(r.count(gauge_spent), 0);
    assert_eq!(r.stored(), vec![aab()]);
}

/// T4: an encore start along the path stores, and consumes the encore.
#[test]
fn an_encore_start_along_the_path_stores() {
    let setup = Setup::new(vec![stored_kind(2), encore_kind()])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&setup, 1);
    r.idle(60);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.encore_ready = 1;
    r.idle(1);
    r.tick(press(true));
    assert_eq!(r.combo_steps(), vec![(Press::Smash, 3)], "no Main step");
    assert_eq!(r.stored(), vec![aab()]);
    assert_eq!(st(&mut r.e).players[ME].combat.encore_ready, 0);
}

/// T5: a lone B releases the stored path: the stored smash at once, its presses counted, bit 8,
/// the slot emptied.
#[test]
fn a_lone_b_releases_the_stored_smash() {
    let setup = with_factor(setup(2));
    // The typed AAB's last step.
    let mut typed = rig(&setup, 1);
    typed.idle(60);
    typed.walk("AA", 0);
    typed.walk("B", 60);
    // The hits from the B's own step on (the A before it may land late).
    let from = typed
        .log
        .iter()
        .position(|(_, e)| {
            matches!(
                e,
                DomainEvent::ComboStep {
                    press: Press::Smash,
                    depth: 3
                }
            )
        })
        .expect("the typed B's step");
    let typed_hits = typed.hits_from(from);
    assert!(!typed_hits.is_empty(), "the typed B hits");

    let mut r = rig(&setup, 1);
    r.idle(60);
    r.give(&[aab()]);
    let steps_before = r.combo_steps().len();
    let from = r.lone_b();
    assert_eq!(r.combo_steps()[steps_before..], [(Press::Smash, 3)]);
    assert!(r.combo_steps().iter().all(|(p, _)| *p != Press::Main));
    assert_eq!(r.stored(), vec![]);
    assert_eq!(
        r.bits() & STEP_FLAG_STORED_RELEASE,
        STEP_FLAG_STORED_RELEASE
    );
    r.idle(60);
    let hits = r.hits_from(from);
    assert_eq!(hits, typed_hits, "the stored smash is the typed one");

    // A lone B of an empty slot list: the plain first smash, with no counted presses.
    let mut plain = rig(&setup, 1);
    plain.idle(60);
    let from = plain.lone_b();
    plain.idle(60);
    let lone = plain.hits_from(from);
    assert_eq!(lone.len(), hits.len());
    assert!(lone[0] < hits[0], "{lone:?} against {hits:?}");
    assert_eq!(plain.bits() & STEP_FLAG_STORED_RELEASE, 0);
}

/// T6: not from neutral: B after an A, a lone A and a B in mid-combo release nothing; a carry's
/// window at the root still releases.
#[test]
fn only_a_b_from_neutral_releases() {
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    r.reset_combo();
    r.idle(1);
    r.tick(press(false));
    assert_eq!(r.stored(), vec![aab()], "a lone A");
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0);
    r.walk("B", 0);
    assert_eq!(
        r.combo_steps().last(),
        Some(&(Press::Smash, 2)),
        "the AB step"
    );
    assert_eq!(r.stored(), vec![aab()], "B after one A");
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0);
    // Mid-combo, the window running: AA then B is the tree's AAB, not a release.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    r.walk("AA", 0);
    r.walk("B", 0);
    assert_eq!(r.combo_steps().last(), Some(&(Press::Smash, 3)));
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0);
    assert_eq!(r.stored().len(), 2, "the AAB just played stored its own");
    // A carry's window at the root: still a release.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    r.reset_combo();
    st(&mut r.e).players[ME].combo.window_left = 20;
    r.tick(press(true));
    assert_eq!(
        r.bits() & STEP_FLAG_STORED_RELEASE,
        STEP_FLAG_STORED_RELEASE
    );
    assert_eq!(r.stored(), vec![]);
}

/// T7: not the dash branch, not auto, not a slot the tree lacks.
#[test]
fn a_release_is_by_hand_off_the_dash_branch_and_on_a_reachable_slot() {
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    r.reset_combo();
    st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
    r.tick(press(true));
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0, "the dash smash");
    assert_eq!(r.stored(), vec![aab()]);

    // Auto: its combo is a lone B; it plays its own step and releases nothing.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    r.reset_combo();
    {
        let c = &mut st(&mut r.e).players[ME].combo;
        c.auto_path = 0b1;
        c.auto_depth = 1;
    }
    let auto = Input {
        auto: true,
        ..Input::default()
    };
    for _ in 0..4 {
        r.tick(auto);
    }
    assert!(
        r.combo_steps().contains(&(Press::Smash, 1)),
        "{:?}",
        r.combo_steps()
    );
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0);
    assert_eq!(r.stored(), vec![aab()]);

    // A slot whose path the tree lacks: depth 5 of smashes.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[step(0b11111, 5)]);
    let before = r.combo_steps().len();
    r.lone_b();
    assert_eq!(r.combo_steps()[before..], [(Press::Smash, 1)]);
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0);
    assert_eq!(r.stored(), vec![step(0b11111, 5)]);

    // The control: the same world releases a slot it can play, so the cases above are refusals.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    r.lone_b();
    assert_eq!(
        r.bits() & STEP_FLAG_STORED_RELEASE,
        STEP_FLAG_STORED_RELEASE
    );
    assert_eq!(r.stored(), vec![]);
}

/// T8: a full gauge keeps the slot; the next lone B at an empty gauge releases.
#[test]
fn a_full_gauge_keeps_the_slot() {
    let setup = Setup::new(vec![stored_kind(2), fed_gauge()])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&setup, 1);
    r.idle(60);
    r.give(&[aab()]);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    r.idle(1);
    let before = r.combo_steps().len();
    r.tick(press(true));
    assert_eq!(r.count(gauge_spent), 1);
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0);
    assert_eq!(r.stored(), vec![aab()]);
    assert_ne!(r.combo_steps()[before..], [(Press::Smash, 3)]);
    // The gauge is 0 now; the next lone B from neutral releases.
    st(&mut r.e).players[ME].combat.weapon_gauge = 0;
    r.lone_b();
    assert_eq!(r.combo_steps().last(), Some(&(Press::Smash, 3)));
    assert_eq!(r.stored(), vec![]);
    assert_eq!(r.count(gauge_spent), 1, "no second spend");
}

/// T9: two slots, the oldest first.
#[test]
fn two_slots_release_oldest_first() {
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab(), step(0b10, 2)]);
    r.lone_b();
    assert_eq!(r.combo_steps().last(), Some(&(Press::Smash, 3)));
    assert_eq!(r.stored(), vec![step(0b10, 2)]);
    r.finish();
    r.lone_b();
    assert_eq!(r.combo_steps().last(), Some(&(Press::Smash, 2)));
    assert_eq!(r.stored(), vec![]);
}

/// T10: the released step ends the combo; the auto combo is unchanged.
#[test]
fn a_release_ends_the_combo_and_leaves_the_auto_combo() {
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    let auto_before = {
        let c = r.combo();
        (c.auto_path, c.auto_depth)
    };
    r.lone_b();
    let resets = r.count(combo_reset_event);
    let mut waited = 0;
    while r.combo().depth != 0 {
        r.tick(Input::default());
        waited += 1;
        assert!(waited < 300, "the combo never ends");
    }
    assert_eq!(r.count(combo_reset_event), resets + 1);
    let c = r.combo();
    assert_eq!((c.auto_path, c.auto_depth), auto_before);
    assert_eq!(c.window_left, 0);
    // A B pressed on that tick starts from the root.
    let before = r.combo_steps().len();
    r.tick(press(true));
    assert_eq!(r.combo_steps()[before..], [(Press::Smash, 1)]);

    // An unreleased AAB keeps its window.
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.walk("AAB", 0);
    let mut waited = 0;
    while st(&mut r.e).players[ME].combo.running {
        r.tick(Input::default());
        waited += 1;
        assert!(waited < 300);
    }
    r.tick(Input::default());
    assert!(r.combo().window_left > 0);
}

/// T11: a down and a style change empty the player's own slots, a re-pick keeps them, a run
/// naming no stored finisher has none.
#[test]
fn a_down_and_a_style_change_empty_the_slots() {
    use crate::input::EquipAction;
    let s = setup(2);
    let mut r = rig_party(&s, 1, 2);
    r.idle(60);
    for i in 0..2 {
        st(&mut r.e).players[slot(i)].stored.push(aab());
    }
    st(&mut r.e).players[ME].hp = 0;
    r.tick(Input::default());
    assert_eq!(r.stored_of(0), vec![]);
    assert_eq!(r.stored_of(1), vec![aab()], "the other player's own");
    r.idle(40);
    st(&mut r.e).players[ME].hp = 1_000_000;
    r.idle(1);
    assert_eq!(r.stored_of(0), vec![], "a revive does not give it back");

    // Permanently out.
    let mut r = rig_party(&s, 1, 2);
    r.idle(60);
    st(&mut r.e).players[slot(1)].stored.push(aab());
    st(&mut r.e).players[slot(1)].hp = 0;
    st(&mut r.e).players[slot(1)].out = true;
    r.tick(Input::default());
    assert_eq!(r.stored_of(1), vec![]);

    // A style pick: another empties, the same keeps.
    let pick = |option: u32| {
        let mut r = rig(&s, 0);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        std::sync::Arc::make_mut(world).stage.try_styles = true;
        state
            .players
            .career_mut(ME)
            .expertise
            .as_mut()
            .expect("a style")
            .level = 99;
        state.players[ME].stored.push(aab());
        r.idle(5);
        r.e.act(ME, EquipAction::TreePick { option })
            .expect("a pick");
        r.stored()
    };
    assert_eq!(pick(0), vec![aab()], "the same style again");
    assert_eq!(pick(1), vec![], "another style");

    // A run naming none holds none and the flag is off.
    let mut r = rig(&Setup::new(vec![]).smash_effect(Value::Null).unchecked(), 1);
    r.idle(10);
    r.walk("AAB", 0);
    assert_eq!(r.stored(), vec![]);
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_stored);
}

/// T12: a hit taken, an evade and a combo reset keep the slots.
#[test]
fn a_hit_an_evade_and_a_reset_keep_the_slots() {
    let mut r = rig(&setup(2), 1);
    r.idle(60);
    r.give(&[aab()]);
    take_a_hit(&mut r);
    assert_eq!(r.stored(), vec![aab()]);
    r.tick(Input {
        evade: true,
        ..Input::default()
    });
    r.idle(10);
    assert_eq!(r.stored(), vec![aab()]);
    r.walk("A", 0);
    r.reset_combo();
    assert_eq!(r.stored(), vec![aab()]);
    // Still there to release after all three.
    r.lone_b();
    assert_eq!(
        r.bits() & STEP_FLAG_STORED_RELEASE,
        STEP_FLAG_STORED_RELEASE
    );
    assert_eq!(r.stored(), vec![]);
}

/// T13: the beat meets the release: it is a step on the beat, with bits 6 and 8 and one more
/// accent count; the encore stays ready.
#[test]
fn a_release_is_a_step_for_the_beat_and_leaves_the_encore() {
    let setup = Setup::new(vec![stored_kind(2), beat_kind(), accent_kind(4)])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&setup, 1);
    r.idle(200);
    r.give(&[aab()]);
    r.reset_combo();
    // The press waits at phase 24 and starts at the next beat, phase 0.
    let next = st(&mut r.e).tick + 1;
    st(&mut r.e).players[ME].combat.beat_anchor = (next + 30 * 4 - 24) % 30;
    let count = st(&mut r.e).players[ME].combat.accent_count;
    r.tick(press(true));
    assert_eq!(r.bits() & STEP_FLAG_STORED_RELEASE, 0, "not yet");
    assert_eq!(r.stored(), vec![aab()], "waiting for the beat");
    for _ in 0..12 {
        if r.stored().is_empty() {
            break;
        }
        r.tick(Input::default());
    }
    assert_eq!(r.stored(), vec![]);
    assert_eq!(
        r.bits() & (STEP_FLAG_ON_BEAT | STEP_FLAG_STORED_RELEASE),
        STEP_FLAG_ON_BEAT | STEP_FLAG_STORED_RELEASE
    );
    assert_eq!(st(&mut r.e).players[ME].combat.accent_count, count + 1);

    let setup = Setup::new(vec![stored_kind(2), encore_kind()])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&setup, 1);
    r.idle(60);
    r.give(&[aab()]);
    st(&mut r.e).players[ME].combat.encore_ready = 1;
    r.lone_b();
    assert_eq!(
        r.bits() & STEP_FLAG_STORED_RELEASE,
        STEP_FLAG_STORED_RELEASE
    );
    assert_eq!(st(&mut r.e).players[ME].combat.encore_ready, 1);
}

/// T14: a savepoint on a release step restores to a copy that hashes alike.
#[test]
fn a_savepoint_on_a_release_step_restores() {
    // `SAVEPOINT_FORMAT` as the merge has it: no format step is taken.
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 20);
    let s = setup(2);
    let mut r = rig(&s, 1);
    r.idle(60);
    r.give(&[aab(), step(0b10, 2)]);
    st(&mut r.e).players[ME].combat.beat_anchor = 7;
    r.lone_b();
    r.idle(3);
    assert_eq!(
        r.bits() & STEP_FLAG_STORED_RELEASE,
        STEP_FLAG_STORED_RELEASE
    );
    let mut b = restored_rig(&r, &s);
    assert_eq!(r.e.state_hash(), b.e.state_hash());
    assert_eq!(b.stored(), vec![step(0b10, 2)]);
    assert_eq!(b.bits(), r.bits());
    assert_eq!(b.combo(), r.combo());
    for tick in 0..40 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

/// T15: the stored world differs from one without the kind exactly from the lone B's tick.
#[test]
fn the_stored_world_differs_from_the_lone_bs_tick() {
    let script = |s: &Setup| {
        let mut r = rig(s, 1);
        r.idle(60);
        r.walk("AAB", 90);
        r.reset_combo();
        let mut hashes = Vec::new();
        hashes.push(r.e.state_hash());
        let before = r.log.len();
        r.idle(2);
        r.tick(press(true));
        hashes.push(r.e.state_hash());
        r.idle(60);
        (hashes, r.log[before..].to_vec(), r.combo_steps())
    };
    let none = Setup::new(vec![]).smash_effect(Value::Null).unchecked();
    let (h_none, log_none, steps_none) = script(&none);
    let (h_stored, log_stored, steps_stored) = script(&setup(2));
    // The finishing press stored a slot, which is hashed: the worlds differ from that tick on, so
    // the lone B's own difference is read in the events and the steps.
    assert_ne!(h_none[1], h_stored[1]);
    assert_ne!(log_none, log_stored);
    assert_eq!(steps_none.last(), Some(&(Press::Smash, 1)));
    assert_eq!(steps_stored.last(), Some(&(Press::Smash, 3)));
    let mains = steps_stored
        .iter()
        .rev()
        .take_while(|s| **s != (Press::Smash, 3))
        .count();
    assert_eq!(mains, 0, "no Main step before the release");
}
