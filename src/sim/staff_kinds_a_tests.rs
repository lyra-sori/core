//! The Staff's cycle, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the weapon field
//! `element_cycle` and of the style kind `element_of` into their grants, every value clamped again
//! at the fold, and the proof that naming them moves nothing. A child of `down_tests`, using its
//! rig; the child lays the cycle over the Sword's weapon itself, so the rig gains no hook. Every
//! number is a test value, not content.

use super::*;
use crate::attack::DamageType;
use crate::expertise::{ElementSource, StepGroup, StepRef, StyleKind};
use crate::sim::world::{ElementCycleGrant, ElementOfGrant, element_cycle_fold, element_of_fold};
use crate::weapon::ElementCycle;

fn cycle_of(elements: &[&str]) -> ElementCycle {
    serde_json::from_value(json!({ "elements": elements })).expect("a cycle")
}

fn grant_of(elements: &[DamageType]) -> Option<ElementCycleGrant> {
    Some(ElementCycleGrant {
        elements: elements.to_vec(),
    })
}

#[test]
fn the_weapon_field_folds_to_its_grant() {
    use DamageType::*;
    assert_eq!(
        element_cycle_fold(&cycle_of(&["pyro", "hydro", "electro", "cryo"])),
        grant_of(&[Pyro, Hydro, Electro, Cryo])
    );
    assert_eq!(element_cycle_fold(&cycle_of(&["geo"])), grant_of(&[Geo]));
}

#[test]
fn a_hand_built_cycle_is_held_to_its_rules_again() {
    use DamageType::*;
    // A physical entry and a repeat are dropped (the first of a repeat kept).
    assert_eq!(
        element_cycle_fold(&cycle_of(&["pyro", "slash", "pyro", "hydro"])),
        grant_of(&[Pyro, Hydro])
    );
    // Nothing left of an all-physical cycle, or an empty one.
    assert_eq!(element_cycle_fold(&cycle_of(&["slash"])), None);
    assert_eq!(element_cycle_fold(&cycle_of(&[])), None);
    // Six distinct elements keep the first MAX_CYCLE_LEN (4).
    assert_eq!(
        element_cycle_fold(&cycle_of(&[
            "pyro", "hydro", "electro", "cryo", "anemo", "geo"
        ])),
        grant_of(&[Pyro, Hydro, Electro, Cryo])
    );
}

fn kind(v: Value) -> StyleKind {
    serde_json::from_value(v).expect("a kind")
}

fn of_steps(source: Value, steps: Value) -> StyleKind {
    kind(json!({ "type": "element_of", "source": source, "steps": steps }))
}

fn of_gauge(source: Value) -> StyleKind {
    kind(json!({ "type": "element_of", "source": source, "full_gauge": true }))
}

fn fold_all(kinds: &[StyleKind]) -> Option<ElementOfGrant> {
    let mut g = None;
    for k in kinds {
        element_of_fold(&mut g, k);
    }
    g
}

fn normals_grant(source: ElementSource) -> ElementOfGrant {
    ElementOfGrant {
        source,
        steps: Some(StepRef::Group(StepGroup::Normals)),
        full_gauge: false,
    }
}

fn gauge_grant(source: ElementSource) -> ElementOfGrant {
    ElementOfGrant {
        source,
        steps: None,
        full_gauge: true,
    }
}

#[test]
fn a_later_naming_replaces_the_earlier_one_wholesale() {
    let infusion = of_steps(json!("last_smash"), json!("normals"));
    let spellcard = of_gauge(json!("cycle"));
    assert_eq!(
        fold_all(std::slice::from_ref(&infusion)),
        Some(normals_grant(ElementSource::LastSmash))
    );
    // Nothing of the earlier naming stays: `steps` is none after.
    assert_eq!(
        fold_all(&[infusion, spellcard]),
        Some(gauge_grant(ElementSource::Cycle))
    );
    assert_eq!(
        fold_all(&[of_steps(
            json!({ "fixed": "geo" }),
            json!(["main", "smash"])
        )]),
        Some(ElementOfGrant {
            source: ElementSource::Fixed(DamageType::Geo),
            steps: Some(StepRef::Path(vec![Press::Main, Press::Smash])),
            full_gauge: false,
        })
    );
}

#[test]
fn a_naming_the_validator_would_refuse_changes_nothing() {
    let infusion = of_steps(json!("last_smash"), json!("normals"));
    // A fixed attack type: none at first, and an earlier grant stays.
    let strike = of_steps(json!({ "fixed": "strike" }), json!("normals"));
    assert_eq!(fold_all(std::slice::from_ref(&strike)), None);
    assert_eq!(
        fold_all(&[infusion.clone(), strike]),
        Some(normals_grant(ElementSource::LastSmash))
    );
    // Neither selector, and both.
    let neither = kind(json!({ "type": "element_of", "source": "cycle" }));
    let both = kind(
        json!({ "type": "element_of", "source": "cycle", "steps": "normals",
        "full_gauge": true }),
    );
    for bad in [neither, both] {
        assert_eq!(fold_all(std::slice::from_ref(&bad)), None);
        assert_eq!(
            fold_all(&[infusion.clone(), bad]),
            Some(normals_grant(ElementSource::LastSmash))
        );
    }
}

#[test]
fn any_other_kind_changes_nothing() {
    let other = kind(json!({ "type": "down_bonus_pct", "pct": 1 }));
    assert_eq!(fold_all(std::slice::from_ref(&other)), None);
    let infusion = of_steps(json!("last_smash"), json!("normals"));
    assert_eq!(
        fold_all(&[infusion, other]),
        Some(normals_grant(ElementSource::LastSmash))
    );
}

// ---- The world ----

pub(super) const CYCLE: [&str; 4] = ["pyro", "hydro", "electro", "cryo"];

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 3, "step_cap": 5,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn element_kind(source: Value, selector: (&str, Value)) -> Value {
    json!({ "type": "element_of", "source": source, selector.0: selector.1 })
}

fn neutral() -> Value {
    json!({ "type": "down_bonus_pct", "pct": 1 })
}

fn area() -> Value {
    json!({ "type": "area_bonus", "ticks_pct": 10 })
}

