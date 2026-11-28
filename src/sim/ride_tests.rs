//! The held-evade ride (ADR-SIM-9): one charge at the press, a ride along the facing while the
//! button stays held, the ends of the closed list. Every number is a test value, not content.

use super::*;

/// The evade held and nothing else.
fn held() -> Input {
    Input {
        evade: true,
        ..Input::default()
    }
}

/// A pack whose Sword names a ride of 180 ticks at 75 percent of the dash's step, ending on `ends`.
fn ride_setup(ends: Value) -> Setup {
    Setup::new(vec![])
        .unchecked()
        .ride(json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 }, "ends_on": ends }))
}

/// A rig of `players` with the ride, no foe in reach, two evade charges every player at the
/// map's centre (the start), so no clamp touches a ride.
fn ride_rig(ends: Value, players: u8) -> Rig {
    let mut r = rig_party(&ride_setup(ends), 1, players);
    r.at = vec![FAR];
    for i in 0..players {
        let p = &mut st(&mut r.e).players[slot(i)];
        p.evade_charges = 2;
    }
    r
}

fn pos(r: &mut Rig) -> (i32, i32) {
    let at = st(&mut r.e).players[ME].at;
    (at.x.0, at.y.0)
}

fn left(r: &mut Rig) -> (u16, u16) {
    let c = &st(&mut r.e).players[ME].combat;
    (c.ride_left, c.ride_total)
}

/// The step the last tick took, in raw units.
fn tick_step(r: &mut Rig, input: Input) -> (i32, i32) {
    let (x, y) = pos(r);
    r.tick(input);
    let (nx, ny) = pos(r);
    (nx - x, ny - y)
}

/// Held through tick P+179: the counter, the ride's whole length and the steps.
#[test]
fn a_held_press_rides_180_ticks() {
    let mut r = ride_rig(json!(["stun"]), 1);
    let (x0, y0) = pos(&mut r);
    for k in 0..200u16 {
        let step = tick_step(&mut r, held());
        let want = match k {
            0..=7 => (0, -1_536),
            8..=179 => (0, -1_152),
            _ => (0, 0),
        };
        assert_eq!(step, want, "tick P+{k}");
        let ride = match k {
            0..=179 => (180 - k, 180),
            _ => (0, 0),
        };
        assert_eq!(left(&mut r), ride, "after P+{k}");
        // One charge, not one a tick.
        let c = &st(&mut r.e).players[ME];
        assert_eq!(c.evade_charges, 2, "P+{k}");
        assert!(
            c.evade_recovering.len() <= 1,
            "P+{k}: one timer, not one a tick"
        );
        if k == 0 {
            assert_eq!(c.evade_recovering.len(), 1);
        }
    }
    assert_eq!(
        pos(&mut r),
        (x0, y0 - 12_288 - 172 * 1_152),
        "held past the end: no restart without a new press"
    );
}

/// A tap is today's dash: the same end position as a weapon with no ride, no ride state.
#[test]
fn a_tap_is_the_plain_dash() {
    let mut r = ride_rig(json!(["stun"]), 1);
    let mut plain = rig(&Setup::new(vec![]), 1);
    plain.at = vec![FAR];
    st(&mut plain.e).players[ME].evade_charges = 2;
    let (x0, y0) = pos(&mut r);
    r.tick(held());
    plain.tick(held());
    for k in 1..30u16 {
        r.tick(Input::default());
        plain.tick(Input::default());
        assert_eq!(pos(&mut r), pos(&mut plain), "P+{k}");
        // The release is read on the first tick after the dash.
        let ride = if k < 8 { (180 - k, 180) } else { (0, 0) };
        assert_eq!(left(&mut r), ride, "P+{k}");
    }
    assert_eq!(pos(&mut r), (x0, y0 - 12_288));
    assert!(st(&mut r.e).lingers.is_empty());
}

/// A weapon with no ride stops at the dash's distance whatever is held.
#[test]
fn a_weapon_with_no_ride_never_rides() {
    let mut plain = rig(&Setup::new(vec![]), 1);
    plain.at = vec![FAR];
    st(&mut plain.e).players[ME].evade_charges = 2;
    let (x0, y0) = pos(&mut plain);
    for _ in 0..60 {
        plain.tick(held());
    }
    assert_eq!(pos(&mut plain), (x0, y0 - 12_288));
    assert_eq!(left(&mut plain), (0, 0));
}

