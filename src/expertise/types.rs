//! The expertise file's data model: the serde and schema types of the file format.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::style::step_ref;
use super::{
    MAX_BEAT_PERIOD, MAX_CHARGE_SOONER_PCT, MAX_COUNTED_PRESSES, MAX_CULL_PCT,
    MAX_CULL_VULNERABLE_TICKS, MAX_HOLD_MOVE_PCT, MAX_ORB_BREAK_PCT, MAX_PROC_PCT, MAX_RAM_CAP,
    MAX_REPEAT_AFTER_TICKS, MAX_REPEAT_BLEED_STACKS, MAX_RUNE_SURGE_STEPS, MAX_SMASH_REPEATS,
    MAX_SPIRIT_BLEED_STACKS, MAX_VULNERABLE_AFTER_TICKS, REPEAT_BLEED_INTERVAL_TICKS,
};
use crate::attack::AttackRef;
use crate::event::Press;
use crate::fixed::Fx;
use crate::id::ContentId;
use crate::limits::{
    MAX_COUNTER_WINDOW_TICKS, MAX_ENCORE_TICKS, MAX_GAUGE_DAMAGE_PCT, MAX_LINGER_TICKS, MAX_PCT,
    MAX_SPIRIT_DECAY_TICKS, MAX_SPIRIT_LEVEL, MAX_TEMPO_STACKS, MAX_TRIGGER_TICKS,
    MAX_WEAPON_GAUGE,
};
use crate::rewards::{MAX_AMOUNT, MAX_BURST_RADIUS_PX, MAX_HP_AMOUNT, MAX_RANGE_PCT};
use crate::run_stats::{MAX_ATTACK_SPEED_PCT, MAX_STEP, StatEffect};
use crate::validate::limits::{MAX_COMBO_DEPTH, MAX_DAMAGE};
use crate::weapon::{Branches, Charge, Hold, RepeatAnchorKind, SmashEffect};

/// One stat of a weapon base set or a style set (the equipment build): its value at weapon level
/// 1 to 10.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetStat {
    /// One of `attack_pct`, `attack_speed_pct`, `evade_pct`, `skill_cooldown_pct`, `range_pct`
    /// and `max_hp`, once per set.
    pub effect: StatEffect,
    /// Exactly `TABLE_LEVELS` entries, Lv1 to Lv10, never falling. Tenths of a percent, except
    /// `max_hp`: hit points in the stored scale of every other `max_hp` amount.
    pub by_level: Vec<u32>,
}

/// The largest entry of a set stat of `effect`, if a set may hold the effect: a tenths effect
/// up to `MAX_STEP * 10` (100 percent), `max_hp` up to `MAX_HP_AMOUNT`.
pub(super) fn set_stat_most(effect: StatEffect) -> Option<u32> {
    match effect {
        StatEffect::AttackPct
        | StatEffect::AttackSpeedPct
        | StatEffect::EvadePct
        | StatEffect::SkillCooldownPct
        | StatEffect::RangePct => Some(MAX_STEP * 10),
        StatEffect::MaxHp => Some(MAX_HP_AMOUNT),
        _ => None,
    }
}

/// What taking an option or a style does: one of the run stats' effect kinds, under the same
/// names, or a wider combo.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ExpertiseEffect {
    /// No stat: a level that grants only mechanic `kinds`. Its `amount` is absent or 0 and its
    /// `kinds` are not empty; a rule of `sim_version` 2.
    None,
    MaxHp,
    AttackPct,
    AttackSpeedPct,
    EvadePct,
    SpeedPct,
    XpPct,
    /// Every combo step's hit box `amount` percent larger, as the range reward widens it,
    /// at most `MAX_RANGE_PCT`.
    RangePct,
}

impl ExpertiseEffect {
    /// The run stats' effect kind it adds to, if it is one.
    pub fn stat(self) -> Option<StatEffect> {
        Some(match self {
            ExpertiseEffect::MaxHp => StatEffect::MaxHp,
            ExpertiseEffect::AttackPct => StatEffect::AttackPct,
            ExpertiseEffect::AttackSpeedPct => StatEffect::AttackSpeedPct,
            ExpertiseEffect::EvadePct => StatEffect::EvadePct,
            ExpertiseEffect::SpeedPct => StatEffect::SpeedPct,
            ExpertiseEffect::XpPct => StatEffect::XpPct,
            ExpertiseEffect::None | ExpertiseEffect::RangePct => return None,
        })
    }

    /// The largest amount of this kind.
    pub fn max_amount(self) -> u32 {
        match self {
            ExpertiseEffect::None => 0,
            ExpertiseEffect::RangePct => MAX_RANGE_PCT,
            ExpertiseEffect::MaxHp => MAX_HP_AMOUNT,
            _ => MAX_AMOUNT,
        }
    }
}

/// The step or steps a kind names: the presses from the root of the combo tree (`[main, main]`
/// is AA), or a group, `normals` or `smashes`, that stands for each member of the group the
/// weapon's base tree has (ADR-SIM-9 points 3 and 4). A path is one step; the groups are closed
/// lists fixed by the tree's depth, so a check that needs no weapon can tell two names overlap.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum StepRef {
    /// One step: 1 to `MAX_COMBO_DEPTH` presses from the root.
    Path(Vec<Press>),
    /// A named group of steps.
    Group(StepGroup),
}

/// A closed name for the steps of the base tree a kind reaches together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepGroup {
    /// The A-only steps: A, AA, AAA, AAAA and AAAAA (1 to `MAX_COMBO_DEPTH - 1` A presses; the
    /// dash branch is in neither group).
    Normals,
    /// B after 0 to `MAX_COMBO_DEPTH - 1` A presses: B, AB, AAB, AAAB, AAAAB and AAAAAB.
    Smashes,
}

// The `Debug` text of a path is the list's own, as it was before a step could be a group: the
// observables digests read `Debug` text.
impl std::fmt::Debug for StepRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Path(p) => p.fmt(f),
            Self::Group(g) => g.fmt(f),
        }
    }
}

impl StepGroup {
    /// The group's steps, shortest first, whatever the weapon's tree holds.
    pub fn members(self) -> Vec<Vec<Press>> {
        let deep = MAX_COMBO_DEPTH as usize;
        match self {
            Self::Normals => (1..deep).map(|n| vec![Press::Main; n]).collect(),
            Self::Smashes => (0..deep)
                .map(|n| {
                    let mut path = vec![Press::Main; n];
                    path.push(Press::Smash);
                    path
                })
                .collect(),
        }
    }
}

impl StepRef {
    /// The one step a path names; `None` for a group.
    pub fn as_path(&self) -> Option<&[Press]> {
        match self {
            Self::Path(p) => Some(p),
            Self::Group(_) => None,
        }
    }

    /// Every step the reference names, whether or not a tree has it: a path is itself.
    pub fn members(&self) -> Vec<Vec<Press>> {
        match self {
            Self::Path(p) => vec![p.clone()],
            Self::Group(g) => g.members(),
        }
    }

    /// Whether the reference names the combo step reached by `path` (one bit a press from bit 0,
    /// 1 for a smash) at `depth` presses, with no allocation: a path equal to the presses, a group
    /// holding them. A step of the dash branch (`dash`) is named by nothing, depth 0 neither.
    pub(crate) fn names(&self, path: u32, depth: u8, dash: bool) -> bool {
        if dash || depth == 0 || u32::from(depth) > MAX_COMBO_DEPTH {
            return false;
        }
        let low = path & ((1u32 << depth) - 1);
        match self {
            Self::Path(p) => {
                p.len() == usize::from(depth)
                    && p.iter()
                        .enumerate()
                        .all(|(i, press)| (low >> i & 1 == 1) == matches!(press, Press::Smash))
            }
            Self::Group(StepGroup::Normals) => low == 0 && u32::from(depth) < MAX_COMBO_DEPTH,
            Self::Group(StepGroup::Smashes) => low == 1u32 << (depth - 1),
        }
    }

    /// The members the combo tree `branches` has, in `members` order.
    pub(crate) fn members_in(&self, branches: &Branches) -> Vec<Vec<Press>> {
        let mut members = self.members();
        members.retain(|m| step_ref(branches, m).is_some());
        members
    }
}

/// A grant on a step of the base tree: a charge or a hold, never both (ADR-SIM-9 point 3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StepGrant {
    /// The step charges while its button stays held as it starts.
    Charge(Charge),
    /// The step holds past its last active phase.
    Hold(Hold),
}

