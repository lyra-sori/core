//! The reaction table as the engine reads it (ADR-SIM-5 points 2 and 9, ADR-SIM-9 points 3 to 5):
//! a friendly hit of a listed element on a foe that holds an aura of another element looks up the
//! ordered pair and sets off the row's effects. A child of `down_tests`, on its rig, sharing the
//! helpers of `aura_tests`; every number is a test value, not content.

use super::aura_tests::{
    ALL, HYDRO, PYRO, Src, aura_of, cells_of, damages, hit, id_of, idle, pub_row_aura, with,
};
use super::*;
use crate::attack::DamageType;
use crate::rune::Rune;
use crate::sim::entity::Who;
use serde_json::{Value, json};

/// The test table: the aura (table index 8), `f1` (9) and `p1` (10).
pub(super) fn rows() -> Vec<Value> {
    let mut f1 = super::aura_tests::row("f1", 100, &ALL);
    f1["stack_cap"] = json!(3);
    let mut p1 = super::aura_tests::row("p1", 100, &ALL);
    p1["pulse"] = json!({ "every_ticks": 20, "damage_pct": 10, "targets": ALL });
    p1["vulnerable_pct"] = json!(20);
    vec![pub_row_aura(), f1, p1]
}

pub(super) fn burst(radius: u32, damage_pct: u32) -> Value {
    json!({ "type": "burst", "radius": radius, "damage_pct": damage_pct })
}

pub(super) fn status(which: &str, ticks: u32, value_pct: Option<u32>) -> Value {
    let mut v = json!({ "type": "status", "which": which, "ticks": ticks });
    if let Some(p) = value_pct {
        v["value_pct"] = json!(p);
    }
    v
}

pub(super) fn knockback(distance: u32) -> Value {
    json!({ "type": "knockback", "distance": distance })
}

/// A reaction row; `held` and `hit` are element names.
pub(super) fn reaction(
    id: &str,
    (held, hit): (&str, &str),
    either_order: bool,
    effects: Vec<Value>,
    keeps_held: bool,
) -> Value {
    let mut v = json!({ "id": id, "held": held, "hit": hit, "effects": effects });
    if either_order {
        v["either_order"] = json!(true);
    }
    if keeps_held {
        v["keeps_held"] = json!(true);
    }
    v
}

/// The nine reactions of the test table.
pub(super) fn reactions() -> Vec<Value> {
    vec![
        reaction(
            "vaporize",
            ("pyro", "hydro"),
            true,
            vec![burst(0, 150)],
            false,
        ),
        reaction(
            "overload",
            ("pyro", "electro"),
            true,
            vec![burst(56, 100), knockback(32)],
            false,
        ),
        reaction(
            "electro_charged",
            ("hydro", "electro"),
            true,
            vec![burst(48, 80), status("slow", 60, Some(40))],
            false,
        ),
        reaction(
            "freeze",
            ("hydro", "cryo"),
            true,
            vec![status("stun", 60, None), burst(40, 30)],
            false,
        ),
        reaction(
            "superconduct",
            ("electro", "cryo"),
            true,
            vec![burst(56, 50), status("vulnerable", 120, Some(25))],
            false,
        ),
        reaction("melt", ("cryo", "pyro"), false, vec![burst(0, 200)], false),
        reaction("dendro_cryo", ("dendro", "cryo"), true, vec![], true),
        reaction(
            "burning",
            ("dendro", "pyro"),
            false,
            vec![burst(0, 120)],
            true,
        ),
        reaction(
            "quicken",
            ("dendro", "electro"),
            false,
            vec![status("f1", 90, None), status("p1", 90, None)],
            false,
        ),
    ]
}

pub(super) fn setup() -> Setup {
    Setup::new(vec![])
        .status_rows(rows())
        .reactions(reactions())
        .unchecked()
}

/// The reactions the events name: the row, the holder and the trigger.
pub(super) fn reactions_fired(ev: &[DomainEvent]) -> Vec<(String, EntityId, EntityId)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::Reaction { id, target, source } => {
                Some((id.as_str().to_string(), *target, *source))
            }
            _ => None,
        })
        .collect()
}

/// Every foe of the run takes each element at 100%: no weakness, strength or resistance.
fn neutral(r: &mut Rig) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let defs: Vec<_> = state.enemies.iter().map(|x| x.def).collect();
    let w = std::sync::Arc::make_mut(world);
    for d in defs {
        w.defs.agent_mut(d).profile = None;
    }
    for b in &mut w.bosses {
        b.boss.profile = None;
        for p in &mut b.boss.parts {
            p.profile = None;
        }
    }
}

/// `n` foes in a rig with the nine reactions, standing `REACH` ahead of player 0, every
/// match-up neutral.
pub(super) fn rig_of(foes: u32) -> Rig {
    let mut r = rig(&setup(), foes);
    neutral(&mut r);
    r
}

/// A boss `REACH` ahead with one part, every match-up neutral.
fn boss_of() -> Rig {
    let mut r = boss_rig(&setup(), 16, 1, 0, 0);
    neutral(&mut r);
    r
}

/// Player 0's normal hit of `element` on `target` (1,000 damage): the events.
pub(super) fn normal(r: &mut Rig, target: Who, element: DamageType) -> Vec<DomainEvent> {
    hit(r, 0, target, element, Src::Normal, 1000)
}

/// The aura of `held` laid on `target` by a real hit, then the cooldown run out.
pub(super) fn held(r: &mut Rig, target: Who, held: DamageType) {
    normal(r, target, held);
    idle(r, 61);
}

#[test]
fn the_rig_reads_the_test_reactions_and_lays_an_aura_that_the_cooldown_then_releases() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), PYRO);
    assert_eq!(aura_of(&mut r, Who::Enemy(0)).len(), 1);
    assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    assert_eq!(id_of(&mut r, 0), with(&mut r, |_, s| s.players.id(slot(0))));
    assert_eq!(setup().reactions.as_ref().map(Vec::len), Some(9));
    let ev = normal(&mut r, Who::Enemy(0), DamageType::Cryo);
    assert_eq!(damages(&ev), vec![1000]);
    assert!(reactions_fired(&ev).is_empty());
}

// ---- A. The table ----

use crate::sim::world::status_table::{Effect, StatusTable, StatusWhich};
use crate::statuses::{ReactionRow, Statuses};

fn table_with(reactions: Vec<Value>) -> StatusTable {
    let parsed: Vec<ReactionRow> = reactions
        .into_iter()
        .map(|v| serde_json::from_value(v).expect("a reaction row"))
        .collect();
    StatusTable::with_reactions(&super::aura_tests::rows_of(rows()), &parsed)
}

const ELECTRO: DamageType = DamageType::Electro;
const CRYO: DamageType = DamageType::Cryo;
const DENDRO: DamageType = DamageType::Dendro;

#[test]
fn a_row_answers_its_pair_and_either_order_answers_both() {
    let t = table_with(reactions());
    assert!(t.has_aura());
    let v = t.reaction(PYRO, HYDRO).expect("vaporize");
    assert_eq!(v.id.as_str(), "vaporize");
    assert_eq!(t.reaction(HYDRO, PYRO), Some(v), "either order");
    assert_eq!(
        v.effects,
        vec![Effect::Burst {
            radius_px: 0,
            damage_pct: 150
        }]
    );
    assert!(!v.inert && !v.keeps_held);
    // `melt` is not either order.
    assert_eq!(t.reaction(CRYO, PYRO).expect("melt").id.as_str(), "melt");
    assert_eq!(t.reaction(PYRO, CRYO), None);
    // Every pair of the table, held then hit: the ones with no row answer none.
    let answers: Vec<(DamageType, DamageType)> = [PYRO, HYDRO, ELECTRO, CRYO, DENDRO]
        .iter()
        .flat_map(|h| [PYRO, HYDRO, ELECTRO, CRYO, DENDRO].map(|x| (*h, x)))
        .filter(|(h, x)| t.reaction(*h, *x).is_some())
        .collect();
    // vaporize 2, overload 2, electro_charged 2, freeze 2, superconduct 2, melt 1,
    // dendro_cryo 2, burning 1, quicken 1.
    assert_eq!(answers.len(), 15);
    assert_eq!(
        t.reaction(PYRO, DENDRO),
        None,
        "no row: pyro held, dendro hit"
    );
    assert_eq!(
        t.reaction(DENDRO, HYDRO),
        None,
        "no row: dendro held, hydro hit"
    );
    assert_eq!(t.reaction(PYRO, PYRO), None);
}

#[test]
fn an_inert_row_and_a_keeping_row_and_the_effect_order_are_read_as_listed() {
    let t = table_with(reactions());
    for (h, x) in [(DENDRO, CRYO), (CRYO, DENDRO)] {
        let d = t.reaction(h, x).expect("dendro_cryo");
        assert!(d.inert && d.keeps_held && d.effects.is_empty());
    }
    let b = t.reaction(DENDRO, PYRO).expect("burning");
    assert!(!b.inert && b.keeps_held);
    let f = t.reaction(HYDRO, CRYO).expect("freeze");
    assert_eq!(
        f.effects,
        vec![
            Effect::Status {
                which: StatusWhich::Stun,
                ticks: 60,
                value_pct: None
            },
            Effect::Burst {
                radius_px: 40,
                damage_pct: 30
            },
        ]
    );
    let q = t.reaction(DENDRO, ELECTRO).expect("quicken");
    assert_eq!(
        q.effects,
        vec![
            Effect::Status {
                which: StatusWhich::Row(9),
                ticks: 90,
                value_pct: None
            },
            Effect::Status {
                which: StatusWhich::Row(10),
                ticks: 90,
                value_pct: None
            },
        ]
    );
    let sc = t.reaction(CRYO, ELECTRO).expect("superconduct");
    assert_eq!(
        sc.effects[1],
        Effect::Status {
            which: StatusWhich::Vulnerable,
            ticks: 120,
            value_pct: Some(25)
        }
    );
}

