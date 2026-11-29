//! The drag (ADR-SIM-9): the ride's ram, the evade attack and a smash carry regular enemies,
//! elites, parts and the boss resist, the carried are held and dropped, `drop_down` knocks the
//! dropped down, and `min_carried` gates a repeat. A child of `down_tests`, using its rig; every
//! number is a test value, not content.

use super::*;

const ALL: [&str; 3] = ["ride", "evade_attack", "smash"];

fn held() -> Input {
    Input {
        evade: true,
        ..Input::default()
    }
}

/// The evade pressed and held, and the main press with it.
fn held_main() -> Input {
    Input {
        evade: true,
        main: true,
        ..Input::default()
    }
}

fn drag_json(cap: u32, forms: &[&str], drop_down: bool) -> Value {
    let effects = if drop_down {
        json!([{ "type": "drop_down" }])
    } else {
        json!([])
    };
    json!({ "type": "drag", "cap": cap, "forms": forms, "effects": effects })
}

fn repeat_json(step: Value, min_carried: Option<u32>) -> Value {
    let mut k = json!({ "type": "repeat", "step": step, "after_ticks": 20, "repeat_pct": 100,
        "anchor": "hit_list" });
    if let Some(n) = min_carried {
        k["min_carried"] = json!(n);
    }
    k
}

/// The Sword with the ride and a drag of `cap` with `forms` at the style level; upgrade 1 adds
/// `drop_down`, upgrade 2 raises the cap to 12.
fn pack(forms: &[&str], cap: u32) -> Setup {
    Setup::new(vec![drag_json(cap, forms, false)])
        .level(0, vec![drag_json(cap, forms, true)])
        .level(1, vec![drag_json(12, forms, false)])
        .unchecked()
        .ride(json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 }, "ends_on": ["stun"] }))
}

/// The same pack with no drag on the path.
fn plain() -> Setup {
    Setup::new(vec![])
        .unchecked()
        .ride(json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 }, "ends_on": ["stun"] }))
}

/// A rig of `foes` foes `16 + k` px ahead of every rider, each rider with two evade charges.
fn drag_rig(setup: &Setup, foes: u32, players: u8) -> Rig {
    let mut r = rig_party(setup, foes, players);
    r.at = (0..i32::try_from(foes).unwrap()).map(|k| 16 + k).collect();
    for i in 0..players {
        st(&mut r.e).players[slot(i)].evade_charges = 2;
    }
    places(&mut r, 0);
    r
}

fn listed_of(r: &mut Rig, who: u8) -> Vec<u32> {
    st(&mut r.e).players[slot(who)]
        .dragged
        .iter()
        .copied()
        .collect()
}

fn listed(r: &mut Rig) -> Vec<u32> {
    listed_of(r, 0)
}

/// The numbers of foes `range` of the rig.
fn ids(r: &Rig, range: std::ops::Range<usize>) -> Vec<u32> {
    r.foes[range].iter().map(|id| id.0).collect()
}

/// One tick that does not stand the foes again: they stay where the last tick left them. The
/// other enemies the world spawned are removed, as the rig's `place` does.
fn step(r: &mut Rig, input: Input) {
    step_all(r, [input, Input::default(), Input::default()]);
}

fn step_all(r: &mut Rig, inputs: [Input; 3]) {
    let s = st(&mut r.e);
    s.enemies.retain(|x| r.foes.contains(&x.id));
    for i in 0..3 {
        if let Some(me) = PlayerIdx::new(i) {
            if usize::from(i) < s.players.len() && s.players[me].hp > 0 {
                s.players[me].hp = 1_000_000;
            }
        }
    }
    r.e.step(&inputs);
    r.ticks += 1;
}

/// Ticks `input`, standing the foes each tick, until player 0 carries someone; the tick count.
fn until_carried(r: &mut Rig, input: Input) -> u32 {
    for k in 1..=60 {
        r.tick(input);
        if !listed(r).is_empty() {
            return k;
        }
    }
    panic!("nothing is carried in 60 ticks");
}

