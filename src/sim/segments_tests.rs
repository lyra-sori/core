//! The segment burst (ADR-SIM-9 points 3 to 7, ADR-SIM-5 point 9, ADR-SAVE-4, ADR-SVC-1): the
//! first landed hit of a smash below a full gauge spends the whole segments as bursts round the
//! impact, a sweeping smash or dash-branch swing refunds segments, the burnout's first landed hit
//! also bursts round the player. A child of `down_tests`, using its rig on the Sword; every
//! number is a test value. The worlds are built without the pack check, so a test of a rule
//! never depends on the guard.

use super::recorder_kinds_tests::fed_gauge;
use super::*;

/// The gauge of the tests: `max` 100, 20 a step (the step's cap), nothing from a smash hit, the
/// full-gauge attack of `fed_gauge`'s slash (9,000 damage, one circle that reaches every foe).
fn seg_gauge(max: u32) -> Value {
    let mut g = fed_gauge();
    g["max"] = json!(max);
    g["per_step"] = json!(max.min(20));
    g["step_cap"] = json!(max.min(20));
    // A strike meets no match-up, so a landed hit is the swing's own damage.
    g["spend"]["attack"]["inline"][1]["type"] = json!("strike");
    g
}

/// The Sword's smash steps with their slash made a strike (the same arc and timing): the rig's
/// foe is weak to slashes, which would add a fifth to every landed hit but not to the damage
/// a burst takes its percent of (`Swing.damage`).
fn neutral(mut s: Setup) -> Setup {
    let attack = json!({ "inline": [
        { "kind": "wind_up", "ticks": 6 },
        { "kind": "active", "ticks": 5, "type": "strike",
          "hit_box": { "type": "arc", "radius": 8192, "half_angle": 15360,
                       "offset": { "forward": 2048, "right": 0 } } },
        { "kind": "recovery", "ticks": 15 }] });
    for path in ["B", "AB", "AAB", "AAAB", "AAAAB", "AAAAAB"] {
        s = s.with(path, "attack", attack.clone());
    }
    s
}

fn rig(setup: &Setup, foes: u32) -> Rig {
    super::rig(&neutral(setup.clone()), foes)
}

fn seg_kind(segments: u32, effects: Vec<Value>) -> Value {
    json!({ "type": "segment_burst", "segments": segments, "radius_px": 48, "damage_pct": 30,
        "damage_type": "strike", "effects": effects })
}

/// A style with the gauge (`max` 100) and a segment burst of `segments` naming `effects`, the
/// Sword's own smash effect removed so a smash lands only its own hit.
fn setup(segments: u32, effects: Vec<Value>) -> Setup {
    Setup::new(vec![seg_gauge(100), seg_kind(segments, effects)])
        .smash_effect(Value::Null)
        .unchecked()
}

fn refund(segments: u32) -> Value {
    json!({ "type": "sweep_refund", "segments": segments })
}

fn full(radius_px: u32, damage_pct: u32) -> Value {
    json!({ "type": "full_burst", "radius_px": radius_px, "damage_pct": damage_pct })
}

fn gauge_spent(e: &DomainEvent) -> bool {
    matches!(e, DomainEvent::GaugeSpent { .. })
}

impl Rig {
    fn step_bits(&mut self) -> u16 {
        st(&mut self.e).players[slot(self.lead)].combat.step_flags
    }

    /// The foes stand at `points` pixels ahead of the lead player (`FAR`: out of reach).
    fn foes_at(&mut self, points: &[i32]) {
        assert_eq!(points.len(), self.at.len(), "one point a foe");
        self.at = points.to_vec();
    }

    /// Every non-repeat `Hit` damage from `from`, in order.
    fn hits(&self, from: usize) -> Vec<u32> {
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    damage,
                    repeat: false,
                    ..
                } => Some(*damage),
                _ => None,
            })
            .collect()
    }

    /// The `GaugeFilled` events from `from`: amount, value, full.
    fn filled(&self, from: usize) -> Vec<(u32, u32, bool)> {
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::GaugeFilled {
                    amount,
                    value,
                    full,
                    ..
                } => Some((*amount, *value, *full)),
                _ => None,
            })
            .collect()
    }

    /// How many of the rig's foes are still standing.
    fn alive(&mut self) -> usize {
        let foes = self.foes.clone();
        st(&mut self.e)
            .enemies
            .iter()
            .filter(|e| foes.contains(&e.id) && e.hp > 0)
            .count()
    }

    /// Writes the live gauge of the lead player.
    fn set_gauge(&mut self, g: u32) {
        st(&mut self.e).players[slot(self.lead)].combat.weapon_gauge = g;
    }

    fn gauge(&mut self) -> u32 {
        st(&mut self.e).players[slot(self.lead)].combat.weapon_gauge
    }

    /// The amounts of the `GaugeSpent` events from log position `from`.
    fn spent(&self, from: usize) -> Vec<u32> {
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::GaugeSpent { amount, .. } => Some(*amount),
                _ => None,
            })
            .collect()
    }

    /// The damage of every non-repeat `Hit` on the foe with the number `foe` from `from`.
    fn hits_on(&self, from: usize, foe: usize) -> Vec<u32> {
        let id = self.foes[foe];
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    target,
                    damage,
                    repeat: false,
                    ..
                } if *target == id => Some(*damage),
                _ => None,
            })
            .collect()
    }
}

/// The rig's first rung: one foe in reach. A smash below one segment lands and spends nothing,
/// and a typed shot lands exactly its damage (the foe has defence 0 and a neutral match-up), so a
/// burst of `x` lands as `x`.
#[test]
fn the_rig_lands_an_unspent_smash_and_a_typed_shot_exactly() {
    let mut r = rig(&setup(5, vec![]), 1);
    r.idle(60);
    r.set_gauge(0);
    r.reset_combo();
    r.idle(1);
    let from = r.log.len();
    r.tick(press(true));
    r.idle(30);
    let landed = r.hits_on(from, 0);
    assert_eq!(landed.len(), 1, "one hit lands: {landed:?}");
    assert!(landed[0] > 0);
    assert!(r.spent(from).is_empty());
    assert_eq!(r.gauge(), 0);
    // A typed 1,000-damage shot lands as 1,000 on the rig's foe.
    let at = st(&mut r.e).enemies[0].at;
    let from = r.log.len();
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let shot = crate::sim::Shot {
            at,
            owner: state.players.id(ME),
            friendly: true,
            damage: 1_000,
            damage_type: Some(crate::attack::DamageType::Strike),
            breaks_charge: false,
            smash: None,
            combo: false,
            rune: None,
            chain: true,
            dot: false,
        };
        let mut events = Vec::new();
        crate::sim::damage(
            world,
            state,
            ME,
            shot,
            crate::sim::entity::Who::Enemy(0),
            &mut events,
        );
        for e in events {
            r.log.push((r.ticks, e));
        }
    }
    assert_eq!(r.hits_on(from, 0), vec![1_000]);
}

