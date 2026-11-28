//! The harvest soul (ADR-SIM-9 points 4 to 7, ADR-SIM-5, ADR-SIM-8): a smash swing of a player's
//! own combo that leaves a regular enemy or an elite dead while the effective smash effect is
//! `harvest` raises one soul for that killer at once, a heal of `harvest_heal_pct` percent of its
//! maximum hit points and the gauge's `per_soul` fill. Every number is a test value, not content.
//! The tests are a child of `down_tests` and play on its rig.

use super::*;

pub(super) const MAX: u32 = 10_000_000;

pub(super) fn full_smash() -> Value {
    json!({ "type": "full_smash", "attack": { "inline": [
        { "kind": "wind_up", "ticks": 1 },
        { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
          "hit_box": { "type": "circle", "radius": 12000,
                       "offset": { "forward": 0, "right": 0 } } },
        { "kind": "recovery", "ticks": 6 }] } })
}

pub(super) fn soul_gauge(per_soul: u32) -> Value {
    json!({ "type": "gauge", "max": 100, "step_cap": 1, "per_soul": per_soul,
            "spend": full_smash() })
}

pub(super) fn harvest() -> Value {
    json!({ "type": "smash_effect", "effect": { "type": "harvest" } })
}

/// The style names a gauge with `per_soul`, the effect harvest, and the base smash none.
pub(super) fn setup(per_soul: u32) -> Setup {
    Setup::new(vec![soul_gauge(per_soul), harvest()])
        .smash_effect(Value::Null)
        .unchecked()
}

pub(super) fn set_heal(r: &mut Rig, pct: u32) {
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    std::sync::Arc::make_mut(world).tuning.harvest_heal_pct = pct;
}

fn has_harvest(r: &mut Rig) -> bool {
    let Run::V2 { world, .. } = r.e.run_mut() else {
        panic!("the live rules");
    };
    world.has_harvest
}

/// A rig of `players` whose foes stand at `hps` (out of `MAX`), the lead with `max_hp` 1,000 and
/// 500 hit points, an empty bar, and `pct` as the soul's heal. Players are invulnerable and the
/// rig does not refill their hit points (`tick_keep`).
pub(super) fn arena(setup: &Setup, players: u8, hps: &[u32], pct: u32) -> Rig {
    let mut r = rig_party(setup, u32::try_from(hps.len()).unwrap(), players);
    r.hps = hps.to_vec();
    set_heal(&mut r, pct);
    for f in &mut st(&mut r.e).enemies {
        f.max_hp = MAX;
    }
    // The stage's own healing ally would answer a low player: none stands in the arena.
    let s = st(&mut r.e);
    s.companions.clear();
    for i in 0..players {
        // No regeneration, so only a soul moves the hit points.
        s.players.career_mut(slot(i)).regen = 0;
        let p = &mut s.players[slot(i)];
        p.max_hp = 1_000;
        p.hp = 500;
        p.combat.weapon_gauge = 0;
        p.kill_heal_every = 0;
    }
    r
}

impl Rig {
    pub(super) fn tick_keep(&mut self, who: &[u8], input: Input) {
        self.place();
        let s = st(&mut self.e);
        for i in 0..3 {
            if usize::from(i) < s.players.len() {
                s.players[slot(i)].invulnerable = 600;
            }
        }
        let mut inputs = [Input::default(); 3];
        for &i in who {
            inputs[usize::from(i)] = input;
        }
        self.e.step(&inputs);
        self.ticks += 1;
        for ev in self.e.events() {
            self.log.push((self.ticks, ev.clone()));
        }
    }

    /// `walk_for` with `tick_keep`: the hit points stay as a test set them.
    pub(super) fn play_keep(&mut self, who: &[u8], presses: &str, tail: u32) {
        let base = self.depth();
        for (i, p) in presses.chars().enumerate() {
            let mut waited = 0;
            self.tick_keep(who, Input::default());
            self.tick_keep(who, press(p == 'B'));
            while usize::from(self.depth()) < usize::from(base) + i + 1 {
                self.tick_keep(who, Input::default());
                waited += 1;
                assert!(waited < 300, "the press {p} at {i} is never taken");
            }
        }
        for _ in 0..tail {
            self.tick_keep(who, Input::default());
        }
    }

