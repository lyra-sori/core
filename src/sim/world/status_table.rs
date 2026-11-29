//! The content rows of the statuses table, compiled once for the run (ADR-SIM-9 point 3): what the
//! engine reads when a row is applied, aged, raised by a tune or pulsed. The eight built-ins sit
//! below `MAX_BUILTIN_SLOTS` and are not here; the bundled pack names no content row, so its table
//! is empty.

use crate::attack::DamageType;
use crate::id::ContentId;
use crate::limits::MAX_BUILTIN_SLOTS;
use crate::statuses::{Control, SpreadStacks, StatusRow, StatusTarget};

/// Bit of a target kind in `ContentRow::targets` and `PulseRow::targets`.
pub(crate) const REGULAR: u8 = 1;
pub(crate) const ELITE: u8 = 2;
pub(crate) const BOSS: u8 = 4;

fn bit(t: StatusTarget) -> u8 {
    match t {
        StatusTarget::Regular => REGULAR,
        StatusTarget::Elite => ELITE,
        StatusTarget::Boss => BOSS,
    }
}

fn mask(list: &[StatusTarget]) -> u8 {
    list.iter().fold(0, |m, t| m | bit(*t))
}

/// A row's pulse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PulseRow {
    pub every_ticks: u32,
    pub damage_pct: u32,
    pub targets: u8,
}

/// A row's death burst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeathBurstRow {
    pub radius_px: u32,
    pub damage_pct: u32,
    pub damage_type: Option<DamageType>,
}

/// A row's death spread; `stacks` is `None` for `carry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeathSpreadRow {
    pub count: u8,
    pub radius_px: u32,
    pub stacks: Option<u8>,
}

/// A row's `on_death` hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OnDeathRow {
    pub burst: Option<DeathBurstRow>,
    pub spread: Option<DeathSpreadRow>,
}

/// A row's detonation hook: what a smash hit does to the stacks the row holds. The hook's `radius`
/// is not read (the pack check refuses a nonzero one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DetonateRow {
    pub pct_per_stack: u32,
    pub boss_pct: u32,
}

/// One content row, as the engine reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ContentRow {
    pub id: ContentId,
    pub targets: u8,
    pub stack_cap: u8,
    pub ticks: u32,
    pub vulnerable_pct: Option<u32>,
    pub pulse: Option<PulseRow>,
    pub on_death: Option<OnDeathRow>,
    pub control: Option<Control>,
    pub detonate: Option<DetonateRow>,
}

/// The aura row, as the engine reads it: one per table at most (the pack check holds that).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AuraRt {
    /// The row's table index.
    pub row: u8,
    /// Bit `DamageType::index()` is set for each element the row lists.
    pub mask: u16,
    /// The application cooldowns in ticks (the row's `u16`s held to 255).
    pub normals: u8,
    pub smashes: u8,
    pub area: u8,
    /// The duration of an application.
    pub ticks: u32,
    /// The foes that carry one (`REGULAR`, `ELITE`, `BOSS`).
    pub targets: u8,
}

impl AuraRt {
    /// Whether the row lists `element`.
    pub(crate) fn lays(&self, element: DamageType) -> bool {
        self.mask >> element.index() & 1 == 1
    }
}

/// The content rows in table order: the row at table index `MAX_BUILTIN_SLOTS + i` is `rows[i]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StatusTable {
    rows: Vec<ContentRow>,
    /// Some row's `control` is `sleep`.
    sleep: bool,
    /// The table index of the first sleep row (the lull a stored release's counter puts on).
    sleep_row: Option<u8>,
    /// The table index of the mark row (the first row with a `detonate` hook).
    mark: Option<u8>,
    /// The aura row.
    aura: Option<AuraRt>,
}