#[test]
fn a_row_naming_an_element_the_aura_never_holds_is_stored_and_a_table_with_no_aura_has_none() {
    let geo = reaction(
        "geo_pyro",
        ("geo", "pyro"),
        false,
        vec![burst(0, 100)],
        false,
    );
    let t = table_with(vec![geo]);
    assert_eq!(
        t.reaction(DamageType::Geo, PYRO).map(|r| r.id.as_str()),
        Some("geo_pyro")
    );
    // The same reactions over a table with no aura row: no lookup at all.
    let parsed: Vec<ReactionRow> = reactions()
        .into_iter()
        .map(|v| serde_json::from_value(v).unwrap())
        .collect();
    let plain = StatusTable::with_reactions(
        &super::aura_tests::rows_of(vec![super::aura_tests::row("f1", 100, &ALL)]),
        &parsed,
    );
    assert!(!plain.has_aura());
    assert_eq!(plain.reaction(PYRO, HYDRO), None);
    assert!(!plain.reactions_put_a_row());
    assert!(Statuses::bundled().reactions().is_empty());
    assert_eq!(
        StatusTable::of(Statuses::bundled().rows()).reaction(PYRO, HYDRO),
        None
    );
}

// ---- G. The gate ----

fn gate(r: &mut Rig) -> bool {
    with(r, |w, _| w.has_status_table)
}

#[test]
fn a_reaction_that_puts_a_content_row_on_a_foe_opens_the_row_gate_and_a_stun_alone_does_not() {
    let mut r = rig_of(1);
    assert!(gate(&mut r), "quicken names f1 and p1");
    let only_stun = Setup::new(vec![])
        .status_rows(rows())
        .reactions(vec![reaction(
            "freeze",
            ("hydro", "cryo"),
            true,
            vec![status("stun", 60, None), burst(40, 30)],
            false,
        )])
        .unchecked();
    assert!(!gate(&mut rig(&only_stun, 1)));
    let none = Setup::new(vec![]).status_rows(rows()).unchecked();
    assert!(!gate(&mut rig(&none, 1)), "the same rows and no reaction");
    let mut sleepy = rows();
    sleepy.push(json!({ "id": "napper", "targets": ALL, "stack_cap": 1, "ticks": 60 }));
    let one_row = Setup::new(vec![])
        .status_rows(sleepy)
        .reactions(vec![reaction(
            "melt",
            ("cryo", "pyro"),
            false,
            vec![status("napper", 60, None)],
            false,
        )])
        .unchecked();
    assert!(gate(&mut rig(&one_row, 1)));
}

// ---- B. Fire ----

use super::aura_tests::{AURA, lay, put_slot, slot_of};
use crate::sim::aura::Laid;

fn count(r: &mut Rig) -> u8 {
    with(r, |_, s| s.scratch.reactions)
}

/// The reaction of a Hydro normal on a held Pyro aura: `Laid` of the lay alone and the cells.
fn vaporize_lay(r: &mut Rig, target: Who) -> Option<Laid> {
    held(r, target, PYRO);
    lay(r, 0, target, HYDRO, Src::Normal, 1000).0
}

#[test]
fn a_hydro_hit_on_a_pyro_aura_reacts_and_the_aura_ends_with_no_hydro_laid() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), PYRO);
    let ev = normal(&mut r, Who::Enemy(0), HYDRO);
    assert_eq!(
        damages(&ev),
        vec![1000, 1500],
        "the hit, then the 150% burst"
    );
    assert!(
        aura_of(&mut r, Who::Enemy(0)).is_empty(),
        "no Pyro, no Hydro"
    );
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0], [60, 0, 0, 0]);
    assert_eq!(count(&mut r), 1);
    let mut r = rig_of(1);
    assert_eq!(vaporize_lay(&mut r, Who::Enemy(0)), Some(Laid::Reacted));
}

#[test]
fn a_reaction_names_its_row_holder_and_trigger_before_its_effects_and_an_inert_or_capped_one_none()
{
    let mut r = overload_rig();
    held(&mut r, Who::Enemy(0), PYRO);
    let (holder, me) = (st(&mut r.e).enemies[0].id, id_of(&mut r, 0));
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    assert_eq!(
        reactions_fired(&ev),
        vec![("overload".to_string(), holder, me)]
    );
    let at = ev
        .iter()
        .position(|e| matches!(e, DomainEvent::Reaction { .. }))
        .unwrap();
    let burst_hit = ev
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e, DomainEvent::Hit { .. }))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    assert_eq!(
        burst_hit.len(),
        4,
        "the hit, the target's burst, two neighbours"
    );
    assert!(
        burst_hit[0] < at && at < burst_hit[1],
        "after the hit, before the burst"
    );

    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), DENDRO);
    let ev = normal(&mut r, Who::Enemy(0), CRYO);
    assert!(reactions_fired(&ev).is_empty(), "an inert row");
    let mut r = rig_of(1);
    let p = id_of(&mut r, 0);
    put_slot(&mut r, Who::Enemy(0), slot_of(AURA, 3, p, 300, 1));
    with(&mut r, |_, s| s.scratch.reactions = 16);
    let ev = normal(&mut r, Who::Enemy(0), HYDRO);
    assert!(reactions_fired(&ev).is_empty(), "a capped one");
}

#[test]
fn a_boss_part_reaction_names_the_boss_as_its_target() {
    let mut b = boss_of();
    let boss_id = st(&mut b.e).boss.as_ref().unwrap().id;
    held(&mut b, Who::BossPart(0), PYRO);
    let ev = normal(&mut b, Who::BossPart(0), HYDRO);
    let fired = reactions_fired(&ev);
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].1, boss_id);
}

#[test]
fn a_reaction_restarts_the_class_cooldown_it_found_ready() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), PYRO);
    idle(&mut r, 30);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 0);
    normal(&mut r, Who::Enemy(0), HYDRO);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 60);
}

#[test]
fn the_same_reaction_on_an_elite_the_boss_and_a_boss_part() {
    let mut r = rig_of(1);
    make_elite(&mut r, 0);
    held(&mut r, Who::Enemy(0), PYRO);
    assert_eq!(
        damages(&normal(&mut r, Who::Enemy(0), HYDRO)),
        vec![1000, 1500]
    );
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());

    let mut b = boss_of();
    held(&mut b, Who::Boss, PYRO);
    assert_eq!(damages(&normal(&mut b, Who::Boss, HYDRO)), vec![1000, 1500]);
    assert!(aura_of(&mut b, Who::Boss).is_empty());

    // A part's hit: the aura and the cooldown are the boss's, the burst lands on the part.
    let mut b = boss_of();
    held(&mut b, Who::BossPart(0), PYRO);
    assert_eq!(aura_of(&mut b, Who::Boss).len(), 1);
    let part_hp = |b: &mut Rig| st(&mut b.e).boss.as_ref().unwrap().parts[0].hp;
    let boss_hp = |b: &mut Rig| st(&mut b.e).boss.as_ref().unwrap().hp;
    let (p0, b0) = (part_hp(&mut b), boss_hp(&mut b));
    let ev = normal(&mut b, Who::BossPart(0), HYDRO);
    assert_eq!(damages(&ev), vec![1000, 1500]);
    assert!(aura_of(&mut b, Who::Boss).is_empty());
    assert_eq!(cells_of(&mut b, Who::Boss)[0][0], 60);
    assert_eq!(p0 - part_hp(&mut b), 2500, "both land on the part");
    assert_eq!(b0 - boss_hp(&mut b), 0, "the boss body is not the target");
}

/// An overload rig: the holder, then neighbours at 30, 45 and 100 px from it.
fn overload_rig() -> Rig {
    let mut r = rig_of(4);
    r.at = vec![REACH, REACH + 30, REACH + 45, REACH + 100];
    r.place();
    r
}

fn hp(r: &mut Rig, i: usize) -> u32 {
    st(&mut r.e).enemies[i].hp
}

#[test]
fn a_burst_hurts_the_target_and_the_enemies_inside_its_radius_and_none_outside() {
    let mut r = overload_rig();
    held(&mut r, Who::Enemy(0), PYRO);
    let before: Vec<u32> = (0..4).map(|i| hp(&mut r, i)).collect();
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    assert_eq!(
        damages(&ev),
        vec![1000, 1000, 1000, 1000],
        "target hit, burst on 0, 1, 2"
    );
    let lost: Vec<u32> = (0..4).map(|i| before[i] - hp(&mut r, i)).collect();
    assert_eq!(lost, vec![2000, 1000, 1000, 0]);
    let ids: Vec<EntityId> = ev
        .iter()
        .filter_map(|e| match e {
            DomainEvent::Hit { target, .. } => Some(*target),
            _ => None,
        })
        .collect();
    let want: Vec<EntityId> = with(&mut r, |_, s| (0..3).map(|i| s.enemies[i].id).collect());
    assert_eq!(ids[1..], [want[0], want[1], want[2]], "in entity-ID order");
}

#[test]
fn a_burst_hurts_at_most_32_enemies_the_target_counted_and_never_the_boss() {
    let mut r = rig_of(35);
    r.at = vec![REACH; 35];
    r.place();
    held(&mut r, Who::Enemy(0), PYRO);
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    // The hit on the target, its burst share, then 31 more enemies by ID.
    assert_eq!(damages(&ev).len(), 1 + 32);
    assert_eq!(hp(&mut r, 31), BIG - 1000);
    assert_eq!(hp(&mut r, 32), BIG, "the 33rd by ID is left out");
    assert_eq!(hp(&mut r, 34), BIG);
}

