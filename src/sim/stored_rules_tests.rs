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

/// the release's counter puts the regular enemy to sleep, in place of the stun.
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

/// without the kind's flag the same counter stuns for 40 ticks.
#[test]
fn without_the_flag_the_release_counter_stuns() {
    let mut r = countered_rig(&setup(false));
    r.release_until_countered();
    assert_eq!(r.count_of(countered), 1);
    assert!(!r.asleep(0));
    assert_eq!(r.stuns(0), vec![40]);
    assert_eq!(r.hard_controls(0), 1);
}

/// a typed `AAB` smash (no bit 8) counters as before, with the kind named.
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

/// an elite takes the stun's share and no lull; the boss takes neither, as without the kind.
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

/// a lull the row engine refuses leaves the enemy as it is: no stun in its place.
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

/// a taken counter bonus beside the release: the lull lands and its 45-tick stun does not.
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

/// a base smash that lulls does so first; the counter's lull is refused: one sleep, no stun.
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

/// a world naming the kind with no sleep row stuns as without it (the pack check refuses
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

// ---- with_full_gauge ----

use super::recorder_kinds_tests::fed_gauge;
use crate::event::Press;
use crate::sim::player::FULL_GAUGE_SLOT;
use crate::sim::state::ComboState;
use crate::sim::state::OrbState;