    pub(super) fn smash_kill(&mut self) {
        self.play_keep(&[0], "B", 10);
    }
}

pub(super) fn fills(r: &Rig, who: u8) -> Vec<(u32, u32, bool)> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::GaugeFilled {
                player,
                amount,
                value,
                full,
                ..
            } if *player == slot(who) => Some((*amount, *value, *full)),
            _ => None,
        })
        .collect()
}

pub(super) fn heals(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Healed {
                amount,
                source: Some(_),
                ..
            } => Some(*amount),
            _ => None,
        })
        .collect()
}

/// The damage of every `Hit` the rig saw, in order.
fn hit_damages(r: &Rig) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit { damage, .. } => Some(*damage),
            _ => None,
        })
        .collect()
}

pub(super) fn deaths(r: &Rig) -> usize {
    r.log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::Died { .. }))
        .count()
}

pub(super) fn hp_of(r: &mut Rig, who: u8) -> u32 {
    st(&mut r.e).players[slot(who)].hp
}

pub(super) fn bar_of(r: &mut Rig, who: u8) -> u32 {
    st(&mut r.e).players[slot(who)].combat.weapon_gauge
}

#[test]
fn a_smash_kill_raises_one_soul() {
    let mut r = arena(&setup(5), 1, &[1], 5);
    let step_fill = st(&mut r.e).players[ME].combat.gauge_step_fill;
    r.smash_kill();
    // In the kill's own tick, in order: the death, the heal, the fill.
    let tick = r
        .log
        .iter()
        .find_map(|(t, e)| matches!(e, DomainEvent::Died { .. }).then_some(*t))
        .expect("the foe died");
    let kinds: Vec<&str> = r
        .log
        .iter()
        .filter(|(t, _)| *t == tick)
        .filter_map(|(_, e)| match e {
            DomainEvent::Died { .. } => Some("died"),
            DomainEvent::GaugeFilled { .. } => Some("fill"),
            DomainEvent::Healed { .. } => Some("heal"),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, ["died", "heal", "fill"]);
    assert_eq!(fills(&r, 0), [(5, 5, false)]);
    assert_eq!(heals(&r), [50]);
    assert_eq!(hp_of(&mut r, 0), 550);
    assert_eq!(bar_of(&mut r, 0), 5);
    assert_eq!(
        st(&mut r.e).players[ME].combat.gauge_step_fill,
        step_fill,
        "the soul is no step fill"
    );
}

#[test]
fn only_a_smash_kill_of_the_players_own_combo_harvests() {
    // A normal step's kill.
    let mut r = arena(&setup(5), 1, &[1], 5);
    r.play_keep(&[0], "A", 10);
    assert_eq!(deaths(&r), 1);
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty(), "an A step");
    assert_eq!((hp_of(&mut r, 0), bar_of(&mut r, 0)), (500, 0));

    // A smash hit that leaves the foe standing.
    let mut r = arena(&setup(5), 1, &[MAX], 5);
    r.smash_kill();
    assert_eq!(deaths(&r), 0);
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty());

    // A companion's swing: the owner changed after the swing began.
    let mut r = arena(&setup(5), 1, &[1], 5);
    r.play_keep(&[0], "B", 0);
    {
        let s = st(&mut r.e);
        let mut c = s.enemies[0].clone();
        c.id = EntityId(s.next_id);
        s.next_id += 1;
        s.runs[0].owner = c.id;
        s.companions.push(c);
    }
    for _ in 0..40 {
        r.tick_keep(&[0], Input::default());
    }
    assert_eq!(deaths(&r), 1, "the companion's swing killed it");
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty(), "companion");

    // A lingering area's kill: the swing's box is too small to reach, the area does.
    let area = |radius: u32| {
        json!({ "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "linger": { "anchor": "place", "ticks": 30, "rate_ticks": 5,
                          "shape": { "type": "circle", "radius": 38_400 }, "damage_pct": 50 },
              "hit_box": { "type": "circle", "radius": radius,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] })
    };
    let control = setup(5).attack("B", area(12_000));
    let mut r = arena(&control, 1, &[1], 5);
    r.smash_kill();
    assert_eq!(fills(&r, 0).len(), 1, "the swing's own kill harvests");
    let linger = setup(5).attack("B", area(1));
    let mut r = arena(&linger, 1, &[1], 5);
    r.play_keep(&[0], "B", 60);
    assert_eq!(deaths(&r), 1, "the area killed it");
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty(), "an area");
}