#[test]
fn a_burst_that_kills_a_neighbour_credits_the_trigger_and_sets_off_no_reaction_of_its_own() {
    let mut r = overload_rig();
    held(&mut r, Who::Enemy(0), PYRO);
    st(&mut r.e).enemies[1].hp = 1000;
    let p = id_of(&mut r, 0);
    put_slot(&mut r, Who::Enemy(1), slot_of(AURA, 4, p, 300, 1000));
    let victim = st(&mut r.e).enemies[1].id;
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    assert!(
        ev.iter()
            .any(|e| matches!(e, DomainEvent::Died { entity, .. } if *entity == victim)),
        "{ev:?}"
    );
    assert_eq!(count(&mut r), 1, "the burst's own hits react to nothing");
}

#[test]
fn a_keeping_row_keeps_the_aura_and_lays_nothing() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), DENDRO);
    let before = aura_of(&mut r, Who::Enemy(0));
    let ev = normal(&mut r, Who::Enemy(0), PYRO);
    assert_eq!(damages(&ev), vec![1000, 1200], "burning: the 120% burst");
    let after = aura_of(&mut r, Who::Enemy(0));
    assert_eq!(after.len(), 1);
    assert_eq!(
        (
            after[0].variant,
            after[0].source,
            after[0].power,
            after[0].row
        ),
        (
            before[0].variant,
            before[0].source,
            before[0].power,
            before[0].row
        )
    );
    assert_eq!(
        after[0].ticks_left, before[0].ticks_left,
        "its ticks run on, unrestarted"
    );
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 60);
}

#[test]
fn a_reactions_burst_lays_no_aura_and_sets_off_no_reaction_on_a_neighbour_that_holds_one() {
    let mut r = overload_rig();
    held(&mut r, Who::Enemy(0), PYRO);
    let p = id_of(&mut r, 0);
    put_slot(&mut r, Who::Enemy(1), slot_of(AURA, 4, p, 300, 7));
    normal(&mut r, Who::Enemy(0), ELECTRO);
    let n = aura_of(&mut r, Who::Enemy(1));
    assert_eq!(n.len(), 1);
    assert_eq!((n[0].variant, n[0].power, n[0].ticks_left), (4, 7, 300));
    assert_eq!(cells_of(&mut r, Who::Enemy(1)), [[0; 4]; 3]);
    assert_eq!(count(&mut r), 1);
    assert!(
        aura_of(&mut r, Who::Enemy(2)).is_empty(),
        "nothing is laid by it either"
    );
}

#[test]
fn a_dot_a_chain_shot_a_hostile_hit_and_a_plain_orb_set_off_none() {
    for src in [Src::Dot, Src::Chain, Src::Hostile, Src::Plain] {
        let mut r = rig_of(1);
        held(&mut r, Who::Enemy(0), PYRO);
        let ev = hit(&mut r, 0, Who::Enemy(0), HYDRO, src, 1000);
        assert_eq!(count(&mut r), 0);
        assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].variant, 3);
        assert!(damages(&ev).len() <= 1);
    }
}

#[test]
fn a_lethal_hit_reacts_none() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), PYRO);
    st(&mut r.e).enemies[0].hp = 1000;
    normal(&mut r, Who::Enemy(0), HYDRO);
    assert_eq!(count(&mut r), 0);
}

// ---- C. Replace, inert, keep ----

#[test]
fn a_pair_with_no_row_replaces_the_aura_as_before() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), PYRO);
    let (laid, ev) = lay(&mut r, 0, Who::Enemy(0), CRYO, Src::Normal, 1000);
    assert_eq!(laid, Some(Laid::Replaced { held: 3 }));
    assert_eq!(aura_of(&mut r, Who::Enemy(0))[0].variant, 6);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 60);
    assert_eq!(count(&mut r), 0);
    assert_eq!(
        ev.iter()
            .filter(|e| matches!(e, DomainEvent::StatusApplied { .. }))
            .count(),
        1
    );
}

#[test]
fn an_inert_row_leaves_the_aura_alone_sets_no_cooldown_and_says_nothing() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), DENDRO);
    let before = aura_of(&mut r, Who::Enemy(0));
    for _ in 0..2 {
        let (laid, ev) = lay(&mut r, 0, Who::Enemy(0), CRYO, Src::Normal, 1000);
        assert_eq!(laid, Some(Laid::Kept));
        assert!(ev.is_empty());
        assert_eq!(aura_of(&mut r, Who::Enemy(0)), before);
        assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
        assert_eq!(count(&mut r), 0);
        idle(&mut r, 1);
        let ticked = aura_of(&mut r, Who::Enemy(0))[0].ticks_left;
        assert!(ticked < before[0].ticks_left, "the aura keeps ageing");
        with(&mut r, |_, s| {
            s.enemies[0].statuses.content[0].ticks_left = before[0].ticks_left;
        });
    }
}

#[test]
fn inert_hits_count_toward_nothing() {
    let mut r = rig_of(32);
    r.at = vec![REACH; 32];
    r.place();
    let p = id_of(&mut r, 0);
    for i in 0..16 {
        put_slot(&mut r, Who::Enemy(i), slot_of(AURA, 9, p, 300, 1));
    }
    for i in 16..32 {
        put_slot(&mut r, Who::Enemy(i), slot_of(AURA, 3, p, 300, 1));
    }
    for i in 0..16 {
        let (laid, _) = lay(&mut r, 0, Who::Enemy(i), CRYO, Src::Normal, 1000);
        assert_eq!(laid, Some(Laid::Kept));
    }
    for i in 16..32 {
        let (laid, ev) = lay(&mut r, 0, Who::Enemy(i), HYDRO, Src::Normal, 1000);
        assert_eq!(laid, Some(Laid::Reacted), "enemy {i}");
        assert!(!ev.is_empty());
    }
    assert_eq!(count(&mut r), 16, "16 reactions, not 32");
}

// ---- D. The cap ----

#[test]
fn the_17th_reaction_of_a_tick_acts_as_a_hit_inside_its_cooldown() {
    let mut r = rig_of(17);
    r.at = vec![REACH; 17];
    r.place();
    let p = id_of(&mut r, 0);
    for i in 0..17 {
        put_slot(&mut r, Who::Enemy(i), slot_of(AURA, 3, p, 300, 1));
    }
    let mut dealt = Vec::new();
    for i in 0..17 {
        let ev = hit(&mut r, 0, Who::Enemy(i), HYDRO, Src::Normal, 1000);
        dealt.push(damages(&ev));
    }
    assert!(dealt[..16].iter().all(|d| d == &vec![1000, 1500]));
    assert_eq!(
        dealt[16],
        vec![1000],
        "its damage lands and no burst follows"
    );
    assert_eq!(count(&mut r), 16);
    for i in 0..16 {
        assert!(aura_of(&mut r, Who::Enemy(i)).is_empty());
        assert_eq!(cells_of(&mut r, Who::Enemy(i))[0][0], 60);
    }
    let held = aura_of(&mut r, Who::Enemy(16));
    assert_eq!(
        (held[0].variant, held[0].ticks_left, held[0].source),
        (3, 300, p)
    );
    assert_eq!(
        cells_of(&mut r, Who::Enemy(16)),
        [[0; 4]; 3],
        "no cooldown set"
    );
    let (laid, _) = lay(&mut r, 0, Who::Enemy(16), HYDRO, Src::Normal, 1000);
    assert_eq!(laid, Some(Laid::Capped));
    idle(&mut r, 1);
    assert_eq!(count(&mut r), 0, "the statuses step zeroes the count");
    let ev = hit(&mut r, 0, Who::Enemy(16), HYDRO, Src::Normal, 1000);
    assert_eq!(damages(&ev), vec![1000, 1500]);
    assert_eq!(count(&mut r), 1);
}

#[test]
fn two_players_share_the_count_and_a_clone_starts_at_zero() {
    let mut r = rig_party(&setup(), 17, 2);
    r.at = vec![REACH; 17];
    r.place();
    let p0 = id_of(&mut r, 0);
    for i in 0..17 {
        put_slot(&mut r, Who::Enemy(i), slot_of(AURA, 3, p0, 300, 1));
    }
    for i in 0..16 {
        hit(
            &mut r,
            if i % 2 == 0 { 0 } else { 1 },
            Who::Enemy(i),
            HYDRO,
            Src::Normal,
            1000,
        );
    }
    assert_eq!(count(&mut r), 16);
    let (laid, _) = lay(&mut r, 1, Who::Enemy(16), HYDRO, Src::Normal, 1000);
    assert_eq!(laid, Some(Laid::Capped), "the 17th of either player");
    let cloned = with(&mut r, |_, s| s.clone().scratch.reactions);
    assert_eq!(cloned, 0);
}

// ---- E. Status effects ----

/// What each `StatusApplied` of the events says: the status, its target, ticks and stacks.
fn applied_all(ev: &[DomainEvent]) -> Vec<(String, EntityId, u32, u16)> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::StatusApplied {
                status,
                target,
                duration_ticks,
                stacks,
                ..
            } => Some((
                status.as_str().to_string(),
                *target,
                *duration_ticks,
                *stacks,
            )),
            _ => None,
        })
        .collect()
}

fn ids_of(r: &mut Rig) -> Vec<EntityId> {
    with(r, |_, s| s.enemies.iter().map(|e| e.id).collect())
}

/// A rig of `n` foes, the first the holder, the rest at the given pixel distances from it.
fn spread(near: &[i32]) -> Rig {
    let mut r = rig_of(1 + u32::try_from(near.len()).unwrap());
    let mut at = vec![REACH];
    at.extend(near.iter().map(|d| REACH + d));
    r.at = at;
    r.place();
    r
}

