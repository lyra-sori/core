//! The counter bonus's four extra effects (`pull_round`, `fill_size_stacks`, `clear_bullets`,
//! `fire_runes`): the fold into the grant, and their payout at a taken counter's first landed
//! combo hit. Every number is a test value, not content.

use super::world::{CounterGrant, counter_fold};
use crate::expertise::{CounterBonus, CounterEffect};
use crate::fixed::Fx;
use crate::rewards::MAX_BURST_RADIUS_PX;
use crate::validate::limits::MAX_PULL_TICKS;

fn bonus(effects: Vec<CounterEffect>) -> CounterBonus {
    CounterBonus {
        window_ticks: 30,
        effects,
    }
}

fn folded(levels: &[Vec<CounterEffect>]) -> CounterGrant {
    let mut g = CounterGrant::none();
    for l in levels {
        counter_fold(&mut g, &bonus(l.clone()));
    }
    g
}

/// F1: the four effects fold into their fields, a later level replaces the same effect and keeps
/// the others, a radius past the cap clamps, and a counter naming none keeps `pays()` as it was.
#[test]
fn the_four_effects_fold_into_the_grant() {
    let g = folded(&[vec![
        CounterEffect::PullRound {
            radius_px: 96,
            ticks: 12,
        },
        CounterEffect::FillSizeStacks {},
        CounterEffect::ClearBullets { radius_px: 64 },
        CounterEffect::FireRunes {},
    ]]);
    assert_eq!(g.pull_round, Fx::px(96).0);
    assert_eq!(g.pull_ticks, 12);
    assert!(g.fill_size_stacks);
    assert_eq!(g.clear_bullets, Fx::px(64).0);
    assert!(g.fire_runes);
    assert!(g.pays());

    let none = folded(&[vec![CounterEffect::DamagePct { pct: 50 }]]);
    assert_eq!(none.pull_round, 0);
    assert_eq!(none.pull_ticks, 0);
    assert!(!none.fill_size_stacks && !none.fire_runes);
    assert_eq!(none.clear_bullets, 0);
    assert_eq!(none.pays(), none.refund_evade || none.gauge_fill_pct > 0);
    assert!(!none.pays());
    let refund = folded(&[vec![CounterEffect::RefundEvade {}]]);
    assert!(refund.pays());
    let gauge = folded(&[vec![CounterEffect::GaugeFillPct { pct: 5 }]]);
    assert!(gauge.pays());

    // Each of the four alone pays.
    for e in [
        CounterEffect::PullRound {
            radius_px: 1,
            ticks: 1,
        },
        CounterEffect::FillSizeStacks {},
        CounterEffect::ClearBullets { radius_px: 1 },
        CounterEffect::FireRunes {},
    ] {
        assert!(folded(&[vec![e.clone()]]).pays(), "{e:?}");
    }

    let later = folded(&[
        vec![
            CounterEffect::PullRound {
                radius_px: 96,
                ticks: 12,
            },
            CounterEffect::FillSizeStacks {},
            CounterEffect::ClearBullets { radius_px: 64 },
            CounterEffect::FireRunes {},
        ],
        vec![CounterEffect::PullRound {
            radius_px: 48,
            ticks: 20,
        }],
    ]);
    assert_eq!((later.pull_round, later.pull_ticks), (Fx::px(48).0, 20));
    assert!(later.fill_size_stacks && later.fire_runes);
    assert_eq!(later.clear_bullets, Fx::px(64).0);

    let huge = folded(&[vec![
        CounterEffect::PullRound {
            radius_px: MAX_BURST_RADIUS_PX + 100,
            ticks: MAX_PULL_TICKS + 5,
        },
        CounterEffect::ClearBullets {
            radius_px: MAX_BURST_RADIUS_PX + 100,
        },
    ]]);
    assert_eq!(
        huge.pull_round,
        Fx::px(i32::try_from(MAX_BURST_RADIUS_PX).unwrap()).0
    );
    assert_eq!(
        huge.clear_bullets,
        Fx::px(i32::try_from(MAX_BURST_RADIUS_PX).unwrap()).0
    );
    assert_eq!(huge.pull_ticks, MAX_PULL_TICKS);
}
