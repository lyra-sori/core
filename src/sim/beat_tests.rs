//! The shared beat, the accent and `on_beat_only` (ADR-SIM-9 points 3 to 7, ADR-SIM-5, ADR-SIM-3,
//! ADR-SVC-1): the player's own metronome, the on-beat window and the snap, `step_flags` bits 6
//! and 7, the accent's range and fill, and the tempo stack that only an on-beat step gives. A child
//! of `down_tests`, using its rig; every number is a test value, not content (period 30, window 4,
//! snap 6, `on_beat_pct` 20, `every` 4, `range_pct` 60, `stagger_pct` 100). The worlds are built
//! without the pack check, so a test of a rule never depends on the guard.

use super::*;
use crate::limits::{STEP_FLAG_ACCENT, STEP_FLAG_ON_BEAT};

pub(super) const PERIOD: u32 = 30;

pub(super) fn beat_kind(period: u32, window: u32, snap: u32, pct: u32) -> Value {
    json!({ "type": "beat", "period_ticks": period, "window_ticks": window,
        "snap_ticks": snap, "on_beat_pct": pct, "effects": [] })
}

pub(super) fn accent_kind(every: u32, range: u32, stagger: u32, effects: Vec<Value>) -> Value {
    json!({ "type": "accent", "every": every, "counts": "on_beat", "range_pct": range,
        "stagger_pct": stagger, "effects": effects })
}

pub(super) fn spin_effect() -> Value {
    json!({ "type": "spin", "radius_px": 48, "damage_pct": 50, "damage_type": "strike" })
}

pub(super) fn tempo_kind(only: bool) -> Value {
    let mut effects = vec![json!({ "type": "speed_pct", "pct": 5 })];
    if only {
        effects.push(json!({ "type": "on_beat_only" }));
    }
    json!({ "type": "combo_tempo_pct", "max_stacks": 5, "effects": effects })
}

fn beat_setup() -> Setup {
    Setup::new(vec![beat_kind(PERIOD, 4, 6, 20)])
        .smash_effect(Value::Null)
        .unchecked()
}

pub(super) fn setup_of(kinds: Vec<Value>) -> Setup {
    Setup::new(kinds).smash_effect(Value::Null).unchecked()
}

impl Rig {
    pub(super) fn state_tick(&mut self) -> u32 {
        st(&mut self.e).tick
    }

    /// The anchor of the lead player so that the next tick's phase is `phase` (a press taken in
    /// the next engine tick reads `tick + 1`).
    pub(super) fn align_for(&mut self, period: u32, phase: u32) {
        let next = self.state_tick() + 1;
        let anchor = (next + period * 4 - phase) % period;
        st(&mut self.e).players[slot(self.lead)].combat.beat_anchor = anchor;
    }

    pub(super) fn flags_now(&mut self) -> u16 {
        st(&mut self.e).players[slot(self.lead)].combat.step_flags
    }

    pub(super) fn accent_count(&mut self) -> u8 {
        st(&mut self.e).players[slot(self.lead)].combat.accent_count
    }

    pub(super) fn combo_busy(&mut self) -> bool {
        let s = st(&mut self.e);
        s.runs.iter().any(|r| crate::sim::attacks::is_combo(s, r))
    }

    /// Waits for the step in progress to end, aligns the beat and presses `smash` or A; the log
    /// index the press started at.
    pub(super) fn press_at(&mut self, period: u32, phase: u32, smash: bool) -> usize {
        let mut n = 0;
        while self.combo_busy() {
            self.tick(Input::default());
            n += 1;
            assert!(n < 300, "the step never ends");
        }
        self.align_for(period, phase);
        let from = self.log.len();
        self.tick(press(smash));
        from
    }

    /// A fresh combo (root) pressed at `phase`.
    fn lone_at(&mut self, period: u32, phase: u32, smash: bool) -> usize {
        self.reset_combo();
        self.press_at(period, phase, smash)
    }

