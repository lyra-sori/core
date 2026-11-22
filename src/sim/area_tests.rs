//! The area bonus (ADR-SIM-9 points 3 and 4): the grant folds the kind's three numbers, and the
//! lingering areas of the style's player open longer, wider and with the style's proc. Every
//! number is a test value, not content.

use crate::expertise::StyleKind;
use crate::sim::world::{AreaGrant, area_fold};
use serde_json::{Value, json};

fn bonus(ticks: Option<u32>, range: Option<u32>, proc: Option<u32>) -> Value {
    let mut k = json!({ "type": "area_bonus" });
    for (key, v) in [
        ("ticks_pct", ticks),
        ("range_pct", range),
        ("proc_pct", proc),
    ] {
        if let Some(n) = v {
            k[key] = json!(n);
        }
    }
    k
}

fn folded(kinds: &[Value]) -> Option<AreaGrant> {
    let mut g = None;
    for v in kinds {
        let kind: StyleKind = serde_json::from_value(v.clone()).expect("a style kind");
        if let StyleKind::AreaBonus(a) = &kind {
            area_fold(g.get_or_insert_with(AreaGrant::default), a);
        }
    }
    g
}

fn grant(ticks_pct: u32, range_pct: u32, proc_pct: Option<u32>) -> Option<AreaGrant> {
    Some(AreaGrant {
        ticks_pct,
        range_pct,
        proc_pct,
    })
}

/// F1: the kind at the style's own level folds to the grant; a place naming one field replaces
/// that field and leaves the others; a style naming no area bonus has none.
#[test]
fn the_grant_folds_every_field_of_the_kind() {
    let own = bonus(Some(33), Some(20), Some(100));
    assert_eq!(folded(std::slice::from_ref(&own)), grant(33, 20, Some(100)));
    let range = bonus(None, Some(50), None);
    assert_eq!(
        folded(&[own.clone(), range.clone()]),
        grant(33, 50, Some(100))
    );
    let ticks = bonus(Some(10), None, None);
    assert_eq!(folded(&[own, range, ticks]), grant(10, 50, Some(100)));
    assert_eq!(folded(&[]), None);
    assert_eq!(
        folded(&[json!({ "type": "down_bonus_pct", "pct": 5 })]),
        None
    );
}

/// F2: every number past its cap clamps again in the grant.
#[test]
fn each_number_clamps_to_its_cap() {
    assert_eq!(
        folded(&[bonus(Some(5_000), Some(500), Some(500))]),
        grant(1_000, 100, Some(100))
    );
}
