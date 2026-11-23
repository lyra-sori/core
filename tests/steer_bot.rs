//! Steering for the Yo-Yo and Umbrella run cases that the shared run bot (`zone_bot::run_input`)
//! cannot play: it evades only before `BRAVE_FROM` and presses `main` three times in a 60-tick cycle, so a
//! counter is never taken late in a run and a combo never reaches its fifth step. Beside
//! `zone_bot.rs`, not in `common`: `tests/common/` is a bench input.

use crate::zone_bot::{run_input, run_input_for};
use stella_rain_core::engine::Engine;
use stella_rain_core::input::Input;
use stella_rain_core::snapshot::EntityKind;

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
}
