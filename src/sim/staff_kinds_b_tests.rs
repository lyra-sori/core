//! The Staff's reactions, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the reaction
//! kinds into their grant, the spirit's and the gauge's numbers carried, every value clamped again
//! at the fold, and the proof that naming them moves nothing. A child of `down_tests`, using its
//! rig. Every number is a test value, not content.

use super::*;
use crate::expertise::{AuraClass, StepGroup, StepRef, StyleKind};
use crate::sim::world::{ReactionForceGrant, ReactionGrant, reaction_fold};

fn kind(v: Value) -> StyleKind {
    serde_json::from_value(v).expect("a kind")
}

fn reaction_pct(pct: u32) -> StyleKind {
    kind(json!({ "type": "reaction_pct", "pct": pct }))
}

fn stagger(pct: u32) -> StyleKind {
    kind(json!({ "type": "reaction_stagger_pct", "pct": pct }))
}

fn poise(damage: u32) -> StyleKind {
    kind(json!({ "type": "reaction_poise", "damage": damage }))
}

fn aura(class: &str, pct: u32) -> StyleKind {
    kind(json!({ "type": "aura_cooldown_pct", "class": class, "pct": pct }))
}

fn beam(min_spirit: u32) -> StyleKind {
    kind(json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": min_spirit }))
}

fn aaaaab(min_presses: u32) -> StyleKind {
    kind(json!({ "type": "reaction_force",
        "steps": ["main", "main", "main", "main", "main", "smash"], "min_presses": min_presses }))
}

fn fold_all(kinds: &[StyleKind]) -> Option<ReactionGrant> {
    let mut g = None;
    for k in kinds {
        reaction_fold(&mut g, k);
    }
    g
}

fn cooldowns(
    normals: Option<u32>,
    smashes: Option<u32>,
    rune: Option<u32>,
    area: Option<u32>,
) -> [Option<u32>; 4] {
    [normals, smashes, rune, area]
}

#[test]
fn the_infusion_kinds_fold_place_by_place() {
    // Style level: nothing named yet.
    assert_eq!(fold_all(&[]), None);
    // Upgrade 1.
    let g = fold_all(&[reaction_pct(30)]).expect("a grant");
    assert_eq!(g.pct, Some(30));
    assert_eq!(g.aura_cooldown_pct, cooldowns(None, None, None, None));
    assert_eq!((g.stagger_pct, g.poise, g.force), (None, None, None));
    // Upgrade 2: the bonks' cooldown halves, no other class moves.
    let g = fold_all(&[reaction_pct(30), aura("normals", 50)]).expect("a grant");
    assert_eq!(g.aura_cooldown_pct, cooldowns(Some(50), None, None, None));
    assert_eq!(g.pct, Some(30));
    // The capstone.
    let g = fold_all(&[
        reaction_pct(30),
        aura("normals", 50),
        stagger(300),
        poise(20),
    ])
    .expect("a grant");
    assert_eq!(g.stagger_pct, Some(300));
    assert_eq!(g.poise, Some(20));
    assert_eq!(g.pct, Some(30));
    assert_eq!(g.aura_cooldown_pct, cooldowns(Some(50), None, None, None));
    // Each class has its own slot, in `AuraClass` order.
    let g = fold_all(&[
        aura("normals", 10),
        aura("smashes", 20),
        aura("rune", 30),
        aura("area", 40),
    ])
    .expect("a grant");
    assert_eq!(
        g.aura_cooldown_pct,
        cooldowns(Some(10), Some(20), Some(30), Some(40))
    );
    assert_eq!(
        AuraClass::ALL.map(AuraClass::index),
        [0, 1, 2, 3],
        "the slots are the classes' order"
    );
}

#[test]
fn a_later_naming_replaces_its_own_number() {
    let g = fold_all(&[reaction_pct(30), reaction_pct(50)]).expect("a grant");
    assert_eq!(g.pct, Some(50));
    let g =
        fold_all(&[aura("normals", 50), aura("normals", 25), aura("rune", 80)]).expect("a grant");
    assert_eq!(
        g.aura_cooldown_pct,
        cooldowns(Some(25), None, Some(80), None)
    );
    let g = fold_all(&[stagger(300), stagger(150), poise(20), poise(40)]).expect("a grant");
    assert_eq!((g.stagger_pct, g.poise), (Some(150), Some(40)));
}

#[test]
fn the_force_folds_and_a_later_one_replaces_wholesale() {
    let g = fold_all(&[beam(3)]).expect("a grant");
    assert_eq!(
        g.force,
        Some(ReactionForceGrant {
            steps: None,
            full_gauge: true,
            min_spirit: 3,
            min_presses: 0,
        })
    );
    let g = fold_all(&[aaaaab(5)]).expect("a grant");
    assert_eq!(
        g.force,
        Some(ReactionForceGrant {
            steps: Some(StepRef::Path(vec![
                Press::Main,
                Press::Main,
                Press::Main,
                Press::Main,
                Press::Main,
                Press::Smash
            ])),
            full_gauge: false,
            min_spirit: 0,
            min_presses: 5,
        })
    );
    // Nothing of the earlier naming stays.
    let g = fold_all(&[
        beam(3),
        kind(json!({ "type": "reaction_force", "steps": "normals" })),
    ])
    .expect("a grant");
    assert_eq!(
        g.force,
        Some(ReactionForceGrant {
            steps: Some(StepRef::Group(StepGroup::Normals)),
            full_gauge: false,
            min_spirit: 0,
            min_presses: 0,
        })
    );
}

#[test]
fn hand_built_numbers_are_held_to_their_range_again() {
    assert_eq!(fold_all(&[reaction_pct(5000)]).unwrap().pct, Some(1000));
    assert_eq!(fold_all(&[stagger(5000)]).unwrap().stagger_pct, Some(1000));
    assert_eq!(fold_all(&[poise(5000)]).unwrap().poise, Some(1000));
    assert_eq!(
        fold_all(&[aura("area", 5000)]).unwrap().aura_cooldown_pct,
        cooldowns(None, None, None, Some(1000))
    );
    // And the floor: 0 is held to 1.
    assert_eq!(fold_all(&[reaction_pct(0)]).unwrap().pct, Some(1));
    assert_eq!(fold_all(&[poise(0)]).unwrap().poise, Some(1));
    let force = fold_all(&[beam(9)]).unwrap().force.unwrap();
    assert_eq!(force.min_spirit, 3);
    let force = fold_all(&[beam(0)]).unwrap().force.unwrap();
    assert_eq!(force.min_spirit, 1);
    let force = fold_all(&[aaaaab(9)]).unwrap().force.unwrap();
    assert_eq!(force.min_presses, 5);
    let force = fold_all(&[aaaaab(0)]).unwrap().force.unwrap();
    assert_eq!(force.min_presses, 1);
}

#[test]
fn a_force_the_validator_would_refuse_changes_nothing() {
    let neither = kind(json!({ "type": "reaction_force" }));
    let both = kind(json!({ "type": "reaction_force", "steps": "normals", "full_gauge": true }));
    let presses_on_gauge =
        kind(json!({ "type": "reaction_force", "full_gauge": true, "min_presses": 2 }));
    let earlier = fold_all(&[beam(3)]);
    for bad in [neither, both, presses_on_gauge] {
        assert_eq!(fold_all(std::slice::from_ref(&bad)), None);
        assert_eq!(fold_all(&[beam(3), bad]), earlier);
    }
}

#[test]
fn any_other_kind_changes_nothing() {
    let others = [
        kind(json!({ "type": "down_bonus_pct", "pct": 1 })),
        kind(json!({ "type": "smash_damage_pct", "pct": 1 })),
        kind(json!({ "type": "element_of", "source": "cycle", "full_gauge": true })),
        kind(json!({ "type": "repeat_poise", "poise_damage": 5 })),
    ];
    for other in &others {
        assert_eq!(fold_all(std::slice::from_ref(other)), None);
    }
    let set = fold_all(&[reaction_pct(30), beam(3)]);
    for other in others {
        let mut g = set.clone();
        reaction_fold(&mut g, &other);
        assert_eq!(g, set);
    }
}

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 10, "per_step": 5, "step_cap": 10, "per_reaction": 5,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn plain_gauge() -> Value {
    let mut g = gauge();
    g.as_object_mut().unwrap().remove("per_reaction");
    g
}

fn spirit(extra: Option<Value>) -> Value {
    let mut level = vec![json!({ "type": "damage_pct", "pct": 1 })];
    level.extend(extra);
    json!({ "type": "spirit", "decay_ticks": 1200, "levels": [[], [], level] })
}

fn neutral() -> Value {
    json!({ "type": "down_bonus_pct", "pct": 1 })
}

fn smash_damage() -> Value {
    json!({ "type": "smash_damage_pct", "pct": 1 })
}

fn area() -> Value {
    json!({ "type": "area_bonus", "ticks_pct": 10 })
}

/// The Staff's reactions across the four levels: the star meter and the spirit at the style level
/// with the Infusion's first number, the cooldown at upgrade 1, the stagger and poise at upgrade 2
/// and the beam at the capstone.
fn named_setup() -> Setup {
    Setup::new(vec![
        gauge(),
        spirit(Some(json!({ "type": "gauge_fill_pct", "pct": 200 }))),
        reaction_json(30),
    ])
    .level(
        0,
        vec![json!({ "type": "aura_cooldown_pct", "class": "normals", "pct": 50 })],
    )
    .level(
        1,
        vec![
            json!({ "type": "reaction_stagger_pct", "pct": 300 }),
            json!({ "type": "reaction_poise", "damage": 20 }),
            smash_damage(),
        ],
    )
    .level(
        2,
        vec![json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 })],
    )
    .unchecked()
}

