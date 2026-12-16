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

//! Violation codes of policies, 2000 to 2099; the number never changes, the name is what the API
//! and the GUI show.

use common::validation::{ViolationCode, Violations};

/// The codes and their names.
pub struct PolicyCodes;

impl PolicyCodes {
    /// The decision was Deny.
    pub const POLICY_DENIED: ViolationCode = ViolationCode(2000);
    /// The policies of the target could not be loaded or compiled.
    pub const POLICY_UNAVAILABLE: ViolationCode = ViolationCode(2001);
    /// Outside the admitted ODRL subset (duty, rightOperandReference, inheritFrom...).
    pub const POLICY_UNSUPPORTED: ViolationCode = ViolationCode(2010);
    /// Not an ODRL policy we can read: no type, a constraint without operator...
    pub const POLICY_MALFORMED: ViolationCode = ViolationCode(2011);
    /// A term with no piece in this release.
    pub const POLICY_TERM_NOT_COVERED: ViolationCode = ViolationCode(2012);
    /// The operator does not accept the kind of its left operand.
    pub const POLICY_OPERATOR_NOT_FOR_TYPE: ViolationCode = ViolationCode(2013);
    /// The right operand cannot be read as the kind of the left one.
    pub const POLICY_BAD_RIGHT_OPERAND: ViolationCode = ViolationCode(2014);
    /// No phase that decides the rule's action knows the left operand.
    pub const POLICY_OPERAND_NOT_PLACEABLE: ViolationCode = ViolationCode(2015);
    /// More rules, constraints or nesting than a policy may have.
    pub const POLICY_TOO_LARGE: ViolationCode = ViolationCode(2016);
    /// A rule whose constraints no value can meet, such as `count lt 3` and `count gt 5`.
    pub const POLICY_CONTRADICTION: ViolationCode = ViolationCode(2017);
    /// An offer whose permissions open different validity windows: one offer, one window.
    pub const POLICY_MULTIPLE_VALIDITY: ViolationCode = ViolationCode(2018);
    /// A duration longer than the connector lets an agreement hold.
    pub const POLICY_EXCEEDS_CONNECTOR_LIMIT: ViolationCode = ViolationCode(2019);
    /// A policy over something it may not govern, such as an offer on a catalog.
    pub const POLICY_TARGET_NOT_ALLOWED: ViolationCode = ViolationCode(2020);
    /// A term the vocabulary in force does not admit.
    pub const POLICY_TERM_NOT_IN_VOCABULARY: ViolationCode = ViolationCode(2021);
    /// A left operand measured by another service in a policy the dataplane decides.
    pub const POLICY_REMOTE_IN_DATA_ACCESS: ViolationCode = ViolationCode(2022);
    /// Decided at each data access, over a data plane that does not decide it.
    pub const POLICY_PHASE_UNENFORCED: ViolationCode = ViolationCode(2023);
    /// Governance does not let the peer discover the resource: to the peer, it does not exist.
    pub const POLICY_HIDDEN: ViolationCode = ViolationCode(2024);
    /// The peer sees the resource but governance does not grant what it asks, such as negotiating.
    pub const POLICY_NOT_GRANTED: ViolationCode = ViolationCode(2025);
    /// A rule of the other family: a capability in an offer, or a contract action in governance.
    pub const POLICY_WRONG_FAMILY: ViolationCode = ViolationCode(2026);
    /// A term this connector cannot know yet, such as verified credentials before auth reports
    /// them: stored, it would never hold.
    pub const POLICY_OPERAND_UNAVAILABLE: ViolationCode = ViolationCode(2027);

    /// A term its profile says nothing checks, where the policy decides: a commitment goes in an
    /// obligation or a prohibition.
    pub const POLICY_TERM_DECLARATIVE: ViolationCode = ViolationCode(2028);

    pub const NAMES: [(ViolationCode, &'static str); 21] = [
        (Self::POLICY_DENIED, "POLICY_DENIED"),
        (Self::POLICY_UNAVAILABLE, "POLICY_UNAVAILABLE"),
        (Self::POLICY_UNSUPPORTED, "POLICY_UNSUPPORTED"),
        (Self::POLICY_MALFORMED, "POLICY_MALFORMED"),
        (Self::POLICY_TERM_NOT_COVERED, "POLICY_TERM_NOT_COVERED"),
        (
            Self::POLICY_OPERATOR_NOT_FOR_TYPE,
            "POLICY_OPERATOR_NOT_FOR_TYPE",
        ),
        (Self::POLICY_BAD_RIGHT_OPERAND, "POLICY_BAD_RIGHT_OPERAND"),
        (
            Self::POLICY_OPERAND_NOT_PLACEABLE,
            "POLICY_OPERAND_NOT_PLACEABLE",
        ),
        (Self::POLICY_TOO_LARGE, "POLICY_TOO_LARGE"),
        (Self::POLICY_CONTRADICTION, "POLICY_CONTRADICTION"),
        (Self::POLICY_MULTIPLE_VALIDITY, "POLICY_MULTIPLE_VALIDITY"),
        (
            Self::POLICY_EXCEEDS_CONNECTOR_LIMIT,
            "POLICY_EXCEEDS_CONNECTOR_LIMIT",
        ),
        (Self::POLICY_TARGET_NOT_ALLOWED, "POLICY_TARGET_NOT_ALLOWED"),
        (
            Self::POLICY_TERM_NOT_IN_VOCABULARY,
            "POLICY_TERM_NOT_IN_VOCABULARY",
        ),
        (
            Self::POLICY_REMOTE_IN_DATA_ACCESS,
            "POLICY_REMOTE_IN_DATA_ACCESS",
        ),
        (Self::POLICY_PHASE_UNENFORCED, "POLICY_PHASE_UNENFORCED"),
        (Self::POLICY_HIDDEN, "POLICY_HIDDEN"),
        (Self::POLICY_NOT_GRANTED, "POLICY_NOT_GRANTED"),
        (Self::POLICY_WRONG_FAMILY, "POLICY_WRONG_FAMILY"),
        (
            Self::POLICY_OPERAND_UNAVAILABLE,
            "POLICY_OPERAND_UNAVAILABLE",
        ),
        (Self::POLICY_TERM_DECLARATIVE, "POLICY_TERM_DECLARATIVE"),
    ];

    /// What a peer may learn from a governance denial: 404 when it does not see the resource,
    /// 403 with a fixed message when it sees it; none for any other denial.
    pub fn peer_view(found: &Violations) -> Option<(u16, &'static str)> {
        let codes: Vec<ViolationCode> = found.iter().map(|v| v.code).collect();
        if codes.contains(&Self::POLICY_HIDDEN) {
            Some((404, "not found"))
        } else if codes.contains(&Self::POLICY_NOT_GRANTED) {
            Some((403, "POLICY_NOT_GRANTED: this is not granted to you"))
        } else {
            None
        }
    }

    /// `found` with the name of its code leading each message, so a reader of reasons sees it.
    pub fn named(found: Violations) -> Violations {
        let mut named = Violations::new();
        for violation in found.iter() {
            let mut violation = violation.clone();
            if let Some(name) = Self::name(violation.code) {
                violation.message = format!("{name}: {}", violation.message).into();
            }
            named.push(violation);
        }
        named
    }

    pub fn name(code: ViolationCode) -> Option<&'static str> {
        Self::NAMES
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, n)| *n)
    }
}