use crate::limits::{STEP_FLAG_SEGMENTS_DONE, STEP_FLAG_STORED_RELEASE};

/// A lone B from the root with the gauge written to `g` just before the press: the log position
/// of the press, and the swing played out.
fn smash_at(r: &mut Rig, g: u32) -> usize {
    r.reset_combo();
    r.idle(1);
    r.set_gauge(g);
    let from = r.log.len();
    r.tick(press(true));
    r.idle(40);
    from
}

/// D, the damage of the landing swing's own first hit on foe 0.
fn landing_damage(r: &Rig, from: usize) -> u32 {
    *r.hits_on(from, 0).first().expect("the swing landed")
}

/// A burst of the grant (30 percent) of D, at least 1.
fn burst_of(d: u32) -> u32 {
    (d * 30 / 100).max(1)
}

fn count(hits: &[u32], amount: u32) -> usize {
    hits.iter().filter(|&&h| h == amount).count()
}

/// The rig's three foes for the burst tests: the impact (16 px), one 40 px beyond it and one
/// 68 px beyond it.
fn three(r: &mut Rig) {
    r.foes_at(&[16, 56, 84]);
}

/// A1: the first landed hit of a smash at 40 of 100 in 5 segments spends the 2 whole segments
/// (40) in one `GaugeSpent`, then 2 bursts round the impact: each a `Hit` of 30 percent of D on
/// the impact and on a foe 40 px from it, none on a foe 68 px from it.
#[test]
fn the_first_landed_hit_spends_the_whole_segments_as_bursts() {
    let mut r = rig(&setup(5, vec![]), 3);
    three(&mut r);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    let d = landing_damage(&r, from);
    let b = burst_of(d);
    assert_ne!(b, d);
    assert_eq!(r.spent(from), vec![40]);
    assert_eq!(r.gauge(), 0);
    assert_eq!(count(&r.hits_on(from, 0), b), 2, "on the impact");
    assert_eq!(count(&r.hits_on(from, 1), b), 2, "40 px from it");
    assert_eq!(count(&r.hits_on(from, 2), b), 0, "68 px from it");
    // The spend comes after the swing's own hit and before the first burst.
    let pos = |f: &dyn Fn(&DomainEvent) -> bool| r.log[from..].iter().position(|(_, e)| f(e));
    let swing = pos(&|e| matches!(e, DomainEvent::Hit { damage, .. } if *damage == d)).unwrap();
    let spend = pos(&gauge_spent).unwrap();
    let first_burst =
        pos(&|e| matches!(e, DomainEvent::Hit { damage, .. } if *damage == b)).unwrap();
    assert!(
        swing < spend && spend < first_burst,
        "{swing} {spend} {first_burst}"
    );
}

/// A2: the spend is whole segments only: 39 spends 20 and leaves 19 (one burst), 99 spends 80
/// and leaves 19 (four), 50 spends 40 and leaves 10 (two).
#[test]
fn a_partial_gauge_spends_whole_segments_and_keeps_the_rest() {
    for (g, spent, left, bursts) in [(39, 20, 19, 1), (99, 80, 19, 4), (50, 40, 10, 2)] {
        let mut r = rig(&setup(5, vec![]), 1);
        r.idle(60);
        let from = smash_at(&mut r, g);
        let b = burst_of(landing_damage(&r, from));
        assert_eq!(r.spent(from), vec![spent], "gauge {g}");
        assert_eq!(r.gauge(), left, "gauge {g}");
        assert_eq!(count(&r.hits_on(from, 0), b), bursts, "gauge {g}");
    }
}

/// A3: a gauge under one segment spends nothing and bursts nothing, yet the step has decided:
/// bit 10 is set at its landing, and a fill that lifts the gauge mid-step spends nothing.
#[test]
fn a_gauge_under_one_segment_spends_nothing_and_sets_the_step_bit() {
    let mut r = rig(&setup(5, vec![]), 1);
    r.idle(60);
    let before = r.flags.len();
    let from = smash_at(&mut r, 19);
    assert!(r.spent(from).is_empty());
    assert_eq!(r.gauge(), 19);
    let d = landing_damage(&r, from);
    assert_eq!(
        r.hits_on(from, 0),
        vec![d],
        "the hit lands as the unspent smash"
    );
    assert!(
        r.flags[before..]
            .iter()
            .any(|f| f & STEP_FLAG_SEGMENTS_DONE != 0),
        "bit 10 is set at the landing"
    );
}

/// A4: 3 segments: 66 spends 34 (leaves 32), 67 spends 67 (leaves 0), 99 spends 67 (leaves 32);
/// a gauge of 3 in 5 segments holding 2 spends 2 (leaves 0).
#[test]
fn the_spend_is_the_ceiling_of_the_owed_segments() {
    for (max, segs, g, spent, left) in [
        (100, 3, 66, 34, 32),
        (100, 3, 67, 67, 0),
        (100, 3, 99, 67, 32),
        (3, 5, 2, 2, 0),
    ] {
        let mut s = Setup::new(vec![seg_gauge(max), seg_kind(segs, vec![])])
            .smash_effect(Value::Null)
            .unchecked();
        s.factor = None;
        let mut r = rig(&s, 1);
        r.idle(60);
        smash_at(&mut r, 0);
        let from = smash_at(&mut r, g);
        assert_eq!(
            r.spent(from),
            vec![spent],
            "max {max} segments {segs} gauge {g}"
        );
        assert_eq!(r.gauge(), left, "max {max} segments {segs} gauge {g}");
    }
}

