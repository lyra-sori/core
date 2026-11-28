//! A steady tick neither allocates nor frees (T1b): the per-tick buffers are reused and the
//! per-enemy lists are inline. An allocator call inside a measured tick would make a bench's
//! instruction count depend on the heap's layout, so both are counted. The counting allocator is
//! installed in `integration.rs` (a global allocator must be in the crate root); its counters are
//! per thread, so parallel tests do not disturb each other.

#![expect(unsafe_code, reason = "the counting allocator forwards to System")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use stella_rain_core::version::Versions;

use crate::common::run_steps::{self, RunSteps, Step};
use stella_rain_core::engine::Engine;
use stella_rain_core::input::Input;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::RunReplay;

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
    static REALLOCS: Cell<u64> = const { Cell::new(0) };
    static FREES: Cell<u64> = const { Cell::new(0) };
    static LIVE: Cell<i64> = const { Cell::new(0) };
    static PEAK: Cell<i64> = const { Cell::new(0) };
}

/// The system allocator, counting the allocations, the frees and the bytes held by the current
/// thread.
pub struct Counting;

#[expect(
    clippy::cast_possible_wrap,
    reason = "a Layout size is at most isize::MAX"
)]
fn grew(bytes: usize) {
    COUNT.with(|c| c.set(c.get() + 1));
    let live = LIVE.with(|l| {
        l.set(l.get() + bytes as i64);
        l.get()
    });
    PEAK.with(|p| p.set(p.get().max(live)));
}

// SAFETY: every call is forwarded to `System` unchanged; the counters are const-initialised
// thread locals without destructors, so touching them never allocates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grew(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        grew(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    #[expect(
        clippy::cast_possible_wrap,
        reason = "a Layout size is at most isize::MAX"
    )]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        FREES.with(|f| f.set(f.get() + 1));
        LIVE.with(|l| l.set(l.get() - layout.size() as i64));
        unsafe { System.dealloc(ptr, layout) }
    }
    #[expect(
        clippy::cast_possible_wrap,
        reason = "a Layout size is at most isize::MAX"
    )]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // A realloc is an allocation for the count (and is counted on its own too); the bytes
        // change by the difference.
        COUNT.with(|c| c.set(c.get() + 1));
        REALLOCS.with(|r| r.set(r.get() + 1));
        let live = LIVE.with(|l| {
            l.set(l.get() + new_size as i64 - layout.size() as i64);
            l.get()
        });
        PEAK.with(|p| p.set(p.get().max(live)));
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// The allocations this thread has made so far.
fn allocations() -> u64 {
    COUNT.with(Cell::get)
}

/// The frees this thread has made so far (`realloc` counts as one allocation, not a free).
fn frees() -> u64 {
    FREES.with(Cell::get)
}

/// The allocations and the frees `f` makes.
fn counted<R>(f: impl FnOnce() -> R) -> (u64, u64) {
    let (allocs, freed) = (allocations(), frees());
    let result = f();
    let counts = (allocations() - allocs, frees() - freed);
    // Dropped after the counts are read: whatever `f` returns is not part of the measured tick.
    drop(result);
    counts
}

/// What a measured step called in the allocator: `allocs` counts `alloc` and `alloc_zeroed`,
/// `reallocs` counts `realloc`, `frees` counts `dealloc`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) struct Allocs {
    allocs: u64,
    reallocs: u64,
    frees: u64,
}

/// The `alloc` calls, the `realloc` calls and the frees `f` makes.
pub(crate) fn counted3<R>(f: impl FnOnce() -> R) -> Allocs {
    let (total, reallocs, freed) = (allocations(), REALLOCS.with(Cell::get), frees());
    let result = f();
    let counts = Allocs {
        allocs: allocations() - total - (REALLOCS.with(Cell::get) - reallocs),
        reallocs: REALLOCS.with(Cell::get) - reallocs,
        frees: frees() - freed,
    };
    drop(result);
    counts
}

/// The ticks that allocated or freed, as `(tick, allocs, frees)`.
fn nonzero(per_tick: &[(u64, u64)], first: u32) -> Vec<(u32, u64, u64)> {
    per_tick
        .iter()
        .enumerate()
        .filter(|(_, (a, f))| *a > 0 || *f > 0)
        .map(|(i, (a, f))| (first + u32::try_from(i).unwrap(), *a, *f))
        .collect()
}

use crate::common;
use stella_rain_core::bench_fixtures::{self, Case, time_limit_case};

/// The steady window: the horde of the benchmark's case is at its cap of 260 from tick 76 on
/// (`WARMUP_TICKS`), no wave is left to spawn, and the main character taps its weapon every other
/// tick, so combo steps, hit boxes, pushes and orbs all run. Enemy attacks and the boss's
/// start in it too; none of them may allocate. 60 ticks, a second.
const STEADY_TICKS: u32 = 60;

#[test]
fn a_steady_tick_allocates_and_frees_nothing() {
    let mut engine = time_limit_case::warmed_up();
    // One more second of warm-up: the per-tick buffers keep their high-water capacity, and with
    // the per-purpose streams (R1) the busiest tick so far (many rules firing at once, tick
    // 2,004) is the first to grow one, so it now falls in the warm-up.
    let from = time_limit_case::WARMUP_TICKS + 1;
    for tick in from..from + STEADY_TICKS {
        engine.step(&[
            time_limit_case::input(tick),
            Default::default(),
            Default::default(),
        ]);
    }
    let from = from + STEADY_TICKS;
    let mut per_tick = Vec::with_capacity(STEADY_TICKS as usize);
    for tick in from..from + STEADY_TICKS {
        per_tick.push(counted(|| {
            engine.step(&[
                time_limit_case::input(tick),
                Default::default(),
                Default::default(),
            ])
        }));
    }
    let at = nonzero(&per_tick, from);
    assert!(
        at.is_empty(),
        "allocations and frees in {STEADY_TICKS} steady ticks, (tick, allocs, frees): {at:?}"
    );
}

/// The tick the bench counts (`benches/time_limit_tick.rs`), built by the bench's own fixture:
/// it must not call the allocator, or its instruction count depends on the heap's layout.
#[test]
fn the_bench_tick_allocates_and_frees_nothing() {
    let Case { mut engine, input } = bench_fixtures::time_limit_tick();
    let (allocs, freed) = counted(|| engine.step(&[input, Default::default(), Default::default()]));
    assert_eq!(
        (allocs, freed),
        (0, 0),
        "the bench's measured tick: (allocs, frees)"
    );
}

const fn pin(allocs: u64, reallocs: u64, frees: u64) -> Allocs {
    Allocs {
        allocs,
        reallocs,
        frees,
    }
}

/// The allocator calls of the one tick, or for `worst_minute` the 3,600 ticks of the minute, each
/// bench measures (`benches/`), by case. These pin today's steady-state allocations at the caps;
/// T1b drives them to 0. A count that falls is re-pinned lower in the same PR; a count that rises is a regression to fix, never a re-pin
/// without the PR saying why. DIR1 (the cases at the cap of 260): `worst_tick` 1506 -> 786
/// allocs; `worst_minute_peak` 3, 3, 3 -> 3, 2, 4, where the extra free drops an event with a
/// string that the earlier tick made (the run differs; no buffer grows). SPAWN-CORNER: the peak tick
/// moved to 10_800 and was `worst_minute_peak` 0, 0, 1: the one free was the 5-byte `ContentId`
/// (`golem`) of the earlier tick's `EliteSpawned`, dropped by `events.clear()`. EVENT-ARC: a
/// `ContentId` is an `Arc<str>` cloned from its definition, so the free is gone and it is 0, 0, 0. `worst_tick` 786 -> 3 allocs, the frees unchanged: its
/// allocations were the `ContentId` strings of the entities' assets and statuses, now shared.
/// `worst_minute` covers the whole minute, with its wave spawns and death bursts. PICKUP-64: stars are taken from 64 px, so the player holds a type bonus
/// and meets more defeats in the minute; that took it to 1,570 allocs (the boxed type bonus of
/// each launch, and two `Vec`s per defeat and per aim assist's targets), and the three are in
/// `Scratch` or inline now: 427 allocs, 2 reallocs, 426 frees -> 13, 0, 8 (the expertise offers'
/// `Vec`s, a hooked orb's hook and path, the boss's and a shrine's entity), and `worst_tick`
/// 3 -> 1 (aim assist's two), then 1 -> 0 with `worst_tick_combat` (the swing sort works in place, so no scratch buffer for the crowd's swings). `worst_minute_peak` stays 0, 0, 0 on its new tick. A hooked orb
/// keeps its hook and path inline and firing it builds no list, so `worst_minute` was 9, 0, 8. It
/// runs in equipment mode now (no offer, no expertise offer's `Vec`s, no orb): 3, 0, 2.
/// The cases are built by `bench_fixtures`, outside the count.
pub(crate) const BENCH_TICK_ALLOCS: [(&str, Allocs); 8] = [
    ("worst_tick", pin(0, 0, 0)),
    ("hit_tick", pin(0, 0, 0)),
    ("hit_tick_spread", pin(0, 0, 0)),
    ("time_limit_tick", pin(0, 0, 0)),
    ("worst_minute", pin(3, 0, 2)),
    ("worst_minute_peak", pin(0, 0, 0)),
    ("worst_tick_combat", pin(0, 0, 0)),
    ("worst_tick_areas", pin(0, 0, 0)),
];

/// The allocator calls of the two party benches (`benches/worst_tick_3p.rs`, `benches/rollback.rs`),
/// by case: today's counts. The three-player tick allocates nothing, as the solo one does; the
/// rollback is the clone's allocations alone (its 8 ticks add none). A clone shares the engine's world and
/// content behind `Arc`s and copies only the state: `rollback` fell 1744 -> 368 allocs and
/// `rollback_equip` 1859 -> 483 (reallocs and frees unchanged); the level-offer fields leaving the
/// gauge and progress took 4 more off each, to 364 and 479; `State.kinds` and `State.runes`
/// behind `Arc` took 7 more off each, to 357 and 472; the star-offer fields leaving `Offers` (the
/// `due`, `taken` and `banished` lists) took 11 more off each, to 346 and 461. The rule of `BENCH_TICK_ALLOCS`
/// holds: a count that falls is re-pinned lower, one that rises is a regression. A separate const
/// so that `tests/bench_region.rs` keeps zipping the six solo cases. `worst_tick_3p` 2 -> 1: the
/// swing sort works in place, so its crowd tick lost the sort's buffer; then 1 -> 0:
/// `tick_down_and_revive` walks the slots from a copy of the presence mask and builds no list, which
/// also took 8 allocs and 8 frees (one list per played tick) off each rollback: `rollback` 345 -> 337
/// (frees 8 -> 0), `rollback_equip` 459 -> 451 (frees 119 -> 111), `rollback_combat_3p` 351 -> 343 (frees 8 -> 0).
/// Then up, once, on the maintainer's word: the bundled rules name `sweep_min_enemies`, so a rollback's clone copies each
/// player's non-empty swing record (a clone allocates its copy; the rolled-back ticks add one realloc to it): `rollback` 337 -> 340
/// (reallocs 14 -> 15), `rollback_equip` 451 -> 454, `rollback_combat` 331 -> 332, `rollback_combat_3p` 343 -> 346. The record is state the
/// run holds, not tick cost: every steady tick stays at 0.
/// Then up by one each, once: the run's `status_bursts` queue reserves its buffer at load, so a build and a clone allocate it: `rollback` 340 -> 341,
/// `rollback_equip` 454 -> 455, `rollback_combat` 332 -> 333, `rollback_combat_3p` 346 -> 347; no steady tick or bench tick moves.
/// Then with the Sword's steps 1.5 times as long (the bench cases' peak ticks moved, so the saved engines hold other
/// enemies and zones): `rollback` 341/15 -> 342/17 (allocs/reallocs), `rollback_equip` reallocs 23 -> 24,
/// `rollback_combat_3p` reallocs 11 -> 10; no steady tick or bench tick moves.
/// Then a clone keeps its source's event capacity, so the first replayed tick no longer grows the 133 KB event list: `rollback`
/// reallocs 17 -> 16, `rollback_equip` 24 -> 23, `rollback_combat` 11 -> 10 (`rollback_combat_3p` stays at 10: its saved engine already held room for the first tick).
/// `worst_tick_status`, `status_save_full` and `status_resave_full` (`benches/worst_tick_status.rs`) are new
/// rows. The tick is (0, 0, 0): a tick with the stores and the queue full leaves the buffers alone.
/// `status_save_full` is one `Engine::clone` into an empty ring, 345 allocs and 8 reallocs; the queue
/// is one of the allocs (`Vec::clone` allocates exactly its 500 x 28 = 14,000 B). `status_resave_full` is
/// (0, 0, 0): a reused slot keeps every buffer, the queue's included.
pub(crate) const PARTY_BENCH_ALLOCS: [(&str, Allocs); 8] = [
    ("worst_tick_3p", pin(0, 0, 0)),
    ("rollback", pin(342, 16, 0)),
    ("rollback_equip", pin(455, 23, 111)),
    ("rollback_combat", pin(333, 10, 0)),
    ("rollback_combat_3p", pin(347, 10, 0)),
    ("worst_tick_status", pin(0, 0, 0)),
    ("status_save_full", pin(345, 8, 0)),
    ("status_resave_full", pin(0, 0, 0)),
];