impl StatusTable {
    /// The content rows of `table` (every row after the built-ins).
    pub(crate) fn of(table: &[StatusRow]) -> StatusTable {
        let rows: Vec<ContentRow> = table
            .iter()
            .skip(MAX_BUILTIN_SLOTS)
            .map(|r| ContentRow {
                id: r.id.clone(),
                targets: mask(&r.targets),
                stack_cap: r.stack_cap,
                ticks: r.ticks,
                vulnerable_pct: r.vulnerable_pct,
                pulse: r.pulse.as_ref().map(|p| PulseRow {
                    every_ticks: p.every_ticks,
                    damage_pct: p.damage_pct,
                    targets: mask(&p.targets),
                }),
                control: r.control,
                detonate: r.detonate.as_ref().map(|d| DetonateRow {
                    pct_per_stack: d.pct_per_stack,
                    boss_pct: d.boss_pct,
                }),
                on_death: r.on_death.as_ref().map(|d| OnDeathRow {
                    burst: d.burst.as_ref().map(|b| DeathBurstRow {
                        radius_px: b.radius,
                        damage_pct: b.damage_pct,
                        damage_type: b.damage_type,
                    }),
                    spread: d.spread.as_ref().map(|sp| DeathSpreadRow {
                        count: sp.count,
                        radius_px: sp.radius,
                        stacks: match sp.stacks {
                            SpreadStacks::Count(n) => Some(n),
                            SpreadStacks::Carry(_) => None,
                        },
                    }),
                }),
            })
            .collect();
        let sleep = rows.iter().any(|r| r.control.is_some());
        let sleep_row = rows
            .iter()
            .position(|r| r.control.is_some())
            .and_then(|at| u8::try_from(MAX_BUILTIN_SLOTS + at).ok());
        let mark = rows
            .iter()
            .position(|r| r.detonate.is_some())
            .and_then(|at| u8::try_from(MAX_BUILTIN_SLOTS + at).ok());
        let aura = table
            .iter()
            .enumerate()
            .skip(MAX_BUILTIN_SLOTS)
            .find_map(|(at, r)| Some((at, r, r.aura.as_ref()?)))
            .and_then(|(at, r, a)| {
                let cap = |v: u16| u8::try_from(v).unwrap_or(u8::MAX);
                Some(AuraRt {
                    row: u8::try_from(at).ok()?,
                    mask: a.elements.iter().fold(0, |m, e| m | 1 << e.index()),
                    normals: cap(a.apply_cooldowns.normals),
                    smashes: cap(a.apply_cooldowns.smashes),
                    area: cap(a.apply_cooldowns.area),
                    ticks: r.ticks,
                    targets: mask(&r.targets),
                })
            });
        StatusTable {
            rows,
            sleep,
            sleep_row,
            mark,
            aura,
        }
    }

    /// Whether any content row puts its holder to sleep: one bool test before any sleep rule runs.
    pub(crate) fn has_sleep(&self) -> bool {
        self.sleep
    }

    /// The aura row; none for a table that names none.
    pub(crate) fn aura(&self) -> Option<&AuraRt> {
        self.aura.as_ref()
    }

    /// Whether the table names an aura row: one bool test before any aura rule runs.
    pub(crate) fn has_aura(&self) -> bool {
        self.aura.is_some()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The content row at table index `row`; none for a built-in or one past the table.
    pub(crate) fn get(&self, row: u8) -> Option<&ContentRow> {
        self.rows
            .get(usize::from(row).checked_sub(MAX_BUILTIN_SLOTS)?)
    }

    /// The table index of the first content row whose `control` is some: the lull row.
    pub(crate) fn sleep_row(&self) -> Option<u8> {
        self.sleep_row
    }

    /// The table index of the mark row: the first content row with a `detonate` hook.
    pub(crate) fn mark_row(&self) -> Option<u8> {
        self.mark
    }

    /// The table index of the content row named `id`; none for a built-in or an unknown one.
    pub(crate) fn row_of(&self, id: &ContentId) -> Option<u8> {
        let at = self.rows.iter().position(|r| &r.id == id)?;
        u8::try_from(MAX_BUILTIN_SLOTS + at).ok()
    }
}

/// A table of the eight built-in places and one `lull` row (a sleep that a hit wakes), at table
/// index 8, for tests that build a `World` by hand.
#[cfg(test)]
pub(crate) fn lull_table_for_tests() -> StatusTable {
    let row = |id: String, control: bool| {
        let mut v = serde_json::json!({
            "id": id, "targets": ["regular"], "stack_cap": 1, "ticks": 180
        });
        if control {
            v["control"] = serde_json::json!({ "type": "sleep", "breaks_on_hit": true });
        }
        serde_json::from_value::<StatusRow>(v).expect("a status row")
    };
    let mut rows: Vec<StatusRow> = (0..MAX_BUILTIN_SLOTS)
        .map(|i| row(format!("built_in_{i}"), false))
        .collect();
    rows.push(row("lull".into(), true));
    StatusTable::of(&rows)
}

/// The content slot of a fresh `lull` (table index 8).
#[cfg(test)]
pub(crate) fn lull_slot_for_tests(source: crate::id::EntityId) -> crate::sim::state::ContentStatus {
    crate::sim::state::ContentStatus {
        row: 8,
        stacks: 1,
        variant: 0,
        source,
        ticks_left: 180,
        total: 180,
        value_pct: 0,
        next_pulse: 0,
        power: 1,
    }
}
