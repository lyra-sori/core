//! The size of the status store and what one rollback copy moves of it (ADR-SIM-5, ADR-SIM-6,
//! ADR-NET-1 point 5). Test code only: these pin what the store shipped with, so a field added
//! to it, or a copy that stops writing live entries only, moves a figure here first.

use super::*;
use crate::limits::{MAX_BUILTIN_SLOTS, MAX_CONTENT_SLOTS, MAX_PENDING_BURSTS};
use std::mem::size_of;

/// The bars of the store's budget: an enemy's store at most 520 bytes, 260 of them at most 133 KiB.
const PER_ENEMY_BAR: usize = 520;
const TOTAL_BAR: usize = 133 * 1024;

// The three-player worst-case engine (`party_case::worst_tick_3p`): 260 enemies, 4 companions and
// the boss's store (no parts), each enemy with bleed, poison and burn on it, and an empty queue.
// A live copy writes 14 B for a store with no status and 132 B more for each of those three
// (265 x 14 + 260 x 132 + the boss's three and the players' built-ins = 38,165); a whole copy
// writes 265 x 520 + 3 x 356 + the queue's reserved 500 x 28 = 152,868.
const PIN_ENEMIES: usize = 260;
const PIN_COMPANIONS: usize = 4;
const PIN_BOSS: usize = 1;
const PIN_COPIED: usize = 38_165;
const PIN_WHOLE: usize = 152_868;
/// The bytes of aura cooldowns in a store.
const COOLDOWN_BYTES: usize = AURA_SOURCES * crate::id::MAX_PLAYERS as usize;

#[test]
fn the_status_store_sizes_are_pinned() {
    assert_eq!(size_of::<StatusState>(), 44, "one built-in status");
    assert_eq!(size_of::<Builtins>(), 356, "the built-in list");
    assert_eq!(size_of::<BuiltinStore>(), 356, "a player's store");
    assert_eq!(size_of::<ContentStatus>(), 24, "one content status");
    let content = size_of::<crate::inline::InlineVec<ContentStatus, MAX_CONTENT_SLOTS>>();
    assert_eq!(content, 148, "the content list");
    assert_eq!(COOLDOWN_BYTES, 12);
    let store = size_of::<StatusStore>();
    assert_eq!(store, 520, "an enemy's store (bar {PER_ENEMY_BAR})");
    assert_eq!(
        store,
        // The knockdown's window (2 B) and the 2 B of padding that keep the store 4-aligned.
        size_of::<Builtins>() + content + COOLDOWN_BYTES + 4,
        "the store is its three parts, the knockdown's window and its padding"
    );
    assert_eq!(size_of::<StatusBurst>(), 28, "one queued burst");
    assert_eq!(MAX_PENDING_BURSTS * size_of::<StatusBurst>(), 14_000);
}

#[test]
fn the_store_of_the_pack_cap_is_inside_the_budget() {
    let cap = usize::from(crate::bench_fixtures::enemy_cap());
    assert_eq!(cap, 260);
    let store = size_of::<StatusStore>();
    assert!(
        store <= PER_ENEMY_BAR,
        "{store} B an enemy, bar {PER_ENEMY_BAR}"
    );
    assert_eq!(store * cap, 135_200);
    assert!(
        store * cap <= TOTAL_BAR,
        "{} B at {cap} enemies, bar {TOTAL_BAR}",
        store * cap
    );
}

fn status(kind: StatusKind) -> StatusState {
    StatusState {
        kind,
        remaining: 100,
        total: 100,
        stacks: 1,
        ..StatusState::default()
    }
}

fn content(row: u8) -> ContentStatus {
    ContentStatus {
        row,
        stacks: 1,
        ticks_left: 10,
        total: 10,
        power: 5,
        ..ContentStatus::default()
    }
}

/// A store holding the first `b` kinds and `c` content rows.
fn store(b: usize, c: usize) -> StatusStore {
    let mut s = StatusStore::default();
    for kind in StatusKind::ALL.into_iter().take(b) {
        s.builtin.push(status(kind));
    }
    for i in 0..c {
        s.content
            .push(content(u8::try_from(MAX_BUILTIN_SLOTS + i).expect("a row")));
    }
    s
}

/// The bytes a live copy of `s` writes: the two length bytes, the live entries and the cooldowns.
pub(crate) fn copied_bytes(s: &StatusStore) -> usize {
    2 + size_of::<StatusState>() * s.builtin.len()
        + size_of::<ContentStatus>() * s.content.len()
        + COOLDOWN_BYTES
}

/// What a player's live copy writes: the length byte and the live built-ins.
pub(crate) fn copied_bytes_player(s: &BuiltinStore) -> usize {
    1 + size_of::<StatusState>() * s.builtin.len()
}

/// A store full of entries of other kinds and rows, to copy over.
fn sentinel() -> StatusStore {
    let mut s = StatusStore::default();
    for kind in StatusKind::ALL.into_iter().rev() {
        let mut st = status(kind);
        st.remaining = 7777;
        s.builtin.push(st);
    }
    for i in 0..MAX_CONTENT_SLOTS {
        s.content
            .push(content(60 - u8::try_from(i).expect("a row")));
    }
    s.builtin.clear();
    s.content.clear();
    s
}