/// A mechanic a style level grants: a closed list built into `core`, its numbers in JSON
/// (ADR-SIM-9 point 3, ADR-CONT-1). Every kind is bounded and validated alone and against the
/// weapon's base tree. Only the kinds that are listed exist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StyleKind {
    /// The step reached by `step` (the presses from the root of the combo tree, 1 to
    /// `MAX_COMBO_DEPTH` long: `[main, main, main]` is AAA, `[smash]` is B from neutral; a group
    /// names each member the tree has) gets `grant`. A grant sets the step's charge (clearing its
    /// hold) or its hold (clearing its charge), so a step never ends with both; two grants on one
    /// step inside one style are refused.
    ReplaceStep { step: StepRef, grant: StepGrant },
    /// The weapon's smash effect (every smash, the dash branch's too) is `effect` in place of the
    /// base's (ADR-SIM-9 point 4). One per style path: a second is refused.
    SmashEffect { effect: SmashEffect },
    /// The step reached by `step` (a group: each member the tree has, counted one by one) repeats:
    /// `after_ticks` after its last `active` phase ends, `repeat_pct` percent of its damage lands
    /// again on `anchor`, firing ready on-hit runes at `proc_pct` (absent: every ready rune, no
    /// draw). Not on a held step; at most `MAX_STEP_REPEATS` per step over one style's path.
    Repeat {
        step: StepRef,
        after_ticks: u32,
        repeat_pct: u32,
        anchor: RepeatAnchorKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proc_pct: Option<u32>,
        /// The repeat fires only when the swing that queued it ends carrying at least this many
        /// (absent: always): 1 to `MAX_DRAGGED`, and at most the style's drag `cap`; the style must
        /// name a `drag` at or before the level (earlier in the path, or earlier in the same level's
        /// kinds). Dormant until its rule ships.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(range(min = 1, max = u32::from(crate::limits::MAX_DRAGGED)))]
        min_carried: Option<u32>,
    },
    /// From the level that names it on, every repeat the style queues breaks each breakable enemy
    /// orb within `radius_px` of what it strikes (round the place for a `place` anchor) with
    /// `chance_pct` percent, one draw per orb, as the main character's own hit box breaks one: no
    /// burst, the `OrbBroken` event (ADR-SIM-9 points 2 to 7). `chance_pct` 1 to
    /// `MAX_ORB_BREAK_PCT` (100 still draws), `radius_px` 1 to `MAX_BURST_RADIUS_PX`. One per
    /// style path; the pack check refuses it where the style names no `repeat` at or before its
    /// level. Read at the deal from the owner's grant (`World::repeat_break_of`); no step changes.
    RepeatBreaksOrbs {
        #[schemars(range(min = 1, max = MAX_ORB_BREAK_PCT))]
        chance_pct: u32,
        #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
        radius_px: u32,
    },
    /// From the level that names it on, every delayed repeat of the style puts `stacks` stacks of
    /// the repeat bleed (`StatusKind::RepeatBleed`, a damage-over-time status of its own) on each
    /// foe it hits and leaves standing: `damage` a stack tick, every `REPEAT_BLEED_INTERVAL_TICKS`,
    /// for `duration_ticks` after the last application, up to `max_stacks`. The numbers are the
    /// kind's own, fixed when the repeat is queued (`Repeat.bleed`). `stacks` 1 to
    /// `MAX_REPEAT_BLEED_STACKS`, `duration_ticks` `REPEAT_BLEED_INTERVAL_TICKS` to
    /// `MAX_DOT_DURATION_TICKS`, `damage` 1 to `MAX_DAMAGE`, `max_stacks` `stacks` to
    /// `MAX_DOT_STACKS`. One per style path; the pack check refuses it where the style names no
    /// `repeat` at or before its level. It changes no step: the weapon copy stamps it on each
    /// repeat (`weapon_with_style`). `sim_version` 2 only.
    RepeatBleed {
        #[schemars(range(min = 1, max = MAX_REPEAT_BLEED_STACKS))]
        stacks: u32,
        #[schemars(range(min = REPEAT_BLEED_INTERVAL_TICKS, max = crate::runes::MAX_DOT_DURATION_TICKS))]
        duration_ticks: u32,
        #[schemars(range(min = 1, max = MAX_DAMAGE))]
        damage: u32,
        #[schemars(range(min = 1, max = crate::runes::MAX_DOT_STACKS))]
        max_stacks: u32,
    },
    /// Each hit of the step reached by `step` fires a ready on-hit rune only when a draw falls
    /// under `proc_pct` (0 to `MAX_PROC_PCT`); one per step per style, a group counting each of its
    /// members.
    ProcFactor { step: StepRef, proc_pct: u32 },
    /// The charge of the step reached by `step` reaches each of its levels `pct` percent sooner
    /// (1 to `MAX_CHARGE_SOONER_PCT`): each level's `at_ticks` becomes `at_ticks * (100 - pct) /
    /// 100`, floored, at least 1. The perfect windows, the longest hold, the movement and the
    /// attacks stay. It comes after the grant that gives the step its charge in the style's path
    /// (the pack check refuses a step with no charge there), and a step takes it once per style
    /// path. It is applied when the world builds the style's weapon (`weapon_with_style`): no
    /// state, no hash field. `sim_version` 2 only.
    ChargeSooner {
        step: StepRef,
        #[schemars(range(min = 1, max = MAX_CHARGE_SOONER_PCT))]
        pct: u32,
    },
    /// The style's weapon gauge: it fills from the player's normal (A) steps that hit and from the
    /// hit points lost, and a B press with it full plays the full-gauge attack and empties it
    /// (ADR-SIM-9 points 3 and 7). One per style path: a second is refused.
    Gauge(Gauge),
    /// The style's spirit level, 0 to `levels.len()`: a full-gauge smash raises it by one, every
    /// smash restarts a countdown of `decay_ticks`, and the level drops by one when it runs out;
    /// each level carries its own effects (ADR-SIM-9 points 2 to 7). The style also names a gauge
    /// whose spend is `full_smash`. One per level; a path may name it at several levels, the
    /// numbers stacking in path order: a later level's `decay_ticks` replaces the earlier one,
    /// each of its `levels` entries lays over the same level's effects (a longer table extends
    /// the earlier one) and an effect it does not list stays.
    Spirit(Spirit),
    /// The style's counter bonus: a near miss of the player's evade opens a window of
    /// `window_ticks`, and the first dash-branch step started inside it takes the bonus's
    /// effects (ADR-SIM-9 points 2 to 7). Dormant without the run's perfect evade. One per
    /// level; a path may name it at several levels, the numbers stacking in path order: a later
    /// level's `window_ticks` replaces the earlier one and each effect it lists replaces the
    /// same effect; one it does not list stays.
    CounterBonus(CounterBonus),
    /// The style's combo tempo: each swing of a combo step that hits adds a stack, up to
    /// `max_stacks`, and each stack makes every attack the player's combo starts afterwards faster;
    /// the stacks end when the combo resets, when a smash is pressed (unless the stacks are full
    /// and the kind keeps them) and when the player is hit or downed (ADR-SIM-9 points 2 to 7).
    /// One per level; a path may name it at several levels, the numbers stacking in path order:
    /// a later level's `max_stacks` (never lower) replaces the earlier one, its `speed_pct`
    /// replaces the earlier speed, the flag effects are on once any level names them, and the
    /// folded `max_stacks` times `speed_pct` stays within the attack speed ceiling.
    ComboTempoPct(ComboTempo),
    /// The style's giant trigger: the full-gauge smash starts a state of `ticks` (a second one
    /// restarts the count) whose effects apply while it runs; being downed or picking another
    /// style ends it (ADR-SIM-9 points 2 to 7). The style also names a gauge whose spend is
    /// `full_smash`. One per level; a path may name it at several levels, the numbers stacking in
    /// path order: a later level's `ticks` replaces the earlier one and each effect it lists
    /// replaces the same effect; one it does not list stays.
    GiantTrigger(GiantTrigger),
    /// The style's breaker: a closed list of effects on the stagger fills, the length of the
    /// stagger they start, the poise damage and the boss part damage of the player's hits, and a
    /// burst round a target the player staggers (ADR-SIM-9 points 2 to 7). One per level; a path may name it at several levels,
    /// the effects stacking in path order and a later level's same effect replacing the
    /// earlier one.
    Breaker(Breaker),
    /// From the level that names it on, every repeat the style queues, those a later level
    /// grants included, reaches `pct` percent further (1 to `MAX_RANGE_PCT`): the percent is added
    /// to the run's own range, held to `MAX_RANGE_PCT`, and only a `place` repeat is widened by
    /// it. One per style path; the pack check refuses it where the style names no `repeat`, or no
    /// `place` repeat, at or before its level. `sim_version` 2 only.
    RepeatRangePct {
        #[schemars(range(min = 1, max = MAX_RANGE_PCT))]
        pct: u32,
    },
    /// Every repeat the style has granted at or before the level that names it fires ready
    /// on-hit runes at `proc_pct` percent (0 to `MAX_PROC_PCT`), a draw each, in place of the
    /// factor the repeat names; a repeat a later level grants keeps its own. One per style path;
    /// the pack check refuses it where the style names no `repeat` at or before its level.
    /// `sim_version` 2 only.
    RepeatProcPct {
        #[schemars(range(min = 0, max = MAX_PROC_PCT))]
        proc_pct: u32,
    },
    /// The style's repeats add to the weapon's size stack, whose size, cap and ticks are the base
    /// tree's own fields. One per style path; the pack check refuses it where the style names no
    /// `repeat` at or before its level and where the base tree has no size-stack field.
    /// `sim_version` 2 only. A repeat that hits a foe in the outer half of its throw's reach adds
    /// one stack, at most one a throw; a `place` repeat only (a hit list stores no origin).
    RepeatSizeStack {},
    /// The style's encore: when the step reached by `step` ends its last active phase having set
    /// the crowd sweep, or having hit the boss while it was staggered, a window of `ticks` opens;
    /// the next combo started in it begins as though `skip_presses` A presses had been taken, and
    /// while it runs the player's steps start `speed_pct` faster (inside the attack-speed
    /// ceiling) and their smashes count `wave_presses` more presses (ADR-SIM-9 points 3 and 4).
    /// One per level; a path may name it at several levels, a later level restating the required
    /// fields. The pack check refuses it where the rules name no `sweep_min_enemies`.
    /// `sim_version` 2 only.
    Encore(Encore),
    /// The style's knockdown steps: the hits of a listed step knock a regular enemy down for the
    /// rules' `down_ticks`, as a hard control, whatever the base smash is; an elite, the boss or a
    /// part that resists takes the rules' knockdown stagger value once per landed hit instead. One
    /// per level; a path may name it at several levels, a later level's list adding steps. The
    /// pack check refuses it where the rules name no `down_ticks`.
    KnockdownSteps(KnockdownSteps),
    /// The style's down bonus: `pct` percent more damage to a foe that is down (1 to `MAX_PCT`).
    /// It replaces the rules' `down_bonus_pct` (up or down) for that player's smash hits on a
    /// downed enemy. One per style path; the pack check refuses it where the rules name no
    /// `down_ticks`.
    DownBonusPct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// The style's smash damage: `pct` percent of the per-hit damage a combo smash swing of that
    /// player states (1 to `MAX_PCT`; 100 changes nothing, above 100 raises), taken as the swing
    /// starts, before the press bonus. One per style path; `sim_version` 2 only; no pack
    /// prerequisite.
    SmashDamagePct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// The style's area bonus on its lingering areas: each field changes every lingering area the
    /// player opens, once, as it opens (a later pick changes nothing inside an open area): the
    /// ticks percent longer (rounded up, held to `MAX_LINGER_TICKS`), the reach percent wider
    /// (rounded toward zero, held to the widest shape) and the chance it fires a ready on-hit
    /// rune, which replaces the area's own. A later level replaces a field it names. One per
    /// level; at least one field is named. The pack check refuses it where the weapon names no
    /// lingering area and where a number would take one past its cap.
    AreaBonus(AreaBonus),
    /// The style's cull: a hit of a player's own combo swing that a selector names (`steps`: the
    /// live combo step; `full_gauge`: the full-gauge attack) finishes a regular enemy whose hit
    /// points, read before the hit, are below the `threshold` share of its maximum, as a normal
    /// kill credited to that player (an elite, the boss and its parts are never culled). A path
    /// may name it at every level: a later level's `threshold` or selector replaces the earlier
    /// one, an effect it lists replaces the same effect, one it does not list stays, and the flags
    /// stay on once any level names them. One per level. `sim_version` 2 only.
    Cull(Cull),
    /// From the level that names it on, every repeat the style queues deals `poise_damage` poise
    /// to the regular enemy or elite it leaves standing, through the one flinch (C02): the
    /// exception to "a repeat deals no poise damage". Flat, no breaker factor. `poise_damage` 1
    /// to `MAX_POISE_DAMAGE`. One per style path; the pack check refuses it where the style names
    /// no `repeat` at or before its level. Read at the deal from the owner's grant
    /// (`World::repeat_poise_of`); no step changes, no state. `sim_version` 2 only.
    RepeatPoise {
        #[schemars(range(min = 1, max = crate::validate::limits::MAX_POISE_DAMAGE))]
        poise_damage: u32,
    },
    /// A hit of the class `on` (narrowed by `steps`) puts `stacks` stacks of the statuses-table row
    /// `row`, a content row, on the enemy it lands on. At most `MAX_STATUS_APPLIES` per style path,
    /// one per (`row`, `on`) pair. Dormant until its rule ships. `sim_version` 2 only.
    StatusApply(StatusApply),
    /// The style changes how the content row `row` runs for the enemies it applied it to: each
    /// field it names replaces the same field of an earlier level, the flags stay on once named.
    /// At least one field besides `row`. Dormant until its rule ships. `sim_version` 2 only.
    StatusTune(StatusTune),
    /// The Recorder's beat: a tick pulse of `period_ticks`, an on-beat window and a snap, and a
    /// percent more damage on every hit of an on-beat step. Its numbers are restated at every
    /// level that names it (a level validates alone) and replace the earlier ones; its effects
    /// each replace the same effect of an earlier level. Dormant until its rule ships.
    /// `sim_version` 2 only.
    Beat(Beat),
    /// Every `every`th on-beat step is an accent: a wider, staggering hit, and with the `spin`
    /// effect a ring around the player. Needs a `beat` at or before its level. Dormant until
    /// its rule ships. `sim_version` 2 only.
    Accent(Accent),
    /// A smash path the style stores instead of releasing: up to `slots` stored finishers a lone
    /// B releases. Dormant until its rule ships. `sim_version` 2 only.
    StoredFinisher(StoredFinisher),
    /// The owner marks with normal hits at its own numbers: `cap` is the mark row's stack cap for
    /// its owner, and the effects say what a detonation does. May be named at any level of a path (a
    /// level only once); a later naming restates `cap`, never lower than the earlier level's, and an
    /// effect a level lists replaces the same effect of an earlier one. Dormant until its rule
    /// ships. `sim_version` 2 only.
    MarkCap(MarkCap),
    /// The mark row's death spread: `count` enemies within `radius` take the marks. Needs a
    /// `mark_cap` at or before its level. Dormant until its rule ships. `sim_version` 2 only.
    MarkSpread(MarkSpread),
    /// The weapon gauge's `segments` equal bars, each filled bar a burst round the player when the
    /// big button is pressed below full (the segments are derived, `gauge * segments / max`, no
    /// state). May be named at every level of a path (a level only once; it needs a `gauge` at or
    /// before its level); a later naming restates the numbers, `segments` staying the first
    /// naming's, and an effect a level lists replaces the same effect of an earlier one. Dormant
    /// until its rule ships. `sim_version` 2 only.
    SegmentBurst(SegmentBurst),
    /// The base tree's ride made longer and its ram stronger: `max_ticks_pct` percent more length,
    /// `ram_pct` percent more ram damage, the length bonus only for a ride started on the beat when
    /// `on_beat` (which needs a `beat` at or before its level). May be named at every level of a
    /// path (a level only once); a later naming's named percent replaces the earlier one, one it
    /// does not name stays, and `on_beat` stays on once named. Dormant until its rule ships.
    /// `sim_version` 2 only.
    Ride(RideBonus),
    /// The enemies the Bike's ride, evade attack or smash carries along: at most `cap` at once
    /// (1 to `MAX_DRAGGED`), by the listed `forms`, with the `effects` it adds. May be named at
    /// every level of a path (a level only once); `cap` never falls along the path, the forms are
    /// the first naming's as a set, an effect a later level lists replaces the same effect and one
    /// it does not list stays. Dormant until its rule ships. `sim_version` 2 only.
    Drag(Drag),
    /// The element the selected hits take: `source` is the Staff's cycle (the next element), the
    /// element the last smash took, or a fixed element; the hits are the `steps` (a path of presses
    /// or a group) or the full-gauge attack, exactly one of the two. May be named at every level
    /// of a path (a level only once); a later naming replaces the earlier wholesale. A `cycle` or
    /// `last_smash` source reads the base tree's `element_cycle`.
    /// Dormant until its rule ships. `sim_version` 2 only.
    ElementOf(ElementOf),
    /// The selected hits set off a reaction: the `steps` (a path of presses or a group) or the
    /// full-gauge attack, exactly one of the two, optionally only at spirit level `min_spirit` or
    /// above, or (with `steps`) only after `min_presses` presses. May be named at every level of a
    /// path (a level only once); a later naming replaces the earlier wholesale. Dormant until its
    /// rule ships. `sim_version` 2 only.
    ReactionForce(ReactionForce),
    /// The player's reactions deal `pct` percent more damage (30 is x1.3). 1 to `MAX_PCT`. May
    /// be named at every level of a path (a level only once); a later naming replaces the
    /// earlier. Dormant until its rule ships. `sim_version` 2 only.
    ReactionPct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// One source class's application cooldown is `pct` percent of what it would be (100 changes
    /// nothing, 50 halves it, above 100 lengthens it). 1 to `MAX_PCT`. May be named at every level
    /// of a path (a class once a level); a later naming of the same class replaces it, another
    /// class stays. Dormant until its rule ships. `sim_version` 2 only.
    AuraCooldownPct {
        class: AuraClass,
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A reaction's stagger on an elite or the boss is `pct` percent of what it would be (100
    /// changes nothing, 300 is triple). 1 to `MAX_PCT`. May be named at every level of a path (a
    /// level only once); a later naming replaces the earlier. Dormant until its rule ships.
    /// `sim_version` 2 only.
    ReactionStaggerPct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A reaction deals `damage` poise to a regular enemy, a short flinch. 1 to
    /// `MAX_POISE_DAMAGE`. May be named at every level of a path (a level only once); a later
    /// naming replaces the earlier. Dormant until its rule ships. `sim_version` 2 only.
    ReactionPoise {
        #[schemars(range(min = 1, max = crate::validate::limits::MAX_POISE_DAMAGE))]
        damage: u32,
    },
    /// The Staff's crescendo: each A press before the B makes the smash's burst wider, its
    /// element's aura longer, its stagger bigger and its hit stop heavier. The presses are counted
    /// from the combo path (held to `MAX_COUNTED_PRESSES`) and every number is per press. At
    /// least one of the four is named. May be named at every level of a path (a level only
    /// once); a later naming replaces the earlier wholesale. Dormant until its rule ships.
    /// `sim_version` 2 only.
    Crescendo(Crescendo),
    /// The listed smash steps leave a lingering area on the ground (the stars a smash leaves):
    /// at most `MAX_LINGERS_PER_OWNER` steps in all, a group counted by its members. May be named
    /// at every level of a path (a level only once); a later naming replaces the earlier
    /// wholesale. Dormant until its rule ships. `sim_version` 2 only.
    SmashLinger(SmashLinger),
}

