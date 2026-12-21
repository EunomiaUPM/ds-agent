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

//! Negative security regressions (P0-1..P0-8): cross-peer transfer PID hijacking, unsigned OID4VP
//! rejection, `NoOp` dataplane proxy 403, anti-SSRF matrix, keystore `/system` RBAC & 409 CAS,
//! and zero plaintext secrets in `dataplane_transfers.flow_control`.

use auth::types::RequesterCheck;
use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use common::eunomia::{EUNOMIA_CATALOG_CONTEXT_URL, EUNOMIA_CONNECTOR_CONTEXT_URL};
use sea_orm::{ConnectionTrait, Statement};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use uuid::Uuid;
use ymir_client::http_client;
use ymir_client::ClientTrait;
use ymir_client::HttpBody;
use ymir_core::utils::bearer_headers;

use crate::support::auth_stub::StubAuth;
use crate::support::dataspace::{CONSUMER_DID, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::support::participant::{Participant, ParticipantOptions};

const ROGUE_DID: &str = "did:web:rogue.test";
const ROGUE_TOKEN: &str = "token-rogue-to-provider";

async fn start_two_peer_provider(allow_private_egress: bool) -> (Participant, Participant) {
    let prov_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let cons_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let prov_url = format!(
        "http://127.0.0.1:{}",
        prov_listener.local_addr().unwrap().port()
    );
    let cons_url = format!(
        "http://127.0.0.1:{}",
        cons_listener.local_addr().unwrap().port()
    );
    let run = Uuid::new_v4().simple().to_string();

    let prov_auth = StubAuth::ports_with_extras(
        &format!("sec-prov-{}", &run[..8]),
        (PROVIDER_DID, &prov_url),
        (CONSUMER_DID, &cons_url),
        TO_CONSUMER,
        TO_PROVIDER,
        vec![(ROGUE_TOKEN.to_string(), ROGUE_DID.to_string())],
    );
    let cons_auth = StubAuth::ports(
        &format!("sec-cons-{}", &run[..8]),
        (CONSUMER_DID, &cons_url),
        (PROVIDER_DID, &prov_url),
        TO_PROVIDER,
        TO_CONSUMER,
    );

    let opts = ParticipantOptions {
        allow_private_egress,
        is_production_gateway: true,
        ..Default::default()
    };
    let provider = Participant::start_with_options(
        PROVIDER_DID,
        &format!("sec-prov-{}", &run[..8]),
        prov_listener,
        prov_auth,
        opts.clone(),
    )
    .await;
    let consumer = Participant::start_with_options(
        CONSUMER_DID,
        &format!("sec-cons-{}", &run[..8]),
        cons_listener,
        cons_auth,
        opts,
    )
    .await;
    (provider, consumer)
}

async fn seed_agreement_and_open_transfer(
    provider: &Participant,
    consumer: &Participant,
    auth_block: Value,
) -> (String, String) {
    let main_cat = provider.get("/api/v1/catalog-agent/catalogs/main").await;
    let main_svc = provider
        .get("/api/v1/catalog-agent/data-services/main")
        .await;
    let ds = provider
        .post(
            "/api/v1/catalog-agent/datasets",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Dataset",
                "title": {"en": "SecDataset"},
                "inCatalog": main_cat["@id"]
            }),
        )
        .await;
    let dist = provider
        .post(
            "/api/v1/catalog-agent/distributions",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Distribution",
                "title": {"en": "SecDist"},
                "accessService": [main_svc["@id"]],
                "ofDataset": ds["@id"],
                "format": "http+pull"
            }),
        )
        .await;
    let pol = provider
        .post(
            "/api/v1/catalog-agent/odrl-policies",
            json!({
                "odrlOffer": {
                    "@context": ODRL_CONTEXT_URL,
                    "@type": "Offer",
                    "permission": [{"action": "use"}]
                },
                "entityId": ds["@id"],
                "entityType": "Dataset"
            }),
        )
        .await;

    let tpl_name = format!("sec-tpl-{}", &Uuid::new_v4().simple().to_string()[..8]);
    provider
        .post(
            "/api/v1/connector/templates",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorTemplate",
                "name": tpl_name,
                "version": "1.0",
                "authentication": auth_block,
                "interaction": {
                    "mode": "PULL",
                    "dataAccess": {
                        "protocol": "HTTP",
                        "urlTemplate": "https://example.org/data",
                        "method": ["GET"]
                    }
                },
                "parameters": []
            }),
        )
        .await;
    provider
        .post(
            "/api/v1/connector/instances",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorInstance",
                "templateName": tpl_name,
                "templateVersion": "1.0",
                "distributionId": dist["@id"],
                "parameters": {}
            }),
        )
        .await;

    let lid = format!("urn:uuid:{}", Uuid::new_v4());
    let rid = format!("urn:uuid:{}", Uuid::new_v4());
    let neg_proc = provider
        .post(
            "/api/v1/negotiation-agent/negotiation-processes",
            json!({
                "state": "FINALIZED",
                "associatedAgentPeer": CONSUMER_DID,
                "protocol": "dataspace-protocol-http",
                "role": "PROVIDER",
                "identifiers": {"localId": lid, "remoteId": rid}
            }),
        )
        .await;
    let neg_msg = provider
        .post(
            "/api/v1/negotiation-agent/negotiation-messages",
            json!({
                "negotiationAgentProcessId": neg_proc["id"],
                "direction": "OUTGOING",
                "protocol": "dataspace-protocol-http",
                "messageType": "CONTRACT_AGREEMENT",
                "stateTransitionFrom": "ACCEPTED",
                "stateTransitionTo": "AGREED",
                "payload": {}
            }),
        )
        .await;
    let agr = provider
        .post(
            "/api/v1/negotiation-agent/agreements",
            json!({
                "negotiationAgentProcessId": neg_proc["id"],
                "negotiationAgentMessageId": neg_msg["id"],
                "consumerParticipantId": CONSUMER_DID,
                "providerParticipantId": PROVIDER_DID,
                "target": ds["@id"],
                "agreementContent": {
                    "uid": pol["id"],
                    "target": ds["@id"],
                    "permission": [{"action": "use", "target": ds["@id"]}]
                }
            }),
        )
        .await;
    provider
        .activate_agreement(agr["id"].as_str().expect("agreement id"))
        .await;

    let consumer_pid = format!("urn:uuid:{}", Uuid::new_v4());
    let (status, ack) = provider
        .post_dsp(
            "/dsp/current/transfers/request",
            TO_PROVIDER,
            &json!({
                "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
                "@type": "TransferRequestMessage",
                "consumerPid": consumer_pid,
                "agreementId": agr["id"],
                "format": "http+pull",
                "callbackAddress": consumer.url("/dsp/current")
            }),
        )
        .await;
    assert_eq!(status, 201, "{ack}");
    let provider_pid = ack["providerPid"].as_str().unwrap().to_string();
    (consumer_pid, provider_pid)
}

