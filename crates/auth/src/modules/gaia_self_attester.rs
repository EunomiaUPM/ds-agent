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

use crate::services::events::AuthEvents;
use crate::services::{HasEventSink, HasGaiaSelfAttester};
use crate::types::gaia::{
    CertificateNumber, ComplianceForm, DispatcherAuthorize, DispatcherExtension, DispatcherOutcome,
    NotaryForm,
};
use crate::types::{RequesterCheck, ResolvedPresentation};
use async_trait::async_trait;
use axum::http::header::ACCEPT;
use axum::http::{HeaderMap, StatusCode};
use serde_json::Value;
use url::Url;
use uuid::Uuid;
use ymir_client::ClientTrait;
use ymir_client::{protocol_client, ResponseExt};
use ymir_core::errors::{BadFormat, Errors, Outcome, PetitionFailure};
use ymir_core::types::access::{RoleTrait, UserInfo};
use ymir_core::utils::ParseHeaderExt;
use ymir_crypto::capabilities::Verifier;
use ymir_crypto::jwt::{Jwt, JwtCheck};
use ymir_gaiax::vc_types;
use ymir_gaiax::ComplianceRequest;
use ymir_oid4vc::verification::VerifierProof;
use ymir_vc::entities::vc;
use ymir_vc::vcs::EncodedVc;
use ymir_vc::vcs::VcClaimsExt;
use ymir_vc::vcs::VcPayload;
use ymir_wallet_client::types::Oid4vcUri;
use ymir_wallet_client::types::PresentRequest;
use ymir_wallet_client::HasWallet;

