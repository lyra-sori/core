//! The run's definitions, resolved once when it starts (core#271): every agent a run can bring,
//! found by an index kept on the agent, so the rules never walk the stage to learn what an
//! enemy is. The stage is read-only for the whole run; what a boss changes when it comes
//! (`spawn_boss`) lives in the run's state.

use std::ops::Deref;
use std::sync::Arc;

use super::drops::DropTable;
use crate::attack::{AttackPhase, AttackRef, Emitter, PhaseKind, ZoneShape};
use crate::attack_presets::AttackPresets;

use crate::expertise::Gauge;
use crate::id::ContentId;
#[cfg(test)]
use crate::kinds::KindTable;
use crate::rewards::EquipmentRules;
#[cfg(test)]
use crate::run_content::RunContent;
use crate::stage::Stage;
use crate::threat_colours::{ThreatColourIndex, ThreatColours};
use crate::validate::Issue;
use crate::weapon::{RepeatBleed, Weapon};

use super::state::PlayerIdx;

use super::attack_table::AttackKeys;
use super::{VIEW_HALF_HEIGHT, VIEW_HALF_WIDTH, entity, snapshot, state};

mod compile;
mod defs;
mod grants;
pub(crate) mod status_table;
#[cfg(test)]
pub(crate) use grants::SpiritFx;
pub(crate) use status_table::StatusTable;
mod tuning;
pub(crate) use defs::{AgentDef, AgentDefs, BossDef, HordeDefs, HordeSpec};
#[cfg(test)]
use defs::{leash_eligible, roams};
pub(crate) use grants::{
    AccentGrant, AreaGrant, BeatGrant, BreakerGrant, BurstGrant, CounterGrant, CullGrant,
    DownGrant, DragGrant, ElementCycleGrant, ElementOfGrant, EncoreGrant, MarkGrant, OrbBreakGrant,
    RallyGrant, ReactionGrant, RideBonusGrant, RideGrant, SegmentGrant, SongsGrant, SpiritGrant,
    StarfallGrant, StatusGrant, StatusTuneGrant, StoredGrant, TempoGrant, TriggerGrant,
};
#[cfg(test)]
pub(super) use grants::{
    CrescendoGrant, FullBurstGrant, LingerGrant, ReactionForceGrant, RideRamGrant, accent_fold,
    area_fold, beat_fold, clamped, counter_fold, cull_fold, down_fold, drag_fold,
    element_cycle_fold, element_of_fold, encore_fold, gauge_fold, mark_fold, reaction_fold,
    ride_bonus_fold, ride_fold, segment_fold, songs_fold, spirit_fold, starfall_fold, status_fold,
    stored_fold, tempo_fold, trigger_fold,
};
pub(crate) use tuning::Tuning;

/// An agent definition of the run, by its place in `AgentDefs`: what an agent keeps of its
/// definition (a `u16`, so a run brings at most `u16::MAX` of them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DefIndex(pub u16);

/// A boss definition of the run, by its place in `World::bosses`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BossIndex(pub u16);

/// An attack of the run, by its place in `World::attacks`: what a run of the attack keeps of
/// its phases (a `u16`, so a run brings at most `u16::MAX` of them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AttackIndex(pub u16);

/// One phase's emitter nodes, by their place in `World::emitters`: what an attack task keeps of
/// its program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ProgramIndex(pub u32);

/// An attack of the run, compiled once: a preset taken apart or the inline phases, as the
/// attack is before attack speed or range changes it.
#[derive(Clone, Debug)]
pub(crate) struct AttackDef {
    /// Empty for a preset the registry does not define or an attack with no phases: one that
    /// starts nothing.
    pub phases: Vec<AttackPhase>,
    /// The preset it came from, for the frontend to pick its animation.
    pub preset: Option<ContentId>,
    /// The same ID, shared, so a `PlayerHit` names it without allocating (PHIT).
    pub preset_id: Option<Arc<str>>,
    /// The program of each phase's `spawn`, in the order of `phases`.
    pub programs: Vec<ProgramIndex>,
    /// The ranged-token pool a ranged start of this attack draws from (RA1, DS83).
    pub pool: RangedPool,
    /// The threat colour of the areas this attack makes: that of the enemy or boss it was
    /// compiled for (the colour is part of an enemy's attack key, so one preset used by two
    /// enemies of two colours is two attacks). `None` for every attack of an enemy that names
    /// none and for every attack of the players and companions. The colour decides nothing in
    /// the simulation: it is read by the snapshot only, never hashed or saved.
    pub colour: Option<ThreatColourIndex>,
    /// Whether a phase after the first has a hit box or a `spawn`: a channelled attack, whose
    /// ranged token a cancel cools (`attacks::cancel_runs_of`). A zone-leaving attack is not.
    pub channelled: bool,
    /// Whether any phase's `spawn` lays a zone, a line or an orb (a bare `wait` does not): what
    /// the view bar holds back off view for an elite or a companion.
    pub lays: bool,
}

/// The two pools of the ranged tokens (RA1, DS83): an attack that lays a line zone takes the
/// line token, any other the zone tokens. Decided once, where the attack is compiled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RangedPool {
    Zone,
    Line,
}

