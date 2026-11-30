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

// ---- The ram and the gauge fill ----

use crate::sim::state::{Linger, LingerAnchor};

/// The weapon's A step's damage per hit, fixed as an attack starts (the Sword's test content).
const A_DAMAGE: u32 = 1_160;

/// The ram standing in the lead's state, if any: the entries anchored to a ride.
fn rams(r: &mut Rig) -> Vec<Linger> {
    st(&mut r.e)
        .lingers
        .iter()
        .filter(|l| l.anchor == LingerAnchor::Ride)
        .copied()
        .collect()
}

/// A rig of `foes` foes all `px` ahead of the rider, riding the whole ride (`ends_on` stun).
fn ram_rig(foes: u32, px: i32, kinds: Vec<Value>) -> Rig {
    ram_rig_party(foes, px, kinds, 1)
}

/// As `ram_rig`, with `players` in the party (every player's evade charges set).
fn ram_rig_party(foes: u32, px: i32, kinds: Vec<Value>, players: u8) -> Rig {
    let setup = Setup::new(kinds)
        .unchecked()
        .ride(json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 }, "ends_on": ["stun"] }));
    let mut r = rig_party(&setup, foes, players);
    r.at = vec![px; foes as usize];
    st(&mut r.e).players[ME].evade_charges = 2;
    places(&mut r, 0);
    r
}

/// The hit points each foe lost to the tick that has just run (the rig refills them each tick).
fn lost(r: &mut Rig) -> Vec<u32> {
    let foes = r.foes.clone();
    st(&mut r.e)
        .enemies
        .iter()
        .filter(|f| foes.contains(&f.id))
        .map(|f| BIG - f.hp.min(BIG))
        .collect()
}

/// What one ram pulse takes off a foe in the rig: `A_DAMAGE * 30 / 100` = 348, through the Sword
/// slash's match-up against the test foe (120 percent), 417; one player's party percent is 100.
fn ram_hit(_: &mut Rig) -> u64 {
    417
}

/// The ram opens on the tick the dash's last step runs, with the numbers of the ride's `ram`.
#[test]
fn the_ram_opens_when_the_dash_ends_with_the_rides_numbers() {
    let mut r = ram_rig(0, FAR, vec![]);
    for k in 0..7u16 {
        r.tick(held());
        assert!(rams(&mut r).is_empty(), "P+{k}: the dash still runs");
    }
    r.tick(held());
    let ram = rams(&mut r);
    assert_eq!(ram.len(), 1, "P+7: exactly one ram");
    let l = ram[0];
    let radius = crate::fixed::Fx::px(48);
    assert_eq!(l.owner, 0);
    assert_eq!(
        (l.ticks_left, l.ticks),
        (173, 173),
        "the ride's remaining ticks"
    );
    assert_eq!(left(&mut r), (173, 180));
    assert_eq!(
        (l.rate_ticks, l.next_pulse),
        (15, 14),
        "the opening tick counts"
    );
    assert_eq!(l.damage_pct, 30);
    assert_eq!(l.shape, crate::attack::ZoneShape::Circle { radius });
    assert_eq!(
        (l.pull, l.cuts_orbs, l.proc_pct),
        (crate::fixed::Fx(0), false, None)
    );
    assert_eq!(
        l.damage, A_DAMAGE,
        "the weapon's A step, atk-up and type bonus fixed"
    );
}

/// The ram's remaining ticks are the ride's on every tick it stands, and it is gone the tick the
/// ride ends.
#[test]
fn the_rams_ticks_equal_the_rides_each_tick() {
    let mut r = ram_rig(0, FAR, vec![]);
    for _ in 0..8 {
        r.tick(held());
    }
    for k in 8..180u16 {
        r.tick(held());
        let ram = rams(&mut r);
        assert_eq!(ram.len(), 1, "P+{k}");
        assert_eq!(ram[0].ticks_left, left(&mut r).0, "P+{k}");
        assert_eq!(ram[0].ticks, 173, "P+{k}: the whole length is kept");
    }
    assert_eq!(rams(&mut r)[0].ticks_left, 1);
    r.tick(held());
    assert_eq!(left(&mut r), (0, 0));
    assert!(st(&mut r.e).lingers.is_empty(), "P+180: gone with the ride");
}

