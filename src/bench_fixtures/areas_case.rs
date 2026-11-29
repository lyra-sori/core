//! The worst areas tick (ADR-SIM-5, ADR-SIM-6): the crowd, orbs and zones of `worst_case` on the
//! bundled `giant_yo_yo` with the style `echo_string` taken, played by a party of three, with the
//! three bounded queues of the wave's rules at their caps on top: the lingering areas the rules can
//! hold (`MAX_LINGERS_PER_OWNER` a slot, so 12 for three players: the 16 of `MAX_LINGERS_ALIVE`
//! needs a fourth owner), every player's size stacks at the cap the weapon and style give them, and
//! the queued repeats (`MAX_REPEATS_QUEUED` `place` entries, which no `MAX_REPEAT_TARGETS` bounds:
//! each walks every enemy in its box). Shared by `benches/worst_tick_areas.rs`, which counts its
//! instructions, and the tests below, which check that it reaches every cap it names.
//!
//! No play reaches these caps on one tick (a smash opens one area at a time, each lasting a few
//! seconds), so the fixture writes the three states into the run before each tick from `CAPS_FROM`
//! (`prepare_party`, through the crate-internal `Engine::bench_run_mut`). The areas, the stack
//! numbers and the repeat rows are read from the compiled world and the bundled content, never
//! typed. The areas take places of the zone cap: `zones + lingers` stays at `MAX_ZONES_ALIVE`.

use super::combat_case;
use super::{common, worst_case};
use crate::attack::{AttackRef, HitBox, LingerAt, LingerNode, PhaseKind};
use crate::engine::{Engine, Run};
use crate::expertise::{Expertise, GaugeSpend, StyleKind};
use crate::id::PlayerIdx;
use crate::input::{EquipAction, Input};
use crate::limits::{MAX_LINGER_TICKS, MAX_LINGERS_PER_OWNER, MAX_REPEATS_QUEUED, MAX_ZONES_ALIVE};
use crate::run_content::RunContent;
use crate::run_setup::RunSetup;
use crate::sim::AttackIndex;
use crate::sim::state::{Dir, Linger, LingerAnchor, Repeat, RepeatAnchor};
use crate::stage::Stage;
use crate::weapon::{Branches, RepeatAnchorKind, StepRepeat};
use serde_json::json;
use std::sync::OnceLock;

/// Ticks to run before the tick that is measured: found by scan, the first tick of the attack
/// cycle at the top `Load` weight over the 60 ticks after it
/// (`the_measured_tick_is_not_outweighed_and_the_caps_hold_tick_after_tick`).
pub const WARMUP_TICKS: u32 = 450;

/// The first tick `prepare_party` runs before: the crowd is on the map from about tick 210.
pub const CAPS_FROM: u32 = 300;

/// The party of the case: three players, which holds the lingering areas at the cap the rules can
/// reach (4 a player, 3 owners).
pub const PARTY: u8 = 3;

const WEAPON: &str = "giant_yo_yo";
const STYLE: &str = "echo_string";

/// The hit points every enemy has again before each tick: the areas and repeats hit every foe in
/// reach, and the crowd must outlive the scan (the stage's own, 100,000).
const ENEMY_HP: u32 = 100_000;

/// The damage per target an area opens with, before its `damage_pct`: enough that a pulse deals
/// damage (a pulse deals at least 1, but a bench tick wants the whole path).
const AREA_DAMAGE: u32 = 1_000;

/// The damage a queued repeat starts from.
const REPEAT_DAMAGE: u32 = 1_000;

/// Expertise points given before the first tick, enough for every level of the weapon.
const EXPERTISE_POINTS: u32 = u32::MAX / 2;

/// `worst_case::stage` with the bundled `giant_yo_yo`.
pub fn stage() -> Stage {
    let mut stage = common::armed(
        worst_case::stage_with(None),
        json!({ "preset": { "id": WEAPON } }),
    );
    // A run has the expertise gauge only when some wave gives points (as `combat_case`).
    stage.waves[0].expertise =
        Some(serde_json::from_value(json!({ "hit": 1, "kill": 1 })).expect("the points parse"));
    stage
}

