//! `Clone::clone_from` on the engine and its mutable state copies exactly what `clone` does, into a
//! slot that already holds an engine, whatever that slot held.

use super::*;
use crate::bench_fixtures::{combat_case, equip_case, party_case};
use crate::id::PlayerIdx;

/// The engines the copy is tried on: the three-player equipment run and the dense party minute,
/// both at tick 9,834 (`EQUIP_PEAK_TICK`, `PEAK_TICK_3P`).
fn cases() -> Vec<(&'static str, Engine)> {
    vec![
        ("equip", equip_case::saved()),
        ("party", party_case::saved()),
    ]
}

pub(super) fn step_n(engine: &mut Engine, ticks: u32) {
    for _ in 0..ticks {
        engine.step(&party_case::minute_inputs(engine.tick()));
    }
}

/// Everything an engine shows from outside, as one string, so a mismatch names the field.
pub(super) fn shown(engine: &Engine) -> String {
    format!(
        "hash {} tick {} present {} snapshot {:?} events {:?} caps {:?} ledger {:?} stats {:?}",
        engine.state_hash(),
        engine.tick(),
        engine.present(),
        engine.snapshot(),
        engine.events(),
        engine.caps(),
        engine.ledger(),
        engine.player_stats(),
    )
}

/// `slot` and `reference` step 20 ticks on the same inputs and agree at every one.
pub(super) fn same_for_20_ticks(slot: &mut Engine, reference: &mut Engine, why: &str) {
    for _ in 0..20 {
        let inputs = party_case::minute_inputs(reference.tick());
        slot.step(&inputs);
        reference.step(&inputs);
        assert_eq!(
            slot.state_hash(),
            reference.state_hash(),
            "{why}: tick {}",
            reference.tick()
        );
    }
    assert_eq!(shown(slot), shown(reference), "{why}: after 20 ticks");
}

#[test]
fn clone_from_equals_clone_and_steps_the_same() {
    for (name, engine) in cases() {
        // A slot made by a clone and stepped on, so that every list differs in length.
        let mut slot = engine.clone();
        step_n(&mut slot, 30);
        assert_ne!(slot.state_hash(), engine.state_hash(), "{name}: differs");
        slot.clone_from(&engine);
        let mut reference = engine.clone();
        assert_eq!(shown(&slot), shown(&reference), "{name}: copied");
        same_for_20_ticks(&mut slot, &mut reference, name);
    }
}

#[test]
fn clone_from_copies_a_shorter_and_a_longer_source() {
    for (name, engine) in cases() {
        let mut earlier = engine.clone();
        let mut later = engine.clone();
        step_n(&mut later, 30);
        // The slot is the engine itself: the source is 30 ticks behind, then 30 ticks ahead.
        let mut slot = engine.clone();
        step_n(&mut slot, 15);
        for (source, how) in [(&engine, "behind"), (&later, "ahead")] {
            slot.clone_from(source);
            assert_eq!(shown(&slot), shown(source), "{name}: source {how}");
        }
        let mut slot = later.clone();
        slot.clone_from(&engine);
        assert_eq!(shown(&slot), shown(&engine), "{name}: back to the start");
        same_for_20_ticks(&mut slot, &mut earlier, name);
    }
}

#[test]
fn clone_from_restores_presence() {
    let one = PlayerIdx::new(1).unwrap();
    let two = PlayerIdx::new(2).unwrap();
    for (name, engine) in cases() {
        let mut slot = engine.clone();
        slot.leave(two).expect("slot 2 leaves");
        step_n(&mut slot, 5);
        slot.leave(one).expect("slot 1 leaves");
        slot.join(two).expect("slot 2 rejoins");
        assert_ne!(slot.present(), engine.present(), "{name}: the mask moved");
        slot.clone_from(&engine);
        let mut reference = engine.clone();
        assert_eq!(slot.present(), reference.present(), "{name}: the mask");
        assert_eq!(shown(&slot), shown(&reference), "{name}: presence copied");
        same_for_20_ticks(&mut slot, &mut reference, name);

        // And the other way: the source is the one that left and rejoined.
        let mut source = engine.clone();
        source.leave(two).expect("slot 2 leaves");
        step_n(&mut source, 5);
        source.join(two).expect("slot 2 rejoins");
        let mut slot = engine.clone();
        slot.clone_from(&source);
        assert_eq!(shown(&slot), shown(&source), "{name}: source's presence");
        same_for_20_ticks(&mut slot, &mut source, name);
    }
}

