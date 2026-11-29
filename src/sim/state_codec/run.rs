//! The savepoint encoding of the run state itself: echoes, generators and `State`.

use super::progress::{decode_star_field, encode_star_field};
use super::shared::{MAX_CONTENT_LEN, cap_u32};
use crate::id::EntityId;
use crate::savepoint::codec::{Decode, DecodeError, Encode, Reader, Writer, decode_vec};
use crate::sim::state::*;

impl Encode for Echo {
    fn encode(&self, w: &mut Writer) {
        let Echo {
            source,
            target,
            damage,
            damage_type,
        } = self;
        source.encode(w);
        target.encode(w);
        damage.encode(w);
        damage_type.encode(w);
    }
}

impl Decode for Echo {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(Echo {
            source: Decode::decode(r)?,
            target: Decode::decode(r)?,
            damage: Decode::decode(r)?,
            damage_type: Decode::decode(r)?,
        })
    }
}

impl Encode for Repeat {
    fn encode(&self, w: &mut Writer) {
        let Repeat {
            owner,
            due,
            percent,
            proc_pct,
            anchor,
            attack,
            phase,
            damage,
            width_pct,
            bleed,
            stack_given,
            queued,
            from_burst,
            element,
        } = self;
        owner.encode(w);
        due.encode(w);
        percent.encode(w);
        proc_pct.encode(w);
        anchor.encode(w);
        attack.encode(w);
        phase.encode(w);
        damage.encode(w);
        width_pct.encode(w);
        bleed.encode(w);
        stack_given.encode(w);
        queued.encode(w);
        from_burst.encode(w);
        element.encode(w);
    }
}

impl Encode for StatusBurst {
    fn encode(&self, w: &mut Writer) {
        let StatusBurst {
            applier,
            row,
            at,
            power,
            radius,
            damage_pct,
            spread_count,
            spread_radius,
            spread_stacks,
        } = self;
        applier.encode(w);
        row.encode(w);
        at.encode(w);
        power.encode(w);
        radius.encode(w);
        damage_pct.encode(w);
        spread_count.encode(w);
        spread_radius.encode(w);
        spread_stacks.encode(w);
    }
}

/// Whether a decoded position is inside the widest map and the margin an entity may stand
/// outside it, plus one hit box's offset (the decode has no map, so this is wide on purpose).
fn in_field(at: crate::fixed::Point) -> bool {
    let reach = crate::validate::limits::FIELD_MARGIN + crate::validate::limits::MAX_RADIUS;
    let (least, most) = (-reach, crate::validate::limits::MAX_MAP_SIDE + reach);
    [at.x.0, at.y.0].iter().all(|v| (least..=most).contains(v))
}

impl Decode for StatusBurst {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(StatusBurst {
            applier: Decode::decode(r)?,
            row: Decode::decode(r)?,
            at: Decode::decode(r)?,
            power: Decode::decode(r)?,
            radius: Decode::decode(r)?,
            damage_pct: Decode::decode(r)?,
            spread_count: Decode::decode(r)?,
            spread_radius: Decode::decode(r)?,
            spread_stacks: Decode::decode(r)?,
        })
    }
}

impl Encode for Linger {
    fn encode(&self, w: &mut Writer) {
        let Linger {
            owner,
            anchor,
            ticks_left,
            ticks,
            next_pulse,
            rate_ticks,
            damage,
            damage_pct,
            shape,
            pull,
            cuts_orbs,
            proc_pct,
            damage_type,
        } = self;
        owner.encode(w);
        anchor.encode(w);
        ticks_left.encode(w);
        ticks.encode(w);
        next_pulse.encode(w);
        rate_ticks.encode(w);
        damage.encode(w);
        damage_pct.encode(w);
        shape.encode(w);
        pull.encode(w);
        cuts_orbs.encode(w);
        proc_pct.encode(w);
        damage_type.encode(w);
    }
}