/// The tree's `AAB` and the full-gauge attack run the same three phases (1 wind-up, 2 active,
/// 6 recovery) so their first hits land on one tick; the stored one deals 100, the wave 9000.
fn aab_attack() -> Value {
    json!({ "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "damage": 100,
          "hit_box": { "type": "circle", "radius": 12000, "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 6 }] })
}

fn fg_setup(flag: bool) -> Setup {
    Setup::new(vec![fed_gauge(), kind(false, flag)])
        .smash_effect(Value::Null)
        .attack("AAB", aab_attack())
        .unchecked()
}

fn gauge_spent(e: &DomainEvent) -> bool {
    matches!(e, DomainEvent::GaugeSpent { .. })
}

fn combo_reset(e: &DomainEvent) -> bool {
    matches!(e, DomainEvent::ComboReset)
}

fn stored_smash(e: &DomainEvent) -> bool {
    matches!(
        e,
        DomainEvent::ComboStep {
            press: Press::Smash,
            depth: 3
        }
    )
}

impl Rig {
    /// A rig with the stored `AAB` and a full gauge, one idle tick before the press.
    fn full_release_rig(setup: &Setup) -> Rig {
        let mut r = rig(setup, 1);
        r.idle(60);
        r.rules_give(1);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        r.idle(1);
        r
    }

    fn rules_give(&mut self, n: usize) {
        let stored = &mut st(&mut self.e).players[ME].stored;
        stored.clear();
        for _ in 0..n {
            stored.push(aab());
        }
    }

    fn rules_stored(&mut self) -> usize {
        st(&mut self.e).players[ME].stored.len()
    }

    fn rules_flags(&mut self) -> u16 {
        st(&mut self.e).players[ME].combat.step_flags
    }

    /// `(slot, attack)` of the lead's runs, in the order they run.
    fn rules_runs(&mut self, i: u8) -> Vec<(u8, crate::sim::world::AttackIndex)> {
        let s = st(&mut self.e);
        let id = s.players.id(slot(i));
        s.runs
            .iter()
            .filter(|x| x.owner == id)
            .map(|x| (x.slot, x.attack))
            .collect()
    }

    /// The full-gauge attack's index and the tree's `AAB` step attack's.
    fn rules_indexes(
        &mut self,
    ) -> (
        crate::sim::world::AttackIndex,
        crate::sim::world::AttackIndex,
    ) {
        let Run::V2 { world, state } = self.e.run_mut() else {
            panic!("the live rules");
        };
        let Some(crate::expertise::Gauge {
            spend: crate::expertise::GaugeSpend::FullSmash { attack },
            ..
        }) = world.gauge_of(state, ME)
        else {
            panic!("a gauge");
        };
        let full = world.attack_index(attack, None);
        let main = world.weapon_of(state, ME).expect("the weapon");
        let probe = ComboState {
            path: 0b100,
            depth: 3,
            ..ComboState::default()
        };
        let step = crate::sim::player::step_at(main, &probe).expect("AAB");
        (full, world.attack_index(&step.attack, None))
    }

    /// `(tick, damage)` of every hit from log entry `from` on.
    fn rules_hits(&self, from: usize) -> Vec<(u32, u32)> {
        self.log[from..]
            .iter()
            .filter_map(|(t, e)| match e {
                DomainEvent::Hit {
                    damage,
                    repeat: false,
                    ..
                } => Some((*t, *damage)),
                _ => None,
            })
            .collect()
    }
}

/// Every event and the state hash after every tick of a release script.
fn script(setup: &Setup, gauge: u32) -> (Vec<DomainEvent>, Vec<u64>) {
    let mut r = rig(setup, 1);
    r.idle(60);
    r.rules_give(1);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.weapon_gauge = gauge;
    r.idle(1);
    let mut hashes = Vec::new();
    r.tick(press(true));
    hashes.push(r.e.state_hash());
    for _ in 0..40 {
        r.tick(Input::default());
        hashes.push(r.e.state_hash());
    }
    (r.log.iter().map(|(_, e)| e.clone()).collect(), hashes)
}

/// without the flag a lone B at a full gauge plays the full-gauge attack and keeps the slot;
/// with the flag and a gauge that is not full it releases exactly as without it.
#[test]
fn without_the_flag_a_full_gauge_keeps_the_slot() {
    let mut r = Rig::full_release_rig(&fg_setup(false));
    let from = r.log.len();
    r.tick(press(true));
    assert_eq!(
        r.log[from..].iter().filter(|(_, e)| gauge_spent(e)).count(),
        1
    );
    assert_eq!(
        r.log[from..]
            .iter()
            .filter(|(_, e)| stored_smash(e))
            .count(),
        0
    );
    assert_eq!(r.rules_flags() & STEP_FLAG_STORED_RELEASE, 0);
    assert_eq!(r.rules_stored(), 1);
    let (full, _) = r.rules_indexes();
    assert_eq!(r.rules_runs(0), vec![(0, full)]);
    assert_eq!(script(&fg_setup(true), 0), script(&fg_setup(false), 0));
}

/// the joined release: the stored smash's step, the spend, `stored` emptied, bit 8, and two
/// runs, the soundwave in the side slot first, the stored smash in the combo slot second.
#[test]
fn a_full_gauge_release_plays_the_soundwave_and_the_stored_smash() {
    let mut r = Rig::full_release_rig(&fg_setup(true));
    let from = r.log.len();
    r.tick(press(true));
    let log: Vec<&DomainEvent> = r.log[from..].iter().map(|(_, e)| e).collect();
    let step = log.iter().position(|e| stored_smash(e)).expect("the step");
    let spent = log.iter().position(|e| gauge_spent(e)).expect("the spend");
    assert_eq!(log.iter().filter(|e| stored_smash(e)).count(), 1);
    assert_eq!(log.iter().filter(|e| gauge_spent(e)).count(), 1);
    assert!(step < spent);
    assert_eq!(r.steps.last(), Some(&(Press::Smash, 3)));
    let mains = log
        .iter()
        .filter(|e| {
            matches!(
                e,
                DomainEvent::ComboStep {
                    press: Press::Main,
                    ..
                }
            )
        })
        .count();
    assert_eq!(mains, 0, "the release is no normal step");
    assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 0);
    assert_eq!(r.rules_stored(), 0);
    assert_eq!(
        r.rules_flags() & STEP_FLAG_STORED_RELEASE,
        STEP_FLAG_STORED_RELEASE
    );
    let (full, stored) = r.rules_indexes();
    assert_eq!(r.rules_runs(0), vec![(FULL_GAUGE_SLOT, full), (0, stored)]);
    assert!(st(&mut r.e).players[ME].combo.running);
}

/// the predicates keep their two meanings.
#[test]
fn the_soundwave_is_the_full_gauge_attack_and_no_combo_swing() {
    let mut r = Rig::full_release_rig(&fg_setup(true));
    r.tick(press(true));
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let (wave, stored) = (state.runs[0].clone(), state.runs[1].clone());
    assert_eq!((wave.slot, stored.slot), (FULL_GAUGE_SLOT, 0));
    assert!(!crate::sim::attacks::is_combo(state, &wave));
    assert!(crate::sim::attacks::is_combo(state, &stored));
    let full = |s: &State, run| crate::sim::hit_boxes::is_full_gauge_run(world, s, ME, run);
    assert!(full(state, &wave));
    assert!(!full(state, &stored));
    // A plain full-gauge B's run, in the combo slot, still is.
    let mut p = Rig::full_release_rig(&fg_setup(false));
    p.tick(press(true));
    let Run::V2 { world, state } = p.e.run_mut() else {
        panic!("the live rules");
    };
    let run = state.runs[0].clone();
    assert_eq!(run.slot, 0);
    assert!(crate::sim::hit_boxes::is_full_gauge_run(
        world, state, ME, &run
    ));
}

/// the hits come soundwave first; the wave's damage is a plain full-gauge B's, uncounted by
/// presses unless the weapon names a factor, when it takes the release's two counted presses.
#[test]
fn the_soundwave_hits_first_and_takes_the_counted_presses() {
    let hits = |setup: &Setup| {
        let mut r = Rig::full_release_rig(setup);
        let from = r.log.len();
        r.tick(press(true));
        r.idle(12);
        r.rules_hits(from)
    };
    let plain = {
        let mut r = Rig::full_release_rig(&fg_setup(false));
        let from = r.log.len();
        r.tick(press(true));
        r.idle(12);
        r.rules_hits(from)
    };
    assert_eq!(plain.len(), 1);
    let joined = hits(&fg_setup(true));
    assert_eq!(joined.len(), 2);
    assert_eq!(joined[0].0, joined[1].0, "one tick");
    assert_eq!(joined[0].1, plain[0].1, "the wave: a plain full-gauge B's");
    // The stored smash deals what the typed AAB's last step deals.
    let typed = Setup::new(vec![kind(false, false)])
        .smash_effect(Value::Null)
        .attack("AAB", aab_attack())
        .unchecked();
    let mut t = rig(&typed, 1);
    t.idle(60);
    t.walk("AA", 0);
    let from = t
        .log
        .iter()
        .position(|(_, e)| stored_smash(e))
        .unwrap_or(t.log.len());
    t.walk("B", 20);
    let typed_b = t.rules_hits(from).last().copied().expect("typed B hit");
    assert_eq!(joined[1].1, typed_b.1, "the stored smash: the typed AAB's");
    // With a press factor the wave is strictly larger, the stored smash is as counted.
    let mut counted = fg_setup(true);
    counted.factor = Some(10);
    let c = hits(&counted);
    assert!(c[0].1 > joined[0].1);
    assert_eq!(c[0].1, joined[0].1 + joined[0].1 * 2 * 10 / 100);
}

fn trigger_kind() -> Value {
    json!({ "type": "giant_trigger", "ticks": 300, "start": "full_gauge",
        "effects": [{ "type": "range_pct", "pct": 100 }] })
}

fn beat_kind() -> Value {
    json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4,
        "snap_ticks": 6, "on_beat_pct": 20, "effects": [] })
}