/// Issuing this participant's own Gaia-X credentials.
#[async_trait]
pub trait GaiaSelfAttesterModule:
    HasGaiaSelfAttester + HasWallet + HasEventSink + Send + Sync + 'static
{
    /// Attests the connector's shared identity, hence admin only.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn generate_gaia_vcs(&self, user: &UserInfo) -> Outcome<()> {
        user.require_root()?;
        let gaia = self.gaia()?;
        let issuer = self.try_issuer()?;
        // The legal person links the subject of the newest registration number in the wallet.
        let registration = self
            .newest_registration()
            .await?
            .parsed_document
            .pointer("/credentialSubject/id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Errors::forbidden("The registration number has no subject"))?;
        let legal_p = gaia.generate_legal_person(&registration).await?;
        let terms = gaia.generate_terms_cons_vc().await?;
        let legal_p = issuer.sign_claims(&legal_p).await?;
        let terms = issuer.sign_claims(&terms).await?;

        let legal_p = vc::Plan {
            vc_body: EncodedVc::Jwt(legal_p.as_str().to_string()),
        };
        let terms = vc::Plan {
            vc_body: EncodedVc::Jwt(terms.as_str().to_string()),
        };
        self.wallet().store_vc(legal_p).await?;
        self.wallet().store_vc(terms).await?;

        AuthEvents::gaia_self_issued(
            self.event_sink().as_ref(),
            vec!["LegalPerson".to_string(), "Issuer".to_string()],
        )
        .await;
        Ok(())
    }

    /// Gaia-X compliance by plain POST to the service at `form.url`: the wallet presents its legal
    /// person, terms and newest registration number, and stores the credential it gets back.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn request_compliance(
        &self,
        user: &UserInfo,
        form: ComplianceForm,
    ) -> Outcome<vc::Model> {
        user.require_root()?;
        let registration = self.newest_registration().await?.vc_type;
        let request = ComplianceRequest {
            url: form.url,
            vcid: form.vcid.filter(|vcid| !vcid.trim().is_empty()),
            types: vec![vc_types::LEGAL_PERSON, vc_types::ISSUER, registration],
        };
        let stored = self.wallet().request_compliance(&request).await?;
        self.compliance_event(&stored).await;
        Ok(stored)
    }

    /// The numbers in this participant's certificate, to fill the notary form.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn certificate_numbers(&self, user: &UserInfo) -> Outcome<Vec<CertificateNumber>> {
        user.require_root()?;
        self.gaia()?.certificate_numbers().await
    }

    /// A registration number credential from the Gaia-X Notary at `form.url`, stored in the wallet.
    /// The Notary checks that the number exists, not that it belongs to this participant.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn request_notary(&self, user: &UserInfo, form: NotaryForm) -> Outcome<vc::Model> {
        user.require_root()?;
        let vcid = form
            .vcid
            .filter(|vcid| !vcid.trim().is_empty())
            .unwrap_or_else(|| format!("urn:uuid:{}", Uuid::new_v4()));
        let base = form.url.trim().trim_end_matches('/');
        let invalid = || Errors::format(BadFormat::Received, "Invalid notary URL");
        let mut url = Url::parse(&format!(
            "{base}/registration-numbers/{}/",
            form.kind.path()
        ))
        .map_err(|_| invalid())?;
        url.path_segments_mut()
            .map_err(|_| invalid())?
            .pop_if_empty()
            .push(form.number.trim());
        url.query_pairs_mut()
            .append_pair("vcId", &vcid)
            .append_pair("subjectId", &format!("{vcid}#cs"));

        // The Notary asks VIES, GLEIF or OpenCorporates before answering.
        let body = GaiaHttpHelper::get_text(url.as_str(), "application/vc+jwt", "Notary").await?;
        let jwt = body.trim().to_string();
        let issued =
            Verifier::verify_enveloped(Jwt::<VcPayload>::parse(&jwt)?, JwtCheck::did(None)).await?;
        let is_number = issued
            .claims()
            .vc_doc()
            .specialized_type()
            .is_some_and(|t| vc_types::is_registration_number(&t));
        if !is_number {
            return Err(Errors::forbidden(
                "The notary did not issue a registration number",
            ));
        }
        let stored = self
            .wallet()
            .store_vc(vc::Plan {
                vc_body: EncodedVc::Jwt(jwt),
            })
            .await?;
        self.compliance_event(&stored).await;
        Ok(stored)
    }

    /// The compliance extensions (trust scopes) of the Gaia-X Dispatcher at `url`.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn dispatcher_extensions(
        &self,
        user: &UserInfo,
        url: &str,
    ) -> Outcome<Vec<DispatcherExtension>> {
        user.require_root()?;
        let base = url.trim().trim_end_matches('/');
        let url = format!("{base}/api/ecosystem-compliance/extensions");
        let body = GaiaHttpHelper::get_text(&url, "application/json", "Dispatcher").await?;
        Ok(serde_json::from_str(&body)?)
    }

    /// The OID4VP request a Gaia-X Dispatcher makes for `form.trust_scope`, to review and present.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn authorize_dispatcher(
        &self,
        user: &UserInfo,
        form: DispatcherAuthorize,
    ) -> Outcome<Oid4vcUri> {
        user.require_root()?;
        let base = form.url.trim().trim_end_matches('/');
        let mut url = Url::parse(&format!("{base}/oid4vp/authorize"))
            .map_err(|_| Errors::format(BadFormat::Received, "Invalid Dispatcher URL"))?;
        let vcid = form
            .vcid
            .filter(|vcid| !vcid.trim().is_empty())
            .unwrap_or_else(|| format!("urn:uuid:{}", Uuid::new_v4()));
        url.query_pairs_mut()
            .append_pair("trustScope", &form.trust_scope)
            .append_pair("vcid", &vcid);
        if let Some(level) = form.compliance_level.filter(|l| !l.is_empty()) {
            url.query_pairs_mut().append_pair("complianceLevel", &level);
        }
        let uri = GaiaHttpHelper::get_text(url.as_str(), "text/plain", "Dispatcher").await?;
        Ok(Oid4vcUri {
            uri: uri.trim().to_string(),
        })
    }

    /// A Dispatcher's OID4VP request `uri`, unanswered: who signs it and what the wallet would
    /// present.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn resolve_dispatcher(
        &self,
        user: &UserInfo,
        uri: &str,
    ) -> Outcome<ResolvedPresentation> {
        user.require_root()?;
        let request = match self.wallet().resolve_oid4vp(uri).await {
            Ok(request) => request,
            Err(e @ Errors::SecurityError { .. }) => {
                return Ok(ResolvedPresentation {
                    uri: uri.to_string(),
                    request: None,
                    verifier: RequesterCheck::Untrusted {
                        reason: e.reason().to_string(),
                    },
                    preview: None,
                })
            }
            Err(e) => return Err(e),
        };
        let verifier = match &request.verifier {
            VerifierProof::SignedBy { did } => RequesterCheck::Signed { did: did.clone() },
            VerifierProof::Unsigned => RequesterCheck::Unsigned,
        };
        let request = request.request;
        let preview = match self.wallet().preview_oid4vp(uri).await {
            Ok(preview) => Some(preview),
            Err(e) => {
                e.log();
                None
            }
        };
        Ok(ResolvedPresentation {
            uri: uri.to_string(),
            request: Some(request),
            verifier,
            preview,
        })
    }

    /// Gaia-X compliance through a Dispatcher: presents to its OID4VP request the credentials the
    /// holder chose (the wallet's own without a choice) and, if it answers with a credential
    /// offer, claims it. Any other next step goes back to the caller.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn present_to_dispatcher(
        &self,
        user: &UserInfo,
        present: PresentRequest,
    ) -> Outcome<DispatcherOutcome> {
        user.require_root()?;
        let next = self
            .wallet()
            .present_oid4vp(&present.uri, present.choice)
            .await?;
        match next {
            Some(offer) if GaiaHttpHelper::is_credential_offer(&offer) => {
                self.wallet().process_oid4vci(&offer).await?;
                Ok(DispatcherOutcome {
                    received: true,
                    redirect_uri: None,
                })
            }
            other => Ok(DispatcherOutcome {
                received: false,
                redirect_uri: other,
            }),
        }
    }

    /// The newest registration number credential in the wallet.
    async fn newest_registration(&self) -> Outcome<vc::Model> {
        self.wallet()
            .retrieve_all_vcs()
            .await?
            .into_iter()
            .filter(|vc| vc_types::is_registration_number(&vc.vc_type))
            .max_by_key(|vc| vc.added_on)
            .ok_or_else(|| Errors::forbidden("Request a registration number credential first"))
    }

    async fn compliance_event(&self, stored: &vc::Model) {
        AuthEvents::gaia_received(
            self.event_sink().as_ref(),
            &stored.id,
            stored.vc_type.to_string(),
        )
        .await;
    }
}