fn solo(sim_version: u32) -> Engine {
    let setup = RunSetup {
        sim_version,
        mode: "time_limit".into(),
        seed: 7,
        ..RunSetup::default()
    };
    // The frozen rules play the pack they were released with.
    if sim_version == 1 {
        Engine::start_with(&setup, super::copy_tests::v1_pack().content())
    } else {
        Engine::start(&setup)
    }
    .expect("the run starts")
}

#[test]
fn clone_from_across_rules_versions() {
    let mut frozen = solo(1);
    let mut live = solo(2);
    step_n(&mut frozen, 40);
    step_n(&mut live, 25);
    assert_eq!(frozen.version(), 1);
    assert_eq!(live.version(), 2);

    // V1 from V1, stepped differently.
    let mut slot = solo(1);
    step_n(&mut slot, 10);
    slot.clone_from(&frozen);
    let mut reference = frozen.clone();
    assert_eq!(shown(&slot), shown(&reference), "v1 from v1");
    same_for_20_ticks(&mut slot, &mut reference, "v1 from v1");

    // V2 into a V1 slot, and V1 into a V2 slot.
    let mut slot = frozen.clone();
    slot.clone_from(&live);
    assert_eq!(slot.version(), 2);
    let mut reference = live.clone();
    assert_eq!(shown(&slot), shown(&reference), "v2 into v1");
    same_for_20_ticks(&mut slot, &mut reference, "v2 into v1");

    let mut slot = live.clone();
    slot.clone_from(&frozen);
    assert_eq!(slot.version(), 1);
    let mut reference = frozen.clone();
    assert_eq!(shown(&slot), shown(&reference), "v1 into v2");
    same_for_20_ticks(&mut slot, &mut reference, "v1 into v2");
}

#[test]
fn the_source_of_a_copy_is_unchanged() {
    for (name, engine) in cases() {
        let before = shown(&engine);
        let mut slot = engine.clone();
        step_n(&mut slot, 30);
        slot.clone_from(&engine);
        step_n(&mut slot, 10);
        assert_eq!(shown(&engine), before, "{name}");
    }
}

