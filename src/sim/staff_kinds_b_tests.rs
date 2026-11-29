//! The Staff's reactions, dormant (ADR-SIM-9 points 3 to 7, ADR-SVC-1): the folds of the reaction
//! kinds into their grant, the spirit's and the gauge's numbers carried, every value clamped again
//! at the fold, and the proof that naming them moves nothing. A child of `down_tests`, using its
//! rig. Every number is a test value, not content.

use super::*;
use crate::expertise::{AuraClass, StepGroup, StepRef, StyleKind};
use crate::sim::world::{ReactionForceGrant, ReactionGrant, reaction_fold};

fn kind(v: Value) -> StyleKind {
    serde_json::from_value(v).expect("a kind")
}

fn reaction_pct(pct: u32) -> StyleKind {
    kind(json!({ "type": "reaction_pct", "pct": pct }))
}

fn stagger(pct: u32) -> StyleKind {
    kind(json!({ "type": "reaction_stagger_pct", "pct": pct }))
}

fn poise(damage: u32) -> StyleKind {
    kind(json!({ "type": "reaction_poise", "damage": damage }))
}

fn aura(class: &str, pct: u32) -> StyleKind {
    kind(json!({ "type": "aura_cooldown_pct", "class": class, "pct": pct }))
}

fn beam(min_spirit: u32) -> StyleKind {
    kind(json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": min_spirit }))
}

fn aaaaab(min_presses: u32) -> StyleKind {
    kind(json!({ "type": "reaction_force",
        "steps": ["main", "main", "main", "main", "main", "smash"], "min_presses": min_presses }))
}

fn fold_all(kinds: &[StyleKind]) -> Option<ReactionGrant> {
    let mut g = None;
    for k in kinds {
        reaction_fold(&mut g, k);
    }
    g
}

fn cooldowns(
    normals: Option<u32>,
    smashes: Option<u32>,
    rune: Option<u32>,
    area: Option<u32>,
) -> [Option<u32>; 4] {
    [normals, smashes, rune, area]
}

#[test]
fn the_infusion_kinds_fold_place_by_place() {
    // Style level: nothing named yet.
    assert_eq!(fold_all(&[]), None);
    // Upgrade 1.
    let g = fold_all(&[reaction_pct(30)]).expect("a grant");
    assert_eq!(g.pct, Some(30));
    assert_eq!(g.aura_cooldown_pct, cooldowns(None, None, None, None));
    assert_eq!((g.stagger_pct, g.poise, g.force), (None, None, None));
    // Upgrade 2: the bonks' cooldown halves, no other class moves.
    let g = fold_all(&[reaction_pct(30), aura("normals", 50)]).expect("a grant");
    assert_eq!(g.aura_cooldown_pct, cooldowns(Some(50), None, None, None));
    assert_eq!(g.pct, Some(30));
    // The capstone.
    let g = fold_all(&[
        reaction_pct(30),
        aura("normals", 50),
        stagger(300),
        poise(20),
    ])
    .expect("a grant");
    assert_eq!(g.stagger_pct, Some(300));
    assert_eq!(g.poise, Some(20));
    assert_eq!(g.pct, Some(30));
    assert_eq!(g.aura_cooldown_pct, cooldowns(Some(50), None, None, None));
    // Each class has its own slot, in `AuraClass` order.
    let g = fold_all(&[
        aura("normals", 10),
        aura("smashes", 20),
        aura("rune", 30),
        aura("area", 40),
    ])
    .expect("a grant");
    assert_eq!(
        g.aura_cooldown_pct,
        cooldowns(Some(10), Some(20), Some(30), Some(40))
    );
    assert_eq!(
        AuraClass::ALL.map(AuraClass::index),
        [0, 1, 2, 3],
        "the slots are the classes' order"
    );
}

#[test]
fn a_later_naming_replaces_its_own_number() {
    let g = fold_all(&[reaction_pct(30), reaction_pct(50)]).expect("a grant");
    assert_eq!(g.pct, Some(50));
    let g =
        fold_all(&[aura("normals", 50), aura("normals", 25), aura("rune", 80)]).expect("a grant");
    assert_eq!(
        g.aura_cooldown_pct,
        cooldowns(Some(25), None, Some(80), None)
    );
    let g = fold_all(&[stagger(300), stagger(150), poise(20), poise(40)]).expect("a grant");
    assert_eq!((g.stagger_pct, g.poise), (Some(150), Some(40)));
}

#[test]
fn the_force_folds_and_a_later_one_replaces_wholesale() {
    let g = fold_all(&[beam(3)]).expect("a grant");
    assert_eq!(
        g.force,
        Some(ReactionForceGrant {
            steps: None,
            full_gauge: true,
            min_spirit: 3,
            min_presses: 0,
        })
    );
    let g = fold_all(&[aaaaab(5)]).expect("a grant");
    assert_eq!(
        g.force,
        Some(ReactionForceGrant {
            steps: Some(StepRef::Path(vec![
                Press::Main,
                Press::Main,
                Press::Main,
                Press::Main,
                Press::Main,
                Press::Smash
            ])),
            full_gauge: false,
            min_spirit: 0,
            min_presses: 5,
        })
    );
    // Nothing of the earlier naming stays.
    let g = fold_all(&[
        beam(3),
        kind(json!({ "type": "reaction_force", "steps": "normals" })),
    ])
    .expect("a grant");
    assert_eq!(
        g.force,
        Some(ReactionForceGrant {
            steps: Some(StepRef::Group(StepGroup::Normals)),
            full_gauge: false,
            min_spirit: 0,
            min_presses: 0,
        })
    );
}

#[test]
fn hand_built_numbers_are_held_to_their_range_again() {
    assert_eq!(fold_all(&[reaction_pct(5000)]).unwrap().pct, Some(1000));
    assert_eq!(fold_all(&[stagger(5000)]).unwrap().stagger_pct, Some(1000));
    assert_eq!(fold_all(&[poise(5000)]).unwrap().poise, Some(1000));
    assert_eq!(
        fold_all(&[aura("area", 5000)]).unwrap().aura_cooldown_pct,
        cooldowns(None, None, None, Some(1000))
    );
    // And the floor: 0 is held to 1.
    assert_eq!(fold_all(&[reaction_pct(0)]).unwrap().pct, Some(1));
    assert_eq!(fold_all(&[poise(0)]).unwrap().poise, Some(1));
    let force = fold_all(&[beam(9)]).unwrap().force.unwrap();
    assert_eq!(force.min_spirit, 3);
    let force = fold_all(&[beam(0)]).unwrap().force.unwrap();
    assert_eq!(force.min_spirit, 1);
    let force = fold_all(&[aaaaab(9)]).unwrap().force.unwrap();
    assert_eq!(force.min_presses, 5);
    let force = fold_all(&[aaaaab(0)]).unwrap().force.unwrap();
    assert_eq!(force.min_presses, 1);
}

#[test]
fn a_force_the_validator_would_refuse_changes_nothing() {
    let neither = kind(json!({ "type": "reaction_force" }));
    let both = kind(json!({ "type": "reaction_force", "steps": "normals", "full_gauge": true }));
    let presses_on_gauge =
        kind(json!({ "type": "reaction_force", "full_gauge": true, "min_presses": 2 }));
    let earlier = fold_all(&[beam(3)]);
    for bad in [neither, both, presses_on_gauge] {
        assert_eq!(fold_all(std::slice::from_ref(&bad)), None);
        assert_eq!(fold_all(&[beam(3), bad]), earlier);
    }
}

#[test]
fn any_other_kind_changes_nothing() {
    let others = [
        kind(json!({ "type": "down_bonus_pct", "pct": 1 })),
        kind(json!({ "type": "smash_damage_pct", "pct": 1 })),
        kind(json!({ "type": "element_of", "source": "cycle", "full_gauge": true })),
        kind(json!({ "type": "repeat_poise", "poise_damage": 5 })),
    ];
    for other in &others {
        assert_eq!(fold_all(std::slice::from_ref(other)), None);
    }
    let set = fold_all(&[reaction_pct(30), beam(3)]);
    for other in others {
        let mut g = set.clone();
        reaction_fold(&mut g, &other);
        assert_eq!(g, set);
    }
}

/// One sample of every kind but the five reaction kinds: the bundled pack's own where it names
/// one, a written one for the rest.
fn other_samples() -> Vec<(String, StyleKind)> {
    let written = [
        json!({ "type": "status_apply", "row": "r1", "on": "normal_hit", "stacks": 1 }),
        json!({ "type": "status_tune", "row": "r1", "spread_count": 3 }),
        json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4,
            "snap_ticks": 6, "on_beat_pct": 20, "effects": [] }),
        json!({ "type": "accent", "every": 3, "counts": "on_beat", "range_pct": 0,
            "stagger_pct": 100, "effects": [] }),
        json!({ "type": "stored_finisher", "step": ["main", "main", "smash"], "slots": 2 }),
        json!({ "type": "mark_cap", "cap": 2, "effects": [] }),
        json!({ "type": "mark_spread", "count": 2, "radius": 48 }),
        json!({ "type": "segment_burst", "segments": 4, "radius_px": 48, "damage_pct": 30,
            "damage_type": "strike", "effects": [] }),
        json!({ "type": "ride", "max_ticks_pct": 10, "ram_pct": 10 }),
        json!({ "type": "drag", "cap": 2, "forms": ["ride"], "effects": [] }),
        json!({ "type": "element_of", "source": "cycle", "full_gauge": true }),
    ];
    let mut by_tag: Vec<(String, Value)> = written
        .into_iter()
        .map(|v| (v["type"].as_str().unwrap().to_owned(), v))
        .collect();
    let pack: Value = serde_json::from_slice(crate::pack::Pack::BUNDLED).unwrap();
    for w in pack["expertise"]["weapons"].as_array().unwrap() {
        for style in w["styles"].as_array().unwrap() {
            let mut levels = vec![style["kinds"].clone()];
            for field in ["upgrade_1", "upgrade_2", "capstone"] {
                for option in style[field].as_array().into_iter().flatten() {
                    levels.push(option["kinds"].clone());
                }
            }
            for k in levels
                .iter()
                .flat_map(|l| l.as_array().into_iter().flatten())
            {
                let tag = k["type"].as_str().unwrap();
                if !by_tag.iter().any(|(t, _)| t == tag) {
                    by_tag.push((tag.to_owned(), k.clone()));
                }
            }
        }
    }
    by_tag
        .into_iter()
        .map(|(tag, v)| {
            (
                tag,
                serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{v}: {e}")),
            )
        })
        .collect()
}

