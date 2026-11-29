//! The Staff's Starfall kinds, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of
//! `crescendo` and `smash_linger` into their grant, every value clamped again at the fold, the
//! press bound written once in `held_at`, and the proof that naming them moves nothing. A child of
//! `down_tests`, using its rig. Every number is a test value, not content.

use super::*;
use crate::expertise::{MAX_COUNTED_PRESSES, MAX_HIT_STOP_TICKS};
use crate::expertise::{StepRef, StyleKind};
use crate::sim::world::{CrescendoGrant, LingerGrant, StarfallGrant, starfall_fold};

fn kind(v: Value) -> StyleKind {
    serde_json::from_value(v).expect("a kind")
}

fn crescendo(burst: u32, aura: u32, stagger: u32, stop: u32) -> StyleKind {
    kind(
        json!({ "type": "crescendo", "burst_pct": burst, "aura_pct": aura,
        "stagger_pct": stagger, "hit_stop_ticks": stop }),
    )
}

fn aaaab() -> Value {
    json!(["main", "main", "main", "main", "smash"])
}

fn aaaaab() -> Value {
    json!(["main", "main", "main", "main", "main", "smash"])
}

fn linger(steps: Value, ticks: u32, rate: u32, damage: u32) -> StyleKind {
    kind(
        json!({ "type": "smash_linger", "steps": steps, "ticks": ticks,
        "rate_ticks": rate, "damage_pct": damage }),
    )
}

fn values_linger() -> StyleKind {
    linger(json!([aaaab(), aaaaab()]), 60, 15, 50)
}

fn fold_all(kinds: &[StyleKind]) -> Option<StarfallGrant> {
    let mut g = None;
    for k in kinds {
        starfall_fold(&mut g, k);
    }
    g
}

fn crescendo_grant(burst: u32, aura: u32, stagger: u32, stop: u32) -> CrescendoGrant {
    CrescendoGrant {
        burst_pct: burst,
        aura_pct: aura,
        stagger_pct: stagger,
        hit_stop_ticks: stop,
    }
}

fn step(v: Value) -> StepRef {
    serde_json::from_value(v).expect("a step")
}

#[test]
fn the_starfall_kinds_fold_place_by_place() {
    // Style level: nothing named yet.
    assert_eq!(fold_all(&[]), None);
    let style = fold_all(&[crescendo(10, 30, 30, 2)]).expect("a grant");
    assert_eq!(style.crescendo, Some(crescendo_grant(10, 30, 30, 2)));
    assert_eq!(style.linger, None);
    // Upgrade 1 restates wholesale: a field it leaves 0 is 0, not the earlier value.
    let restated = fold_all(&[crescendo(10, 30, 30, 2), crescendo(12, 40, 40, 0)]).unwrap();
    assert_eq!(restated.crescendo, Some(crescendo_grant(12, 40, 40, 0)));
    // Upgrade 2: the area, with both steps.
    let both = fold_all(&[
        crescendo(10, 30, 30, 2),
        crescendo(12, 40, 40, 2),
        values_linger(),
    ])
    .unwrap();
    assert_eq!(both.crescendo, Some(crescendo_grant(12, 40, 40, 2)));
    assert_eq!(
        both.linger,
        Some(LingerGrant {
            steps: vec![step(aaaab()), step(aaaaab())],
            ticks: 60,
            rate_ticks: 15,
            damage_pct: 50,
        })
    );
    // A later naming of the area replaces the earlier one wholesale.
    let later = fold_all(&[values_linger(), linger(json!([aaaab()]), 30, 10, 20)]).unwrap();
    assert_eq!(
        later.linger,
        Some(LingerGrant {
            steps: vec![step(aaaab())],
            ticks: 30,
            rate_ticks: 10,
            damage_pct: 20,
        })
    );
    assert_eq!(later.crescendo, None);
}

