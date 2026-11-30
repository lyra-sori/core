//! The style-kind checks: each closed kind's numbers, and the per-path and per-step rules.

use super::{
    Accent, AccentEffect, AreaBonus, AuraClass, Beat, BeatEffect, Breaker, BreakerEffect,
    BurstEffect, ComboTempo, CounterBonus, CounterEffect, Crescendo, Cull, CullEffect,
    CullThreshold, Drag, ElementOf, ElementSource, Encore, Gauge, GaugeSpend, GiantTrigger,
    KnockdownSteps, MAX_ACCENT_EFFECTS, MAX_BEAT_EFFECTS, MAX_BEAT_PERIOD, MAX_COUNTED_PRESSES,
    MAX_COUNTER_EFFECTS, MAX_CULL_EFFECTS, MAX_CULL_PCT, MAX_CULL_VULNERABLE_TICKS,
    MAX_DRAG_EFFECTS, MAX_DRAG_FORMS, MAX_GAUGE_SEGMENTS, MAX_HIT_STOP_TICKS, MAX_HOLD_MOVE_PCT,
    MAX_KNOCKDOWN_STEPS, MAX_LEVEL_KINDS, MAX_MARK_EFFECTS, MAX_PROC_PCT, MAX_RAM_CAP,
    MAX_REPEAT_AFTER_TICKS, MAX_RUNE_SURGE_STEPS, MAX_SEGMENT_EFFECTS, MAX_SMASH_REPEATS,
    MAX_SPIRIT_BLEED_STACKS, MAX_TEMPO_EFFECTS, MAX_TRIGGER_EFFECTS, MAX_VULNERABLE_AFTER_TICKS,
    MarkCap, MarkEffect, MarkSpread, ReactionForce, RideBonus, SegmentBurst, SegmentEffect,
    SmashLinger, SmashRepeat, Spirit, SpiritEffect, StatusApply, StatusApplyOn, StatusTune,
    StepGroup, StepRef, StoredFinisher, Style, StyleKind, TempoEffect, TriggerEffect, TriggerStart,
    style_levels,
};
use crate::event::Press;
use crate::fixed::Fx;
use crate::limits::{
    MAX_COUNTER_WINDOW_TICKS, MAX_ENCORE_TICKS, MAX_GAUGE_DAMAGE_PCT, MAX_LINGER_TICKS,
    MAX_LINGERS_PER_OWNER, MAX_PCT, MAX_SIZE_STACKS, MAX_SPIRIT_DECAY_TICKS, MAX_SPIRIT_LEVEL,
    MAX_TEMPO_STACKS, MAX_TRIGGER_TICKS, MAX_WEAPON_GAUGE,
};
use crate::registry;
use crate::rewards::{MAX_BURST_RADIUS_PX, MAX_RANGE_PCT, MAX_RUNE_HASTE_PCT};
use crate::run_stats::MAX_ATTACK_SPEED_PCT;
use crate::validate;
use crate::validate::limits::MAX_COMBO_DEPTH;

/// A gauge's numbers, each in its own range, and its full-gauge attack as a player's attack.
pub(super) fn check_gauge(issue: &mut impl FnMut(String, String), at: &str, g: &Gauge) {
    if !(1..=MAX_WEAPON_GAUGE).contains(&g.max) {
        issue(
            format!("{at}.max"),
            format!("1 to {MAX_WEAPON_GAUGE} (found {})", g.max),
        );
    }
    // The fill bounds are read against the gauge's own length; a `max` out of range is its own issue.
    let most = g.max.min(MAX_WEAPON_GAUGE);
    for (key, v) in [("per_step", g.per_step), ("per_hit", g.per_hit)] {
        if v > most {
            issue(
                format!("{at}.{key}"),
                format!("0 to the gauge's max {most} (found {v})"),
            );
        }
    }
    if g.per_soul > most {
        issue(
            format!("{at}.per_soul"),
            format!("0 to the gauge's max {most} (found {})", g.per_soul),
        );
    }
    if g.per_song > most {
        issue(
            format!("{at}.per_song"),
            format!("0 to the gauge's max {most} (found {})", g.per_song),
        );
    }
    if g.per_reaction > most {
        issue(
            format!("{at}.per_reaction"),
            format!("0 to the gauge's max {most} (found {})", g.per_reaction),
        );
    }
    if g.per_rune > most {
        issue(
            format!("{at}.per_rune"),
            format!("0 to the gauge's max {most} (found {})", g.per_rune),
        );
    }
    if g.outer_half_pct > MAX_PCT {
        issue(
            format!("{at}.outer_half_pct"),
            format!("0 to {MAX_PCT} (found {})", g.outer_half_pct),
        );
    } else if g.outer_half_pct != 0 && g.per_step == 0 {
        issue(
            format!("{at}.outer_half_pct"),
            "raises per_step, which is 0".into(),
        );
    }
    // `per_smash_hit` and `smash_cap` are named together, the hit inside the cap, the cap inside
    // the bar; `smash_cap` replaces `step_cap` for smash steps only.
    if g.smash_cap > most {
        issue(
            format!("{at}.smash_cap"),
            format!("0 to the gauge's max {most} (found {})", g.smash_cap),
        );
    }
    if g.per_smash_hit > most {
        issue(
            format!("{at}.per_smash_hit"),
            format!("0 to the gauge's max {most} (found {})", g.per_smash_hit),
        );
    } else if g.per_smash_hit != 0 && g.smash_cap == 0 {
        issue(format!("{at}.smash_cap"), "needs smash_cap".into());
    } else if g.smash_cap != 0 && g.per_smash_hit == 0 {
        issue(format!("{at}.smash_cap"), "needs per_smash_hit".into());
    } else if g.per_smash_hit > g.smash_cap {
        issue(
            format!("{at}.per_smash_hit"),
            format!(
                "at most smash_cap {} (found {})",
                g.smash_cap, g.per_smash_hit
            ),
        );
    }
    // `per_ram_hit` and `ram_cap` are named together; the cap counts enemies, never gauge units.
    if g.per_ram_hit > most {
        issue(
            format!("{at}.per_ram_hit"),
            format!("0 to the gauge's max {most} (found {})", g.per_ram_hit),
        );
    }
    if g.ram_cap > MAX_RAM_CAP {
        issue(
            format!("{at}.ram_cap"),
            format!("1 to {MAX_RAM_CAP} (found {})", g.ram_cap),
        );
    } else if g.per_ram_hit != 0 && g.ram_cap == 0 {
        issue(format!("{at}.ram_cap"), "needs ram_cap".into());
    } else if g.ram_cap != 0 && g.per_ram_hit == 0 {
        issue(format!("{at}.ram_cap"), "needs per_ram_hit".into());
    }
    if g.from_damage_pct > MAX_GAUGE_DAMAGE_PCT {
        issue(
            format!("{at}.from_damage_pct"),
            format!("0 to {MAX_GAUGE_DAMAGE_PCT} (found {})", g.from_damage_pct),
        );
    }
    if g.step_cap == 0 || g.step_cap > most {
        issue(
            format!("{at}.step_cap"),
            format!("1 to the gauge's max {most} (found {})", g.step_cap),
        );
    }
    let GaugeSpend::FullSmash { attack } = &g.spend;
    if let Err(found) = validate::validate_attack_ref(attack, registry::ENTRIES) {
        for f in found {
            issue(
                format!("{at}.spend.attack{}", f.path.trim_start_matches('$')),
                f.message,
            );
        }
    }
}

/// One slot per `SpiritEffect` variant (`name()` is the slot; a test keeps it equal to the schema's).
pub(super) const SPIRIT_EFFECT_KINDS: usize = 12;

/// One slot per `TriggerEffect` variant (`name()` is the slot; a test keeps it equal to the schema's).
/// The per-list cap `MAX_TRIGGER_EFFECTS` is a design bound, not this count.
pub(super) const TRIGGER_EFFECT_KINDS: usize = 10;

/// One slot per `CounterEffect` variant (`name()` is the slot; a test keeps it equal to the schema's).
pub(super) const COUNTER_EFFECT_KINDS: usize = 11;

/// One slot per `TempoEffect` variant (`name()` is the slot; a test keeps it equal to the schema's).
/// The per-list cap `MAX_TEMPO_EFFECTS` is a design bound, not this count.
pub(super) const TEMPO_EFFECT_KINDS: usize = 6;

/// One slot per `BeatEffect` variant (a test keeps it equal to the schema's).
pub(super) const BEAT_EFFECT_KINDS: usize = 2;

/// One slot per `SegmentEffect` variant (a test keeps it equal to the schema's).
pub(super) const SEGMENT_EFFECT_KINDS: usize = 2;

/// One slot per `DragForm` variant (a test keeps it equal to the schema's).
pub(super) const DRAG_FORM_KINDS: usize = 3;

/// One slot per `DragEffect` variant (a test keeps it equal to the schema's).
pub(super) const DRAG_EFFECT_KINDS: usize = 1;

/// One slot per `AccentEffect` variant (a test keeps it equal to the schema's).
pub(super) const ACCENT_EFFECT_KINDS: usize = 1;

/// One slot per `MarkEffect` variant (a test keeps it equal to the schema's).
pub(super) const MARK_EFFECT_KINDS: usize = 3;

/// The mark cap's numbers, each in its own range; an effect is named once.
pub(super) fn check_mark_cap(issue: &mut impl FnMut(String, String), at: &str, m: &MarkCap) {
    check_range(
        issue,
        at,
        "cap",
        m.cap,
        (1, u32::from(crate::statuses::MAX_ROW_STACK_CAP)),
    );
    if m.effects.len() > MAX_MARK_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "0 to {MAX_MARK_EFFECTS} effects (found {})",
                m.effects.len()
            ),
        );
    }
    let mut seen = [false; MARK_EFFECT_KINDS];
    for (e, effect) in m.effects.iter().enumerate().take(MAX_MARK_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        match effect {
            MarkEffect::Doom { delay_ticks, pct } => {
                check_range(
                    issue,
                    &at,
                    "delay_ticks",
                    *delay_ticks,
                    (1, super::MAX_REPEAT_AFTER_TICKS),
                );
                check_range(issue, &at, "pct", *pct, (1, MAX_PCT));
            }
            MarkEffect::VsStatus { row, pct } => {
                check_row_id(issue, &at, row);
                check_range(issue, &at, "pct", *pct, (1, MAX_PCT));
            }
            MarkEffect::KillMarks { radius, stacks } => {
                check_range(
                    issue,
                    &at,
                    "radius",
                    *radius,
                    (1, crate::statuses::MAX_STATUS_RADIUS_PX),
                );
                check_range(
                    issue,
                    &at,
                    "stacks",
                    *stacks,
                    (1, u32::from(crate::statuses::MAX_ROW_STACK_CAP)),
                );
            }
        }
        if std::mem::replace(&mut seen[effect.name()], true) {
            issue(at, "the kind already names this effect".into());
        }
    }
}

/// The segment burst's numbers, each in its own range; an effect is named once and a refund is
/// held to the kind's own segments. Its gauge prerequisite and the first naming's `segments` are
/// `check_step_once`'s.
pub(super) fn check_segment_burst(
    issue: &mut impl FnMut(String, String),
    at: &str,
    b: &SegmentBurst,
) {
    let most = u32::from(MAX_GAUGE_SEGMENTS);
    check_range(issue, at, "segments", b.segments, (2, most));
    check_range(
        issue,
        at,
        "radius_px",
        b.radius_px,
        (1, MAX_BURST_RADIUS_PX),
    );
    check_range(issue, at, "damage_pct", b.damage_pct, (1, MAX_PCT));
    if b.effects.len() > MAX_SEGMENT_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "0 to {MAX_SEGMENT_EFFECTS} effects (found {})",
                b.effects.len()
            ),
        );
    }
    let mut seen = [false; SEGMENT_EFFECT_KINDS];
    for (e, effect) in b.effects.iter().enumerate().take(MAX_SEGMENT_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        match effect {
            SegmentEffect::SweepRefund { segments } => {
                // A refund larger than the bar is dead data; a `segments` out of range reads its
                // own issue only.
                let kind_most = b.segments.clamp(2, most);
                if !(1..=most).contains(segments) {
                    issue(
                        format!("{at}.segments"),
                        format!("1 to {most} (found {segments})"),
                    );
                } else if *segments > kind_most {
                    issue(
                        format!("{at}.segments"),
                        format!("1 to the kind's segments {kind_most} (found {segments})"),
                    );
                }
            }
            SegmentEffect::FullBurst {
                radius_px,
                damage_pct,
            } => {
                check_range(
                    issue,
                    &at,
                    "radius_px",
                    *radius_px,
                    (1, MAX_BURST_RADIUS_PX),
                );
                check_range(issue, &at, "damage_pct", *damage_pct, (1, MAX_PCT));
            }
        }
        if std::mem::replace(&mut seen[effect.name()], true) {
            issue(at, "the kind already names this effect".into());
        }
    }
}