/// The run's content: that of `worst_case` and the bundled weapons and expertise.
pub fn content() -> RunContent {
    let bundled = RunContent::bundled();
    worst_case::content()
        .with_weapons(bundled.weapons().clone())
        .with_expertise(bundled.expertise().clone())
}

/// An engine at the start of the run for a party of `party` (1 to 3): every slot equipped as slot
/// 0 and given the expertise points, slot 0 first.
pub fn start_party(party: u8) -> Engine {
    let stage = stage();
    let setup = RunSetup {
        seed: u64::from(stage.seed),
        weapon: WEAPON.into(),
        unlocked_styles: Some(vec![STYLE.into()]),
        ..RunSetup::default()
    };
    let mut engine = worst_case::start_party_in(&stage, &content(), &setup, party);
    for slot in 0..party {
        engine
            .script_expertise(
                PlayerIdx::new(slot).expect("a slot of the party"),
                EXPERTISE_POINTS,
            )
            .expect("the stage gives expertise points");
    }
    engine
}

/// The input of the measured tick: `combat_case`'s (the crowd walks, no aim assist).
pub fn input(tick: u32) -> Input {
    combat_case::input(tick)
}

/// Plays tick `tick` (the engine's next) for the party: every slot has its `inputs_party`.
pub fn play_party(engine: &mut Engine, tick: u32, party: u8) {
    combat_case::play_party(engine, tick, party);
}

/// Plays tick `tick` (the engine's next) as the bench counts it: `input` in slot 0 and nothing in
/// the other two (`Case` holds one input, `support::tick`). The warm-up plays the party's taps
/// (`play_party`); the tests that check the measured tick use this.
pub fn play_measured(engine: &mut Engine, tick: u32) {
    engine.step(&[input(tick), Default::default(), Default::default()]);
}

/// Plays tick `tick` (the engine's next): the caps written first, from `CAPS_FROM`; then every
/// slot, in slot order, takes the next point of its tree the engine offers (the style, its
/// upgrades, its capstone: option 0).
pub fn step_party(engine: &mut Engine, tick: u32, party: u8) {
    if tick >= CAPS_FROM {
        prepare_party(engine, party);
    }
    play_party(engine, tick, party);
    for slot in 0..party {
        let player = PlayerIdx::new(slot).expect("a slot of the party");
        let pick = EquipAction::TreePick { option: 0 };
        if engine.check_action(player, pick).is_ok() {
            engine.act(player, pick).expect("a checked pick is taken");
        }
    }
}

/// The two bundled lingering-area nodes: Big Top's (a `place` area, the Yo-Yo's) and Rune Bloom's
/// (a `player` area, the Umbrella's), read from the bundled expertise's full-smash attacks, never
/// typed.
fn area_nodes() -> &'static [LingerNode; 2] {
    static NODES: OnceLock<[LingerNode; 2]> = OnceLock::new();
    NODES.get_or_init(|| {
        let node = |weapon: &str, style: &str, at: LingerAt| {
            let weapon = Expertise::bundled()
                .weapon(&weapon.into())
                .unwrap_or_else(|| panic!("the bundled {weapon}"));
            let style = weapon
                .styles
                .iter()
                .find(|s| s.id.as_str() == style)
                .unwrap_or_else(|| panic!("the bundled style {style}"));
            style
                .kinds
                .iter()
                .find_map(|k| {
                    let StyleKind::Gauge(g) = k else { return None };
                    let GaugeSpend::FullSmash { attack } = &g.spend;
                    let AttackRef::Inline(phases) = attack else {
                        return None;
                    };
                    phases
                        .iter()
                        .filter_map(|p| p.linger.as_ref())
                        .find(|n| n.anchor == at)
                        .cloned()
                })
                .unwrap_or_else(|| panic!("the style's smash opens an area"))
        };
        [
            node("giant_yo_yo", "big_top", LingerAt::Place),
            node("giant_umbrella", "rune_bloom", LingerAt::Player),
        ]
    })
}