/// A `crescendo`'s per-press numbers, each bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1). Every field is per A press: the rule counts the presses (held to
/// `MAX_COUNTED_PRESSES`) and holds each sum to the field's own cap. An unnamed field is 0 and
/// absent from the JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Crescendo {
    /// Percent wider the burst grows per press: 0 to `MAX_RANGE_PCT`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(max = MAX_RANGE_PCT))]
    pub burst_pct: u32,
    /// Percent more aura time per press: 0 to `MAX_PCT`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(max = MAX_PCT))]
    pub aura_pct: u32,
    /// Percent more stagger per press: 0 to `MAX_PCT`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(max = MAX_PCT))]
    pub stagger_pct: u32,
    /// Ticks of hit stop per press: 0 to `MAX_HIT_STOP_TICKS`. Presentation only: no simulation
    /// outcome reads it, the view surfaces it for the frontend.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(max = super::MAX_HIT_STOP_TICKS))]
    pub hit_stop_ticks: u32,
}

/// A `smash_linger`'s steps and numbers, each bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SmashLinger {
    /// The smash steps that leave an area: at most `MAX_LINGERS_PER_OWNER` steps in all, a group
    /// counted by its members; each a smash step, none listed twice.
    pub steps: Vec<StepRef>,
    /// How many ticks an area lasts: 1 to `MAX_LINGER_TICKS`.
    #[schemars(range(min = 1, max = MAX_LINGER_TICKS))]
    pub ticks: u32,
    /// Ticks between pulses: 1 to `ticks`.
    #[schemars(range(min = 1, max = MAX_LINGER_TICKS))]
    pub rate_ticks: u32,
    /// Percent of the swing's damage one pulse deals: 1 to `MAX_PCT`.
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub damage_pct: u32,
}

/// A `reaction_force`'s selector and conditions, each bounded by the validator and clamped again
/// when the world is built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReactionForce {
    /// The combo steps whose hits set off a reaction (a path of 1 to `MAX_COMBO_DEPTH` presses or
    /// a group). Exactly one of `steps` and `full_gauge`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<StepRef>,
    /// Whether the full-gauge attack's hits set one off; the key is absent when false. Needs a
    /// gauge.
    #[serde(default, skip_serializing_if = "is_false")]
    pub full_gauge: bool,
    /// Only while the spirit is at this level or above: 1 to `MAX_SPIRIT_LEVEL`. Needs a spirit at
    /// or before the level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_SPIRIT_LEVEL))]
    pub min_spirit: Option<u32>,
    /// Only after this many presses of the combo, the presses a path of `MAX_COMBO_DEPTH` holds
    /// before its last: 1 to `MAX_COMBO_DEPTH` minus 1. Needs `steps`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = crate::validate::limits::MAX_COMBO_DEPTH - 1))]
    pub min_presses: Option<u32>,
}

/// The source classes the aura's application cooldown is kept for: a closed list built into
/// `core`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AuraClass {
    /// The combo's normal steps.
    Normals,
    /// The combo's smash steps.
    Smashes,
    /// The runes.
    Rune,
    /// The lingering areas.
    Area,
}

impl AuraClass {
    /// Every class, in the order the grants index them.
    pub const ALL: [AuraClass; 4] = [Self::Normals, Self::Smashes, Self::Rune, Self::Area];

    /// The class's place in `ALL`.
    pub const fn index(self) -> usize {
        match self {
            Self::Normals => 0,
            Self::Smashes => 1,
            Self::Rune => 2,
            Self::Area => 3,
        }
    }
}

/// An `element_of`'s source and selector, each bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ElementOf {
    /// Where the element comes from.
    pub source: ElementSource,
    /// The combo steps whose hits take it (a path of 1 to `MAX_COMBO_DEPTH` presses or a group).
    /// Exactly one of `steps` and `full_gauge`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<StepRef>,
    /// Whether the full-gauge attack's hits take it; the key is absent when false. Needs a gauge.
    #[serde(default, skip_serializing_if = "is_false")]
    pub full_gauge: bool,
}

/// Where an `element_of` reads its element: a closed list built into `core`. A fixed element is
/// an element, not an attack type (the validator).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ElementSource {
    /// The element the Staff's cycle stands at.
    Cycle,
    /// The element the last smash took.
    LastSmash,
    /// This element, fixed.
    Fixed(crate::attack::DamageType),
}

/// The drag's numbers, each bounded by the validator and clamped again when the world is built
/// (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Drag {
    /// The most enemies carried at once: 1 to `MAX_DRAGGED`.
    #[schemars(range(min = 1, max = u32::from(crate::limits::MAX_DRAGGED)))]
    pub cap: u32,
    /// What carries: 1 to `MAX_DRAG_FORMS` entries, each once.
    pub forms: Vec<DragForm>,
    /// What the drag adds, each variant at most once; 0 to `MAX_DRAG_EFFECTS` entries.
    pub effects: Vec<DragEffect>,
}

