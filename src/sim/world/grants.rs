//! The style grants: the grant types, their compilers and their folds.

use super::PATH_PLACES;

use crate::expertise::CounterEffect;
use crate::expertise::Gauge;
use crate::expertise::MAX_ORB_BREAK_PCT;
use crate::expertise::MAX_SPIRIT_BLEED_STACKS;
use crate::expertise::SpiritEffect;
use crate::expertise::StyleKind;
use crate::expertise::TempoEffect;
use crate::expertise::TriggerEffect;
use crate::fixed::Fx;
use crate::limits::MAX_ACCENT_EVERY;
use crate::limits::MAX_ADVANCE_DISTANCE;
use crate::limits::MAX_COUNTER_WINDOW_TICKS;
use crate::limits::MAX_CYCLE_LEN;
use crate::limits::MAX_GAUGE_DAMAGE_PCT;
use crate::limits::MAX_PCT;
use crate::limits::MAX_SIZE_STACKS;
use crate::limits::MAX_SONG_TICKS;
use crate::limits::MAX_SPIRIT_DECAY_TICKS;
use crate::limits::MAX_SPIRIT_LEVEL;
use crate::limits::MAX_STORED_SLOTS;
use crate::limits::MAX_TEMPO_STACKS;
use crate::limits::MAX_TRIGGER_TICKS;
use crate::limits::MAX_WEAPON_GAUGE;
use crate::run_content::RunContent;
use crate::run_stats::MAX_ATTACK_SPEED_PCT;
use crate::validate::limits::{MAX_COMBO_DEPTH, MAX_POISE_DAMAGE};
use crate::weapon::RepeatBleed;
use crate::weapon::Weapon;
use crate::weapon::WeaponRef;

/// A style's orb break resolved once: the chance in percent and the radius round what a repeat
/// strikes, inside their caps (ADR-SVC-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OrbBreakGrant {
    pub chance_pct: u8,
    pub radius: Fx,
}

/// A style's breaker resolved once: a factor in percent on the stagger fills, on the poise damage
/// of the combo hits and on a smash's damage on a boss part (each 100: none), and the burst round
/// a target the player staggers, every number inside its cap (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BreakerGrant {
    pub stagger_pct: u32,
    pub poise_pct: u32,
    pub part_break_pct: u32,
    /// A factor on the ticks of a stagger the player causes (100: none).
    pub stagger_ticks_pct: u32,
    pub burst: Option<BurstGrant>,
}

/// A stagger burst resolved once: its radius, the damage a percent of the staggering hit's (0:
/// none), a stun in ticks (0: none) and whether it knocks down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BurstGrant {
    pub radius: i32,
    pub damage_pct: u32,
    pub stun_ticks: u32,
    pub knock_down: bool,
}

/// A style's giant trigger resolved once: how long the state runs and each effect folded into its
/// field (0 where it has none, 100 for the rally factor), every number inside its cap (ADR-SVC-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TriggerGrant {
    pub ticks: u16,
    pub range_pct: u32,
    pub smash_pct: u32,
    pub rally_pct: u32,
    pub super_armour: bool,
    pub hold_move_pct: u32,
    /// The trigger names `end_ring`: its end plays the ring `World::ring_of` holds.
    pub end_ring: bool,
    /// Added attack speed percent while the state runs, 0 for none, held to
    /// `MAX_ATTACK_SPEED_PCT`.
    pub speed_pct: u32,
    /// A harvest's extension and its ceiling, both ticks held to `MAX_HARVEST_EXTEND_TICKS`.
    pub harvest_extend: Option<(u16, u16)>,
    /// The state's own rally.
    pub rally: Option<RallyGrant>,
    /// The factor on a soul's heal, 100 when unnamed.
    pub soul_heal_pct: u32,
    /// What starts the state.
    pub start: crate::expertise::TriggerStart,
}

/// A giant trigger's own rally, every number inside its cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RallyGrant {
    pub add_pct: u32,
    pub ticks: u16,
    pub regain_pct: u32,
}

/// A style's encore resolved once: the step it names, the presses it skips, the whole length of
/// its window, the speed and the wave presses it gives, each inside its cap (ADR-SVC-1). The
/// window's rule and the HUD's length read the same fold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EncoreGrant {
    /// The step whose last active phase end opens the window.
    pub step: crate::expertise::StepRef,
    /// The A presses the first combo of the window starts with: 1 to `MAX_COMBO_DEPTH - 2`.
    pub skip_presses: u8,
    pub ticks: u32,
    /// The attack speed percent the window adds, held to `MAX_ATTACK_SPEED_PCT`.
    pub speed_pct: u32,
    /// The presses a smash wave counts more in the window, 0 for none, held to
    /// `MAX_COUNTED_PRESSES`.
    pub wave_presses: u32,
}

/// A style's knockdown steps, down bonus and smash damage resolved once, every number inside its
/// cap (ADR-SVC-1): the steps that knock down, how long the knockdown's `vulnerable` outlasts it,
/// the steps that hit a downed foe a second time and at what percent, the style's own down bonus
/// and the percent of its smash swings' damage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DownGrant {
    /// Every `knockdown_steps` entry along the style's own level and the places taken, in order.
    pub steps: Vec<crate::expertise::StepRef>,
    /// Ticks the knockdown's `vulnerable` outlasts the knockdown, 0 for none.
    pub vulnerable_after: u32,
    /// The steps whose hits deal a second hit on a downed foe (a subset of `steps`).
    pub second_hit_steps: Vec<crate::expertise::StepRef>,
    /// The percent of the swing's damage the second hit deals, 0 with no second hit.
    pub second_pct: u32,
    /// The style's own down bonus, replacing the rules'; `None` keeps the rules'.
    pub down_bonus_pct: Option<u32>,
    /// The style's smash damage percent, taken as a combo smash swing starts; `None` is 100.
    pub smash_pct: Option<u32>,
}

/// A style's cull resolved once, every number inside its bound (ADR-SVC-1): the share below which
/// a selected hit finishes a regular enemy, the steps and the full-gauge attack that select, and
/// the five effects, each unset until a level names it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CullGrant {
    /// The share, `None` until a level names one (the validator requires it at the first).
    pub threshold: Option<crate::expertise::CullThreshold>,
    /// Every `steps` selector along the style's own level and the places taken, in order.
    pub steps: Vec<crate::expertise::StepRef>,
    /// The full-gauge attack's hits are selected: stays on once any level names it.
    pub full_gauge: bool,
    /// An elite below `.0` percent of its maximum takes `.1` percent more.
    pub elite_bonus: Option<(u32, u32)>,
    /// The full-gauge attack's percent more on a vulnerable elite.
    pub x_elite_pct: Option<u32>,
    /// The percent of the bar a culled kill adds to the killer's gauge.
    pub gauge_fill_pct: Option<u32>,
    /// The full-gauge attack's share on a vulnerable regular enemy, when larger.
    pub x_vulnerable_pct: Option<u32>,
    /// A culled kill marks the enemies within `.0` px vulnerable at `.1` percent for `.2` ticks.
    pub kill_vulnerable: Option<(u32, u32, u32)>,
}

/// A style's area bonus resolved once: the percent more ticks and more reach for the lingering
/// areas the style's player opens (0: none) and the chance those areas fire a ready on-hit rune
/// (`None` keeps each area's own), every number inside its cap (ADR-SVC-1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AreaGrant {
    pub ticks_pct: u32,
    pub range_pct: u32,
    pub proc_pct: Option<u32>,
}

/// A style's combo tempo resolved once: the most stacks, each stack's attack speed and whether a
/// full-stack smash keeps them, every number inside its cap (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TempoGrant {
    pub max_stacks: u8,
    pub speed_pct: u32,
    pub keep_on_smash: bool,
    /// Full stacks in a held hold are super armour, and only that armour shelters the stacks.
    pub hold_armour: bool,
    /// Percent added to the range of every attack the combo starts while the stacks are full, 0
    /// where no level names it.
    pub range_pct_at_full: u32,
    /// A combo that ends on a full-stack smash leaves the stacks at a reset that is not the window
    /// running out (`player::tempo_carries`).
    pub carry_at_full: bool,
    /// A stack comes only from an on-beat step (`player::tempo_from_hits`).
    pub on_beat_only: bool,
}

/// A style's beat resolved once: the latest naming's numbers and each effect folded into its field,
/// every number inside its cap (ADR-SVC-1). The rules read all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BeatGrant {
    pub period: u16,
    pub window: u16,
    pub snap: u16,
    pub on_beat_pct: u32,
    pub song_ticks: u16,
    pub song_below: bool,
}

/// A style's accent resolved once, every number inside its cap. The rules read all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccentGrant {
    pub every: u8,
    pub range_pct: u32,
    pub stagger_pct: u32,
    pub spin: Option<SpinGrant>,
}

/// An accent's ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpinGrant {
    pub radius_px: u32,
    pub damage_pct: u32,
    pub damage_type: crate::attack::DamageType,
}

/// A style's stored finisher resolved once: the stored step in the bit form of `StoredStep` (the
/// first press in bit 0, 1 for a smash), so a rule compares without converting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StoredGrant {
    pub path: u32,
    pub depth: u8,
    pub slots: u8,
    /// The release's counter puts a regular enemy to sleep (`stun::counter`).
    pub counter_lull: bool,
    pub song_pct: u32,
    /// A release at a full gauge also plays the soundwave (`chain::release_slot`).
    pub with_full_gauge: bool,
}