/// A5: a smash that lands nothing spends nothing and sets no bit; the next smash that lands
/// spends.
#[test]
fn a_smash_that_lands_nothing_spends_nothing() {
    let mut r = rig(&setup(5, vec![]), 1);
    r.foes_at(&[FAR]);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    assert!(r.spent(from).is_empty());
    assert_eq!(r.gauge(), 40);
    assert_eq!(r.step_bits() & STEP_FLAG_SEGMENTS_DONE, 0);
    r.foes_at(&[REACH]);
    let from = smash_at(&mut r, 40);
    assert_eq!(r.spent(from), vec![40]);
    assert_eq!(r.gauge(), 0);
}

/// A6: a normal A step landing at 40 spends nothing and leaves bit 10 clear.
#[test]
fn a_normal_step_spends_nothing() {
    let mut r = rig(&setup(5, vec![]), 1);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(40);
    let from = r.log.len();
    let before = r.flags.len();
    r.tick(press(false));
    r.idle(40);
    assert!(r.spent(from).is_empty());
    assert!(
        r.flags[before..]
            .iter()
            .all(|f| f & STEP_FLAG_SEGMENTS_DONE == 0)
    );
    assert_eq!(r.hits_on(from, 0).len(), 1, "the normal step lands once");
}

/// A7: once per step: five foes hit over several ticks spend once, and the next smash spends again.
#[test]
fn a_step_spends_once_and_the_next_smash_spends_again() {
    let mut r = rig(&setup(5, vec![]), 5);
    r.foes_at(&[16, 20, 24, 28, 32]);
    r.idle(60);
    let from = smash_at(&mut r, 99);
    assert_eq!(r.spent(from), vec![80]);
    assert_eq!(r.gauge(), 19);
    r.set_gauge(0);
    let from = smash_at(&mut r, 40);
    assert_eq!(r.spent(from), vec![40]);
}

/// A7 (the step's bit): a smash of two boxed phases lands twice; the gauge refilled between them
/// is not spent again, the bit set by the first landing holds for the step.
#[test]
fn a_second_phase_of_the_step_spends_nothing() {
    let s = setup(5, vec![]).with("B", "attack", two_phases(false));
    let mut r = super::rig(&s, 1);
    r.foes_at(&[16]);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(40);
    let from = r.log.len();
    r.tick(press(true));
    let mut n = 0;
    while r.step_bits() & STEP_FLAG_SEGMENTS_DONE == 0 {
        r.tick(Input::default());
        n += 1;
        assert!(n < 60, "the step never lands");
    }
    assert_eq!(r.gauge(), 0, "spent at the first landing");
    r.set_gauge(40);
    r.idle(30);
    assert_eq!(r.spent(from), vec![40], "once");
    assert_eq!(r.gauge(), 40, "the refill stays");
}

/// A8: the centre is the impact: the first landed hit is on the foe at 50 px, so a foe 40 px
/// beyond it (90 px, out of the swing's reach) is burst, and one behind the player at -20 px (70
/// px from the impact, 10 from the player) is not.
#[test]
fn the_burst_is_centred_on_the_impact_not_the_player() {
    let mut r = rig(&setup(5, vec![]), 3);
    r.foes_at(&[50, 90, -20]);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    let b = burst_of(landing_damage(&r, from));
    assert_eq!(r.spent(from), vec![40]);
    assert_eq!(count(&r.hits_on(from, 0), b), 2, "the impact");
    assert_eq!(
        r.hits_on(from, 1),
        vec![b, b],
        "40 px beyond it: the bursts alone"
    );
    assert_eq!(count(&r.hits_on(from, 2), b), 0, "behind the player");
}

impl Rig {
    /// Every non-repeat `Hit` of the lead player from `from`, as target and damage.
    fn hits_all(&mut self, from: usize) -> Vec<(EntityId, u32)> {
        let player = st(&mut self.e).players.id(ME);
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    source,
                    target,
                    damage,
                    repeat: false,
                    ..
                } if *source == player => Some((*target, *damage)),
                _ => None,
            })
            .collect()
    }
}

/// A8: a boss or a boss part the swing lands on is the impact: the swing's hit, then both bursts,
/// on it alone (one target stands there), and the segments are spent.
#[test]
fn a_boss_and_a_boss_part_are_the_impact() {
    for part in [false, true] {
        let mut r = boss_rig(&neutral(setup(5, vec![])), 24, usize::from(part), 0, 0);
        r.boss = Some(BossMode {
            px: 24,
            stagger: 0,
            part,
            shield: 0,
        });
        r.idle(200);
        let target = {
            let b = st(&mut r.e).boss.as_ref().expect("a boss");
            if part { b.parts[0].id } else { b.id }
        };
        let from = smash_at(&mut r, 40);
        let h = r.hits_all(from);
        let d = h[0].1;
        let b = burst_of(d);
        assert_eq!(
            h,
            vec![(target, d), (target, b), (target, b)],
            "part {part}"
        );
        assert_eq!(r.spent(from), vec![40], "part {part}");
    }
}

/// A8: an invulnerable boss takes neither the swing nor a burst and spends nothing; the step bit
/// is never set, as nothing landed.
#[test]
fn an_invulnerable_boss_is_not_burst() {
    let mut r = boss_rig(&neutral(setup(5, vec![])), 24, 1, 0, 1_000);
    r.idle(200);
    let from = smash_at(&mut r, 40);
    assert!(r.hits_all(from).is_empty());
    assert!(r.spent(from).is_empty());
    assert_eq!(r.gauge(), 40);
    assert_eq!(r.step_bits() & STEP_FLAG_SEGMENTS_DONE, 0);
}

