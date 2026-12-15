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

//! The published contracts' records: a stored agreement as ODRL, its states and when it holds.

use chrono::{Duration, Utc};
use serde_json::{json, Value};
use urn::Urn;

use crate::facades::agreement::{AgreementState, StoredAgreement};

const AGREEMENT: &str = "urn:agreement:tck-1";

fn stored(content: Value, target: &str) -> StoredAgreement {
    StoredAgreement {
        id: AGREEMENT.into(),
        target: target.into(),
        provider_participant_id: "did:web:provider".into(),
        consumer_participant_id: "did:web:consumer".into(),
        agreement_content: content,
        state: AgreementState::Active,
        signed_at: None,
        valid_until: None,
    }
}

fn id() -> Urn {
    AGREEMENT.parse().unwrap()
}

/// Parties, target and id come from the stored agreement, even when its content is partial.
#[test]
fn partial_content_still_yields_the_agreement() {
    let agreement = stored(json!({"uid": AGREEMENT}), "urn:dataset:1")
        .into_odrl(&id())
        .unwrap();
    assert_eq!(agreement.id.to_string(), AGREEMENT);
    assert_eq!(agreement.target.to_string(), "urn:dataset:1");
    assert_eq!(agreement.assigner, "did:web:provider");
    assert_eq!(agreement.assignee, "did:web:consumer");
    assert!(agreement.permission.is_none());
}

/// Well-formed ODRL rules in the content are kept.
#[test]
fn odrl_rules_in_the_content_are_kept() {
    let agreement = stored(json!({"permission": [{"action": "use"}]}), "urn:dataset:1")
        .into_odrl(&id())
        .unwrap();
    assert_eq!(agreement.permission.map(|p| p.len()), Some(1));
}

/// A stored target that is not a URN cannot fix a transfer.
#[test]
fn a_target_that_is_not_a_urn_is_rejected() {
    assert!(stored(json!({}), "dataset one").into_odrl(&id()).is_err());
}

/// The agent's API JSON reads into the record, ignoring the fields consumers do not need.
#[test]
fn the_api_view_reads_into_the_record() {
    let view = json!({
        "id": AGREEMENT, "userId": "u", "target": "urn:dataset:1",
        "providerParticipantId": "did:web:provider", "consumerParticipantId": "did:web:consumer",
        "agreementContent": {}, "state": "ACTIVE"
    });
    let record: StoredAgreement = serde_json::from_value(view).unwrap();
    assert_eq!(record, stored(json!({}), "urn:dataset:1"));
}

/// Only an ACTIVE agreement is handed over as held.
#[test]
fn an_ended_agreement_is_not_held() {
    let mut record = stored(json!({}), "urn:dataset:1");
    record.state = AgreementState::Expired;
    assert!(record.into_held(&id(), Utc::now()).is_err());
}

/// An ACTIVE agreement past its validity no longer holds, even before the monitor sees it.
#[test]
fn an_agreement_past_its_validity_is_not_held() {
    let mut record = stored(json!({}), "urn:dataset:1");
    record.valid_until = Some(Utc::now() - Duration::seconds(1));
    assert!(record.into_held(&id(), Utc::now()).is_err());
}

/// An ACTIVE agreement inside its window is held with its instants.
#[test]
fn an_active_agreement_in_its_window_is_held() {
    let until = Utc::now() + Duration::days(1);
    let mut record = stored(json!({}), "urn:dataset:1");
    record.valid_until = Some(until);
    let held = record.into_held(&id(), Utc::now()).unwrap();
    assert_eq!(held.valid_until, Some(until));
}

/// Only REQUESTED to ACTIVE and ACTIVE to a final state are allowed.
#[test]
fn states_move_only_forward() {
    use AgreementState::*;
    assert!(Requested.can_become(Active));
    assert!(Active.can_become(Expired));
    assert!(!Requested.can_become(Revoked));
    assert!(!Fulfilled.can_become(Active));
    assert!(!Active.can_become(Requested));
}
