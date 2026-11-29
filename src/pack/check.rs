//! Count budgets and cross-file checks of a pack.

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::value::RawValue;

use super::{
    MAX_ATTACK_PRESETS, MAX_BOSS_TICKS, MAX_CONSTELLATIONS, MAX_DAMAGE_OVER_TIME_RUNES,
    MAX_DIFFICULTIES, MAX_ELITE_TABLE_TIERS, MAX_ELITE_TYPE_DEFINITIONS, MAX_EXPERTISE_COMMON,
    MAX_EXPERTISE_IDS, MAX_EXPERTISE_WEAPONS, MAX_MID_BOSS_POOL, MAX_ON_HIT_RUNES, MAX_PERK_SETS,
    MAX_RARITIES, MAX_REWARDS, MAX_RUN_STATS, MAX_STAGE_SKILLS, MAX_STARDUST_MODES,
    MAX_STARTING_UNLOCKS, MAX_TIME_LIMIT_WAVES, MAX_TREES, MAX_WEAPONS, PackError, PackFile,
};
use crate::attack_presets::AttackPresets;
use crate::difficulties::Difficulties;
use crate::event::Press;
use crate::expertise::{
    DormantName, Expertise, GaugeSpend, MAX_STEP_REPEATS, Spirit, SpiritEffect, StepGroup, StepRef,
    StyleKind, grant_step, sooner_step, step_mut, style_levels, weapon_attacks,
};
use crate::perk_sets::PerkSets;
use crate::rewards::Rewards;
use crate::rules::Rules;
use crate::run_setup::{DEFAULT_DIFFICULTY, DEFAULT_PERK_SET};
use crate::star_chart;
use crate::time_limit::TimeLimit;
use crate::validate::{self, Error, Issue};
use crate::weapon::{RepeatAnchorKind, SmashEffect, Weapon};
use crate::weapons::Weapons;

/// The counts of a file's lists, read leniently: a file of the wrong shape is left to its own
/// parser, which refuses it.
fn counts<'a, T: Deserialize<'a>>(raw: &'a RawValue) -> Option<T> {
    serde_json::from_str(raw.get()).ok()
}