impl RangedPool {
    /// Both pools, in `index` order.
    pub const ALL: [RangedPool; 2] = [RangedPool::Zone, RangedPool::Line];

    /// The pool's place in `ALL`, for per-pool arrays.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The pool of an attack with these phases: `Line` if any phase spawns a zone of shape
    /// `line` (also inside an orb's burst), else `Zone`.
    pub fn of(phases: &[AttackPhase]) -> RangedPool {
        fn lays_line(list: &[Emitter]) -> bool {
            list.iter().any(|n| match n {
                Emitter::Zone { shape, .. } => matches!(shape, ZoneShape::Line { .. }),
                Emitter::Orb { burst, .. } => lays_line(burst),
                Emitter::Repeat { body, .. }
                | Emitter::Ring { body, .. }
                | Emitter::Spread { body, .. }
                | Emitter::Rotate { body, .. } => lays_line(body),
                Emitter::Wait { .. } => false,
            })
        }
        if phases.iter().any(|p| lays_line(&p.spawn)) {
            RangedPool::Line
        } else {
            RangedPool::Zone
        }
    }
}

impl DefIndex {
    fn at(self) -> usize {
        usize::from(self.0)
    }
}

/// The index of the entry `name` names, `None` for no name. A name the table lacks was refused
/// before (`threat_colours::check`), so it reads as no colour here.
pub(super) fn colour_of(
    colours: &ThreatColours,
    name: Option<&ContentId>,
) -> Option<ThreatColourIndex> {
    colours.index_of(name?.as_str())
}

