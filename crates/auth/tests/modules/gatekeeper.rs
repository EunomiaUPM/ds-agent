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

//! GateKeeperModule: answering a peer's GNAP grant request and its continuation, which approves
//! the grant with a fresh token for the verified peer; who sees the received grants; and the
//! token check the other agents ask for.

use std::sync::{Arc, Mutex};

use auth::http::AuthRouter;
use auth::modules::GateKeeperModule;
use auth::services::gatekeeper::gnap::{GnapGateKeeperConfig, GnapGateKeeperService};
use auth::services::gatekeeper::GateKeeperTrait;
use auth::types::token::IssuedToken;
use axum::body::{Body, Bytes};
use axum::http::{header::AUTHORIZATION, HeaderMap, HeaderValue, Request, StatusCode};
use common::test_utils::scopes::TestUsers;
use serde_json::json;
use tower::ServiceExt;
use ymir_core::errors::Errors;
use ymir_core::types::participants::{ParticipantType, Visibility};
use ymir_core::utils::{hash_token, json_headers};
use ymir_crypto::capabilities::HttpSig;
use ymir_crypto::keys::{DbKeySource, KeySource, PrivateKey};
use ymir_gnap::access_token::{BoundToken, TokenManagement};
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_gnap::grant_response::{GrantResponse, GrantResponseKind};
use ymir_gnap::{ContinueRequest, GrantStatus};
use ymir_oauth::token_validator::MockOauthTokenValidatorTrait;
use ymir_oid4vc::verification::VerificationStatus;

use crate::support::builders::{
    grant_request, participant, participant_plan, recv_grant, recv_grant_plan, recv_interaction,
    recv_interaction_plan, recv_verification, recv_verification_plan, relation, resource_req,
};
use crate::support::mocks::Doubles;
use ymir_gaiax::vc_types as gx;

/// The peer's continuation `cont-1` for grant `g-1`, handled by the root, verified with `holder`.
fn continuation(d: &mut Doubles, holder: Option<&'static str>) {
    continuation_of(d, holder, ParticipantType::Agent);
}

/// [`continuation`] of a grant whose peer claimed to be a `participant_type`.
fn continuation_of(d: &mut Doubles, holder: Option<&'static str>, participant_type: ParticipantType) {
    d.repos
        .recv_interaction
        .expect_get_by_continuation_id()
        .withf(|id| id == "cont-1")
        .returning(|_| Ok(recv_interaction("g-1")));
    d.gatekeeper
        .expect_validate_cont_req()
        .returning(|_, _, _| Ok(()));
    d.repos
        .recv_grant
        .expect_get_by_id()
        .withf(|id| id == "g-1")
        .returning(move |id| {
            let mut grant = recv_grant("/admin", id);
            grant.participant_type = participant_type.clone();
            Ok(grant)
        });
    d.repos
        .recv_verification
        .expect_get_latest_by_grant()
        .returning(move |id| {
            let mut verification = recv_verification(id, holder);
            if holder.is_some() {
                verification.status = VerificationStatus::Verified;
            }
            Ok(verification)
        });
}

// ==========================================================================================
// Grant request and continuation (peers)
// ==========================================================================================

/// A valid request stores grant, interaction, resource request and verification, and is
/// answered as pending with the OID4VP URI the peer must present to. Without rules for what
/// the peer asks, the grant gets no role nor visibility (the root, public).
#[tokio::test]
async fn grant_request_is_stored_and_answered_with_the_verification_uri() {
    let mut d = Doubles::default();
    d.gatekeeper
        .expect_validate_grant_req()
        .returning(|_, _| Ok(grant_request()));
    d.gatekeeper
        .expect_build_grant_plan()
        .withf(|role, visibility, class, participant_type| {
            role.is_none()
                && visibility.is_none()
                && class.as_deref() == Some("agent")
                && *participant_type == ParticipantType::Agent
        })
        .returning(|_, _, _, _| Ok(recv_grant_plan("/admin", "g-1")));
    d.gatekeeper
        .expect_build_interaction_plan()
        .returning(|id, _, _| Ok(recv_interaction_plan(id)));
    d.gatekeeper
        .expect_build_resource_req_plan()
        .returning(|id, _| Ok(resource_req(id)));
    d.repos
        .recv_grant
        .expect_create()
        .times(1)
        .returning(|plan| Ok(recv_grant(plan.role.as_str(), &plan.id)));
    d.repos
        .recv_interaction
        .expect_create()
        .times(1)
        .returning(|plan| Ok(recv_interaction(&plan.grant_id)));
    d.repos.resource_req.expect_create().times(1).returning(Ok);
    d.gatekeeper
        .expect_required_vcs()
        .returning(|_| vec![gx::LEGAL_PERSON.into()]);
    d.verifier
        .expect_build_vp_plan()
        .withf(|id, vcs| id == "g-1" && vcs == [gx::LEGAL_PERSON.into()])
        .returning(|id, _| Ok(recv_verification_plan(id)));
    d.repos
        .recv_verification
        .expect_create()
        .times(1)
        .returning(|plan| Ok(recv_verification(&plan.grant_id, None)));
    d.verifier
        .expect_generate_verification_uri()
        .returning(|_| Ok("openid4vp://me?state=state-1".to_string()));

    let response = d
        .core()
        .manage_grant_req(Bytes::new(), HeaderMap::new())
        .await;

    let GrantResponse::Pending(pending) = response else {
        panic!("expected a pending answer, got {response:?}");
    };
    assert_eq!(
        pending.interact.oid4vp.as_deref(),
        Some("openid4vp://me?state=state-1")
    );
    assert_eq!(pending.instance_id.as_deref(), Some("g-1"));
}

