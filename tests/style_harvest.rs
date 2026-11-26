//! The harvest soul's one rules key, `harvest_heal_pct` (`sim_version` 2): the percent of the
//! killer's maximum hit points one soul heals. Its bounds, its version gate and its clamp.

use crate::common;
use serde_json::{Value, json};
use stella_rain_core::rules::Rules;
use stella_rain_core::version::Versions;

/// The dormant bundled rules with the key set.
fn with(value: i64) -> Vec<u8> {
    let mut v = common::dormant_rules_value();
    v["harvest_heal_pct"] = json!(value);
    v.to_string().into_bytes()
}

fn paths(r: Result<Rules, stella_rain_core::validate::Error>) -> Vec<String> {
    match r {
        Ok(_) => Vec::new(),
        Err(stella_rain_core::validate::Error::Invalid(issues)) => {
            issues.into_iter().map(|i| i.path).collect()
        }
        Err(e) => panic!("unexpected error {e:?}"),
    }
}

#[test]
fn harvest_heal_pct_loads_at_its_bounds_and_is_refused_past_them() {
    for stored in [1, 100] {
        let rules = Rules::parse(&with(stored), Versions::CURRENT)
            .unwrap_or_else(|e| panic!("{stored} refused: {e:?}"));
        assert_eq!(i64::from(rules.harvest_heal_pct()), stored);
    }
    for stored in [0, 101] {
        assert_eq!(
            paths(Rules::parse(&with(stored), Versions::CURRENT)),
            ["$.harvest_heal_pct"],
            "{stored}"
        );
    }
}

#[test]
fn harvest_heal_pct_needs_sim_version_2() {
    let v1 = Versions {
        sim_version: 1,
        ..Versions::CURRENT
    };
    let got = paths(Rules::parse(&with(5), v1));
    assert!(got.contains(&"$.harvest_heal_pct".to_string()), "{got:?}");
    let err = Rules::parse(&with(5), v1).expect_err("refused at 1");
    assert!(
        format!("{err:?}").contains("needs sim_version 2"),
        "{err:?}"
    );
}

#[test]
fn an_absent_harvest_heal_pct_heals_nothing() {
    let rules = Rules::parse(
        common::dormant_rules_value().to_string().as_bytes(),
        Versions::CURRENT,
    )
    .expect("the dormant rules load");
    assert_eq!(rules.harvest_heal_pct(), 0);
}

#[test]
fn the_bundled_rules_name_no_harvest_heal_pct() {
    let v: Value = serde_json::from_slice(common::bundled_file("rules")).unwrap();
    assert!(v.get("harvest_heal_pct").is_none());
    assert_eq!(Rules::bundled().harvest_heal_pct(), 0);
}
