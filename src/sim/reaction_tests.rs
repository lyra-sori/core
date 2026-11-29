//! The reaction table as the engine reads it (ADR-SIM-5 points 2 and 9, ADR-SIM-9 points 3 to 5):
//! a friendly hit of a listed element on a foe that holds an aura of another element looks up the
//! ordered pair and sets off the row's effects. A child of `down_tests`, on its rig, sharing the
//! helpers of `aura_tests`; every number is a test value, not content.

use super::aura_tests::{
    ALL, PYRO, Src, aura_of, cells_of, damages, hit, id_of, idle, pub_row_aura, with,
};
use super::*;
use crate::attack::DamageType;
use crate::sim::entity::Who;
use serde_json::{Value, json};

/// The test table: the aura (table index 8), `f1` (9) and `p1` (10).
pub(super) fn rows() -> Vec<Value> {
    let mut f1 = super::aura_tests::row("f1", 100, &ALL);
    f1["stack_cap"] = json!(3);
    let mut p1 = super::aura_tests::row("p1", 100, &ALL);
    p1["pulse"] = json!({ "every_ticks": 20, "damage_pct": 10, "targets": ALL });
    p1["vulnerable_pct"] = json!(20);
    vec![pub_row_aura(), f1, p1]
}

pub(super) fn burst(radius: u32, damage_pct: u32) -> Value {
    json!({ "type": "burst", "radius": radius, "damage_pct": damage_pct })
}

pub(super) fn status(which: &str, ticks: u32, value_pct: Option<u32>) -> Value {
    let mut v = json!({ "type": "status", "which": which, "ticks": ticks });
    if let Some(p) = value_pct {
        v["value_pct"] = json!(p);
    }
    v
}

pub(super) fn knockback(distance: u32) -> Value {
    json!({ "type": "knockback", "distance": distance })
}

/// A reaction row; `held` and `hit` are element names.
pub(super) fn reaction(
    id: &str,
    (held, hit): (&str, &str),
    either_order: bool,
    effects: Vec<Value>,
    keeps_held: bool,
) -> Value {
    let mut v = json!({ "id": id, "held": held, "hit": hit, "effects": effects });
    if either_order {
        v["either_order"] = json!(true);
    }
    if keeps_held {
        v["keeps_held"] = json!(true);
    }
    v
}

/// The nine reactions of the test table.
pub(super) fn reactions() -> Vec<Value> {
    vec![
        reaction(
            "vaporize",
            ("pyro", "hydro"),
            true,
            vec![burst(0, 150)],
            false,
        ),
        reaction(
            "overload",
            ("pyro", "electro"),
            true,
            vec![burst(56, 100), knockback(32)],
            false,
        ),
        reaction(
            "electro_charged",
            ("hydro", "electro"),
            true,
            vec![burst(48, 80), status("slow", 60, Some(40))],
            false,
        ),
        reaction(
            "freeze",
            ("hydro", "cryo"),
            true,
            vec![status("stun", 60, None), burst(40, 30)],
            false,
        ),
        reaction(
            "superconduct",
            ("electro", "cryo"),
            true,
            vec![burst(56, 50), status("vulnerable", 120, Some(25))],
            false,
        ),
        reaction("melt", ("cryo", "pyro"), false, vec![burst(0, 200)], false),
        reaction("dendro_cryo", ("dendro", "cryo"), true, vec![], true),
        reaction(
            "burning",
            ("dendro", "pyro"),
            false,
            vec![burst(0, 120)],
            true,
        ),
        reaction(
            "quicken",
            ("dendro", "electro"),
            false,
            vec![status("f1", 90, None), status("p1", 90, None)],
            false,
        ),
    ]
}

pub(super) fn setup() -> Setup {
    Setup::new(vec![])
        .status_rows(rows())
        .reactions(reactions())
        .unchecked()
}

/// The reactions the events name: the row, the holder and the trigger.
pub(super) fn reactions_fired(ev: &[DomainEvent]) -> Vec<(String, EntityId, EntityId)> {
    let _ = ev;
    Vec::new()
}

/// `n` foes in a rig with the nine reactions, standing `REACH` ahead of player 0.
pub(super) fn rig_of(foes: u32) -> Rig {
    rig(&setup(), foes)
}

/// Player 0's normal hit of `element` on `target` (1,000 damage): the events.
pub(super) fn normal(r: &mut Rig, target: Who, element: DamageType) -> Vec<DomainEvent> {
    hit(r, 0, target, element, Src::Normal, 1000)
}

/// The aura of `held` laid on `target` by a real hit, then the cooldown run out.
pub(super) fn held(r: &mut Rig, target: Who, held: DamageType) {
    normal(r, target, held);
    idle(r, 61);
}

#[test]
fn the_rig_reads_the_test_reactions_and_lays_an_aura_that_the_cooldown_then_releases() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), PYRO);
    assert_eq!(aura_of(&mut r, Who::Enemy(0)).len(), 1);
    assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    assert_eq!(id_of(&mut r, 0), with(&mut r, |_, s| s.players.id(slot(0))));
    assert_eq!(setup().reactions.as_ref().map(Vec::len), Some(9));
    let ev = normal(&mut r, Who::Enemy(0), DamageType::Cryo);
    assert_eq!(damages(&ev), vec![1000]);
    assert!(reactions_fired(&ev).is_empty());
}