    /// The damages of the non-repeat hits of the log from index `from` on, up to `ticks` ticks.
    fn damages_after(&mut self, from: usize, ticks: u32) -> Vec<u32> {
        self.idle(ticks);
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

    pub(super) fn tempo_raised(&self) -> usize {
        self.log
            .iter()
            .filter(|(_, e)| matches!(e, DomainEvent::TempoRaised { .. }))
            .count()
    }
}

/// The damage of the first hit of a lone A pressed at `phase`, and its flags.
fn lone_a(setup: &Setup, period: u32, phase: u32) -> (u16, u32) {
    let mut r = rig(setup, 1);
    r.idle(200);
    let from = r.lone_at(period, phase, false);
    let flags = r.flags_now();
    let hits = r.damages_after(from, 60);
    (flags, hits[0])
}

/// B1: the step that starts 0 to `window` ticks after a beat is on the beat and deals
/// `on_beat_pct` more on every hit; the bound is inclusive and follows the grant.
#[test]
fn a_step_in_the_window_is_on_the_beat_and_hits_harder() {
    let setup = beat_setup();
    let (plain_flags, plain) = lone_a(&setup, PERIOD, 10);
    assert_eq!(plain_flags & STEP_FLAG_ON_BEAT, 0);
    assert!(plain >= 5, "a plain hit of {plain}");
    for phase in [0, 1, 4] {
        let (flags, damage) = lone_a(&setup, PERIOD, phase);
        assert_eq!(
            flags & STEP_FLAG_ON_BEAT,
            STEP_FLAG_ON_BEAT,
            "phase {phase}"
        );
        assert_eq!(damage, plain * 120 / 100, "phase {phase}");
    }
    for phase in [5, 6, 12, 23] {
        let (flags, damage) = lone_a(&setup, PERIOD, phase);
        assert_eq!(flags & STEP_FLAG_ON_BEAT, 0, "phase {phase}");
        assert_eq!(damage, plain, "phase {phase}");
    }
    let other = Setup::new(vec![beat_kind(24, 3, 4, 20)])
        .smash_effect(Value::Null)
        .unchecked();
    for (phase, on) in [(3, true), (4, false)] {
        let (flags, _) = lone_a(&other, 24, phase);
        assert_eq!(
            flags & STEP_FLAG_ON_BEAT != 0,
            on,
            "period 24, phase {phase}"
        );
    }
}

/// B2: the anchor is the clock: the same press at the same engine tick reads another phase for
/// another anchor.
#[test]
fn the_anchor_is_the_clock() {
    let press_flags = |anchor: u32, mod_target: u32| {
        let mut r = rig(&beat_setup(), 1);
        r.idle(200);
        r.reset_combo();
        while (r.state_tick() + 1) % PERIOD != mod_target {
            r.tick(Input::default());
        }
        st(&mut r.e).players[ME].combat.beat_anchor = anchor;
        r.tick(press(false));
        r.flags_now() & STEP_FLAG_ON_BEAT != 0
    };
    // At a tick of phase 0 for anchor 0 the anchor 7 reads 23; at 7 mod 30 it is the reverse.
    assert!(press_flags(0, 0));
    assert!(!press_flags(7, 0));
    assert!(!press_flags(0, 7));
    assert!(press_flags(7, 7));
    // Run tick 0 is a valid anchor: the same holds a period later.
    assert!(press_flags(0, 0) && press_flags(7, 7));
}

/// B3: a press buffered in the `snap` ticks before the beat waits for it.
#[test]
fn the_snap_holds_a_press_until_the_beat() {
    let mut r = rig(&beat_setup(), 1);
    r.idle(200);
    r.reset_combo();
    let before = r.steps.len();
    r.align_for(PERIOD, 24);
    r.tick(press(false));
    assert_eq!(r.steps.len(), before, "held at phase 24");
    assert!(st(&mut r.e).players[ME].combo.buffered.is_some());
    for k in 25..30 {
        r.tick(Input::default());
        assert_eq!(r.steps.len(), before, "still held at phase {k}");
        assert!(st(&mut r.e).players[ME].combo.buffered.is_some());
    }
    r.tick(Input::default());
    assert_eq!(r.steps.len(), before + 1, "starts on the beat tick");
    assert_eq!(r.flags_now() & STEP_FLAG_ON_BEAT, STEP_FLAG_ON_BEAT);
    assert!(st(&mut r.e).players[ME].combo.buffered.is_none());

    // One tick earlier is outside the snap: it starts at once, off the beat.
    let mut r = rig(&beat_setup(), 1);
    r.idle(200);
    r.reset_combo();
    let before = r.steps.len();
    r.align_for(PERIOD, 23);
    r.tick(press(false));
    assert_eq!(r.steps.len(), before + 1);
    assert_eq!(r.flags_now() & STEP_FLAG_ON_BEAT, 0);

    // A snap of 0 holds nothing.
    let none = Setup::new(vec![beat_kind(PERIOD, 4, 0, 20)])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&none, 1);
    r.idle(200);
    r.reset_combo();
    let before = r.steps.len();
    r.align_for(PERIOD, 29);
    r.tick(press(false));
    assert_eq!(r.steps.len(), before + 1);
}