#[test]
fn freeze_stuns_a_regular_enemy_for_its_ticks_and_bursts_the_target_and_a_neighbour() {
    let mut r = spread(&[30, 100]);
    held(&mut r, Who::Enemy(0), HYDRO);
    let ids = ids_of(&mut r);
    let ev = normal(&mut r, Who::Enemy(0), CRYO);
    assert_eq!(
        damages(&ev),
        vec![1000, 360, 300],
        "the 30% burst, radius 40"
    );
    assert_eq!(
        applied_all(&ev),
        vec![
            ("stun".to_string(), ids[0], 60, 1),
            ("vulnerable".to_string(), ids[0], 60, 1),
        ],
        "the stun, then the rules' vulnerable-after-stun"
    );
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
    let remaining = with(&mut r, |_, s| {
        s.enemies[0]
            .statuses
            .builtin
            .iter()
            .find(|x| x.kind == crate::sim::state::StatusKind::Stun)
            .map(|x| x.remaining)
    });
    assert_eq!(remaining, Some(60));
}

#[test]
fn electro_charged_slows_the_target_by_its_value_and_bursts_the_enemies_within_48_px() {
    let mut r = spread(&[30, 100]);
    held(&mut r, Who::Enemy(0), HYDRO);
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    assert_eq!(damages(&ev), vec![1000, 800, 800]);
    let (pct, left) = with(&mut r, |_, s| {
        let list: &[crate::sim::state::StatusState] = &s.enemies[0].statuses.builtin;
        let slow = list
            .iter()
            .find(|x| x.kind == crate::sim::state::StatusKind::Slow)
            .expect("slow");
        (
            crate::sim::entity::status_pct(list, crate::sim::state::StatusKind::Slow),
            slow.remaining,
        )
    });
    assert_eq!((pct, left), (40, 60));
}

#[test]
fn superconduct_makes_the_target_vulnerable_by_its_value_and_bursts() {
    let mut r = spread(&[30]);
    held(&mut r, Who::Enemy(0), ELECTRO);
    let ev = normal(&mut r, Who::Enemy(0), CRYO);
    let (pct, left) = with(&mut r, |_, s| {
        let list: &[crate::sim::state::StatusState] = &s.enemies[0].statuses.builtin;
        let v = list
            .iter()
            .find(|x| x.kind == crate::sim::state::StatusKind::Vulnerable)
            .expect("vulnerable");
        (v.value_pct, v.remaining)
    });
    assert_eq!((pct, left), (25, 120));
    // The burst is listed first, so the 500 lands before the status.
    assert_eq!(damages(&ev), vec![1000, 500, 500]);
}

#[test]
fn quicken_puts_both_content_rows_on_the_holder_with_the_trigger_as_source() {
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), DENDRO);
    let me = id_of(&mut r, 0);
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    let slots = aura_of(&mut r, Who::Enemy(0));
    assert_eq!(slots.len(), 2, "the aura is gone, the two rows stand");
    for (c, row) in slots.iter().zip([9u8, 10]) {
        assert_eq!(
            (
                c.row,
                c.stacks,
                c.ticks_left,
                c.total,
                c.source,
                c.power,
                c.value_pct
            ),
            (row, 1, 90, 90, me, 1000, 0)
        );
    }
    let names: Vec<String> = applied_all(&ev).into_iter().map(|a| a.0).collect();
    assert_eq!(names, vec!["f1", "p1"]);
}

#[test]
fn the_pulse_countdown_of_a_row_a_reaction_put_on_a_foe_runs() {
    // No style tunes the pulse on, so it hurts nobody; its countdown is the proof that the
    // gate the reaction opened lets the pulse pass run.
    let pulse = |r: &mut Rig| {
        aura_of(r, Who::Enemy(0))
            .iter()
            .find(|c| c.row == 10)
            .map(|c| c.next_pulse)
    };
    let mut r = rig_of(1);
    held(&mut r, Who::Enemy(0), DENDRO);
    normal(&mut r, Who::Enemy(0), ELECTRO);
    assert_eq!(pulse(&mut r), Some(20));
    idle(&mut r, 5);
    assert_eq!(pulse(&mut r), Some(15));
}

#[test]
fn a_seventh_row_is_dropped_and_counted() {
    let mut table = rows();
    for i in 1..=5 {
        table.push(super::aura_tests::row(&format!("x{i}"), 100, &ALL));
    }
    let setup = Setup::new(vec![])
        .status_rows(table)
        .reactions(reactions())
        .unchecked();
    let mut r = rig(&setup, 1);
    neutral(&mut r);
    held(&mut r, Who::Enemy(0), DENDRO);
    let p = id_of(&mut r, 0);
    for i in 0..5u8 {
        put_slot(&mut r, Who::Enemy(0), slot_of(11 + i, 0, p, 300, 1));
    }
    let drops = with(&mut r, |_, s| s.status_drops);
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    assert_eq!(
        with(&mut r, |_, s| s.status_drops),
        drops + 1,
        "p1 found no place"
    );
    assert_eq!(aura_of(&mut r, Who::Enemy(0)).len(), 6);
    assert_eq!(applied_all(&ev).len(), 1, "f1 only");
}

#[test]
fn a_row_the_holder_cannot_carry_lands_nothing() {
    let mut table = rows();
    table.push(json!({ "id": "napper", "targets": ["boss"], "stack_cap": 1, "ticks": 60 }));
    let rx = vec![reaction(
        "nap",
        ("pyro", "cryo"),
        false,
        vec![status("napper", 60, None)],
        false,
    )];
    let setup = Setup::new(vec![])
        .status_rows(table)
        .reactions(rx)
        .unchecked();
    let mut r = rig(&setup, 1);
    neutral(&mut r);
    held(&mut r, Who::Enemy(0), PYRO);
    let ev = normal(&mut r, Who::Enemy(0), CRYO);
    assert_eq!(reactions_fired(&ev).len(), 1, "the reaction itself fired");
    assert!(
        applied_all(&ev).is_empty(),
        "a boss-only row on a regular enemy"
    );
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
}

#[test]
fn a_stun_on_an_elite_is_its_share_and_its_gauge_takes_the_unresisted_part() {
    let mut r = elite_rig(&setup(), 1, 1000);
    neutral(&mut r);
    with(&mut r, |w, s| {
        let _ = w;
        s.stun.elite_pct = 50;
    });
    stagger_stun(&mut r, 100);
    held(&mut r, Who::Enemy(0), HYDRO);
    let ev = normal(&mut r, Who::Enemy(0), CRYO);
    let stun: Vec<u32> = applied_all(&ev)
        .into_iter()
        .filter(|a| a.0 == "stun")
        .map(|a| a.2)
        .collect();
    // The rig's elite is made on the state alone: its definition is a plain enemy's, so the
    // stun itself is whole; the gauge reads the state's elite share.
    assert_eq!(stun, vec![60]);
    assert_eq!(
        elite_gauge(&mut r, 0).0,
        50,
        "the half the stun did not land"
    );
}

fn stagger_stun(r: &mut Rig, value: u32) {
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).tuning.stagger_values[0] = value;
}

#[test]
fn a_stun_on_the_boss_and_on_a_part_fills_the_whole_stagger_value_and_stuns_nobody() {
    for target in [Who::Boss, Who::BossPart(0)] {
        let mut b = boss_of();
        stagger_stun(&mut b, 40);
        held(&mut b, target, HYDRO);
        let g0 = boss_gauge(&mut b);
        let ev = normal(&mut b, target, CRYO);
        assert!(applied_all(&ev).iter().all(|a| a.0 != "stun"), "{target:?}");
        assert_eq!(boss_gauge(&mut b) - g0, 40, "{target:?}");
    }
}

#[test]
fn a_second_freeze_in_the_window_is_shorter_by_the_hard_control_list() {
    let mut r = rig_of(1);
    let mut stuns = Vec::new();
    for _ in 0..2 {
        held(&mut r, Who::Enemy(0), HYDRO);
        let ev = normal(&mut r, Who::Enemy(0), CRYO);
        stuns.push(
            applied_all(&ev)
                .into_iter()
                .find(|a| a.0 == "stun")
                .map(|a| a.2),
        );
        idle(&mut r, 61);
    }
    assert_eq!(stuns, vec![Some(60), Some(30)], "100% then 50% of 60");
}

// ---- F. Knockback ----

use crate::fixed::{Fx, Point};
use crate::sim::state::MoveOrder;

fn order_of(r: &mut Rig, i: usize) -> Option<MoveOrder> {
    st(&mut r.e).enemies[i].order
}

fn at_of(r: &mut Rig, i: usize) -> Point {
    st(&mut r.e).enemies[i].at
}

/// The point `px` further from `from` along the line through `at`, as an integer walk.
fn beyond(from: Point, at: Point, px: i32) -> Point {
    let (dx, dy) = (i64::from(at.x.0 - from.x.0), i64::from(at.y.0 - from.y.0));
    let len = i64::try_from((dx * dx + dy * dy).unsigned_abs().isqrt()).unwrap();
    let step = i64::from(Fx::px(px).0);
    Point {
        x: Fx(i32::try_from(i64::from(at.x.0) + dx * step / len).unwrap()),
        y: Fx(i32::try_from(i64::from(at.y.0) + dy * step / len).unwrap()),
    }
}

#[test]
fn overload_orders_a_regular_neighbour_32_px_further_and_the_target_away_from_the_player() {
    let mut r = overload_rig();
    held(&mut r, Who::Enemy(0), PYRO);
    let (holder, near, player) = (
        at_of(&mut r, 0),
        at_of(&mut r, 1),
        st(&mut r.e).players[slot(0)].at,
    );
    normal(&mut r, Who::Enemy(0), ELECTRO);
    let want = |from: Point, at: Point| MoveOrder {
        to: beyond(from, at, 32),
        ticks_left: 8,
    };
    assert_eq!(order_of(&mut r, 1), Some(want(holder, near)));
    assert_eq!(order_of(&mut r, 2), Some(want(holder, at_of(&mut r, 2))));
    assert_eq!(
        order_of(&mut r, 0),
        Some(want(player, holder)),
        "away from the player"
    );
    assert_eq!(order_of(&mut r, 3), None, "outside the burst");
}