/// Every kind but the five folds nothing: none stays none and a set grant stays as it was.
#[test]
fn every_other_kind_changes_nothing() {
    let samples = other_samples();
    let new = [
        "reaction_force",
        "reaction_pct",
        "aura_cooldown_pct",
        "reaction_stagger_pct",
        "reaction_poise",
        // The Starfall kinds have a fold of their own (`staff_kinds_c_tests`): not samples here.
        "crescendo",
        "smash_linger",
    ];
    let want: Vec<&str> = crate::expertise::StyleKindName::ALL
        .iter()
        .map(|n| n.tag())
        .filter(|t| !new.contains(t))
        .collect();
    let mut have: Vec<&str> = samples.iter().map(|(t, _)| t.as_str()).collect();
    have.sort_unstable();
    let mut want_sorted = want.clone();
    want_sorted.sort_unstable();
    assert_eq!(have, want_sorted, "one sample of each remaining tag");
    assert_eq!(want.len(), 34);
    let set = fold_all(&[reaction_pct(30), aura("rune", 20), beam(3)]);
    for (tag, k) in &samples {
        assert_eq!(k.name().tag(), tag);
        let mut none = None;
        reaction_fold(&mut none, k);
        assert_eq!(none, None, "{tag}");
        let mut g = set.clone();
        reaction_fold(&mut g, k);
        assert_eq!(g, set, "{tag}");
    }
}

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 10, "per_step": 5, "step_cap": 10, "per_reaction": 5,
        "spend": { "type": "full_smash",
                   "attack": { "preset": { "id": "slash", "args": [] } } } })
}

