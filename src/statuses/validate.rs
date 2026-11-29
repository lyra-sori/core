//! The statuses file's bounds (ADR-SVC-1): every refusal an `Issue` with a path and a message
//! that names the bound, never text from the file.

use super::{
    BUILTIN_IDS, Control, MAX_APPLY_COOLDOWN_TICKS, MAX_REACTION_EFFECTS,
    MAX_REACTION_KNOCKBACK_PX, MAX_REACTION_PAIRS, MAX_ROW_STACK_CAP, MAX_ROW_TICKS,
    MAX_SPREAD_COUNT, MAX_STATUS_RADIUS_PX, MAX_STATUS_ROWS, OnDeath, ReactionEffect, ReactionRow,
    SpreadStacks, StatusRow, StatusTarget, StatusesFile,
};
use crate::attack::DamageType;
use crate::limits::{MAX_BUILTIN_SLOTS, MAX_PCT};
use crate::registry;
use crate::validate::{Error, Issue};

fn issue(path: impl Into<String>, message: impl Into<String>) -> Issue {
    Issue {
        path: path.into(),
        message: message.into(),
    }
}

pub(super) fn validate(file: &StatusesFile) -> Result<(), Error> {
    let mut issues = Vec::new();
    rows(file, &mut issues);
    reactions(file, &mut issues);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(Error::Invalid(issues))
    }
}

fn rows(file: &StatusesFile, issues: &mut Vec<Issue>) {
    let n = file.rows.len();
    if !(BUILTIN_IDS.len()..=MAX_STATUS_ROWS).contains(&n) {
        issues.push(issue(
            "$.rows",
            format!("{} to {MAX_STATUS_ROWS} rows", BUILTIN_IDS.len()),
        ));
    }
    for (i, row) in file.rows.iter().enumerate() {
        let at = format!("$.rows[{i}]");
        row_id(file, i, row, &at, issues);
        row_numbers(i, row, &at, issues);
        if i < BUILTIN_IDS.len() {
            built_in_has_no_hooks(row, &at, issues);
        } else {
            hooks(row, &at, issues);
        }
    }
    let mut auras = file
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.aura.is_some());
    for (i, _) in auras.by_ref().skip(1) {
        issues.push(issue(format!("$.rows[{i}].aura"), "at most one aura row"));
    }
    // The mark row is the one with a `detonate` hook: a second is ambiguous.
    let mut detonators = file
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.detonate.is_some());
    for (i, _) in detonators.by_ref().skip(1) {
        issues.push(issue(
            format!("$.rows[{i}].detonate"),
            "at most one detonate row",
        ));
    }
}

fn row_id(file: &StatusesFile, i: usize, row: &StatusRow, at: &str, issues: &mut Vec<Issue>) {
    let id = row.id.as_str();
    if !registry::is_well_formed(id) {
        issues.push(issue(
            format!("{at}.id"),
            "lowercase snake_case, 1 to 32 characters",
        ));
    } else if let Some(want) = BUILTIN_IDS.get(i) {
        if id != *want {
            issues.push(issue(
                format!("{at}.id"),
                format!("row {i} is the built-in {want}"),
            ));
        }
    } else if file.rows[..i].iter().any(|r| r.id == row.id) {
        issues.push(issue(format!("{at}.id"), "ids are unique"));
    }
}

fn row_numbers(i: usize, row: &StatusRow, at: &str, issues: &mut Vec<Issue>) {
    if row.targets.is_empty() {
        issues.push(issue(format!("{at}.targets"), "at least one target"));
    } else if has_repeat(&row.targets) {
        issues.push(issue(format!("{at}.targets"), "targets do not repeat"));
    }
    if !(1..=MAX_ROW_STACK_CAP).contains(&row.stack_cap) {
        issues.push(issue(
            format!("{at}.stack_cap"),
            format!("1 to {MAX_ROW_STACK_CAP}"),
        ));
    } else if BUILTIN_IDS.get(i) == Some(&"stun") && row.stack_cap != 1 {
        issues.push(issue(format!("{at}.stack_cap"), "a stun never stacks: 1"));
    }
    if !(1..=MAX_ROW_TICKS).contains(&row.ticks) {
        issues.push(issue(
            format!("{at}.ticks"),
            format!("1 to {MAX_ROW_TICKS}"),
        ));
    }
}

fn has_repeat(targets: &[StatusTarget]) -> bool {
    targets
        .iter()
        .enumerate()
        .any(|(i, t)| targets[..i].contains(t))
}