fn party_pinned(case: &str) -> Allocs {
    PARTY_BENCH_ALLOCS
        .iter()
        .find(|(name, _)| *name == case)
        .unwrap()
        .1
}

#[test]
fn the_party_worst_tick_allocates_as_pinned() {
    let case = bench_fixtures::party_case::worst_tick_3p();
    let mut out = None;
    let counts = counted3(|| out = Some(bench_fixtures::party_case::tick(case)));
    std::mem::forget(out);
    assert_eq!(
        counts,
        party_pinned("worst_tick_3p"),
        "worst_tick_3p: (allocs, reallocs, frees)"
    );
}

#[test]
fn the_status_worst_tick_allocates_as_pinned() {
    let case = bench_fixtures::worst_tick_status();
    let mut out = None;
    let counts = counted3(|| out = Some(bench_fixtures::party_case::tick(case)));
    std::mem::forget(out);
    assert_eq!(
        counts,
        party_pinned("worst_tick_status"),
        "worst_tick_status: (allocs, reallocs, frees)"
    );
}

/// One save of the full-store engine into an empty ring (a first fill: `Engine::clone`).
#[test]
fn a_first_fill_of_the_full_store_allocates_as_pinned() {
    use stella_rain_net::save::{CloneRing, Save};
    let engine = bench_fixtures::status_case::warmed_up_full();
    let mut ring = CloneRing::new(5);
    let counts = counted3(|| ring.save(engine.tick(), &engine));
    std::mem::forget((ring, engine));
    assert_eq!(
        counts,
        party_pinned("status_save_full"),
        "status_save_full: (allocs, reallocs, frees)"
    );
}

/// One save into a reused slot of a ring that has filled (`Engine::clone_from`): the slot keeps
/// its buffers, the queue's included.
#[test]
fn a_resave_of_the_full_store_allocates_as_pinned() {
    use stella_rain_net::save::{CloneRing, Save};
    let engine = bench_fixtures::status_case::warmed_up_full();
    let mut ring = CloneRing::new(5);
    for back in (1..=5).rev() {
        ring.save(engine.tick() - back, &engine);
    }
    let counts = counted3(|| ring.save(engine.tick(), &engine));
    std::mem::forget((ring, engine));
    assert_eq!(
        counts,
        party_pinned("status_resave_full"),
        "status_resave_full: (allocs, reallocs, frees)"
    );
}

/// With the stores and the queue full, no steady tick calls the allocator: the 60 ticks after the
/// measured one, each with its `fill`, allocate and free nothing.
#[test]
fn the_ticks_after_the_status_tick_allocate_nothing() {
    use bench_fixtures::status_case;
    let mut engine = status_case::warmed_up();
    let first = status_case::WARMUP_TICKS + 1;
    // The measured tick itself and one more settle the buffers a tick grows once.
    for tick in first..first + 2 {
        status_case::step(&mut engine, tick);
    }
    for tick in first + 2..first + 62 {
        let counts = counted3(|| status_case::step(&mut engine, tick));
        assert_eq!(
            counts,
            pin(0, 0, 0),
            "tick {tick}: (allocs, reallocs, frees)"
        );
    }
}

#[test]
fn rollback_equip_allocates_as_pinned() {
    let saved = bench_fixtures::equip_case::saved();
    let mut out = None;
    let counts = counted3(|| out = Some(bench_fixtures::equip_case::rollback_equip(saved)));
    std::mem::forget(out);
    assert_eq!(
        counts,
        party_pinned("rollback_equip"),
        "rollback_equip: (allocs, reallocs, frees)"
    );
}

#[test]
fn the_combat_rollback_allocates_as_pinned() {
    let saved = bench_fixtures::combat_case::warmed_up();
    let mut out = None;
    let counts = counted3(|| out = Some(bench_fixtures::combat_case::rollback(saved)));
    std::mem::forget(out);
    assert_eq!(
        counts,
        party_pinned("rollback_combat"),
        "rollback_combat: (allocs, reallocs, frees)"
    );
}

#[test]
fn the_party_combat_rollback_allocates_as_pinned() {
    let saved = bench_fixtures::combat_case::warmed_up_party(bench_fixtures::combat_case::PARTY);
    let mut out = None;
    let counts = counted3(|| {
        out = Some(bench_fixtures::combat_case::rollback_party(
            saved,
            bench_fixtures::combat_case::PARTY,
        ))
    });
    std::mem::forget(out);
    assert_eq!(
        counts,
        party_pinned("rollback_combat_3p"),
        "rollback_combat_3p: (allocs, reallocs, frees)"
    );
}

#[test]
fn the_rollback_allocates_as_pinned() {
    let saved = bench_fixtures::party_case::saved();
    let mut out = None;
    let counts = counted3(|| out = Some(bench_fixtures::party_case::rollback(saved)));
    std::mem::forget(out);
    assert_eq!(
        counts,
        party_pinned("rollback"),
        "rollback: (allocs, reallocs, frees)"
    );
}

/// A slot made by a clone and given one `clone_from` already holds the room an engine needs, so
/// a copy from the engine it holds calls the allocator for nothing.
#[test]
fn clone_from_of_a_warmed_slot_allocates_nothing() {
    for (name, saved) in [
        ("equip", bench_fixtures::equip_case::saved()),
        ("party", bench_fixtures::party_case::saved()),
    ] {
        let mut slot = saved.clone();
        slot.clone_from(&saved);
        let counts = counted3(|| slot.clone_from(&saved));
        assert_eq!(counts, pin(0, 0, 0), "{name}: (allocs, reallocs, frees)");
    }
}

/// Plays `ticks` ticks of the three-player minute on `engine`.
fn play_party(engine: &mut Engine, ticks: u32) {
    for _ in 0..ticks {
        engine.step(&bench_fixtures::party_case::minute_inputs(engine.tick()));
    }
}

/// Restoring the tick-0 engine over a played one calls the allocator for nothing: a played engine
/// holds the high-water capacity of every buffer, and the tick-0 source is smaller. This is what
/// `Session::restart` relies on (`sim_version` 2 only; a `sim_version` 1 restore clones).
#[test]
fn restoring_the_tick_zero_engine_allocates_nothing() {
    let time_limit = || {
        let pristine = time_limit_case::start();
        let mut played = pristine.clone();
        for tick in 1..=time_limit_case::WARMUP_TICKS {
            played.step(&[
                time_limit_case::input(tick),
                Default::default(),
                Default::default(),
            ]);
        }
        (pristine, played)
    };
    let party = || {
        let pristine = Engine::start_party(&stella_rain_core::run_setup::RunSetup::default(), 3)
            .expect("the party starts");
        let mut played = pristine.clone();
        play_party(&mut played, 600);
        (pristine, played)
    };
    for (name, (pristine, mut slot)) in [("time_limit", time_limit()), ("party", party())] {
        slot.clone_from(&pristine);
        assert_eq!(slot.tick(), 0);
        // Played again, and restored the second time under the count.
        if name == "party" {
            play_party(&mut slot, 600);
        } else {
            for tick in 1..=time_limit_case::WARMUP_TICKS {
                slot.step(&[
                    time_limit_case::input(tick),
                    Default::default(),
                    Default::default(),
                ]);
            }
        }
        let counts = counted3(|| slot.clone_from(&pristine));
        assert_eq!(counts, pin(0, 0, 0), "{name}: (allocs, reallocs, frees)");
        assert_eq!(slot.tick(), 0);
    }
}

/// `Session::restart` of a played, logging session calls the allocator for nothing, the first
/// time and after a second run. The returned log is dropped after the count; the next run's first
/// confirmed tick allocates the new log later, which is not part of the restart. The session is
/// built and driven in `bench_fixture_pins` (the one test module that names the net crate).
#[test]
fn session_restart_allocates_nothing() {
    let mut session = crate::bench_fixture_pins::logging_party_session();
    for round in ["first", "second"] {
        crate::bench_fixture_pins::play_party_session(&mut session, 300);
        let counts = counted3(|| session.restart());
        assert_eq!(
            counts,
            pin(0, 0, 0),
            "{round} restart: (allocs, reallocs, frees)"
        );
        assert_eq!((session.tick(), session.confirmed()), (0, 0));
    }
}

fn pinned(case: &str) -> Allocs {
    BENCH_TICK_ALLOCS
        .iter()
        .find(|(name, _)| *name == case)
        .unwrap()
        .1
}

fn assert_tick_pinned(case: &str, measured: Allocs) {
    assert_eq!(measured, pinned(case), "{case}: (allocs, reallocs, frees)");
}

fn measure_case(case: &str, build: fn() -> Case) {
    let Case { mut engine, input } = build();
    assert_tick_pinned(
        case,
        counted3(|| engine.step(&[input, Default::default(), Default::default()])),
    );
}

#[test]
fn the_worst_tick_allocates_as_pinned() {
    measure_case("worst_tick", bench_fixtures::worst_tick);
}

#[test]
fn the_worst_tick_combat_allocates_as_pinned() {
    measure_case("worst_tick_combat", bench_fixtures::worst_tick_combat);
}

/// The 60 ticks after the measured combat tick allocate nothing, with the caps written again
/// before each (`combat_case::prepare` is outside the count): the repeats, the stagger gauges and
/// the control counts add no allocation, and `hit_boxes::resolve` sorts the crowd's swings in
/// place, so a steady tick of a crowd at the cap is (0, 0, 0) (T1b).
#[test]
fn the_combat_ticks_after_the_measured_one_allocate_nothing() {
    use stella_rain_core::bench_fixtures::combat_case;
    let mut engine = combat_case::warmed_up();
    let from = combat_case::WARMUP_TICKS + 1;
    for tick in from..=from + 60 {
        let counts = counted3(|| combat_case::play(&mut engine, tick));
        assert_eq!(
            counts,
            pin(0, 0, 0),
            "tick {tick}: (allocs, reallocs, frees)"
        );
        combat_case::prepare(&mut engine);
    }
}

#[test]
fn the_worst_tick_areas_allocates_as_pinned() {
    measure_case("worst_tick_areas", bench_fixtures::worst_tick_areas);
}

/// The 60 ticks after the measured areas tick allocate nothing, with the caps written again before
/// each (`areas_case::prepare_party` is outside the count): the 12 lingering areas, the size stacks
/// and the 64 `place` repeats add no allocation to a steady tick (T1b).
#[test]
fn the_areas_ticks_after_the_measured_one_allocate_nothing() {
    use stella_rain_core::bench_fixtures::areas_case;
    let mut engine = areas_case::warmed_up_party(areas_case::PARTY);
    let from = areas_case::WARMUP_TICKS + 1;
    for tick in from..=from + 60 {
        let counts = counted3(|| areas_case::play_measured(&mut engine, tick));
        assert_eq!(
            counts,
            pin(0, 0, 0),
            "tick {tick}: (allocs, reallocs, frees)"
        );
        areas_case::prepare_party(&mut engine, areas_case::PARTY);
    }
}

/// The tick that opens the first lingering area of a fresh engine (a Big Top smash of the rig
/// bot) allocates nothing: the areas live in an inline list, so there is no `Vec` to grow.
#[test]
fn the_tick_that_opens_the_first_area_allocates_nothing() {
    use crate::party_bot::{RigParty, RigRun, Steer};
    use stella_rain_core::engine::Engine;
    use stella_rain_core::pack::Pack;
    let rec = RigParty::new(1)
        .equipment()
        .builds()
        .weapon("giant_yo_yo")
        .styles(&["big_top"])
        .steer(Steer::Zone)
        .seed(1)
        .bot_seed(2)
        .ticks(3000)
        .case("first_area")
        .play();
    let replay = rec.replay();
    let run = RigRun::of(&replay);
    let mut engine = Engine::start_party_with(&replay.setup, Pack::bundled().content(), 1).unwrap();
    let len = u32::try_from(run.ticks.len()).unwrap();
    let mut opened = None;
    for t in 0..len {
        let before = engine.snapshot().lingers.len();
        let counts = counted3(|| run.play_onto(&mut engine, t, t + 1));
        if before == 0 && !engine.snapshot().lingers.is_empty() {
            opened = Some((t, counts));
            break;
        }
    }
    let (tick, counts) = opened.expect("a Big Top smash opens an area");
    assert_eq!(
        counts,
        pin(0, 0, 0),
        "the tick that opens the first area (tick {tick}): (allocs, reallocs, frees)"
    );
}

/// A clone of an engine whose areas stand allocates what a clone with no areas does: the areas
/// are copied inline, with no `Vec` to allocate or to regrow in `Engine::clone`.
#[test]
fn a_clone_of_a_state_with_areas_allocates_nothing_for_them() {
    use stella_rain_core::bench_fixtures::areas_case;
    let mut engine = areas_case::warmed_up_party(areas_case::PARTY);
    areas_case::prepare_party(&mut engine, areas_case::PARTY);
    let with_areas = counted3(|| engine.clone());
    areas_case::clear_areas(&mut engine);
    let without = counted3(|| engine.clone());
    assert_eq!(with_areas, without, "(allocs, reallocs, frees) of a clone");
}

