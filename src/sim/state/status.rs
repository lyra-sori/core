//! The rule, status and damage-over-time states of an entity (ADR-SIM-3).

use crate::attack::DamageType;
use crate::id::{ContentId, EntityId};
use crate::inline::InlineVec;
use crate::validate::{self};
use std::sync::LazyLock;

/// The rule states of an agent or a boss: at most `MAX_RULES`, which the validator holds.
pub(crate) type Rules = InlineVec<RuleState, { validate::limits::MAX_RULES }>;
/// The built-in statuses on one entity: one of each kind at most (`add_status`, `add_stun`,
/// `add_dot` add a stack to the one there), so no more than there are kinds.
pub(crate) type Builtins = InlineVec<StatusState, { StatusKind::COUNT }>;

/// Every status an entity holds (ADR-SIM-3, ADR-SIM-5). The built-ins are the list in the order
/// applied, which the damage-over-time pass and the hash read.
///
/// It is not `Copy`: `clone_from` copies the live entries only, so a state copy of an enemy
/// with no status writes a length byte, not the whole store.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct StatusStore {
    pub builtin: Builtins,
    /// Content statuses beside the built-ins, in the order applied, closing up when one empties.
    /// Always empty on a player, a boss part and a companion (decode refuses otherwise).
    pub content: InlineVec<ContentStatus, { crate::limits::MAX_CONTENT_SLOTS }>,
    /// The aura's cooldowns, per player slot and source (normals, smashes, rune, area).
    pub aura_cooldown: [[u8; AURA_SOURCES]; crate::id::MAX_PLAYERS as usize],
    /// Exposed ticks: the ticks left of the window a knockdown opens, the fall and the
    /// `vulnerable_after` that outlasts it. Written only by a knockdown (`land_knock_down`),
    /// counted down by `down_tick`, never below `FoeControl::knocked_down`; a stun's, a stagger's
    /// or a skill's `vulnerable` never writes it. A second-hit step reads it through
    /// `stun::exposed` (ADR-SIM-9); the snapshot does not show it. Only an enemy or a companion
    /// holds a non-zero one (decode refuses it on a boss and a part).
    pub exposed: u16,
}

/// The statuses of a player: the built-ins and nothing else (ADR-SIM-5). A player holds no
/// content slots and no aura cooldowns, so the type has none to carry, copy or hash; the three
/// players sit inline in the engine.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct BuiltinStore {
    pub builtin: Builtins,
}

impl Clone for BuiltinStore {
    fn clone(&self) -> BuiltinStore {
        BuiltinStore {
            builtin: self.builtin,
        }
    }

    /// The live entries only.
    fn clone_from(&mut self, source: &BuiltinStore) {
        self.builtin.clone_live_from(&source.builtin);
    }
}

impl std::ops::Deref for BuiltinStore {
    type Target = Builtins;
    fn deref(&self) -> &Builtins {
        &self.builtin
    }
}

impl std::ops::DerefMut for BuiltinStore {
    fn deref_mut(&mut self) -> &mut Builtins {
        &mut self.builtin
    }
}

/// The sources an aura's cooldown is kept for: normals, smashes, rune, area.
pub(crate) const AURA_SOURCES: usize = 4;

/// One content status on one entity (ADR-SIM-9). No rule reads or writes it yet.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct ContentStatus {
    /// The row of the status table (never below `MAX_BUILTIN_SLOTS`).
    pub row: u8,
    pub stacks: u8,
    pub variant: u8,
    pub source: EntityId,
    pub ticks_left: u32,
    pub total: u32,
    pub value_pct: u16,
    pub next_pulse: u16,
    pub power: u32,
}

impl Clone for StatusStore {
    fn clone(&self) -> StatusStore {
        let StatusStore {
            builtin,
            content,
            aura_cooldown,
            exposed,
        } = self;
        StatusStore {
            builtin: *builtin,
            content: *content,
            aura_cooldown: *aura_cooldown,
            exposed: *exposed,
        }
    }