/// B4: the combo window is held while a press waits; without the beat the same press is taken at once.
#[test]
fn the_combo_window_is_held_while_a_press_waits() {
    let run = |setup: &Setup| {
        let mut r = rig(setup, 1);
        r.idle(200);
        r.walk("AA", 0);
        let mut n = 0;
        while !(st(&mut r.e).players[ME].combo.window_left == 3 && !r.combo_busy()) {
            r.tick(Input::default());
            n += 1;
            assert!(n < 300, "the window never reaches 3");
        }
        assert_eq!(r.depth(), 2);
        r.align_for(PERIOD, 25);
        r.tick(press(false));
        let first = (r.depth(), st(&mut r.e).players[ME].combo.window_left);
        for _ in 0..4 {
            r.tick(Input::default());
        }
        let held = (r.depth(), st(&mut r.e).players[ME].combo.window_left);
        r.tick(Input::default());
        (first, held, r.depth(), r.steps.len())
    };
    let ((d0, w0), (d1, w1), end_depth, _) = run(&beat_setup());
    assert_eq!((d0, w0), (2, 3), "held at the press");
    assert_eq!((d1, w1), (2, 3), "held until the beat");
    assert_eq!(end_depth, 3, "the press continues the combo");
    let none = setup_of(vec![]);
    let ((plain_depth, plain_window), (_, _), _, _) = run(&none);
    assert_eq!(
        plain_depth, 3,
        "without the beat the same press is taken at once"
    );
    assert_eq!(plain_window, 0, "and the window is not held");
}

/// B5: auto's press waits as a buffered press does and keeps the combo while it waits.
#[test]
fn auto_snaps_as_a_buffered_press_does() {
    let mut r = rig(&beat_setup(), 1);
    r.idle(200);
    r.reset_combo();
    let target = r.foes[0];
    let auto = Input {
        auto: true,
        ..Input::default()
    };
    let mut starts = Vec::new();
    for _ in 0..300 {
        let ph = (st(&mut r.e).tick + 1 + PERIOD * 4 - st(&mut r.e).players[ME].combat.beat_anchor)
            % PERIOD;
        st(&mut r.e).players[ME].target = Some(target);
        let before = r.steps.len();
        r.tick(auto);
        if r.steps.len() > before {
            starts.push(ph);
        }
    }
    assert!(starts.len() >= 3, "auto played {} steps", starts.len());
    for ph in starts {
        assert!(
            !(PERIOD - 6..PERIOD).contains(&ph),
            "an auto step began in the snap at phase {ph}"
        );
    }
}

/// B6: over a long run of presses no step starts in the snap, and the clamped grants never panic.
#[test]
fn no_step_starts_in_the_snap_and_none_is_lost() {
    for (period, window, snap) in [(PERIOD, 4, 6), (3, 1, 1), (31, 15, 15)] {
        let setup = setup_of(vec![beat_kind(period, window, snap, 20)]);
        let mut r = rig(&setup, 1);
        r.idle(100);
        let limit = (period - 1) / 2;
        let (window, snap) = (window.min(limit), snap.min(limit));
        let mut on = 0;
        let mut total = 0;
        for k in 0..240 {
            let ph = (st(&mut r.e).tick + 1 + period * 4
                - st(&mut r.e).players[ME].combat.beat_anchor)
                % period;
            let before = r.steps.len();
            r.tick(if k % 2 == 0 {
                press(false)
            } else {
                Input::default()
            });
            if r.steps.len() > before {
                total += 1;
                if ph <= window {
                    on += 1;
                }
                assert!(
                    snap == 0 || ph < period - snap,
                    "period {period}: a step began at phase {ph}"
                );
            }
        }
        assert!(total > 2, "period {period}: {total} steps");
        assert!(on > 0, "period {period}: no step on the beat in {total}");
    }
}

