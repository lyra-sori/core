//! The three Giant Scythe run cases, `scythe_death_trance`, `scythe_veliona` and
//! `scythe_contagion` (ADR-SIM-7, ADR-SIM-9): the solo run corpus plays `giant_scythe` with one
//! style locked in the setup, and these promises read the style's visible effect from the
//! re-simulated events, never from the seed. The promise is `style_case_miss`
//! (`tests/common/case_gen.rs`): the generic promise, then the effect predicate below, as a
//! message. The numbers a promise compares with are read from the bundled pack, never typed here.
//!
//! Not covered by a case: the AAA hold, the form's extension and ring, the rally and the cull
//! (the bot never holds, auto plays AAA plain); each is pinned by a rig test.

use crate::common;
use crate::common::run_steps::{self, RunSteps, Step};
use serde_json::Value;
use stella_rain_core::event::DomainEvent;
use stella_rain_core::run_content::RunContent;
use stella_rain_core::run_replay::RunReplay;

const WEAPON: &str = "giant_scythe";

/// One tick of a re-simulated run: its number and the events of the step.
pub(crate) type Tick = (u32, Vec<DomainEvent>);

/// Re-simulates `replay` on `content` and reads each tick's events.
pub(crate) fn ticks_of(replay: &RunReplay, content: &RunContent) -> Vec<Tick> {
    let mut engine = run_steps::start(replay, content);
    let mut out = Vec::new();
    for step in RunSteps::of(replay).steps() {
        run_steps::apply(&mut engine, step);
        if matches!(step, Step::Tick(_)) {
            out.push((engine.tick(), engine.events().to_vec()));
        }
    }
    out
}