#[derive(Deserialize)]
struct ModeLists {
    #[serde(default)]
    modes: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct ColourLists {
    #[serde(default)]
    colours: Vec<IgnoredAny>,
}

/// The lists of the star chart file, counted.
#[derive(Deserialize)]
struct StarChartLists {
    #[serde(default)]
    weapons: Vec<IgnoredAny>,
    #[serde(default)]
    perk_sets: Vec<IgnoredAny>,
    #[serde(default)]
    stage_skills: Vec<IgnoredAny>,
    #[serde(default)]
    stats: Vec<StatPriceLists>,
    #[serde(default)]
    styles: Vec<StyleRowLists>,
    #[serde(default)]
    expertise_multiplier: Vec<IgnoredAny>,
    #[serde(default)]
    lumine_levels: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct StyleRowLists {
    #[serde(default)]
    styles: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct StatPriceLists {
    #[serde(default)]
    prices: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct ConstellationLists {
    #[serde(default)]
    constellations: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct Lists {
    #[serde(default)]
    stats: Vec<IgnoredAny>,
    #[serde(default)]
    rewards: Vec<IgnoredAny>,
    #[serde(default)]
    rarities: Vec<IgnoredAny>,
    #[serde(default)]
    stage_skills: Vec<IgnoredAny>,
    #[serde(default)]
    perk_sets: Vec<IgnoredAny>,
    #[serde(default)]
    difficulties: Vec<IgnoredAny>,
    #[serde(default)]
    weapons: Vec<WeaponLists>,
    #[serde(default)]
    on_hit: Vec<IgnoredAny>,
    #[serde(default)]
    damage_over_time: Vec<IgnoredAny>,
    #[serde(default)]
    waves: Vec<IgnoredAny>,
    #[serde(default)]
    boss_ticks: Vec<IgnoredAny>,
    #[serde(default)]
    mid_boss_pool: Vec<IgnoredAny>,
    #[serde(default)]
    elite_table: Vec<IgnoredAny>,
    #[serde(default)]
    elite_types: Vec<IgnoredAny>,
}

/// The lists of the starting unlocks file, counted.
#[derive(Deserialize)]
struct UnlockLists {
    #[serde(default)]
    weapons: Vec<IgnoredAny>,
    #[serde(default)]
    perk_sets: Vec<IgnoredAny>,
    #[serde(default)]
    stage_skills: Vec<IgnoredAny>,
    #[serde(default)]
    runes: Vec<IgnoredAny>,
}

/// The lists of the weapons file, counted.
#[derive(Deserialize)]
struct AttackPresetsLists {
    #[serde(default)]
    presets: Vec<IgnoredAny>,
}

/// The lists of the weapons file, counted.
#[derive(Deserialize)]
struct WeaponsLists {
    #[serde(default)]
    weapons: Vec<TreeLists>,
}

#[derive(Deserialize)]
struct TreeLists {
    #[serde(default)]
    trees: Vec<IgnoredAny>,
}

#[derive(Deserialize)]
struct WeaponLists {
    #[serde(default)]
    common: Vec<IgnoredAny>,
}

/// Whether the weapon's base tree has a size-stack field for `repeat_size_stack`, the spirit's
/// size effects and a counter's `fill_size_stacks` to fill.
fn has_size_stack_base(base: &Weapon) -> bool {
    base.size_stacks.is_some()
}

/// The steps as the buttons that reach them, `AAB, B`: the members a message names.
fn step_names(steps: &[Vec<Press>]) -> String {
    let names: Vec<String> = steps
        .iter()
        .map(|s| {
            s.iter()
                .map(|p| match p {
                    Press::Main => 'A',
                    Press::Smash => 'B',
                })
                .collect()
        })
        .collect();
    names.join(", ")
}

/// The held-step checks that read a preset's phases, for every tree of the pack's weapons against
/// the pack's own attack presets (ADR-CONT-3 point 6, CS1b-1): the weapons file alone cannot say.
pub(super) fn check_holds(weapons: &Weapons, presets: &AttackPresets) -> Result<(), PackError> {
    let mut issues = Vec::new();
    for (w, entry) in weapons.list().iter().enumerate() {
        for (t, tree) in entry.trees.iter().enumerate() {
            for found in crate::presets::hold_problems(&tree.weapon, presets) {
                issues.push(validate::Issue {
                    path: format!(
                        "$.weapons[{w}].trees[{t}].weapon{}",
                        found.path.trim_start_matches('$')
                    ),
                    message: found.message,
                });
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "weapons",
            error: validate::Error::Invalid(issues),
        })
    }
}

/// The area bonuses of one style's path against the lingering areas its finished tree and its
/// full-smash attacks name: the weapon must name one, and each folded number (the last level that
/// names the field) must keep every one of them inside `MAX_LINGER_TICKS` and `MAX_RADIUS`
/// (ADR-SVC-1: the check refuses, the run clamps again). A preset attack names none.
fn check_area_bonuses(
    areas: &[(String, &crate::expertise::AreaBonus)],
    tree: &Weapon,
    gauges: &[(String, &crate::attack::AttackRef)],
    issues: &mut Vec<validate::Issue>,
) {
    let Some((first, _)) = areas.first() else {
        return;
    };
    let mut nodes: Vec<&crate::attack::LingerNode> = Vec::new();
    for attack in weapon_attacks(tree)
        .into_iter()
        .chain(gauges.iter().map(|(_, a)| *a))
    {
        if let crate::attack::AttackRef::Inline(phases) = attack {
            nodes.extend(phases.iter().filter_map(|p| p.linger.as_ref()));
        }
    }
    if nodes.is_empty() {
        issues.push(validate::Issue {
            path: first.clone(),
            message: "the weapon names no lingering area".into(),
        });
        return;
    }
    let mut ticks = None;
    let mut range = None;
    for (at, a) in areas {
        ticks = a.ticks_pct.map(|p| (at, p)).or(ticks);
        range = a.range_pct.map(|p| (at, p)).or(range);
    }
    let max_ticks = u64::from(crate::limits::MAX_LINGER_TICKS);
    if let Some((at, pct)) = ticks {
        if let Some(most) = nodes.iter().map(|n| n.ticks_after(pct)).max() {
            if most > max_ticks {
                issues.push(validate::Issue {
                    path: format!("{at}.ticks_pct"),
                    message: format!(
                        "the area would last {most} ticks, past {}",
                        crate::limits::MAX_LINGER_TICKS
                    ),
                });
            }
        }
    }
    let max_radius = i64::from(validate::limits::MAX_RADIUS);
    if let Some((at, pct)) = range {
        if let Some(most) = nodes.iter().map(|n| n.reach_after(pct)).max() {
            if most > max_radius {
                issues.push(validate::Issue {
                    path: format!("{at}.range_pct"),
                    message: format!(
                        "the area would reach past the widest shape ({most} units, past \
                         {max_radius})"
                    ),
                });
            }
        }
    }
}

/// The kinds `needs` picks out, each an issue at its path saying it needs the rules' `key`: the
/// style's own kinds and each level's (ADR-SIM-9 points 3 and 4).
fn needs_rule_issues(
    expertise: &Expertise,
    needs: fn(&StyleKind) -> bool,
    key: &str,
    effect: Option<&str>,
) -> Vec<validate::Issue> {
    let mut issues = Vec::new();
    for (w, we) in expertise.weapons().iter().enumerate() {
        for (s, style) in we.styles.iter().enumerate() {
            let at = format!("$.weapons[{w}].styles[{s}]");
            let mut levels = vec![(format!("{at}.kinds"), style.kinds.as_slice())];
            for (field, option) in style_levels(style) {
                if let Some(o) = option {
                    levels.push((format!("{at}.{field}[0].kinds"), o.kinds.as_slice()));
                }
            }
            for (path, kinds) in levels {
                for (k, kind) in kinds.iter().enumerate() {
                    if needs(kind) {
                        issues.push(validate::Issue {
                            path: format!("{path}[{k}]"),
                            message: match effect {
                                Some(effect) => {
                                    format!("the effect {effect} needs the rules' {key}")
                                }
                                None => {
                                    format!("the kind {} needs the rules' {key}", kind.name().tag())
                                }
                            },
                        });
                    }
                }
            }
        }
    }
    issues
}

/// The kinds that name `knockdown_steps` or `down_bonus_pct` where the rules name no `down_ticks`:
/// each is an issue at its path (ADR-SIM-9 points 3 and 4).
fn down_ticks_issues(expertise: &Expertise, rules: &Rules) -> Vec<validate::Issue> {
    if rules.down_ticks() != 0 {
        return Vec::new();
    }
    needs_rule_issues(
        expertise,
        |k| {
            matches!(
                k,
                StyleKind::KnockdownSteps(_) | StyleKind::DownBonusPct { .. }
            )
        },
        "down_ticks",
        None,
    )
}

/// The kinds that name `vulnerable_after` where the rules name no `vulnerable_pcts.knockdown`:
/// the effect lengthens the status the knockdown puts on, and with no percent there is none to
/// lengthen, so it would silently do nothing. Each is an issue at its kind's path.
fn vulnerable_after_issues(expertise: &Expertise, rules: &Rules) -> Vec<validate::Issue> {
    if rules.vulnerable_knockdown_pct() != 0 {
        return Vec::new();
    }
    needs_rule_issues(
        expertise,
        |k| matches!(k, StyleKind::KnockdownSteps(n) if n.vulnerable_after.is_some()),
        "vulnerable_pcts.knockdown",
        Some("vulnerable_after"),
    )
}

/// The kinds that name `encore` where the rules name no `sweep_min_enemies`: each is an issue at
/// its path. The window opens on the crowd sweep or on a staggered boss; a pack that forgot the
/// key would play half the encore without saying so.
fn encore_sweep_issues(expertise: &Expertise, rules: &Rules) -> Vec<validate::Issue> {
    if rules.sweep_min_enemies().is_some_and(|n| n > 0) {
        return Vec::new();
    }
    needs_rule_issues(
        expertise,
        |k| matches!(k, StyleKind::Encore(_)),
        "sweep_min_enemies",
        None,
    )
}

/// A style naming `encore` needs the rules' `sweep_min_enemies`. It runs after the rules parse,
/// which the style check precedes.
pub(super) fn check_encore_sweep(expertise: &Expertise, rules: &Rules) -> Result<(), PackError> {
    let issues = encore_sweep_issues(expertise, rules);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "expertise",
            error: validate::Error::Invalid(issues),
        })
    }
}

/// A style naming `knockdown_steps` or `down_bonus_pct` needs the rules' `down_ticks`. It runs
/// after the rules parse, which the style check precedes.
pub(super) fn check_down_ticks(expertise: &Expertise, rules: &Rules) -> Result<(), PackError> {
    let mut issues = down_ticks_issues(expertise, rules);
    issues.extend(vulnerable_after_issues(expertise, rules));
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "expertise",
            error: validate::Error::Invalid(issues),
        })
    }
}

/// The style check's refusal with the `down_ticks` and `sweep_min_enemies` issues added, when the
/// rules parsed: the
/// refusal a pack reports stays the style check's, and a pack with both faults shows both.
pub(super) fn with_down_ticks(
    refusal: PackError,
    expertise: &Expertise,
    rules: Option<&Rules>,
) -> PackError {
    match (refusal, rules) {
        (
            PackError::File {
                file: "expertise",
                error: validate::Error::Invalid(mut issues),
            },
            Some(rules),
        ) => {
            issues.extend(down_ticks_issues(expertise, rules));
            issues.extend(vulnerable_after_issues(expertise, rules));
            issues.extend(encore_sweep_issues(expertise, rules));
            PackError::File {
                file: "expertise",
                error: validate::Error::Invalid(issues),
            }
        }
        (refusal, _) => refusal,
    }
}