/// B7: each player has an anchor.
#[test]
fn each_player_has_an_anchor() {
    let mut r = rig_party(&beat_setup(), 1, 2);
    r.idle(200);
    r.reset_combo();
    let next = st(&mut r.e).tick + 1;
    {
        let s = st(&mut r.e);
        s.players[slot(0)].combat.beat_anchor = next % PERIOD;
        s.players[slot(1)].combat.beat_anchor = (next + PERIOD - 11) % PERIOD;
        // Player 1's combo is at its root too.
    }
    r.tick_who(&[0, 1], press(false));
    let flags = |r: &mut Rig, i: u8| st(&mut r.e).players[slot(i)].combat.step_flags;
    assert_eq!(flags(&mut r, 0) & STEP_FLAG_ON_BEAT, STEP_FLAG_ON_BEAT);
    assert_eq!(flags(&mut r, 1) & STEP_FLAG_ON_BEAT, 0);
    assert_eq!(
        st(&mut r.e).players[slot(1)].combat.beat_anchor,
        (next + PERIOD - 11) % PERIOD,
        "one player's step moves no anchor"
    );
}

/// B8: the anchor and the count move at a style pick and at a stand from a down, and only in a run
/// that names a beat.
#[test]
fn the_anchor_moves_at_a_pick_and_a_stand() {
    // A pick.
    let content = beat_setup().content();
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&run, &content, 1).expect("a run");
    crate::sim::levels_tests::reach(&mut e, 10);
    for _ in 0..100 {
        e.step(&[Input::default(); 3]);
    }
    st(&mut e).players[ME].combat.accent_count = 3;
    let tick = st(&mut e).tick;
    crate::sim::levels_tests::tree_pick(&mut e, 0).expect("a style point");
    let c = &st(&mut e).players[ME].combat;
    assert_eq!((c.beat_anchor, c.accent_count), (tick, 0), "the pick tick");

    // A run naming no beat writes neither.
    let none = setup_of(vec![]).content();
    let mut e = Engine::start_party_with(&run, &none, 1).expect("a run");
    crate::sim::levels_tests::reach(&mut e, 10);
    for _ in 0..100 {
        e.step(&[Input::default(); 3]);
    }
    st(&mut e).players[ME].combat.accent_count = 3;
    crate::sim::levels_tests::tree_pick(&mut e, 0).expect("a style point");
    let c = &st(&mut e).players[ME].combat;
    assert_eq!((c.beat_anchor, c.accent_count), (0, 3), "no beat, no write");

    // A down and a stand: the anchor follows each tick the player is not up, the count clears.
    let mut r = rig_party(&beat_setup(), 0, 2);
    r.idle(10);
    st(&mut r.e).players[slot(0)].combat.accent_count = 3;
    st(&mut r.e).players[slot(0)].hp = 0;
    r.tick(Input::default());
    let mut downed = 0;
    for _ in 0..200 {
        let held = Input {
            interact: true,
            ..Input::default()
        };
        r.tick_all([Input::default(), held, Input::default()]);
        if st(&mut r.e).players[slot(0)].is_up() {
            break;
        }
        downed += 1;
        let s = st(&mut r.e);
        assert_eq!(s.players[slot(0)].combat.beat_anchor, s.tick, "restamped");
        assert_eq!(s.players[slot(0)].combat.accent_count, 0);
    }
    assert!(downed > 100, "the player was down {downed} ticks");
    let s = st(&mut r.e);
    assert_eq!(
        s.tick - s.players[slot(0)].combat.beat_anchor,
        1,
        "the first up tick reads phase 1"
    );
}

/// B9: the full-gauge attack is a step: on the beat it is stamped, counted once and hits harder.
#[test]
fn the_full_gauge_attack_is_a_step_on_or_off_the_beat() {
    let kinds = vec![
        super::recorder_kinds_tests::fed_gauge(),
        beat_kind(PERIOD, 4, 6, 20),
        accent_kind(4, 60, 100, vec![]),
    ];
    let go = |phase: u32| {
        let mut r = rig(&setup_of(kinds.clone()), 1);
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        let from = r.press_at(PERIOD, phase, true);
        let (flags, count) = (r.flags_now(), r.accent_count());
        let damage = r.damages_after(from, 30);
        (flags, count, damage)
    };
    let (flags, count, on) = go(2);
    assert_eq!(flags & STEP_FLAG_ON_BEAT, STEP_FLAG_ON_BEAT);
    assert_eq!(count, 1, "counted once");
    let (flags, count, off) = go(12);
    assert_eq!(flags & STEP_FLAG_ON_BEAT, 0);
    assert_eq!(count, 0);
    assert!(!off.is_empty());
    assert_eq!(on[0], off[0] * 120 / 100, "the slam carries on_beat_pct");
}