fn plain_gauge() -> Value {
    let mut g = gauge();
    g.as_object_mut().unwrap().remove("per_reaction");
    g
}

fn spirit(extra: Option<Value>) -> Value {
    let mut level = vec![json!({ "type": "damage_pct", "pct": 1 })];
    level.extend(extra);
    json!({ "type": "spirit", "decay_ticks": 1200, "levels": [[], [], level] })
}

fn neutral() -> Value {
    json!({ "type": "down_bonus_pct", "pct": 1 })
}

fn smash_damage() -> Value {
    json!({ "type": "smash_damage_pct", "pct": 1 })
}

fn area() -> Value {
    json!({ "type": "area_bonus", "ticks_pct": 10 })
}

/// The Staff's reactions across the four levels: the star meter and the spirit at the style level
/// with the Infusion's first number, the cooldown at upgrade 1, the stagger and poise at upgrade 2
/// and the beam at the capstone.
fn named_setup() -> Setup {
    Setup::new(vec![
        gauge(),
        spirit(Some(json!({ "type": "gauge_fill_pct", "pct": 100 }))),
        reaction_json(30),
    ])
    .level(
        0,
        vec![json!({ "type": "aura_cooldown_pct", "class": "normals", "pct": 50 })],
    )
    .level(
        1,
        vec![
            json!({ "type": "reaction_stagger_pct", "pct": 300 }),
            json!({ "type": "reaction_poise", "damage": 20 }),
            smash_damage(),
        ],
    )
    .level(
        2,
        vec![json!({ "type": "reaction_force", "full_gauge": true, "min_spirit": 3 })],
    )
    .unchecked()
}