/// The rune fire owed at every tick, with the seven runes held over the crowd at the cap: the
/// owed fire starts the runes' attacks in their own slots and allocates nothing after load (T1b).
/// A guard: green from the start, since a forced fire starts a run as the normal fire does.
#[test]
fn an_owed_rune_fire_allocates_nothing() {
    use stella_rain_core::bench_fixtures::combat_case;
    let run = |owe: bool| {
        let mut engine = combat_case::warmed_up();
        let from = combat_case::WARMUP_TICKS + 1;
        for tick in from..=from + 60 {
            combat_case::prepare(&mut engine);
            if owe {
                combat_case::owe_rune_fire(&mut engine);
            }
            let counts = counted3(|| combat_case::play(&mut engine, tick));
            assert_eq!(
                counts,
                pin(0, 0, 0),
                "tick {tick}: (allocs, reallocs, frees)"
            );
        }
        engine.state_hash()
    };
    assert_ne!(run(true), run(false), "the owed fire changed the run");
}

#[test]
fn the_hit_tick_allocates_as_pinned() {
    measure_case("hit_tick", bench_fixtures::hit_tick);
}

#[test]
fn the_hit_tick_spread_allocates_as_pinned() {
    measure_case("hit_tick_spread", bench_fixtures::hit_tick_spread);
}

#[test]
fn the_time_limit_tick_allocates_as_pinned() {
    measure_case("time_limit_tick", bench_fixtures::time_limit_tick);
}

/// `benches/worst_minute.rs` plays the whole minute, `MINUTE_TICKS` of the fixture.
#[test]
fn the_worst_minute_allocates_as_pinned() {
    use stella_rain_core::bench_fixtures::worst_minute_case::MINUTE_TICKS as BENCH_MINUTE_TICKS;
    let mut run = bench_fixtures::worst_minute();
    assert_tick_pinned("worst_minute", counted3(|| run.play(BENCH_MINUTE_TICKS)));
}

/// `benches/worst_minute_peak.rs` measures `run.play(1)`.
#[test]
fn the_worst_minute_peak_tick_allocates_as_pinned() {
    let mut run = bench_fixtures::worst_minute_peak();
    assert_tick_pinned("worst_minute_peak", counted3(|| run.play(1)));
}

/// The ticks the test below samples from the start of the dense minute (`MINUTE_START`). The
/// shipped enemies with a poise of 0 flinch on every combo hit, which puts a `StatusApplied` on
/// their tick, and such a tick is not plain; so fewer defeat ticks are plain in the first
/// `MINUTE_TICKS` (36, not the 175 with a defeat), and 5,400 ticks is the first window of a
/// multiple of 600 that holds more than 50 of them (52; 6,000 holds 59, 7,200 holds 76).
const DENSE_WINDOW_TICKS: u32 = 5_400;

/// The dense minute's plain ticks allocate nothing (T1b): attacks launched with a type bonus
/// (the player holds one from its first star), enemies defeated, aim assist's targets, telegraphs
/// and rule firings. A tick that spawns or loses an elite or does anything else
/// outside this list is left out: it builds an entity, which is by design. A tick that emits
/// an orb or fires its hook is plain like any other: a hooked orb keeps its hook and path inline.
/// The minute runs in equipment mode, where its main character emits no orb, so no tick of it is a
/// hooked-orb tick; the orb's own counts are the worst tick's (`worst_tick`, 0, 0, 0).
#[test]
fn the_dense_minutes_plain_ticks_allocate_nothing() {
    let mut run = bench_fixtures::worst_minute();
    let (mut launched, mut defeated) = (0, 0);
    for tick in 0..DENSE_WINDOW_TICKS {
        let counts = counted3(|| run.play(1));
        let events = run.engine.events();
        let plain = events.iter().all(|ev| {
            matches!(
                ev,
                DomainEvent::ComboStep { .. }
                    | DomainEvent::ComboReset
                    | DomainEvent::Telegraph { .. }
                    | DomainEvent::RuleFired { .. }
                    | DomainEvent::Hit { .. }
                    | DomainEvent::Died { .. }
                    | DomainEvent::EnemyRelocated { .. }
            )
        });
        if !plain {
            continue;
        }
        launched += usize::from(
            events
                .iter()
                .any(|e| matches!(e, DomainEvent::ComboStep { .. })),
        );
        defeated += usize::from(events.iter().any(|e| matches!(e, DomainEvent::Died { .. })));
        assert_eq!(
            counts,
            pin(0, 0, 0),
            "minute tick {tick}: (allocs, reallocs, frees)"
        );
    }
    assert!(launched > 100, "only {launched} launch ticks reached");
    assert!(defeated > 50, "only {defeated} ticks with a defeat reached");
}

/// A crowd that climbs to the cap and then stays there allocates nothing after load (DIR1,
/// ADR-SIM-5 point 4): every per-enemy buffer is reserved to the run's cap when the engine
/// is built, so no tick of the climb grows one.
#[test]
fn a_run_climbing_to_the_cap_allocates_nothing_after_load() {
    use crate::common::*;
    use serde_json::json;
    // Three waves of 100 that spawn one enemy a tick from tick 1 against a cap of 260, standing
    // in the main character's line, which hits them on every other tick.
    let waves: Vec<_> = (0..3)
        .map(|_| {
            wave(
                1,
                100,
                1,
                enemy(5_000, hold(START_X, START_Y - 40_000), json!([])),
                START_X,
                START_Y - 40_000,
            )
        })
        .collect();
    let mut e = engine(&stage_full(18_000, Some(far_boss()), waves, vec![]));
    let mut ticks = Vec::new();
    let mut most = 0;
    for tick in 1..=600 {
        let input = Input {
            main: tick % 2 == 0,
            ..Input::default()
        };
        ticks.push(counted3(|| {
            e.step(&[input, Default::default(), Default::default()])
        }));
        most = most.max(e.load().enemies);
    }
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert!(
        grew.is_empty(),
        "ticks that called the allocator, (tick, counts): {grew:?}"
    );
    assert_eq!(most, e.caps().enemies, "the crowd climbed to the cap");
}