fn accent_kind() -> Value {
    json!({ "type": "accent", "every": 4, "counts": "on_beat", "range_pct": 0,
        "stagger_pct": 100, "effects": [] })
}

/// one step, one stamp: the beat counts the joined release once.
#[test]
fn the_joined_release_is_one_step_for_the_beat() {
    let setup = Setup::new(vec![
        fed_gauge(),
        kind(false, true),
        beat_kind(),
        accent_kind(),
    ])
    .smash_effect(Value::Null)
    .unchecked();
    let mut r = rig(&setup, 1);
    r.idle(200);
    r.rules_give(1);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    let next = st(&mut r.e).tick + 1;
    st(&mut r.e).players[ME].combat.beat_anchor = (next + 30 * 4 - 24) % 30;
    let count = st(&mut r.e).players[ME].combat.accent_count;
    r.tick(press(true));
    for _ in 0..12 {
        if r.rules_stored() == 0 {
            break;
        }
        r.tick(Input::default());
    }
    assert_eq!(r.rules_stored(), 0);
    let on_beat = crate::limits::STEP_FLAG_ON_BEAT;
    assert_eq!(
        r.rules_flags() & (on_beat | STEP_FLAG_STORED_RELEASE),
        on_beat | STEP_FLAG_STORED_RELEASE
    );
    assert_eq!(st(&mut r.e).players[ME].combat.accent_count, count + 1);
}