fn reaction_json(pct: u32) -> Value {
    json!({ "type": "reaction_pct", "pct": pct })
}

/// The same path naming none of the dormant names: every non-dormant part byte for byte, a neutral
/// kind in place of each dormant kind.
fn baseline_setup() -> Setup {
    Setup::new(vec![plain_gauge(), spirit(None), neutral()])
        .level(0, vec![area()])
        .level(1, vec![area(), smash_damage()])
        .level(2, vec![area()])
        .unchecked()
}

#[test]
fn the_world_folds_the_reactions_along_the_path() {
    let mut r = rig(&named_setup(), 1);
    let want = [
        (0, Some(30), None, None, None, false),
        (1, Some(30), Some(50), None, None, false),
        (2, Some(30), Some(50), Some(300), Some(20), false),
        (3, Some(30), Some(50), Some(300), Some(20), true),
    ];
    for (taken, pct, normals, stagger_pct, poise, force) in want {
        places(&mut r, taken);
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        assert!(world.has_reactions);
        let g = world.reaction_of(state, ME).expect("a grant");
        assert_eq!(g.pct, pct, "{taken}");
        assert_eq!(g.aura_cooldown_pct[0], normals, "{taken}");
        assert_eq!(g.stagger_pct, stagger_pct, "{taken}");
        assert_eq!(g.poise, poise, "{taken}");
        assert_eq!(g.force.is_some(), force, "{taken}");
    }
}

#[test]
fn a_run_naming_none_has_none() {
    let mut r = rig(&baseline_setup(), 1);
    places(&mut r, 3);
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    assert!(!world.has_reactions);
    assert_eq!(world.reaction_of(state, ME), None);
}

// ---- The spirit's and the gauge's numbers ----

fn spirit_of(mut v: Value) -> crate::expertise::Spirit {
    v.as_object_mut().unwrap().remove("type");
    serde_json::from_value(v).expect("a spirit")
}

fn fill(pct: u32) -> Value {
    json!({ "type": "gauge_fill_pct", "pct": pct })
}

fn fold_spirits(spirits: &[Value]) -> crate::sim::world::SpiritGrant {
    use crate::sim::world::{SpiritGrant, spirit_fold};
    let mut g = SpiritGrant::none();
    for v in spirits {
        spirit_fold(&mut g, &spirit_of(v.clone()));
    }
    g
}