/// A8: a shrine and a hidden mimic 40 px past the impact take no burst, an elite there takes both.
#[test]
fn a_shrine_and_a_mimic_take_no_burst_and_an_elite_does() {
    use crate::sim::state::{EliteState, ShrineState, Stagger};
    let play = |what: &str| {
        let mut r = rig(&setup(5, vec![]), 2);
        r.foes_at(&[16, 56]);
        r.idle(60);
        {
            let e = &mut st(&mut r.e).enemies[1];
            match what {
                "shrine" => {
                    e.shrine = Some(Box::new(ShrineState {
                        fight: None,
                        guardians: vec![],
                    }))
                }
                _ => {
                    let at = e.at;
                    e.elite = Some(EliteState {
                        home: at,
                        called: false,
                        boss_call: Default::default(),
                        disguised: what == "mimic",
                        stagger: Stagger::default(),
                    });
                }
            }
        }
        let from = smash_at(&mut r, 40);
        let b = burst_of(landing_damage(&r, from));
        (b, r.hits_on(from, 0), r.hits_on(from, 1), r.spent(from))
    };
    for what in ["shrine", "mimic"] {
        let (b, front, other, spent) = play(what);
        assert_eq!(count(&front, b), 2, "{what}");
        assert!(other.is_empty(), "{what}: {other:?}");
        assert_eq!(spent, vec![40], "{what}");
    }
    let (b, _, other, _) = play("elite");
    assert_eq!(other, vec![b, b]);
}

/// A10: a foe a burst kills is skipped by the next burst: a foe left with less than one burst
/// of hit points after the swing's own hit takes the first burst only.
#[test]
fn a_foe_the_first_burst_kills_takes_no_second_burst() {
    let mut r = rig(&setup(5, vec![]), 2);
    r.foes_at(&[16, 56]);
    r.idle(60);
    // Probe D with a standing foe, then leave foe 1 at exactly one burst of hit points.
    let from = smash_at(&mut r, 40);
    let d = landing_damage(&r, from);
    let b = burst_of(d);
    r.hps = vec![BIG, b];
    let from = smash_at(&mut r, 40);
    assert_eq!(r.spent(from), vec![40]);
    assert_eq!(
        r.hits_on(from, 1),
        vec![b],
        "one burst, no second, and the swing came after"
    );
    assert_eq!(r.alive(), 1, "the foe is gone");
}

/// A11: a gauge that is full at the landing is the burnout's, never spent by a segment burst:
/// the test writes 100 after the press; nothing is spent, the bit is set, the gauge stays.
#[test]
fn a_full_gauge_at_the_landing_is_not_spent() {
    let mut r = rig(&setup(5, vec![]), 1);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(40);
    let from = r.log.len();
    let before = r.flags.len();
    r.tick(press(true));
    r.set_gauge(100);
    r.idle(40);
    assert!(r.spent(from).is_empty());
    assert_eq!(r.gauge(), 100);
    let d = landing_damage(&r, from);
    assert_eq!(r.hits_on(from, 0), vec![d]);
    assert!(
        r.flags[before..]
            .iter()
            .any(|f| f & STEP_FLAG_SEGMENTS_DONE != 0)
    );
}

/// A12: a world with two levels naming the kind spends by the folded numbers: the later naming's
/// `damage_pct` (the first naming's `segments` is held by the pack check).
#[test]
fn the_levels_fold_into_the_numbers_the_spend_reads() {
    let mut later = seg_kind(5, vec![]);
    later["damage_pct"] = json!(50);
    let s = Setup::new(vec![seg_gauge(100), seg_kind(5, vec![])])
        .smash_effect(Value::Null)
        .level(0, vec![later])
        .unchecked();
    let mut r = rig(&s, 1);
    places(&mut r, 1);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    let d = landing_damage(&r, from);
    assert_eq!(r.spent(from), vec![40], "five segments of 20: two owed");
    assert_eq!(count(&r.hits_on(from, 0), (d * 50 / 100).max(1)), 2);
}

/// The burnout: a B at a full gauge. The log position of the press.
fn burnout(r: &mut Rig) -> usize {
    smash_at(r, 100)
}

/// The damage of the burnout's own first hit on foe `foe`: the first `Hit` after the spend.
fn burnout_damage(r: &Rig, from: usize, foe: usize) -> u32 {
    let spend = r.log[from..]
        .iter()
        .position(|(_, e)| gauge_spent(e))
        .unwrap();
    let id = r.foes[foe];
    r.log[from + spend..]
        .iter()
        .find_map(|(_, e)| match e {
            DomainEvent::Hit {
                target,
                damage,
                repeat: false,
                ..
            } if *target == id => Some(*damage),
            _ => None,
        })
        .expect("the burnout landed")
}

/// B1: the burnout's first landed hit adds one burst of 150 percent of its damage round the
/// player: a foe 100 px away is hurt, one 150 px away is not (radius 120 and the foe's 8), later
/// hits and a rehit add none.
#[test]
fn the_burnouts_first_landed_hit_bursts_round_the_player() {
    let mut r = rig(&setup(5, vec![full(120, 150)]), 3);
    r.foes_at(&[16, 100, 150]);
    r.idle(60);
    let from = burnout(&mut r);
    assert_eq!(
        r.spent(from),
        vec![100],
        "the press spends the whole gauge once"
    );
    let d = burnout_damage(&r, from, 0);
    let b = (d * 150 / 100).max(1);
    assert_ne!(b, d);
    assert_eq!(count(&r.hits_on(from, 1), b), 1, "100 px away");
    assert_eq!(count(&r.hits_on(from, 2), b), 0, "150 px away");
    assert_eq!(count(&r.hits_on(from, 0), b), 1, "once, not once a hit");
}

/// B2: a burnout that lands nothing adds no burst.
#[test]
fn a_burnout_that_lands_nothing_adds_no_burst() {
    let mut r = rig(&setup(5, vec![full(120, 150)]), 1);
    r.foes_at(&[FAR]);
    r.idle(60);
    let from = burnout(&mut r);
    assert_eq!(r.spent(from), vec![100]);
    assert!(r.hits(from).is_empty());
}

/// B3: a grant naming no `full_burst` adds none, and a burnout spends no segments: its hits are
/// those of the same world without the kind, and there is one spend only.
#[test]
fn a_grant_without_full_burst_adds_none_and_a_burnout_spends_no_segments() {
    let run = |s: Setup| {
        let mut r = rig(&s, 3);
        r.foes_at(&[16, 100, 150]);
        r.idle(60);
        let from = burnout(&mut r);
        (r.hits(from), r.spent(from))
    };
    let with = run(setup(5, vec![]));
    let without = run(Setup::new(vec![seg_gauge(100)])
        .smash_effect(Value::Null)
        .unchecked());
    assert_eq!(with.1, vec![100]);
    assert_eq!(with, without);
}