/// Elemental Infusion at the style level (the bonks take the last smash's element) and Spellcard
/// Levels at upgrade 2 (the beam takes the cycle's next); a neutral level at upgrade 1.
fn named_setup() -> Setup {
    Setup::new(vec![
        gauge(),
        neutral_second(),
        element_kind(json!("last_smash"), ("steps", json!("normals"))),
    ])
    .level(0, vec![neutral()])
    .level(
        1,
        vec![element_kind(json!("cycle"), ("full_gauge", json!(true)))],
    )
    .unchecked()
}

/// The same path naming none of the dormant kinds: the same gauge and the same levels.
fn baseline_setup() -> Setup {
    Setup::new(vec![gauge(), neutral_second()])
        .level(0, vec![neutral()])
        .level(1, vec![area()])
        .unchecked()
}

fn neutral_second() -> Value {
    json!({ "type": "smash_damage_pct", "pct": 1 })
}

/// The Sword's base tree names the cycle: the content of `setup` with its weapons laid over.
pub(super) fn content_with_cycle(
    setup: &Setup,
    elements: &[&str],
) -> crate::run_content::RunContent {
    let mut weapons = setup.value()["weapons"].clone();
    let w = weapons["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["id"] == "giant_sword")
        .expect("the Sword");
    w["trees"][0]["weapon"]["element_cycle"] = json!({ "elements": elements });
    let bytes = serde_json::to_vec(&weapons).unwrap();
    setup.content().with_weapons(
        crate::weapons::Weapons::parse(&bytes, crate::version::Versions::CURRENT)
            .expect("the cycle's weapons"),
    )
}

pub(super) fn rig_with(content: &crate::run_content::RunContent, foes: u32, players: u8) -> Rig {
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&run, content, players).expect("a run");
    while !st(&mut e).enemies.iter().any(|x| x.hp > 0 && !x.hidden()) {
        e.step(&[Input::default(); 3]);
    }
    let s = st(&mut e);
    let model = s
        .enemies
        .iter()
        .find(|x| x.hp > 0 && !x.hidden())
        .expect("one")
        .clone();
    s.enemies.clear();
    let mut ids = Vec::new();
    for i in 0..foes {
        let mut f = model.clone();
        f.id = EntityId(s.next_id + i);
        f.hp = BIG;
        f.max_hp = BIG;
        f.defence = 0;
        ids.push(f.id);
        s.enemies.push(f);
    }
    s.next_id += foes;
    for i in 0..players {
        let me = slot(i);
        let p = &mut s.players[me];
        p.hp = 1_000_000;
        p.max_hp = 1_000_000;
        p.invulnerable = 0;
        if let Some(g) = s.players.career_mut(me).expertise.as_mut() {
            g.style = Some(0);
            g.level = 10;
        }
    }
    Rig {
        e,
        at: vec![REACH; foes as usize],
        lead: 0,
        foes: ids,
        boss: None,
        flags: Vec::new(),
        hurt: 0,
        steps: Vec::new(),
        dealt: 0,
        log: Vec::new(),
        ticks: 0,
        hp_cap: None,
        hps: Vec::new(),
        trace: None,
    }
}

#[test]
fn the_world_folds_the_cycle_and_the_element_along_the_path() {
    let content = content_with_cycle(&named_setup(), &CYCLE);
    let mut r = rig_with(&content, 1, 1);
    for (taken, want) in [
        (0, Some(normals_grant(ElementSource::LastSmash))),
        (1, Some(normals_grant(ElementSource::LastSmash))),
        (2, Some(gauge_grant(ElementSource::Cycle))),
        (3, Some(gauge_grant(ElementSource::Cycle))),
    ] {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_element_of);
        assert_eq!(
            world.element_cycle().cloned(),
            grant_of(&[
                DamageType::Pyro,
                DamageType::Hydro,
                DamageType::Electro,
                DamageType::Cryo
            ])
        );
        assert_eq!(world.element_of(state, ME).cloned(), want, "{taken}");
    }
}

#[test]
fn a_run_naming_neither_has_none() {
    let mut r = rig(&baseline_setup(), 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_element_of);
    assert_eq!(world.element_cycle(), None);
    assert_eq!(world.element_of(state, ME), None);
}

// ---- Nothing moves ----

struct Played {
    log: Vec<(u32, DomainEvent)>,
    hashes: Vec<u64>,
    /// The state hash after every tick of the script.
    ticks: Vec<u64>,
    hash: u64,
    rng: String,
    parts: Vec<Vec<DomainEvent>>,
    /// Player 0's `(hp, down_ticks, out)` after the case's trouble.
    trouble: (u32, u32, bool),
    /// What the world held while it played: `(a cycle, an element grant at player 0)`.
    grants: (bool, bool),
    /// The state tick the script started at.
    start: u32,
}

#[derive(Clone, Copy, Debug)]
enum Case {
    Plain,
    Downed,
    Revived,
    Out,
}