/// The ride bonus's numbers: each percent 0 (not named) to `MAX_PCT`, at least one named, and
/// `on_beat` only with a length bonus. Its beat prerequisite is `check_step_once`'s.
pub(super) fn check_ride_bonus(issue: &mut impl FnMut(String, String), at: &str, r: &RideBonus) {
    check_range(issue, at, "max_ticks_pct", r.max_ticks_pct, (0, MAX_PCT));
    check_range(issue, at, "ram_pct", r.ram_pct, (0, MAX_PCT));
    if r.max_ticks_pct == 0 && r.ram_pct == 0 {
        issue(
            at.to_owned(),
            "names at least one of max_ticks_pct and ram_pct".into(),
        );
    }
    if r.on_beat && r.max_ticks_pct == 0 {
        issue(format!("{at}.on_beat"), "needs max_ticks_pct".into());
    }
}

/// The drag's numbers: `cap` 1 to `MAX_DRAGGED`, 1 to `MAX_DRAG_FORMS` forms and 0 to
/// `MAX_DRAG_EFFECTS` effects, each named once.
pub(super) fn check_drag(issue: &mut impl FnMut(String, String), at: &str, d: &Drag) {
    check_range(
        issue,
        at,
        "cap",
        d.cap,
        (1, u32::from(crate::limits::MAX_DRAGGED)),
    );
    if !(1..=MAX_DRAG_FORMS).contains(&d.forms.len()) {
        issue(
            format!("{at}.forms"),
            format!("1 to {MAX_DRAG_FORMS} forms (found {})", d.forms.len()),
        );
    }
    let mut seen = [false; DRAG_FORM_KINDS];
    for (f, form) in d.forms.iter().enumerate().take(MAX_DRAG_FORMS) {
        if std::mem::replace(&mut seen[form.name()], true) {
            issue(
                format!("{at}.forms[{f}]"),
                "the kind already names this form".into(),
            );
        }
    }
    if d.effects.len() > MAX_DRAG_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "0 to {MAX_DRAG_EFFECTS} effects (found {})",
                d.effects.len()
            ),
        );
    }
    let mut seen = [false; DRAG_EFFECT_KINDS];
    for (e, effect) in d.effects.iter().enumerate().take(MAX_DRAG_EFFECTS + 1) {
        if std::mem::replace(&mut seen[effect.name()], true) {
            issue(
                format!("{at}.effects[{e}]"),
                "the kind already names this effect".into(),
            );
        }
    }
}

/// An `element_of`: a fixed source is an element, exactly one selector, a path of legal length.
pub(super) fn check_element_of(issue: &mut impl FnMut(String, String), at: &str, e: &ElementOf) {
    if let ElementSource::Fixed(t) = e.source
        && t.is_physical()
    {
        issue(
            format!("{at}.source"),
            "an element, not an attack type".into(),
        );
    }
    match (&e.steps, e.full_gauge) {
        (None, false) => issue(at.to_string(), "names one of steps and full_gauge".into()),
        (Some(_), true) => issue(
            at.to_string(),
            "names one of steps and full_gauge, not both".into(),
        ),
        _ => {}
    }
    if let Some(step) = &e.steps {
        check_step_len_at(issue, &format!("{at}.steps"), step);
    }
}

/// A `reaction_force`: exactly one selector, a path of legal length, a spirit level in range, a
/// press count that fits the path and needs `steps`. The gauge and spirit prerequisites are
/// `check_step_once`'s.
pub(super) fn check_reaction_force(
    issue: &mut impl FnMut(String, String),
    at: &str,
    f: &ReactionForce,
) {
    match (&f.steps, f.full_gauge) {
        (None, false) => issue(at.to_string(), "names one of steps and full_gauge".into()),
        (Some(_), true) => issue(
            at.to_string(),
            "names one of steps and full_gauge, not both".into(),
        ),
        _ => {}
    }
    if let Some(step) = &f.steps {
        check_step_len_at(issue, &format!("{at}.steps"), step);
    }
    if let Some(s) = f.min_spirit {
        check_range(issue, at, "min_spirit", s, (1, u32::from(MAX_SPIRIT_LEVEL)));
    }
    if let Some(p) = f.min_presses {
        check_range(issue, at, "min_presses", p, (1, MAX_COMBO_DEPTH - 1));
        if f.full_gauge {
            issue(
                format!("{at}.min_presses"),
                "needs steps: the full-gauge attack has no presses".into(),
            );
        }
    }
}

/// The set a drag's forms name, one slot per `DragForm` variant.
fn drag_form_set(d: &Drag) -> [bool; DRAG_FORM_KINDS] {
    let mut set = [false; DRAG_FORM_KINDS];
    for form in d.forms.iter().take(MAX_DRAG_FORMS) {
        set[form.name()] = true;
    }
    set
}

/// The mark spread's numbers, each in its own range. Its mark cap prerequisite is
/// `check_step_once`'s.
pub(super) fn check_mark_spread(issue: &mut impl FnMut(String, String), at: &str, m: &MarkSpread) {
    check_range(
        issue,
        at,
        "count",
        m.count,
        (1, u32::from(crate::statuses::MAX_SPREAD_COUNT)),
    );
    check_range(
        issue,
        at,
        "radius",
        m.radius,
        (1, crate::statuses::MAX_STATUS_RADIUS_PX),
    );
}

/// The beat's numbers, each in its own range; the window and the snap are each below half the
/// period, so the two never overlap; an effect is named once.
pub(super) fn check_beat(issue: &mut impl FnMut(String, String), at: &str, b: &Beat) {
    check_range(
        issue,
        at,
        "period_ticks",
        b.period_ticks,
        (3, MAX_BEAT_PERIOD),
    );
    check_range(
        issue,
        at,
        "window_ticks",
        b.window_ticks,
        (1, MAX_BEAT_PERIOD),
    );
    check_range(issue, at, "snap_ticks", b.snap_ticks, (0, MAX_BEAT_PERIOD));
    check_range(issue, at, "on_beat_pct", b.on_beat_pct, (1, MAX_PCT));
    if (3..=MAX_BEAT_PERIOD).contains(&b.period_ticks) {
        for (key, v) in [
            ("window_ticks", b.window_ticks),
            ("snap_ticks", b.snap_ticks),
        ] {
            if v <= MAX_BEAT_PERIOD && 2 * v >= b.period_ticks {
                issue(
                    format!("{at}.{key}"),
                    format!(
                        "below half the period (found {v} with a period of {})",
                        b.period_ticks
                    ),
                );
            }
        }
    }
    if b.effects.len() > MAX_BEAT_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "0 to {MAX_BEAT_EFFECTS} effects (found {})",
                b.effects.len()
            ),
        );
    }
    let mut seen = [false; BEAT_EFFECT_KINDS];
    for (e, effect) in b.effects.iter().enumerate().take(MAX_BEAT_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        if let BeatEffect::SongTicks { ticks } = effect {
            check_range(
                issue,
                &at,
                "ticks",
                *ticks,
                (1, u32::from(crate::limits::MAX_SONG_TICKS)),
            );
        }
        if std::mem::replace(&mut seen[effect.name()], true) {
            issue(at, "the kind already names this effect".into());
        }
    }
}

/// The accent's numbers, each in its own range; an effect is named once. Its beat prerequisite
/// is `check_step_once`'s.
pub(super) fn check_accent(issue: &mut impl FnMut(String, String), at: &str, a: &Accent) {
    check_range(
        issue,
        at,
        "every",
        a.every,
        (2, u32::from(crate::limits::MAX_ACCENT_EVERY)),
    );
    check_range(issue, at, "range_pct", a.range_pct, (0, MAX_RANGE_PCT));
    check_range(issue, at, "stagger_pct", a.stagger_pct, (0, MAX_PCT));
    if a.effects.len() > MAX_ACCENT_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "0 to {MAX_ACCENT_EFFECTS} effects (found {})",
                a.effects.len()
            ),
        );
    }
    let mut seen = [false; ACCENT_EFFECT_KINDS];
    for (e, effect) in a.effects.iter().enumerate().take(MAX_ACCENT_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        let AccentEffect::Spin {
            radius_px,
            damage_pct,
            ..
        } = effect;
        check_range(
            issue,
            &at,
            "radius_px",
            *radius_px,
            (1, MAX_BURST_RADIUS_PX),
        );
        check_range(issue, &at, "damage_pct", *damage_pct, (1, MAX_PCT));
        if std::mem::replace(&mut seen[effect.name()], true) {
            issue(at, "the kind already names this effect".into());
        }
    }
}

/// The stored finisher's numbers: one path of 2 to `MAX_COMBO_DEPTH` presses ending in a smash,
/// `slots` and `song_pct` in range.
pub(super) fn check_stored_finisher(
    issue: &mut impl FnMut(String, String),
    at: &str,
    s: &StoredFinisher,
) {
    match &s.step {
        StepRef::Group(_) => issue(
            format!("{at}.step"),
            "a stored finisher names one path".into(),
        ),
        StepRef::Path(p) => {
            if p.len() < 2 || p.len() > MAX_COMBO_DEPTH as usize {
                issue(
                    format!("{at}.step"),
                    format!("2 to {MAX_COMBO_DEPTH} presses (found {})", p.len()),
                );
            } else if p.last() != Some(&Press::Smash) {
                issue(
                    format!("{at}.step"),
                    "a stored finisher stores a smash path".into(),
                );
            }
        }
    }
    check_range(
        issue,
        at,
        "slots",
        s.slots,
        (1, u32::from(crate::limits::MAX_STORED_SLOTS)),
    );
    if let Some(pct) = s.song_pct {
        check_range(issue, at, "song_pct", pct, (1, MAX_PCT));
    }
}

/// A spirit's numbers, each in its own range; a level names an effect once.
pub(super) fn check_spirit(issue: &mut impl FnMut(String, String), at: &str, s: &Spirit) {
    if !(1..=u32::from(MAX_SPIRIT_DECAY_TICKS)).contains(&s.decay_ticks) {
        issue(
            format!("{at}.decay_ticks"),
            format!("1 to {MAX_SPIRIT_DECAY_TICKS} (found {})", s.decay_ticks),
        );
    }
    if s.levels.is_empty() || s.levels.len() > usize::from(MAX_SPIRIT_LEVEL) {
        issue(
            format!("{at}.levels"),
            format!("1 to {MAX_SPIRIT_LEVEL} levels (found {})", s.levels.len()),
        );
    }
    if let Some(r) = s
        .raise_per_smash
        .filter(|r| !(1..=MAX_SPIRIT_LEVEL).contains(r))
    {
        issue(
            format!("{at}.raise_per_smash"),
            format!("1 to {MAX_SPIRIT_LEVEL} (found {r})"),
        );
    }
    for (l, level) in s
        .levels
        .iter()
        .enumerate()
        .take(usize::from(MAX_SPIRIT_LEVEL))
    {
        let mut seen = [false; SPIRIT_EFFECT_KINDS];
        for (e, effect) in level.iter().enumerate() {
            let at = format!("{at}.levels[{l}][{e}]");
            let scalar = match effect {
                SpiritEffect::DamagePct { pct } => Some(("pct", *pct, MAX_PCT)),
                SpiritEffect::RangePct { pct } => Some(("pct", *pct, MAX_RANGE_PCT)),
                SpiritEffect::SmashBleedStacks { stacks } => {
                    Some(("stacks", *stacks, MAX_SPIRIT_BLEED_STACKS))
                }
                SpiritEffect::SizeStackCap { stacks }
                | SpiritEffect::SizeStacksPerHit { stacks } => {
                    Some(("stacks", *stacks, u32::from(MAX_SIZE_STACKS)))
                }
                SpiritEffect::SizeStackTicksPct { pct } | SpiritEffect::GaugeFillPct { pct } => {
                    Some(("pct", *pct, MAX_PCT))
                }
                SpiritEffect::RuneCooldownPct { pct } => Some(("pct", *pct, MAX_RUNE_HASTE_PCT)),
                SpiritEffect::ExtraPresses { presses } => {
                    Some(("presses", *presses, MAX_COUNTED_PRESSES))
                }
                SpiritEffect::NormalPull { distance, ticks } => {
                    let most = validate::limits::MAX_PULL_DISTANCE;
                    if !(Fx::px(1).0..=most).contains(&distance.0) {
                        issue(
                            format!("{at}.distance"),
                            format!("{} to {most} (found {})", Fx::px(1).0, distance.0),
                        );
                    }
                    let most = validate::limits::MAX_PULL_TICKS;
                    if !(1..=most).contains(ticks) {
                        issue(
                            format!("{at}.ticks"),
                            format!("1 to {most} (found {ticks})"),
                        );
                    }
                    None
                }
                SpiritEffect::RuneSurge { steps } => {
                    check_rune_surge(issue, &at, steps);
                    None
                }
                SpiritEffect::SmashRepeat { repeats } => {
                    check_smash_repeats(issue, &at, repeats);
                    None
                }
            };
            if let Some((key, v, most)) = scalar
                && !(1..=most).contains(&v)
            {
                issue(format!("{at}.{key}"), format!("1 to {most} (found {v})"));
            }
            let slot = &mut seen[usize::from(effect.name())];
            if *slot {
                issue(at, "the level already names this effect".into());
            }
            *slot = true;
        }
    }
}