    /// The live entries only: a store with no status writes a length byte.
    fn clone_from(&mut self, source: &StatusStore) {
        let StatusStore {
            builtin,
            content,
            aura_cooldown,
            exposed,
        } = self;
        let StatusStore {
            builtin: s_builtin,
            content: s_content,
            aura_cooldown: s_aura_cooldown,
            exposed: s_exposed,
        } = source;
        builtin.clone_live_from(s_builtin);
        content.clone_live_from(s_content);
        *aura_cooldown = *s_aura_cooldown;
        *exposed = *s_exposed;
    }
}

/// A deliberate shortcut: the store derefs to its built-in list, so every reader and writer of
/// the built-ins stays as it was. The other parts are reached by field.
impl std::ops::Deref for StatusStore {
    type Target = Builtins;
    fn deref(&self) -> &Builtins {
        &self.builtin
    }
}

impl std::ops::DerefMut for StatusStore {
    fn deref_mut(&mut self) -> &mut Builtins {
        &mut self.builtin
    }
}

const _: () = assert!(crate::limits::MAX_BUILTIN_SLOTS == StatusKind::COUNT);

#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct RuleState {
    pub cooldown_left: u32,
    /// Firings left; `UNLIMITED` if there is no limit.
    pub charges_left: u32,
    pub fired: bool,
}

/// The statuses of this version (ADR-SIM-4): the three a skill can apply, and bleed, poison and
/// burn, which only their runes apply. The IDs in the registry are the names of the
/// first three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatusKind {
    /// More damage dealt.
    AtkUp,
    /// More damage taken.
    Vulnerable,
    /// Slower movement.
    Slow,
    /// Damage over time, in stacks.
    Bleed,
    /// Damage over time, in stacks, of its own beside bleed's.
    Poison,
    /// Damage over time, in stacks, of its own beside bleed's.
    Burn,
    /// The enemy stops what it was doing for its ticks. Not a skill's status.
    Stun,
    /// Damage over time, in stacks, of its own beside bleed's: what a repeat of a style with the
    /// `repeat_bleed` kind puts on a foe, with the kind's own damage, duration and cap. No rune
    /// applies it and no skill can; its ticks are `Shot.dot` hits, which neither crit nor echo.
    RepeatBleed,
}

/// The IDs of `StatusKind::ALL`, in that order, which is the order of the discriminants
/// (`every_status_kind_is_listed`). Constants, never hashed.
static STATUS_IDS: LazyLock<[ContentId; StatusKind::COUNT]> =
    LazyLock::new(|| StatusKind::ALL.map(|k| ContentId::from(k.name())));

impl StatusKind {
    /// The statuses a skill can apply: the damage-over-time ones are not among them.
    pub const FROM_SKILLS: [StatusKind; 3] =
        [StatusKind::AtkUp, StatusKind::Vulnerable, StatusKind::Slow];

    /// The status a skill can apply whose registry ID is `name`.
    pub fn from_name(name: &str) -> Option<StatusKind> {
        StatusKind::FROM_SKILLS
            .into_iter()
            .find(|k| k.name() == name)
    }

    /// Every kind. `COUNT` sizes the lists of statuses; a kind added without a place here fails
    /// the test `every_status_kind_is_listed`.
    pub const ALL: [StatusKind; 8] = [
        StatusKind::AtkUp,
        StatusKind::Vulnerable,
        StatusKind::Slow,
        StatusKind::Bleed,
        StatusKind::Poison,
        StatusKind::Burn,
        StatusKind::Stun,
        StatusKind::RepeatBleed,
    ];
    pub const COUNT: usize = StatusKind::ALL.len();

    /// The status as a content ID, a refcount bump of the shared table: an event or a snapshot
    /// that names a status allocates nothing.
    pub fn id(self) -> ContentId {
        STATUS_IDS[self as usize].clone()
    }

    pub fn name(self) -> &'static str {
        match self {
            StatusKind::AtkUp => "atk_up",
            StatusKind::Vulnerable => "vulnerable",
            StatusKind::Slow => "slow",
            StatusKind::Bleed => "bleed",
            StatusKind::Poison => "poison",
            StatusKind::Burn => "burn",
            StatusKind::Stun => "stun",
            StatusKind::RepeatBleed => "repeat_bleed",
        }
    }
}