#[test]
fn the_press_bound_is_written_once() {
    let values = crescendo_grant(10, 30, 30, 2);
    assert_eq!(values.held_at(0), crescendo_grant(0, 0, 0, 0));
    // The design's +50% and +150% on AAAAAB (5 presses).
    assert_eq!(values.held_at(5), crescendo_grant(50, 150, 150, 10));
    assert_eq!(MAX_COUNTED_PRESSES, 16);
    let top = values.held_at(MAX_COUNTED_PRESSES);
    assert_eq!(top, crescendo_grant(100, 480, 480, 30));
    assert_eq!(values.held_at(17), top);
    assert_eq!(values.held_at(100), top);
    assert_eq!(values.held_at(15), crescendo_grant(100, 450, 450, 30));
    // Upgrade 1's numbers at 16 presses: each product held to its own cap.
    let up = crescendo_grant(12, 40, 40, 2).held_at(16);
    assert_eq!(up, crescendo_grant(100, 640, 640, 30));
    // The caps themselves, both sides: 6 presses of 16 burst is 96, 7 is held to 100.
    assert_eq!(crescendo_grant(16, 0, 0, 0).held_at(6).burst_pct, 96);
    assert_eq!(crescendo_grant(16, 0, 0, 0).held_at(7).burst_pct, 100);
    assert_eq!(crescendo_grant(0, 1000, 0, 0).held_at(1).aura_pct, 1000);
    assert_eq!(crescendo_grant(0, 1000, 0, 0).held_at(2).aura_pct, 1000);
    assert_eq!(crescendo_grant(0, 0, 0, 15).held_at(2).hit_stop_ticks, 30);
    assert_eq!(crescendo_grant(0, 0, 0, 15).held_at(3).hit_stop_ticks, 30);
    assert_eq!(MAX_HIT_STOP_TICKS, 30);
}

#[test]
fn every_number_is_held_again_at_the_fold() {
    let held = |k: StyleKind| fold_all(&[k]).expect("a grant");
    let c = held(crescendo(5000, 5000, 5000, 500)).crescendo.unwrap();
    assert_eq!(c, crescendo_grant(100, 1000, 1000, 30));
    let l = held(linger(json!([aaaab()]), 5000, 9999, 5000))
        .linger
        .unwrap();
    assert_eq!((l.ticks, l.rate_ticks, l.damage_pct), (1800, 1800, 1000));
    let l = held(linger(json!([aaaab()]), 60, 9999, 50)).linger.unwrap();
    assert_eq!((l.ticks, l.rate_ticks, l.damage_pct), (60, 60, 50));
    let l = held(linger(json!([aaaab()]), 0, 0, 0)).linger.unwrap();
    assert_eq!((l.ticks, l.rate_ticks, l.damage_pct), (1, 1, 1));
}

#[test]
fn a_naming_the_validator_would_refuse_changes_nothing() {
    let path = |n: usize| {
        let all = [
            aaaab(),
            aaaaab(),
            json!(["main", "main", "main", "smash"]),
            json!(["main", "main", "smash"]),
            json!(["main", "smash"]),
        ];
        json!(all[..n])
    };
    let refused = [
        crescendo(0, 0, 0, 0),
        linger(json!([]), 60, 15, 50),
        linger(path(5), 60, 15, 50),
        linger(json!(["smashes"]), 60, 15, 50),
        linger(json!([["main", "main"]]), 60, 15, 50),
        linger(json!(["normals"]), 60, 15, 50),
        linger(json!([aaaab(), aaaab()]), 60, 15, 50),
    ];
    let set = fold_all(&[crescendo(10, 30, 30, 2), values_linger()]);
    for k in &refused {
        let mut none = None;
        starfall_fold(&mut none, k);
        assert_eq!(none, None, "{k:?}");
        let mut g = set.clone();
        starfall_fold(&mut g, k);
        assert_eq!(g, set, "{k:?}");
    }
    // The cap itself is accepted: four steps, and the same kinds one over are the refusals above.
    assert!(
        fold_all(&[linger(path(4), 60, 15, 50)])
            .and_then(|g| g.linger)
            .is_some_and(|l| l.steps.len() == 4)
    );
}