/// The ways the Bike carries enemies: a closed list built into `core`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DragForm {
    /// The ride itself.
    Ride,
    /// The attack the evade starts.
    EvadeAttack,
    /// A smash.
    Smash,
}

/// What a drag adds: a closed list built into `core`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DragEffect {
    /// What the drag carries is dropped down when it ends (the length is the rules' `down_ticks`,
    /// so the effect has no number).
    DropDown {},
}

impl DragEffect {
    pub(super) fn name(&self) -> usize {
        match self {
            DragEffect::DropDown {} => 0,
        }
    }
}

impl DragForm {
    pub(super) fn name(self) -> usize {
        match self {
            DragForm::Ride => 0,
            DragForm::EvadeAttack => 1,
            DragForm::Smash => 2,
        }
    }
}

/// The ride bonus's numbers, each bounded by the validator and clamped again when the world is
/// built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RideBonus {
    /// The percent more length (0: not named): 0 to `MAX_PCT`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(min = 0, max = MAX_PCT))]
    pub max_ticks_pct: u32,
    /// The percent more ram damage (0: not named): 0 to `MAX_PCT`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(min = 0, max = MAX_PCT))]
    pub ram_pct: u32,
    /// The length bonus counts only for a ride started on the beat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_beat: bool,
}

/// The mark cap's numbers, every one bounded by the validator and clamped again when the world
/// is built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkCap {
    /// The mark row's stack cap for its owner: 1 to `MAX_ROW_STACK_CAP`.
    #[schemars(range(min = 1, max = u32::from(crate::statuses::MAX_ROW_STACK_CAP)))]
    pub cap: u32,
    /// What a detonation adds, each variant at most once; 0 to `MAX_MARK_EFFECTS` entries.
    pub effects: Vec<MarkEffect>,
}

/// What a mark cap adds: a closed list built into `core`, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum MarkEffect {
    /// A repeat of the burst, `delay_ticks` later at `pct` percent.
    Doom {
        #[schemars(range(min = 1, max = MAX_REPEAT_AFTER_TICKS))]
        delay_ticks: u32,
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A detonation on an enemy carrying the content row `row` deals `pct` percent more.
    VsStatus {
        row: crate::id::ContentId,
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A detonation that kills puts `stacks` marks on every enemy within `radius`.
    KillMarks {
        #[schemars(range(min = 1, max = crate::statuses::MAX_STATUS_RADIUS_PX))]
        radius: u32,
        #[schemars(range(min = 1, max = u32::from(crate::statuses::MAX_ROW_STACK_CAP)))]
        stacks: u32,
    },
}

impl MarkEffect {
    pub(super) fn name(&self) -> usize {
        match self {
            MarkEffect::Doom { .. } => 0,
            MarkEffect::VsStatus { .. } => 1,
            MarkEffect::KillMarks { .. } => 2,
        }
    }
}

/// The segment burst's numbers, every one bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SegmentBurst {
    /// The bar's equal segments: 2 to `MAX_GAUGE_SEGMENTS` (with one the bar is empty or full).
    #[schemars(range(min = 2, max = u32::from(super::MAX_GAUGE_SEGMENTS)))]
    pub segments: u32,
    /// The reach of one burst: 1 to `MAX_BURST_RADIUS_PX`.
    #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
    pub radius_px: u32,
    /// The damage of one burst, a percent of the hit's: 1 to `MAX_PCT`.
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub damage_pct: u32,
    pub damage_type: crate::attack::DamageType,
    /// What the segments add, each variant at most once; 0 to `MAX_SEGMENT_EFFECTS` entries.
    pub effects: Vec<SegmentEffect>,
}

/// What a segment burst adds: a closed list built into `core`, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SegmentEffect {
    /// A crowd sweep refunds `segments` segments: 1 to `MAX_GAUGE_SEGMENTS`, and at most the
    /// kind's own `segments`.
    SweepRefund {
        #[schemars(range(min = 1, max = u32::from(super::MAX_GAUGE_SEGMENTS)))]
        segments: u32,
    },
    /// The full-gauge attack also bursts round the player: `radius_px` 1 to `MAX_BURST_RADIUS_PX`,
    /// `damage_pct` 1 to `MAX_PCT`, in the kind's own damage type.
    FullBurst {
        #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
        radius_px: u32,
        #[schemars(range(min = 1, max = MAX_PCT))]
        damage_pct: u32,
    },
}

impl SegmentEffect {
    pub(super) fn name(&self) -> usize {
        match self {
            SegmentEffect::SweepRefund { .. } => 0,
            SegmentEffect::FullBurst { .. } => 1,
        }
    }
}

/// The mark spread's numbers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkSpread {
    /// The enemies a dying marked enemy passes its marks to: 1 to `MAX_SPREAD_COUNT`.
    #[schemars(range(min = 1, max = u32::from(crate::statuses::MAX_SPREAD_COUNT)))]
    pub count: u32,
    /// How far from it: 1 to `MAX_STATUS_RADIUS_PX`.
    #[schemars(range(min = 1, max = crate::statuses::MAX_STATUS_RADIUS_PX))]
    pub radius: u32,
}

/// The beat's numbers, every one bounded by the validator and clamped again when the world is
/// built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Beat {
    /// Ticks between two beats: 3 to `MAX_BEAT_PERIOD`.
    #[schemars(range(min = 3, max = MAX_BEAT_PERIOD))]
    pub period_ticks: u32,
    /// Ticks either side of a beat that count as on the beat: 1 to `MAX_BEAT_PERIOD`, below half
    /// the period.
    #[schemars(range(min = 1, max = MAX_BEAT_PERIOD))]
    pub window_ticks: u32,
    /// Ticks either side of a beat a press is pulled onto it (0: no snap): 0 to
    /// `MAX_BEAT_PERIOD`, below half the period.
    #[schemars(range(min = 0, max = MAX_BEAT_PERIOD))]
    pub snap_ticks: u32,
    /// The percent more damage on every hit of an on-beat step: 1 to `MAX_PCT`.
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub on_beat_pct: u32,
    /// What the beat adds, each variant at most once; 0 to `MAX_BEAT_EFFECTS` entries.
    pub effects: Vec<BeatEffect>,
}

/// What a beat adds: a closed list built into `core`, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BeatEffect {
    /// The ticks a played song gains: 1 to `MAX_SONG_TICKS`.
    SongTicks {
        #[schemars(range(min = 1, max = crate::limits::MAX_SONG_TICKS))]
        ticks: u32,
    },
    /// The on-beat smash also plays the song one step shorter.
    SongBelow {},
}

impl BeatEffect {
    pub(super) fn name(&self) -> usize {
        match self {
            BeatEffect::SongTicks { .. } => 0,
            BeatEffect::SongBelow {} => 1,
        }
    }
}

/// What an accent counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccentCounts {
    /// The on-beat steps.
    OnBeat,
}

/// The accent's numbers, every one bounded by the validator and clamped again when the world is
/// built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Accent {
    /// Every this many counted steps: 2 to `MAX_ACCENT_EVERY`.
    #[schemars(range(min = 2, max = u32::from(crate::limits::MAX_ACCENT_EVERY)))]
    pub every: u32,
    pub counts: AccentCounts,
    /// A percent wider hit box: 0 to `MAX_RANGE_PCT`; absent when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(min = 0, max = MAX_RANGE_PCT))]
    pub range_pct: u32,
    /// A percent more stagger fill (100 is double): 0 to `MAX_PCT`; absent when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(min = 0, max = MAX_PCT))]
    pub stagger_pct: u32,
    /// What the accent adds, each variant at most once; 0 to `MAX_ACCENT_EFFECTS` entries.
    pub effects: Vec<AccentEffect>,
}

/// What an accent adds: a closed list built into `core`, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum AccentEffect {
    /// A ring around the player of `damage_pct` percent of the hit's damage.
    Spin {
        #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
        radius_px: u32,
        #[schemars(range(min = 1, max = MAX_PCT))]
        damage_pct: u32,
        damage_type: crate::attack::DamageType,
    },
}

impl AccentEffect {
    pub(super) fn name(&self) -> usize {
        match self {
            AccentEffect::Spin { .. } => 0,
        }
    }
}

/// The stored finisher's numbers, every one bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StoredFinisher {
    /// The one path stored: 2 to `MAX_COMBO_DEPTH` presses, ending in a smash. Later levels
    /// restate the first naming's.
    pub step: StepRef,
    /// The stored finishers held at most: 1 to `MAX_STORED_SLOTS`. Never lower at a later level.
    #[schemars(range(min = 1, max = u32::from(crate::limits::MAX_STORED_SLOTS)))]
    pub slots: u32,
    /// The release also puts the foes to sleep (present only when true).
    #[serde(default, skip_serializing_if = "is_false")]
    pub counter_lull: bool,
    /// A percent more ticks on the stored release's song: 1 to `MAX_PCT`; absent when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub song_pct: Option<u32>,
    /// A full gauge keeps the slot (present only when true); needs a gauge at or before the level.
    #[serde(default, skip_serializing_if = "is_false")]
    pub with_full_gauge: bool,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// Which hits a `status_apply` rides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatusApplyOn {
    /// A hit of a normal combo step.
    NormalHit,
    /// A hit of a smash step.
    SmashHit,
    /// A hit of a taken counter's step.
    Counter,
}

/// A style's status application: `stacks` stacks of `row` on a hit of the class `on`, each number
/// bounded by the validator and clamped again when the world is built (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusApply {
    /// The statuses-table row, a content row (the pack check refuses a built-in or a missing one).
    pub row: ContentId,
    pub on: StatusApplyOn,
    /// The hits that apply (a path of presses or the group `normals` or `smashes`); absent: every
    /// hit of the class. Not with `on: counter` (a counter is one step).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<StepRef>,
    /// 1 to `MAX_ROW_STACK_CAP`; the row's own cap holds it again.
    #[schemars(range(min = 1, max = crate::statuses::MAX_ROW_STACK_CAP))]
    pub stacks: u32,
}

/// A style's tuning of a content status row: every field but `row` is optional and absent when
/// unset (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusTune {
    pub row: ContentId,
    /// The row's stack cap: 1 to `MAX_ROW_STACK_CAP`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = crate::statuses::MAX_ROW_STACK_CAP))]
    pub stack_cap: Option<u32>,
    /// A percent of the row's ticks (100 changes nothing): 1 to `MAX_PCT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub ticks_pct: Option<u32>,
    /// How many enemies the row's death spread reaches: 1 to `MAX_SPREAD_COUNT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = crate::statuses::MAX_SPREAD_COUNT))]
    pub spread_count: Option<u32>,
    /// A percent of the row's death burst (100 changes nothing): 1 to `MAX_PCT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub burst_pct: Option<u32>,
    /// Switches on the row's own `vulnerable_pct`; the key is absent when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub vulnerable_pct: bool,
    /// Switches on the row's own `pulse`; the key is absent when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pulse: bool,
    /// A burst that hits at least this many enemies drops a soul: 2 to `MAX_BURST_SOUL_HITS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 2, max = crate::expertise::MAX_BURST_SOUL_HITS))]
    pub burst_soul: Option<u32>,
}