fn foe_at(r: &mut Rig, k: usize) -> (i32, i32) {
    let id = r.foes[k];
    let e = st(&mut r.e)
        .enemies
        .iter()
        .find(|e| e.id == id)
        .expect("the foe")
        .at;
    (e.x.0, e.y.0)
}

fn rider_at(r: &mut Rig) -> (i32, i32) {
    let at = st(&mut r.e).players[ME].at;
    (at.x.0, at.y.0)
}

/// What each foe lost to the tick that has just run.
fn lost(r: &mut Rig) -> Vec<u32> {
    let foes = r.foes.clone();
    st(&mut r.e)
        .enemies
        .iter()
        .filter(|f| foes.contains(&f.id))
        .map(|f| BIG - f.hp.min(BIG))
        .collect()
}

/// What one ram pulse takes off a foe (the ride tests' `ram_hit`).
const PULSE: u32 = 417;

// ---- T1: the forms ----

/// A grant without the ride form carries no one by the ram, though the ram damages: three pulses
/// of three foes (P+21, P+36, P+51), 417 each.
#[test]
fn a_ram_carries_only_when_the_ride_form_is_granted() {
    let mut r = drag_rig(&pack(&["evade_attack", "smash"], 8), 3, 1);
    for k in 0..60 {
        r.tick(held());
        assert!(listed(&mut r).is_empty(), "P+{k}");
    }
    assert_eq!(r.dealt, u64::from(3 * 3 * PULSE), "the ram still pulses");
    let mut g = drag_rig(&pack(&["ride"], 8), 3, 1);
    assert_eq!(until_carried(&mut g, held()), 22, "the first pulse, P+21");
    assert_eq!(listed(&mut g), ids(&g, 0..3));
}

/// A run with no drag on the path lists nothing and moves nothing, whatever it plays.
#[test]
fn no_grant_carries_nothing() {
    let mut r = drag_rig(&plain(), 3, 1);
    for k in 0..60 {
        r.tick(held());
        assert!(listed(&mut r).is_empty(), "P+{k}");
    }
    assert_eq!(r.dealt, u64::from(3 * 3 * PULSE));
}

/// Plays the evade attack: a ride of `ride_ticks` with the foes out of reach, then a main press;
/// the list of each tick after it, `ticks` ticks.
fn evade_attack(r: &mut Rig, ride_ticks: u32, ticks: u32) -> Vec<Vec<u32>> {
    let near = std::mem::take(&mut r.at);
    r.at = vec![FAR; near.len()];
    for _ in 0..ride_ticks {
        r.tick(held());
    }
    r.at = near;
    let mut out = Vec::new();
    r.tick(held_main());
    out.push(listed(r));
    for _ in 1..ticks {
        r.tick(Input::default());
        out.push(listed(r));
    }
    out
}

/// The evade attack carries only with its form; the same swing damages the same either way.
#[test]
fn an_evade_attack_carries_only_when_its_form_is_granted() {
    let mut without = drag_rig(&pack(&["ride", "smash"], 8), 3, 1);
    let lists = evade_attack(&mut without, 12, 60);
    assert!(lists.iter().all(Vec::is_empty), "no list: {lists:?}");
    let mut base = drag_rig(&plain(), 3, 1);
    evade_attack(&mut base, 12, 60);
    assert!(base.dealt > 0);
    assert_eq!(without.dealt, base.dealt, "the swing hits as ever");
    let mut with = drag_rig(&pack(&["evade_attack"], 8), 3, 1);
    let lists = evade_attack(&mut with, 12, 60);
    assert!(
        lists.iter().any(|l| *l == ids(&with, 0..3)),
        "carries: {lists:?}"
    );
    assert_eq!(with.dealt, base.dealt, "the swing hits as ever");
}