/// A style's counter bonus resolved once: the window and each effect folded into its field, 0
/// where it has none (100 for the stagger factor), every number inside its cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CounterGrant {
    pub window: u16,
    pub damage_pct: u32,
    pub stagger_pct: u32,
    pub stun_ticks: u32,
    pub advance: Fx,
    /// Give back one spent evade charge at the counter's first landed hit.
    pub refund_evade: bool,
    /// Percent of the weapon gauge's bar filled at that hit, 0 for none.
    pub gauge_fill_pct: u32,
    /// Radius (1/256 px) of the round drawn in at that hit, 0 for none.
    pub pull_round: i32,
    /// The pull's move-order duration in ticks (`pull_round` > 0), 1 to `MAX_PULL_TICKS`.
    pub pull_ticks: u32,
    /// Fill the size stacks and their timer at that hit.
    pub fill_size_stacks: bool,
    /// Radius (1/256 px) of the breakable-orb clear at that hit, 0 for none.
    pub clear_bullets: i32,
    /// Fire every on-hit rune once at that hit.
    pub fire_runes: bool,
    /// A kill by the counter's step harvests. Not a payment at the first landed hit, so not in
    /// `pays`.
    pub harvest_on_kill: bool,
}

/// A style's spirit resolved once: the countdown and, for each level, the effects folded into
/// one flat entry, every number clamped to its cap again (ADR-SVC-1, ADR-SIM-5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpiritGrant {
    /// Ticks a level lasts without a smash.
    pub decay_ticks: u16,
    /// Entry `i` is level `i + 1`'s own effects.
    pub levels: Vec<SpiritFx>,
    /// Levels one full-gauge smash raises, 1 to `MAX_SPIRIT_LEVEL`: a spirit-wide number, not a
    /// level's own.
    pub raise_per_smash: u8,
}

/// One spirit level's effects, 0 where it has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SpiritFx {
    /// Added to the attack-up percent of a combo step.
    pub damage_pct: u32,
    /// Added to the range percent of a combo step.
    pub range_pct: u32,
    /// Bleed stacks a smash hit adds on top of its own.
    pub bleed_stacks: u32,
    /// The pull a normal step's hit puts on a regular enemy, if this level names one.
    pub normal_pull: Option<crate::sim::state::Pull>,
    /// Added to the weapon's size-stack cap, held to `MAX_SIZE_STACKS` where it is read.
    pub size_stack_cap: u32,
    /// Percent added to the size stacks' length.
    pub size_stack_ticks_pct: u32,
    /// Stacks a smash step adds at its first hit, 0 where this level names none (one then).
    pub size_stacks_per_hit: u32,
    /// Percent added to Rune Haste where a rune's cooldown is set.
    pub rune_cooldown_pct: u32,
    /// Presses added to a smash's counted presses.
    pub extra_presses: u32,
    /// The steps that owe a rune fire at their first landed hit, if this level names a surge:
    /// `Some(vec![])` is "the level reached only".
    pub rune_surge: Option<Vec<crate::expertise::StepRef>>,
    /// The repeats a smash step queues at its last active phase's end, none where unnamed.
    pub smash_repeat: Vec<crate::expertise::SmashRepeat>,
    /// The percent the gauge's fills are at this level (200 is twice as fast), 0 where unnamed.
    pub gauge_fill_pct: u32,
}

impl SpiritGrant {
    /// The pull a normal step's hit puts on an enemy: the one `level` names, else the lowest
    /// level's that names one. The step was stamped at a level that named one, so a level that
    /// decayed in the middle of it pulls with the weakest numbers that could have granted the
    /// stamp, never harder than the player earned.
    pub(in crate::sim) fn normal_pull_at(&self, level: u8) -> Option<crate::sim::state::Pull> {
        self.fx(level)
            .and_then(|fx| fx.normal_pull)
            .or_else(|| self.levels.iter().find_map(|fx| fx.normal_pull))
    }

    /// The effects of `level` (1 to the top), none for level 0.
    pub fn fx(&self, level: u8) -> Option<&SpiritFx> {
        self.levels.get(usize::from(level.checked_sub(1)?))
    }
}

/// The copies of `base`, the run's weapon, for each style of the weapon's expertise that grants
/// a kind: one per number of places of its path taken (0 to 3). Empty when the weapon is not a
/// preset with expertise content or no style grants anything.
pub(super) fn grant_weapons(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<Weapon>> {
    let (WeaponRef::Preset { id, .. }, Some(base)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let grants = |s: &crate::expertise::Style| {
        !s.kinds.is_empty()
            || crate::expertise::style_levels(s)
                .into_iter()
                .any(|(_, o)| o.is_some_and(|o| !o.kinds.is_empty()))
    };
    if !expertise.styles.iter().any(grants) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(
                grants(style).then(|| crate::expertise::weapon_with_style(base, style, taken)),
            );
        }
    }
    out
}

/// Adds each distinct repeat-bleed row of the tree to `rows`, in the order first met.
pub(super) fn collect_bleeds(branches: &crate::weapon::Branches, rows: &mut Vec<RepeatBleed>) {
    for step in [false, true]
        .into_iter()
        .filter_map(|smash| branches.get(smash))
    {
        for bleed in step.repeats.iter().filter_map(|r| r.bleed) {
            if !rows.contains(&bleed) {
                rows.push(bleed);
            }
        }
        collect_bleeds(&step.next, rows);
    }
}

/// Whether `pred` holds for some step of the tree under `branches`.
pub(super) fn any_step(
    branches: &crate::weapon::Branches,
    pred: &dyn Fn(&crate::weapon::Step) -> bool,
) -> bool {
    [false, true]
        .into_iter()
        .filter_map(|smash| branches.get(smash))
        .any(|step| pred(step) || any_step(&step.next, pred))
}

