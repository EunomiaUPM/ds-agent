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

//! The policy stage of the DSP transfer request: the agreement's policy decides, with our engine
//! and the agreement served by a mocked negotiation facade.

use common_dsp::odrl::{
    OdrlAtomicConstraint, OdrlMessageConstraint, OdrlPermission, OdrlRightOperand, Operator,
};
use dataplane_spi::entities::TransferProfile;
use http::StatusCode;
use tower::ServiceExt;

use crate::http_dsp::{
    REQUEST_BODY, body_json, find_by_pid, post, router_over, router_under, store,
};

const CONSUMER_PID: &str = "urn:uuid:32541fe6-c580-409e-85a8-8a9a32fbe833";

/// `use` while `dateTime < until`.
fn use_until(until: &str) -> Vec<OdrlPermission> {
    vec![OdrlPermission {
        action: "use".into(),
        constraint: Some(vec![OdrlMessageConstraint::Atomic(OdrlAtomicConstraint {
            right_operand: OdrlRightOperand::Str(until.into()),
            left_operand: "dateTime".into(),
            operator: Operator::Lt,
            other: Default::default(),
        })]),
        ..OdrlPermission::default()
    }]
}

/// Before the agreement's limit date the request is accepted.
#[tokio::test]
async fn request_before_the_limit_is_accepted() {
    let store = store();
    let response = router_under(
        &store,
        Some("did:example:consumer"),
        use_until("2999-01-01"),
    )
    .oneshot(post("/request", REQUEST_BODY, Some("tok")))
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
}

/// After the agreement's limit date the request is denied with POLICY_DENIED and nothing is stored.
#[tokio::test]
async fn request_after_the_limit_is_denied() {
    let store = store();
    let response = router_under(
        &store,
        Some("did:example:consumer"),
        use_until("2020-01-01"),
    )
    .oneshot(post("/request", REQUEST_BODY, Some("tok")))
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_json(response).await;
    assert_eq!(body["@type"], "TransferError");
    let reason = body["reason"][0].as_str().unwrap_or_default();
    assert!(
        reason.contains("POLICY_DENIED") && reason.contains("odrl:dateTime"),
        "{body}"
    );
    assert!(find_by_pid(&store, CONSUMER_PID).is_none());
}

/// An agreement with terms this release cannot evaluate denies instead of ignoring them.
#[tokio::test]
async fn request_under_an_uncovered_term_is_denied() {
    let mut permission = use_until("2999-01-01");
    if let Some(OdrlMessageConstraint::Atomic(c)) = permission[0]
        .constraint
        .as_mut()
        .and_then(|c| c.first_mut())
    {
        c.left_operand = "spatial".into();
    }
    let response = router_under(&store(), Some("did:example:consumer"), permission)
        .oneshot(post("/request", REQUEST_BODY, Some("tok")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_json(response).await;
    assert!(body.to_string().contains("POLICY_UNAVAILABLE"), "{body}");
}

/// A use count needs a data plane that decides each access; a bare `use` does not.
#[tokio::test]
async fn a_count_over_an_unenforcing_data_plane_is_denied() {
    let mut counted = use_until("10");
    if let Some(OdrlMessageConstraint::Atomic(c)) =
        counted[0].constraint.as_mut().and_then(|c| c.first_mut())
    {
        c.left_operand = "count".into();
    }
    let ask = |permission| {
        router_over(
            &store(),
            Some("did:example:consumer"),
            permission,
            &[TransferProfile::HTTP_PULL],
        )
        .oneshot(post("/request", REQUEST_BODY, Some("tok")))
    };
    let denied = ask(counted).await.unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let body = body_json(denied).await;
    assert!(
        body.to_string().contains("POLICY_PHASE_UNENFORCED"),
        "{body}"
    );

    let mut bare = use_until("2999-01-01");
    bare[0].constraint = None;
    assert_eq!(ask(bare).await.unwrap().status(), StatusCode::CREATED);
}