/// B10: with `on_beat_only` the stacks come only from on-beat steps.
#[test]
fn on_beat_only_gives_a_stack_only_for_an_on_beat_step() {
    let play = |only: bool| {
        let kinds = vec![beat_kind(PERIOD, 4, 6, 20), tempo_kind(only)];
        let mut r = rig(&setup_of(kinds), 1);
        r.idle(200);
        for phase in [0, 12, 0] {
            r.press_at(PERIOD, phase, false);
            r.idle(2);
        }
        r.idle(60);
        r.tempo_raised()
    };
    assert_eq!(play(true), 2);
    assert_eq!(play(false), 3);
}

/// B11: every `every`-th on-beat step is an accent; the count rides across combos and hits taken.
#[test]
fn the_accent_counts_on_beat_steps() {
    let kinds = vec![beat_kind(PERIOD, 4, 6, 20), accent_kind(4, 60, 100, vec![])];
    let mut r = rig(&setup_of(kinds), 1);
    r.idle(200);
    let mut seen = Vec::new();
    for (phase, hit) in [(0, false), (0, false), (12, false), (0, true), (0, false)] {
        r.press_at(PERIOD, phase, false);
        seen.push((r.flags_now() & STEP_FLAG_ACCENT != 0, r.accent_count()));
        r.idle(1);
        if hit {
            super::recorder_kinds_tests::take_a_hit(&mut r);
            r.reset_combo();
        }
    }
    assert_eq!(
        seen,
        [(false, 1), (false, 2), (false, 2), (false, 3), (true, 0)]
    );
    // A hand-built count at the cap with `every` 2 is an accent at once and restarts.
    let kinds = vec![beat_kind(PERIOD, 4, 6, 20), accent_kind(2, 60, 100, vec![])];
    let mut r = rig(&setup_of(kinds), 1);
    r.idle(200);
    st(&mut r.e).players[ME].combat.accent_count = 8;
    r.press_at(PERIOD, 0, false);
    assert_eq!(r.flags_now() & STEP_FLAG_ACCENT, STEP_FLAG_ACCENT);
    assert_eq!(r.accent_count(), 0);
}

/// The farthest foe distance (px) a lone A pressed on the beat still hits, with `count` on-beat
/// steps counted already.
fn reach_of(kinds: &[Value], count: u8) -> i32 {
    let mut best = 0;
    for along in (10..260).step_by(2) {
        let mut r = rig(&setup_of(kinds.to_vec()), 1);
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.accent_count = count;
        r.at = vec![along];
        let from = r.press_at(PERIOD, 0, false);
        if !r.damages_after(from, 40).is_empty() {
            best = along;
        }
    }
    best
}

/// B12: the accent's box starts wider and its fill is larger by `stagger_pct`.
#[test]
fn the_accent_widens_the_box_and_enlarges_the_fill() {
    let kinds = [beat_kind(PERIOD, 4, 6, 20), accent_kind(4, 60, 100, vec![])];
    let plain = reach_of(&kinds, 0);
    let accent = reach_of(&kinds, 3);
    assert!(plain > 0, "the plain step reaches a foe");
    assert!(accent > plain + 10, "accent reach {accent}, plain {plain}");

    let fill = |kinds: Vec<Value>, count: u8| {
        let mut r = boss_rig(&setup_of(kinds), 24, 0, 0, 0);
        // A smash hit fills the boss's gauge by 20 (the rig's own arming leaves it 0).
        {
            let Run::V2 { world, .. } = r.e.run_mut() else {
                panic!("the live rules");
            };
            std::sync::Arc::make_mut(world).tuning.stagger_smash = 20;
        }
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.accent_count = count;
        r.press_at(PERIOD, 0, true);
        r.idle(40);
        boss_gauge(&mut r)
    };
    let base = fill(vec![beat_kind(PERIOD, 4, 6, 20)], 0);
    assert!(base > 0, "the plain step fills the gauge");
    let kinds = |stagger: u32| {
        vec![
            beat_kind(PERIOD, 4, 6, 20),
            accent_kind(4, 60, stagger, vec![]),
        ]
    };
    assert_eq!(
        fill(kinds(100), 0),
        base,
        "an on-beat step that is no accent"
    );
    assert_eq!(fill(kinds(100), 3), base * 2, "double at 100");
    assert_eq!(fill(kinds(50), 3), base * 150 / 100, "one and a half at 50");
}