/// Plays a smash from the root, the foes standing in its reach, until it hits; the foes' places.
fn smash_once(r: &mut Rig) -> Vec<(i32, i32)> {
    r.tick(Input::default());
    for _ in 0..200 {
        let before = r.dealt;
        r.tick(press(true));
        if r.dealt > before {
            return (0..r.foes.len()).map(|k| foe_at(r, k)).collect();
        }
    }
    panic!("the smash never hits");
}

fn standing(r: &mut Rig) -> Vec<(i32, i32)> {
    let at = rider_at(r);
    let facing = st(&mut r.e).players[ME].facing;
    r.at.iter()
        .map(|&px| {
            let along = i64::from(Fx::px(px).0);
            let scale = i64::from(crate::trig::SCALE);
            (
                at.0 + i32::try_from(i64::from(facing.x) * along / scale).unwrap(),
                at.1 + i32::try_from(i64::from(facing.y) * along / scale).unwrap(),
            )
        })
        .collect()
}

/// The smash form snaps its hit foes to one impact point; the other grants leave them where the
/// swing found them.
#[test]
fn a_smash_moves_the_foes_it_hits_only_with_its_form() {
    let mut without = drag_rig(&pack(&["ride", "evade_attack"], 8), 3, 1);
    let at = smash_once(&mut without);
    let was = standing(&mut without);
    let mut base = drag_rig(&plain(), 3, 1);
    assert_eq!(at, smash_once(&mut base), "no smash form: as with no drag");
    let mut with = drag_rig(&pack(&["smash"], 8), 3, 1);
    let at = smash_once(&mut with);
    assert_eq!(at[0], at[1]);
    assert_eq!(at[1], at[2]);
    assert!(was.iter().all(|w| *w != at[0]), "at the impact point");
    assert!(listed(&mut with).is_empty(), "a smash carries no one");
}

// ---- T2, T3: the cap, the ID order, the free slots ----

#[test]
fn the_ram_takes_the_eight_lowest_ids_and_the_others_are_only_hurt() {
    let mut r = drag_rig(&pack(&ALL, 8), 10, 1);
    until_carried(&mut r, held());
    assert_eq!(listed(&mut r), ids(&r, 0..8));
    assert_eq!(lost(&mut r), vec![PULSE; 10], "all ten are hurt");
}

#[test]
fn the_second_upgrade_raises_the_cap_to_twelve() {
    let mut r = drag_rig(&pack(&ALL, 8), 13, 1);
    places(&mut r, 2);
    until_carried(&mut r, held());
    assert_eq!(listed(&mut r), ids(&r, 0..12));
    assert_eq!(lost(&mut r), vec![PULSE; 13]);
}

#[test]
fn an_evade_attack_takes_the_eight_lowest_ids_it_hits() {
    let mut r = drag_rig(&pack(&["evade_attack"], 8), 10, 1);
    let lists = evade_attack(&mut r, 12, 60);
    assert_eq!(lists.iter().map(Vec::len).max(), Some(8));
    assert!(lists.iter().any(|l| *l == ids(&r, 0..8)));
}

/// Six carried at a cap of 8, the next pulse hits five more: exactly the two lowest of the new
/// five join, whatever their IDs are against the carried ones, and none is evicted.
#[test]
fn only_the_free_slots_are_filled() {
    let mut r = drag_rig(&pack(&["ride"], 8), 11, 1);
    // Foes 2 to 7 are in the ram the first time, the rest out of reach.
    let near = r.at.clone();
    r.at = near
        .iter()
        .enumerate()
        .map(|(k, &px)| if (2..8).contains(&k) { px } else { FAR })
        .collect();
    until_carried(&mut r, held());
    assert_eq!(listed(&mut r), ids(&r, 2..8));
    // Foes 0, 1 and 8 to 10 come in for the next pulse.
    r.at = near
        .iter()
        .enumerate()
        .map(|(k, &px)| if (2..8).contains(&k) { FAR } else { px })
        .collect();
    for _ in 0..15 {
        r.tick(held());
    }
    let mut want = ids(&r, 0..2);
    want.extend(ids(&r, 2..8));
    assert_eq!(listed(&mut r), want, "foes 0 and 1 join, 8 to 10 do not");
}