/// the trigger the spend starts goes to the stored smash, not the soundwave that struck
/// before it: it starts once, and only the stored run is wider.
#[test]
fn the_trigger_the_spend_starts_widens_the_stored_smash_only() {
    let setup = Setup::new(vec![fed_gauge(), kind(false, true), trigger_kind()])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = Rig::full_release_rig(&setup);
    let from = r.log.len();
    r.tick(press(true));
    let started = r.log[from..]
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::TriggerStarted { ticks: 300, .. }))
        .count();
    assert_eq!(started, 1);
    let s = st(&mut r.e);
    let id = s.players.id(ME);
    let widths: Vec<(u8, u32)> = s
        .runs
        .iter()
        .filter(|x| x.owner == id)
        .map(|x| (x.slot, x.width_pct))
        .collect();
    assert_eq!(widths.len(), 2);
    assert_eq!(widths[0].0, FULL_GAUGE_SLOT);
    assert_eq!(
        widths[1].1,
        widths[0].1 + 100,
        "the range is the stored smash's alone"
    );
}

/// The tick the combo resets, and the last tick a combo-slot run of the player's was alive.
fn reset_and_last_run(setup: &Setup) -> (u32, u32) {
    let mut r = Rig::full_release_rig(setup);
    let from = r.log.len();
    r.tick(press(true));
    let mut last = r.ticks;
    for _ in 0..500 {
        r.tick(Input::default());
        if r.rules_runs(0).iter().any(|x| x.0 == 0) {
            last = r.ticks;
        }
    }
    let resets: Vec<u32> = r.log[from..]
        .iter()
        .filter(|(_, e)| combo_reset(e))
        .map(|(t, _)| *t)
        .collect();
    assert_eq!(resets.len(), 1);
    (resets[0], last)
}

/// A world whose soundwave recovers for `ticks` ticks, so it outlasts the stored smash.
fn slow_wave(ticks: u32) -> Setup {
    let mut g = fed_gauge();
    g["spend"]["attack"]["inline"][2]["ticks"] = json!(ticks);
    Setup::new(vec![g, kind(false, true)])
        .smash_effect(Value::Null)
        .attack("AAB", aab_attack())
        .unchecked()
}

/// the combo ends once, the tick after the later of the two runs ends.
#[test]
fn the_combo_ends_with_the_stored_smash() {
    for setup in [fg_setup(true), slow_wave(300)] {
        let (reset, last) = reset_and_last_run(&setup);
        assert_eq!(reset, last + 1);
    }
    // The soundwave is the later run in the second world.
    let mut r = Rig::full_release_rig(&slow_wave(300));
    r.tick(press(true));
    r.idle(60);
    let (full, _) = r.rules_indexes();
    assert_eq!(r.rules_runs(0), vec![(FULL_GAUGE_SLOT, full)]);
    assert_eq!(st(&mut r.e).players[ME].combo.window_left, 0);
}

/// an evade during the soundwave ends both runs; a down ends both and leaves a teammate's.
#[test]
fn an_evade_or_a_down_ends_the_whole_release() {
    let mut r = Rig::full_release_rig(&fg_setup(true));
    r.tick(press(true));
    assert_eq!(r.rules_runs(0).len(), 2);
    r.tick(Input {
        evade: true,
        ..Input::default()
    });
    r.idle(1);
    assert_eq!(r.rules_runs(0), vec![]);

    let mut p = rig_party(&fg_setup(true), 1, 2);
    p.idle(60);
    for i in 0..2 {
        let me = &mut st(&mut p.e).players[slot(i)];
        me.stored.clear();
        me.stored.push(aab());
        me.combat.weapon_gauge = 100;
    }
    p.tick_who(&[0, 1], press(true));
    assert_eq!(p.rules_runs(0).len(), 2);
    assert_eq!(p.rules_runs(1).len(), 2);
    if let Run::V2 { world, state } = p.e.run_mut() {
        crate::sim::player::stand_down(world, state, slot(0), &mut Vec::new());
    }
    p.tick_who(&[0, 1], Input::default());
    p.tick_who(&[0, 1], Input::default());
    assert_eq!(p.rules_runs(0), vec![]);
    let kept = p.rules_runs(1);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].0, FULL_GAUGE_SLOT);
    p.idle(10);
    assert_eq!(p.rules_runs(0), vec![]);
}