/// The cull's numbers, every one bounded by the validator and clamped again when the world is
/// built (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cull {
    /// The share of maximum hit points below which a regular enemy is culled. Required at the
    /// first naming, optional at a later level of the path (which then replaces it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<CullThreshold>,
    /// The combo steps whose hits cull (a path of presses or the group `smashes`): a step ending
    /// in a smash press. Absent: no step selector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<StepRef>,
    /// Whether the full-gauge attack's hits cull too; the key is absent when false. Needs a gauge
    /// with a full-smash spend.
    #[serde(default, skip_serializing_if = "is_false")]
    pub full_gauge: bool,
    /// What else a cull does, each variant at most once; 0 to `MAX_CULL_EFFECTS` entries.
    pub effects: Vec<CullEffect>,
}

/// The cull's share, read before the hit: 1 to `MAX_CULL_PCT` percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CullThreshold {
    /// This percent of maximum hit points times the player's live weapon gauge share (the
    /// full-gauge attack reads the bar as full): 1 to `MAX_CULL_PCT`. Needs a gauge.
    MaxPct(u32),
    /// This percent of maximum hit points, fixed: 1 to `MAX_CULL_PCT`.
    Pct(u32),
}

/// What a cull adds: a closed list built into `core`, one variant per effect, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CullEffect {
    /// A selected hit on an elite below `below_pct` percent of its maximum takes `bonus_pct`
    /// percent more damage. `below_pct` 1 to 100, `bonus_pct` 1 to `MAX_PCT`.
    EliteBonus {
        #[schemars(range(min = 1, max = 100))]
        below_pct: u32,
        #[schemars(range(min = 1, max = MAX_PCT))]
        bonus_pct: u32,
    },
    /// The full-gauge attack's hit on an elite with a vulnerable status takes `pct` percent more,
    /// added to `elite_bonus`'s. 1 to `MAX_PCT`. Needs a gauge.
    XElitePct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A culled kill adds this percent of the gauge's bar to the killer's weapon gauge, never past
    /// the bar. 1 to 100. Needs a gauge.
    GaugeFillPct {
        #[schemars(range(min = 1, max = 100))]
        pct: u32,
    },
    /// The full-gauge attack culls a vulnerable regular enemy below this share when it is larger
    /// than the threshold's; never lowers it. 1 to `MAX_CULL_PCT`. Needs a gauge.
    XVulnerablePct {
        #[schemars(range(min = 1, max = MAX_CULL_PCT))]
        pct: u32,
    },
    /// A culled kill makes every other enemy within `radius_px` of it vulnerable for `ticks`, at
    /// `pct` percent. `radius_px` 1 to `MAX_BURST_RADIUS_PX`, `pct` 1 to `MAX_PCT`, `ticks` 1 to
    /// `MAX_CULL_VULNERABLE_TICKS`.
    KillVulnerable {
        #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
        radius_px: u32,
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
        #[schemars(range(min = 1, max = MAX_CULL_VULNERABLE_TICKS))]
        ticks: u32,
    },
}

impl CullEffect {
    pub(super) fn name(&self) -> usize {
        match self {
            CullEffect::EliteBonus { .. } => 0,
            CullEffect::XElitePct { .. } => 1,
            CullEffect::GaugeFillPct { .. } => 2,
            CullEffect::XVulnerablePct { .. } => 3,
            CullEffect::KillVulnerable { .. } => 4,
        }
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// The encore's numbers, every one bounded by the validator (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Encore {
    /// The step the encore enters (a group: each member the tree has); 1 to `MAX_COMBO_DEPTH`
    /// presses.
    pub step: StepRef,
    /// The presses skipped: 1 to `MAX_COMBO_DEPTH - 2` (fewer than the five-A shape's presses).
    #[schemars(range(min = 1, max = MAX_COMBO_DEPTH - 2))]
    pub skip_presses: u32,
    /// How long the window runs, counting the tick it opens in: 1 to `MAX_ENCORE_TICKS`.
    #[schemars(range(min = 1, max = MAX_ENCORE_TICKS))]
    pub ticks: u32,
    /// The attack speed percent gained: 1 to `MAX_ATTACK_SPEED_PCT`.
    #[schemars(range(min = 1, max = MAX_ATTACK_SPEED_PCT))]
    pub speed_pct: u32,
    /// The presses a smash started while the window runs counts more, added to the spirit's and
    /// held to `MAX_COUNTED_PRESSES` with them: 1 to `MAX_COUNTED_PRESSES`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_COUNTED_PRESSES))]
    pub wave_presses: Option<u32>,
}

/// The knockdown steps' numbers, every one bounded by the validator (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KnockdownSteps {
    /// The steps that knock down: 1 to `MAX_KNOCKDOWN_STEPS` entries at the first naming, 0 to
    /// `MAX_KNOCKDOWN_STEPS` at a later level of the path; an entry names each member the tree
    /// has, and no member is listed twice along the path.
    pub steps: Vec<StepRef>,
    /// How many ticks the `vulnerable` status of a listed step's knockdown outlasts the foe
    /// standing: 1 to `MAX_VULNERABLE_AFTER_TICKS`. A later level's replaces the earlier one. The
    /// pack check refuses it where the rules name no `vulnerable_pcts.knockdown`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_VULNERABLE_AFTER_TICKS))]
    pub vulnerable_after: Option<u32>,
    /// A second hit on a foe already down (read before the hit's own knockdown), for the hits of
    /// the steps it names only, once per landing of the swing. A later level's replaces the
    /// earlier one whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_hit: Option<SecondHit>,
}

/// The second hit's numbers, every one bounded by the validator (ADR-SVC-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SecondHit {
    /// The steps whose hits deal a second hit: 1 to `MAX_KNOCKDOWN_STEPS` entries, no member
    /// listed twice, each a member of the knockdown steps the style lists along its path so far.
    pub steps: Vec<StepRef>,
    /// The percent of the swing's damage the second hit deals: 1 to `MAX_PCT`.
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub pct: u32,
}

/// The area bonus's numbers, every one bounded by the validator (ADR-SVC-1); at least one is
/// named.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AreaBonus {
    /// More ticks for the area, in percent: 1 to `MAX_PCT`. Rounded up, held to `MAX_LINGER_TICKS`;
    /// the pulse rate stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub ticks_pct: Option<u32>,
    /// More reach for the area, in percent: 1 to `MAX_RANGE_PCT`. A circle's and an arc's radius, a
    /// line's length and width; rounded toward zero, held to the widest shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_RANGE_PCT))]
    pub range_pct: Option<u32>,
    /// The chance the area fires a ready on-hit rune, in percent: 1 to `MAX_PROC_PCT`. It replaces
    /// the area's own chance, and gives an area with none one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_PROC_PCT))]
    pub proc_pct: Option<u32>,
}

/// The name of each `StyleKind`, in declaration order: its tag, which the pack check reads in its
/// messages, and `ALL`, which a test holds equal to the kinds of the schema. Both matches below
/// are exhaustive with no wildcard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleKindName {
    ReplaceStep,
    SmashEffect,
    Repeat,
    RepeatBreaksOrbs,
    RepeatBleed,
    ProcFactor,
    ChargeSooner,
    Gauge,
    Spirit,
    CounterBonus,
    ComboTempoPct,
    GiantTrigger,
    Breaker,
    RepeatRangePct,
    RepeatProcPct,
    RepeatSizeStack,
    Encore,
    KnockdownSteps,
    DownBonusPct,
    SmashDamagePct,
    AreaBonus,
    Cull,
    RepeatPoise,
    StatusApply,
    StatusTune,
    Beat,
    Accent,
    StoredFinisher,
    MarkCap,
    MarkSpread,
    SegmentBurst,
    Ride,
    Drag,
    ElementOf,
    ReactionForce,
    ReactionPct,
    AuraCooldownPct,
    ReactionStaggerPct,
    ReactionPoise,
    Crescendo,
    SmashLinger,
}

impl StyleKindName {
    /// Every kind, in `StyleKind`'s declaration order (a test keeps it equal to the schema's).
    pub const ALL: [Self; 41] = [
        Self::ReplaceStep,
        Self::SmashEffect,
        Self::Repeat,
        Self::RepeatBreaksOrbs,
        Self::RepeatBleed,
        Self::ProcFactor,
        Self::ChargeSooner,
        Self::Gauge,
        Self::Spirit,
        Self::CounterBonus,
        Self::ComboTempoPct,
        Self::GiantTrigger,
        Self::Breaker,
        Self::RepeatRangePct,
        Self::RepeatProcPct,
        Self::RepeatSizeStack,
        Self::Encore,
        Self::KnockdownSteps,
        Self::DownBonusPct,
        Self::SmashDamagePct,
        Self::AreaBonus,
        Self::Cull,
        Self::RepeatPoise,
        Self::StatusApply,
        Self::StatusTune,
        Self::Beat,
        Self::Accent,
        Self::StoredFinisher,
        Self::MarkCap,
        Self::MarkSpread,
        Self::SegmentBurst,
        Self::Ride,
        Self::Drag,
        Self::ElementOf,
        Self::ReactionForce,
        Self::ReactionPct,
        Self::AuraCooldownPct,
        Self::ReactionStaggerPct,
        Self::ReactionPoise,
        Self::Crescendo,
        Self::SmashLinger,
    ];

    /// The kind's `type` tag in the JSON.
    pub const fn tag(self) -> &'static str {
        match self {
            Self::ReplaceStep => "replace_step",
            Self::SmashEffect => "smash_effect",
            Self::Repeat => "repeat",
            Self::RepeatBreaksOrbs => "repeat_breaks_orbs",
            Self::RepeatBleed => "repeat_bleed",
            Self::ProcFactor => "proc_factor",
            Self::ChargeSooner => "charge_sooner",
            Self::Gauge => "gauge",
            Self::Spirit => "spirit",
            Self::CounterBonus => "counter_bonus",
            Self::ComboTempoPct => "combo_tempo_pct",
            Self::GiantTrigger => "giant_trigger",
            Self::Breaker => "breaker",
            Self::RepeatRangePct => "repeat_range_pct",
            Self::RepeatProcPct => "repeat_proc_pct",
            Self::RepeatSizeStack => "repeat_size_stack",
            Self::Encore => "encore",
            Self::KnockdownSteps => "knockdown_steps",
            Self::DownBonusPct => "down_bonus_pct",
            Self::SmashDamagePct => "smash_damage_pct",
            Self::AreaBonus => "area_bonus",
            Self::Cull => "cull",
            Self::RepeatPoise => "repeat_poise",
            Self::StatusApply => "status_apply",
            Self::StatusTune => "status_tune",
            Self::Beat => "beat",
            Self::Accent => "accent",
            Self::StoredFinisher => "stored_finisher",
            Self::MarkCap => "mark_cap",
            Self::MarkSpread => "mark_spread",
            Self::SegmentBurst => "segment_burst",
            Self::Ride => "ride",
            Self::Drag => "drag",
            Self::ElementOf => "element_of",
            Self::ReactionForce => "reaction_force",
            Self::ReactionPct => "reaction_pct",
            Self::AuraCooldownPct => "aura_cooldown_pct",
            Self::ReactionStaggerPct => "reaction_stagger_pct",
            Self::ReactionPoise => "reaction_poise",
            Self::Crescendo => "crescendo",
            Self::SmashLinger => "smash_linger",
        }
    }
}