impl Decode for Linger {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        use super::foes::within;
        use crate::limits::*;
        let owner: u8 = Decode::decode(r)?;
        if u32::from(owner) >= u32::from(MAX_PLAYERS) {
            return Err(DecodeError::Invalid("linger owner past its bound"));
        }
        let anchor = Decode::decode(r)?;
        let ticks_left = within(
            r.u16()?,
            MAX_LINGER_TICKS,
            "linger ticks_left past its bound",
        )?;
        let ticks = within(r.u16()?, MAX_LINGER_TICKS, "linger ticks past its bound")?;
        let next_pulse = within(
            r.u16()?,
            MAX_LINGER_TICKS,
            "linger next_pulse past its bound",
        )?;
        let rate_ticks = within(
            r.u16()?,
            MAX_LINGER_TICKS,
            "linger rate_ticks past its bound",
        )?;
        if rate_ticks == 0 {
            return Err(DecodeError::Invalid("linger rate_ticks past its bound"));
        }
        let damage = Decode::decode(r)?;
        let max_pct = u16::try_from(MAX_PCT).unwrap_or(u16::MAX);
        let damage_pct = within(r.u16()?, max_pct, "linger damage_pct past its bound")?;
        let shape: crate::attack::ZoneShape = Decode::decode(r)?;
        let radius = |v: crate::fixed::Fx| {
            if v.0 < 1 || v.0 > crate::validate::limits::MAX_RADIUS {
                Err(DecodeError::Invalid("linger shape past its bound"))
            } else {
                Ok(())
            }
        };
        match &shape {
            crate::attack::ZoneShape::Circle { radius: a }
            | crate::attack::ZoneShape::Arc { radius: a, .. } => radius(*a)?,
            crate::attack::ZoneShape::Line { length, width } => {
                radius(*length)?;
                radius(*width)?;
            }
        }
        let pull: crate::fixed::Fx = Decode::decode(r)?;
        if pull.0 < 0 || pull.0 > MAX_LINGER_PULL_PX * crate::fixed::UNITS_PER_PX {
            return Err(DecodeError::Invalid("linger pull past its bound"));
        }
        let cuts_orbs = Decode::decode(r)?;
        let max_proc = u16::try_from(crate::expertise::MAX_PROC_PCT).unwrap_or(u16::MAX);
        let proc_pct = match r.u8()? {
            0 => None,
            1 => Some(within(
                r.u16()?,
                max_proc,
                "linger proc factor past its bound",
            )?),
            _ => return Err(DecodeError::Invalid("linger proc factor tag")),
        };
        let damage_type = Decode::decode(r)?;
        // The fields agree with each other (ADR-SAVE-4): decode refuses more and writes the same
        // bytes, so the format is unchanged.
        if ticks == 0 || ticks_left == 0 || ticks_left > ticks {
            return Err(DecodeError::Invalid("linger ticks_left past its ticks"));
        }
        if rate_ticks > ticks {
            return Err(DecodeError::Invalid("linger rate_ticks past its ticks"));
        }
        if next_pulse == 0 || next_pulse > rate_ticks {
            return Err(DecodeError::Invalid("linger next_pulse past its rate"));
        }
        if damage == 0 {
            return Err(DecodeError::Invalid("linger damage is 0"));
        }
        match &anchor {
            LingerAnchor::Place { at, facing } => {
                // The widest map, the margin an enemy may stand outside it and one hit box's
                // offset: no decoded position of any other list is bounded, and the decode has no
                // map, so this bound is wide on purpose.
                if !in_field(*at) {
                    return Err(DecodeError::Invalid("linger anchor past its bound"));
                }
                let scale = crate::trig::SCALE.unsigned_abs();
                if facing.x.unsigned_abs() > scale || facing.y.unsigned_abs() > scale {
                    return Err(DecodeError::Invalid("linger facing past its bound"));
                }
            }
            LingerAnchor::Player | LingerAnchor::Ride => {
                if !matches!(shape, crate::attack::ZoneShape::Circle { .. }) {
                    return Err(DecodeError::Invalid("a following linger is a circle"));
                }
            }
        }
        Ok(Linger {
            owner,
            anchor,
            ticks_left,
            ticks,
            next_pulse,
            rate_ticks,
            damage,
            damage_pct,
            shape,
            pull,
            cuts_orbs,
            proc_pct,
            damage_type,
        })
    }
}

