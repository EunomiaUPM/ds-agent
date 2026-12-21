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

use serde::{Deserialize, Serialize};
use ymir_gaiax::vc_types;
use ymir_vc::types::VcType;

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
        if *vc_type == vc_types::VAT_ID {
            Some(NotaryNumber::VatId)
        } else if *vc_type == vc_types::LEI_CODE {
            Some(NotaryNumber::LeiCode)
        } else if *vc_type == vc_types::EORI {
            Some(NotaryNumber::Eori)
        } else if *vc_type == vc_types::TAX_ID {
            Some(NotaryNumber::TaxId)
        } else if *vc_type == vc_types::COUNTRY_COMPANY_NUMBER {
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