#[test]
fn an_elite_a_part_the_boss_and_a_killed_enemy_get_no_order() {
    let mut r = overload_rig();
    make_elite(&mut r, 1);
    st(&mut r.e).enemies[2].hp = 1000;
    held(&mut r, Who::Enemy(0), PYRO);
    st(&mut r.e).enemies[2].hp = 1000;
    r.hp_cap = None;
    r.hps = vec![BIG, BIG, 1000, BIG];
    normal(&mut r, Who::Enemy(0), ELECTRO);
    assert_eq!(order_of(&mut r, 1), None, "an elite resists");
    assert_eq!(order_of(&mut r, 2), None, "killed by the burst");
    assert!(order_of(&mut r, 0).is_some());

    let mut b = boss_of();
    held(&mut b, Who::BossPart(0), PYRO);
    let ev = normal(&mut b, Who::BossPart(0), ELECTRO);
    assert_eq!(reactions_fired(&ev).len(), 1);
    assert!(st(&mut b.e).enemies.iter().all(|e| e.order.is_none()));
}

#[test]
fn an_order_is_clamped_to_the_map_and_replaces_one_the_enemy_held() {
    let mut r = overload_rig();
    held(&mut r, Who::Enemy(0), PYRO);
    let (lo, old) = with(&mut r, |w, s| {
        let lo = w.map().clamp(Point {
            x: Fx(i32::MIN / 2),
            y: Fx(i32::MIN / 2),
        });
        let (px, step) = (Fx::px(1).0, 0);
        let _ = step;
        s.enemies[0].at = Point {
            x: Fx(lo.x.0 + 30 * px),
            y: Fx(lo.y.0 + 100 * px),
        };
        s.enemies[1].at = Point {
            x: Fx(lo.x.0 + 10 * px),
            y: Fx(lo.y.0 + 100 * px),
        };
        let old = MoveOrder {
            to: lo,
            ticks_left: 99,
        };
        s.enemies[1].order = Some(old);
        (lo, old)
    });
    r.at = vec![FAR; 4];
    // Hit through `damage()` without `place()`, so the enemies stay where they were put.
    let ev = hit_as_here(&mut r);
    assert_eq!(reactions_fired(&ev).len(), 1);
    let got = order_of(&mut r, 1).expect("an order");
    assert_ne!(got, old);
    assert_eq!(got.ticks_left, 8);
    assert_eq!(got.to.x, lo.x, "held to the map's edge");
}

fn hit_as_here(r: &mut Rig) -> Vec<DomainEvent> {
    normal(r, Who::Enemy(0), ELECTRO)
}

#[test]
fn a_pair_with_no_row_orders_nothing() {
    let mut r = overload_rig();
    held(&mut r, Who::Enemy(0), PYRO);
    normal(&mut r, Who::Enemy(0), CRYO);
    assert!((0..4).all(|i| order_of(&mut r, i).is_none()));
}

#[test]
fn a_status_listed_after_a_burst_that_kills_the_holder_lands_nothing() {
    let rx = vec![
        reaction(
            "smite",
            ("pyro", "cryo"),
            false,
            vec![
                burst(0, 150),
                status("stun", 60, None),
                status("f1", 60, None),
            ],
            false,
        ),
        reaction(
            "smite_slow",
            ("pyro", "electro"),
            false,
            vec![burst(0, 150), status("slow", 60, Some(40))],
            false,
        ),
    ];
    for element in [CRYO, ELECTRO] {
        let setup = Setup::new(vec![])
            .status_rows(rows())
            .reactions(rx.clone())
            .unchecked();
        let mut r = rig(&setup, 1);
        neutral(&mut r);
        held(&mut r, Who::Enemy(0), PYRO);
        // The hit leaves 500, the 1,500 burst kills.
        st(&mut r.e).enemies[0].hp = 1500;
        let ev = normal(&mut r, Who::Enemy(0), element);
        assert_eq!(damages(&ev), vec![1000, 1500], "{element:?}");
        assert!(applied_all(&ev).is_empty(), "{element:?}: {ev:?}");
        assert!(st(&mut r.e).enemies[0].statuses.builtin.is_empty());
    }
}

// ---- H. `reaction_pct` and `reaction_poise` ----

fn kind_setup(kinds: Vec<Value>) -> Setup {
    Setup::new(kinds)
        .status_rows(rows())
        .reactions(reactions())
        .unchecked()
}

/// `near` foes beside enemy 0, as `spread`, for a player whose style names `kinds`.
fn spread_k(kinds: Vec<Value>, near: &[i32]) -> Rig {
    let mut r = rig(&kind_setup(kinds), 1 + u32::try_from(near.len()).unwrap());
    neutral(&mut r);
    let mut at = vec![REACH];
    at.extend(near.iter().map(|d| REACH + d));
    r.at = at;
    r.place();
    r
}

fn pct(p: u32) -> Value {
    json!({ "type": "reaction_pct", "pct": p })
}

fn poise(damage: u32) -> Value {
    json!({ "type": "reaction_poise", "damage": damage })
}

/// The damages of a hit of `element` on a `held` aura of enemy 0, for a style naming `kinds`.
fn reacted(kinds: Vec<Value>, near: &[i32], (h, x): (DamageType, DamageType)) -> Vec<u32> {
    let mut r = spread_k(kinds, near);
    held(&mut r, Who::Enemy(0), h);
    damages(&normal(&mut r, Who::Enemy(0), x))
}

#[test]
fn reaction_pct_scales_a_burst_and_nothing_else() {
    assert_eq!(reacted(vec![], &[], (PYRO, HYDRO)), vec![1000, 1500]);
    assert_eq!(reacted(vec![pct(30)], &[], (PYRO, HYDRO)), vec![1000, 1950]);
    // Every burst target: 800 x 1.3 = 1,040 on the target and the neighbour; the slow stays 40.
    assert_eq!(
        reacted(vec![pct(30)], &[30], (HYDRO, ELECTRO)),
        vec![1000, 1040, 1040]
    );
    let mut r = spread_k(vec![pct(30)], &[]);
    held(&mut r, Who::Enemy(0), HYDRO);
    normal(&mut r, Who::Enemy(0), ELECTRO);
    let slow = with(&mut r, |_, s| {
        crate::sim::entity::status_pct(
            &s.enemies[0].statuses.builtin,
            crate::sim::state::StatusKind::Slow,
        )
    });
    assert_eq!(slow, 40, "a status's number is not a burst");
    // The aura's own lay damage is the hit's: the first hit of the script is unchanged.
    let mut r = spread_k(vec![pct(30)], &[]);
    assert_eq!(damages(&normal(&mut r, Who::Enemy(0), PYRO)), vec![1000]);
}

#[test]
fn reaction_pct_truncates_clamps_and_keeps_the_at_least_one_rule() {
    // 1 x 150% = 1; with 30 more: 1 x 150 / 100 = 1, x 130 / 100 = 1 (at least 1).
    let mut r = spread_k(vec![pct(30)], &[]);
    held(&mut r, Who::Enemy(0), PYRO);
    let ev = hit(&mut r, 0, Who::Enemy(0), HYDRO, Src::Normal, 1);
    assert_eq!(damages(&ev), vec![1, 1]);
    let mut r = spread_k(vec![], &[]);
    held(&mut r, Who::Enemy(0), PYRO);
    let ev = hit(&mut r, 0, Who::Enemy(0), HYDRO, Src::Normal, 1);
    assert_eq!(damages(&ev), vec![1, 1]);
    // 1,000 x 150% = 1,500; 1,500 x (100 + 1,000) / 100 = 16,500 (the validator's top; the fold's clamp is `grants`').
    assert_eq!(
        reacted(vec![pct(1000)], &[], (PYRO, HYDRO)),
        vec![1000, 16_500]
    );
    // Truncated: 1,500 x 101 / 100 = 1,515.
    assert_eq!(reacted(vec![pct(1)], &[], (PYRO, HYDRO)), vec![1000, 1515]);
}

fn flinched(ev: &[DomainEvent]) -> Vec<EntityId> {
    ev.iter()
        .filter_map(|e| match e {
            DomainEvent::StatusApplied { target, status, .. }
                if status.as_str() == crate::sim::snapshot::FLINCH_ID.as_str() =>
            {
                Some(*target)
            }
            _ => None,
        })
        .collect()
}

fn set_poise(r: &mut Rig, p: u32) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let defs: Vec<_> = state.enemies.iter().map(|x| x.def).collect();
    let w = std::sync::Arc::make_mut(world);
    w.tuning.flinch_ticks = 20;
    for d in defs {
        w.defs.agent_mut(d).poise = Some(p);
    }
}

#[test]
fn reaction_poise_flinches_the_target_and_each_regular_enemy_reached_once() {
    let mut r = spread_k(vec![poise(100)], &[30, 45, 100]);
    set_poise(&mut r, 100);
    held(&mut r, Who::Enemy(0), PYRO);
    let ids = ids_of(&mut r);
    let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
    assert_eq!(
        flinched(&ev),
        vec![ids[0], ids[1], ids[2]],
        "not the 100 px one"
    );
    // Without the kind nothing flinches.
    let mut r = spread_k(vec![], &[30, 45, 100]);
    set_poise(&mut r, 100);
    held(&mut r, Who::Enemy(0), PYRO);
    assert!(flinched(&normal(&mut r, Who::Enemy(0), ELECTRO)).is_empty());
}

#[test]
fn reaction_poise_needs_the_enemys_poise_at_or_below_its_damage() {
    for (damage, own, n) in [(100, 100, 2), (100, 101, 0), (99, 100, 0), (101, 100, 2)] {
        let mut r = spread_k(vec![poise(damage)], &[30]);
        set_poise(&mut r, own);
        held(&mut r, Who::Enemy(0), PYRO);
        let ev = normal(&mut r, Who::Enemy(0), ELECTRO);
        assert_eq!(flinched(&ev).len(), n, "damage {damage} on poise {own}");
    }
}