/// Every heap-owning type of the engine's mutable state writes `clone` and `clone_from` by hand,
/// each field named: a field added later does not compile until the copy handles it.
#[test]
fn every_heap_owning_type_names_each_field_in_its_copy() {
    let state = [
        include_str!("../sim/state.rs"),
        include_str!("../sim/state/status.rs"),
        include_str!("../sim/state/orbs_zones.rs"),
        include_str!("../sim/state/attack_run.rs"),
        include_str!("../sim/state/foes.rs"),
        include_str!("../sim/state/player_state.rs"),
        include_str!("../sim/state/players.rs"),
        include_str!("../sim/state/progress.rs"),
        include_str!("../sim/state/run.rs"),
    ]
    .concat();
    let state = state.as_str();
    let types: [(&str, &str); 21] = [
        ("State", state),
        ("Horde", state),
        ("ExpertiseGauge", state),
        ("StarField", state),
        ("Offers", state),
        ("Progress", state),
        ("Career", state),
        ("Players", state),
        ("PlayerState", state),
        ("BossState", state),
        ("AgentState", state),
        ("ShrineState", state),
        ("ZoneState", state),
        ("AttackRun", state),
        ("MoveIndex", state),
        ("Equipment", include_str!("../sim/equipment.rs")),
        ("Scratch", include_str!("../sim/scratch.rs")),
        ("RunLedger", include_str!("../ledger.rs")),
        ("Counted", include_str!("../ledger.rs")),
        ("Run", include_str!("run.rs")),
        ("Engine", include_str!("mod.rs")),
    ];
    for (name, source) in types {
        let head = format!("impl Clone for {name} {{");
        let start = source
            .find(&head)
            .unwrap_or_else(|| panic!("`{head}` is not written by hand"));
        let body = &source[start..];
        let end = body.find("\n}\n").expect("the impl ends");
        let body = &body[..end];
        assert!(
            body.contains("fn clone_from("),
            "{name} has no `clone_from`"
        );
        assert!(body.contains("fn clone("), "{name} has no `clone`");
        for line in body.lines() {
            let code = line.split("//").next().unwrap_or("");
            for rest in [", ..", " .. }", "..}", "..Default"] {
                assert!(
                    !code.contains(rest),
                    "{name}: a rest pattern in a copy: `{}`",
                    line.trim()
                );
            }
        }
    }
}

#[test]
fn the_swing_record_is_copied_and_its_buffer_kept() {
    use crate::id::EntityId;
    let ids = |n: u32| -> Vec<EntityId> { (3..3 + n).map(EntityId).collect() };
    let slots: Vec<PlayerIdx> = (0..3).filter_map(PlayerIdx::new).collect();
    let mut source = party_case::saved();
    let mut target = party_case::saved();
    let (Run::V2 { state: src, .. }, Run::V2 { state: dst, .. }) =
        (source.run_mut(), target.run_mut())
    else {
        panic!("the live rules");
    };
    let present: Vec<PlayerIdx> = slots
        .iter()
        .copied()
        .filter(|i| src.players.mask() >> i.get() & 1 == 1)
        .collect();
    assert!(!present.is_empty());
    for &i in &present {
        src.players[i].sweep_hits = ids(500);
    }
    dst.clone_from(src);
    for &i in &present {
        assert_eq!(src.players[i].sweep_hits, dst.players[i].sweep_hits);
    }
    let copy = src.clone();
    for &i in &present {
        assert_eq!(copy.players[i].sweep_hits, src.players[i].sweep_hits);
    }
    for &i in &present {
        src.players[i].sweep_hits.clear();
    }
    dst.clone_from(src);
    for &i in &present {
        assert!(dst.players[i].sweep_hits.is_empty());
        assert!(dst.players[i].sweep_hits.capacity() >= 500);
    }
}

/// The burst queue's buffer is reserved at load, filling it to the engine's ceiling never
/// reallocates (so a full queue costs no allocation: the pointer and capacity stay), and a
/// `clone_from` into a slot keeps the slot's buffer (ADR-SIM-5 point 4, ADR-SIM-6).
#[test]
fn the_burst_queue_is_reserved_fills_without_allocating_and_keeps_its_buffer_on_clone_from() {
    use crate::limits::MAX_PENDING_BURSTS;
    use crate::sim::state::StatusBurst;
    for (name, engine) in cases() {
        let live = |e: &Engine| {
            let q = &e.run.live().status_bursts;
            (q.capacity(), q.as_ptr())
        };
        assert!(
            live(&engine).0 >= MAX_PENDING_BURSTS,
            "{name}: reserved at setup"
        );

        let mut slot = engine.clone();
        let (capacity, buffer) = live(&slot);
        assert!(
            capacity >= MAX_PENDING_BURSTS,
            "{name}: reserved after a clone"
        );
        let burst = StatusBurst::default();
        slot.run
            .live_mut()
            .status_bursts
            .extend(std::iter::repeat_n(burst, MAX_PENDING_BURSTS));
        assert_eq!(
            live(&slot),
            (capacity, buffer),
            "{name}: filling {MAX_PENDING_BURSTS} entries reallocated"
        );
        // A copy from a state with an empty queue empties it and keeps the buffer.
        slot.clone_from(&engine);
        assert!(slot.run.live().status_bursts.is_empty(), "{name}");
        assert_eq!(
            live(&slot),
            (capacity, buffer),
            "{name}: clone_from kept the buffer"
        );
    }
}

