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

//! Atomic rules of the DSP 2025-1 contract negotiation: state machine, roles, pids and offers.

use common::dsp_common::DspRules;
use common::facades::catalog::CatalogOffer;
use common::validation::{Path, Violations, codes, violation};
use serde_json::Value;

use crate::protocols::dsp::entities::message_types::NegotiationMessageType;
use crate::protocols::dsp::entities::protocol_fields::{AgreementFields, OfferFields};
use crate::protocols::dsp::entities::role::NegotiationRole;
use crate::protocols::dsp::entities::state::NegotiationState;

/// Negotiation-specific rules for the validator registries.
pub struct NegotiationRules;

impl NegotiationRules {
    /// DSP 8.1 state machine, as the table next to the states.
    pub fn state_transition(
        current: Option<&NegotiationState>,
        message: &NegotiationMessageType,
        path: impl Into<Path>,
    ) -> Result<(), Violations> {
        NegotiationState::MACHINE.check(current, message, path)
    }

    /// We may receive a message only if the other side is the one that sends it.
    pub fn may_receive(
        role: NegotiationRole,
        message: NegotiationMessageType,
        path: impl Into<Path>,
    ) -> Result<(), Violations> {
        match NegotiationRole::sender_of(message) {
            Some(sender) if sender == role => Err(violation(
                path,
                codes::NOT_ALLOWED,
                format!("a {role} does not receive a {message}"),
            )),
            _ => Ok(()),
        }
    }

    /// We may send a message only if our side is the one that sends it.
    pub fn may_send(
        role: NegotiationRole,
        message: NegotiationMessageType,
        path: impl Into<Path>,
    ) -> Result<(), Violations> {
        match NegotiationRole::sender_of(message) {
            Some(sender) if sender != role => Err(violation(
                path,
                codes::NOT_ALLOWED,
                format!("only a {sender} sends a {message}"),
            )),
            _ => Ok(()),
        }
    }

    /// The pid in the route must be the one this connector minted.
    pub fn path_is_own_pid(
        path_id: &str,
        own_pid: Option<&str>,
        path: impl Into<Path>,
    ) -> Result<(), Violations> {
        let path = path.into();
        match own_pid {
            Some(pid) => DspRules::correlate_pids(path_id, pid, path),
            None => Err(violation(
                path,
                codes::MISSING,
                "the process has no pid of ours",
            )),
        }
    }

    /// A requested offer must be one we published, on the target the request names.
    pub fn offer_published(
        published: Option<&CatalogOffer>,
        requested: Option<&OfferFields>,
        path: impl Into<Path>,
    ) -> Result<(), Violations> {
        let path = path.into();
        let Some(published) = published else {
            return Err(violation(
                path,
                codes::NOT_ALLOWED,
                "the offer is not published in the catalog",
            ));
        };
        match requested.and_then(|o| o.target.as_deref()) {
            Some(target) if target != published.entity => Err(violation(
                path,
                codes::NOT_ALLOWED,
                format!(
                    "the offer is published on {}, not on {target}",
                    published.entity
                ),
            )),
            _ => Ok(()),
        }
    }

    /// Has an IRI scheme (`did:`, `https:`, `urn:`...); a bare name such as a nickname does not.
    fn is_iri(id: &str) -> bool {
        id.split_once(':').is_some_and(|(scheme, rest)| {
            !rest.is_empty()
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        })
    }

    /// Verifies that an inbound agreement matches the peer, target, and ODRL rules of the last offer.
    pub fn agreement_matches_negotiation(
        peer_id: &str,
        expected_target: Option<&str>,
        last_offer_content: Option<&Value>,
        agreement: Option<&AgreementFields>,
        agreement_content: Option<&Value>,
    ) -> Result<(), Violations> {
        let Some(agreement) = agreement else {
            return Err(violation(
                "agreement",
                codes::MISSING,
                "agreement is missing",
            ));
        };
        let mut violations = Violations::new();

        if let (Some(assigner), Some(assignee)) =
            (agreement.assigner.as_deref(), agreement.assignee.as_deref())
        {
            if assigner == assignee {
                violations.extend(violation(
                    "agreement.assignee",
                    codes::NOT_ALLOWED,
                    "agreement assigner and assignee cannot be identical",
                ));
            }
            // ODRL parties are IRIs: only a peer known by one can be held to the assigner.
            if Self::is_iri(peer_id) && assigner != peer_id {
                violations.extend(violation(
                    "agreement.assigner",
                    codes::NOT_ALLOWED,
                    format!("agreement assigner {assigner} does not match provider peer {peer_id}"),
                ));
            }
        }

        if let (Some(expected), Some(actual)) = (expected_target, agreement.target.as_deref())
            && actual != expected
        {
            violations.extend(violation(
                "agreement.target",
                codes::NOT_ALLOWED,
                format!(
                    "agreement target {actual} does not match negotiated offer target {expected}"
                ),
            ));
        }

        if let (Some(offer_doc), Some(agr_doc)) = (last_offer_content, agreement_content) {
            let offer_perms = Self::extract_rule_actions(offer_doc, "permission");
            if !offer_perms.is_empty() {
                let agr_perms = Self::extract_rule_actions(agr_doc, "permission");
                if agr_perms != offer_perms {
                    violations.extend(violation(
                        "agreement.permission",
                        codes::NOT_ALLOWED,
                        "agreement permissions do not match the negotiated offer",
                    ));
                }
            }
            for clause in ["prohibition", "obligation"] {
                let offer_actions = Self::extract_rule_actions(offer_doc, clause);
                let agr_actions = Self::extract_rule_actions(agr_doc, clause);
                if agr_actions != offer_actions {
                    violations.extend(violation(
                        format!("agreement.{clause}"),
                        codes::NOT_ALLOWED,
                        format!("agreement {clause} rules do not match the negotiated offer"),
                    ));
                }
            }
        }

        if violations.is_empty() {
            Ok(())
        } else {
            Err(violations)
        }
    }

    fn extract_rule_actions(doc: &Value, clause: &str) -> Vec<String> {
        let Some(rules) = doc.get(clause) else {
            return Vec::new();
        };
        let list: Vec<&Value> = match rules {
            Value::Array(items) => items.iter().collect(),
            other @ Value::Object(_) => vec![other],
            _ => Vec::new(),
        };
        list.into_iter()
            .filter_map(|rule| rule.get("action").or_else(|| rule.get("odrl:action")))
            .flat_map(Self::normalize_action_values)
            .collect()
    }

    fn normalize_action_values(action: &Value) -> Vec<String> {
        match action {
            Value::String(s) => vec![Self::normalize_action_term(s)],
            Value::Object(map) => map
                .get("@id")
                .or_else(|| map.get("type"))
                .or_else(|| map.get("odrl:type"))
                .and_then(Value::as_str)
                .map(|s| vec![Self::normalize_action_term(s)])
                .unwrap_or_default(),
            Value::Array(arr) => arr.iter().flat_map(Self::normalize_action_values).collect(),
            _ => Vec::new(),
        }
    }

    fn normalize_action_term(raw: &str) -> String {
        raw.strip_prefix("http://www.w3.org/ns/odrl/2/")
            .or_else(|| raw.strip_prefix("odrl:"))
            .unwrap_or(raw)
            .to_string()
    }
}