impl StyleKind {
    /// The kind's name.
    pub const fn name(&self) -> StyleKindName {
        match self {
            Self::ReplaceStep { .. } => StyleKindName::ReplaceStep,
            Self::SmashEffect { .. } => StyleKindName::SmashEffect,
            Self::Repeat { .. } => StyleKindName::Repeat,
            Self::RepeatBreaksOrbs { .. } => StyleKindName::RepeatBreaksOrbs,
            Self::RepeatBleed { .. } => StyleKindName::RepeatBleed,
            Self::ProcFactor { .. } => StyleKindName::ProcFactor,
            Self::ChargeSooner { .. } => StyleKindName::ChargeSooner,
            Self::Gauge(_) => StyleKindName::Gauge,
            Self::Spirit(_) => StyleKindName::Spirit,
            Self::CounterBonus(_) => StyleKindName::CounterBonus,
            Self::ComboTempoPct(_) => StyleKindName::ComboTempoPct,
            Self::GiantTrigger(_) => StyleKindName::GiantTrigger,
            Self::Breaker(_) => StyleKindName::Breaker,
            Self::RepeatRangePct { .. } => StyleKindName::RepeatRangePct,
            Self::RepeatProcPct { .. } => StyleKindName::RepeatProcPct,
            Self::RepeatSizeStack {} => StyleKindName::RepeatSizeStack,
            Self::Encore(_) => StyleKindName::Encore,
            Self::KnockdownSteps(_) => StyleKindName::KnockdownSteps,
            Self::DownBonusPct { .. } => StyleKindName::DownBonusPct,
            Self::SmashDamagePct { .. } => StyleKindName::SmashDamagePct,
            Self::AreaBonus(_) => StyleKindName::AreaBonus,
            Self::Cull(_) => StyleKindName::Cull,
            Self::RepeatPoise { .. } => StyleKindName::RepeatPoise,
            Self::StatusApply(_) => StyleKindName::StatusApply,
            Self::StatusTune(_) => StyleKindName::StatusTune,
            Self::Beat(_) => StyleKindName::Beat,
            Self::Accent(_) => StyleKindName::Accent,
            Self::StoredFinisher(_) => StyleKindName::StoredFinisher,
            Self::MarkCap(_) => StyleKindName::MarkCap,
            Self::MarkSpread(_) => StyleKindName::MarkSpread,
            Self::SegmentBurst(_) => StyleKindName::SegmentBurst,
            Self::Ride(_) => StyleKindName::Ride,
            Self::Drag(_) => StyleKindName::Drag,
            Self::ElementOf(_) => StyleKindName::ElementOf,
            Self::ReactionForce(_) => StyleKindName::ReactionForce,
            Self::ReactionPct { .. } => StyleKindName::ReactionPct,
            Self::AuraCooldownPct { .. } => StyleKindName::AuraCooldownPct,
            Self::ReactionStaggerPct { .. } => StyleKindName::ReactionStaggerPct,
            Self::ReactionPoise { .. } => StyleKindName::ReactionPoise,
            Self::Crescendo(_) => StyleKindName::Crescendo,
            Self::SmashLinger(_) => StyleKindName::SmashLinger,
        }
    }
}

/// A breaker's effects, every number bounded by the validator and clamped again when the world
/// is built (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Breaker {
    /// What the style does, each variant at most once; 1 to 5 entries.
    pub effects: Vec<BreakerEffect>,
}

/// What a breaker does: a closed list built into `core`, one variant per effect, each bounded
/// alone. A factor is in percent, 100 meaning none (200 doubles it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BreakerEffect {
    /// A factor on every stagger fill credited to the player. 101 to `MAX_PCT`.
    StaggerPct {
        #[schemars(range(min = 101, max = MAX_PCT))]
        pct: u32,
    },
    /// A factor on the poise damage of the player's combo hits. 101 to `MAX_PCT`.
    PoisePct {
        #[schemars(range(min = 101, max = MAX_PCT))]
        pct: u32,
    },
    /// A factor on the damage of the player's smash step on a boss part. 101 to `MAX_PCT`.
    PartBreakPct {
        #[schemars(range(min = 101, max = MAX_PCT))]
        pct: u32,
    },
    /// A factor, in percent, on the ticks of every stagger the player causes: 150 makes it 50%
    /// longer (truncating, at most `MAX_STAGGERED_TICKS`). The stagger keeps the length it was
    /// given (`Stagger::total`). 101 to `MAX_PCT`.
    StaggerTicksPct {
        #[schemars(range(min = 101, max = MAX_PCT))]
        pct: u32,
    },
    /// A burst round an elite or boss the player's fill staggers: the other enemies within
    /// `radius_px` take the burst's effects. `radius_px` 1 to `MAX_BURST_RADIUS_PX`; 1 to 3
    /// effects, each variant at most once.
    OnStaggerBurst {
        #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
        radius_px: u32,
        effects: Vec<BurstEffect>,
    },
}

impl BreakerEffect {
    pub(super) fn name(&self) -> u8 {
        match self {
            BreakerEffect::StaggerPct { .. } => 0,
            BreakerEffect::PoisePct { .. } => 1,
            BreakerEffect::PartBreakPct { .. } => 2,
            BreakerEffect::OnStaggerBurst { .. } => 3,
            BreakerEffect::StaggerTicksPct { .. } => 4,
        }
    }
}

/// What a stagger burst does to the enemies in its radius: a closed list, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BurstEffect {
    /// The damage each enemy takes, a percent of the damage of the hit that staggered the
    /// target. 1 to `MAX_PCT`.
    DamagePct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A stun on each regular enemy in the radius. 1 to `MAX_STUN_TICKS`.
    StunTicks {
        #[schemars(range(min = 1, max = crate::validate::limits::MAX_STUN_TICKS))]
        ticks: u32,
    },
    /// A knockdown on each regular enemy in the radius (the rules' `down_ticks`).
    KnockDown {},
}

impl BurstEffect {
    pub(super) fn name(&self) -> u8 {
        match self {
            BurstEffect::DamagePct { .. } => 0,
            BurstEffect::StunTicks { .. } => 1,
            BurstEffect::KnockDown {} => 2,
        }
    }
}

/// A giant trigger's numbers, every one bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GiantTrigger {
    /// How long the state runs, in ticks. 1 to `MAX_TRIGGER_TICKS`.
    #[schemars(range(min = 1, max = MAX_TRIGGER_TICKS))]
    pub ticks: u32,
    /// What the state does, each variant at most once; 1 to `MAX_TRIGGER_EFFECTS` entries (0 to
    /// `MAX_TRIGGER_EFFECTS` at a level after one that names the kind).
    pub effects: Vec<TriggerEffect>,
    /// What starts the state: absent at the path's first naming is `full_gauge` (the full-gauge
    /// smash); a later level that names it names the path's own source. Dormant: `counter` is not
    /// built yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<TriggerStart>,
}

/// What starts a giant trigger's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TriggerStart {
    /// The full-gauge smash spends the gauge and starts it (the only start there was).
    #[default]
    FullGauge,
    /// A taken counter starts it; the style needs a `counter_bonus` and no gauge.
    Counter,
}

/// What a giant trigger does while it runs: a closed list built into `core`, one variant per
/// effect, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TriggerEffect {
    /// Added to the range percent fixed when a combo step starts, the total held to
    /// `MAX_RANGE_PCT`. 1 to `MAX_RANGE_PCT`.
    RangePct {
        #[schemars(range(min = 1, max = MAX_RANGE_PCT))]
        pct: u32,
    },
    /// Added to the attack-up percent of a smash step when it starts. 1 to `MAX_PCT`.
    SmashPct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// The player has super armour while the state runs.
    SuperArmour {},
    /// A factor, in percent, on the hit points a hit adds to the rally while the state runs
    /// (200 doubles it). 101 to `MAX_PCT`.
    RallyPct {
        #[schemars(range(min = 101, max = MAX_PCT))]
        pct: u32,
    },
    /// While the state runs, a player holding the AAA hold moves at `pct` percent of full speed:
    /// raised to it, never lowered below the hold's own `move_pct`. 1 to `MAX_HOLD_MOVE_PCT`.
    HoldMovePct {
        #[schemars(range(min = 1, max = MAX_HOLD_MOVE_PCT))]
        pct: u32,
    },
    /// When the state runs out with the player up (not on a down), the player plays the first
    /// ring of the style's full-gauge smash once: the smash's first `active` phase as compiled,
    /// scaled by the player's range as the smash is, with no gauge, no wind-up and no combo
    /// slot. A flag with no field: the ring's numbers come from the smash.
    EndRing {},
    /// Added to the attack speed percent while the state runs, the total held to
    /// `MAX_ATTACK_SPEED_PCT`. 1 to `MAX_ATTACK_SPEED_PCT`. Dormant until its rule ships.
    SpeedPct {
        #[schemars(range(min = 1, max = MAX_ATTACK_SPEED_PCT))]
        pct: u32,
    },
    /// While the state runs, a harvest lasts `ticks` longer, to at most `max_ticks` in all.
    /// Both 1 to `MAX_HARVEST_EXTEND_TICKS`, `ticks` at most `max_ticks`. Dormant.
    HarvestExtend {
        #[schemars(range(min = 1, max = crate::limits::MAX_HARVEST_EXTEND_TICKS))]
        ticks: u16,
        #[schemars(range(min = 1, max = crate::limits::MAX_HARVEST_EXTEND_TICKS))]
        max_ticks: u16,
    },
    /// The state's own rally: a hit adds `add_pct` percent of the damage to the rally for `ticks`,
    /// and the rally regains `regain_pct` percent. Excludes `rally_pct`. Dormant.
    Rally {
        #[schemars(range(min = 1, max = 100))]
        add_pct: u32,
        #[schemars(range(min = 1, max = crate::limits::MAX_RALLY_TICKS))]
        ticks: u16,
        #[schemars(range(min = 1, max = MAX_PCT))]
        regain_pct: u32,
    },
    /// A factor, in percent, on the hit points a soul heals while the state runs (150 is "50%
    /// more"). 101 to `MAX_PCT`. Dormant.
    SoulHealPct {
        #[schemars(range(min = 101, max = MAX_PCT))]
        pct: u32,
    },
}