#[test]
fn reaction_poise_spares_an_elite_and_a_target_the_reactions_own_stun_holds() {
    // An elite neighbour is not a regular enemy: it is not reached.
    let mut r = spread_k(vec![poise(100)], &[30]);
    set_poise(&mut r, 100);
    make_elite(&mut r, 1);
    held(&mut r, Who::Enemy(0), PYRO);
    let ids = ids_of(&mut r);
    assert_eq!(
        flinched(&normal(&mut r, Who::Enemy(0), ELECTRO)),
        vec![ids[0]]
    );
    // `freeze` stuns the target: only the neighbour flinches.
    let mut r = spread_k(vec![poise(100)], &[30]);
    set_poise(&mut r, 100);
    held(&mut r, Who::Enemy(0), HYDRO);
    let ids = ids_of(&mut r);
    assert_eq!(flinched(&normal(&mut r, Who::Enemy(0), CRYO)), vec![ids[1]]);
}

#[test]
fn reaction_poise_flinches_none_a_burst_killed() {
    let mut r = spread_k(vec![poise(100)], &[30]);
    set_poise(&mut r, 100);
    held(&mut r, Who::Enemy(0), PYRO);
    st(&mut r.e).enemies[1].hp = 1000;
    let ids = ids_of(&mut r);
    assert_eq!(
        flinched(&normal(&mut r, Who::Enemy(0), ELECTRO)),
        vec![ids[0]]
    );
}

#[test]
fn reaction_poise_flinches_the_target_alone_for_a_row_with_no_burst_or_a_radius_0_one() {
    // `quicken` (dendro held, electro hit) has statuses and no burst.
    let mut r = spread_k(vec![poise(100)], &[0, 30]);
    set_poise(&mut r, 100);
    held(&mut r, Who::Enemy(0), DENDRO);
    let ids = ids_of(&mut r);
    assert_eq!(
        flinched(&normal(&mut r, Who::Enemy(0), ELECTRO)),
        vec![ids[0]],
        "no burst: the target alone"
    );
    // `vaporize` has a burst of radius 0: the neighbour at 30 px is not reached.
    let mut r = spread_k(vec![poise(100)], &[30]);
    set_poise(&mut r, 100);
    held(&mut r, Who::Enemy(0), PYRO);
    let ids = ids_of(&mut r);
    assert_eq!(
        flinched(&normal(&mut r, Who::Enemy(0), HYDRO)),
        vec![ids[0]],
        "radius 0: the target alone"
    );
}

// ---- I. `reaction_stagger_pct` ----

fn stagger_pct(p: u32) -> Value {
    json!({ "type": "reaction_stagger_pct", "pct": p })
}

/// The gauge an elite holds after a `freeze` (stagger value 100, the elite's stun share 50%) by a
/// style naming `kinds`.
fn elite_fill(kinds: Vec<Value>) -> u32 {
    elite_fill_at(kinds, 50)
}

fn elite_fill_at(kinds: Vec<Value>, elite_pct: u32) -> u32 {
    let mut r = elite_rig(&kind_setup(kinds), 1, 1000);
    neutral(&mut r);
    with(&mut r, |_, s| s.stun.elite_pct = elite_pct);
    stagger_stun(&mut r, 100);
    held(&mut r, Who::Enemy(0), HYDRO);
    normal(&mut r, Who::Enemy(0), CRYO);
    elite_gauge(&mut r, 0).0
}

fn boss_fill(kinds: Vec<Value>, target: Who) -> u32 {
    let mut b = boss_rig(&kind_setup(kinds), 16, 1, 0, 0);
    neutral(&mut b);
    stagger_stun(&mut b, 20);
    held(&mut b, target, HYDRO);
    let g0 = boss_gauge(&mut b);
    normal(&mut b, target, CRYO);
    boss_gauge(&mut b) - g0
}

#[test]
fn reaction_stagger_pct_scales_the_fill_of_the_reactions_stun_on_an_elite() {
    assert_eq!(elite_fill(vec![]), 50);
    assert_eq!(elite_fill(vec![stagger_pct(300)]), 150, "50 and 100 more");
    assert_eq!(elite_fill(vec![stagger_pct(150)]), 75);
    assert_eq!(
        elite_fill(vec![stagger_pct(101)]),
        50,
        "0.5 more truncates away"
    );
    assert_eq!(elite_fill(vec![stagger_pct(100)]), 50);
    assert_eq!(elite_fill(vec![stagger_pct(50)]), 50, "no reduction");
}

#[test]
fn reaction_stagger_pct_reads_the_share_the_elite_resisted_not_the_share_it_took() {
    // elite_pct 30: the stun fills 100 x 70% = 70; 300% adds 70 x 200 / 100 = 140.
    assert_eq!(elite_fill_at(vec![], 30), 70);
    assert_eq!(elite_fill_at(vec![stagger_pct(300)], 30), 210);
    assert_eq!(elite_fill_at(vec![stagger_pct(100)], 30), 70);
}

#[test]
fn reaction_stagger_pct_scales_the_whole_stagger_value_on_the_boss_and_a_part() {
    for target in [Who::Boss, Who::BossPart(0)] {
        assert_eq!(boss_fill(vec![], target), 20, "{target:?}");
        assert_eq!(boss_fill(vec![stagger_pct(300)], target), 60, "{target:?}");
        assert_eq!(boss_fill(vec![stagger_pct(100)], target), 20, "{target:?}");
        assert_eq!(boss_fill(vec![stagger_pct(50)], target), 20, "{target:?}");
    }
}

#[test]
fn reaction_stagger_pct_fills_nothing_for_a_regular_enemy_or_a_reaction_with_no_stun() {
    let mut r = rig(&kind_setup(vec![stagger_pct(300)]), 1);
    neutral(&mut r);
    stagger_stun(&mut r, 100);
    held(&mut r, Who::Enemy(0), HYDRO);
    normal(&mut r, Who::Enemy(0), CRYO);
    assert!(st(&mut r.e).enemies[0].elite.is_none());
    // An elite and a reaction with no stun: `vaporize`.
    let mut r = elite_rig(&kind_setup(vec![stagger_pct(300)]), 1, 1000);
    neutral(&mut r);
    stagger_stun(&mut r, 100);
    held(&mut r, Who::Enemy(0), PYRO);
    normal(&mut r, Who::Enemy(0), HYDRO);
    assert_eq!(elite_gauge(&mut r, 0).0, 0);
}

#[test]
fn a_gauge_the_reaction_fills_past_its_maximum_staggers_once() {
    let mut r = elite_rig(&kind_setup(vec![stagger_pct(300)]), 1, 100);
    neutral(&mut r);
    with(&mut r, |_, s| s.stun.elite_pct = 0);
    stagger_stun(&mut r, 100);
    held(&mut r, Who::Enemy(0), HYDRO);
    let ev = normal(&mut r, Who::Enemy(0), CRYO);
    let staggers = applied_all(&ev)
        .into_iter()
        .filter(|a| a.0 == crate::sim::snapshot::STAGGERED_ID.as_str())
        .count();
    assert_eq!(staggers, 1, "{ev:?}");
}

// ---- J. `reaction_force` ----

fn force(fields: Value) -> Value {
    let mut k = json!({ "type": "reaction_force" });
    for (name, v) in fields.as_object().expect("fields") {
        k[name] = v.clone();
    }
    k
}

/// A combo hit of player 0 at `path` and `depth` (the presses before it counted), of `element`,
/// through `aura::hit` alone: its answer. The class cell the hit reads is the normals' for a main
/// press and the smashes' for a smash.
fn fhit(r: &mut Rig, (path, depth): (u32, u8), who: Who, element: DamageType) -> Option<Laid> {
    with(r, |w, s| {
        let mut b = super::aura_tests::shot_of(s, 0, None, who, Some(element), Src::Normal, 1000);
        b.combo = true;
        let c = &mut s.players[slot(0)].combo;
        c.path = path;
        c.depth = depth;
        let mut ev = Vec::new();
        crate::sim::aura::hit(w, s, slot(0), &b, who, 1000, &mut ev)
    })
}

/// Pyro laid by a combo hit at `at`, so the cell is running, then a Hydro hit at `then`.
fn forced_pair(kinds: Vec<Value>, at: (u32, u8), then: (u32, u8)) -> (Option<Laid>, Vec<u8>, u8) {
    let mut r = spread_k(kinds, &[]);
    assert_eq!(fhit(&mut r, at, Who::Enemy(0), PYRO), Some(Laid::Pushed));
    let laid = fhit(&mut r, then, Who::Enemy(0), HYDRO);
    let held = aura_of(&mut r, Who::Enemy(0))
        .iter()
        .map(|c| c.variant)
        .collect();
    let cell = cells_of(&mut r, Who::Enemy(0))[0][0];
    (laid, held, cell)
}

const MAIN: (u32, u8) = (0, 1);

#[test]
fn a_hit_inside_its_cooldown_does_nothing_without_the_kind_and_reacts_with_it() {
    let (laid, held, cell) = forced_pair(vec![], MAIN, MAIN);
    assert_eq!((laid, held, cell), (None, vec![3], 60));
    let kinds = vec![force(json!({ "steps": "normals" }))];
    let mut r = spread_k(kinds, &[]);
    fhit(&mut r, MAIN, Who::Enemy(0), PYRO);
    idle(&mut r, 10);
    assert_eq!(cells_of(&mut r, Who::Enemy(0))[0][0], 50);
    let ev = normal_force(&mut r);
    assert_eq!(damages(&ev), vec![1000, 1500], "the hit, then the burst");
    assert_eq!(reactions_fired(&ev).len(), 1);
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!(
        cells_of(&mut r, Who::Enemy(0))[0][0],
        60,
        "a forced one restarts it"
    );
    assert_eq!(count(&mut r), 1);
}

/// A real Hydro normal on enemy 0 through `damage()` (path 0, depth 1).
fn normal_force(r: &mut Rig) -> Vec<DomainEvent> {
    normal(r, Who::Enemy(0), HYDRO)
}

