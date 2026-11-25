//! The savepoint encoding of the status types.

use crate::inline::InlineVec;
use crate::limits::{
    MAX_BUILTIN_SLOTS, MAX_CONTENT_SLOTS, MAX_PCT, MAX_STATUS_STACKS, MAX_STATUS_TABLE_ROWS,
    MAX_STATUS_TICKS,
};
use crate::savepoint::codec::{Decode, DecodeError, Encode, Reader, Writer};
use crate::sim::state::AURA_SOURCES;
use crate::sim::state::*;

impl Encode for RuleState {
    fn encode(&self, w: &mut Writer) {
        let RuleState {
            cooldown_left,
            charges_left,
            fired,
        } = self;
        cooldown_left.encode(w);
        charges_left.encode(w);
        fired.encode(w);
    }
}

impl Decode for RuleState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(RuleState {
            cooldown_left: Decode::decode(r)?,
            charges_left: Decode::decode(r)?,
            fired: Decode::decode(r)?,
        })
    }
}

impl Encode for StatusKind {
    fn encode(&self, w: &mut Writer) {
        w.u8(match self {
            StatusKind::AtkUp => 0,
            StatusKind::Vulnerable => 1,
            StatusKind::Slow => 2,
            StatusKind::Bleed => 3,
            StatusKind::Poison => 4,
            StatusKind::Burn => 5,
            StatusKind::Stun => 6,
            StatusKind::RepeatBleed => 7,
        });
    }
}

impl Decode for StatusKind {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match r.u8()? {
            0 => StatusKind::AtkUp,
            1 => StatusKind::Vulnerable,
            2 => StatusKind::Slow,
            3 => StatusKind::Bleed,
            4 => StatusKind::Poison,
            5 => StatusKind::Burn,
            6 => StatusKind::Stun,
            7 => StatusKind::RepeatBleed,
            _ => return Err(DecodeError::Invalid("status kind tag")),
        })
    }
}

impl Encode for DotState {
    fn encode(&self, w: &mut Writer) {
        let DotState {
            damage,
            damage_type,
            atk_up_pct,
            type_bonus_pct,
            interval,
            next_in,
        } = self;
        damage.encode(w);
        damage_type.encode(w);
        atk_up_pct.encode(w);
        type_bonus_pct.encode(w);
        interval.encode(w);
        next_in.encode(w);
    }
}

impl Decode for DotState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(DotState {
            damage: Decode::decode(r)?,
            damage_type: Decode::decode(r)?,
            atk_up_pct: Decode::decode(r)?,
            type_bonus_pct: Decode::decode(r)?,
            interval: Decode::decode(r)?,
            next_in: Decode::decode(r)?,
        })
    }
}

impl Encode for StatusStore {
    fn encode(&self, w: &mut Writer) {
        let StatusStore {
            builtin,
            content,
            aura_cooldown,
            exposed,
        } = self;
        builtin.encode(w);
        content.encode(w);
        for row in aura_cooldown {
            for cell in row {
                cell.encode(w);
            }
        }
        exposed.encode(w);
    }
}

impl Decode for StatusStore {
    /// The lists are held to their caps; a content row below the built-ins is refused. Whether
    /// the owner may hold content at all is the owner's check (`builtins_only`).
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let builtin = Decode::decode(r)?;
        let content: InlineVec<ContentStatus, MAX_CONTENT_SLOTS> = Decode::decode(r)?;
        // One slot a row: the same row twice is a store no rule writes.
        for (i, c) in content.iter().enumerate() {
            if content.iter().skip(i + 1).any(|d| d.row == c.row) {
                return Err(DecodeError::Invalid("content row twice in one store"));
            }
        }
        let mut aura_cooldown = [[0u8; AURA_SOURCES]; crate::id::MAX_PLAYERS as usize];
        for row in &mut aura_cooldown {
            for cell in row {
                *cell = r.u8()?;
            }
        }
        let exposed = super::foes::within(
            r.u16()?,
            crate::limits::MAX_EXPOSED_TICKS,
            "exposed past its bound",
        )?;
        Ok(StatusStore {
            builtin,
            content,
            aura_cooldown,
            exposed,
        })
    }
}

