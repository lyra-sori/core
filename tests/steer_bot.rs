//! Steering for the Yo-Yo and Umbrella run cases that the shared run bot (`zone_bot::run_input`)
//! cannot play: it evades only before `BRAVE_FROM` and presses `main` three times in a 60-tick cycle, so a
//! counter is never taken late in a run and a combo never reaches its fifth step. Beside
//! `zone_bot.rs`, not in `common`: `tests/common/` is a bench input.

use crate::zone_bot::{run_input, run_input_for};
use serde_json::Value;
use std::sync::OnceLock;
use stella_rain_core::engine::Engine;
use stella_rain_core::fixed::Point;
use stella_rain_core::input::Input;
use stella_rain_core::rune::Rune;
use stella_rain_core::snapshot::{EntityKind, GaugeView};

/// The shared bot with orb, zone and swing avoidance kept for the whole run (a `brave_from` no
/// tick reaches), so evades, and so near misses, keep coming; and `main` pressed, alone and
/// without an evade, while a counter window is open and the running step has not taken the
/// bonus: the first press inside the window, while the evade or its dash-strike ticks still run,
/// starts the dash branch and takes it. Otherwise it is that bot unchanged.
pub fn counter_input(engine: &Engine, tick: u32) -> Input {
    let mut input = run_input_for(engine, tick, &[EntityKind::Enemy], u32::MAX);
    if let Some(c) = engine.snapshot().players[0].counter
        && c.window_left > 0
        && !c.taken
    {
        input.main = true;
        input.smash = false;
        input.evade = false;
    }
    input
}

/// How many presses the combo of the Echo String chain holds when its fifth step has been pressed.
const DEPTH: usize = 5;

/// The shared bot with `main` pulsed, pressed on every other tick, while the combo is under
/// `DEPTH` presses, so the chain A, AA, AAA, AAAA, AAAAA is pressed through, and released at
/// `DEPTH`: the fifth step plays out, its repeats land, the combo resets and the next chain
/// starts from the root. The bot's `smash` is kept: a run that only presses `main` falls long
/// before its end, and a held `main` never chains.
pub fn combo_input(engine: &Engine, tick: u32) -> Input {
    let mut input = run_input(engine, tick);
    let depth = engine.snapshot().players[0].combo.presses.len();
    input.main = depth < DEPTH && tick % 2 == 0;
    input
}

/// The shared bot steered to store and release the Recorder's finisher: `main` pulsed up to
/// `DEPTH` presses, then `smash` pulsed for the sixth step while no slot is held; while a slot is
/// held (`stored > 0`) the combo is let go, and a lone `smash` is pulsed from neutral (no presses),
/// which releases it. The bot's own `smash` is not kept: it would press at depth 1.
pub fn stored_input(engine: &Engine, tick: u32) -> Input {
    let mut input = run_input(engine, tick);
    let me = &engine.snapshot().players[0];
    let depth = me.combo.presses.len();
    let pulse = tick % 2 == 0;
    if me.stored > 0 {
        input.main = false;
        input.smash = depth == 0 && pulse;
    } else {
        input.main = depth < DEPTH && pulse;
        input.smash = depth >= DEPTH && pulse;
    }
    input
}

/// The shared bot with the Tuna's Spring Tide charge steered: while a charge is held, `main` is
/// off and `smash` stays pressed until the charge reaches `level`, then it is let go, so every
/// smash becomes a release at that level; with no charge it is the shared bot unchanged. The
/// shared bot taps `smash` for too short a time to charge, so no release would ever reach the
/// level the capstone's second repeat asks for. The case passes the level from the pack.
pub fn charge_input(level: u8) -> impl Fn(&Engine, u32) -> Input {
    move |engine, tick| {
        let mut input = run_input(engine, tick);
        if let Some(c) = engine.snapshot().players[0].charge {
            input.main = false;
            input.smash = c.level < level;
        }
        input
    }
}

/// The distance from the spin's reach that a foe must stand beyond to outlive the spin (1/256
/// pixel): the bot's own margin.
pub const SURVIVOR_MARGIN: i64 = 2_560;

