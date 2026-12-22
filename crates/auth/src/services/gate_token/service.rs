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

use axum::body::Bytes;
use axum::http::HeaderMap;
use chrono::{DateTime, Duration, Utc};
use common_dsp::routes::auth::gate;
use tracing::info;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, Transport};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::utils::{create_opaque_token, hash_token};
use ymir_crypto::capabilities::{HttpSig, SignedRequest};
use ymir_gnap::access_token::{BoundToken, TokenManagement};
use ymir_gnap::entities::received_grant::FinalRotation;
use ymir_gnap::entities::{received_grant, received_interaction};
use ymir_http::extract::Extract;
use ymir_http::routes::fill;

use super::types::{IssuedToken, NewTokens};
use super::GateTokenTrait;
use crate::services::constant_time_eq;
use crate::types::{FINAL_TOKEN_TTL_SECS, MANAGING_TOKEN_TTL_SECS};

/// The tokens the gate issues to peers (RFC 9635 §6): a final token and the managing token that
/// rotates or revokes it.
pub struct GnapTokenService {
    address: ApiAddress,
}

impl GnapTokenService {
    pub fn new(address: ApiAddress) -> Self {
        Self { address }
    }

    fn managing_uri(&self, managing_id: &str) -> String {
        format!(
            "{}{}{}",
            self.address.base_url(Transport::Http),
            gate::PREFIX,
            fill(gate::TOKEN, managing_id),
        )
    }

    fn seconds_until(at: DateTime<Utc>, now: DateTime<Utc>) -> u64 {
        u64::try_from((at - now).num_seconds()).unwrap_or(0)
    }

    fn new_tokens(
        &self,
        managing_id: &str,
        managing_expires_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> NewTokens {
        let final_token = create_opaque_token();
        let managing_token = create_opaque_token();
        let final_expires_at =
            (now + Duration::seconds(FINAL_TOKEN_TTL_SECS)).min(managing_expires_at);

        let stored = FinalRotation {
            final_token_hash: hash_token(&final_token),
            final_expires_at,
            managing_token_hash: hash_token(&managing_token),
        };
        let managing = BoundToken::new(managing_token)
            .with_expires_in(Self::seconds_until(managing_expires_at, now));
        let issued = IssuedToken {
            final_token,
            final_expires_in: Self::seconds_until(final_expires_at, now),
            manage: TokenManagement::new(self.managing_uri(managing_id), managing),
        };
        NewTokens { stored, issued }
    }
}

impl GateTokenTrait for GnapTokenService {
    fn issue_token(&self, grant: &mut received_grant::Model, now: DateTime<Utc>) -> IssuedToken {
        let managing_id = create_opaque_token();
        let managing_expires_at = now + Duration::seconds(MANAGING_TOKEN_TTL_SECS);
        let tokens = self.new_tokens(&managing_id, managing_expires_at, now);
        grant.managing_id = Some(managing_id);
        grant.final_token_hash = Some(tokens.stored.final_token_hash);
        grant.final_expires_at = Some(tokens.stored.final_expires_at);
        grant.managing_token_hash = Some(tokens.stored.managing_token_hash);
        grant.managing_expires_at = Some(managing_expires_at);
        tokens.issued
    }

    fn rotate_token(
        &self,
        grant: &received_grant::Model,
        now: DateTime<Utc>,
    ) -> Outcome<NewTokens> {
        let managing_expires_at = match grant.managing_expires_at {
            Some(at) if at > now => at,
            _ => return Err(Errors::security("Grant can no longer rotate its token")),
        };
        let managing_id = grant
            .managing_id
            .as_deref()
            .ok_or_else(|| Errors::security("Grant has no token management"))?;
        Ok(self.new_tokens(managing_id, managing_expires_at, now))
    }

    fn validate_managing_req(
        &self,
        grant: &received_grant::Model,
        interaction: &received_interaction::Model,
        method: &str,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<()> {
        info!("Validating token management request");

        let managing_id = grant
            .managing_id
            .as_deref()
            .ok_or_else(|| Errors::security("Grant has no token management"))?;
        let signed = SignedRequest {
            method,
            url: &self.managing_uri(managing_id),
            body: payload,
        };
        HttpSig::verify(headers, &interaction.key_source, &signed)?;

        let token = Extract::gnap_token(headers)?;
        let token_hash = hash_token(&token);
        if grant
            .managing_token_hash
            .as_deref()
            .is_none_or(|expected| !constant_time_eq(expected.as_bytes(), token_hash.as_bytes()))
        {
            return Err(Errors::security("Managing token mismatch"));
        }
        Ok(())
    }
}