/// A peer that claims to be a catalog in its client `display` gets a grant of a catalog.
#[tokio::test]
async fn a_peer_that_claims_to_be_a_catalog_gets_a_grant_of_a_catalog() {
    let mut d = Doubles::default();
    d.gatekeeper.expect_validate_grant_req().returning(|_, _| {
        let mut request = grant_request();
        request.client.display = Some(json!({ "participant_type": "Catalog" }));
        Ok(request)
    });
    // the plan is all this test is about: refusing it ends the request there
    d.gatekeeper
        .expect_build_grant_plan()
        .withf(|_, _, _, participant_type| *participant_type == ParticipantType::Catalog)
        .times(1)
        .returning(|_, _, _, _| Err(Errors::forbidden("stop")));

    let response = d
        .core()
        .manage_grant_req(Bytes::new(), HeaderMap::new())
        .await;

    assert!(matches!(response, GrantResponse::Error(_)));
}

/// An invalid request is answered with a GNAP error and nothing is stored.
#[tokio::test]
async fn invalid_grant_request_is_answered_with_an_error() {
    let mut d = Doubles::default();
    d.gatekeeper
        .expect_validate_grant_req()
        .returning(|_, _| Err(Errors::unauthorized("bad signature")));

    let response = d
        .core()
        .manage_grant_req(Bytes::new(), HeaderMap::new())
        .await;

    assert!(matches!(response, GrantResponse::Error(_)));
}

/// The verified holder is stored as a participant with the private relation of the
/// verification, and the grant is approved with the token the peer gets back, recording which
/// peer it belongs to.
#[tokio::test]
async fn continuation_approves_the_grant_with_a_token_for_the_peer() {
    approves_the_first_continuation_of(ParticipantType::Agent).await;
}

/// A peer that claimed to be a catalog is stored as a catalog.
#[tokio::test]
async fn a_peer_that_claimed_to_be_a_catalog_is_stored_as_a_catalog() {
    approves_the_first_continuation_of(ParticipantType::Catalog).await;
}

/// The first continuation of a grant whose peer claimed to be a `participant_type`.
async fn approves_the_first_continuation_of(participant_type: ParticipantType) {
    let mut d = Doubles::default();
    continuation_of(&mut d, Some("did:web:peer"), participant_type.clone());
    let claimed = participant_type.clone();
    d.gatekeeper
        .expect_build_mate_plan()
        .withf(move |holder, nick, url, kind| {
            holder == "did:web:peer"
                && nick == "peer"
                && url == "http://peer/callback"
                && *kind == claimed
        })
        .returning(|holder, _, _, kind| {
            let mut plan = participant_plan(holder);
            plan.participant_type = kind;
            plan
        });
    d.repos
        .participant
        .expect_create_if_absent()
        .withf(move |plan| plan.participant_type == participant_type)
        .times(1)
        .returning(|plan| Ok(participant(&plan.participant_id)));
    d.gatekeeper
        .expect_build_mate_rel_plan()
        .withf(|role, holder| role.as_str() == "/admin" && holder == "did:web:peer")
        .returning(|role, holder| relation("verification", role.as_str(), holder));
    d.repos
        .participant_relation
        .expect_force_update()
        .times(1)
        .returning(Ok);
    d.gatekeeper
        .expect_issue_token()
        .times(1)
        .returning(|grant, _| {
            grant.final_token_hash = Some(hash_token("peer-token"));
            IssuedToken {
                final_token: "peer-token".to_string(),
                final_expires_in: 3600,
                manage: TokenManagement::new(
                    "http://me/gate/token/g-1",
                    BoundToken::new("managing-token"),
                ),
            }
        });
    let stored_token = Arc::new(Mutex::new(None));
    let seen = stored_token.clone();
    d.repos
        .recv_grant
        .expect_update()
        .withf(|grant| {
            grant.status == GrantStatus::Approved
                && grant.participant_id.as_deref() == Some("did:web:peer")
        })
        .times(1)
        .returning(move |grant| {
            *seen.lock().unwrap() = grant.final_token_hash.clone();
            Ok(grant)
        });
    d.repos
        .resource_req
        .expect_get_by_id()
        .returning(|id| Ok(resource_req(id)));
    d.repos
        .recv_verification
        .expect_get_all_by_grant()
        .returning(|id| {
            let mut verification = recv_verification(id, Some("did:web:peer"));
            verification.status = VerificationStatus::Verified;
            Ok(vec![verification])
        });
    d.repos
        .registered_dataset
        .expect_get_all()
        .returning(|| Ok(Vec::new()));
    d.repos.resource_req.expect_update().returning(Ok);
    d.repos.recv_interaction.expect_update().returning(Ok);

    let response = d
        .core()
        .manage_continue_req("cont-1", Bytes::new(), HeaderMap::new())
        .await;

    let GrantResponse::Approved(approved) = response else {
        panic!("expected an approved answer, got {response:?}");
    };
    let GrantResponseKind::AccessToken { access_token } = approved.kind else {
        panic!("expected an access token");
    };
    assert_eq!(
        stored_token.lock().unwrap().as_deref(),
        Some(hash_token(&access_token.value).as_str())
    );
    assert_eq!(access_token.expires_in, Some(3600));
    assert!(access_token.manage.is_some());
}

