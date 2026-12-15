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

//! Doors 1 and 2 of the data proxy: the request carries the token of the transfer it names.

use axum::http::header::AUTHORIZATION;
use axum::http::HeaderMap;
use common::access::DoorFailure;

/// Query parameter carrying per-transfer ingress tokens on webhook callbacks.
const INGRESS_TOKEN_QUERY_PARAM: &str = "ingress_token";

/// What a transfer's HTTP ingress accepts.
#[derive(Clone)]
pub(crate) enum IngressAuthPolicy {
    RequireToken { scheme: String, token: String },
    Forbidden,
}

impl IngressAuthPolicy {
    /// Fail-closed: no ingress (Kafka relays, malformed configs) and a wrong token are door 2;
    /// no token at all is door 1.
    pub(crate) fn check(
        &self,
        headers: &HeaderMap,
        raw_query: Option<&str>,
    ) -> Result<(), DoorFailure> {
        let Self::RequireToken {
            scheme: expected_scheme,
            token: expected,
        } = self
        else {
            return Err(DoorFailure::Scope(
                "dataplane transfer does not expose an HTTP ingress".into(),
            ));
        };
        let invalid = || DoorFailure::Scope("invalid ingress authorization".into());

        if let Some(raw_header) = headers.get(AUTHORIZATION) {
            let header_str = raw_header.to_str().map_err(|_| invalid())?.trim();
            let Some((scheme, rest)) = header_str.split_once(' ') else {
                return Err(invalid());
            };
            if !scheme.eq_ignore_ascii_case(expected_scheme) {
                return Err(invalid());
            }
            return match Self::constant_time_eq(rest.trim().as_bytes(), expected.as_bytes()) {
                true => Ok(()),
                false => Err(invalid()),
            };
        }

        if let Some(qs) = raw_query {
            for (k, v) in url::form_urlencoded::parse(qs.as_bytes()) {
                if k == INGRESS_TOKEN_QUERY_PARAM {
                    return match Self::constant_time_eq(v.as_bytes(), expected.as_bytes()) {
                        true => Ok(()),
                        false => Err(invalid()),
                    };
                }
            }
        }

        Err(DoorFailure::Identity(
            "missing ingress authorization".into(),
        ))
    }

    /// The query without `ingress_token`, so the proxy's token never reaches upstream.
    pub(crate) fn strip_token(raw_query: Option<&str>) -> Option<String> {
        let qs = raw_query?;
        if !qs.contains(INGRESS_TOKEN_QUERY_PARAM) {
            return Some(qs.to_string());
        }
        let filtered: Vec<(String, String)> = url::form_urlencoded::parse(qs.as_bytes())
            .filter(|(k, _)| k != INGRESS_TOKEN_QUERY_PARAM)
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        if filtered.is_empty() {
            None
        } else {
            let mut serializer = url::form_urlencoded::Serializer::new(String::new());
            serializer.extend_pairs(filtered);
            Some(serializer.finish())
        }
    }

    fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut diff = 0u8;
        for (&x, &y) in a.iter().zip(b.iter()) {
            diff |= x ^ y;
        }
        diff == 0
    }
}
