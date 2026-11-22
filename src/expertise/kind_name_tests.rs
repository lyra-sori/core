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