impl TriggerEffect {
    pub(super) fn name(&self) -> u8 {
        match self {
            TriggerEffect::RangePct { .. } => 0,
            TriggerEffect::SmashPct { .. } => 1,
            TriggerEffect::SuperArmour {} => 2,
            TriggerEffect::RallyPct { .. } => 3,
            TriggerEffect::HoldMovePct { .. } => 4,
            TriggerEffect::EndRing {} => 5,
            TriggerEffect::SpeedPct { .. } => 6,
            TriggerEffect::HarvestExtend { .. } => 7,
            TriggerEffect::Rally { .. } => 8,
            TriggerEffect::SoulHealPct { .. } => 9,
        }
    }
}

/// A combo tempo's numbers, every one bounded by the validator and clamped again when the world
/// is built (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComboTempo {
    /// The most stacks the player holds. 1 to `MAX_TEMPO_STACKS`.
    #[schemars(range(min = 1, max = MAX_TEMPO_STACKS))]
    pub max_stacks: u32,
    /// What the stacks do, each variant at most once; 1 to `MAX_TEMPO_EFFECTS` entries (a per-list
    /// cap, not the number of variants), `speed_pct` among them (0 to `MAX_TEMPO_EFFECTS` and no
    /// `speed_pct` needed at a level after one that names the kind).
    pub effects: Vec<TempoEffect>,
}

/// What a combo tempo's stacks do: a closed list built into `core`, one variant per effect,
/// each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TempoEffect {
    /// Each stack's share of attack speed, added to the player's attack speed when an attack
    /// starts, in percent. 1 to `MAX_ATTACK_SPEED_PCT`; `max_stacks` times it at most that.
    SpeedPct {
        #[schemars(range(min = 1, max = MAX_ATTACK_SPEED_PCT))]
        pct: u32,
    },
    /// A smash pressed with the stacks full leaves them; below full it ends them as it always does.
    KeepOnSmash {},
    /// The player has super armour while its stacks are full and a hold is held, and only this
    /// armour shelters the stacks from a hit.
    SuperArmourAtFull {},
    /// While the stacks are full, every attack the combo starts is `pct` percent wider, through
    /// the same range term as the spirit's and the trigger's (the sum is held to
    /// `MAX_RANGE_PCT` when the attack's box is built). 1 to `MAX_RANGE_PCT`.
    RangePctAtFull {
        #[schemars(range(min = 1, max = MAX_RANGE_PCT))]
        pct: u32,
    },
    /// A combo that ends on a smash pressed at full stacks leaves the stacks standing at every
    /// reset but the combo window running out: a press that does not continue the combo, the
    /// auto combo's restart and an evade. The next combo then starts at full stacks. Needs
    /// `keep_on_smash` to have any effect (a smash below full ends the stacks at the press).
    CarryAtFull {},
    /// A stack comes only from an on-beat step (the Recorder's beat, shared with the Bike's Beat
    /// Rider). The pack check refuses it where the style names no `beat` at or before its level.
    /// Dormant until its rule ships. `sim_version` 2 only.
    OnBeatOnly {},
}

impl TempoEffect {
    pub(super) fn name(&self) -> u8 {
        match self {
            TempoEffect::SpeedPct { .. } => 0,
            TempoEffect::KeepOnSmash {} => 1,
            TempoEffect::SuperArmourAtFull {} => 2,
            TempoEffect::RangePctAtFull { .. } => 3,
            TempoEffect::CarryAtFull {} => 4,
            TempoEffect::OnBeatOnly {} => 5,
        }
    }
}

/// A counter bonus's numbers, every one bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CounterBonus {
    /// Ticks after the near miss in which a dash-branch step takes the bonus. 1 to
    /// `MAX_COUNTER_WINDOW_TICKS`.
    #[schemars(range(min = 1, max = MAX_COUNTER_WINDOW_TICKS))]
    pub window_ticks: u32,
    /// What the step takes, each variant at most once; 1 to `MAX_COUNTER_EFFECTS` entries (0 to
    /// `MAX_COUNTER_EFFECTS` at a level after one that names the kind).
    pub effects: Vec<CounterEffect>,
}

/// What a counter bonus gives its step: a closed list built into `core`, one variant per
/// effect, each bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CounterEffect {
    /// Added to the attack-up percent fixed when the step starts. 1 to `MAX_PCT`.
    DamagePct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A factor on every gauge fill the step's hits credit to its player, in percent. 101 to
    /// `MAX_PCT`.
    StaggerPct {
        #[schemars(range(min = 101, max = MAX_PCT))]
        pct: u32,
    },
    /// The stun each target the step hits takes. 1 to `MAX_STUN_TICKS`.
    StunTicks {
        #[schemars(range(min = 1, max = crate::validate::limits::MAX_STUN_TICKS))]
        ticks: u32,
    },
    /// The slide toward the target over the step's first phase, when that phase names no
    /// `advance` (1/256 px, 1 px to `MAX_ADVANCE_DISTANCE`).
    Advance {
        #[schemars(range(min = 256, max = crate::limits::MAX_ADVANCE_DISTANCE * 256))]
        distance: Fx,
    },
    /// At the counter's first landed combo hit, one spent evade charge is given back (the
    /// most recent spend); nothing when none is recovering. A counter that whiffs pays nothing.
    RefundEvade {},
    /// At the counter's first landed combo hit, the weapon gauge gains this percent of its bar
    /// (never past the bar); inert for a style that names no gauge kind. 1 to 100.
    GaugeFillPct {
        #[schemars(range(min = 1, max = 100))]
        pct: u32,
    },
    /// At the counter's first landed combo hit, the enemies within `radius_px` of the player are
    /// drawn in. 1 to `MAX_BURST_RADIUS_PX`. A regular enemy is drawn in to melee range; an
    /// elite or the boss resists and takes the pull's stagger fill once.
    PullRound {
        #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
        radius_px: u32,
        /// The duration of the pull's move order, in ticks. 1 to `MAX_PULL_TICKS`.
        #[schemars(range(min = 1, max = crate::validate::limits::MAX_PULL_TICKS))]
        ticks: u32,
    },
    /// At the counter's first landed combo hit, the weapon's size stacks fill. A flag with no
    /// field; it needs a base `size_stacks` on the weapon.
    FillSizeStacks {},
    /// At the counter's first landed combo hit, the enemy bullets within `radius_px` of the player
    /// are cleared (zones stay). 1 to `MAX_BURST_RADIUS_PX`.
    ClearBullets {
        #[schemars(range(min = 1, max = MAX_BURST_RADIUS_PX))]
        radius_px: u32,
    },
    /// At the counter's first landed combo hit, the ready on-hit runes fire. A flag with no
    /// field. Every on-hit rune fires once, with no draw and no cooldown.
    FireRunes {},
    /// A kill by the counter's step harvests (a soul rises from the enemy it leaves dead). A flag
    /// with no field. Dormant until its rule ships.
    HarvestOnKill {},
}

impl CounterEffect {
    pub(super) fn name(&self) -> u8 {
        match self {
            CounterEffect::DamagePct { .. } => 0,
            CounterEffect::StaggerPct { .. } => 1,
            CounterEffect::StunTicks { .. } => 2,
            CounterEffect::Advance { .. } => 3,
            CounterEffect::RefundEvade {} => 4,
            CounterEffect::GaugeFillPct { .. } => 5,
            CounterEffect::PullRound { .. } => 6,
            CounterEffect::FillSizeStacks {} => 7,
            CounterEffect::ClearBullets { .. } => 8,
            CounterEffect::FireRunes {} => 9,
            CounterEffect::HarvestOnKill {} => 10,
        }
    }
}

/// A spirit's numbers, every one bounded by the validator and clamped again when the world is
/// built (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spirit {
    /// Ticks a level lasts without a smash. 1 to `MAX_SPIRIT_DECAY_TICKS`.
    #[schemars(range(min = 1, max = MAX_SPIRIT_DECAY_TICKS))]
    pub decay_ticks: u32,
    /// Entry `i` is level `i + 1`'s effects, its own and no running sum; the length is the
    /// style's top level, 1 to `MAX_SPIRIT_LEVEL`. An empty entry is a level with no effect, and
    /// a level names each effect at most once. At a later level of the path an entry lays over
    /// the earlier level's same entry, and a longer table extends it.
    pub levels: Vec<Vec<SpiritEffect>>,
    /// How many levels a full-gauge smash raises the spirit by; absent: one. 1 to
    /// `MAX_SPIRIT_LEVEL`. A spirit-wide number, not a level's: along a path a later level
    /// restating the spirit without it keeps the earlier value. The `SpiritRaised` event carries
    /// the level reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = MAX_SPIRIT_LEVEL))]
    pub raise_per_smash: Option<u8>,
}

/// What a spirit level does: a closed list built into `core`, one variant per effect, each
/// bounded alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SpiritEffect {
    /// Added to the attack-up percent fixed when a combo step starts. 1 to `MAX_PCT`.
    DamagePct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// Added to the step's range percent, the total held to `MAX_RANGE_PCT`. 1 to
    /// `MAX_RANGE_PCT`.
    RangePct {
        #[schemars(range(min = 1, max = MAX_RANGE_PCT))]
        pct: u32,
    },
    /// Bleed stacks added to a smash hit on top of the one the smash's own effect adds; needs a
    /// bleed smash. 1 to `MAX_SPIRIT_BLEED_STACKS`.
    SmashBleedStacks {
        #[schemars(range(min = 1, max = MAX_SPIRIT_BLEED_STACKS))]
        stacks: u32,
    },
    /// Added to the base weapon's size-stack cap. 1 to `MAX_SIZE_STACKS`; the sum is held to
    /// `MAX_SIZE_STACKS` by the rule, at the level the player has now. Needs the weapon's
    /// `size_stacks`.
    SizeStackCap {
        #[schemars(range(min = 1, max = crate::limits::MAX_SIZE_STACKS))]
        stacks: u32,
    },
    /// The size stacks last this percent longer; the result is held to `MAX_SIZE_TICKS` by the
    /// rule (floored), at the level the player has now. 1 to `MAX_PCT`. Needs the weapon's
    /// `size_stacks`.
    SizeStackTicksPct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
    /// A smash step adds this many size stacks at its first hit, held to the cap (one when the
    /// level names none). 1 to `MAX_SIZE_STACKS`. Needs the weapon's `size_stacks`.
    SizeStacksPerHit {
        #[schemars(range(min = 1, max = crate::limits::MAX_SIZE_STACKS))]
        stacks: u32,
    },
    /// The player's normal steps pull a regular enemy they hit as `SmashEffect::Pull` does:
    /// `distance` (1 px to `MAX_PULL_DISTANCE`) over `ticks` (1 to `MAX_PULL_TICKS`), with no
    /// stagger; an elite, a part and the boss are not pulled. Stamped at the step's start from
    /// the spirit level.
    NormalPull {
        #[schemars(range(min = 256, max = crate::validate::limits::MAX_PULL_DISTANCE))]
        distance: Fx,
        #[schemars(range(min = 1, max = crate::validate::limits::MAX_PULL_TICKS))]
        ticks: u32,
    },
    /// The on-hit runes recover this percent faster; the rule holds the sum to the run's
    /// `max_rune_haste_pct`. It shortens the cooldown a rune is given when it fires, never the
    /// damage-over-time interval. 1 to `MAX_RUNE_HASTE_PCT`.
    RuneCooldownPct {
        #[schemars(range(min = 1, max = crate::rewards::MAX_RUNE_HASTE_PCT))]
        pct: u32,
    },
    /// A level reached owes every on-hit rune one fire at the step's first landed hit, and so does
    /// each listed step at the level; empty: owed at the level reached only. 0 to
    /// `MAX_RUNE_SURGE_STEPS` entries, each a legal step or group, no two sharing a member. The
    /// owed fire is lost with the step.
    RuneSurge {
        #[schemars(length(max = MAX_RUNE_SURGE_STEPS))]
        steps: Vec<StepRef>,
    },
    /// A smash's press factor counts this many more presses, the sum held to
    /// `MAX_COUNTED_PRESSES`. 1 to `MAX_COUNTED_PRESSES`. Needs the weapon's `press_factor`.
    ExtraPresses {
        #[schemars(range(min = 1, max = MAX_COUNTED_PRESSES))]
        presses: u32,
    },
    /// A smash step queues these repeats on a `place` anchor when its last active phase ends,
    /// whether it hit or not (the full-gauge attack, the dash branch and a held step queue none),
    /// with no bleed, range rider or proc factor. 1 to `MAX_SMASH_REPEATS` entries.
    SmashRepeat {
        #[schemars(length(min = 1, max = MAX_SMASH_REPEATS))]
        repeats: Vec<SmashRepeat>,
    },
    /// The gauge's fills are this percent of what they would be at this level: 100 changes
    /// nothing, 200 is twice as fast. 1 to `MAX_PCT`. Not the percent-of-the-bar effect of the
    /// cull and the counter (1 to 100). Dormant until its rule ships.
    GaugeFillPct {
        #[schemars(range(min = 1, max = MAX_PCT))]
        pct: u32,
    },
}

