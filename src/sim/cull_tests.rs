//! The cull (ADR-SIM-9 points 4 to 7, ADR-SIM-5 point 9, ADR-SIM-8): a hit of a player's own combo
//! swing that the style's selector names finishes a regular enemy below a share of its maximum
//! hit points, read before the hit. Every number is a test value, not content. The tests are a
//! child of `down_tests` and play on its rig, which they patch only to set each foe's hit points.

use super::*;
use crate::sim::world::{CullGrant, cull_fold};

/// Maximum hit points of every foe: one permille is 10 000, far above any hit of the rig.
const MAX: u32 = 10_000_000;

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "step_cap": 1,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } })
}

fn cull(threshold: Value, steps: Option<Value>, full: bool, effects: Vec<Value>) -> Value {
    let mut k = json!({ "type": "cull", "threshold": threshold, "effects": effects });
    if let Some(steps) = steps {
        k["steps"] = steps;
    }
    if full {
        k["full_gauge"] = json!(true);
    }
    k
}

/// A cull on the smash steps by the live gauge share `pct`.
fn on_smashes(pct: u32, effects: Vec<Value>) -> Setup {
    plain(cull(
        json!({ "max_pct": pct }),
        Some(smashes()),
        false,
        effects,
    ))
}

/// The style names a gauge that never fills, and `kind`; the smash has no effect of its own.
fn plain(kind: Value) -> Setup {
    Setup::new(vec![gauge(), kind]).smash_effect(Value::Null)
}

/// A rig whose foes stand at `hps` hit points (out of `MAX`), the lead's gauge at `bar`.
fn crowd(setup: &Setup, players: u8, hps: &[u32], bar: u32) -> Rig {
    let mut r = rig_party(setup, u32::try_from(hps.len()).unwrap(), players);
    r.hps = hps.to_vec();
    for f in &mut st(&mut r.e).enemies {
        f.max_hp = MAX;
    }
    st(&mut r.e).players[ME].combat.weapon_gauge = bar;
    r
}

/// `n` thousandths of the maximum.
fn permille(n: u32) -> u32 {
    MAX / 1000 * n
}

fn culled(r: &Rig) -> Vec<EntityId> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Culled { target, .. } => Some(*target),
            _ => None,
        })
        .collect()
}

fn died(r: &Rig, id: EntityId) -> Option<Option<EntityId>> {
    r.log.iter().find_map(|(_, e)| match e {
        DomainEvent::Died { entity, killer, .. } if *entity == id => Some(*killer),
        _ => None,
    })
}

fn hit_on(r: &Rig, id: EntityId) -> Vec<u32> {
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit { target, damage, .. } if *target == id => Some(*damage),
            _ => None,
        })
        .collect()
}

fn vulnerable(r: &mut Rig, id: EntityId, pct: u16, ticks: u32) {
    let s = st(&mut r.e);
    let me = s.players.id(ME);
    let i = s.enemies.iter().position(|f| f.id == id).expect("a foe");
    s.add_status(
        crate::sim::entity::Who::Enemy(i),
        StatusKind::Vulnerable,
        me,
        pct,
        ticks,
        &mut Vec::new(),
    );
}

fn culls_at(setup: &Setup, hp: u32, bar: u32, presses: &str) -> bool {
    let mut r = crowd(setup, 1, &[hp], bar);
    r.walk(presses, 10);
    !culled(&r).is_empty()
}

#[test]
fn a_smash_culls_below_the_gauge_share() {
    let setup = on_smashes(20, vec![]);
    let mut r = crowd(&setup, 1, &[permille(190)], 100 - 1);
    // A bar of 99 reads 99 percent of 20: 19.8, so 19 of 100 is below it.
    r.walk("B", 10);
    let id = r.foes[0];
    let me = st(&mut r.e).players.id(ME);
    assert_eq!(culled(&r), vec![id]);
    assert_eq!(died(&r, id), Some(Some(me)), "credited to the player");
    let order: Vec<&str> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit { target, .. } if *target == id => Some("hit"),
            DomainEvent::Died { entity, .. } if *entity == id => Some("died"),
            DomainEvent::Culled { .. } => Some("culled"),
            _ => None,
        })
        .collect();
    // The swing's own hit, then the finish (the hit points that were left), then the death.
    assert_eq!(order, ["hit", "hit", "died", "culled"]);
    // A full bar plays the full-gauge attack, the combo slot's B step, which `smashes` names too
    // and which reads the bar as full: the same share.
    assert!(culls_at(&setup, permille(190), 100, "B"));
    assert!(!culls_at(&setup, permille(210), 100, "B"));
}

