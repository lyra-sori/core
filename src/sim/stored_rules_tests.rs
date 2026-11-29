//! The stored finisher's two rules (ADR-SIM-9 points 4 to 6, ADR-SIM-5, ADR-SIM-3): `counter_lull`,
//! where the release's counter puts a regular enemy to sleep through the pack's sleep row in place
//! of the stun, and `with_full_gauge`, where a release at a full gauge also plays the full-gauge
//! soundwave. A child of `down_tests`, on its rig on the Sword; every number is a test value. The
//! worlds are built without the pack check, so a test of a rule never depends on the guard.

use super::*;
use crate::attack::AttackRef;
use crate::limits::STEP_FLAG_STORED_RELEASE;
use crate::sim::entity::{Applier, Who};
use crate::sim::state::{ContentStatus, StoredStep};
use std::sync::Arc;

const FIRST: u8 = 8;
const LULL: u8 = FIRST;
const DEEP: u8 = FIRST + 1;

fn aab() -> StoredStep {
    StoredStep {
        path: 0b100,
        depth: 3,
        song: 0,
    }
}

fn row(id: &str, breaks: bool) -> Value {
    json!({ "id": id, "targets": ["regular"], "stack_cap": 1, "ticks": 180,
        "control": { "type": "sleep", "breaks_on_hit": breaks } })
}

/// The test table: the lull (`breaks_on_hit`) and a deep sleep.
fn table() -> Vec<Value> {
    vec![row("lull", true), row("deep", false)]
}

fn kind(lull: bool, full_gauge: bool) -> Value {
    let mut k = json!({ "type": "stored_finisher", "step": ["main", "main", "smash"], "slots": 2 });
    if lull {
        k["counter_lull"] = json!(true);
    }
    if full_gauge {
        k["with_full_gauge"] = json!(true);
    }
    k
}

/// A world with the stored kind, the lull rows and a 40-tick counter stun.
fn setup(lull: bool) -> Setup {
    Setup::new(vec![kind(lull, false)])
        .smash_effect(Value::Null)
        .status_rows(table())
        .rule("counter_stun_ticks", json!(40))
        .unchecked()
}

/// A run of `who` in a counterable wind-up that outlasts the test.
fn arm(r: &mut Rig, who: Who) {
    let attack: AttackRef = serde_json::from_value(json!({ "inline": [
        { "kind": "wind_up", "ticks": 600, "counterable": true },
        { "kind": "active", "ticks": 1 },
        { "kind": "recovery", "ticks": 2 }] }))
    .unwrap();
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let w = Arc::make_mut(world);
    w.compile_attack(&attack, None).expect("compiles");
    w.has_counter = true;
    let owner = state.id_of(who);
    state.runs.retain(|run| run.owner != owner);
    let mut ev = Vec::new();
    let target = Who::Player(ME);
    assert!(crate::sim::attacks::start(
        w, state, who, 0, target, &attack, 100, &mut ev
    ));
}

fn countered(e: &DomainEvent) -> bool {
    matches!(e, DomainEvent::Countered { .. })
}

impl Rig {
    fn count_of(&self, f: fn(&DomainEvent) -> bool) -> usize {
        self.log.iter().filter(|(_, e)| f(e)).count()
    }

    /// Releases the stored `AAB` with a lone B and ticks until the counter has happened.
    fn release_until_countered(&mut self) {
        self.release_start();
        self.until_countered();
    }

    fn release_start(&mut self) {
        st(&mut self.e).players[ME].stored.clear();
        st(&mut self.e).players[ME].stored.push(aab());
        self.reset_combo();
        self.idle(1);
        self.tick(press(true));
    }

    fn until_countered(&mut self) {
        for _ in 0..120 {
            if self.count_of(countered) > 0 {
                return;
            }
            self.tick(Input::default());
        }
        panic!("no counter");
    }

    fn slots(&mut self, i: usize) -> Vec<ContentStatus> {
        st(&mut self.e).enemies[i]
            .statuses
            .content
            .iter()
            .copied()
            .collect()
    }

    fn hard_controls(&mut self, i: usize) -> u8 {
        st(&mut self.e).enemies[i].control.hard_controls
    }

    fn asleep(&mut self, i: usize) -> bool {
        match self.e.run_mut() {
            Run::V2 { world, state } => crate::sim::stun::asleep(world, &state.enemies[i]),
            Run::V1 { .. } => panic!("the live rules"),
        }
    }