thread_local! {
    /// The state hash after every tick `tick_c` ran since `play_script` began.
    static TICK_HASHES: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `combat.element_cycle` and the view's stay 0: the script presses no smash. On a world naming a
/// cycle the row moves, and the view must show the state's row.
fn empty(r: &mut Rig) {
    let cycle = match r.e.run_mut() {
        Run::V2 { world, .. } => world.element_cycle().is_some(),
        _ => false,
    };
    for i in 0..2 {
        let row = st(&mut r.e).players[slot(i)].combat.element_cycle;
        if cycle {
            let view = r.e.snapshot().players[usize::from(i)].element_cycle;
            assert_eq!(view, row, "the view's element_cycle follows the state's");
        } else {
            assert_eq!(row, 0, "element_cycle");
        }
    }
    if !cycle {
        for p in &r.e.snapshot().players {
            assert_eq!(p.element_cycle, 0, "the view's element_cycle");
        }
    }
}

/// `Rig::tick_who`, then the row check: every tick of the script is checked, not once a part.
fn tick_c(r: &mut Rig, who: &[u8], input: Input) {
    r.tick_who(who, input);
    empty(r);
    let h = r.e.state_hash();
    TICK_HASHES.with(|t| t.borrow_mut().push(h));
}

fn idle_c(r: &mut Rig, ticks: u32) {
    for _ in 0..ticks {
        tick_c(r, &[0], Input::default());
    }
}

/// `Rig::walk`, with the row checked after every tick.
fn walk_c(r: &mut Rig, presses: &str, tail: u32) {
    let base = r.depth();
    for (i, p) in presses.chars().enumerate() {
        let mut waited = 0;
        tick_c(r, &[0], Input::default());
        tick_c(r, &[0], press(p == 'B'));
        while usize::from(r.depth()) < usize::from(base) + i + 1 {
            tick_c(r, &[0], Input::default());
            waited += 1;
            assert!(waited < 300, "the press {p} at {i} is never taken");
        }
    }
    idle_c(r, tail);
}

fn reset_c(r: &mut Rig) {
    for _ in 0..600 {
        if r.depth() == 0 {
            return;
        }
        tick_c(r, &[0], Input::default());
    }
    panic!("the combo never resets");
}

/// AA, AAA, AAAAA, a hit taken, a dash and an idle stretch, with the case's player trouble in the
/// middle; `combat.element_cycle` and the view's stay 0 on every tick: the script presses no
/// smash, the one press that moves the row (`element_tests` plays the smashes).
fn play(content: &crate::run_content::RunContent, case: Case) -> Played {
    play_script(content, case, [("AA", 30), ("AAA", 30), ("AAAAA", 60)])
}

/// A script with a smash in it.
const SMASHING: [(&str, u32); 3] = [("AA", 30), ("B", 30), ("AAAAA", 60)];

/// `play` with three parts of its own.
fn play_script(
    content: &crate::run_content::RunContent,
    case: Case,
    script: [(&str, u32); 3],
) -> Played {
    TICK_HASHES.with(|t| t.borrow_mut().clear());
    let mut r = rig_with(content, 1, 2);
    places(&mut r, 3);
    let start = st(&mut r.e).tick;
    for i in 0..st(&mut r.e).players.len() {
        let me = slot(u8::try_from(i).unwrap());
        if let Some(g) = st(&mut r.e).players.career_mut(me).expertise.as_mut() {
            g.path = vec![0; 3].into_iter().collect();
        }
        // The spirit's level 2 holds for the run (a direct write, alike in both runs).
        let c = &mut st(&mut r.e).players[me].combat;
        c.spirit_level = 2;
        c.spirit_decay = 1200;
    }
    let mut hashes = Vec::new();
    let mut parts = Vec::new();
    let mut trouble = (0, 0, false);
    let mut grants = (true, true);
    let held = |r: &mut Rig| {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        (
            world.element_cycle().is_some(),
            world.element_of(state, ME).is_some(),
        )
    };
    for (i, (path, tail)) in script.into_iter().enumerate() {
        let from = r.log.len();
        walk_c(&mut r, path, tail);
        reset_c(&mut r);
        hashes.push(r.e.state_hash());
        parts.push(r.log[from..].iter().map(|(_, e)| e.clone()).collect());
        if i == 2 {
            match case {
                Case::Plain => {}
                Case::Downed | Case::Revived => {
                    st(&mut r.e).players[ME].hp = 0;
                    tick_c(&mut r, &[0], Input::default());
                    if matches!(case, Case::Revived) {
                        let hold = Input {
                            interact: true,
                            ..Input::default()
                        };
                        for _ in 0..=crate::sim::state::REVIVE_HOLD_TICKS {
                            tick_c(&mut r, &[1], hold);
                        }
                        idle_c(&mut r, 5);
                    }
                }
                Case::Out => {
                    st(&mut r.e).players[ME].hp = 0;
                    st(&mut r.e).players[ME].out = true;
                    tick_c(&mut r, &[0], Input::default());
                }
            }
            let p = &st(&mut r.e).players[ME];
            trouble = (p.hp, p.down_ticks, p.out);
            grants = held(&mut r);
            empty(&mut r);
        }
    }
    let from = r.log.len();
    tick_c(
        &mut r,
        &[0],
        Input {
            evade: true,
            ..Input::default()
        },
    );
    idle_c(&mut r, 90);
    hashes.push(r.e.state_hash());
    parts.push(r.log[from..].iter().map(|(_, e)| e.clone()).collect());
    assert_eq!(held(&mut r), grants, "the grants stand to the end");
    Played {
        start,
        trouble,
        grants,
        hash: r.e.state_hash(),
        hashes,
        ticks: TICK_HASHES.with(|t| std::mem::take(&mut *t.borrow_mut())),
        parts,
        rng: format!("{:?}", st(&mut r.e).rng),
        log: r.log,
    }
}

/// A base tree naming the cycle with a style naming `element_of` at its levels plays as the same
/// style naming neither: the same events, hashes after each part and at the end, and streams, in a
/// plain run, with the player downed, revived and out. The named world holds the grants and the
/// script reaches hits and a dash and presses no smash.
#[test]
fn a_run_naming_the_cycle_plays_as_one_naming_none() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 22);
    let named = content_with_cycle(&named_setup(), &CYCLE);
    let bare = baseline_setup().content();
    for case in [Case::Plain, Case::Downed, Case::Revived, Case::Out] {
        let base = play(&bare, case);
        let dormant = play(&named, case);
        let hits = |p: &Played| {
            p.log
                .iter()
                .filter(|(_, e)| matches!(e, DomainEvent::Hit { .. }))
                .count()
        };
        assert!(hits(&base) > 0, "{case:?}: the script lands hits");
        assert_eq!(hits(&dormant), hits(&base), "{case:?}");
        assert_eq!(dormant.log, base.log, "{case:?}: the same events");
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
        // The dormant paths ran, at the downed player's slot too, and the trouble happened.
        assert_eq!(dormant.grants, (true, true), "{case:?}");
        assert_eq!(base.grants, (false, false), "{case:?}");
        assert_eq!(dormant.trouble, base.trouble, "{case:?}");
        let (hp, down_ticks, out) = dormant.trouble;
        match case {
            Case::Plain => assert!(hp > 0 && down_ticks == 0 && !out),
            Case::Downed => assert_eq!((hp, out, down_ticks), (0, false, 1), "downed"),
            Case::Revived => assert!(hp > 0 && down_ticks == 0 && !out, "revived"),
            Case::Out => assert_eq!((hp, out), (0, true), "out"),
        }
    }
}

/// A savepoint restores the named run: the same hash and the same next 120 ticks.
#[test]
fn a_savepoint_of_a_run_naming_the_cycle_restores_it() {
    let content = content_with_cycle(&named_setup(), &CYCLE);
    let mut a = rig_with(&content, 1, 1);
    places(&mut a, 3);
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
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let fresh = Engine::start_party_with(&run, &content, 1).expect("a run");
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
    for tick in 0..120 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
}