/// A weapon that names size stacks, smashing and tapping over a crowd that climbs to the cap,
/// allocates nothing after load: the add, the timer and the widening read and write state only.
#[test]
fn a_run_with_size_stacks_allocates_nothing_after_load() {
    use crate::common::*;
    use serde_json::json;
    let attack = json!({ "inline": [
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 30_000 } },
        { "kind": "recovery", "ticks": 2 }
    ] });
    let weapon = json!({ "inline": {
        "combo": { "main": { "attack": attack.clone(), "next": {
            "smash": { "attack": attack.clone() } } },
            "smash": { "attack": attack } },
        "window_ticks": 30, "assist_range": 0, "dash_strike_ticks": 30,
        "size_stacks": { "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 } } });
    let waves: Vec<_> = (0..3)
        .map(|_| {
            wave(
                1,
                100,
                1,
                enemy(5_000, hold(START_X, START_Y - 40_000), json!([])),
                START_X,
                START_Y - 40_000,
            )
        })
        .collect();
    let mut stage = armed(stage_full(18_000, Some(far_boss()), waves, vec![]), weapon);
    stage.sim_version = 2;
    let mut e = engine(&stage);
    let mut grew = Vec::new();
    let mut most_stacks = 0;
    for tick in 1..=600u32 {
        let input = Input {
            main: tick % 8 == 0,
            smash: tick % 8 == 4,
            ..Input::default()
        };
        let c = counted3(|| e.step(&[input, Default::default(), Default::default()]));
        if c != pin(0, 0, 0) {
            grew.push((tick, c));
        }
        // The view reads the stacks (outside the counted step): the smashes reach the cap.
        if let Some(size) = e.snapshot().players[0].size {
            most_stacks = most_stacks.max(size.stacks);
        }
    }
    assert!(grew.is_empty(), "ticks that called the allocator: {grew:?}");
    assert_eq!(most_stacks, 3, "the stacks reached the weapon's cap");
}

/// The first flinch of a process allocates nothing: the shared `flinch` ID is built when the
/// engine is (not on the first flinch, in the middle of a steady tick). The `time_limit` bench
/// case's first flinch is on tick 53. Run it alone (`-- --exact`) to see it: another test that
/// flinches first in the same process hides it.
#[test]
fn the_first_flinch_of_a_fresh_process_allocates_nothing() {
    let mut e = time_limit_case::start();
    for tick in 1..=60 {
        let counts = counted3(|| {
            e.step(&[
                time_limit_case::input(tick),
                Default::default(),
                Default::default(),
            ])
        });
        let flinched = e.events().iter().any(|ev| {
            matches!(ev, DomainEvent::StatusApplied { status, .. } if status.as_str() == "flinch")
        });
        if flinched && tick >= 53 {
            assert_eq!(counts, pin(0, 0, 0), "tick {tick}, the first flinch");
            return;
        }
    }
    panic!("no flinch by tick 60");
}

/// The `time_limit` bench case from load to a second past its warm-up: the horde climbs to its
/// cap and holds it, with every kind of enemy, the boss and the Main weapon, and no tick calls
/// the allocator (DIR1).
#[test]
fn a_horde_at_the_cap_allocates_nothing_after_load() {
    let mut e = time_limit_case::start();
    let mut grew = Vec::new();
    for tick in 1..=time_limit_case::WARMUP_TICKS + STEADY_TICKS {
        let counts = counted3(|| {
            e.step(&[
                time_limit_case::input(tick),
                Default::default(),
                Default::default(),
            ])
        });
        if counts != pin(0, 0, 0) {
            grew.push((tick, counts));
        }
    }
    assert!(
        grew.is_empty(),
        "ticks that called the allocator, (tick, counts): {grew:?}"
    );
}

/// A clone keeps the room the run reserved at load (DIR1): taken while the director is holding
/// waves, it follows the original and its first ticks call the allocator no more than the
/// original's.
#[test]
fn a_clone_of_a_run_with_waves_held_allocates_nothing() {
    use serde_json::Value;
    use stella_rain_core::engine::Outcome;
    use stella_rain_core::run_setup::RunSetup;
    use stella_rain_core::time_limit::TimeLimit;
    let mut file: Value = serde_json::from_slice(common::bundled_file("time_limit")).unwrap();
    file["crowd_target"] = 20.into();
    for wave in file["waves"].as_array_mut().unwrap() {
        wave["at_tick"] = 1.into();
        wave["every_ticks"] = 1.into();
    }
    let mode = TimeLimit::parse(file.to_string().as_bytes(), Versions::CURRENT).unwrap();
    let content = crate::common::design_content().with_time_limit(mode);
    let setup = RunSetup {
        mode: "time_limit".into(),
        seed: 1,
        ..RunSetup::default()
    };
    let mut e = Engine::start_with(&setup, &content).unwrap();
    let mut held = 0;
    for _ in 0..300 {
        e.step(&[Input::default(), Default::default(), Default::default()]);
        held += e.load().held_spawns;
    }
    assert!(held > 0, "no wave was held");
    assert_eq!(e.outcome(), Outcome::Running);
    let mut copy = e.clone();
    for tick in 0..60 {
        let (original, clone) = (
            counted3(|| e.step(&[Input::default(), Default::default(), Default::default()])),
            counted3(|| copy.step(&[Input::default(), Default::default(), Default::default()])),
        );
        assert_eq!(clone, pin(0, 0, 0), "the clone's tick {tick}: {original:?}");
        assert_eq!(copy.state_hash(), e.state_hash());
    }
}

/// The most memory the engine may hold at once in the worst minute of a run (DS22 item 3).
const PEAK_HEAP_LIMIT: i64 = 16 * 1024 * 1024;
const MINUTE_TICKS: usize = 3600;

/// The bytes this thread holds now, and the most it has held since `reset_peak`.
pub(crate) fn live_bytes() -> i64 {
    LIVE.with(Cell::get)
}

pub(crate) fn reset_peak() {
    PEAK.with(|p| p.set(LIVE.with(Cell::get)));
}

pub(crate) fn peak_bytes() -> i64 {
    PEAK.with(Cell::get)
}

#[test]
fn peak_heap_of_the_worst_minute_is_under_16_mib() {
    let dir = crate::data_root::data_root().join("tests/corpus/current/runs/time_limit");
    let replay = RunReplay::from_bytes(&std::fs::read(dir.join("run.replay")).unwrap()).unwrap();
    // The steps are built before `start`, as the inputs were: a bare engine only, since a
    // recorder's records would count in the measured heap.
    let steps = RunSteps::of(&replay);
    let start = live_bytes();
    let mut engine =
        Engine::start_party_with(&replay.setup, RunContent::bundled(), steps.party).unwrap();
    // The peak of each minute of the run, in bytes held beyond what the test held before.
    let mut minutes = Vec::new();
    reset_peak();
    for step in steps.steps() {
        run_steps::apply(&mut engine, step);
        if matches!(step, Step::Tick(_)) && engine.tick() as usize % MINUTE_TICKS == 0 {
            minutes.push(peak_bytes() - start);
            reset_peak();
        }
    }
    minutes.push(peak_bytes() - start);
    let worst = minutes.iter().copied().max().unwrap();
    eprintln!("peak heap per minute of the time_limit run: {minutes:?} bytes; worst {worst}");
    assert!(
        worst < PEAK_HEAP_LIMIT,
        "peak heap {worst} bytes in the worst minute, limit {PEAK_HEAP_LIMIT}: {minutes:?}"
    );
}

#[test]
fn peak_heap_of_a_minute_of_the_saturated_horde_is_under_16_mib() {
    let start = live_bytes();
    let mut engine = time_limit_case::warmed_up();
    let from = time_limit_case::WARMUP_TICKS + 1;
    reset_peak();
    for tick in from..from + u32::try_from(MINUTE_TICKS).unwrap() {
        engine.step(&[
            time_limit_case::input(tick),
            Default::default(),
            Default::default(),
        ]);
    }
    let peak = peak_bytes() - start;
    eprintln!("peak heap of a minute of the saturated horde: {peak} bytes");
    assert!(
        peak < PEAK_HEAP_LIMIT,
        "peak heap {peak} bytes, limit {PEAK_HEAP_LIMIT}"
    );
}

/// Enemies whose swings and zones hit the main character all the time, on cooldowns that overlap
/// differently from tick to tick (BR1a-0): a run or a zone that hits for the first time must not
/// allocate once the pool of hit lists has settled.
#[test]
fn a_steady_tick_allocates_and_frees_nothing_while_melee_and_zones_hit_the_main_character() {
    use crate::common::*;
    use serde_json::json;
    let attack = json!({ "inline": [
        { "kind": "wind_up", "ticks": 1, "damage": 100, "spawn": [
            { "type": "zone", "shape": { "type": "circle", "radius": 1024 }, "anchor": "target",
              "wind_up_ticks": 3, "active_ticks": 3 }] },
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "radius": 7680 } }] });
    let waves: Vec<_> = [7u32, 11, 13, 17, 19, 23, 29, 31]
        .iter()
        .enumerate()
        .map(|(i, cooldown)| {
            let (x, y) = (
                START_X + (i32::try_from(i).unwrap() - 4) * 600,
                START_Y - 1024,
            );
            let rules = json!([{ "when": always(), "target": "player", "cooldown_ticks": cooldown,
                "do": { "type": "attack", "attack": attack } }]);
            wave(1, 1, 0, enemy(1000, hold(x, y), rules), x, y)
        })
        .collect();
    let mut stage = quiet(stage_full(18_000, Some(far_boss()), waves, vec![]));
    stage.player.hp = 99_900;
    let mut e = engine(&stage);
    for _ in 0..600 {
        e.step(&[idle(), Default::default(), Default::default()]);
    }
    let mut per_tick = Vec::new();
    for _ in 0..600 {
        per_tick.push(counted(|| {
            e.step(&[idle(), Default::default(), Default::default()])
        }));
    }
    let at = nonzero(&per_tick, 0);
    assert!(
        at.is_empty(),
        "allocations and frees in 600 steady ticks, (tick, allocs, frees): {at:?}"
    );
}

/// `Engine::places` on one reused buffer, beside `step`, in the steady window: no allocation
/// and no free once the buffer has grown in the warm-up.
#[test]
fn places_allocates_nothing_in_a_steady_tick() {
    let mut engine = time_limit_case::warmed_up();
    let mut places = stella_rain_core::engine::Places::default();
    let from = time_limit_case::WARMUP_TICKS + 1;
    for tick in from..from + 2 * STEADY_TICKS {
        engine.step(&[
            time_limit_case::input(tick),
            Default::default(),
            Default::default(),
        ]);
        engine.places(&mut places);
    }
    let from = from + 2 * STEADY_TICKS;
    let mut per_tick = Vec::with_capacity(STEADY_TICKS as usize);
    for tick in from..from + STEADY_TICKS {
        per_tick.push(counted(|| {
            engine.step(&[
                time_limit_case::input(tick),
                Default::default(),
                Default::default(),
            ]);
            engine.places(&mut places);
        }));
    }
    let at = nonzero(&per_tick, from);
    assert!(
        at.is_empty(),
        "allocations and frees in {STEADY_TICKS} steady ticks of step plus places, (tick, allocs, frees): {at:?}"
    );
    assert!(!places.entities.is_empty());
    assert_eq!(places.players[0], engine.snapshot().players[0].at);
}

/// At the cap of 260 enemies the first `places` may grow the buffer; the second may not.
#[test]
fn places_at_the_cap_allocates_nothing_the_second_time() {
    let engine = bench_fixtures::worst_case::warmed_up();
    let mut places = stella_rain_core::engine::Places::default();
    engine.places(&mut places);
    assert!(
        places.entities.len() >= 260,
        "{} entities",
        places.entities.len()
    );
    assert_eq!(counted(|| engine.places(&mut places)), (0, 0));
}

/// `Engine::tally` beside `step` in the steady window: the counts are kept by the observers and
/// the read is a borrowed view, so neither allocates nor frees.
#[test]
fn tally_allocates_nothing_in_a_steady_tick() {
    let mut engine = time_limit_case::warmed_up();
    let from = time_limit_case::WARMUP_TICKS + 1;
    for tick in from..from + 2 * STEADY_TICKS {
        engine.step(&[
            time_limit_case::input(tick),
            Default::default(),
            Default::default(),
        ]);
    }
    let from = from + 2 * STEADY_TICKS;
    let mut per_tick = Vec::with_capacity(STEADY_TICKS as usize);
    for tick in from..from + STEADY_TICKS {
        per_tick.push(counted(|| {
            engine.step(&[
                time_limit_case::input(tick),
                Default::default(),
                Default::default(),
            ]);
            let t = engine.tally();
            std::hint::black_box((
                t.kills(),
                t.taken().count(),
                t.named().len(),
                t.tiers().count(),
            ));
        }));
    }
    let at = nonzero(&per_tick, from);
    assert!(
        at.is_empty(),
        "allocations and frees in {STEADY_TICKS} steady ticks of step plus tally, (tick, allocs, frees): {at:?}"
    );
}

// --- The events that name a content ID (EVENT-ARC) ----------------------------------------

use stella_rain_core::event::DomainEvent;

/// One measured tick: the engine's tick after the step, the allocator calls of the step, and
/// whether `pick` found the event in `events()` after it.
struct Row {
    tick: u32,
    calls: Allocs,
    event: bool,
}

/// Steps `engine` for `warm` ticks unmeasured, then `ticks` more with `input(tick)`, counting
/// each step.
fn measure(
    engine: &mut Engine,
    warm: u32,
    ticks: u32,
    mut input: impl FnMut(u32) -> Input,
    pick: impl Fn(&DomainEvent) -> bool,
) -> Vec<Row> {
    for _ in 0..warm {
        let t = engine.tick();
        engine.step(&[input(t), Default::default(), Default::default()]);
    }
    let mut rows = Vec::new();
    for _ in 0..ticks {
        let t = engine.tick();
        let i = input(t);
        let calls = counted3(|| engine.step(&[i, Default::default(), Default::default()]));
        rows.push(Row {
            tick: engine.tick(),
            calls,
            event: engine.events().iter().any(&pick),
        });
    }
    rows
}

/// The calls of the ticks that pushed the event and of the tick after each, where
/// `events.clear()` drops it; the ticks in between are not part of the producer.
fn around(rows: &[Row]) -> Vec<(u32, Allocs)> {
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row.event {
            out.push((row.tick, row.calls));
            if let Some(next) = rows.get(i + 1) {
                out.push((next.tick, next.calls));
            }
        }
    }
    out
}

/// A companion that applies `atk_up` to the main character every 5 ticks: a `StatusApplied`
/// each time, field 1 of the plan.
fn status_rows() -> Vec<Row> {
    use crate::common::*;
    use serde_json::json;
    let rules = json!([rule(always(), json!("player"), atk_up(10, 30), 5)]);
    let mut stage = quiet(stage_full(
        18_000,
        Some(far_boss()),
        vec![],
        vec![companion(50, hold(0, 0), rules)],
    ));
    stage.player.hp = 99_900;
    let mut e = engine(&stage);
    measure(
        &mut e,
        120,
        60,
        |_| idle(),
        |ev| matches!(ev, DomainEvent::StatusApplied { .. }),
    )
}

/// A boss whose horn breaks to the Main weapon's shots, field 3.
fn part_rows() -> Vec<Row> {
    use crate::common::*;
    use serde_json::json;
    let boss = json!({ "base": "golem", "hp": 1_000_000, "radius": 8192,
        "spawn": { "x": 46_080, "y": 60_000 },
        "parts": [{ "id": "horn", "asset": "horns_2", "hp": 20,
                    "offset": { "x": 0, "y": 16_000 }, "radius": 6_000 }],
        "phases": [{ "transition": [], "timeline": [], "rules": [] }] });
    let mut stage = stage_full(18_000, Some(boss), vec![], vec![]);
    stage.player.hp = 99_000;
    let mut e = engine(&stage);
    measure(
        &mut e,
        0,
        200,
        |t| firing(idle(), t),
        |ev| matches!(ev, DomainEvent::PartBroken { .. }),
    )
}

/// The elite of the worst minute, field 6: the run around tick 10_800, where `EliteSpawned` is
/// pushed once a minute.
fn elite_rows() -> Vec<Row> {
    let mut run = bench_fixtures::worst_minute_case::Run::fast_forwarded(10_790);
    let mut rows = Vec::new();
    for _ in 0..40 {
        let calls = counted3(|| run.play(1));
        rows.push(Row {
            tick: run.engine.tick(),
            calls,
            event: run
                .engine
                .events()
                .iter()
                .any(|ev| matches!(ev, DomainEvent::EliteSpawned { .. })),
        });
    }
    rows
}

/// A stage skill used every 10 ticks, field 2: the run starts with the skill star equipped
/// (ADR-SIM-7; it arrives cooling for its 10 ticks, which the 30 warm-up ticks cover), then
/// presses `skill` every other tick.
fn skill_rows() -> Vec<Row> {
    use crate::common::equip::{Parts, equipped_in};
    use crate::common::*;
    use serde_json::json;
    let mut stage = stage_full(18_000, Some(far_boss()), vec![], vec![]);
    stage.sim_version = 2;
    let skills = json!([{ "id": "nova", "icon": "icon_nova", "ahead": 25_600,
        "levels": [{ "cooldown_ticks": 10, "effects": [{ "type": "pull", "radius": 10_000,
            "strength": 100, "duration_ticks": 5 }] }] }]);
    let file = json!({ "rarities": rarities(), "rewards": [
        { "id": "nova_reward", "rarity": "common", "effect": "stage_skill", "skill": "nova",
          "amount": 1, "limit": 5 }] });
    let parts = Parts {
        skills: Some(skills),
        ..Parts::default()
    };
    let mut e = equipped_in(&stage, file, parts, &[("nova_reward", 0)], 1);
    measure(
        &mut e,
        30,
        60,
        |t| Input {
            skill: t % 2 == 0,
            ..idle()
        },
        |ev| matches!(ev, DomainEvent::StageSkillUsed { .. }),
    )
}

/// Asserts the calls of the tick that pushes an event and of the next one, where `events.clear()`
/// drops it: `pushed` is the pin of the tick that pushes it, the tick after calls the allocator
/// not at all. An ID string in the event would add one allocation to the first and one free to
/// the second.
fn assert_producer(name: &str, rows: &[Row], pushed: Allocs) {
    let calls = around(rows);
    assert!(!calls.is_empty(), "{name} is never pushed");
    for (i, (tick, got)) in calls.iter().enumerate() {
        let want = if rows.iter().any(|r| r.tick == *tick && r.event) {
            pushed
        } else {
            pin(0, 0, 0)
        };
        assert_eq!(
            *got, want,
            "{name}, tick {tick} (call {i}): (allocs, reallocs, frees)"
        );
    }
}

#[test]
fn a_status_applied_event_allocates_and_frees_nothing() {
    assert_producer("StatusApplied", &status_rows(), pin(0, 0, 0));
}

#[test]
fn a_part_broken_event_allocates_and_frees_nothing() {
    assert_producer("PartBroken", &part_rows(), pin(0, 0, 0));
}

#[test]
fn a_stage_skill_used_event_names_its_skill_without_allocating() {
    assert_producer("StageSkillUsed", &skill_rows(), pin(0, 0, 0));
}

/// The elite's tick builds its entity and allocates once for it; the ID is not an allocation.
#[test]
fn an_elite_spawned_event_names_its_asset_without_allocating() {
    assert_producer("EliteSpawned", &elite_rows(), pin(1, 0, 0));
}

