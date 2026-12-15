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

//! AgreementValidity: default window, cap and configured limits.

use agreement_agent::entities::agreement::AgreementValidity;
use chrono::{TimeDelta, Utc};
use common::config::types::agreement_limits::AgreementLimits;

/// Without a policy window the agreement holds for the default duration.
#[test]
fn default_window_without_policy() {
    let signed = Utc::now();
    let validity = AgreementValidity::default();
    assert_eq!(
        validity.valid_until(None, signed),
        signed + TimeDelta::days(180)
    );
}

/// A default longer than the maximum is capped by it.
#[test]
fn default_is_capped_by_the_maximum() {
    let signed = Utc::now();
    let validity = AgreementValidity::new(TimeDelta::days(400), TimeDelta::days(365));
    assert_eq!(
        validity.valid_until(None, signed),
        signed + TimeDelta::days(365)
    );
}

/// The configured ISO 8601 durations are read.
#[test]
fn limits_are_read_from_config() {
    let limits = AgreementLimits {
        default_duration: "P30D".into(),
        max_duration: "P60D".into(),
    };
    let validity = AgreementValidity::from_limits(&limits).unwrap();
    assert_eq!(
        validity,
        AgreementValidity::new(TimeDelta::days(30), TimeDelta::days(60))
    );
}

/// A duration that does not parse is refused.
#[test]
fn bad_limits_are_refused() {
    let limits = AgreementLimits {
        default_duration: "half a year".into(),
        max_duration: "P365D".into(),
    };
    assert!(AgreementValidity::from_limits(&limits).is_err());
}
