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

use std::sync::Arc;

use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256, Sha384, Sha512};
use tracing::info;
use ymir_client::ClientTrait;
use ymir_client::HttpBody;
use ymir_client::{http_client, ResponseExt};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::utils::require_field;
use ymir_crypto::capabilities::SignedRequest;
use ymir_gnap::continuation::ContinueRequest;
use ymir_gnap::entities::{sent_grant, sent_interaction};
use ymir_gnap::finish::ApprovedCallbackBody;
use ymir_gnap::grant_request::interact::HashMethod;
use ymir_gnap::grant_response::GrantResponse;
use ymir_vault::VaultTrait;

use crate::services::callback::CallbackTrait;
use crate::services::GnapSigner;

/// Default callback handling.
pub struct BasicCallbackService {
    signer: GnapSigner,
}

impl BasicCallbackService {
    pub fn new(vault: Arc<dyn VaultTrait>) -> BasicCallbackService {
        BasicCallbackService {
            signer: GnapSigner::new(vault),
        }
    }
}

#[async_trait]
impl CallbackTrait for BasicCallbackService {
    fn apply_callback(
        &self,
        interaction: &mut sent_interaction::Model,
        payload: &ApprovedCallbackBody,
    ) {
        interaction.interact_ref = Some(payload.interact_ref.clone());
        interaction.hash = Some(payload.hash.clone());
    }
    fn check_callback(
        &self,
        interaction: &sent_interaction::Model,
        grant: &sent_grant::Model,
    ) -> Outcome<()> {
        info!("Checking if callback hash matches expected one");

        let nonce = require_field(interaction.as_nonce.as_ref(), "as_nonce")?;
        let interact_ref = require_field(interaction.interact_ref.as_ref(), "interact_ref")?;
        let hash_input = format!(
            "{}\n{}\n{}\n{}",
            interaction.client_nonce, nonce, interact_ref, grant.grant_endpoint
        );

        let hash_result = match &interaction.hash_method {
            HashMethod::Sha256 => {
                let mut h = Sha256::new();
                h.update(hash_input.as_bytes());
                h.finalize().to_vec()
            }
            HashMethod::Sha384 => {
                let mut h = Sha384::new();
                h.update(hash_input.as_bytes());
                h.finalize().to_vec()
            }
            HashMethod::Sha512 => {
                let mut h = Sha512::new();
                h.update(hash_input.as_bytes());
                h.finalize().to_vec()
            }
            HashMethod::Other(other) => {
                return Err(Errors::not_impl(format!(
                    "Hash method '{other}' not supported"
                )));
            }
        };

        let calculated_hash = URL_SAFE_NO_PAD.encode(hash_result);

        let hash = require_field(interaction.hash.as_ref(), "hash")?;
        if &calculated_hash != hash {
            return Err(Errors::security("Hash does not match the calculated one"));
        }

        info!("Hash matches the calculated one");
        Ok(())
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn send_continue_req(
        &self,
        interaction: &sent_interaction::Model,
    ) -> Outcome<GrantResponse> {
        info!("Continuing grant request");

        let url = require_field(
            interaction.continuation_endpoint.as_ref(),
            "continue-endpoint",
        )?;
        let token = require_field(interaction.continuation_token.as_ref(), "continue token")?;

        let interact_ref = require_field(interaction.interact_ref.as_ref(), "interact_ref")?;
        let body = HttpBody::json_bytes(&ContinueRequest {
            interact_ref: interact_ref.clone(),
        })?;
        let signed = SignedRequest {
            method: "POST",
            url,
            body: body.as_bytes().unwrap_or_default(),
        };
        let headers = self.signer.headers(&signed, Some(token)).await?;

        let res = http_client().post(url, Some(headers), body).await?;

        res.parse_json().await
    }
}