/// Every repeat row of the branches' steps, with the attack of the step that carries it.
fn repeat_rows(b: &Branches, out: &mut Vec<(crate::attack::AttackRef, StepRepeat)>) {
    for step in [b.main.as_deref(), b.smash.as_deref()]
        .into_iter()
        .flatten()
    {
        for r in &step.repeats {
            out.push((step.attack.clone(), *r));
        }
        repeat_rows(&step.next, out);
    }
}

/// Empties the lingering areas of the run, so a test can compare what they cost.
pub fn clear_areas(engine: &mut Engine) {
    let Run::V2 { state, .. } = engine.bench_run_mut() else {
        panic!("a version 2 run");
    };
    state.lingers.clear();
}

/// Writes the areas, size stacks and repeats into the run, for the tick the engine plays next.
///
/// Areas: `MAX_LINGERS_PER_OWNER` for each present slot (12 for three), alternately the `place`
/// and `player` shapes of the bundled pack, as long as they last, due to pulse on that tick; the
/// zones are cut so that `zones + lingers` is `MAX_ZONES_ALIVE`. Stacks: every slot's stacks and
/// timer at what the world gives the slot (`SizeNumbers`). Repeats: `MAX_REPEATS_QUEUED` `place`
/// entries, each a row of the style's steps, shared by the slots as `n % party`, due on that
/// tick, standing round the crowd. Every enemy has its hit points again.
pub fn prepare_party(engine: &mut Engine, party: u8) {
    assert!((1..=3).contains(&party), "a party of 1 to 3");
    let due = engine.tick() + 1;
    let [place, player] = area_nodes();
    let Run::V2 { world, state, .. } = engine.bench_run_mut() else {
        panic!("the live rules");
    };
    let at: Vec<_> = state
        .enemies
        .iter()
        .filter(|e| e.hp > 0)
        .map(|e| e.at)
        .collect();
    assert!(
        !at.is_empty(),
        "no enemy is on the map: `CAPS_FROM` is before the crowd"
    );
    // The rows of the style's steps, as the first slot plays them.
    let first = PlayerIdx::new(0).expect("slot 0");
    let mut rows = Vec::new();
    let weapon = world.weapon_of(&*state, first).expect("the weapon").clone();
    repeat_rows(&weapon.combo, &mut rows);
    repeat_rows(&weapon.dash, &mut rows);
    rows.retain(|(_, r)| r.anchor == RepeatAnchorKind::Place);
    assert!(
        !rows.is_empty(),
        "the style is taken and its steps hold `place` repeats"
    );
    let (attack_ref, _) = rows[0].clone();
    let attack: AttackIndex = world.attack_index(&attack_ref, None);
    let phase = world.attacks[usize::from(attack.0)]
        .phases
        .iter()
        .position(|p| p.kind == PhaseKind::Active && p.hit_box.is_some())
        .map(|j| u8::try_from(j).expect("a phase index"))
        .expect("the step's attack has an active phase with a hit box");
    assert!(
        matches!(
            world.attacks[usize::from(attack.0)].phases[usize::from(phase)].hit_box,
            Some(HitBox::Circle { .. } | HitBox::Arc { .. } | HitBox::Line { .. })
        ),
        "a box"
    );

    state.lingers.clear();
    for slot in 0..party {
        for k in 0..MAX_LINGERS_PER_OWNER {
            let node = if k % 2 == 0 { place } else { player };
            let n = state.lingers.len();
            let anchor = match node.anchor {
                LingerAt::Place => LingerAnchor::Place {
                    at: at[(n * 7) % at.len()],
                    facing: Dir::UP,
                },
                LingerAt::Player => LingerAnchor::Player,
            };
            let ticks =
                u16::try_from(node.ticks.min(u32::from(MAX_LINGER_TICKS))).expect("a length");
            state.lingers.push(Linger {
                owner: slot,
                anchor,
                ticks_left: ticks,
                ticks,
                next_pulse: 1,
                rate_ticks: u16::try_from(node.rate_ticks).expect("a rate"),
                damage: AREA_DAMAGE,
                damage_pct: u16::try_from(node.damage_pct).expect("a percent"),
                shape: node.shape,
                pull: node.pull.unwrap_or_default(),
                cuts_orbs: node.cuts_orbs,
                proc_pct: node.proc_pct.map(|p| u16::try_from(p).expect("a percent")),
                damage_type: None,
            });
        }
    }
    let places = usize::try_from(MAX_ZONES_ALIVE).expect("a count");
    state
        .zones
        .truncate(places.saturating_sub(state.lingers.len()));

    for slot in 0..party {
        let me = PlayerIdx::new(slot).expect("a slot of the party");
        if let Some(n) = world.size_stacks_of(&*state, me) {
            state.players[me].combat.size_stacks = u8::try_from(n.max_stacks).expect("stacks");
            state.players[me].combat.size_ticks = u16::try_from(n.ticks).expect("ticks");
        }
    }

    state.repeats.clear();
    for n in 0..MAX_REPEATS_QUEUED {
        let (_, row) = rows[n % rows.len()];
        state.repeats.push(Repeat {
            owner: u8::try_from(n % usize::from(party)).expect("a slot"),
            due,
            percent: row.repeat_pct,
            proc_pct: row.proc_pct,
            anchor: RepeatAnchor::Place {
                at: at[(n * 13) % at.len()],
                facing: Dir::UP,
            },
            attack,
            phase,
            damage: REPEAT_DAMAGE,
            width_pct: u32::from(row.range_pct),
            bleed: world.repeat_bleed_index(row.bleed),
            stack_given: 0,
            queued: 0,
            from_burst: 0,
            element: 0,
        });
    }
    for e in &mut state.enemies {
        e.hp = ENEMY_HP;
    }
}