fn reaction_json(pct: u32) -> Value {
    json!({ "type": "reaction_pct", "pct": pct })
}

/// The same path naming none of the dormant names: every non-dormant part byte for byte, a neutral
/// kind in place of each dormant kind.
fn baseline_setup() -> Setup {
    Setup::new(vec![plain_gauge(), spirit(None), neutral()])
        .level(0, vec![area()])
        .level(1, vec![area(), smash_damage()])
        .level(2, vec![area()])
        .unchecked()
}

#[test]
fn the_world_folds_the_reactions_along_the_path() {
    let mut r = rig(&named_setup(), 1);
    let want = [
        (0, Some(30), None, None, None, false),
        (1, Some(30), Some(50), None, None, false),
        (2, Some(30), Some(50), Some(300), Some(20), false),
        (3, Some(30), Some(50), Some(300), Some(20), true),
    ];
    for (taken, pct, normals, stagger_pct, poise, force) in want {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_reactions);
        let g = world.reaction_of(state, ME).expect("a grant");
        assert_eq!(g.pct, pct, "{taken}");
        assert_eq!(g.aura_cooldown_pct[0], normals, "{taken}");
        assert_eq!(g.stagger_pct, stagger_pct, "{taken}");
        assert_eq!(g.poise, poise, "{taken}");
        assert_eq!(g.force.is_some(), force, "{taken}");
    }
}