// ---- The repeat's element ----

fn spirit_with(entry: Value) -> Value {
    json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "smash_repeat", "repeats": [entry] }], []] })
}

fn spirit_of(mut v: Value) -> crate::expertise::Spirit {
    v.as_object_mut().unwrap().remove("type");
    serde_json::from_value(v).expect("a spirit")
}

/// The clone at the fold carries `element`; a later spirit restating `smash_repeat` at the
/// index without it has none; one listing only `damage_pct` leaves it.
#[test]
fn the_fold_carries_the_repeat_element() {
    use crate::expertise::RepeatElement;
    use crate::sim::world::{SpiritGrant, spirit_fold};
    let next = json!({ "after_ticks": 20, "repeat_pct": 20, "element": "next" });
    let plain = json!({ "after_ticks": 20, "repeat_pct": 20 });
    let fold = |spirits: &[Value]| {
        let mut g = SpiritGrant::none();
        for v in spirits {
            spirit_fold(&mut g, &spirit_of(v.clone()));
        }
        g
    };
    let g = fold(&[spirit_with(next.clone())]);
    assert_eq!(
        g.levels[1].smash_repeat[0].element,
        Some(RepeatElement::Next)
    );
    assert_eq!(g.levels[0].smash_repeat.len(), 0);
    let g = fold(&[spirit_with(next.clone()), spirit_with(plain.clone())]);
    assert_eq!(
        g.levels[1].smash_repeat[0].element, None,
        "restated without it"
    );
    let only = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "damage_pct", "pct": 10 }]] });
    let g = fold(&[spirit_with(next), only]);
    assert_eq!(
        g.levels[1].smash_repeat[0].element,
        Some(RepeatElement::Next)
    );
}

fn repeat_setups() -> (Setup, Setup) {
    let named = Setup::new(vec![
        gauge(),
        spirit_with(json!({ "after_ticks": 20, "repeat_pct": 20, "element": "next" })),
    ])
    .unchecked();
    let bare = Setup::new(vec![
        gauge(),
        spirit_with(json!({ "after_ticks": 20, "repeat_pct": 20 })),
    ])
    .unchecked();
    (named, bare)
}

/// FNV-1a 64 of a text.
fn fnv(t: &str) -> u64 {
    t.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The bare repeat script (`repeat_setups().1`, no cycle, `SMASHING`) as `interim` 7969466 played it:
/// `(case, final hash, log digest, per-tick hash digest, log length)`.
const PRE_RULE: [(&str, u64, u64, u64, usize); 4] = [
    (
        "Plain",
        0x25c1_2f06_d924_f26d,
        0xd8b5_9833_410f_2ae1,
        0xa804_5802_bbe2_07da,
        70,
    ),
    (
        "Downed",
        0x81c2_8b01_ef77_24d4,
        0x8e70_449f_5e58_84ac,
        0x0724_7d6c_5226_a006,
        69,
    ),
    (
        "Revived",
        0x7c8a_8518_80b9_32ec,
        0xd500_7360_9174_eada,
        0x688f_509e_8ed7_bf30,
        81,
    ),
    (
        "Out",
        0x4c85_9aac_22d0_9a97,
        0x8e70_449f_5e58_84ac,
        0x67eb_5d09_58cb_0cb9,
        69,
    ),
];

/// A spirit repeat naming `element` plays as the same repeat naming none in a world with no
/// cycle: the same events (the repeat fires), hashes after every tick, streams. The script presses
/// a smash, inside the repeat's cooldown, so the rule is reached.
#[test]
fn a_repeat_naming_the_element_plays_as_one_naming_none() {
    let (named, bare) = repeat_setups();
    let named = named.content();
    let bare = bare.content();
    let no_repeat = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "damage_pct", "pct": 1 }], []] });
    let no_repeat = Setup::new(vec![gauge(), no_repeat]).unchecked().content();
    for case in [Case::Plain, Case::Downed, Case::Revived, Case::Out] {
        let none = play_script(&no_repeat, case, SMASHING);
        let base = play_script(&bare, case, SMASHING);
        let dormant = play_script(&named, case, SMASHING);
        let hits = |p: &Played| {
            p.log
                .iter()
                .filter(|(_, e)| matches!(e, DomainEvent::Hit { .. }))
                .count()
        };
        // The repeat fires: the same script with the spirit's level 2 holding no repeat lands fewer
        // hits.
        assert!(hits(&base) > hits(&none), "{case:?}: the repeat fires");
        assert_eq!(hits(&dormant), hits(&base), "{case:?}");
        // The bare script is the one before the rule: its hash, and digests of its log and of the
        // hash after every tick, as `interim` 7969466 (before the element was dealt) played it.
        let pin = PRE_RULE
            .iter()
            .find(|p| p.0 == format!("{case:?}"))
            .unwrap();
        assert_eq!(base.hash, pin.1, "{case:?}: the bare script's final hash");
        assert_eq!(fnv(&format!("{:?}", base.log)), pin.2, "{case:?}: its log");
        assert_eq!(
            fnv(&format!("{:?}", base.ticks)),
            pin.3,
            "{case:?}: its ticks"
        );
        assert_eq!(base.log.len(), pin.4, "{case:?}: its log length");
        assert_eq!(dormant.log, base.log, "{case:?}");
        assert_eq!(dormant.parts, base.parts, "{case:?}");
        assert_eq!(dormant.hashes, base.hashes, "{case:?}");
        assert!(dormant.ticks.len() > 200, "{case:?}: every tick is hashed");
        assert_eq!(dormant.ticks, base.ticks, "{case:?}: the hash every tick");
        assert_eq!(dormant.hash, base.hash, "{case:?}");
        assert_eq!(dormant.rng, base.rng, "{case:?}");
        assert_eq!(dormant.trouble, base.trouble, "{case:?}");
    }
}

// ---- The queued repeat's element ----

use crate::sim::state::Repeat;

fn next_entry() -> Value {
    json!({ "after_ticks": 20, "repeat_pct": 100, "element": "next" })
}

/// A rig of one Sword whose spirit holds level 2 with `entries` as its `smash_repeat`, the cycle
/// of `cycle` (none: a world with no cycle), the main character holding Hydro 30 and Electro 50.
fn element_rig(entries: Value, cycle: Option<&[&str]>) -> Rig {
    element_rig_with(entries, cycle, Vec::new())
}

