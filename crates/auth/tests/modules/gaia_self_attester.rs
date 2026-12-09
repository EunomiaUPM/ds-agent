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

//! GaiaSelfAttesterModule: issuing the connector's own Gaia-X credentials into its wallet.

use std::sync::Arc;

use auth::http::AuthRouter;
use auth::modules::GaiaSelfAttesterModule;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::test_utils::scopes::TestUsers;
use serde_json::json;
use tower::ServiceExt;
use ymir_core::errors::Errors;
use ymir_data::entities::wallet::vc;
use ymir_oauth::token_validator::MockOauthTokenValidatorTrait;
use ymir_oid4vc::issuance::VcBody;

use crate::support::builders::{signed_vc, stored_vc, vc_claims};
use crate::support::mocks::Doubles;
use ymir_gaiax::vc_types as gx;

/// Both credentials are signed and stored in the wallet as JWTs.
#[tokio::test]
async fn root_signs_and_stores_both_credentials() {
    let mut d = Doubles::default();
    d.wallet.expect_retrieve_all_vcs().returning(|| {
        Ok(vec![vc::Model {
            vc_type: gx::VAT_ID,
            parsed_document: json!({ "credentialSubject": { "id": "did:web:me" } }),
            ..stored_vc()
        }])
    });
    d.gaia
        .expect_generate_legal_person()
        .withf(|registration| registration == "did:web:me")
        .returning(|_| Ok(vc_claims("LegalPerson")));
    d.gaia
        .expect_generate_terms_cons_vc()
        .returning(|| Ok(vc_claims("Issuer")));
    d.issuer
        .expect_sign_claims()
        .times(2)
        .returning(|claims| Ok(signed_vc(claims)));
    d.wallet
        .expect_store_vc()
        .withf(|plan| matches!(&plan.vc_body, VcBody::Jwt(jwt) if jwt.ends_with(".c2lnbmVk")))
        .times(2)
        .returning(|_| Ok(stored_vc()));

    d.core()
        .generate_gaia_vcs(&TestUsers::root())
        .await
        .unwrap();
}

/// The credentials attest the shared connector identity, so only the root issues them.
#[tokio::test]
async fn other_users_cannot_issue_them() {
    let result = Doubles::default()
        .core()
        .generate_gaia_vcs(&TestUsers::user("ana", "/admin/upm"))
        .await;
    assert!(result.is_err());
}

/// Calling Gaia-X methods when unconfigured returns `FeatureNotImplError` (501) instead of panicking.
#[tokio::test]
async fn unconfigured_gaia_returns_not_implemented_without_panicking() {
    let core = Doubles::default().core_without_gaia();
    assert!(!core.has_gaia());

    let err = core
        .generate_gaia_vcs(&TestUsers::root())
        .await
        .expect_err("unconfigured gaia should fail cleanly");
    assert!(matches!(err, Errors::FeatureNotImplError { .. }));

    let cert_err = core
        .certificate_numbers(&TestUsers::root())
        .await
        .expect_err("unconfigured gaia certificate_numbers should fail cleanly");
    assert!(matches!(cert_err, Errors::FeatureNotImplError { .. }));
}

