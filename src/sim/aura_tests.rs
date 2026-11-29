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
use crate::sim::world::status_table::{AuraRt, StatusTable};
use crate::statuses::{StatusRow, Statuses};
use serde_json::{Value, json};

/// First content row of the table (after the eight built-ins): the aura.
pub(super) const AURA: u8 = 8;

pub(super) fn row(id: &str, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": 1, "ticks": ticks })
}

pub(super) const ALL: [&str; 3] = ["regular", "elite", "boss"];

pub(super) fn pub_row_aura() -> Value {
    aura_row(&ALL, 60)
}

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
pub(super) fn table_of(aura: Value, fillers: usize) -> Vec<Value> {
    let mut rows = vec![aura];
    for i in 1..=fillers {
        rows.push(row(&format!("f{i}"), 100, &ALL));
    }
    rows
}

fn table() -> Vec<Value> {
    table_of(aura_row(&ALL, 60), 0)
}

pub(super) fn setup_with(rows: Vec<Value>, own: Vec<Value>) -> Setup {
    Setup::new(own).status_rows(rows).unchecked()
}

fn setup() -> Setup {
    setup_with(table(), vec![])
}

pub(super) fn with<R>(r: &mut Rig, f: impl FnOnce(&World, &mut State) -> R) -> R {
    match r.e.run_mut() {
        Run::V2 { world, state } => f(world, state),
        Run::V1 { .. } => panic!("the live rules"),
    }
}

pub(super) fn id_of(r: &mut Rig, player: u8) -> EntityId {
    st(&mut r.e).players.id(slot(player))
}

/// What kind of hit a test lands.
#[derive(Clone, Copy)]
pub(super) enum Src {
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
    /// A combo hit that is not a player's friendly one.
    Hostile,
}

/// The shot of a hit of `damage` by player `who`, owned by `owner` (default: the player), on
/// `target`, of `element`, from `src`.
pub(super) fn shot_of(
    s: &mut State,
    who: u8,
    owner: Option<EntityId>,
    target: Who,
    element: Option<DamageType>,
    src: Src,
    damage: u32,
) -> crate::sim::Shot {
    let me = slot(who);
    if let Src::Normal | Src::Smash = src {
        s.players[me].combo.path = u32::from(matches!(src, Src::Smash));
        s.players[me].combo.depth = 1;
    }
    crate::sim::Shot {
        at: s.at(target),
        owner: owner.unwrap_or_else(|| s.players.id(me)),
        friendly: !matches!(src, Src::Hostile),
        damage,
        damage_type: element,
        breaks_charge: false,
        smash: None,
        combo: matches!(src, Src::Normal | Src::Smash | Src::Hostile),
        rune: match src {
            Src::Rune(rune) => Some(rune),
            _ => None,
        },
        chain: matches!(src, Src::Chain),
        dot: matches!(src, Src::Dot),
    }
}

/// A hit by player `who` through `damage()`. The events it reported.
pub(super) fn hit_as(
    r: &mut Rig,
    who: u8,
    owner: Option<EntityId>,
    target: Who,
    element: Option<DamageType>,
    src: Src,
    damage: u32,
) -> Vec<DomainEvent> {
    with(r, |w, s| {
        let b = shot_of(s, who, owner, target, element, src, damage);
        let mut ev = Vec::new();
        crate::sim::damage(w, s, slot(who), b, target, &mut ev);
        ev
    })
}

/// The lay alone (no damage), with the answer of `aura::hit` and its events.
pub(super) fn lay(
    r: &mut Rig,
    who: u8,
    target: Who,
    element: DamageType,
    src: Src,
    dealt: u32,
) -> (Option<crate::sim::aura::Laid>, Vec<DomainEvent>) {
    with(r, |w, s| {
        let b = shot_of(s, who, None, target, Some(element), src, dealt);
        let mut ev = Vec::new();
        let got = crate::sim::aura::hit(w, s, slot(who), &b, target, dealt, &mut ev);
        (got, ev)
    })
}

pub(super) fn hit(
    r: &mut Rig,
    who: u8,
    target: Who,
    element: DamageType,
    src: Src,
    damage: u32,
) -> Vec<DomainEvent> {
    hit_as(r, who, None, target, Some(element), src, damage)
}

pub(super) fn store_of(s: &State, who: Who) -> &crate::sim::state::StatusStore {
    match who {
        Who::Enemy(i) => &s.enemies[i].statuses,
        Who::Boss => &s.boss.as_ref().expect("a boss").statuses,
        Who::BossPart(i) => &s.boss.as_ref().expect("a boss").parts[i].statuses,
        Who::Player(_) | Who::Companion(_) => panic!("no content slots there"),
    }
}