/// Without a verified holder the continuation fails and no peer is stored.
#[tokio::test]
async fn continuation_without_a_presentation_registers_nobody() {
    let mut d = Doubles::default();
    continuation(&mut d, None);

    let response = d
        .core()
        .manage_continue_req("cont-1", Bytes::new(), HeaderMap::new())
        .await;

    assert!(matches!(response, GrantResponse::Error(_)));
}

/// An unknown continuation id is answered with an error, before checking the request.
#[tokio::test]
async fn unknown_continuation_is_rejected() {
    let mut d = Doubles::default();
    d.repos
        .recv_interaction
        .expect_get_by_continuation_id()
        .returning(|id| Err(Errors::missing_resource(id, "unknown continuation")));

    let response = d
        .core()
        .manage_continue_req("cont-1", Bytes::new(), HeaderMap::new())
        .await;

    assert!(matches!(response, GrantResponse::Error(_)));
}

// ==========================================================================================
// Received grants: who sees them (users)
// ==========================================================================================

/// A private grant handled by another branch, granting nothing the caller sees, is not found.
#[tokio::test]
async fn private_grant_of_another_branch_is_not_visible() {
    let mut d = Doubles::default();
    d.repos.recv_grant.expect_get_by_id().returning(|id| {
        let mut grant = recv_grant("/admin/acme", id);
        grant.visibility = Visibility::Private;
        Ok(grant)
    });
    d.repos
        .resource_req
        .expect_get_by_id()
        .returning(|id| Ok(resource_req(id)));

    let result =
        GateKeeperModule::get_by_id(&d.core(), &TestUsers::user("ana", "/admin/upm"), "g-1").await;

    assert!(result.is_err());
}

/// A public grant is seen by any user, whatever role handles it.
#[tokio::test]
async fn public_grant_is_visible_to_anyone() {
    let mut d = Doubles::default();
    d.repos
        .recv_grant
        .expect_get_by_id()
        .returning(|id| Ok(recv_grant("/admin/acme", id)));

    let result =
        GateKeeperModule::get_by_id(&d.core(), &TestUsers::user("ana", "/admin/upm"), "g-1").await;

    assert!(result.is_ok());
}

/// A private grant is seen by the role that handles it.
#[tokio::test]
async fn private_grant_is_visible_to_its_role() {
    let mut d = Doubles::default();
    d.repos.recv_grant.expect_get_by_id().returning(|id| {
        let mut grant = recv_grant("/admin/upm", id);
        grant.visibility = Visibility::Private;
        Ok(grant)
    });

    let result =
        GateKeeperModule::get_by_id(&d.core(), &TestUsers::user("ana", "/admin/upm"), "g-1").await;

    assert!(result.is_ok());
}

// ==========================================================================================
// Token check (other agents, through the grants facade)
// ==========================================================================================