/// One sample of every other kind, as the reactions' tests read them.
#[test]
fn every_other_kind_changes_nothing() {
    let pack: Value = serde_json::from_slice(crate::pack::Pack::BUNDLED).unwrap();
    let mut samples: Vec<StyleKind> = vec![
        kind(json!({ "type": "reaction_pct", "pct": 30 })),
        kind(json!({ "type": "reaction_stagger_pct", "pct": 300 })),
        kind(json!({ "type": "reaction_poise", "damage": 20 })),
        kind(json!({ "type": "aura_cooldown_pct", "class": "rune", "pct": 20 })),
        kind(json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 })),
        kind(json!({ "type": "element_of", "source": "cycle", "full_gauge": true })),
        kind(json!({ "type": "ride", "max_ticks_pct": 10, "ram_pct": 10 })),
        kind(json!({ "type": "down_bonus_pct", "pct": 1 })),
        kind(json!({ "type": "smash_damage_pct", "pct": 1 })),
        kind(json!({ "type": "area_bonus", "ticks_pct": 10 })),
    ];
    for w in pack["expertise"]["weapons"].as_array().unwrap() {
        for style in w["styles"].as_array().unwrap() {
            for k in style["kinds"].as_array().unwrap() {
                samples.push(kind(k.clone()));
            }
        }
    }
    let set = fold_all(&[crescendo(10, 30, 30, 2), values_linger()]);
    for k in &samples {
        assert!(!matches!(
            k,
            StyleKind::Crescendo(_) | StyleKind::SmashLinger(_)
        ));
        let mut none = None;
        starfall_fold(&mut none, k);
        assert_eq!(none, None, "{:?}", k.name());
        let mut g = set.clone();
        starfall_fold(&mut g, k);
        assert_eq!(g, set, "{:?}", k.name());
    }
}

// ---- The world's accessor ----

fn named_setup() -> Setup {
    Setup::new(vec![
        json!({ "type": "crescendo", "burst_pct": 10, "aura_pct": 30,
        "stagger_pct": 30, "hit_stop_ticks": 2 }),
    ])
    .level(
        0,
        vec![
            json!({ "type": "crescendo", "burst_pct": 12, "aura_pct": 40,
            "stagger_pct": 40, "hit_stop_ticks": 2 }),
        ],
    )
    .level(
        1,
        vec![
            json!({ "type": "smash_linger", "steps": [aaaab(), aaaaab()],
            "ticks": 60, "rate_ticks": 15, "damage_pct": 50 }),
        ],
    )
    .unchecked()
}

fn neutral() -> Value {
    json!({ "type": "down_bonus_pct", "pct": 1 })
}

fn area() -> Value {
    json!({ "type": "area_bonus", "ticks_pct": 10 })
}

/// The path of `named_setup` with a crescendo that names only the presentation number: no outcome
/// reads `hit_stop_ticks`, and a `smash_linger` that lists smashes the script never presses (AAB,
/// AAAB) opens nothing, so the world plays as one naming neither.
fn quiet_setup() -> Setup {
    let stop = json!({ "type": "crescendo", "burst_pct": 0, "aura_pct": 0,
        "stagger_pct": 0, "hit_stop_ticks": 2 });
    Setup::new(vec![stop.clone()])
        .level(0, vec![stop])
        .level(
            1,
            vec![
                json!({ "type": "smash_linger", "steps": [["main", "main", "smash"], ["main", "main", "main", "smash"]],
            "ticks": 60, "rate_ticks": 15, "damage_pct": 50 }),
            ],
        )
        .unchecked()
}

/// The same path naming neither kind: every non-dormant part byte for byte, a neutral kind in
/// place of each dormant kind.
fn baseline_setup() -> Setup {
    Setup::new(vec![neutral()])
        .level(0, vec![area()])
        .level(1, vec![area()])
        .unchecked()
}