/// A `rune_surge`'s steps: a bounded list of legal steps, none sharing a member with another.
fn check_rune_surge(issue: &mut impl FnMut(String, String), at: &str, steps: &[StepRef]) {
    if steps.len() > MAX_RUNE_SURGE_STEPS {
        issue(
            format!("{at}.steps"),
            format!("0 to {MAX_RUNE_SURGE_STEPS} steps (found {})", steps.len()),
        );
    }
    let mut taken: Vec<Vec<Press>> = Vec::new();
    for (i, step) in steps.iter().enumerate().take(MAX_RUNE_SURGE_STEPS) {
        let at = format!("{at}.steps[{i}]");
        // `check_step_len` names the step's own field; this entry is the step.
        check_step_len(
            &mut |path: String, message| {
                issue(path.trim_end_matches(".step").to_string(), message);
            },
            &at,
            step,
        );
        if claims(&mut taken, step) {
            issue(at, "already listed".into());
        }
    }
}

/// A `smash_repeat`'s entries: a bounded list, each number in its own range.
fn check_smash_repeats(issue: &mut impl FnMut(String, String), at: &str, repeats: &[SmashRepeat]) {
    if repeats.is_empty() || repeats.len() > MAX_SMASH_REPEATS {
        issue(
            format!("{at}.repeats"),
            format!("1 to {MAX_SMASH_REPEATS} repeats (found {})", repeats.len()),
        );
    }
    for (r, repeat) in repeats.iter().enumerate().take(MAX_SMASH_REPEATS) {
        let at = format!("{at}.repeats[{r}]");
        let numbers = [
            ("after_ticks", repeat.after_ticks, MAX_REPEAT_AFTER_TICKS),
            ("repeat_pct", repeat.repeat_pct, MAX_PCT),
        ];
        let levels = repeat.min_charge_level.map(|m| {
            let most = u32::try_from(validate::limits::MAX_CHARGE_LEVELS).unwrap_or(u32::MAX);
            ("min_charge_level", m, most)
        });
        for (key, v, most) in numbers.into_iter().chain(levels) {
            if !(1..=most).contains(&v) {
                issue(format!("{at}.{key}"), format!("1 to {most} (found {v})"));
            }
        }
    }
}

/// A combo tempo's numbers, each in its own range; it names an effect once and, unless an
/// earlier level of the path named the kind (`later`), names `speed_pct` and keeps the stacks'
/// total speed within the attack speed ceiling (a later level's fold is `check_step_once`'s).
pub(super) fn check_combo_tempo(
    issue: &mut impl FnMut(String, String),
    at: &str,
    t: &ComboTempo,
    later: bool,
) {
    let max = u64::from(MAX_TEMPO_STACKS);
    if !(1..=max).contains(&u64::from(t.max_stacks)) {
        issue(
            format!("{at}.max_stacks"),
            format!("1 to {MAX_TEMPO_STACKS} (found {})", t.max_stacks),
        );
    }
    let least = usize::from(!later);
    if t.effects.len() < least || t.effects.len() > MAX_TEMPO_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "{least} to {MAX_TEMPO_EFFECTS} effects (found {})",
                t.effects.len()
            ),
        );
    }
    let mut seen = [false; TEMPO_EFFECT_KINDS];
    let mut speed = None;
    for (e, effect) in t.effects.iter().enumerate().take(MAX_TEMPO_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        if let TempoEffect::SpeedPct { pct } = effect {
            if !(1..=MAX_ATTACK_SPEED_PCT).contains(pct) {
                issue(
                    format!("{at}.pct"),
                    format!("1 to {MAX_ATTACK_SPEED_PCT} (found {pct})"),
                );
            }
            speed.get_or_insert(*pct);
        }
        if let TempoEffect::RangePctAtFull { pct } = effect
            && !(1..=MAX_RANGE_PCT).contains(pct)
        {
            issue(
                format!("{at}.pct"),
                format!("1 to {MAX_RANGE_PCT} (found {pct})"),
            );
        }
        let slot = &mut seen[usize::from(effect.name())];
        if *slot {
            issue(at, "the kind already names this effect".into());
        }
        *slot = true;
    }
    if !later && !t.effects.is_empty() && t.effects.len() <= MAX_TEMPO_EFFECTS {
        match speed {
            None => issue(format!("{at}.effects"), "names no speed_pct".into()),
            Some(pct) if (1..=MAX_ATTACK_SPEED_PCT).contains(&pct) => {
                let total = u64::from(t.max_stacks) * u64::from(pct);
                if total > u64::from(MAX_ATTACK_SPEED_PCT) {
                    issue(
                        format!("{at}.effects"),
                        format!(
                            "max_stacks times speed_pct is at most {MAX_ATTACK_SPEED_PCT} (found {total})"
                        ),
                    );
                }
            }
            Some(_) => {}
        }
    }
}

/// A giant trigger's numbers, each in its own range; it names an effect once, and names at
/// least one unless an earlier level of the path named the kind (`later`).
pub(super) fn check_giant_trigger(
    issue: &mut impl FnMut(String, String),
    at: &str,
    t: &GiantTrigger,
    later: bool,
) {
    if !(1..=u32::from(MAX_TRIGGER_TICKS)).contains(&t.ticks) {
        issue(
            format!("{at}.ticks"),
            format!("1 to {MAX_TRIGGER_TICKS} (found {})", t.ticks),
        );
    }
    let least = usize::from(!later);
    if t.effects.len() < least || t.effects.len() > MAX_TRIGGER_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "{least} to {MAX_TRIGGER_EFFECTS} effects (found {})",
                t.effects.len()
            ),
        );
    }
    let mut seen = [false; TRIGGER_EFFECT_KINDS];
    for (e, effect) in t.effects.iter().enumerate().take(MAX_TRIGGER_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        let bound = match effect {
            TriggerEffect::RangePct { pct } => Some((*pct, 1, MAX_RANGE_PCT)),
            TriggerEffect::SmashPct { pct } => Some((*pct, 1, MAX_PCT)),
            TriggerEffect::RallyPct { pct } => Some((*pct, 101, MAX_PCT)),
            TriggerEffect::HoldMovePct { pct } => Some((*pct, 1, MAX_HOLD_MOVE_PCT)),
            TriggerEffect::SpeedPct { pct } => Some((*pct, 1, MAX_ATTACK_SPEED_PCT)),
            TriggerEffect::SoulHealPct { pct } => Some((*pct, 101, MAX_PCT)),
            TriggerEffect::SuperArmour {} | TriggerEffect::EndRing {} => None,
            TriggerEffect::HarvestExtend { ticks, max_ticks } => {
                let most = u32::from(crate::limits::MAX_HARVEST_EXTEND_TICKS);
                for (key, v) in [("ticks", *ticks), ("max_ticks", *max_ticks)] {
                    if !(1..=most).contains(&u32::from(v)) {
                        issue(format!("{at}.{key}"), format!("1 to {most} (found {v})"));
                    }
                }
                if ticks > max_ticks {
                    issue(
                        format!("{at}.ticks"),
                        format!("at most max_ticks {max_ticks} (found {ticks})"),
                    );
                }
                None
            }
            TriggerEffect::Rally {
                add_pct,
                ticks,
                regain_pct,
            } => {
                let most = u32::from(crate::limits::MAX_RALLY_TICKS);
                for (key, v, hi) in [
                    ("add_pct", *add_pct, 100),
                    ("ticks", u32::from(*ticks), most),
                    ("regain_pct", *regain_pct, MAX_PCT),
                ] {
                    if !(1..=hi).contains(&v) {
                        issue(format!("{at}.{key}"), format!("1 to {hi} (found {v})"));
                    }
                }
                None
            }
        };
        if let Some((pct, lo, hi)) = bound
            && !(lo..=hi).contains(&pct)
        {
            issue(format!("{at}.pct"), format!("{lo} to {hi} (found {pct})"));
        }
        let slot = &mut seen[usize::from(effect.name())];
        if *slot {
            issue(at, "the kind already names this effect".into());
        }
        *slot = true;
    }
}

/// A breaker's numbers, each in its own range; it names an effect once, its burst too.
pub(super) fn check_breaker(issue: &mut impl FnMut(String, String), at: &str, b: &Breaker) {
    if b.effects.is_empty() || b.effects.len() > 5 {
        issue(
            format!("{at}.effects"),
            format!("1 to 5 effects (found {})", b.effects.len()),
        );
    }
    let mut seen = [false; 5];
    for (e, effect) in b.effects.iter().enumerate().take(5) {
        let at = format!("{at}.effects[{e}]");
        match effect {
            BreakerEffect::StaggerPct { pct }
            | BreakerEffect::PoisePct { pct }
            | BreakerEffect::PartBreakPct { pct }
            | BreakerEffect::StaggerTicksPct { pct } => {
                if !(101..=MAX_PCT).contains(pct) {
                    issue(
                        format!("{at}.pct"),
                        format!("101 to {MAX_PCT} (found {pct})"),
                    );
                }
            }
            BreakerEffect::OnStaggerBurst { radius_px, effects } => {
                if !(1..=MAX_BURST_RADIUS_PX).contains(radius_px) {
                    issue(
                        format!("{at}.radius_px"),
                        format!("1 to {MAX_BURST_RADIUS_PX} (found {radius_px})"),
                    );
                }
                check_burst(issue, &at, effects);
            }
        }
        let slot = &mut seen[usize::from(effect.name())];
        if *slot {
            issue(at, "the kind already names this effect".into());
        }
        *slot = true;
    }
}

/// A burst's effects: 1 to 3, each in its own range, each variant once.
fn check_burst(issue: &mut impl FnMut(String, String), at: &str, effects: &[BurstEffect]) {
    if effects.is_empty() || effects.len() > 3 {
        issue(
            format!("{at}.effects"),
            format!("1 to 3 effects (found {})", effects.len()),
        );
    }
    let mut seen = [false; 3];
    for (e, effect) in effects.iter().enumerate().take(3) {
        let at = format!("{at}.effects[{e}]");
        match effect {
            BurstEffect::DamagePct { pct } => {
                if !(1..=MAX_PCT).contains(pct) {
                    issue(format!("{at}.pct"), format!("1 to {MAX_PCT} (found {pct})"));
                }
            }
            BurstEffect::StunTicks { ticks } => {
                let max = validate::limits::MAX_STUN_TICKS;
                if !(1..=max).contains(ticks) {
                    issue(format!("{at}.ticks"), format!("1 to {max} (found {ticks})"));
                }
            }
            BurstEffect::KnockDown {} => {}
        }
        let slot = &mut seen[usize::from(effect.name())];
        if *slot {
            issue(at, "the burst already names this effect".into());
        }
        *slot = true;
    }
}