    /// The enemy's `Stun` statuses' ticks.
    fn stuns(&mut self, i: usize) -> Vec<u32> {
        use crate::sim::state::StatusKind;
        st(&mut self.e).enemies[i]
            .statuses
            .iter()
            .filter(|x| x.kind == StatusKind::Stun)
            .map(|x| x.remaining)
            .collect()
    }

    fn runs_of(&mut self, who: Who) -> usize {
        let s = st(&mut self.e);
        let owner = s.id_of(who);
        s.runs.iter().filter(|run| run.owner == owner).count()
    }

    fn put_row(&mut self, i: usize, row: u8) {
        let Run::V2 { world, state } = self.e.run_mut() else {
            panic!("the live rules");
        };
        let source = state.players.id(ME);
        let mut ev = Vec::new();
        let got = state.apply_content_row(
            world,
            Who::Enemy(i),
            row,
            1,
            Applier { source, power: 1 },
            &mut ev,
        );
        assert_eq!(got, crate::sim::entity::Applied::Put);
    }
}

fn countered_rig(setup: &Setup) -> Rig {
    let mut r = rig(setup, 1);
    r.idle(60);
    arm(&mut r, Who::Enemy(0));
    r
}

// ---- counter_lull ----

/// L1: the release's counter puts the regular enemy to sleep, in place of the stun.
#[test]
fn a_release_counter_puts_a_regular_enemy_to_sleep() {
    let mut r = countered_rig(&setup(true));
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert!(r.asleep(0));
    let slots = r.slots(0);
    assert_eq!(slots.len(), 1);
    assert_eq!(
        (slots[0].row, slots[0].ticks_left, slots[0].total),
        (LULL, 180, 180)
    );
    assert_eq!(r.stuns(0), Vec::<u32>::new());
    assert_eq!(r.hard_controls(0), 1);
    assert_eq!(r.runs_of(Who::Enemy(0)), 0);
    r.idle(10);
    assert_eq!(r.slots(0)[0].ticks_left, 170);
}

/// L2: without the kind's flag the same counter stuns for 40 ticks.
#[test]
fn without_the_flag_the_release_counter_stuns() {
    let mut r = countered_rig(&setup(false));
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert!(!r.asleep(0));
    assert_eq!(r.stuns(0), vec![40]);
    assert_eq!(r.hard_controls(0), 1);
}

/// L3: a typed `AAB` smash (no bit 8) counters as before, with the kind named.
#[test]
fn a_typed_smash_counter_still_stuns() {
    let mut r = rig(&setup(true), 1);
    r.idle(60);
    // The two normal hits would flinch the enemy and cancel its run: the run starts after them.
    r.walk("AA", 0);
    arm(&mut r, Who::Enemy(0));
    r.walk("B", 0);
    for _ in 0..120 {
        if r.count_of(countered) > 0 {
            break;
        }
        r.tick(Input::default());
    }
    assert_eq!(r.count_of(countered), 1);
    assert_eq!(
        r.flags.last().copied().unwrap() & STEP_FLAG_STORED_RELEASE,
        0
    );
    assert!(!r.asleep(0));
    assert_eq!(r.stuns(0), vec![40]);
}

/// L4: an elite takes the stun's share and no lull; the boss takes neither, as without the kind.
#[test]
fn an_elite_keeps_its_stun_share_and_the_boss_takes_no_sleep() {
    let mut r = rig(&setup(true), 1);
    make_elite(&mut r, 0);
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let def = state.enemies[0].def;
        Arc::make_mut(world).defs.agent_mut(def).elite = Some(crate::behaviour::Elite {
            range: Fx::px(100),
            boss_call: Default::default(),
            aura: None,
            escort: None,
            mimic: None,
        });
    }
    r.idle(60);
    arm(&mut r, Who::Enemy(0));
    let pct = st(&mut r.e).stun.elite_pct;
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert!(!r.asleep(0));
    assert!(r.slots(0).is_empty());
    assert_eq!(r.stuns(0), vec![40 * pct / 100]);

    let mut b = boss_rig(&setup(true), REACH, 0, 0, 0);
    b.idle(60);
    arm(&mut b, Who::Boss);
    b.release_until_countered();
    assert_eq!(b.count_of(countered), 1);
    let boss = st(&mut b.e).boss.as_ref().expect("a boss");
    assert!(boss.statuses.content.is_empty());
    assert!(
        boss.statuses
            .iter()
            .all(|x| x.kind != crate::sim::state::StatusKind::Stun)
    );
}