/// The stage and everything compiled from it, immutable for the run: what the rules read. It
/// derefs to the stage.
#[derive(Clone, Debug)]
pub(crate) struct World {
    pub stage: Stage,
    pub defs: AgentDefs,
    /// Every boss the run can bring: the stage's own, or a `time_limit` run's, each at its
    /// own place in the mode file and the template's once for each sprite it stands in for.
    pub bosses: Vec<BossDef>,
    pub horde: Option<HordeDefs>,
    /// The crowd target of the run (DIR1, DS103): the stage's override or the pack's, kept so
    /// that the cap stays within the engine ceiling. Resolved once here.
    pub crowd_target: u32,
    /// The most enemies alive at once: the target and the pack's headroom, derived here and
    /// never stored in a file. Every spawn past it is dropped and counted.
    pub enemy_cap: u32,
    /// The run's rules numbers, from the pack's `rules.json`.
    pub tuning: Tuning,
    /// Whether the spawn director acts: a horde run holds its wave spawns at the target; a
    /// stage's waves are an authored timeline and keep their timing.
    pub director: bool,
    /// The run's rewards as a drop roll reads them, by place in the file: filled for a run with
    /// a setup only (a stage run alone allocates nothing for it).
    pub drops: DropTable,
    /// The equipment rules of the run's pack (ADR-CONT-3 point 8): the slot layout, the level
    /// curve, the Starlight values and the drop numbers. Filled for a run with a setup only; a
    /// stage run alone holds the empty rules, whose numbers are all zero. Not hashed: the pack
    /// fixes it.
    pub equipment_rules: EquipmentRules,
    /// The drop weight in percent for each category of the equipment rules, in the rules' order:
    /// the perk set's `drop_weight` plus the setup's `drop_weights` entry (0 where neither has
    /// one; empty when neither has any at all). It scales the weight of every star of the
    /// category a drop rolls. It is the first player's setup for every member (a `PartySetup`
    /// holds one setup per player, ADR-REPL-5; per-member weights are not built yet). Not hashed:
    /// the setup, which the replay stores, fixes it.
    pub drop_weight_pct: Vec<u32>,
    /// The styles of the run's weapon the setup unlocked (`RunSetup::unlocked_styles`): bit `n` is
    /// set when the style at place `n` of the weapon's styles is offered. `None`: every style. Not
    /// hashed: the setup, which the replay stores, fixes it.
    pub styles_offered: Option<u8>,
    /// Every attack the run can start, compiled once; found by `attack_index`.
    pub attacks: Vec<AttackDef>,
    attack_keys: AttackKeys,
    /// The threat colour of each program, by `ProgramIndex`; empty when no attack of the run
    /// has a colour (every run of a pack that names none), so the snapshot's zones cost one
    /// `is_empty` test.
    program_colours: Vec<Option<ThreatColourIndex>>,
    /// The run's attack presets (CS1b-1): what a preset reference compiles from.
    attack_presets: Arc<AttackPresets>,
    /// Some compiled attack has a phase that dashes: the tick looks for a dasher only then.
    pub has_dash: bool,
    /// Some compiled phase names an `advance` (attack magnetism): the player's tick looks for a
    /// slide only then.
    pub has_advance: bool,
    /// Some style's copy of the tree gives a step a repeat: a run queues repeats only then
    /// (false for the bundled pack).
    pub has_repeat: bool,
    /// The distinct repeat-bleed rows the style copies' repeats carry, in the order first met
    /// (derived from the pack, never hashed): `Repeat.bleed` is a row's place counted from 1.
    pub repeat_bleeds: Vec<RepeatBleed>,
    /// Some style's copy of the tree gives a step a proc factor (false for the bundled pack): a
    /// combo hit reads its step's factor only then.
    pub has_proc: bool,
    /// Some elite or boss of the run names a `stagger_max`: the stagger rules run only then.
    pub has_stagger: bool,
    /// The rules name `down_ticks`: the knockdown rules run only then.
    pub has_down: bool,
    /// Some compiled attack has a `counterable` phase: the counter rules run only then.
    pub has_counter: bool,
    /// The nodes of every phase's `spawn`, by `ProgramIndex`.
    pub emitters: Vec<Vec<Emitter>>,
    /// The attack of each on-hit rune, by `Rune::index`; none for a rune the run's file does
    /// not give an attack.
    pub rune_attacks: Vec<Option<AttackIndex>>,
    /// The main character's weapon, resolved from the run's weapons file once (WP1): none for a
    /// weapon the file does not define.
    weapon: Option<Weapon>,
    /// The base tree with a style's grants applied, one per `(style, places taken)` of a style
    /// that grants something (ADR-SIM-9 point 3), at `style * 4 + taken`; empty for a run whose
    /// weapon has no grant, which is every run of the bundled pack.
    grant_weapons: Vec<Option<Weapon>>,
    /// The weapon gauge each of those copies has (the first `gauge` kind of the style's own level
    /// and the path levels taken), at the same index; empty when no style names one.
    grant_gauges: Vec<Option<Gauge>>,
    /// Some style names a gauge: the tick looks for one only then.
    pub has_gauge: bool,
    /// The run's weapon (the base tree or any style's copy) names `size_stacks`: the hit path
    /// looks for a smash's stack only then.
    pub has_size_stacks: bool,
    /// The ID of each style of the weapon's expertise, in slot order; empty unless some style names
    /// a gauge (the gauge events name their style, `style_of`).
    grant_styles: Vec<ContentId>,
    /// The spirit each of those copies has (the first `spirit` kind of the style's own level and
    /// the path levels taken), at the same index; empty when no style names one.
    grant_spirits: Vec<Option<SpiritGrant>>,
    /// Some style names a spirit: the tick looks for one only then.
    pub has_spirit: bool,
    /// The counter bonus each of those copies has (the first `counter_bonus` kind of the style's
    /// own level and the path levels taken), at the same index; empty when no style names one.
    grant_counters: Vec<Option<CounterGrant>>,
    /// Some style names a counter bonus: the tick looks for one only then.
    pub has_counter_bonus: bool,
    /// The combo tempo each of those copies has (the first `combo_tempo_pct` kind of the style's
    /// own level and the path levels taken), at the same index; empty when no style names one.
    grant_tempos: Vec<Option<TempoGrant>>,
    /// Some style names a combo tempo: the tick looks for one only then.
    pub has_tempo: bool,
    /// The beat, accent and stored finisher each of those copies has (the kinds along the style's
    /// own level and the path levels taken, folded), at the same index; empty when no style names
    /// one.
    grant_beats: Vec<Option<BeatGrant>>,
    grant_accents: Vec<Option<AccentGrant>>,
    grant_storeds: Vec<Option<StoredGrant>>,
    /// The base weapon's songs, folded (none when its base tree names none).
    songs: Option<SongsGrant>,
    /// The marks each copy has (the `mark_cap` and `mark_spread` kinds along the path, folded), at
    /// the same index as the grants; empty when no style names one.
    grant_marks: Vec<Option<MarkGrant>>,
    pub has_marks: bool,
    /// The segment burst each of those copies has (the `segment_burst` kinds along the path,
    /// folded), at the same index; empty when no style names one.
    grant_segments: Vec<Option<SegmentGrant>>,
    pub has_segments: bool,
    /// The base weapon's ride, folded; none for a base tree that names none. Read by no rule yet.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    ride: Option<RideGrant>,
    /// The ride bonus each of those copies has (the `ride` kinds along the path, folded), at the
    /// same index; empty when no style names one. Read by no rule yet.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    grant_ride_bonuses: Vec<Option<RideBonusGrant>>,
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub has_ride_bonus: bool,
    /// The drag each of those copies has (the `drag` kinds along the path, folded), at the same
    /// index; empty when no style names one. Read by no rule yet.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    grant_drags: Vec<Option<DragGrant>>,
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub has_drags: bool,
    /// The base weapon's element cycle, folded; none for a base tree that names none. Read by no
    /// rule yet.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    element_cycle: Option<ElementCycleGrant>,
    /// The element grant each of those copies has (the `element_of` kinds along the path,
    /// folded), at the same index; empty when no style names one. Read by no rule yet.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    grant_element_ofs: Vec<Option<ElementOfGrant>>,
    /// The reaction grant each of those copies has (the reaction kinds along the path, folded), at
    /// the same index; empty when no style names one. Read by no rule yet.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    grant_reactions: Vec<Option<ReactionGrant>>,
    /// The Starfall grant each of those copies has (the `crescendo` and `smash_linger` kinds
    /// along the path, folded), at the same index; empty when no style names one. Read by no rule
    /// yet.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    grant_starfalls: Vec<Option<StarfallGrant>>,
    /// Some style folds to a Starfall grant: one bool test before the lookup.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub has_starfall: bool,
    /// Some style folds to a reaction grant: one bool test before the lookup.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub has_reactions: bool,
    /// Some style folds to an element grant: one bool test before the lookup.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub has_element_of: bool,
    /// Some style names a beat, an accent or a stored finisher: one bool test each.
    pub has_beat: bool,
    pub has_accent: bool,
    pub has_stored: bool,
    /// The encore each of those copies has (the `encore` kinds along the style's own level and the
    /// path levels taken, folded), at the same index; empty when no style names one.
    grant_encores: Vec<Option<EncoreGrant>>,
    /// Some style names an encore: the view looks for one only then.
    pub has_encore: bool,
    /// The knockdown steps, down bonus and smash damage percent each of those copies has (the
    /// `knockdown_steps`, `down_bonus_pct` and `smash_damage_pct` kinds along the style's own
    /// level and the path levels taken, folded), at the same index; empty when no style names one.
    grant_downs: Vec<Option<DownGrant>>,
    /// Some style names knockdown steps, a down bonus or a smash percent: the hit and the swing
    /// look for one only then.
    pub has_down_grant: bool,
    /// The cull each of those copies has (the `cull` kinds along the style's own level and the
    /// path levels taken, folded), at the same index; empty when no style names one.
    grant_culls: Vec<Option<CullGrant>>,
    /// Some style names a cull: a combo hit on an enemy looks for one only then.
    pub has_cull: bool,
    /// The base weapon or a style's copy names the smash effect `harvest`: a kill by a smash
    /// looks for the soul only then.
    pub has_harvest: bool,
    /// Some style's counter bonus names `harvest_on_kill`: a kill by a taken counter's step looks
    /// for the soul only then.
    pub has_harvest_on_kill: bool,
    /// The status applications and tunes each of those copies has (the `status_apply` and
    /// `status_tune` kinds along the path, folded against the statuses table), at the same index;
    /// empty when no style names one.
    grant_statuses: Vec<Option<StatusGrant>>,
    /// Some style names a status kind: a rule reads the grant only then.
    pub has_status_row: bool,
    /// The content rows of the statuses table (empty when the pack names none).
    pub status_table: StatusTable,
    /// The table holds a content row and this run can put one on a foe (a style's status or mark
    /// kind, an `apply_row` smash on the weapon or a granted copy): the pulse pass and a hit's row
    /// lookups run only then. A new path that applies a row extends the rule in `World::compile`. The
    /// death queue and the spread read the table unflagged: they act on a slot a foe already holds.
    pub has_status_table: bool,
    /// The area bonus each of those copies has (the `area_bonus` kinds along the style's own level
    /// and the path levels taken, folded), at the same index; empty when no style names one.
    grant_areas: Vec<Option<AreaGrant>>,
    /// Some style names an area bonus: a lingering area looks for one only then.
    pub has_area: bool,
    /// The giant trigger each of those copies has (the first `giant_trigger` kind of the style's
    /// own level and the path levels taken), at the same index; empty when no style names one.
    grant_triggers: Vec<Option<TriggerGrant>>,
    /// The end ring of each of those copies whose trigger names `end_ring` and whose style has a
    /// gauge whose smash has an `active` phase, at the same index: that first active phase alone.
    /// Filled by `compile_rings`, after every other attack is compiled; empty until then.
    grant_rings: Vec<Option<AttackRef>>,
    /// Some style names a giant trigger: the tick looks for one only then.
    pub has_trigger: bool,
    /// Some style's giant trigger names its own `rally`.
    has_trigger_rally: bool,
    /// The breaker each of those copies has (the `breaker` kinds of the style's own level and the
    /// path levels taken, folded in path order), at the same index; empty when no style names one.
    grant_breakers: Vec<Option<BreakerGrant>>,
    /// Some style names a breaker: the hit pass looks for one only then.
    pub has_breaker: bool,
    /// The orb break each of those copies has (the first `repeat_breaks_orbs` kind of the style's
    /// own level and the path levels taken), at the same index; empty when no style names one.
    grant_repeat_breaks: Vec<Option<OrbBreakGrant>>,
    /// Some style names the kind: the deal of a repeat looks for the grant only then.
    pub has_repeat_break: bool,
    /// The poise damage each of those copies gives its repeats (the first `repeat_poise` kind of
    /// the style's own level and the path levels taken), at the same index; empty when no style
    /// names one.
    grant_repeat_poises: Vec<Option<u32>>,
    /// Some style names the kind: the deal of a repeat looks for the grant only then.
    pub has_repeat_poise: bool,
    /// Whether each of those copies names `repeat_size_stack`, at the same index; empty when no
    /// style does.
    grant_repeat_size_stacks: Vec<bool>,
    /// Some style names the rider: a repeat's deal looks for the grant only then.
    pub has_repeat_size_stack: bool,
}