/// B13: the spin is folded and read: a world whose accent names it plays as one that does not,
/// plus the ring's own `Hit` events (strike hits, as the rig's swing is a slash) and the state they
/// leave; the exact numbers are `spin_tests`'.
#[test]
fn the_spin_is_folded_and_adds_only_the_rings_hits() {
    let play = |effects: Vec<Value>| {
        let kinds = vec![
            beat_kind(PERIOD, 4, 6, 20),
            accent_kind(2, 60, 100, effects),
        ];
        let mut r = rig(&setup_of(kinds), 2);
        r.idle(200);
        for _ in 0..4 {
            r.press_at(PERIOD, 0, false);
            r.idle(2);
        }
        r.idle(60);
        let accents = r
            .flags
            .iter()
            .filter(|f| *f & STEP_FLAG_ACCENT != 0)
            .count();
        let spin = {
            let Run::V2 { world, state } = r.e.run_mut() else {
                panic!("the live rules");
            };
            world.accent_of(state, ME).map(|a| a.spin.is_some())
        };
        (
            r.log,
            r.e.state_hash(),
            format!("{:?}", st(&mut r.e).rng),
            accents,
            spin,
        )
    };
    let (log, hash, rng, accents, spin) = play(vec![spin_effect()]);
    let (plain_log, plain_hash, plain_rng, plain_accents, plain_spin) = play(vec![]);
    assert!(accents > 0 && plain_accents == accents, "accent steps ran");
    assert_eq!((spin, plain_spin), (Some(true), Some(false)));
    let ring_hit = |e: &(u32, DomainEvent)| {
        matches!(
            &e.1,
            DomainEvent::Hit {
                damage_type: Some(crate::attack::DamageType::Strike),
                ..
            }
        )
    };
    let rings = log.iter().filter(|e| ring_hit(e)).count();
    assert!(rings > 0, "the ring ran");
    assert!(!plain_log.iter().any(ring_hit));
    let without: Vec<_> = log.iter().filter(|e| !ring_hit(e)).cloned().collect();
    assert_eq!(without, plain_log, "nothing but the ring's hits differs");
    assert_ne!(hash, plain_hash);
    assert_eq!(rng, plain_rng, "no draw");
}

/// B14: a savepoint on a counted on-beat step restores to a copy that hashes alike.
#[test]
fn a_savepoint_on_the_beat_restores_the_same_run() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
    let setup = setup_of(vec![
        beat_kind(PERIOD, 4, 6, 20),
        accent_kind(2, 60, 100, vec![]),
    ]);
    let mut r = rig(&setup, 1);
    r.idle(200);
    for _ in 0..3 {
        r.press_at(PERIOD, 0, false);
        r.idle(1);
    }
    let c = st(&mut r.e).players[ME].combat;
    assert!(
        c.beat_anchor > 0 && c.accent_count > 0,
        "a live count and anchor"
    );
    assert!(c.step_flags & (STEP_FLAG_ON_BEAT | STEP_FLAG_ACCENT) != 0);
    let mut b = restored_rig(&r, &setup);
    let d = st(&mut b.e).players[ME].combat;
    assert_eq!(
        (c.beat_anchor, c.accent_count, c.step_flags),
        (d.beat_anchor, d.accent_count, d.step_flags)
    );
    assert_eq!(r.e.state_hash(), b.e.state_hash());
    for tick in 0..40 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

/// B15: a world that names none of the three has no flag and plays its steps without a bit.
#[test]
fn a_run_naming_none_has_no_beat_and_sets_no_bit() {
    let mut r = rig(&setup_of(vec![]), 1);
    {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(!world.has_beat && !world.has_accent);
    }
    r.idle(100);
    r.walk("AAB", 60);
    assert!(
        r.flags
            .iter()
            .all(|f| f & (STEP_FLAG_ON_BEAT | STEP_FLAG_ACCENT) == 0)
    );
    let c = &st(&mut r.e).players[ME].combat;
    assert_eq!((c.beat_anchor, c.accent_count), (0, 0));
}

/// B16: the beat world differs where it must: equal up to the first on-beat step, different
/// after it.
#[test]
fn the_beat_world_differs_exactly_at_the_on_beat_steps() {
    let run = |setup: &Setup| {
        let mut r = rig(setup, 1);
        r.idle(200);
        let mut hashes = Vec::new();
        let mut damages = Vec::new();
        for phase in [12, 0] {
            let from = r.lone_at(PERIOD, phase, false);
            damages.push(r.damages_after(from, 60)[0]);
            hashes.push(r.e.state_hash());
        }
        (hashes, damages)
    };
    // The anchor is placed by the test in both worlds, so only the rule differs.
    let (with_hashes, with_damage) = run(&beat_setup());
    let (none_hashes, none_damage) = run(&setup_of(vec![]));
    assert_eq!(with_damage[0], none_damage[0], "an off-beat step is plain");
    assert_eq!(
        with_hashes[0], none_hashes[0],
        "equal up to the first on-beat step"
    );
    assert_eq!(
        with_damage[1],
        none_damage[1] * 120 / 100,
        "the on-beat step"
    );
    assert_ne!(with_hashes[1], none_hashes[1]);
}