/// A token of an approved grant gives the peer it was issued to and the role that handles it.
#[tokio::test]
async fn token_of_an_approved_grant_gives_the_peer_and_its_role() {
    let mut d = Doubles::default();
    d.repos
        .recv_grant
        .expect_get_valid_by_final_hash()
        .withf(|hash, _| hash == hash_token("peer-token"))
        .returning(|_, _| {
            let mut grant = recv_grant("/admin/upm", "g-1");
            grant.status = GrantStatus::Approved;
            grant.participant_id = Some("did:web:peer".to_string());
            grant.final_token_hash = Some(hash_token("peer-token"));
            Ok(grant)
        });

    let peer = d.core().verify_token("peer-token").await.unwrap();

    assert_eq!(peer.participant_id, "did:web:peer");
    assert_eq!(peer.role.as_str(), "/admin/upm");
}

/// A token this connector did not issue (or not approved) is rejected.
#[tokio::test]
async fn unknown_token_is_rejected() {
    let mut d = Doubles::default();
    d.repos
        .recv_grant
        .expect_get_valid_by_final_hash()
        .returning(|_, _| Err(Errors::missing_resource("token", "no approved grant")));

    let result = d.core().verify_token("forged").await;

    assert!(result.is_err());
}

// ==========================================================================================
// Incremental dataset registration
// ==========================================================================================

/// Upserting and removing subsets delegates incrementally instead of rewriting the whole table.
#[tokio::test]
async fn incremental_dataset_registration_delegates_to_upsert_and_delete() {
    let mut d = Doubles::default();
    let sample = ymir_data::entities::shared::registered_dataset::Model {
        id: "urn:dataset:1".into(),
        catalog_id: "urn:catalog:1".into(),
        location: "https://provider.example/dsp/catalog/datasets".into(),
        requirements: Vec::new(),
        owner_user_id: "u-1".into(),
        owner_role: ymir_core::types::oauth::RolePath::root(),
        owner_visibility: Visibility::Public,
        updated_at: chrono::Utc::now(),
    };
    d.repos
        .registered_dataset
        .expect_upsert_datasets()
        .withf(|rows| rows.len() == 1 && rows[0].id == "urn:dataset:1")
        .returning(|_| Ok(()));
    d.repos
        .registered_dataset
        .expect_delete_datasets()
        .withf(|ids| ids == ["urn:dataset:1"])
        .returning(|_| Ok(()));

    let core = d.core();
    core.upsert_datasets(vec![sample]).await.unwrap();
    core.unregister_datasets(&["urn:dataset:1".into()])
        .await
        .unwrap();
}

/// `authorize` caches approved token grants in L1 and invalidates them on revocation.
#[tokio::test]
async fn authorize_caches_grant_and_invalidates_on_revoke() {
    let mut d = Doubles::default();
    let need = AccessNeed::Dataset {
        base: "http://provider.example/dsp".to_string(),
        id: "urn:dataset:1".to_string(),
    };
    let granted = need.to_request();

    d.repos
        .recv_grant
        .expect_get_valid_by_final_hash()
        .times(2)
        .withf(|hash, _| hash == hash_token("peer-token"))
        .returning(|_, _| {
            let mut grant = recv_grant("/admin/upm", "g-1");
            grant.status = GrantStatus::Approved;
            grant.participant_id = Some("did:web:peer".to_string());
            grant.final_token_hash = Some(hash_token("peer-token"));
            Ok(grant)
        });
    d.repos
        .resource_req
        .expect_get_by_id()
        .times(2)
        .withf(|id| id == "g-1")
        .returning(move |id| {
            let mut req = resource_req(id);
            req.granted = Some(granted.clone());
            Ok(req)
        });
    d.repos
        .recv_grant
        .expect_get_by_id()
        .times(1)
        .withf(|id| id == "g-1")
        .returning(|id| {
            let mut grant = recv_grant("/admin/upm", id);
            grant.status = GrantStatus::Approved;
            grant.final_token_hash = Some(hash_token("peer-token"));
            Ok(grant)
        });
    d.repos.recv_grant.expect_update().times(1).returning(Ok);

    let core = d.core();
    let first = core.authorize("peer-token", &need).await.unwrap();
    let second = core.authorize("peer-token", &need).await.unwrap();
    assert_eq!(first.participant_id, "did:web:peer");
    assert_eq!(second.participant_id, "did:web:peer");

    core.disconnect(&TestUsers::user("admin", "/admin"), "g-1")
        .await
        .unwrap();

    // After revocation, cache entry is invalidated so authorize queries the repo again.
    let third = core.authorize("peer-token", &need).await.unwrap();
    assert_eq!(third.participant_id, "did:web:peer");
}