/// The content slots of `who`.
pub(super) fn aura_of(r: &mut Rig, who: Who) -> Vec<ContentStatus> {
    store_of(st(&mut r.e), who)
        .content
        .iter()
        .copied()
        .collect()
}

/// The aura cooldown cells of `who`: per player slot, per class.
pub(super) fn cells_of(r: &mut Rig, who: Who) -> [[u8; 4]; 3] {
    store_of(st(&mut r.e), who).aura_cooldown
}

/// `n` ticks with no input.
pub(super) fn idle(r: &mut Rig, n: u32) {
    for _ in 0..n {
        r.tick(Input::default());
    }
}

pub(super) fn damages(ev: &[DomainEvent]) -> Vec<u32> {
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

pub(super) fn rows_of(values: Vec<Value>) -> Vec<StatusRow> {
    let mut rows: Vec<StatusRow> = (0..crate::limits::MAX_BUILTIN_SLOTS)
        .map(|i| {
            serde_json::from_value(row(&format!("built_in_{i}"), 10, &ALL)).expect("a status row")
        })
        .collect();
    rows.extend(
        values
            .into_iter()
            .map(|v| serde_json::from_value::<StatusRow>(v).expect("a status row")),
    );
    rows
}

pub(super) fn put_slot(r: &mut Rig, who: Who, c: ContentStatus) {
    let s = st(&mut r.e);
    let store = match who {
        Who::Enemy(i) => &mut s.enemies[i].statuses,
        Who::Boss => &mut s.boss.as_mut().expect("a boss").statuses,
        _ => panic!("no content slots there"),
    };
    assert!(store.content.try_push(c));
}

pub(super) fn slot_of(
    row: u8,
    variant: u8,
    source: EntityId,
    ticks: u32,
    power: u32,
) -> ContentStatus {
    ContentStatus {
        row,
        stacks: 1,
        variant,
        source,
        ticks_left: ticks,
        total: ticks,
        value_pct: 0,
        next_pulse: 0,
        power,
    }
}

pub(super) const PYRO: DamageType = DamageType::Pyro;
pub(super) const HYDRO: DamageType = DamageType::Hydro;

// ---- A. The table ----

#[test]
fn the_table_reads_the_aura_row() {
    let t = StatusTable::of(&rows_of(table()));
    assert!(t.has_aura());
    let a = *t.aura().expect("an aura row");
    assert_eq!(
        a,
        AuraRt {
            row: 8,
            mask: 0b10_0111_1000,
            normals: 60,
            smashes: 60,
            area: 30,
            ticks: 300,
            targets: 7,
        }
    );
    for e in [
        PYRO,
        HYDRO,
        DamageType::Electro,
        DamageType::Cryo,
        DamageType::Dendro,
    ] {
        assert!(a.lays(e), "{e:?}");
    }
    for e in [
        DamageType::Slash,
        DamageType::Pierce,
        DamageType::Strike,
        DamageType::Anemo,
        DamageType::Geo,
    ] {
        assert!(!a.lays(e), "{e:?}");
    }
    let codes: Vec<usize> = [
        PYRO,
        HYDRO,
        DamageType::Electro,
        DamageType::Cryo,
        DamageType::Dendro,
    ]
    .iter()
    .map(|e| e.index())
    .collect();
    assert_eq!(codes, vec![3, 4, 5, 6, 9]);
}

#[test]
fn a_table_with_no_aura_hook_and_the_bundled_table_have_none() {
    let plain = StatusTable::of(&rows_of(vec![row("f1", 100, &ALL)]));
    assert!(!plain.has_aura());
    assert!(plain.aura().is_none());
    let bundled = StatusTable::of(Statuses::bundled().rows());
    // The eight built-ins and the content rows `infection`, `mark` and `sleep`.
    assert_eq!(Statuses::bundled().rows().len(), 11);
    assert!(!bundled.has_aura());
    let two = StatusTable::of(&rows_of(table_of(aura_row(&["regular", "boss"], 255), 1)));
    let a = two.aura().expect("an aura row");
    assert_eq!((a.targets, a.normals, a.row), (5, 255, 8));
}

// ---- B. The lay ----

fn pyro_normal(r: &mut Rig, who: u8, target: Who) -> (Vec<DomainEvent>, u32) {
    let ev = hit(r, who, target, PYRO, Src::Normal, 1000);
    let dealt = damages(&ev).first().copied().unwrap_or(0);
    (ev, dealt)
}

#[test]
fn a_pyro_normal_hit_lays_the_aura_and_still_deals_its_damage() {
    let mut r = rig(&setup(), 1);
    let p0 = id_of(&mut r, 0);
    let foe = st(&mut r.e).enemies[0].id;
    let (ev, dealt) = pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(damages(&ev), vec![dealt]);
    assert_eq!(dealt, 1000, "the rig's pyro match-up");
    assert_eq!(
        aura_of(&mut r, Who::Enemy(0)),
        vec![ContentStatus {
            row: 8,
            stacks: 1,
            variant: 3,
            source: p0,
            ticks_left: 300,
            total: 300,
            value_pct: 0,
            next_pulse: 0,
            power: dealt,
        }]
    );
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[60, 0, 0, 0], [0; 4], [0; 4]]
    );
    assert_eq!(applied(&ev), vec![(foe, 1, 300, Some(p0))]);
}

