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

//! AgreementFilter emptiness and date range validation.

use agreement_agent::entities::filters::AgreementFilter;
use chrono::{TimeDelta, Utc};
use ymir_data::query::QueryFilter;

/// A default filter is empty; any criterion makes it not.
#[test]
fn filter_emptiness() {
    assert!(AgreementFilter::default().is_empty());
    let filter = AgreementFilter {
        state: Some("ACTIVE".into()),
        ..Default::default()
    };
    assert!(!filter.is_empty());
}

/// A date range ending before it starts is refused.
#[test]
fn inverted_range_is_refused() {
    let now = Utc::now();
    let filter = AgreementFilter {
        created_after: Some(now),
        created_before: Some(now - TimeDelta::days(1)),
        ..Default::default()
    };
    assert!(filter.validate().is_err());
}