#[test]
fn a_run_naming_none_has_none() {
    let mut r = rig(&baseline_setup(), 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_reactions);
    assert_eq!(world.reaction_of(state, ME), None);
}

// ---- The spirit's and the gauge's numbers ----

fn spirit_of(mut v: Value) -> crate::expertise::Spirit {
    v.as_object_mut().unwrap().remove("type");
    serde_json::from_value(v).expect("a spirit")
}

fn fill(pct: u32) -> Value {
    json!({ "type": "gauge_fill_pct", "pct": pct })
}

fn fold_spirits(spirits: &[Value]) -> crate::sim::world::SpiritGrant {
    use crate::sim::world::{SpiritGrant, spirit_fold};
    let mut g = SpiritGrant::none();
    for v in spirits {
        spirit_fold(&mut g, &spirit_of(v.clone()));
    }
    g
}

#[test]
fn the_spirits_fill_is_carried_replaced_or_kept() {
    let fills = |g: &crate::sim::world::SpiritGrant| {
        g.levels
            .iter()
            .map(|fx| fx.gauge_fill_pct)
            .collect::<Vec<_>>()
    };
    let named = spirit(Some(fill(200)));
    assert_eq!(
        fills(&fold_spirits(std::slice::from_ref(&named))),
        [0, 0, 200]
    );
    // A later level restating it replaces it.
    assert_eq!(
        fills(&fold_spirits(&[named.clone(), spirit(Some(fill(300)))])),
        [0, 0, 300]
    );
    // One listing only `damage_pct` leaves it.
    assert_eq!(
        fills(&fold_spirits(&[named.clone(), spirit(None)])),
        [0, 0, 200]
    );
    // Hand-built, it is held to the most again.
    assert_eq!(
        fills(&fold_spirits(&[spirit(Some(fill(5000)))])),
        [0, 0, 1000]
    );
}

#[test]
fn the_gauge_fill_is_held_inside_the_bar() {
    let g: crate::expertise::Gauge = {
        let mut v = gauge();
        v.as_object_mut().unwrap().remove("type");
        v["per_reaction"] = json!(5000);
        serde_json::from_value(v).expect("a gauge")
    };
    assert_eq!(crate::sim::world::clamped(&g).per_reaction, 10);
    let g = crate::expertise::Gauge {
        per_reaction: 4,
        ..g
    };
    assert_eq!(crate::sim::world::clamped(&g).per_reaction, 4);
}
