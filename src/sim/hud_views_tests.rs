//! What the HUD reads (ADR-BRDG-3, ADR-BRDG-4): the size view carries the stacks cap and the
//! whole lapse length, the encore view the whole window length, each from the style the player
//! holds, and `World::style_of` names that style. Every number is a test value, not content.
//! The pack check refuses an `encore` kind until its rule ships, so the content is the bundled
//! pack with the patched expertise put in after the check.

use super::state::{PlayerIdx, State};
use crate::engine::{Engine, Run};
use crate::expertise::Expertise;
use crate::input::Input;
use crate::pack::Pack;
use crate::run_content::RunContent;
use crate::run_setup::RunSetup;
use crate::version::Versions;
use serde_json::{Value, json};

const ME: PlayerIdx = PlayerIdx::SOLO;

fn slot(i: u8) -> PlayerIdx {
    PlayerIdx::new(i).expect("a slot")
}

fn encore(ticks: u32) -> Value {
    json!({ "type": "encore", "step": ["main"], "skip_presses": 1, "ticks": ticks,
        "speed_pct": 20 })
}

fn gauge() -> Value {
    json!({ "type": "gauge", "max": 100, "per_step": 10, "step_cap": 14,
        "spend": { "type": "full_smash", "attack": { "inline": [
            { "kind": "wind_up", "ticks": 1 },
            { "kind": "active", "ticks": 2, "type": "slash", "damage": 9000,
              "hit_box": { "type": "circle", "radius": 12000,
                           "offset": { "forward": 0, "right": 0 } } },
            { "kind": "recovery", "ticks": 6 }] } } })
}

/// The Sword with `stacks` (`pct_per_stack`, `max_stacks`, `ticks`) as its base tree's
/// `size_stacks` unless none; style 0 naming `own`; its first upgrade naming `up1` unless none.
fn content(
    stacks: Option<(u32, u32, u32)>,
    own: Vec<Value>,
    up1: Option<Vec<Value>>,
) -> RunContent {
    let mut v: Value = serde_json::from_slice(super::before::pack_bytes()).unwrap();
    if let Some((pct, max, ticks)) = stacks {
        let w = v["weapons"]["weapons"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|w| w["id"] == "giant_sword")
            .expect("the Sword");
        w["trees"][0]["weapon"]["size_stacks"] =
            json!({ "pct_per_stack": pct, "max_stacks": max, "ticks": ticks });
    }
    let mut expertise = v["expertise"].take();
    v["expertise"] = serde_json::from_slice(super::before::EXPERTISE).unwrap();
    let pack = Pack::from_bytes(&serde_json::to_vec(&v).unwrap()).expect("the test pack");
    let style = &mut expertise["weapons"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|w| w["weapon"] == "giant_sword")
        .expect("the Sword's expertise")["styles"][0];
    style["kinds"] = json!(own);
    if let Some(kinds) = up1 {
        let level = &mut style["upgrade_1"][0];
        level["effect"] = json!("none");
        level.as_object_mut().unwrap().remove("amount");
        level["kinds"] = json!(kinds);
    }
    let expertise = Expertise::parse(expertise.to_string().as_bytes(), Versions::CURRENT)
        .expect("the test expertise");
    pack.content().clone().with_expertise(expertise)
}

fn engine(content: &RunContent, players: u8) -> Engine {
    let setup = RunSetup {
        mode: "time_limit".into(),
        weapon: "giant_sword".into(),
        seed: 20_261_122,
        ..RunSetup::default()
    };
    let mut e = Engine::start_party_with(&setup, content, players).expect("a run");
    e.step(&[Input::default(); 3]);
    e
}

fn st(e: &mut Engine) -> &mut State {
    match e.run_mut() {
        Run::V2 { state, .. } => state,
        Run::V1 { .. } => panic!("the live rules"),
    }
}

fn choose(e: &mut Engine, i: u8, style: u8) {
    let g = st(e)
        .players
        .career_mut(slot(i))
        .expertise
        .as_mut()
        .expect("an expertise");
    g.style = Some(style);
}

fn view(e: &Engine, i: usize) -> Value {
    serde_json::to_value(&e.snapshot().players[i]).expect("a view")
}