/// `element_rig` with the style kinds `extra` beside the spirit.
fn element_rig_with(entries: Value, cycle: Option<&[&str]>, extra: Vec<Value>) -> Rig {
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "smash_repeat", "repeats": entries }], []] });
    let mut kinds = vec![gauge(), spirit];
    kinds.extend(extra);
    let setup = Setup::new(kinds).unchecked();
    let content = match cycle {
        Some(c) => content_with_cycle(&setup, c),
        None => setup.content(),
    };
    let mut r = rig_with(&content, 1, 1);
    places(&mut r, 3);
    let s = st(&mut r.e);
    if let Some(g) = s.players.career_mut(ME).expertise.as_mut() {
        g.path = vec![0; 3].into_iter().collect();
    }
    let p = &mut s.players[ME];
    p.combat.spirit_level = 2;
    p.combat.spirit_decay = 1200;
    p.type_bonus_pct[DamageType::Hydro.index()] = 30;
    p.type_bonus_pct[DamageType::Electro.index()] = 50;
    r
}

/// One smash from the root; ticks until a repeat is queued and returns the entries the queue
/// then holds (the new ones last), with the cycle row at that tick.
fn smash_queues(r: &mut Rig) -> (Vec<Repeat>, u8) {
    r.reset_combo();
    let before = st(&mut r.e).repeats.len();
    r.tick(Input::default());
    r.tick(press(true));
    for _ in 0..300 {
        r.tick(Input::default());
        let s = st(&mut r.e);
        if s.repeats.len() > before {
            return (s.repeats.to_vec(), s.players[ME].combat.element_cycle);
        }
    }
    panic!("no repeat was queued");
}

/// Ticks `n` more and returns every `Hit` of a repeat so far as `(damage, type)`.
fn repeat_hits(r: &mut Rig, n: u32) -> Vec<(u32, Option<DamageType>)> {
    r.idle(n);
    r.log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                damage,
                damage_type,
                repeat: true,
                ..
            } => Some((*damage, *damage_type)),
            _ => None,
        })
        .collect()
}

/// E1: the queued entry stores the element after the smash's own, and the row is where the
/// smash left it: 1, 2, 3, 0.
#[test]
fn the_queued_repeat_stores_the_element_after_the_smashs_own() {
    let mut r = element_rig(json!([next_entry()]), Some(&CYCLE));
    let mut got = Vec::new();
    for _ in 0..4 {
        let (q, row) = smash_queues(&mut r);
        got.push((q.last().unwrap().element, row));
        r.idle(40);
    }
    assert_eq!(got, vec![(5, 1), (6, 2), (7, 3), (4, 0)]);
}

/// E2: the repeat is dealt in the stored element with that element's bonus in its damage: queued
/// at 1,508 (Hydro 30) and dealt 1,809 after the foe's 20% weakness to Hydro, where the phase's
/// type would deal 1,392 and the smash's own bonus 1,160.
#[test]
fn the_repeat_is_dealt_in_the_stored_element_at_its_bonus() {
    let mut r = element_rig(json!([next_entry()]), Some(&CYCLE));
    let (q, _) = smash_queues(&mut r);
    assert_eq!(q.last().unwrap().damage, 1508);
    assert_eq!(
        repeat_hits(&mut r, 60),
        vec![(1809, Some(DamageType::Hydro))]
    );
}

/// A rig where smash 1's repeat is due only after smash 2 has begun.
fn late_rig() -> Rig {
    let late = json!({ "after_ticks": 120, "repeat_pct": 100, "element": "next" });
    element_rig(json!([late]), Some(&CYCLE))
}

/// E3: each queued entry keeps the byte it was queued with: smash 1's repeat is dealt Hydro 1,809
/// at a tick when the row has already moved on to 2, and smash 2's is dealt Electro 1,740.
#[test]
fn each_queued_repeat_keeps_its_own_element_until_its_deal() {
    let mut r = late_rig();
    let (first, _) = smash_queues(&mut r);
    assert_eq!(first.len(), 1);
    let due = first[0].due;
    let (both, row) = smash_queues(&mut r);
    assert_eq!(
        both.iter().map(|e| e.element).collect::<Vec<_>>(),
        vec![5, 6]
    );
    assert!(
        st(&mut r.e).tick < due,
        "smash 2 began before smash 1's repeat is due"
    );
    assert_eq!(row, 2, "the row is past smash 1's own element at its deal");
    let hits = repeat_hits(&mut r, 300);
    assert_eq!(
        hits,
        vec![
            (1809, Some(DamageType::Hydro)),
            (1740, Some(DamageType::Electro))
        ]
    );
}

/// The hits of the repeats of the rig `r` after a smash, with the entry written as `entry`.
fn deals(entry: Value, cycle: Option<&[&str]>) -> (Vec<Repeat>, Vec<(u32, Option<DamageType>)>) {
    let mut r = element_rig(json!([entry]), cycle);
    let (q, _) = smash_queues(&mut r);
    let hits = repeat_hits(&mut r, 60);
    (q, hits)
}

/// E4: no cycle: `element: next` queues 0 and plays as the entry naming none.
#[test]
fn an_element_with_no_cycle_stores_none_and_deals_as_none() {
    let none = json!({ "after_ticks": 20, "repeat_pct": 100 });
    let (q, hits) = deals(next_entry(), None);
    let (q0, hits0) = deals(none, None);
    assert_eq!(q.last().unwrap().element, 0);
    assert_eq!(q.last().unwrap().damage, 1160);
    assert_eq!(hits, hits0);
    assert_eq!(q0.last().unwrap().damage, 1160);
    assert_eq!(hits.len(), 1);
}

/// E5: an entry without `element` in a world with a cycle queues 0 and deals the phase's own
/// type (Slash 1,160 raised by the foe's 20% weakness to it: 1,392).
#[test]
fn an_entry_naming_no_element_deals_the_phases_type() {
    let none = json!({ "after_ticks": 20, "repeat_pct": 100 });
    let (q, hits) = deals(none, Some(&CYCLE));
    assert_eq!(q.last().unwrap().element, 0);
    assert_eq!(q.last().unwrap().damage, 1160);
    assert_eq!(hits, vec![(1392, Some(DamageType::Slash))]);
}