/// A steady tick of an equipment-mode party of three: the up-player snapshot, the box and the
/// target roll are plain values, no heap, so the tick allocates and frees nothing (ADR-SIM-6). Every slot's weapon taps every other tick (slots 1 and 2 act
/// since ADR-SIM-7), one of them a tick apart.
#[test]
fn a_steady_party_tick_allocates_and_frees_nothing() {
    let setup = crate::common::equip_run::equipment_setup(stella_rain_core::run_setup::RunSetup {
        seed: 20_261_104,
        ..Default::default()
    });
    let mut engine = Engine::start_party(&setup, 3).unwrap();
    let tap = |tick: u32| Input {
        main: tick % 2 == 0,
        ..Input::default()
    };
    let inputs = |tick: u32| {
        [
            tap(tick),
            Input {
                move_x: 40,
                ..tap(tick + 1)
            },
            Input {
                move_y: -40,
                evade: tick % 90 < 3,
                ..tap(tick)
            },
        ]
    };
    for tick in 1..=1200 {
        engine.step(&inputs(tick));
    }
    let mut per_tick = Vec::new();
    for tick in 1201..1261 {
        per_tick.push(counted(|| engine.step(&inputs(tick))));
    }
    assert_eq!(
        engine.outcome(),
        stella_rain_core::engine::Outcome::Running,
        "the measured ticks are those of a live run, not of a finished one"
    );
    let at = nonzero(&per_tick, 1201);
    assert!(
        at.is_empty(),
        "(tick, allocs, frees) in a party's ticks: {at:?}"
    );
}

/// A clone shares the engine's world and content: its allocator calls, measured at the commit
/// before the sharing (a clone alone, no ticks), are the bounds it stays below.
const CLONE_BEFORE_SHARING: [(&str, u64); 2] = [("rollback", 1736), ("rollback_equip", 1740)];

#[test]
fn an_engine_clone_allocates_fewer_times_than_today() {
    let cases = [
        ("rollback", bench_fixtures::party_case::saved()),
        ("rollback_equip", bench_fixtures::equip_case::saved()),
    ];
    for ((name, saved), (pinned_name, before)) in cases.into_iter().zip(CLONE_BEFORE_SHARING) {
        assert_eq!(name, pinned_name);
        let mut out = None;
        let counts = counted3(|| out = Some(saved.clone()));
        std::mem::forget(out);
        assert!(counts.allocs < before, "{name}: {counts:?} vs {before}");
        assert_eq!(counts.frees, 0, "{name}: a clone frees nothing");
    }
}

/// A pack that names `sweep_min_enemies` reserves each present player's swing record at load, so
/// the first swing over a big crowd allocates nothing (T1b, ADR-SIM-5 point 4).
#[test]
fn the_first_swing_over_a_crowd_allocates_nothing_when_the_pack_names_the_sweep() {
    use crate::common::*;
    use serde_json::{Value, json};
    use stella_rain_core::rules::Rules;
    use stella_rain_core::version::Versions;
    let attack = json!({ "inline": [
        { "kind": "active", "ticks": 2, "damage": 1,
          "hit_box": { "type": "circle", "offset": { "forward": 0, "right": 0 },
                       "radius": 30_000 } },
        { "kind": "recovery", "ticks": 2 }
    ] });
    let weapon = json!({ "inline": { "combo": { "main": { "attack": attack } },
                                     "window_ticks": 30, "assist_range": 0 } });
    let crowd = || {
        wave(
            1,
            100,
            1,
            enemy(1_000_000, hold(START_X, START_Y - 12_000), json!([])),
            START_X,
            START_Y - 12_000,
        )
    };
    let mut stage = armed(
        stage_full(18_000, Some(far_boss()), vec![crowd(), crowd()], vec![]),
        weapon,
    );
    stage.sim_version = 2;
    let mut rules: Value = dormant_rules_value();
    rules["sweep_min_enemies"] = json!(5);
    let rules = Rules::parse(rules.to_string().as_bytes(), Versions::CURRENT).unwrap();
    let mut e = Engine::new_with(&stage, &design_content().with_rules(rules)).unwrap();
    let (mut swept, mut grew) = (false, Vec::new());
    for tick in 1..=300 {
        let input = Input {
            main: tick == 260,
            ..Input::default()
        };
        let counts = counted3(|| e.step(&[input, Default::default(), Default::default()]));
        swept |= e
            .events()
            .iter()
            .any(|ev| matches!(ev, DomainEvent::SweepSet { .. }));
        if counts != pin(0, 0, 0) {
            grew.push((tick, counts));
        }
    }
    assert!(swept, "the swing set the sweep");
    assert!(
        grew.is_empty(),
        "ticks that allocated, (tick, counts): {grew:?}"
    );
}

/// T1b for the weapon gauge's three fills: a run whose style names `per_rune`, `outer_half_pct`
/// and `per_smash_hit` with a rune held, a normal step and a smash over a crowd, calls the
/// allocator never after load, nor does the same run whose gauge names none of them. A guard,
/// not a driver: the fills add one scratch counter and no buffer, so it is green at once.
#[test]
fn the_gauge_fills_add_no_allocation_after_load() {
    // The first run of a process builds a shared status ID on its first stun (8 allocations on
    // the first smash over the crowd), with or without the fills: a run goes first and is dropped.
    drop(gauge_fill_run(false));
    let nonzero = |v: &[Allocs]| -> Vec<(usize, Allocs)> {
        v.iter()
            .enumerate()
            .filter(|(_, c)| **c != pin(0, 0, 0))
            .map(|(i, c)| (i + 1, *c))
            .collect()
    };
    let plain = gauge_fill_run(false);
    let filled = gauge_fill_run(true);
    assert_eq!(nonzero(&plain.0), vec![], "the run without the fills");
    assert_eq!(
        nonzero(&filled.0),
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(filled.1 > 10, "only {} ticks filled the gauge", filled.1);
}

/// 600 ticks of the run above: each tick's allocator counts and how many ticks filled the gauge.
fn gauge_fill_run(fills: bool) -> (Vec<Allocs>, usize) {
    use crate::common::equip::{Parts, equipped_in, rune_slot};
    use crate::common::*;
    use serde_json::{Value, json};
    use stella_rain_core::expertise::Expertise;
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::rune::Rune;

    let mut file: Value = crate::before::expertise_file();
    file["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    for w in file["weapons"].as_array_mut().unwrap() {
        if w["weapon"] != "giant_hammer" {
            continue;
        }
        w["base"] = json!([]);
        for s in w["styles"].as_array_mut().unwrap() {
            s["stats"] = json!([]);
        }
        w["styles"][0]["kinds"] = json!([{
            "type": "gauge", "max": 100, "per_step": 10, "per_hit": 1, "step_cap": 30,
            "spend": { "type": "full_smash", "attack": { "preset": { "id": "slash", "args": [] } } }
        }]);
        if fills {
            for (key, n) in [
                ("per_rune", 4),
                ("outer_half_pct", 50),
                ("per_smash_hit", 1),
                ("smash_cap", 20),
            ] {
                w["styles"][0]["kinds"][0][key] = json!(n);
            }
        }
    }
    let expertise =
        Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("the expertise");
    let far = START_Y - 40_000;
    let mut waves: Vec<_> = (0..3)
        .map(|_| {
            wave(
                1,
                100,
                1,
                enemy(1_000_000, hold(START_X, far), json!([])),
                START_X,
                far,
            )
        })
        .collect();
    waves[0]["expertise"] = json!({ "hit": 0, "kill": 10 });
    let mut stage = armed(
        stage_full(18_000, Some(far_boss()), waves, vec![]),
        json!({ "preset": { "id": "giant_hammer" } }),
    );
    stage.sim_version = 2;
    let rewards = json!({ "rarities": rarities(), "rewards": [
        { "id": "reach", "rarity": "common", "effect": "range_pct", "amount": 30, "limit": 2 }
    ] });
    let slot = rune_slot(&rewards, 0);
    let parts = Parts {
        expertise: Some(expertise),
        expertise_points: 550,
        equip_runes: vec![(Rune::Explosion, slot)],
        ..Parts::default()
    };
    let mut e = equipped_in(&stage, rewards, parts, &[], 1);
    e.step(&[Input::default(), Default::default(), Default::default()]);
    e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
        .expect("the style pick");
    let mut hits = 0;
    let mut ticks = Vec::new();
    for tick in 1..=600u32 {
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            smash: tick % 50 == 3,
            ..Input::default()
        };
        ticks.push(counted3(|| {
            e.step(&[input, Default::default(), Default::default()])
        }));
        hits += usize::from(
            e.events()
                .iter()
                .any(|ev| matches!(ev, DomainEvent::GaugeFilled { .. })),
        );
    }
    (ticks, hits)
}

/// T1b for the cull: a run whose style names a cull of every smash below a share with all of its
/// effects (a gauge fill, a mark on the crowd round a kill, the elite scaling), smashing over a
/// crowd whose enemies a first smash leaves below the share, calls the allocator never after load. A guard, not
/// a driver: the cull finishes enemies by index and writes events into the tick's own buffer.
#[test]
fn the_cull_adds_no_allocation_after_load() {
    // The first run of a process builds a shared status ID on its first stun: a run goes first.
    drop(cull_run());
    let (ticks, culls) = cull_run();
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(culls > 10, "only {culls} enemies were culled");
}

/// 600 ticks of the run above: each tick's allocator counts and how many enemies were culled.
fn cull_run() -> (Vec<Allocs>, usize) {
    use crate::common::equip::{Parts, equipped_in, rune_slot};
    use crate::common::*;
    use serde_json::{Value, json};
    use stella_rain_core::expertise::Expertise;
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::rune::Rune;

    let mut file: Value = crate::before::expertise_file();
    file["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    for w in file["weapons"].as_array_mut().unwrap() {
        if w["weapon"] != "giant_hammer" {
            continue;
        }
        w["base"] = json!([]);
        for s in w["styles"].as_array_mut().unwrap() {
            s["stats"] = json!([]);
        }
        w["styles"][0]["kinds"] = json!([
            { "type": "gauge", "max": 100, "per_step": 10, "per_hit": 1, "step_cap": 30,
              "spend": { "type": "full_smash",
                         "attack": { "preset": { "id": "slash", "args": [] } } } },
            { "type": "cull", "threshold": { "max_pct": 50 }, "steps": "smashes",
              "full_gauge": true,
              "effects": [
                  { "type": "gauge_fill_pct", "pct": 2 },
                  { "type": "elite_bonus", "below_pct": 30, "bonus_pct": 50 },
                  { "type": "x_elite_pct", "pct": 100 },
                  { "type": "x_vulnerable_pct", "pct": 30 },
                  { "type": "kill_vulnerable", "radius_px": 48, "pct": 20, "ticks": 120 }] }
        ]);
    }
    let expertise =
        Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("the expertise");
    let far = START_Y - 40_000;
    let mut waves: Vec<_> = (0..3)
        .map(|_| {
            wave(
                1,
                100,
                1,
                enemy(30_000, hold(START_X, far), json!([])),
                START_X,
                far,
            )
        })
        .collect();
    waves[0]["expertise"] = json!({ "hit": 0, "kill": 10 });
    let mut stage = armed(
        stage_full(18_000, Some(far_boss()), waves, vec![]),
        json!({ "preset": { "id": "giant_hammer" } }),
    );
    stage.sim_version = 2;
    let rewards = json!({ "rarities": rarities(), "rewards": [
        { "id": "reach", "rarity": "common", "effect": "range_pct", "amount": 30, "limit": 2 }
    ] });
    let slot = rune_slot(&rewards, 0);
    let parts = Parts {
        expertise: Some(expertise),
        expertise_points: 550,
        equip_runes: vec![(Rune::Explosion, slot)],
        ..Parts::default()
    };
    let mut e = equipped_in(&stage, rewards, parts, &[], 1);
    e.step(&[Input::default(), Default::default(), Default::default()]);
    e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
        .expect("the style pick");
    let mut culls = 0;
    let mut ticks = Vec::new();
    for tick in 1..=600u32 {
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            smash: tick % 50 == 3,
            ..Input::default()
        };
        ticks.push(counted3(|| {
            e.step(&[input, Default::default(), Default::default()])
        }));
        culls += e
            .events()
            .iter()
            .filter(|ev| matches!(ev, DomainEvent::Culled { .. }))
            .count();
    }
    (ticks, culls)
}

/// T1b for the spirit's five effects and its raise per smash: a run whose style names a gauge a
/// normal step fills, a spirit with the cooldown, press and size effects at every level and
/// `raise_per_smash` 2, a rune held, tapping and smashing over a crowd, calls the allocator never
/// after load. A guard, not a driver: the folds and reads touch state only, so it is green at once.
#[test]
fn the_spirit_effects_add_no_allocation_after_load() {
    // The first run of a process builds a shared status ID on its first stun: a run goes first.
    drop(spirit_effects_run());
    let (ticks, raised) = spirit_effects_run();
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(
        raised >= 2,
        "only {raised} full-gauge smashes raised the level"
    );
}