/// The gauge of each style and number of places of its path taken (the same index as
/// `grant_weapons`), numbers clamped to their caps again (ADR-SVC-1). Empty when no style of the
/// weapon names one.
pub(super) fn grant_gauges(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<Gauge>> {
    grant_along(main, base, content, |grant, k| {
        if let StyleKind::Gauge(g) = k {
            gauge_fold(grant, g);
        }
    })
}

/// The kinds of a style's own level, then of each of the first `taken` places of its path, in
/// path order (ADR-SIM-9 point 3).
fn path_kinds(s: &crate::expertise::Style, taken: usize) -> impl Iterator<Item = &StyleKind> {
    let places = crate::expertise::style_levels(s)
        .into_iter()
        .take(taken)
        .filter_map(|(_, o)| o.map(|o| o.kinds.as_slice()));
    std::iter::once(s.kinds.as_slice()).chain(places).flatten()
}

/// The spirit of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `spirit` kinds of the style's own level, then of each place taken, in
/// path order, a later level's countdown and level effects replacing the earlier ones (see
/// `spirit_fold`), clamped (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_spirits(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<SpiritGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let spirit_of = |s: &crate::expertise::Style, taken: usize| {
        let mut grant: Option<SpiritGrant> = None;
        for k in path_kinds(s, taken) {
            if let StyleKind::Spirit(sp) = k {
                spirit_fold(grant.get_or_insert_with(SpiritGrant::none), sp);
            }
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(spirit_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The counter bonus of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `counter_bonus` kinds of the style's own level, then of each place
/// taken, in path order, a later level's window and effects replacing the earlier ones (see
/// `counter_fold`), clamped (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_counters(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<CounterGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let counter_of = |s: &crate::expertise::Style, taken: usize| {
        let mut grant: Option<CounterGrant> = None;
        for k in path_kinds(s, taken) {
            if let StyleKind::CounterBonus(c) = k {
                counter_fold(grant.get_or_insert_with(CounterGrant::none), c);
            }
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(counter_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The combo tempo of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `combo_tempo_pct` kinds of the style's own level, then of each place
/// taken, in path order, a later level's cap and effects replacing the earlier ones (see
/// `tempo_fold`), clamped (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_tempos(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<TempoGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let tempo_of = |s: &crate::expertise::Style, taken: usize| {
        let mut grant: Option<TempoGrant> = None;
        for k in path_kinds(s, taken) {
            if let StyleKind::ComboTempoPct(t) = k {
                tempo_fold(grant.get_or_insert_with(TempoGrant::none), t);
            }
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(tempo_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The grant of each style and number of places of its path taken (the same index as
/// `grant_weapons`): every kind of the style's own level, then of each place taken, in path order,
/// laid over by `fold`. Empty when no style of the weapon names the kind.
fn grant_along<G>(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
    fold: impl Fn(&mut Option<G>, &StyleKind),
) -> Vec<Option<G>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            let mut grant = None;
            for k in path_kinds(style, taken) {
                fold(&mut grant, k);
            }
            out.push(grant);
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The beat of each style and place of its path (see `grant_along`).
pub(super) fn grant_beats(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<BeatGrant>> {
    grant_along(main, base, content, |grant, k| {
        if let StyleKind::Beat(b) = k {
            beat_fold(grant, b);
        }
    })
}

/// The accent of each style and place of its path (see `grant_along`).
pub(super) fn grant_accents(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<AccentGrant>> {
    grant_along(main, base, content, |grant, k| {
        if let StyleKind::Accent(a) = k {
            accent_fold(grant, a);
        }
    })
}

/// The stored finisher of each style and place of its path (see `grant_along`).
pub(super) fn grant_storeds(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<StoredGrant>> {
    grant_along(main, base, content, |grant, k| {
        if let StyleKind::StoredFinisher(s) = k {
            stored_fold(grant, s);
        }
    })
}

/// `b` laid over `g`: its four numbers replace the earlier ones, each effect it lists replaces
/// the same effect, one it does not list stays, `song_below` stays on once named. The period is
/// held to 3 to `MAX_BEAT_PERIOD`, the window and the snap below half of it (ADR-SVC-1).
pub(in crate::sim) fn beat_fold(g: &mut Option<BeatGrant>, b: &crate::expertise::Beat) {
    let max = crate::expertise::MAX_BEAT_PERIOD;
    let period = b.period_ticks.clamp(3, max);
    let half = ((period - 1) / 2).max(1);
    let grant = g.get_or_insert(BeatGrant {
        period: 3,
        window: 1,
        snap: 0,
        on_beat_pct: 1,
        song_ticks: 0,
        song_below: false,
    });
    grant.period = u16::try_from(period).unwrap_or(u16::MAX);
    grant.window = u16::try_from(b.window_ticks.clamp(1, half)).unwrap_or(u16::MAX);
    grant.snap = u16::try_from(b.snap_ticks.min(half)).unwrap_or(u16::MAX);
    grant.on_beat_pct = b.on_beat_pct.clamp(1, MAX_PCT);
    for e in b.effects.iter().take(crate::expertise::MAX_BEAT_EFFECTS) {
        match e {
            crate::expertise::BeatEffect::SongTicks { ticks } => {
                grant.song_ticks = u16::try_from((*ticks).min(u32::from(MAX_SONG_TICKS)))
                    .unwrap_or(MAX_SONG_TICKS);
            }
            crate::expertise::BeatEffect::SongBelow {} => grant.song_below = true,
        }
    }
}

/// `a` laid over `g`: its numbers replace the earlier ones, its `spin` replaces the earlier ring,
/// every number inside its cap.
pub(in crate::sim) fn accent_fold(g: &mut Option<AccentGrant>, a: &crate::expertise::Accent) {
    let grant = g.get_or_insert(AccentGrant {
        every: 2,
        range_pct: 0,
        stagger_pct: 0,
        spin: None,
    });
    grant.every = u8::try_from(a.every.clamp(2, u32::from(MAX_ACCENT_EVERY))).unwrap_or(2);
    grant.range_pct = a.range_pct.min(crate::rewards::MAX_RANGE_PCT);
    grant.stagger_pct = a.stagger_pct.min(MAX_PCT);
    for e in a.effects.iter().take(crate::expertise::MAX_ACCENT_EFFECTS) {
        let crate::expertise::AccentEffect::Spin {
            radius_px,
            damage_pct,
            damage_type,
        } = e;
        grant.spin = Some(SpinGrant {
            radius_px: (*radius_px).min(crate::rewards::MAX_BURST_RADIUS_PX),
            damage_pct: (*damage_pct).min(MAX_PCT),
            damage_type: *damage_type,
        });
    }
}

/// A path of presses in the bit form of `StoredStep`: the first press in bit 0, 1 for a smash,
/// and its depth, both held to `MAX_COMBO_DEPTH` presses.
pub(in crate::sim) fn step_bits(presses: &[crate::event::Press]) -> (u32, u8) {
    use crate::event::Press;
    let depth = presses.len().min(MAX_COMBO_DEPTH as usize);
    let path = presses
        .iter()
        .take(depth)
        .enumerate()
        .fold(0u32, |bits, (i, p)| {
            bits | (u32::from(*p == Press::Smash) << i)
        });
    (path, u8::try_from(depth).unwrap_or(u8::MAX))
}

/// `s` laid over `g`: the first naming's step stays, `slots` is the larger, the flags stay on once
/// named and `song_pct` replaces. A step that is not one path names nothing.
pub(in crate::sim) fn stored_fold(
    g: &mut Option<StoredGrant>,
    s: &crate::expertise::StoredFinisher,
) {
    let crate::expertise::StepRef::Path(presses) = &s.step else {
        return;
    };
    let (path, depth) = step_bits(presses);
    let slots = u8::try_from(s.slots.clamp(1, u32::from(MAX_STORED_SLOTS))).unwrap_or(1);
    let grant = g.get_or_insert(StoredGrant {
        path,
        depth,
        slots,
        counter_lull: false,
        song_pct: 0,
        with_full_gauge: false,
    });
    grant.slots = grant.slots.max(slots);
    grant.counter_lull |= s.counter_lull;
    grant.with_full_gauge |= s.with_full_gauge;
    if let Some(pct) = s.song_pct {
        grant.song_pct = pct.min(MAX_PCT);
    }
}

/// The encore of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `encore` kinds of the style's own level, then of each place taken, in
/// path order, folded by `encore_fold` (ADR-SVC-1).
/// Empty when no style of the weapon names one.
pub(super) fn grant_encores(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<EncoreGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let encore_of = |s: &crate::expertise::Style, taken: usize| {
        let mut grant = None;
        for k in path_kinds(s, taken) {
            if let StyleKind::Encore(e) = k {
                encore_fold(&mut grant, e);
            }
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(encore_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The knockdown steps, down bonus and smash percent of each style and number of places of its
/// path taken (the same index as `grant_weapons`): the `knockdown_steps`, `down_bonus_pct` and
/// `smash_damage_pct` kinds of the style's own level, then of each place taken, in path order,
/// folded by `down_fold` (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_downs(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<DownGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let down_of = |s: &crate::expertise::Style, taken: usize| {
        let mut grant = None;
        for k in path_kinds(s, taken) {
            down_fold(&mut grant, k);
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(down_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The cull of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `cull` kinds of the style's own level, then of each place taken, in path
/// order, folded by `cull_fold` (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_culls(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<CullGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            let mut grant = None;
            for k in path_kinds(style, taken) {
                cull_fold(&mut grant, k);
            }
            out.push(grant);
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// A style's status applications and tunes resolved once against the statuses table (ADR-SVC-1):
/// no rule reads them yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StatusGrant {
    /// The `status_apply` kinds along the style's own level and the places taken, in order, at
    /// most `MAX_STATUS_APPLIES`.
    pub applies: Vec<StatusApplyGrant>,
    /// One tune per row; a later level laid over the earlier field by field.
    pub tunes: Vec<StatusTuneGrant>,
}

/// One `status_apply`, its row resolved to the table index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StatusApplyGrant {
    /// The row's index in the statuses table, a content row (the built-ins are below
    /// `MAX_BUILTIN_SLOTS`).
    pub row: u8,
    pub on: crate::expertise::StatusApplyOn,
    /// The hits that apply, as written; `None` is every hit of the class.
    pub steps: Option<crate::expertise::StepRef>,
    /// 1 to `MAX_ROW_STACK_CAP`.
    pub stacks: u8,
}

/// A row's tune, every number inside its bound; the flags stay on once any level names them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StatusTuneGrant {
    pub row: u8,
    pub stack_cap: Option<u8>,
    pub ticks_pct: Option<u32>,
    pub spread_count: Option<u8>,
    pub burst_pct: Option<u32>,
    pub vulnerable_pct: bool,
    pub pulse: bool,
    pub burst_soul: Option<u32>,
}

/// The status grants of each style and number of places of its path taken (the same index as
/// `grant_weapons`), the `status_apply` and `status_tune` kinds folded by `status_fold` against
/// the run's statuses table. Empty when no style of the weapon names one.
pub(super) fn grant_statuses(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<StatusGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let rows = content.statuses().rows();
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            let mut grant = None;
            for k in path_kinds(style, taken) {
                status_fold(&mut grant, k, rows);
            }
            out.push(grant);
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// `kind` laid over the status grant `g` holds. A `status_apply` adds an entry (at most
/// `MAX_STATUS_APPLIES`); a `status_tune` lays its named fields over the row's entry. A row that
/// is missing from the table or is a built-in is skipped (the pack check refuses it first), and
/// every number is clamped again. Any other kind changes nothing.
pub(in crate::sim) fn status_fold(
    g: &mut Option<StatusGrant>,
    kind: &StyleKind,
    rows: &[crate::statuses::StatusRow],
) {
    use crate::expertise::{MAX_BURST_SOUL_HITS, MAX_STATUS_APPLIES};
    use crate::statuses::{MAX_ROW_STACK_CAP, MAX_SPREAD_COUNT};
    let content_row = |id: &str| {
        rows.iter()
            .position(|r| r.id.as_str() == id)
            .filter(|i| *i >= crate::limits::MAX_BUILTIN_SLOTS)
            .and_then(|i| u8::try_from(i).ok())
    };
    let cap = |n: u32, max: u8| u8::try_from(n.clamp(1, u32::from(max))).unwrap_or(max);
    match kind {
        StyleKind::StatusApply(a) => {
            let Some(row) = content_row(a.row.as_str()) else {
                return;
            };
            let grant = g.get_or_insert_with(StatusGrant::default);
            let twice = grant.applies.iter().any(|x| x.row == row && x.on == a.on);
            if grant.applies.len() < MAX_STATUS_APPLIES && !twice {
                grant.applies.push(StatusApplyGrant {
                    row,
                    on: a.on,
                    steps: a.steps.clone(),
                    stacks: cap(a.stacks, MAX_ROW_STACK_CAP),
                });
            }
        }
        StyleKind::StatusTune(t) => {
            let Some(row) = content_row(t.row.as_str()) else {
                return;
            };
            let grant = g.get_or_insert_with(StatusGrant::default);
            let at = match grant.tunes.iter().position(|x| x.row == row) {
                Some(at) => at,
                None => {
                    grant.tunes.push(StatusTuneGrant {
                        row,
                        stack_cap: None,
                        ticks_pct: None,
                        spread_count: None,
                        burst_pct: None,
                        vulnerable_pct: false,
                        pulse: false,
                        burst_soul: None,
                    });
                    grant.tunes.len() - 1
                }
            };
            let tune = &mut grant.tunes[at];
            if let Some(n) = t.stack_cap {
                tune.stack_cap = Some(cap(n, MAX_ROW_STACK_CAP));
            }
            if let Some(n) = t.ticks_pct {
                tune.ticks_pct = Some(n.clamp(1, MAX_PCT));
            }
            if let Some(n) = t.spread_count {
                tune.spread_count = Some(cap(n, MAX_SPREAD_COUNT));
            }
            if let Some(n) = t.burst_pct {
                tune.burst_pct = Some(n.clamp(1, MAX_PCT));
            }
            tune.vulnerable_pct |= t.vulnerable_pct;
            tune.pulse |= t.pulse;
            if let Some(n) = t.burst_soul {
                tune.burst_soul = Some(n.clamp(2, MAX_BURST_SOUL_HITS));
            }
        }
        _ => {}
    }
}

/// The giant trigger of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `giant_trigger` kinds of the style's own level, then of each place
/// taken, in path order, a later level's length and effects replacing the earlier ones (see
/// `trigger_fold`), clamped (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_triggers(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<TriggerGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let trigger_of = |s: &crate::expertise::Style, taken: usize| {
        let mut grant: Option<TriggerGrant> = None;
        for k in path_kinds(s, taken) {
            if let StyleKind::GiantTrigger(t) = k {
                trigger_fold(grant.get_or_insert_with(TriggerGrant::none), t);
            }
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(trigger_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The breaker of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `breaker` kinds of the style's own level, then of each place taken, in
/// path order, each effect folded into its field and a later level's same effect replacing the
/// earlier one (ADR-SIM-9), clamped (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_breakers(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<BreakerGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let breaker_of = |s: &crate::expertise::Style, taken: usize| {
        let places = crate::expertise::style_levels(s)
            .into_iter()
            .take(taken)
            .filter_map(|(_, o)| o.map(|o| o.kinds.as_slice()));
        let mut grant: Option<BreakerGrant> = None;
        for kind in std::iter::once(s.kinds.as_slice()).chain(places).flatten() {
            if let StyleKind::Breaker(b) = kind {
                breaker_folded(grant.get_or_insert(BreakerGrant::NONE), b);
            }
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(breaker_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The orb break of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `repeat_breaks_orbs` kind of the style's own level or of a place taken
/// (one per path), clamped again (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_repeat_breaks(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<OrbBreakGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let grant_of = |s: &crate::expertise::Style, taken: usize| {
        let places = crate::expertise::style_levels(s)
            .into_iter()
            .take(taken)
            .filter_map(|(_, o)| o.map(|o| o.kinds.as_slice()));
        std::iter::once(s.kinds.as_slice())
            .chain(places)
            .flatten()
            .find_map(|kind| match kind {
                StyleKind::RepeatBreaksOrbs {
                    chance_pct,
                    radius_px,
                } => Some(OrbBreakGrant {
                    chance_pct: u8::try_from((*chance_pct).clamp(1, MAX_ORB_BREAK_PCT))
                        .unwrap_or(100),
                    radius: Fx::px(
                        i32::try_from((*radius_px).clamp(1, crate::rewards::MAX_BURST_RADIUS_PX))
                            .unwrap_or(1),
                    ),
                }),
                _ => None,
            })
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(grant_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The poise damage of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `repeat_poise` kind of the style's own level or of a place taken (one
/// per path), clamped again (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_repeat_poises(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<u32>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let grant_of = |s: &crate::expertise::Style, taken: usize| {
        let places = crate::expertise::style_levels(s)
            .into_iter()
            .take(taken)
            .filter_map(|(_, o)| o.map(|o| o.kinds.as_slice()));
        std::iter::once(s.kinds.as_slice())
            .chain(places)
            .flatten()
            .find_map(|kind| match kind {
                StyleKind::RepeatPoise { poise_damage } => {
                    Some((*poise_damage).clamp(1, MAX_POISE_DAMAGE))
                }
                _ => None,
            })
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(grant_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// Whether each style and number of places of its path taken (the same index as `grant_weapons`)
/// names `repeat_size_stack`, at the style's own level or a place taken. Empty when no style of the
/// weapon names it.
pub(super) fn grant_repeat_size_stacks(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<bool> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let named = |s: &crate::expertise::Style, taken: usize| {
        let places = crate::expertise::style_levels(s)
            .into_iter()
            .take(taken)
            .filter_map(|(_, o)| o.map(|o| o.kinds.as_slice()));
        std::iter::once(s.kinds.as_slice())
            .chain(places)
            .flatten()
            .any(|kind| matches!(kind, StyleKind::RepeatSizeStack {}))
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(named(style, taken));
        }
    }
    if !out.iter().any(|b| *b) {
        out.clear();
    }
    out
}

impl BreakerGrant {
    /// A breaker that does nothing: every factor 100, no burst.
    const NONE: BreakerGrant = BreakerGrant {
        stagger_pct: 100,
        poise_pct: 100,
        part_break_pct: 100,
        stagger_ticks_pct: 100,
        burst: None,
    };
}

/// `b`'s effects laid over `g`, every number inside its cap.
fn breaker_folded(g: &mut BreakerGrant, b: &crate::expertise::Breaker) {
    use crate::expertise::{BreakerEffect, BurstEffect};
    for e in b.effects.iter().take(5) {
        match e {
            BreakerEffect::StaggerPct { pct } => g.stagger_pct = (*pct).clamp(100, MAX_PCT),
            BreakerEffect::PoisePct { pct } => g.poise_pct = (*pct).clamp(100, MAX_PCT),
            BreakerEffect::PartBreakPct { pct } => g.part_break_pct = (*pct).clamp(100, MAX_PCT),
            BreakerEffect::StaggerTicksPct { pct } => {
                g.stagger_ticks_pct = (*pct).clamp(100, MAX_PCT);
            }
            BreakerEffect::OnStaggerBurst { radius_px, effects } => {
                let radius = (*radius_px).clamp(1, crate::rewards::MAX_BURST_RADIUS_PX);
                let mut burst = BurstGrant {
                    radius: i32::try_from(i64::from(radius) * i64::from(Fx::px(1).0))
                        .unwrap_or(i32::MAX),
                    damage_pct: 0,
                    stun_ticks: 0,
                    knock_down: false,
                };
                for effect in effects.iter().take(3) {
                    match effect {
                        BurstEffect::DamagePct { pct } => {
                            burst.damage_pct = (*pct).clamp(1, MAX_PCT)
                        }
                        BurstEffect::StunTicks { ticks } => {
                            burst.stun_ticks =
                                (*ticks).clamp(1, crate::validate::limits::MAX_STUN_TICKS);
                        }
                        BurstEffect::KnockDown {} => burst.knock_down = true,
                    }
                }
                g.burst = Some(burst);
            }
        }
    }
}

/// `e` laid over the encore `g` holds, every number inside its cap: the required fields replace
/// the earlier ones, and a `wave_presses` it does not name stays (so a later level restating the
/// four required fields does not drop the capstone's term).
pub(in crate::sim) fn encore_fold(g: &mut Option<EncoreGrant>, e: &crate::expertise::Encore) {
    let kept = g.as_ref().map_or(0, |g| g.wave_presses);
    let max_skip = crate::validate::limits::MAX_COMBO_DEPTH - 2;
    *g = Some(EncoreGrant {
        step: e.step.clone(),
        skip_presses: u8::try_from(e.skip_presses.clamp(1, max_skip)).unwrap_or(1),
        ticks: e.ticks.clamp(1, u32::from(crate::limits::MAX_ENCORE_TICKS)),
        speed_pct: e.speed_pct.min(crate::run_stats::MAX_ATTACK_SPEED_PCT),
        wave_presses: e
            .wave_presses
            .map_or(kept, |n| n.min(crate::expertise::MAX_COUNTED_PRESSES)),
    });
}

/// `kind` laid over the down grant `g` holds, every number inside its cap: the steps of a
/// `knockdown_steps` add to the list, its `vulnerable_after` replaces the earlier one, its
/// `second_hit` replaces the earlier steps and percent together, and a `down_bonus_pct` sets the
/// style's bonus, and a `smash_damage_pct` its smash percent. Any other kind changes nothing.
pub(in crate::sim) fn down_fold(g: &mut Option<DownGrant>, kind: &StyleKind) {
    use crate::expertise::{MAX_KNOCKDOWN_STEPS, MAX_VULNERABLE_AFTER_TICKS};
    match kind {
        StyleKind::KnockdownSteps(k) => {
            let grant = g.get_or_insert_with(DownGrant::default);
            grant
                .steps
                .extend(k.steps.iter().take(MAX_KNOCKDOWN_STEPS).cloned());
            if let Some(v) = k.vulnerable_after {
                grant.vulnerable_after = v.clamp(1, MAX_VULNERABLE_AFTER_TICKS);
            }
            if let Some(hit) = &k.second_hit {
                grant.second_hit_steps = hit
                    .steps
                    .iter()
                    .take(MAX_KNOCKDOWN_STEPS)
                    .cloned()
                    .collect();
                grant.second_pct = hit.pct.clamp(1, MAX_PCT);
            }
        }
        StyleKind::DownBonusPct { pct } => {
            g.get_or_insert_with(DownGrant::default).down_bonus_pct = Some((*pct).min(MAX_PCT));
        }
        StyleKind::SmashDamagePct { pct } => {
            g.get_or_insert_with(DownGrant::default).smash_pct = Some((*pct).clamp(1, MAX_PCT));
        }
        _ => {}
    }
}

/// `kind` laid over the cull grant `g` holds, every number inside its bound: a `cull` kind's
/// threshold replaces the earlier one, its `steps` add to the list (at most `MAX_KNOCKDOWN_STEPS`),
/// its flag stays on, and each effect it lists replaces the same effect. Any other kind changes
/// nothing.
pub(in crate::sim) fn cull_fold(g: &mut Option<CullGrant>, kind: &StyleKind) {
    use crate::expertise::{
        CullEffect, CullThreshold, MAX_CULL_PCT, MAX_CULL_VULNERABLE_TICKS, MAX_KNOCKDOWN_STEPS,
    };
    let StyleKind::Cull(c) = kind else {
        return;
    };
    let grant = g.get_or_insert_with(CullGrant::default);
    grant.threshold = match c.threshold {
        Some(CullThreshold::MaxPct(n)) => Some(CullThreshold::MaxPct(n.clamp(1, MAX_CULL_PCT))),
        Some(CullThreshold::Pct(n)) => Some(CullThreshold::Pct(n.clamp(1, MAX_CULL_PCT))),
        None => grant.threshold,
    };
    if let Some(steps) = &c.steps {
        if grant.steps.len() < MAX_KNOCKDOWN_STEPS {
            grant.steps.push(steps.clone());
        }
    }
    grant.full_gauge |= c.full_gauge;
    for e in &c.effects {
        match *e {
            CullEffect::EliteBonus {
                below_pct,
                bonus_pct,
            } => {
                grant.elite_bonus = Some((below_pct.clamp(1, 100), bonus_pct.clamp(1, MAX_PCT)));
            }
            CullEffect::XElitePct { pct } => grant.x_elite_pct = Some(pct.clamp(1, MAX_PCT)),
            CullEffect::GaugeFillPct { pct } => grant.gauge_fill_pct = Some(pct.clamp(1, 100)),
            CullEffect::XVulnerablePct { pct } => {
                grant.x_vulnerable_pct = Some(pct.clamp(1, MAX_CULL_PCT));
            }
            CullEffect::KillVulnerable {
                radius_px,
                pct,
                ticks,
            } => {
                grant.kill_vulnerable = Some((
                    radius_px.clamp(1, crate::rewards::MAX_BURST_RADIUS_PX),
                    pct.clamp(1, MAX_PCT),
                    ticks.clamp(1, MAX_CULL_VULNERABLE_TICKS),
                ));
            }
        }
    }
}

impl TriggerGrant {
    /// A giant trigger that does nothing yet: the longest length, no effect.
    pub(in crate::sim) fn none() -> TriggerGrant {
        TriggerGrant {
            ticks: MAX_TRIGGER_TICKS,
            range_pct: 0,
            smash_pct: 0,
            rally_pct: 100,
            super_armour: false,
            hold_move_pct: 0,
            end_ring: false,
            speed_pct: 0,
            harvest_extend: None,
            rally: None,
            soul_heal_pct: 100,
            start: crate::expertise::TriggerStart::FullGauge,
        }
    }
}

/// `t` laid over `g`, every number inside its cap: its length replaces the earlier one and each
/// effect it lists replaces the same effect; an effect it does not list stays, and the armour is
/// true once any level names it.
pub(in crate::sim) fn trigger_fold(g: &mut TriggerGrant, t: &crate::expertise::GiantTrigger) {
    g.ticks = u16::try_from(t.ticks)
        .unwrap_or(MAX_TRIGGER_TICKS)
        .clamp(1, MAX_TRIGGER_TICKS);
    for e in t.effects.iter().take(crate::expertise::MAX_TRIGGER_EFFECTS) {
        match e {
            TriggerEffect::HoldMovePct { pct } => {
                g.hold_move_pct = (*pct).min(crate::expertise::MAX_HOLD_MOVE_PCT);
            }
            TriggerEffect::RangePct { pct } => {
                g.range_pct = (*pct).min(crate::rewards::MAX_RANGE_PCT);
            }
            TriggerEffect::SmashPct { pct } => g.smash_pct = (*pct).min(MAX_PCT),
            TriggerEffect::SuperArmour {} => g.super_armour = true,
            // The ring itself is derived at world build (the compiled smash's first active
            // phase, `compile_rings`); the grant keeps only that it is named.
            TriggerEffect::EndRing {} => g.end_ring = true,
            TriggerEffect::RallyPct { pct } => g.rally_pct = (*pct).clamp(100, MAX_PCT),
            TriggerEffect::SpeedPct { pct } => g.speed_pct = (*pct).min(MAX_ATTACK_SPEED_PCT),
            TriggerEffect::HarvestExtend { ticks, max_ticks } => {
                let most = crate::limits::MAX_HARVEST_EXTEND_TICKS;
                let max_ticks = (*max_ticks).min(most);
                g.harvest_extend = Some(((*ticks).min(max_ticks), max_ticks));
            }
            TriggerEffect::Rally {
                add_pct,
                ticks,
                regain_pct,
            } => {
                g.rally = Some(RallyGrant {
                    add_pct: (*add_pct).clamp(1, 100),
                    ticks: (*ticks).clamp(1, crate::limits::MAX_RALLY_TICKS),
                    regain_pct: (*regain_pct).clamp(1, MAX_PCT),
                });
            }
            TriggerEffect::SoulHealPct { pct } => g.soul_heal_pct = (*pct).clamp(101, MAX_PCT),
        }
    }
    // The source a level names is laid over; a level that names none keeps the earlier one.
    if let Some(start) = t.start {
        g.start = start;
    }
}

impl TempoGrant {
    /// A combo tempo that does nothing yet: the most stacks, no speed, no flag.
    pub(in crate::sim) fn none() -> TempoGrant {
        TempoGrant {
            max_stacks: MAX_TEMPO_STACKS,
            speed_pct: 0,
            keep_on_smash: false,
            hold_armour: false,
            range_pct_at_full: 0,
            carry_at_full: false,
            on_beat_only: false,
        }
    }
}

/// `t` laid over `g`, every number inside its cap: its `max_stacks` replaces the earlier one,
/// `speed_pct` replaces the earlier speed and the flags are true once any level names them.
pub(in crate::sim) fn tempo_fold(g: &mut TempoGrant, t: &crate::expertise::ComboTempo) {
    g.max_stacks = u8::try_from(t.max_stacks)
        .unwrap_or(MAX_TEMPO_STACKS)
        .clamp(1, MAX_TEMPO_STACKS);
    for e in t.effects.iter().take(crate::expertise::MAX_TEMPO_EFFECTS) {
        match e {
            TempoEffect::SpeedPct { pct } => g.speed_pct = (*pct).min(MAX_ATTACK_SPEED_PCT),
            TempoEffect::KeepOnSmash {} => g.keep_on_smash = true,
            TempoEffect::SuperArmourAtFull {} => g.hold_armour = true,
            TempoEffect::RangePctAtFull { pct } => {
                g.range_pct_at_full = (*pct).min(crate::rewards::MAX_RANGE_PCT)
            }
            // Read by `player::tempo_carries`.
            TempoEffect::CarryAtFull {} => g.carry_at_full = true,
            TempoEffect::OnBeatOnly {} => g.on_beat_only = true,
        }
    }
}

impl CounterGrant {
    /// Whether a taken counter pays anything at its first landed hit: the one gate of
    /// `counter_pay`.
    pub(in crate::sim) fn pays(&self) -> bool {
        self.refund_evade
            || self.gauge_fill_pct > 0
            || self.pull_round > 0
            || self.fill_size_stacks
            || self.clear_bullets > 0
            || self.fire_runes
    }

    /// A counter bonus that does nothing yet: the longest window, no effect.
    pub(in crate::sim) fn none() -> CounterGrant {
        CounterGrant {
            window: MAX_COUNTER_WINDOW_TICKS,
            damage_pct: 0,
            stagger_pct: 100,
            stun_ticks: 0,
            advance: Fx(0),
            refund_evade: false,
            gauge_fill_pct: 0,
            pull_round: 0,
            pull_ticks: 0,
            fill_size_stacks: false,
            clear_bullets: 0,
            fire_runes: false,
            harvest_on_kill: false,
        }
    }
}

/// A counter effect's radius in 1/256 px, held to 1 to `MAX_BURST_RADIUS_PX` as the stagger
/// burst's is.
fn burst_radius(radius_px: u32) -> i32 {
    let px = radius_px.clamp(1, crate::rewards::MAX_BURST_RADIUS_PX);
    Fx::px(i32::try_from(px).unwrap_or(1)).0
}

/// `c` laid over `g`, every number inside its cap: its window replaces the earlier one and each
/// effect it lists replaces the same effect; an effect it does not list stays.
pub(in crate::sim) fn counter_fold(g: &mut CounterGrant, c: &crate::expertise::CounterBonus) {
    g.window = u16::try_from(c.window_ticks)
        .unwrap_or(MAX_COUNTER_WINDOW_TICKS)
        .clamp(1, MAX_COUNTER_WINDOW_TICKS);
    for e in c.effects.iter().take(crate::expertise::MAX_COUNTER_EFFECTS) {
        match e {
            CounterEffect::DamagePct { pct } => g.damage_pct = (*pct).min(MAX_PCT),
            CounterEffect::StaggerPct { pct } => g.stagger_pct = (*pct).clamp(100, MAX_PCT),
            CounterEffect::StunTicks { ticks } => {
                g.stun_ticks = (*ticks).min(crate::validate::limits::MAX_STUN_TICKS);
            }
            CounterEffect::Advance { distance } => {
                g.advance = Fx(distance.0.clamp(0, Fx::px(MAX_ADVANCE_DISTANCE).0));
            }
            CounterEffect::RefundEvade {} => g.refund_evade = true,
            CounterEffect::GaugeFillPct { pct } => g.gauge_fill_pct = (*pct).min(100),
            CounterEffect::PullRound { radius_px, ticks } => {
                g.pull_round = burst_radius(*radius_px);
                g.pull_ticks = (*ticks).clamp(1, crate::validate::limits::MAX_PULL_TICKS);
            }
            CounterEffect::FillSizeStacks {} => g.fill_size_stacks = true,
            CounterEffect::ClearBullets { radius_px } => g.clear_bullets = burst_radius(*radius_px),
            CounterEffect::FireRunes {} => g.fire_runes = true,
            CounterEffect::HarvestOnKill {} => g.harvest_on_kill = true,
        }
    }
}

impl SpiritGrant {
    /// A spirit that does nothing yet: the longest countdown and no level.
    pub(in crate::sim) fn none() -> SpiritGrant {
        SpiritGrant {
            decay_ticks: MAX_SPIRIT_DECAY_TICKS,
            levels: Vec::new(),
            raise_per_smash: 1,
        }
    }
}

/// `sp` laid over `g`, every number inside its cap: its countdown replaces the earlier one and
/// each effect of entry `i` replaces the same effect of level `i + 1`, an entry past the table
/// extending it up to `MAX_SPIRIT_LEVEL`; an empty entry changes nothing.
pub(in crate::sim) fn spirit_fold(g: &mut SpiritGrant, sp: &crate::expertise::Spirit) {
    g.decay_ticks = u16::try_from(sp.decay_ticks)
        .unwrap_or(MAX_SPIRIT_DECAY_TICKS)
        .clamp(1, MAX_SPIRIT_DECAY_TICKS);
    if let Some(n) = sp.raise_per_smash {
        g.raise_per_smash = n.clamp(1, MAX_SPIRIT_LEVEL);
    }
    for (i, effects) in sp
        .levels
        .iter()
        .take(usize::from(MAX_SPIRIT_LEVEL))
        .enumerate()
    {
        if g.levels.len() <= i {
            g.levels.push(SpiritFx::default());
        }
        let fx = &mut g.levels[i];
        for e in effects {
            match e {
                SpiritEffect::DamagePct { pct } => fx.damage_pct = (*pct).min(MAX_PCT),
                SpiritEffect::RangePct { pct } => {
                    fx.range_pct = (*pct).min(crate::rewards::MAX_RANGE_PCT);
                }
                SpiritEffect::SmashBleedStacks { stacks } => {
                    fx.bleed_stacks = (*stacks).min(MAX_SPIRIT_BLEED_STACKS);
                }
                SpiritEffect::NormalPull { distance, ticks } => {
                    // Clamped again, and the same effect of an earlier fold is replaced.
                    fx.normal_pull = Some(crate::sim::state::Pull {
                        distance: distance
                            .0
                            .clamp(1, crate::validate::limits::MAX_PULL_DISTANCE),
                        ticks: (*ticks).clamp(1, crate::validate::limits::MAX_PULL_TICKS),
                    });
                }
                SpiritEffect::SizeStackCap { stacks } => {
                    fx.size_stack_cap = (*stacks).min(u32::from(MAX_SIZE_STACKS));
                }
                SpiritEffect::SizeStackTicksPct { pct } => {
                    fx.size_stack_ticks_pct = (*pct).min(MAX_PCT);
                }
                SpiritEffect::SizeStacksPerHit { stacks } => {
                    fx.size_stacks_per_hit = (*stacks).min(u32::from(MAX_SIZE_STACKS));
                }
                SpiritEffect::RuneCooldownPct { pct } => {
                    fx.rune_cooldown_pct = (*pct).min(crate::rewards::MAX_RUNE_HASTE_PCT);
                }
                SpiritEffect::ExtraPresses { presses } => {
                    fx.extra_presses = (*presses).min(crate::expertise::MAX_COUNTED_PRESSES);
                }
                SpiritEffect::RuneSurge { steps } => fx.rune_surge = Some(steps.clone()),
                SpiritEffect::SmashRepeat { repeats } => fx.smash_repeat = repeats.clone(),
                SpiritEffect::GaugeFillPct { pct } => fx.gauge_fill_pct = (*pct).min(MAX_PCT),
            }
        }
    }
}

/// One song of the base tree's `songs` resolved once: its path in the bit form of `StoredStep`
/// (the first press in bit 0, 1 for a smash), the ticks and the percent, each inside its cap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SongGrant {
    pub path: u32,
    pub depth: u8,
    pub ticks: u16,
    pub pct: u32,
}

/// The base tree's songs resolved once. The rules read all of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SongsGrant {
    pub reach_px: u16,
    pub attack: Option<SongGrant>,
    pub speed: Option<SongGrant>,
    pub regen: Option<SongGrant>,
}

/// The mark spread's numbers, inside their caps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpreadGrant {
    pub count: u8,
    pub radius: u16,
}

/// A mark cap's `doom` effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DoomGrant {
    pub delay_ticks: u16,
    pub pct: u32,
}

/// A mark cap's `vs_status` effect: the row is the table index of a content row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VsStatusGrant {
    pub row: u8,
    pub pct: u32,
}

/// A mark cap's `kill_marks` effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KillMarksGrant {
    pub radius: u16,
    pub stacks: u8,
}

/// A style's marks resolved once along its path, read by no rule yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MarkGrant {
    pub cap: u8,
    pub spread: Option<SpreadGrant>,
    pub doom: Option<DoomGrant>,
    pub vs_status: Option<VsStatusGrant>,
    pub kill_marks: Option<KillMarksGrant>,
}

/// The songs of the run's base weapon, folded and clamped (ADR-SVC-1): each song's path in the
/// bit form of `StoredStep`, its ticks held to 1 to `MAX_SONG_TICKS` and its percent to its own
/// cap. A song whose step is not one path names nothing.
pub(in crate::sim) fn songs_fold(songs: &crate::weapon::Songs) -> SongsGrant {
    use crate::expertise::StepRef;
    use crate::weapon::{MAX_SONG_REACH_PX, MAX_SONG_REGEN_PCT};
    let song = |step: &StepRef, ticks: u32, pct: u32, max_pct: u32| {
        let StepRef::Path(presses) = step else {
            return None;
        };
        let (path, depth) = step_bits(presses);
        Some(SongGrant {
            path,
            depth,
            ticks: u16::try_from(ticks.clamp(1, u32::from(MAX_SONG_TICKS)))
                .unwrap_or(MAX_SONG_TICKS),
            pct: pct.min(max_pct),
        })
    };
    SongsGrant {
        reach_px: u16::try_from(songs.reach_px.min(MAX_SONG_REACH_PX)).unwrap_or(u16::MAX),
        attack: songs
            .attack
            .as_ref()
            .and_then(|a| song(&a.step, a.ticks, a.pct, MAX_PCT)),
        speed: songs
            .speed
            .as_ref()
            .and_then(|a| song(&a.step, a.ticks, a.pct, MAX_ATTACK_SPEED_PCT)),
        regen: songs
            .regen
            .as_ref()
            .and_then(|a| song(&a.step, a.ticks, a.pct, MAX_SONG_REGEN_PCT)),
    }
}

/// `kind` laid over the mark grant `g` holds. A `mark_cap` sets the cap and replaces each effect
/// it lists (one it does not list stays); a `mark_spread` replaces the spread, and names nothing
/// while no cap has been named (the owner marks nothing without one). A `vs_status` row that is
/// missing from the table or is a built-in is skipped (the pack check refuses it first). Every
/// number is clamped again; any other kind changes nothing.
pub(in crate::sim) fn mark_fold(
    g: &mut Option<MarkGrant>,
    kind: &StyleKind,
    rows: &[crate::statuses::StatusRow],
) {
    use crate::expertise::{MAX_MARK_EFFECTS, MAX_REPEAT_AFTER_TICKS, MarkEffect};
    use crate::statuses::{MAX_ROW_STACK_CAP, MAX_SPREAD_COUNT, MAX_STATUS_RADIUS_PX};
    let small = |n: u32, max: u8| u8::try_from(n.clamp(1, u32::from(max))).unwrap_or(max);
    let wide = |n: u32, max: u32| u16::try_from(n.clamp(1, max)).unwrap_or(u16::MAX);
    match kind {
        StyleKind::MarkCap(m) => {
            let grant = g.get_or_insert(MarkGrant {
                cap: 1,
                spread: None,
                doom: None,
                vs_status: None,
                kill_marks: None,
            });
            grant.cap = small(m.cap, MAX_ROW_STACK_CAP);
            for e in m.effects.iter().take(MAX_MARK_EFFECTS) {
                match e {
                    MarkEffect::Doom { delay_ticks, pct } => {
                        grant.doom = Some(DoomGrant {
                            delay_ticks: wide(*delay_ticks, MAX_REPEAT_AFTER_TICKS),
                            pct: (*pct).clamp(1, MAX_PCT),
                        });
                    }
                    MarkEffect::VsStatus { row, pct } => {
                        let at = rows
                            .iter()
                            .position(|r| r.id.as_str() == row.as_str())
                            .filter(|i| *i >= crate::limits::MAX_BUILTIN_SLOTS)
                            .and_then(|i| u8::try_from(i).ok());
                        if let Some(row) = at {
                            grant.vs_status = Some(VsStatusGrant {
                                row,
                                pct: (*pct).clamp(1, MAX_PCT),
                            });
                        }
                    }
                    MarkEffect::KillMarks { radius, stacks } => {
                        grant.kill_marks = Some(KillMarksGrant {
                            radius: wide(*radius, MAX_STATUS_RADIUS_PX),
                            stacks: small(*stacks, MAX_ROW_STACK_CAP),
                        });
                    }
                }
            }
        }
        StyleKind::MarkSpread(sp) => {
            if let Some(grant) = g.as_mut() {
                grant.spread = Some(SpreadGrant {
                    count: small(sp.count, MAX_SPREAD_COUNT),
                    radius: wide(sp.radius, MAX_STATUS_RADIUS_PX),
                });
            }
        }
        _ => {}
    }
}

/// The marks of each style and place of its path (see `grant_along`), `vs_status` rows resolved
/// against the run's statuses table.
pub(super) fn grant_marks(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<MarkGrant>> {
    let rows = content.statuses().rows();
    grant_along(main, base, content, |grant, k| mark_fold(grant, k, rows))
}

/// A path's gauge naming laid over the folded gauge: the first naming is `clamped`; a later one
/// replaces the ram fill, and nothing else (the validator holds the rest equal).
pub(in crate::sim) fn gauge_fold(folded: &mut Option<Gauge>, g: &Gauge) {
    let later = clamped(g);
    match folded {
        None => *folded = Some(later),
        Some(first) => {
            if later.per_ram_hit != 0 {
                first.per_ram_hit = later.per_ram_hit;
                first.ram_cap = later.ram_cap;
            }
        }
    }
}

/// A style's segment burst resolved once along its path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SegmentGrant {
    pub segments: u8,
    pub radius_px: u16,
    pub damage_pct: u32,
    pub damage_type: crate::attack::DamageType,
    pub sweep_refund: Option<u8>,
    pub full_burst: Option<FullBurstGrant>,
}

/// The burst a segment burst adds to the full-gauge attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FullBurstGrant {
    pub radius_px: u16,
    pub damage_pct: u32,
}

/// `kind` laid over the segment grant `g`; any kind but a segment burst changes nothing.
pub(in crate::sim) fn segment_fold(g: &mut Option<SegmentGrant>, kind: &StyleKind) {
    use crate::expertise::{MAX_GAUGE_SEGMENTS, MAX_SEGMENT_EFFECTS, SegmentEffect};
    use crate::rewards::MAX_BURST_RADIUS_PX;
    let StyleKind::SegmentBurst(b) = kind else {
        return;
    };
    let wide = |n: u32| u16::try_from(n.clamp(1, MAX_BURST_RADIUS_PX)).unwrap_or(u16::MAX);
    let segments = u8::try_from(b.segments.clamp(2, u32::from(MAX_GAUGE_SEGMENTS)))
        .unwrap_or(MAX_GAUGE_SEGMENTS);
    let grant = g.get_or_insert(SegmentGrant {
        segments,
        radius_px: 1,
        damage_pct: 1,
        damage_type: b.damage_type,
        sweep_refund: None,
        full_burst: None,
    });
    // The first naming's `segments` stays; every other number is the later naming's.
    grant.radius_px = wide(b.radius_px);
    grant.damage_pct = b.damage_pct.clamp(1, MAX_PCT);
    grant.damage_type = b.damage_type;
    for e in b.effects.iter().take(MAX_SEGMENT_EFFECTS) {
        match e {
            SegmentEffect::SweepRefund { segments } => {
                let most = u32::from(grant.segments);
                grant.sweep_refund = u8::try_from((*segments).clamp(1, most)).ok();
            }
            SegmentEffect::FullBurst {
                radius_px,
                damage_pct,
            } => {
                grant.full_burst = Some(FullBurstGrant {
                    radius_px: wide(*radius_px),
                    damage_pct: (*damage_pct).clamp(1, MAX_PCT),
                });
            }
        }
    }
}

/// The segment burst of each style and place of its path (see `grant_along`).
pub(super) fn grant_segments(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<SegmentGrant>> {
    grant_along(main, base, content, segment_fold)
}

/// The base weapon's ride, folded and clamped (ADR-SVC-1), read by no rule yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RideGrant {
    pub ticks: u16,
    pub speed_pct: u16,
    pub ram: RideRamGrant,
    pub stun_ends: bool,
    pub hit_ends: bool,
}

/// The ram of a ride grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RideRamGrant {
    pub radius_px: u16,
    pub rate_ticks: u16,
    pub damage_pct: u32,
}

/// The weapon's ride as a grant, every number held inside its cap again (ADR-SVC-1): the length
/// to 1 to `MAX_RIDE_TICKS`, the speed to 1 to `MAX_RIDE_SPEED_PCT`, the ram's reach to 1 to
/// `MAX_BURST_RADIUS_PX`, its rate to 1 to the ride's own length, its damage to 1 to `MAX_PCT`.
pub(in crate::sim) fn ride_fold(ride: &crate::weapon::Ride) -> RideGrant {
    use crate::limits::MAX_RIDE_TICKS;
    use crate::rewards::MAX_BURST_RADIUS_PX;
    use crate::weapon::{MAX_RIDE_SPEED_PCT, RideEnd};
    let ticks =
        u16::try_from(ride.ticks.clamp(1, u32::from(MAX_RIDE_TICKS))).unwrap_or(MAX_RIDE_TICKS);
    RideGrant {
        ticks,
        speed_pct: u16::try_from(ride.speed_pct.clamp(1, MAX_RIDE_SPEED_PCT)).unwrap_or(u16::MAX),
        ram: RideRamGrant {
            radius_px: u16::try_from(ride.ram.radius_px.clamp(1, MAX_BURST_RADIUS_PX))
                .unwrap_or(u16::MAX),
            rate_ticks: u16::try_from(ride.ram.rate_ticks.clamp(1, u32::from(ticks)))
                .unwrap_or(ticks),
            damage_pct: ride.ram.damage_pct.clamp(1, MAX_PCT),
        },
        stun_ends: ride.ends_on.contains(&RideEnd::Stun),
        hit_ends: ride.ends_on.contains(&RideEnd::Hit),
    }
}

/// A style's ride bonus resolved once along its path, read by no rule yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RideBonusGrant {
    pub max_ticks_pct: u32,
    pub ram_pct: u32,
    pub on_beat: bool,
}

/// `kind` laid over the ride bonus `g`: a named percent replaces the earlier one, one the naming
/// leaves out stays, `on_beat` stays on once named, each percent held to `MAX_PCT`. Any kind but a
/// ride bonus changes nothing.
pub(in crate::sim) fn ride_bonus_fold(g: &mut Option<RideBonusGrant>, kind: &StyleKind) {
    let StyleKind::Ride(r) = kind else {
        return;
    };
    let grant = g.get_or_insert(RideBonusGrant {
        max_ticks_pct: 0,
        ram_pct: 0,
        on_beat: false,
    });
    if r.max_ticks_pct != 0 {
        grant.max_ticks_pct = r.max_ticks_pct.min(MAX_PCT);
    }
    if r.ram_pct != 0 {
        grant.ram_pct = r.ram_pct.min(MAX_PCT);
    }
    grant.on_beat |= r.on_beat;
}

/// The ride bonus of each style and place of its path (see `grant_along`).
pub(super) fn grant_ride_bonuses(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<RideBonusGrant>> {
    grant_along(main, base, content, ride_bonus_fold)
}

/// A style's drag resolved once along its path, read by no rule yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DragGrant {
    pub cap: u8,
    pub ride: bool,
    pub evade_attack: bool,
    pub smash: bool,
    pub drop_down: bool,
}

/// `kind` laid over the drag `g`: the cap held to `MAX_DRAGGED` again and never lowered by a later
/// naming, the forms the first naming's, `drop_down` on once named. Any kind but a drag changes
/// nothing.
pub(in crate::sim) fn drag_fold(g: &mut Option<DragGrant>, kind: &StyleKind) {
    use crate::expertise::{DragEffect, DragForm, MAX_DRAG_FORMS};
    use crate::limits::MAX_DRAGGED;
    let StyleKind::Drag(d) = kind else {
        return;
    };
    let cap = u8::try_from(d.cap.clamp(1, u32::from(MAX_DRAGGED))).unwrap_or(MAX_DRAGGED);
    let drop_down = d
        .effects
        .iter()
        .any(|e| matches!(e, DragEffect::DropDown {}));
    match g {
        None => {
            let has = |form: DragForm| d.forms.iter().take(MAX_DRAG_FORMS).any(|f| *f == form);
            *g = Some(DragGrant {
                cap,
                ride: has(DragForm::Ride),
                evade_attack: has(DragForm::EvadeAttack),
                smash: has(DragForm::Smash),
                drop_down,
            });
        }
        Some(grant) => {
            grant.cap = grant.cap.max(cap);
            grant.drop_down |= drop_down;
        }
    }
}

/// The drag of each style and place of its path (see `grant_along`).
pub(super) fn grant_drags(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<DragGrant>> {
    grant_along(main, base, content, drag_fold)
}

/// `g` with every number inside its cap.
pub(in crate::sim) fn clamped(g: &Gauge) -> Gauge {
    let max = g.max.clamp(1, MAX_WEAPON_GAUGE);
    Gauge {
        max,
        per_step: g.per_step.min(max),
        per_hit: g.per_hit.min(max),
        from_damage_pct: g.from_damage_pct.min(MAX_GAUGE_DAMAGE_PCT),
        step_cap: g.step_cap.clamp(1, max),
        spend: g.spend.clone(),
        per_rune: g.per_rune.min(max),
        per_soul: g.per_soul.min(max),
        per_song: g.per_song.min(max),
        per_reaction: g.per_reaction.min(max),
        outer_half_pct: g.outer_half_pct.min(MAX_PCT),
        per_smash_hit: g.per_smash_hit.min(max),
        smash_cap: g.smash_cap.min(max),
        per_ram_hit: g.per_ram_hit.min(max),
        ram_cap: g.ram_cap.min(crate::expertise::MAX_RAM_CAP),
    }
}

/// `a` laid over the area grant `g`, every number inside its cap (ADR-SVC-1): each field `a`
/// names replaces the earlier one, a field it does not name stays.
pub(in crate::sim) fn area_fold(g: &mut AreaGrant, a: &crate::expertise::AreaBonus) {
    if let Some(p) = a.ticks_pct {
        g.ticks_pct = p.min(MAX_PCT);
    }
    if let Some(p) = a.range_pct {
        g.range_pct = p.min(crate::rewards::MAX_RANGE_PCT);
    }
    if let Some(p) = a.proc_pct {
        g.proc_pct = Some(p.min(crate::expertise::MAX_PROC_PCT));
    }
}

/// The area bonus of each style and number of places of its path taken (the same index as
/// `grant_weapons`): the `area_bonus` kinds of the style's own level, then of each place taken,
/// in path order, folded by `area_fold` (ADR-SVC-1). Empty when no style of the weapon names one.
pub(super) fn grant_areas(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<AreaGrant>> {
    let (WeaponRef::Preset { id, .. }, Some(_)) = (main, base) else {
        return Vec::new();
    };
    let Some(expertise) = content.expertise().weapon(id) else {
        return Vec::new();
    };
    let area_of = |s: &crate::expertise::Style, taken: usize| {
        let mut grant: Option<AreaGrant> = None;
        for k in path_kinds(s, taken) {
            if let StyleKind::AreaBonus(a) = k {
                area_fold(grant.get_or_insert_with(AreaGrant::default), a);
            }
        }
        grant
    };
    let mut out = Vec::new();
    for style in &expertise.styles {
        for taken in 0..PATH_PLACES {
            out.push(area_of(style, taken));
        }
    }
    if out.iter().all(Option::is_none) {
        out.clear();
    }
    out
}

/// The Staff's cycle, folded and clamped (ADR-SVC-1), read by `sim::element`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ElementCycleGrant {
    pub elements: Vec<crate::attack::DamageType>,
}

/// `cycle` as the world holds it: physical entries and repeats dropped, at most `MAX_CYCLE_LEN`
/// kept; none when no element is left.
pub(in crate::sim) fn element_cycle_fold(
    cycle: &crate::weapon::ElementCycle,
) -> Option<ElementCycleGrant> {
    let mut elements: Vec<crate::attack::DamageType> = Vec::new();
    for e in &cycle.elements {
        if !e.is_physical() && !elements.contains(e) && elements.len() < usize::from(MAX_CYCLE_LEN)
        {
            elements.push(*e);
        }
    }
    (!elements.is_empty()).then_some(ElementCycleGrant { elements })
}

/// A style's `element_of` resolved once along its path, read by `sim::element`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ElementOfGrant {
    pub source: crate::expertise::ElementSource,
    pub steps: Option<crate::expertise::StepRef>,
    pub full_gauge: bool,
}

/// `kind` laid over the element grant `g`: a naming replaces it wholesale, a naming the validator
/// would refuse changes nothing, any other kind changes nothing.
pub(in crate::sim) fn element_of_fold(g: &mut Option<ElementOfGrant>, kind: &StyleKind) {
    use crate::expertise::ElementSource;
    let StyleKind::ElementOf(e) = kind else {
        return;
    };
    if matches!(e.source, ElementSource::Fixed(t) if t.is_physical()) {
        return;
    }
    // Exactly one selector: a naming with neither or both is the validator's refusal.
    if e.steps.is_some() == e.full_gauge {
        return;
    }
    *g = Some(ElementOfGrant {
        source: e.source,
        steps: e.steps.clone(),
        full_gauge: e.full_gauge,
    });
}

/// A style's `reaction_force` resolved once along its path, every number held again to its range.
/// Read by `reactions::forced`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReactionForceGrant {
    pub steps: Option<crate::expertise::StepRef>,
    pub full_gauge: bool,
    /// The spirit level the force needs, 0 where it names none.
    pub min_spirit: u8,
    /// The presses the force needs, 0 where it names none.
    pub min_presses: u8,
}

/// A style's reaction kinds resolved once along its path: the forced reaction, the percent more
/// reaction damage, the stagger and poise numbers (read by `reactions`) and each source class's
/// application cooldown (in `AuraClass` order, read by `aura::hit`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReactionGrant {
    pub force: Option<ReactionForceGrant>,
    pub pct: Option<u32>,
    pub stagger_pct: Option<u32>,
    pub poise: Option<u32>,
    pub aura_cooldown_pct: [Option<u32>; crate::expertise::AuraClass::ALL.len()],
}

/// `kind` laid over the reaction grant `g`: a naming replaces the earlier one of its own number
/// (a cooldown the earlier one of its class), a `reaction_force` the validator would refuse
/// changes nothing, any other kind changes nothing.
pub(in crate::sim) fn reaction_fold(g: &mut Option<ReactionGrant>, kind: &StyleKind) {
    use crate::expertise::ReactionForce;
    use crate::limits::MAX_SPIRIT_LEVEL;
    use crate::validate::limits::{MAX_COMBO_DEPTH, MAX_POISE_DAMAGE};
    match kind {
        StyleKind::ReactionForce(ReactionForce {
            steps,
            full_gauge,
            min_spirit,
            min_presses,
        }) => {
            // Exactly one selector, and presses only with steps: anything else is the
            // validator's refusal.
            if steps.is_some() == *full_gauge || (*full_gauge && min_presses.is_some()) {
                return;
            }
            let held = |v: Option<u32>, most: u32| {
                v.map_or(0, |v| u8::try_from(v.clamp(1, most)).unwrap_or(u8::MAX))
            };
            g.get_or_insert_with(ReactionGrant::default).force = Some(ReactionForceGrant {
                steps: steps.clone(),
                full_gauge: *full_gauge,
                min_spirit: held(*min_spirit, u32::from(MAX_SPIRIT_LEVEL)),
                min_presses: held(*min_presses, MAX_COMBO_DEPTH - 1),
            });
        }
        StyleKind::ReactionPct { pct } => {
            g.get_or_insert_with(ReactionGrant::default).pct = Some((*pct).clamp(1, MAX_PCT));
        }
        StyleKind::ReactionStaggerPct { pct } => {
            g.get_or_insert_with(ReactionGrant::default).stagger_pct =
                Some((*pct).clamp(1, MAX_PCT));
        }
        StyleKind::ReactionPoise { damage } => {
            g.get_or_insert_with(ReactionGrant::default).poise =
                Some((*damage).clamp(1, MAX_POISE_DAMAGE));
        }
        StyleKind::AuraCooldownPct { class, pct } => {
            g.get_or_insert_with(ReactionGrant::default)
                .aura_cooldown_pct[class.index()] = Some((*pct).clamp(1, MAX_PCT));
        }
        _ => {}
    }
}

/// A style's `crescendo` resolved once along its path: the per-press numbers, each held again to
/// its range. Read by `chain::crescendo_held` (the burst, the aura length and the stagger fill; the
/// hit stop is the app's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CrescendoGrant {
    pub burst_pct: u32,
    pub aura_pct: u32,
    pub stagger_pct: u32,
    /// Presentation only: no simulation outcome reads it.
    pub hit_stop_ticks: u32,
}

impl CrescendoGrant {
    /// The totals for `presses` A presses: the presses held to `MAX_COUNTED_PRESSES`, each number
    /// times them and held to its own cap. The one place the press bound is written down.
    pub(crate) fn held_at(&self, presses: u32) -> CrescendoGrant {
        use crate::expertise::{MAX_COUNTED_PRESSES, MAX_HIT_STOP_TICKS};
        let n = presses.min(MAX_COUNTED_PRESSES);
        let held = |per_press: u32, most: u32| per_press.saturating_mul(n).min(most);
        CrescendoGrant {
            burst_pct: held(self.burst_pct, crate::rewards::MAX_RANGE_PCT),
            aura_pct: held(self.aura_pct, MAX_PCT),
            stagger_pct: held(self.stagger_pct, MAX_PCT),
            hit_stop_ticks: held(self.hit_stop_ticks, MAX_HIT_STOP_TICKS),
        }
    }
}

/// A style's `smash_linger` resolved once along its path, every number held again to its range.
/// Read by `zones::open_smash_linger`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LingerGrant {
    pub steps: Vec<crate::expertise::StepRef>,
    pub ticks: u32,
    pub rate_ticks: u32,
    pub damage_pct: u32,
}

/// A style's Starfall kinds resolved once along its path, read through `World::starfall_of`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StarfallGrant {
    pub crescendo: Option<CrescendoGrant>,
    pub linger: Option<LingerGrant>,
}

/// `kind` laid over the Starfall grant `g`: a naming replaces the earlier one of its own kind
/// wholesale, every number held again to its range. A naming the validator would refuse (a
/// `crescendo` of four zeros; a `smash_linger` with no step, more than `MAX_LINGERS_PER_OWNER`
/// members, a step that is not a smash or one listed twice) changes nothing, and any other kind
/// changes nothing.
pub(in crate::sim) fn starfall_fold(g: &mut Option<StarfallGrant>, kind: &StyleKind) {
    use crate::event::Press;
    use crate::expertise::MAX_HIT_STOP_TICKS;
    use crate::limits::{MAX_LINGER_TICKS, MAX_LINGERS_PER_OWNER};
    match kind {
        StyleKind::Crescendo(c) => {
            if c.burst_pct == 0 && c.aura_pct == 0 && c.stagger_pct == 0 && c.hit_stop_ticks == 0 {
                return;
            }
            g.get_or_insert_with(StarfallGrant::default).crescendo = Some(CrescendoGrant {
                burst_pct: c.burst_pct.min(crate::rewards::MAX_RANGE_PCT),
                aura_pct: c.aura_pct.min(MAX_PCT),
                stagger_pct: c.stagger_pct.min(MAX_PCT),
                hit_stop_ticks: c.hit_stop_ticks.min(MAX_HIT_STOP_TICKS),
            });
        }
        StyleKind::SmashLinger(l) => {
            let mut members: Vec<Vec<Press>> = Vec::new();
            for step in &l.steps {
                let smash = crate::expertise::is_smash_step(step);
                let listed = step.members();
                if !smash || listed.iter().any(|m| members.contains(m)) {
                    return;
                }
                members.extend(listed);
            }
            if l.steps.is_empty() || members.len() > MAX_LINGERS_PER_OWNER {
                return;
            }
            let most = u32::from(MAX_LINGER_TICKS);
            let ticks = l.ticks.clamp(1, most);
            g.get_or_insert_with(StarfallGrant::default).linger = Some(LingerGrant {
                steps: l.steps.clone(),
                ticks,
                rate_ticks: l.rate_ticks.clamp(1, ticks),
                damage_pct: l.damage_pct.clamp(1, MAX_PCT),
            });
        }
        _ => {}
    }
}

/// The Starfall grant of each style and place of its path (see `grant_along`).
pub(super) fn grant_starfalls(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<StarfallGrant>> {
    grant_along(main, base, content, starfall_fold)
}

/// The reaction grant of each style and place of its path (see `grant_along`).
pub(super) fn grant_reactions(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<ReactionGrant>> {
    grant_along(main, base, content, reaction_fold)
}

/// The element grant of each style and place of its path (see `grant_along`).
pub(super) fn grant_element_ofs(
    main: &WeaponRef<Weapon>,
    base: Option<&Weapon>,
    content: &RunContent,
) -> Vec<Option<ElementOfGrant>> {
    grant_along(main, base, content, element_of_fold)
}