/// A run in `slot` of the lead's that outlasts the test.
fn occupy(r: &mut Rig, slot: u8) {
    let attack: AttackRef =
        serde_json::from_value(json!({ "inline": [{ "kind": "wind_up", "ticks": 600 }] })).unwrap();
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let w = Arc::make_mut(world);
    w.compile_attack(&attack, None).expect("compiles");
    let facing = state.players[ME].facing;
    let strike = crate::sim::attacks::Strike {
        bonus_pct: 0,
        speed_pct: 0,
        range_pct: 0,
        smash: None,
        damage_pct: None,
    };
    assert!(crate::sim::attacks::start_player(
        w,
        state,
        ME,
        slot,
        facing,
        &attack,
        1,
        strike,
        &mut Vec::new()
    ));
}

/// a busy side slot refuses the joined release as today; two held slots each play joined.
#[test]
fn a_busy_side_slot_refuses_and_two_slots_release_twice() {
    let mut r = rig(&fg_setup(true), 1);
    r.idle(60);
    r.rules_give(1);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    occupy(&mut r, FULL_GAUGE_SLOT);
    r.idle(1);
    let from = r.log.len();
    r.tick(press(true));
    assert_eq!(
        r.log[from..].iter().filter(|(_, e)| gauge_spent(e)).count(),
        1
    );
    assert_eq!(
        r.log[from..]
            .iter()
            .filter(|(_, e)| stored_smash(e))
            .count(),
        0
    );
    assert_eq!(r.rules_stored(), 1);
    assert_eq!(r.rules_flags() & STEP_FLAG_STORED_RELEASE, 0);
    let (full, _) = r.rules_indexes();
    let runs = r.rules_runs(0);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[1], (0, full));

    let mut r = rig(&fg_setup(true), 1);
    r.idle(60);
    r.rules_give(2);
    for n in 1..=2 {
        r.reset_combo();
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        r.idle(1);
        r.tick(press(true));
        assert_eq!(r.rules_stored(), 2 - n);
        assert_eq!(r.rules_runs(0).len(), 2, "release {n}");
        assert_eq!(r.log.iter().filter(|(_, e)| stored_smash(e)).count(), n);
        assert_eq!(r.log.iter().filter(|(_, e)| gauge_spent(e)).count(), n);
    }
}

/// the soundwave breaks the orbs around the player at its first active tick, as the plain
/// full-gauge attack does.
#[test]
fn the_soundwave_clears_the_orbs() {
    let orb = |at: crate::fixed::Point| OrbState {
        at,
        vx: Fx(0),
        vy: Fx(0),
        dir: crate::sim::state::Dir::DOWN,
        style: 0,
        owner: EntityId(5000),
        damage: 0,
        damage_type: None,
        breaks_charge: false,
        smash: None,
        combo: false,
        hook: None,
        breakable: true,
        life: 600,
        stop: Some(0),
        link: None,
        program: crate::sim::ProgramIndex(0),
    };
    let broken = |flag: bool| {
        let setup = fg_setup(flag).rule("orb_clear_radius", json!(100 * 256));
        let mut r = Rig::full_release_rig(&setup);
        let me = st(&mut r.e).players[ME].at;
        let near = crate::fixed::Point {
            x: Fx(me.x.0 + Fx::px(50).0),
            y: me.y,
        };
        let far = crate::fixed::Point {
            x: Fx(me.x.0 + Fx::px(150).0),
            y: me.y,
        };
        st(&mut r.e).orbs.push(orb(near));
        st(&mut r.e).orbs.push(orb(far));
        let from = r.log.len();
        r.tick(press(true));
        let wave = r.rules_runs(0).iter().any(|x| x.0 == FULL_GAUGE_SLOT);
        assert_eq!(
            wave, flag,
            "the soundwave runs in the side slot only when joined"
        );
        r.idle(5);
        let n = r.log[from..]
            .iter()
            .filter(|(_, e)| matches!(e, DomainEvent::OrbBroken { .. }))
            .count();
        (n, st(&mut r.e).orbs.len())
    };
    assert_eq!(broken(false), (1, 1));
    assert_eq!(broken(true), (1, 1));
}