/// A counter bonus's numbers, each in its own range; it names an effect once, and names at
/// least one unless an earlier level of the path named the kind (`later`).
pub(super) fn check_counter_bonus(
    issue: &mut impl FnMut(String, String),
    at: &str,
    c: &CounterBonus,
    later: bool,
) {
    if !(1..=u32::from(MAX_COUNTER_WINDOW_TICKS)).contains(&c.window_ticks) {
        issue(
            format!("{at}.window_ticks"),
            format!("1 to {MAX_COUNTER_WINDOW_TICKS} (found {})", c.window_ticks),
        );
    }
    let least = usize::from(!later);
    if c.effects.len() < least || c.effects.len() > MAX_COUNTER_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "{least} to {MAX_COUNTER_EFFECTS} effects (found {})",
                c.effects.len()
            ),
        );
    }
    let mut seen = [false; COUNTER_EFFECT_KINDS];
    for (e, effect) in c.effects.iter().enumerate().take(MAX_COUNTER_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        let (key, v, lo, hi) = match effect {
            CounterEffect::PullRound { radius_px, ticks } => {
                let most = validate::limits::MAX_PULL_TICKS;
                if !(1..=most).contains(ticks) {
                    issue(
                        format!("{at}.ticks"),
                        format!("1 to {most} (found {ticks})"),
                    );
                }
                (
                    "radius_px",
                    i64::from(*radius_px),
                    1,
                    i64::from(MAX_BURST_RADIUS_PX),
                )
            }
            CounterEffect::ClearBullets { radius_px } => (
                "radius_px",
                i64::from(*radius_px),
                1,
                i64::from(MAX_BURST_RADIUS_PX),
            ),
            CounterEffect::RefundEvade {}
            | CounterEffect::FillSizeStacks {}
            | CounterEffect::FireRunes {}
            | CounterEffect::HarvestOnKill {} => {
                if std::mem::replace(&mut seen[usize::from(effect.name())], true) {
                    issue(at, "the kind already names this effect".into());
                }
                continue;
            }
            CounterEffect::GaugeFillPct { pct } => ("pct", i64::from(*pct), 1, 100),
            CounterEffect::DamagePct { pct } => ("pct", i64::from(*pct), 1, i64::from(MAX_PCT)),
            CounterEffect::StaggerPct { pct } => ("pct", i64::from(*pct), 101, i64::from(MAX_PCT)),
            CounterEffect::StunTicks { ticks } => (
                "ticks",
                i64::from(*ticks),
                1,
                i64::from(validate::limits::MAX_STUN_TICKS),
            ),
            CounterEffect::Advance { distance } => (
                "distance",
                i64::from(distance.0),
                i64::from(Fx::px(1).0),
                i64::from(Fx::px(crate::limits::MAX_ADVANCE_DISTANCE).0),
            ),
        };
        if !(lo..=hi).contains(&v) {
            issue(format!("{at}.{key}"), format!("{lo} to {hi} (found {v})"));
        }
        let slot = &mut seen[usize::from(effect.name())];
        if *slot {
            issue(at, "the kind already names this effect".into());
        }
        *slot = true;
    }
}

pub(super) fn check_step_len(issue: &mut impl FnMut(String, String), at: &str, step: &StepRef) {
    check_step_len_at(issue, &format!("{at}.step"), step);
}

/// A step's length, reported at `path` itself (a list entry such as `.steps[2]`).
pub(super) fn check_step_len_at(
    issue: &mut impl FnMut(String, String),
    path: &str,
    step: &StepRef,
) {
    let StepRef::Path(step) = step else {
        return;
    };
    if step.is_empty() || step.len() > MAX_COMBO_DEPTH as usize {
        issue(
            path.to_string(),
            format!("1 to {MAX_COMBO_DEPTH} presses (found {})", step.len()),
        );
    }
}

/// A value in `lo..=hi`, or an issue at `at.key`.
fn check_range(
    issue: &mut impl FnMut(String, String),
    at: &str,
    key: &str,
    value: u32,
    (lo, hi): (u32, u32),
) {
    if !(lo..=hi).contains(&value) {
        issue(
            format!("{at}.{key}"),
            format!("{lo} to {hi} (found {value})"),
        );
    }
}

/// An encore's numbers, each in its own range, and its step as a step of one to
/// `MAX_COMBO_DEPTH` presses.
pub(super) fn check_encore(issue: &mut impl FnMut(String, String), at: &str, e: &Encore) {
    check_step_len(issue, at, &e.step);
    let skip_most = MAX_COMBO_DEPTH - 2;
    check_range(issue, at, "skip_presses", e.skip_presses, (1, skip_most));
    check_range(
        issue,
        at,
        "ticks",
        e.ticks,
        (1, u32::from(MAX_ENCORE_TICKS)),
    );
    check_range(
        issue,
        at,
        "speed_pct",
        e.speed_pct,
        (1, MAX_ATTACK_SPEED_PCT),
    );
    if let Some(w) = e.wave_presses {
        check_range(issue, at, "wave_presses", w, (1, MAX_COUNTED_PRESSES));
    }
}

/// The knockdown steps' numbers; `later` is whether an earlier level of the path names the kind
/// (it may then list no step, if it names an effect). No member is listed twice in the level.
pub(super) fn check_knockdown(
    issue: &mut impl FnMut(String, String),
    at: &str,
    k: &KnockdownSteps,
    later: bool,
) {
    let least = usize::from(!later);
    if k.steps.len() < least || k.steps.len() > MAX_KNOCKDOWN_STEPS {
        issue(
            format!("{at}.steps"),
            format!(
                "{least} to {MAX_KNOCKDOWN_STEPS} steps (found {})",
                k.steps.len()
            ),
        );
    }
    let mut listed: Vec<Vec<Press>> = Vec::new();
    for (i, step) in k.steps.iter().enumerate().take(MAX_KNOCKDOWN_STEPS) {
        let entry = format!("{at}.steps[{i}]");
        check_step_len_at(issue, &entry, step);
        if claims(&mut listed, step) {
            issue(entry, "the step is already listed".into());
        }
    }
    if let Some(v) = k.vulnerable_after {
        check_range(
            issue,
            at,
            "vulnerable_after",
            v,
            (1, MAX_VULNERABLE_AFTER_TICKS),
        );
    }
    if let Some(hit) = &k.second_hit {
        let hit_at = format!("{at}.second_hit");
        check_range(issue, &hit_at, "pct", hit.pct, (1, MAX_PCT));
        if hit.steps.is_empty() || hit.steps.len() > MAX_KNOCKDOWN_STEPS {
            issue(
                format!("{hit_at}.steps"),
                format!(
                    "1 to {MAX_KNOCKDOWN_STEPS} steps (found {})",
                    hit.steps.len()
                ),
            );
        }
        let mut named: Vec<Vec<Press>> = Vec::new();
        for (i, step) in hit.steps.iter().enumerate().take(MAX_KNOCKDOWN_STEPS) {
            let entry = format!("{hit_at}.steps[{i}]");
            check_step_len_at(issue, &entry, step);
            if claims(&mut named, step) {
                issue(entry, "the step is already listed".into());
            }
        }
    }
    if later && k.steps.is_empty() && k.vulnerable_after.is_none() && k.second_hit.is_none() {
        issue(at.to_string(), "the kind names nothing".into());
    }
}

/// The area bonus's numbers; at least one is named.
pub(super) fn check_area_bonus(issue: &mut impl FnMut(String, String), at: &str, a: &AreaBonus) {
    if a.ticks_pct.is_none() && a.range_pct.is_none() && a.proc_pct.is_none() {
        issue(at.to_string(), "the kind names no effect".into());
    }
    if let Some(t) = a.ticks_pct {
        check_range(issue, at, "ticks_pct", t, (1, MAX_PCT));
    }
    if let Some(r) = a.range_pct {
        check_range(issue, at, "range_pct", r, (1, MAX_RANGE_PCT));
    }
    if let Some(p) = a.proc_pct {
        check_range(issue, at, "proc_pct", p, (1, MAX_PROC_PCT));
    }
}

/// A `status_apply`: a well formed row, 1 to `MAX_ROW_STACK_CAP` stacks, a step selector that
/// selects a hit of its class.
pub(super) fn check_status_apply(
    issue: &mut impl FnMut(String, String),
    at: &str,
    a: &StatusApply,
) {
    check_row_id(issue, at, &a.row);
    check_range(
        issue,
        at,
        "stacks",
        a.stacks,
        (1, u32::from(crate::statuses::MAX_ROW_STACK_CAP)),
    );
    let Some(step) = &a.steps else {
        return;
    };
    check_step_len_at(issue, &format!("{at}.steps"), step);
    let (here, want) = match (a.on, step) {
        (StatusApplyOn::Counter, _) => {
            issue(format!("{at}.steps"), "a counter is one step".into());
            return;
        }
        (StatusApplyOn::NormalHit, StepRef::Group(StepGroup::Smashes)) => ("smashes", "normal"),
        (StatusApplyOn::SmashHit, StepRef::Group(StepGroup::Normals)) => ("normals", "smash"),
        _ => return,
    };
    issue(
        format!("{at}.steps"),
        format!("the group {here} selects no hit of that class ({want} hits)"),
    );
}

/// A `status_tune`: a well formed row, at least one field, each number in its range.
pub(super) fn check_status_tune(issue: &mut impl FnMut(String, String), at: &str, t: &StatusTune) {
    check_row_id(issue, at, &t.row);
    let most_stack = u32::from(crate::statuses::MAX_ROW_STACK_CAP);
    let most_spread = u32::from(crate::statuses::MAX_SPREAD_COUNT);
    for (key, v, range) in [
        ("stack_cap", t.stack_cap, (1, most_stack)),
        ("ticks_pct", t.ticks_pct, (1, MAX_PCT)),
        ("spread_count", t.spread_count, (1, most_spread)),
        ("burst_pct", t.burst_pct, (1, MAX_PCT)),
        ("burst_soul", t.burst_soul, (2, super::MAX_BURST_SOUL_HITS)),
    ] {
        if let Some(v) = v {
            check_range(issue, at, key, v, range);
        }
    }
    let names_nothing = t.stack_cap.is_none()
        && t.ticks_pct.is_none()
        && t.spread_count.is_none()
        && t.burst_pct.is_none()
        && t.burst_soul.is_none()
        && !t.vulnerable_pct
        && !t.pulse;
    if names_nothing {
        issue(at.to_string(), "a tune that tunes nothing".into());
    }
}

fn check_row_id(issue: &mut impl FnMut(String, String), at: &str, row: &crate::id::ContentId) {
    if !registry::is_well_formed(row.as_str()) {
        issue(
            format!("{at}.row"),
            "not a valid ID (lowercase snake_case, at most 32 characters)".into(),
        );
    }
}

/// The cull's numbers; `later` is whether an earlier level of the path names the kind (it may
/// then leave out the threshold, and every selector and effect). A first naming states a
/// threshold and a selector, a smash step or the full-gauge attack.
pub(super) fn check_cull(issue: &mut impl FnMut(String, String), at: &str, c: &Cull, later: bool) {
    match c.threshold {
        Some(CullThreshold::MaxPct(v) | CullThreshold::Pct(v)) => {
            check_range(issue, at, "threshold", v, (1, MAX_CULL_PCT));
        }
        None if !later => issue(
            format!("{at}.threshold"),
            "the first naming states a threshold".into(),
        ),
        None => {}
    }
    if let Some(step) = &c.steps {
        check_step_len_at(issue, &format!("{at}.steps"), step);
        let smash = match step {
            StepRef::Path(p) => p.last() == Some(&Press::Smash),
            StepRef::Group(g) => matches!(g, super::StepGroup::Smashes),
        };
        if !smash {
            issue(format!("{at}.steps"), "a cull rides smash steps".into());
        }
    }
    if !later && c.steps.is_none() && !c.full_gauge {
        issue(at.to_string(), "the kind names nothing to cull on".into());
    }
    if c.effects.len() > MAX_CULL_EFFECTS {
        issue(
            format!("{at}.effects"),
            format!(
                "0 to {MAX_CULL_EFFECTS} effects (found {})",
                c.effects.len()
            ),
        );
    }
    let mut seen = [false; MAX_CULL_EFFECTS];
    for (e, effect) in c.effects.iter().enumerate().take(MAX_CULL_EFFECTS) {
        let at = format!("{at}.effects[{e}]");
        match effect {
            CullEffect::EliteBonus {
                below_pct,
                bonus_pct,
            } => {
                check_range(issue, &at, "below_pct", *below_pct, (1, 100));
                check_range(issue, &at, "bonus_pct", *bonus_pct, (1, MAX_PCT));
            }
            CullEffect::XElitePct { pct } => check_range(issue, &at, "pct", *pct, (1, MAX_PCT)),
            CullEffect::GaugeFillPct { pct } => check_range(issue, &at, "pct", *pct, (1, 100)),
            CullEffect::XVulnerablePct { pct } => {
                check_range(issue, &at, "pct", *pct, (1, MAX_CULL_PCT));
            }
            CullEffect::KillVulnerable {
                radius_px,
                pct,
                ticks,
            } => {
                check_range(
                    issue,
                    &at,
                    "radius_px",
                    *radius_px,
                    (1, MAX_BURST_RADIUS_PX),
                );
                check_range(issue, &at, "pct", *pct, (1, MAX_PCT));
                check_range(issue, &at, "ticks", *ticks, (1, MAX_CULL_VULNERABLE_TICKS));
            }
        }
        if std::mem::replace(&mut seen[effect.name()], true) {
            issue(at, "the kind already names this effect".into());
        }
    }
}