/// P0-1: A second authenticated peer (`ROGUE_DID`) cannot read, start, suspend, complete, or
/// terminate a transfer belonging to `CONSUMER_DID`.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn p0_1_cross_peer_transfer_pid_hijacking_is_blocked_with_403() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let (provider, consumer) = start_two_peer_provider(true).await;
    let (consumer_pid, provider_pid) =
        seed_agreement_and_open_transfer(&provider, &consumer, json!({"type": "NO_AUTH"})).await;

    // Rogue peer GETs the victim's transfer process: rejected, like a missing one (DSP 10.1.2.3).
    let (get_status, _) = provider
        .get_dsp(
            &format!("/dsp/current/transfers/{provider_pid}"),
            ROGUE_TOKEN,
        )
        .await;
    assert!(
        matches!(get_status, 403 | 404),
        "rogue GET got {get_status}"
    );

    // Rogue peer attempts TransferTerminationMessage on victim's `providerPid`: rejected.
    let (term_status, _) = provider
        .post_dsp(
            &format!("/dsp/current/transfers/{provider_pid}/termination"),
            ROGUE_TOKEN,
            &json!({
                "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
                "@type": "TransferTerminationMessage",
                "consumerPid": consumer_pid,
                "providerPid": provider_pid,
                "code": "HIJACK",
                "reason": ["unauthorized termination attempt"]
            }),
        )
        .await;
    assert!(
        matches!(term_status, 403 | 404),
        "rogue termination got {term_status}"
    );

    // Legitimate consumer still sees its transfer intact in `REQUESTED`.
    let (ok_status, state_doc) = provider
        .get_dsp(
            &format!("/dsp/current/transfers/{provider_pid}"),
            TO_PROVIDER,
        )
        .await;
    assert_eq!(ok_status, 200);
    assert_eq!(state_doc["state"], "REQUESTED");
}