#[test]
fn the_effect_comes_from_the_effective_weapon() {
    // The style's harvest on a base naming none: a soul (the first test). Another smash effect
    // of the style: none.
    let stun = json!({ "type": "smash_effect", "effect": { "type": "stun", "ticks": 10 } });
    let other = Setup::new(vec![soul_gauge(5), stun])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = arena(&other, 1, &[1], 5);
    assert!(!has_harvest(&mut r));
    r.smash_kill();
    assert_eq!(deaths(&r), 1);
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty());

    // A style with no effect at all plays as before, no flag.
    let none = Setup::new(vec![soul_gauge(5)])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = arena(&none, 1, &[1], 5);
    assert!(!has_harvest(&mut r));
    r.smash_kill();
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty());

    let mut r = arena(&setup(5), 1, &[1], 5);
    assert!(has_harvest(&mut r));
}

#[test]
fn the_bundled_trial_names_no_harvest_but_the_rules_ship_the_soul_heal() {
    let world =
        crate::sim::World::for_test(crate::run_content::RunContent::bundled().trial().clone());
    // The bundled trial plays the Sword: nothing in it names a harvest smash; the rules key is
    // the pack's own (1), read by the Giant Scythe.
    assert!(!world.has_harvest);
    assert_eq!(world.tuning.harvest_heal_pct, 1);
}

#[test]
fn the_heal() {
    // Floored: 5 percent of 99 is 4.
    let mut r = arena(&setup(5), 1, &[1], 5);
    {
        let p = &mut st(&mut r.e).players[ME];
        (p.max_hp, p.hp) = (99, 50);
    }
    r.smash_kill();
    assert_eq!(heals(&r), [4]);

    // Capped at the most; the event says what was healed.
    let mut r = arena(&setup(5), 1, &[1], 5);
    st(&mut r.e).players[ME].hp = 990;
    r.smash_kill();
    assert_eq!(heals(&r), [10]);
    assert_eq!(hp_of(&mut r, 0), 1_000);

    // No key: no heal, the fill stays.
    let mut r = arena(&setup(5), 1, &[1], 0);
    r.smash_kill();
    assert!(heals(&r).is_empty());
    assert_eq!(fills(&r, 0), [(5, 5, false)]);

    // A key whose share floors to nothing still reports the heal, of 0.
    let mut r = arena(&setup(5), 1, &[1], 1);
    {
        let p = &mut st(&mut r.e).players[ME];
        (p.max_hp, p.hp) = (99, 50);
    }
    r.smash_kill();
    assert_eq!(heals(&r), [0]);

    // The party percent scales damage, never a heal or a fill.
    let party = setup(5).rule("party_damage_pct", json!([100, 80, 60]));
    let mut r = arena(&party, 3, &[1], 5);
    r.play_keep(&[0], "B", 10);
    assert_eq!(heals(&r), [50]);
    assert_eq!(fills(&r, 0), [(5, 5, false)]);
}

#[test]
fn a_downed_killer_gets_neither() {
    let mut r = arena(&setup(5), 2, &[1], 5);
    r.play_keep(&[0], "B", 0);
    st(&mut r.e).players[slot(0)].hp = 0;
    for _ in 0..40 {
        r.tick_keep(&[0], Input::default());
    }
    // The kill still counts: the `Died` stays, with no soul.
    assert_eq!(deaths(&r), 1, "the downed player's swing still killed it");
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty());
    assert_eq!(bar_of(&mut r, 0), 0);
}

