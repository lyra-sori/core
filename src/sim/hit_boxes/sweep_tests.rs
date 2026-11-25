//! The crowd sweep of the hit-box pass (ADR-SIM-9 points 3 and 4): a combo swing records each
//! distinct regular enemy or elite it hits in its player's `sweep_hits`, and sets the sweep once
//! when the record reaches the rules' `sweep_min_enemies`.

use super::*;
use crate::attack::AttackPhase;
use crate::bench_fixtures::worst_case;
use crate::engine::Run;
use crate::event::DomainEvent;
use crate::limits::MAX_SWEEP_COUNT;
use crate::sim::player::COMBO_SLOT;

/// The distance between two enemies of a line, in pixels: more than any radius.
const GAP: i32 = 300;

fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

/// `n` players, a combo run for each present one at place `i`, `crowd` enemies in a line of `GAP`
/// from the origin (enemy `i` at `i * GAP` px, ID ascending with `i`), no boss, no companion.
/// Place `i` is player `i`'s run; the attack has the phases the test gives with `phases`.
fn world(n: u8, key: u32, crowd: usize) -> (World, State) {
    let e = if n == 1 {
        worst_case::warmed_up()
    } else {
        worst_case::warmed_up().into_party(n)
    };
    let Run::V2 { world, state } = e.run() else {
        panic!("the live rules");
    };
    let (mut w, mut s) = (World::clone(world), state.clone());
    w.tuning.sweep_min_enemies = key;
    let template = s.runs[0].clone();
    let enemy = s.enemies[0].clone();
    assert!(!s.enemies.is_empty(), "an enemy to copy");
    s.runs.clear();
    s.enemies.clear();
    s.boss = None;
    s.companions.clear();
    s.orbs.clear();
    s.zones.clear();
    for i in 0..n {
        let p = &mut s.players[slot(i)];
        p.hp = p.max_hp;
        p.invulnerable = 0;
        p.sweep_hits.clear();
        let mut run = template.clone();
        run.owner = slot(i).id();
        run.slot = COMBO_SLOT;
        run.hits = Vec::new();
        run.phase = 0;
        run.tick = 0;
        s.runs.push(run);
    }
    for i in 0..crowd {
        let mut e = enemy.clone();
        e.id = EntityId(10_000 + u32::try_from(i).expect("small"));
        e.at = Point {
            x: Fx::px(i32::try_from(i).expect("small") * GAP),
            y: Fx(0),
        };
        e.hp = 1_000_000;
        s.enemies.push(e);
    }
    (w, s)
}

/// Gives the combo attack of run `place` the phases `kinds`: `a` an active phase with a circle,
/// `r` a recovery, `x` an active phase with no hit box.
fn phases(w: &mut World, s: &State, place: usize, kinds: &str) {
    let phase = |c: char| -> AttackPhase {
        let hit_box = serde_json::json!({ "type": "circle",
            "offset": { "forward": 0, "right": 0 }, "radius": 1000 });
        let v = match c {
            'a' => {
                serde_json::json!({ "kind": "active", "ticks": 4, "hit_box": hit_box })
            }
            'x' => serde_json::json!({ "kind": "active", "ticks": 4 }),
            _ => serde_json::json!({ "kind": "recovery", "ticks": 4 }),
        };
        {
            let p: AttackPhase = serde_json::from_value(v).expect("a phase");
            p
        }
    };
    let at = usize::from(s.runs[place].attack.0);
    w.attacks[at].phases = kinds.chars().map(phase).collect();
}

/// The swing of run `place`: a friendly combo circle at the origin that reaches the first `k`
/// enemies of the line.
fn reaching(place: usize, k: usize) -> Swing {
    let k = i32::try_from(k).expect("small");
    Swing {
        source: Source::Run(place),
        owner: slot(u8::try_from(place).expect("a slot")).id(),
        slot: COMBO_SLOT,
        friendly: true,
        area: Area {
            centre: Point { x: Fx(0), y: Fx(0) },
            facing: Dir::UP,
            radius: Fx::px((k - 1).max(0) * GAP + 20).0,
            arc: None,
            line: None,
        },
        damage: 1,
        damage_type: None,
        rehit_ticks: None,
        breaks_charge: false,
        smash: None,
        combo: true,
        poise_damage: None,
        stagger: None,
        vulnerable: None,
        rune: None,
        once: false,
    }
}