/// Whether a foe of `foes` stands beyond `reach + SURVIVOR_MARGIN` of `me` (the spin does not kill
/// it) within `blast` of a foe inside `reach` (where the spin's first hit lands and the explosion
/// opens): the explosion then has a target after the spin.
pub fn survivor(me: Point, foes: &[Point], reach: i64, blast: i64) -> bool {
    let d2 = |a: Point, b: Point| {
        let (x, y) = (
            i64::from(a.x.0) - i64::from(b.x.0),
            i64::from(a.y.0) - i64::from(b.y.0),
        );
        x * x + y * y
    };
    let (safe, hit) = (reach + SURVIVOR_MARGIN, reach);
    foes.iter().any(|&out| {
        d2(me, out) > safe * safe
            && foes
                .iter()
                .any(|&inside| d2(me, inside) <= hit * hit && d2(inside, out) <= blast * blast)
    })
}

/// The spin's radius and the explosion's blast radius, read from the bundled pack once.
fn spin_and_blast() -> (i64, i64) {
    static READ: OnceLock<(i64, i64)> = OnceLock::new();
    *READ.get_or_init(|| {
        let spin = i64::from(crate::corpus_umbrella::bundled_numbers().radius);
        let runes: Value = serde_json::from_slice(crate::common::bundled_file("runes")).unwrap();
        let blast = runes["on_hit"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["rune"] == "explosion")
            .expect("the explosion rune")["attack"][0]["hit_box"]["radius"]
            .as_i64()
            .unwrap();
        (spin, blast)
    })
}

/// `survivor` over the live foes, with the spin's radius and the explosion's read from the pack.
pub fn spin_has_a_survivor(engine: &Engine) -> bool {
    let (spin, blast) = spin_and_blast();
    let s = engine.snapshot();
    let foes: Vec<Point> = s
        .entities
        .iter()
        .filter(|v| v.kind == EntityKind::Enemy)
        .map(|v| v.at)
        .collect();
    survivor(s.players[0].at, &foes, spin, blast)
}

/// Whether a gauge reading is full: the player has a gauge, it has a length and it has reached it.
pub fn gauge_is_full(gauge: Option<&GaugeView>) -> bool {
    gauge.is_some_and(|g| g.max > 0 && g.value >= g.max)
}