fn style_file(style: &str) -> Value {
    let file: Value = serde_json::from_slice(common::bundled_file("expertise")).unwrap();
    file["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == WEAPON)
        .expect("the Scythe's expertise")["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == style)
        .unwrap_or_else(|| panic!("style {style}"))
        .clone()
}

/// The `per_soul` of Death Trance's gauge, read from the pack.
fn per_soul() -> u32 {
    let gauge = style_file("death_trance")["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["type"] == "gauge")
        .expect("the gauge")
        .clone();
    u32::try_from(gauge["per_soul"].as_u64().unwrap()).unwrap()
}

/// Death Trance's miss: a spend of the bar followed on its tick by the form, and a soul (a death,
/// the heal and the `per_soul` fill on one tick), or the first predicate that fails.
pub(crate) fn death_trance_miss(ticks: &[Tick], per_soul: u32) -> Option<String> {
    let spent_into_form = ticks.iter().any(|(_, ev)| {
        ev.iter()
            .any(|e| matches!(e, DomainEvent::GaugeSpent { style: Some(s), .. } if s.as_str() == "death_trance"))
            && ev
                .iter()
                .any(|e| matches!(e, DomainEvent::TriggerStarted { .. }))
    });
    if !spent_into_form {
        return Some("no spend of the bar starts the form on its tick".into());
    }
    let soul = ticks.iter().any(|(_, ev)| {
        ev.iter().any(|e| matches!(e, DomainEvent::Died { .. }))
            && ev.iter().any(|e| matches!(e, DomainEvent::Healed { .. }))
            && ev.iter().any(
                |e| matches!(e, DomainEvent::GaugeFilled { amount, .. } if *amount == per_soul),
            )
    });
    (!soul).then(|| format!("no soul: a death, a heal and a fill of {per_soul} on one tick"))
}

pub(crate) fn death_trance_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    death_trance_miss(&ticks_of(replay, content), per_soul())
}

/// Veliona's miss: a counter taken and the state started on one tick.
pub(crate) fn veliona_miss(ticks: &[Tick]) -> Option<String> {
    let counter_state = ticks.iter().any(|(_, ev)| {
        ev.iter()
            .any(|e| matches!(e, DomainEvent::CounterBonusTaken { .. }))
            && ev
                .iter()
                .any(|e| matches!(e, DomainEvent::TriggerStarted { .. }))
    });
    (!counter_state).then(|| "no counter starts the state on its tick".into())
}

pub(crate) fn veliona_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    veliona_miss(&ticks_of(replay, content))
}

/// Contagion's miss: `infection` put on a foe, and a burst of `infection` that hurt or spread.
pub(crate) fn contagion_miss(ticks: &[Tick]) -> Option<String> {
    let all = || ticks.iter().flat_map(|(_, ev)| ev.iter());
    if !all().any(
        |e| matches!(e, DomainEvent::StatusApplied { status, .. } if status.as_str() == "infection"),
    ) {
        return Some("no `infection` is applied".into());
    }
    (!all().any(|e| {
        matches!(e, DomainEvent::StatusBurst { status, hit, spread, .. }
            if status.as_str() == "infection" && (*hit > 0 || *spread > 0))
    }))
    .then(|| "no `infection` burst hurts or spreads".into())
}

pub(crate) fn contagion_effect(replay: &RunReplay, content: &RunContent) -> Option<String> {
    contagion_miss(&ticks_of(replay, content))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stella_rain_core::event::DomainEvent as E;
    use stella_rain_core::fixed::Point;
    use stella_rain_core::id::ContentId;
    use stella_rain_core::id::{EntityId, PlayerIdx};

    fn id(s: &str) -> ContentId {
        ContentId::from(s)
    }
    fn spent(style: &str) -> E {
        E::GaugeSpent {
            player: PlayerIdx::First,
            amount: 100,
            style: Some(id(style)),
        }
    }
    fn started() -> E {
        E::TriggerStarted {
            player: PlayerIdx::First,
            ticks: 600,
        }
    }
    fn soul(fill: u32) -> Vec<E> {
        vec![
            E::Died {
                entity: EntityId(1),
                killer: None,
                kind: None,
                class: stella_rain_core::snapshot::EntityKind::Enemy,
                elite: false,
            },
            E::Healed {
                target: EntityId(2),
                amount: 10,
                source: Some(EntityId(1)),
            },
            E::GaugeFilled {
                player: PlayerIdx::First,
                amount: fill,
                value: fill,
                full: false,
                style: None,
            },
        ]
    }

    #[test]
    fn death_trance_names_the_missing_spend_and_the_missing_soul() {
        let good = vec![(1, vec![spent("death_trance"), started()]), (2, soul(5))];
        assert_eq!(death_trance_miss(&good, 5), None);
        let no_form = vec![(1, vec![spent("death_trance")]), (2, soul(5))];
        assert!(
            death_trance_miss(&no_form, 5)
                .unwrap()
                .contains("starts the form")
        );
        let other_style = vec![(1, vec![spent("momentum"), started()]), (2, soul(5))];
        assert!(
            death_trance_miss(&other_style, 5)
                .unwrap()
                .contains("starts the form")
        );
        let split = vec![(1, vec![spent("death_trance"), started()]), (2, soul(2))];
        assert!(death_trance_miss(&split, 5).unwrap().contains("no soul"));
    }

    #[test]
    fn veliona_needs_the_counter_and_the_state_on_one_tick() {
        let taken = E::CounterBonusTaken {
            player: PlayerIdx::First,
        };
        assert_eq!(veliona_miss(&[(1, vec![taken.clone(), started()])]), None);
        assert!(
            veliona_miss(&[(1, vec![taken]), (2, vec![started()])])
                .unwrap()
                .contains("counter")
        );
    }

    #[test]
    fn contagion_needs_an_application_and_a_burst_that_lands() {
        let applied = E::StatusApplied {
            target: EntityId(1),
            status: id("infection"),
            stacks: 1,
            duration_ticks: 300,
            source: None,
        };
        let burst = |hit, spread| E::StatusBurst {
            at: Point::default(),
            radius: 12_288,
            status: id("infection"),
            source: EntityId(1),
            damage: 1,
            hit,
            spread,
        };
        assert_eq!(
            contagion_miss(&[(1, vec![applied.clone()]), (2, vec![burst(0, 1)])]),
            None
        );
        assert!(
            contagion_miss(&[(2, vec![burst(1, 1)])])
                .unwrap()
                .contains("applied")
        );
        assert!(
            contagion_miss(&[(1, vec![applied.clone()]), (2, vec![burst(0, 0)])])
                .unwrap()
                .contains("burst")
        );
        let other = E::StatusApplied {
            target: EntityId(1),
            status: id("slow"),
            stacks: 1,
            duration_ticks: 300,
            source: None,
        };
        assert!(
            contagion_miss(&[(1, vec![other])])
                .unwrap()
                .contains("applied")
        );
    }
}
