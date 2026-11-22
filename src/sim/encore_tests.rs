//! The encore (ADR-SIM-9 points 3 and 4): the grant folds every field of the kind, and the rule
//! plays the window, the deeper start, the speed and the wave presses. Every number is a test
//! value, not content.

use crate::expertise::{Encore, StepRef};
use crate::sim::world::{EncoreGrant, encore_fold};
use serde_json::{Value, json};

fn encore(v: Value) -> Encore {
    serde_json::from_value(v).expect("an encore")
}

fn folded(encores: &[Value]) -> Option<EncoreGrant> {
    let mut g = None;
    for v in encores {
        encore_fold(&mut g, &encore(v.clone()));
    }
    g
}

fn aaaaab() -> Value {
    json!(["main", "main", "main", "main", "main", "smash"])
}

/// F1: the grant carries the whole kind; a later level's required fields replace the earlier
/// ones, a `wave_presses` it does not name stays, and every number is held to its cap.
#[test]
fn the_grant_folds_every_field_of_the_kind() {
    let own = json!({ "step": aaaaab(), "skip_presses": 2, "ticks": 180, "speed_pct": 25 });
    let g = folded(std::slice::from_ref(&own)).expect("a grant");
    assert_eq!(g.step, encore(own.clone()).step);
    assert_eq!(
        (g.skip_presses, g.ticks, g.speed_pct, g.wave_presses),
        (2, 180, 25, 0)
    );

    // A later place restating the required fields.
    let again = json!({ "step": aaaaab(), "skip_presses": 3, "ticks": 300, "speed_pct": 25 });
    let g = folded(&[own.clone(), again.clone()]).expect("a grant");
    assert_eq!(
        (g.skip_presses, g.ticks, g.speed_pct, g.wave_presses),
        (3, 300, 25, 0)
    );

    // A later place naming `wave_presses`, and a still later one that does not: it stays.
    let waves = json!({ "step": aaaaab(), "skip_presses": 3, "ticks": 300, "speed_pct": 25,
        "wave_presses": 1 });
    let g = folded(&[own.clone(), again.clone(), waves.clone(), again.clone()]).expect("a grant");
    assert_eq!(g.wave_presses, 1);
    assert_eq!((g.skip_presses, g.ticks), (3, 300));

    // A later level's step replaces the earlier one.
    let smashes = json!({ "step": "smashes", "skip_presses": 3, "ticks": 300, "speed_pct": 25 });
    let g = folded(&[own, smashes.clone()]).expect("a grant");
    assert_eq!(g.step, encore(smashes).step);
    assert!(matches!(g.step, StepRef::Group(_)));
}

/// F1: each number past its cap clamps.
#[test]
fn the_grant_holds_each_number_to_its_cap() {
    let big = json!({ "step": aaaaab(), "skip_presses": 9, "ticks": 5000, "speed_pct": 900,
        "wave_presses": 99 });
    let g = folded(&[big]).expect("a grant");
    assert_eq!(g.ticks, u32::from(crate::limits::MAX_ENCORE_TICKS));
    assert_eq!(g.ticks, 1_800);
    assert_eq!(g.speed_pct, crate::run_stats::MAX_ATTACK_SPEED_PCT);
    assert_eq!(g.speed_pct, 800);
    assert_eq!(g.wave_presses, crate::expertise::MAX_COUNTED_PRESSES);
    assert_eq!(g.wave_presses, 16);
    assert_eq!(
        u32::from(g.skip_presses),
        crate::validate::limits::MAX_COMBO_DEPTH - 2
    );
}

/// F1: a style with no encore has none.
#[test]
fn a_style_with_no_encore_has_none() {
    assert_eq!(folded(&[]), None);
}