/// B4: the step after the burnout starts with the bit clear.
#[test]
fn the_step_after_a_burnout_starts_with_the_bit_clear() {
    let mut r = rig(&setup(5, vec![full(120, 150)]), 1);
    r.idle(60);
    burnout(&mut r);
    assert_ne!(
        r.flags.iter().rev().take(41).fold(0, |a, f| a | f) & STEP_FLAG_SEGMENTS_DONE,
        0
    );
    r.reset_combo();
    r.idle(1);
    r.set_gauge(0);
    r.tick(press(false));
    assert_eq!(r.step_bits() & STEP_FLAG_SEGMENTS_DONE, 0);
}

/// B5: the burnout of every path bursts: AAAAAB fills the bar with its five A steps and the B
/// plays the burnout.
#[test]
fn a_burnout_pressed_at_the_end_of_aaaaa_bursts() {
    let mut r = rig(&setup(5, vec![full(120, 150)]), 2);
    r.foes_at(&[16, 100]);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    let from = r.log.len();
    r.walk("AAAAAB", 40);
    assert_eq!(r.spent(from), vec![100]);
    let d = burnout_damage(&r, from, 0);
    assert_eq!(count(&r.hits_on(from, 1), (d * 150 / 100).max(1)), 1);
}

/// Five foes inside one smash: the crowd the sweep needs (the bundled rules name 5).
fn crowd5(r: &mut Rig) {
    r.foes_at(&[16, 20, 24, 28, 32]);
}

/// C1: at 40 with five foes, `sweep_refund` of one segment: the tick's order is the spend, the
/// bursts, `SweepSet`, then `GaugeFilled` of 20; the gauge ends at 20, once a swing.
#[test]
fn a_sweeping_smash_refunds_after_it_spends() {
    let mut r = rig(&setup(5, vec![refund(1)]), 5);
    crowd5(&mut r);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    assert_eq!(r.spent(from), vec![40]);
    assert_eq!(r.filled(from), vec![(20, 20, false)]);
    assert_eq!(r.gauge(), 20);
    let at =
        |f: &dyn Fn(&DomainEvent) -> bool| r.log[from..].iter().position(|(_, e)| f(e)).unwrap();
    let spend = at(&gauge_spent);
    let sweep = at(&|e| matches!(e, DomainEvent::SweepSet { .. }));
    let fill = at(&|e| matches!(e, DomainEvent::GaugeFilled { .. }));
    assert!(spend < sweep && sweep < fill, "{spend} {sweep} {fill}");
}

/// C2: a dash-branch step that sweeps refunds; a normal step that sweeps, four foes, a world
/// whose rules name no `sweep_min_enemies`, and the burnout refund nothing.
#[test]
fn only_a_sweeping_smash_or_dash_swing_refunds() {
    // The dash branch: an A pressed in it (a normal step) sweeps five and refunds one segment.
    let mut s = setup(5, vec![refund(1)]);
    s.own[0]["per_step"] = json!(0);
    let mut r = rig(&s, 5);
    crowd5(&mut r);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(0);
    st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
    let from = r.log.len();
    r.tick(press(false));
    r.idle(40);
    assert_eq!(
        r.filled(from),
        vec![(20, 20, false)],
        "the dash-branch swing sweeps"
    );
    // A normal step sweeping five fills its own 20 and refunds nothing.
    let mut r = rig(&setup(5, vec![refund(1)]), 5);
    crowd5(&mut r);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(0);
    let from = r.log.len();
    r.tick(press(false));
    r.idle(40);
    assert_eq!(
        r.filled(from),
        vec![(20, 20, false)],
        "the step's own fill only"
    );
    // Four foes: under the key.
    let mut r = rig(&setup(5, vec![refund(1)]), 4);
    r.foes_at(&[16, 20, 24, 28]);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    assert_eq!((r.spent(from), r.filled(from)), (vec![40], vec![]));
    // No key in the rules: the sweep never runs.
    let mut r = rig(
        &setup(5, vec![refund(1)]).rule("sweep_min_enemies", Value::Null),
        5,
    );
    crowd5(&mut r);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    assert_eq!((r.spent(from), r.filled(from)), (vec![40], vec![]));
    // The burnout is no swing of the sweep.
    let mut r = rig(&setup(5, vec![refund(1)]), 5);
    crowd5(&mut r);
    r.idle(60);
    let from = burnout(&mut r);
    assert_eq!((r.spent(from), r.filled(from)), (vec![100], vec![]));
}

/// C3: the refund is held to the room: at 90 a refund of one segment gives 10 and reads full; a
/// full gauge refunds nothing and pushes no event.
#[test]
fn the_refund_is_held_to_the_room() {
    for (g, filled) in [(90, vec![(10, 100, true)]), (100, vec![])] {
        let mut s = setup(5, vec![refund(1)]);
        s.own[0]["per_step"] = json!(0);
        let mut r = rig(&s, 5);
        crowd5(&mut r);
        r.idle(60);
        r.reset_combo();
        r.idle(1);
        r.set_gauge(g);
        st(&mut r.e).players[ME].combo.dash_strike_left = 1_000;
        let from = r.log.len();
        r.tick(press(false));
        r.idle(40);
        assert_eq!(r.filled(from), filled, "gauge {g}");
    }
}

/// C4: the refund is a ceiling: 3 segments of 100, gauge 67 spends 67, a refund of 1 is 34 and the
/// derived count reads 1 (a floor of 33 would read 0).
#[test]
fn the_refund_rounds_up_so_the_count_rises() {
    let s = Setup::new(vec![seg_gauge(100), seg_kind(3, vec![refund(1)])])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = rig(&s, 5);
    crowd5(&mut r);
    r.idle(60);
    let from = smash_at(&mut r, 67);
    assert_eq!(r.spent(from), vec![67]);
    assert_eq!(r.filled(from), vec![(34, 34, false)]);
    assert_eq!(r.gauge() * 3 / 100, 1);
}

