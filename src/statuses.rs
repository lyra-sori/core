//! The statuses file: the table of status rows and the reactions between elements. Its first
//! eight rows are the built-in statuses (`StatusKind::ALL`'s order), each holding the most stacks
//! one entity carries and the longest one application lasts; the engine reads those two numbers
//! from the row. Later rows are content: hooks (`on_death`, `detonate`, `pulse`, ...) and an
//! `aura` row, and `reactions` pair a held element with a hit element. The file is a pack member
//! at `sim_version` 2 only; the simulation reads it, so the derived content hash covers it.
//!
//! The file is untrusted (ADR-SVC-1): a size limit before parsing, strict parsing, the current
//! versions only, every number bounded. The Rust types are the only schema (ADR-CONT-1); a new
//! row field or effect kind is a core change (ADR-SIM-9 point 3). Released row and reaction IDs
//! are never renamed or removed (ADR-CONT-2).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::attack::DamageType;
use crate::id::ContentId;
use crate::limits;
use crate::pack::Pack;
use crate::validate::Error;
use crate::version::{self, Versions};

mod validate;

/// The largest statuses file read (ADR-SVC-1).
pub const MAX_STATUSES_BYTES: usize = 32 * 1024;
/// The most rows the table holds, the eight built-ins included.
pub const MAX_STATUS_ROWS: usize = 16;
/// The most ordered (held, hit) pairs the reactions cover; an `either_order` row counts two.
pub const MAX_REACTION_PAIRS: usize = 42;
/// The most effects one reaction has.
pub const MAX_REACTION_EFFECTS: usize = 3;
/// The most stacks a row may allow: the ceiling of today's built-ins.
pub const MAX_ROW_STACK_CAP: u8 = 10;
/// The most ticks a row may last: a stage skill's longest duration.
pub const MAX_ROW_TICKS: u32 = 18_000;
/// The most pixels a burst, a spread or a detonation reaches.
pub const MAX_STATUS_RADIUS_PX: u32 = 128;
/// The most targets one death spread reaches.
pub const MAX_SPREAD_COUNT: u8 = 4;
/// The most ticks an aura's apply cooldown lasts.
pub const MAX_APPLY_COOLDOWN_TICKS: u16 = 255;
/// The furthest a reaction pushes its target, in pixels.
pub const MAX_REACTION_KNOCKBACK_PX: u32 = 64;

/// The built-in statuses' IDs: rows 0 to 7, `StatusKind::ALL`'s order.
pub const BUILTIN_IDS: [&str; 8] = [
    "atk_up",
    "vulnerable",
    "slow",
    "bleed",
    "poison",
    "burn",
    "stun",
    "repeat_bleed",
];

// A row the validator accepts is one the savepoint decoder accepts.
const _: () = assert!(MAX_STATUS_ROWS <= limits::MAX_STATUS_TABLE_ROWS);
const _: () = assert!(BUILTIN_IDS.len() == limits::MAX_BUILTIN_SLOTS);
const _: () = assert!(MAX_ROW_STACK_CAP <= limits::MAX_STATUS_STACKS);
const _: () = assert!(MAX_ROW_TICKS <= limits::MAX_STATUS_TICKS);
const _: () = assert!(MAX_STATUS_RADIUS_PX <= crate::rewards::MAX_BURST_RADIUS_PX);
const _: () = assert!(MAX_SPREAD_COUNT <= limits::MAX_BURST_SPREAD_COUNT);

fn is_false(b: &bool) -> bool {
    !*b
}

/// Who a row may stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatusTarget {
    Regular,
    Elite,
    Boss,
}

/// What a row's `on_death` hook does when its holder dies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OnDeath {
    /// A burst around the holder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub burst: Option<DeathBurst>,
    /// The row spreads to nearby enemies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<Spread>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeathBurst {
    /// 1 px to `MAX_STATUS_RADIUS_PX`.
    #[schemars(range(min = 1, max = MAX_STATUS_RADIUS_PX))]
    pub radius: u32,
    /// 1 to `limits::MAX_PCT`.
    #[schemars(range(min = 1, max = limits::MAX_PCT))]
    pub damage_pct: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage_type: Option<DamageType>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spread {
    /// 1 to `MAX_SPREAD_COUNT`.
    #[schemars(range(min = 1, max = MAX_SPREAD_COUNT))]
    pub count: u8,
    /// 1 px to `MAX_STATUS_RADIUS_PX`.
    #[schemars(range(min = 1, max = MAX_STATUS_RADIUS_PX))]
    pub radius: u32,
    pub stacks: SpreadStacks,
}

/// The word `"carry"`: the spread passes on the holder's own stacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Carry {
    #[serde(rename = "carry")]
    Carry,
}

/// The stacks a spread applies: a number `1..=MAX_ROW_STACK_CAP`, or `"carry"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SpreadStacks {
    Count(u8),
    Carry(Carry),
}

/// What sets off a detonation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DetonateBy {
    SmashHit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Detonate {
    pub by: DetonateBy,
    /// 1 to `limits::MAX_PCT`.
    #[schemars(range(min = 1, max = limits::MAX_PCT))]
    pub pct_per_stack: u32,
    /// 1 to `limits::MAX_PCT`.
    #[schemars(range(min = 1, max = limits::MAX_PCT))]
    pub boss_pct: u32,
    /// 0 to `MAX_STATUS_RADIUS_PX`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = MAX_STATUS_RADIUS_PX))]
    pub radius: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pulse {
    /// 1 to `MAX_ROW_TICKS`.
    #[schemars(range(min = 1, max = MAX_ROW_TICKS))]
    pub every_ticks: u32,
    /// 1 to `limits::MAX_PCT`.
    #[schemars(range(min = 1, max = limits::MAX_PCT))]
    pub damage_pct: u32,
    /// A non-empty subset of the row's `targets`.
    pub targets: Vec<StatusTarget>,
}

/// A control the row puts on its holder; a closed list of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Control {
    Sleep {
        #[serde(default, skip_serializing_if = "is_false")]
        breaks_on_hit: bool,
    },
}