#[test]
fn a_hit_of_an_unlisted_element_or_none_lays_nothing_and_sets_no_cooldown() {
    let mut r = rig(&setup(), 1);
    for e in [
        Some(DamageType::Slash),
        Some(DamageType::Pierce),
        Some(DamageType::Strike),
        None,
        Some(DamageType::Geo),
        Some(DamageType::Anemo),
    ] {
        let ev = hit_as(&mut r, 0, None, Who::Enemy(0), e, Src::Normal, 1000);
        assert_eq!(damages(&ev).len(), 1, "{e:?} still deals its damage");
        assert!(aura_of(&mut r, Who::Enemy(0)).is_empty(), "{e:?}");
        assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3], "{e:?}");
        assert!(applied(&ev).is_empty(), "{e:?}");
    }
}

#[test]
fn an_elite_takes_the_aura_unless_the_row_leaves_elites_out() {
    let mut r = rig(&setup(), 1);
    make_elite(&mut r, 0);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(aura_of(&mut r, Who::Enemy(0)).len(), 1);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 60);

    let rows = table_of(aura_row(&["regular", "boss"], 60), 0);
    let mut r = rig(&setup_with(rows.clone(), vec![]), 2);
    make_elite(&mut r, 0);
    let (ev, _) = pyro_normal(&mut r, 0, Who::Enemy(0));
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[0; 4]; 3],
        "no cooldown either"
    );
    assert!(applied(&ev).is_empty());
    pyro_normal(&mut r, 0, Who::Enemy(1));
    assert_eq!(
        aura_of(&mut r, Who::Enemy(1)).len(),
        1,
        "a regular enemy does"
    );
    let mut b = boss_rig(&setup_with(rows, vec![]), 16, 1, 0, 0);
    pyro_normal(&mut b, 0, Who::Boss);
    assert_eq!(aura_of(&mut b, Who::Boss).len(), 1, "and the boss");
}

#[test]
fn a_boss_part_hit_lays_on_the_boss_and_a_dead_boss_takes_none() {
    let mut r = boss_rig(&setup(), 16, 1, 0, 0);
    let boss_id = st(&mut r.e).boss.as_ref().expect("a boss").id;
    let (ev, dealt) = pyro_normal(&mut r, 0, Who::BossPart(0));
    let on_boss = aura_of(&mut r, Who::Boss);
    assert_eq!(on_boss.len(), 1);
    assert_eq!((on_boss[0].variant, on_boss[0].power), (3, dealt));
    assert!(aura_of(&mut r, Who::BossPart(0)).is_empty());
    assert_eq!(cells_of(&mut r, Who::BossPart(0)), [[0; 4]; 3]);
    assert_eq!(cells_of(&mut r, Who::Boss)[0][0], 60);
    assert_eq!(
        applied(&ev).iter().map(|a| a.0).collect::<Vec<_>>(),
        vec![boss_id]
    );

    let mut r = boss_rig(&setup(), 16, 1, 0, 0);
    st(&mut r.e).boss.as_mut().expect("a boss").hp = 0;
    pyro_normal(&mut r, 0, Who::BossPart(0));
    assert!(aura_of(&mut r, Who::Boss).is_empty());
    assert_eq!(cells_of(&mut r, Who::Boss), [[0; 4]; 3]);
}

#[test]
fn a_lethal_hit_a_hidden_foe_and_a_player_take_none() {
    let mut r = rig(&setup(), 2);
    st(&mut r.e).enemies[0].hp = 1;
    pyro_normal(&mut r, 0, Who::Enemy(0));
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty(), "a lethal hit");
    assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    make_elite(&mut r, 1);
    st(&mut r.e).enemies[1]
        .elite
        .as_mut()
        .expect("an elite")
        .disguised = true;
    pyro_normal(&mut r, 0, Who::Enemy(1));
    assert!(aura_of(&mut r, Who::Enemy(1)).is_empty(), "a hidden foe");
    let (ev, _) = pyro_normal(&mut r, 0, Who::Player(slot(0)));
    assert_eq!(applied(&ev), vec![], "a player takes no aura");
    for i in 0..2 {
        assert!(aura_of(&mut r, Who::Enemy(i)).is_empty(), "foe {i}");
        assert_eq!(cells_of(&mut r, Who::Enemy(i)), [[0; 4]; 3], "foe {i}");
    }
}

