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

/// The values of a plain string enum (no tag): the `const` of each `oneOf` entry.
fn values_of<T: schemars::JsonSchema>() -> Vec<String> {
    let schema = serde_json::to_value(schemars::schema_for!(T)).unwrap();
    schema["oneOf"]
        .as_array()
        .expect("a string enum is a oneOf")
        .iter()
        .map(|k| k["const"].as_str().unwrap().to_string())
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

/// The once-per-level array of `check_combo_tempo` has a slot for every effect variant.
#[test]
fn the_tempo_slots_cover_every_effect() {
    assert_eq!(
        tags_of::<super::TempoEffect>().len(),
        super::kind_checks::TEMPO_EFFECT_KINDS
    );
}

/// The once-per-level arrays of `check_beat` and `check_accent` have a slot for every effect.
#[test]
fn the_beat_and_accent_slots_cover_every_effect() {
    assert_eq!(
        tags_of::<super::BeatEffect>().len(),
        super::kind_checks::BEAT_EFFECT_KINDS
    );
    assert_eq!(
        tags_of::<super::AccentEffect>().len(),
        super::kind_checks::ACCENT_EFFECT_KINDS
    );
}

/// The once-per-level array of `check_mark_cap` has a slot for every effect variant.
#[test]
fn the_mark_slots_cover_every_effect() {
    assert_eq!(
        tags_of::<super::MarkEffect>().len(),
        super::kind_checks::MARK_EFFECT_KINDS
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

/// The once-per-level array of `check_segment_burst` has a slot for every effect variant.
#[test]
fn the_segment_slots_cover_every_effect() {
    assert_eq!(
        tags_of::<super::SegmentEffect>().len(),
        super::kind_checks::SEGMENT_EFFECT_KINDS
    );
}

/// The once-per-level arrays of `check_drag` have a slot for every form and effect variant.
#[test]
fn the_drag_slots_cover_every_form_and_effect() {
    assert_eq!(
        values_of::<super::DragForm>().len(),
        super::kind_checks::DRAG_FORM_KINDS
    );
    assert_eq!(
        tags_of::<super::DragEffect>().len(),
        super::kind_checks::DRAG_EFFECT_KINDS
    );
}

/// 41 kinds, the newest two the Staff's Starfall kinds (the order is the declaration's).
#[test]
fn there_are_forty_one_kinds_and_the_newest_are_the_reactions_and_the_starfall_kinds() {
    assert_eq!(StyleKindName::ALL.len(), 41);
    let tail: Vec<&str> = StyleKindName::ALL[25..].iter().map(|n| n.tag()).collect();
    assert_eq!(
        tail,
        [
            "beat",
            "accent",
            "stored_finisher",
            "mark_cap",
            "mark_spread",
            "segment_burst",
            "ride",
            "drag",
            "element_of",
            "reaction_force",
            "reaction_pct",
            "aura_cooldown_pct",
            "reaction_stagger_pct",
            "reaction_poise",
            "crescendo",
            "smash_linger"
        ]
    );
    assert_eq!(StyleKindName::ALL[24].tag(), "status_tune");
    assert_eq!(StyleKindName::ALL[22].tag(), "repeat_poise");
}