/// One repeat a spirit's smash queues, always on the `place` anchor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SmashRepeat {
    /// Ticks after the smash. 1 to `MAX_REPEAT_AFTER_TICKS`.
    #[schemars(range(min = 1, max = MAX_REPEAT_AFTER_TICKS))]
    pub after_ticks: u32,
    /// The share of the smash's damage, in percent. 1 to `MAX_PCT`.
    #[schemars(range(min = 1, max = MAX_PCT))]
    pub repeat_pct: u32,
    /// Queued only when the smash's charge reached this level (1 is the first level); absent:
    /// always. 1 to `MAX_CHARGE_LEVELS`, and the style's tree must have a smash step whose
    /// charge has that many levels (the pack check).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = crate::validate::limits::MAX_CHARGE_LEVELS))]
    pub min_charge_level: Option<u32>,
    /// The element the repeat's hits take; absent: the smash's own. `next` is the element
    /// after the smash's in the weapon's cycle (needs the base tree's `element_cycle`: the pack
    /// check). Not built yet: the guard refuses it until its rule ships.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<RepeatElement>,
}

/// What element a spirit smash's repeat takes: a closed list built into `core`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RepeatElement {
    /// The element after the smash's in the weapon's cycle.
    Next,
}

impl SpiritEffect {
    pub(super) fn name(&self) -> u8 {
        match self {
            SpiritEffect::DamagePct { .. } => 0,
            SpiritEffect::RangePct { .. } => 1,
            SpiritEffect::SmashBleedStacks { .. } => 2,
            SpiritEffect::SizeStackCap { .. } => 3,
            SpiritEffect::SizeStackTicksPct { .. } => 4,
            SpiritEffect::SizeStacksPerHit { .. } => 5,
            SpiritEffect::NormalPull { .. } => 6,
            SpiritEffect::RuneCooldownPct { .. } => 7,
            SpiritEffect::RuneSurge { .. } => 8,
            SpiritEffect::ExtraPresses { .. } => 9,
            SpiritEffect::SmashRepeat { .. } => 10,
            SpiritEffect::GaugeFillPct { .. } => 11,
        }
    }
}

/// A weapon gauge's numbers, every one bounded by the validator and clamped again when the
/// world is built (ADR-SVC-1, ADR-SIM-5). Units are gauge units; the bar is `max` long.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Gauge {
    /// The gauge never passes it; full is `max` reached. 1 to `MAX_WEAPON_GAUGE`.
    #[schemars(range(min = 1, max = MAX_WEAPON_GAUGE))]
    pub max: u32,
    /// Added once to a normal step the first time one of its hit boxes hits an enemy; absent
    /// (0): no rule. At most `max`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_step: u32,
    /// Added for each enemy a normal step's hit box hits on a tick; absent (0): no rule. At most
    /// `max`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_hit: u32,
    /// A hit taken adds `max * lost * pct / (max_hp * 100)` (floor), `lost` the hit points really
    /// lost; absent (0): no rule. At most `MAX_GAUGE_DAMAGE_PCT`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(min = 0, max = MAX_GAUGE_DAMAGE_PCT))]
    pub from_damage_pct: u32,
    /// The most one step's hits add (the bound on a horde, ADR-SIM-5): 1 to `max`. The damage
    /// fill is not held to it.
    pub step_cap: u32,
    /// What a full gauge buys.
    pub spend: GaugeSpend,
    /// Each on-hit rune of the player that fires from its combo hit adds this, inside the step's
    /// cap, after `per_step` and `per_hit`; absent (0): no rule. At most `max`. A rune a repeat, a
    /// rune's own run or a smash step fires adds nothing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_rune: u32,
    /// Each soul the player's harvest raises adds this to the gauge; absent (0): no rule. At most
    /// `max`. Dormant until its rule ships.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_soul: u32,
    /// The gauge fills this much for each song the player plays, a song that reaches allies
    /// counting once; the full-gauge smash's songs fill nothing; absent (0): no rule. At most
    /// `max`. Dormant until its rule ships.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_song: u32,
    /// A normal step that hits an enemy beyond half of its reach, on any hitting tick, adds this
    /// percent of `per_step` more (floored), once to the step, inside the step's cap; absent (0):
    /// no rule. At most `MAX_PCT`, and it needs `per_step`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(min = 0, max = MAX_PCT))]
    pub outer_half_pct: u32,
    /// Added for each enemy a smash step's hit box hits on a tick, up to `smash_cap` for the
    /// step; absent (0): no rule. At most `smash_cap`, and the two are named together. The
    /// full-gauge attack, a repeat and a lingering area fill nothing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_smash_hit: u32,
    /// The most one smash step's hits add (a wave), in place of `step_cap` for smash steps only; absent
    /// (0): no rule. At most `max`, and named together with `per_smash_hit`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub smash_cap: u32,
    /// Each enemy a ram pulse hits adds this to the gauge, up to `ram_cap` enemies a pulse;
    /// absent (0): no rule. At most `max`, and named together with `ram_cap`. A later level that
    /// names the same gauge again replaces it (and `ram_cap`). Dormant until its rule ships.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_ram_hit: u32,
    /// The most enemies one ram pulse fills the gauge for: 1 to `MAX_RAM_CAP` (the most a pulse
    /// can hit) when named, absent (0): no rule. Named together with `per_ram_hit`.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[schemars(range(min = 0, max = MAX_RAM_CAP))]
    pub ram_cap: u32,
    /// Each reaction the player sets off adds this to the gauge, inside the bar; absent (0): no
    /// rule. At most `max`. A later level naming the gauge again repeats it. Dormant until its
    /// rule ships.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub per_reaction: u32,
}

/// What a full gauge is spent on: a closed list, one variant now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum GaugeSpend {
    /// A B press with the gauge full plays `attack` in place of the step's own and empties the
    /// gauge. It is checked as a player's attack and differs from every attack of the weapon's
    /// base tree (the orb clear tells it by its compiled index).
    FullSmash { attack: AttackRef },
}

/// One option: a candidate of a common offer, or a fixed choice of a style.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExpertiseOption {
    /// The option's own ID, unique within its weapon.
    pub id: ContentId,
    pub effect: ExpertiseEffect,
    /// What taking it adds to the effect's total, from 1 to the effect's most; absent (0) for
    /// the effect `none`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub amount: u32,
    /// The mechanic kinds it grants, at most `MAX_LEVEL_KINDS`; absent or empty for none
    /// (`sim_version` 2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<StyleKind>,
}

/// A style: a path chosen at the level table's style level, held for the run. Its
/// own effect applies when it is chosen at `sim_version` 1 (a version 2 run applies the style's
/// `stats` set instead: the set is everything); it then offers the fixed choices of `upgrade_1` at the
/// table's first upgrade level, `upgrade_2` at the second and `capstone` at the capstone's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Style {
    /// The style's own ID, unique within its weapon.
    pub id: ContentId,
    pub effect: ExpertiseEffect,
    /// What choosing it adds to the effect's total, from 1 to the effect's most; absent (0) for
    /// the effect `none`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub amount: u32,
    /// The mechanic kinds the style pick grants, at most `MAX_LEVEL_KINDS`; absent or empty for
    /// none (`sim_version` 2).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<StyleKind>,
    /// The set the style grants in the equipment build, replacing the weapon's base set when
    /// the style is picked: at most `MAX_SET_STATS` stats. Absent or empty: the empty set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stats: Vec<SetStat>,
    /// The first upgrade's one choice.
    pub upgrade_1: Vec<ExpertiseOption>,
    /// The second upgrade's one choice.
    pub upgrade_2: Vec<ExpertiseOption>,
    /// The capstone's one choice.
    pub capstone: Vec<ExpertiseOption>,
}

/// One weapon's expertise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeaponExpertise {
    /// A weapon preset of the registry.
    pub weapon: ContentId,
    /// Exactly `STYLES` styles, in the order the style offer shows them.
    pub styles: Vec<Style>,
    /// The common pool, 1 to `MAX_COMMON_OPTIONS` options, in the order offers draw from.
    pub common: Vec<ExpertiseOption>,
    /// The set the weapon grants in the equipment build until a style is picked: at most
    /// `MAX_SET_STATS` stats. Absent or empty: the empty set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base: Vec<SetStat>,
}

/// The expertise file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExpertiseFile {
    /// The points each of levels 1 to 10 needs from the level before, the first from 0:
    /// exactly `TABLE_LEVELS`, rising strictly, each from 1 to `max_points`.
    pub thresholds: Vec<u32>,
    /// Each level after 10 needs the level before's points times `growth_pct / 100`: above 100,
    /// at most `MAX_GROWTH_PCT`.
    pub growth_pct: u16,
    /// The most points any level needs, where the growth saturates: at least the last
    /// threshold, at most `MAX_LEVEL_POINTS`.
    pub max_points: u32,
    /// Every weapon preset of the registry, each once.
    pub weapons: Vec<WeaponExpertise>,
}