/// A style's grants against the weapon's base tree (ADR-SIM-9 points 2 and 3), for every weapon of
/// the expertise file that has a base tree in the weapons file (an inline weapon has none, and a
/// weapon with no tree is skipped). The grants are applied in path order, the style's own kinds
/// and then each upgrade's and the capstone's one choice, to a copy of the tree: a step that is
/// no step of the tree is refused at its `step`, and every issue the weapon validator or the
/// preset hold check finds on the tree the grant made is refused at the grant.
pub(super) fn check_style_grants(
    expertise: &Expertise,
    weapons: &Weapons,
    presets: &AttackPresets,
) -> Result<(), PackError> {
    let mut issues = Vec::new();
    for (w, we) in expertise.weapons().iter().enumerate() {
        let Some(base) = weapons.tree(we.weapon.as_str(), None) else {
            continue;
        };
        for (s, style) in we.styles.iter().enumerate() {
            let at = format!("$.weapons[{w}].styles[{s}]");
            let mut levels = vec![(format!("{at}.kinds"), style.kinds.as_slice())];
            for (field, option) in style_levels(style) {
                if let Some(o) = option {
                    levels.push((format!("{at}.{field}[0].kinds"), o.kinds.as_slice()));
                }
            }
            let mut tree = base.clone();
            // Each repeat kind's path and step, for the checks that need the whole path applied.
            let mut repeats: Vec<(String, Vec<Press>)> = Vec::new();
            let mut gauges: Vec<(String, &crate::attack::AttackRef)> = Vec::new();
            let mut spirits: Vec<(String, &Spirit)> = Vec::new();
            let mut counters: Vec<(String, &crate::expertise::CounterBonus)> = Vec::new();
            // Each trigger's path, its start (the path's first naming decides) and whether a counter
            // bonus is named at or before its level.
            let mut triggers: Vec<(String, crate::expertise::TriggerStart, bool)> = Vec::new();
            let mut trigger_start: Option<crate::expertise::TriggerStart> = None;
            let mut counter_seen = false;
            let mut areas: Vec<(String, &crate::expertise::AreaBonus)> = Vec::new();
            // Whether the path so far, this level included, names a `repeat`.
            let mut repeat_seen = false;
            // Whether it names a `repeat` that lands on a `place`.
            let mut place_repeat_seen = false;
            'style: for (path, kinds) in levels {
                counter_seen |= kinds
                    .iter()
                    .any(|k| matches!(k, StyleKind::CounterBonus(_)));
                repeat_seen |= kinds.iter().any(|k| matches!(k, StyleKind::Repeat { .. }));
                place_repeat_seen |= kinds.iter().any(|k| {
                    matches!(
                        k,
                        StyleKind::Repeat {
                            anchor: RepeatAnchorKind::Place,
                            ..
                        }
                    )
                });
                for (k, kind) in kinds.iter().enumerate() {
                    let at = format!("{path}[{k}]");
                    element_cycle_issues(base, kind, &at, &mut issues);
                    // The song numbers need a base tree that names songs (ADR-SVC-1: data a rule
                    // could never read is refused, not carried).
                    if base.songs.is_none() {
                        let mut songless = |tail: String| {
                            issues.push(validate::Issue {
                                path: format!("{at}{tail}"),
                                message: "the weapon's base tree names no songs".into(),
                            });
                        };
                        match kind {
                            StyleKind::Beat(b) => {
                                for e in 0..b.effects.len() {
                                    songless(format!(".effects[{e}]"));
                                }
                            }
                            StyleKind::StoredFinisher(sf) if sf.song_pct.is_some() => {
                                songless(".song_pct".into());
                            }
                            StyleKind::Gauge(g) if g.per_song != 0 => songless(".per_song".into()),
                            _ => {}
                        }
                    }
                    // The ride numbers need a base tree that names a ride, and a bonus may not
                    // take the ride or its ram past their caps (the same helpers the run reads,
                    // so a refusal and the run cannot disagree).
                    match (&base.ride, kind) {
                        (None, StyleKind::Ride(_)) => issues.push(validate::Issue {
                            path: at.clone(),
                            message: "the weapon's base tree names no ride".into(),
                        }),
                        (None, StyleKind::Gauge(g)) if g.per_ram_hit != 0 => {
                            issues.push(validate::Issue {
                                path: format!("{at}.per_ram_hit"),
                                message: "the weapon's base tree names no ride".into(),
                            });
                        }
                        // A drag carrying the ride form needs the ride to carry with.
                        (None, StyleKind::Drag(d)) => {
                            for (f, form) in d.forms.iter().enumerate() {
                                if matches!(form, crate::expertise::DragForm::Ride) {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.forms[{f}]"),
                                        message: "the weapon's base tree names no ride".into(),
                                    });
                                }
                            }
                        }
                        (Some(ride), StyleKind::Ride(r)) => {
                            // A naming's named percent replaces the earlier one, so each is held
                            // alone against the base.
                            if r.max_ticks_pct != 0 {
                                let found = ride.ticks_after(r.max_ticks_pct);
                                if found > u64::from(crate::limits::MAX_RIDE_TICKS) {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.max_ticks_pct"),
                                        message: format!(
                                            "takes the ride past MAX_RIDE_TICKS {} (found {found})",
                                            crate::limits::MAX_RIDE_TICKS
                                        ),
                                    });
                                }
                            }
                            if r.ram_pct != 0 {
                                let found = ride.ram.damage_after(r.ram_pct);
                                if found > u64::from(crate::limits::MAX_PCT) {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.ram_pct"),
                                        message: format!(
                                            "takes the ram past MAX_PCT {} (found {found})",
                                            crate::limits::MAX_PCT
                                        ),
                                    });
                                }
                            }
                        }
                        _ => {}
                    }
                    let field = match kind {
                        StyleKind::ReplaceStep { step, grant } => {
                            if !grant_step(&mut tree, step, grant) {
                                issues.push(validate::Issue {
                                    path: format!("{at}.step"),
                                    message: "no such step in the weapon's base tree".into(),
                                });
                                break 'style;
                            }
                            "grant"
                        }
                        // The riders change no step; each needs a repeat to close.
                        StyleKind::RepeatRangePct { .. }
                        | StyleKind::RepeatProcPct { .. }
                        | StyleKind::RepeatSizeStack {} => {
                            let nothing = |what: &str| validate::Issue {
                                path: at.clone(),
                                message: format!(
                                    "nothing closes: the style names no {what} at or before this \
                                     level"
                                ),
                            };
                            if !repeat_seen {
                                issues.push(nothing("repeat"));
                            }
                            if matches!(
                                kind,
                                StyleKind::RepeatRangePct { .. } | StyleKind::RepeatSizeStack {}
                            ) && !place_repeat_seen
                            {
                                issues.push(nothing("place repeat"));
                            }
                            if matches!(kind, StyleKind::RepeatSizeStack {})
                                && !has_size_stack_base(&tree)
                            {
                                issues.push(validate::Issue {
                                    path: at.clone(),
                                    message: "the weapon's base tree has no size-stack field"
                                        .into(),
                                });
                            }
                            continue;
                        }
                        StyleKind::SmashEffect { effect } => {
                            tree.smash = Some(effect.clone());
                            "effect"
                        }
                        StyleKind::ChargeSooner { step, pct } => {
                            if step.members_in(&tree.combo).is_empty() {
                                issues.push(validate::Issue {
                                    path: format!("{at}.step"),
                                    message: "no such step in the weapon's base tree".into(),
                                });
                                break 'style;
                            }
                            let uncharged = sooner_step(&mut tree, step, *pct);
                            if !uncharged.is_empty() {
                                let mut message =
                                    "the step has no charge at this level of the path".to_string();
                                // A group names the members that have none.
                                if step.as_path().is_none() {
                                    message.push_str(&format!(": {}", step_names(&uncharged)));
                                }
                                issues.push(validate::Issue {
                                    path: format!("{at}.step"),
                                    message,
                                });
                                break 'style;
                            }
                            "pct"
                        }
                        StyleKind::Repeat { step, .. } | StyleKind::ProcFactor { step, .. } => {
                            let members = step.members_in(&tree.combo);
                            if members.is_empty() {
                                issues.push(validate::Issue {
                                    path: format!("{at}.step"),
                                    message: "no such step in the weapon's base tree".into(),
                                });
                                break 'style;
                            }
                            if matches!(kind, StyleKind::Repeat { .. }) {
                                // Counted per member: a member this kind would take past the
                                // cap refuses the whole kind, and none of its members counts.
                                let over: Vec<String> = members
                                    .iter()
                                    .filter_map(|m| {
                                        let had = repeats.iter().filter(|(_, s)| s == m).count();
                                        (had >= MAX_STEP_REPEATS).then(|| {
                                            format!(
                                                "{} would have {}",
                                                step_names(std::slice::from_ref(m)),
                                                had + 1
                                            )
                                        })
                                    })
                                    .collect();
                                if over.is_empty() {
                                    for member in members {
                                        repeats.push((at.clone(), member));
                                    }
                                } else {
                                    issues.push(validate::Issue {
                                        path: at.clone(),
                                        message: format!(
                                            "at most {MAX_STEP_REPEATS} repeats on one step: {}",
                                            over.join(", ")
                                        ),
                                    });
                                }
                            }
                            continue;
                        }
                        // The orb-breaking and the repeat bleed kinds change no step; each needs a repeat to close.
                        StyleKind::RepeatBreaksOrbs { .. }
                        | StyleKind::RepeatBleed { .. }
                        | StyleKind::RepeatPoise { .. } => {
                            if !repeat_seen {
                                issues.push(validate::Issue {
                                    path: at.clone(),
                                    message: "nothing closes: the style names no repeat at or \
                                              before this level"
                                        .into(),
                                });
                            }
                            continue;
                        }
                        StyleKind::Gauge(g) => {
                            // A later naming restates the first one's spend (the validator holds
                            // it equal), so only the first is checked, once.
                            if gauges.is_empty() {
                                let GaugeSpend::FullSmash { attack } = &g.spend;
                                gauges.push((format!("{at}.spend.attack"), attack));
                            }
                            continue;
                        }
                        StyleKind::Spirit(s) => {
                            spirits.push((at.clone(), s));
                            continue;
                        }
                        // The counter bonus needs the run's perfect evade and the weapon's dash
                        // branch, which this check cannot see: a pack lacking either has a
                        // counter that never opens.
                        StyleKind::CounterBonus(c) => {
                            counters.push((at.clone(), c));
                            continue;
                        }
                        // The combo tempo changes no step: nothing to check.
                        StyleKind::ComboTempoPct(_) => continue,
                        // The giant trigger changes no step either; the gauge that starts it is
                        // read once the whole path is known.
                        StyleKind::GiantTrigger(t) => {
                            let start = *trigger_start.get_or_insert(t.start.unwrap_or_default());
                            triggers.push((at.clone(), start, counter_seen));
                            continue;
                        }
                        // The breaker changes no step: it reads the fills, poise damage and
                        // part hits of the player's hits.
                        StyleKind::Breaker(_) => continue,
                        // The encore reads the tree: its step, and the step the skipped presses
                        // reach, must be steps the base tree has (its rules key is read once the
                        // rules parse: `check_encore_sweep`).
                        StyleKind::Encore(e) => {
                            if e.step.members_in(&tree.combo).is_empty() {
                                issues.push(validate::Issue {
                                    path: format!("{at}.step"),
                                    message: "no such step in the weapon's base tree".into(),
                                });
                            }
                            let deep = e.skip_presses.saturating_add(1);
                            let reached = StepRef::Path(vec![Press::Main; deep as usize]);
                            if reached.members_in(&tree.combo).is_empty() {
                                issues.push(validate::Issue {
                                    path: format!("{at}.skip_presses"),
                                    message: format!(
                                        "the base tree has no step {deep} presses deep"
                                    ),
                                });
                            }
                            continue;
                        }
                        // Each knockdown step must reach a step of the tree (the second-hit steps
                        // are checked against the knockdown steps by the style check).
                        StyleKind::KnockdownSteps(n) => {
                            for (i, step) in n.steps.iter().enumerate() {
                                if step.members_in(&tree.combo).is_empty() {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.steps[{i}]"),
                                        message: "no such step in the weapon's base tree".into(),
                                    });
                                }
                            }
                            continue;
                        }
                        // Each step a cull selects must reach a step of the tree.
                        StyleKind::Cull(c) => {
                            if let Some(step) = &c.steps {
                                if step.members_in(&tree.combo).is_empty() {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.steps"),
                                        message: "no such step in the weapon's base tree".into(),
                                    });
                                }
                            }
                            continue;
                        }
                        // Each step a status application selects must reach a step of the tree.
                        StyleKind::StatusApply(a) => {
                            if let Some(step) = &a.steps {
                                if step.members_in(&tree.combo).is_empty() {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.steps"),
                                        message: "no such step in the weapon's base tree".into(),
                                    });
                                }
                            }
                            continue;
                        }
                        // A tune changes no step.
                        StyleKind::StatusTune(_) => continue,
                        // The beat and the accent change no step.
                        StyleKind::Beat(_) | StyleKind::Accent(_) => continue,
                        // Nor do the marks.
                        StyleKind::MarkCap(_) | StyleKind::MarkSpread(_) => continue,
                        // Nor does the segment burst.
                        StyleKind::SegmentBurst(_) => continue,
                        // Nor do the ride bonus and the drag.
                        StyleKind::Ride(_) | StyleKind::Drag(_) => continue,
                        // Each step a reaction_force selects must reach a step of the tree.
                        StyleKind::ReactionForce(f) => {
                            if let Some(step) = &f.steps {
                                if step.members_in(&tree.combo).is_empty() {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.steps"),
                                        message: "no such step in the weapon's base tree".into(),
                                    });
                                }
                            }
                            continue;
                        }
                        // Nor do the reactions' numbers.
                        StyleKind::ReactionPct { .. }
                        | StyleKind::AuraCooldownPct { .. }
                        | StyleKind::ReactionStaggerPct { .. }
                        | StyleKind::ReactionPoise { .. } => continue,
                        // Nor does the crescendo.
                        StyleKind::Crescendo(_) => continue,
                        // Each step a smash_linger lists must reach a step of the tree.
                        StyleKind::SmashLinger(l) => {
                            for (i, step) in l.steps.iter().enumerate() {
                                if step.members_in(&tree.combo).is_empty() {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.steps[{i}]"),
                                        message: "no such step in the weapon's base tree".into(),
                                    });
                                }
                            }
                            continue;
                        }
                        // Each step an element_of selects must reach a step of the tree.
                        StyleKind::ElementOf(e) => {
                            if let Some(step) = &e.steps {
                                if step.members_in(&tree.combo).is_empty() {
                                    issues.push(validate::Issue {
                                        path: format!("{at}.steps"),
                                        message: "no such step in the weapon's base tree".into(),
                                    });
                                }
                            }
                            continue;
                        }
                        // The stored step must reach a step of the tree.
                        StyleKind::StoredFinisher(s) => {
                            if s.step.members_in(&tree.combo).is_empty() {
                                issues.push(validate::Issue {
                                    path: format!("{at}.step"),
                                    message: "no such step in the weapon's base tree".into(),
                                });
                            }
                            continue;
                        }
                        // The down bonus changes no step.
                        StyleKind::DownBonusPct { .. } => continue,
                        // Nor does the smash damage percent.
                        StyleKind::SmashDamagePct { .. } => continue,
                        // The area bonus changes no step either: the lingering areas the whole
                        // path made are read once it is known.
                        StyleKind::AreaBonus(a) => {
                            areas.push((at.clone(), a));
                            continue;
                        }
                    };
                    let found = validate::validate_weapon_preset(&tree, crate::registry::ENTRIES)
                        .err()
                        .into_iter()
                        .flatten()
                        .chain(crate::presets::hold_problems(&tree, presets))
                        .collect::<Vec<_>>();
                    if !found.is_empty() {
                        issues.extend(found.into_iter().map(|f| validate::Issue {
                            path: format!("{at}.{field}"),
                            message: format!("{} (the tree at {})", f.message, f.path),
                        }));
                        break 'style;
                    }
                }
            }
            // A held step does not repeat: the grants may come after the repeat, so the check
            // reads the tree the whole path made.
            for (at, member) in repeats {
                if step_mut(&mut tree.combo, &member).is_some_and(|s| s.hold.is_some()) {
                    let issue = validate::Issue {
                        path: at,
                        message: "a held step does not repeat".into(),
                    };
                    // A group reaching several held members is one issue.
                    if !issues.contains(&issue) {
                        issues.push(issue);
                    }
                }
            }
            // The spirit is raised by the full-gauge smash and its extra bleed stacks ride a bleed
            // smash: both read the tree and the gauges the whole path made.
            // A `smash_repeat` entry naming `min_charge_level` needs a smash step with that many
            // charge levels in the finished tree (a charge granted later in the path counts).
            let smashes = StepRef::Group(StepGroup::Smashes);
            let mut most_charge = 0usize;
            for member in smashes.members_in(&tree.combo) {
                if let Some(step) = step_mut(&mut tree.combo, &member) {
                    most_charge =
                        most_charge.max(step.charge.as_ref().map_or(0, |c| c.levels.len()));
                }
            }
            let most_charge = u32::try_from(most_charge).unwrap_or(u32::MAX);
            check_area_bonuses(&areas, &tree, &gauges, &mut issues);
            // `fill_size_stacks` fills the base tree's size stacks: it needs the field.
            for (at, counter) in counters {
                for (e, effect) in counter.effects.iter().enumerate() {
                    if matches!(effect, crate::expertise::CounterEffect::FillSizeStacks {})
                        && !has_size_stack_base(&tree)
                    {
                        issues.push(validate::Issue {
                            path: format!("{at}.effects[{e}]"),
                            message: "the weapon's base tree has no size-stack field".into(),
                        });
                    }
                }
            }
            for (at, spirit) in spirits {
                if gauges.is_empty() {
                    issues.push(validate::Issue {
                        path: at.clone(),
                        message: "nothing raises the level: the style names no full-smash gauge"
                            .into(),
                    });
                }
                for (l, level) in spirit.levels.iter().enumerate() {
                    for (e, effect) in level.iter().enumerate() {
                        if let SpiritEffect::SmashRepeat { repeats } = effect {
                            for (r, repeat) in repeats.iter().enumerate() {
                                let Some(wanted) = repeat.min_charge_level else {
                                    continue;
                                };
                                if wanted <= most_charge {
                                    continue;
                                }
                                issues.push(validate::Issue {
                                    path: format!(
                                        "{at}.levels[{l}][{e}].repeats[{r}].min_charge_level"
                                    ),
                                    message: format!(
                                        "no smash step of the style's tree has a charge of \
                                         {wanted} levels (the most is {most_charge})"
                                    ),
                                });
                            }
                        }
                        if matches!(
                            effect,
                            SpiritEffect::SizeStackCap { .. }
                                | SpiritEffect::SizeStackTicksPct { .. }
                                | SpiritEffect::SizeStacksPerHit { .. }
                        ) && !has_size_stack_base(&tree)
                        {
                            issues.push(validate::Issue {
                                path: format!("{at}.levels[{l}][{e}]"),
                                message: "the weapon's base tree has no size-stack field".into(),
                            });
                        }
                        if matches!(effect, SpiritEffect::ExtraPresses { .. })
                            && tree.press_factor.is_none()
                        {
                            issues.push(validate::Issue {
                                path: format!("{at}.levels[{l}][{e}]"),
                                message: "the weapon's base tree has no press factor".into(),
                            });
                        }
                        if matches!(effect, SpiritEffect::SmashBleedStacks { .. })
                            && tree.smash != Some(crate::weapon::SmashEffect::Bleed {})
                        {
                            issues.push(validate::Issue {
                                path: format!("{at}.levels[{l}][{e}]"),
                                message: "needs a bleed smash".into(),
                            });
                        }
                    }
                }
            }
            // A full-gauge trigger is started by the full-gauge smash: it needs a gauge on its
            // path. A counter trigger is started by a taken counter: it needs a counter bonus at
            // or before its level and no gauge.
            for (at, start, counter_before) in triggers {
                let message = match start {
                    crate::expertise::TriggerStart::FullGauge if gauges.is_empty() => {
                        "nothing starts it: the style names no full-smash gauge"
                    }
                    crate::expertise::TriggerStart::Counter if !counter_before => {
                        "nothing starts it: the style names no counter bonus"
                    }
                    crate::expertise::TriggerStart::Counter if !gauges.is_empty() => {
                        "a counter trigger takes no gauge: the full-smash gauge would never start it"
                    }
                    _ => continue,
                };
                issues.push(validate::Issue {
                    path: at,
                    message: message.into(),
                });
            }
            // A full-gauge attack equal to an attack the style's tree can play would clear orbs
            // as an ordinary step (the run tells it apart by its compiled index alone).
            let played = weapon_attacks(base)
                .into_iter()
                .chain(weapon_attacks(&tree));
            for (path, attack) in gauges {
                if played.clone().any(|a| a == attack) {
                    issues.push(validate::Issue {
                        path,
                        message: "the same as an attack of the base tree".into(),
                    });
                }
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "expertise",
            error: validate::Error::Invalid(issues),
        })
    }
}