/// Eleven pulses over the ram's life, on the 15th, 30th to 165th tick of it (P+21 to P+171), each
/// taking `A_DAMAGE * 30 / 100` off every foe inside; not 10, not 12.
#[test]
fn the_ram_pulses_eleven_times_for_its_damage() {
    let mut r = ram_rig(1, 0, vec![]);
    let each = ram_hit(&mut r);
    let mut total = 0u64;
    let mut at = Vec::new();
    for k in 0..200u32 {
        r.tick(held());
        let now = r.dealt;
        if now != total {
            assert_eq!(now - total, each, "P+{k}");
            at.push(k);
        }
        total = now;
    }
    let want: Vec<u32> = (0..11).map(|j| 21 + 15 * j).collect();
    assert_eq!(at, want);
}

/// The reach is the ram's radius plus the foe's own, read after the tick's ride step.
#[test]
fn the_ram_reaches_exactly_its_radius_and_the_foes() {
    let foe = |r: &mut Rig| {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        world.defs.agent(state.enemies[0].def).radius.0 / crate::fixed::Fx::px(1).0
    };
    let probe = ram_rig(1, 0, vec![]);
    let mut probe = probe;
    let radius = foe(&mut probe);
    // The reach is 48 + the foe's 8 px = 56; the rig places the foe before the tick and the pair
    // closes in by 10 px (the rider's 4.5 px step and the foe's own) before the pulse reads it,
    // so the last standing place is 66 px, measured: a radius of 49 would move it to 67.
    assert_eq!(radius, 8);
    for (px, hit) in [(66, true), (67, false)] {
        let mut r = ram_rig(1, px, vec![]);
        for _ in 0..22 {
            r.tick(held());
        }
        assert_eq!(r.dealt > 0, hit, "{px} px ahead (foe radius {radius})");
    }
}

/// 33 foes inside: the lowest 32 numbers are hit, the highest is not.
#[test]
fn a_ram_pulse_hits_the_lowest_32_foes() {
    let mut r = ram_rig(33, 0, vec![]);
    for _ in 0..22 {
        r.tick(held());
    }
    let each = u32::try_from(ram_hit(&mut r)).unwrap();
    let lost = lost(&mut r);
    assert_eq!(lost.len(), 33);
    assert!(lost[..32].iter().all(|d| *d == each), "{lost:?}");
    assert_eq!(lost[32], 0, "the 33rd is not hit");
}

/// Every end takes the ram with the ride: a release, a press of A or B, and a second press that
/// leaves exactly one ram.
#[test]
fn the_ram_ends_with_the_ride_on_every_end() {
    // A release.
    let mut r = ram_rig(0, FAR, vec![]);
    for _ in 0..60 {
        r.tick(held());
    }
    assert_eq!(rams(&mut r).len(), 1);
    r.tick(Input::default());
    assert!(st(&mut r.e).lingers.is_empty(), "released");
    // A and B.
    for smash in [false, true] {
        let mut r = ram_rig(0, FAR, vec![]);
        for _ in 0..30 {
            r.tick(held());
        }
        assert_eq!(rams(&mut r).len(), 1);
        r.tick(Input {
            main: !smash,
            smash,
            ..held()
        });
        assert_eq!(left(&mut r), (0, 0));
        assert!(st(&mut r.e).lingers.is_empty(), "a press, smash {smash}");
    }
    // A second press with the other charge: one ram, and none until its dash is over.
    let mut r = ram_rig(0, FAR, vec![]);
    for _ in 0..40 {
        r.tick(held());
    }
    r.tick(Input::default());
    r.tick(held());
    assert_eq!(left(&mut r), (180, 180));
    assert!(
        st(&mut r.e).lingers.is_empty(),
        "the old ram went with the old ride"
    );
    for _ in 0..7 {
        r.tick(held());
    }
    let ram = rams(&mut r);
    assert_eq!(ram.len(), 1, "exactly one ram");
    assert_eq!(ram[0].ticks_left, 173);
}