/// A built-in's hooks are code, not data (combat.md 6.4).
fn built_in_has_no_hooks(row: &StatusRow, at: &str, issues: &mut Vec<Issue>) {
    for (name, present) in [
        ("on_death", row.on_death.is_some()),
        ("detonate", row.detonate.is_some()),
        ("pulse", row.pulse.is_some()),
        ("vulnerable_pct", row.vulnerable_pct.is_some()),
        ("control", row.control.is_some()),
        ("aura", row.aura.is_some()),
    ] {
        if present {
            issues.push(issue(
                format!("{at}.{name}"),
                "a built-in's hooks are code: absent",
            ));
        }
    }
}

/// `value` is in `min..=max`, else an issue at `path` naming the range.
fn range(path: String, value: u32, min: u32, max: u32, issues: &mut Vec<Issue>) {
    if !(min..=max).contains(&value) {
        issues.push(issue(path, format!("{min} to {max}")));
    }
}

fn hooks(row: &StatusRow, at: &str, issues: &mut Vec<Issue>) {
    if let Some(d) = &row.on_death {
        on_death(d, &format!("{at}.on_death"), issues);
    }
    if let Some(d) = &row.detonate {
        let p = format!("{at}.detonate");
        range(
            format!("{p}.pct_per_stack"),
            d.pct_per_stack,
            1,
            MAX_PCT,
            issues,
        );
        range(format!("{p}.boss_pct"), d.boss_pct, 1, MAX_PCT, issues);
        if let Some(r) = d.radius {
            range(format!("{p}.radius"), r, 0, MAX_STATUS_RADIUS_PX, issues);
        }
    }
    if let Some(p) = &row.pulse {
        let at = format!("{at}.pulse");
        range(
            format!("{at}.every_ticks"),
            p.every_ticks,
            1,
            MAX_ROW_TICKS,
            issues,
        );
        range(format!("{at}.damage_pct"), p.damage_pct, 1, MAX_PCT, issues);
        if p.targets.is_empty() {
            issues.push(issue(format!("{at}.targets"), "at least one target"));
        } else if !p.targets.iter().all(|t| row.targets.contains(t)) {
            issues.push(issue(
                format!("{at}.targets"),
                "a subset of the row's targets",
            ));
        }
    }
    if let Some(pct) = row.vulnerable_pct {
        range(format!("{at}.vulnerable_pct"), pct, 1, MAX_PCT, issues);
    }
    if let Some(Control::Sleep { .. }) = row.control
        && row.targets != [StatusTarget::Regular]
    {
        issues.push(issue(
            format!("{at}.control"),
            "sleep needs targets of regular alone",
        ));
    }
    if let Some(a) = &row.aura {
        aura(a, &format!("{at}.aura"), issues);
    }
}

fn on_death(d: &OnDeath, at: &str, issues: &mut Vec<Issue>) {
    if d.burst.is_none() && d.spread.is_none() {
        issues.push(issue(at, "at least one of burst or spread"));
    }
    if let Some(b) = &d.burst {
        range(
            format!("{at}.burst.radius"),
            b.radius,
            1,
            MAX_STATUS_RADIUS_PX,
            issues,
        );
        range(
            format!("{at}.burst.damage_pct"),
            b.damage_pct,
            1,
            MAX_PCT,
            issues,
        );
    }
    if let Some(s) = &d.spread {
        range(
            format!("{at}.spread.count"),
            u32::from(s.count),
            1,
            u32::from(MAX_SPREAD_COUNT),
            issues,
        );
        range(
            format!("{at}.spread.radius"),
            s.radius,
            1,
            MAX_STATUS_RADIUS_PX,
            issues,
        );
        if let SpreadStacks::Count(n) = s.stacks {
            range(
                format!("{at}.spread.stacks"),
                u32::from(n),
                1,
                u32::from(MAX_ROW_STACK_CAP),
                issues,
            );
        }
    }
}

fn aura(a: &super::AuraRow, at: &str, issues: &mut Vec<Issue>) {
    if a.elements.is_empty() {
        issues.push(issue(format!("{at}.elements"), "at least one element"));
    } else if a.elements.iter().any(|e| e.is_physical()) {
        issues.push(issue(
            format!("{at}.elements"),
            "elements only, not attack types",
        ));
    } else if a
        .elements
        .iter()
        .enumerate()
        .any(|(i, e)| a.elements[..i].contains(e))
    {
        issues.push(issue(format!("{at}.elements"), "elements do not repeat"));
    }
    let c = &a.apply_cooldowns;
    for (name, v) in [
        ("normals", c.normals),
        ("smashes", c.smashes),
        ("area", c.area),
    ] {
        range(
            format!("{at}.apply_cooldowns.{name}"),
            u32::from(v),
            1,
            u32::from(MAX_APPLY_COOLDOWN_TICKS),
            issues,
        );
    }
}