#[test]
fn the_world_folds_the_starfall_kinds_along_the_path() {
    let mut r = rig(&named_setup(), 1);
    let want = [
        (0, Some(crescendo_grant(10, 30, 30, 2)), false),
        (1, Some(crescendo_grant(12, 40, 40, 2)), false),
        (2, Some(crescendo_grant(12, 40, 40, 2)), true),
    ];
    for (taken, crescendo, linger) in want {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_starfall);
        let g = world.starfall_of(state, ME).expect("a grant");
        assert_eq!(g.crescendo, crescendo, "{taken}");
        assert_eq!(g.linger.is_some(), linger, "{taken}");
    }
}

#[test]
fn a_run_naming_none_has_none() {
    let mut r = rig(&baseline_setup(), 1);
    places(&mut r, 2);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_starfall);
    assert_eq!(world.starfall_of(state, ME), None);
}

// ---- Nothing moves ----

struct Played {
    log: Vec<(u32, DomainEvent)>,
    hashes: Vec<u64>,
    hash: u64,
    rng: String,
    parts: Vec<Vec<DomainEvent>>,
    /// The count of lingering areas after every tick.
    lingers: Vec<usize>,
    /// Player 0's `(hp, down_ticks, out)` after the case's trouble.
    trouble: (u32, u32, bool),
    /// What the world held at player 0 at the end of the trouble.
    held: Option<StarfallGrant>,
    /// The `(step started, hit landed)` counts of AAAAB and AAAAAB.
    reached: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
enum Case {
    Plain,
    Hit,
    Downed,
    Revived,
}

/// A rig with the weapon gauge of player 0 and the count of lingering areas recorded after every
/// tick.
struct Tape {
    r: Rig,
    gauges: Vec<u32>,
    lingers: Vec<usize>,
}

impl Tape {
    fn tick(&mut self, who: &[u8], input: Input) {
        self.r.tick_who(who, input);
        self.gauges
            .push(st(&mut self.r.e).players[ME].combat.weapon_gauge);
        self.lingers.push(st(&mut self.r.e).lingers.len());
    }

    fn idle(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.tick(&[0], Input::default());
        }
    }

    fn walk(&mut self, presses: &str, tail: u32) {
        let base = self.r.depth();
        for (i, p) in presses.chars().enumerate() {
            let mut waited = 0;
            self.tick(&[0], Input::default());
            self.tick(&[0], press(p == 'B'));
            while usize::from(self.r.depth()) < usize::from(base) + i + 1 {
                self.tick(&[0], Input::default());
                waited += 1;
                assert!(waited < 300, "the press {p} at {i} is never taken");
            }
        }
        self.idle(tail);
    }

    fn reset(&mut self) {
        for _ in 0..600 {
            if self.r.depth() == 0 {
                return;
            }
            self.tick(&[0], Input::default());
        }
        panic!("the combo never resets");
    }
}

/// A foe's shot lands on player 0 (a hit taken, as the Bike's script does).
fn take_a_hit(r: &mut Rig) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let shot = crate::sim::Shot {
        at: state.players[ME].at,
        owner: EntityId(99),
        friendly: false,
        damage: 100_000,
        damage_type: None,
        breaks_charge: false,
        smash: None,
        combo: false,
        rune: None,
        chain: false,
        dot: false,
    };
    let by = crate::sim::Blame {
        kind: crate::event::HitKind::Attack,
        by: crate::sim::Culprit::Run(crate::sim::world::AttackIndex(0)),
    };
    let mut events = Vec::new();
    crate::sim::hurt_player(world, state, ME, shot, by, &mut events);
    let ticks = r.ticks;
    r.log.extend(events.into_iter().map(|e| (ticks, e)));
}

fn held(r: &mut Rig) -> Option<StarfallGrant> {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    world.starfall_of(state, ME).cloned()
}