#[test]
fn the_share_follows_the_live_gauge() {
    let setup = on_smashes(20, vec![]);
    // A bar of 50 reads 10 percent: 9 of 100 is culled, 10 (equal) and 11 are not.
    assert!(culls_at(&setup, permille(99), 50, "B"));
    assert!(!culls_at(&setup, permille(100), 50, "B"));
    assert!(!culls_at(&setup, permille(110), 50, "B"));
    // An empty bar culls nothing.
    assert!(!culls_at(&setup, permille(1), 0, "B"));
    // The exact form `hp * max * 100 < max_hp * G * M`: 99 against 100 at a bar of 50.
    assert!(culls_at(&setup, permille(199) / 2, 50, "B") == (permille(199) / 2 < permille(100)));
}

#[test]
fn a_fixed_share_ignores_the_gauge() {
    let setup = plain(cull(json!({ "pct": 15 }), None, true, vec![]));
    assert!(
        culls_at(&setup, permille(149), 100, "B"),
        "the X culls at 14.9"
    );
    assert!(
        !culls_at(&setup, permille(150), 100, "B"),
        "equal is not below"
    );
    assert!(
        !culls_at(&setup, permille(10), 50, "B"),
        "a plain smash has no selector"
    );
}

#[test]
fn the_full_gauge_attack_reads_the_bar_as_full() {
    let setup = plain(cull(
        json!({ "max_pct": 20 }),
        Some(smashes()),
        true,
        vec![],
    ));
    // The X zeroes the bar at the press, yet reads it as full: 19 of 100 is below 20.
    assert!(culls_at(&setup, permille(190), 100, "B"));
    assert!(!culls_at(&setup, permille(210), 100, "B"));
    // A normal smash at a bar of 50 reads 10 percent.
    assert!(!culls_at(&setup, permille(190), 50, "B"));
}

#[test]
fn only_a_selected_smash_hit_culls() {
    let setup = on_smashes(20, vec![]);
    assert!(culls_at(&setup, permille(10), 100 - 1, "B"), "control");
    assert!(
        !culls_at(&setup, permille(10), 100 - 1, "A"),
        "a normal step"
    );
    // A smash the selector does not name: only the path AB is named.
    let one = plain(cull(
        json!({ "max_pct": 20 }),
        Some(path("AB")),
        false,
        vec![],
    ));
    assert!(!culls_at(&one, permille(10), 99, "B"));
    assert!(culls_at(&one, permille(10), 99, "AB"));
}

#[test]
fn only_a_regular_enemy_is_culled() {
    let setup = on_smashes(20, vec![]);
    let mut r = crowd(&setup, 1, &[permille(1)], 99);
    make_elite(&mut r, 0);
    r.walk("B", 10);
    assert!(culled(&r).is_empty(), "an elite is never culled");
    assert_eq!(died(&r, r.foes[0]), None, "and loses the hit's damage only");
    assert!(!hit_on(&r, r.foes[0]).is_empty());
}

#[test]
fn a_culled_kill_is_a_normal_kill() {
    let setup = on_smashes(20, vec![]);
    let mut r = crowd(&setup, 2, &[permille(10), permille(500)], 99);
    r.at = vec![REACH, REACH];
    r.walk("B", 10);
    let (a, b) = (r.foes[0], r.foes[1]);
    assert_eq!(culled(&r), vec![a]);
    let me = st(&mut r.e).players.id(ME);
    assert_eq!(died(&r, a), Some(Some(me)));
    assert_eq!(died(&r, b), None);
    assert!(
        st(&mut r.e).enemies.iter().all(|f| f.id != a),
        "gone at the tick's end"
    );
    assert_eq!(st(&mut r.e).players[slot(1)].combat.weapon_gauge, 0);
}

/// A hit that itself kills an enemy below the share is a cull too: one `Culled`, one `Died`, the
/// effects once (the plan: culled or finished by the hit alike).
#[test]
fn a_hit_that_kills_below_the_share_still_culls() {
    let setup = on_smashes(20, vec![json!({ "type": "gauge_fill_pct", "pct": 2 })]);
    let mut r = crowd(&setup, 1, &[1], 50);
    r.walk("B", 10);
    let id = r.foes[0];
    assert_eq!(culled(&r), vec![id]);
    let deaths = r
        .log
        .iter()
        .filter(|(_, e)| matches!(e, DomainEvent::Died { entity, .. } if *entity == id))
        .count();
    assert_eq!(deaths, 1);
    assert_eq!(
        hit_on(&r, id).len(),
        1,
        "no second hit: the swing's own killed it"
    );
    assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 52);
}