/// 600 ticks of the run above: each tick's allocator counts and how many ticks raised the level.
fn spirit_effects_run() -> (Vec<Allocs>, usize) {
    use crate::common::equip::{Parts, equipped_in, rune_slot};
    use crate::common::*;
    use serde_json::{Value, json};
    use stella_rain_core::expertise::Expertise;
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::rune::Rune;

    let mut file: Value = crate::before::expertise_file();
    file["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    let level = json!([
        { "type": "size_stack_cap", "stacks": 2 },
        { "type": "size_stack_ticks_pct", "pct": 50 },
        { "type": "size_stacks_per_hit", "stacks": 2 },
        { "type": "rune_cooldown_pct", "pct": 30 },
        { "type": "extra_presses", "presses": 2 }
    ]);
    for w in file["weapons"].as_array_mut().unwrap() {
        if w["weapon"] != "giant_hammer" {
            continue;
        }
        w["base"] = json!([]);
        for s in w["styles"].as_array_mut().unwrap() {
            s["stats"] = json!([]);
        }
        w["styles"][0]["kinds"] = json!([
            { "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
              "spend": { "type": "full_smash",
                         "attack": { "preset": { "id": "slash", "args": [] } } } },
            { "type": "spirit", "decay_ticks": 120, "raise_per_smash": 2,
              "levels": [level.clone(), level.clone(), level] }
        ]);
    }
    let expertise =
        Expertise::parse(file.to_string().as_bytes(), Versions::CURRENT).expect("the expertise");
    let far = START_Y - 40_000;
    let mut waves: Vec<_> = (0..3)
        .map(|_| {
            wave(
                1,
                100,
                1,
                enemy(1_000_000, hold(START_X, far), json!([])),
                START_X,
                far,
            )
        })
        .collect();
    waves[0]["expertise"] = json!({ "hit": 0, "kill": 10 });
    let mut stage = armed(
        stage_full(18_000, Some(far_boss()), waves, vec![]),
        json!({ "preset": { "id": "giant_hammer" } }),
    );
    stage.sim_version = 2;
    let rewards = json!({ "rarities": rarities(), "rewards": [
        { "id": "reach", "rarity": "common", "effect": "range_pct", "amount": 30, "limit": 2 }
    ] });
    let slot = rune_slot(&rewards, 0);
    let parts = Parts {
        expertise: Some(expertise),
        expertise_points: 550,
        equip_runes: vec![(Rune::Explosion, slot)],
        ..Parts::default()
    };
    let mut e = equipped_in(&stage, rewards, parts, &[], 1);
    e.step(&[Input::default(), Default::default(), Default::default()]);
    e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
        .expect("the style pick");
    let mut raised = 0;
    let mut ticks = Vec::new();
    for tick in 1..=600u32 {
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            smash: tick % 50 == 3,
            ..Input::default()
        };
        ticks.push(counted3(|| {
            e.step(&[input, Default::default(), Default::default()])
        }));
        raised += usize::from(
            e.events()
                .iter()
                .any(|ev| matches!(ev, DomainEvent::SpiritRaised { .. })),
        );
    }
    (ticks, raised)
}

/// D2: T1b for the spirit's surge, smash repeats and the repeat's size stack: a run whose first
/// style names a gauge a step fills, a spirit whose levels name `rune_surge`, four `smash_repeat`
/// entries and `repeat_size_stack` with a place repeat, a rune each, raised by real full-gauge
/// smashes, tapping and smashing over the mode's crowd, calls the allocator never after warm-up.
/// A run goes first: the first one builds shared IDs.
#[test]
fn the_surge_repeats_and_size_stack_add_no_allocation_after_load() {
    drop(surge_repeats_run(1));
    let (ticks, raised, hits) = surge_repeats_run(1);
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(raised >= 2, "only {raised} ticks raised a level");
    assert!(hits >= 50, "only {hits} hits landed");
}

/// D2 for a party of three: a party's tick allocates nothing, as the solo one does, so every
/// counted tick of the run is zero, with no control run.
#[test]
fn a_party_with_the_surge_repeats_and_size_stack_allocates_nothing_after_load() {
    drop(surge_repeats_run(3));
    let (ticks, raised, hits) = surge_repeats_run(3);
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(raised >= 2, "only {raised} ticks raised a level");
    assert!(hits >= 50, "only {hits} hits landed");
}

/// 1800 ticks of the run above, the last 600 counted (the run ledger's list of star picks grows
/// by doubling, at tick 1967 for this seed, which is not these effects): each counted tick's allocator counts, the
/// ticks that raised a level and the hits that landed in them.
fn surge_repeats_run(party: u8) -> (Vec<Allocs>, usize, usize) {
    use serde_json::{Value, json};
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::pack::Pack;
    use stella_rain_core::run_setup::RunSetup;
    use stella_rain_core::rune::Rune;

    let mut v: Value = serde_json::from_slice(crate::before::pack_bytes()).unwrap();
    v["expertise"]["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    // Every kinds list loses its gauge and spirit; the Sword's first style gets ours.
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    if k == "kinds" {
                        if let Some(a) = x.as_array_mut() {
                            a.retain(|k| k["type"] != "gauge" && k["type"] != "spirit");
                        }
                    }
                    strip(x);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v["expertise"]);
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    w["trees"][0]["weapon"]["size_stacks"] =
        json!({ "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 });
    let repeats: Vec<Value> = (1..=4)
        .map(|i| json!({ "after_ticks": 10 * i, "repeat_pct": 20 }))
        .collect();
    let level = json!([
        { "type": "rune_surge", "steps": [["main"], ["main", "main"]] },
        { "type": "smash_repeat", "repeats": repeats }
    ]);
    let own: Vec<Value> = vec![
        json!({ "type": "repeat", "step": "smashes", "anchor": "place",
                "after_ticks": 10, "repeat_pct": 50 }),
        json!({ "type": "repeat_size_stack" }),
    ];
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    w["base"] = json!([]);
    for s in w["styles"].as_array_mut().unwrap() {
        s["stats"] = json!([]);
    }
    w["styles"][0]["kinds"] = json!([
        { "type": "gauge", "max": 100, "per_step": 100, "step_cap": 100,
          "spend": { "type": "full_smash",
                     "attack": { "inline": [
                         { "kind": "wind_up", "ticks": 1 },
                         { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
                           "hit_box": { "type": "circle", "radius": 12000,
                                        "offset": { "forward": 0, "right": 0 } } },
                         { "kind": "recovery", "ticks": 6 }] } } },
        { "type": "spirit", "decay_ticks": 120, "raise_per_smash": 1,
          "levels": [level.clone(), level.clone(), level] }
    ]);
    w["styles"][0]["kinds"].as_array_mut().unwrap().extend(own);
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the pack loads");
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), party).expect("a run");
    let slot = crate::common::equip::rune_slot(&json!({}), 0);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.script_runes(me, &[Rune::Explosion]).expect("a rune");
        e.script_expertise(me, 550).expect("points");
    }
    e.step(&[Input::default(); 3]);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.act(
            me,
            EquipAction::Equip {
                item: 0,
                slot: u32::try_from(slot).unwrap(),
            },
        )
        .expect("the rune equips");
        e.act(me, EquipAction::TreePick { option: 0 })
            .expect("the style pick");
    }
    let (mut raised, mut hits) = (0, 0);
    let mut ticks = Vec::new();
    for tick in 1..=1800u32 {
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            smash: tick % 50 == 3,
            ..Input::default()
        };
        let c = counted3(|| e.step(&[input, input, input]));
        if tick > 1200 {
            ticks.push(c);
        }
        raised += usize::from(
            e.events()
                .iter()
                .any(|ev| matches!(ev, DomainEvent::SpiritRaised { .. })),
        );
        hits += e
            .events()
            .iter()
            .filter(|ev| matches!(ev, DomainEvent::Hit { .. }))
            .count();
    }
    (ticks, raised, hits)
}

/// D2: T1b for the counter's four extra effects: a run whose first Hammer style names a counter
/// bonus with `pull_round`, `fill_size_stacks`, `clear_bullets` and `fire_runes`, a rune held, size
/// stacks on the base tree, breakable orbs about and a crowd at the mode's cap, evading into the
/// crowd and pressing the dash branch again and again, calls the allocator never after warm-up. A
/// guard, not a driver: the payout touches state only. A run goes first: the first one builds
/// shared IDs.
#[test]
fn the_counter_effects_add_no_allocation_after_load() {
    drop(counter_effects_run(1, true));
    let (ticks, taken) = counter_effects_run(1, true);
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(taken >= 2, "only {taken} counters were taken");
}

/// D2 for a party of three: the guard compares tick for tick with the control party that names a
/// counter with none of the four effects (a party's tick allocates nothing itself).
#[test]
fn a_party_with_the_counter_effects_allocates_as_its_control_does() {
    drop(counter_effects_run(3, true));
    let (ticks, taken) = counter_effects_run(3, true);
    let (control, _) = counter_effects_run(3, false);
    assert!(taken >= 2, "only {taken} counters were taken");
    let sum = |t: &[Allocs]| {
        t.iter().fold((0, 0, 0), |a, c| {
            (a.0 + c.allocs, a.1 + c.reallocs, a.2 + c.frees)
        })
    };
    assert_eq!(sum(&ticks), sum(&control), "totals over the window");
    let apart: Vec<_> = ticks
        .iter()
        .zip(&control)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i + 1, *a, *b))
        .collect();
    assert_eq!(
        apart,
        vec![],
        "ticks that differ from the control's, (tick, run, control)"
    );
}

/// 1800 ticks of the run above, the last 600 counted: each counted tick's allocator counts and the
/// counters taken in the whole run. A buffer of 208 bytes grows once to 416 at tick 1174 in this
/// scenario when `fire_runes` runs beside another effect (no effect alone, nor the control, grows
/// it; the payout itself touches state only), so the window starts after it. The ledger of star
/// picks grows by doubling later, at tick 1967 for this seed.
fn counter_effects_run(party: u8, effects: bool) -> (Vec<Allocs>, usize) {
    use serde_json::{Value, json};
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::pack::Pack;
    use stella_rain_core::run_setup::RunSetup;
    use stella_rain_core::rune::Rune;

    let mut v: Value = serde_json::from_slice(crate::before::pack_bytes()).unwrap();
    v["expertise"]["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_hammer")
        .expect("the Hammer");
    w["trees"][0]["weapon"]["size_stacks"] =
        json!({ "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 });
    let list = if effects {
        json!([
            { "type": "refund_evade" },
            { "type": "pull_round", "radius_px": 96, "ticks": 12 },
            { "type": "fill_size_stacks" },
            { "type": "clear_bullets", "radius_px": 96 },
            { "type": "fire_runes" }
        ])
    } else {
        json!([{ "type": "refund_evade" }])
    };
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_hammer")
        .expect("the Hammer's expertise");
    w["base"] = json!([]);
    for s in w["styles"].as_array_mut().unwrap() {
        s["stats"] = json!([]);
    }
    w["styles"][0]["kinds"] = json!([
        { "type": "counter_bonus", "window_ticks": 60, "effects": list }
    ]);
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the pack loads");
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_hammer".into(),
        seed: 20_261_125,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), party).expect("a run");
    let slot = crate::common::equip::rune_slot(&json!({}), 0);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.script_runes(me, &[Rune::Explosion]).expect("a rune");
        e.script_expertise(me, 550).expect("points");
    }
    e.step(&[Input::default(); 3]);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.act(
            me,
            EquipAction::Equip {
                item: 0,
                slot: u32::try_from(slot).unwrap(),
            },
        )
        .expect("the rune equips");
        e.act(me, EquipAction::TreePick { option: 0 })
            .expect("the style pick");
    }
    let mut taken = 0;
    let mut ticks = Vec::new();
    for tick in 1..=1800u32 {
        // An evade, then the dash branch's press a few ticks on, again and again.
        let phase = tick % 30;
        let input = Input {
            evade: phase == 1,
            main: (6..9).contains(&phase),
            move_x: if phase < 20 { 60 } else { -60 },
            ..Input::default()
        };
        let c = counted3(|| e.step(&[input, input, input]));
        if tick > 1200 {
            ticks.push(c);
        }
        taken += e
            .events()
            .iter()
            .filter(|ev| matches!(ev, DomainEvent::CounterBonusTaken { .. }))
            .count();
    }
    (ticks, taken)
}

/// What `encore_run` names on the Sword's first style.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Encore {
    /// An encore on the smashes (a window of 70 ticks, skip 2, 25% faster, one wave press) with a
    /// `sweep_min_enemies` of 1: any swing that hits qualifies, so windows open, restart and run out.
    Plays,
    /// The same kind with a `sweep_min_enemies` no swing reaches (500): it never qualifies.
    Never,
    /// No encore, the key of `Plays` (the control of a run that plays).
    ControlOfPlays,
    /// No encore, the key of `Never` (the control of a run that never qualifies).
    ControlOfNever,
}