// ---- T4: elites, parts and the boss resist ----

#[test]
fn an_elite_is_hurt_never_carried_and_fills_the_pulls_value_once_a_pulse() {
    let mut r = drag_rig(&pack(&ALL, 8), 3, 1);
    make_elite(&mut r, 1);
    arm_stagger(&mut r.e, 100);
    until_carried(&mut r, held());
    assert_eq!(listed(&mut r), vec![r.foes[0].0, r.foes[2].0]);
    assert_eq!(elite_gauge(&mut r, 1), (30, 0), "the pull's row, once");
    assert_eq!(lost(&mut r), vec![PULSE; 3]);
    for _ in 0..15 {
        r.tick(held());
    }
    assert_eq!(elite_gauge(&mut r, 1), (60, 0), "once a pulse");
    assert_eq!(listed(&mut r).len(), 2);
    assert_eq!(st(&mut r.e).enemies[0].elite.is_none(), true);
}

#[test]
fn without_stagger_an_elite_fills_nothing() {
    let mut r = drag_rig(&pack(&ALL, 8), 2, 1);
    make_elite(&mut r, 1);
    {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let w = std::sync::Arc::make_mut(world);
        w.has_stagger = false;
    }
    until_carried(&mut r, held());
    assert_eq!(elite_gauge(&mut r, 1), (0, 0));
    assert_eq!(listed(&mut r), vec![r.foes[0].0]);
}

#[test]
fn the_boss_and_a_part_are_hurt_never_listed_and_fill_by_the_ram() {
    let mut r = boss_rig(&pack(&ALL, 8), 20, 0, 0, 0);
    st(&mut r.e).players[ME].evade_charges = 2;
    places(&mut r, 0);
    for _ in 0..22 {
        r.tick(held());
    }
    assert!(listed(&mut r).is_empty());
    assert_eq!(boss_gauge(&mut r), 30, "one pulse, the pull's row");
    let mut p = boss_rig(&pack(&ALL, 8), 20, 1, 0, 0);
    p.boss = p.boss.map(|b| BossMode { part: true, ..b });
    st(&mut p.e).players[ME].evade_charges = 2;
    places(&mut p, 0);
    for _ in 0..22 {
        p.tick(held());
    }
    assert!(listed(&mut p).is_empty());
    assert_eq!(boss_gauge(&mut p), 30, "a part's fill is the boss's");
}

// ---- T5, T6: the carry and the hold ----

/// One foe carried: it moves exactly with the rider, 1,152 raw units a tick, the tick after the
/// hit on; neither moves nor starts an attack of its own.
#[test]
fn a_carried_foe_moves_with_the_rider_and_does_nothing_else() {
    let mut r = drag_rig(&pack(&["ride"], 8), 1, 1);
    until_carried(&mut r, held());
    let hit = r.ticks;
    // A move order the foe would walk off with, were it not held: its order is not stepped.
    let id = r.foes[0];
    let far = Point { x: Fx(0), y: Fx(0) };
    let foe = st(&mut r.e)
        .enemies
        .iter_mut()
        .find(|e| e.id == id)
        .expect("the foe");
    foe.order = Some(crate::sim::state::MoveOrder {
        to: far,
        ticks_left: 30,
    });
    let offset = |r: &mut Rig| {
        let (f, p) = (foe_at(r, 0), rider_at(r));
        (f.0 - p.0, f.1 - p.1)
    };
    let (mut f, mut p, o) = (foe_at(&mut r, 0), rider_at(&mut r), offset(&mut r));
    for k in 0..20 {
        step(&mut r, held());
        let (nf, np) = (foe_at(&mut r, 0), rider_at(&mut r));
        assert_eq!((np.0 - p.0, np.1 - p.1), (0, -1_152), "rider, tick {k}");
        assert_eq!((nf.0 - f.0, nf.1 - f.1), (0, -1_152), "foe, tick {k}");
        assert_eq!(offset(&mut r), o, "tick {k}");
        let id = r.foes[0];
        assert!(
            st(&mut r.e).runs.iter().all(|x| x.owner != id),
            "the foe starts no attack, tick {k} after tick {hit}"
        );
        (f, p) = (nf, np);
    }
    // The same foe, hit by no one, does not stand still beside the riding player.
    let mut free = drag_rig(&plain(), 1, 1);
    for _ in 0..22 {
        free.tick(held());
    }
    let (f0, p0) = (foe_at(&mut free, 0), rider_at(&mut free));
    for _ in 0..20 {
        step(&mut free, held());
    }
    let (f1, p1) = (foe_at(&mut free, 0), rider_at(&mut free));
    assert_ne!(
        (f1.0 - f0.0, f1.1 - f0.1),
        (p1.0 - p0.0, p1.1 - p0.1),
        "an uncarried foe is not carried"
    );
}

