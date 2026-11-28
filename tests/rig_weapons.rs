//! The rig bot on the wave's three weapons (the Yo-Yo, the Umbrella and the Giant Tuna): each style
//! is played by a recorded, replayable run of the rig, and each style's effect is read from the run.
//! The bot's steering is opt-in (`party_bot::Steer`); every existing rig and party case keeps the
//! plain bot, so no corpus case is re-recorded.

use std::sync::OnceLock;

use stella_rain_core::engine::{Engine, Outcome};
use stella_rain_core::input::EquipAction;
use stella_rain_core::pack::Pack;
use stella_rain_core::run_replay::{RunReplay, verify_run};

use crate::corpus_tuna::bundled_numbers;
use crate::party_bot::{PartyBot, RigParty, RigRun, RigTally, Steer, mix, sight};
use crate::steer_bot::{charge_input, combo_input, counter_input};
use crate::zone_bot::run_input;

const YO_YO: &str = "giant_yo_yo";
const UMBRELLA: &str = "giant_umbrella";
const TUNA: &str = "giant_tuna";

/// The three styles of each weapon, in the order the pack lists them.
const STYLES: [(&str, [&str; 3]); 3] = [
    (YO_YO, ["big_top", "counter_snap", "echo_string"]),
    (UMBRELLA, ["rune_bloom", "parry_plunge", "rain_dance"]),
    (TUNA, ["spring_tide", "encore", "down_specialist"]),
];

/// The (world seed, bot seed) pairs every style is played on: the pairs of the rig's own cases
/// (`EQUIP_RIG_SEEDS`). Measured on all three: a style's effect shows from tick 235
/// (size stacks), 279 (Echo String's repeats), 337 (Rain Dance's) and its first spend, counter take
/// or release after its pick (tick 238 to 322); the weakest margin is Rune Bloom's first spin,
/// the smash coming once the gauge fills, at the Umbrella's x1.5 tempo.
const SEEDS: [(u64, u64); 3] = [(2, 2), (1, 3), (1, 1)];

/// The length of a weapon run: a multiple of 600 at most 3,600 in which every style reaches its
/// predicate on every seed (measured: all 24 covered runs, Running at the end, 3,600 ticks; at
/// 3,000 and 3,300 Rune Bloom's and Parry Plunge's runs are not yet at their spin or counter).
const RUN_TICKS: u32 = 3600;

/// What the rig does not cover: Down Specialist's knockdown. A knockdown is refused on a foe with 0
/// hit points, and the Tuna's smash kills a regular enemy first, so on the placeholder numbers the
/// knockdown rarely lands; a case needs a regular enemy that survives a knockdown hit.
const NOT_COVERED: &str = "down_specialist: knockdown (refused on a foe at 0 hit points; the smash kills a regular enemy first)";

/// The steering each style is played with: the driver that reaches its effect.
fn driver(style: &str) -> Steer {
    match style {
        "counter_snap" | "parry_plunge" => Steer::Counter,
        "encore" => Steer::Combo,
        "spring_tide" => Steer::Charge(bundled_numbers().charge_level),
        _ => Steer::Zone,
    }
}

/// One recorded weapon run.
struct Played {
    weapon: &'static str,
    style: &'static str,
    seeds: (u64, u64),
    replay: RunReplay,
    run: RigRun,
    tally: RigTally,
}

fn play(weapon: &'static str, style: &'static str, seeds: (u64, u64)) -> Played {
    let rec = RigParty::new(1)
        .equipment()
        .builds()
        .weapon(weapon)
        .styles(&[style])
        .steer(driver(style))
        .seed(seeds.0)
        .bot_seed(seeds.1)
        .ticks(RUN_TICKS)
        .case("rig_weapon")
        .play();
    let replay = rec.replay();
    let run = RigRun::of(&replay);
    let tally = run.tally(&replay);
    Played {
        weapon,
        style,
        seeds,
        replay,
        run,
        tally,
    }
}

/// All 27 runs, played once.
fn runs() -> &'static [Played] {
    static RUNS: OnceLock<Vec<Played>> = OnceLock::new();
    RUNS.get_or_init(|| {
        let mut all = Vec::new();
        for (weapon, styles) in STYLES {
            for style in styles {
                for seeds in SEEDS {
                    all.push(play(weapon, style, seeds));
                }
            }
        }
        all
    })
}