/// Whether a cull reads the weapon gauge: a `max_pct` share, the full-gauge attack, or an effect
/// that reads the bar.
pub(super) fn cull_reads_gauge(c: &Cull) -> bool {
    matches!(c.threshold, Some(CullThreshold::MaxPct(_)))
        || c.full_gauge
        || c.effects.iter().any(|e| {
            matches!(
                e,
                CullEffect::XElitePct { .. }
                    | CullEffect::GaugeFillPct { .. }
                    | CullEffect::XVulnerablePct { .. }
            )
        })
}

/// A down bonus's `pct`.
pub(super) fn check_down_bonus(issue: &mut impl FnMut(String, String), at: &str, pct: u32) {
    check_range(issue, at, "pct", pct, (1, MAX_PCT));
}

/// A reaction kind's `pct`: the percent of the reaction's number, 1 to `MAX_PCT`.
pub(super) fn check_reaction_pct(issue: &mut impl FnMut(String, String), at: &str, pct: u32) {
    check_range(issue, at, "pct", pct, (1, MAX_PCT));
}

/// A `reaction_poise`'s `damage`: 1 to `MAX_POISE_DAMAGE`.
pub(super) fn check_reaction_poise(issue: &mut impl FnMut(String, String), at: &str, damage: u32) {
    check_range(
        issue,
        at,
        "damage",
        damage,
        (1, validate::limits::MAX_POISE_DAMAGE),
    );
}

/// A `crescendo`'s four per-press numbers: at least one is named, each within its own range.
pub(super) fn check_crescendo(issue: &mut impl FnMut(String, String), at: &str, c: &Crescendo) {
    if c.burst_pct == 0 && c.aura_pct == 0 && c.stagger_pct == 0 && c.hit_stop_ticks == 0 {
        issue(
            at.to_string(),
            "names at least one of burst_pct, aura_pct, stagger_pct and hit_stop_ticks".into(),
        );
    }
    check_range(issue, at, "burst_pct", c.burst_pct, (0, MAX_RANGE_PCT));
    check_range(issue, at, "aura_pct", c.aura_pct, (0, MAX_PCT));
    check_range(issue, at, "stagger_pct", c.stagger_pct, (0, MAX_PCT));
    check_range(
        issue,
        at,
        "hit_stop_ticks",
        c.hit_stop_ticks,
        (0, MAX_HIT_STOP_TICKS),
    );
}

/// Whether a `smash_linger` entry rides a smash step: a path ending in `smash` or the group
/// `smashes`.
pub(crate) fn is_smash_step(step: &StepRef) -> bool {
    match step {
        StepRef::Path(p) => p.last() == Some(&Press::Smash),
        StepRef::Group(g) => matches!(g, super::StepGroup::Smashes),
    }
}

/// A `smash_linger`'s steps and numbers: 1 to `MAX_LINGERS_PER_OWNER` entries holding that many
/// members in all, each a smash step of legal length and listed once, then the three numbers.
pub(super) fn check_smash_linger(
    issue: &mut impl FnMut(String, String),
    at: &str,
    l: &SmashLinger,
) {
    if l.steps.is_empty() || l.steps.len() > MAX_LINGERS_PER_OWNER {
        issue(
            format!("{at}.steps"),
            format!(
                "1 to {MAX_LINGERS_PER_OWNER} steps (found {})",
                l.steps.len()
            ),
        );
    } else {
        let members: usize = l.steps.iter().map(|s| s.members().len()).sum();
        if members > MAX_LINGERS_PER_OWNER {
            issue(
                format!("{at}.steps"),
                format!(
                    "at most {MAX_LINGERS_PER_OWNER} steps in all, a group counted by its members (found {members})"
                ),
            );
        }
    }
    let mut listed: Vec<Vec<Press>> = Vec::new();
    for (i, step) in l.steps.iter().enumerate().take(MAX_LINGERS_PER_OWNER) {
        let entry = format!("{at}.steps[{i}]");
        check_step_len_at(issue, &entry, step);
        if !is_smash_step(step) {
            issue(entry.clone(), "a smash_linger rides smash steps".into());
        }
        if claims(&mut listed, step) {
            issue(entry, "the step is already listed".into());
        }
    }
    let most = u32::from(MAX_LINGER_TICKS);
    check_range(issue, at, "ticks", l.ticks, (1, most));
    check_range(
        issue,
        at,
        "rate_ticks",
        l.rate_ticks,
        (1, l.ticks.clamp(1, most)),
    );
    check_range(issue, at, "damage_pct", l.damage_pct, (1, MAX_PCT));
}

/// A smash damage percent's `pct`.
pub(super) fn check_smash_damage(issue: &mut impl FnMut(String, String), at: &str, pct: u32) {
    check_range(issue, at, "pct", pct, (1, MAX_PCT));
}

pub(super) fn check_proc_pct(
    issue: &mut impl FnMut(String, String),
    at: &str,
    proc_pct: Option<u32>,
) {
    if let Some(p) = proc_pct.filter(|&p| p > MAX_PROC_PCT) {
        issue(
            format!("{at}.proc_pct"),
            format!("0 to {MAX_PROC_PCT} (found {p})"),
        );
    }
}

/// Whether any member of `step` is already in `taken`; the members are added either way.
fn claims(taken: &mut Vec<Vec<Press>>, step: &StepRef) -> bool {
    let members = step.members();
    let again = members.iter().any(|m| taken.contains(m));
    for member in members {
        if !taken.contains(&member) {
            taken.push(member);
        }
    }
    again
}