/// The map holds a carried foe as it holds a rider.
#[test]
fn a_carried_foe_is_held_to_the_map() {
    let mut r = drag_rig(&pack(&["ride"], 8), 1, 1);
    until_carried(&mut r, held());
    let top = {
        let Run::V2 { world, .. } = r.e.run_mut() else {
            panic!("the live rules");
        };
        world
            .map()
            .clamp(Point {
                x: Fx(0),
                y: Fx(i32::MIN),
            })
            .y
            .0
    };
    // The rider and its foe stand 2,000 and 1,000 raw units under the top edge.
    let id = r.foes[0];
    let s = st(&mut r.e);
    s.players[ME].at.y = Fx(top + 2_000);
    s.enemies.iter_mut().find(|e| e.id == id).unwrap().at.y = Fx(top + 1_000);
    for _ in 0..4 {
        step(&mut r, held());
        assert!(foe_at(&mut r, 0).1 >= top, "inside the map");
    }
    assert_eq!(foe_at(&mut r, 0).1, top, "pressed against the top edge");
    assert_eq!(rider_at(&mut r).1, top);
}

// ---- T7: the drop ----

/// Releases after P+60: the list is empty on that tick and the foes stay where the tick before
/// left them, though the rider's step of the tick is made.
#[test]
fn a_release_drops_the_carried_where_they_stand() {
    let mut r = drag_rig(&pack(&["ride"], 8), 3, 1);
    until_carried(&mut r, held());
    for _ in 0..30 {
        step(&mut r, held());
    }
    let before: Vec<_> = (0..3).map(|k| foe_at(&mut r, k)).collect();
    let rider = rider_at(&mut r);
    // The release tick: the button is up and the stick walks the rider east.
    step(
        &mut r,
        Input {
            move_x: 127,
            ..Input::default()
        },
    );
    assert!(listed(&mut r).is_empty());
    let after: Vec<_> = (0..3).map(|k| foe_at(&mut r, k)).collect();
    assert_eq!(after, before, "the release tick carries no one");
    assert_ne!(rider_at(&mut r), rider, "the rider's own step is made");
    for k in 0..3 {
        assert_eq!(st(&mut r.e).enemies[k].control.knocked_down, 0);
    }
}

#[test]
fn drop_down_knocks_each_living_one_down_for_the_rules_forty_ticks() {
    let mut r = drag_rig(&pack(&["ride"], 8), 3, 1);
    places(&mut r, 1);
    until_carried(&mut r, held());
    for _ in 0..10 {
        step(&mut r, held());
    }
    // One of the three is killed before the drop.
    st(&mut r.e).enemies[1].hp = 0;
    step(&mut r, Input::default());
    assert!(listed(&mut r).is_empty());
    let down = |r: &mut Rig, k: usize| {
        let id = r.foes[k];
        st(&mut r.e)
            .enemies
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.control.knocked_down)
    };
    assert_eq!(down(&mut r, 0), Some(40));
    assert_eq!(down(&mut r, 2), Some(40));
    assert!(
        matches!(down(&mut r, 1), None | Some(0)),
        "the dead one is only removed"
    );
}