#[test]
fn the_fill() {
    // Up to the bar's maximum, never past it.
    let mut r = arena(&setup(5), 1, &[1], 5);
    st(&mut r.e).players[ME].combat.weapon_gauge = 98;
    r.smash_kill();
    assert_eq!(fills(&r, 0), [(2, 100, true)]);

    // No gauge, or no `per_soul`: the heal alone.
    let bare = Setup::new(vec![harvest()])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = arena(&bare, 1, &[1], 5);
    r.smash_kill();
    assert!(fills(&r, 0).is_empty());
    assert_eq!(heals(&r), [50]);
    let mut r = arena(&setup(0), 1, &[1], 5);
    r.smash_kill();
    assert!(fills(&r, 0).is_empty());
    assert_eq!(heals(&r), [50]);

    // The smash's own cap holds the hits' fill, not the soul's.
    let mut g = soul_gauge(5);
    g["per_smash_hit"] = json!(1);
    g["smash_cap"] = json!(1);
    let capped = Setup::new(vec![g, harvest()])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = arena(&capped, 1, &[1], 5);
    r.smash_kill();
    assert!(
        fills(&r, 0).iter().any(|f| f.0 == 5),
        "the soul's 5: {:?}",
        fills(&r, 0)
    );
    assert!(st(&mut r.e).players[ME].combat.gauge_step_fill <= 1);
}

#[test]
fn one_soul_a_kill() {
    // Two foes killed by one swing: two souls.
    let mut r = arena(&setup(5), 1, &[1, 1], 5);
    r.smash_kill();
    assert_eq!(fills(&r, 0), [(5, 5, false), (5, 10, false)]);
    assert_eq!(heals(&r), [50, 50]);

    // One foe in the reach of two players' swings in one tick: both swings land, the second one
    // kills, and one soul rises in all. The foe's hit points are one more than a hit deals, found
    // by a probe of the same swing on a foe that survives it.
    let mut probe = arena(&setup(5), 2, &[MAX], 5);
    probe.play_keep(&[0], "B", 10);
    let one_hit = hit_damages(&probe)[0];
    let mut r = arena(&setup(5), 2, &[one_hit + 1], 5);
    r.play_keep(&[0, 1], "B", 10);
    let landed = hit_damages(&r);
    assert_eq!(landed.len(), 2, "both swings reached the foe: {landed:?}");
    assert!(
        landed[0] <= one_hit && landed[0] < one_hit + 1,
        "the first left it standing"
    );
    assert_eq!(deaths(&r), 1);
    assert_eq!(fills(&r, 0).len() + fills(&r, 1).len(), 1);

    // A hit that itself kills a foe below the cull's share: one soul, not one from the hit and
    // one from the cull.
    let cull = json!({ "type": "cull", "threshold": { "pct": 15 }, "steps": "smashes",
                       "effects": [] });
    let s = Setup::new(vec![soul_gauge(5), cull, harvest()])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = arena(&s, 1, &[1], 5);
    r.smash_kill();
    assert_eq!(fills(&r, 0), [(5, 5, false)]);
    assert_eq!(heals(&r), [50]);
}

fn full_gauge_cull(threshold: Value, harvests: bool, fill: Option<u32>) -> Setup {
    let effects: Vec<Value> = fill
        .map(|n| json!({ "type": "gauge_fill_pct", "pct": n }))
        .into_iter()
        .collect();
    let cull = json!({ "type": "cull", "threshold": threshold, "full_gauge": true,
                       "effects": effects });
    let mut kinds = vec![soul_gauge(5), cull];
    if harvests {
        kinds.push(harvest());
    }
    Setup::new(kinds).smash_effect(Value::Null).unchecked()
}

fn culled_ids(r: &Rig) -> usize {
    r.log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::Culled { .. }))
        .count()
}