/// The hit of a shot owned by `owner_id` (no player) on enemy 0: its events, and the foe's hp
/// before and after.
fn foe_hit_by(r: &mut Rig, owner_id: EntityId) -> (Vec<DomainEvent>, u32, u32) {
    st(&mut r.e).enemies[0].hp = 5000;
    st(&mut r.e).enemies[0].max_hp = 5000;
    let ev = hit_as(
        r,
        0,
        Some(owner_id),
        Who::Enemy(0),
        Some(PYRO),
        Src::Normal,
        1000,
    );
    (ev, 5000, st(&mut r.e).enemies[0].hp)
}

fn nothing_laid(r: &mut Rig, ev: &[DomainEvent]) {
    assert_eq!(applied(ev), vec![]);
    assert!(aura_of(r, Who::Enemy(0)).is_empty(), "no aura slot");
    assert_eq!(cells_of(r, Who::Enemy(0)), [[0; 4]; 3], "no cooldown cell");
    assert!(
        !ev.iter()
            .any(|e| matches!(e, DomainEvent::StatusApplied { .. })),
        "no StatusApplied"
    );
}

#[test]
fn a_companions_hit_lays_no_aura_and_still_deals_its_damage() {
    let mut r = rig(&setup(), 2);
    let mut c = st(&mut r.e).enemies[1].clone();
    c.id = EntityId(st(&mut r.e).next_id);
    st(&mut r.e).next_id += 1;
    let cid = c.id;
    st(&mut r.e).companions.push(c);
    let last = st(&mut r.e).companions.len() - 1;
    assert_eq!(st(&mut r.e).id_of(Who::Companion(last)), cid);
    let (ev, before, after) = foe_hit_by(&mut r, cid);
    assert_eq!(damages(&ev), vec![1000]);
    assert_eq!((before, after), (5000, 4000));
    nothing_laid(&mut r, &ev);
}

#[test]
fn a_shrines_hit_lays_no_aura_and_still_deals_its_damage() {
    let mut r = rig(&setup(), 2);
    st(&mut r.e).enemies[1].shrine = Some(Box::new(crate::sim::state::ShrineState {
        fight: None,
        guardians: vec![],
    }));
    let sid = st(&mut r.e).enemies[1].id;
    let (ev, before, after) = foe_hit_by(&mut r, sid);
    assert_eq!(damages(&ev), vec![1000]);
    assert_eq!((before, after), (5000, 4000));
    nothing_laid(&mut r, &ev);
}

#[test]
fn a_shot_that_is_not_a_players_friendly_combo_or_rune_hit_lays_none() {
    let mut r = rig(&setup(), 1);
    let ghost = EntityId(st(&mut r.e).next_id + 500);
    let ev = hit_as(
        &mut r,
        0,
        Some(ghost),
        Who::Enemy(0),
        Some(PYRO),
        Src::Normal,
        1000,
    );
    assert_eq!(damages(&ev).len(), 1, "a companion's hit still lands");
    for src in [Src::Dot, Src::Chain, Src::Plain, Src::Hostile] {
        hit(&mut r, 0, Who::Enemy(0), PYRO, src, 1000);
        assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
        assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    }
}

// ---- C. The cooldown and the countdown ----

#[test]
fn the_cooldown_holds_a_second_hit_off_until_it_runs_out() {
    let mut r = rig(&setup(), 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 60);
    idle(&mut r, 59);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 1);
    let (ev, _) = pyro_normal(&mut r, 0, Who::Enemy(0));
    assert!(applied(&ev).is_empty());
    let held = aura_of(&mut r, Who::Enemy(0));
    assert_eq!((held[0].ticks_left, held.len()), (241, 1));
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 1);
    idle(&mut r, 1);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 0);
    let (ev, _) = pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(applied(&ev).len(), 1);
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].ticks_left, 300);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 60);
}

#[test]
fn the_cells_never_wrap_and_the_aura_ages_out_after_its_ticks() {
    let mut r = rig(&setup(), 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    idle(&mut r, 70);
    assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].ticks_left, 230);
    idle(&mut r, 229);
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].ticks_left, 1);
    idle(&mut r, 1);
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
}

