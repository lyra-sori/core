//! The worst status store (ADR-SIM-5, ADR-SIM-6, ADR-NET-1 point 5): the three-player
//! `worst_case` crowd with every enemy holding all 8 built-in statuses and all 6 content slots,
//! and the burst queue at its cap of 500. Shared by `benches/worst_tick_status.rs`, which counts
//! a tick and a rollback save of it, and the tests below and in `src/sim/state/`.
//!
//! No rule reads a content slot or the queue yet, so a play cannot fill them: the fixture writes
//! them into the run before each tick from `CAPS_FROM` (`fill`, through the crate-internal
//! `Engine::bench_run_mut`), the way `combat_case` writes its caps. The crowd is that of
//! `party_case::worst_tick_3p`: `worst_case`'s, warmed up for 420 ticks, with slots 1 and 2 joined.

use super::party_case::Case;
use super::worst_case;
use crate::engine::{Engine, Run};
use crate::id::{EntityId, PlayerIdx};
use crate::input::Input;
use crate::limits::{MAX_CONTENT_SLOTS, MAX_PENDING_BURSTS, MAX_STATUS_TABLE_ROWS};
use crate::sim::state::{ContentStatus, DotState, StatusBurst, StatusKind, StatusState};

/// The party of the case.
pub const PARTY: u8 = 3;

/// Ticks to run before the tick that is measured: those of the worst-case tick, then the joiners'
/// first press, then the measured tick (`party_case::worst_tick_3p`).
pub const WARMUP_TICKS: u32 = worst_case::WARMUP_TICKS + 1;

/// The first tick `fill` runs before: the crowd stands from about tick 210 (`worst_case::WAVES_AT`).
pub const CAPS_FROM: u32 = 300;

/// What a status the crowd does not already hold lasts, in ticks: far past the 60 the cases play.
const LONG: u32 = 600;

/// The rows the entries and the queued bursts take, cycled: `infection`, found by its ID, and the
/// rows past the end of the bundled table, which no rule reads. The case is the one it was when the
/// table held `infection` alone; the `mark` and `sleep` rows a Recorder world reads are left out
/// (a sleeping enemy ends the run, as a stun does).
fn rows() -> &'static [u8] {
    static ROWS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    ROWS.get_or_init(|| {
        let table = crate::statuses::Statuses::bundled().rows();
        let infection = table
            .iter()
            .position(|r| r.id.as_str() == "infection")
            .expect("the infection row");
        std::iter::once(infection)
            .chain(table.len()..MAX_STATUS_TABLE_ROWS)
            .map(|r| u8::try_from(r).expect("a row"))
            .collect()
    })
}

/// The row of the `n`th queued burst: the cycle of `MAX_STATUS_TABLE_ROWS - MAX_BUILTIN_SLOTS` (8)
/// bursts the case always had, `infection` first and the other seven on the rows past the table,
/// so the share of `infection` bursts (1 in 8) is what it was.
fn burst_row(rows: &[u8], n: usize) -> u8 {
    let k = n % (MAX_STATUS_TABLE_ROWS - crate::limits::MAX_BUILTIN_SLOTS);
    match k {
        0 => rows[0],
        _ => rows[1 + (k - 1) % (rows.len() - 1)],
    }
}

fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot of the party")
}

/// Main held on odd ticks: the input of slots 1 and 2.
fn tap(tick: u32) -> Input {
    Input {
        main: tick % 2 == 1,
        ..Input::default()
    }
}

/// The three inputs of tick `tick`: slot 0 as the worst-case tick, the others tapping Main.
pub fn input(tick: u32) -> [Input; 3] {
    [worst_case::input(tick), tap(tick), tap(tick)]
}

/// The status a kind gets when the crowd does not hold it: long, one stack; a damage-over-time kind
/// with the dot a stack would have.
fn builtin(kind: StatusKind, source: EntityId) -> StatusState {
    let dot = matches!(
        kind,
        StatusKind::Bleed | StatusKind::Poison | StatusKind::Burn | StatusKind::RepeatBleed
    )
    .then_some(DotState {
        damage: 1,
        damage_type: None,
        atk_up_pct: 0,
        type_bonus_pct: 0,
        interval: 4,
        next_in: 1,
    });
    StatusState {
        kind,
        source,
        remaining: LONG,
        total: LONG,
        stacks: 1,
        value_pct: 10,
        dot,
    }
}

/// Writes the full stores and the full queue into the run, for the tick the engine plays next:
/// on every enemy all 8 built-ins (what an enemy holds keeps its stacks and dot, the rest are
/// added, every duration set long) and 6 content entries on distinct `rows`; and the queue at
/// `MAX_PENDING_BURSTS`. Every value is inside the savepoint's decode bounds.
///
/// A stun on every enemy ends the stage on the first tick (one lethal hit on the main character),
/// so the played cases leave it out: 7 built-ins. `fill_full` writes all 8, for the cases that
/// play no tick after it (the ring saves, which copy the state).
pub fn fill(engine: &mut Engine) {
    fill_with(engine, false);
}

/// `fill` with all 8 built-ins on every enemy: a state to save, not to play on.
pub fn fill_full(engine: &mut Engine) {
    fill_with(engine, true);
}

