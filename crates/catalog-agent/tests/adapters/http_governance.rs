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

//! The governance API over mocked repositories: what a participant is granted, for other agents.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use catalog_agent::data::repo::governance::MockGovernanceRepoTrait;
use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::governance::GovernancePolicy;
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::http::governance::GovernanceRouter;
use common::test_utils::scopes::TestUsers;
use serde_json::{json, Value};
use tower::ServiceExt;
use ymir_http::extract::PathId;

use crate::support::builders::{dataset, urn};
use crate::support::context::TestContext;

/// The participant comes in base64url, and the answer is the capabilities it holds.
#[tokio::test]
async fn capabilities_are_asked_by_participant() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, asked| Ok((*asked == urn(ResourceKind::Dataset, 3)).then(|| dataset(3, 1))));
    resources.expect_get_main().returning(|_| Ok(None));
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_of_resources().returning(|ids| {
        Ok(vec![GovernancePolicy {
            resource_id: ids[0].clone(),
            content: json!({"permission": [{"action": "eunomia:discover", "constraint": [
                {"leftOperand": "eunomia:participant", "operator": "eq",
                 "rightOperand": "did:web:lab%3A3000"}
            ]}]}),
            version: 1,
            updated_at: chrono::Utc::now(),
        }])
    });
    let ctx = TestContext::new()
        .resource_repo(resources)
        .governance_repo(repo)
        .build();
    let router = GovernanceRouter::new(ctx).router();

    for (peer, expected) in [("did:web:lab%3A3000", true), ("did:web:other", false)] {
        let mut request = Request::get(format!(
            "/{}/peers/{}",
            urn(ResourceKind::Dataset, 3),
            PathId::encode(peer)
        ))
        .body(Body::empty())
        .unwrap();
        request.extensions_mut().insert(TestUsers::alone("ana"));
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .unwrap();
        let answer: Value = serde_json::from_slice(&bytes).unwrap();
        let granted = answer["capabilities"] == json!(["discover"]);
        assert_eq!(granted, expected, "{peer}: {answer}");
    }
}