/// E6: a one-entry list stores that element; a row restored past the list is read modulo it
/// (row 9 on four entries: the smash moves it to place 2, so Electro is next).
#[test]
fn a_short_list_and_a_row_past_the_list_store_a_place_of_it() {
    let mut r = element_rig(json!([next_entry()]), Some(&["geo"]));
    let (q, row) = smash_queues(&mut r);
    assert_eq!((q.last().unwrap().element, row), (9, 0));
    let mut r = element_rig(json!([next_entry()]), Some(&CYCLE));
    st(&mut r.e).players[ME].combat.element_cycle = 9;
    let (q, row) = smash_queues(&mut r);
    assert_eq!((q.last().unwrap().element, row), (6, 2));
}

/// E7: a byte past the table (11, 255) or 0 deals the phase's own type and never panics.
#[test]
fn an_unknown_element_byte_deals_the_phases_type() {
    let mut dealt = Vec::new();
    for byte in [0u8, 11, 255] {
        let mut r = element_rig(json!([next_entry()]), Some(&CYCLE));
        smash_queues(&mut r);
        st(&mut r.e).repeats[0].element = byte;
        dealt.push(repeat_hits(&mut r, 60));
    }
    // The damage queued at Hydro's bonus (1,508), the foe weak to Slash by 20%.
    assert_eq!(dealt[0], vec![(1809, Some(DamageType::Slash))]);
    assert_eq!(dealt[1], dealt[0]);
    assert_eq!(dealt[2], dealt[0]);
}

/// E8: a repeat makes no orb, area or aura: the same script with and without the element leaves
/// them, the aura row of each foe and its cooldown cells as they are at every tick. The world holds
/// an aura table listing Hydro, so a repeat that laid or set a cooldown would show.
#[test]
fn a_repeat_naming_an_element_makes_no_orb_area_or_aura() {
    // Due at 70, after the 60 ticks of the smashes' aura cooldown: a lay would not be refused.
    let none = json!({ "after_ticks": 70, "repeat_pct": 100 });
    let next = json!({ "after_ticks": 70, "repeat_pct": 100, "element": "next" });
    let seen = |entry: Value| {
        let mut r = aura_rig(json!([entry]));
        r.reset_combo();
        let mut out = Vec::new();
        let mut laid = 0;
        r.tick(Input::default());
        r.tick(press(true));
        for _ in 0..150 {
            r.tick(Input::default());
            let s = st(&mut r.e);
            laid += s.enemies[0].statuses.content.len();
            out.push(format!(
                "{:?} {:?} {:?} {:?} {:?}",
                s.orbs,
                s.lingers,
                s.zones,
                s.enemies.iter().map(|e| &e.statuses).collect::<Vec<_>>(),
                s.enemies
                    .iter()
                    .map(|e| (&e.statuses.content, e.statuses.aura_cooldown))
                    .collect::<Vec<_>>()
            ));
        }
        let hits = r
            .log
            .iter()
            .filter(|(_, e)| matches!(e, DomainEvent::Hit { repeat: true, .. }))
            .count();
        (out, hits, laid)
    };
    let (named, named_hits, named_laid) = seen(next);
    let (bare, bare_hits, bare_laid) = seen(none);
    assert_eq!((named_hits, bare_hits), (1, 1), "the repeat is dealt");
    assert_eq!(named, bare);
    // The aura table is live: the smash's own hit lays one (the aura stands on ticks of the 150).
    assert_eq!((named_laid, bare_laid), (146, 146), "laid ticks");
    assert!(
        named
            .iter()
            .any(|t| !t.contains("[[0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]"))
    );
}

/// `element_rig` over a world whose status table holds an aura row listing Hydro, and a cycle of
/// one Hydro place: the smash lays a Hydro aura and its repeat, dealt Hydro too, would refresh it
/// and set the Normals cooldown if it laid.
fn aura_rig(entries: Value) -> Rig {
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "smash_repeat", "repeats": entries }], []] });
    let setup = Setup::new(vec![gauge(), spirit])
        .status_rows(super::aura_tests::table_of(
            super::aura_tests::pub_row_aura(),
            0,
        ))
        .unchecked();
    let content = content_with_cycle(&setup, &["hydro"]);
    let mut r = rig_with(&content, 1, 1);
    places(&mut r, 3);
    let s = st(&mut r.e);
    if let Some(g) = s.players.career_mut(ME).expertise.as_mut() {
        g.path = vec![0; 3].into_iter().collect();
    }
    let p = &mut s.players[ME];
    p.combat.spirit_level = 2;
    p.combat.spirit_decay = 1200;
    p.type_bonus_pct[DamageType::Hydro.index()] = 30;
    r
}

/// E9: a phase with no type is dealt in the stored element too.
#[test]
fn a_typeless_phase_is_dealt_in_the_stored_element() {
    let mut r = element_rig(json!([next_entry()]), Some(&CYCLE));
    let (q, _) = smash_queues(&mut r);
    let e = q[0];
    if let Run::V2 { world, .. } = r.e.run_mut() {
        std::sync::Arc::make_mut(world).attacks[usize::from(e.attack.0)].phases
            [usize::from(e.phase)]
        .damage_type = None;
    }
    assert_eq!(
        repeat_hits(&mut r, 60),
        vec![(1809, Some(DamageType::Hydro))]
    );
}

/// E12: two entries of one smash queue in order with the bytes 5 and 0.
#[test]
fn two_entries_of_one_smash_carry_their_own_bytes() {
    let none = json!({ "after_ticks": 20, "repeat_pct": 50 });
    let mut r = element_rig(json!([next_entry(), none]), Some(&CYCLE));
    let (q, _) = smash_queues(&mut r);
    assert_eq!(
        q.iter().map(|e| (e.element, e.percent)).collect::<Vec<_>>(),
        vec![(5, 100), (0, 50)]
    );
    assert_eq!(q[0].damage, 1508);
    assert_eq!(q[1].damage, 1160);
}

/// E11: a gate not reached queues nothing and leaves the row the smash's.
#[test]
fn a_gated_entry_not_reached_queues_nothing_and_the_row_stays_the_smashs() {
    let gated = json!({ "after_ticks": 20, "repeat_pct": 100, "element": "next",
        "min_charge_level": 3 });
    let mut r = element_rig(json!([gated]), Some(&CYCLE));
    r.reset_combo();
    r.tick(Input::default());
    r.tick(press(true));
    r.idle(120);
    assert_eq!(st(&mut r.e).repeats.len(), 0);
    assert_eq!(st(&mut r.e).players[ME].combat.element_cycle, 1);
}