/// The levels of a style as (path, kinds): its own kinds, then each upgrade's and the capstone's.
fn level_kinds<'a>(at: &str, style: &'a crate::expertise::Style) -> Vec<(String, &'a [StyleKind])> {
    let mut levels = vec![(format!("{at}.kinds"), style.kinds.as_slice())];
    for (field, option) in style_levels(style) {
        if let Some(o) = option {
            levels.push((format!("{at}.{field}[0].kinds"), o.kinds.as_slice()));
        }
    }
    levels
}

/// The expertise file's kinds whose rule has not shipped (`DormantName`), refused at the kind, at
/// the effect or at the field. The weapons file's base trees are `dormant_smash_issues`.
pub(super) fn dormant_expertise_issues(expertise: &Expertise) -> Vec<validate::Issue> {
    let mut issues = Vec::new();
    for (w, we) in expertise.weapons().iter().enumerate() {
        for (s, style) in we.styles.iter().enumerate() {
            for (path, kinds) in level_kinds(&format!("$.weapons[{w}].styles[{s}]"), style) {
                for (k, kind) in kinds.iter().enumerate() {
                    for (name, tail) in DormantName::located(kind) {
                        issues.push(validate::Issue {
                            path: format!("{path}[{k}]{tail}"),
                            message: name.message().into(),
                        });
                    }
                }
            }
        }
    }
    issues
}

