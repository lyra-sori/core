//! The instruction count of the worst areas tick (ADR-SIM-6): a party of three on the Yo-Yo's Echo
//! String with the lingering areas, the size stacks and the queued `place` repeats at their caps
//! (`bench_fixtures::areas_case`, `src/bench_fixtures/areas_case.rs` checks that). Counted under Valgrind, so the number is the
//! same on every run of a build; its budget is the key `worst_tick_areas` of `budgets.toml`.
//!
//! Run it with `cargo bench --bench worst_tick_areas`; it needs `valgrind` and
//! `iai-callgrind-runner` 0.16.1.

use iai_callgrind::{library_benchmark, library_benchmark_group, main};
use stella_rain_core::bench_fixtures::{self, Case};
use stella_rain_core::engine::Engine;

mod support;

#[library_benchmark]
// The warm-up and the written caps are the setup: they run before the count starts.
#[bench::worst_tick_areas(args = (bench_fixtures::worst_tick_areas()), teardown = support::forget_measured)]
fn worst_tick_areas(case: Case) -> Engine {
    support::tick(case)
}

library_benchmark_group!(
    name = worst_areas_group;
    benchmarks = worst_tick_areas
);

main!(library_benchmark_groups = worst_areas_group);