/// with a lull row and a mark row, an enemy both runs hit ends asleep once, and the mark is
/// detonated by the stored smash alone.
#[test]
fn the_stored_smash_alone_lulls_and_detonates() {
    let mut mark = json!({ "id": "mark", "targets": ["regular"], "stack_cap": 3, "ticks": 300 });
    mark["detonate"] = json!({ "by": "smash_hit", "pct_per_stack": 20, "boss_pct": 1 });
    let rows = vec![mark, row("lull", true)];
    let apply = json!({ "type": "apply_row", "row": "lull", "stacks": 1 });
    let play = |marked: bool| {
        let mark_cap = json!({ "type": "mark_cap", "cap": 5, "effects": [] });
        let s = Setup::new(vec![fed_gauge(), kind(false, true), mark_cap])
            .attack("AAB", aab_attack())
            .status_rows(rows.clone())
            .smash_effect(apply.clone())
            .unchecked();
        let mut r = Rig::full_release_rig(&s);
        if marked {
            r.put_row(0, FIRST);
        }
        let from = r.log.len();
        r.tick(press(true));
        r.idle(6);
        let hits = r.rules_hits(from);
        let slots: Vec<(u8, u32, u32)> = r
            .slots(0)
            .iter()
            .map(|c| (c.row, c.total, c.stacks.into()))
            .collect();
        (hits, slots, r.hard_controls(0), r.asleep(0))
    };
    let (plain, _, _, _) = play(false);
    let (hits, slots, hard, asleep) = play(true);
    // The wave's hit, the stored smash's hit, then one detonation of one stack (20% of 100).
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[..2], plain[..]);
    assert_eq!(hits[2], (hits[1].0, 20));
    assert_eq!(slots, vec![(FIRST + 1, 180, 1)]);
    assert_eq!(hard, 1);
    assert!(asleep);
}

/// the stored step of a joined release is a real step: the style's knockdown stamp runs for
/// it, which the plain full-gauge attack never gets.
#[test]
fn a_joined_release_stamps_its_knockdown_step() {
    let knock = knock(json!([["main", "main", "smash"]]), None, None);
    let setup = |flag| {
        Setup::new(vec![fed_gauge(), kind(false, flag), knock.clone()])
            .smash_effect(Value::Null)
            .unchecked()
    };
    let mut r = Rig::full_release_rig(&setup(true));
    r.tick(press(true));
    assert_eq!(
        r.rules_flags() & crate::limits::STEP_FLAG_KNOCKDOWN,
        crate::limits::STEP_FLAG_KNOCKDOWN
    );
    let mut p = Rig::full_release_rig(&setup(false));
    p.tick(press(true));
    assert_eq!(p.rules_flags() & crate::limits::STEP_FLAG_KNOCKDOWN, 0);
}

// ---- Dormancy ----

type Trace = Vec<(Vec<DomainEvent>, u64)>;

fn traced(r: &mut Rig, input: Input, trace: &mut Trace) {
    let from = r.log.len();
    r.tick(input);
    trace.push((
        r.log[from..].iter().map(|(_, e)| e.clone()).collect(),
        r.e.state_hash(),
    ));
}

