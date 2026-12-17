/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

//! The closed set of value kinds, the values a left operand measures and a right operand states,
//! and how a right operand is read for a kind.

use std::cmp::Ordering;
use std::fmt::{self, Display, Formatter};

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// What a left operand measures; an operator says which kinds it accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValueKind {
    Number,
    DateTime,
    Duration,
    Text,
    Bool,
    Concept,
}

impl ValueKind {
    const ALL: [ValueKind; 6] = [
        Self::Number,
        Self::DateTime,
        Self::Duration,
        Self::Text,
        Self::Bool,
        Self::Concept,
    ];

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// A set of kinds, as an operator's `accepts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueKinds(u8);

impl ValueKinds {
    pub const EMPTY: Self = Self(0);
    pub const NUMBER: Self = Self(ValueKind::Number.bit());
    pub const DATE_TIME: Self = Self(ValueKind::DateTime.bit());
    pub const DURATION: Self = Self(ValueKind::Duration.bit());
    pub const TEXT: Self = Self(ValueKind::Text.bit());
    pub const BOOL: Self = Self(ValueKind::Bool.bit());
    pub const CONCEPT: Self = Self(ValueKind::Concept.bit());
    /// What has an order: numbers, instants and durations.
    pub const ORDERED: Self = Self(Self::NUMBER.0 | Self::DATE_TIME.0 | Self::DURATION.0);
    /// What a list can be made of, for `isAnyOf` and `isNoneOf`.
    pub const LISTABLE: Self = Self(Self::NUMBER.0 | Self::TEXT.0 | Self::CONCEPT.0);
    pub const ANY: Self = Self(0b11_1111);

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn contains(self, kind: ValueKind) -> bool {
        self.0 & kind.bit() != 0
    }

    pub fn kinds(self) -> Vec<ValueKind> {
        ValueKind::ALL
            .into_iter()
            .filter(|k| self.contains(*k))
            .collect()
    }
}

/// An IRI that names a concept, such as a purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Concept(pub String);

/// A value of one of the kinds, or a list of them as the right operand of `isAnyOf`.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    DateTime(DateTime<Utc>),
    Duration(TimeDelta),
    Text(String),
    Bool(bool),
    Concept(String),
    List(Vec<Value>),
}

impl Value {
    /// The kind of a single value; a list has the kind of its items.
    pub fn kind(&self) -> Option<ValueKind> {
        match self {
            Self::Number(_) => Some(ValueKind::Number),
            Self::DateTime(_) => Some(ValueKind::DateTime),
            Self::Duration(_) => Some(ValueKind::Duration),
            Self::Text(_) => Some(ValueKind::Text),
            Self::Bool(_) => Some(ValueKind::Bool),
            Self::Concept(_) => Some(ValueKind::Concept),
            Self::List(items) => items.first().and_then(Value::kind),
        }
    }

    /// Order between two values of the same kind; `None` across kinds or for unordered kinds.
    pub fn compare(&self, other: &Value) -> Option<Ordering> {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.partial_cmp(b),
            (Self::DateTime(a), Self::DateTime(b)) => Some(a.cmp(b)),
            (Self::Duration(a), Self::Duration(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }

    /// Reads a literal of the right operand as `kind`.
    pub fn parse(kind: ValueKind, literal: &serde_json::Value) -> Result<Value, String> {
        let text = || {
            literal
                .as_str()
                .ok_or_else(|| format!("{literal} is not text"))
        };
        match kind {
            ValueKind::Number => literal
                .as_f64()
                .or_else(|| literal.as_str().and_then(|s| s.parse().ok()))
                .map(Value::Number)
                .ok_or_else(|| format!("{literal} is not a number")),
            ValueKind::DateTime => Self::parse_date_time(text()?).map(Value::DateTime),
            ValueKind::Duration => Self::parse_duration(text()?).map(Value::Duration),
            ValueKind::Text => text().map(|s| Value::Text(s.to_string())),
            ValueKind::Bool => literal
                .as_bool()
                .or_else(|| literal.as_str().and_then(|s| s.parse().ok()))
                .map(Value::Bool)
                .ok_or_else(|| format!("{literal} is not a boolean")),
            ValueKind::Concept => text().map(|s| Value::Concept(s.to_string())),
        }
    }

    /// An RFC 3339 instant, or a date read as its first instant in UTC.
    pub fn parse_date_time(raw: &str) -> Result<DateTime<Utc>, String> {
        if let Ok(at) = DateTime::parse_from_rfc3339(raw) {
            return Ok(at.with_timezone(&Utc));
        }
        NaiveDate::parse_from_str(raw, "%Y-%m-%d")
            .ok()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|d| d.and_utc())
            .ok_or_else(|| format!("{raw} is not a date or an instant"))
    }

    /// An ISO 8601 duration such as `P90D` or `PT12H`; a year counts 365 days and a month 30.
    pub fn parse_duration(raw: &str) -> Result<TimeDelta, String> {
        let bad = || format!("{raw} is not an ISO 8601 duration");
        let body = raw.strip_prefix('P').ok_or_else(bad)?;
        let (date, time) = body.split_once('T').unwrap_or((body, ""));
        if body.is_empty() || raw.ends_with('T') {
            return Err(bad());
        }
        let mut seconds: i64 = 0;
        for (part, units) in [(date, "YMWD"), (time, "HMS")] {
            let mut number = String::new();
            for c in part.chars() {
                if c.is_ascii_digit() {
                    number.push(c);
                    continue;
                }
                let n: i64 = number.parse().map_err(|_| bad())?;
                number.clear();
                let unit = match (units, c) {
                    ("YMWD", 'Y') => 365 * 86_400,
                    ("YMWD", 'M') => 30 * 86_400,
                    ("YMWD", 'W') => 7 * 86_400,
                    ("YMWD", 'D') => 86_400,
                    ("HMS", 'H') => 3_600,
                    ("HMS", 'M') => 60,
                    ("HMS", 'S') => 1,
                    _ => return Err(bad()),
                };
                seconds = seconds
                    .checked_add(n.checked_mul(unit).ok_or_else(bad)?)
                    .ok_or_else(bad)?;
            }
            if !number.is_empty() {
                return Err(bad());
            }
        }
        Ok(TimeDelta::seconds(seconds))
    }
}

impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::DateTime(at) => write!(f, "{}", at.to_rfc3339()),
            Self::Duration(d) => write!(f, "PT{}S", d.num_seconds()),
            Self::Text(s) | Self::Concept(s) => f.write_str(s),
            Self::Bool(b) => write!(f, "{b}"),
            Self::List(items) => {
                let items: Vec<String> = items.iter().map(Value::to_string).collect();
                write!(f, "[{}]", items.join(", "))
            }
        }
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Number(n) => serializer.serialize_f64(*n),
            Self::Bool(b) => serializer.serialize_bool(*b),
            Self::List(items) => items.serialize(serializer),
            other => serializer.serialize_str(&other.to_string()),
        }
    }
}