/// `AuthRouter` omits `/api/v1/gaia/*` routes (returning 404) when Gaia-X is not configured.
#[tokio::test]
async fn auth_router_returns_404_for_gaia_routes_when_unconfigured() {
    let core = Arc::new(Doubles::default().core_without_gaia());
    let mut validator = MockOauthTokenValidatorTrait::new();
    validator
        .expect_validate_token()
        .returning(|_| Ok(TestUsers::root()));
    let router = AuthRouter::new(core, Arc::new(validator)).router();

    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/gaia/generate-vcs")
        .header("authorization", "Bearer test-root-token")
        .body(Body::empty())
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

/// `certificate_numbers`, `request_compliance`, `dispatcher_extensions`, `authorize_dispatcher`,
/// `resolve_dispatcher`, `present_to_dispatcher`, and `request_notary` refusal handling work end-to-end.
#[tokio::test]
async fn gaia_certificate_notary_compliance_and_dispatcher_flows() {
    use crate::support::builders::presentation_request;
    use auth::types::gaia::{
        CertificateNumber, ComplianceForm, DispatcherAuthorize, DispatcherPresent, NotaryForm,
        NotaryNumber,
    };
    use auth::types::response::VerifierCheck;
    use axum::routing::get;
    use axum::{Json, Router as AxumRouter};
    use ymir_oid4vc::verification::VerifierProof;

    // Spawn in-process mock Gaia-X Notary & Dispatcher HTTP endpoints.
    let gaia_server = AxumRouter::new()
        .route(
            "/registration-numbers/vat-id/{number}",
            get(|| async {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "message": "VAT number not found in VIES" })),
                )
            }),
        )
        .route(
            "/api/ecosystem-compliance/extensions",
            get(|| async {
                Json(json!([{
                    "trustScope": "gx:pico",
                    "name": "Gaia-X Pico Compliance",
                    "oid4vc": true
                }]))
            }),
        )
        .route(
            "/oid4vp/authorize",
            get(|| async { "openid4vp://dispatcher.example?request_uri=https://d.example/req" }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, gaia_server).await;
    });
    let base_url = format!("http://{addr}");

    let mut d = Doubles::default();
    d.gaia.expect_certificate_numbers().returning(|| {
        Ok(vec![CertificateNumber {
            kind: NotaryNumber::VatId,
            number: "ESB12345678".to_string(),
        }])
    });
    d.wallet.expect_retrieve_all_vcs().returning(|| {
        Ok(vec![vc::Model {
            vc_type: gx::VAT_ID,
            ..stored_vc()
        }])
    });
    d.wallet
        .expect_request_compliance()
        .withf(|req| req.url == "https://compliance.example/api" && req.types.len() == 3)
        .returning(|_| Ok(stored_vc()));
    d.wallet.expect_resolve_oid4vp().returning(|_| {
        Ok(presentation_request(
            VerifierProof::SignedBy {
                did: "did:web:dispatcher.example".to_string(),
            },
            "https://dispatcher.example/verify",
        ))
    });
    d.wallet
        .expect_preview_oid4vp()
        .returning(|_| Err(Errors::not_impl("no preview", None)));
    d.wallet.expect_present_oid4vp().times(1).returning(|_, _| {
        Ok(Some(
            "openid-credential-offer://dispatcher?credential_offer={}".into(),
        ))
    });
    d.wallet
        .expect_process_oid4vci()
        .times(1)
        .returning(|_| Ok(()));

    let core = d.core();
    let root = TestUsers::root();

    // 1. Certificate numbers
    let nums = core.certificate_numbers(&root).await.unwrap();
    assert_eq!(nums.len(), 1);
    assert_eq!(nums[0].number, "ESB12345678");

    // 2. Notary refusal extracts JSON `message` into ForbiddenError
    let notary_err = core
        .request_notary(
            &root,
            NotaryForm {
                url: base_url.clone(),
                kind: NotaryNumber::VatId,
                number: "ES0000".to_string(),
                vcid: None,
            },
        )
        .await
        .unwrap_err();
    assert!(notary_err.reason().contains("VAT number not found in VIES"));

    // 3. Compliance request
    let comp_vc = core
        .request_compliance(
            &root,
            ComplianceForm {
                url: "https://compliance.example/api".to_string(),
                vcid: Some("urn:vc:comp-1".to_string()),
            },
        )
        .await
        .unwrap();
    assert_eq!(comp_vc.id, "vc-1");

    // 4. Dispatcher extensions, authorize, resolve, and present + OID4VCI offer redemption
    let exts = core.dispatcher_extensions(&root, &base_url).await.unwrap();
    assert_eq!(exts.len(), 1);

    let oidc = core
        .authorize_dispatcher(
            &root,
            DispatcherAuthorize {
                url: base_url,
                trust_scope: "gx:pico".to_string(),
                compliance_level: Some("1".to_string()),
                vcid: None,
            },
        )
        .await
        .unwrap();
    assert!(oidc.uri.starts_with("openid4vp://dispatcher.example"));

    let resolved = core.resolve_dispatcher(&root, &oidc.uri).await.unwrap();
    assert_eq!(
        resolved.verifier,
        VerifierCheck::Signed {
            did: "did:web:dispatcher.example".to_string()
        }
    );

    let outcome = core
        .present_to_dispatcher(
            &root,
            DispatcherPresent {
                uri: oidc.uri,
                choice: None,
            },
        )
        .await
        .unwrap();
    assert!(outcome.received);
    assert!(outcome.redirect_uri.is_none());
}