fn reactions(file: &StatusesFile, issues: &mut Vec<Issue>) {
    let ordered: usize = file
        .reactions
        .iter()
        .map(|r| if r.either_order { 2 } else { 1 })
        .sum();
    if file.reactions.len() > MAX_REACTION_PAIRS || ordered > MAX_REACTION_PAIRS {
        issues.push(issue(
            "$.reactions",
            format!("at most {MAX_REACTION_PAIRS} ordered pairs"),
        ));
    }
    let mut seen: Vec<(DamageType, DamageType)> = Vec::new();
    for (i, r) in file.reactions.iter().enumerate() {
        let at = format!("$.reactions[{i}]");
        reaction_id(file, i, r, &at, issues);
        let element_ok = |e: DamageType, name: &str, issues: &mut Vec<Issue>| {
            let ok = !e.is_physical();
            if !ok {
                issues.push(issue(
                    format!("{at}.{name}"),
                    "an element, not an attack type",
                ));
            }
            ok
        };
        let held_ok = element_ok(r.held, "held", issues);
        let hit_ok = element_ok(r.hit, "hit", issues);
        if held_ok && hit_ok {
            if r.held == r.hit {
                issues.push(issue(&at, "held and hit are two different elements"));
            } else {
                let mut pairs = vec![(r.held, r.hit)];
                if r.either_order {
                    pairs.push((r.hit, r.held));
                }
                if pairs.iter().any(|p| seen.contains(p)) {
                    issues.push(issue(&at, "an ordered pair has one reaction"));
                }
                seen.extend(pairs);
            }
        }
        effects(file, r, &at, issues);
    }
}

fn reaction_id(file: &StatusesFile, i: usize, r: &ReactionRow, at: &str, issues: &mut Vec<Issue>) {
    if !registry::is_well_formed(r.id.as_str()) {
        issues.push(issue(
            format!("{at}.id"),
            "lowercase snake_case, 1 to 32 characters",
        ));
    } else if file.reactions[..i].iter().any(|o| o.id == r.id) {
        issues.push(issue(format!("{at}.id"), "ids are unique"));
    }
}

fn effects(file: &StatusesFile, r: &ReactionRow, at: &str, issues: &mut Vec<Issue>) {
    if r.effects.len() > MAX_REACTION_EFFECTS {
        issues.push(issue(
            format!("{at}.effects"),
            format!("at most {MAX_REACTION_EFFECTS} effects"),
        ));
    } else if r.effects.is_empty() && !r.keeps_held {
        issues.push(issue(
            format!("{at}.effects"),
            "no effect only with keeps_held",
        ));
    }
    for (j, e) in r.effects.iter().enumerate() {
        let p = format!("{at}.effects[{j}]");
        match e {
            ReactionEffect::Burst { radius, damage_pct } => {
                range(
                    format!("{p}.radius"),
                    *radius,
                    0,
                    MAX_STATUS_RADIUS_PX,
                    issues,
                );
                range(format!("{p}.damage_pct"), *damage_pct, 1, MAX_PCT, issues);
            }
            ReactionEffect::Status {
                which,
                ticks,
                value_pct,
            } => {
                let w = which.as_str();
                let builtin = matches!(w, "stun" | "slow" | "vulnerable");
                // A content row sits after the eight built-ins; a built-in's id other than the
                // three named is no row a reaction may put on a foe.
                let content = file
                    .rows
                    .iter()
                    .skip(MAX_BUILTIN_SLOTS)
                    .any(|row| row.id == *which && row.aura.is_none());
                if !builtin && !content {
                    issues.push(issue(
                        format!("{p}.which"),
                        "stun, slow, vulnerable or a content row other than the aura row",
                    ));
                }
                range(format!("{p}.ticks"), *ticks, 1, MAX_ROW_TICKS, issues);
                match (w, value_pct) {
                    ("slow" | "vulnerable", None) => issues.push(issue(
                        format!("{p}.value_pct"),
                        format!("needs value_pct, 1 to {MAX_PCT}"),
                    )),
                    ("stun", Some(_)) => {
                        issues.push(issue(format!("{p}.value_pct"), "a stun has no value_pct"))
                    }
                    _ => {}
                }
                if let Some(v) = value_pct {
                    range(format!("{p}.value_pct"), *v, 1, MAX_PCT, issues);
                }
            }
            ReactionEffect::Knockback { distance } => {
                range(
                    format!("{p}.distance"),
                    *distance,
                    1,
                    MAX_REACTION_KNOCKBACK_PX,
                    issues,
                );
            }
        }
    }
}