/// Lossless tagged JSON representation of [`Value`] for persisted compiled plans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum TypedValue {
    Number(f64),
    DateTime(DateTime<Utc>),
    DurationNanos(i64),
    DurationSeconds(i64),
    Text(String),
    Bool(bool),
    Concept(String),
    List(Vec<TypedValue>),
}

impl TypedValue {
    pub fn from_value(value: &Value) -> Self {
        match value {
            Value::Number(n) => Self::Number(*n),
            Value::DateTime(at) => Self::DateTime(*at),
            Value::Duration(d) => match d.num_nanoseconds() {
                Some(ns) => Self::DurationNanos(ns),
                None => Self::DurationSeconds(d.num_seconds()),
            },
            Value::Text(s) => Self::Text(s.clone()),
            Value::Bool(b) => Self::Bool(*b),
            Value::Concept(c) => Self::Concept(c.clone()),
            Value::List(items) => Self::List(items.iter().map(Self::from_value).collect()),
        }
    }

    pub fn into_value(self) -> Value {
        match self {
            Self::Number(n) => Value::Number(n),
            Self::DateTime(at) => Value::DateTime(at),
            Self::DurationNanos(ns) => Value::Duration(TimeDelta::nanoseconds(ns)),
            Self::DurationSeconds(s) => Value::Duration(TimeDelta::seconds(s)),
            Self::Text(s) => Value::Text(s),
            Self::Bool(b) => Value::Bool(b),
            Self::Concept(c) => Value::Concept(c),
            Self::List(items) => Value::List(items.into_iter().map(Self::into_value).collect()),
        }
    }

    pub fn serialize_value<S: Serializer>(value: &Value, serializer: S) -> Result<S::Ok, S::Error> {
        Self::from_value(value).serialize(serializer)
    }

    pub fn deserialize_value<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Value, D::Error> {
        Self::deserialize(deserializer).map(Self::into_value)
    }
}

/// A Rust type a left operand may measure, with the kind it stands for.
pub trait PolicyValueTrait: Into<Value> {
    const KIND: ValueKind;
}

macro_rules! policy_value {
    ($ty:ty, $kind:ident, $wrap:expr) => {
        impl From<$ty> for Value {
            fn from(v: $ty) -> Self {
                $wrap(v)
            }
        }
        impl PolicyValueTrait for $ty {
            const KIND: ValueKind = ValueKind::$kind;
        }
    };
}

policy_value!(f64, Number, Value::Number);
policy_value!(u64, Number, |v: u64| Value::Number(v as f64));
policy_value!(i64, Number, |v: i64| Value::Number(v as f64));
policy_value!(DateTime<Utc>, DateTime, Value::DateTime);
policy_value!(TimeDelta, Duration, Value::Duration);
policy_value!(String, Text, Value::Text);
policy_value!(bool, Bool, Value::Bool);
policy_value!(Concept, Concept, |c: Concept| Value::Concept(c.0));