#[test]
fn each_class_has_its_own_cooldown() {
    let mut r = rig(&setup(), 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    hit(&mut r, 0, Who::Enemy(0), HYDRO, Src::Smash, 1000);
    let held = aura_of(&mut r, Who::Enemy(0));
    assert_eq!((held.len(), held[0].variant), (1, 4));
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[60, 60, 0, 0], [0; 4], [0; 4]]
    );
}

#[test]
fn each_owner_has_its_own_cooldown_and_the_last_to_lay_holds_the_source() {
    let mut r = rig_party(&setup(), 1, 2);
    let (p0, p1) = (id_of(&mut r, 0), id_of(&mut r, 1));
    pyro_normal(&mut r, 0, Who::Enemy(0));
    let (_, d1) = pyro_normal(&mut r, 1, Who::Enemy(0));
    let held = aura_of(&mut r, Who::Enemy(0));
    assert_eq!((held[0].source, held[0].power), (p1, d1));
    assert_ne!(p0, p1);
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[60, 0, 0, 0], [60, 0, 0, 0], [0; 4]]
    );
    idle(&mut r, 10);
    let (ev, _) = pyro_normal(&mut r, 0, Who::Enemy(0));
    assert!(applied(&ev).is_empty(), "p0's second hit is held");
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[50, 0, 0, 0], [50, 0, 0, 0], [0; 4]]
    );
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].source, p1);
}

#[test]
fn the_boss_cells_count_down_and_a_cooldown_of_255_holds_254_ticks() {
    let mut b = boss_rig(&setup(), 16, 1, 0, 0);
    pyro_normal(&mut b, 0, Who::Boss);
    idle(&mut b, 10);
    assert_eq!(cells_of(&mut b, Who::Boss)[0][0], 50);
    assert_eq!(aura_of(&mut b, Who::Boss)[0].ticks_left, 290);

    let long = setup_with(table_of(aura_row(&ALL, 255), 0), vec![]);
    let mut r = rig(&long, 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 255);
    idle(&mut r, 254);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 1);
    let (ev, _) = pyro_normal(&mut r, 0, Who::Enemy(0));
    assert!(applied(&ev).is_empty());
    idle(&mut r, 1);
    let (ev, _) = pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(applied(&ev).len(), 1, "it lands on 255");
}

// ---- D. Refresh and replace ----

#[test]
fn the_same_element_refreshes_and_another_replaces() {
    let mut r = rig_party(&setup(), 1, 2);
    let p1 = id_of(&mut r, 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    idle(&mut r, 10);
    let (_, d2) = pyro_normal(&mut r, 1, Who::Enemy(0));
    let held = aura_of(&mut r, Who::Enemy(0));
    assert_eq!(held.len(), 1);
    assert_eq!(
        (
            held[0].source,
            held[0].power,
            held[0].ticks_left,
            held[0].total,
            held[0].stacks
        ),
        (p1, d2, 300, 300, 1)
    );

    let mut r = rig(&setup(), 1);
    let me = id_of(&mut r, 0);
    assert_eq!(
        lay(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 700).0,
        Some(crate::sim::aura::Laid::Pushed)
    );
    idle(&mut r, 61);
    assert_eq!(
        lay(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 800).0,
        Some(crate::sim::aura::Laid::Refreshed)
    );
    idle(&mut r, 61);
    let (got, ev) = lay(&mut r, 0, Who::Enemy(0), HYDRO, Src::Normal, 900);
    assert_eq!(got, Some(crate::sim::aura::Laid::Replaced { held: 3 }));
    assert_eq!(applied(&ev).len(), 1);
    assert_eq!(
        aura_of(&mut r, Who::Enemy(0)),
        vec![slot_of(8, 4, me, 300, 900)]
    );
}

#[test]
fn a_slot_of_no_listed_element_is_replaced_without_a_panic() {
    for held in [0u8, 200] {
        let mut r = rig(&setup(), 1);
        let me = id_of(&mut r, 0);
        put_slot(&mut r, Who::Enemy(0), slot_of(8, held, me, 50, 5));
        let (got, _) = lay(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 700);
        assert_eq!(got, Some(crate::sim::aura::Laid::Replaced { held }));
        assert_eq!(
            aura_of(&mut r, Who::Enemy(0)),
            vec![slot_of(8, 3, me, 300, 700)]
        );
    }
}

#[test]
fn six_places_full_drop_the_aura_but_a_held_aura_still_refreshes() {
    let full = setup_with(table_of(aura_row(&ALL, 60), 6), vec![]);
    let mut r = rig(&full, 1);
    let me = id_of(&mut r, 0);
    for row in 9..15 {
        put_slot(&mut r, Who::Enemy(0), slot_of(row, 0, me, 100, 1));
    }
    let before = aura_of(&mut r, Who::Enemy(0));
    let drops = st(&mut r.e).status_drops;
    let (got, ev) = lay(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 700);
    assert_eq!(got, Some(crate::sim::aura::Laid::Dropped));
    assert_eq!(aura_of(&mut r, Who::Enemy(0)), before);
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[0; 4]; 3],
        "no cooldown set"
    );
    assert_eq!(st(&mut r.e).status_drops, drops + 1);
    assert!(applied(&ev).is_empty());

    let mut r = rig(&full, 1);
    put_slot(&mut r, Who::Enemy(0), slot_of(8, 3, me, 50, 5));
    for row in 9..14 {
        put_slot(&mut r, Who::Enemy(0), slot_of(row, 0, me, 100, 1));
    }
    let (got, _) = lay(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 700);
    assert_eq!(got, Some(crate::sim::aura::Laid::Refreshed));
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].ticks_left, 300);
}

