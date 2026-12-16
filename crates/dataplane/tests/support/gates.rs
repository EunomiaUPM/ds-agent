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

//! Data access gates over one agreement, with the real engine deciding.

use std::sync::Arc;

use common::extensions::{ExtensionContext, ExtensionsConfig};
use dataplane::proxy::{DataAccessGate, GatedAgreement, MockTransferAgreementsTrait, UsageCounter};
use policy_api::entities::{AgreementContext, ContextPart, HeldCredentials};
use policy_api::odrl::{OdrlConstraint, OdrlPolicy};
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;

/// The extension points as at boot, with our engine.
pub fn frozen() -> FrozenExtensions {
    FrozenExtensions::freeze(
        ExtensionContext::bare(),
        ExtensionsConfig::default(),
        |tables| Arc::new(PolicyEngine::new(tables)),
    )
    .expect("the linked pieces freeze")
}

/// A gate over an agreement `c` signed, whose one permission holds under `constraints`.
pub fn gate_over(constraints: Vec<OdrlConstraint>) -> (DataAccessGate, Arc<UsageCounter>) {
    gate_holding(constraints, None)
}

/// The same gate, when `c` holds `credentials`.
pub fn gate_holding(
    constraints: Vec<OdrlConstraint>,
    credentials: Option<HeldCredentials>,
) -> (DataAccessGate, Arc<UsageCounter>) {
    let ext = frozen().knowing(ContextPart::Credentials);
    let policy = OdrlPolicy::agreement("urn:agreement:gold", "urn:dataset:1", "did:p", "did:c")
        .permit("odrl:use", constraints);
    let compiled = Arc::new(ext.compiler.compile(&policy).expect("compiles"));
    let mut agreements = MockTransferAgreementsTrait::new();
    agreements.expect_agreement_of().returning(move |_| {
        Ok(GatedAgreement {
            agreement: AgreementContext {
                id: "urn:agreement:gold".into(),
                assigner: "did:p".into(),
                assignee: "did:c".into(),
                signed_at: None,
                active: true,
                valid_until: None,
            },
            policies: vec![compiled.clone()],
            credentials: credentials.clone(),
        })
    });
    let usage = Arc::new(UsageCounter::in_memory());
    let gate = DataAccessGate::new(Arc::new(agreements), ext.pdp.clone(), usage.clone());
    (gate, usage)
}
