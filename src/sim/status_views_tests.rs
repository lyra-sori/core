//! The content rows of the statuses table in `EntityView.statuses` (ADR-SIM-5 point 2, ADR-SIM-9
//! point 3): output only. A child of `down_tests`, on its rig; every number is a test value.

use super::*;
use crate::attack::DamageType;
use crate::sim::entity::{Applied, Applier, Who};
use crate::sim::state::{ContentStatus, StatusKind, StatusState};
use crate::sim::world::World;
use crate::snapshot::{EntityKind, StatusView};

const FIRST: u8 = 8;
const INFECTION: u8 = FIRST;
const BLOOM: u8 = FIRST + 1;
const PLAIN: u8 = FIRST + 2;
const R1: u8 = FIRST + 3;

fn row(id: &str, ticks: u32) -> Value {
    json!({ "id": id, "targets": ["regular", "elite", "boss"], "stack_cap": 1, "ticks": ticks })
}

/// `infection` 60, `bloom` 40, `plain` 100, then `r1` to `r3` (100 each).
fn table() -> Vec<Value> {
    let mut rows = vec![row("infection", 60), row("bloom", 40), row("plain", 100)];
    for i in 1..=3 {
        rows.push(row(&format!("r{i}"), 100));
    }
    rows
}

fn setup() -> Setup {
    Setup::new(vec![]).status_rows(table()).unchecked()
}

/// A table whose row 8 is the aura (300 ticks, every element).
fn aura_setup() -> Setup {
    let mut a = row("aura", 300);
    a["aura"] = json!({
        "elements": ["pyro", "hydro", "electro", "cryo", "dendro"],
        "apply_cooldowns": { "normals": 60, "smashes": 60, "area": 30 }
    });
    Setup::new(vec![]).status_rows(vec![a]).unchecked()
}