impl Encode for LingerAnchor {
    fn encode(&self, w: &mut Writer) {
        match self {
            LingerAnchor::Place { at, facing } => {
                w.u8(0);
                at.encode(w);
                facing.encode(w);
            }
            LingerAnchor::Player => w.u8(1),
            LingerAnchor::Ride => w.u8(2),
        }
    }
}

impl Decode for LingerAnchor {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(LingerAnchor::Place {
                at: Decode::decode(r)?,
                facing: Decode::decode(r)?,
            }),
            1 => Ok(LingerAnchor::Player),
            2 => Ok(LingerAnchor::Ride),
            _ => Err(DecodeError::Invalid("linger anchor tag")),
        }
    }
}

impl Decode for Repeat {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let owner: u8 = Decode::decode(r)?;
        if u32::from(owner) >= u32::from(MAX_PLAYERS) {
            return Err(DecodeError::Invalid("repeat owner past its bound"));
        }
        let due = Decode::decode(r)?;
        let max_pct = u16::try_from(crate::limits::MAX_PCT).unwrap_or(u16::MAX);
        let pct = |r: &mut Reader<'_>| {
            super::foes::within(r.u16()?, max_pct, "repeat percent past its bound")
        };
        let percent = pct(r)?;
        let max_proc = u16::try_from(crate::expertise::MAX_PROC_PCT).unwrap_or(u16::MAX);
        let proc_pct = match r.u8()? {
            0 => None,
            1 => Some(super::foes::within(
                r.u16()?,
                max_proc,
                "repeat proc factor past its bound",
            )?),
            _ => return Err(DecodeError::Invalid("repeat proc factor tag")),
        };
        let anchor = Decode::decode(r)?;
        let attack = Decode::decode(r)?;
        let phase = Decode::decode(r)?;
        let damage = Decode::decode(r)?;
        let width_pct: u32 = Decode::decode(r)?;
        if width_pct > crate::rewards::MAX_RANGE_PCT {
            return Err(DecodeError::Invalid("repeat range past its bound"));
        }
        let bleed = Decode::decode(r)?;
        let stack_given = super::foes::within(
            r.u8()?,
            crate::limits::MAX_STACK_GIVEN,
            "repeat stack_given past its bound",
        )?;
        let queued: u32 = Decode::decode(r)?;
        if queued > due {
            return Err(DecodeError::Invalid("repeat queued past its due tick"));
        }
        let from_burst = super::foes::within(
            r.u8()?,
            crate::limits::MAX_FROM_BURST,
            "repeat from_burst past its bound",
        )?;
        let element = super::foes::within(
            r.u8()?,
            crate::limits::MAX_REPEAT_ELEMENT,
            "repeat element past its bound",
        )?;
        Ok(Repeat {
            owner,
            due,
            percent,
            proc_pct,
            anchor,
            attack,
            phase,
            damage,
            width_pct,
            bleed,
            stack_given,
            queued,
            from_burst,
            element,
        })
    }
}

impl Encode for RepeatAnchor {
    fn encode(&self, w: &mut Writer) {
        match self {
            RepeatAnchor::HitList(targets) => {
                w.u8(0);
                targets.encode(w);
            }
            RepeatAnchor::Place { at, facing } => {
                w.u8(1);
                at.encode(w);
                facing.encode(w);
            }
        }
    }
}

impl Decode for RepeatAnchor {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match r.u8()? {
            0 => Ok(RepeatAnchor::HitList(Decode::decode(r)?)),
            1 => Ok(RepeatAnchor::Place {
                at: Decode::decode(r)?,
                facing: Decode::decode(r)?,
            }),
            _ => Err(DecodeError::Invalid("repeat anchor tag")),
        }
    }
}