/// E11: a full queue drops the entry like any other.
#[test]
fn a_full_queue_drops_an_element_entry() {
    let mut r = element_rig(json!([next_entry()]), Some(&CYCLE));
    let filler = {
        smash_queues(&mut r);
        st(&mut r.e).repeats[0]
    };
    let s = st(&mut r.e);
    s.repeats.clear();
    for _ in 0..crate::limits::MAX_REPEATS_QUEUED {
        s.repeats.push(Repeat {
            due: u32::MAX,
            ..filler
        });
    }
    r.reset_combo();
    r.tick(Input::default());
    r.tick(press(true));
    // The smash runs to its end with the queue full: the cycle moved to place 2 (the entry's code
    // ran at that very tick) and no run of the owner is left.
    let me = st(&mut r.e).players.id(ME);
    let mut waited = 0;
    loop {
        r.tick(Input::default());
        let s = st(&mut r.e);
        if s.players[ME].combat.element_cycle == 2 && !s.runs.iter().any(|x| x.owner == me) {
            break;
        }
        waited += 1;
        assert!(waited < 300, "the smash never ran to its end");
    }
    let s = st(&mut r.e);
    assert_eq!(s.players[ME].combat.element_cycle, 2, "queue_repeats ran");
    assert_eq!(s.repeats.len(), crate::limits::MAX_REPEATS_QUEUED);
    assert!(s.repeats.iter().all(|e| e.element == filler.element));
    assert!(s.repeats.iter().all(|e| e.damage == filler.damage));
}

/// E13: a savepoint with a queued element entry restores and deals the same hit, with the same
/// hash every tick.
#[test]
fn a_savepoint_keeps_the_queued_element_entry() {
    let mut a = late_rig();
    smash_queues(&mut a);
    let content = {
        let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
            [], [{ "type": "smash_repeat", "repeats": [
                { "after_ticks": 120, "repeat_pct": 100, "element": "next" }] }], []] });
        content_with_cycle(&Setup::new(vec![gauge(), spirit]).unchecked(), &CYCLE)
    };
    let run = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_123,
        ..RunSetup::default()
    };
    let fresh = Engine::start_party_with(&run, &content, 1).expect("a run");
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
    assert_eq!(st(&mut b.e).repeats[0].element, 5);
    assert_eq!(a.e.state_hash(), b.e.state_hash());
    a.log.clear();
    for tick in 0..160 {
        a.tick(Input::default());
        b.tick(Input::default());
        assert_eq!(a.e.state_hash(), b.e.state_hash(), "tick {tick}");
    }
    let hits = |r: &Rig| {
        r.log
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    damage,
                    damage_type,
                    repeat: true,
                    ..
                } => Some((*damage, *damage_type)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(hits(&a), vec![(1809, Some(DamageType::Hydro))]);
    assert_eq!(hits(&a), hits(&b));
}

/// E10: a style's own `repeat` of the smash stays 0 and is dealt in the phase's type at the
/// smash's own bonus (Slash 1,392), beside the spirit's entry (Hydro 5, dealt 1,809).
#[test]
fn a_style_repeat_beside_the_element_entry_keeps_no_element() {
    let style = json!({ "type": "repeat", "step": "smashes", "after_ticks": 10, "repeat_pct": 100,
        "anchor": "hit_list" });
    let mut r = element_rig_with(json!([next_entry()]), Some(&CYCLE), vec![style]);
    let (q, _) = smash_queues(&mut r);
    assert_eq!(
        q.iter().map(|e| (e.element, e.damage)).collect::<Vec<_>>(),
        vec![(0, 1160), (5, 1508)]
    );
    assert_eq!(
        repeat_hits(&mut r, 60),
        vec![
            (1392, Some(DamageType::Slash)),
            (1809, Some(DamageType::Hydro))
        ]
    );
}

/// Two Swords of one party, each holding the spirit's level 2 with `entries`, player 0's cycle row
/// at 0 and player 1's at 2; the bonuses differ: player 0 Pyro 90, Hydro 30; player 1 Cryo 40,
/// Electro 70.
fn pair_rig(entries: Value) -> Rig {
    let spirit = json!({ "type": "spirit", "decay_ticks": 1200, "levels": [
        [], [{ "type": "smash_repeat", "repeats": entries }], []] });
    let content = content_with_cycle(&Setup::new(vec![gauge(), spirit]).unchecked(), &CYCLE);
    let mut r = rig_with(&content, 1, 2);
    places(&mut r, 3);
    let s = st(&mut r.e);
    for (i, row) in [(0u8, 0u8), (1, 2)] {
        let me = slot(i);
        if let Some(g) = s.players.career_mut(me).expertise.as_mut() {
            g.path = vec![0; 3].into_iter().collect();
        }
        let p = &mut s.players[me];
        p.combat.spirit_level = 2;
        p.combat.spirit_decay = 1200;
        p.combat.element_cycle = row;
    }
    s.players[slot(0)].type_bonus_pct[DamageType::Pyro.index()] = 90;
    s.players[slot(0)].type_bonus_pct[DamageType::Hydro.index()] = 30;
    s.players[slot(1)].type_bonus_pct[DamageType::Cryo.index()] = 40;
    s.players[slot(1)].type_bonus_pct[DamageType::Electro.index()] = 70;
    r.lead = 1;
    r
}

/// A smash of player 1 alone, ticked until its repeat is queued; the entries then in the queue.
fn pair_smash_queues(r: &mut Rig) -> Vec<Repeat> {
    r.tick_who(&[1], Input::default());
    r.tick_who(&[1], press(true));
    for _ in 0..300 {
        r.tick_who(&[1], Input::default());
        let s = st(&mut r.e);
        if !s.repeats.is_empty() {
            return s.repeats.to_vec();
        }
    }
    panic!("no repeat was queued");
}

