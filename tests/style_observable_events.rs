//! The wire forms of the three observable events (`EvadeRefunded`, `SizeStacksGained`,
//! `RuneFireSpent`) and the snake_case names of `SizeStackSource`.

use stella_rain_core::event::{DomainEvent, SizeStackSource};

fn round_trips(text: &str, event: &DomainEvent) {
    let parsed: DomainEvent = serde_json::from_str(text).expect("parses");
    assert_eq!(&parsed, event);
    assert_eq!(serde_json::to_string(event).expect("writes"), text);
}

#[test]
fn the_three_events_keep_their_wire_forms() {
    let first = stella_rain_core::id::PlayerIdx::First;
    round_trips(
        r#"{"type":"EvadeRefunded","data":{"player":"first","ready":3}}"#,
        &DomainEvent::EvadeRefunded {
            player: first,
            ready: 3,
        },
    );
    round_trips(
        r#"{"type":"SizeStacksGained","data":{"player":"first","source":"counter","stacks":3,"ticks":300}}"#,
        &DomainEvent::SizeStacksGained {
            player: first,
            source: SizeStackSource::Counter,
            stacks: 3,
            ticks: 300,
        },
    );
    round_trips(
        r#"{"type":"RuneFireSpent","data":{"player":"first","fired":2}}"#,
        &DomainEvent::RuneFireSpent {
            player: first,
            fired: 2,
        },
    );
}

#[test]
fn the_source_is_snake_case() {
    for (source, name) in [
        (SizeStackSource::Hit, "\"hit\""),
        (SizeStackSource::Repeat, "\"repeat\""),
        (SizeStackSource::Counter, "\"counter\""),
    ] {
        assert_eq!(serde_json::to_string(&source).unwrap(), name);
        assert_eq!(
            serde_json::from_str::<SizeStackSource>(name).unwrap(),
            source
        );
    }
}

#[test]
fn a_missing_or_unknown_field_is_refused() {
    let missing = r#"{"type":"RuneFireSpent","data":{"player":"first"}}"#;
    assert!(serde_json::from_str::<DomainEvent>(missing).is_err());
    let unknown = r#"{"type":"RuneFireSpent","data":{"player":"first","fired":1,"extra":0}}"#;
    assert!(serde_json::from_str::<DomainEvent>(unknown).is_err());
}