/// C5: a refund with nothing spent still refunds (a smash under one segment).
#[test]
fn a_refund_needs_no_spend() {
    for g in [0, 19] {
        let mut r = rig(&setup(5, vec![refund(1)]), 5);
        crowd5(&mut r);
        r.idle(60);
        let from = smash_at(&mut r, g);
        assert!(r.spent(from).is_empty());
        assert_eq!(r.filled(from), vec![(20, g + 20, false)], "gauge {g}");
    }
}

/// C6: a world naming no `sweep_refund` refunds nothing; a later level's `sweep_refund` stays
/// through the capstone naming `full_burst` only.
#[test]
fn the_refund_is_the_grants_and_survives_the_fold() {
    let mut r = rig(&setup(5, vec![]), 5);
    crowd5(&mut r);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    assert_eq!((r.spent(from), r.filled(from)), (vec![40], vec![]));
    let s = Setup::new(vec![seg_gauge(100), seg_kind(5, vec![])])
        .smash_effect(Value::Null)
        .level(0, vec![seg_kind(5, vec![refund(1)])])
        .level(2, vec![seg_kind(5, vec![full(120, 150)])])
        .unchecked();
    let mut r = rig(&s, 5);
    places(&mut r, 3);
    crowd5(&mut r);
    r.idle(60);
    let from = smash_at(&mut r, 40);
    assert_eq!(
        (r.spent(from), r.filled(from)),
        (vec![40], vec![(20, 20, false)])
    );
}

fn stored_kind() -> Value {
    json!({ "type": "stored_finisher", "step": ["main", "main", "smash"], "slots": 2 })
}

fn stored_setup(effects: Vec<Value>) -> Setup {
    Setup::new(vec![stored_kind(), seg_gauge(100), seg_kind(5, effects)])
        .smash_effect(Value::Null)
        .unchecked()
}

/// D1: a stored release below full is a B step like any other: at 40 it spends at the landing.
#[test]
fn a_stored_release_below_full_spends_at_the_landing() {
    let mut r = rig(&stored_setup(vec![]), 1);
    r.idle(60);
    r.walk("AAB", 0);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(40);
    let from = r.log.len();
    let before = r.flags.len();
    r.tick(press(true));
    r.idle(40);
    assert!(r.steps[3..].contains(&(Press::Smash, 3)));
    let bits = r.flags[before..].iter().fold(0, |a, f| a | f);
    assert_ne!(bits & STEP_FLAG_STORED_RELEASE, 0);
    assert_ne!(bits & STEP_FLAG_SEGMENTS_DONE, 0);
    assert_eq!(
        st(&mut r.e).players[ME].stored.len(),
        0,
        "the slot is emptied"
    );
    let b = burst_of(landing_damage(&r, from));
    assert_eq!(r.spent(from), vec![40]);
    assert_eq!(count(&r.hits_on(from, 0), b), 2);
}

/// D2: a stored slot at a full gauge: the B plays the burnout and `full_burst`, bit 8 stays
/// clear and the slot is kept.
#[test]
fn a_stored_slot_at_a_full_gauge_plays_the_burnout() {
    let mut r = rig(&stored_setup(vec![full(120, 150)]), 2);
    r.foes_at(&[16, 100]);
    r.idle(60);
    r.walk("AAB", 0);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(100);
    let from = r.log.len();
    let before = r.flags.len();
    r.tick(press(true));
    r.idle(40);
    assert_eq!(r.spent(from), vec![100]);
    let bits = r.flags[before..].iter().fold(0, |a, f| a | f);
    assert_eq!(bits & STEP_FLAG_STORED_RELEASE, 0);
    assert_eq!(st(&mut r.e).players[ME].stored.len(), 1, "the slot is kept");
    let d = burnout_damage(&r, from, 0);
    assert_eq!(count(&r.hits_on(from, 1), (d * 150 / 100).max(1)), 1);
}

/// D3: the finishing press AAB at 40 stores its slot at the press and spends at the landing.
#[test]
fn the_finishing_press_stores_then_spends_at_the_landing() {
    let mut r = rig(&stored_setup(vec![]), 1);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    let from = r.log.len();
    r.walk("AAB", 40);
    assert_eq!(st(&mut r.e).players[ME].stored.len(), 1);
    assert_eq!(r.spent(from), vec![40]);
}

fn cull_kind() -> Value {
    json!({ "type": "cull", "threshold": { "max_pct": 5 }, "steps": "smashes", "effects": [] })
}

/// D6: the cull reads the live gauge: the first landed hit of a tick is culled at 40, and the
/// bursts' spend has left 0 by the second foe's hit of the same tick, which is not culled. The
/// same world without the kind culls both.
#[test]
fn the_cull_sees_the_gauge_before_and_after_the_spend() {
    let run = |kinds: Vec<Value>| {
        let s = Setup::new(kinds).smash_effect(Value::Null).unchecked();
        let mut r = rig(&s, 2);
        r.foes_at(&[16, 20]);
        r.idle(60);
        for f in &mut st(&mut r.e).enemies {
            f.max_hp = 10_000_000;
        }
        r.hp_cap = Some(100_000);
        smash_at(&mut r, 40);
        r.alive()
    };
    assert_eq!(
        run(vec![seg_gauge(100), cull_kind()]),
        0,
        "the gauge stays 40: both culled"
    );
    assert_eq!(
        run(vec![seg_gauge(100), cull_kind(), seg_kind(5, vec![])]),
        1,
        "the second foe sees the spent gauge"
    );
}

/// D5: the bursts add no combo-tempo stack: the same smash with and without the kind leaves the
/// same stacks, and with it the segments were spent.
#[test]
fn the_bursts_add_no_tempo_stack() {
    let tempo = json!({ "type": "combo_tempo_pct", "max_stacks": 3,
        "effects": [{ "type": "speed_pct", "pct": 5 }] });
    let run = |kinds: Vec<Value>| {
        let s = Setup::new(kinds).smash_effect(Value::Null).unchecked();
        let mut r = rig(&s, 3);
        r.foes_at(&[16, 20, 24]);
        r.idle(60);
        let from = smash_at(&mut r, 40);
        (st(&mut r.e).players[ME].combat.combo_tempo, r.spent(from))
    };
    let with = run(vec![seg_gauge(100), tempo.clone(), seg_kind(5, vec![])]);
    let without = run(vec![seg_gauge(100), tempo]);
    assert_eq!(with.1, vec![40]);
    assert_eq!(without.1, Vec::<u32>::new());
    assert_eq!(with.0, without.0);
}

