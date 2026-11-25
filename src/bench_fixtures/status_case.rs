//! The worst status store (ADR-SIM-5, ADR-SIM-6, ADR-NET-1 point 5): the three-player
//! `worst_case` crowd with every enemy holding all 8 built-in statuses and all 6 content slots,
//! and the burst queue at its cap of 500. Shared by `benches/worst_tick_status.rs`, which counts
//! a tick and a rollback save of it, and the tests below and in `src/sim/state/`.

use super::party_case::Case;
use crate::engine::Engine;
use crate::input::Input;

/// The party of the case.
pub const PARTY: u8 = 3;

/// Ticks to run before the tick that is measured (that of the three-player worst-case tick).
pub const WARMUP_TICKS: u32 = 0;

/// The first tick `fill` runs before.
pub const CAPS_FROM: u32 = 0;

/// An engine `WARMUP_TICKS` ticks into the run, the joiners in, the stores written for the next tick.
pub fn warmed_up() -> Engine {
    todo!()
}

/// The three inputs of tick `tick`.
pub fn input(tick: u32) -> [Input; 3] {
    let _ = tick;
    todo!()
}

/// Writes the full stores and the full queue into the run, for the tick the engine plays next.
pub fn fill(engine: &mut Engine) {
    let _ = engine;
    todo!()
}

/// Plays tick `tick` (the engine's next): the stores written first, from `CAPS_FROM`.
pub fn step(engine: &mut Engine, tick: u32) {
    let _ = (engine, tick);
    todo!()
}

/// The worst status tick (`benches/worst_tick_status.rs`).
pub fn worst_tick_status() -> Case {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Run;
    use crate::limits::{MAX_BUILTIN_SLOTS, MAX_CONTENT_SLOTS, MAX_PENDING_BURSTS};

    fn caps_hold(e: &Engine) -> (usize, usize) {
        let Run::V2 { state, .. } = e.run() else {
            panic!("the live rules");
        };
        for (i, a) in state.enemies.iter().enumerate() {
            assert_eq!(
                a.statuses.builtin.len(),
                MAX_BUILTIN_SLOTS,
                "enemy {i} built-ins"
            );
            assert_eq!(
                a.statuses.content.len(),
                MAX_CONTENT_SLOTS,
                "enemy {i} content"
            );
            let mut rows: Vec<u8> = a.statuses.content.iter().map(|c| c.row).collect();
            rows.sort_unstable();
            rows.dedup();
            assert_eq!(rows.len(), MAX_CONTENT_SLOTS, "enemy {i} rows are distinct");
        }
        assert_eq!(state.status_bursts.len(), MAX_PENDING_BURSTS);
        (state.enemies.len(), state.status_bursts.len())
    }

    #[test]
    fn the_full_store_fixture_is_a_state_the_decoder_accepts() {
        let e = warmed_up();
        let (enemies, _) = caps_hold(&e);
        assert_eq!(enemies, usize::from(crate::bench_fixtures::enemy_cap()));
        let bytes = crate::savepoint::encode_state(&e);
        let mut fresh = e.clone();
        let (saved, ledger, counted, stats) = crate::savepoint::decode_state(&bytes, &fresh)
            .expect("the decoder accepts the fixture");
        fresh = fresh.with_saved(saved, ledger, counted, stats);
        assert_eq!(fresh.state_hash(), e.state_hash());
    }

    #[test]
    fn the_status_ticks_keep_the_caps() {
        let mut e = warmed_up();
        let (enemies, _) = caps_hold(&e);
        for tick in WARMUP_TICKS + 1..=WARMUP_TICKS + 60 {
            step(&mut e, tick);
            // Written for the tick after, as the next `step` will: the caps are what the
            // rules left plus what `fill` puts back, so check the rules did not thin the crowd.
            let Run::V2 { state, .. } = e.run() else {
                panic!("the live rules")
            };
            assert!(state.enemies.len() >= enemies, "the crowd at tick {tick}");
        }
        let mut next = e.clone();
        fill(&mut next);
        caps_hold(&next);
    }
}