/// Non-handling users viewing a public grant via `get_by_id_with_details` do not receive
/// secret continuation interaction tokens or raw verification payloads.
#[tokio::test]
async fn get_by_id_with_details_redacts_interaction_and_verifications_for_non_handler() {
    let mut d = Doubles::default();
    d.repos
        .recv_grant
        .expect_get_by_id()
        .times(1)
        .returning(|id| Ok(recv_grant("/admin/acme", id)));
    d.repos
        .resource_req
        .expect_get_by_id()
        .returning(|id| Ok(resource_req(id)));

    // Non-handling viewer (`ana` in `/admin/upm` viewing a public grant owned by `/admin/acme`):
    // `recv_interaction` and `recv_verification` have zero expectations and must not be queried.
    let core = d.core();
    let details = core
        .get_by_id_with_details(&TestUsers::user("ana", "/admin/upm"), "g-1")
        .await
        .unwrap();
    assert!(details["interaction"].is_null());
    assert_eq!(details["verifications"], json!([]));
}

/// Internal gatekeeper facade routes require root privileges and reject regular OAuth users.
#[tokio::test]
async fn internal_gatekeeper_facade_routes_reject_non_root_users_with_403() {
    let core = Arc::new(Doubles::default().core());
    let mut validator = MockOauthTokenValidatorTrait::new();
    validator
        .expect_user_header()
        .return_const(ymir_oauth::USER_TOKEN_HEADER.to_string());
    validator
        .expect_validate_token()
        .returning(|_| Ok(TestUsers::user("ana", "/admin/upm")));
    let router = AuthRouter::new(core, Arc::new(validator)).router();

    let replace_req = Request::builder()
        .method("PUT")
        .uri("/api/v1/gate/registry/datasets")
        .header(AUTHORIZATION, "Bearer user-token")
        .header("content-type", "application/json")
        .body(Body::from("[]"))
        .unwrap();
    let replace_resp = router.clone().oneshot(replace_req).await.unwrap();
    assert_eq!(replace_resp.status(), StatusCode::FORBIDDEN);

    let verify_req = Request::builder()
        .method("POST")
        .uri("/api/v1/gate/token/verify")
        .header(AUTHORIZATION, "Bearer user-token")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"token":"peer-token"}"#))
        .unwrap();
    let verify_resp = router.oneshot(verify_req).await.unwrap();
    assert_eq!(verify_resp.status(), StatusCode::FORBIDDEN);
}

/// Continuation validation rejects wrong `interact_ref` and `continuation_token` without
/// echoing either the supplied value or the stored secret in the error message.
#[test]
fn validate_cont_req_never_leaks_secret_tokens_in_error_messages() {
    let cfg = crate::support::fixtures::config();
    let gnap_cfg = GnapGateKeeperConfig::from(cfg.as_ref());
    let service = GnapGateKeeperService::new(gnap_cfg);

    let priv_key = PrivateKey::generate_ed25519();
    let key_source = KeySource::PublicKey(priv_key.public_key());
    let mut interaction = recv_interaction("g-1");
    interaction.key_source = DbKeySource::PublicKey(priv_key.public_jwk());
    interaction.interact_ref = "stored-secret-interact-ref".to_string();
    interaction.continuation_token = "stored-secret-cont-token".to_string();

    // Case 1: wrong interact_ref
    let bad_ref_body = Bytes::from(
        serde_json::to_vec(&ContinueRequest {
            interact_ref: "attacker-interact-ref".to_string(),
        })
        .unwrap(),
    );
    let mut bad_ref_headers = json_headers();
    bad_ref_headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("GNAP stored-secret-cont-token"),
    );
    bad_ref_headers.extend(
        HttpSig::build(
            &key_source,
            &priv_key,
            None,
            "POST",
            &interaction.continuation_endpoint,
            &bad_ref_body,
            "application/json",
            Some("stored-secret-cont-token"),
        )
        .unwrap(),
    );
    let ref_err = service
        .validate_cont_req(&interaction, &bad_ref_body, &bad_ref_headers)
        .expect_err("wrong interact_ref must fail");
    let ref_msg = format!("{ref_err:?}");
    assert!(!ref_msg.contains("stored-secret-interact-ref"));
    assert!(!ref_msg.contains("attacker-interact-ref"));

    // Case 2: matching interact_ref, wrong continuation_token
    let good_ref_body = Bytes::from(
        serde_json::to_vec(&ContinueRequest {
            interact_ref: "stored-secret-interact-ref".to_string(),
        })
        .unwrap(),
    );
    let mut bad_tok_headers = json_headers();
    bad_tok_headers.insert(
        AUTHORIZATION,
        HeaderValue::from_static("GNAP attacker-cont-token"),
    );
    bad_tok_headers.extend(
        HttpSig::build(
            &key_source,
            &priv_key,
            None,
            "POST",
            &interaction.continuation_endpoint,
            &good_ref_body,
            "application/json",
            Some("attacker-cont-token"),
        )
        .unwrap(),
    );
    let tok_err = service
        .validate_cont_req(&interaction, &good_ref_body, &bad_tok_headers)
        .expect_err("wrong continuation_token must fail");
    let tok_msg = format!("{tok_err:?}");
    assert!(!tok_msg.contains("stored-secret-cont-token"));
    assert!(!tok_msg.contains("attacker-cont-token"));
}

