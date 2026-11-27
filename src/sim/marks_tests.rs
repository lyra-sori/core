//! The mark row: a content row with a `detonate` hook (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and
//! 5). A style naming `mark_cap` marks the enemies its normal combo hits land on, a smash hit
//! consumes the stacks and bursts, and a marked enemy that dies passes them on. A child of
//! `down_tests`, on its rig; every number is a test value, not content.

use super::*;
use crate::sim::entity::{Applied, Applier, Who};
use crate::sim::state::ContentStatus;
use crate::sim::world::World;

/// First content row of the table (after the eight built-ins).
const FIRST: u8 = 8;
const MARK: u8 = FIRST;
const LULL: u8 = FIRST + 1;
const INFECTION: u8 = FIRST + 2;

fn row(id: &str, cap: u8, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": cap, "ticks": ticks })
}

/// The test table: `mark`, `lull`, `infection`, then `r1` to `r3`. `boss_pct` is the mark row's.
fn table_with(boss_pct: u32) -> Vec<Value> {
    let all = ["regular", "elite", "boss"];
    let mut mark = row("mark", 3, 300, &all);
    mark["detonate"] = json!({ "by": "smash_hit", "pct_per_stack": 20, "boss_pct": boss_pct });
    mark["on_death"] = json!({ "spread": { "count": 2, "radius": 48, "stacks": "carry" } });
    let mut lull = row("lull", 1, 180, &["regular"]);
    lull["control"] = json!({ "type": "sleep", "breaks_on_hit": true });
    let mut infection = row("infection", 1, 300, &all);
    infection["on_death"] = json!({
        "burst": { "radius": 48, "damage_pct": 30 },
        "spread": { "count": 2, "radius": 48, "stacks": 1 }
    });
    let mut rows = vec![mark, lull, infection];
    for i in 1..=3 {
        rows.push(row(&format!("r{i}"), 1, 100, &all));
    }
    rows
}

fn table() -> Vec<Value> {
    table_with(100)
}

/// The style: `mark_cap` with every effect, and the spread.
fn marks_style() -> Vec<Value> {
    vec![
        json!({ "type": "mark_cap", "cap": 5, "effects": [
            { "type": "doom", "delay_ticks": 60, "pct": 50 },
            { "type": "vs_status", "row": "lull", "pct": 50 },
            { "type": "kill_marks", "radius": 64, "stacks": 2 } ] }),
        json!({ "type": "mark_spread", "count": 2, "radius": 48 }),
    ]
}

fn setup(own: Vec<Value>) -> Setup {
    Setup::new(own).status_rows(table()).unchecked()
}

fn with<R>(r: &mut Rig, f: impl FnOnce(&World, &mut State) -> R) -> R {
    match r.e.run_mut() {
        Run::V2 { world, state } => f(world, state),
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn id_of(r: &mut Rig, player: u8) -> EntityId {
    st(&mut r.e).players.id(slot(player))
}

/// One direct application of `stacks` stacks, with the events it reported.
fn put(
    r: &mut Rig,
    who: Who,
    row: u8,
    stacks: u8,
    source: EntityId,
    power: u32,
) -> (Applied, Vec<DomainEvent>) {
    with(r, |w, s| {
        let mut ev = Vec::new();
        let got = s.apply_content_row(w, who, row, stacks, Applier { source, power }, &mut ev);
        (got, ev)
    })
}

/// A combo hit of `damage` by player `who` on `target`: a smash press (path 1, depth 1) or a
/// normal one (path 0, depth 1). The events it reported.
fn hit(r: &mut Rig, who: u8, target: Who, smash: bool, damage: u32) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let me = slot(who);
        s.players[me].combo.path = u32::from(smash);
        s.players[me].combo.depth = 1;
        let b = crate::sim::Shot {
            at: s.at(target),
            owner: s.players.id(me),
            friendly: true,
            damage,
            damage_type: None,
            breaks_charge: false,
            smash: None,
            combo: true,
            rune: None,
            chain: false,
            dot: false,
        };
        let mut ev = Vec::new();
        crate::sim::damage(w, s, me, b, target, &mut ev);
        ev
    })
}

/// The content slots of `who`.
fn marks_of(r: &mut Rig, who: Who) -> Vec<ContentStatus> {
    let s = st(&mut r.e);
    let store = match who {
        Who::Enemy(i) => &s.enemies[i].statuses,
        Who::Boss => &s.boss.as_ref().expect("a boss").statuses,
        Who::BossPart(i) => &s.boss.as_ref().expect("a boss").parts[i].statuses,
        Who::Player(_) | Who::Companion(_) => panic!("no content slots there"),
    };
    store.content.iter().copied().collect()
}

/// `n` ticks with no input.
fn idle(r: &mut Rig, n: u32) {
    for _ in 0..n {
        r.tick(Input::default());
    }
}

fn damages(ev: &[DomainEvent]) -> Vec<u32> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .collect()
}

#[test]
fn the_rig_lands_an_unmarked_shot_at_its_exact_damage() {
    let mut r = rig(&setup(vec![]), 1);
    assert_eq!((MARK, LULL, INFECTION), (8, 9, 10));
    assert_eq!(FIRST as usize, crate::limits::MAX_BUILTIN_SLOTS);
    let ev = hit(&mut r, 0, Who::Enemy(0), false, 1000);
    assert_eq!(damages(&ev), vec![1000], "defence 0, a neutral match-up");
    assert!(marks_of(&mut r, Who::Enemy(0)).is_empty());
    // A direct put and an idle tick: the helpers the groups below use.
    let me = id_of(&mut r, 0);
    assert_eq!(
        put(&mut r, Who::Enemy(0), MARK, 1, me, 1000).0,
        Applied::Put
    );
    idle(&mut r, 1);
    assert_eq!(marks_of(&mut r, Who::Enemy(0)).len(), 1);
    assert_eq!(marks_style().len(), 2);
}