// ---- Review additions: holds and charges, exact reach, composition, picks, every slam hit ----

/// The flags after the press tick and the damages of every non-repeat hit of a press of A held
/// `ticks` ticks at `phase`, then released.
fn shaped_a(setup: &Setup, phase: u32, ticks: u32) -> (u16, Vec<u32>) {
    let mut r = rig(setup, 1);
    r.idle(200);
    r.reset_combo();
    r.align_for(PERIOD, phase);
    let from = r.log.len();
    r.tick(press(false));
    let flags = r.flags_now();
    for _ in 1..ticks {
        r.tick(press(false));
    }
    let damages = r.damages_after(from, 120);
    (flags, damages)
}

/// Confirmed reading (5): a hold's loop hits and its release, and a charged release, carry the
/// step's bit and the on-beat damage; off the beat they are plain.
#[test]
fn a_hold_and_a_charged_release_carry_the_step_bit() {
    for (key, value, ticks) in [("hold", hold_of(), 20), ("charge", charge_of(), 14)] {
        let setup = setup_of(vec![beat_kind(PERIOD, 4, 6, 20)]).with("A", key, value);
        let (on_flags, on) = shaped_a(&setup, 0, ticks);
        let (off_flags, off) = shaped_a(&setup, 12, ticks);
        assert_eq!(on_flags & STEP_FLAG_ON_BEAT, STEP_FLAG_ON_BEAT, "{key}");
        assert_eq!(off_flags & STEP_FLAG_ON_BEAT, 0, "{key}");
        assert!(!off.is_empty(), "{key}: no hit");
        if key == "hold" {
            assert!(off.len() >= 2, "{key}: the loop and the release: {off:?}");
        }
        assert_eq!(on.len(), off.len(), "{key}: the same hits");
        for (i, (a, b)) in on.iter().zip(&off).enumerate() {
            assert_eq!(
                *a,
                b * 120 / 100,
                "{key}: hit {i} of {on:?} against {off:?}"
            );
        }
    }
}

/// The farthest foe distance (px, one px steps) a lone A pressed on the beat hits.
fn exact_reach(kinds: &[Value], count: u8) -> i32 {
    let mut best = 0;
    for along in 20..160 {
        let mut r = rig(&setup_of(kinds.to_vec()), 1);
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.accent_count = count;
        r.at = vec![along];
        let from = r.press_at(PERIOD, 0, false);
        if !r.damages_after(from, 40).is_empty() {
            best = along;
        }
    }
    best
}

/// B12, exact: a box `range_pct` 60 wider reaches 77 px where the plain slash reaches 54 (the
/// slash preset's circle is widened by 60%; the foe's own size and the offset keep the rest).
#[test]
fn the_accent_reach_is_exact() {
    let kinds = [beat_kind(PERIOD, 4, 6, 20), accent_kind(4, 60, 100, vec![])];
    let (plain, accent) = (exact_reach(&kinds, 0), exact_reach(&kinds, 3));
    assert_eq!((plain, accent), (54, 77));
}

/// B12, composition: the accent's factor comes after the counter's and before the breaker's, each
/// truncated: 20 -> 26 (133%) -> 39 (150%) -> 51 (133%), where one truncation at the end gives 53.
#[test]
fn the_accent_fill_composes_after_the_counter_and_before_the_breaker() {
    let counter = json!({ "type": "counter_bonus", "window_ticks": 30,
        "effects": [{ "type": "stagger_pct", "pct": 133 }] });
    let breaker = json!({ "type": "breaker", "effects": [{ "type": "stagger_pct", "pct": 133 }] });
    let fill = |kinds: Vec<Value>, taken: bool| {
        let mut r = boss_rig(&setup_of(kinds), 24, 0, 0, 0);
        {
            let Run::V2 { world, .. } = r.e.run_mut() else {
                panic!("the live rules");
            };
            std::sync::Arc::make_mut(world).tuning.stagger_smash = 20;
        }
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.accent_count = 3;
        r.press_at(PERIOD, 0, true);
        if taken {
            // The mark of a taken counter, set as the step starts (its hits land after).
            st(&mut r.e).players[ME].combat.counter_bonus_step = 1;
        }
        r.idle(40);
        boss_gauge(&mut r)
    };
    let beat = beat_kind(PERIOD, 4, 6, 20);
    let accent = accent_kind(4, 60, 50, vec![]);
    assert_eq!(fill(vec![beat.clone(), accent.clone()], false), 30);
    let all = vec![beat, accent, counter, breaker];
    assert_eq!(
        fill(all.clone(), true),
        51,
        "counter, then accent, then breaker"
    );
    assert_eq!(
        fill(all, false),
        20 * 150 / 100 * 133 / 100,
        "accent then breaker: 39"
    );
}