#[test]
fn the_steps_select_only_their_path() {
    let main_smash = vec![force(json!({ "steps": ["main", "smash"] }))];
    // A then B: path bits 0b10, depth 2.
    let on = (0b10, 2);
    assert_eq!(
        forced_pair(main_smash.clone(), on, on).0,
        Some(Laid::Reacted)
    );
    for other in [
        (0b00, 2),
        (0b01, 2),
        (0b11, 2),
        (0b10, 3),
        (0b0, 1),
        (0b1, 1),
    ] {
        let (laid, held, _) = forced_pair(main_smash.clone(), other, other);
        assert_eq!((laid, held), (None, vec![3]), "{other:?}");
    }
    let normals = vec![force(json!({ "steps": "normals" }))];
    assert_eq!(
        forced_pair(normals.clone(), MAIN, MAIN).0,
        Some(Laid::Reacted)
    );
    assert_eq!(
        forced_pair(normals.clone(), (0, 2), (0, 2)).0,
        Some(Laid::Reacted)
    );
    assert_eq!(
        forced_pair(normals, (1, 1), (1, 1)).0,
        None,
        "a smash is not a normal"
    );
}

#[test]
fn a_dash_step_is_not_a_normal_or_a_smash_step() {
    let kinds = vec![force(json!({ "steps": "normals" }))];
    let mut r = spread_k(kinds, &[]);
    let (w, s) = match r.e.run_mut() {
        Run::V2 { world, state } => (world.clone(), state),
        Run::V1 { .. } => panic!("the live rules"),
    };
    let me = slot(0);
    let b = super::aura_tests::shot_of(s, 0, None, Who::Enemy(0), Some(HYDRO), Src::Normal, 1);
    s.players[me].combo.path = 0;
    s.players[me].combo.depth = 1;
    s.players[me].combo.dash = false;
    assert!(crate::sim::reactions::forced(&w, s, me, &b), "no dash");
    s.players[me].combo.dash = true;
    assert!(!crate::sim::reactions::forced(&w, s, me, &b), "a dash");
}

#[test]
fn min_presses_needs_that_many_presses_before_the_last() {
    let kinds = vec![force(json!({ "steps": "normals", "min_presses": 1 }))];
    assert_eq!(
        forced_pair(kinds.clone(), (0, 1), (0, 1)).0,
        None,
        "no press before"
    );
    assert_eq!(
        forced_pair(kinds.clone(), (0, 2), (0, 2)).0,
        Some(Laid::Reacted)
    );
    let two = vec![force(json!({ "steps": "normals", "min_presses": 2 }))];
    assert_eq!(forced_pair(two.clone(), (0, 2), (0, 2)).0, None);
    assert_eq!(forced_pair(two, (0, 3), (0, 3)).0, Some(Laid::Reacted));
}

#[test]
fn min_spirit_needs_that_spirit_level() {
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [[], [], []] });
    let kinds = vec![
        spirit,
        force(json!({ "steps": "normals", "min_spirit": 3 })),
    ];
    for (level, want) in [
        (0u8, None),
        (2, None),
        (3, Some(Laid::Reacted)),
        (4, Some(Laid::Reacted)),
    ] {
        let mut r = spread_k(kinds.clone(), &[]);
        fhit(&mut r, MAIN, Who::Enemy(0), PYRO);
        st(&mut r.e).players[slot(0)].combat.spirit_level = level;
        assert_eq!(
            fhit(&mut r, MAIN, Who::Enemy(0), HYDRO),
            want,
            "level {level}"
        );
    }
}

/// The validator refuses `min_spirit` on a style with no spirit, so the pack is built with one and
/// the run's world then forgets it: `spirit_of` answers `None` for the owner.
#[test]
fn min_spirit_never_forces_for_a_style_with_no_spirit() {
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [[], [], []] });
    let kinds = vec![
        spirit,
        force(json!({ "steps": "normals", "min_spirit": 3 })),
    ];
    let mut r = spread_k(kinds, &[]);
    fhit(&mut r, MAIN, Who::Enemy(0), PYRO);
    st(&mut r.e).players[slot(0)].combat.spirit_level = 3;
    assert_eq!(
        fhit(&mut r, MAIN, Who::Enemy(0), HYDRO),
        Some(Laid::Reacted),
        "with the spirit"
    );
    let mut r = spread_k(
        vec![
            json!({ "type": "spirit", "decay_ticks": 1200, "levels": [[], [], []] }),
            force(json!({ "steps": "normals", "min_spirit": 3 })),
        ],
        &[],
    );
    fhit(&mut r, MAIN, Who::Enemy(0), PYRO);
    st(&mut r.e).players[slot(0)].combat.spirit_level = 3;
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).has_spirit = false;
    assert_eq!(fhit(&mut r, MAIN, Who::Enemy(0), HYDRO), None, "no spirit");
}

fn full_gauge_setup() -> Vec<Value> {
    vec![
        json!({ "type": "gauge", "max": 100, "step_cap": 1,
            "spend": { "type": "full_smash", "attack": { "inline": [
                { "kind": "wind_up", "ticks": 1 },
                { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
                  "hit_box": { "type": "circle", "radius": 12000,
                               "offset": { "forward": 0, "right": 0 } } },
                { "kind": "recovery", "ticks": 6 }] } } }),
        force(json!({ "full_gauge": true })),
    ]
}

#[test]
fn full_gauge_selects_a_hit_while_the_full_gauge_attack_runs_and_a_plain_hit_does_not() {
    let setup = Setup::new(full_gauge_setup())
        .smash_effect(Value::Null)
        .status_rows(rows())
        .reactions(reactions())
        .unchecked();
    // No full-gauge run: held.
    let mut r = rig_party(&setup, 1, 1);
    neutral(&mut r);
    fhit(&mut r, MAIN, Who::Enemy(0), PYRO);
    assert_eq!(fhit(&mut r, MAIN, Who::Enemy(0), HYDRO), None);
    // The attack runs at a full bar: the same hit now forces.
    let mut r = rig_party(&setup, 1, 1);
    neutral(&mut r);
    fhit(&mut r, MAIN, Who::Enemy(0), PYRO);
    st(&mut r.e).players[slot(0)].combat.weapon_gauge = 100;
    // The hand-built hit left a combo state behind: the real press starts from none.
    st(&mut r.e).players[slot(0)].combo.depth = 0;
    st(&mut r.e).players[slot(0)].combo.path = 0;
    r.walk("B", 0);
    let live = with(&mut r, |w, s| {
        s.runs
            .iter()
            .any(|x| crate::sim::hit_boxes::is_full_gauge_run(w, s, slot(0), x))
    });
    assert!(live, "the full-gauge attack is running");
    assert!(cells_of(&mut r, Who::Enemy(0))[0][0] > 0, "still cooling");
    assert_eq!(
        fhit(&mut r, MAIN, Who::Enemy(0), HYDRO),
        Some(Laid::Reacted)
    );
}

#[test]
fn a_rune_a_non_combo_hit_and_a_downed_owner_are_never_forced() {
    let kinds = vec![force(json!({ "steps": "normals" }))];
    let mut r = spread_k(kinds, &[]);
    let (w, s) = match r.e.run_mut() {
        Run::V2 { world, state } => (world.clone(), state),
        Run::V1 { .. } => panic!("the live rules"),
    };
    let me = slot(0);
    let mut b = super::aura_tests::shot_of(s, 0, None, Who::Enemy(0), Some(HYDRO), Src::Normal, 1);
    assert!(
        crate::sim::reactions::forced(&w, s, me, &b),
        "the selected hit"
    );
    b.combo = false;
    assert!(!crate::sim::reactions::forced(&w, s, me, &b), "no combo");
    b.combo = true;
    b.rune = Some(Rune::Explosion);
    assert!(
        !crate::sim::reactions::forced(&w, s, me, &b),
        "a rune's hit"
    );
    b.rune = None;
    s.players[me].hp = 0;
    assert!(
        !crate::sim::reactions::forced(&w, s, me, &b),
        "a downed owner"
    );
}

#[test]
fn a_pair_with_no_row_or_an_inert_one_is_not_forced_and_follows_the_normal_rules() {
    let kinds = vec![force(json!({ "steps": "normals" }))];
    for (held_el, hit_el, inside) in [(PYRO, CRYO, None), (DENDRO, CRYO, None)] {
        let mut r = spread_k(kinds.clone(), &[]);
        fhit(&mut r, MAIN, Who::Enemy(0), held_el);
        assert_eq!(
            fhit(&mut r, MAIN, Who::Enemy(0), hit_el),
            inside,
            "{held_el:?}"
        );
        assert_eq!(
            aura_of(&mut r, Who::Enemy(0))[0].variant,
            u8::try_from(held_el.index()).unwrap()
        );
        // Outside the cooldown the normal rules run: replace, or keep.
        idle(&mut r, 61);
        let want = if held_el == PYRO {
            Some(Laid::Replaced { held: 3 })
        } else {
            Some(Laid::Kept)
        };
        assert_eq!(
            fhit(&mut r, MAIN, Who::Enemy(0), hit_el),
            want,
            "{held_el:?} outside"
        );
    }
}

#[test]
fn a_forced_reaction_counts_toward_the_cap_and_sets_the_cell() {
    let kinds = vec![force(json!({ "steps": "normals" }))];
    let mut r = rig(&kind_setup(kinds), 17);
    neutral(&mut r);
    for i in 0..17 {
        assert_eq!(fhit(&mut r, MAIN, Who::Enemy(i), PYRO), Some(Laid::Pushed));
    }
    idle(&mut r, 10);
    for i in 0..17 {
        let want = if i < 16 { Laid::Reacted } else { Laid::Capped };
        assert_eq!(
            fhit(&mut r, MAIN, Who::Enemy(i), HYDRO),
            Some(want),
            "hit {i}"
        );
    }
    for i in 0..17 {
        let cell = cells_of(&mut r, Who::Enemy(i))[0][0];
        assert_eq!(cell, if i < 16 { 60 } else { 50 }, "enemy {i}");
        assert_eq!(
            aura_of(&mut r, Who::Enemy(i)).len(),
            usize::from(i == 16),
            "enemy {i}"
        );
    }
    assert_eq!(count(&mut r), 16);
}

