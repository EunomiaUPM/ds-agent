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

use crate::config::LegalPersonInfo;
use crate::services::gaia_self_attester::GaiaSelfAttesterTrait;
use crate::types::gaia::{CertificateNumber, NotaryNumber};
use async_trait::async_trait;
use chrono::{Duration, Utc};
use serde_json::Value;
use uuid::Uuid;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::Live;
use ymir_crypto::dids::Identity;
use ymir_crypto::jwt::JwtClaims;
use ymir_gaiax::cert_numbers;
use ymir_gaiax::issuer::{GxIssuerCredSub, GAIA_X_TERMS_HASH};
use ymir_gaiax::legal_person::{Address, LegalPersonCredentialSubject, RegistrationNumberRef};
use ymir_gaiax::vc_types;
use ymir_vc::types::VcType;
use ymir_vc::types::W3cDataModelVersion;
use ymir_vc::vcs::VcDocumentBuilder;
use ymir_vc::vcs::VcIssuer;
use ymir_vc::vcs::{VcJwtClaimsBuilder, VcPayload};

/// Gaia-X self-attester over the configured legal person and the wallet identity.
pub struct GaiaSelfAttester {
    legal_person: Live<LegalPersonInfo>,
    identity: Live<Identity>,
}

impl GaiaSelfAttester {
    pub fn new(legal_person: Live<LegalPersonInfo>, identity: Live<Identity>) -> GaiaSelfAttester {
        GaiaSelfAttester {
            legal_person,
            identity,
        }
    }
}

#[async_trait]
impl GaiaSelfAttesterTrait for GaiaSelfAttester {
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn generate_terms_cons_vc(&self) -> Outcome<JwtClaims<VcPayload>> {
        let identity = self.identity.get();
        let holder_did = identity.did().id().to_string();
        let cred_subj = GxIssuerCredSub {
            id: holder_did,
            gaiax_terms_and_conditions: GAIA_X_TERMS_HASH.to_string(),
        };
        let value = serde_json::to_value(cred_subj)?;
        Ok(self.build(value, vc_types::ISSUER, true).await)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn generate_legal_person(
        &self,
        registration_number: &str,
    ) -> Outcome<JwtClaims<VcPayload>> {
        let identity = self.identity.get();
        let holder_did = identity.did().id().to_string();

        let lp = self.legal_person.get();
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
        Ok(self.build(value, vc_types::LEGAL_PERSON, false).await)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn certificate_numbers(&self) -> Outcome<Vec<CertificateNumber>> {
        let identity = self.identity.get();
        let cert = identity.did_doc().certs().find_map(|(_, cert)| cert.ok());
        let cert = cert.ok_or_else(|| {
            Errors::missing_resource(
                identity.did().id().to_string(),
                "Your DID document publishes no certificate (x5c)",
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
        let identity = self.identity.get();
        let holder_did = identity.did().id();

        let now = Utc::now();
        // TODO: `urn:uuid` ids, not the https URL where Gaia-X publishes them, until a verifier needs
        // it (Gaia-X plan row 44).
        let credential_id = format!("urn:uuid:{}", Uuid::new_v4());
        let subject = if own_node {
            format!("{credential_id}#cs")
        } else {
            holder_did.to_string()
        };
        cred_subj["id"] = Value::String(subject.clone());
        let doc = VcDocumentBuilder::new(&vc_type, W3cDataModelVersion::default())
            .id(&credential_id)
            .issuer(VcIssuer::id_only(holder_did))
            .credential_subject(cred_subj)
            .valid_from(now)
            .valid_until(now + Duration::days(365))
            .build();

        VcJwtClaimsBuilder::new(W3cDataModelVersion::default())
            .iss(holder_did)
            .subject(&subject)
            .jti(&credential_id)
            .iat(now)
            .exp(now + Duration::days(365))
            .vc(doc)
            .build()
    }
}