#[test]
fn the_full_gauge_attack_harvests_what_it_culls() {
    let hps = [MAX / 10, MAX / 5];
    for threshold in [json!({ "pct": 15 }), json!({ "max_pct": 15 })] {
        let mut r = arena(&full_gauge_cull(threshold.clone(), true, None), 1, &hps, 5);
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        r.smash_kill();
        assert_eq!(culled_ids(&r), 1, "{threshold}: the 10 percent foe only");
        // The spend zeroed the bar; the one soul refills it.
        assert_eq!(fills(&r, 0), [(5, 5, false)], "{threshold}");
        assert_eq!(heals(&r), [50], "{threshold}");

        let mut r = arena(&full_gauge_cull(threshold.clone(), false, None), 1, &hps, 5);
        st(&mut r.e).players[ME].combat.weapon_gauge = 100;
        r.smash_kill();
        assert_eq!(culled_ids(&r), 1);
        assert!(
            fills(&r, 0).is_empty() && heals(&r).is_empty(),
            "no harvest named"
        );
    }
}

#[test]
fn the_cull_fills_before_the_soul() {
    let s = full_gauge_cull(json!({ "pct": 15 }), true, Some(2));
    let mut r = arena(&s, 1, &[MAX / 10], 5);
    st(&mut r.e).players[ME].combat.weapon_gauge = 100;
    r.smash_kill();
    assert_eq!(fills(&r, 0), [(2, 2, false), (5, 7, false)]);
}

#[test]
fn only_the_killers_own_gauge_and_hit_points_move() {
    let mut r = arena(&setup(5), 2, &[1], 5);
    r.lead = 1;
    r.play_keep(&[1], "B", 10);
    assert_eq!(fills(&r, 1), [(5, 5, false)]);
    assert!(fills(&r, 0).is_empty());
    assert_eq!((hp_of(&mut r, 1), bar_of(&mut r, 1)), (550, 5));
    assert_eq!((hp_of(&mut r, 0), bar_of(&mut r, 0)), (500, 0));
}

#[test]
fn an_elite_harvests_the_boss_and_its_part_do_not() {
    let mut r = arena(&setup(5), 1, &[1], 5);
    make_elite(&mut r, 0);
    r.smash_kill();
    assert_eq!(fills(&r, 0), [(5, 5, false)], "an elite");

    for part in [false, true] {
        let mut r = boss_rig(&setup(5), 24, 1, 0, 0);
        r.boss.as_mut().expect("a boss").part = part;
        set_heal(&mut r, 5);
        r.tick_keep(&[0], Input::default());
        r.boss = None;
        let b = st(&mut r.e).boss.as_mut().expect("a boss");
        b.hp = 1;
        b.parts[0].hp = 1;
        r.play_keep(&[0], "B", 20);
        assert!(
            fills(&r, 0).is_empty(),
            "the boss or its part (part {part})"
        );
        assert!(heals(&r).is_empty());
    }
}

/// What a script leaves: the events, the final hash and the rng streams.
fn played(setup: &Setup, hps: &[u32]) -> (Vec<(u32, DomainEvent)>, u64, String) {
    let mut r = arena(setup, 1, hps, 5);
    r.play_keep(&[0], "AB", 0);
    for _ in 0..600 {
        if r.depth() == 0 {
            break;
        }
        r.tick_keep(&[0], Input::default());
    }
    r.play_keep(&[0], "B", 30);
    (
        r.log.clone(),
        r.e.state_hash(),
        format!("{:?}", st(&mut r.e).rng),
    )
}

#[test]
fn a_soul_needs_no_state_and_draws_no_rng() {
    let mut r = arena(&setup(5), 1, &[1], 5);
    r.smash_kill();
    assert_eq!(fills(&r, 0).len(), 1);
    let mut b = restored_rig(&r, &setup(5));
    set_heal(&mut b, 5);
    assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored");
    for tick in 0..40 {
        r.tick_keep(&[0], Input::default());
        b.tick_keep(&[0], Input::default());
        assert_eq!(r.e.state_hash(), b.e.state_hash(), "restored, tick {tick}");
    }
    // The four streams are those of the same script with the effect unnamed.
    let named = played(&setup(5), &[1]);
    let none = Setup::new(vec![soul_gauge(5)])
        .smash_effect(Value::Null)
        .unchecked();
    let unnamed = played(&none, &[1]);
    assert_eq!(named.2, unnamed.2, "the same streams");
}