/// One status on one entity. Applying it again refreshes the duration and adds a stack.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct StatusState {
    pub kind: StatusKind,
    /// Who applied it last.
    pub source: EntityId,
    pub remaining: u32,
    /// The ticks of the application that set `remaining`, for the snapshot: a
    /// refresh with a longer duration sets it, a shorter one leaves both alone.
    pub total: u32,
    pub stacks: u16,
    /// Percent per stack.
    pub value_pct: u16,
    /// A damage-over-time status's own state; `None` for every other status.
    pub dot: Option<DotState>,
}

/// The filler of the unused places of a list of statuses; never read.
impl Default for StatusState {
    fn default() -> Self {
        StatusState {
            kind: StatusKind::AtkUp,
            source: EntityId(0),
            remaining: 0,
            total: 0,
            stacks: 0,
            value_pct: 0,
            dot: None,
        }
    }
}

/// The filler of the unused places of the content list; never read.
impl Default for ContentStatus {
    fn default() -> Self {
        ContentStatus {
            row: 0,
            stacks: 0,
            variant: 0,
            source: EntityId(0),
            ticks_left: 0,
            total: 0,
            value_pct: 0,
            next_pulse: 0,
            power: 0,
        }
    }
}

/// What a damage-over-time status deals and when: its damage a stack
/// and its type, from the content that applied it; the atk-up and type bonus of its source,
/// fixed when it was last applied, as an attack's are when it starts; its interval,
/// and the ticks to its next tick, at least 1.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) struct DotState {
    pub damage: u32,
    pub damage_type: Option<DamageType>,
    pub atk_up_pct: u32,
    pub type_bonus_pct: u32,
    pub interval: u32,
    pub next_in: u32,
}

#[cfg(test)]
mod store_tests {
    use super::*;

    fn status(kind: StatusKind) -> StatusState {
        StatusState {
            kind,
            remaining: 5,
            total: 5,
            stacks: 1,
            ..StatusState::default()
        }
    }

    #[test]
    fn a_store_copy_moves_the_live_statuses_only() {
        let mut dst = StatusStore::default();
        for kind in [
            StatusKind::Bleed,
            StatusKind::Poison,
            StatusKind::Burn,
            StatusKind::Stun,
            StatusKind::AtkUp,
        ] {
            dst.builtin.push(status(kind));
        }
        dst.builtin.clear();
        let mut src = StatusStore::default();
        src.builtin.push(status(StatusKind::Slow));
        src.builtin.push(status(StatusKind::Stun));
        dst.clone_from(&src);
        assert!(dst.iter().eq(src.iter()));
        // The places past the live ones were not written.
        let dead = dst.builtin.dead_slots();
        assert_eq!(
            dead[..3].iter().map(|d| d.kind).collect::<Vec<_>>(),
            [StatusKind::Burn, StatusKind::Stun, StatusKind::AtkUp,]
        );
    }

    fn content(row: u8, power: u32) -> ContentStatus {
        ContentStatus {
            row,
            stacks: 2,
            ticks_left: 30,
            total: 60,
            power,
            ..ContentStatus::default()
        }
    }

    #[test]
    fn a_store_copy_moves_the_content_and_the_cooldowns_too() {
        let mut dst = StatusStore::default();
        for row in [8, 9, 10, 11] {
            dst.content.push(content(row, 7));
        }
        dst.content.clear();
        dst.aura_cooldown = [[9; AURA_SOURCES]; crate::id::MAX_PLAYERS as usize];
        let mut src = StatusStore::default();
        src.content.push(content(12, 100));
        src.content.push(content(13, 200));
        src.aura_cooldown = [[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]];
        dst.clone_from(&src);
        assert!(dst.content.iter().eq(src.content.iter()));
        assert_eq!(dst.aura_cooldown, src.aura_cooldown);
        // The content places past the live ones were not written.
        assert_eq!(
            dst.content.dead_slots()[..2]
                .iter()
                .map(|c| c.row)
                .collect::<Vec<_>>(),
            [10, 11]
        );
    }
}