/// The places of a style's path (0 to 3 taken): the copies of one style.
pub(super) const PATH_PLACES: usize = 4;

/// A player's size stacks as they play now: the weapon's numbers with the spirit's effects
/// folded in, and the stacks one hit adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SizeNumbers {
    pub pct_per_stack: u32,
    pub max_stacks: u32,
    pub ticks: u32,
    pub per_hit: u32,
}

impl SizeNumbers {
    /// These numbers with one spirit level's size effects folded in, each held to its bound: the
    /// cap adds to the weapon's, the length grows by a percent (floored), a hit adds the level's
    /// stacks (one when it names none).
    fn with_spirit(mut self, fx: &grants::SpiritFx) -> SizeNumbers {
        let top = u32::from(crate::limits::MAX_SIZE_STACKS);
        self.max_stacks = self.max_stacks.saturating_add(fx.size_stack_cap).min(top);
        let grown = u64::from(self.ticks) * u64::from(fx.size_stack_ticks_pct) / 100;
        self.ticks = u32::try_from(u64::from(self.ticks) + grown)
            .unwrap_or(u32::MAX)
            .min(u32::from(crate::limits::MAX_SIZE_TICKS));
        if fx.size_stacks_per_hit > 0 {
            self.per_hit = fx.size_stacks_per_hit.min(top);
        }
        self
    }
}