/// A9: the bursts add nothing a swing's own hits add: no gauge fill, no entry in the crowd sweep's
/// hit list, no accent count and no stagger burst (the combo tempo is D5's, a style holds four kinds).
/// The same smash with and without the kind, over three foes of which the burst reaches two the
/// swing does not, leaves those four and the fills equal, and with the kind the segments were spent.
#[test]
fn the_bursts_add_nothing_a_swing_hit_adds() {
    let accent = super::beat_tests::accent_kind(4, 60, 100, vec![]);
    let run = |kinds: Vec<Value>| {
        let s = Setup::new(kinds).smash_effect(Value::Null).unchecked();
        let mut r = rig(&s, 3);
        three(&mut r);
        r.idle(60);
        let from = smash_at(&mut r, 40);
        let p = &st(&mut r.e).players[ME];
        let seen = (p.combat.accent_count, p.sweep_hits.len());
        let staggers = r.log[from..]
            .iter()
            .filter(|(_, e)| matches!(e, DomainEvent::StaggerBurst { .. }))
            .count();
        (
            seen,
            r.filled(from),
            staggers,
            r.spent(from),
            r.hits(from).len(),
        )
    };
    let beat = super::beat_tests::beat_kind(super::beat_tests::PERIOD, 4, 6, 20);
    let own = vec![seg_gauge(100), beat, accent.clone()];
    let with = run([own.clone(), vec![seg_kind(5, vec![])]].concat());
    let without = run(own);
    assert_eq!(with.3, vec![40], "the segments were spent");
    assert_eq!(without.3, Vec::<u32>::new());
    assert!(
        with.4 > without.4,
        "the bursts landed hits: {} > {}",
        with.4,
        without.4
    );
    assert_eq!(with.0, without.0, "accent count, sweep hits");
    assert_eq!(with.1, without.1, "gauge fills");
    assert_eq!(with.2, without.2, "stagger bursts");
    assert_eq!(with.2, 0);
}

/// D4: an accent smash step naming a spin and a segment burst: the swing's first hit, then the ring
/// (the accent hook runs first), then the segments' bursts, and last the swing's hit on the next foe.
#[test]
fn an_accent_smash_spins_then_bursts() {
    use super::beat_tests::{PERIOD, accent_kind, beat_kind, spin_effect};
    let kinds = vec![
        beat_kind(PERIOD, 4, 6, 20),
        accent_kind(2, 60, 0, vec![spin_effect()]),
        seg_gauge(100),
        seg_kind(5, vec![]),
    ];
    let s = Setup::new(kinds).smash_effect(Value::Null).unchecked();
    let mut r = rig(&s, 2);
    r.foes_at(&[16, 56]);
    r.idle(200);
    r.reset_combo();
    st(&mut r.e).players[ME].combat.accent_count = 1;
    r.set_gauge(40);
    let from = r.press_at(PERIOD, 0, true);
    r.idle(40);
    let h: Vec<u32> = r.hits_all(from).iter().map(|x| x.1).collect();
    let d = h[0];
    let (ring, burst) = (d * 50 / 100, burst_of(d));
    assert_eq!(r.spent(from), vec![40]);
    assert_eq!(
        h,
        [d, ring, ring, burst, burst, burst, burst, d],
        "the swing's hit, the ring on both foes, two bursts on both, the swing's second hit"
    );
}

/// One played script: the events and state hash of each part, the hash after every tick of the
/// parts that reach no rule, and the rng streams at the end.
struct Played {
    parts: Vec<Vec<DomainEvent>>,
    boundary: Vec<u64>,
    ticks: Vec<Vec<u64>>,
    rng: String,
    gauges: Vec<u32>,
}

/// The script that never reaches a rule of the burst: A steps over five foes (a sweep by a normal
/// step), a B under one segment that lands (the bit is set, nothing is spent), a B that whiffs.
fn play_dormant(s: &Setup) -> Played {
    let mut r = rig(s, 5);
    crowd5(&mut r);
    r.idle(60);
    let (mut parts, mut boundary, mut ticks, mut gauges) = (vec![], vec![], vec![], vec![]);
    for (i, (path, g)) in [("AA", 0), ("B", 10), ("B", 40)].into_iter().enumerate() {
        r.reset_combo();
        r.idle(1);
        if i == 1 {
            // Under the sweep key: a smash that sweeps would refund.
            r.foes_at(&[16, 20, 24, FAR, FAR]);
        }
        if i == 2 {
            r.foes_at(&[FAR; 5]);
        }
        if i > 0 {
            r.set_gauge(g);
        }
        let (from, hashes) = (r.log.len(), r.flags.len());
        let mut hs = Vec::new();
        for presses in path.chars() {
            r.walk(&presses.to_string(), 0);
            hs.push(r.e.state_hash());
        }
        for _ in 0..60 {
            r.tick(Input::default());
            hs.push(r.e.state_hash());
        }
        let _ = hashes;
        parts.push(r.log[from..].iter().map(|(_, e)| e.clone()).collect());
        ticks.push(hs);
        gauges.push(r.gauge());
        r.reset_combo();
        boundary.push(r.e.state_hash());
    }
    Played {
        parts,
        boundary,
        ticks,
        rng: format!("{:?}", st(&mut r.e).rng),
        gauges,
    }
}