impl Encode for BuiltinStore {
    fn encode(&self, w: &mut Writer) {
        self.builtin.encode(w);
    }
}

impl Decode for BuiltinStore {
    /// The list held to its cap; a player holds no content slot or cooldown, by type.
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(BuiltinStore {
            builtin: Decode::decode(r)?,
        })
    }
}

impl StatusStore {
    /// Refuses a store with a content slot or an aura cooldown: a player, a boss part and a
    /// companion hold built-ins only.
    pub(super) fn builtins_only(self) -> Result<Self, DecodeError> {
        self.check_builtins_only()?;
        Ok(self)
    }

    /// Refuses a knockdown window: no rule writes one on a boss or a part.
    pub(super) fn no_window(self) -> Result<Self, DecodeError> {
        if self.exposed != 0 {
            return Err(DecodeError::Invalid("exposed on a boss or part"));
        }
        Ok(self)
    }

    pub(super) fn check_builtins_only(&self) -> Result<(), DecodeError> {
        if !self.content.is_empty() {
            return Err(DecodeError::Invalid("content status past its bound"));
        }
        if self.aura_cooldown.iter().flatten().any(|c| *c != 0) {
            return Err(DecodeError::Invalid("aura cooldown past its bound"));
        }
        Ok(())
    }
}

impl Encode for ContentStatus {
    fn encode(&self, w: &mut Writer) {
        let ContentStatus {
            row,
            stacks,
            variant,
            source,
            ticks_left,
            total,
            value_pct,
            next_pulse,
            power,
        } = self;
        row.encode(w);
        stacks.encode(w);
        variant.encode(w);
        source.encode(w);
        ticks_left.encode(w);
        total.encode(w);
        value_pct.encode(w);
        next_pulse.encode(w);
        power.encode(w);
    }
}

impl Decode for ContentStatus {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let row = r.u8()?;
        if usize::from(row) < MAX_BUILTIN_SLOTS || usize::from(row) >= MAX_STATUS_TABLE_ROWS {
            return Err(DecodeError::Invalid("content row past its bound"));
        }
        let stacks: u8 = Decode::decode(r)?;
        if stacks > MAX_STATUS_STACKS {
            return Err(DecodeError::Invalid("content stacks past its bound"));
        }
        let variant = Decode::decode(r)?;
        let source = Decode::decode(r)?;
        let ticks_left: u32 = Decode::decode(r)?;
        let total: u32 = Decode::decode(r)?;
        if total > MAX_STATUS_TICKS {
            return Err(DecodeError::Invalid("content duration past its bound"));
        }
        if ticks_left > total {
            return Err(DecodeError::Invalid("content ticks_left past its total"));
        }
        let value_pct: u16 = Decode::decode(r)?;
        if u32::from(value_pct) > MAX_PCT {
            return Err(DecodeError::Invalid("content value_pct past its bound"));
        }
        Ok(ContentStatus {
            row,
            stacks,
            variant,
            source,
            ticks_left,
            total,
            value_pct,
            next_pulse: Decode::decode(r)?,
            power: Decode::decode(r)?,
        })
    }
}

impl Encode for StatusState {
    fn encode(&self, w: &mut Writer) {
        let StatusState {
            kind,
            source,
            remaining,
            total,
            stacks,
            value_pct,
            dot,
        } = self;
        kind.encode(w);
        source.encode(w);
        remaining.encode(w);
        total.encode(w);
        stacks.encode(w);
        value_pct.encode(w);
        dot.encode(w);
    }
}

impl Decode for StatusState {
    fn decode(r: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(StatusState {
            kind: Decode::decode(r)?,
            source: Decode::decode(r)?,
            remaining: Decode::decode(r)?,
            total: Decode::decode(r)?,
            stacks: Decode::decode(r)?,
            value_pct: Decode::decode(r)?,
            dot: Decode::decode(r)?,
        })
    }
}
