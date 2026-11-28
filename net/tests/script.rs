//! The test oracle itself: a straight run of the bot's script is repeatable, plays more than one
//! kind of equipment action, and a leave changes the run.

mod support;

use stella_rain_core::input::EquipAction;
use support::{persistent_flip, script, script_through_action, slot, straight};

fn kind(a: &EquipAction) -> u8 {
    match a {
        EquipAction::Equip { .. } => 0,
        EquipAction::Replace { .. } => 1,
        EquipAction::Extract { .. } => 2,
        EquipAction::Craft { .. } => 3,
        EquipAction::TreePick { .. } => 4,
    }
}

#[test]
fn the_script_plays_actions_and_the_oracle_is_repeatable() {
    let s = script(3, 1500, 2, None);
    let actions: Vec<_> = s
        .eff
        .iter()
        .flat_map(|row| row.iter().filter_map(|i| i.action))
        .collect();
    let mut kinds: Vec<u8> = actions.iter().map(kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert!(actions.len() >= 3, "only {} actions", actions.len());
    assert!(kinds.len() >= 2, "only kinds {kinds:?}");
    let (a, b) = (straight(&s, 3), straight(&s, 3));
    assert_eq!(a, b);
    assert_eq!(a.len(), 1501);
    assert_ne!(a[0], a[600]);
    assert_ne!(a[600], a[1500]);
}

#[test]
fn a_leave_changes_the_run_after_its_tick_and_silences_the_leaver() {
    let plain = script(3, 600, 2, None);
    let left = script(3, 600, 2, Some((slot(2), 300)));
    let (a, b) = (straight(&plain, 3), straight(&left, 3));
    assert_eq!(a[300], b[300]);
    assert_ne!(a[301], b[301]);
    for row in &left.eff[300..] {
        assert_eq!(row[2], Default::default());
    }
}

#[test]
fn a_script_through_the_first_action_ends_a_tail_after_it() {
    for n in [2u8, 3] {
        for who in 0..usize::from(n) {
            let s = script_through_action(n, who, 2, 12);
            let m = s.first_action(who).expect("the script holds the action");
            assert_eq!(s.eff.len(), m + 13, "n {n} slot {who}");
            assert_eq!(s.n, n);
            let reference = script(n, 1500, 2, None);
            assert_eq!(s.first_action(who), reference.first_action(who));
            assert_eq!(s.eff[..], reference.eff[..m + 13], "n {n} slot {who}");
        }
    }
}

#[test]
fn a_prefix_keeps_the_rows_and_the_oracle_hashes() {
    let long = script(2, 700, 2, None);
    let cut = long.prefix(300);
    assert_eq!((cut.eff.len(), cut.n), (300, 2));
    assert_eq!(cut.eff[..], long.eff[..300]);
    assert_eq!(straight(&cut, 2)[..], straight(&long, 2)[..=300]);
}

#[test]
fn a_persistent_flip_changes_the_run_to_the_end_and_the_window_before_it_does_not() {
    let s = script(2, 612, 2, None);
    let oracle = straight(&s, 2);
    let flipped = |w: &std::ops::Range<u32>| {
        let mut f = s.clone();
        for row in &mut f.eff[w.start as usize..w.end as usize] {
            row[1].main = !row[1].main;
        }
        straight(&f, 2)
    };
    let w = persistent_flip(&s, 1, 280, 20, 590);
    assert_eq!(w.end - w.start, 20);
    assert!(w.start >= 280 && w.end <= 590, "{w:?}");
    let hashes = flipped(&w);
    for k in w.end as usize..=612 {
        assert_ne!(hashes[k], oracle[k], "tick {k}");
    }
    if w.start >= 280 + 20 {
        let before = w.start - 20..w.start;
        let hashes = flipped(&before);
        assert!((before.end as usize..=612).any(|k| hashes[k] == oracle[k]));
    }
}

#[test]
fn no_action_in_the_first_forty_ticks() {
    let s = script(2, 40, 2, None);
    assert_eq!((s.first_action(0), s.first_action(1)), (None, None));
}