/// The ticks between two applications of the aura, by what applies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyCooldowns {
    /// 1 to `MAX_APPLY_COOLDOWN_TICKS`.
    #[schemars(range(min = 1, max = MAX_APPLY_COOLDOWN_TICKS))]
    pub normals: u16,
    #[schemars(range(min = 1, max = MAX_APPLY_COOLDOWN_TICKS))]
    pub smashes: u16,
    #[schemars(range(min = 1, max = MAX_APPLY_COOLDOWN_TICKS))]
    pub area: u16,
}

/// The row that holds an element: at most one in the table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuraRow {
    /// Non-empty, no repeats, elements only.
    pub elements: Vec<DamageType>,
    pub apply_cooldowns: ApplyCooldowns,
}

/// One row of the table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusRow {
    pub id: ContentId,
    /// Non-empty, no repeats. Binds a content row; a built-in stands wherever it stands today.
    pub targets: Vec<StatusTarget>,
    /// The most stacks one entity holds: 1 to `MAX_ROW_STACK_CAP`.
    #[schemars(range(min = 1, max = MAX_ROW_STACK_CAP))]
    pub stack_cap: u8,
    /// The longest one application sets: 1 to `MAX_ROW_TICKS`.
    #[schemars(range(min = 1, max = MAX_ROW_TICKS))]
    pub ticks: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_death: Option<OnDeath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detonate: Option<Detonate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulse: Option<Pulse>,
    /// 1 to `limits::MAX_PCT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = limits::MAX_PCT))]
    pub vulnerable_pct: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<Control>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aura: Option<AuraRow>,
}

/// What a reaction does when it fires.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReactionEffect {
    Burst {
        /// 0 to `MAX_STATUS_RADIUS_PX`.
        #[schemars(range(min = 0, max = MAX_STATUS_RADIUS_PX))]
        radius: u32,
        /// 1 to `limits::MAX_PCT`.
        #[schemars(range(min = 1, max = limits::MAX_PCT))]
        damage_pct: u32,
    },
    Status {
        /// A row of the table other than the aura row.
        which: ContentId,
        /// 1 to `MAX_ROW_TICKS`.
        #[schemars(range(min = 1, max = MAX_ROW_TICKS))]
        ticks: u32,
        /// 1 to `limits::MAX_PCT`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(range(min = 1, max = limits::MAX_PCT))]
        value_pct: Option<u32>,
    },
    Knockback {
        /// 1 to `MAX_REACTION_KNOCKBACK_PX`.
        #[schemars(range(min = 1, max = MAX_REACTION_KNOCKBACK_PX))]
        distance: u32,
    },
}

/// A held element met by a hit element.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReactionRow {
    pub id: ContentId,
    pub held: DamageType,
    pub hit: DamageType,
    #[serde(default, skip_serializing_if = "is_false")]
    pub either_order: bool,
    /// At most `MAX_REACTION_EFFECTS`; none only with `keeps_held`.
    pub effects: Vec<ReactionEffect>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub keeps_held: bool,
}

/// The file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusesFile {
    /// The eight built-ins first, then the content rows: at most `MAX_STATUS_ROWS`.
    pub rows: Vec<StatusRow>,
    /// At most `MAX_REACTION_PAIRS` ordered pairs.
    pub reactions: Vec<ReactionRow>,
}

/// The two numbers the engine reads for one built-in status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinRow {
    pub stack_cap: u8,
    pub ticks: u32,
}

/// The built-ins' rows in `StatusKind::ALL`'s order.
pub type BuiltinRows = [BuiltinRow; 8];

/// A statuses file that passed validation, and the SHA-256 of the bytes it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statuses {
    file: StatusesFile,
    sha256: [u8; 32],
}

impl Statuses {
    /// The bundled file.
    pub fn bundled() -> &'static Statuses {
        Pack::bundled().content().statuses()
    }

    /// Checks the size and the versions given (the pack's), parses strictly and validates.
    pub fn parse(bytes: &[u8], versions: Versions) -> Result<Statuses, Error> {
        let file: StatusesFile = version::read_member(bytes, MAX_STATUSES_BYTES, versions)?;
        let mut issues = match validate::validate(&file) {
            Ok(()) => Vec::new(),
            Err(Error::Invalid(issues)) => issues,
            Err(other) => return Err(other),
        };
        // sim_version >= 2: the statuses table is a rule of the open version.
        if versions.sim_version < 2 {
            issues.insert(
                0,
                crate::validate::Issue {
                    path: "$".into(),
                    message: "needs sim_version 2".into(),
                },
            );
        }
        if !issues.is_empty() {
            return Err(Error::Invalid(issues));
        }
        Ok(Statuses {
            file,
            sha256: Sha256::digest(bytes).into(),
        })
    }

    /// The rows, the built-ins first.
    pub fn rows(&self) -> &[StatusRow] {
        &self.file.rows
    }

    /// The reactions.
    pub fn reactions(&self) -> &[ReactionRow] {
        &self.file.reactions
    }

    /// The SHA-256 of the file's bytes.
    pub fn sha256(&self) -> [u8; 32] {
        self.sha256
    }

    /// The engine's two numbers for each built-in status.
    pub fn builtin_rows(&self) -> BuiltinRows {
        std::array::from_fn(|i| BuiltinRow {
            stack_cap: self.file.rows[i].stack_cap,
            ticks: self.file.rows[i].ticks,
        })
    }
}