/// D3 and D4: 1800 ticks of a run on the Sword (a press factor on the base tree, the first style
/// naming `mode`), the last 600 counted: each counted tick's allocator counts, the ticks a window
/// opened in (its view reads one tick less than its whole length) and the ticks a combo started
/// deeper than the root's step in (a press from the root that reports a depth over 1 and is not a
/// normal combo's: the smash from the root reports depth 3).
fn encore_run(party: u8, mode: Encore) -> (Vec<Allocs>, usize, usize) {
    use serde_json::{Value, json};
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::pack::Pack;
    use stella_rain_core::run_setup::RunSetup;

    let mut v: Value = serde_json::from_slice(crate::before::pack_bytes()).unwrap();
    v["expertise"]["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    if k == "kinds" {
                        if let Some(a) = x.as_array_mut() {
                            a.retain(|k| k["type"] != "gauge" && k["type"] != "spirit");
                        }
                    }
                    strip(x);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v["expertise"]);
    let key = if matches!(mode, Encore::Plays | Encore::ControlOfPlays) {
        1
    } else {
        500
    };
    v["rules"]["sweep_min_enemies"] = json!(key);
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    w["trees"][0]["weapon"]["press_factor"] = json!({ "pct_per_press": 25 });
    let kinds = if matches!(mode, Encore::Plays | Encore::Never) {
        vec![
            json!({ "type": "encore", "step": "smashes", "skip_presses": 2, "ticks": 70,
            "speed_pct": 25, "wave_presses": 1 }),
        ]
    } else {
        vec![]
    };
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    w["base"] = json!([]);
    for s in w["styles"].as_array_mut().unwrap() {
        s["stats"] = json!([]);
    }
    w["styles"][0]["kinds"] = json!(kinds);
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the pack loads");
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), party).expect("a run");
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.script_expertise(me, 550).expect("points");
    }
    e.step(&[Input::default(); 3]);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.act(me, EquipAction::TreePick { option: 0 })
            .expect("the style pick");
    }
    let (mut opened, mut deep) = (0, 0);
    let mut ticks = Vec::new();
    for tick in 1..=1800u32 {
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            smash: tick % 50 == 3,
            ..Input::default()
        };
        let c = counted3(|| e.step(&[input, input, input]));
        if tick > 1200 {
            ticks.push(c);
        }
        let snap = e.snapshot();
        opened += usize::from(snap.players.iter().any(|p| {
            p.encore
                .is_some_and(|w| w.ticks == 70 && w.ticks_left == 69)
        }));
        deep += e
            .events()
            .iter()
            .filter(|ev| matches!(ev, DomainEvent::ComboStep { depth: 3.., .. }))
            .count();
    }
    (ticks, opened, deep)
}

/// D3: a solo run in which the window opens, restarts and runs out, the combo starts deeper and a
/// smash counts the wave presses, calls the allocator never after warm-up. A guard, not a driver:
/// the rule touches state only. A run goes first: the first one builds shared IDs.
#[test]
fn the_encore_adds_no_allocation_after_load() {
    drop(encore_run(1, Encore::Plays));
    let (ticks, opened, deep) = encore_run(1, Encore::Plays);
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(opened >= 2, "only {opened} windows opened");
    assert!(deep >= 1, "no combo started deep");
}

/// D2: a party of three whose styles name an encore and never qualify ticks like a control party
/// that names none, tick for tick: the guard is a zero delta against a control run. Expected green at once.
#[test]
fn a_party_with_an_encore_that_never_qualifies_allocates_as_its_control_does() {
    drop(encore_run(3, Encore::Never));
    let (ticks, opened, _) = encore_run(3, Encore::Never);
    let (control, _, _) = encore_run(3, Encore::ControlOfNever);
    assert_eq!(opened, 0, "it never qualifies");
    assert_eq!(ticks, control, "tick for tick");
}

/// D4: the run of D3 for a party of three equals its control's counts on every counted tick (a
/// party's tick allocates nothing itself), and windows opened in it.
#[test]
fn a_party_with_the_encore_playing_allocates_as_its_control_does() {
    drop(encore_run(3, Encore::Plays));
    let (ticks, opened, deep) = encore_run(3, Encore::Plays);
    let (control, _, _) = encore_run(3, Encore::ControlOfPlays);
    assert!(opened >= 2, "only {opened} windows opened");
    assert!(deep >= 1, "no combo started deep");
    let sum = |t: &[Allocs]| {
        t.iter().fold((0, 0, 0), |a, c| {
            (a.0 + c.allocs, a.1 + c.reallocs, a.2 + c.frees)
        })
    };
    assert_eq!(sum(&ticks), sum(&control), "totals over the window");
    let apart: Vec<_> = ticks
        .iter()
        .zip(&control)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i + 1, *a, *b))
        .collect();
    assert_eq!(
        apart,
        vec![],
        "ticks that differ from the control's, (tick, run, control)"
    );
}

/// What `down_run` names on the Sword's styles.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Down {
    /// The picked style names the knockdown steps on the smashes (the status outlasting by 60, a
    /// second hit at 50 percent on the smashes) and a down bonus of 50.
    Plays,
    /// The kinds sit on the Sword's second style while the first is picked: it never qualifies.
    Never,
    /// No style names any.
    Control,
}

/// D3 and D4: 1800 ticks of a run on the Sword, the last 600 counted: each counted tick's
/// allocator counts, the knockdowns reported, and the ticks a target took two hits in one tick
/// (a second hit lands the tick the swing's first does).
fn down_run(party: u8, mode: Down) -> (Vec<Allocs>, usize, usize) {
    use serde_json::{Value, json};
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::pack::Pack;
    use stella_rain_core::run_setup::RunSetup;

    let mut v: Value = serde_json::from_slice(crate::before::pack_bytes()).unwrap();
    v["expertise"]["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    if k == "kinds" {
                        if let Some(a) = x.as_array_mut() {
                            a.retain(|k| k["type"] != "gauge" && k["type"] != "spirit");
                        }
                    }
                    strip(x);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v["expertise"]);
    let kinds = vec![
        json!({ "type": "knockdown_steps", "steps": ["smashes"], "vulnerable_after": 60,
            "second_hit": { "steps": ["smashes"], "pct": 50 } }),
        json!({ "type": "down_bonus_pct", "pct": 50 }),
    ];
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    w["base"] = json!([]);
    for s in w["styles"].as_array_mut().unwrap() {
        s["stats"] = json!([]);
    }
    // Every step of the Sword's tree hits for 10 (the stats scale it), so a smash does not kill
    // what it hits: a knockdown needs a living enemy.
    fn weaken(node: &mut Value) {
        for key in ["main", "smash"] {
            if let Some(step) = node.get_mut(key) {
                step["attack"] = json!({ "inline": [
                    { "kind": "wind_up", "ticks": 4 },
                    { "kind": "active", "ticks": 3, "type": "slash", "damage": 10,
                      "hit_box": { "type": "circle", "radius": 20_000,
                                   "offset": { "forward": 0, "right": 0 } } },
                    { "kind": "recovery", "ticks": 8 }] });
                if let Some(next) = step.get_mut("next") {
                    weaken(next);
                }
            }
        }
    }
    let sword = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    weaken(&mut sword["trees"][0]["weapon"]["combo"]);
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    match mode {
        Down::Plays => w["styles"][0]["kinds"] = json!(kinds),
        Down::Never => w["styles"][1]["kinds"] = json!(kinds),
        Down::Control => {}
    }
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the pack loads");
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), party).expect("a run");
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.script_expertise(me, 550).expect("points");
    }
    e.step(&[Input::default(); 3]);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        e.act(me, EquipAction::TreePick { option: 0 })
            .expect("the style pick");
    }
    let (mut downed, mut doubled) = (0, 0);
    let mut ticks = Vec::new();
    for tick in 1..=1800u32 {
        // Walk toward the nearest enemy, so the swings reach the crowd.
        let (move_x, move_y) = {
            let snap = e.snapshot();
            let me = snap.players[0].at;
            snap.entities
                .iter()
                .filter(|x| x.kind == stella_rain_core::snapshot::EntityKind::Enemy)
                .min_by_key(|x| {
                    let (dx, dy) = (i64::from(x.at.x.0 - me.x.0), i64::from(x.at.y.0 - me.y.0));
                    dx * dx + dy * dy
                })
                .map_or((0, 0), |x| {
                    (
                        (x.at.x.0 - me.x.0).signum() as i8 * 60,
                        (x.at.y.0 - me.y.0).signum() as i8 * 60,
                    )
                })
        };
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            smash: tick % 50 == 3,
            move_x,
            move_y,
            ..Input::default()
        };
        let c = counted3(|| e.step(&[input, input, input]));
        if tick > 1200 {
            ticks.push(c);
        }
        downed += e
            .events()
            .iter()
            .filter(|ev| {
                matches!(ev, DomainEvent::StatusApplied { status, .. }
                    if status.as_str() == "knocked_down")
            })
            .count();
        let mut targets: Vec<_> = e
            .events()
            .iter()
            .filter_map(|ev| match ev {
                DomainEvent::Hit { target, .. } => Some(target.0),
                _ => None,
            })
            .collect();
        targets.sort_unstable();
        doubled += usize::from(targets.windows(2).any(|p| p[0] == p[1]));
    }
    (ticks, downed, doubled)
}

/// D3: a solo run in which a listed step knocks crowds down, the bonus applies, `vulnerable_after`
/// extends a status and a second hit lands, calls the allocator never after warm-up. A guard, not
/// a driver: the rules touch state only. A run goes first: the first one builds shared IDs.
#[test]
fn the_down_kinds_add_no_allocation_after_load() {
    drop(down_run(1, Down::Plays));
    let (ticks, downed, doubled) = down_run(1, Down::Plays);
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(downed >= 2, "only {downed} knockdowns");
    assert!(doubled >= 1, "no target took two hits in one tick");
}

/// D2: a party of three whose styles name the kinds and never qualify ticks like a control party
/// that names none, tick for tick: the guard is a zero delta against a control run. Expected green at once.
#[test]
fn a_party_with_down_kinds_that_never_qualify_allocates_as_its_control_does() {
    drop(down_run(3, Down::Never));
    let (ticks, downed, _) = down_run(3, Down::Never);
    let (control, control_downed, _) = down_run(3, Down::Control);
    assert_eq!(downed, control_downed, "it never qualifies");
    assert_eq!(ticks, control, "tick for tick");
}

/// D4: the run of D3 for a party of three equals its control's counts on every counted tick, and
/// knockdowns and second hits happened in it.
#[test]
fn a_party_with_the_down_kinds_playing_allocates_as_its_control_does() {
    drop(down_run(3, Down::Plays));
    let (ticks, downed, doubled) = down_run(3, Down::Plays);
    let (control, _, _) = down_run(3, Down::Control);
    assert!(downed >= 2, "only {downed} knockdowns");
    assert!(doubled >= 1, "no target took two hits in one tick");
    let sum = |t: &[Allocs]| {
        t.iter().fold((0, 0, 0), |a, c| {
            (a.0 + c.allocs, a.1 + c.reallocs, a.2 + c.frees)
        })
    };
    assert_eq!(sum(&ticks), sum(&control), "totals over the window");
    let apart: Vec<_> = ticks
        .iter()
        .zip(&control)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i + 1, *a, *b))
        .collect();
    assert_eq!(
        apart,
        vec![],
        "ticks that differ from the control's, (tick, run, control)"
    );
}

/// What `area_run` names on the Sword's first style.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Area {
    /// The style names an area bonus (33% longer, 20% wider, a proc of 100) and the first two
    /// steps name a lingering area each: areas open, pulse and end.
    Plays,
    /// The same areas with no area bonus (the control of a run that plays).
    ControlOfPlays,
    /// The style names the bonus but the only area is on a smash step the run never presses.
    Idle,
    /// No bonus, the same tree (the control of a run that never opens one).
    ControlOfIdle,
    /// The areas of `Plays` with no bonus, whose nodes name `opens_with_runes`; no rune is held,
    /// so the owed fire does nothing.
    Rider,
    /// `Rider` with the field off (its control).
    ControlOfRider,
    /// `Rider` with the Explosion rune equipped, so an owed fire starts a rune's attack.
    RiderRunes,
    /// `RiderRunes` with the field off (its control).
    ControlOfRiderRunes,
}

impl Area {
    fn plays(self) -> bool {
        matches!(
            self,
            Self::Plays
                | Self::ControlOfPlays
                | Self::Rider
                | Self::ControlOfRider
                | Self::RiderRunes
                | Self::ControlOfRiderRunes
        )
    }

    fn names_the_field(self) -> bool {
        matches!(self, Self::Rider | Self::RiderRunes)
    }

    fn holds_a_rune(self) -> bool {
        matches!(self, Self::RiderRunes | Self::ControlOfRiderRunes)
    }
}

/// D3 and D4: 1800 ticks of a run on the Sword (its first style naming `mode`), the last 600
/// counted: each counted tick's allocator counts, the ticks an area was added in and the hits.
fn area_run(party: u8, mode: Area) -> (Vec<Allocs>, usize, usize) {
    let (ticks, opened, hits, _) = area_run_full(party, mode);
    (ticks, opened, hits)
}