/// The caps: an area is dropped, the ride runs on without it, one arm at a time.
#[test]
fn a_cap_that_refuses_the_ram_leaves_the_ride_running() {
    use crate::limits::{MAX_LINGERS_ALIVE, MAX_LINGERS_PER_OWNER};
    let filler = |owner: u8| Linger {
        owner,
        anchor: LingerAnchor::Player,
        ticks_left: 500,
        ticks: 500,
        next_pulse: 500,
        rate_ticks: 500,
        damage: 1,
        damage_pct: 1,
        shape: crate::attack::ZoneShape::Circle {
            radius: crate::fixed::Fx(1),
        },
        pull: crate::fixed::Fx(0),
        cuts_orbs: false,
        proc_pct: None,
        damage_type: None,
    };
    // Below every cap: a ram opens with the same fillers (3 of the owner's).
    let mut r = ram_rig_party(0, FAR, vec![], 2);
    for _ in 0..3 {
        st(&mut r.e).lingers.push(filler(0));
    }
    for _ in 0..8 {
        r.tick(held());
    }
    assert_eq!(rams(&mut r).len(), 1, "3 held: room for the ram");
    // The owner holds MAX_LINGERS_PER_OWNER.
    let mut r = ram_rig_party(0, FAR, vec![], 2);
    for _ in 0..MAX_LINGERS_PER_OWNER {
        st(&mut r.e).lingers.push(filler(0));
    }
    for _ in 0..8 {
        r.tick(held());
    }
    assert!(rams(&mut r).is_empty(), "the owner's cap");
    assert_eq!(left(&mut r), (173, 180), "the ride runs on");
    // MAX_LINGERS_ALIVE held by another owner.
    let mut r = ram_rig_party(0, FAR, vec![], 2);
    for _ in 0..MAX_LINGERS_ALIVE {
        st(&mut r.e).lingers.push(filler(1));
    }
    for _ in 0..8 {
        r.tick(held());
    }
    assert!(rams(&mut r).is_empty(), "the alive cap");
    assert_eq!(left(&mut r), (173, 180));
    // The zone cap, counted over zones and areas together.
    let mut r = ram_rig_party(0, FAR, vec![], 2);
    for _ in 0..3 {
        st(&mut r.e).lingers.push(filler(1));
    }
    let want = usize::try_from(crate::limits::MAX_ZONES_ALIVE).unwrap() - 3;
    fill_zones(&mut r, want);
    for _ in 0..8 {
        r.tick(held());
    }
    assert!(rams(&mut r).is_empty(), "the zone cap");
    assert_eq!(left(&mut r), (173, 180));
}

/// `n` long-lived zones standing, far from the rider.
fn fill_zones(r: &mut Rig, n: usize) {
    let s = st(&mut r.e);
    s.zones.clear();
    for _ in 0..n {
        let mut z = crate::sim::linger_tests::zone(s);
        z.active_left = 1_000;
        z.active_ticks = 1_000;
        z.at = crate::fixed::Point {
            x: crate::fixed::Fx::px(3_000),
            y: crate::fixed::Fx::px(3_000),
        };
        s.zones.push(z);
    }
}

/// A downed co-op rider's ram goes with its ride while a second player's ride and ram go on, and
/// each ram is its own player's.
#[test]
fn a_downed_riders_ram_stops_while_the_other_riders_goes_on() {
    let mut r = ride_rig(json!(["stun"]), 2);
    let both = [held(), held(), Input::default()];
    for _ in 0..30 {
        r.tick_all(both);
    }
    let owners: Vec<u8> = rams(&mut r).iter().map(|l| l.owner).collect();
    assert_eq!(owners, vec![0, 1], "one ram each");
    st(&mut r.e).players[ME].hp = 0;
    r.tick_all(both);
    let owners: Vec<u8> = rams(&mut r).iter().map(|l| l.owner).collect();
    assert_eq!(owners, vec![1], "only the up player's ram stands");
    assert_eq!(st(&mut r.e).players[slot(1)].combat.ride_left, 150);
    assert_eq!(rams(&mut r)[0].ticks_left, 150);
}

