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

use crate::services::gaia_self_attester::GaiaSelfAttesterTrait;
use crate::types::gaia::{CertificateNumber, NotaryNumber};
use async_trait::async_trait;
use chrono::{Duration, Utc};
use common::config::types::{GaiaConfig, LegalPersonInfo};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;
use ymir_config::live::LiveView;
use ymir_core::errors::{Errors, Outcome};
use ymir_crypto::jwt::JwtClaims;
use ymir_gaiax::cert_numbers;
use ymir_gaiax::gx_issuer::{GxIssuerCredSub, GAIA_X_TERMS_HASH};
use ymir_gaiax::legal_person::{Address, LegalPersonCredentialSubject, RegistrationNumberRef};
use ymir_gaiax::vc_types as gx;
use ymir_vc::doc::VcDocumentBuilder;
use ymir_vc::VcType;
use ymir_vc::{VcIssuer, W3cDataModelVersion};
use ymir_vc::{VcJwtClaimsBuilder, VcPayload};
use ymir_wallet_client::types::Identity;

/// Gaia-X self-attester over the configured legal person and the wallet identity.
pub struct GaiaSelfAttester {
    // config: GaiaConfig,
    /// `config.legal_person`, or the runtime one.
    legal_person: LiveView<Option<LegalPersonInfo>>,
    identity: Arc<RwLock<Identity>>,
}

impl GaiaSelfAttester {
    pub fn new(config: GaiaConfig, identity: Arc<RwLock<Identity>>) -> GaiaSelfAttester {
        // GaiaSelfAttester { config, identity }
        GaiaSelfAttester {
            legal_person: LiveView::fixed(Some(config.legal_person)),
            identity,
        }
    }

    /// Reads the legal person from the runtime config.
    pub fn with_live_legal_person(
        mut self,
        legal_person: LiveView<Option<LegalPersonInfo>>,
    ) -> Self {
        self.legal_person = legal_person;
        self
    }
}

#[async_trait]
impl GaiaSelfAttesterTrait for GaiaSelfAttester {
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn generate_terms_cons_vc(&self) -> Outcome<JwtClaims<VcPayload>> {
        let identity = self.identity.read().await;
        let holder_did = identity.did().id().to_string();
        let cred_subj = GxIssuerCredSub {
            id: holder_did,
            gaiax_terms_and_conditions: GAIA_X_TERMS_HASH.to_string(),
        };
        let value = serde_json::to_value(cred_subj)?;
        Ok(self.build(value, gx::ISSUER, true).await)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn generate_legal_person(
        &self,
        registration_number: &str,
    ) -> Outcome<JwtClaims<VcPayload>> {
        let identity = self.identity.read().await;
        let holder_did = identity.did().id().to_string();

        // let lp = &self.config.legal_person;
        let lp = self.legal_person.get().ok_or_else(|| {
            Errors::missing_resource("legal_person", "No Gaia-X legal person configured", None)
        })?;
        let cred_subj = LegalPersonCredentialSubject {
            id: holder_did,
            gx_registration_number: RegistrationNumberRef {
                id: registration_number.to_string(),
            },
            gx_legal_address: Address {
                id: None,
                r#type: "gx:Address".to_string(),
                country_code: lp.legal_address.country_code.clone(),
                country_name: lp.legal_address.country_name.clone(),
                locality: lp.legal_address.locality.clone(),
                postal_code: lp.legal_address.postal_code.clone(),
                street_address: lp.legal_address.street_address.clone(),
            },
            gx_headquarters_address: Address {
                id: None,
                r#type: "gx:Address".to_string(),
                country_code: lp.headquarters_address.country_code.clone(),
                country_name: lp.headquarters_address.country_name.clone(),
                locality: lp.headquarters_address.locality.clone(),
                postal_code: lp.headquarters_address.postal_code.clone(),
                street_address: lp.headquarters_address.street_address.clone(),
            },
            schema_name: lp.name.clone(),
            schema_description: lp.description.clone(),
        };

        let value = serde_json::to_value(cred_subj)?;
        Ok(self.build(value, gx::LEGAL_PERSON, false).await)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn certificate_numbers(&self) -> Outcome<Vec<CertificateNumber>> {
        let identity = self.identity.read().await;
        let cert = identity.did_doc().first_cert().ok_or_else(|| {
            Errors::missing_resource(
                identity.did().id().to_string(),
                "Your DID document publishes no certificate (x5c)",
                None,
            )
        })?;
        Ok(cert_numbers::registration_numbers(&cert)
            .into_iter()
            .filter_map(|(t, number)| {
                NotaryNumber::from_vc_type(&t).map(|kind| CertificateNumber { kind, number })
            })
            .collect())
    }
}

impl GaiaSelfAttester {
    /// `own_node`: the subject is `<id>#cs`, not the holder (the Issuer: its closed shape cannot
    /// share a node with the LegalPerson).
    async fn build(
        &self,
        mut cred_subj: Value,
        vc_type: VcType,
        own_node: bool,
    ) -> JwtClaims<VcPayload> {
        let identity = self.identity.read().await;
        let holder_did = identity.did().id();

        let now = Utc::now();
        // TODO: Gaia-X uses the https URL where the credential is published as its id (plan row 44).
        let credential_id = format!("urn:uuid:{}", Uuid::new_v4());
        let subject = if own_node {
            format!("{credential_id}#cs")
        } else {
            holder_did.to_string()
        };
        cred_subj["id"] = Value::String(subject.clone());
        let doc = VcDocumentBuilder::new(&vc_type, W3cDataModelVersion::default())
            .id(&credential_id)
            .issuer(VcIssuer::Did(holder_did.to_string()))
            .credential_subject(cred_subj)
            .valid_from(now)
            .valid_until(now + Duration::days(365))
            .build();

        VcJwtClaimsBuilder::new(W3cDataModelVersion::default())
            .iss(holder_did)
            .sub(&subject)
            .jti(&credential_id)
            .iat(now)
            .exp(now + Duration::days(365))
            .vc(doc)
            .build()
    }
}