/// E2 and E4: a style naming the kind with every effect plays as the same style naming none on a
/// script that reaches no rule: the same events, gauge and rng streams in every part, and the
/// same state hash after every tick of the parts that never decide a step (the normal steps, the
/// whiffed B). The landed B under one segment sets bit 10, which the hash holds, so its ticks
/// differ in that bit alone and the hash is equal again once the next step restarts the flags.
#[test]
fn a_style_naming_the_kind_plays_as_one_naming_none_where_no_rule_is_reached() {
    let none = Setup::new(vec![seg_gauge(100)])
        .smash_effect(Value::Null)
        .unchecked();
    let named = setup(5, vec![refund(1), full(120, 150)]);
    let base = play_dormant(&none);
    let with = play_dormant(&named);
    assert_eq!(
        base.gauges,
        [40, 10, 40],
        "the script moves the gauge only by steps"
    );
    for (i, (a, b)) in with.parts.iter().zip(&base.parts).enumerate() {
        let first = a.iter().zip(b).position(|(x, y)| x != y);
        assert_eq!(
            first.map(|k| (i, k, format!("{:?}", a[k]), format!("{:?}", b[k]))),
            None,
            "the same events in part {i}"
        );
        assert_eq!(a.len(), b.len(), "the same count in part {i}");
    }
    assert_eq!(with.gauges, base.gauges);
    assert_eq!(with.rng, base.rng, "the same streams");
    assert_eq!(
        with.ticks[0], base.ticks[0],
        "normal steps: the same hash every tick"
    );
    assert_eq!(
        with.ticks[2], base.ticks[2],
        "the whiffed B: the same hash every tick"
    );
    assert_ne!(
        with.ticks[1], base.ticks[1],
        "the landed B sets the bit, which is hashed"
    );
    // The bit stays until the next step restarts the flags: it is in the hash at the end of the
    // landed B's part, and gone from the next part's.
    assert_eq!(with.boundary[0], base.boundary[0]);
    assert_ne!(with.boundary[1], base.boundary[1]);
    assert_eq!(with.boundary[2], base.boundary[2]);
    // The named world holds every grant.
    let mut r = rig(&named, 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let g = world.segment_of(state, ME).expect("the grant");
    assert_eq!((g.segments, g.sweep_refund), (5, Some(1)));
    assert!(g.full_burst.is_some());
}

/// E3: the savepoint format is unchanged; a savepoint taken after a spend inside the swing (bit
/// 10 set, gauge 0) restores to a copy that plays 120 ticks with equal hashes, the bit survives
/// the round trip, and a decode accepts bit 10 and refuses bit 11.
#[test]
fn a_savepoint_taken_after_a_spend_inside_the_swing_restores() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 21);
    let s = setup(5, vec![refund(1)]);
    let mut r = rig(&s, 3);
    three(&mut r);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(40);
    r.tick(press(true));
    let mut n = 0;
    while r.step_bits() & STEP_FLAG_SEGMENTS_DONE == 0 {
        r.tick(Input::default());
        n += 1;
        assert!(n < 60, "the step never lands");
    }
    assert_eq!(r.gauge(), 0, "spent");
    let mut b = restored_rig(&r, &neutral(s.clone()));
    assert_eq!(
        b.step_bits() & STEP_FLAG_SEGMENTS_DONE,
        STEP_FLAG_SEGMENTS_DONE
    );
    assert_eq!(r.e.state_hash(), b.e.state_hash());
    for tick in 0..120 {
        r.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    let content = neutral(s).content();
    let fresh = || {
        let run = RunSetup {
            mode: "time_limit".into(),
            weapon: "giant_sword".into(),
            seed: 20_261_123,
            ..RunSetup::default()
        };
        Engine::start_party_with(&run, &content, 1).expect("a run")
    };
    for (bits, ok) in [(STEP_FLAG_SEGMENTS_DONE, true), (1 << 11, false)] {
        let mut e = rig(&setup(5, vec![]), 1);
        st(&mut e.e).players[ME].combat.step_flags = bits;
        let bytes = crate::savepoint::encode_state(&e.e);
        assert_eq!(
            crate::savepoint::decode_state(&bytes, &fresh()).is_ok(),
            ok,
            "{bits}"
        );
    }
}

/// A smash pressed at 40 of 100 with one foe in reach, `tamper` run on the state the tick after the
/// press (the run exists, the wind-up has not ended): the log position of the press, and whether
/// the step's bit was ever set.
fn tampered_smash(tamper: impl FnOnce(&mut Rig)) -> (Rig, usize, bool) {
    let mut r = rig(&setup(5, vec![]), 1);
    r.foes_at(&[16]);
    r.idle(60);
    r.reset_combo();
    r.idle(1);
    r.set_gauge(40);
    let from = r.log.len();
    let before = r.flags.len();
    r.tick(press(true));
    tamper(&mut r);
    r.idle(40);
    let bit = r.flags[before..]
        .iter()
        .any(|f| f & STEP_FLAG_SEGMENTS_DONE != 0);
    (r, from, bit)
}

/// The control of the guard tests below: the same smash, left alone, spends and sets the bit.
#[test]
fn an_untouched_smash_spends_and_sets_the_bit() {
    let (mut r, from, bit) = tampered_smash(|_| {});
    assert_eq!(r.spent(from), vec![40]);
    assert!(bit);
    assert_eq!(r.gauge(), 0);
}

/// A swing that is not the combo's (here the combo run moved to the skill's slot) spends nothing
/// and sets no bit, though it lands and a smash was the last press.
#[test]
fn a_swing_outside_the_combo_spends_nothing() {
    let (mut r, from, bit) = tampered_smash(|r| {
        st(&mut r.e).runs[0].slot = crate::sim::skill::SKILL_SLOT;
    });
    assert!(!r.hits_on(from, 0).is_empty(), "the swing landed");
    assert!(r.spent(from).is_empty());
    assert!(!bit);
    assert_eq!(r.gauge(), 40);
}

/// A swing of no damage spends nothing and sets no bit.
#[test]
fn a_swing_of_no_damage_spends_nothing() {
    let (mut r, from, bit) = tampered_smash(|r| {
        st(&mut r.e).runs[0].damage_pct = 0;
    });
    assert!(r.spent(from).is_empty());
    assert!(!bit);
    assert_eq!(r.gauge(), 40);
}

/// A player who is out when the swing lands spends nothing and sets no bit, though it lands.
#[test]
fn a_downed_owner_spends_nothing() {
    let (mut r, from, bit) = tampered_smash(|r| {
        st(&mut r.e).players[ME].out = true;
    });
    assert!(!r.hits_on(from, 0).is_empty(), "the swing landed");
    assert!(r.spent(from).is_empty());
    assert!(!bit);
    assert_eq!(r.gauge(), 40);
}