#[test]
fn a_party_percent_does_not_save_it() {
    let setup = on_smashes(20, vec![]);
    for players in [2, 3] {
        let mut r = crowd(&setup, players, &[permille(10)], 99);
        r.walk("B", 10);
        assert!(died(&r, r.foes[0]).is_some(), "{players} players");
        assert_eq!(culled(&r).len(), 1);
    }
}

fn elite_bonus() -> Vec<Value> {
    vec![json!({ "type": "elite_bonus", "below_pct": 30, "bonus_pct": 50 })]
}

fn elite_hit(setup: &Setup, share: u32, bar: u32, vuln: bool) -> u32 {
    let mut r = crowd(setup, 1, &[permille(share)], bar);
    make_elite(&mut r, 0);
    if vuln {
        let id = r.foes[0];
        vulnerable(&mut r, id, 20, 1_000);
    }
    r.walk("B", 10);
    *hit_on(&r, r.foes[0]).first().expect("a hit")
}

#[test]
fn elite_bonus_and_x_elite_pct() {
    let setup = on_smashes(20, elite_bonus());
    let plain_hit = elite_hit(&setup, 310, 99, false);
    assert_eq!(elite_hit(&setup, 290, 99, false), plain_hit * 150 / 100);
    assert_eq!(
        elite_hit(&setup, 300, 99, false),
        plain_hit,
        "equal is not below"
    );

    let x = |effects| {
        plain(cull(
            json!({ "max_pct": 20 }),
            Some(smashes()),
            true,
            effects,
        ))
    };
    let x_pct = json!({ "type": "x_elite_pct", "pct": 100 });
    let control = elite_hit(&x(vec![]), 500, 100, true);
    let near = |got: u32, want: u32| got.abs_diff(want) <= 2;
    assert!(near(
        elite_hit(&x(vec![x_pct.clone()]), 500, 100, true),
        control * 2
    ));
    let both = [elite_bonus(), vec![x_pct.clone()]].concat();
    assert!(near(
        elite_hit(&x(both.clone()), 290, 100, true),
        control * 250 / 100
    ));
    // Without a Vulnerable status, or on a plain smash, the X percent adds nothing.
    assert!(near(
        elite_hit(&x(vec![x_pct.clone()]), 500, 100, false),
        elite_hit(&x(vec![]), 500, 100, false)
    ));
    let plain_smash = plain(cull(
        json!({ "max_pct": 20 }),
        Some(smashes()),
        true,
        vec![x_pct],
    ));
    assert!(near(
        elite_hit(&plain_smash, 500, 99, true),
        elite_hit(&x(vec![]), 500, 99, true)
    ));
    // A regular enemy is never scaled.
    let mut r = crowd(&setup, 1, &[permille(500)], 99);
    r.walk("B", 10);
    let mut c = crowd(&on_smashes(20, vec![]), 1, &[permille(500)], 99);
    c.walk("B", 10);
    assert_eq!(hit_on(&r, r.foes[0]), hit_on(&c, c.foes[0]));
}

#[test]
fn x_vulnerable_pct_raises_the_x_only() {
    let with = |xv: u32| {
        plain(cull(
            json!({ "max_pct": 20 }),
            Some(smashes()),
            true,
            vec![json!({ "type": "x_vulnerable_pct", "pct": xv })],
        ))
    };
    let at = |setup: &Setup, share: u32, bar: u32, vuln: bool| {
        let mut r = crowd(setup, 1, &[permille(share)], bar);
        if vuln {
            let id = r.foes[0];
            vulnerable(&mut r, id, 20, 1_000);
        }
        r.walk("B", 10);
        !culled(&r).is_empty()
    };
    let s = with(30);
    assert!(at(&s, 280, 100, true), "the X culls a vulnerable foe at 28");
    assert!(!at(&s, 280, 100, false), "not an un-vulnerable one");
    assert!(!at(&s, 280, 99, true), "a plain smash reads 19.8 percent");
    assert!(!at(&s, 310, 100, true));
    // Never lowers the threshold's share.
    assert!(at(&with(10), 150, 100, true));
}