fn of(weapon: &str, style: &str) -> impl Iterator<Item = &'static Played> {
    let (weapon, style) = (weapon.to_string(), style.to_string());
    runs()
        .iter()
        .filter(move |p| p.weapon == weapon && p.style == style)
}

/// The world tick of a run's first `TreePick` action.
fn first_pick(p: &Played) -> Option<u32> {
    p.run
        .actions
        .iter()
        .find(|(_, acts)| matches!(acts[0], Some(EquipAction::TreePick { .. })))
        .map(|(t, _)| *t)
}

/// The ids a run's tree picks took, in order: each pick resolved through the offer's options.
fn picked_ids(p: &Played) -> Vec<String> {
    let mut engine =
        Engine::start_party_with(&p.replay.setup, Pack::bundled().content(), 1).unwrap();
    let len = u32::try_from(p.run.ticks.len()).unwrap();
    let mut ids = Vec::new();
    for t in 0..len {
        for (_, acts) in p.run.actions.iter().filter(|(at, _)| *at == t) {
            if let Some(EquipAction::TreePick { option }) = acts[0] {
                let ready = engine.snapshot().players[0]
                    .tree_ready
                    .clone()
                    .expect("a tree pick is made at an offer");
                ids.push(ready.options[option as usize].as_str().to_string());
            }
        }
        p.run.play_onto(&mut engine, t, t + 1);
    }
    ids
}

/// Whether the style's effect shows in the run: each predicate reads the signals of the style's
/// own corpus promise, never a content number.
fn reached(p: &Played, style: &str) -> bool {
    let t = &p.tally;
    let after_pick = |first: Option<u32>| match (first, first_pick(p)) {
        (Some(hit), Some(pick)) => hit > pick,
        _ => false,
    };
    match style {
        "big_top" => t.gauge_spent > 0 && t.lingers_max > 0 && t.size_full.is_some(),
        "rune_bloom" => t.gauge_spent > 0 && t.lingers_max > 0 && t.spirit_max > 0,
        "counter_snap" | "parry_plunge" => t.windows > 0 && t.taken_ticks > 0,
        "echo_string" | "rain_dance" => after_pick(t.first_repeat),
        "spring_tide" => t.gauge_spent > 0 && t.spirit_max > 0 && t.releases > 0,
        "encore" => t.encore_ready > 0 && t.deep_starts > 0,
        other => panic!("{other} has no predicate: {NOT_COVERED}"),
    }
}

/// `reached` for the styles the rig covers; Down Specialist is named as not covered.
fn covered(style: &str) -> bool {
    style != "down_specialist"
}

#[test]
fn the_plain_bot_is_todays_bot() {
    let mut engine = Engine::start_party_with(
        &crate::common::run::time_limit_setup(),
        Pack::bundled().content(),
        3,
    )
    .unwrap();
    for t in 0..200 {
        for seed in 1..=20u64 {
            let bot = PartyBot::building(seed);
            assert_eq!(bot.steer, Steer::Plain);
            for slot in 0..3u8 {
                assert_eq!(
                    bot.input(&engine, slot, t),
                    bot.decide(&sight(&engine, slot), slot, t),
                    "seed {seed} slot {slot} tick {t}"
                );
            }
        }
        engine.step(&[Default::default(); 3]);
    }
}

#[test]
fn a_steer_plays_the_shared_bots_input() {
    let rec = RigParty::new(1)
        .equipment()
        .weapon(YO_YO)
        .styles(&["counter_snap"])
        .ticks(600)
        .case("steer")
        .play();
    let engine = rec.engine();
    let level = bundled_numbers().charge_level;
    for (steer, want) in [
        (Steer::Zone, run_input(engine, 7)),
        (Steer::Counter, counter_input(engine, 7)),
        (Steer::Combo, combo_input(engine, 7)),
        (Steer::Charge(level), charge_input(level)(engine, 7)),
    ] {
        let bot = PartyBot {
            seed: 1,
            builds: true,
            steer,
        };
        assert_eq!(bot.input(engine, 0, 7), want, "{steer:?}");
    }
}

