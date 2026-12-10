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

//! Domain filters for ssi-auth queries.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ymir_core::errors::Outcome;
use ymir_core::types::participants::ParticipantType;
use ymir_data::query::{validate_date_range, QueryFilter};
use ymir_gnap::grant_request::GrantKind;
use ymir_gnap::GrantStatus;

/// Filter criteria for querying participants/mates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantFilter {
    #[serde(alias = "type")]
    pub r#type: Option<ParticipantType>,
    pub participant_nick: Option<String>,
    pub participant_id: Option<String>,
    pub created_after: Option<DateTime<Utc>>,
    pub created_before: Option<DateTime<Utc>>,
}

impl QueryFilter for ParticipantFilter {
    fn is_empty(&self) -> bool {
        self.r#type.is_none()
            && self.participant_nick.is_none()
            && self.participant_id.is_none()
            && self.created_after.is_none()
            && self.created_before.is_none()
    }

    fn validate(&self) -> Outcome<()> {
        validate_date_range(self.created_after, self.created_before)
    }
}

/// Case-insensitive `GrantStatus` query/JSON deserializer rejecting unknown variants.
pub struct GrantStatusFilterCodec;

impl GrantStatusFilterCodec {
    pub fn deserialize_opt<'de, D>(deserializer: D) -> Result<Option<GrantStatus>, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let opt = Option::<String>::deserialize(deserializer)?;
        match opt.as_deref().map(str::trim) {
            None | Some("") => Ok(None),
            Some(s) => match s.to_ascii_lowercase().as_str() {
                "approved" => Ok(Some(GrantStatus::Approved)),
                "pending" => Ok(Some(GrantStatus::Pending)),
                "processing" => Ok(Some(GrantStatus::Processing)),
                "finalized" => Ok(Some(GrantStatus::Finalized)),
                _ => Err(serde::de::Error::unknown_variant(
                    s,
                    &["approved", "pending", "processing", "finalized"],
                )),
            },
        }
    }
}

/// Filter criteria for querying sent grants (peer connections & VC requests).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SentGrantFilter {
    pub participant_id: Option<String>,
    pub participant_nick: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "GrantStatusFilterCodec::deserialize_opt"
    )]
    pub status: Option<GrantStatus>,
    pub kind: Option<GrantKind>,
    pub created_after: Option<DateTime<Utc>>,
    pub created_before: Option<DateTime<Utc>>,
}

impl QueryFilter for SentGrantFilter {
    fn is_empty(&self) -> bool {
        self.participant_id.is_none()
            && self.participant_nick.is_none()
            && self.status.is_none()
            && self.kind.is_none()
            && self.created_after.is_none()
            && self.created_before.is_none()
    }

    fn validate(&self) -> Outcome<()> {
        validate_date_range(self.created_after, self.created_before)
    }
}

/// Filter criteria for querying received grants (gatekeeper requests).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecvGrantFilter {
    pub participant_nick: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "GrantStatusFilterCodec::deserialize_opt"
    )]
    pub status: Option<GrantStatus>,
    pub kind: Option<GrantKind>,
    pub created_after: Option<DateTime<Utc>>,
    pub created_before: Option<DateTime<Utc>>,
}

impl QueryFilter for RecvGrantFilter {
    fn is_empty(&self) -> bool {
        self.participant_nick.is_none()
            && self.status.is_none()
            && self.kind.is_none()
            && self.created_after.is_none()
            && self.created_before.is_none()
    }

    fn validate(&self) -> Outcome<()> {
        validate_date_range(self.created_after, self.created_before)
    }
}