impl World {
    /// The main character's weapon: the file's definition, or the stage's inline one.
    pub fn weapon(&self) -> Option<&Weapon> {
        self.weapon.as_ref()
    }

    /// The numbers of player `me`'s size stacks: the weapon's `size_stacks` as the base tree or
    /// the style's copy names them. The one place the cap, the length and the stacks a hit adds
    /// are read: the add, the timer, the clamp and the widening all call it.
    pub(crate) fn size_stacks_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<SizeNumbers> {
        let base = self.weapon_of(s, me)?.size_stacks?;
        let mut n = SizeNumbers {
            pct_per_stack: base.pct_per_stack,
            max_stacks: base.max_stacks,
            ticks: base.ticks,
            per_hit: 1,
        };
        if self.has_spirit {
            let level = s.players[me].combat.spirit_level;
            if let Some(fx) = self.spirit_of(s, me).and_then(|g| g.fx(level)) {
                n = n.with_spirit(fx);
            }
        }
        Some(n)
    }

    /// The weapon player `me` plays now: the base tree, or the copy with the grants of the style
    /// chosen and the places of its path taken (ADR-SIM-9 point 3), read from the recorded style
    /// and path, so no state or input is added. One branch for a run with no grant.
    pub(crate) fn weapon_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&Weapon> {
        if self.grant_weapons.is_empty() {
            return self.weapon();
        }
        let granted = self
            .grant_slot(s, me)
            .and_then(|at| self.grant_weapons.get(at)?.as_ref());
        granted.or_else(|| self.weapon())
    }

    /// Where the style player `me` holds and the places of its path taken put it in the grant
    /// lists (`style * PATH_PLACES + taken`), read from the recorded style and path, so no state
    /// or input is added. Under `try_styles` the path is the log of the picks, not upgrades
    /// taken: the style's own grants only (ADR-SIM-9 point 3).
    fn grant_slot(&self, s: &super::state::State, me: PlayerIdx) -> Option<usize> {
        let g = s.players.career(me).expertise.as_ref()?;
        let style = usize::from(g.style?);
        let taken = if self.try_styles {
            0
        } else {
            g.path.len().min(PATH_PLACES - 1)
        };
        Some(style * PATH_PLACES + taken)
    }

