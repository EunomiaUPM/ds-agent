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

use crate::services::HasRepo;
use crate::types::response::{ResolvedPresentation, VerifierCheck};
use async_trait::async_trait;
use chrono::Utc;
use ymir_core::errors::{Errors, Outcome};
use ymir_data::entities::sent::{grant, verification};
use ymir_oid4vc::verification::{VerificationStatus, VerifierProof};
use ymir_wallet_client::types::PresentationChoice;
use ymir_wallet_client::HasWallet;

/// The presentation request of a sent grant (to a peer or an authority), answered by the holder:
/// resolved with who asks for it checked against the grant's counterpart and what the wallet would
/// present, presented with the holder's choice, or refused.
#[async_trait]
pub trait SentPresentationModule: HasRepo + HasWallet + Send + Sync + 'static {
    /// The grant's pending presentation; missing-resource error when there is none.
    async fn pending_presentation(&self, grant: &grant::Model) -> Outcome<verification::Model> {
        let verification = self
            .repo()
            .sent_verification()
            .get_latest_by_grant(&grant.id)
            .await?;
        if verification.status != VerificationStatus::Pending {
            return Err(Errors::missing_resource(
                &grant.id,
                "no pending presentation",
                None,
            ));
        }
        Ok(verification)
    }

    /// The grant's pending request, unanswered: who asks for it and what the wallet would present.
    async fn resolve_pending(&self, grant: &grant::Model) -> Outcome<ResolvedPresentation> {
        let verification = self.pending_presentation(grant).await?;
        let mut resolved = self.check_presentation(grant, &verification.uri).await?;
        if resolved.request.is_some() {
            resolved.preview = match self.wallet().preview_oid4vp(&verification.uri).await {
                Ok(preview) => Some(preview),
                Err(e) => {
                    e.log();
                    None
                }
            };
        }
        Ok(resolved)
    }

    /// Presents to the grant's pending request the credentials of `choice` (the wallet's own
    /// without it), unless who asks for it is not the counterpart; the verification as it ended.
    async fn present_pending(
        &self,
        grant: &grant::Model,
        choice: Option<PresentationChoice>,
    ) -> Outcome<verification::Model> {
        let mut verification = self.pending_presentation(grant).await?;
        let checked = self.check_presentation(grant, &verification.uri).await?;
        if checked.verifier.blocks() {
            return Err(Errors::security(
                "The presentation request is not the counterpart's",
                None,
            ));
        }
        verification.status = match self
            .wallet()
            .present_oid4vp(&verification.uri, choice)
            .await
        {
            Ok(_) => VerificationStatus::Verified,
            Err(e) => {
                e.log();
                verification.reason = Some(e.reason().to_string());
                VerificationStatus::Failed
            }
        };
        verification.ended_at = Some(Utc::now());
        self.repo().sent_verification().update(verification).await
    }

    /// Refuses the grant's pending request.
    async fn refuse_pending(&self, grant: &grant::Model) -> Outcome<()> {
        let mut verification = self.pending_presentation(grant).await?;
        self.wallet().refuse_oid4vp(&verification.uri).await?;
        verification.status = VerificationStatus::Refused;
        verification.ended_at = Some(Utc::now());
        self.repo().sent_verification().update(verification).await?;
        Ok(())
    }

    /// The presentation request at `uri`, with who asks for it checked against the grant's
    /// counterpart.
    async fn check_presentation(
        &self,
        grant: &grant::Model,
        uri: &str,
    ) -> Outcome<ResolvedPresentation> {
        let request = match self.wallet().resolve_oid4vp(uri).await {
            Ok(request) => request,
            Err(e @ Errors::SecurityError { .. }) => {
                return Ok(ResolvedPresentation {
                    uri: uri.to_string(),
                    request: None,
                    verifier: VerifierCheck::Untrusted {
                        reason: e.reason().to_string(),
                    },
                    preview: None,
                })
            }
            Err(e) => return Err(e),
        };
        let verifier = match &request.verifier {
            VerifierProof::SignedBy { did } if *did == grant.participant_id => {
                VerifierCheck::Verified { did: did.clone() }
            }
            VerifierProof::SignedBy { did } => VerifierCheck::Mismatch { did: did.clone() },
            VerifierProof::Unsigned if same_host(&request.response_uri, &grant.grant_endpoint) => {
                VerifierCheck::SameOrigin
            }
            VerifierProof::Unsigned => VerifierCheck::Unsigned,
        };
        Ok(ResolvedPresentation {
            uri: uri.to_string(),
            request: Some(request),
            verifier,
            preview: None,
        })
    }

    /// The grant's pending presentation, if `uri` is its request: the agent answers only what was
    /// asked of it.
    async fn pending_at(&self, grant: &grant::Model, uri: &str) -> Outcome<verification::Model> {
        let verification = self
            .repo()
            .sent_verification()
            .get_latest_by_grant(&grant.id)
            .await?;
        if verification.uri != uri {
            return Err(Errors::security(
                "The request is not the one this grant received",
                None,
            ));
        }
        Ok(verification)
    }
}

impl<T: HasRepo + HasWallet + Send + Sync + 'static> SentPresentationModule for T {}

fn same_host(a: &str, b: &str) -> bool {
    let host = |url: &str| {
        url.split_once("://")
            .map(|(_, rest)| rest.split('/').next().unwrap_or_default().to_string())
    };
    host(a).is_some() && host(a) == host(b)
}