/// The ram's kill credits the rider: the `Died` event names the rider's number as the killer.
#[test]
fn the_rider_is_credited_with_the_rams_kill() {
    let mut r = ram_rig(1, 0, vec![]);
    r.hp_cap = Some(1);
    for _ in 0..22 {
        r.tick(held());
    }
    let me = st(&mut r.e).players.id(ME);
    let died: Vec<_> = r
        .log
        .iter()
        .filter_map(|(t, e)| match e {
            DomainEvent::Died { killer, .. } => Some((*t, *killer)),
            _ => None,
        })
        .collect();
    assert_eq!(died, vec![(22, Some(me))]);
}

/// The style's `ram_pct` 30 gives the ram 30 + ceil(30 * 30 / 100) = 39 percent; with none, 30.
#[test]
fn the_style_raises_the_rams_damage_percent() {
    let mut r = ram_rig(0, FAR, vec![json!({ "type": "ride", "ram_pct": 30 })]);
    for _ in 0..8 {
        r.tick(held());
    }
    assert_eq!(rams(&mut r)[0].damage_pct, 39);
    assert_eq!(left(&mut r).1, 180, "and the length is the ride's");
}

/// The gauge kind the fill tests name: `max` 100, `per_ram_hit` 1, `ram_cap` 5.
fn ram_gauge(per_ram_hit: u32) -> Value {
    let mut g = json!({ "type": "gauge", "max": 100, "per_step": 3, "step_cap": 5,
        "spend": { "type": "full_smash", "attack": { "preset": { "id": "slash", "args": [] } } } });
    if per_ram_hit != 0 {
        g["per_ram_hit"] = json!(per_ram_hit);
        g["ram_cap"] = json!(5);
    }
    g
}

/// The gauge after tick P+`k` of a ride of `foes` foes inside the ram, from `start`, and the
/// `GaugeFilled` amounts the first pulse's tick (P+21, the 22nd tick) reported.
fn fill_after_first_pulse(kinds: Vec<Value>, foes: u32, px: i32, start: u32) -> (u32, Vec<u32>) {
    let mut r = ram_rig(foes, px, kinds);
    st(&mut r.e).players[ME].combat.weapon_gauge = start;
    for _ in 0..21 {
        r.tick(held());
    }
    assert_eq!(
        st(&mut r.e).players[ME].combat.weapon_gauge,
        start,
        "no pulse yet"
    );
    r.log.clear();
    r.tick(held());
    let amounts = r
        .log
        .iter()
        .filter_map(|(_, e)| match e {
            DomainEvent::GaugeFilled { amount, .. } => Some(*amount),
            _ => None,
        })
        .collect();
    (st(&mut r.e).players[ME].combat.weapon_gauge, amounts)
}

/// `per_ram_hit` for each foe a pulse damages, at most `ram_cap`, held to the gauge's max.
#[test]
fn a_ram_pulse_fills_the_gauge_per_foe_up_to_the_cap() {
    let g = || vec![ram_gauge(1)];
    assert_eq!(fill_after_first_pulse(g(), 3, 0, 0), (3, vec![3]), "3 foes");
    assert_eq!(
        fill_after_first_pulse(g(), 7, 0, 0),
        (5, vec![5]),
        "7 foes: the cap"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 5, 0, 0),
        (5, vec![5]),
        "5 foes: at the cap"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 0, FAR, 0),
        (0, vec![]),
        "no foe, no event"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 3, 0, 98),
        (100, vec![2]),
        "held to max: the event carries what was added"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 3, 0, 100),
        (100, vec![]),
        "a full gauge"
    );
}

/// A gauge with no `per_ram_hit` is unchanged by the ram, and a ride with no gauge costs nothing.
#[test]
fn a_gauge_without_per_ram_hit_and_a_ride_without_a_gauge_are_unchanged() {
    assert_eq!(
        fill_after_first_pulse(vec![ram_gauge(0)], 3, 0, 40),
        (40, vec![])
    );
    let mut r = ram_rig(3, 0, vec![]);
    for _ in 0..25 {
        r.tick(held());
    }
    assert!(r.dealt > 0, "the ram pulsed");
    assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 0);
}

/// The pulse is no step: the ram fills the gauge by `per_ram_hit` alone, never `per_step` or
/// `per_hit`, and the step's fill is untouched.
#[test]
fn a_ram_pulse_is_no_step_for_the_gauge() {
    let mut r = ram_rig(3, 0, vec![ram_gauge(2)]);
    for _ in 0..22 {
        r.tick(held());
    }
    let c = &st(&mut r.e).players[ME].combat;
    assert_eq!((c.weapon_gauge, c.gauge_step_fill), (6, 0));
}