/// B8: under `try_styles` the same style picked again keeps the anchor and the count; another
/// style starts them over.
#[test]
fn a_pick_of_the_same_style_keeps_the_beat_and_another_resets_it() {
    use crate::input::EquipAction;
    let pick = |option: u32| {
        let mut r = rig(&beat_setup(), 0);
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
        state.players[ME].combat.beat_anchor = 7;
        state.players[ME].combat.accent_count = 3;
        r.idle(5);
        let tick = st(&mut r.e).tick;
        r.e.act(ME, EquipAction::TreePick { option })
            .expect("a pick");
        let c = st(&mut r.e).players[ME].combat;
        (c.beat_anchor, c.accent_count, tick)
    };
    assert_eq!(pick(0), (7, 3, pick(0).2), "the same style again");
    let (anchor, count, tick) = pick(1);
    assert_eq!((anchor, count), (tick, 0), "another style");
}

/// B10: a smash adds no stack, on the beat or off it.
#[test]
fn a_smash_adds_no_stack_with_on_beat_only() {
    for phase in [0, 12] {
        let kinds = vec![beat_kind(PERIOD, 4, 6, 20), tempo_kind(true)];
        let mut r = rig(&setup_of(kinds), 1);
        r.idle(200);
        r.press_at(PERIOD, phase, true);
        r.idle(120);
        assert_eq!(r.tempo_raised(), 0, "phase {phase}");
    }
}

/// B9: every hit of the full-gauge slam carries the on-beat percent.
#[test]
fn every_hit_of_the_full_gauge_slam_carries_the_on_beat_percent() {
    let kinds = vec![
        super::recorder_kinds_tests::fed_gauge(),
        beat_kind(PERIOD, 4, 6, 20),
    ];
    let go = |phase: u32| {
        let mut r = rig(&setup_of(kinds.clone()), 3);
        r.idle(200);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        let from = r.press_at(PERIOD, phase, true);
        r.damages_after(from, 30)
    };
    let (on, off) = (go(2), go(12));
    assert_eq!(on.len(), 3, "three foes in the slam: {on:?}");
    assert_eq!(on.len(), off.len());
    for (i, (a, b)) in on.iter().zip(&off).enumerate() {
        assert_eq!(*a, b * 120 / 100, "hit {i}");
    }
}

/// B5: the combo's depth is kept while auto's press waits inside the snap.
#[test]
fn auto_keeps_the_depth_across_the_snap() {
    // The Sword's steps run 1.5 times as long, so the beat does too (45 ticks, a 9-tick snap):
    // the 26-tick A ends inside the snap as the 17-tick A did in the 30-tick beat.
    let period = PERIOD * 3 / 2;
    let snap = 9;
    let setup = Setup::new(vec![beat_kind(period, 6, snap, 20)])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&setup, 1);
    r.idle(200);
    r.reset_combo();
    let target = r.foes[0];
    let auto = Input {
        auto: true,
        ..Input::default()
    };
    let mut held_ticks = 0;
    let mut last = 0;
    for _ in 0..400 {
        let ph = (st(&mut r.e).tick + 1 + period * 4 - st(&mut r.e).players[ME].combat.beat_anchor)
            % period;
        st(&mut r.e).players[ME].target = Some(target);
        let depth_before = r.depth();
        let busy = r.combo_busy();
        r.tick(auto);
        if (period - snap..period).contains(&ph) && !busy && depth_before > 0 {
            // A held, idle combo keeps its depth and its window through the snap.
            held_ticks += 1;
            assert!(r.depth() >= depth_before, "depth lost at phase {ph}");
        }
        last = last.max(r.depth());
    }
    assert!(held_ticks > 0, "an auto step waited in the snap");
    assert!(last >= 2, "the combo went deeper than one step");
}