#[test]
fn the_aura_lands_after_the_rows_held_and_reorders_none() {
    let full = setup_with(table_of(aura_row(&ALL, 60), 2), vec![]);
    let mut r = rig(&full, 1);
    let me = id_of(&mut r, 0);
    put_slot(&mut r, Who::Enemy(0), slot_of(10, 0, me, 100, 1));
    put_slot(&mut r, Who::Enemy(0), slot_of(9, 0, me, 100, 1));
    pyro_normal(&mut r, 0, Who::Enemy(0));
    let rows: Vec<u8> = aura_of(&mut r, Who::Enemy(0))
        .iter()
        .map(|c| c.row)
        .collect();
    assert_eq!(rows, vec![10, 9, 8]);
}

// ---- E. A rune's hit ----

fn explosion(r: &mut Rig, element: Option<DamageType>) -> Vec<DomainEvent> {
    hit_as(
        r,
        0,
        None,
        Who::Enemy(0),
        element,
        Src::Rune(Rune::Explosion),
        1000,
    )
}

#[test]
fn an_on_hit_rune_lays_in_its_own_class_with_its_own_cooldown() {
    let mut r = rig(&setup(), 1);
    let ev = explosion(&mut r, Some(PYRO));
    assert_eq!(applied(&ev).len(), 1);
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].variant, 3);
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[0, 0, 90, 0], [0; 4], [0; 4]],
        "the explosion's cooldown_ticks, in the rune cell, the normals' left ready"
    );
}

#[test]
fn a_second_rune_is_held_by_the_class_cell_of_the_first() {
    let mut r = rig(&setup(), 1);
    explosion(&mut r, Some(PYRO));
    idle(&mut r, 89);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][2], 1);
    let thunder = |r: &mut Rig| {
        hit_as(
            r,
            0,
            None,
            Who::Enemy(0),
            Some(DamageType::Electro),
            Src::Rune(Rune::Thunder),
            1000,
        )
    };
    let ev = thunder(&mut r);
    assert!(applied(&ev).is_empty());
    let held = aura_of(&mut r, Who::Enemy(0));
    assert_eq!((held[0].variant, held[0].ticks_left), (3, 211));
    idle(&mut r, 1);
    let ev = thunder(&mut r);
    assert_eq!(applied(&ev).len(), 1);
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].variant, 5);
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0))[0][2],
        60,
        "the thunder's own cooldown_ticks"
    );
}

#[test]
fn a_rune_file_cooldown_past_255_is_held_to_255() {
    // The bundled runes file with the explosion's cooldown at 400 ticks.
    let bytes = crate::pack::ContentFiles::bundled()
        .get("runes")
        .expect("a runes file");
    let mut file: Value = serde_json::from_slice(bytes).expect("the runes file");
    file["on_hit"][0]["cooldown_ticks"] = json!(400);
    assert_eq!(file["on_hit"][0]["rune"], "explosion");
    let long = crate::runes::Runes::parse(
        file.to_string().as_bytes(),
        crate::version::Versions::CURRENT,
    )
    .expect("a runes file");
    let mut r = rig(&setup(), 1);
    st(&mut r.e).runes = std::sync::Arc::new(long);
    explosion(&mut r, Some(PYRO));
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][2], 255);
}

#[test]
fn a_dot_rune_a_missile_and_a_no_element_rune_hit_lay_none() {
    let mut r = rig(&setup(), 1);
    for (rune, element) in [
        (Rune::Poison, Some(DamageType::Dendro)),
        (Rune::Burn, Some(PYRO)),
        (Rune::Boomerang, None),
        (Rune::HomingMissiles, None),
    ] {
        hit_as(
            &mut r,
            0,
            None,
            Who::Enemy(0),
            element,
            Src::Rune(rune),
            1000,
        );
        assert!(aura_of(&mut r, Who::Enemy(0)).is_empty(), "{rune:?}");
        assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3], "{rune:?}");
    }
}