/// The presses of `presses` by hand, each one tick of input after a tick with the button up and
/// the next waiting for the combo to take the step, as `Rig::walk` does, with every tick traced.
fn typed(r: &mut Rig, presses: &str, trace: &mut Trace) {
    let base = usize::from(r.depth());
    for (i, p) in presses.chars().enumerate() {
        traced(r, Input::default(), trace);
        traced(r, press(p == 'B'), trace);
        let mut waited = 0;
        while usize::from(r.depth()) < base + i + 1 {
            traced(r, Input::default(), trace);
            waited += 1;
            assert!(waited < 300, "the press {p} at {i} is never taken");
        }
    }
}

/// A gauge that never fills within a script, but is the gauge the joined release needs.
fn slow_gauge_kind() -> Value {
    let mut g = fed_gauge();
    g["per_step"] = json!(1);
    g
}

/// Stores `AAB` by hand, then releases it with a lone B, once per entry of `releases`; an entry
/// sets the weapon gauge just before the press. Returns the trace of every tick (the events it
/// reported and the state hash after it), the tick the last release was pressed on, and whether
/// a run of the side slot was ever seen.
fn play_releases(setup: &Setup, releases: &[Option<u32>]) -> (Trace, usize, bool) {
    let mut r = rig(setup, 1);
    let mut trace = Trace::new();
    for _ in 0..60 {
        traced(&mut r, Input::default(), &mut trace);
    }
    let (mut pressed, mut joined) = (0, false);
    for gauge in releases {
        typed(&mut r, "AAB", &mut trace);
        for _ in 0..600 {
            if r.depth() == 0 {
                break;
            }
            traced(&mut r, Input::default(), &mut trace);
        }
        if let Some(g) = gauge {
            st(&mut r.e).players[ME].combat.weapon_gauge = *g;
        }
        traced(&mut r, Input::default(), &mut trace);
        pressed = trace.len();
        traced(&mut r, press(true), &mut trace);
        joined |= r.rules_runs(0).iter().any(|x| x.0 == FULL_GAUGE_SLOT);
        for _ in 0..60 {
            traced(&mut r, Input::default(), &mut trace);
        }
    }
    (trace, pressed, joined)
}

fn first_difference(a: &Trace, b: &Trace) -> Option<usize> {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).position(|(x, y)| x != y)
}

/// `counter_lull` is dormant where nothing counters: with and without the flag, in a world
/// with a lull row, every tick reports the same events and hashes the same.
#[test]
fn counter_lull_changes_nothing_where_nothing_counters() {
    let world = |lull| {
        Setup::new(vec![kind(lull, false)])
            .smash_effect(Value::Null)
            .status_rows(table())
            .unchecked()
    };
    let (with, _, _) = play_releases(&world(true), &[None, None]);
    let (without, _, _) = play_releases(&world(false), &[None, None]);
    assert_eq!(first_difference(&with, &without), None);
    assert!(
        with.iter().any(|(ev, _)| ev.iter().any(stored_smash)),
        "the release ran"
    );
}

/// `with_full_gauge` is dormant below a full gauge: releases at 0, 50 and 99 of 100 give the
/// same events and hashes with and without the flag.
#[test]
fn with_full_gauge_changes_nothing_below_a_full_gauge() {
    let world = |flag| {
        Setup::new(vec![slow_gauge_kind(), kind(false, flag)])
            .smash_effect(Value::Null)
            .unchecked()
    };
    let script = [Some(0), Some(50), Some(99)];
    let (with, _, joined) = play_releases(&world(true), &script);
    let (without, _, _) = play_releases(&world(false), &script);
    assert!(!joined);
    assert_eq!(first_difference(&with, &without), None);
    assert!(
        with.iter().any(|(ev, _)| ev.iter().any(stored_smash)),
        "the releases ran"
    );
}

/// never vacuous: with a release at a full gauge the worlds are equal up to the press of that
/// release and differ from it on, and the flagged world's release was joined.
#[test]
fn with_full_gauge_differs_exactly_from_the_full_gauge_release() {
    let world = |flag| {
        Setup::new(vec![slow_gauge_kind(), kind(false, flag)])
            .smash_effect(Value::Null)
            .unchecked()
    };
    let script = [Some(50), Some(100)];
    let (with, pressed, joined) = play_releases(&world(true), &script);
    let (without, _, joined_without) = play_releases(&world(false), &script);
    assert!(joined);
    assert!(!joined_without);
    assert_eq!(first_difference(&with, &without), Some(pressed));
}