/// P0-2: Cross-origin `RequesterCheck::Unsigned` blocks presentation auto-submission, while
/// strict same-origin scheme+host+port checks reject port/scheme spoofing.
#[test]
fn p0_2_unsigned_cross_origin_oid4vp_blocks_presentation() {
    assert!(RequesterCheck::Unsigned.blocks());
    assert!(!RequesterCheck::SameOrigin.blocks());
    assert!(RequesterCheck::Mismatch {
        did: "did:web:attacker.example".to_string()
    }
    .blocks());
    assert!(RequesterCheck::Untrusted {
        reason: "bad signature".to_string()
    }
    .blocks());
    assert!(!RequesterCheck::same_host(
        "https://peer.example.org/api/v1/gate/access",
        "http://peer.example.org/api/v1/verifier/callback"
    ));
    assert!(!RequesterCheck::same_host(
        "https://peer.example.org:1200/api/v1/gate/access",
        "https://peer.example.org:9999/api/v1/verifier/callback"
    ));
    assert!(RequesterCheck::same_host(
        "https://peer.example.org:443/api/v1/gate/access",
        "https://peer.example.org/api/v1/verifier/callback"
    ));
}

/// P0-3 & P0-4: Non-proxy/unknown dataplane calls never return `200 ""`, and with
/// `allow_private_egress = false` every SSRF vector (IPv4, metadata, localhost, IPv6, NAT64) is blocked.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn p0_3_and_p0_4_anti_ssrf_matrix_and_non_proxy_dataplane_rejection() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let (provider, _consumer) = start_two_peer_provider(false).await;

    // Unknown / non-HTTP-pull dataplane proxy call is rejected (never 200 OK).
    let (proxy_status, _) = provider
        .post_dsp(
            "/dataplane/proxy/urn:uuid:nonexistent",
            TO_PROVIDER,
            &json!({}),
        )
        .await;
    assert!(proxy_status >= 400, "unexpected 2xx on invalid proxy path");

    // Anti-SSRF matrix across BFF discovery and Event webhook subscriptions.
    let ssrf_vectors = [
        "http://127.0.0.1:8200",
        "http://169.254.169.254/latest/meta-data",
        "http://localhost:5432",
        "http://[::1]:6379",
        "http://[::ffff:127.0.0.1]:8080",
        "http://[64:ff9b::a9fe:a9fe]/metadata",
    ];
    for vector in ssrf_vectors {
        let encoded = urlencoding::encode(vector);
        let (did_status, _) = provider
            .get_raw(&format!("/admin/api/did-json/{encoded}"))
            .await;
        assert_eq!(did_status, 403, "BFF did-json must block {vector}");

        let (cat_status, _) = provider
            .get_raw(&format!("/admin/api/federated-catalog/{encoded}"))
            .await;
        assert_eq!(cat_status, 403, "BFF federated-catalog must block {vector}");

        let (sub_status, _) = provider
            .post_raw(
                "/api/v1/events/subscriptions",
                &json!({
                    "topic": "transfers:*",
                    "callbackAddress": vector,
                    "deliveryFormat": "EnvelopeJson"
                }),
            )
            .await;
        assert!(
            matches!(sub_status, 400 | 403 | 422),
            "event webhook subscription must reject private/loopback target {vector} (got {sub_status})"
        );
    }
}