/// The knockdown's second-hit window sits in the status store: `clone_from` over a store that
/// holds another window copies the source's, and a copy of it equals the source (ADR-SIM-5 point 4).
#[test]
fn a_store_clone_from_copies_the_knockdown_window() {
    use crate::sim::state::StatusStore;
    let mut src = StatusStore {
        exposed: 90,
        ..StatusStore::default()
    };
    let mut dst = StatusStore {
        exposed: 5,
        ..StatusStore::default()
    };
    dst.clone_from(&src);
    assert_eq!(dst.exposed, 90, "clone_from over a store holding 5");
    assert_eq!(src.clone().exposed, 90, "clone");
    src.exposed = 0;
    dst.clone_from(&src);
    assert_eq!(dst.exposed, 0, "and back to none");
}

/// An agent in which every field is non-default and distinct: three built-ins, two content
/// entries, the aura cooldowns, a knockdown window of 90 and every `Option` set.
fn full_agent() -> crate::sim::state::AgentState {
    use super::hash_coverage_live_tests::{agent, content_status, status};
    use crate::sim::state::StatusKind;
    let mut a = agent();
    a.statuses.builtin.push(crate::sim::state::StatusState {
        kind: StatusKind::Poison,
        remaining: 9,
        total: 15,
        stacks: 3,
        value_pct: 17,
        source: crate::id::EntityId(31),
        ..status()
    });
    a.statuses.builtin.push(crate::sim::state::StatusState {
        kind: StatusKind::Slow,
        remaining: 11,
        total: 25,
        stacks: 4,
        value_pct: 27,
        source: crate::id::EntityId(32),
        ..status()
    });
    a.statuses.content.push(crate::sim::state::ContentStatus {
        row: 12,
        ticks_left: 77,
        ..content_status()
    });
    a.statuses.exposed = 90;
    a.orbit_angle = -13;
    a
}

macro_rules! assert_fields {
    ($got:expr, $want:expr) => {{
        let (g, w) = (&$got, &$want);
        // Names every field, no `..`: a field added later does not compile until it is asserted.
        let crate::sim::state::AgentState {
            id: _,
            def: _,
            kind: _,
            key: _,
            at: _,
            hp: _,
            max_hp: _,
            defence: _,
            age: _,
            rules: _,
            statuses: _,
            aggro: _,
            order: _,
            orbit_angle: _,
            crowded: _,
            burst: _,
            stun_immune: _,
            control: _,
            elite: _,
            leave: _,
            shrine: _,
        } = g;
        assert_eq!(g.id, w.id, "id");
        assert_eq!(g.def, w.def, "def");
        assert_eq!(g.kind, w.kind, "kind");
        assert_eq!(g.key, w.key, "key");
        assert_eq!(g.at, w.at, "at");
        assert_eq!(g.hp, w.hp, "hp");
        assert_eq!(g.max_hp, w.max_hp, "max_hp");
        assert_eq!(g.defence, w.defence, "defence");
        assert_eq!(g.age, w.age, "age");
        assert_eq!(g.rules, w.rules, "rules");
        assert_eq!(g.statuses, w.statuses, "statuses");
        assert_eq!(g.statuses.exposed, w.statuses.exposed, "exposed");
        assert_eq!(
            g.statuses.builtin.len(),
            w.statuses.builtin.len(),
            "builtins"
        );
        assert_eq!(
            g.statuses.content.len(),
            w.statuses.content.len(),
            "content"
        );
        assert_eq!(g.aggro, w.aggro, "aggro");
        assert_eq!(g.order, w.order, "order");
        assert_eq!(g.orbit_angle, w.orbit_angle, "orbit_angle");
        assert_eq!(g.crowded, w.crowded, "crowded");
        assert_eq!(g.burst, w.burst, "burst");
        assert_eq!(g.stun_immune, w.stun_immune, "stun_immune");
        assert_eq!(g.control, w.control, "control");
        assert_eq!(g.elite, w.elite, "elite");
        assert_eq!(g.leave, w.leave, "leave");
        assert_eq!(g.shrine, w.shrine, "shrine");
        assert_eq!(*g, *w, "whole agent");
    }};
}