#[test]
fn a_style_change_drops_with_no_knockdown() {
    let mut r = drag_rig(&pack(&["ride"], 8), 2, 1);
    places(&mut r, 1);
    until_carried(&mut r, held());
    if let Some(g) = st(&mut r.e).players.career_mut(ME).expertise.as_mut() {
        g.style = Some(1);
    }
    step(&mut r, held());
    assert!(listed(&mut r).is_empty());
    for k in 0..2 {
        assert_eq!(st(&mut r.e).enemies[k].control.knocked_down, 0);
    }
}

// ---- T8: the evade attack's handover ----

/// Six carried by the ride, a main press at P+30: the same six at the swing's first tick, the
/// swing's hits fill up to the cap, the list is kept to its last active tick and empty the tick
/// after.
#[test]
fn the_ride_hands_its_list_to_the_evade_attack() {
    let mut r = drag_rig(&pack(&["ride", "evade_attack"], 8), 10, 1);
    let near = r.at.clone();
    r.at = near
        .iter()
        .enumerate()
        .map(|(k, &px)| if k < 6 { px } else { FAR })
        .collect();
    until_carried(&mut r, held());
    assert_eq!(listed(&mut r), ids(&r, 0..6));
    for _ in 0..8 {
        r.tick(held());
    }
    r.at = near;
    r.tick(held_main());
    assert_eq!(listed(&mut r).len() >= 6, true, "no gap at the press");
    let mut lens = Vec::new();
    for _ in 0..80 {
        r.tick(Input::default());
        lens.push(listed(&mut r));
    }
    assert!(lens.iter().any(|l| *l == ids(&r, 0..8)), "up to the cap");
    let end = lens.iter().position(Vec::is_empty).expect("it ends");
    assert!(end > 0);
    assert!(lens[end..].iter().all(Vec::is_empty));
    assert_eq!(lens[end - 1], ids(&r, 0..8));
}

// ---- T9: the contest ----

#[test]
fn a_foe_in_two_rams_is_player_zeros_alone() {
    let mut r = drag_rig(&pack(&["ride"], 8), 2, 2);
    let at = st(&mut r.e).players[ME].at;
    st(&mut r.e).players[slot(1)].at = at;
    for _ in 0..22 {
        r.tick_all([held(), held(), Input::default()]);
    }
    assert_eq!(listed_of(&mut r, 0), ids(&r, 0..2));
    assert!(listed_of(&mut r, 1).is_empty());
}

/// Carried by player 1 first, the foe moves to player 0's list when player 0's ram hits it.
#[test]
fn a_lower_player_takes_a_carried_foe_and_a_higher_one_never_does() {
    let mut r = drag_rig(&pack(&["ride"], 8), 1, 2);
    let at = st(&mut r.e).players[ME].at;
    st(&mut r.e).players[slot(1)].at = at;
    // Player 1 rides alone first; player 0 starts 6 ticks later from the same place.
    for _ in 0..6 {
        r.tick_all([Input::default(), held(), Input::default()]);
    }
    st(&mut r.e).players[ME].at = at;
    let mut seen = Vec::new();
    for _ in 0..40 {
        r.tick_all([held(), held(), Input::default()]);
        seen.push((listed_of(&mut r, 0), listed_of(&mut r, 1)));
    }
    let id = r.foes[0].0;
    assert!(
        seen.iter().any(|(a, b)| a.is_empty() && *b == vec![id]),
        "player 1 carries it first: {seen:?}"
    );
    let (a, b) = seen.last().unwrap();
    assert_eq!((a.clone(), b.clone()), (vec![id], vec![]));
}