/// The owner index: player 1, its row at place 2 (player 0's at 0), smashes: its row moves to 3
/// and its repeat stores Cryo (7, the place after Electro, which the smash took) and is dealt
/// Cryo at player 1's own bonus; reading player 0's row would store Pyro (4), and the bonus of
/// player 0.
#[test]
fn a_repeat_reads_the_cycle_row_of_the_player_that_smashed() {
    let mut r = pair_rig(json!([next_entry()]));
    let q = pair_smash_queues(&mut r);
    assert_eq!(q.len(), 1);
    assert_eq!((q[0].owner, q[0].element), (1, 7));
    assert_eq!(q[0].damage, 1624);
    assert_eq!(st(&mut r.e).players[slot(1)].combat.element_cycle, 3);
    assert_eq!(st(&mut r.e).players[slot(0)].combat.element_cycle, 0);
    r.idle(60);
    let hits: Vec<_> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                damage,
                damage_type,
                repeat: true,
                ..
            } => Some((*damage, *damage_type)),
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].1, Some(DamageType::Cryo));
    assert_eq!(hits[0].0, 1624, "no weakness to Cryo, player 1's bonus 40");
}

/// An `element_of` fixing the smash's element to Geo: the smash itself is dealt Geo, while the
/// repeat stores and deals the cycle's next place (Hydro 5), as without the `element_of`.
#[test]
fn a_smash_with_a_fixed_element_still_stores_the_cycles_next() {
    let fixed = element_kind(json!({ "fixed": "geo" }), ("steps", json!("smashes")));
    let mut r = element_rig_with(json!([next_entry()]), Some(&CYCLE), vec![fixed]);
    let (q, row) = smash_queues(&mut r);
    assert_eq!(row, 1, "the smash moved the cycle on");
    assert_eq!(
        (q.last().unwrap().element, q.last().unwrap().damage),
        (5, 1508)
    );
    r.idle(60);
    let hits: Vec<_> = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::Hit {
                damage_type,
                repeat,
                ..
            } => Some((*repeat, *damage_type)),
            _ => None,
        })
        .collect();
    assert!(hits.contains(&(false, Some(DamageType::Geo))), "{hits:?}");
    assert!(!hits.contains(&(false, Some(DamageType::Pyro))), "{hits:?}");
    assert_eq!(
        hits.iter().filter(|h| h.0).collect::<Vec<_>>(),
        vec![&(true, Some(DamageType::Hydro))]
    );
}

/// E10, the doom burst: a doom repeat queued in a world that names the cycle keeps element byte
/// 0 and is dealt in the phase's type, exactly as in a world with no cycle.
#[test]
fn a_doom_burst_in_a_cycle_world_keeps_no_element() {
    use super::marks_tests::{hit, hold, marks_style, setup, with_run};
    use crate::sim::entity::Who;
    let setup = setup(marks_style());
    let play = |cycle: Option<&[&str]>| {
        let content = match cycle {
            Some(c) => content_with_cycle(&setup, c),
            None => setup.content(),
        };
        let mut r = rig_with(&content, 1, 1);
        with_run(&mut r);
        hold(&mut r, Who::Enemy(0), 3);
        r.log.clear();
        hit(&mut r, 0, Who::Enemy(0), true, 1000);
        let queued: Vec<(u8, u8, u32)> = st(&mut r.e)
            .repeats
            .iter()
            .filter(|e| e.from_burst == 1)
            .map(|e| (e.element, e.from_burst, e.damage))
            .collect();
        (queued, repeat_hits(&mut r, 60))
    };
    let (queued, hits) = play(Some(&CYCLE));
    assert_eq!(
        queued,
        vec![(0, 1, 600)],
        "the doom entry stores no element"
    );
    assert_eq!(hits.len(), 1, "the doom repeat is dealt once: {hits:?}");
    assert_eq!(hits[0].0, 300, "half of the burst");
    assert_eq!(play(None), (queued, hits), "as with no cycle at all");
}

/// F2: in a world that names the cycle, an entry naming `element: next` plays as the same entry
/// naming none except in the repeat's own `Hit`s (their damage and type), and the hash differs
/// from the tick the repeat is queued on and not before.
#[test]
fn a_cycle_world_differs_only_in_the_repeat_hits() {
    let (named, bare) = repeat_setups();
    let named = content_with_cycle(&named, &CYCLE);
    let bare = content_with_cycle(&bare, &CYCLE);
    let repeat_hit = |e: &DomainEvent| matches!(e, DomainEvent::Hit { repeat: true, .. });
    for case in [Case::Plain, Case::Downed, Case::Revived, Case::Out] {
        let a = play_script(&named, case, SMASHING);
        let b = play_script(&bare, case, SMASHING);
        let rest = |p: &Played| -> Vec<(u32, DomainEvent)> {
            p.log
                .iter()
                .filter(|(_, e)| !repeat_hit(e))
                .cloned()
                .collect()
        };
        assert_eq!(rest(&a), rest(&b), "{case:?}: every other event");
        let hits = |p: &Played| -> Vec<(u32, u32, Option<DamageType>)> {
            p.log
                .iter()
                .filter_map(|(t, e)| match e {
                    DomainEvent::Hit {
                        repeat: true,
                        damage,
                        damage_type,
                        ..
                    } => Some((*t, *damage, *damage_type)),
                    _ => None,
                })
                .collect()
        };
        let (ha, hb) = (hits(&a), hits(&b));
        assert!(!ha.is_empty(), "{case:?}: the repeat fires");
        assert_eq!(ha.len(), hb.len(), "{case:?}");
        assert!(
            ha.iter().zip(&hb).all(|(x, y)| x.0 == y.0
                && x.2 == Some(DamageType::Hydro)
                && y.2 == Some(DamageType::Slash)),
            "{case:?}: the same ticks, other type: {ha:?} {hb:?}"
        );
        assert_eq!(a.ticks.len(), b.ticks.len(), "{case:?}");
        // Equal damage in the two worlds (no bonus held) means the hashes meet again once the
        // entry is dealt: they differ on a run of ticks and nowhere else.
        let diff: Vec<usize> = (0..a.ticks.len())
            .filter(|&i| a.ticks[i] != b.ticks[i])
            .collect();
        let d = *diff.first().expect("the hash differs");
        assert_eq!(
            diff.len(),
            20,
            "{case:?}: queue tick to the tick before the deal"
        );
        assert_eq!(diff, (d..d + diff.len()).collect::<Vec<_>>(), "{case:?}");
        // The entry is queued `after_ticks` (20) before its deal: the hash differs from the queue
        // tick (the stored byte is hashed) and not before.
        let queued = i64::from(ha[0].0) - 20;
        let first = i64::from(a.start) + i64::try_from(d).unwrap();
        assert_eq!(first - queued, 0, "{case:?}");
    }
}