/// AA, B, AAAAB, AAAAAB, a hit taken (in the `Hit` case), a dash and an idle stretch, with the
/// case's player trouble after the last combo.
fn play(setup: &Setup, case: Case) -> Played {
    let mut t = Tape {
        r: rig_party(setup, 1, 2),
        gauges: Vec::new(),
        lingers: Vec::new(),
    };
    places(&mut t.r, 3);
    let mut hashes = Vec::new();
    let mut parts = Vec::new();
    let mut trouble = (0, 0, false);
    let mut seen = None;
    let mut reached = Vec::new();
    for (i, (path, tail)) in [("AA", 30), ("B", 30), ("AAAAB", 60), ("AAAAAB", 60)]
        .into_iter()
        .enumerate()
    {
        let from = t.r.log.len();
        t.walk(path, tail);
        t.reset();
        hashes.push(t.r.e.state_hash());
        parts.push(
            t.r.log[from..]
                .iter()
                .map(|(_, e)| e.clone())
                .collect::<Vec<_>>(),
        );
        if i >= 2 {
            let part = &parts[i];
            reached.push(
                part.iter()
                    .filter(|e| matches!(e, DomainEvent::Hit { .. }))
                    .count(),
            );
        }
        if i == 3 {
            match case {
                Case::Plain => {}
                Case::Hit => take_a_hit(&mut t.r),
                Case::Downed | Case::Revived => {
                    st(&mut t.r.e).players[ME].hp = 0;
                    t.tick(&[0], Input::default());
                    if matches!(case, Case::Revived) {
                        let hold = Input {
                            interact: true,
                            ..Input::default()
                        };
                        for _ in 0..=crate::sim::state::REVIVE_HOLD_TICKS {
                            t.tick(&[1], hold);
                        }
                        t.idle(5);
                    }
                }
            }
            let p = &st(&mut t.r.e).players[ME];
            trouble = (p.hp, p.down_ticks, p.out);
            seen = held(&mut t.r);
        }
    }
    let from = t.r.log.len();
    t.tick(
        &[0],
        Input {
            evade: true,
            ..Input::default()
        },
    );
    t.idle(90);
    hashes.push(t.r.e.state_hash());
    parts.push(t.r.log[from..].iter().map(|(_, e)| e.clone()).collect());
    assert_eq!(
        held(&mut t.r),
        seen,
        "{case:?}: the numbers stand to the end"
    );
    Played {
        trouble,
        held: seen,
        hash: t.r.e.state_hash(),
        hashes,
        parts,
        lingers: t.lingers,
        rng: format!("{:?}", st(&mut t.r.e).rng),
        log: t.r.log,
        reached,
    }
}