/// One grant on a step per style, and one smash effect and one gauge: a second grant on a step an
/// earlier level of the same style granted, or a second smash effect or gauge, is refused at the
/// later one. The spirit, counter bonus, combo tempo and giant trigger are named once per level
/// and may be named at every level of the path.
pub(super) fn check_step_once(issue: &mut impl FnMut(String, String), base: &str, style: &Style) {
    // The steps each list has granted so far, member by member: a group claims all of its own.
    let mut seen: Vec<Vec<Press>> = Vec::new();
    let mut factored: Vec<Vec<Press>> = Vec::new();
    let mut hastened: Vec<Vec<Press>> = Vec::new();
    let mut smash_set = false;
    let mut orbs_set = false;
    let mut poise_set = false;
    let mut bleed_set = false;
    let mut range_set = false;
    let mut proc_set = false;
    let mut stack_set = false;
    let mut gauge_set = false;
    // Whether a spirit at or before the point was named.
    let mut spirit_set = false;
    // The path's first gauge naming: a later level names it again to restate the ram fill.
    let mut first_gauge: Option<&Gauge> = None;
    // The `segments` of the path's first segment burst: every later naming repeats it.
    let mut first_segments: Option<u32> = None;
    let mut beat_set = false;
    // The most `cap` a drag at or before the level named, and the forms of the path's first one.
    let mut drag_cap: Option<u32> = None;
    // Whether a drag at or before the point was named at all (its cap may be out of range).
    let mut drag_named = false;
    let mut first_forms: Option<[bool; DRAG_FORM_KINDS]> = None;
    // The most `cap` an earlier level's mark cap named, once one did.
    let mut mark_cap: Option<u32> = None;
    // The stored finisher's first step and the most slots an earlier level named.
    let mut stored: Option<(&StepRef, u32)> = None;
    let mut down_bonus_set = false;
    let mut smash_damage_set = false;
    // Where the path's giant trigger starts (set at its first naming) and which rally rule it names.
    let mut start_of_path: Option<TriggerStart> = None;
    let mut applied: Vec<(&crate::id::ContentId, StatusApplyOn)> = Vec::new();
    let mut rally_pct_named = false;
    let mut rally_named = false;
    // The rows the path applies, by (row, hit), and the statuses a path may apply.
    // The members earlier levels list as knockdown steps.
    let mut knocked: Vec<Vec<Press>> = Vec::new();
    // The tempo's folded `max_stacks` and `speed_pct` over the levels so far, once one named it.
    let mut tempo: Option<(u32, u32)> = None;
    let mut levels: Vec<(String, &[StyleKind])> = vec![(format!("{base}.kinds"), &style.kinds)];
    for (field, option) in style_levels(style) {
        if let Some(o) = option {
            levels.push((format!("{base}.{field}[0].kinds"), &o.kinds));
        }
    }
    for (path, kinds) in levels {
        // A path may name the breaker, spirit, counter bonus, combo tempo and giant trigger at
        // every level (their numbers stack in path order), a level only once.
        let mut breaker_here = false;
        let mut spirit_here = false;
        let mut counter_here = false;
        let mut tempo_here = false;
        let mut trigger_here = false;
        let mut encore_here = false;
        let mut knockdown_here = false;
        let mut area_here = false;
        let mut cull_here = false;
        let mut element_here = false;
        let mut reaction_force_here = false;
        let mut reaction_pct_here = false;
        let mut aura_here = [false; AuraClass::ALL.len()];
        let mut reaction_stagger_here = false;
        let mut reaction_poise_here = false;
        let mut crescendo_here = false;
        let mut linger_here = false;
        let mut gauge_here = false;
        let mut segment_here = false;
        let mut ride_here = false;
        let mut drag_here = false;
        let mut beat_here = false;
        let mut accent_here = false;
        let mut stored_here = false;
        let mut mark_cap_here = false;
        let mut mark_spread_here = false;
        let mut tuned_here: Vec<&crate::id::ContentId> = Vec::new();
        let knocked_before = knocked.clone();
        for (k, kind) in kinds.iter().enumerate().take(MAX_LEVEL_KINDS) {
            match kind {
                StyleKind::Breaker(_) => {
                    if breaker_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a breaker".into(),
                        );
                    }
                    breaker_here = true;
                }
                StyleKind::ReplaceStep { step, .. } => {
                    if claims(&mut seen, step) {
                        issue(
                            format!("{path}[{k}].step"),
                            "the step is already granted by an earlier level of the style".into(),
                        );
                    }
                }
                StyleKind::SmashEffect { .. } => {
                    if smash_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already sets the smash effect".into(),
                        );
                    }
                    smash_set = true;
                }
                StyleKind::Repeat { min_carried, .. } => {
                    // A number out of range reads its own issue only (`check.rs`).
                    if let Some(n) = *min_carried
                        && (1..=u32::from(crate::limits::MAX_DRAGGED)).contains(&n)
                    {
                        match drag_cap {
                            None if drag_named => {}
                            None => issue(
                                format!("{path}[{k}].min_carried"),
                                "the field reads what a drag carries: the style names a drag at \
                                 or before the level"
                                    .into(),
                            ),
                            Some(cap) if n > cap => issue(
                                format!("{path}[{k}].min_carried"),
                                format!("1 to the drag's cap {cap} (found {n})"),
                            ),
                            Some(_) => {}
                        }
                    }
                }
                StyleKind::RepeatBreaksOrbs { .. } => {
                    if orbs_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already breaks orbs".into(),
                        );
                    }
                    orbs_set = true;
                }
                StyleKind::RepeatPoise { .. } => {
                    if poise_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already deals poise on its repeats".into(),
                        );
                    }
                    poise_set = true;
                }
                StyleKind::RepeatBleed { .. } => {
                    if bleed_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already bleeds on its repeats".into(),
                        );
                    }
                    bleed_set = true;
                }
                StyleKind::RepeatRangePct { .. } => {
                    if range_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already widens its repeats".into(),
                        );
                    }
                    range_set = true;
                }
                StyleKind::RepeatProcPct { .. } => {
                    if proc_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already sets its repeats' proc chance".into(),
                        );
                    }
                    proc_set = true;
                }
                StyleKind::RepeatSizeStack {} => {
                    if stack_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already stacks size on its repeats".into(),
                        );
                    }
                    stack_set = true;
                }
                StyleKind::ProcFactor { step, .. } => {
                    if claims(&mut factored, step) {
                        issue(
                            format!("{path}[{k}].step"),
                            "the step already has a proc factor from an earlier level of the style"
                                .into(),
                        );
                    }
                }
                StyleKind::ChargeSooner { step, .. } => {
                    if claims(&mut hastened, step) {
                        issue(
                            format!("{path}[{k}].step"),
                            "the step's charge is already made sooner by an earlier level of the \
                             style"
                                .into(),
                        );
                    }
                }
                StyleKind::Gauge(g) => {
                    if gauge_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a gauge".into(),
                        );
                    } else if let Some(first) = first_gauge {
                        check_gauge_restate(issue, &format!("{path}[{k}]"), first, g);
                    } else {
                        first_gauge = Some(g);
                    }
                    gauge_here = true;
                    gauge_set = true;
                }
                StyleKind::Spirit(_) => {
                    if spirit_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a spirit".into(),
                        );
                    }
                    spirit_here = true;
                    spirit_set = true;
                }
                StyleKind::CounterBonus(_) => {
                    if counter_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a counter bonus".into(),
                        );
                    }
                    counter_here = true;
                }
                StyleKind::ComboTempoPct(t) => {
                    if tempo_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a combo tempo".into(),
                        );
                    }
                    tempo_here = true;
                    check_tempo_fold(issue, &format!("{path}[{k}]"), t, &mut tempo);
                    if !beat_set {
                        for (e, effect) in t.effects.iter().enumerate().take(MAX_TEMPO_EFFECTS) {
                            if matches!(effect, TempoEffect::OnBeatOnly {}) {
                                issue(
                                    format!("{path}[{k}].effects[{e}]"),
                                    "the effect needs a beat at or before the level".into(),
                                );
                            }
                        }
                    }
                }
                StyleKind::GiantTrigger(t) => {
                    if trigger_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a giant trigger".into(),
                        );
                    }
                    trigger_here = true;
                    match (start_of_path, t.start) {
                        (None, named) => start_of_path = Some(named.unwrap_or_default()),
                        (Some(own), Some(named)) if own != named => issue(
                            format!("{path}[{k}].start"),
                            match own {
                                TriggerStart::FullGauge => {
                                    "the path's trigger starts from the full-gauge smash"
                                }
                                TriggerStart::Counter => "the path's trigger starts from a counter",
                            }
                            .into(),
                        ),
                        _ => {}
                    }
                    for effect in &t.effects {
                        match effect {
                            TriggerEffect::RallyPct { .. } => rally_pct_named = true,
                            TriggerEffect::Rally { .. } => rally_named = true,
                            _ => {}
                        }
                    }
                    if rally_pct_named && rally_named {
                        issue(
                            format!("{path}[{k}]"),
                            "two rally rules: the trigger names rally_pct or rally, not both"
                                .into(),
                        );
                    }
                }
                StyleKind::Encore(_) => {
                    if encore_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names an encore".into(),
                        );
                    }
                    encore_here = true;
                }
                StyleKind::KnockdownSteps(n) => {
                    if knockdown_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names knockdown steps".into(),
                        );
                    }
                    knockdown_here = true;
                    for (i, step) in n.steps.iter().enumerate().take(MAX_KNOCKDOWN_STEPS) {
                        let members = step.members();
                        if members.iter().any(|m| knocked_before.contains(m)) {
                            issue(
                                format!("{path}[{k}].steps[{i}]"),
                                "the step is already listed by an earlier level of the style"
                                    .into(),
                            );
                        }
                        for member in members {
                            if !knocked.contains(&member) {
                                knocked.push(member);
                            }
                        }
                    }
                    // A second-hit step always knocks down: each member is one the style lists
                    // along its path so far, this level's own steps included.
                    if let Some(hit) = &n.second_hit {
                        for (i, step) in hit.steps.iter().enumerate().take(MAX_KNOCKDOWN_STEPS) {
                            if step.members().iter().any(|m| !knocked.contains(m)) {
                                issue(
                                    format!("{path}[{k}].second_hit.steps[{i}]"),
                                    "the step is not a knockdown step of the style".into(),
                                );
                            }
                        }
                    }
                }
                StyleKind::DownBonusPct { .. } => {
                    if down_bonus_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already sets the down bonus".into(),
                        );
                    }
                    down_bonus_set = true;
                }
                StyleKind::SmashDamagePct { .. } => {
                    if smash_damage_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already sets the smash damage".into(),
                        );
                    }
                    smash_damage_set = true;
                }
                StyleKind::AreaBonus(_) => {
                    if area_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names an area bonus".into(),
                        );
                    }
                    area_here = true;
                }
                StyleKind::StatusApply(a) => {
                    if applied.contains(&(&a.row, a.on)) {
                        issue(
                            format!("{path}[{k}]"),
                            "the style already applies this row on this hit".into(),
                        );
                    } else if applied.len() >= super::MAX_STATUS_APPLIES {
                        issue(
                            format!("{path}[{k}]"),
                            format!(
                                "at most {} status_apply kinds on a style path",
                                super::MAX_STATUS_APPLIES
                            ),
                        );
                    }
                    applied.push((&a.row, a.on));
                }
                StyleKind::StatusTune(t) => {
                    if tuned_here.contains(&&t.row) {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already tunes this row".into(),
                        );
                    }
                    tuned_here.push(&t.row);
                }
                StyleKind::Beat(_) => {
                    if beat_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a beat".into(),
                        );
                    }
                    beat_here = true;
                    beat_set = true;
                }
                StyleKind::Accent(_) => {
                    if accent_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names an accent".into(),
                        );
                    }
                    accent_here = true;
                    if !beat_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the kind needs a beat at or before the level".into(),
                        );
                    }
                }
                StyleKind::StoredFinisher(s) => {
                    if stored_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a stored finisher".into(),
                        );
                    }
                    stored_here = true;
                    match stored {
                        None => stored = Some((&s.step, s.slots)),
                        Some((first, slots)) => {
                            if *first != s.step {
                                issue(
                                    format!("{path}[{k}].step"),
                                    "the path's stored step is the first naming's".into(),
                                );
                            }
                            if s.slots < slots {
                                issue(
                                    format!("{path}[{k}].slots"),
                                    format!(
                                        "never lower than the earlier level's {slots} (found {})",
                                        s.slots
                                    ),
                                );
                            }
                            stored = Some((first, slots.max(s.slots)));
                        }
                    }
                    if s.with_full_gauge && !gauge_set {
                        issue(
                            format!("{path}[{k}].with_full_gauge"),
                            "the field reads the weapon gauge: the style names a gauge at or \
                             before the level"
                                .into(),
                        );
                    }
                }
                StyleKind::MarkCap(m) => {
                    if mark_cap_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a mark cap".into(),
                        );
                    }
                    mark_cap_here = true;
                    if let Some(earlier) = mark_cap
                        && m.cap < earlier
                    {
                        issue(
                            format!("{path}[{k}].cap"),
                            format!(
                                "never lower than the earlier level's {earlier} (found {})",
                                m.cap
                            ),
                        );
                    }
                    mark_cap = Some(mark_cap.map_or(m.cap, |e| e.max(m.cap)));
                }
                StyleKind::MarkSpread(_) => {
                    if mark_spread_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a mark spread".into(),
                        );
                    }
                    mark_spread_here = true;
                    if mark_cap.is_none() {
                        issue(
                            format!("{path}[{k}]"),
                            "the kind needs a mark_cap at or before the level".into(),
                        );
                    }
                }
                StyleKind::SegmentBurst(b) => {
                    if segment_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a segment burst".into(),
                        );
                    }
                    segment_here = true;
                    if !gauge_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the kind reads the weapon gauge: the style names a gauge at or \
                             before the level"
                                .into(),
                        );
                    }
                    match first_segments {
                        Some(first) if b.segments != first => issue(
                            format!("{path}[{k}].segments"),
                            format!("the path's segments is the first naming's {first}"),
                        ),
                        Some(_) => {}
                        None => first_segments = Some(b.segments),
                    }
                }
                StyleKind::Ride(r) => {
                    if ride_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a ride bonus".into(),
                        );
                    }
                    ride_here = true;
                    if r.on_beat && !beat_set {
                        issue(
                            format!("{path}[{k}].on_beat"),
                            "the kind needs a beat at or before the level".into(),
                        );
                    }
                }
                StyleKind::Drag(d) => {
                    if drag_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a drag".into(),
                        );
                    }
                    drag_here = true;
                    drag_named = true;
                    if let Some(earlier) = drag_cap
                        && d.cap < earlier
                    {
                        issue(
                            format!("{path}[{k}].cap"),
                            format!(
                                "never lower than the earlier level's {earlier} (found {})",
                                d.cap
                            ),
                        );
                    }
                    // A cap out of range read its own issue: it is no cap `min_carried` is held to.
                    if (1..=u32::from(crate::limits::MAX_DRAGGED)).contains(&d.cap) {
                        drag_cap = Some(drag_cap.map_or(d.cap, |e| e.max(d.cap)));
                    }
                    let set = drag_form_set(d);
                    match first_forms {
                        Some(first) if first != set => issue(
                            format!("{path}[{k}].forms"),
                            "the path's forms are the first naming's".into(),
                        ),
                        Some(_) => {}
                        None => first_forms = Some(set),
                    }
                }
                StyleKind::ElementOf(e) => {
                    if element_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names an element_of".into(),
                        );
                    }
                    element_here = true;
                    if e.full_gauge && !gauge_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the kind reads the weapon gauge: the style names a gauge at or \
                             before the level"
                                .into(),
                        );
                    }
                }
                StyleKind::ReactionForce(f) => {
                    if reaction_force_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a reaction_force".into(),
                        );
                    }
                    reaction_force_here = true;
                    if f.full_gauge && !gauge_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the kind reads the weapon gauge: the style names a gauge at or \
                             before the level"
                                .into(),
                        );
                    }
                    if f.min_spirit.is_some() && !spirit_set {
                        issue(
                            format!("{path}[{k}].min_spirit"),
                            "the kind needs a spirit at or before the level".into(),
                        );
                    }
                }
                StyleKind::ReactionPct { .. } => {
                    if reaction_pct_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a reaction_pct".into(),
                        );
                    }
                    reaction_pct_here = true;
                }
                StyleKind::AuraCooldownPct { class, .. } => {
                    let slot = &mut aura_here[class.index()];
                    if *slot {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a cooldown for this class".into(),
                        );
                    }
                    *slot = true;
                }
                StyleKind::ReactionStaggerPct { .. } => {
                    if reaction_stagger_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a reaction_stagger_pct".into(),
                        );
                    }
                    reaction_stagger_here = true;
                }
                StyleKind::ReactionPoise { .. } => {
                    if reaction_poise_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a reaction_poise".into(),
                        );
                    }
                    reaction_poise_here = true;
                }
                StyleKind::Crescendo(_) => {
                    if crescendo_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a crescendo".into(),
                        );
                    }
                    crescendo_here = true;
                }
                StyleKind::SmashLinger(_) => {
                    if linger_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a smash_linger".into(),
                        );
                    }
                    linger_here = true;
                }
                StyleKind::Cull(c) => {
                    if cull_here {
                        issue(
                            format!("{path}[{k}]"),
                            "the level already names a cull".into(),
                        );
                    }
                    cull_here = true;
                    if cull_reads_gauge(c) && !gauge_set {
                        issue(
                            format!("{path}[{k}]"),
                            "the kind reads the weapon gauge: the style names a gauge at or \
                             before the level"
                                .into(),
                        );
                    }
                }
            }
        }
    }
}

/// A later naming of the path's gauge restates the first naming: `max` and `spend` and every
/// other field are the first naming's, only `per_ram_hit` and `ram_cap` may differ, and it
/// names `per_ram_hit` (a restatement that changes nothing is refused).
fn check_gauge_restate(issue: &mut impl FnMut(String, String), at: &str, first: &Gauge, g: &Gauge) {
    // Exhaustive: a field added to `Gauge` must be decided here (equal, or free to restate).
    let Gauge {
        max,
        per_step,
        per_hit,
        from_damage_pct,
        step_cap,
        spend,
        per_rune,
        per_soul,
        per_song,
        outer_half_pct,
        per_smash_hit,
        smash_cap,
        per_ram_hit,
        ram_cap: _,
        per_reaction,
    } = g;
    if *max != first.max {
        issue(
            format!("{at}.max"),
            format!("the path's gauge max is the first naming's {}", first.max),
        );
    }
    if *spend != first.spend {
        issue(
            format!("{at}.spend"),
            "restates the first naming's value".into(),
        );
    }
    for (key, v, f) in [
        ("per_step", *per_step, first.per_step),
        ("per_hit", *per_hit, first.per_hit),
        ("from_damage_pct", *from_damage_pct, first.from_damage_pct),
        ("step_cap", *step_cap, first.step_cap),
        ("per_rune", *per_rune, first.per_rune),
        ("per_soul", *per_soul, first.per_soul),
        ("per_song", *per_song, first.per_song),
        ("per_reaction", *per_reaction, first.per_reaction),
        ("outer_half_pct", *outer_half_pct, first.outer_half_pct),
        ("per_smash_hit", *per_smash_hit, first.per_smash_hit),
        ("smash_cap", *smash_cap, first.smash_cap),
    ] {
        if v != f {
            issue(
                format!("{at}.{key}"),
                format!("restates the first naming's value {f} (found {v})"),
            );
        }
    }
    if *per_ram_hit == 0 {
        issue(at.to_owned(), "a restating gauge names per_ram_hit".into());
    }
}

