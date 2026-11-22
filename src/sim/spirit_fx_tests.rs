//! The spirit's size, rune-cooldown, extra-press and raise effects (ADR-SIM-9): each folds into
//! the spirit grant, per level, and plays at the player's current level. Every number is a test
//! value, not content.

use crate::expertise::MAX_COUNTED_PRESSES;
use crate::limits::{MAX_SIZE_STACKS, MAX_SPIRIT_LEVEL};
use crate::rewards::MAX_RUNE_HASTE_PCT;
use crate::sim::world::{SpiritGrant, spirit_fold};
use serde_json::{Value, json};

fn spirit(v: Value) -> crate::expertise::Spirit {
    serde_json::from_value(v).expect("a spirit")
}

fn folded(spirits: &[Value]) -> SpiritGrant {
    let mut g = SpiritGrant::none();
    for v in spirits {
        spirit_fold(&mut g, &spirit(v.clone()));
    }
    g
}

/// F1: each effect lands in its own level's entry and no other field moves.
#[test]
fn each_effect_folds_into_its_level() {
    let g = folded(&[json!({ "decay_ticks": 100, "levels": [
        [{ "type": "size_stack_cap", "stacks": 2 }],
        [{ "type": "size_stack_ticks_pct", "pct": 50 }],
        [{ "type": "size_stacks_per_hit", "stacks": 2 },
         { "type": "rune_cooldown_pct", "pct": 30 },
         { "type": "extra_presses", "presses": 3 }]
    ] })]);
    assert_eq!(g.levels[0].size_stack_cap, 2);
    assert_eq!(g.levels[1].size_stack_ticks_pct, 50);
    assert_eq!(
        (
            g.levels[2].size_stacks_per_hit,
            g.levels[2].rune_cooldown_pct,
            g.levels[2].extra_presses
        ),
        (2, 30, 3)
    );
    let l0 = g.levels[0];
    assert_eq!(
        (
            l0.size_stack_ticks_pct,
            l0.size_stacks_per_hit,
            l0.rune_cooldown_pct,
            l0.extra_presses,
            l0.damage_pct
        ),
        (0, 0, 0, 0, 0)
    );
    let l1 = g.levels[1];
    assert_eq!((l1.size_stack_cap, l1.extra_presses), (0, 0));
}

/// F2: a later fold replaces the same effect of the same level only; an entry past the table
/// extends it up to `MAX_SPIRIT_LEVEL`.
#[test]
fn a_later_fold_replaces_that_levels_effect_only() {
    let g = folded(&[
        json!({ "decay_ticks": 100, "levels": [
            [{ "type": "size_stack_cap", "stacks": 2 }, { "type": "extra_presses", "presses": 1 }],
            [{ "type": "size_stack_cap", "stacks": 1 }]
        ] }),
        json!({ "decay_ticks": 100, "levels": [
            [{ "type": "size_stack_cap", "stacks": 3 }], [], [{ "type": "rune_cooldown_pct", "pct": 10 }]
        ] }),
    ]);
    assert_eq!(g.levels.len(), usize::from(MAX_SPIRIT_LEVEL));
    assert_eq!(g.levels[0].size_stack_cap, 3);
    assert_eq!(
        g.levels[0].extra_presses, 1,
        "an effect it does not list stays"
    );
    assert_eq!(
        g.levels[1].size_stack_cap, 1,
        "an empty entry changes nothing"
    );
    assert_eq!(g.levels[2].rune_cooldown_pct, 10);
}

/// F3: a value past its cap (one the validator refuses) is held to it.
#[test]
fn the_folds_are_clamped_again() {
    let g = folded(&[json!({ "decay_ticks": 100, "levels": [[
        { "type": "size_stack_cap", "stacks": 200 },
        { "type": "size_stacks_per_hit", "stacks": 200 },
        { "type": "rune_cooldown_pct", "pct": 5000 },
        { "type": "extra_presses", "presses": 99 },
        { "type": "size_stack_ticks_pct", "pct": 4_000_000_000u32 }
    ]] })]);
    let fx = g.levels[0];
    assert_eq!(fx.size_stack_cap, u32::from(MAX_SIZE_STACKS));
    assert_eq!(fx.size_stacks_per_hit, u32::from(MAX_SIZE_STACKS));
    assert_eq!(fx.rune_cooldown_pct, MAX_RUNE_HASTE_PCT);
    assert_eq!(fx.extra_presses, MAX_COUNTED_PRESSES);
    assert_eq!(fx.size_stack_ticks_pct, crate::limits::MAX_PCT);
}

/// F4: `raise_per_smash` is spirit-wide: absent it is 1, it is held to 1 to the top level, a later
/// spirit naming none keeps the earlier one and one naming a number replaces it.
#[test]
fn the_raise_is_spirit_wide() {
    let with = |n: Option<u32>| match n {
        Some(n) => json!({ "decay_ticks": 100, "raise_per_smash": n, "levels": [[]] }),
        None => json!({ "decay_ticks": 100, "levels": [[]] }),
    };
    assert_eq!(folded(&[with(None)]).raise_per_smash, 1);
    assert_eq!(folded(&[with(Some(2))]).raise_per_smash, 2);
    assert_eq!(folded(&[with(Some(9))]).raise_per_smash, MAX_SPIRIT_LEVEL);
    assert_eq!(folded(&[with(Some(2)), with(None)]).raise_per_smash, 2);
    assert_eq!(folded(&[with(Some(2)), with(Some(1))]).raise_per_smash, 1);
}