/// The Staff's cycle is read off the base tree: an `element_of` source `cycle` or `last_smash`,
/// and a spirit repeat's `element`, need a base tree that names an `element_cycle` (ADR-SVC-1:
/// data a rule could never read is refused, not carried). A `fixed` source needs none.
fn element_cycle_issues(
    base: &crate::weapon::Weapon,
    kind: &StyleKind,
    at: &str,
    out: &mut Vec<validate::Issue>,
) {
    if base.element_cycle.is_some() {
        return;
    }
    let mut refuse = |path: String| {
        out.push(validate::Issue {
            path,
            message: "the weapon's base tree names no element_cycle".into(),
        });
    };
    match kind {
        StyleKind::ElementOf(e) => {
            if matches!(
                e.source,
                crate::expertise::ElementSource::Cycle | crate::expertise::ElementSource::LastSmash
            ) {
                refuse(format!("{at}.source"));
            }
        }
        StyleKind::Spirit(spirit) => {
            for (l, level) in spirit.levels.iter().enumerate() {
                for (e, effect) in level.iter().enumerate() {
                    let SpiritEffect::SmashRepeat { repeats } = effect else {
                        continue;
                    };
                    for (r, repeat) in repeats.iter().enumerate() {
                        if repeat.element.is_some() {
                            refuse(format!("{at}.levels[{l}][{e}].repeats[{r}].element"));
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

/// A weapon base tree's `smash` effect or own fields (`songs`) whose rule has not shipped.
pub(super) fn check_dormant_weapon(weapons: &Weapons) -> Result<(), PackError> {
    let mut issues = Vec::new();
    for (w, entry) in weapons.list().iter().enumerate() {
        for (t, tree) in entry.trees.iter().enumerate() {
            for (name, key) in DormantName::of_weapon(&tree.weapon) {
                if !name.shipped() {
                    issues.push(validate::Issue {
                        path: format!("$.weapons[{w}].trees[{t}].weapon.{key}"),
                        message: name.message().into(),
                    });
                }
            }
            if let Some(name) = tree.weapon.smash.as_ref().and_then(DormantName::of_smash) {
                if !name.shipped() {
                    issues.push(validate::Issue {
                        path: format!("$.weapons[{w}].trees[{t}].weapon.smash"),
                        message: name.message().into(),
                    });
                }
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "weapons",
            error: validate::Error::Invalid(issues),
        })
    }
}

/// A rules key whose rule has not shipped (`stagger_values.sleep`), refused in the file `rules`.
pub(super) fn check_dormant_rules(rules: &crate::rules::Rules) -> Result<(), PackError> {
    match DormantName::of_rules(rules).filter(|n| !n.shipped()) {
        None => Ok(()),
        Some(name) => Err(PackError::File {
            file: "rules",
            error: validate::Error::Invalid(vec![validate::Issue {
                path: "$.stagger_values.sleep".into(),
                message: name.message().into(),
            }]),
        }),
    }
}

/// The statuses rows the expertise names against the pack's statuses table (ADR-CONT-1: the table
/// is its own member, read after the style check): `status_apply.row`, `apply_row.row` and
/// `status_tune.row` name a content row (index `MAX_BUILTIN_SLOTS` or later: the eight built-ins
/// have their own engines); a tune's fields need what the row holds; a tune of a row nothing
/// applies is dead data. `earlier` are the issues already found in the expertise file; the whole
/// list is one refusal.
pub(super) fn check_status_rows(
    expertise: &Expertise,
    weapons: &Weapons,
    statuses: &crate::statuses::Statuses,
    earlier: Vec<validate::Issue>,
) -> Result<(), PackError> {
    let rows = statuses.rows();
    // A detonate hook's `radius` is validated but nothing reads it yet: a nonzero one is refused
    // at the field, as a statuses file issue (fail closed).
    let radius: Vec<validate::Issue> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.detonate
                .as_ref()
                .is_some_and(|d| d.radius.is_some_and(|px| px > 0))
        })
        .map(|(i, _)| validate::Issue {
            path: format!("$.rows[{i}].detonate.radius"),
            message: "the field radius is not built yet".into(),
        })
        .collect();
    if !radius.is_empty() {
        return Err(PackError::File {
            file: "statuses",
            error: validate::Error::Invalid(radius),
        });
    }
    let mut issues = earlier;
    let content_row = |id: &str| {
        rows.iter()
            .position(|r| r.id.as_str() == id)
            .filter(|i| *i >= crate::limits::MAX_BUILTIN_SLOTS)
            .map(|i| &rows[i])
    };
    let not_content = |path: String| validate::Issue {
        path,
        message: "not a content row of the statuses table".into(),
    };
    for (w, we) in expertise.weapons().iter().enumerate() {
        let base = weapons.tree(we.weapon.as_str(), None);
        for (s, style) in we.styles.iter().enumerate() {
            let levels = level_kinds(&format!("$.weapons[{w}].styles[{s}]"), style);
            // The rows applied at or before each level: a `status_apply`, and the smash effect
            // the path has so far (the base's, then the style's own as its levels name it).
            let mut smash = base.and_then(|b| b.smash.clone());
            let mut applied: Vec<String> = Vec::new();
            for (path, kinds) in &levels {
                for kind in kinds.iter() {
                    match kind {
                        StyleKind::StatusApply(a) => applied.push(a.row.as_str().to_owned()),
                        StyleKind::SmashEffect { effect } => smash = Some(effect.clone()),
                        _ => {}
                    }
                }
                if let Some(SmashEffect::ApplyRow { row, .. }) = &smash {
                    applied.push(row.as_str().to_owned());
                }
                for (k, kind) in kinds.iter().enumerate() {
                    let at = format!("{path}[{k}]");
                    match kind {
                        StyleKind::StatusApply(a) if content_row(a.row.as_str()).is_none() => {
                            issues.push(not_content(format!("{at}.row")));
                        }
                        StyleKind::SmashEffect {
                            effect: SmashEffect::ApplyRow { row, .. },
                        } if content_row(row.as_str()).is_none() => {
                            issues.push(not_content(format!("{at}.effect.row")));
                        }
                        StyleKind::StoredFinisher(sf)
                            if sf.counter_lull && !rows.iter().any(|r| r.control.is_some()) =>
                        {
                            issues.push(validate::Issue {
                                path: format!("{at}.counter_lull"),
                                message: "needs a sleep row: no content row of the statuses \
                                          table has a sleep control"
                                    .into(),
                            });
                        }
                        StyleKind::MarkCap(m) => {
                            for (e, effect) in m.effects.iter().enumerate() {
                                if let crate::expertise::MarkEffect::VsStatus { row, .. } = effect
                                    && content_row(row.as_str()).is_none()
                                {
                                    issues.push(not_content(format!("{at}.effects[{e}].row")));
                                }
                            }
                        }
                        StyleKind::StatusTune(t) => {
                            let Some(row) = content_row(t.row.as_str()) else {
                                issues.push(not_content(format!("{at}.row")));
                                continue;
                            };
                            let lacks = |path: String, what: &str| validate::Issue {
                                path,
                                message: format!("the row has no {what}"),
                            };
                            let death = row.on_death.as_ref();
                            if t.spread_count.is_some() && death.is_none_or(|d| d.spread.is_none())
                            {
                                issues.push(lacks(format!("{at}.spread_count"), "on_death.spread"));
                            }
                            if t.burst_soul.is_some() && death.is_none_or(|d| d.burst.is_none()) {
                                issues.push(lacks(format!("{at}.burst_soul"), "on_death.burst"));
                            }
                            if t.burst_pct.is_some() && death.is_none_or(|d| d.burst.is_none()) {
                                issues.push(lacks(format!("{at}.burst_pct"), "on_death.burst"));
                            }
                            if t.vulnerable_pct && row.vulnerable_pct.is_none() {
                                issues
                                    .push(lacks(format!("{at}.vulnerable_pct"), "vulnerable_pct"));
                            }
                            if t.pulse && row.pulse.is_none() {
                                issues.push(lacks(format!("{at}.pulse"), "pulse"));
                            }
                            if !applied.iter().any(|r| r == t.row.as_str()) {
                                issues.push(validate::Issue {
                                    path: at,
                                    message: "nothing applies the row: no status_apply of it at \
                                              or before this level and no apply_row smash effect"
                                        .into(),
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "expertise",
            error: validate::Error::Invalid(issues),
        })
    }
}

fn budget(path: impl Into<String>, found: usize, limit: usize) -> Result<(), PackError> {
    if found > limit {
        Err(PackError::Budget {
            path: path.into(),
            limit,
            found,
        })
    } else {
        Ok(())
    }
}

pub(super) fn check_budgets(pack: &PackFile) -> Result<(), PackError> {
    let introduced = &pack.introduced;
    budget(
        "$.introduced.run_stats",
        introduced.run_stats.len(),
        MAX_RUN_STATS,
    )?;
    budget(
        "$.introduced.rewards",
        introduced.rewards.len(),
        MAX_REWARDS,
    )?;
    budget(
        "$.introduced.stage_skills",
        introduced.stage_skills.len(),
        MAX_STAGE_SKILLS,
    )?;
    budget(
        "$.introduced.perk_sets",
        introduced.perk_sets.len(),
        MAX_PERK_SETS,
    )?;
    budget(
        "$.introduced.difficulties",
        introduced.difficulties.len(),
        MAX_DIFFICULTIES,
    )?;
    budget(
        "$.introduced.expertise",
        introduced.expertise.len(),
        MAX_EXPERTISE_WEAPONS,
    )?;
    if let Some(listed) = &introduced.constellations {
        budget(
            "$.introduced.constellations",
            listed.len(),
            MAX_CONSTELLATIONS,
        )?;
    }
    for (w, weapon) in introduced.expertise.iter().enumerate() {
        budget(
            format!("$.introduced.expertise[{w}].ids"),
            weapon.ids.len(),
            MAX_EXPERTISE_IDS,
        )?;
    }
    if let Some(l) = counts::<Lists>(&pack.run_stats) {
        budget("$.run_stats.stats", l.stats.len(), MAX_RUN_STATS)?;
    }
    if let Some(l) = counts::<Lists>(&pack.rewards) {
        budget("$.rewards.rewards", l.rewards.len(), MAX_REWARDS)?;
        budget("$.rewards.rarities", l.rarities.len(), MAX_RARITIES)?;
    }
    if let Some(l) = counts::<Lists>(&pack.stage_skills) {
        budget(
            "$.stage_skills.stage_skills",
            l.stage_skills.len(),
            MAX_STAGE_SKILLS,
        )?;
    }
    if let Some(l) = counts::<Lists>(&pack.expertise) {
        budget(
            "$.expertise.weapons",
            l.weapons.len(),
            MAX_EXPERTISE_WEAPONS,
        )?;
        for (w, weapon) in l.weapons.iter().enumerate() {
            budget(
                format!("$.expertise.weapons[{w}].common"),
                weapon.common.len(),
                MAX_EXPERTISE_COMMON,
            )?;
        }
    }
    if let Some(l) = counts::<Lists>(&pack.runes) {
        budget("$.runes.on_hit", l.on_hit.len(), MAX_ON_HIT_RUNES)?;
        budget(
            "$.runes.damage_over_time",
            l.damage_over_time.len(),
            MAX_DAMAGE_OVER_TIME_RUNES,
        )?;
    }
    if let Some(l) = counts::<Lists>(&pack.perk_sets) {
        budget("$.perk_sets.perk_sets", l.perk_sets.len(), MAX_PERK_SETS)?;
    }
    if let Some(l) = counts::<Lists>(&pack.difficulties) {
        budget(
            "$.difficulties.difficulties",
            l.difficulties.len(),
            MAX_DIFFICULTIES,
        )?;
    }
    if let Some(l) = counts::<AttackPresetsLists>(&pack.attack_presets) {
        budget(
            "$.attack_presets.presets",
            l.presets.len(),
            MAX_ATTACK_PRESETS,
        )?;
    }
    if let Some(l) = counts::<WeaponsLists>(&pack.weapons) {
        budget("$.weapons.weapons", l.weapons.len(), MAX_WEAPONS)?;
        for (w, weapon) in l.weapons.iter().enumerate() {
            budget(
                format!("$.weapons.weapons[{w}].trees"),
                weapon.trees.len(),
                MAX_TREES,
            )?;
        }
    }
    if let Some(l) = pack
        .starting_unlocks
        .as_deref()
        .and_then(counts::<UnlockLists>)
    {
        for (name, found) in [
            ("weapons", l.weapons.len()),
            ("perk_sets", l.perk_sets.len()),
            ("stage_skills", l.stage_skills.len()),
            ("runes", l.runes.len()),
        ] {
            budget(
                format!("$.starting_unlocks.{name}"),
                found,
                MAX_STARTING_UNLOCKS,
            )?;
        }
    }
    if let Some(l) = pack
        .threat_colours
        .as_deref()
        .and_then(counts::<ColourLists>)
    {
        budget(
            "$.threat_colours.colours",
            l.colours.len(),
            crate::threat_colours::MAX_THREAT_COLOURS,
        )?;
    }
    if let Some(l) = pack.stardust.as_deref().and_then(counts::<ModeLists>) {
        budget("$.stardust.modes", l.modes.len(), MAX_STARDUST_MODES)?;
    }
    if let Some(l) = pack
        .star_chart
        .as_deref()
        .and_then(counts::<StarChartLists>)
    {
        for (name, found) in [
            ("weapons", l.weapons.len()),
            ("perk_sets", l.perk_sets.len()),
            ("stage_skills", l.stage_skills.len()),
            ("stats", l.stats.len()),
            ("styles", l.styles.len()),
        ] {
            budget(format!("$.star_chart.{name}"), found, star_chart::MAX_ITEMS)?;
        }
        for (i, row) in l.styles.iter().enumerate() {
            budget(
                format!("$.star_chart.styles[{i}].styles"),
                row.styles.len(),
                crate::run_setup::MAX_UNLOCKED_STYLES,
            )?;
        }
        for (i, stat) in l.stats.iter().enumerate() {
            budget(
                format!("$.star_chart.stats[{i}].prices"),
                stat.prices.len(),
                star_chart::MAX_STAT_LEVELS,
            )?;
        }
        budget(
            "$.star_chart.expertise_multiplier",
            l.expertise_multiplier.len(),
            star_chart::MAX_LEVELS,
        )?;
        budget(
            "$.star_chart.lumine_levels",
            l.lumine_levels.len(),
            star_chart::MAX_LEVELS,
        )?;
    }
    if let Some(l) = pack
        .constellations
        .as_deref()
        .and_then(counts::<ConstellationLists>)
    {
        budget(
            "$.constellations.constellations",
            l.constellations.len(),
            MAX_CONSTELLATIONS,
        )?;
    }
    if let Some(l) = counts::<Lists>(&pack.modes.time_limit) {
        budget(
            "$.modes.time_limit.waves",
            l.waves.len(),
            MAX_TIME_LIMIT_WAVES,
        )?;
        budget(
            "$.modes.time_limit.boss_ticks",
            l.boss_ticks.len(),
            MAX_BOSS_TICKS,
        )?;
        budget(
            "$.modes.time_limit.mid_boss_pool",
            l.mid_boss_pool.len(),
            MAX_MID_BOSS_POOL,
        )?;
        budget(
            "$.modes.time_limit.elite_table",
            l.elite_table.len(),
            MAX_ELITE_TABLE_TIERS,
        )?;
        budget(
            "$.modes.time_limit.elite_types",
            l.elite_types.len(),
            MAX_ELITE_TYPE_DEFINITIONS,
        )?;
    }
    Ok(())
}

/// A run at `sim_version` 2 or later needs the rewards file's equipment rules; the run start
/// refuses a pack without them, so the pack is refused at load (the same text and condition).
pub(super) fn check_equipment_rules(sim_version: u32, rewards: &Rewards) -> Result<(), PackError> {
    if sim_version >= 2 && rewards.equipment().is_none() {
        return Err(PackError::File {
            file: "rewards",
            error: Error::Invalid(vec![Issue {
                path: "$.equipment".into(),
                message: "sim_version 2 needs the rewards file's equipment rules".into(),
            }]),
        });
    }
    Ok(())
}

/// A difficulty's own boss times are at most one more than the `time_limit` mode's pool has
/// bosses (one mid-boss for each time but the last, each pool entry once): the run start
/// refuses more when that difficulty is chosen, so the pack is refused at load. A difficulty
/// without `boss_ticks` uses the mode's own list, which the mode file checks.
pub(super) fn check_difficulty_boss_times(
    difficulties: &Difficulties,
    time_limit: &TimeLimit,
) -> Result<(), PackError> {
    let pool = time_limit.mid_boss_pool().len();
    let issues: Vec<Issue> = difficulties
        .list()
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.boss_ticks
                .as_ref()
                .is_some_and(|t| t.len().saturating_sub(1) > pool)
        })
        .map(|(i, _)| Issue {
            path: format!("$.difficulties[{i}].boss_ticks"),
            message: "more mid-boss times than the time_limit mode's pool has bosses".into(),
        })
        .collect();
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "difficulties",
            error: Error::Invalid(issues),
        })
    }
}

/// The perk set a run names none of starts with is in the file: the run start refuses a pack
/// without it.
pub(super) fn check_default_perk_set(perk_sets: &PerkSets) -> Result<(), PackError> {
    if perk_sets
        .sets()
        .iter()
        .any(|s| s.id.as_str() == DEFAULT_PERK_SET)
    {
        return Ok(());
    }
    Err(PackError::File {
        file: "perk_sets",
        error: Error::Invalid(vec![Issue {
            path: "$.perk_sets".into(),
            message: format!(
                "the default perk set ({DEFAULT_PERK_SET}) is missing: a run that names none starts with it"
            ),
        }]),
    })
}

/// The difficulty a run names none of starts with is in the file: the run start refuses a pack
/// without it.
pub(super) fn check_default_difficulty(difficulties: &Difficulties) -> Result<(), PackError> {
    if difficulties
        .list()
        .iter()
        .any(|d| d.id.as_str() == DEFAULT_DIFFICULTY)
    {
        return Ok(());
    }
    Err(PackError::File {
        file: "difficulties",
        error: Error::Invalid(vec![Issue {
            path: "$.difficulties".into(),
            message: format!(
                "the default difficulty ({DEFAULT_DIFFICULTY}) is missing: a run that names none starts with it"
            ),
        }]),
    })
}

/// A perk's drop-weight category is a category of the rewards' equipment rules.
pub(super) fn check_perk_categories(
    perk_sets: &PerkSets,
    rewards: &Rewards,
) -> Result<(), PackError> {
    let mut issues = Vec::new();
    for (i, set) in perk_sets.sets().iter().enumerate() {
        for (e, entry) in set.effects.iter().enumerate() {
            let Some(category) = entry.category else {
                continue;
            };
            let known = rewards.equipment().is_some_and(|r| {
                r.categories
                    .iter()
                    .any(|c| c.id.as_str() == category.as_str())
            });
            if !known {
                issues.push(Issue {
                    path: format!("$.perk_sets[{i}].effects[{e}].category"),
                    message: "not a category of the rewards' equipment rules".into(),
                });
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(PackError::File {
            file: "perk_sets",
            error: Error::Invalid(issues),
        })
    }
}

#[cfg(test)]
mod size_stack_base_tests {
    use super::has_size_stack_base;
    use crate::weapon::Weapon;
    use serde_json::json;

    fn weapon(extra: serde_json::Value) -> Weapon {
        let mut v = json!({ "combo": {}, "window_ticks": 10, "assist_range": 0 });
        if let Some(extra) = extra.as_object() {
            for (k, x) in extra {
                v[k] = x.clone();
            }
        }
        serde_json::from_value(v).expect("the weapon parses")
    }

    /// F3: the stub's replacement answers by the field, validated or not.
    #[test]
    fn the_base_field_decides() {
        let with = weapon(json!({ "size_stacks":
            { "pct_per_stack": 20, "max_stacks": 3, "ticks": 300 } }));
        assert!(has_size_stack_base(&with));
        assert!(!has_size_stack_base(&weapon(json!({}))));
    }
}
