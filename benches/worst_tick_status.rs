//! The instruction count of the worst status store (ADR-SIM-5, ADR-SIM-6, ADR-NET-1 point 5):
//! the three-player `worst_tick_3p` crowd with every enemy's built-in slots and its 6 content
//! slots full and the burst queue at its cap of 500 (`bench_fixtures::status_case`). Three cases:
//! `worst_tick_status` is one tick of it (7 built-ins: a stun on every enemy fails the stage on the
//! first tick); `status_save_full` is a `CloneRing` save of the whole store (all 8 built-ins) into
//! an empty ring, a first fill (`Engine::clone`); `status_resave_full` is a save into a reused slot
//! of a ring that has filled (`Engine::clone_from`: live entries only). A save must cost less than
//! a whole copy, so the second is below the first (ADR-NET-1 point 5).
//!
//! Counted under Valgrind, so the number is the same on every run of a build; its budget key
//! `worst_tick_status` of `budgets.toml` comes in its own change (until then it is `UNBUDGETED` in
//! `tests/bench_teardown.rs`). Run it with `cargo bench --bench worst_tick_status`; it
//! needs `valgrind` and `iai-callgrind-runner` 0.16.1.

use iai_callgrind::{library_benchmark, library_benchmark_group, main};
use stella_rain_core::bench_fixtures::party_case::{self, Case};
use stella_rain_core::bench_fixtures::{self, status_case};
use stella_rain_core::engine::Engine;
use stella_rain_net::save::{CloneRing, Save};

mod support;

/// The ring of the save cases: the capacity of `rollback_session`'s.
const RING_CAPACITY: usize = 5;

#[library_benchmark]
// The warm-up and the written stores are the setup: they run before the count starts.
#[bench::worst_tick_status(args = (bench_fixtures::worst_tick_status()), teardown = support::forget_measured)]
fn worst_tick_status(case: Case) -> Engine {
    party_case::tick(case)
}

/// The measured body of the save cases: one save of the engine into the ring, both handed back.
#[inline]
fn save_once((mut ring, engine): (CloneRing, Engine)) -> (CloneRing, Engine) {
    ring.save(engine.tick(), &engine);
    (ring, engine)
}

/// A ring that has filled once with the engine at the `RING_CAPACITY` ticks before its own: the
/// next save lands on the oldest slot, reused in place.
fn full_ring() -> (CloneRing, Engine) {
    let engine = status_case::warmed_up_full();
    let mut ring = CloneRing::new(RING_CAPACITY);
    let tick = engine.tick();
    let held = u32::try_from(RING_CAPACITY).expect("a small capacity");
    for back in (1..=held).rev() {
        ring.save(tick - back, &engine);
    }
    (ring, engine)
}

#[library_benchmark]
#[bench::status_save_full(
    args = ((CloneRing::new(RING_CAPACITY), status_case::warmed_up_full())),
    teardown = support::forget_measured
)]
fn status_save_full(case: (CloneRing, Engine)) -> (CloneRing, Engine) {
    save_once(case)
}

#[library_benchmark]
#[bench::status_resave_full(args = (full_ring()), teardown = support::forget_measured)]
fn status_resave_full(case: (CloneRing, Engine)) -> (CloneRing, Engine) {
    save_once(case)
}

library_benchmark_group!(
    name = worst_tick_status_group;
    benchmarks = worst_tick_status, status_save_full, status_resave_full
);

main!(library_benchmark_groups = worst_tick_status_group);