/// The agent's copy is complete whatever the layout or build order of the struct (ADR-SIM-6).
#[test]
fn an_agent_clone_equals_its_source_field_for_field() {
    let source = full_agent();
    assert_eq!(source.statuses.builtin.len(), 3);
    assert_eq!(source.statuses.content.len(), 2);
    let copy = source.clone();
    assert_fields!(copy, source);
    assert_eq!(copy.statuses.exposed, 90);
    assert_eq!(copy.statuses.content.len(), 2);

    let mut agents = vec![full_agent(), full_agent(), full_agent()];
    agents[1].hp = 1;
    agents[2].statuses.exposed = 3;
    let mut copies = agents.clone();
    assert_eq!(copies, agents);
    copies[0].hp = 999;
    copies[1].statuses.exposed = 0;
    copies[2].statuses.content.clear();
    assert_eq!(agents[0].hp, 5);
    assert_eq!(agents[1].statuses.exposed, 90);
    assert_eq!(agents[2].statuses.content.len(), 2);
}

#[test]
fn an_agent_clone_from_equals_its_source_over_a_different_agent() {
    use crate::sim::state::AgentState;
    let source = full_agent();
    let mut dest = full_agent();
    dest.id = crate::id::EntityId(99);
    dest.hp = 1;
    dest.statuses.exposed = 5;
    dest.statuses.builtin.pop();
    dest.statuses
        .content
        .push(crate::sim::state::ContentStatus {
            row: 40,
            ..super::hash_coverage_live_tests::content_status()
        });
    dest.statuses.aura_cooldown = [[9; 4]; 3];
    dest.shrine = None;
    dest.elite = None;
    dest.leave = None;
    dest.order = None;
    dest.crowded = false;
    dest.burst = false;
    dest.statuses
        .content
        .push(crate::sim::state::ContentStatus {
            row: 41,
            ..super::hash_coverage_live_tests::content_status()
        });
    dest.clone_from(&source);
    assert_fields!(dest, source);
    assert_eq!(dest.statuses.exposed, 90);

    // From an agent with an empty store over a full one: the live part is the source's.
    let mut empty = full_agent();
    empty.statuses = Default::default();
    let mut dest = full_agent();
    dest.clone_from(&empty);
    assert_eq!(dest.statuses, empty.statuses);
    assert_eq!(dest.statuses.exposed, 0);
    assert_eq!(dest.statuses.builtin.len(), 0);
    assert_eq!(dest.statuses.content.len(), 0);

    // A Vec: held slots take `clone_from`, extra ones `clone`.
    let longer: Vec<AgentState> = vec![full_agent(), full_agent(), full_agent()];
    let shorter: Vec<AgentState> = vec![empty];
    let mut held: Vec<AgentState> = vec![full_agent()];
    held[0].hp = 2;
    held.clone_from(&longer);
    assert_eq!(held, longer);
    held.clone_from(&shorter);
    assert_eq!(held, shorter);
}

/// `repr(C)` fixes the order of the agent's fields, so padding is part of its size: a field added
/// or reordered moves this figure and the per-agent copy cost with it (ADR-SIM-6).
#[test]
fn an_agent_keeps_its_size_and_alignment() {
    use crate::sim::state::AgentState;
    assert_eq!(size_of::<AgentState>(), 752);
    assert_eq!(align_of::<AgentState>(), 8);
}

