//! The enemy aura row (ADR-SIM-5 point 2, ADR-SIM-9 points 3 and 5): a friendly hit of a listed
//! element lays, refreshes or replaces the one aura slot of the foe it hits, at most once per
//! attacker, per source class and per cooldown. A child of `down_tests`, on its rig; every number is
//! a test value, not content.

use super::*;
use crate::attack::DamageType;
use crate::rune::Rune;
use crate::sim::entity::Who;
use crate::sim::state::ContentStatus;
use crate::sim::world::World;
use crate::statuses::Statuses;
use serde_json::{Value, json};

/// First content row of the table (after the eight built-ins): the aura.
const AURA: u8 = 8;

fn row(id: &str, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": 1, "ticks": ticks })
}

const ALL: [&str; 3] = ["regular", "elite", "boss"];

/// The aura row: five elements, cooldowns `normals`, `smashes` and 30 for the area.
fn aura_row(targets: &[&str], normals: u16) -> Value {
    let mut a = row("aura", 300, targets);
    a["aura"] = json!({
        "elements": ["pyro", "hydro", "electro", "cryo", "dendro"],
        "apply_cooldowns": { "normals": normals, "smashes": 60, "area": 30 }
    });
    a
}

/// The test table: the aura at table index 8, then `fillers` rows `f1`, `f2`, ...
fn table_of(aura: Value, fillers: usize) -> Vec<Value> {
    let mut rows = vec![aura];
    for i in 1..=fillers {
        rows.push(row(&format!("f{i}"), 100, &ALL));
    }
    rows
}

fn table() -> Vec<Value> {
    table_of(aura_row(&ALL, 60), 0)
}

fn setup_with(rows: Vec<Value>, own: Vec<Value>) -> Setup {
    Setup::new(own).status_rows(rows).unchecked()
}

fn setup() -> Setup {
    setup_with(table(), vec![])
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

/// What kind of hit a test lands.
#[derive(Clone, Copy)]
enum Src {
    /// A combo step's normal press.
    Normal,
    /// A combo step's smash press.
    Smash,
    /// A rune's own attack (`combo` false).
    Rune(Rune),
    /// An orb, a zone or a skill: friendly, no combo, no rune.
    Plain,
    /// A damage-over-time tick.
    Dot,
    /// A kill burst or another chained hit.
    Chain,
}

/// A friendly hit of `damage` by player `who`, owned by `owner` (default: the player), on
/// `target`, of `element`, from `src`. The events it reported.
fn hit_as(
    r: &mut Rig,
    who: u8,
    owner: Option<EntityId>,
    target: Who,
    element: Option<DamageType>,
    src: Src,
    damage: u32,
) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let me = slot(who);
        if let Src::Normal | Src::Smash = src {
            s.players[me].combo.path = u32::from(matches!(src, Src::Smash));
            s.players[me].combo.depth = 1;
        }
        let b = crate::sim::Shot {
            at: s.at(target),
            owner: owner.unwrap_or_else(|| s.players.id(me)),
            friendly: true,
            damage,
            damage_type: element,
            breaks_charge: false,
            smash: None,
            combo: matches!(src, Src::Normal | Src::Smash),
            rune: match src {
                Src::Rune(rune) => Some(rune),
                _ => None,
            },
            chain: matches!(src, Src::Chain),
            dot: matches!(src, Src::Dot),
        };
        let mut ev = Vec::new();
        crate::sim::damage(w, s, me, b, target, &mut ev);
        ev
    })
}

fn hit(
    r: &mut Rig,
    who: u8,
    target: Who,
    element: DamageType,
    src: Src,
    damage: u32,
) -> Vec<DomainEvent> {
    hit_as(r, who, None, target, Some(element), src, damage)
}

fn store_of(s: &State, who: Who) -> &crate::sim::state::StatusStore {
    match who {
        Who::Enemy(i) => &s.enemies[i].statuses,
        Who::Boss => &s.boss.as_ref().expect("a boss").statuses,
        Who::BossPart(i) => &s.boss.as_ref().expect("a boss").parts[i].statuses,
        Who::Player(_) | Who::Companion(_) => panic!("no content slots there"),
    }
}

/// The content slots of `who`.
fn aura_of(r: &mut Rig, who: Who) -> Vec<ContentStatus> {
    store_of(st(&mut r.e), who)
        .content
        .iter()
        .copied()
        .collect()
}

/// The aura cooldown cells of `who`: per player slot, per class.
fn cells_of(r: &mut Rig, who: Who) -> [[u8; 4]; 3] {
    store_of(st(&mut r.e), who).aura_cooldown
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

/// The `StatusApplied` events of the aura row: stacks, duration and source of each.
fn applied(ev: &[DomainEvent]) -> Vec<(EntityId, u16, u32, Option<EntityId>)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::StatusApplied {
                target,
                status,
                stacks,
                duration_ticks,
                source,
            } if status.as_str() == "aura" => Some((*target, *stacks, *duration_ticks, *source)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_rig_lands_a_shot_at_its_exact_damage_and_the_bundled_table_has_no_aura() {
    let mut r = rig(&setup(), 1);
    assert_eq!(AURA as usize, crate::limits::MAX_BUILTIN_SLOTS);
    let ev = hit_as(&mut r, 0, None, Who::Enemy(0), None, Src::Normal, 1000);
    assert_eq!(damages(&ev), vec![1000], "defence 0, a neutral match-up");
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    idle(&mut r, 2);
    let me = id_of(&mut r, 0);
    assert_eq!(me, st(&mut r.e).players.id(slot(0)));
    assert!(Statuses::bundled().rows().iter().all(|x| x.aura.is_none()));
}