#[test]
fn the_spirits_fill_is_carried_replaced_or_kept() {
    let fills = |g: &crate::sim::world::SpiritGrant| {
        g.levels
            .iter()
            .map(|fx| fx.gauge_fill_pct)
            .collect::<Vec<_>>()
    };
    let named = spirit(Some(fill(200)));
    assert_eq!(
        fills(&fold_spirits(std::slice::from_ref(&named))),
        [0, 0, 200]
    );
    // A later level restating it replaces it.
    assert_eq!(
        fills(&fold_spirits(&[named.clone(), spirit(Some(fill(300)))])),
        [0, 0, 300]
    );
    // One listing only `damage_pct` leaves it.
    assert_eq!(
        fills(&fold_spirits(&[named.clone(), spirit(None)])),
        [0, 0, 200]
    );
    // Hand-built, it is held to the most again.
    assert_eq!(
        fills(&fold_spirits(&[spirit(Some(fill(5000)))])),
        [0, 0, 1000]
    );
}

#[test]
fn the_gauge_fill_is_held_inside_the_bar() {
    let g: crate::expertise::Gauge = {
        let mut v = gauge();
        v.as_object_mut().unwrap().remove("type");
        v["per_reaction"] = json!(5000);
        serde_json::from_value(v).expect("a gauge")
    };
    assert_eq!(crate::sim::world::clamped(&g).per_reaction, 10);
    let g = crate::expertise::Gauge {
        per_reaction: 4,
        ..g
    };
    assert_eq!(crate::sim::world::clamped(&g).per_reaction, 4);
}

// ---- Nothing moves ----

struct Played {
    log: Vec<(u32, DomainEvent)>,
    hashes: Vec<u64>,
    hash: u64,
    rng: String,
    parts: Vec<Vec<DomainEvent>>,
    /// Player 0's weapon gauge after every tick.
    gauges: Vec<u32>,
    /// Player 0's `(hp, down_ticks, out)` after the case's trouble.
    trouble: (u32, u32, bool),
    /// Whether the world held the dormant numbers at player 0 (the grant, the spirit's fill and
    /// the gauge's fill).
    held: Option<(ReactionGrant, u32, u32)>,
}

#[derive(Clone, Copy, Debug)]
enum Case {
    Plain,
    Hit,
    Downed,
    Revived,
    Out,
}

/// A rig with the weapon gauge of player 0 recorded after every tick.
struct Tape {
    r: Rig,
    gauges: Vec<u32>,
}