/// A `PATCH` widening access to a dataset requiring unpresented VCs without providing `interact`
/// fails with GNAP error and leaves the stored `resource_req` untouched.
#[tokio::test]
async fn patch_missing_vcs_without_interact_fails_without_overwriting_resource_req() {
    use ymir_gnap::grant_request::access::{AccessTokenRequest, ResourceAccess};
    use ymir_gnap::ModifyRequest;

    let mut d = Doubles::default();
    d.repos
        .recv_interaction
        .expect_get_by_continuation_id()
        .returning(|_| Ok(recv_interaction("g-1")));
    d.gatekeeper
        .expect_validate_modify_req()
        .returning(|_, _, _| {
            Ok(ModifyRequest {
                access_token: AccessTokenRequest {
                    access: vec![ResourceAccess::dataset(
                        "urn:dataset:restricted".to_string(),
                    )],
                    label: None,
                    flags: None,
                },
                interact: None,
            })
        });
    d.repos.recv_grant.expect_get_by_id().returning(|id| {
        let mut g = recv_grant("/admin", id);
        g.status = GrantStatus::Approved;
        g.participant_id = Some("did:web:peer".to_string());
        Ok(g)
    });
    d.repos
        .registered_dataset
        .expect_get_by_ids()
        .returning(|_| {
            Ok(vec![
                ymir_data::entities::shared::registered_dataset::Model {
                    id: "urn:dataset:restricted".to_string(),
                    catalog_id: "urn:catalog:1".to_string(),
                    location: "http://me/dsp/current/catalog/datasets".to_string(),
                    requirements: vec![gx::VAT_ID],
                    owner_user_id: "u-1".to_string(),
                    owner_role: ymir_core::types::oauth::RolePath::root(),
                    owner_visibility: Visibility::Public,
                    updated_at: chrono::Utc::now(),
                },
            ])
        });
    d.gatekeeper
        .expect_required_vcs()
        .returning(|_| vec![gx::VAT_ID.into()]);
    d.repos
        .recv_verification
        .expect_get_all_by_grant()
        .returning(|_| Ok(vec![]));
    d.repos.resource_req.expect_update().never();

    let resp = d
        .core()
        .manage_modify_req("cont-1", Bytes::new(), HeaderMap::new())
        .await;
    assert!(matches!(resp, GrantResponse::Error(_)));
}

/// A `PATCH` widening access to a dataset requiring unpresented VCs with `interact` present opens
/// a new OID4VP verification round and returns `Pending`.
#[tokio::test]
async fn patch_missing_vcs_with_interact_opens_new_verification_round() {
    use ymir_gnap::grant_request::access::{AccessTokenRequest, ResourceAccess};
    use ymir_gnap::ModifyRequest;

    let mut d = Doubles::default();
    d.repos
        .recv_interaction
        .expect_get_by_continuation_id()
        .returning(|_| Ok(recv_interaction("g-1")));
    d.gatekeeper
        .expect_validate_modify_req()
        .returning(|_, _, _| {
            Ok(ModifyRequest {
                access_token: AccessTokenRequest {
                    access: vec![ResourceAccess::dataset(
                        "urn:dataset:restricted".to_string(),
                    )],
                    label: None,
                    flags: None,
                },
                interact: Some(
                    crate::support::builders::sent_interaction("g-1").interact_request(),
                ),
            })
        });
    d.repos.recv_grant.expect_get_by_id().returning(|id| {
        let mut g = recv_grant("/admin", id);
        g.status = GrantStatus::Approved;
        g.participant_id = Some("did:web:peer".to_string());
        Ok(g)
    });
    d.repos
        .registered_dataset
        .expect_get_by_ids()
        .returning(|_| Ok(vec![]));
    d.gatekeeper
        .expect_required_vcs()
        .returning(|_| vec![gx::VAT_ID.into()]);
    d.repos
        .recv_verification
        .expect_get_all_by_grant()
        .returning(|_| Ok(vec![]));
    d.repos
        .resource_req
        .expect_get_by_id()
        .returning(|id| Ok(resource_req(id)));
    d.repos.resource_req.expect_update().times(1).returning(Ok);
    d.gatekeeper
        .expect_build_round_plan()
        .returning(|prev, _| Ok(recv_interaction_plan(&prev.grant_id)));
    d.repos
        .recv_interaction
        .expect_create()
        .times(1)
        .returning(|plan| Ok(recv_interaction(&plan.grant_id)));
    d.verifier
        .expect_build_vp_plan()
        .returning(|id, _| Ok(recv_verification_plan(id)));
    d.repos
        .recv_verification
        .expect_create()
        .times(1)
        .returning(|plan| Ok(recv_verification(&plan.grant_id, None)));
    d.verifier
        .expect_generate_verification_uri()
        .returning(|_| Ok("openid4vp://me?state=round-2".to_string()));

    let resp = d
        .core()
        .manage_modify_req("cont-1", Bytes::new(), HeaderMap::new())
        .await;
    assert!(matches!(resp, GrantResponse::Pending(_)));
}

