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

//! The federation API: without a federated catalog configured both routes answer 404, which the
//! GUI reads as "use the authority's directory".

use axum::body::Body;
use axum::http::{Request, StatusCode};
use catalog_agent::http::federation::FederationRouter;
use common_test_utils::scopes::TestUsers;
use tower::ServiceExt;

use crate::support::context::TestContext;

#[tokio::test]
async fn without_a_federation_both_routes_are_not_found() {
    let router = FederationRouter::new(TestContext::new().build()).router();

    for path in ["/", "/participants"] {
        let mut request = Request::get(path).body(Body::empty()).unwrap();
        request.extensions_mut().insert(TestUsers::alone("ana"));
        let response = router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}