// ---- T10: min_carried ----

fn repeat_pack(forms: &[&str]) -> Setup {
    pack(forms, 8).level(
        0,
        vec![
            drag_json(8, forms, false),
            repeat_json(json!(["main"]), Some(5)),
            repeat_json(json!(["main"]), None),
        ],
    )
}

/// What a swing that is carrying `carried` enemies queues, at the moment its last active phase
/// ends: an A step that has hit foes, the list set by hand, `queue_repeats` called on its run. The
/// dash branch queues no repeat (no style names its steps), so the gate is read on the step that
/// does; the list it reads is the one the swing carries.
fn queued(carried: usize) -> usize {
    let mut r = drag_rig(&repeat_pack(&["ride", "evade_attack"]), 6, 1);
    places(&mut r, 1);
    r.tick(Input::default());
    for _ in 0..40 {
        r.tick(press(false));
        if st(&mut r.e).runs.iter().any(|x| !x.hits.is_empty()) {
            break;
        }
    }
    let ids = ids(&r, 0..carried);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let place = state
        .runs
        .iter()
        .position(|x| !x.hits.is_empty())
        .expect("a swing that has hit");
    for id in ids {
        state.players[ME].dragged.push(id);
    }
    let before = state.repeats.len();
    crate::sim::combat::queue_repeats(world, state, place);
    state.repeats.len() - before
}

#[test]
fn min_carried_gates_its_repeat_on_the_count_carried() {
    assert_eq!(queued(0), 1, "none carried: only the repeat naming nothing");
    assert_eq!(queued(4), 1, "4 carried: the repeat naming 5 is not queued");
    assert_eq!(queued(5), 2, "5 carried: both are queued");
    assert_eq!(queued(6), 2, "6 carried: both are queued");
}

// ---- The smash form's cap and its resisted fill ----

/// Ten foes in a smash's arc at a cap of 8: the 8 lowest IDs stand at one point, the other two are
/// where they would be with no drag, the list stays empty.
#[test]
fn a_smash_snaps_at_most_the_cap_lowest_ids() {
    let mut r = drag_rig(&pack(&["smash"], 8), 10, 1);
    let at = smash_once(&mut r);
    let mut base = drag_rig(&plain(), 10, 1);
    let was = smash_once(&mut base);
    assert!(at[..8].iter().all(|a| *a == at[0]), "{at:?}");
    assert!(was[..8].iter().all(|w| *w != at[0]));
    assert_eq!(at[8..], was[8..], "the 9th and 10th keep their place");
    assert!(listed(&mut r).is_empty());
}

/// An elite in a smash's arc keeps its place and fills the pull's value once; the regular foes
/// beside it are snapped.
#[test]
fn a_smash_never_moves_an_elite_and_fills_it_by_the_pull() {
    let mut r = drag_rig(&pack(&["smash"], 8), 3, 1);
    make_elite(&mut r, 1);
    arm_stagger(&mut r.e, 100);
    let at = smash_once(&mut r);
    assert_eq!(at[0], at[2], "the regular foes are snapped together");
    assert_ne!(at[1], at[0], "the elite stays");
    assert_eq!(elite_gauge(&mut r, 1), (30, 0));
}

// ---- A savepoint mid-carry ----

#[test]
fn a_run_saved_mid_carry_plays_on_as_one_never_saved() {
    let setup = pack(&["ride"], 8);
    let mut a = drag_rig(&setup, 7, 1);
    until_carried(&mut a, held());
    for _ in 0..5 {
        step(&mut a, held());
    }
    assert_eq!(listed(&mut a), ids(&a, 0..7));
    let mut b = restored_rig(&a, &setup);
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "restored");
    assert_eq!(
        listed(&mut b),
        ids(&a, 0..7),
        "the numbers survive the codec"
    );
    for tick in 0..60 {
        step(&mut a, held());
        step(&mut b, held());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}
