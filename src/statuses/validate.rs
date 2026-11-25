//! The statuses file's bounds (ADR-SVC-1): every refusal an `Issue` with a path and a message
//! that names the bound, never text from the file.

use super::{
    BUILTIN_IDS, MAX_ROW_STACK_CAP, MAX_ROW_TICKS, MAX_STATUS_ROWS, StatusRow, StatusTarget,
    StatusesFile,
};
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
        }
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
    } else if i == 6 && row.stack_cap != 1 {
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