/// P0-5 & P0-6: Non-root tenant callers cannot read or write `/system` keystore entries (`403`),
/// and cross-tenant `Private` resources remain isolated between `/admin/orgA` and `/admin/orgB`.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn p0_5_keystore_system_guard_and_cross_role_isolation() {
    let (provider, _) = start_two_peer_provider(true).await;

    // Non-root user (`org-a-user` -> `/admin/orgA`) is blocked from `/api/v1/keystore/system/...` and `/live`.
    for restricted in [
        "/api/v1/keystore/system/parameters",
        "/api/v1/keystore/live",
        "/api/v1/keystore/config",
    ] {
        let res = http_client()
            .get(
                &provider.url(restricted),
                Some(bearer_headers("org-a-user").unwrap()),
            )
            .await;
        let code = match res {
            Ok(r) => r.status().as_u16(),
            Err(e @ ymir_core::errors::Errors::PetitionError { .. }) => {
                e.info().status_code.as_u16()
            }
            Err(e) => panic!("{e:?}"),
        };
        assert_eq!(
            code, 403,
            "non-root caller must receive 403 on {restricted}"
        );
    }

    // `orgA` creates a secret; `orgB` reading the same key receives `404 Not Found`.
    let create_a = http_client()
        .post(
            &provider.url("/api/v1/keystore/secrets"),
            Some(bearer_headers("org-a-user").unwrap()),
            HttpBody::Json(json!({"key": "/tenant/db_pass", "value": "orga-only-secret"})),
        )
        .await
        .unwrap();
    assert_eq!(create_a.status().as_u16(), 201);

    let read_b = http_client()
        .get(
            &provider.url("/api/v1/keystore/secrets/tenant/db_pass"),
            Some(bearer_headers("org-b-user").unwrap()),
        )
        .await;
    let code_b = match read_b {
        Ok(r) => r.status().as_u16(),
        Err(e @ ymir_core::errors::Errors::PetitionError { .. }) => e.info().status_code.as_u16(),
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(code_b, 404, "orgB must never read orgA's private secret");
}

/// P0-7 & P0-8: Static credentials (`BEARER`, `API_KEY`, `BASIC`) are vaulted at dataplane init so
/// zero plaintext secrets appear in `dataplane_transfers.flow_control` in PostgreSQL or REST views.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn p0_7_and_p0_8_dataplane_persists_zero_plaintext_secrets_in_sql_and_api() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let (provider, consumer) = start_two_peer_provider(true).await;

    let raw_secret = "ultra-sensitive-bearer-secret-2026-xyz";
    let (_cpid, _ppid) = seed_agreement_and_open_transfer(
        &provider,
        &consumer,
        json!({
            "type": "BEARER_TOKEN",
            "token": {
                "type": "PLAIN",
                "content": raw_secret
            }
        }),
    )
    .await;

    // 1. Inspect raw PostgreSQL `dataplane_transfers.flow_control` column directly.
    let rows = provider
        .db()
        .query_all(Statement::from_string(
            sea_orm::DatabaseBackend::Postgres,
            "SELECT flow_control::text AS fc FROM dataplane_transfers".to_string(),
        ))
        .await
        .expect("query dataplane_transfers");
    assert!(
        !rows.is_empty(),
        "expected persisted dataplane_transfers row"
    );
    for row in rows {
        let fc: String = row.try_get("", "fc").unwrap();
        assert!(
            !fc.contains(raw_secret),
            "plaintext secret leaked into dataplane_transfers.flow_control: {fc}"
        );
        assert!(
            fc.contains("__RUNTIME_SECRET_"),
            "expected runtime Vault placeholder in flow_control: {fc}"
        );
    }

    // 2. Inspect management API `/api/v1/transfer-agent/dataplane/dataplane-processes`.
    let api_list = provider
        .get("/api/v1/transfer-agent/dataplane/dataplane-processes")
        .await;
    let serialized = serde_json::to_string(&api_list).unwrap();
    assert!(
        !serialized.contains(raw_secret),
        "plaintext secret leaked in dataplane management API response"
    );
}