/// T1: the size view carries the cap and the length, the same as `size_stacks_of` gives.
#[test]
fn the_size_view_carries_the_cap_and_the_whole_length() {
    for (stacks, max, ticks) in [(10, 3, 300), (10, 8, 1800)] {
        let mut e = engine(&content(Some((stacks, max, ticks)), vec![], None), 1);
        choose(&mut e, 0, 0);
        assert!(view(&e, 0).get("size").is_none(), "no stacks, no view");
        let c = &mut st(&mut e).players[ME].combat;
        c.size_stacks = 2;
        c.size_ticks = 120;
        assert_eq!(
            view(&e, 0)["size"],
            json!({ "stacks": 2, "ticks_left": 120, "max_stacks": max, "ticks": ticks })
        );
        let Run::V2 { world, state } = e.run() else {
            panic!("the live rules");
        };
        let given = world.size_stacks_of(state, ME).expect("stacks");
        assert_eq!((given.max_stacks, given.ticks), (max, ticks));
    }
}

/// T2: a style that names none gives zero, and two players each read their own style.
#[test]
fn a_style_with_no_size_or_encore_reads_zero_and_each_player_reads_its_own() {
    let mut e = engine(&content(None, vec![], None), 1);
    choose(&mut e, 0, 0);
    let c = &mut st(&mut e).players[ME].combat;
    c.size_stacks = 1;
    c.encore_ticks = 5;
    let v = view(&e, 0);
    assert_eq!(
        v["size"],
        json!({ "stacks": 1, "ticks_left": 0, "max_stacks": 0, "ticks": 0 })
    );
    assert_eq!(v["encore"], json!({ "ticks_left": 5, "ticks": 0 }));

    let mut e = engine(&content(None, vec![encore(90)], None), 2);
    choose(&mut e, 0, 0);
    choose(&mut e, 1, 1);
    for i in 0..2 {
        st(&mut e).players[slot(i)].combat.encore_ticks = 5;
    }
    assert_eq!(view(&e, 0)["encore"]["ticks"], 90);
    assert_eq!(
        view(&e, 1)["encore"]["ticks"],
        0,
        "the second style names none"
    );
}

/// T3: the encore view carries the window; a later path level restating it wins.
#[test]
fn the_encore_view_carries_the_whole_window() {
    let mut e = engine(&content(None, vec![encore(90)], Some(vec![encore(120)])), 1);
    choose(&mut e, 0, 0);
    assert!(view(&e, 0).get("encore").is_none(), "no window, no view");
    let c = &mut st(&mut e).players[ME].combat;
    c.encore_ticks = 40;
    c.encore_ready = 1;
    assert_eq!(
        view(&e, 0)["encore"],
        json!({ "ticks_left": 40, "ready": true, "ticks": 90 })
    );
    st(&mut e).players[ME].combat.encore_ready = 0;
    assert_eq!(
        view(&e, 0)["encore"],
        json!({ "ticks_left": 40, "ticks": 90 })
    );
    st(&mut e)
        .players
        .career_mut(ME)
        .expertise
        .as_mut()
        .expect("an expertise")
        .path
        .push(0);
    assert_eq!(
        view(&e, 0)["encore"]["ticks"],
        120,
        "the fold the rule uses"
    );
}

/// T7: `style_of` names the style `ExpertiseView.style` names, at every tick of a run.
#[test]
fn style_of_names_the_style_the_expertise_view_names() {
    let mut e = engine(&content(None, vec![gauge()], None), 2);
    {
        let Run::V2 { world, state } = e.run() else {
            panic!("the live rules");
        };
        assert_eq!(world.style_of(state, ME), None, "no style chosen yet");
    }
    choose(&mut e, 0, 0);
    choose(&mut e, 1, 1);
    for t in 0..30 {
        e.step(&[Input::default(); 3]);
        let Run::V2 { world, state } = e.run() else {
            panic!("the live rules");
        };
        let seen = e
            .snapshot()
            .expertise
            .and_then(|x| x.style)
            .map(|id| id.as_str().to_string());
        let named = world.style_of(state, ME).map(|id| id.as_str().to_string());
        assert_eq!(named, seen, "tick {t}");
        assert_eq!(named.as_deref(), Some("edge"), "tick {t}");
        let second = world
            .style_of(state, slot(1))
            .map(|id| id.as_str().to_string());
        assert_eq!(second.as_deref(), Some("tempo"), "tick {t}");
    }
}

/// T7: a pack that names no gauge builds no style list.
#[test]
fn a_pack_with_no_gauge_names_no_style() {
    let mut e = engine(&content(None, vec![], None), 1);
    choose(&mut e, 0, 0);
    let Run::V2 { world, state } = e.run() else {
        panic!("the live rules");
    };
    assert_eq!(world.style_of(state, ME), None);
}