/// The shared bot (`run_input`) with Rune Bloom's spin held. While the weapon gauge is full the
/// spin (`smash`) is pressed only when the explosion is on cooldown and `spin_has_a_survivor`:
/// the spin kills what it reaches in the tick it opens, and the rune fire the opening owes then
/// finds a spot with nothing alive, or a ready explosion that the spin's own hit already fired.
/// On that press `main` is off. With a gauge not full it is the shared bot unchanged.
pub fn rune_bloom_input(engine: &Engine, tick: u32) -> Input {
    let mut input = run_input(engine, tick);
    let me = &engine.snapshot().players[0];
    if !gauge_is_full(me.gauge.as_ref()) {
        return input;
    }
    let cooling = me
        .runes
        .iter()
        .any(|v| v.rune == Rune::Explosion && v.cooldown_left > 0);
    input.smash = cooling && spin_has_a_survivor(engine);
    if input.smash {
        input.main = false;
    }
    input
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::run::time_limit_setup;
    use crate::party_bot::PartyBot;
    use stella_rain_core::event::DomainEvent;
    use stella_rain_core::run_content::RunContent;
    use stella_rain_core::run_replay::RunRecorder;
    use stella_rain_core::run_setup::RunSetup;

    fn setup(world: u64, style: &str) -> RunSetup {
        RunSetup {
            seed: world,
            weapon: "giant_yo_yo".into(),
            unlocked_styles: Some(vec![style.into()]),
            ..time_limit_setup()
        }
    }

    /// Steps `rec` one tick with `input` and the building bot's action.
    fn step(rec: &mut RunRecorder, bot: &PartyBot, input: impl Fn(&Engine, u32) -> Input) {
        let t = rec.engine().tick();
        let mut step = input(rec.engine(), t);
        step.action = bot.action(rec.engine(), 0, t);
        rec.step(&[step, Input::default(), Input::default()])
            .unwrap();
    }

    fn base(engine: &Engine, tick: u32) -> Input {
        run_input_for(engine, tick, &[EntityKind::Enemy], u32::MAX)
    }

    fn any_event(rec: &RunRecorder, pick: impl Fn(&DomainEvent) -> bool) -> bool {
        rec.engine().events().iter().any(pick)
    }

    /// A recorder stepped with the base bot until a counter window is open (the tick after the
    /// event); the bound failing the test.
    fn at_a_window(world: u64) -> RunRecorder {
        let bot = PartyBot::building(1);
        let mut rec =
            RunRecorder::start_with(&setup(world, "counter_snap"), RunContent::bundled()).unwrap();
        loop {
            assert!(rec.engine().tick() < 6_000, "no window by tick 6,000");
            step(&mut rec, &bot, base);
            if any_event(&rec, |e| {
                matches!(e, DomainEvent::CounterWindowOpened { .. })
            }) {
                return rec;
            }
        }
    }

    #[test]
    fn without_a_window_it_is_the_zone_bot() {
        let bot = PartyBot::building(1);
        let mut rec =
            RunRecorder::start_with(&setup(1, "counter_snap"), RunContent::bundled()).unwrap();
        for t in 0..600 {
            assert_eq!(counter_input(rec.engine(), t), base(rec.engine(), t), "{t}");
            step(&mut rec, &bot, counter_input);
        }
    }

    #[test]
    fn with_a_window_open_it_presses_main() {
        let rec = at_a_window(1);
        let t = rec.engine().tick();
        let c = rec.engine().snapshot().players[0].counter.unwrap();
        assert!(c.window_left > 0 && !c.taken, "{c:?}");
        let (got, want) = (counter_input(rec.engine(), t), base(rec.engine(), t));
        assert!(got.main && !got.smash && !got.evade, "{got:?}");
        assert_eq!((got.move_x, got.move_y), (want.move_x, want.move_y));
        assert_eq!((got.skill, got.interact), (want.skill, want.interact));
    }

    #[test]
    fn after_the_take_it_is_the_zone_bot_again() {
        let bot = PartyBot::building(1);
        let mut rec = at_a_window(1);
        let mut seen = false;
        for _ in 0..120 {
            let t = rec.engine().tick();
            if rec.engine().snapshot().players[0]
                .counter
                .is_some_and(|c| c.taken)
            {
                assert_eq!(counter_input(rec.engine(), t), base(rec.engine(), t), "{t}");
                seen = true;
            }
            step(&mut rec, &bot, counter_input);
        }
        assert!(seen, "no counter taken in 120 ticks of the window");
    }

    #[test]
    fn it_takes_a_counter() {
        // Under the shared bot a counter is only taken before tick 2,400; with this one it is
        // taken after it. World 1 has near misses all run long.
        let bot = PartyBot::building(1);
        let mut rec =
            RunRecorder::start_with(&setup(1, "counter_snap"), RunContent::bundled()).unwrap();
        while rec.engine().tick() < 6_000 {
            step(&mut rec, &bot, counter_input);
            if rec.engine().tick() >= 2_400
                && any_event(&rec, |e| matches!(e, DomainEvent::CounterBonusTaken { .. }))
            {
                return;
            }
        }
        panic!("no counter taken after tick 2,400 by tick 6,000");
    }

    /// A recorder of an Echo String run stepped with `combo_input`, calling `each` after every
    /// tick with its presses, its input and its events.
    fn combo_run(world: u64, ticks: u32, mut each: impl FnMut(&RunRecorder, u32, Input, usize)) {
        let bot = PartyBot::building(1);
        let mut rec =
            RunRecorder::start_with(&setup(world, "echo_string"), RunContent::bundled()).unwrap();
        for _ in 0..ticks {
            let t = rec.engine().tick();
            let input = combo_input(rec.engine(), t);
            let depth = rec.engine().snapshot().players[0].combo.presses.len();
            step(&mut rec, &bot, combo_input);
            each(&rec, t, input, depth);
        }
    }

    #[test]
    fn it_reaches_depth_5() {
        for world in 1..=5 {
            let mut deep = false;
            combo_run(world, 3_000, |rec, _, _, _| {
                deep |= any_event(rec, |e| {
                    matches!(e, DomainEvent::ComboStep { depth: 5, .. })
                });
            });
            assert!(deep, "no depth 5 step in 3,000 ticks of world {world}");
        }
    }

    #[test]
    fn it_releases_at_depth_5() {
        combo_run(1, 3_000, |_, t, input, depth| {
            // Released at depth 5, pulsed below it.
            assert_eq!(
                input.main,
                depth < 5 && t % 2 == 0,
                "depth {depth} tick {t}"
            );
        });
    }

    fn tuna_setup(world: u64) -> RunSetup {
        RunSetup {
            seed: world,
            weapon: "giant_tuna".into(),
            unlocked_styles: Some(vec!["spring_tide".into()]),
            ..time_limit_setup()
        }
    }

    /// A Spring Tide recorder stepped with `charge_input(level)` until `stop` holds on the engine
    /// after a tick; `check` is called before each step with the engine and the tick. The bound
    /// fails the test.
    fn tuna_run(
        level: u8,
        bound: u32,
        mut check: impl FnMut(&Engine, u32, Input),
        mut stop: impl FnMut(&RunRecorder) -> bool,
    ) -> RunRecorder {
        let bot = PartyBot::building(1);
        let mut rec = RunRecorder::start_with(&tuna_setup(1), RunContent::bundled()).unwrap();
        let input = charge_input(level);
        while !stop(&rec) {
            let t = rec.engine().tick();
            assert!(t < bound, "no stop by tick {bound}");
            check(rec.engine(), t, input(rec.engine(), t));
            step(&mut rec, &bot, &input);
        }
        rec
    }

    #[test]
    fn without_a_charge_it_is_the_zone_bot() {
        let mut ticks = 0;
        tuna_run(
            2,
            600,
            |e, t, got| {
                if e.snapshot().players[0].charge.is_none() {
                    assert_eq!(got, base(e, t), "{t}");
                    ticks += 1;
                }
            },
            |rec| rec.engine().tick() >= 600,
        );
        assert!(ticks > 0, "a charge held all 600 ticks");
    }

    #[test]
    fn a_charge_below_the_level_holds_smash() {
        let mut seen = false;
        tuna_run(
            2,
            6_000,
            |e, _, got| {
                if let Some(c) = e.snapshot().players[0].charge
                    && c.level < 2
                {
                    assert!(got.smash && !got.main, "{c:?} {got:?}");
                    seen = true;
                }
            },
            |rec| rec.engine().tick() >= 1_800,
        );
        assert!(seen, "no charge below level 2 in 1,800 ticks");
    }

    #[test]
    fn at_the_level_it_lets_go() {
        let mut seen = false;
        tuna_run(
            2,
            6_000,
            |e, _, got| {
                if let Some(c) = e.snapshot().players[0].charge
                    && c.level >= 2
                {
                    assert!(!got.smash && !got.main, "{c:?} {got:?}");
                    seen = true;
                }
            },
            |rec| rec.engine().tick() >= 1_800,
        );
        assert!(seen, "no charge at level 2 in 1,800 ticks");
    }

    #[test]
    fn it_releases_a_charge_at_the_level_on_the_tuna() {
        // A release at the asked level, within 1,200 ticks of the style pick, on world 1.
        let mut picked = None;
        let mut released = None;
        tuna_run(
            2,
            6_000,
            |_, _, _| {},
            |rec| {
                let e = rec.engine();
                if picked.is_none() && e.snapshot().players[0].spirit.is_some() {
                    picked = Some(e.tick());
                }
                if released.is_none() {
                    released = e.events().iter().find_map(|ev| match ev {
                        DomainEvent::ChargeReleased { level, .. } => Some(*level),
                        _ => None,
                    });
                }
                released.is_some() || picked.is_some_and(|p| e.tick() > p + 1_200)
            },
        );
        assert_eq!(released, Some(2), "picked at {picked:?}");
    }

    // --- Rune Bloom's spin --------------------------------------------------------------------

    fn umbrella_setup(world: u64, rune: &str) -> RunSetup {
        RunSetup {
            seed: world,
            weapon: "giant_umbrella".into(),
            unlocked_styles: Some(vec!["rune_bloom".into()]),
            starting_rune: Some(rune.into()),
            ..time_limit_setup()
        }
    }

    fn gauge_full(engine: &Engine) -> bool {
        gauge_is_full(engine.snapshot().players[0].gauge.as_ref())
    }

    /// The explosion's `cooldown_left`, if the player holds it.
    fn explosion_cooldown(engine: &Engine) -> Option<u32> {
        engine.snapshot().players[0]
            .runes
            .iter()
            .find(|v| v.rune == Rune::Explosion)
            .map(|v| v.cooldown_left)
    }

    /// An Umbrella recorder (world 2) stepped with `drive`; `check` is called before each step
    /// with the engine and the tick, and returns true to stop. The bound fails the test.
    fn umbrella_run(
        bound: u32,
        drive: impl Fn(&Engine, u32) -> Input,
        check: impl FnMut(&Engine, u32) -> bool,
    ) -> RunRecorder {
        umbrella_run_with("explosion", bound, drive, check)
    }

    /// `umbrella_run` with another starting rune (Thunder: the explosion is never held).
    fn umbrella_run_with(
        rune: &str,
        bound: u32,
        drive: impl Fn(&Engine, u32) -> Input,
        mut check: impl FnMut(&Engine, u32) -> bool,
    ) -> RunRecorder {
        let bot = PartyBot::building(1);
        let mut rec =
            RunRecorder::start_with(&umbrella_setup(2, rune), RunContent::bundled()).unwrap();
        loop {
            let t = rec.engine().tick();
            assert!(t < bound, "no stop by tick {bound}");
            if check(rec.engine(), t) {
                return rec;
            }
            step(&mut rec, &bot, &drive);
        }
    }

    fn run_base(engine: &Engine, tick: u32) -> Input {
        run_input(engine, tick)
    }

    /// The shared bot that never spins, so a full gauge stays full and the explosion's cooldown
    /// runs out under it: every state of the gauge, the cooldown and the foes comes up.
    fn never_spins(engine: &Engine, tick: u32) -> Input {
        Input {
            smash: false,
            ..run_base(engine, tick)
        }
    }

    #[test]
    fn until_the_gauge_is_full_it_is_the_shared_bot() {
        let mut ticks = 0;
        umbrella_run(6_000, rune_bloom_input, |e, t| {
            if gauge_full(e) {
                return true;
            }
            assert_eq!(rune_bloom_input(e, t), run_base(e, t), "{t}");
            ticks += 1;
            false
        });
        assert!(ticks > 0, "the gauge was full on tick 0");
    }

    #[test]
    fn with_a_full_gauge_a_cooled_explosion_and_a_survivor_it_spins_alone() {
        let mut seen = None;
        umbrella_run(6_000, never_spins, |e, t| {
            if gauge_full(e)
                && explosion_cooldown(e).is_some_and(|c| c > 0)
                && spin_has_a_survivor(e)
                && !run_base(e, t).smash
            {
                let (got, want) = (rune_bloom_input(e, t), run_base(e, t));
                assert!(got.smash && !got.main, "{t} {got:?}");
                assert_eq!((got.move_x, got.move_y), (want.move_x, want.move_y), "{t}");
                assert_eq!((got.evade, got.skill), (want.evade, want.skill), "{t}");
                seen = Some(t);
                return true;
            }
            false
        });
        assert!(seen.is_some());
    }

    #[test]
    fn with_a_full_gauge_it_holds_the_spin_while_the_explosion_is_ready() {
        // A tick the shared bot presses `smash` on, with the gauge full and the explosion ready.
        let mut seen = None;
        umbrella_run(6_000, never_spins, |e, t| {
            if gauge_full(e) && explosion_cooldown(e) == Some(0) && run_base(e, t).smash {
                let (got, want) = (rune_bloom_input(e, t), run_base(e, t));
                assert!(!got.smash, "{t} {got:?}");
                assert_eq!(Input { smash: true, ..got }, want, "{t}");
                seen = Some(t);
                return true;
            }
            false
        });
        assert!(seen.is_some());
    }

    #[test]
    fn with_a_full_gauge_it_holds_the_spin_while_no_foe_would_outlive_it() {
        let mut seen = None;
        umbrella_run(6_000, never_spins, |e, t| {
            if gauge_full(e)
                && explosion_cooldown(e).is_some_and(|c| c > 0)
                && !spin_has_a_survivor(e)
                && run_base(e, t).smash
            {
                let (got, want) = (rune_bloom_input(e, t), run_base(e, t));
                assert!(!got.smash, "{t} {got:?}");
                assert_eq!(Input { smash: true, ..got }, want, "{t}");
                seen = Some(t);
                return true;
            }
            false
        });
        assert!(seen.is_some());
    }

    #[test]
    fn a_survivor_stands_beyond_the_reach_and_within_the_blast_of_a_foe_inside() {
        use stella_rain_core::fixed::Fx;
        let (reach, blast) = spin_and_blast();
        let at = |d: i64| Point {
            x: Fx(i32::try_from(d).unwrap()),
            y: Fx(0),
        };
        let me = at(0);
        let beyond = reach + SURVIVOR_MARGIN + 1;
        // No foe beyond the reach.
        assert!(!survivor(me, &[at(reach - 1), at(reach)], reach, blast));
        // One just inside the margin of the reach: the spin still kills it.
        assert!(!survivor(
            me,
            &[at(reach - 1), at(reach + SURVIVOR_MARGIN)],
            reach,
            blast
        ));
        // One beyond the reach but farther than the blast from every foe inside it.
        assert!(!survivor(
            me,
            &[at(reach - 1), at(beyond + blast)],
            reach,
            blast
        ));
        // One beyond, nothing inside.
        assert!(!survivor(me, &[at(beyond)], reach, blast));
        // One inside and one just beyond within the blast: the explosion has a target.
        let near = reach - 1;
        assert!(survivor(me, &[at(near), at(beyond)], reach, blast));
        // A foe exactly at the reach is inside it.
        assert!(survivor(me, &[at(reach), at(beyond)], reach, blast));
        // Exactly the blast away from the foe inside counts; one farther does not.
        let inside = beyond - blast;
        assert!(survivor(me, &[at(inside), at(beyond)], reach, blast));
        assert!(!survivor(me, &[at(inside - 1), at(beyond)], reach, blast));
    }

    #[test]
    fn without_the_explosion_it_holds_the_spin_all_the_same() {
        // Thunder is the starting rune and the explosion is never held. A tick with the gauge
        // full, a survivor, another rune on cooldown, and the shared bot pressing smash: the
        // spin waits for the explosion's cooldown, which a missing explosion never has.
        let mut seen = None;
        umbrella_run_with("thunder", 6_000, never_spins, |e, t| {
            let cooling_other = e.snapshot().players[0]
                .runes
                .iter()
                .any(|v| v.cooldown_left > 0);
            if gauge_full(e)
                && explosion_cooldown(e).is_none()
                && cooling_other
                && spin_has_a_survivor(e)
                && run_base(e, t).smash
            {
                let (got, want) = (rune_bloom_input(e, t), run_base(e, t));
                assert!(!got.smash, "{t} {got:?}");
                assert_eq!(Input { smash: true, ..got }, want, "{t}");
                seen = Some(t);
                return true;
            }
            false
        });
        assert!(seen.is_some());
    }

    #[test]
    fn with_no_gauge_it_is_the_shared_bot_even_where_that_presses_smash() {
        // Before the style's pick the player has no gauge; the explosion is held and ready, so a
        // gauge read as full would hold the spin where the shared bot presses it.
        let (mut none, mut smashing) = (0, 0);
        umbrella_run(6_000, rune_bloom_input, |e, t| {
            if e.snapshot().players[0].gauge.is_some() {
                return true;
            }
            let base = run_base(e, t);
            assert_eq!(rune_bloom_input(e, t), base, "{t}");
            none += 1;
            smashing += usize::from(base.smash);
            false
        });
        assert!(
            none > 0 && smashing > 0,
            "{none} ticks, {smashing} smashing"
        );
    }

    #[test]
    fn a_gauge_is_full_only_with_a_length_that_it_has_reached() {
        let view = |value, max| GaugeView { value, max };
        assert!(!gauge_is_full(None));
        // A gauge of length 0 is never full, whatever it holds.
        assert!(!gauge_is_full(Some(&view(0, 0))));
        assert!(!gauge_is_full(Some(&view(5, 0))));
        assert!(!gauge_is_full(Some(&view(99, 100))));
        assert!(gauge_is_full(Some(&view(100, 100))));
        assert!(gauge_is_full(Some(&view(101, 100))));
    }

    #[test]
    fn a_survivor_needs_a_foe_inside_the_reach_and_reads_both_axes() {
        use stella_rain_core::fixed::Fx;
        let (reach, blast) = spin_and_blast();
        let at = |d: i64| Point {
            x: Fx(i32::try_from(d).unwrap()),
            y: Fx(0),
        };
        let up = |d: i64| Point {
            x: Fx(0),
            y: Fx(i32::try_from(d).unwrap()),
        };
        let me = at(0);
        let beyond = reach + SURVIVOR_MARGIN + 1;
        // No foe inside the reach: the one just past it and the one beyond the margin are both
        // out of the spin's first hit, so nothing opens the explosion.
        assert!(!survivor(me, &[at(reach + 1), at(beyond)], reach, blast));
        // The same pair on the y axis: an inside foe and one beyond the margin within the blast.
        let near = reach - 1;
        assert!(survivor(me, &[up(near), up(beyond)], reach, blast));
        // A foe inside on one axis and one beyond on the other, farther than the blast apart.
        assert!(!survivor(me, &[at(near), up(beyond)], reach, blast));
    }
}
