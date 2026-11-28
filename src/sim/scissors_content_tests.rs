//! The Giant Scissors' bundled style kinds and attacks on the in-crate rig (`down_tests`): the cull
//! runs of Cutting Edge, Twin Blades' 6-tick repeat and Cross-cut's closing run. The kinds and the
//! attacks are read from the bundled pack, not written here; the rig plays them over its own
//! tree and its own foes, which the tests patch only for hit points, the elite flag and poise.
//! Test code only: no rule is changed.

use super::*;
use crate::pack::Pack;

fn pack_file() -> Value {
    serde_json::from_slice(Pack::BUNDLED).expect("the bundled pack")
}

fn style(id: &str) -> Value {
    let file = pack_file();
    let weapon = file["expertise"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["weapon"] == "giant_scissors")
        .expect("the Scissors' expertise")
        .clone();
    weapon["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("style {id}"))
        .clone()
}

/// The bundled attack of the Scissors' combo step `presses` ("B", "AB", ...).
fn attack_at(presses: &str) -> Value {
    let file = pack_file();
    let weapon = file["weapons"]["weapons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "giant_scissors")
        .expect("the Scissors")
        .clone();
    let mut at = weapon["trees"][0]["weapon"]["combo"].clone();
    for (i, p) in presses.chars().enumerate() {
        if i > 0 {
            at = at["next"].clone();
        }
        at = at[if p == 'B' { "smash" } else { "main" }].clone();
    }
    at["attack"].clone()
}

/// The style's own kinds and its three levels, as the pack names them.
fn bundled(id: &str) -> Setup {
    let s = style(id);
    let mut setup = Setup::new(s["kinds"].as_array().unwrap().clone()).smash_effect(Value::Null);
    for (i, field) in ["upgrade_1", "upgrade_2", "capstone"].iter().enumerate() {
        setup = setup.level(i, s[field][0]["kinds"].as_array().unwrap().clone());
    }
    setup
        .attack("B", attack_at("B"))
        .attack("A", attack_at("A"))
}

/// Where the foes stand, in pixels ahead: the X's crossing, inside the sweep and the snip too.
const AT_X: i32 = 40;

/// Whether a regular enemy (or an elite) at `share` thousandths of its hit points is culled by the
/// B of a style with `taken` of its levels, the bar at `bar`, `vuln` for a vulnerable status.
fn culls(setup: &Setup, taken: usize, share: u32, bar: u32, vuln: bool, elite: bool) -> bool {
    let mut r = crowd(setup, 1, &[permille(share)], bar);
    r.at = vec![AT_X];
    places(&mut r, taken);
    if elite {
        make_elite(&mut r, 0);
    }
    if vuln {
        let id = r.foes[0];
        vulnerable(&mut r, id, 20, 1_000);
    }
    r.walk("B", 40);
    !culled(&r).is_empty()
}

#[test]
fn cutting_edge_culls_at_gauge_100_and_not_at_gauge_50() {
    let s = bundled("cutting_edge");
    // The threshold is 20 percent of the bar: 20 at a bar of 100, 10 at 50.
    assert!(culls(&s, 0, 150, 100, false, false), "15 percent, bar 100");
    assert!(!culls(&s, 0, 150, 50, false, false), "15 percent, bar 50");
    assert!(culls(&s, 0, 90, 50, false, false), "9 percent, bar 50");
    assert!(!culls(&s, 0, 210, 100, false, false), "21 percent, bar 100");
}

/// The X's hit on a foe: the full-gauge attack is the Slash of 30000 (the rig's attack factor
/// 1.2 makes 36000), where the B's own sweep is 12000 and its snip 16000.
const X_HIT: u32 = 36_000;

#[test]
fn at_a_full_bar_the_x_plays_and_it_is_the_x_that_kills() {
    let s = bundled("cutting_edge");
    let play = |share: u32, bar: u32| {
        let mut r = crowd(&s, 1, &[permille(share)], bar);
        r.at = vec![AT_X];
        r.walk("B", 40);
        let all = hits(&r, r.foes[0]);
        (all, culled(&r).len())
    };
    // A full bar: the X's one hit (its second line keeps the first's hit list), at the tick the 14
    // wind-up ticks end, and none of the B's own hits; the finish of the cull follows it.
    let (all, culls) = play(150, 100);
    assert_eq!(culls, 1, "{all:?}");
    assert_eq!(all[0], (15, X_HIT, false), "{all:?}");
    assert_eq!(all.iter().filter(|h| h.1 == X_HIT).count(), 1, "{all:?}");
    assert!(
        all.iter().all(|h| h.1 != 12_000 && h.1 != 16_000),
        "{all:?}"
    );
    // An enemy the cull does not take (50 percent) takes the X's hit and nothing else.
    let (all, culls) = play(500, 100);
    assert_eq!((all.as_slice(), culls), (&[(15, X_HIT, false)][..], 0));
    // One short of a full bar the B plays: the sweep, then the snip, and no X hit.
    let (all, culls) = play(500, 99);
    assert_eq!(
        (all.iter().map(|h| h.1).collect::<Vec<_>>(), culls),
        (vec![12_000, 16_000], 0)
    );
}

#[test]
fn an_elite_is_never_culled() {
    let s = bundled("cutting_edge");
    assert!(
        culls(&s, 0, 50, 100, false, false),
        "control: a regular enemy"
    );
    assert!(!culls(&s, 0, 50, 100, false, true), "an elite at 5 percent");
    assert!(
        !culls(&s, 3, 50, 100, true, true),
        "not at the capstone either"
    );
}

#[test]
fn an_elite_takes_half_again_below_30_percent() {
    let s = bundled("cutting_edge");
    let hit = |share: u32| {
        let mut r = crowd(&s, 1, &[permille(share)], 50);
        r.at = vec![AT_X];
        make_elite(&mut r, 0);
        r.walk("B", 40);
        *hit_on(&r, r.foes[0]).first().expect("a hit")
    };
    let plain = hit(310);
    assert!(plain > 0);
    assert_eq!(hit(290), plain * 150 / 100);
    assert_eq!(hit(300), plain, "equal to 30 is not below");
}

#[test]
fn the_levels_gauge_fill_x_vulnerable_and_kill_vulnerable_act_as_planned() {
    let s = bundled("cutting_edge");
    // gauge_fill_pct 2 (level 1): a culled kill raises the bar by 2 over the same run without it.
    let bar_after = |taken: usize| {
        let mut r = crowd(&s, 1, &[permille(90)], 50);
        r.at = vec![AT_X];
        places(&mut r, taken);
        r.walk("B", 40);
        assert_eq!(culled(&r).len(), 1, "{taken} places");
        st(&mut r.e).players[ME].combat.weapon_gauge
    };
    assert_eq!(bar_after(1), bar_after(0) + 2);

    // x_vulnerable_pct 30 (level 2): the X culls a vulnerable regular enemy at 25, not an
    // un-vulnerable one, and not before the level.
    assert!(
        culls(&s, 2, 250, 100, true, false),
        "vulnerable at 25, level 2"
    );
    assert!(!culls(&s, 2, 250, 100, false, false), "not vulnerable");
    assert!(!culls(&s, 1, 250, 100, true, false), "before the level");

    // kill_vulnerable (capstone): a cull makes the enemy 40 px beyond it vulnerable, 20 percent for
    // 120 ticks; before the capstone it does not.
    let marks = |taken: usize| {
        let mut r = crowd(&s, 1, &[permille(10), permille(500)], 99);
        places(&mut r, taken);
        r.at = vec![AT_X, AT_X + 40];
        r.walk("B", 40);
        assert_eq!(culled(&r), vec![r.foes[0]], "{taken} places");
        let id = r.foes[1];
        st(&mut r.e)
            .enemies
            .iter()
            .find(|f| f.id == id)
            .map(|f| {
                f.statuses
                    .iter()
                    .filter(|x| x.kind == StatusKind::Vulnerable)
                    .map(|x| (x.value_pct, x.stacks))
                    .collect::<Vec<_>>()
            })
            .unwrap()
    };
    assert_eq!(marks(3), vec![(20, 1)]);
    assert!(marks(2).is_empty());
}

/// `(tick, damage, repeat)` of every damaging hit on `id`.
fn hits(r: &Rig, id: EntityId) -> Vec<(u32, u32, bool)> {
    r.log
        .iter()
        .filter_map(|(t, e)| match e {
            DomainEvent::Hit {
                target,
                damage,
                repeat,
                ..
            } if *target == id => Some((*t, *damage, *repeat)),
            _ => None,
        })
        .collect()
}

#[test]
fn twin_blades_repeat_lands_6_ticks_after_the_a_step_at_60_percent() {
    let mut r = crowd(&bundled("twin_blades"), 1, &[MAX], 0);
    r.walk("A", 40);
    let all = hits(&r, r.foes[0]);
    let step: Vec<_> = all.iter().filter(|h| !h.2).collect();
    let repeats: Vec<_> = all.iter().filter(|h| h.2).collect();
    assert_eq!(step.len(), 1, "{all:?}");
    assert_eq!(repeats.len(), 1, "{all:?}");
    // The step's 8 active ticks end 8 ticks after its hit; the repeat follows 6 later.
    assert_eq!(repeats[0].0, step[0].0 + 8 + 6, "{all:?}");
    assert_eq!(repeats[0].1, step[0].1 * 60 / 100, "{all:?}");
}

/// One tick with foes `right` pixels to the right of where the rig puts them ahead.
fn tick_aside(r: &mut Rig, input: Input, right: &[i32]) {
    r.place();
    let s = st(&mut r.e);
    let facing = s.players[slot(r.lead)].facing;
    let scale = i64::from(crate::trig::SCALE);
    for (f, &px) in s.enemies.iter_mut().zip(right) {
        let d = i64::from(Fx::px(px).0);
        f.at.x = Fx(f.at.x.0 - i32::try_from(i64::from(facing.y) * d / scale).unwrap());
        f.at.y = Fx(f.at.y.0 + i32::try_from(i64::from(facing.x) * d / scale).unwrap());
    }
    let me = slot(0);
    s.players[me].hp = 1_000_000;
    r.e.step(&[input, Input::default(), Input::default()]);
    r.ticks += 1;
    for ev in r.e.events() {
        r.log.push((r.ticks, ev.clone()));
    }
}

/// Cross-cut's B with `taken` levels against an elite in the snip and a foe only the sweep
/// reaches (20 px ahead, 36 aside); the elite's poise 100, flinch immunity off: the sweep's and the snip's
/// poise damage flinch it once whatever the style does. Returns the rig and the ticks of the
/// flinches the elite takes.
fn cross_cut_run(taken: usize) -> (Rig, Vec<u32>) {
    let mut r = crowd(&bundled("cross_cut"), 1, &[MAX, MAX], 0);
    places(&mut r, taken);
    r.at = vec![20, 20];
    make_elite(&mut r, 0);
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let def = state.enemies[0].def;
        let w = std::sync::Arc::make_mut(world);
        w.tuning.flinch_ticks = 20;
        w.tuning.flinch_immune_ticks = 0;
        w.defs.agent_mut(def).poise = Some(100);
    }
    let aside = [0, 36];
    tick_aside(&mut r, Input::default(), &aside);
    tick_aside(&mut r, press(true), &aside);
    for _ in 0..90 {
        tick_aside(&mut r, Input::default(), &aside);
    }
    let elite = r.foes[0];
    let flinches = r
        .log
        .iter()
        .filter(|(_, e)| {
            matches!(e, DomainEvent::StatusApplied { target, status, .. }
                if *target == elite && *status == crate::sim::snapshot::FLINCH_ID.clone())
        })
        .map(|(t, _)| *t)
        .collect();
    (r, flinches)
}

#[test]
fn cross_cut_closes_on_what_the_snip_hit_and_the_poise_flinches_the_elite() {
    let (r, with_poise) = cross_cut_run(2);
    let (elite, aside) = (r.foes[0], r.foes[1]);
    let on_elite = hits(&r, elite);
    let steps: Vec<_> = on_elite.iter().filter(|h| !h.2).collect();
    let repeats: Vec<_> = on_elite.iter().filter(|h| h.2).collect();
    // The sweep then the snip hit the elite; one closing hit follows 30 ticks after the snip's
    // last active tick, at 50 percent of the snip's damage.
    assert_eq!(steps.len(), 2, "{on_elite:?}");
    assert_eq!(repeats.len(), 1, "{on_elite:?}");
    let snip = steps[1];
    assert!(snip.1 > steps[0].1, "the snip is the larger hit");
    assert_eq!(repeats[0].0, snip.0 + 5 + 30, "{on_elite:?}");
    // 50 percent of the snip's damage, raised 20 percent by the vulnerable the snip itself put on.
    assert_eq!(repeats[0].1, snip.1 * 50 / 100 * 120 / 100, "{on_elite:?}");
    // The foe only the sweep reached is hit by the sweep and never by a closing hit.
    let on_aside = hits(&r, aside);
    assert_eq!(on_aside.iter().filter(|h| !h.2).count(), 1, "{on_aside:?}");
    assert!(on_aside.iter().all(|h| !h.2), "{on_aside:?}");
    // repeat_poise (level 2) makes the closing hit flinch the elite once more, on its own tick;
    // without it (level 1) only the swing's hits flinch it, before the closing hit.
    assert_eq!(with_poise.len(), 2, "{with_poise:?}");
    assert_eq!(with_poise[1], repeats[0].0, "{with_poise:?}");
    let (_, without) = cross_cut_run(1);
    assert_eq!(without.len(), 1, "{without:?}");
    assert!(without[0] < repeats[0].0, "{without:?}");
}
