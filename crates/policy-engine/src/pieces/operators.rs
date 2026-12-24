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

//! Core operators: equality, order, lists and concepts. What cannot be compared is unknown.

use std::cmp::Ordering;

use policy_spi::entities::{Truth, Value};
use policy_spi::extensions::OperatorTrait;
use policy_spi::operator;

/// Order of two values, unknown across kinds.
struct Order;

impl Order {
    fn holds(left: &Value, right: &Value, accept: fn(Ordering) -> bool) -> Truth {
        Truth::from(Self::ordered(left, right, accept))
    }

    /// A left list is a set measured: it holds if one of its items does.
    fn ordered(left: &Value, right: &Value, accept: fn(Ordering) -> bool) -> Option<bool> {
        match left {
            Value::List(held) => held
                .iter()
                .map(|h| Self::ordered(h, right, accept))
                .try_fold(false, |acc, h| h.map(|h| acc || h)),
            one => one.compare(right).map(accept),
        }
    }

    /// A left list is a set measured: equal if one of its items is, and none held is not equal.
    fn equal(left: &Value, right: &Value) -> Option<bool> {
        if let Value::List(held) = left {
            return held
                .iter()
                .map(|h| Self::equal(h, right))
                .try_fold(false, |acc, e| e.map(|e| acc || e));
        }
        if left.kind() != right.kind() {
            return None;
        }
        Some(match left.compare(right) {
            Some(order) => order == Ordering::Equal,
            None => left == right,
        })
    }

    fn member(left: &Value, right: &Value) -> Option<bool> {
        match right {
            Value::List(items) => items
                .iter()
                .map(|i| Self::equal(left, i))
                .try_fold(false, |acc, e| e.map(|e| acc || e)),
            single => Self::equal(left, single),
        }
    }
}

#[derive(Default)]
pub struct Eq;

#[operator("odrl:eq", accepts = [Number, DateTime, Duration, Text, Bool, Concept])]
impl OperatorTrait for Eq {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(Order::equal(left, right))
    }
}

#[derive(Default)]
pub struct Neq;

#[operator("odrl:neq", accepts = [Number, DateTime, Duration, Text, Bool, Concept])]
impl OperatorTrait for Neq {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(Order::equal(left, right).map(|e| !e))
    }
}

#[derive(Default)]
pub struct Lt;

#[operator("odrl:lt", accepts = Ordered)]
impl OperatorTrait for Lt {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Order::holds(left, right, Ordering::is_lt)
    }
}

#[derive(Default)]
pub struct Lteq;

#[operator("odrl:lteq", accepts = Ordered)]
impl OperatorTrait for Lteq {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Order::holds(left, right, Ordering::is_le)
    }
}

#[derive(Default)]
pub struct Gt;

#[operator("odrl:gt", accepts = Ordered)]
impl OperatorTrait for Gt {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Order::holds(left, right, Ordering::is_gt)
    }
}

#[derive(Default)]
pub struct Gteq;

#[operator("odrl:gteq", accepts = Ordered)]
impl OperatorTrait for Gteq {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Order::holds(left, right, Ordering::is_ge)
    }
}

#[derive(Default)]
pub struct IsAnyOf;

#[operator("odrl:isAnyOf", accepts = Listable)]
impl OperatorTrait for IsAnyOf {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(Order::member(left, right))
    }
}

#[derive(Default)]
pub struct IsNoneOf;

#[operator("odrl:isNoneOf", accepts = Listable)]
impl OperatorTrait for IsNoneOf {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(Order::member(left, right).map(|m| !m))
    }
}

/// Without a taxonomy in block 1, a concept is only an instance of itself.
#[derive(Default)]
pub struct IsA;

#[operator("odrl:isA", accepts = [Concept])]
impl OperatorTrait for IsA {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(Order::equal(left, right))
    }
}

/// Without a taxonomy in block 1, a concept is only part of itself.
#[derive(Default)]
pub struct IsPartOf;

#[operator("odrl:isPartOf", accepts = [Concept])]
impl OperatorTrait for IsPartOf {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(Order::equal(left, right))
    }
}