/// A style naming both kinds plays as the same style naming neither: the same events (every
/// entry, in order), hashes after each part and at the end, streams, and no lingering area on any
/// tick, in a plain run, with a hit taken, with the player downed and revived. The named world
/// holds the numbers and the script plays AAAAB and AAAAAB with hits on each. Passes at once:
/// nothing reads a grant. Seen red under two scratch mutations (each reverted): a rule-shaped read
/// of `StarfallGrant.crescendo` in `collide.rs` (its burst percent added to a player's dealt
/// damage), and `zones::open_linger` called from the hit path with a node built from the
/// `smash_linger` grant. The rig does not see a read placed after the hit event, in
/// `damage::land` (it caps foe hit points), nor a bare `open_linger` call (no node to open).
#[test]
fn a_run_naming_the_starfall_kinds_plays_as_one_naming_neither() {
    for case in [Case::Plain, Case::Hit, Case::Downed, Case::Revived] {
        let base = play(&baseline_setup(), case);
        let dormant = play(&quiet_setup(), case);
        assert!(dormant.log == base.log, "{case:?}: the same events");
        assert_eq!(
            dormant.parts, base.parts,
            "{case:?}: the same events per part"
        );
        assert_eq!(
            dormant.hashes, base.hashes,
            "{case:?}: the same hash per part"
        );
        assert_eq!(dormant.hash, base.hash, "{case:?}: the same final hash");
        assert_eq!(dormant.rng, base.rng, "{case:?}: the same streams");
        assert_eq!(dormant.lingers, base.lingers, "{case:?}");
        assert!(
            dormant.lingers.iter().all(|n| *n == 0),
            "{case:?}: no area ever opens"
        );
        assert!(!dormant.lingers.is_empty());
        // The script's two smash combos landed hits in both runs.
        assert_eq!(dormant.reached, base.reached, "{case:?}");
        assert!(
            dormant.reached.iter().all(|n| *n > 0),
            "{case:?}: AAAAB and AAAAAB hit: {:?}",
            dormant.reached
        );
        assert_eq!(base.held, None, "{case:?}");
        let grant = dormant
            .held
            .clone()
            .expect("the dormant world holds the numbers");
        assert_eq!(
            grant.crescendo,
            Some(crescendo_grant(0, 0, 0, 2)),
            "{case:?}"
        );
        assert_eq!(grant.linger.map(|l| l.steps.len()), Some(2), "{case:?}");
        assert_eq!(dormant.trouble, base.trouble, "{case:?}");
        let (hp, down_ticks, out) = dormant.trouble;
        match case {
            Case::Plain => assert!(hp > 0 && down_ticks == 0 && !out),
            Case::Hit => assert!(hp > 0 && down_ticks == 0 && !out, "hit: {hp}"),
            Case::Downed => assert_eq!((hp, out, down_ticks), (0, false, 1), "downed"),
            Case::Revived => assert!(hp > 0 && down_ticks == 0 && !out, "revived"),
        }
    }
}

/// A savepoint restores the named run: the same hash and the same next 120 ticks.
#[test]
fn a_savepoint_of_a_run_naming_the_starfall_kinds_restores_it() {
    let setup = named_setup();
    let mut a = rig(&setup, 1);
    places(&mut a, 3);
    // The savepoint holds the picks of the path: each pick's own option.
    for i in 0..st(&mut a.e).players.len() {
        let me = slot(u8::try_from(i).unwrap());
        if let Some(g) = st(&mut a.e).players.career_mut(me).expertise.as_mut() {
            g.path = vec![0; 3].into_iter().collect();
        }
    }
    a.walk("AAB", 0);
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_128,
        ..RunSetup::default()
    };
    let fresh = Engine::start_party_with(&run, &setup.content(), 1).expect("a run");
    let bytes = crate::savepoint::encode_state(&a.e);
    let (state, ledger, counted, stats) =
        crate::savepoint::decode_state(&bytes, &fresh).expect("the state decodes");
    let mut b = Rig {
        e: fresh.with_saved(state, ledger, counted, stats),
        at: a.at.clone(),
        lead: 0,
        foes: a.foes.clone(),
        boss: a.boss,
        flags: Vec::new(),
        hurt: 0,
        steps: Vec::new(),
        dealt: 0,
        log: Vec::new(),
        ticks: 0,
        hp_cap: None,
        hps: Vec::new(),
        trace: None,
    };
    assert_eq!(a.e.state_hash(), b.e.state_hash(), "restored");
    // The file of the run: its header names the format this build writes and the saved hash.
    let file = crate::savepoint::save(
        &a.e,
        &crate::run_replay::RunRecorder::start_with(&run, &setup.content())
            .expect("a recorder")
            .replay(),
    );
    assert_eq!(
        &file[4..8],
        &crate::savepoint::SAVEPOINT_FORMAT.to_le_bytes()
    );
    let head = crate::savepoint::Savepoint::from_bytes(&file).expect("the file parses");
    assert_eq!(head.header().format, crate::savepoint::SAVEPOINT_FORMAT);
    assert_eq!(head.header().state_hash, a.e.state_hash(), "saved hash");
    assert_eq!(head.header().state_hash, b.e.state_hash(), "restored hash");
    assert!(
        held(&mut b).is_some(),
        "the restored world holds the numbers"
    );
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}