/// The facing steers: a quarter turn of the stick at P+20 turns the next step, at the same speed.
#[test]
fn the_facing_steers_the_ride() {
    let mut r = ride_rig(json!(["stun"]), 1);
    for k in 0..20 {
        let step = tick_step(&mut r, held());
        assert_eq!(step, (0, if k < 8 { -1_536 } else { -1_152 }), "P+{k}");
    }
    let turn = Input {
        move_x: 127,
        ..held()
    };
    assert_eq!(tick_step(&mut r, turn), (1_152, 0), "P+20");
    assert_eq!(
        tick_step(&mut r, held()),
        (1_152, 0),
        "P+21: the facing stays"
    );
    assert_eq!(left(&mut r), (159, 180));
}

/// The release is read once the dash is over: the ride ends and the player stands.
#[test]
fn a_release_ends_the_ride() {
    let mut r = ride_rig(json!(["stun"]), 1);
    for _ in 0..60 {
        r.tick(held());
    }
    assert_eq!(left(&mut r), (121, 180));
    r.tick(Input::default());
    assert_eq!(
        left(&mut r),
        (0, 0),
        "P+60: the first tick read as not held"
    );
    for k in 61..80 {
        assert_eq!(tick_step(&mut r, Input::default()), (0, 0), "P+{k}");
    }
}

/// A release inside the dash is not read; a press with the second charge restarts the ride, a
/// press with no charge left changes nothing; after a release a new press rides again.
#[test]
fn a_new_press_restarts_the_ride_only_with_a_charge() {
    let mut r = ride_rig(json!(["stun"]), 1);
    r.tick(held());
    r.tick(Input::default());
    assert_eq!(
        left(&mut r),
        (179, 180),
        "a release inside the dash is not read"
    );
    r.tick(held());
    assert_eq!(
        left(&mut r),
        (180, 180),
        "P+2: the second press starts again"
    );
    assert_eq!(
        st(&mut r.e).players[ME].evade_recovering.len(),
        2,
        "two charges spent"
    );
    for _ in 0..70 {
        r.tick(held());
    }
    r.tick(Input::default());
    assert_eq!(left(&mut r), (0, 0));
    r.tick(held());
    assert_eq!(left(&mut r), (180, 180), "a recovered charge rides again");

    let mut r = ride_rig(json!(["stun"]), 1);
    st(&mut r.e).players[ME].evade_charges = 1;
    r.tick(held());
    r.tick(Input::default());
    r.tick(held());
    assert_eq!(
        left(&mut r),
        (178, 180),
        "no charge: the press changes nothing"
    );
}

/// A button still held after the ride ended is no new press: for 8 more ticks the ride stays at
/// `(0, 0)` and the player does not move.
fn stays_ended(r: &mut Rig, what: &str) {
    let at = pos(r);
    for k in 0..8 {
        r.tick(held());
        assert_eq!(left(r), (0, 0), "{what}: tick {k} after the end");
        assert_eq!(pos(r), at, "{what}: tick {k} after the end");
    }
}

/// A press of A or B in the dash branch ends the ride that tick, and the step is the evade's.
#[test]
fn a_press_of_a_or_b_takes_the_dash_branch_and_ends_the_ride() {
    for smash in [false, true] {
        let mut r = ride_rig(json!(["stun"]), 1);
        for _ in 0..30 {
            r.tick(held());
        }
        assert_eq!(left(&mut r), (151, 180));
        r.tick(Input {
            main: !smash,
            smash,
            ..held()
        });
        assert_eq!(left(&mut r), (0, 0), "smash {smash}");
        assert!(st(&mut r.e).players[ME].combo.dash, "smash {smash}");
        stays_ended(&mut r, &format!("smash {smash}"));
    }
}