impl Tape {
    fn tick(&mut self, who: &[u8], input: Input) {
        self.r.tick_who(who, input);
        self.gauges
            .push(st(&mut self.r.e).players[ME].combat.weapon_gauge);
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

/// What the world holds at player 0: the reaction grant, the spirit's fill at level 3 and the
/// gauge's reaction fill.
fn held(r: &mut Rig) -> Option<(ReactionGrant, u32, u32)> {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let grant = world.reaction_of(state, ME)?.clone();
    let fill = world.spirit_of(state, ME)?.fx(3)?.gauge_fill_pct;
    let per_reaction = world.gauge_of(state, ME)?.per_reaction;
    Some((grant, fill, per_reaction))
}

/// AA fills the gauge, a B spends it (the full-gauge attack), AAAAA, AAAAAB, a hit taken (in the
/// `Hit` case, where a foe's shot lands and the player stays up), a dash and an idle stretch, the spirit held at level 3, with the case's player trouble in the middle.
fn play(setup: &Setup, case: Case) -> Played {
    let mut t = Tape {
        r: rig_party(setup, 1, 2),
        gauges: Vec::new(),
    };
    places(&mut t.r, 3);
    for i in 0..st(&mut t.r.e).players.len() {
        let me = slot(u8::try_from(i).unwrap());
        // The spirit's level 3 holds for the run (a direct write, alike in both runs).
        let c = &mut st(&mut t.r.e).players[me].combat;
        c.spirit_level = 3;
        c.spirit_decay = 1200;
    }
    let mut hashes = Vec::new();
    let mut parts = Vec::new();
    let mut trouble = (0, 0, false);
    let mut seen = None;
    for (i, (path, tail)) in [("AA", 30), ("B", 30), ("AAAAA", 60), ("AAAAAB", 60)]
        .into_iter()
        .enumerate()
    {
        let from = t.r.log.len();
        t.walk(path, tail);
        t.reset();
        hashes.push(t.r.e.state_hash());
        parts.push(t.r.log[from..].iter().map(|(_, e)| e.clone()).collect());
        if i == 3 {
            match case {
                Case::Plain => {}
                // The rig refills hit points on its next tick: read them right after the hit.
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
                Case::Out => {
                    st(&mut t.r.e).players[ME].hp = 0;
                    st(&mut t.r.e).players[ME].out = true;
                    t.tick(&[0], Input::default());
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
        gauges: t.gauges,
        rng: format!("{:?}", st(&mut t.r.e).rng),
        log: t.r.log,
    }
}

/// A style naming all seven names plays as the same style naming none: the same events (every
/// entry, in order), hashes after each part and at the end, weapon gauge on every tick and streams,
/// in a plain run, with the player downed, revived and out. The named world holds the numbers and
/// the script reaches hits, a full-gauge spend and a dash. Passes at once: nothing reads a grant.
#[test]
fn a_run_naming_the_reactions_plays_as_one_naming_none() {
    assert_eq!(crate::savepoint::SAVEPOINT_FORMAT, 22);
    for case in [
        Case::Plain,
        Case::Hit,
        Case::Downed,
        Case::Revived,
        Case::Out,
    ] {
        let base = play(&baseline_setup(), case);
        let dormant = play(&named_setup(), case);
        let count =
            |p: &Played, f: fn(&DomainEvent) -> bool| p.log.iter().filter(|(_, e)| f(e)).count();
        let hit: fn(&DomainEvent) -> bool = |e| matches!(e, DomainEvent::Hit { .. });
        let spent: fn(&DomainEvent) -> bool = |e| matches!(e, DomainEvent::GaugeSpent { .. });
        assert!(count(&base, hit) > 0, "{case:?}: the script lands hits");
        assert!(
            count(&base, spent) > 0,
            "{case:?}: the full-gauge attack is spent"
        );
        assert_eq!(count(&dormant, hit), count(&base, hit), "{case:?}");
        assert_eq!(count(&dormant, spent), count(&base, spent), "{case:?}");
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
        assert_eq!(
            dormant.gauges, base.gauges,
            "{case:?}: the same gauge every tick"
        );
        assert!(
            dormant.gauges.iter().any(|g| *g > 0),
            "{case:?}: the gauge moved"
        );
        // The dormant paths ran, at the downed player's slot too, and the trouble happened.
        let Some((grant, fill, per_reaction)) = dormant.held.clone() else {
            panic!("{case:?}: the dormant world holds the numbers");
        };
        assert_eq!(base.held, None, "{case:?}");
        assert_eq!((fill, per_reaction), (100, 5), "{case:?}");
        assert_eq!(
            (grant.pct, grant.stagger_pct, grant.poise),
            (Some(30), Some(300), Some(20)),
            "{case:?}"
        );
        assert_eq!(
            grant.aura_cooldown_pct,
            [Some(50), None, None, None],
            "{case:?}"
        );
        assert_eq!(
            grant.force,
            Some(ReactionForceGrant {
                steps: None,
                full_gauge: true,
                min_spirit: 3,
                min_presses: 0,
            }),
            "{case:?}"
        );
        assert_eq!(dormant.trouble, base.trouble, "{case:?}");
        let (hp, down_ticks, out) = dormant.trouble;
        match case {
            Case::Plain => assert!(hp > 0 && down_ticks == 0 && !out),
            Case::Hit => {
                let max = st(&mut rig_party(&named_setup(), 1, 2).e).players[ME].max_hp;
                assert!(
                    hp > 0 && hp < max && down_ticks == 0 && !out,
                    "hit: {hp} of {max}"
                );
            }
            Case::Downed => assert_eq!((hp, out, down_ticks), (0, false, 1), "downed"),
            Case::Revived => assert!(hp > 0 && down_ticks == 0 && !out, "revived"),
            Case::Out => assert_eq!((hp, out), (0, true), "out"),
        }
    }
}

/// A savepoint restores the named run: the same hash and the same next 120 ticks.
#[test]
fn a_savepoint_of_a_run_naming_the_reactions_restores_it() {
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
        seed: 20_261_123,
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
