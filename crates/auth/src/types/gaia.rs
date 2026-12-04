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

//! Requests and answers of the Gaia-X compliance actions.

use serde::{Deserialize, Serialize};
use ymir_gaiax::vc_types as gx;
use ymir_vc::VcType;
use ymir_wallet_client::types::PresentationChoice;

/// A Gaia-X compliance service to POST the presentation to, and the id of the credential to issue.
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct ComplianceForm {
    pub url: String,
    #[serde(default)]
    pub vcid: Option<String>,
}

/// A registration number to ask a Gaia-X Notary for, and the id of the credential to issue.
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct NotaryForm {
    pub url: String,
    pub kind: NotaryNumber,
    pub number: String,
    #[serde(default)]
    pub vcid: Option<String>,
}

/// The registration numbers a Gaia-X Notary checks, named as in its paths.
#[derive(Deserialize, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum NotaryNumber {
    VatId,
    LeiCode,
    Eori,
    TaxId,
    CountryCompanyNumber,
}

/// A number read from this participant's certificate, to fill the notary form.
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct CertificateNumber {
    pub kind: NotaryNumber,
    pub number: String,
}

impl NotaryNumber {
    /// The notary path for a Gaia-X registration number type, if a notary checks it.
    pub fn from_vc_type(vc_type: &VcType) -> Option<Self> {
        if *vc_type == gx::VAT_ID {
            Some(NotaryNumber::VatId)
        } else if *vc_type == gx::LEI_CODE {
            Some(NotaryNumber::LeiCode)
        } else if *vc_type == gx::EORI {
            Some(NotaryNumber::Eori)
        } else if *vc_type == gx::TAX_ID {
            Some(NotaryNumber::TaxId)
        } else if *vc_type == gx::COUNTRY_COMPANY_NUMBER {
            Some(NotaryNumber::CountryCompanyNumber)
        } else {
            None
        }
    }

    pub fn path(&self) -> &'static str {
        match self {
            NotaryNumber::VatId => "vat-id",
            NotaryNumber::LeiCode => "lei-code",
            NotaryNumber::Eori => "eori",
            NotaryNumber::TaxId => "tax-id",
            NotaryNumber::CountryCompanyNumber => "country-company-number",
        }
    }
}

/// A compliance extension a Gaia-X Dispatcher routes to, as its `/extensions` describes it.
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DispatcherExtension {
    pub trust_scope: String,
    #[serde(default)]
    pub name: Option<String>,
    /// `None` when the extension takes any.
    #[serde(default)]
    pub compliance_levels: Option<Vec<String>>,
    #[serde(default)]
    pub oid4vc: bool,
}

/// The Dispatcher at `url`, the extensions it lists.
#[derive(Deserialize, Debug, Clone)]
pub struct DispatcherQuery {
    pub url: String,
}

/// A Dispatcher's OID4VP request to start: its trust scope and, for Loire, the level.
#[derive(Deserialize, Debug, Clone)]
pub struct DispatcherAuthorize {
    pub url: String,
    pub trust_scope: String,
    #[serde(default)]
    pub compliance_level: Option<String>,
    #[serde(default)]
    pub vcid: Option<String>,
}

/// A Dispatcher's OID4VP request and what the holder chose to present; without a choice the
/// wallet chooses.
#[derive(Deserialize, Debug, Clone)]
pub struct DispatcherPresent {
    pub uri: String,
    #[serde(default)]
    pub choice: Option<PresentationChoice>,
}

/// What came of presenting to a Gaia-X Dispatcher: the credential, or where it sends the holder.
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct DispatcherOutcome {
    pub received: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
}