#[test]
fn a_culled_kill_fills_the_gauge_at_once() {
    let fill = vec![json!({ "type": "gauge_fill_pct", "pct": 2 })];
    let setup = on_smashes(20, fill);
    // The second foe is culled only because the first one's kill raised the bar to 52.
    let mut r = crowd(&setup, 1, &[permille(90), permille(103)], 50);
    r.walk("B", 10);
    assert_eq!(culled(&r), r.foes);
    let fills: Vec<(u32, u32)> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::GaugeFilled { amount, value, .. } => Some((*amount, *value)),
            _ => None,
        })
        .collect();
    assert_eq!(fills, vec![(2, 52), (2, 54)]);
    assert_eq!(st(&mut r.e).players[ME].combat.gauge_step_fill, 0);
    let mut alone = crowd(&setup, 1, &[permille(103)], 50);
    alone.walk("B", 10);
    assert!(culled(&alone).is_empty(), "without the first it stays");
    // Never past the bar.
    let mut r = crowd(&setup, 1, &[permille(1)], 99);
    r.walk("B", 10);
    assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 100);
}

/// The enemy radius in pixels.
fn radius_px(r: &mut Rig) -> i32 {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    world.defs.agent(state.enemies[0].def).radius.0 / Fx::px(1).0
}