/// Auto mode never presses the evade, and a hand ride starts no auto step.
#[test]
fn auto_mode_never_rides_and_a_hand_ride_stops_it() {
    let mut r = ride_rig(json!(["stun"]), 1);
    r.at = vec![REACH];
    let auto = Input {
        auto: true,
        ..Input::default()
    };
    for _ in 0..60 {
        r.tick(auto);
    }
    assert!(!r.steps.is_empty(), "auto fights on its own");
    assert_eq!(left(&mut r), (0, 0));
    let before = r.steps.len();
    r.tick(Input {
        evade: true,
        ..auto
    });
    assert_eq!(left(&mut r), (180, 180), "the hand press starts the ride");
    for _ in 0..100 {
        r.tick(Input {
            evade: true,
            ..auto
        });
    }
    assert_eq!(left(&mut r), (80, 180), "the ride ran the whole time");
    assert_eq!(r.steps.len(), before, "no step while the ride runs");
}

/// A rooted reviver's evade reads as let go: the ride ends. A downed rider's ends the same tick.
#[test]
fn a_rooted_or_downed_rider_ends_its_ride() {
    let mut r = ride_rig(json!(["stun"]), 2);
    for _ in 0..20 {
        r.tick(held());
    }
    assert_eq!(left(&mut r), (161, 180));
    st(&mut r.e).players[slot(1)].hp = 0;
    let there = st(&mut r.e).players[ME].at;
    st(&mut r.e).players[slot(1)].at = there;
    r.tick(Input {
        interact: true,
        ..held()
    });
    assert_eq!(left(&mut r), (0, 0), "rooted");

    let mut r = ride_rig(json!(["stun"]), 2);
    for _ in 0..20 {
        r.tick(held());
    }
    st(&mut r.e).players[ME].hp = 0;
    r.tick(held());
    assert_eq!(left(&mut r), (0, 0), "downed");
}