#[test]
fn a_played_combo_hit_fires_the_explosion_and_the_blast_lays_pyro_in_the_rune_class() {
    let mut r = rig(&setup(), 1);
    crate::sim::rune_fire_tests::held(st(&mut r.e), 0, &[(Rune::Explosion, 0)]);
    let me = id_of(&mut r, 0);
    r.walk("A", 30);
    let held = aura_of(&mut r, Who::Enemy(0));
    assert_eq!(held.len(), 1, "the blast laid one aura");
    assert_eq!((held[0].variant, held[0].source), (3, me));
    let age = 300 - held[0].ticks_left;
    let cells = cells_of(&mut r, Who::Enemy(0));
    assert_eq!(
        cells[0][2],
        u8::try_from(90 - age).expect("a cell"),
        "set the tick it laid"
    );
    assert_eq!(
        (cells[0][0], cells[0][1]),
        (0, 0),
        "the Slash swing laid nothing"
    );
}

// ---- G. `aura_cooldown_pct` ----

fn tuned(class: &str, pct: u32) -> Value {
    json!({ "type": "aura_cooldown_pct", "class": class, "pct": pct })
}

fn tuned_setup(kinds: Vec<Value>) -> Setup {
    setup_with(table(), kinds)
}

/// The normals cell after one Pyro normal hit by a player whose style names `kinds`.
fn normals_cell(kinds: Vec<Value>) -> u8 {
    let mut r = rig(&tuned_setup(kinds), 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    cells_of(&mut r, Who::Enemy(0))[0][0]
}

#[test]
fn a_style_scales_its_class_cooldown_and_the_result_is_held_to_one_to_255() {
    assert_eq!(normals_cell(vec![]), 60, "no style names one");
    assert_eq!(normals_cell(vec![tuned("normals", 50)]), 30);
    assert_eq!(normals_cell(vec![tuned("normals", 100)]), 60);
    assert_eq!(normals_cell(vec![tuned("normals", 200)]), 120);
    assert_eq!(
        normals_cell(vec![tuned("normals", 500)]),
        255,
        "300 held to 255"
    );
    assert_eq!(normals_cell(vec![tuned("normals", 1)]), 1, "0 held to 1");
    assert_eq!(
        normals_cell(vec![tuned("smashes", 50)]),
        60,
        "another class changes nothing"
    );
}

#[test]
fn the_tune_of_one_class_leaves_the_others_and_a_later_level_replaces_its_own() {
    let mut r = rig(&tuned_setup(vec![tuned("normals", 50)]), 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    hit(&mut r, 0, Who::Enemy(0), HYDRO, Src::Smash, 1000);
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[30, 60, 0, 0], [0; 4], [0; 4]]
    );

    let setup = tuned_setup(vec![tuned("normals", 50)]).level(0, vec![tuned("normals", 200)]);
    let mut r = rig(&setup, 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0))[0][0],
        30,
        "the upgrade is not taken yet"
    );
    idle(&mut r, 60);
    places(&mut r, 1);
    pyro_normal(&mut r, 0, Who::Enemy(0));
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0))[0][0],
        120,
        "the later naming replaces"
    );
}

#[test]
fn the_rune_tune_scales_the_rune_files_cooldown() {
    let mut r = rig(&tuned_setup(vec![tuned("rune", 50)]), 1);
    explosion(&mut r, Some(PYRO));
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][2], 45);
}

#[test]
fn one_players_tune_never_changes_a_teammates_cell() {
    let mut setup = tuned_setup(vec![tuned("normals", 50)]);
    setup.second = Some(vec![]);
    let mut r = rig_party(&setup, 1, 2);
    if let Some(g) = st(&mut r.e).players.career_mut(slot(1)).expertise.as_mut() {
        g.style = Some(1);
    }
    pyro_normal(&mut r, 0, Who::Enemy(0));
    pyro_normal(&mut r, 1, Who::Enemy(0));
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0)),
        [[30, 0, 0, 0], [60, 0, 0, 0], [0; 4]]
    );
}

// ---- F. Dormancy and the savepoint ----

/// Every event of the last tick, as text (an event has no `PartialEq`).
fn tick_events(r: &Rig) -> Vec<String> {
    r.e.events().iter().map(|e| format!("{e:?}")).collect()
}