#[test]
fn a_style_naming_harvest_plays_as_before_until_a_kill() {
    let none = Setup::new(vec![soul_gauge(5)])
        .smash_effect(Value::Null)
        .unchecked();
    let base = played(&none, &[MAX]);
    assert!(!base.0.is_empty());
    let named = played(&setup(5), &[MAX]);
    assert_eq!(named, base, "no kill, no difference");
}

#[test]
fn a_base_trees_harvest_counts_until_a_style_replaces_it() {
    // The base tree names harvest, the style none: a soul. The pack check lets both names load.
    let base = Setup::new(vec![soul_gauge(5)]).smash_effect(json!({ "type": "harvest" }));
    let mut r = arena(&base, 1, &[1], 5);
    assert!(has_harvest(&mut r));
    r.smash_kill();
    assert_eq!(fills(&r, 0), [(5, 5, false)]);
    assert_eq!(heals(&r), [50]);

    // The style's own smash effect replaces the base's: no soul, though the flag is still set
    // by the base tree.
    let stun = json!({ "type": "smash_effect", "effect": { "type": "stun", "ticks": 10 } });
    let replaced = Setup::new(vec![soul_gauge(5), stun]).smash_effect(json!({ "type": "harvest" }));
    let mut r = arena(&replaced, 1, &[1], 5);
    r.smash_kill();
    assert_eq!(deaths(&r), 1);
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty());
}

/// A smash lands on a foe that survives it; then the foe is left at 1 hit point and `rune` or a
/// queued repeat finishes it. The swing never hits the foe again, so only that other hit kills.
fn late_kill(setup: &Setup, rune: bool) -> Rig {
    let mut r = arena(setup, 1, &[MAX], 5);
    if rune {
        st(&mut r.e).players[ME]
            .runes
            .push(crate::sim::state::HeldRune {
                rune: crate::rune::Rune::Explosion,
                cooldown_left: 0,
            });
    }
    r.tick_keep(&[0], Input::default());
    r.tick_keep(&[0], press(true));
    let mut waited = 0;
    while hit_damages(&r).is_empty() {
        r.tick_keep(&[0], Input::default());
        waited += 1;
        assert!(waited < 60, "the swing never landed");
    }
    r.hps = vec![1];
    for _ in 0..90 {
        r.tick_keep(&[0], Input::default());
    }
    r
}

#[test]
fn a_rune_kill_and_a_repeat_kill_never_harvest() {
    // A rune's hit: the rune hit landed, the foe died, no soul.
    let mut r = late_kill(&setup(5), true);
    assert!(
        r.log
            .iter()
            .any(|(_, e)| matches!(e, DomainEvent::Hit { rune: Some(_), .. })),
        "a rune hit landed"
    );
    assert_eq!(deaths(&r), 1, "the rune killed it");
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty(), "a rune");
    assert_eq!((hp_of(&mut r, 0), bar_of(&mut r, 0)), (500, 0));

    // A queued repeat's hit: the same.
    let repeat = json!({ "type": "repeat", "step": "smashes", "after_ticks": 10,
        "repeat_pct": 50, "anchor": "hit_list" });
    let with_repeat = Setup::new(vec![soul_gauge(5), harvest(), repeat])
        .smash_effect(Value::Null)
        .unchecked();
    let mut r = late_kill(&with_repeat, false);
    assert!(hit_damages(&r).len() >= 2, "the repeat landed");
    assert_eq!(deaths(&r), 1, "the repeat killed it");
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty(), "a repeat");
    assert_eq!((hp_of(&mut r, 0), bar_of(&mut r, 0)), (500, 0));
}

#[test]
fn a_shrine_takes_no_hit_and_gives_no_soul() {
    let mut r = arena(&setup(5), 1, &[1], 5);
    st(&mut r.e).enemies[0].shrine = Some(Box::new(crate::sim::state::ShrineState {
        fight: None,
        guardians: vec![],
    }));
    r.smash_kill();
    assert!(
        hit_damages(&r).is_empty(),
        "the hit passes through a shrine"
    );
    assert_eq!(deaths(&r), 0);
    assert!(fills(&r, 0).is_empty() && heals(&r).is_empty());
}