// ---- L. Dormancy and the savepoint ----

/// Every event of the last tick, as text.
fn events_text(r: &Rig) -> Vec<String> {
    r.e.events().iter().map(|e| format!("{e:?}")).collect()
}

/// 600 ticks of one script: every 70 ticks (past the 60-tick cooldown) a combo hit on enemy 0 of
/// the next element of Pyro, Hydro, Pyro, Cryo, Hydro, so the held aura meets the pairs pyro-hydro,
/// hydro-pyro, pyro-cryo and cryo-hydro. The state hash after every tick and every event, the
/// hits' own included.
fn element_script(setup: &Setup) -> Vec<(u64, Vec<String>)> {
    let mut r = rig(setup, 1);
    neutral(&mut r);
    let elements = [PYRO, HYDRO, PYRO, CRYO, HYDRO];
    let mut log = Vec::new();
    for t in 0..600usize {
        let mut text = Vec::new();
        if t % 70 == 0 {
            let ev = hit(
                &mut r,
                0,
                Who::Enemy(0),
                elements[(t / 70) % 5],
                Src::Normal,
                1000,
            );
            text.extend(ev.iter().map(|e| format!("{e:?}")));
        }
        r.tick(Input::default());
        text.extend(events_text(&r));
        log.push((r.e.state_hash(), text));
    }
    log
}

/// 600 ticks of a normal hit on enemy 0 every 10 ticks (inside the 60-tick cooldown), cycling
/// Pyro, Hydro, Cryo, Electro.
fn fast_script(setup: &Setup) -> Vec<(u64, Vec<String>)> {
    let mut r = rig(setup, 1);
    neutral(&mut r);
    let elements = [PYRO, HYDRO, CRYO, ELECTRO];
    let mut log = Vec::new();
    for t in 0..600usize {
        let mut text = Vec::new();
        if t % 10 == 0 {
            let ev = hit(
                &mut r,
                0,
                Who::Enemy(0),
                elements[(t / 10) % 4],
                Src::Normal,
                1000,
            );
            text.extend(ev.iter().map(|e| format!("{e:?}")));
        }
        r.tick(Input::default());
        text.extend(events_text(&r));
        log.push((r.e.state_hash(), text));
    }
    log
}

/// Reactions the script never meets: `quicken` (dendro held) and `dendro_cryo`.
fn quiet() -> Vec<Value> {
    reactions()
        .into_iter()
        .filter(|v| matches!(v["id"].as_str(), Some("quicken" | "dendro_cryo")))
        .collect()
}

fn script_setup(kinds: Vec<Value>, rx: Vec<Value>) -> Setup {
    Setup::new(kinds)
        .status_rows(rows())
        .reactions(rx)
        .unchecked()
}

#[test]
fn the_bundled_pack_plays_a_pyro_then_hydro_combo_with_no_slot_no_reaction_and_zero_cells() {
    let mut r = rig(&Setup::new(vec![]).unchecked(), 1);
    neutral(&mut r);
    let first = normal(&mut r, Who::Enemy(0), PYRO);
    idle(&mut r, 61);
    let second = normal(&mut r, Who::Enemy(0), HYDRO);
    assert_eq!(damages(&first), vec![1000]);
    assert_eq!(damages(&second), vec![1000]);
    assert!(aura_of(&mut r, Who::Enemy(0)).is_empty());
    assert_eq!(cells_of(&mut r, Who::Enemy(0)), [[0; 4]; 3]);
    assert!(reactions_fired(&first).is_empty() && reactions_fired(&second).is_empty());
    assert_eq!(count(&mut r), 0);
}

#[test]
fn reactions_a_script_never_meets_change_no_tick_of_it() {
    let none = element_script(&script_setup(vec![], vec![]));
    let quiet_rows = element_script(&script_setup(vec![], quiet()));
    assert_eq!(none.len(), 600);
    assert_eq!(none, quiet_rows, "every tick's hash and every event");
    // The script does lay and replace auras: the comparison is not empty.
    assert!(
        none.iter()
            .any(|(_, ev)| ev.iter().any(|e| e.contains("StatusApplied")))
    );
    assert!(
        !none
            .iter()
            .any(|(_, ev)| ev.iter().any(|e| e.contains("Reaction")))
    );
}

#[test]
fn a_script_over_a_table_with_no_row_for_its_pairs_equals_the_table_less_pack() {
    // `overload` (pyro-electro), `melt` (cryo held, pyro hit) and `burning` (dendro held): none is
    // a pair the script plays, so every hit lays or replaces as the aura alone does.
    let rx: Vec<Value> = reactions()
        .into_iter()
        .filter(|v| matches!(v["id"].as_str(), Some("overload" | "melt" | "burning")))
        .collect();
    let table = element_script(&script_setup(vec![], rx));
    let none = element_script(&script_setup(vec![], vec![]));
    assert_eq!(table, none);
}

#[test]
fn each_reaction_kind_is_dormant_without_a_row_it_can_meet() {
    let none = element_script(&script_setup(vec![], quiet()));
    for kind in [
        pct(30),
        poise(100),
        stagger_pct(300),
        force(json!({ "steps": "normals" })),
        force(json!({ "steps": "normals", "min_presses": 1 })),
    ] {
        let with = element_script(&script_setup(vec![kind.clone()], quiet()));
        assert_eq!(with, none, "{kind}");
    }
}

#[test]
fn each_reaction_kind_is_dormant_in_a_script_that_hits_inside_the_cooldown() {
    let none = fast_script(&script_setup(vec![], quiet()));
    let no_rows = fast_script(&script_setup(vec![], vec![]));
    assert_eq!(none.len(), 600);
    assert_eq!(none, no_rows, "the quiet rows change nothing");
    for kind in [
        force(json!({ "steps": "normals" })),
        force(json!({ "steps": "normals", "min_presses": 1 })),
        pct(30),
        poise(100),
        stagger_pct(300),
    ] {
        let with = fast_script(&script_setup(vec![kind.clone()], quiet()));
        assert_eq!(with, none, "{kind}");
        let bare = fast_script(&script_setup(vec![kind.clone()], vec![]));
        assert_eq!(bare, none, "{kind} with no rows");
    }
    // Under the full table the same script meets pairs with effects inside the cooldown: there the
    // kind is asked and the log moves, so the equality above is a statement about the quiet rows
    // (`forced` is asked only for a pair with effects), not a script that never reaches it.
    let full = fast_script(&script_setup(vec![], reactions()));
    let forced = fast_script(&script_setup(
        vec![force(json!({ "steps": "normals" }))],
        reactions(),
    ));
    assert_ne!(
        full, forced,
        "forcing changes a script that meets reactions"
    );
}

#[test]
fn the_aura_row_with_no_reaction_rows_replaces_as_before() {
    let mut r = rig(&script_setup(vec![], vec![]), 1);
    neutral(&mut r);
    held(&mut r, Who::Enemy(0), PYRO);
    assert_eq!(
        lay(&mut r, 0, Who::Enemy(0), HYDRO, Src::Normal, 1000).0,
        Some(Laid::Replaced { held: 3 })
    );
}

#[test]
fn a_savepoint_of_a_run_that_just_reacted_round_trips_and_the_count_restarts_at_zero() {
    let setup = setup();
    let mut a = boss_rig(&setup, 16, 1, 0, 0);
    {
        let s = st(&mut a.e);
        let model = s.enemies.first().cloned().expect("a spawned enemy");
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
    neutral(&mut a);
    let me = id_of(&mut a, 0);
    let holders = [Who::Enemy(0), Who::Enemy(1), Who::Enemy(2), Who::Boss];
    for (n, (who, cell)) in holders.into_iter().zip([60u8, 255, 1, 60]).enumerate() {
        let variant = [3u8, 4, 5, 6][n];
        let step = u32::try_from(n).expect("a small index");
        super::aura_tests::put_slot(
            &mut a,
            who,
            super::aura_tests::slot_of(8, variant, me, 300 - 50 * step, 700 + step),
        );
        let s = st(&mut a.e);
        let store = match who {
            Who::Enemy(i) => &mut s.enemies[i].statuses,
            _ => &mut s.boss.as_mut().expect("a boss").statuses,
        };
        store.aura_cooldown[0][n % 3] = cell;
    }
    // Enemy 0 holds Pyro (variant 3), enemy 1 Hydro (4): a Hydro hit on enemy 0 reacts now.
    let ev = hit(&mut a, 0, Who::Enemy(0), HYDRO, Src::Normal, 1000);
    assert_eq!(
        reactions_fired(&ev).len(),
        0,
        "enemy 0 is still cooling: its cell is 60"
    );
    st(&mut a.e).enemies[0].statuses.aura_cooldown = [[0; 4]; 3];
    let ev = hit(&mut a, 0, Who::Enemy(0), HYDRO, Src::Normal, 1000);
    assert_eq!(reactions_fired(&ev).len(), 1);
    assert_eq!(count(&mut a), 1);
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
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 22);
    assert_eq!(&bytes[4..8], &21u32.to_le_bytes());
    let mut b = restored_rig(&a, &setup);
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "restored hashes alike");
    assert_eq!(count(&mut b), 0, "the count is not saved");
    for who in holders {
        assert_eq!(aura_of(&mut a, who), aura_of(&mut b, who), "{who:?}");
        assert_eq!(cells_of(&mut a, who), cells_of(&mut b, who), "{who:?}");
    }
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
        assert_eq!(events_text(&a), events_text(&b), "tick {tick}");
    }
}