fn fill_with(engine: &mut Engine, with_stun: bool) {
    let Run::V2 { state, .. } = engine.bench_run_mut() else {
        panic!("the live rules");
    };
    let applier = state.players.id(slot(0));
    let rows = rows();
    assert_eq!(rows.len(), MAX_CONTENT_SLOTS, "one row for each entry");
    for e in &mut state.enemies {
        let store = &mut e.statuses;
        for kind in StatusKind::ALL {
            if kind == StatusKind::Stun && !with_stun {
                continue;
            }
            match store.builtin.iter_mut().find(|s| s.kind == kind) {
                Some(s) => {
                    s.remaining = LONG;
                    s.total = LONG;
                }
                None => store.builtin.push(builtin(kind, applier)),
            }
        }
        store.content.clear();
        for &row in rows.iter().take(MAX_CONTENT_SLOTS) {
            store.content.push(ContentStatus {
                row,
                stacks: 1,
                variant: 0,
                source: applier,
                ticks_left: LONG,
                total: LONG,
                value_pct: 10,
                next_pulse: 4,
                power: 100,
            });
        }
    }
    let at = state
        .enemies
        .first()
        .map(|e| e.at)
        .expect("the crowd stands: `CAPS_FROM` is after it arrives");
    state.status_bursts.clear();
    for n in 0..MAX_PENDING_BURSTS {
        state.status_bursts.push(StatusBurst {
            applier,
            row: burst_row(rows, n),
            at,
            power: 1,
            radius: 32,
            damage_pct: 100,
            spread_count: 4,
            spread_radius: 32,
            spread_stacks: 1,
        });
    }
}

/// Plays tick `tick` (the engine's next): the stores written first, from `CAPS_FROM`.
pub fn step(engine: &mut Engine, tick: u32) {
    if tick >= CAPS_FROM {
        fill(engine);
    }
    engine.step(&input(tick));
}

/// An engine that has played tick `WARMUP_TICKS` (the worst-case warm-up, the joiners' first press),
/// slots 1 and 2 joined, with the stores written for the next tick: the measured tick,
/// `WARMUP_TICKS + 1`, whose inputs are `input(WARMUP_TICKS + 1)`.
pub fn warmed_up() -> Engine {
    let mut engine = worst_case::start();
    for tick in 1..=worst_case::WARMUP_TICKS {
        step(&mut engine, tick);
    }
    engine.join(slot(1)).expect("slot 1 joins");
    engine.join(slot(2)).expect("slot 2 joins");
    // The joiners' first press does nothing on the tick it is made, so it is made one tick early.
    step(&mut engine, worst_case::WARMUP_TICKS + 1);
    fill(&mut engine);
    engine
}

/// `warmed_up` with the stores written whole (`fill_full`): the engine the ring saves copy.
pub fn warmed_up_full() -> Engine {
    let mut engine = warmed_up();
    fill_full(&mut engine);
    engine
}

/// The worst status tick (`benches/worst_tick_status.rs`): the engine and the inputs of the tick
/// after the joiners' press.
pub fn worst_tick_status() -> Case {
    Case {
        engine: warmed_up(),
        inputs: input(WARMUP_TICKS + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Run;
    use crate::limits::{MAX_BUILTIN_SLOTS, MAX_CONTENT_SLOTS, MAX_PENDING_BURSTS};

    fn caps_hold(e: &Engine, builtins: usize) -> (usize, usize) {
        let Run::V2 { state, .. } = e.run() else {
            panic!("the live rules");
        };
        for (i, a) in state.enemies.iter().enumerate() {
            assert_eq!(a.statuses.builtin.len(), builtins, "enemy {i} built-ins");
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
        for (e, builtins) in [(warmed_up(), 7), (warmed_up_full(), MAX_BUILTIN_SLOTS)] {
            let (enemies, _) = caps_hold(&e, builtins);
            assert_eq!(enemies, usize::from(crate::bench_fixtures::enemy_cap()));
            let bytes = crate::savepoint::encode_state(&e);
            let fresh = e.clone();
            let (saved, ledger, counted, stats) = crate::savepoint::decode_state(&bytes, &fresh)
                .expect("the decoder accepts the fixture");
            let back = fresh.with_saved(saved, ledger, counted, stats);
            assert_eq!(back.state_hash(), e.state_hash());
            assert_eq!(crate::savepoint::encode_state(&back), bytes);
        }
    }

    #[test]
    fn the_status_ticks_keep_the_caps() {
        let mut e = warmed_up();
        let (enemies, _) = caps_hold(&e, 7);
        for tick in WARMUP_TICKS + 1..=WARMUP_TICKS + 60 {
            step(&mut e, tick);
            assert_eq!(
                e.outcome(),
                crate::engine::Outcome::Running,
                "the run at tick {tick}"
            );
            // The next `step` writes the stores again: the rules must not have thinned the crowd.
            let mut next = e.clone();
            fill(&mut next);
            let (now, queued) = caps_hold(&next, 7);
            assert!(now >= enemies, "the crowd at tick {tick}");
            assert_eq!(queued, MAX_PENDING_BURSTS);
        }
    }
}