/// Four `u64`, each run generator's state, in the order the hash writes them: `spawn, attack,
/// loot, horde`. Each player's offer generator is in its block.
fn encode_streams(rng: &Streams, w: &mut Writer) {
    let Streams {
        spawn,
        attack,
        loot,
        horde,
    } = rng;
    spawn.encode(w);
    attack.encode(w);
    loot.encode(w);
    horde.encode(w);
}

/// The generators in the order of `encode_streams`.
fn decode_streams(r: &mut Reader<'_>) -> Result<Streams, DecodeError> {
    Ok(Streams {
        spawn: Decode::decode(r)?,
        attack: Decode::decode(r)?,
        loot: Decode::decode(r)?,
        horde: Decode::decode(r)?,
    })
}

/// The runs one attacker can have at once: one for each `u8` slot.
const MAX_RUN_SLOTS: u32 = 256;

impl Encode for State {
    fn encode(&self, w: &mut Writer) {
        self.encode_fields(w);
    }
}

impl State {
    fn encode_fields(&self, w: &mut Writer) {
        let State {
            // not saved: buffers reused from tick to tick, never state.
            scratch: _,
            // not saved: the run's kinds are content; `decode_state` takes them from the fresh engine.
            kinds: _,
            tick,
            rng,
            outcome,
            players,
            boss,
            companions,
            enemies,
            tasks,
            runs,
            // not saved: derived from `runs` and the run's attacks; `decode_state` rebuilds it.
            move_index: _,
            ranged_cooling,
            orbs,
            zones,
            spawned,
            next_id,
            next_orb_group,
            stars,
            heal_pickups,
            // not saved: content; `decode_state` takes it from the fresh engine.
            match_ups: _,
            // not saved: content, as the match-ups are.
            runes: _,
            // not saved: content, as the match-ups are.
            stun: _,
            // not saved: content, as the match-ups are.
            status_rows: _,
            max_attack_speed_pct,
            enemy_attack_damage,
            max_rune_haste_pct,
            horde,
            hp_pct,
            damage_pct,
            crit_seed,
            echoes,
            repeats,
            lingers,
            status_bursts,
            status_drops,
        } = self;
        tick.encode(w);
        encode_streams(rng, w);
        outcome.encode(w);
        boss.encode(w);
        companions.encode(w);
        enemies.encode(w);
        tasks.encode(w);
        runs.encode(w);
        ranged_cooling.encode(w);
        orbs.encode(w);
        zones.encode(w);
        spawned.encode(w);
        EntityId(*next_id).encode(w);
        next_orb_group.encode(w);
        encode_star_field(stars, w);
        heal_pickups.encode(w);
        max_attack_speed_pct.encode(w);
        enemy_attack_damage.encode(w);
        max_rune_haste_pct.encode(w);
        horde.encode(w);
        hp_pct.encode(w);
        damage_pct.encode(w);
        crit_seed.encode(w);
        echoes.encode(w);
        repeats.encode(w);
        lingers.encode(w);
        status_bursts.encode(w);
        status_drops.encode(w);
        // The presence byte, then the block of each present player in slot order, as the hash.
        w.u8(players.mask());
        for g in players.generations() {
            w.u8(g);
        }
        for me in players.indices() {
            // Fail closed: the star field and each present player's offers go together.
            assert_eq!(
                stars.is_some(),
                players.career(me).offers.is_some(),
                "the star field and a present player's offers go together"
            );
            players[me].encode(w);
            let Career {
                progress,
                offer,
                offers,
                expertise,
                stardust,
                regen,
                equipment,
            } = players.career(me);
            progress.encode(w);
            offer.encode(w);
            offers.encode(w);
            expertise.encode(w);
            stardust.encode(w);
            regen.encode(w);
            equipment.encode(w);
        }
    }
}