/// A later level's combo tempo laid over the folded one: `max_stacks` never falls (the stacks
/// held never pass the cap) and `max_stacks` times `speed_pct` stays within the attack speed
/// ceiling at every place of the path, refused at the level that breaks it. The first naming is
/// `check_combo_tempo`'s.
fn check_tempo_fold(
    issue: &mut impl FnMut(String, String),
    at: &str,
    t: &ComboTempo,
    folded: &mut Option<(u32, u32)>,
) {
    let speed = t.effects.iter().find_map(|e| match e {
        TempoEffect::SpeedPct { pct } => Some(*pct),
        _ => None,
    });
    let Some((max, pct)) = *folded else {
        *folded = Some((t.max_stacks, speed.unwrap_or(0)));
        return;
    };
    if t.max_stacks < max {
        issue(
            format!("{at}.max_stacks"),
            format!(
                "at least the earlier level's {max} (found {})",
                t.max_stacks
            ),
        );
    }
    let max = max.max(t.max_stacks);
    let pct = speed
        .filter(|p| (1..=MAX_ATTACK_SPEED_PCT).contains(p))
        .unwrap_or(pct);
    let total = u64::from(max) * u64::from(pct);
    if total > u64::from(MAX_ATTACK_SPEED_PCT) {
        let key = if speed.is_some() {
            "effects"
        } else {
            "max_stacks"
        };
        issue(
            format!("{at}.{key}"),
            format!(
                "max_stacks times speed_pct, folded over the path, is at most {MAX_ATTACK_SPEED_PCT} (found {total})"
            ),
        );
    }
    *folded = Some((max, pct));
}

/// A kind, effect or field that is built into the types but whose rule has not shipped: the pack
/// check and a stage's inline weapon refuse a name that does nothing (ADR-SIM-9 points 5 and 6,
/// ADR-SVC-1: fail closed). The parser, the schema and the validators above still accept each
/// name, so their bounds are tested alone. `shipped` has one arm per name and no wildcard: a new
/// variant does not compile until it is decided, and a rule that lands flips its arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DormantName {
    StatusApply,
    StatusTune,
    Beat,
    Accent,
    StoredFinisher,
    TempoOnBeatOnly,
    WeaponSongs,
    GaugePerSong,
    MarkCap,
    MarkSpread,
    StaggerSleep,
    SmashHarvest,
    SmashApplyRow,
    GaugePerSoul,
    TriggerSpeedPct,
    TriggerHarvestExtend,
    TriggerRally,
    TriggerSoulHealPct,
    TriggerStartCounter,
    CounterHarvestOnKill,
    BeatSongTicks,
    BeatSongBelow,
    AccentSpin,
    StoredCounterLull,
    StoredWithFullGauge,
    GaugePerRamHit,
    SegmentBurst,
    WeaponRide,
    RideKind,
    Drag,
    RepeatMinCarried,
    WeaponElementCycle,
    ElementOf,
    SmashRepeatElement,
    GaugePerReaction,
    SpiritGaugeFillPct,
    ReactionForce,
    ReactionPct,
    AuraCooldownPct,
    ReactionStaggerPct,
    ReactionPoise,
    Crescendo,
    SmashLinger,
}

impl DormantName {
    /// Every name, in the order of `tag`.
    pub const ALL: [DormantName; 43] = [
        DormantName::StatusApply,
        DormantName::StatusTune,
        DormantName::Beat,
        DormantName::Accent,
        DormantName::StoredFinisher,
        DormantName::TempoOnBeatOnly,
        DormantName::WeaponSongs,
        DormantName::GaugePerSong,
        DormantName::MarkCap,
        DormantName::MarkSpread,
        DormantName::StaggerSleep,
        DormantName::SmashHarvest,
        DormantName::SmashApplyRow,
        DormantName::GaugePerSoul,
        DormantName::TriggerSpeedPct,
        DormantName::TriggerHarvestExtend,
        DormantName::TriggerRally,
        DormantName::TriggerSoulHealPct,
        DormantName::TriggerStartCounter,
        DormantName::CounterHarvestOnKill,
        DormantName::BeatSongTicks,
        DormantName::BeatSongBelow,
        DormantName::AccentSpin,
        DormantName::StoredCounterLull,
        DormantName::StoredWithFullGauge,
        DormantName::GaugePerRamHit,
        DormantName::SegmentBurst,
        DormantName::WeaponRide,
        DormantName::RideKind,
        DormantName::Drag,
        DormantName::RepeatMinCarried,
        DormantName::WeaponElementCycle,
        DormantName::ElementOf,
        DormantName::SmashRepeatElement,
        DormantName::GaugePerReaction,
        DormantName::SpiritGaugeFillPct,
        DormantName::ReactionForce,
        DormantName::ReactionPct,
        DormantName::AuraCooldownPct,
        DormantName::ReactionStaggerPct,
        DormantName::ReactionPoise,
        DormantName::Crescendo,
        DormantName::SmashLinger,
    ];