/// Only the ram fills by `per_ram_hit`: an ordinary area of the same owner, pulsing on foes with a
/// gauge that names `per_ram_hit`, leaves the gauge as it was.
#[test]
fn an_ordinary_area_never_fills_the_gauge_by_per_ram_hit() {
    let mut r = ram_rig(3, 0, vec![ram_gauge(2)]);
    st(&mut r.e).lingers.push(Linger {
        owner: 0,
        anchor: LingerAnchor::Player,
        ticks_left: 40,
        ticks: 40,
        next_pulse: 1,
        rate_ticks: 1,
        damage: 1_000,
        damage_pct: 100,
        shape: crate::attack::ZoneShape::Circle {
            radius: crate::fixed::Fx::px(48),
        },
        pull: crate::fixed::Fx(0),
        cuts_orbs: false,
        proc_pct: None,
        damage_type: None,
    });
    for _ in 0..30 {
        r.tick(Input::default());
    }
    assert!(r.dealt > 0, "the area pulsed on the foes");
    assert_eq!(st(&mut r.e).players[ME].combat.weapon_gauge, 0);
}

/// A ride with fewer ticks left than the ram's rate at the dash's end: the ram keeps `ticks` at its
/// rate (a decodable area: `rate_ticks <= ticks`) and `ticks_left` at the ride's 5.
#[test]
fn a_short_ride_opens_a_ram_that_can_be_saved() {
    let setup = Setup::new(vec![])
        .unchecked()
        .ride(json!({ "ticks": 12, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 10, "damage_pct": 30 }, "ends_on": ["stun"] }));
    let mut r = rig(&setup, 0);
    st(&mut r.e).players[ME].evade_charges = 2;
    for _ in 0..8 {
        r.tick(held());
    }
    assert_eq!(left(&mut r), (5, 12));
    let ram = rams(&mut r);
    assert_eq!(ram.len(), 1);
    assert_eq!(
        (ram[0].ticks_left, ram[0].ticks, ram[0].rate_ticks),
        (5, 10, 10)
    );
    let bytes = crate::savepoint::testing::to_bytes(&ram[0]);
    let back: Linger = crate::savepoint::testing::from_bytes(&bytes).expect("it decodes");
    assert_eq!(back, ram[0]);
}

// ---- Dormancy: no ride, no ram, no fill ----

/// One script: a tap every 60 ticks, the evade held over ticks 100 to 139, A on every 17th tick
/// from the 3rd and B on every 23rd from the 5th; foes stand in reach all the while.
fn dormancy_input(t: u32) -> Input {
    Input {
        evade: t % 60 == 0 || (100..140).contains(&t),
        main: t % 17 == 3,
        smash: t % 23 == 5,
        ..Input::default()
    }
}

/// A script of taps only: the evade pressed for one tick every 45 ticks.
fn taps_input(t: u32) -> Input {
    Input {
        evade: t % 45 == 0,
        ..Input::default()
    }
}

/// The two rigs play `script` for `ticks` in lockstep: the same events in each tick (a gauge event's
/// `style` field holds the style's kinds, which the two setups name differently, so it is dropped
/// before comparing) and the same state hash after every tick.
///
/// With `ride_state_differs` the first rig's ride counters may be non-zero (a tap on a ride weapon
/// counts the ride down over the dash's 8 ticks before the release is read, as
/// `a_tap_is_the_plain_dash` pins): the hash is then compared only on the ticks they are zero, and
/// the events, the positions and the absence of any area on every tick.
fn same_play(
    a: &mut Rig,
    b: &mut Rig,
    ticks: u32,
    script: fn(u32) -> Input,
    ride_state_differs: bool,
) {
    fn plain(log: &[(u32, DomainEvent)]) -> Vec<(u32, DomainEvent)> {
        log.iter()
            .cloned()
            .map(|(t, e)| match e {
                DomainEvent::GaugeFilled {
                    player,
                    amount,
                    value,
                    full,
                    ..
                } => (
                    t,
                    DomainEvent::GaugeFilled {
                        player,
                        amount,
                        value,
                        full,
                        style: None,
                    },
                ),
                other => (t, other),
            })
            .collect()
    }
    let mut ride_ticks = 0;
    for t in 0..ticks {
        a.tick(script(t));
        b.tick(script(t));
        let riding = left(a) != (0, 0);
        if ride_state_differs {
            assert_eq!(pos(a), pos(b), "position after tick {t}");
            assert!(st(&mut a.e).lingers.is_empty(), "no area after tick {t}");
            ride_ticks += u32::from(riding);
        } else {
            assert!(!riding, "no ride on tick {t}");
        }
        if !riding {
            assert_eq!(
                a.e.state_hash(),
                b.e.state_hash(),
                "state hash after tick {t}"
            );
        }
        assert_eq!(plain(&a.log), plain(&b.log), "events through tick {t}");
    }
    assert!(!a.log.is_empty(), "the script produced events");
    assert_eq!(
        ride_ticks > 0,
        ride_state_differs,
        "the exemption is used exactly when asked"
    );
}

