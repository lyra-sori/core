//! The kind list: `StyleKindName::ALL` stays complete and in order, and the spirit's once-per-level
//! slots cover every spirit effect.

use super::StyleKindName;

/// M2: `ALL` equals, in order, the `type` tags of the schema's kinds.
#[test]
fn the_list_of_kinds_is_the_schemas() {
    let schema = serde_json::to_value(schemars::schema_for!(super::StyleKind)).unwrap();
    let tags: Vec<&str> = schema["oneOf"]
        .as_array()
        .expect("a tagged enum is a oneOf")
        .iter()
        .map(|k| {
            k["properties"]["type"]["const"]
                .as_str()
                .expect("a type tag")
        })
        .collect();
    let all: Vec<&str> = StyleKindName::ALL.iter().map(|n| n.tag()).collect();
    assert_eq!(all, tags);
}

/// The tags of a tagged enum's schema, in order.
fn tags_of<T: schemars::JsonSchema>() -> Vec<String> {
    let schema = serde_json::to_value(schemars::schema_for!(T)).unwrap();
    schema["oneOf"]
        .as_array()
        .expect("a tagged enum is a oneOf")
        .iter()
        .map(|k| {
            k["properties"]["type"]["const"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

/// The once-per-level array of `check_spirit` has a slot for every effect variant.
#[test]
fn the_spirit_slots_cover_every_effect() {
    assert_eq!(
        tags_of::<super::SpiritEffect>().len(),
        super::kind_checks::SPIRIT_EFFECT_KINDS
    );
}

/// The once-per-level array of `check_giant_trigger` has a slot for every effect variant.
#[test]
fn the_trigger_slots_cover_every_effect() {
    assert_eq!(
        tags_of::<super::TriggerEffect>().len(),
        super::kind_checks::TRIGGER_EFFECT_KINDS
    );
}

/// The once-per-level array of `check_counter_bonus` has a slot for every effect variant.
#[test]
fn the_counter_slots_cover_every_effect() {
    assert_eq!(
        tags_of::<super::CounterEffect>().len(),
        super::kind_checks::COUNTER_EFFECT_KINDS
    );
}

/// 25 kinds, the newest `status_tune` last (24 before it; the order is the declaration's).
#[test]
fn there_are_twenty_five_kinds_and_the_newest_is_status_tune() {
    assert_eq!(StyleKindName::ALL.len(), 25);
    assert_eq!(
        StyleKindName::ALL.last().map(|n| n.tag()),
        Some("status_tune")
    );
    assert_eq!(
        StyleKindName::ALL[StyleKindName::ALL.len() - 2].tag(),
        "status_apply"
    );
    assert_eq!(
        StyleKindName::ALL[StyleKindName::ALL.len() - 3].tag(),
        "repeat_poise"
    );
}
