//! The engine reads each built-in status's stack cap and ticks from its row of the statuses file
//! (the first eight rows; ADR-CONT-1, ADR-SIM-9 point 3): the cap holds the stacks, the row's
//! ticks cap what one application sets, and a run's content decides them. The bundled rows equal
//! the ceilings the code applied before, so no outcome moves.

use super::entity::Who;
use super::runes;
use super::state::{HeldRune, State, StatusKind};
use super::world::World;
use crate::engine::{Engine, Run};
use crate::event::DomainEvent;
use crate::id::EntityId;
use crate::rune::Rune;
use crate::statuses::{BUILTIN_IDS, Statuses};
use crate::version::Versions;

const ATK_UP: usize = 0;
const VULNERABLE: usize = 1;
const SLOW: usize = 2;
const BLEED: usize = 3;
const POISON: usize = 4;
const BURN: usize = 5;
const STUN: usize = 6;
const REPEAT_BLEED: usize = 7;

fn rig() -> (World, State) {
    let e = crate::bench_fixtures::worst_case::warmed_up();
    match e.run() {
        Run::V2 { world, state } => {
            let mut s = state.clone();
            s.enemies[0].statuses = Default::default();
            s.enemies[0].stun_immune = 0;
            (World::clone(world), s)
        }
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn held(s: &State, kind: StatusKind) -> super::state::StatusState {
    *s.enemies[0]
        .statuses
        .iter()
        .find(|st| st.kind == kind)
        .unwrap_or_else(|| panic!("{kind:?} held: {:?}", s.enemies[0].statuses))
}

fn me(s: &State) -> EntityId {
    s.players.id(super::state::PlayerIdx::SOLO)
}

#[test]
fn a_status_holds_the_stacks_its_row_allows() {
    for (kind, row, cap) in [
        (StatusKind::AtkUp, ATK_UP, 2),
        (StatusKind::Vulnerable, VULNERABLE, 3),
        (StatusKind::Slow, SLOW, 4),
    ] {
        let (_, mut s) = rig();
        s.status_rows[row].stack_cap = cap;
        let source = me(&s);
        for _ in 0..6 {
            s.add_status(Who::Enemy(0), kind, source, 10, 60, &mut Vec::new());
        }
        assert_eq!(held(&s, kind).stacks, u16::from(cap), "{kind:?}");
    }
}

#[test]
fn a_status_lasts_no_longer_than_its_row_allows() {
    let (_, mut s) = rig();
    s.status_rows[ATK_UP].ticks = 100;
    let source = me(&s);
    let mut events = Vec::new();
    s.add_status(
        Who::Enemy(0),
        StatusKind::AtkUp,
        source,
        10,
        500,
        &mut events,
    );
    let st = held(&s, StatusKind::AtkUp);
    assert_eq!((st.remaining, st.total), (100, 100));
    assert!(events.iter().any(|e| matches!(
        e,
        DomainEvent::StatusApplied {
            duration_ticks: 100,
            ..
        }
    )));
}

#[test]
fn a_damage_over_time_status_holds_its_row_s_stacks_and_ticks() {
    for (kind, row, rune) in [
        (StatusKind::Bleed, BLEED, Rune::Bleed),
        (StatusKind::Poison, POISON, Rune::Poison),
        (StatusKind::Burn, BURN, Rune::Burn),
    ] {
        let (_, mut s) = rig();
        s.status_rows[row].stack_cap = 3;
        let slot = super::state::PlayerIdx::SOLO;
        s.players[slot].runes = vec![HeldRune {
            rune,
            cooldown_left: 0,
        }];
        for _ in 0..6 {
            runes::apply_dots(&mut s, slot, Who::Enemy(0), &mut Vec::new());
        }
        assert_eq!(held(&s, kind).stacks, 3, "{kind:?} stacks");

        let (_, mut s) = rig();
        s.status_rows[row].ticks = 60;
        s.players[slot].runes = vec![HeldRune {
            rune,
            cooldown_left: 0,
        }];
        runes::apply_dots(&mut s, slot, Who::Enemy(0), &mut Vec::new());
        assert_eq!(held(&s, kind).remaining, 60, "{kind:?} ticks");
    }
    // The smash's bleed goes the same way.
    let (_, mut s) = rig();
    s.status_rows[BLEED].stack_cap = 3;
    for _ in 0..6 {
        runes::apply_smash_bleed(
            &mut s,
            super::state::PlayerIdx::SOLO,
            Who::Enemy(0),
            &mut Vec::new(),
        );
    }
    assert_eq!(held(&s, StatusKind::Bleed).stacks, 3);
}

/// One application of `row`'s repeat bleed by `slot` on enemy 0, planned as the deal plans it.
fn apply(s: &mut State, slot: super::state::PlayerIdx, row: &crate::weapon::RepeatBleed) {
    let plan = runes::RepeatBleedPlan::new(s, slot, row);
    let id = s.id_of(Who::Enemy(0));
    runes::apply_repeat_bleed(s, Who::Enemy(0), id, &plan, &mut Vec::new());
}

#[test]
fn the_repeat_bleed_holds_its_row_s_stacks_and_ticks() {
    let row = crate::weapon::RepeatBleed {
        stacks: 1,
        duration_ticks: 180,
        damage: 10,
        max_stacks: 6,
    };
    let slot = super::state::PlayerIdx::SOLO;
    let (_, mut s) = rig();
    s.status_rows[REPEAT_BLEED].stack_cap = 2;
    for _ in 0..6 {
        apply(&mut s, slot, &row);
    }
    assert_eq!(held(&s, StatusKind::RepeatBleed).stacks, 2);
    let (_, mut s) = rig();
    s.status_rows[REPEAT_BLEED].ticks = 60;
    apply(&mut s, slot, &row);
    assert_eq!(held(&s, StatusKind::RepeatBleed).remaining, 60);
}

#[test]
fn a_stun_lands_no_longer_than_its_row_and_the_elite_share_comes_after() {
    let (w, mut s) = rig();
    s.status_rows[STUN].ticks = 60;
    s.stun.elite_pct = 50;
    let source = me(&s);
    let regular = (0..s.enemies.len())
        .find(|&i| w.defs.agent(s.enemies[i].def).elite.is_none())
        .expect("a regular enemy");
    s.enemies[regular].statuses = Default::default();
    super::stun::apply(
        &w,
        &mut s,
        Who::Enemy(regular),
        source,
        100,
        &mut Vec::new(),
    );
    let stun = s.enemies[regular]
        .statuses
        .iter()
        .find(|st| st.kind == StatusKind::Stun)
        .expect("a stun");
    assert_eq!(stun.remaining, 60);
    let elite = (0..s.enemies.len())
        .find(|&i| w.defs.agent(s.enemies[i].def).elite.is_some())
        .expect("the rig carries an elite, so the clamp-then-share order is always asserted");
    s.enemies[elite].statuses = Default::default();
    s.enemies[elite].stun_immune = 0;
    super::stun::apply(&w, &mut s, Who::Enemy(elite), source, 100, &mut Vec::new());
    let stun = s.enemies[elite]
        .statuses
        .iter()
        .find(|st| st.kind == StatusKind::Stun)
        .expect("an elite's stun");
    assert_eq!(stun.remaining, 30, "the row's 60, then half");
}

#[test]
fn a_run_builds_its_rows_from_its_content() {
    let mut file: serde_json::Value =
        serde_json::from_slice(crate::pack::ContentFiles::bundled_file("statuses")).unwrap();
    file["rows"][0]["stack_cap"] = serde_json::json!(2);
    file["rows"][6]["ticks"] = serde_json::json!(90);
    let table = Statuses::parse(file.to_string().as_bytes(), Versions::CURRENT).unwrap();
    let content = crate::run_content::RunContent::bundled()
        .clone()
        .with_statuses(table.clone());
    let setup = crate::run_setup::RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_hammer".into(),
        seed: 20_261_125,
        ..Default::default()
    };
    let e = Engine::start_party_with(&setup, &content, 1).expect("a run");
    let Run::V2 { state, .. } = e.run() else {
        panic!("the live rules");
    };
    assert_eq!(state.status_rows, table.builtin_rows());
    assert_eq!(state.status_rows[ATK_UP].stack_cap, 2);
    assert_eq!(state.status_rows[STUN].ticks, 90);
}

// ---- Guards, green before and after the engine reads the rows ----

#[test]
fn the_bundled_rows_equal_the_ceilings_the_code_applied() {
    use crate::validate::limits::{MAX_STUN_TICKS, MAX_TICKS};
    let rows = Statuses::bundled().builtin_rows();
    let want = |cap: u32, ticks: u32| (u8::try_from(cap).unwrap(), ticks);
    let got = |i: usize| (rows[i].stack_cap, rows[i].ticks);
    for i in [ATK_UP, VULNERABLE, SLOW] {
        assert_eq!(got(i), want(5, MAX_TICKS), "{}", BUILTIN_IDS[i]);
    }
    for i in [BLEED, POISON, BURN, REPEAT_BLEED] {
        assert_eq!(
            got(i),
            want(
                crate::runes::MAX_DOT_STACKS,
                crate::runes::MAX_DOT_DURATION_TICKS
            ),
            "{}",
            BUILTIN_IDS[i]
        );
    }
    assert_eq!(got(STUN), want(1, MAX_STUN_TICKS));
}

#[test]
fn the_built_in_ids_are_the_status_kinds_in_order() {
    let names: Vec<&str> = StatusKind::ALL.iter().map(|k| k.name()).collect();
    assert_eq!(names, BUILTIN_IDS);
    // The engine reads `status_rows[kind as usize]`: a kind's number is its row.
    for (i, kind) in StatusKind::ALL.iter().enumerate() {
        assert_eq!(*kind as usize, i, "{kind:?}");
    }
    assert_eq!(BUILTIN_IDS[STUN], "stun");
}

#[test]
fn no_caller_of_add_status_passes_more_ticks_than_the_row_holds() {
    use crate::validate::limits::{MAX_STUN_TICKS, MAX_TICKS};
    let callers = [
        MAX_TICKS,
        MAX_STUN_TICKS,
        u32::from(crate::limits::MAX_STAGGERED_TICKS),
        u32::from(crate::limits::MAX_EXPOSED_TICKS),
        crate::expertise::MAX_CULL_VULNERABLE_TICKS,
    ];
    let row = Statuses::bundled().builtin_rows()[VULNERABLE].ticks;
    assert!(
        callers.iter().all(|t| *t <= row),
        "{callers:?} against {row}"
    );
}