/// The capacity the saved combat engine reached by doubling from the room of a fresh run.
const COMBAT_SAVED_CAPACITY: usize = 8_832;

/// Plays `ROLLBACK_TICKS` ticks on `engine` with `play`, returning each tick's (event count,
/// capacity before the tick, capacity after it).
fn replay_capacities(
    engine: &mut Engine,
    play: impl Fn(&mut Engine, u32),
) -> Vec<(usize, usize, usize)> {
    (0..party_case::ROLLBACK_TICKS)
        .map(|_| {
            let before = engine.events.capacity();
            let tick = engine.tick() + 1;
            play(engine, tick);
            (engine.events.len(), before, engine.events.capacity())
        })
        .collect()
}

#[test]
fn a_clone_keeps_the_event_room_of_its_source() {
    let src = combat_case::warmed_up();
    assert_eq!(src.events.len(), 3_340);
    assert_eq!(src.events.capacity(), COMBAT_SAVED_CAPACITY);
    let c = src.clone();
    assert_eq!(c.events.capacity(), COMBAT_SAVED_CAPACITY);
    assert_eq!(c.events(), src.events());
}

#[test]
fn the_first_replayed_combat_tick_does_not_grow_the_event_list() {
    let mut c = combat_case::warmed_up().clone();
    let ticks = replay_capacities(&mut c, combat_case::play);
    assert_eq!(ticks.len(), 8);
    // Tick 451 emits 3,341 events, one more than the saved engine held.
    assert_eq!(ticks[0].0, 3_341);
    for (len, before, after) in ticks {
        assert!(len <= COMBAT_SAVED_CAPACITY);
        assert_eq!(
            (before, after),
            (COMBAT_SAVED_CAPACITY, COMBAT_SAVED_CAPACITY)
        );
    }
}

#[test]
fn the_party_replay_keeps_its_event_list_where_it_is() {
    // The saved party engine holds 3,342 events, which already covers the 3,341 of tick 451, so the
    // replay never grew its list; the clone's room (not the replay) is what is red before the change.
    let src = combat_case::warmed_up_party(combat_case::PARTY);
    assert_eq!(src.events.len(), 3_342);
    let mut c = src.clone();
    let room = c.events.capacity();
    assert_eq!(room, src.events.capacity());
    let ticks = replay_capacities(&mut c, |e, t| {
        combat_case::play_party(e, t, combat_case::PARTY)
    });
    assert_eq!(ticks[0].0, 3_341);
    for (_, before, after) in ticks {
        assert_eq!((before, after), (room, room));
    }
}

#[test]
fn a_clone_has_at_least_its_sources_and_a_fresh_runs_room() {
    // Guard: the old promise stays.
    for (name, engine) in cases() {
        let c = engine.clone();
        assert!(
            c.events.capacity() >= engine.run.events_room(),
            "{name}: room"
        );
        assert!(
            c.events.capacity() >= engine.events.capacity(),
            "{name}: source"
        );
    }
    let fresh = combat_case::start();
    assert!(fresh.events.len() < fresh.run.events_room());
    assert!(fresh.clone().events.capacity() >= fresh.run.events_room());
}

#[test]
fn a_clone_and_its_source_play_the_same_combat_ticks() {
    // Guard: capacity is the only thing that differs.
    let mut src = combat_case::warmed_up();
    let mut c = src.clone();
    for _ in 0..party_case::ROLLBACK_TICKS {
        let tick = src.tick() + 1;
        combat_case::play(&mut src, tick);
        combat_case::play(&mut c, tick);
        assert_eq!(c.state_hash(), src.state_hash(), "tick {tick}");
        assert_eq!(c.events(), src.events(), "tick {tick}");
    }
}