/// A weapon with no ride plays the same whether its gauge names `per_ram_hit` 2 and `ram_cap` 5 or
/// not: every event and the hash after every tick. The script holds taps, A and B and a held evade
/// over foes in reach, with the gauge filling by steps. Red when `per_ram_hit` leaks into the
/// ordinary fill (a mutation that adds it to `per_hit` in `normal_fill`, which I ran: it fails here).
#[test]
fn a_gauge_naming_per_ram_hit_is_dormant_without_a_ride() {
    let with = Setup::new(vec![ram_gauge(2)]).unchecked();
    let without = Setup::new(vec![ram_gauge(0)]).unchecked();
    let (mut a, mut b) = (rig(&with, 3), rig(&without, 3));
    for r in [&mut a, &mut b] {
        r.at = vec![REACH; 3];
        st(&mut r.e).players[ME].evade_charges = 2;
        places(r, 0);
    }
    same_play(&mut a, &mut b, 300, dormancy_input, false);
    assert!(
        st(&mut a.e).players[ME].combat.weapon_gauge > 0,
        "the script filled the gauge by steps"
    );
}

/// A tap-only script plays the same on a weapon naming a ride as on one naming none: a tap is the
/// plain dash, so no ram opens and the position, every event and (outside the dash's 8 ticks, where the
/// ride counters run) the hash are equal. Red when a tap opens the ram (a mutation that
/// drops the `input.evade` test where the ram opens, which I ran: it fails here).
#[test]
fn a_tap_only_script_plays_the_same_with_and_without_a_ride() {
    let ride = Setup::new(vec![])
        .unchecked()
        .ride(json!({ "ticks": 180, "speed_pct": 75,
        "ram": { "radius_px": 48, "rate_ticks": 15, "damage_pct": 30 }, "ends_on": ["stun"] }));
    let plain = Setup::new(vec![]).unchecked();
    let (mut a, mut b) = (rig(&ride, 3), rig(&plain, 3));
    for r in [&mut a, &mut b] {
        r.at = vec![REACH; 3];
        st(&mut r.e).players[ME].evade_charges = 2;
        places(r, 0);
    }
    same_play(&mut a, &mut b, 300, taps_input, true);
}

/// The gauge kind of the fill tests with their own `per_ram_hit` and `ram_cap` (`max` 100).
fn ram_gauge_with(per_ram_hit: u32, ram_cap: u32) -> Value {
    let mut g = ram_gauge(per_ram_hit);
    g["ram_cap"] = json!(ram_cap);
    g
}

/// The fill is `per_ram_hit * min(foes, ram_cap)`: the per value, the cap and the foe count are
/// three different numbers here, so no one of them can stand in for another.
#[test]
fn a_ram_pulse_fills_per_hit_times_the_foes_up_to_the_cap() {
    let g = || vec![ram_gauge_with(4, 3)];
    assert_eq!(fill_after_first_pulse(g(), 1, 0, 0), (4, vec![4]), "1 foe");
    assert_eq!(fill_after_first_pulse(g(), 2, 0, 0), (8, vec![8]), "2 foes");
    assert_eq!(
        fill_after_first_pulse(g(), 3, 0, 0),
        (12, vec![12]),
        "3 foes"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 5, 0, 0),
        (12, vec![12]),
        "5 foes: the cap of 3, not 20"
    );
    assert_eq!(fill_after_first_pulse(g(), 0, FAR, 0), (0, vec![]), "none");
    assert_eq!(
        fill_after_first_pulse(vec![ram_gauge_with(2, 5)], 9, 0, 0),
        (10, vec![10]),
        "9 foes, per 2, cap 5"
    );
}

