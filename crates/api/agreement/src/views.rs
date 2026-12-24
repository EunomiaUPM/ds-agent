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

//! An agreement as the agreement agent stores it, its states and its ODRL form.

use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

use common_dsp::odrl::OdrlAgreement;

/// Lifecycle of an agreement (ours: DSP 2025-1 defines none); the last three are final.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(
    feature = "sea-orm",
    derive(sea_orm::EnumIter, sea_orm::DeriveActiveEnum),
    sea_orm(rs_type = "String", db_type = "Text")
)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AgreementState {
    #[cfg_attr(feature = "sea-orm", sea_orm(string_value = "REQUESTED"))]
    Requested,
    #[cfg_attr(feature = "sea-orm", sea_orm(string_value = "ACTIVE"))]
    Active,
    #[cfg_attr(feature = "sea-orm", sea_orm(string_value = "FULFILLED"))]
    Fulfilled,
    #[cfg_attr(feature = "sea-orm", sea_orm(string_value = "EXPIRED"))]
    Expired,
    #[cfg_attr(feature = "sea-orm", sea_orm(string_value = "REVOKED"))]
    Revoked,
}

impl AgreementState {
    /// The reason kept when an agreement is fulfilled because its uses ran out.
    pub const USES_EXHAUSTED: &'static str = "uses exhausted";

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Requested => "REQUESTED",
            Self::Active => "ACTIVE",
            Self::Fulfilled => "FULFILLED",
            Self::Expired => "EXPIRED",
            Self::Revoked => "REVOKED",
        }
    }

    /// Whether the agreement ended; an ended agreement permits nothing.
    pub fn is_final(&self) -> bool {
        matches!(self, Self::Fulfilled | Self::Expired | Self::Revoked)
    }

    /// REQUESTED to ACTIVE, and ACTIVE to any final state; nothing leaves a final state.
    pub fn can_become(&self, next: AgreementState) -> bool {
        match self {
            Self::Requested => next == Self::Active,
            Self::Active => next.is_final(),
            _ => false,
        }
    }
}

impl std::fmt::Display for AgreementState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AgreementState {
    type Err = Errors;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_uppercase().as_str() {
            "REQUESTED" => Ok(Self::Requested),
            "ACTIVE" => Ok(Self::Active),
            "FULFILLED" => Ok(Self::Fulfilled),
            "EXPIRED" => Ok(Self::Expired),
            "REVOKED" => Ok(Self::Revoked),
            other => Err(Errors::parse(format!("{other} is not an agreement state"))),
        }
    }
}

/// What other agents read of a stored agreement, in the API's JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAgreement {
    pub id: String,
    pub target: String,
    pub provider_participant_id: String,
    pub consumer_participant_id: String,
    pub agreement_content: Value,
    pub state: AgreementState,
    #[serde(default)]
    pub signed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub valid_until: Option<DateTime<Utc>>,
}

/// An agreement that holds, with the instants a policy reads of it.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldAgreement {
    pub odrl: OdrlAgreement,
    pub signed_at: Option<DateTime<Utc>>,
    pub valid_until: Option<DateTime<Utc>>,
}

impl StoredAgreement {
    /// The agreement as ODRL: the provider assigns, the consumer is assigned; the target must
    /// be a URN.
    pub fn into_odrl(self, agreement_id: &Urn) -> Outcome<OdrlAgreement> {
        let target = Urn::from_str(&self.target)
            .map_err(|_| Errors::parse(format!("agreement {agreement_id} has no URN target")))?;
        OdrlAgreement::from_stored(
            agreement_id.clone(),
            target,
            self.provider_participant_id,
            self.consumer_participant_id,
            &self.agreement_content,
        )
    }

    /// The agreement only while it is ACTIVE and its window is open.
    pub fn into_held(self, agreement_id: &Urn, now: DateTime<Utc>) -> Outcome<HeldAgreement> {
        if self.state != AgreementState::Active {
            return Err(Errors::validation(format!(
                "agreement {agreement_id} does not hold (state: {})",
                self.state
            )));
        }
        if self.valid_until.is_some_and(|until| until <= now) {
            return Err(Errors::validation(format!(
                "agreement {agreement_id} is past its validity"
            )));
        }
        let (signed_at, valid_until) = (self.signed_at, self.valid_until);
        Ok(HeldAgreement {
            odrl: self.into_odrl(agreement_id)?,
            signed_at,
            valid_until,
        })
    }
}