struct GaiaHttpHelper;

impl GaiaHttpHelper {
    /// The body of a GET to a Gaia-X service (`who`), or its refusal with the `message` it gives.
    async fn get_text(url: &str, accept: &str, who: &str) -> Outcome<String> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, accept.parse_header()?);
        let res = protocol_client()
            .get(url, Some(headers))
            .await
            .map_err(|e| match &e {
                Errors::PetitionError {
                    failure: PetitionFailure::HttpStatus(status),
                    ..
                } => Self::refused(who, e.reason(), *status),
                _ => e,
            })?;
        let status = res.status();
        let body = res.parse_text().await?;
        if !status.is_success() {
            return Err(Self::refused(who, &body, status));
        }
        Ok(body)
    }

    /// A Gaia-X service's refusal, with the `message` of its body.
    fn refused(who: &str, body: &str, status: StatusCode) -> Errors {
        let reason = serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|v| v.get("message").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| format!("it answered {status}"));
        Errors::forbidden(format!("{who} refused: {reason} ({status})"))
    }

    /// Whether `uri` is an OpenID4VCI credential offer (by value or by reference).
    fn is_credential_offer(uri: &str) -> bool {
        uri.starts_with("openid-credential-offer:")
            || uri.contains("credential_offer=")
            || uri.contains("credential_offer_uri=")
    }
}