/// L5: a lull the row engine refuses leaves the enemy as it is: no stun in its place.
#[test]
fn a_refused_lull_leaves_the_enemy_alone() {
    // Already stunned.
    let mut r = rig(&setup(true), 1);
    r.idle(60);
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let source = state.players.id(ME);
        state.enemies[0].stun_immune = 0;
        crate::sim::stun::apply(world, state, Who::Enemy(0), source, 600, &mut Vec::new());
    }
    arm(&mut r, Who::Enemy(0));
    let before = r.stuns(0);
    assert_eq!(before.len(), 1);
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert_eq!(r.stuns(0).len(), 1);
    assert!(r.slots(0).is_empty());
    assert_eq!(r.hard_controls(0), 1);
    assert_eq!(r.runs_of(Who::Enemy(0)), 0);

    // Immune.
    let mut r = countered_rig(&setup(true));
    st(&mut r.e).enemies[0].stun_immune = 100_000;
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert_eq!(r.stuns(0), Vec::<u32>::new());
    assert!(r.slots(0).is_empty());
    assert_eq!(r.hard_controls(0), 0);
    assert_eq!(r.runs_of(Who::Enemy(0)), 0);

    // Already in a sleep the hit does not break.
    let mut r = rig(&setup(true), 1);
    r.idle(60);
    r.put_row(0, DEEP);
    arm(&mut r, Who::Enemy(0));
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    let slots = r.slots(0);
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0].row, DEEP);
    assert_eq!(r.stuns(0), Vec::<u32>::new());
    assert_eq!(r.hard_controls(0), 1);
    assert_eq!(r.runs_of(Who::Enemy(0)), 0);
}

/// L6: a taken counter bonus beside the release: the lull lands and its 45-tick stun does not.
#[test]
fn a_taken_counter_bonus_stun_is_skipped_after_the_lull() {
    let bonus = crate::sim::counter_tests::counter_kind(json!([
        { "type": "stun_ticks", "ticks": 45 }
    ]));
    let s = Setup::new(vec![kind(true, false), bonus])
        .smash_effect(Value::Null)
        .status_rows(table())
        .rule("counter_stun_ticks", json!(40))
        .unchecked();
    let mut r = countered_rig(&s);
    r.release_start();
    st(&mut r.e).players[ME].combat.counter_bonus_step = 1;
    r.until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert!(r.asleep(0));
    assert_eq!(r.stuns(0), Vec::<u32>::new());
    assert_eq!(r.hard_controls(0), 1);
}

/// L7: a base smash that lulls does so first; the counter's lull is refused: one sleep, no stun.
#[test]
fn a_smash_that_lulls_leaves_the_counter_nothing_to_add() {
    let s = setup(true).smash_effect(json!({ "type": "apply_row", "row": "lull", "stacks": 1 }));
    let mut r = countered_rig(&s);
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert_eq!(r.slots(0).len(), 1);
    assert_eq!(r.slots(0)[0].row, LULL);
    assert_eq!(r.hard_controls(0), 1);
    assert_eq!(
        r.count_of(
            |e| matches!(e, DomainEvent::StatusApplied { status, .. } if status.as_str() == "lull")
        ),
        1
    );
    assert_eq!(r.stuns(0), Vec::<u32>::new());
}

/// L8: a world naming the kind with no sleep row stuns as without it (the pack check refuses
/// such a pack; this pins the rule's own fail-closed read).
#[test]
fn with_no_sleep_row_the_counter_stuns() {
    let s = setup(true).status_rows(Vec::new());
    let mut r = countered_rig(&s);
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert!(!r.asleep(0));
    assert_eq!(r.stuns(0), vec![40]);
    assert_eq!(r.hard_controls(0), 1);
}

/// The lull row is the first content row whose `control` is some; none when no row has one.
#[test]
fn the_sleep_row_is_the_first_row_with_a_control() {
    let plain = json!({ "id": "plain", "targets": ["regular"], "stack_cap": 1, "ticks": 100 });
    let rows = |rows: Vec<Value>| {
        let mut r = rig(&setup(true).status_rows(rows), 1);
        match r.e.run_mut() {
            Run::V2 { world, .. } => world.status_table.sleep_row(),
            Run::V1 { .. } => panic!("the live rules"),
        }
    };
    assert_eq!(
        rows(vec![plain.clone(), row("lull", true), row("deep", false)]),
        Some(FIRST + 1)
    );
    assert_eq!(rows(table()), Some(FIRST));
    assert_eq!(rows(vec![plain]), None);
    assert_eq!(rows(Vec::new()), None);
}
