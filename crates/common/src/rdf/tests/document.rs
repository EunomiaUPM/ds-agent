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

//! Plain serde JSON-LD records (`JsonLd` and `JsonLdType`): tagging on output and checking on input.

use serde_json::json;
use ymir_core::types::JsonLd;

use crate::dsp_common::odrl::{OdrlPolicyInfo, ODRL_CONTEXT_URL};
use crate::eunomia::EUNOMIA_CONTEXT_URL;

/// An ODRL offer is written with the W3C context and its class.
#[test]
fn odrl_offer_is_written_as_an_odrl_offer() {
    let info: OdrlPolicyInfo =
        serde_json::from_value(json!({"permission": [{"action": "use"}]})).unwrap();
    let written = serde_json::to_value(JsonLd(info)).unwrap();
    assert_eq!(written["@context"], ODRL_CONTEXT_URL);
    assert_eq!(written["@type"], "Offer");
    assert_eq!(written["permission"][0]["action"], "use");
}

/// A body with the record's context or none is read; another context or type is refused.
#[test]
fn only_the_records_context_and_type_are_read() {
    let rules = json!({"permission": [{"action": "use"}]});
    let mut tagged = rules.clone();
    tagged["@context"] = json!([ODRL_CONTEXT_URL]);
    tagged["@type"] = json!("Offer");
    let mut other_context = rules.clone();
    other_context["@context"] = json!(EUNOMIA_CONTEXT_URL);
    let mut other_type = rules.clone();
    other_type["@type"] = json!("Agreement");

    assert!(serde_json::from_value::<JsonLd<OdrlPolicyInfo>>(rules).is_ok());
    assert!(serde_json::from_value::<JsonLd<OdrlPolicyInfo>>(tagged).is_ok());
    assert!(serde_json::from_value::<JsonLd<OdrlPolicyInfo>>(other_context).is_err());
    assert!(serde_json::from_value::<JsonLd<OdrlPolicyInfo>>(other_type).is_err());
}
