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

use crate::extensions::LinkedNamespaces;

/// ODRL and profile terms; keys are compact (`odrl:lt`), documents carry either form.
pub struct Vocab;

impl Vocab {
    pub const ODRL: &'static str = "http://www.w3.org/ns/odrl/2/";
    /// \`rdf:value\`, which names the action of a refined action.
    pub const RDF_VALUE: &'static str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#value";
    /// Where the names no context defines are read to; their key is the name as written.
    pub const UNDEFINED: &'static str = "urn:undefined:";

    pub const USE: &'static str = "odrl:use";
    pub const READ: &'static str = "odrl:read";
    pub const DISCOVER: &'static str = "eunomia:discover";
    pub const DATE_TIME: &'static str = "odrl:dateTime";
    pub const SINCE_AGREEMENT: &'static str = "eunomia:sinceAgreement";
    pub const COUNT: &'static str = "odrl:count";
    pub const HTTP_METHOD: &'static str = "eunomia:httpMethod";
    pub const AGREEMENT_ACTIVE: &'static str = "eunomia:agreementActive";

    /// `odrl:lt` for ODRL and `eunomia:x` or `eth:x` for the linked profiles; any other IRI
    /// stays whole.
    pub fn key(iri: &str) -> String {
        if let Some(local) = iri.strip_prefix(Self::ODRL) {
            return format!("odrl:{local}");
        }
        if let Some(name) = iri.strip_prefix(Self::UNDEFINED) {
            return name.to_string();
        }
        LinkedNamespaces::all()
            .iter()
            .find_map(|(prefix, ns)| Some(format!("{prefix}:{}", iri.strip_prefix(ns.as_str())?)))
            .unwrap_or_else(|| iri.to_string())
    }

    /// The full IRI of a key.
    pub fn iri(key: &str) -> String {
        let Some((prefix, local)) = key.split_once(':') else {
            return key.to_string();
        };
        if prefix == "odrl" {
            return format!("{}{local}", Self::ODRL);
        }
        LinkedNamespaces::all()
            .iter()
            .find(|(p, _)| p == prefix)
            .map_or_else(|| key.to_string(), |(_, ns)| format!("{ns}{local}"))
    }

    /// The full IRI of an ODRL term.
    pub fn odrl(local: &str) -> String {
        format!("{}{local}", Self::ODRL)
    }
}