/// The boss's stagger meter after the release's counter, with and without `counter_lull`.
fn boss_meter(lull: bool) -> (u32, u16) {
    let mut b = boss_rig(&setup(lull), REACH, 0, 0, 0);
    b.idle(60);
    arm(&mut b, Who::Boss);
    b.release_until_countered();
    let boss = st(&mut b.e).boss.as_ref().expect("a boss");
    (boss.stagger.gauge, boss.stagger.staggered)
}

/// The boss takes the counter's stagger fill whether or not the style names `counter_lull`.
#[test]
fn the_boss_counter_fills_its_meter_as_without_the_flag() {
    assert_eq!(boss_meter(true), boss_meter(false));
}

/// The soundwave adds no gauge fill, tempo stack or expertise point: after a joined release these
/// equal those of the same release below a full gauge, where the stored smash plays alone.
#[test]
fn the_soundwave_adds_no_gauge_tempo_or_expertise() {
    let gauge = json!({ "type": "gauge", "max": 100, "per_step": 7, "per_hit": 5, "step_cap": 100,
        "spend": { "type": "full_smash", "attack": aab_attack() } });
    let tempo = json!({ "type": "combo_tempo_pct", "max_stacks": 3,
        "effects": [{ "type": "speed_pct", "pct": 5 }] });
    let play = |gauge_at_press: u32| {
        let s = Setup::new(vec![gauge.clone(), kind(false, true), tempo.clone()])
            .smash_effect(Value::Null)
            .attack("AAB", aab_attack())
            .unchecked();
        let mut r = rig(&s, 1);
        r.idle(60);
        {
            let Run::V2 { world, state } = r.e.run_mut() else {
                panic!("the live rules");
            };
            let w = Arc::make_mut(world);
            for wave in &mut w.stage.waves {
                wave.expertise = Some(crate::stage::ExpertisePoints { hit: 3, kill: 0 });
            }
            let _ = state;
        }
        r.rules_give(1);
        r.reset_combo();
        st(&mut r.e).players[ME].combat.weapon_gauge = gauge_at_press;
        r.idle(1);
        r.tick(press(true));
        let joined = r.rules_runs(0).iter().any(|x| x.0 == FULL_GAUGE_SLOT);
        r.idle(12);
        let s = st(&mut r.e);
        let points = s
            .players
            .career_mut(ME)
            .expertise
            .as_ref()
            .map_or(0, |g| g.points);
        let c = &s.players[ME].combat;
        (joined, c.weapon_gauge, c.combo_tempo, points)
    };
    let (joined, gauge_j, tempo_j, points_j) = play(100);
    let (alone, gauge_a, tempo_a, points_a) = play(0);
    assert!(joined && !alone);
    assert_eq!((gauge_j, tempo_j, points_j), (gauge_a, tempo_a, points_a));
    // A release fills no gauge and raises no tempo stack in either world; the expertise credit is
    // the stored smash's one hit (3), and a wave counted as a combo swing would double it.
    assert_eq!((gauge_a, tempo_a, points_a), (0, 0, 3));
}

/// A downed player's release deals no hit after the down; the same release left alone does.
#[test]
fn a_downed_player_deals_no_hit_after_the_release() {
    let hits_after = |down: bool| {
        let mut p = rig_party(&fg_setup(true), 1, 2);
        p.idle(60);
        let me = &mut st(&mut p.e).players[slot(0)];
        me.stored.clear();
        me.stored.push(aab());
        me.combat.weapon_gauge = 100;
        p.tick_who(&[0], press(true));
        if down {
            if let Run::V2 { world, state } = p.e.run_mut() {
                crate::sim::player::stand_down(world, state, slot(0), &mut Vec::new());
            }
        }
        let from = p.log.len();
        for _ in 0..30 {
            p.tick_who(&[0], Input::default());
        }
        p.rules_hits(from)
    };
    assert_eq!(hits_after(true), vec![]);
    assert_eq!(
        hits_after(false).len(),
        2,
        "the wave's hit and the stored smash's"
    );
}