#[test]
fn kill_vulnerable_marks_the_crowd() {
    let effect =
        vec![json!({ "type": "kill_vulnerable", "radius_px": 48, "pct": 20, "ticks": 120 })];
    let setup = on_smashes(20, effect);
    let mut r = crowd(
        &setup,
        1,
        &[permille(10), permille(500), permille(500), permille(500)],
        99,
    );
    let rad = radius_px(&mut r);
    r.at = vec![REACH, REACH + 48 + rad, REACH + 49 + rad, REACH + 400];
    r.walk("B", 6);
    let ids = r.foes.clone();
    assert_eq!(culled(&r), vec![ids[0]]);
    let marks = |r: &mut Rig, id: EntityId| {
        st(&mut r.e)
            .enemies
            .iter()
            .find(|f| f.id == id)
            .map(|f| {
                f.statuses
                    .iter()
                    .filter(|x| x.kind == StatusKind::Vulnerable)
                    .map(|x| (x.value_pct, x.stacks, x.remaining))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let near = marks(&mut r, ids[1]);
    assert!(
        matches!(near.as_slice(), [(20, 1, t)] if (100..=120).contains(t)),
        "{near:?}"
    );
    assert!(marks(&mut r, ids[2]).is_empty(), "one pixel out");
    assert!(marks(&mut r, ids[3]).is_empty());
    let applied = r
        .log
        .iter()
        .filter(|(_, e)| {
            matches!(e, DomainEvent::StatusApplied { target, status, .. }
                if *target == ids[1] && *status == StatusKind::Vulnerable.id())
        })
        .count();
    assert_eq!(applied, 1);
}

#[test]
fn a_full_crowd() {
    let effect =
        vec![json!({ "type": "kill_vulnerable", "radius_px": 48, "pct": 20, "ticks": 120 })];
    let setup = plain(cull(json!({ "pct": 15 }), None, true, effect));
    let hps: Vec<u32> = (0..260)
        .map(|i| {
            if i % 2 == 0 {
                permille(100)
            } else {
                permille(500)
            }
        })
        .collect();
    let mut r = crowd(&setup, 1, &hps, 100);
    r.walk("B", 10);
    let c = culled(&r);
    assert_eq!(c.len(), 130);
    assert!(
        c.iter()
            .all(|id| r.foes.iter().position(|f| f == id).unwrap() % 2 == 0)
    );
}

#[test]
fn a_savepoint_before_a_cull_restores_it() {
    let setup = on_smashes(20, vec![json!({ "type": "gauge_fill_pct", "pct": 2 })]);
    let mut a = crowd(&setup, 1, &[permille(10)], 99);
    a.walk("A", 0);
    let mut b = restored_rig(&a, &setup);
    b.hps = a.hps.clone();
    a.walk("B", 20);
    b.walk("B", 20);
    assert_eq!(culled(&a).len(), 1);
    assert_eq!(culled(&a), culled(&b));
    assert_eq!(a.e.state_hash(), b.e.state_hash());
}

#[test]
fn no_attack_rng_is_drawn() {
    let with = on_smashes(20, vec![]);
    let none = plain(
        json!({ "type": "combo_tempo_pct", "max_stacks": 2, "effects": [
        { "type": "speed_pct", "pct": 5 }] }),
    );
    let mut a = crowd(&with, 1, &[permille(10)], 99);
    let mut b = crowd(&none, 1, &[permille(10)], 99);
    a.walk("B", 10);
    b.walk("B", 10);
    assert_eq!(culled(&a).len(), 1);
    assert!(culled(&b).is_empty());
    assert_eq!(st(&mut a.e).rng.attack, st(&mut b.e).rng.attack);
}

// ---- The grant ----

fn kind_of(v: Value) -> StyleKind {
    serde_json::from_value(v).expect("a style kind")
}

fn fold_all(kinds: &[Value]) -> Option<CullGrant> {
    let mut g = None;
    for k in kinds {
        cull_fold(&mut g, &kind_of(k.clone()));
    }
    g
}

#[test]
fn the_fold_keeps_replaces_and_clamps() {
    let first = cull(
        json!({ "max_pct": 20 }),
        Some(smashes()),
        false,
        vec![
            json!({ "type": "gauge_fill_pct", "pct": 2 }),
            json!({ "type": "x_vulnerable_pct", "pct": 30 }),
        ],
    );
    let g = fold_all(std::slice::from_ref(&first)).expect("a grant");
    assert_eq!(
        g.threshold,
        Some(crate::expertise::CullThreshold::MaxPct(20))
    );
    assert_eq!((g.gauge_fill_pct, g.x_vulnerable_pct), (Some(2), Some(30)));
    // A later level naming no threshold keeps it; one naming it replaces it.
    let later = json!({ "type": "cull", "effects": [
        { "type": "gauge_fill_pct", "pct": 5 }] });
    let g = fold_all(&[first.clone(), later]).expect("a grant");
    assert_eq!(
        g.threshold,
        Some(crate::expertise::CullThreshold::MaxPct(20))
    );
    // A listed effect replaces its own, an unlisted one stays.
    assert_eq!((g.gauge_fill_pct, g.x_vulnerable_pct), (Some(5), Some(30)));
    let swap = cull(json!({ "pct": 10 }), None, true, vec![]);
    let g = fold_all(&[first.clone(), swap]).expect("a grant");
    assert_eq!(g.threshold, Some(crate::expertise::CullThreshold::Pct(10)));
    assert!(g.full_gauge, "the flag stays on once named");
    assert_eq!(g.steps.len(), 1);
    // A later step selector adds to the list.
    let more = cull(json!({ "pct": 10 }), Some(path("AB")), false, vec![]);
    assert_eq!(fold_all(&[first, more]).unwrap().steps.len(), 2);
    // Every number past its bound clamps (ADR-SVC-1).
    let big = cull(
        json!({ "max_pct": 5000 }),
        Some(smashes()),
        false,
        vec![
            json!({ "type": "elite_bonus", "below_pct": 500, "bonus_pct": 5000 }),
            json!({ "type": "x_elite_pct", "pct": 5000 }),
            json!({ "type": "gauge_fill_pct", "pct": 500 }),
            json!({ "type": "x_vulnerable_pct", "pct": 500 }),
            json!({ "type": "kill_vulnerable", "radius_px": 5000, "pct": 5000, "ticks": 5000 }),
        ],
    );
    let g = fold_all(&[big]).expect("a grant");
    assert_eq!(
        g.threshold,
        Some(crate::expertise::CullThreshold::MaxPct(50))
    );
    assert_eq!(g.elite_bonus, Some((100, 1_000)));
    assert_eq!(
        (g.x_elite_pct, g.gauge_fill_pct, g.x_vulnerable_pct),
        (Some(1_000), Some(100), Some(50))
    );
    assert_eq!(g.kill_vulnerable, Some((240, 1_000, 300)));
    assert_eq!(fold_all(&[]), None);
}

#[test]
fn the_world_has_a_cull_only_when_a_style_names_one() {
    let mut r = rig(&Setup::new(vec![]), 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_cull);
    assert!(world.cull_of(state, ME).is_none());
    let mut r = rig(&on_smashes(20, vec![]), 1);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(world.has_cull);
    assert!(world.cull_of(state, ME).is_some());
}

#[test]
fn the_cull_follows_the_places_taken() {
    let setup = Setup::new(vec![gauge()]).level(
        0,
        vec![cull(
            json!({ "max_pct": 20 }),
            Some(smashes()),
            false,
            vec![],
        )],
    );
    let mut r = rig(&setup, 1);
    for (taken, named) in [(0usize, false), (1, true)] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert_eq!(world.cull_of(state, ME).is_some(), named, "{taken} places");
    }
}
