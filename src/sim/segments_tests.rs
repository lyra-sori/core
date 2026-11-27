//! The segment burst (ADR-SIM-9 points 3 to 7, ADR-SIM-5 point 9, ADR-SAVE-4, ADR-SVC-1): the
//! first landed hit of a smash below a full gauge spends the whole segments as bursts round the
//! impact, a sweeping smash or dash-branch swing refunds segments, the burnout's first landed hit
//! also bursts round the player. A child of `down_tests`, using its rig on the Sword; every
//! number is a test value. The worlds are built without the pack check, so a test of a rule
//! never depends on the guard.

use super::recorder_kinds_tests::fed_gauge;
use super::*;

/// The gauge of the tests: `max` 100, 20 a step (the step's cap), nothing from a smash hit, the
/// full-gauge attack of `fed_gauge`'s slash (9,000 damage, one circle that reaches every foe).
fn seg_gauge(max: u32) -> Value {
    let mut g = fed_gauge();
    g["max"] = json!(max);
    g["per_step"] = json!(20);
    g["step_cap"] = json!(20);
    g
}

fn seg_kind(segments: u32, effects: Vec<Value>) -> Value {
    json!({ "type": "segment_burst", "segments": segments, "radius_px": 48, "damage_pct": 30,
        "damage_type": "strike", "effects": effects })
}

/// A style with the gauge (`max` 100) and a segment burst of `segments` naming `effects`, the
/// Sword's own smash effect removed so a smash lands only its own hit.
fn setup(segments: u32, effects: Vec<Value>) -> Setup {
    Setup::new(vec![seg_gauge(100), seg_kind(segments, effects)])
        .smash_effect(Value::Null)
        .unchecked()
}

impl Rig {
    /// Writes the live gauge of the lead player.
    fn set_gauge(&mut self, g: u32) {
        st(&mut self.e).players[slot(self.lead)].combat.weapon_gauge = g;
    }

    fn gauge(&mut self) -> u32 {
        st(&mut self.e).players[slot(self.lead)].combat.weapon_gauge
    }

    /// The amounts of the `GaugeSpent` events from log position `from`.
    fn spent(&self, from: usize) -> Vec<u32> {
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::GaugeSpent { amount, .. } => Some(*amount),
                _ => None,
            })
            .collect()
    }

    /// The damage of every non-repeat `Hit` on the foe with the number `foe` from `from`.
    fn hits_on(&self, from: usize, foe: usize) -> Vec<u32> {
        let id = self.foes[foe];
        self.log[from..]
            .iter()
            .filter_map(|(_, e)| match e {
                DomainEvent::Hit {
                    target,
                    damage,
                    repeat: false,
                    ..
                } if *target == id => Some(*damage),
                _ => None,
            })
            .collect()
    }
}

/// The rig's first rung: one foe in reach. A smash below one segment lands and spends nothing,
/// and a typed shot lands exactly its damage (the foe has defence 0 and a neutral match-up), so a
/// burst of `x` lands as `x`.
#[test]
fn the_rig_lands_an_unspent_smash_and_a_typed_shot_exactly() {
    let mut r = rig(&setup(5, vec![]), 1);
    r.idle(60);
    r.set_gauge(0);
    r.reset_combo();
    r.idle(1);
    let from = r.log.len();
    r.tick(press(true));
    r.idle(30);
    let landed = r.hits_on(from, 0);
    assert_eq!(landed.len(), 1, "one hit lands: {landed:?}");
    assert!(landed[0] > 0);
    assert!(r.spent(from).is_empty());
    assert_eq!(r.gauge(), 0);
    // A typed 1,000-damage shot lands as 1,000 on the rig's foe.
    let at = st(&mut r.e).enemies[0].at;
    let from = r.log.len();
    {
        let Run::V2 { world, state } = r.e.run_mut() else {
            panic!("the live rules");
        };
        let shot = crate::sim::Shot {
            at,
            owner: state.players.id(ME),
            friendly: true,
            damage: 1_000,
            damage_type: Some(crate::attack::DamageType::Strike),
            breaks_charge: false,
            smash: None,
            combo: false,
            rune: None,
            chain: true,
            dot: false,
        };
        let mut events = Vec::new();
        crate::sim::damage(
            world,
            state,
            ME,
            shot,
            crate::sim::entity::Who::Enemy(0),
            &mut events,
        );
        for e in events {
            r.log.push((r.ticks, e));
        }
    }
    assert_eq!(r.hits_on(from, 0), vec![1_000]);
}