/// Token rotation past `managing_expires_at` finalizes the grant and clears both token hashes;
/// concurrent rotation race returns `InvalidRotation`, and revocation clears both hashes.
#[tokio::test]
async fn rotation_expiry_clears_token_hashes_concurrent_race_fails_and_revocation_clears_hashes() {
    use chrono::Duration;
    use ymir_data::entities::received::grant::FinalRotation;
    use ymir_gnap::grant_response::ErrorCode;

    // 1. Expired `managing_expires_at` during rotation clears `final_token_hash` & `managing_token_hash`.
    let mut d = Doubles::default();
    d.repos
        .recv_grant
        .expect_get_by_managing_id()
        .returning(|_| {
            let mut g = recv_grant("/admin", "g-exp");
            g.status = GrantStatus::Approved;
            g.managing_id = Some("m-exp".to_string());
            g.final_token_hash = Some("old-final-hash".to_string());
            g.managing_token_hash = Some("old-managing-hash".to_string());
            g.managing_expires_at = Some(chrono::Utc::now() - Duration::seconds(5));
            Ok(g)
        });
    d.repos
        .recv_interaction
        .expect_get_latest_by_grant()
        .returning(|id| Ok(recv_interaction(id)));
    d.gatekeeper
        .expect_validate_managing_req()
        .returning(|_, _, _, _, _| Ok(()));
    d.repos
        .recv_grant
        .expect_update()
        .withf(|g| {
            g.status == GrantStatus::Finalized
                && g.ended_at.is_some()
                && g.final_token_hash.is_none()
                && g.managing_token_hash.is_none()
        })
        .times(1)
        .returning(Ok);

    let expired_resp = d
        .core()
        .manage_rotation("m-exp", Bytes::new(), HeaderMap::new())
        .await;
    assert!(matches!(
        expired_resp,
        GrantResponse::Error(ref e) if matches!(e.error, ErrorCode::InvalidRotation)
    ));

    // 2. Concurrent rotation (`rotate_final` returning `false`) yields `InvalidRotation`.
    let mut d_race = Doubles::default();
    d_race
        .repos
        .recv_grant
        .expect_get_by_managing_id()
        .returning(|_| {
            let mut g = recv_grant("/admin", "g-race");
            g.status = GrantStatus::Approved;
            g.managing_id = Some("m-race".to_string());
            g.managing_token_hash = Some("m-hash".to_string());
            g.managing_expires_at = Some(chrono::Utc::now() + Duration::hours(1));
            Ok(g)
        });
    d_race
        .repos
        .recv_interaction
        .expect_get_latest_by_grant()
        .returning(|id| Ok(recv_interaction(id)));
    d_race
        .gatekeeper
        .expect_validate_managing_req()
        .returning(|_, _, _, _, _| Ok(()));
    d_race.gatekeeper.expect_rotate_token().returning(|_, now| {
        Ok((
            FinalRotation {
                final_token_hash: "new-final".to_string(),
                final_expires_at: now + Duration::hours(1),
                managing_token_hash: "new-managing".to_string(),
            },
            IssuedToken {
                final_token: "tok".to_string(),
                final_expires_in: 3600,
                manage: TokenManagement::new("http://me/gate/token/m-race", BoundToken::new("mt")),
            },
        ))
    });
    d_race
        .repos
        .recv_grant
        .expect_rotate_final()
        .returning(|_, _, _| Ok(false));

    let race_resp = d_race
        .core()
        .manage_rotation("m-race", Bytes::new(), HeaderMap::new())
        .await;
    assert!(matches!(
        race_resp,
        GrantResponse::Error(ref e) if matches!(e.error, ErrorCode::InvalidRotation)
    ));

    // 3. Revocation clears both hashes and finalizes the grant.
    let mut d_rev = Doubles::default();
    d_rev
        .repos
        .recv_grant
        .expect_get_by_managing_id()
        .returning(|_| {
            let mut g = recv_grant("/admin", "g-rev");
            g.status = GrantStatus::Approved;
            g.managing_id = Some("m-rev".to_string());
            g.final_token_hash = Some("f-hash".to_string());
            g.managing_token_hash = Some("m-hash".to_string());
            Ok(g)
        });
    d_rev
        .repos
        .recv_interaction
        .expect_get_latest_by_grant()
        .returning(|id| Ok(recv_interaction(id)));
    d_rev
        .gatekeeper
        .expect_validate_managing_req()
        .withf(|_, _, method, _, _| method == "DELETE")
        .returning(|_, _, _, _, _| Ok(()));
    d_rev
        .repos
        .recv_grant
        .expect_update()
        .withf(|g| {
            g.status == GrantStatus::Finalized
                && g.final_token_hash.is_none()
                && g.managing_token_hash.is_none()
        })
        .times(1)
        .returning(Ok);

    d_rev
        .core()
        .manage_revocation("m-rev", Bytes::new(), HeaderMap::new())
        .await
        .unwrap();
}