    /// The weapon gauge player `me`'s style gives, read from the same slot as `weapon_of`; none
    /// after one bool test for a run that names no gauge.
    pub(crate) fn gauge_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&Gauge> {
        if !self.has_gauge {
            return None;
        }
        self.grant_gauges.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The ID of the style player `me` holds, as `ExpertiseView.style` names it, read from the
    /// recorded style; none after one bool test for a run that names no gauge, which is the only
    /// reader. Cold: the gauge events call it.
    pub(crate) fn style_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&ContentId> {
        if !self.has_gauge {
            return None;
        }
        let style = s.players.career(me).expertise.as_ref()?.style?;
        self.grant_styles.get(usize::from(style))
    }

    /// The spirit player `me`'s style gives, read from the same slot as `weapon_of`; none after
    /// one bool test for a run that names no spirit.
    pub(crate) fn spirit_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&SpiritGrant> {
        if !self.has_spirit {
            return None;
        }
        self.grant_spirits.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The counter bonus player `me`'s style gives, read from the same slot as `weapon_of`; none
    /// after one bool test for a run that names no counter bonus.
    pub(crate) fn counter_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&CounterGrant> {
        if !self.has_counter_bonus {
            return None;
        }
        self.grant_counters.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The combo tempo player `me`'s style gives, read from the same slot as `weapon_of`; none
    /// after one bool test for a run that names no combo tempo.
    pub(crate) fn tempo_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&TempoGrant> {
        if !self.has_tempo {
            return None;
        }
        self.grant_tempos.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The beat player `me`'s style gives; none after one bool test for a run that names none.
    pub(crate) fn beat_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&BeatGrant> {
        if !self.has_beat {
            return None;
        }
        self.grant_beats.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The accent player `me`'s style gives; none after one bool test for a run that names none.
    pub(crate) fn accent_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&AccentGrant> {
        if !self.has_accent {
            return None;
        }
        self.grant_accents.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The base weapon's songs, folded; none for a base tree that names none.
    pub(crate) fn songs(&self) -> Option<&SongsGrant> {
        self.songs.as_ref()
    }

    /// The base weapon's ride, folded; none for a base tree that names none.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub(crate) fn ride(&self) -> Option<&RideGrant> {
        self.ride.as_ref()
    }

    /// The ride bonus player `me`'s style gives; none after one bool test for a run that names
    /// none.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub(crate) fn ride_bonus_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&RideBonusGrant> {
        if !self.has_ride_bonus {
            return None;
        }
        self.grant_ride_bonuses
            .get(self.grant_slot(s, me)?)?
            .as_ref()
    }

    /// The base weapon's element cycle, folded; none for a base tree that names none.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub(crate) fn element_cycle(&self) -> Option<&ElementCycleGrant> {
        self.element_cycle.as_ref()
    }

    /// The element grant player `me`'s style gives; none after one bool test for a run that names
    /// none.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub(crate) fn element_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&ElementOfGrant> {
        if !self.has_element_of {
            return None;
        }
        self.grant_element_ofs
            .get(self.grant_slot(s, me)?)?
            .as_ref()
    }

    /// The reaction grant player `me`'s style gives; none after one bool test for a run that names
    /// none.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub(crate) fn reaction_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&ReactionGrant> {
        if !self.has_reactions {
            return None;
        }
        self.grant_reactions.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The Starfall grant player `me`'s style gives; none after one bool test for a run that names
    /// none.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub(crate) fn starfall_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&StarfallGrant> {
        if !self.has_starfall {
            return None;
        }
        self.grant_starfalls.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The drag player `me`'s style gives; none after one bool test for a run that names none.
    #[cfg_attr(not(test), expect(dead_code, reason = "read when its rule ships"))]
    pub(crate) fn drag_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&DragGrant> {
        if !self.has_drags {
            return None;
        }
        self.grant_drags.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The marks player `me`'s style gives; none after one bool test for a run that names none.
    pub(crate) fn mark_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&MarkGrant> {
        if !self.has_marks {
            return None;
        }
        self.grant_marks.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The segment burst player `me`'s style gives; none after one bool test for a run that names
    /// none.
    pub(crate) fn segment_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&SegmentGrant> {
        if !self.has_segments {
            return None;
        }
        self.grant_segments.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The stored finisher player `me`'s style gives; none after one bool test for a run that
    /// names none.
    pub(crate) fn stored_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&StoredGrant> {
        if !self.has_stored {
            return None;
        }
        self.grant_storeds.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The encore player `me`'s style gives, read from the same slot as `weapon_of`; none after
    /// one bool test for a run that names no encore. The window's rule and the HUD's length read
    /// the same grant.
    pub(crate) fn encore_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&EncoreGrant> {
        if !self.has_encore {
            return None;
        }
        self.grant_encores.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The knockdown steps and down bonus player `me`'s style gives, read from the same slot as
    /// `weapon_of`; none after one bool test for a run that names none.
    pub(crate) fn down_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&DownGrant> {
        if !self.has_down_grant {
            return None;
        }
        self.grant_downs.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The status applications and tunes player `me`'s style gives, read from the same slot as
    /// `weapon_of`; none after one bool test for a run that names none.
    pub(crate) fn status_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&StatusGrant> {
        if !self.has_status_row {
            return None;
        }
        self.grant_statuses.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The cull player `me`'s style gives, read from the same slot as `weapon_of`; none after one
    /// bool test for a run that names none.
    pub(crate) fn cull_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&CullGrant> {
        if !self.has_cull {
            return None;
        }
        self.grant_culls.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The area bonus player `me`'s style gives, read from the same slot as `weapon_of`; none
    /// after one bool test for a run that names no area bonus.
    pub(crate) fn area_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&AreaGrant> {
        if !self.has_area {
            return None;
        }
        self.grant_areas.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// Whether any rally rule exists in this run: the rules name one, or a giant trigger carries
    /// its own. A run with neither skips every rally site.
    #[inline]
    pub(crate) fn has_rally(&self) -> bool {
        self.tuning.rally.is_some() || self.has_trigger_rally
    }

    /// The rally `me`'s running giant trigger carries, none while no trigger runs or it names none.
    /// One bool test for a run whose triggers carry none.
    pub(crate) fn trigger_rally_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<RallyGrant> {
        if !self.has_trigger_rally || s.players[me].combat.giant_trigger == 0 {
            return None;
        }
        self.trigger_of(s, me)?.rally
    }

    /// The giant trigger player `me`'s style gives, read from the same slot as `weapon_of`; none
    /// after one bool test for a run that names no giant trigger.
    pub(crate) fn trigger_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&TriggerGrant> {
        if !self.has_trigger {
            return None;
        }
        self.grant_triggers.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The end ring player `me`'s giant trigger plays when it runs out: the first active phase of
    /// the style's full-gauge smash, read from the same slot as `trigger_of`; none when the trigger
    /// does not name `end_ring` or the smash has no active phase.
    pub(crate) fn ring_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<&AttackRef> {
        if !self.has_trigger {
            return None;
        }
        self.grant_rings.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// Derives and compiles each end ring: the first `active` phase of the copy's full-gauge
    /// smash as compiled (the same phases `AttackKeys::compile` takes apart), alone. Run last by
    /// `compile_run`, after the runes, so no other attack's index moves.
    pub(super) fn compile_rings(&mut self) -> Result<(), Issue> {
        if !self.grant_triggers.iter().flatten().any(|g| g.end_ring) {
            return Ok(());
        }
        let mut rings = vec![None; self.grant_triggers.len()];
        for (i, ring) in rings.iter_mut().enumerate() {
            let named = self.grant_triggers[i].as_ref().is_some_and(|g| g.end_ring);
            let gauge = self.grant_gauges.get(i).and_then(Option::as_ref);
            let (true, Some(gauge)) = (named, gauge) else {
                continue;
            };
            let crate::expertise::GaugeSpend::FullSmash { attack } = &gauge.spend;
            let first = crate::presets::phases(attack, &self.attack_presets)
                .and_then(|p| p.iter().find(|p| p.kind == PhaseKind::Active).cloned());
            *ring = first.map(|p| AttackRef::Inline(vec![p]));
        }
        for ring in rings.iter().flatten() {
            self.compile_attack(ring, None)?;
        }
        self.grant_rings = rings;
        Ok(())
    }

    /// The breaker player `me`'s style gives, read from the same slot as `weapon_of`; none after
    /// one bool test for a run that names no breaker.
    pub(crate) fn breaker_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&BreakerGrant> {
        if !self.has_breaker {
            return None;
        }
        self.grant_breakers.get(self.grant_slot(s, me)?)?.as_ref()
    }

    /// The orb break player `me`'s style gives its repeats, read from the same slot as
    /// `weapon_of` at the deal (a repeat queued before a pick and dealt after reads the new grant:
    /// a repeat lasts at most 120 ticks and a pick is a UI action); none after one bool test for
    /// a run that names no such kind.
    pub(crate) fn repeat_break_of(
        &self,
        s: &super::state::State,
        me: PlayerIdx,
    ) -> Option<&OrbBreakGrant> {
        if !self.has_repeat_break {
            return None;
        }
        self.grant_repeat_breaks
            .get(self.grant_slot(s, me)?)?
            .as_ref()
    }

    /// The poise damage player `me`'s style gives its repeats, read from the same slot as
    /// `weapon_of` at the deal (as `repeat_break_of`); none after one bool test for a run that
    /// names no such kind.
    pub(crate) fn repeat_poise_of(&self, s: &super::state::State, me: PlayerIdx) -> Option<u32> {
        if !self.has_repeat_poise {
            return None;
        }
        self.grant_repeat_poises
            .get(self.grant_slot(s, me)?)
            .copied()
            .flatten()
    }

    /// Whether player `me`'s style lets its repeats add a size stack, read from the same slot as
    /// `weapon_of` at the deal (as `repeat_break_of`); false after one bool test for a run that
    /// names no such rider.
    pub(crate) fn repeat_stack_of(&self, s: &super::state::State, me: PlayerIdx) -> bool {
        self.has_repeat_size_stack
            && self
                .grant_slot(s, me)
                .and_then(|at| self.grant_repeat_size_stacks.get(at))
                .copied()
                .unwrap_or(false)
    }

    /// Every full-gauge attack, for the attack table.
    pub(super) fn granted_gauges(&self) -> impl Iterator<Item = &Gauge> {
        self.grant_gauges.iter().flatten()
    }

    /// Every copy of the weapon with a style's grants, for the attack table.
    pub(super) fn granted_weapons(&self) -> impl Iterator<Item = &Weapon> {
        self.grant_weapons.iter().flatten()
    }

    /// Compiles `attack` unless the run has it already, and returns its index.
    pub fn compile_attack(
        &mut self,
        attack: &AttackRef,
        colour: Option<ThreatColourIndex>,
    ) -> Result<AttackIndex, Issue> {
        let index = self.attack_keys.compile(
            &mut self.attacks,
            &mut self.emitters,
            &self.attack_presets,
            attack,
            colour,
        )?;
        self.has_dash |= self.attacks[usize::from(index.0)]
            .phases
            .iter()
            .any(|p| p.dash.is_some());
        self.has_advance |= self.attacks[usize::from(index.0)]
            .phases
            .iter()
            .any(|p| p.advance.is_some());
        Ok(index)
    }

    /// The index of `attack`, which the run compiled when it started.
    pub fn attack_index(
        &self,
        attack: &AttackRef,
        colour: Option<ThreatColourIndex>,
    ) -> AttackIndex {
        self.attack_keys
            .find(attack, colour)
            .expect("every attack a run can start was compiled")
    }

    pub fn boss(&self, index: BossIndex) -> &BossDef {
        &self.bosses[usize::from(index.0)]
    }

    /// The definition the boss `boss` summons in rule `rule` of phase `phase`.
    pub fn boss_summon(&self, boss: BossIndex, phase: u32, rule: u32) -> DefIndex {
        self.boss(boss)
            .summons
            .iter()
            .find(|(p, r, _)| *p == phase && *r == rule)
            .map(|(_, _, d)| *d)
            .expect("a boss summon names the summon rule that made it")
    }
}

impl World {
    /// The attack whose phases carry `program`, for the hit event to name.
    pub(crate) fn attack_of(&self, program: ProgramIndex) -> Option<AttackIndex> {
        let at = self
            .attacks
            .iter()
            .position(|a| a.programs.contains(&program))?;
        u16::try_from(at).ok().map(AttackIndex)
    }

    /// The place, counted from 1, of `bleed`'s row in `repeat_bleeds`; 0 for no bleed, and for a
    /// row the table lacks (a repeat then bleeds nothing: fail closed).
    pub(crate) fn repeat_bleed_index(&self, bleed: Option<RepeatBleed>) -> u8 {
        bleed
            .and_then(|b| self.repeat_bleeds.iter().position(|r| *r == b))
            .and_then(|i| u8::try_from(i + 1).ok())
            .unwrap_or(0)
    }
}

#[cfg(test)]
impl World {
    /// Gives the styles these area grants, one per style and path place, for a unit test.
    pub(crate) fn set_area_grants(&mut self, grants: Vec<Option<AreaGrant>>) {
        self.has_area = grants.iter().any(Option::is_some);
        self.grant_areas = grants;
    }

    /// A run of `stage` for a unit test.
    pub fn for_test(stage: Stage) -> World {
        let kinds = KindTable::of_stage(&stage).unwrap();
        World::new(stage, None, &kinds, RunContent::bundled()).unwrap()
    }
}

impl Deref for World {
    type Target = Stage;

    fn deref(&self) -> &Stage {
        &self.stage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::behaviour::Agent;
    use crate::rules::Rules;
    use crate::run_content::RunContent;
    use crate::sim::state::AgentSource;

    #[test]
    fn a_run_with_more_than_u16_max_definitions_is_refused() {
        let stage = RunContent::bundled().trial().clone();
        let kinds = KindTable::of_stage(&stage).unwrap();
        let agent = stage.waves[0].enemy.clone();
        let mut defs = AgentDefs::default();
        for i in 0..=u16::MAX {
            assert_eq!(
                defs.push(
                    &kinds,
                    &agent,
                    AgentSource::Wave,
                    false,
                    &ThreatColours::default(),
                )
                .unwrap(),
                DefIndex(i)
            );
        }
        let refused = defs
            .push(
                &kinds,
                &agent,
                AgentSource::Wave,
                false,
                &ThreatColours::default(),
            )
            .unwrap_err();
        assert!(refused.message.contains("65535"), "{refused:?}");
    }

    #[test]
    fn the_party_damage_table_reaches_the_tuning() {
        assert_eq!(
            World::for_test(RunContent::bundled().trial().clone())
                .tuning
                .party_damage_pct,
            [100, 100, 100]
        );
        let mut v: serde_json::Value =
            serde_json::from_slice(crate::pack::ContentFiles::bundled_file("rules")).unwrap();
        v["party_damage_pct"] = serde_json::json!([100, 60, 30]);
        let rules =
            Rules::parse(v.to_string().as_bytes(), crate::version::Versions::CURRENT).unwrap();
        assert_eq!(Tuning::of(&rules).party_damage_pct, [100, 60, 30]);
    }

    fn agent_of(movement: serde_json::Value, rules: serde_json::Value) -> Agent {
        serde_json::from_value(serde_json::json!({
            "base": "bat", "hp": 10, "radius": 2048, "movement": movement, "rules": rules }))
        .unwrap()
    }

    #[test]
    fn only_a_free_mover_without_a_move_to_rule_roams() {
        use serde_json::json;
        let at = json!({ "x": 0, "y": 0 });
        let free = [
            json!({ "type": "follow", "distance": 0 }),
            json!({ "type": "orbit", "radius": 1000 }),
            json!({ "type": "straight", "vx": 0, "vy": 0 }),
        ];
        for m in free {
            assert!(roams(&agent_of(m, json!([]))), "free mover");
        }
        let anchored = [
            json!({ "type": "hold", "at": at }),
            json!({ "type": "flee_when_disturbed", "disturb_radius": 1, "speed": 1,
                    "leave_after_ticks": 1 }),
        ];
        for m in anchored {
            assert!(!roams(&agent_of(m, json!([]))), "anchored mover");
        }
        let move_to = json!([{ "when": { "type": "always" }, "target": "self",
            "do": { "type": "move_to", "to": at, "ticks": 5 }, "cooldown_ticks": 0 }]);
        let straight = json!({ "type": "straight", "vx": 0, "vy": 0 });
        assert!(!roams(&agent_of(straight, move_to)), "a move_to rule");
    }

    #[test]
    fn leash_eligible_by_source_and_owner() {
        use serde_json::json;
        let still = || agent_of(json!({ "type": "straight", "vx": 0, "vy": 0 }), json!([]));
        let held = agent_of(
            json!({ "type": "hold", "at": { "x": 0, "y": 0 } }),
            json!([]),
        );
        assert!(leash_eligible(&still(), AgentSource::Wave, false));
        assert!(!leash_eligible(&held, AgentSource::Wave, false));
        assert!(leash_eligible(&still(), AgentSource::Summoned, false));
        assert!(!leash_eligible(&still(), AgentSource::Summoned, true));
        assert!(!leash_eligible(&still(), AgentSource::Guardian, true));
        assert!(!leash_eligible(&still(), AgentSource::Escort, true));
        assert!(!leash_eligible(&still(), AgentSource::BossRule, true));
        assert!(!leash_eligible(&still(), AgentSource::Companion, false));
    }
}