impl State {
    /// The state in `r`, with the fields it does not save (the content's tables and buffers)
    /// taken from `fresh`, the state of an engine started from the same setup and content. The
    /// lists are only as long as the format allows: `decode_state` checks them against `fresh`,
    /// and fills the index and the content-sized fields of every present player's `progress` and
    /// of `horde` in. The party is the one `fresh` has: a savepoint of another one is refused.
    pub(crate) fn decode_over(r: &mut Reader<'_>, fresh: &State) -> Result<State, DecodeError> {
        let state = Self::decode_fields(r, fresh)?;
        // The next entity number is past the player slots, whatever the bytes say.
        if state.next_id < u32::from(crate::id::MAX_PLAYERS) {
            return Err(DecodeError::Invalid("next entity id in the player slots"));
        }
        // ... and short of the numbers a rejoined player has (`id::MAX_ENTITY_NUMBER`).
        if state.next_id >= crate::id::MAX_ENTITY_NUMBER {
            return Err(DecodeError::Invalid(
                "next entity id past the entity numbers",
            ));
        }
        Ok(state)
    }

    fn decode_fields(r: &mut Reader<'_>, fresh: &State) -> Result<State, DecodeError> {
        let companions_cap = cap_u32(crate::validate::limits::MAX_COMPANIONS);
        let enemies_cap = u32::from(crate::limits::MAX_ENEMY_CAP);
        let mut state = State {
            scratch: Default::default(),
            kinds: fresh.kinds.clone(),
            tick: Decode::decode(r)?,
            rng: decode_streams(r)?,
            outcome: Decode::decode(r)?,
            // The party comes last in the bytes; `fresh`'s stands in until then.
            players: fresh.players.clone(),
            boss: Decode::decode(r)?,
            companions: {
                let companions: Vec<AgentState> = decode_vec(r, companions_cap)?;
                for c in &companions {
                    c.statuses.check_builtins_only()?;
                }
                companions
            },
            enemies: decode_vec(r, enemies_cap)?,
            tasks: decode_vec(r, crate::limits::MAX_ATTACK_TASKS)?,
            runs: decode_vec(r, (enemies_cap + companions_cap + 1) * MAX_RUN_SLOTS)?,
            move_index: Default::default(),
            ranged_cooling: decode_vec(r, crate::limits::MAX_RANGED_ATTACKERS)?,
            orbs: decode_vec(r, crate::limits::MAX_ORBS_ALIVE)?,
            zones: decode_vec(r, crate::limits::MAX_ZONES_ALIVE)?,
            spawned: decode_vec(r, MAX_CONTENT_LEN)?,
            next_id: EntityId::decode(r)?.0,
            next_orb_group: Decode::decode(r)?,
            stars: decode_star_field(r)?,
            heal_pickups: match r.u8()? {
                0 => None,
                1 => Some(decode_vec(
                    r,
                    u32::from(crate::validate::limits::MAX_HEAL_PICKUPS),
                )?),
                _ => return Err(DecodeError::Invalid("option tag")),
            },
            match_ups: fresh.match_ups,
            runes: fresh.runes.clone(),
            stun: fresh.stun,
            status_rows: fresh.status_rows,
            max_attack_speed_pct: Decode::decode(r)?,
            enemy_attack_damage: Decode::decode(r)?,
            max_rune_haste_pct: Decode::decode(r)?,
            horde: Decode::decode(r)?,
            hp_pct: Decode::decode(r)?,
            damage_pct: Decode::decode(r)?,
            crit_seed: Decode::decode(r)?,
            echoes: decode_vec(r, cap_u32(crate::limits::MAX_ECHOES_PER_TICK))?,
            repeats: decode_vec(r, cap_u32(crate::limits::MAX_REPEATS_QUEUED))?,
            lingers: Decode::decode(r)?,
            status_bursts: decode_vec(r, cap_u32(crate::limits::MAX_PENDING_BURSTS))?,
            status_drops: Decode::decode(r)?,
        };
        for b in &state.status_bursts {
            use super::foes::within;
            within(
                u32::from(b.radius),
                crate::rewards::MAX_BURST_RADIUS_PX,
                "burst radius past its bound",
            )?;
            within(
                u32::from(b.damage_pct),
                crate::limits::MAX_PCT,
                "burst damage_pct past its bound",
            )?;
            // The row names a content status: past the built-ins, inside the table.
            if usize::from(b.row) < crate::limits::MAX_BUILTIN_SLOTS
                || usize::from(b.row) >= crate::limits::MAX_STATUS_TABLE_ROWS
            {
                return Err(DecodeError::Invalid("burst row past its bound"));
            }
            within(
                b.spread_count,
                crate::limits::MAX_BURST_SPREAD_COUNT,
                "burst spread_count past its bound",
            )?;
            within(
                u32::from(b.spread_radius),
                crate::rewards::MAX_BURST_RADIUS_PX,
                "burst spread_radius past its bound",
            )?;
            within(
                b.spread_stacks,
                crate::limits::MAX_STATUS_STACKS,
                "burst spread_stacks past its bound",
            )?;
            within(
                b.power,
                crate::limits::MAX_STATUS_POWER,
                "burst power past its bound",
            )?;
            if !in_field(b.at) {
                return Err(DecodeError::Invalid("burst position past its bound"));
            }
        }
        let mut held = [0usize; crate::id::MAX_PLAYERS as usize];
        for l in &state.lingers {
            let n = &mut held[usize::from(l.owner)];
            *n += 1;
            if *n > crate::limits::MAX_LINGERS_PER_OWNER {
                return Err(DecodeError::Invalid("linger owner holds too many"));
            }
        }
        // The presence byte: slot 0 always, never a slot past the last, and the party the setup
        // started.
        let mask = r.u8()?;
        if mask & 1 == 0 || mask >> crate::id::MAX_PLAYERS != 0 {
            return Err(DecodeError::Invalid("player mask"));
        }
        if mask != fresh.players.mask() {
            return Err(DecodeError::Invalid("player mask differs from the setup"));
        }
        for l in &state.lingers {
            if mask >> l.owner & 1 == 0 {
                return Err(DecodeError::Invalid("linger owner is not present"));
            }
        }
        if state.zones.len() + state.lingers.len() > crate::limits::MAX_ZONES_ALIVE as usize {
            return Err(DecodeError::Invalid("zones and lingers past the zone cap"));
        }
        // A generation is state, not a check: any byte restores.
        let mut generations = [0u8; crate::id::MAX_PLAYERS as usize];
        for g in &mut generations {
            *g = Decode::decode(r)?;
        }
        let mut items = Vec::new();
        let mut careers = Vec::new();
        for _ in 0..mask.count_ones() {
            items.push(Decode::decode(r)?);
            let career = Career {
                progress: Decode::decode(r)?,
                offer: Decode::decode(r)?,
                offers: Decode::decode(r)?,
                expertise: Decode::decode(r)?,
                stardust: Decode::decode(r)?,
                regen: Decode::decode(r)?,
                equipment: Decode::decode(r)?,
            };
            if career.offers.is_some() != state.stars.is_some() {
                return Err(DecodeError::Invalid(
                    "offers presence differs from the star field",
                ));
            }
            careers.push(career);
        }
        state.players = Players::from_parts(mask, generations, items, careers);
        // A ride-bound area stands only while its owner's ride runs.
        for l in &state.lingers {
            if l.anchor == LingerAnchor::Ride {
                let rides = crate::sim::state::PlayerIdx::new(l.owner).is_some_and(|me| {
                    let left = state.players[me].combat.ride_left;
                    left > 0 && l.ticks_left == left
                });
                if !rides {
                    return Err(DecodeError::Invalid(
                        "a ride area without its owner's ride, or off its ticks",
                    ));
                }
            }
        }
        Ok(state)
    }
}
