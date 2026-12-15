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

//! IRIs of the terms the subset reads, and keys of the core pieces.

use common::eunomia::EUNOMIA_NS;

/// ODRL and eunomia terms; keys are compact (`odrl:lt`), documents carry full IRIs.
pub struct Vocab;

impl Vocab {
    pub const ODRL: &'static str = "http://www.w3.org/ns/odrl/2/";
    /// \`rdf:value\`, which names the action of a refined action.
    pub const RDF_VALUE: &'static str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#value";

    pub const USE: &'static str = "odrl:use";
    pub const READ: &'static str = "odrl:read";
    pub const DISCOVER: &'static str = "eunomia:discover";
    pub const DATE_TIME: &'static str = "odrl:dateTime";
    pub const SINCE_AGREEMENT: &'static str = "eunomia:sinceAgreement";
    pub const COUNT: &'static str = "odrl:count";
    pub const HTTP_METHOD: &'static str = "eunomia:httpMethod";
    pub const AGREEMENT_ACTIVE: &'static str = "eunomia:agreementActive";

    /// `odrl:lt` for ODRL and `eunomia:x` for eunomia; any other IRI stays whole.
    pub fn key(iri: &str) -> String {
        if let Some(local) = iri.strip_prefix(Self::ODRL) {
            format!("odrl:{local}")
        } else if let Some(local) = iri.strip_prefix(EUNOMIA_NS) {
            format!("eunomia:{local}")
        } else {
            iri.to_string()
        }
    }

    /// The full IRI of a key.
    pub fn iri(key: &str) -> String {
        if let Some(local) = key.strip_prefix("odrl:") {
            format!("{}{local}", Self::ODRL)
        } else if let Some(local) = key.strip_prefix("eunomia:") {
            format!("{EUNOMIA_NS}{local}")
        } else {
            key.to_string()
        }
    }

    /// The full IRI of an ODRL term.
    pub fn odrl(local: &str) -> String {
        format!("{}{local}", Self::ODRL)
    }
}