#[test]
fn a_live_copy_moves_the_live_slots_only() {
    assert_eq!(copied_bytes(&store(0, 0)), 14);
    assert_eq!(copied_bytes(&store(8, 6)), 510);
    assert_eq!(copied_bytes(&store(2, 1)), 14 + 88 + 24);
    for (b, c) in [(0, 0), (2, 1), (8, 6), (8, 0), (0, 6)] {
        let src = store(b, c);
        let mut dst = sentinel();
        let (kept_b, kept_c) = (
            dst.builtin.dead_slots().to_vec(),
            dst.content.dead_slots().to_vec(),
        );
        dst.clone_from(&src);
        assert_eq!(dst, src);
        // The places past the live ones still hold what was there: the bytes moved are the
        // helper's, no more.
        assert_eq!(dst.builtin.dead_slots(), &kept_b[b..], "built-ins of {b}");
        assert_eq!(dst.content.dead_slots(), &kept_c[c..], "content of {c}");
    }
    let empty = BuiltinStore::default();
    let mut full = BuiltinStore::default();
    for kind in StatusKind::ALL {
        full.builtin.push(status(kind));
    }
    assert_eq!(copied_bytes_player(&empty), 1);
    assert_eq!(copied_bytes_player(&full), 353);
    let cap = usize::from(crate::bench_fixtures::enemy_cap());
    assert_eq!(cap * copied_bytes(&store(0, 0)), 3_640);
    assert_eq!(cap * copied_bytes(&store(8, 6)), 132_600);
}

/// The live-copy bytes of every store of `e` and of its burst queue.
pub(crate) fn engine_copied_bytes(e: &crate::engine::Engine) -> usize {
    let crate::engine::Run::V2 { state, .. } = e.run() else {
        panic!("the live rules");
    };
    let mut total = state
        .enemies
        .iter()
        .map(|a| copied_bytes(&a.statuses))
        .sum::<usize>();
    total += state
        .companions
        .iter()
        .map(|a| copied_bytes(&a.statuses))
        .sum::<usize>();
    if let Some(boss) = &state.boss {
        total += copied_bytes(&boss.statuses);
        total += boss
            .parts
            .iter()
            .map(|p| copied_bytes(&p.statuses))
            .sum::<usize>();
    }
    for p in 0..state.players.len() {
        let me = crate::id::PlayerIdx::new(u8::try_from(p).expect("a slot")).expect("a slot");
        total += copied_bytes_player(&state.players[me].statuses);
    }
    total + state.status_bursts.len() * size_of::<StatusBurst>()
}

/// What a whole copy of the same stores writes: their size, and the queue's capacity.
pub(crate) fn engine_whole_bytes(e: &crate::engine::Engine) -> usize {
    let crate::engine::Run::V2 { state, .. } = e.run() else {
        panic!("the live rules");
    };
    let mut total = size_of::<StatusStore>() * state.enemies.len();
    total += size_of::<StatusStore>() * state.companions.len();
    if let Some(boss) = &state.boss {
        total += size_of::<StatusStore>() * (1 + boss.parts.len());
    }
    total += size_of::<BuiltinStore>() * state.players.len();
    total + state.status_bursts.capacity() * size_of::<StatusBurst>()
}

/// The stores and the queue of the three-player worst-case engine, counted: (enemies, companions,
/// boss stores with parts, players, queued bursts).
fn engine_stores(e: &crate::engine::Engine) -> (usize, usize, usize, usize, usize) {
    let crate::engine::Run::V2 { state, .. } = e.run() else {
        panic!("the live rules");
    };
    let boss = state.boss.as_ref().map_or(0, |b| 1 + b.parts.len());
    (
        state.enemies.len(),
        state.companions.len(),
        boss,
        state.players.len(),
        state.status_bursts.len(),
    )
}

#[test]
fn a_rollback_copy_at_three_players_moves_this_many_store_bytes() {
    let e = crate::bench_fixtures::party_case::worst_tick_3p().engine;
    let (enemies, companions, boss, players, queued) = engine_stores(&e);
    assert_eq!((enemies, players, queued), (PIN_ENEMIES, 3, 0));
    assert_eq!((companions, boss), (PIN_COMPANIONS, PIN_BOSS));
    let copied = engine_copied_bytes(&e);
    let whole = engine_whole_bytes(&e);
    assert_eq!(
        copied, PIN_COPIED,
        "live-copy bytes of the stores and the queue"
    );
    assert_eq!(
        whole, PIN_WHOLE,
        "whole-copy bytes of the same stores and the queue's capacity"
    );
    assert!(copied < whole, "a live copy writes less than a whole one");
}

// The full-store fixture (`status_case`): every enemy holds 8 built-ins and 6 content entries and
// the queue 500 entries. Pinned from the run: 260 x 510 B for the enemies (132,600), the queue's
// 500 x 28 (14,000), and 205 B for the 4 companions, the boss and the players. The whole copy is
// the same as above: the stores have one size, and the queue was reserved at 500 already.
const PIN_FULL_COPIED: usize = 146_805;
const PIN_FULL_WHOLE: usize = 152_868;

#[test]
fn a_full_store_rollback_copy_moves_the_pinned_bytes() {
    let e = crate::bench_fixtures::status_case::warmed_up_full();
    let copied = engine_copied_bytes(&e);
    let whole = engine_whole_bytes(&e);
    assert_eq!(
        copied, PIN_FULL_COPIED,
        "live-copy bytes with every slot full"
    );
    assert_eq!(whole, PIN_FULL_WHOLE, "whole-copy bytes of the same stores");
    assert!(copied < whole);
    let (enemies, _, _, _, queued) = engine_stores(&e);
    assert_eq!((enemies, queued), (260, 500));
}
