//! Values, kinds and four-valued truth.

use chrono::TimeDelta;
use policy_api::entities::{Truth, Value, ValueKind, ValueKinds};
use serde_json::json;

/// ISO 8601 durations read in seconds; a year counts 365 days.
#[test]
fn durations_read_in_seconds() {
    assert_eq!(Value::parse_duration("P90D"), Ok(TimeDelta::days(90)));
    assert_eq!(Value::parse_duration("PT1H30M"), Ok(TimeDelta::minutes(90)));
    assert_eq!(Value::parse_duration("P1Y"), Ok(TimeDelta::days(365)));
    assert!(Value::parse_duration("P").is_err());
    assert!(Value::parse_duration("PT").is_err());
    assert!(Value::parse_duration("90D").is_err());
    assert!(Value::parse_duration("P1H").is_err());
}

/// A date reads as its first instant; an instant keeps its offset.
#[test]
fn dates_and_instants_read_in_utc() {
    let date = Value::parse(ValueKind::DateTime, &json!("2027-01-01")).unwrap();
    let instant = Value::parse(ValueKind::DateTime, &json!("2027-01-01T01:00:00+01:00")).unwrap();
    assert_eq!(date, instant);
}

/// Values of different kinds have no order.
#[test]
fn kinds_do_not_compare() {
    assert!(Value::Number(1.0)
        .compare(&Value::Text("1".into()))
        .is_none());
    assert!(ValueKinds::ORDERED.contains(ValueKind::Duration));
    assert!(!ValueKinds::ORDERED.contains(ValueKind::Text));
}

/// False wins an AND, true wins an OR, and pending outside its phases is unknown.
#[test]
fn truth_follows_four_valued_logic() {
    assert_eq!(Truth::Unknown.and(Truth::False), Truth::False);
    assert_eq!(Truth::Pending.and(Truth::Unknown), Truth::Unknown);
    assert_eq!(Truth::Unknown.or(Truth::True), Truth::True);
    assert_eq!(Truth::Unknown.or(Truth::Pending), Truth::Pending);
    assert_eq!(Truth::Pending.settle(false), Truth::Unknown);
    assert_eq!(Truth::Pending.settle(true), Truth::Pending);
}