/// One tick of the pass over `swings`.
fn tick(w: &World, s: &mut State, swings: &[Swing]) -> Vec<DomainEvent> {
    s.tick += 1;
    let mut ev = Vec::new();
    let (mut bits, mut found) = (Vec::new(), Vec::new());
    land(w, s, &mut None, swings, (&mut bits, &mut found), &mut ev);
    ev
}

fn sets(ev: &[DomainEvent]) -> Vec<(PlayerIdx, u32)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::SweepSet { player, count } => Some((*player, *count)),
            _ => None,
        })
        .collect()
}

fn record(s: &State, i: u8) -> Vec<u32> {
    s.players[slot(i)]
        .sweep_hits
        .iter()
        .map(|id| id.0)
        .collect()
}

fn ascending(v: &[u32]) -> bool {
    v.windows(2).all(|p| p[0] < p[1])
}

#[test]
fn a_swing_sets_the_sweep_once_at_the_key() {
    let (mut w, mut s) = world(1, 3, 6);
    phases(&mut w, &s, 0, "a");
    let ev = tick(&w, &mut s, &[reaching(0, 2)]);
    assert_eq!(record(&s, 0).len(), 2);
    assert!(sets(&ev).is_empty());
    s.runs[0].tick = 1;
    let ev = tick(&w, &mut s, &[reaching(0, 3)]);
    assert_eq!(record(&s, 0).len(), 3);
    assert_eq!(sets(&ev), vec![(slot(0), 3)]);
    s.runs[0].tick = 2;
    let ev = tick(&w, &mut s, &[reaching(0, 4)]);
    assert_eq!(record(&s, 0).len(), 4);
    assert!(sets(&ev).is_empty(), "once per swing");
    assert!(ascending(&record(&s, 0)));
}

#[test]
fn enemies_hit_in_one_tick_set_it_once_with_the_whole_count() {
    let (mut w, mut s) = world(1, 2, 5);
    phases(&mut w, &s, 0, "a");
    let ev = tick(&w, &mut s, &[reaching(0, 3)]);
    assert_eq!(sets(&ev), vec![(slot(0), 3)]);
    let (mut w, mut s) = world(1, 1, 5);
    phases(&mut w, &s, 0, "a");
    let ev = tick(&w, &mut s, &[reaching(0, 1)]);
    assert_eq!(sets(&ev), vec![(slot(0), 1)]);
}

#[test]
fn without_the_key_nothing_is_recorded() {
    let (mut w, mut s) = world(1, 0, 5);
    phases(&mut w, &s, 0, "a");
    let ev = tick(&w, &mut s, &[reaching(0, 5)]);
    assert!(record(&s, 0).is_empty());
    assert!(sets(&ev).is_empty());
}

#[test]
fn a_rehit_counts_once() {
    let (mut w, mut s) = world(1, 3, 2);
    phases(&mut w, &s, 0, "a");
    for t in 0..6 {
        s.runs[0].tick = t;
        let mut sw = reaching(0, 2);
        sw.rehit_ticks = Some(2);
        let ev = tick(&w, &mut s, &[sw]);
        assert_eq!(record(&s, 0).len(), 2, "tick {t}");
        assert!(sets(&ev).is_empty());
    }
}

#[test]
fn a_disjoint_second_phase_adds_exactly() {
    for (key, want) in [(4, true), (6, true), (7, false)] {
        let (mut w, mut s) = world(1, key, 6);
        phases(&mut w, &s, 0, "aa");
        // Phase 1: the three on the left of the line; phase 2: the three others (its own list).
        let mut left = reaching(0, 3);
        left.area.radius = Fx::px(2 * GAP + 20).0;
        tick(&w, &mut s, &[left]);
        assert_eq!(record(&s, 0).len(), 3);
        s.runs[0].phase = 1;
        s.runs[0].tick = 0;
        s.runs[0].hits.clear();
        let mut right = reaching(0, 6);
        right.area.centre.x = Fx::px(4 * GAP);
        right.area.radius = Fx::px(2 * GAP + 20).0;
        let ev = tick(&w, &mut s, &[right]);
        assert_eq!(record(&s, 0).len(), 6);
        assert_eq!(
            sets(&ev),
            if want { vec![(slot(0), 6)] } else { vec![] },
            "{key}"
        );
    }
}