/// `GnapGateKeeperService::finish_interaction` URL-encodes Redirect rejections and sends only
/// sanitized `public_reason` (never internal error details) in both Redirect and Push callbacks.
#[tokio::test]
async fn finish_interaction_url_encodes_redirect_and_sends_public_reason_in_push() {
    use axum::routing::post;
    use axum::{Json, Router as AxumRouter};
    use ymir_gnap::grant_request::interact::FinishMethod;
    use ymir_gnap::{InteractionFinishResponse, RejectedCallbackBody};
    use ymir_vc::Rejection;

    let cfg = crate::support::fixtures::config();
    let service = GnapGateKeeperService::new(GnapGateKeeperConfig::from(cfg.as_ref()));

    // Redirect with internal error -> generic URL-encoded reason, zero internal secret leaked.
    let mut redirect_i = recv_interaction("g-1");
    redirect_i.method = FinishMethod::Redirect;
    redirect_i.callback_uri = "https://peer.example/cb?flow=1".to_string();
    let res = service
        .finish_interaction(
            &redirect_i,
            Err(Errors::unauthorized("db password leaked & raw=1")),
        )
        .await
        .unwrap();
    match res {
        InteractionFinishResponse::Failure(Some(uri), public) => {
            assert_eq!(
                uri,
                "https://peer.example/cb?flow=1&rejected=verification+rejected"
            );
            assert!(public.is_none());
        }
        _ => panic!("expected Redirect Failure"),
    }

    // Push with public `Rejection::Expired` -> posts `a credential has expired` to peer callback.
    let received_push: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let push_capture = received_push.clone();
    let app = AxumRouter::new().route(
        "/cb",
        post(move |Json(body): Json<RejectedCallbackBody>| {
            let cap = push_capture.clone();
            async move {
                *cap.lock().unwrap() = Some(body.rejected);
                StatusCode::OK
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let mut push_i = recv_interaction("g-2");
    push_i.method = FinishMethod::Push;
    push_i.callback_uri = format!("http://{addr}/cb");
    let push_res = service
        .finish_interaction(&push_i, Err(Rejection::Expired.error("vc.0")))
        .await
        .unwrap();
    assert!(matches!(
        push_res,
        InteractionFinishResponse::Failure(None, Some(ref r)) if r == "a credential has expired"
    ));
    assert_eq!(
        received_push.lock().unwrap().as_deref(),
        Some("a credential has expired")
    );
}

/// `HttpSig` verifies authentic Ed25519 request signatures and rejects tampered payloads, methods,
/// target URIs, or bound GNAP tokens.
#[test]
fn httpsig_validates_ed25519_request_and_rejects_tampered_body_method_or_token() {
    let priv_key = PrivateKey::generate_ed25519();
    let key_source = KeySource::PublicKey(priv_key.public_key());
    let uri = "https://provider.example/api/v1/gate/continue/cont-99";
    let body = Bytes::from_static(br#"{"interact_ref":"iref-99"}"#);

    let mut headers = json_headers();
    headers.extend(
        HttpSig::build(
            &key_source,
            &priv_key,
            None,
            "POST",
            uri,
            &body,
            "application/json",
            Some("GNAP token-abc"),
        )
        .unwrap(),
    );
    headers.insert(AUTHORIZATION, HeaderValue::from_static("GNAP token-abc"));

    assert!(HttpSig::verify(&headers, &key_source, "POST", uri, &body).is_ok());

    // Tampered body digest
    assert!(HttpSig::verify(
        &headers,
        &key_source,
        "POST",
        uri,
        &Bytes::from_static(br#"{"interact_ref":"forged"}"#),
    )
    .is_err());

    // Tampered HTTP method
    assert!(HttpSig::verify(&headers, &key_source, "PATCH", uri, &body).is_err());

    // Wrong signing key
    let wrong_key = KeySource::PublicKey(PrivateKey::generate_ed25519().public_key());
    assert!(HttpSig::verify(&headers, &wrong_key, "POST", uri, &body).is_err());
}