#[test]
fn the_bundled_table_lays_nothing_from_a_pyro_combo_hit() {
    let mut r = rig(&Setup::new(vec![]).unchecked(), 1);
    let ev = hit(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 1000);
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    assert!(
        !ev.iter()
            .any(|e| matches!(e, DomainEvent::StatusApplied { .. })),
        "no StatusApplied"
    );
}

/// 120 ticks of one script: a Slash, a Strike and a neutral combo hit every 20 ticks. The state
/// hash and the events of every tick.
fn unlisted_script(setup: &Setup) -> Vec<(u64, Vec<String>)> {
    let mut r = rig(setup, 1);
    let mut log = Vec::new();
    for t in 0..120 {
        if t % 20 == 0 {
            for e in [Some(DamageType::Slash), Some(DamageType::Strike), None] {
                hit_as(&mut r, 0, None, Who::Enemy(0), e, Src::Normal, 1000);
            }
        }
        r.tick(Input::default());
        log.push((r.e.state_hash(), tick_events(&r)));
    }
    log
}

#[test]
fn a_pack_with_the_aura_row_and_no_listed_element_plays_as_one_without_it() {
    let with_row = unlisted_script(&setup());
    let without = unlisted_script(&setup_with(table_of(row("f1", 300, &ALL), 0), vec![]));
    assert_eq!(with_row.len(), 120);
    assert_eq!(with_row, without, "every tick's hash and every event");
}

#[test]
fn laying_moves_the_state_hash_and_a_held_hit_does_not() {
    let mut r = rig(&setup(), 1);
    let h0 = r.e.state_hash();
    assert_eq!(h0, r.e.state_hash());
    let (got, _) = lay(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 700);
    assert_eq!(got, Some(crate::sim::aura::Laid::Pushed));
    let h1 = r.e.state_hash();
    assert_ne!(h0, h1, "a slot and a cell");
    let (got, ev) = lay(&mut r, 0, Who::Enemy(0), PYRO, Src::Normal, 900);
    assert_eq!((got, ev.len()), (None, 0), "held by the cell");
    assert_eq!(h1, r.e.state_hash());
}

#[test]
fn a_savepoint_of_a_run_holding_auras_and_cells_round_trips() {
    let setup = setup();
    let mut a = boss_rig(&setup, 16, 1, 0, 0);
    // Three more enemies beside the boss.
    {
        let s = st(&mut a.e);
        let model = s.enemies.first().cloned();
        let model = model.unwrap_or_else(|| panic!("a spawned enemy"));
        for k in 0..3u32 {
            let mut f = model.clone();
            f.id = EntityId(s.next_id + k);
            f.hp = BIG;
            f.max_hp = BIG;
            f.defence = 0;
            a.foes.push(f.id);
            a.at.push(REACH);
            s.enemies.push(f);
        }
        s.next_id += 3;
    }
    a.place();
    let me = id_of(&mut a, 0);
    let holders = [Who::Enemy(0), Who::Enemy(1), Who::Enemy(2), Who::Boss];
    for (n, (who, cell)) in holders.into_iter().zip([60u8, 255, 1, 60]).enumerate() {
        let variant = [3u8, 4, 5, 6][n];
        let step = u32::try_from(n).expect("a small index");
        put_slot(
            &mut a,
            who,
            slot_of(8, variant, me, 300 - 50 * step, 700 + step),
        );
        let s = st(&mut a.e);
        let store = match who {
            Who::Enemy(i) => &mut s.enemies[i].statuses,
            _ => &mut s.boss.as_mut().expect("a boss").statuses,
        };
        store.aura_cooldown[0][n % 3] = cell;
    }
    // The save carries the format word the build writes (bytes 4..8).
    let replay = {
        let run = RunSetup {
            mode: "time_limit".into(),
            weapon: "giant_sword".into(),
            seed: 20_261_123,
            ..RunSetup::default()
        };
        crate::run_replay::RunRecorder::start_with(&run, &setup.content())
            .expect("a recorder")
            .replay()
    };
    let bytes = crate::savepoint::save(&a.e, &replay);
    let format = crate::savepoint::SAVEPOINT_FORMAT;
    assert_eq!(&bytes[4..8], &format.to_le_bytes());
    let file = crate::savepoint::Savepoint::from_bytes(&bytes).expect("the file parses");
    assert_eq!(file.header().format, format);
    let mut b = restored_rig(&a, &setup);
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "restored hashes alike");
    for who in holders {
        assert_eq!(aura_of(&mut a, who), aura_of(&mut b, who), "{who:?}");
        assert_eq!(cells_of(&mut a, who), cells_of(&mut b, who), "{who:?}");
    }
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
        assert_eq!(tick_events(&a), tick_events(&b), "tick {tick}");
    }
}
