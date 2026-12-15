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

//! OfferTerms: when a requested offer keeps the published terms.

use negotiation_agent::protocols::dsp::entities::offer_terms::OfferTerms;
use serde_json::json;

/// Identity, prefixes and a lone rule object do not change the terms.
#[test]
fn identity_and_form_are_ignored() {
    let published = json!({"permission": [{"action": "use"}]});
    let requested = json!({
        "@id": "urn:offer:1", "@type": "Offer", "target": "urn:dataset:1",
        "assigner": "did:web:p",
        "odrl:permission": {"odrl:action": "odrl:use", "target": "urn:dataset:1"}
    });
    assert!(OfferTerms::same(&published, &requested));
}

/// A request that drops a constraint is a counteroffer.
#[test]
fn a_dropped_constraint_is_a_counteroffer() {
    let published = json!({"permission": [{"action": "use", "constraint": [
        {"leftOperand": "dateTime", "operator": "lt", "rightOperand": "2027-01-01"}
    ]}]});
    let requested = json!({"permission": [{"action": "use"}]});
    assert!(!OfferTerms::same(&published, &requested));
}

/// A number written as text, as the DSP catalog sends it, keeps the published terms.
#[test]
fn a_number_as_text_is_the_same_term() {
    let published = json!({"permission": [{"action": "use", "constraint": [
        {"leftOperand": "count", "operator": "lt", "rightOperand": 1000}
    ]}]});
    let requested = json!({"permission": [{"action": "use", "constraint": [
        {"leftOperand": "count", "operator": "lt", "rightOperand": "1000"}
    ]}]});
    assert!(OfferTerms::same(&published, &requested));
}