/// An engine `WARMUP_TICKS` ticks into the run with the caps written for the next tick: the next
/// `step_party` (tick `WARMUP_TICKS + 1`) is the measured one.
pub fn warmed_up_party(party: u8) -> Engine {
    let mut engine = start_party(party);
    for tick in 1..=WARMUP_TICKS {
        step_party(&mut engine, tick, party);
    }
    prepare_party(&mut engine, party);
    engine
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Load, Outcome};
    use crate::limits::MAX_SIZE_STACKS;

    fn state_of(e: &Engine) -> (&crate::sim::World, &crate::sim::state::State) {
        match e.run() {
            Run::V2 { world, state, .. } => (world, state),
            Run::V1 { .. } => panic!("the live rules"),
        }
    }

    /// B1: the areas stand at the cap of three owners, inside the zone cap, all due to pulse.
    #[test]
    fn the_measured_tick_holds_the_areas_at_their_caps() {
        let engine = warmed_up_party(PARTY);
        let (_, s) = state_of(&engine);
        assert_eq!(s.lingers.len(), usize::from(PARTY) * MAX_LINGERS_PER_OWNER);
        for owner in 0..PARTY {
            let held = s.lingers.iter().filter(|l| l.owner == owner).count();
            assert_eq!(held, MAX_LINGERS_PER_OWNER, "owner {owner}");
        }
        assert_eq!(
            s.zones.len() + s.lingers.len(),
            usize::try_from(MAX_ZONES_ALIVE).unwrap()
        );
        assert!(s.lingers.iter().all(|l| l.next_pulse == 1));
        let places = s
            .lingers
            .iter()
            .filter(|l| matches!(l.anchor, LingerAnchor::Place { .. }))
            .count();
        assert_eq!(places * 2, s.lingers.len(), "half place, half player");
    }

    /// B1, after the tick: each area has pulsed and begun its next wait.
    #[test]
    fn every_area_pulses_on_the_measured_tick() {
        let mut engine = warmed_up_party(PARTY);
        play_measured(&mut engine, WARMUP_TICKS + 1);
        let (_, s) = state_of(&engine);
        assert_eq!(s.lingers.len(), usize::from(PARTY) * MAX_LINGERS_PER_OWNER);
        assert!(
            s.lingers.iter().all(|l| l.next_pulse == l.rate_ticks),
            "every area pulsed and began its next wait"
        );
    }

    /// B2: every present slot's stacks stand at the world's cap (4 in the bundled pack; the
    /// runtime clamp is `MAX_SIZE_STACKS`, 8).
    #[test]
    fn every_slot_holds_its_size_stacks_at_the_cap() {
        let engine = warmed_up_party(PARTY);
        let snap = engine.snapshot();
        assert_eq!(snap.players.len(), usize::from(PARTY));
        for (i, p) in snap.players.iter().enumerate() {
            let size = p
                .size
                .as_ref()
                .unwrap_or_else(|| panic!("slot {i} has stacks"));
            assert_eq!(size.stacks, size.max_stacks, "slot {i}");
            assert_eq!(size.ticks_left, size.ticks, "slot {i}");
            assert!(size.max_stacks <= u32::from(MAX_SIZE_STACKS), "slot {i}");
        }
        assert_eq!(MAX_SIZE_STACKS, 8, "the clamp");
        // The Yo-Yo's base cap is 3; Echo String adds none (Big Top's spirit makes it 4, in a
        // style that queues no repeat), so 3 is the bundled reach of this case.
        let (world, s) = state_of(&engine);
        let base = world.weapon_of(s, PlayerIdx::new(0).unwrap()).unwrap();
        assert_eq!(
            snap.players[0].size.as_ref().unwrap().max_stacks,
            base.size_stacks.unwrap().max_stacks,
            "the weapon's own cap: the style adds none"
        );
    }

    /// B3: the queue is full of `place` entries due now, each equal to a row of the style's steps.
    #[test]
    fn the_measured_tick_holds_the_repeat_queue_full() {
        let engine = warmed_up_party(PARTY);
        let (world, s) = state_of(&engine);
        assert_eq!(s.repeats.len(), MAX_REPEATS_QUEUED);
        let mut rows = Vec::new();
        let me = PlayerIdx::new(0).unwrap();
        let weapon = world.weapon_of(s, me).unwrap();
        repeat_rows(&weapon.combo, &mut rows);
        repeat_rows(&weapon.dash, &mut rows);
        let due = engine.tick() + 1;
        for (n, r) in s.repeats.iter().enumerate() {
            assert_eq!(r.due, due, "{n}");
            assert_eq!(usize::from(r.owner), n % usize::from(PARTY), "{n}");
            assert!(matches!(r.anchor, RepeatAnchor::Place { .. }), "{n}");
            assert!(
                rows.iter().any(|(_, row)| row.repeat_pct == r.percent
                    && row.proc_pct == r.proc_pct
                    && u32::from(row.range_pct) == r.width_pct),
                "entry {n} is no row of the style"
            );
        }
    }

    /// The weight `Load` sees of a tick.
    fn weight(load: Load) -> u64 {
        [
            load.enemies,
            load.tasks,
            load.zones,
            load.orbs,
            load.emitter_steps,
        ]
        .iter()
        .map(|&n| u64::from(n))
        .sum()
    }

    /// B5: no tick of the 60 after the warm-up outweighs the measured one, the caps hold on each
    /// (a gap names `CAPS_FROM`), and the run stays `Running` with the crowd at its cap.
    #[test]
    fn the_measured_tick_is_not_outweighed_and_the_caps_hold_tick_after_tick() {
        let mut engine = warmed_up_party(PARTY);
        let mut weights = Vec::new();
        for tick in WARMUP_TICKS + 1..=WARMUP_TICKS + 60 {
            let (_, s) = state_of(&engine);
            assert_eq!(s.lingers.len(), 12, "tick {tick}");
            assert_eq!(s.repeats.len(), MAX_REPEATS_QUEUED, "tick {tick}");
            play_measured(&mut engine, tick);
            assert_eq!(engine.outcome(), Outcome::Running, "tick {tick}");
            let load = engine.load();
            assert_eq!(load.orbs, 32, "tick {tick}");
            assert_eq!(
                load.enemies,
                u32::from(super::super::enemy_cap()),
                "tick {tick}"
            );
            weights.push((tick, weight(load)));
            prepare_party(&mut engine, PARTY);
        }
        let top = weights.iter().map(|&(_, w)| w).max().unwrap();
        let measured = weights[0].1;
        assert_eq!(
            measured,
            top,
            "the measured tick {} is outweighed (raise or move WARMUP_TICKS): {weights:?}",
            WARMUP_TICKS + 1
        );
    }
}