#[test]
fn a_nested_second_phase_counts_each_enemy_once() {
    for keeps in [true, false] {
        let (mut w, mut s) = world(1, 4, 4);
        phases(&mut w, &s, 0, "aa");
        let ev = tick(&w, &mut s, &[reaching(0, 2)]);
        assert!(sets(&ev).is_empty());
        s.runs[0].phase = 1;
        s.runs[0].tick = 0;
        if !keeps {
            s.runs[0].hits.clear();
        }
        let ev = tick(&w, &mut s, &[reaching(0, 4)]);
        assert_eq!(record(&s, 0).len(), 4, "keeps {keeps}");
        assert_eq!(sets(&ev), vec![(slot(0), 4)], "keeps {keeps}");
    }
}

#[test]
fn the_boss_and_its_parts_are_not_counted() {
    let e = worst_case::warmed_up();
    let Run::V2 { state, .. } = e.run() else {
        panic!("the live rules");
    };
    let boss = state.boss.clone().expect("the bench has a boss");
    let (mut w, mut s) = world(1, 5, 4);
    phases(&mut w, &s, 0, "a");
    let mut b = boss;
    b.at = Point { x: Fx(0), y: Fx(0) };
    b.hp = b.max_hp.max(1_000_000);
    b.invulnerable = 0;
    for p in &mut b.parts {
        p.hp = p.hp.max(1_000_000);
    }
    let ids: Vec<u32> = std::iter::once(b.id.0)
        .chain(b.parts.iter().map(|p| p.id.0))
        .collect();
    s.boss = Some(b);
    let mut sw = reaching(0, 4);
    sw.area.radius = Fx::px(3 * GAP + 20).0;
    let ev = tick(&w, &mut s, &[sw]);
    assert_eq!(record(&s, 0).len(), 4);
    assert!(record(&s, 0).iter().all(|id| !ids.contains(id)));
    assert!(sets(&ev).is_empty());
}

#[test]
fn what_is_not_a_swing_does_not_count() {
    let (mut w, mut s) = world(1, 3, 5);
    phases(&mut w, &s, 0, "a");
    let mut not = reaching(0, 5);
    not.combo = false;
    let ev = tick(&w, &mut s, &[not]);
    assert!(record(&s, 0).is_empty());
    assert!(sets(&ev).is_empty());
    let mut hostile = reaching(0, 5);
    hostile.friendly = false;
    tick(&w, &mut s, &[hostile]);
    assert!(record(&s, 0).is_empty());
}

#[test]
fn the_next_swing_starts_clean() {
    let (mut w, mut s) = world(1, 5, 5);
    phases(&mut w, &s, 0, "a");
    let ev = tick(&w, &mut s, &[reaching(0, 5)]);
    assert_eq!(sets(&ev).len(), 1);
    // The next step: a fresh run and list, its first active tick.
    s.runs[0].tick = 0;
    s.runs[0].hits.clear();
    let ev = tick(&w, &mut s, &[reaching(0, 2)]);
    assert_eq!(record(&s, 0).len(), 2);
    assert!(sets(&ev).is_empty());
}

#[test]
fn a_gap_between_active_phases_does_not_clear() {
    let (mut w, mut s) = world(1, 9, 4);
    phases(&mut w, &s, 0, "arara");
    tick(&w, &mut s, &[reaching(0, 2)]);
    assert_eq!(record(&s, 0).len(), 2);
    s.runs[0].phase = 2;
    s.runs[0].tick = 0;
    s.runs[0].hits.clear();
    tick(&w, &mut s, &[reaching(0, 4)]);
    assert_eq!(record(&s, 0).len(), 4, "the first group's enemies stay");
}

#[test]
fn a_phase_with_no_hit_box_does_not_hide_the_first_boxed_one() {
    let (mut w, mut s) = world(1, 9, 4);
    phases(&mut w, &s, 0, "xa");
    s.players[slot(0)].sweep_hits = vec![EntityId(77)];
    s.runs[0].phase = 1;
    tick(&w, &mut s, &[reaching(0, 2)]);
    assert_eq!(record(&s, 0).len(), 2, "the first boxed phase clears");
}