/// A foe's shot lands on player 0 for `damage`.
fn hit(r: &mut Rig, damage: u32) {
    let Run::V2 { world, state } = r.e.run_mut() else {
        panic!("the live rules");
    };
    let shot = crate::sim::Shot {
        at: state.players[ME].at,
        owner: EntityId(99),
        friendly: false,
        damage,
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
    crate::sim::hurt_player(world, state, ME, shot, by, &mut Vec::new());
}

/// A hit that costs hit points ends a ride that lists `hit`; `stun` and an empty list ride on.
#[test]
fn a_hit_ends_only_a_ride_that_lists_it() {
    for (ends, ends_the_ride) in [
        (json!(["hit"]), true),
        (json!(["stun", "hit"]), true),
        (json!(["stun"]), false),
        (json!([]), false),
    ] {
        let mut r = ride_rig(ends.clone(), 1);
        for _ in 0..20 {
            r.tick(held());
        }
        assert_eq!(left(&mut r), (161, 180));
        let hp = st(&mut r.e).players[ME].hp;
        hit(&mut r, 100);
        assert_eq!(
            st(&mut r.e).players[ME].hp,
            hp - 100,
            "{ends}: the hit costs hit points"
        );
        let want = if ends_the_ride { (0, 0) } else { (161, 180) };
        assert_eq!(left(&mut r), want, "{ends}");
        if ends_the_ride {
            stays_ended(&mut r, &ends.to_string());
        }
    }
    // A hit a shield takes whole costs no hit points: even a `hit` ride keeps going.
    let mut r = ride_rig(json!(["hit"]), 1);
    for _ in 0..20 {
        r.tick(held());
    }
    assert_eq!(left(&mut r), (161, 180));
    let hp = st(&mut r.e).players[ME].hp;
    st(&mut r.e).players[ME].shield = Some(crate::sim::state::ShieldState {
        amount: 100,
        ticks_left: 600,
    });
    hit(&mut r, 100);
    assert_eq!(st(&mut r.e).players[ME].hp, hp, "the shield took it all");
    assert!(st(&mut r.e).players[ME].shield.is_none());
    assert_eq!(
        left(&mut r),
        (161, 180),
        "no hit points lost, the ride goes on"
    );
}

/// The stun end has no caller yet: the hook ends a ride that lists `stun` and leaves a `hit` one.
#[test]
fn the_stun_hook_ends_only_a_ride_that_lists_stun() {
    for (ends, ends_the_ride) in [
        (json!(["stun"]), true),
        (json!(["hit", "stun"]), true),
        (json!(["hit"]), false),
        (json!([]), false),
    ] {
        let mut r = ride_rig(ends.clone(), 1);
        for _ in 0..20 {
            r.tick(held());
        }
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        crate::sim::player::end_ride(world, state, ME, crate::weapon::RideEnd::Stun);
        let want = if ends_the_ride { (0, 0) } else { (161, 180) };
        assert_eq!(left(&mut r), want, "{ends}");
    }
}

/// A style change mid-ride ends it: the pick clears the ride with the other step state.
#[test]
fn a_style_change_ends_the_ride() {
    let mut r = ride_rig(json!(["stun"]), 1);
    for _ in 0..20 {
        r.tick(held());
    }
    assert_eq!(left(&mut r), (161, 180));
    {
        let g = st(&mut r.e)
            .players
            .career_mut(ME)
            .expertise
            .as_mut()
            .unwrap();
        g.style = None;
        g.level = 10;
    }
    r.e.act(ME, crate::input::EquipAction::TreePick { option: 0 })
        .expect("the style pick");
    assert_eq!(left(&mut r), (0, 0));
}

// ---- The style `ride` ----

/// A rig whose style names the beat (30 ticks, 4 in the window) and the ride kind `kind`.
fn style_rig(kind: Value) -> Rig {
    let beat = json!({ "type": "beat", "period_ticks": 30, "window_ticks": 4, "snap_ticks": 6,
        "on_beat_pct": 20, "effects": [] });
    let setup = Setup::new(vec![beat, kind])
        .unchecked()
        .ride(json!({ "ticks": 180,
        "speed_pct": 75, "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 },
        "ends_on": ["stun"] }));
    let mut r = rig(&setup, 1);
    r.at = vec![FAR];
    st(&mut r.e).players[ME].evade_charges = 2;
    places(&mut r, 0);
    r
}

/// The ride's length when pressed `off` ticks after the beat (0 is on it; the press reads the
/// tick after the one the rig starts from).
fn length_at(kind: Value, off: u32) -> u16 {
    let mut r = style_rig(kind);
    // Far enough into the run that the anchor can lie `off` ticks back.
    r.idle(40);
    let tick = st(&mut r.e).tick;
    st(&mut r.e).players[ME].combat.beat_anchor = tick + 1 - off;
    r.tick(held());
    left(&mut r).1
}

/// The style's length bonus: on the beat 180 + ceil(180 * 50 / 100) = 270, off the beat 180; with
/// no `on_beat` it always applies; a bonus past the cap is held to 360.
#[test]
fn the_style_lengthens_the_ride() {
    let on_beat = json!({ "type": "ride", "max_ticks_pct": 50, "on_beat": true });
    assert_eq!(length_at(on_beat.clone(), 0), 270, "on the beat");
    assert_eq!(length_at(on_beat.clone(), 4), 270, "the window's last tick");
    assert_eq!(
        length_at(on_beat.clone(), 5),
        180,
        "one tick past the window"
    );
    assert_eq!(length_at(on_beat, 15), 180, "off the beat");
    let always = json!({ "type": "ride", "max_ticks_pct": 50 });
    assert_eq!(
        length_at(always.clone(), 15),
        270,
        "no on_beat: on every press"
    );
    let wild = json!({ "type": "ride", "max_ticks_pct": 200 });
    assert_eq!(length_at(wild, 0), 360, "never 540");
    let ram_only = json!({ "type": "ride", "ram_pct": 30 });
    assert_eq!(
        length_at(ram_only, 0),
        180,
        "a ram bonus alone keeps the length"
    );
}

/// The longer ride runs its whole length: 270 ticks of counting down, then the end.
#[test]
fn a_lengthened_ride_runs_270_ticks() {
    let mut r = style_rig(json!({ "type": "ride", "max_ticks_pct": 50 }));
    for k in 0..270u16 {
        r.tick(held());
        assert_eq!(left(&mut r), (270 - k, 270), "P+{k}");
    }
    r.tick(held());
    assert_eq!(left(&mut r), (0, 0), "P+270");
}