    /// The name as a guard test lists it: the kind, then `.` and the effect or field.
    pub fn tag(self) -> &'static str {
        match self {
            DormantName::StatusApply => "status_apply",
            DormantName::StatusTune => "status_tune",
            DormantName::Beat => "beat",
            DormantName::Accent => "accent",
            DormantName::StoredFinisher => "stored_finisher",
            DormantName::TempoOnBeatOnly => "combo_tempo_pct.on_beat_only",
            DormantName::WeaponSongs => "weapon.songs",
            DormantName::GaugePerSong => "gauge.per_song",
            DormantName::MarkCap => "mark_cap",
            DormantName::MarkSpread => "mark_spread",
            DormantName::StaggerSleep => "stagger_values.sleep",
            DormantName::SmashHarvest => "smash_effect.harvest",
            DormantName::SmashApplyRow => "smash_effect.apply_row",
            DormantName::GaugePerSoul => "gauge.per_soul",
            DormantName::TriggerSpeedPct => "giant_trigger.speed_pct",
            DormantName::TriggerHarvestExtend => "giant_trigger.harvest_extend",
            DormantName::TriggerRally => "giant_trigger.rally",
            DormantName::TriggerSoulHealPct => "giant_trigger.soul_heal_pct",
            DormantName::TriggerStartCounter => "giant_trigger.start_counter",
            DormantName::CounterHarvestOnKill => "counter_bonus.harvest_on_kill",
            DormantName::BeatSongTicks => "beat.song_ticks",
            DormantName::BeatSongBelow => "beat.song_below",
            DormantName::AccentSpin => "accent.spin",
            DormantName::StoredCounterLull => "stored_finisher.counter_lull",
            DormantName::StoredWithFullGauge => "stored_finisher.with_full_gauge",
            DormantName::GaugePerRamHit => "gauge.per_ram_hit",
            DormantName::SegmentBurst => "segment_burst",
            DormantName::WeaponRide => "weapon.ride",
            DormantName::RideKind => "ride",
            DormantName::Drag => "drag",
            DormantName::RepeatMinCarried => "repeat.min_carried",
            DormantName::WeaponElementCycle => "weapon.element_cycle",
            DormantName::ElementOf => "element_of",
            DormantName::SmashRepeatElement => "smash_repeat.element",
            DormantName::GaugePerReaction => "gauge.per_reaction",
            DormantName::SpiritGaugeFillPct => "spirit.gauge_fill_pct",
            DormantName::ReactionForce => "reaction_force",
            DormantName::ReactionPct => "reaction_pct",
            DormantName::AuraCooldownPct => "aura_cooldown_pct",
            DormantName::ReactionStaggerPct => "reaction_stagger_pct",
            DormantName::ReactionPoise => "reaction_poise",
            DormantName::Crescendo => "crescendo",
            DormantName::SmashLinger => "smash_linger",
        }
    }

    /// Whether its rule has shipped: `true` for `StatusApply`, `StatusTune` and `SmashApplyRow` (the
    /// status row engine and its death bursts), `SmashHarvest` and `GaugePerSoul` (the harvest soul),
    /// the six names of the reaper form (the trigger's `speed_pct`, `harvest_extend`, `rally` and
    /// `soul_heal_pct`, the counter start and `harvest_on_kill`) and `Beat`, `Accent` and
    /// `TempoOnBeatOnly` (the shared beat), `AccentSpin` (the accent's ring at its first landed hit),
    /// `StoredFinisher` (the kind: its slots and release) with its `StoredCounterLull` (the release's
    /// counter lulls a regular enemy) and `StoredWithFullGauge` (a release at a full gauge plays
    /// the soundwave too), `GaugePerRamHit` (the ram pulse's fill of the gauge, `per_ram_hit` with
    /// `ram_cap`), `StaggerSleep` (the lull), `MarkCap` and
    /// `MarkSpread` (the mark row's marking, detonation, effects and spread), `SegmentBurst` (the
    /// spend at a smash's first landed hit, the sweep refund and the full burst: one name for all
    /// three), the four song names (the base tree's `songs`, the gauge's `per_song`, the beat's
    /// `song_ticks` and `song_below`), `WeaponRide` and `RideKind` (the held-evade ride and the style
    /// kind that lengthens it), `Drag` and `RepeatMinCarried` (the carried enemies of the ride, the
    /// evade attack and a smash, `drop_down`, and the repeat gated on the count carried),
    /// `WeaponElementCycle` and `ElementOf` (the base tree's cycle, moved on
    /// at each combo smash, and the style kind that gives the steps it selects an element),
    /// `AuraCooldownPct` (the enemy aura's per-class application
    /// cooldown, scaled where a hit sets its cell), `ReactionForce`, `ReactionPct`,
    /// `ReactionStaggerPct` and `ReactionPoise` (the reaction engine: the hit forced through the
    /// cooldown, the burst's percent, the stun's stagger fill and the flinch of the enemies reached),
    /// `SmashRepeatElement` (a spirit's `smash_repeat` entry's second burst, dealt in the element
    /// after the smash's own), `GaugePerReaction` (the gauge's fill where a reaction is counted),
    /// `SpiritGaugeFillPct` (the percent of the gauge's own fills at a spirit level), `Crescendo`
    /// (the combo path's presses widen a smash, lengthen its aura and enlarge its stagger fill)
    /// and `SmashLinger` (a lingering area a listed smash leaves). Every name has shipped: a new
    /// variant decides its own arm and is `false` until its rule lands.
    pub fn shipped(self) -> bool {
        match self {
            DormantName::StatusApply => true,
            DormantName::StatusTune => true,
            DormantName::Beat => true,
            DormantName::Accent => true,
            DormantName::StoredFinisher => true,
            DormantName::TempoOnBeatOnly => true,
            DormantName::WeaponSongs => true,
            DormantName::GaugePerSong => true,
            DormantName::MarkCap => true,
            DormantName::MarkSpread => true,
            DormantName::StaggerSleep => true,
            DormantName::SmashHarvest => true,
            DormantName::SmashApplyRow => true,
            DormantName::GaugePerSoul => true,
            DormantName::TriggerSpeedPct => true,
            DormantName::TriggerHarvestExtend => true,
            DormantName::TriggerRally => true,
            DormantName::TriggerSoulHealPct => true,
            DormantName::TriggerStartCounter => true,
            DormantName::CounterHarvestOnKill => true,
            DormantName::BeatSongTicks => true,
            DormantName::BeatSongBelow => true,
            DormantName::AccentSpin => true,
            DormantName::StoredCounterLull => true,
            DormantName::StoredWithFullGauge => true,
            DormantName::GaugePerRamHit => true,
            DormantName::SegmentBurst => true,
            DormantName::WeaponRide => true,
            DormantName::RideKind => true,
            DormantName::Drag => true,
            DormantName::RepeatMinCarried => true,
            DormantName::WeaponElementCycle => true,
            DormantName::ElementOf => true,
            DormantName::SmashRepeatElement => true,
            DormantName::GaugePerReaction => true,
            DormantName::SpiritGaugeFillPct => true,
            DormantName::ReactionForce => true,
            DormantName::ReactionPct => true,
            DormantName::AuraCooldownPct => true,
            DormantName::ReactionStaggerPct => true,
            DormantName::ReactionPoise => true,
            DormantName::Crescendo => true,
            DormantName::SmashLinger => true,
        }
    }

    /// The refusal a pack gets for naming it.
    pub fn message(self) -> &'static str {
        match self {
            DormantName::StatusApply => "the kind status_apply is not built yet",
            DormantName::StatusTune => "the kind status_tune is not built yet",
            DormantName::Beat => "the kind beat is not built yet",
            DormantName::Accent => "the kind accent is not built yet",
            DormantName::StoredFinisher => "the kind stored_finisher is not built yet",
            DormantName::TempoOnBeatOnly => "the effect on_beat_only is not built yet",
            DormantName::WeaponSongs => "the field songs is not built yet",
            DormantName::GaugePerSong => "the field per_song is not built yet",
            DormantName::MarkCap => "the kind mark_cap is not built yet",
            DormantName::MarkSpread => "the kind mark_spread is not built yet",
            DormantName::StaggerSleep => "the key sleep is not built yet",
            DormantName::SmashHarvest => "the effect harvest is not built yet",
            DormantName::SmashApplyRow => "the effect apply_row is not built yet",
            DormantName::GaugePerSoul => "the field per_soul is not built yet",
            DormantName::TriggerSpeedPct => "the effect speed_pct is not built yet",
            DormantName::TriggerHarvestExtend => "the effect harvest_extend is not built yet",
            DormantName::TriggerRally => "the effect rally is not built yet",
            DormantName::TriggerSoulHealPct => "the effect soul_heal_pct is not built yet",
            DormantName::TriggerStartCounter => "the field start counter is not built yet",
            DormantName::CounterHarvestOnKill => "the effect harvest_on_kill is not built yet",
            DormantName::BeatSongTicks => "the effect song_ticks is not built yet",
            DormantName::BeatSongBelow => "the effect song_below is not built yet",
            DormantName::AccentSpin => "the effect spin is not built yet",
            DormantName::StoredCounterLull => "the field counter_lull is not built yet",
            DormantName::StoredWithFullGauge => "the field with_full_gauge is not built yet",
            DormantName::GaugePerRamHit => "the field per_ram_hit is not built yet",
            DormantName::SegmentBurst => "the kind segment_burst is not built yet",
            DormantName::WeaponRide => "the field ride is not built yet",
            DormantName::RideKind => "the kind ride is not built yet",
            DormantName::Drag => "the kind drag is not built yet",
            DormantName::RepeatMinCarried => "the field min_carried is not built yet",
            DormantName::WeaponElementCycle => "the field element_cycle is not built yet",
            DormantName::ElementOf => "the kind element_of is not built yet",
            DormantName::SmashRepeatElement => "the field element is not built yet",
            DormantName::GaugePerReaction => "the field per_reaction is not built yet",
            DormantName::SpiritGaugeFillPct => "the effect gauge_fill_pct is not built yet",
            DormantName::ReactionForce => "the kind reaction_force is not built yet",
            DormantName::ReactionPct => "the kind reaction_pct is not built yet",
            DormantName::AuraCooldownPct => "the kind aura_cooldown_pct is not built yet",
            DormantName::ReactionStaggerPct => "the kind reaction_stagger_pct is not built yet",
            DormantName::ReactionPoise => "the kind reaction_poise is not built yet",
            DormantName::Crescendo => "the kind crescendo is not built yet",
            DormantName::SmashLinger => "the kind smash_linger is not built yet",
        }
    }

    /// The dormant name a base tree's or a stage weapon's smash effect is, if it is one.
    pub fn of_smash(effect: &crate::weapon::SmashEffect) -> Option<DormantName> {
        use crate::weapon::SmashEffect;
        match effect {
            SmashEffect::Harvest {} => Some(DormantName::SmashHarvest),
            SmashEffect::ApplyRow { .. } => Some(DormantName::SmashApplyRow),
            SmashEffect::Pull { .. }
            | SmashEffect::Knockback { .. }
            | SmashEffect::Bleed {}
            | SmashEffect::Stun { .. }
            | SmashEffect::Reap { .. } => None,
        }
    }

    /// Each dormant name a base tree's or a stage weapon's own fields hold, with the field's JSON
    /// key (`songs`; the smash is `of_smash`'s).
    pub fn of_weapon(w: &crate::weapon::Weapon) -> Vec<(DormantName, &'static str)> {
        let mut found = Vec::new();
        if w.songs.is_some() {
            found.push((DormantName::WeaponSongs, "songs"));
        }
        if w.ride.is_some() {
            found.push((DormantName::WeaponRide, "ride"));
        }
        if w.element_cycle.is_some() {
            found.push((DormantName::WeaponElementCycle, "element_cycle"));
        }
        found
    }

    /// The dormant name a rules file's key is, if it names one (`stagger_values.sleep`).
    pub fn of_rules(r: &crate::rules::Rules) -> Option<DormantName> {
        r.stagger_sleep_named().then_some(DormantName::StaggerSleep)
    }

    /// Each dormant name `kind` holds, with the path below the kind's own where the refusal goes
    /// (the effect's, the field's, or none for the whole kind).
    pub fn located(kind: &StyleKind) -> Vec<(DormantName, String)> {
        let mut found = Vec::new();
        match kind {
            StyleKind::StatusApply(_) => found.push((DormantName::StatusApply, String::new())),
            StyleKind::StatusTune(_) => found.push((DormantName::StatusTune, String::new())),
            StyleKind::Beat(b) => {
                found.push((DormantName::Beat, String::new()));
                for (i, effect) in b.effects.iter().enumerate() {
                    let name = match effect {
                        BeatEffect::SongTicks { .. } => DormantName::BeatSongTicks,
                        BeatEffect::SongBelow {} => DormantName::BeatSongBelow,
                    };
                    found.push((name, format!(".effects[{i}]")));
                }
            }
            StyleKind::Accent(a) => {
                found.push((DormantName::Accent, String::new()));
                for (i, effect) in a.effects.iter().enumerate() {
                    let AccentEffect::Spin { .. } = effect;
                    found.push((DormantName::AccentSpin, format!(".effects[{i}]")));
                }
            }
            StyleKind::StoredFinisher(st) => {
                found.push((DormantName::StoredFinisher, String::new()));
                if st.counter_lull {
                    found.push((DormantName::StoredCounterLull, ".counter_lull".into()));
                }
                if st.with_full_gauge {
                    found.push((DormantName::StoredWithFullGauge, ".with_full_gauge".into()));
                }
            }
            StyleKind::ComboTempoPct(t) => {
                for (i, effect) in t.effects.iter().enumerate() {
                    if matches!(effect, TempoEffect::OnBeatOnly {}) {
                        found.push((DormantName::TempoOnBeatOnly, format!(".effects[{i}]")));
                    }
                }
            }
            StyleKind::SmashEffect { effect } => {
                if let Some(name) = DormantName::of_smash(effect) {
                    found.push((name, ".effect".into()));
                }
            }
            StyleKind::Gauge(g) => {
                if g.per_soul != 0 {
                    found.push((DormantName::GaugePerSoul, ".per_soul".into()));
                }
                if g.per_song != 0 {
                    found.push((DormantName::GaugePerSong, ".per_song".into()));
                }
                if g.per_ram_hit != 0 {
                    found.push((DormantName::GaugePerRamHit, ".per_ram_hit".into()));
                }
                if g.per_reaction != 0 {
                    found.push((DormantName::GaugePerReaction, ".per_reaction".into()));
                }
            }
            StyleKind::MarkCap(_) => found.push((DormantName::MarkCap, String::new())),
            StyleKind::MarkSpread(_) => found.push((DormantName::MarkSpread, String::new())),
            // The effects `sweep_refund` and `full_burst` ship with the kind: one name.
            StyleKind::SegmentBurst(_) => found.push((DormantName::SegmentBurst, String::new())),
            StyleKind::Ride(_) => found.push((DormantName::RideKind, String::new())),
            // The effect `drop_down` ships with the kind: one name.
            StyleKind::Drag(_) => found.push((DormantName::Drag, String::new())),
            StyleKind::ElementOf(_) => found.push((DormantName::ElementOf, String::new())),
            StyleKind::ReactionForce(_) => {
                found.push((DormantName::ReactionForce, String::new()));
            }
            StyleKind::ReactionPct { .. } => found.push((DormantName::ReactionPct, String::new())),
            StyleKind::AuraCooldownPct { .. } => {
                found.push((DormantName::AuraCooldownPct, String::new()));
            }
            StyleKind::ReactionStaggerPct { .. } => {
                found.push((DormantName::ReactionStaggerPct, String::new()));
            }
            StyleKind::Crescendo(_) => {
                found.push((DormantName::Crescendo, String::new()));
            }
            StyleKind::SmashLinger(_) => {
                found.push((DormantName::SmashLinger, String::new()));
            }
            StyleKind::ReactionPoise { .. } => {
                found.push((DormantName::ReactionPoise, String::new()));
            }
            StyleKind::Spirit(sp) => {
                for (l, level) in sp.levels.iter().enumerate() {
                    for (e, effect) in level.iter().enumerate() {
                        match effect {
                            SpiritEffect::SmashRepeat { repeats } => {
                                for (r, repeat) in repeats.iter().enumerate() {
                                    if repeat.element.is_some() {
                                        found.push((
                                            DormantName::SmashRepeatElement,
                                            format!(".levels[{l}][{e}].repeats[{r}].element"),
                                        ));
                                    }
                                }
                            }
                            SpiritEffect::GaugeFillPct { .. } => found.push((
                                DormantName::SpiritGaugeFillPct,
                                format!(".levels[{l}][{e}]"),
                            )),
                            _ => {}
                        }
                    }
                }
            }
            StyleKind::Repeat { min_carried, .. } => {
                if min_carried.is_some() {
                    found.push((DormantName::RepeatMinCarried, ".min_carried".into()));
                }
            }
            StyleKind::GiantTrigger(t) => {
                for (i, effect) in t.effects.iter().enumerate() {
                    let name = match effect {
                        TriggerEffect::SpeedPct { .. } => Some(DormantName::TriggerSpeedPct),
                        TriggerEffect::HarvestExtend { .. } => {
                            Some(DormantName::TriggerHarvestExtend)
                        }
                        TriggerEffect::Rally { .. } => Some(DormantName::TriggerRally),
                        TriggerEffect::SoulHealPct { .. } => Some(DormantName::TriggerSoulHealPct),
                        TriggerEffect::RangePct { .. }
                        | TriggerEffect::SmashPct { .. }
                        | TriggerEffect::SuperArmour {}
                        | TriggerEffect::RallyPct { .. }
                        | TriggerEffect::HoldMovePct { .. }
                        | TriggerEffect::EndRing {} => None,
                    };
                    if let Some(name) = name {
                        found.push((name, format!(".effects[{i}]")));
                    }
                }
                if t.start == Some(TriggerStart::Counter) {
                    found.push((DormantName::TriggerStartCounter, ".start".into()));
                }
            }
            StyleKind::CounterBonus(c) => {
                for (i, effect) in c.effects.iter().enumerate() {
                    if matches!(effect, CounterEffect::HarvestOnKill {}) {
                        found.push((DormantName::CounterHarvestOnKill, format!(".effects[{i}]")));
                    }
                }
            }
            StyleKind::ReplaceStep { .. }
            | StyleKind::RepeatBreaksOrbs { .. }
            | StyleKind::RepeatBleed { .. }
            | StyleKind::ProcFactor { .. }
            | StyleKind::ChargeSooner { .. }
            | StyleKind::Breaker(_)
            | StyleKind::RepeatRangePct { .. }
            | StyleKind::RepeatProcPct { .. }
            | StyleKind::RepeatSizeStack {}
            | StyleKind::RepeatPoise { .. }
            | StyleKind::Encore(_)
            | StyleKind::KnockdownSteps(_)
            | StyleKind::Cull(_)
            | StyleKind::DownBonusPct { .. }
            | StyleKind::SmashDamagePct { .. }
            | StyleKind::AreaBonus(_) => {}
        }
        found.retain(|(name, _)| !name.shipped());
        found
    }

    /// The dormant names `kind` holds, unshipped only.
    pub fn named(kind: &StyleKind) -> Vec<DormantName> {
        DormantName::located(kind)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }
}