#[test]
fn standing_down_empties_the_record() {
    let (mut w, mut s) = world(2, 9, 4);
    phases(&mut w, &s, 0, "a");
    tick(&w, &mut s, &[reaching(0, 4)]);
    assert_eq!(record(&s, 0).len(), 4);
    let mut ev = Vec::new();
    crate::sim::player::stand_down(&w, &mut s, slot(0), &mut ev);
    assert!(record(&s, 0).is_empty());
}

#[test]
fn each_player_keeps_a_record_and_sets_its_own_sweep() {
    let (mut w, mut s) = world(3, 3, 3);
    phases(&mut w, &s, 0, "a");
    let swings = [reaching(0, 3), reaching(1, 3), reaching(2, 0)];
    let mut swings = swings;
    // Player 2's swing reaches nothing: far away.
    swings[2].area.centre.y = Fx::px(5_000);
    let ev = tick(&w, &mut s, &swings);
    assert_eq!(record(&s, 0).len(), 3);
    assert_eq!(record(&s, 1).len(), 3);
    assert!(record(&s, 2).is_empty());
    assert_eq!(sets(&ev), vec![(slot(0), 3), (slot(1), 3)]);
}

#[test]
fn a_downed_players_swing_counts_nothing() {
    let (mut w, mut s) = world(2, 1, 3);
    phases(&mut w, &s, 0, "a");
    s.players[slot(1)].hp = 0;
    let ev = tick(&w, &mut s, &[reaching(1, 3)]);
    assert!(record(&s, 1).is_empty());
    assert!(sets(&ev).is_empty());
}

#[test]
fn the_record_is_capped_and_stays_ascending() {
    let cap = usize::from(MAX_SWEEP_COUNT);
    let (mut w, mut s) = world(1, u32::from(MAX_SWEEP_COUNT), cap);
    phases(&mut w, &s, 0, "aa");
    // Every enemy sits at the origin, the highest IDs reached first.
    for e in &mut s.enemies {
        e.at = Point { x: Fx(0), y: Fx(0) };
    }
    let mut first = reaching(0, 1);
    first.area.radius = Fx::px(50).0;
    // The first swing hits them all; the order of arrival is by ID (ascending) in the pass, so
    // seed the record with the highest half out of order to prove the insert is a search.
    s.players[slot(0)].sweep_hits = (cap / 2..cap)
        .map(|i| EntityId(10_000 + u32::try_from(i).expect("small")))
        .collect();
    s.runs[0].tick = 1; // not the first tick: the seeded record stays
    let ev = tick(&w, &mut s, &[first]);
    let rec = record(&s, 0);
    assert_eq!(rec.len(), cap);
    assert!(ascending(&rec));
    assert_eq!(sets(&ev), vec![(slot(0), u32::from(MAX_SWEEP_COUNT))]);
    // A 501st distinct enemy is not inserted and sets nothing more.
    let mut extra = s.enemies[0].clone();
    extra.id = EntityId(20_000);
    s.enemies.push(extra);
    s.runs[0].hits.clear();
    let mut again = reaching(0, 1);
    again.area.radius = Fx::px(50).0;
    let ev = tick(&w, &mut s, &[again]);
    assert_eq!(record(&s, 0).len(), cap);
    assert!(sets(&ev).is_empty());
}

#[test]
fn the_record_is_reserved_only_when_the_pack_names_the_key() {
    let cap = usize::from(MAX_SWEEP_COUNT);
    let (mut w, mut s) = world(3, 0, 0);
    // The warmed-up case may have reserved the record at load; empty each one first.
    for i in 0..3 {
        s.players[slot(i)].sweep_hits = Vec::new();
    }
    for i in 0..3 {
        assert_eq!(
            s.players[slot(i)].sweep_hits.capacity(),
            0,
            "no key, no room"
        );
    }
    crate::sim::setup::reserve(&w, &mut s);
    assert_eq!(s.players[slot(0)].sweep_hits.capacity(), 0);
    w.tuning.sweep_min_enemies = 5;
    crate::sim::setup::reserve(&w, &mut s);
    for i in 0..3 {
        assert!(s.players[slot(i)].sweep_hits.capacity() >= cap, "slot {i}");
    }
    // A plain clone has only its length; reserving again gives the room back.
    let mut copy = s.clone();
    crate::sim::setup::reserve(&w, &mut copy);
    assert!(copy.players[slot(2)].sweep_hits.capacity() >= cap);
}