fn with<R>(r: &mut Rig, f: impl FnOnce(&World, &mut State) -> R) -> R {
    match r.e.run_mut() {
        Run::V2 { world, state } => f(world, state),
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn apply(r: &mut Rig, who: Who, row: u8) -> Applied {
    with(r, |w, s| {
        let source = s.players.id(slot(0));
        let mut ev = Vec::new();
        s.apply_content_row(w, who, row, 1, Applier { source, power: 1 }, &mut ev)
    })
}

fn sv(id: &str, remaining: u32, total: u32) -> StatusView {
    StatusView {
        id: crate::id::ContentId::from(id),
        remaining,
        total,
        // A content row holds one stack in these tests unless it says more; `atk_up` is a built-in and
        // the leader's own aura has no timer: both show none.
        stacks: u8::from(id != "atk_up" && total > 0),
    }
}

/// The statuses the snapshot shows on entity `id`.
fn shown(r: &Rig, id: EntityId) -> Vec<StatusView> {
    r.e.snapshot()
        .entities
        .iter()
        .find(|e| e.id == id)
        .expect("the entity is drawn")
        .statuses
        .clone()
}

fn foe(r: &mut Rig) -> EntityId {
    st(&mut r.e).enemies[0].id
}

fn ticks(r: &mut Rig, n: u32) {
    for _ in 0..n {
        r.tick(Input::default());
    }
}

#[test]
fn an_infection_shows_its_ticks_ages_and_goes() {
    let mut r = rig(&setup(), 1);
    let id = foe(&mut r);
    assert_eq!(shown(&r, id), vec![]);
    assert_eq!(apply(&mut r, Who::Enemy(0), INFECTION), Applied::Put);
    assert_eq!(shown(&r, id), vec![sv("infection", 60, 60)]);
    ticks(&mut r, 30);
    assert_eq!(shown(&r, id), vec![sv("infection", 30, 60)]);
    ticks(&mut r, 30);
    assert_eq!(shown(&r, id), vec![]);
    let snap = r.e.snapshot();
    let view = snap.entities.iter().find(|e| e.id == id).unwrap();
    let json = serde_json::to_value(view).unwrap();
    assert!(json.get("statuses").is_none(), "an empty list is left out");
}

#[test]
fn rows_are_sorted_by_id_whatever_the_order_applied() {
    let mut order = Vec::new();
    for rows in [[PLAIN, INFECTION], [INFECTION, PLAIN]] {
        let mut r = rig(&setup(), 1);
        let id = foe(&mut r);
        with(&mut r, |_, s| {
            s.enemies[0].statuses.push(StatusState {
                kind: StatusKind::AtkUp,
                source: s.players.id(slot(0)),
                remaining: 90,
                total: 90,
                stacks: 1,
                value_pct: 10,
                dot: None,
            });
        });
        for row in rows {
            assert_eq!(apply(&mut r, Who::Enemy(0), row), Applied::Put);
        }
        order.push(shown(&r, id));
    }
    let want = vec![
        sv("atk_up", 90, 90),
        sv("infection", 60, 60),
        sv("plain", 100, 100),
    ];
    assert_eq!(order, vec![want.clone(), want]);
}

#[test]
fn a_refresh_restarts_the_timer_in_place() {
    let mut r = rig(&setup(), 1);
    let id = foe(&mut r);
    apply(&mut r, Who::Enemy(0), INFECTION);
    ticks(&mut r, 30);
    assert_eq!(shown(&r, id), vec![sv("infection", 30, 60)]);
    assert_eq!(apply(&mut r, Who::Enemy(0), INFECTION), Applied::Put);
    assert_eq!(shown(&r, id), vec![sv("infection", 60, 60)]);
}

#[test]
fn six_rows_show_and_a_seventh_dropped_one_does_not() {
    let mut r = rig(&setup(), 1);
    let id = foe(&mut r);
    for row in [INFECTION, BLOOM, PLAIN, R1, R1 + 1, R1 + 2] {
        assert_eq!(apply(&mut r, Who::Enemy(0), row), Applied::Put);
    }
    assert_eq!(
        shown(&r, id),
        vec![
            sv("bloom", 40, 40),
            sv("infection", 60, 60),
            sv("plain", 100, 100),
            sv("r1", 100, 100),
            sv("r2", 100, 100),
            sv("r3", 100, 100),
        ]
    );
    // A seventh row has no slot: dropped and counted, never shown.
    let mut extra = table();
    extra.push(row("r4", 100));
    let mut r = rig(&Setup::new(vec![]).status_rows(extra).unchecked(), 1);
    let id = foe(&mut r);
    for row in [INFECTION, BLOOM, PLAIN, R1, R1 + 1, R1 + 2] {
        apply(&mut r, Who::Enemy(0), row);
    }
    assert_eq!(apply(&mut r, Who::Enemy(0), R1 + 3), Applied::Dropped);
    assert_eq!(st(&mut r.e).status_drops, 1);
    assert_eq!(shown(&r, id).len(), 6);
    assert!(shown(&r, id).iter().all(|v| v.id.as_str() != "r4"));
}

#[test]
fn a_row_the_table_lacks_shows_nothing() {
    let mut r = rig(&setup(), 1);
    let id = foe(&mut r);
    with(&mut r, |_, s| {
        let source = s.players.id(slot(0));
        assert!(
            s.enemies[0]
                .statuses
                .content
                .try_push(hand(200, source, 50))
        );
    });
    assert_eq!(shown(&r, id), vec![]);
}

fn hand(row: u8, source: EntityId, ticks: u32) -> ContentStatus {
    ContentStatus {
        row,
        stacks: 1,
        variant: 0,
        source,
        ticks_left: ticks,
        total: ticks,
        value_pct: 0,
        next_pulse: 0,
        power: 1,
    }
}

/// A boss rig whose boss is one the pack defines with parts (the first), with two parts in its
/// state, so the snapshot draws two `BossPart` entities.
fn parted_boss_rig() -> Rig {
    let mut r = boss_rig(&setup(), FAR, 2, 0, 0);
    with(&mut r, |w, s| {
        let i = w
            .bosses
            .iter()
            .position(|b| b.boss.parts.len() >= 2)
            .expect("a pack boss with two parts");
        s.boss.as_mut().expect("a boss").boss =
            crate::sim::BossIndex(u16::try_from(i).expect("an index"));
    });
    r
}

#[test]
fn the_boss_shows_its_rows_and_its_parts_none() {
    let mut r = parted_boss_rig();
    assert_eq!(apply(&mut r, Who::Boss, INFECTION), Applied::Put);
    // A row put through a part is the boss's; a row hand-built into a part's own store shows
    // on no part.
    assert_eq!(apply(&mut r, Who::BossPart(0), BLOOM), Applied::Put);
    with(&mut r, |_, s| {
        let source = s.players.id(slot(0));
        let b = s.boss.as_mut().unwrap();
        assert!(
            b.parts[1]
                .statuses
                .content
                .try_push(hand(PLAIN, source, 70))
        );
    });
    let snap = r.e.snapshot();
    let of = |kind| {
        snap.entities
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| e.statuses.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        of(EntityKind::Boss),
        vec![vec![sv("bloom", 40, 40), sv("infection", 60, 60)]]
    );
    assert_eq!(
        of(EntityKind::BossPart),
        vec![vec![], vec![]],
        "two parts are drawn and neither shows a row"
    );
}

#[test]
fn a_dead_boss_shows_no_entity_and_so_no_row() {
    let mut r = parted_boss_rig();
    apply(&mut r, Who::Boss, INFECTION);
    assert!(
        r.e.snapshot()
            .entities
            .iter()
            .any(|e| e.kind == EntityKind::Boss)
    );
    with(&mut r, |_, s| s.boss.as_mut().unwrap().hp = 0);
    let snap = r.e.snapshot();
    assert!(
        snap.entities
            .iter()
            .all(|e| e.kind != EntityKind::Boss && e.kind != EntityKind::BossPart)
    );
}

#[test]
fn a_companion_shows_the_row_of_its_own_store_only() {
    let mut r = rig(&setup(), 1);
    let enemy = foe(&mut r);
    let (cid, plain) = {
        let s = st(&mut r.e);
        let mut c = s.enemies[0].clone();
        c.id = EntityId(s.next_id);
        s.next_id += 1;
        let source = s.players.id(slot(0));
        let mut row = hand(BLOOM, source, 25);
        row.total = 40;
        assert!(c.statuses.content.try_push(row));
        let cid = c.id;
        let mut p = s.enemies[0].clone();
        p.id = EntityId(s.next_id);
        s.next_id += 1;
        let pid = p.id;
        s.companions.push(c);
        s.companions.push(p);
        (cid, pid)
    };
    assert_eq!(shown(&r, cid), vec![sv("bloom", 25, 40)]);
    assert_eq!(shown(&r, plain), vec![]);
    assert_eq!(shown(&r, enemy), vec![]);
}

#[test]
fn an_aura_hit_lays_a_row_the_snapshot_shows() {
    let mut r = rig(&aura_setup(), 1);
    let id = foe(&mut r);
    with(&mut r, |w, s| {
        let me = slot(0);
        s.players[me].combo.path = 0;
        s.players[me].combo.depth = 1;
        let shot = crate::sim::Shot {
            at: s.at(Who::Enemy(0)),
            owner: s.players.id(me),
            friendly: true,
            damage: 1000,
            damage_type: Some(DamageType::Pyro),
            breaks_charge: false,
            smash: None,
            combo: true,
            rune: None,
            chain: false,
            dot: false,
        };
        let mut ev = Vec::new();
        crate::sim::damage(w, s, me, shot, Who::Enemy(0), &mut ev);
    });
    assert_eq!(shown(&r, id), vec![sv("aura", 300, 300)]);
}
#[test]
fn the_aura_row_and_a_leaders_own_aura_keep_their_insertion_order() {
    let mut r = rig(&aura_setup(), 1);
    let list = with(&mut r, |w, s| {
        let source = s.players.id(slot(0));
        let content = [hand(FIRST, source, 300)];
        crate::sim::snapshot::status_views(&[], &content, w, true, (0, 0), (0, 0), (0, 0))
    });
    // The leader's own entry is pushed last and carries no timer: it follows the row.
    assert_eq!(list, vec![sv("aura", 300, 300), sv("aura", 0, 0)]);
}

fn svs(id: &str, remaining: u32, total: u32, stacks: u8) -> StatusView {
    StatusView {
        stacks,
        ..sv(id, remaining, total)
    }
}

/// A content row shows its stacks; a built-in shows none even when its own state holds one.
#[test]
fn a_content_row_shows_its_stacks_and_a_built_in_none() {
    let mut mark = row("mark", 300);
    mark["stack_cap"] = json!(3);
    let s = Setup::new(vec![])
        .status_rows(vec![row("infection", 60), mark])
        .unchecked();
    let mut r = rig(&s, 1);
    let id = foe(&mut r);
    with(&mut r, |_, s| {
        s.enemies[0].statuses.push(StatusState {
            kind: StatusKind::AtkUp,
            source: s.players.id(slot(0)),
            remaining: 90,
            total: 90,
            stacks: 1,
            value_pct: 10,
            dot: None,
        });
    });
    apply(&mut r, Who::Enemy(0), INFECTION);
    let mark_row = INFECTION + 1;
    let mut seen = Vec::new();
    for _ in 0..4 {
        apply(&mut r, Who::Enemy(0), mark_row);
        let list = shown(&r, id);
        seen.push(
            list.iter()
                .find(|v| v.id.as_str() == "mark")
                .unwrap()
                .stacks,
        );
    }
    assert_eq!(seen, [1, 2, 3, 3], "a fourth hit stays at the cap");
    ticks(&mut r, 10);
    apply(&mut r, Who::Enemy(0), mark_row);
    assert_eq!(
        shown(&r, id),
        vec![
            sv("atk_up", 80, 90),
            svs("infection", 50, 60, 1),
            svs("mark", 300, 300, 3),
        ],
        "a refresh keeps the stacks; the built-in shows none"
    );
    let json = serde_json::to_value(&shown(&r, id)[0]).unwrap();
    assert!(json.get("stacks").is_none(), "a built-in has no stacks key");
}