#[test]
#[should_panic(expected = "party of 1")]
fn a_steer_needs_a_party_of_one() {
    let _ = RigParty::new(2).steer(Steer::Zone);
}

#[test]
fn every_weapon_run_survives_and_replays() {
    for p in runs() {
        let what = format!("{} {} seeds {:?}", p.weapon, p.style, p.seeds);
        let bytes = p.replay.to_bytes();
        assert!(bytes.len() < 64 * 1024, "{what}: {} bytes", bytes.len());
        let v = verify_run(&bytes).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_eq!(
            v.outcome,
            Outcome::Running,
            "{what} ended at {}",
            p.replay.ticks
        );
        assert_eq!(p.replay.ticks, RUN_TICKS, "{what}");
        let mut engine =
            Engine::start_party_with(&p.replay.setup, Pack::bundled().content(), 1).unwrap();
        p.run.play_onto(&mut engine, 0, RUN_TICKS);
        assert_eq!(engine.tick(), RUN_TICKS, "{what}");
    }
}

#[test]
fn the_locked_style_is_the_one_picked() {
    for p in runs() {
        let ids = picked_ids(p);
        assert_eq!(
            ids.first().map(String::as_str),
            Some(p.style),
            "{} seeds {:?}: {ids:?}",
            p.weapon,
            p.seeds
        );
    }
}

#[test]
fn every_style_of_every_weapon_is_picked_by_some_seed() {
    for (weapon, styles) in STYLES {
        let mut taken = std::collections::BTreeSet::new();
        for seed in 1..=20u64 {
            let rec = RigParty::new(1)
                .equipment()
                .builds()
                .weapon(weapon)
                .bot_seed(seed)
                .ticks(RUN_TICKS)
                .case("pick")
                .play();
            let replay = rec.replay();
            let p = Played {
                weapon,
                style: styles[0],
                seeds: (0, seed),
                run: RigRun::of(&replay),
                tally: RigTally::default(),
                replay,
            };
            let ids = picked_ids(&p);
            let first = ids
                .first()
                .unwrap_or_else(|| panic!("{weapon}: no pick, seed {seed}"));
            let at = usize::try_from(mix(seed, 0, 5) % 3).unwrap();
            assert_eq!(first, styles[at], "{weapon} seed {seed}");
            taken.insert(first.clone());
        }
        assert_eq!(taken.len(), 3, "{weapon}: {taken:?}");
    }
}

#[test]
fn the_rig_reaches_the_yo_yos_styles() {
    reaches_and_separates(YO_YO);
}

#[test]
fn the_rig_reaches_the_umbrellas_styles() {
    reaches_and_separates(UMBRELLA);
}

#[test]
fn the_rig_reaches_the_tunas_styles() {
    reaches_and_separates(TUNA);
}

/// Each covered style's predicate holds on every seed of its own run and fails on every run of the
/// weapon's other styles.
fn reaches_and_separates(weapon: &str) {
    let styles = STYLES.iter().find(|(w, _)| *w == weapon).unwrap().1;
    for style in styles.into_iter().filter(|s| covered(s)) {
        for own in of(weapon, style) {
            assert!(
                reached(own, style),
                "{weapon} {style} seeds {:?}: {:?}",
                own.seeds,
                own.tally
            );
        }
        for other in styles.into_iter().filter(|s| *s != style) {
            for p in of(weapon, other) {
                assert!(
                    !reached(p, style),
                    "{style}'s predicate holds on {other} seeds {:?}: {:?}",
                    p.seeds,
                    p.tally
                );
            }
        }
    }
}

#[test]
fn down_specialist_is_played_and_named_as_not_covered() {
    assert!(!covered("down_specialist"));
    assert!(NOT_COVERED.contains("knockdown"));
    // Its run is a survivor and a pick like the others (the two tests above); if it does knock a
    // foe down that is a note, never a failure.
    for p in of(TUNA, "down_specialist") {
        assert_eq!(p.replay.ticks, RUN_TICKS, "{:?}", p.seeds);
    }
}