/// The room clamp on the real pulse, a want of 12 (above the cap, per 4): at the room, one past
/// it, well inside it, none left, and over the cap.
#[test]
fn a_ram_fill_is_held_to_the_rooms_either_side_of_the_cap() {
    let g = || vec![ram_gauge_with(4, 3)];
    assert_eq!(
        fill_after_first_pulse(g(), 3, 0, 88),
        (100, vec![12]),
        "room 12"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 3, 0, 89),
        (100, vec![11]),
        "room 11"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 3, 0, 85),
        (97, vec![12]),
        "room 15"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 3, 0, 100),
        (100, vec![]),
        "full"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 7, 0, 90),
        (100, vec![10]),
        "7 foes over the cap, room 10"
    );
    assert_eq!(
        fill_after_first_pulse(g(), 7, 0, 80),
        (92, vec![12]),
        "7 foes over the cap, room 20: the cap of 3 gives 12, not 20"
    );
}

/// Each pulse adds again, one event each, and the sum never passes the max.
#[test]
fn a_second_pulse_adds_again_and_never_more_than_the_room() {
    // The pulses land on ticks 22, 37 and 52 (the rate is 15).
    let run = |start: u32| {
        let mut r = ram_rig(2, 0, vec![ram_gauge_with(4, 3)]);
        st(&mut r.e).players[ME].combat.weapon_gauge = start;
        let mut seen = vec![];
        for _ in 0..52 {
            r.log.clear();
            r.tick(held());
            let amounts: Vec<u32> = r
                .log
                .iter()
                .filter_map(|(_, e)| match e {
                    DomainEvent::GaugeFilled { amount, .. } => Some(*amount),
                    _ => None,
                })
                .collect();
            if !amounts.is_empty() {
                seen.push((amounts, st(&mut r.e).players[ME].combat.weapon_gauge));
            }
        }
        (seen, st(&mut r.e).players[ME].combat.weapon_gauge)
    };
    assert_eq!(
        run(0),
        (vec![(vec![8], 8), (vec![8], 16), (vec![8], 24)], 24)
    );
    // The third pulse finds the gauge full: no event, and it stays at the max.
    assert_eq!(run(90), (vec![(vec![8], 98), (vec![2], 100)], 100));
}

/// A ride's ram fills its own rider, once: two players, one riding, the other idle; then both.
#[test]
fn only_the_riding_player_is_filled_and_once() {
    let one = slot(1);
    let idle = Input::default();
    // The fills the log holds, as (player, amount), after the 22 ticks.
    let fills = |r: &Rig| -> Vec<(PlayerIdx, u32)> {
        r.log
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::GaugeFilled { player, amount, .. } => Some((*player, *amount)),
                _ => None,
            })
            .collect()
    };
    let mut r = ram_rig_party(3, 0, vec![ram_gauge_with(4, 3)], 2);
    st(&mut r.e).players[one].evade_charges = 2;
    for _ in 0..22 {
        r.tick_all([held(), idle, idle]);
    }
    assert_eq!(fills(&r), vec![(ME, 12)], "one event, for the rider");
    let gauges = |r: &mut Rig| {
        let s = st(&mut r.e);
        (
            s.players[ME].combat.weapon_gauge,
            s.players[one].combat.weapon_gauge,
        )
    };
    assert_eq!(gauges(&mut r), (12, 0), "the rider only");
    let mut r = ram_rig_party(3, 0, vec![ram_gauge_with(4, 3)], 2);
    st(&mut r.e).players[one].evade_charges = 2;
    for _ in 0..22 {
        r.tick_all([held(), held(), idle]);
    }
    assert_eq!(gauges(&mut r), (12, 12), "each its own, not doubled");
    assert_eq!(fills(&r), vec![(ME, 12), (one, 12)], "one event per rider");
}
