//! The status row engine on the enemy side (ADR-SIM-5 points 2 and 9, ADR-SIM-9 points 3 and 5):
//! a content row applied by a hit, aged, tuned by the applier's style and read by the damage and
//! the pulse. The tests are a child of `down_tests` and play on its rig; every number is a test
//! value, not content.

use super::*;
use crate::sim::state::ContentStatus;

/// First content row of the table (after the eight built-ins).
const FIRST: u8 = 8;

fn row(id: &str, cap: u8, ticks: u32, targets: &[&str]) -> Value {
    json!({ "id": id, "targets": targets, "stack_cap": cap, "ticks": ticks })
}

/// The test table: `mark`, `lull`, `infection`, then `r1` to `r5`.
fn table() -> Vec<Value> {
    let mut rows = vec![
        row("mark", 3, 300, &["regular", "elite", "boss"]),
        row("lull", 1, 180, &["regular"]),
        {
            let mut r = row("infection", 5, 600, &["regular", "elite", "boss"]);
            r["vulnerable_pct"] = json!(20);
            r["pulse"] = json!({ "every_ticks": 60, "damage_pct": 30,
                "targets": ["regular", "elite", "boss"] });
            r
        },
    ];
    for i in 1..=5 {
        rows.push(row(&format!("r{i}"), 1, 100, &["regular", "elite", "boss"]));
    }
    rows
}

fn setup(own: Vec<Value>) -> Setup {
    Setup::new(own).status_rows(table())
}

/// The content slots of `who`.
fn content_of(r: &mut Rig, who: crate::sim::entity::Who) -> Vec<ContentStatus> {
    use crate::sim::entity::Who;
    let s = st(&mut r.e);
    let store = match who {
        Who::Enemy(i) => &s.enemies[i].statuses,
        Who::Boss => &s.boss.as_ref().expect("a boss").statuses,
        Who::BossPart(i) => &s.boss.as_ref().expect("a boss").parts[i].statuses,
        Who::Player(_) | Who::Companion(_) => panic!("no content slots there"),
    };
    store.content.iter().copied().collect()
}

#[test]
fn a_pack_naming_content_rows_loads_and_the_world_sees_none_without_them() {
    let r = rig(&setup(vec![]), 1);
    let Run::V2 { .. } = r.e.run() else {
        panic!("the live rules");
    };
    assert_eq!(FIRST as usize, crate::limits::MAX_BUILTIN_SLOTS);
}