/// `area_run` and, besides, the counted window's hits that a rune's attack landed and the run's
/// final state hash.
fn area_run_full(party: u8, mode: Area) -> (Vec<Allocs>, usize, usize, (usize, u64)) {
    use serde_json::{Value, json};
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::pack::Pack;
    use stella_rain_core::run_setup::RunSetup;

    let mut v: Value = serde_json::from_slice(crate::before::pack_bytes()).unwrap();
    v["expertise"]["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    if k == "kinds" {
                        if let Some(a) = x.as_array_mut() {
                            a.retain(|k| k["type"] != "gauge" && k["type"] != "spirit");
                        }
                    }
                    strip(x);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v["expertise"]);
    let attack = |anchor: &str, proc: Option<u32>| {
        let mut node = json!({ "anchor": anchor, "ticks": 40, "rate_ticks": 10,
            "shape": { "type": "circle", "radius": 64 * 256 }, "damage_pct": 100 });
        if let Some(p) = proc {
            node["proc_pct"] = json!(p);
        }
        if mode.names_the_field() {
            node["opens_with_runes"] = json!(true);
        }
        json!({ "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "type": "strike", "ticks": 2, "linger": node,
              "hit_box": { "type": "circle", "radius": 40 * 256,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 3 }] })
    };
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    let tree = &mut w["trees"][0]["weapon"];
    if mode.plays() {
        tree["combo"]["main"]["attack"] = attack("place", None);
        tree["combo"]["main"]["next"]["main"]["attack"] = attack("player", Some(30));
    } else {
        tree["combo"]["smash"]["attack"] = attack("place", None);
    }
    let kinds = if matches!(mode, Area::Plays | Area::Idle) {
        vec![json!({ "type": "area_bonus", "ticks_pct": 33, "range_pct": 20, "proc_pct": 100 })]
    } else {
        vec![]
    };
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    w["base"] = json!([]);
    for s in w["styles"].as_array_mut().unwrap() {
        s["stats"] = json!([]);
    }
    w["styles"][0]["kinds"] = json!(kinds);
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the pack loads");
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), party).expect("a run");
    let rune_slot = crate::common::equip::rune_slot(&json!({}), 0);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        if mode.holds_a_rune() {
            e.script_runes(me, &[stella_rain_core::rune::Rune::Explosion])
                .expect("a rune");
        }
        e.script_expertise(me, 550).expect("points");
    }
    e.step(&[Input::default(); 3]);
    for i in 0..party {
        let me = PlayerIdx::new(i).expect("a slot");
        if mode.holds_a_rune() {
            e.act(
                me,
                EquipAction::Equip {
                    item: 0,
                    slot: u32::try_from(rune_slot).unwrap(),
                },
            )
            .expect("the rune equips");
        }
        e.act(me, EquipAction::TreePick { option: 0 })
            .expect("the style pick");
    }
    let (mut opened, mut hits, mut rune_hits) = (0, 0, 0);
    let mut before = 0;
    let mut ticks = Vec::new();
    for tick in 1..=1800u32 {
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            ..Input::default()
        };
        let c = counted3(|| e.step(&[input, input, input]));
        if tick > 1200 {
            ticks.push(c);
        }
        let now = e.snapshot().lingers.len();
        if tick > 1200 {
            opened += usize::from(now > before);
            hits += e
                .events()
                .iter()
                .filter(|ev| matches!(ev, DomainEvent::Hit { .. }))
                .count();
            rune_hits += e
                .events()
                .iter()
                .filter(|ev| matches!(ev, DomainEvent::Hit { rune: Some(_), .. }))
                .count();
        }
        before = now;
    }
    (ticks, opened, hits, (rune_hits, e.state_hash()))
}

/// D3: a solo run in which the style's areas open, pulse and end, opened before the window and in
/// it, calls the allocator never after warm-up. A guard, not a driver: the rule touches state
/// only. A run goes first: the first one builds shared IDs.
#[test]
fn the_area_bonus_adds_no_allocation_after_load() {
    drop(area_run(1, Area::Plays));
    let (ticks, opened, hits) = area_run(1, Area::Plays);
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(opened >= 2, "only {opened} areas opened in the window");
    assert!(hits >= 50, "only {hits} hits landed in the window");
}

/// D2: a party of three whose styles name the bonus and open no area ticks like a control party
/// that names none, tick for tick: the guard is a zero delta against a control run. Expected green at once.
#[test]
fn a_party_with_an_area_bonus_and_no_area_allocates_as_its_control_does() {
    drop(area_run(3, Area::Idle));
    let (ticks, opened, _) = area_run(3, Area::Idle);
    let (control, _, _) = area_run(3, Area::ControlOfIdle);
    assert_eq!(opened, 0, "no area opens");
    assert_eq!(ticks, control, "tick for tick");
}

/// D4: the run of D3 for a party of three equals its control's counts on every counted tick, where
/// the control opens the same areas with no bonus (so the delta isolates the bonus); the ticks
/// that differ are listed.
#[test]
fn a_party_with_the_area_bonus_playing_allocates_as_its_control_does() {
    drop(area_run(3, Area::Plays));
    let (ticks, opened, _) = area_run(3, Area::Plays);
    let (control, control_opened, _) = area_run(3, Area::ControlOfPlays);
    assert!(opened >= 2, "only {opened} areas opened in the window");
    assert!(control_opened >= 2, "the control opens areas too");
    let apart: Vec<_> = ticks
        .iter()
        .zip(&control)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i + 1, *a, *b))
        .collect();
    assert_eq!(
        apart,
        vec![],
        "ticks that differ from the control's, (tick, run, control)"
    );
}

/// A1: a solo run whose areas name `opens_with_runes` with no rune held (the owed fire does
/// nothing) allocates as its control does on every counted tick, tick for tick; areas opened in
/// the window. Expected green at once: the setter is one byte store.
#[test]
fn an_opening_that_owes_a_fire_allocates_as_its_control_does() {
    drop(area_run(1, Area::Rider));
    let (ticks, opened, _) = area_run(1, Area::Rider);
    let (control, control_opened, _) = area_run(1, Area::ControlOfRider);
    assert!(opened >= 2, "only {opened} areas opened in the window");
    assert_eq!(opened, control_opened);
    let apart: Vec<_> = ticks
        .iter()
        .zip(&control)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i + 1, *a, *b))
        .collect();
    assert_eq!(
        apart,
        vec![],
        "ticks that differ from the control's, (tick, run, control)"
    );
}

/// A2: the same for a party of three (the delta is against the control run).
#[test]
fn a_party_whose_openings_owe_a_fire_allocates_as_its_control_does() {
    drop(area_run(3, Area::Rider));
    let (ticks, opened, _) = area_run(3, Area::Rider);
    let (control, _, _) = area_run(3, Area::ControlOfRider);
    assert!(opened >= 2, "only {opened} areas opened in the window");
    let apart: Vec<_> = ticks
        .iter()
        .zip(&control)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i + 1, *a, *b))
        .collect();
    assert_eq!(
        apart,
        vec![],
        "ticks that differ from the control's, (tick, run, control)"
    );
}

/// A3: the fire itself: a solo run holding a rune, the field on against the control with it off:
/// every counted tick's counts are equal, the hashes differ (the fire changed the run) and rune
/// attacks landed more hits than the control's (a forced fire happened after an opening).
#[test]
fn the_forced_fire_after_an_opening_allocates_as_its_control_does() {
    drop(area_run_full(1, Area::RiderRunes));
    let (ticks, opened, _, (rune_hits, hash)) = area_run_full(1, Area::RiderRunes);
    let (control, _, _, (control_rune_hits, control_hash)) =
        area_run_full(1, Area::ControlOfRiderRunes);
    assert!(opened >= 2, "only {opened} areas opened in the window");
    assert_ne!(hash, control_hash, "the fire changed the run");
    assert!(
        rune_hits > control_rune_hits,
        "forced fires landed {rune_hits} rune hits, the control {control_rune_hits}"
    );
    let apart: Vec<_> = ticks
        .iter()
        .zip(&control)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i + 1, *a, *b))
        .collect();
    assert_eq!(
        apart,
        vec![],
        "ticks that differ from the control's, (tick, run, control)"
    );
}

/// D3: T1b for the accent's spin ring: a run whose Sword style names a beat and an accent with a
/// ring (240 px, so a crowd stands inside it), tapping and smashing over the mode's crowd, calls
/// the allocator never after warm-up, ticks that land the ring included. A run goes first: the
/// first one builds shared IDs.
#[test]
fn the_spin_ring_adds_no_allocation_after_load() {
    drop(spin_ring_run());
    let (ticks, rings, ring_ticks) = spin_ring_run();
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert!(rings >= 10, "only {rings} ring hits landed");
    assert!(ring_ticks >= 2, "only {ring_ticks} counted ticks rang");
}

/// 1800 ticks of the run above, the last 1200 counted: each counted tick's allocator counts, the
/// ring's hits (strike hits: the Sword's swings are slashes) and the counted ticks that had one.
fn spin_ring_run() -> (Vec<Allocs>, usize, usize) {
    use serde_json::{Value, json};
    use stella_rain_core::attack::DamageType;
    use stella_rain_core::event::DomainEvent;
    use stella_rain_core::id::PlayerIdx;
    use stella_rain_core::input::EquipAction;
    use stella_rain_core::pack::Pack;
    use stella_rain_core::run_setup::RunSetup;

    let mut v: Value = serde_json::from_slice(crate::before::pack_bytes()).unwrap();
    v["expertise"]["thresholds"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
    let w = v["expertise"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise");
    w["base"] = json!([]);
    for s in w["styles"].as_array_mut().unwrap() {
        s["stats"] = json!([]);
    }
    w["styles"][0]["kinds"] = json!([
        { "type": "beat", "period_ticks": 30, "window_ticks": 12, "snap_ticks": 6,
          "on_beat_pct": 20, "effects": [] },
        { "type": "accent", "every": 2, "counts": "on_beat", "range_pct": 60,
          "stagger_pct": 0, "effects": [
              { "type": "spin", "radius_px": 240, "damage_pct": 50, "damage_type": "strike" } ] }
    ]);
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the pack loads");
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), 1).expect("a run");
    e.script_expertise(PlayerIdx::SOLO, 550).expect("points");
    e.step(&[Input::default(); 3]);
    e.act(PlayerIdx::SOLO, EquipAction::TreePick { option: 0 })
        .expect("the style pick");
    let (mut rings, mut ring_ticks) = (0, 0);
    let mut ticks = Vec::new();
    for tick in 1..=1800u32 {
        let input = Input {
            main: tick % 7 == 0 && tick % 50 > 5,
            smash: tick % 50 == 3,
            ..Input::default()
        };
        let c = counted3(|| e.step(&[input, Default::default(), Default::default()]));
        let here = e
            .events()
            .iter()
            .filter(|ev| {
                matches!(
                    ev,
                    DomainEvent::Hit {
                        damage_type: Some(DamageType::Strike),
                        ..
                    }
                )
            })
            .count();
        rings += here;
        if tick > 600 {
            ticks.push(c);
            ring_ticks += usize::from(here > 0);
        }
    }
    (ticks, rings, ring_ticks)
}

/// A held evade rides and its ram pulses over the crowd: 200 ticks of a ride, its press and the
/// pulses of a ram that finds up to 32 foes, call the allocator never. The pack names the ride on
/// the Sword's base tree. A first ride goes before the counted one so every list has grown.
/// Ticks of crowd before the first ride, and between rides (the swarm kills a player left idle much
/// longer), kept short on purpose.
const WARM: u32 = 240;
const GAP: u32 = 30;

fn ride_run() -> (Vec<Allocs>, usize, usize) {
    use serde_json::{Value, json};
    use stella_rain_core::pack::Pack;
    use stella_rain_core::run_setup::RunSetup;

    let mut v: Value = serde_json::from_slice(crate::before::pack_bytes()).unwrap();
    let w = v["weapons"]["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    w["trees"][0]["weapon"]["ride"] = json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 240, "rate_ticks": 15, "damage_pct": 30 },
        "ends_on": ["stun"] });
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the pack loads");
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, pack.content(), 1).expect("a run");
    for _ in 0..WARM {
        e.step(&[Input::default(); 3]);
    }
    let held = Input {
        evade: true,
        ..Input::default()
    };
    let (mut ticks, mut ride_ticks, mut hits) = (Vec::new(), 0, 0);
    for round in 0..2 {
        for _ in 0..200u32 {
            let c = counted3(|| e.step(&[held, Input::default(), Input::default()]));
            let riding = e.snapshot().players[0].ride.is_some();
            if round == 1 {
                ticks.push(c);
                ride_ticks += usize::from(riding);
                hits += e
                    .events()
                    .iter()
                    .filter(|ev| matches!(ev, DomainEvent::Hit { source, .. } if source.0 == 0))
                    .count();
            }
        }
        for _ in 0..GAP {
            e.step(&[Input::default(); 3]);
        }
    }
    (ticks, ride_ticks, hits)
}

#[test]
fn a_ride_and_its_ram_add_no_allocation_after_load() {
    drop(ride_run());
    let (ticks, ride_ticks, hits) = ride_run();
    let grew: Vec<_> = ticks
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != pin(0, 0, 0))
        .map(|(i, c)| (i + 1, *c))
        .collect();
    assert_eq!(
        grew,
        vec![],
        "ticks that called the allocator, (tick, counts)"
    );
    assert_eq!(ride_ticks, 180, "the ride ran its whole length");
    assert!(hits >= 20, "only {hits} of the rider's hits landed");
}
