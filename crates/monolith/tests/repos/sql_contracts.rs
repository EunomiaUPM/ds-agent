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

//! SQL persistence contracts over real PostgreSQL: `If-Match` 412, FK 409 conflicts, atomic
//! DCAT-AP import rollback, UoW/CAS 409, composite cursor tie-breaking, persisted idempotency,
//! connectors in use, keystore `VersionConflict -> 409`, and outbox `Pending` recovery.

use std::collections::HashSet;
use std::time::Duration;

use common_dsp::eunomia::{EUNOMIA_CATALOG_CONTEXT_URL, EUNOMIA_CONNECTOR_CONTEXT_URL};
use common_dsp::odrl::ODRL_CONTEXT_URL;
use sea_orm::{ConnectionTrait, Statement};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use uuid::Uuid;
use ymir_client::{http_client, ClientTrait, HttpBody};
use ymir_core::utils::bearer_headers;

use crate::support::auth_stub::StubAuth;
use crate::support::dataspace::{Dataspace, CONSUMER_DID, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::support::participant::{Participant, ParticipantOptions};

/// Verifies `catalog-agent` GIN/title filtering, `If-Match` 412 optimistic locking, FK 409 conflict
/// when deleting referenced templates/datasets, and transactional rollback on invalid DCAT-AP import.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn catalog_gin_filters_if_match_412_fk_409_and_atomic_import_rollback() {
    let ds = Dataspace::start().await;
    let p = &ds.provider;

    let main_cat = p.get("/api/v1/catalog-agent/catalogs/main").await;
    let main_svc = p.get("/api/v1/catalog-agent/data-services/main").await;

    // 1. Create dataset + distribution and filter via JSONB/GIN title query.
    let created_ds = p
        .post(
            "/api/v1/catalog-agent/datasets",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Dataset",
                "title": {"en": "AirQualityMadrid2026"},
                "inCatalog": main_cat["@id"]
            }),
        )
        .await;
    let ds_id = created_ds["@id"].as_str().expect("dataset @id");

    let filtered = p
        .get("/api/v1/catalog-agent/datasets?title=AirQualityMadrid2026")
        .await;
    let graph = filtered["@graph"].as_array().expect("@graph array");
    assert!(graph.iter().any(|item| item["@id"] == ds_id));

    // 2. Stale `If-Match` ETag on PUT returns `412 Precondition Failed`.
    let mut headers = bearer_headers("owner").unwrap();
    headers.insert("If-Match", "\"999\"".parse().unwrap());
    let put_res = http_client()
        .put(
            &p.url(&format!("/api/v1/catalog-agent/datasets/{ds_id}")),
            Some(headers),
            HttpBody::Json(json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Dataset",
                "@id": ds_id,
                "title": {"en": "MutatedWithStaleEtag"},
                "inCatalog": main_cat["@id"]
            })),
        )
        .await;
    let status = match put_res {
        Ok(r) => r.status().as_u16(),
        Err(e @ ymir_core::errors::Errors::PetitionError { .. }) => e.info().status_code.as_u16(),
        Err(e) => panic!("unexpected error: {e:?}"),
    };
    assert_eq!(status, 412, "stale If-Match must return 412");

    // 3. A policy template another template references cannot be deleted (409 Conflict).
    p.post(
        "/api/v1/catalog-agent/policy-templates",
        json!({
            "id": "fk-guard-constraint",
            "version": "1.0",
            "kind": "constraint",
            "controlPoints": ["validity"],
            "content": {"leftOperand": "eunomia:sinceAgreement", "operator": "lteq", "rightOperand": "P7D"},
            "parameters": {}
        }),
    )
    .await;
    p.post(
        "/api/v1/catalog-agent/policy-templates",
        json!({
            "id": "fk-guard-policy",
            "version": "1.0",
            "kind": "policy",
            "controlPoints": ["negotiation"],
            "content": {"permission": [{"action": "use", "constraint": [{"@ref": "fk-guard-constraint@1.0"}]}]},
            "parameters": {}
        }),
    )
    .await;
    let (del_tpl_status, _) = p
        .delete_raw("/api/v1/catalog-agent/policy-templates/fk-guard-constraint/1.0")
        .await;
    assert_eq!(
        del_tpl_status, 409,
        "in-use policy template must return 409"
    );

    // 4. Distribution referencing dataset exists; verify invalid DCAT-AP import leaves catalog count intact.
    let _dist = p
        .post(
            "/api/v1/catalog-agent/distributions",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Distribution",
                "title": {"en": "AQ CSV"},
                "accessService": [main_svc["@id"]],
                "ofDataset": ds_id,
                "format": "http+pull"
            }),
        )
        .await;
    let before = p.get("/api/v1/catalog-agent/datasets").await["@graph"]
        .as_array()
        .unwrap()
        .len();
    let (imp_status, _) = p
        .post_raw(
            "/api/v1/catalog-agent/catalogs/import",
            &json!({
                "@context": {"dcat": "http://www.w3.org/ns/dcat#", "dct": "http://purl.org/dc/terms/"},
                "@graph": [
                    {"@id": "urn:dataset:bad-atomic-1", "@type": "dcat:Dataset"}
                ]
            }),
        )
        .await;
    assert!(imp_status >= 400, "non-conforming DCAT-AP import must fail");
    let after = p.get("/api/v1/catalog-agent/datasets").await["@graph"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(
        before, after,
        "failed import must not persist partial datasets"
    );
}

/// Verifies composite cursor tie-breaking on identical `created_at` timestamps and persisted DSP
/// idempotency across a simulated process restart on the same PostgreSQL database.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn negotiation_composite_cursor_tie_break_and_persisted_idempotency_across_restart() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let auth = StubAuth::ports(
        "prov-cursor",
        (PROVIDER_DID, &url),
        (CONSUMER_DID, "http://127.0.0.1:9"),
        TO_CONSUMER,
        TO_PROVIDER,
    );
    let provider = Participant::start(PROVIDER_DID, "prov-cursor", listener, auth.clone()).await;

    // Seed 6 negotiation processes and pin identical `created_at` in SQL to force tie-break sorting.
    let mut created_ids = Vec::new();
    for i in 0..6 {
        let proc = provider
            .post(
                "/api/v1/negotiation-agent/negotiation-processes",
                json!({
                    "state": "REQUESTED",
                    "associatedAgentPeer": CONSUMER_DID,
                    "protocol": "dataspace-protocol-http",
                    "role": "PROVIDER",
                    "identifiers": {
                        "localId": format!("urn:uuid:{}", Uuid::new_v4()),
                        "remoteId": format!("urn:uuid:tie-{i}-{}", Uuid::new_v4())
                    }
                }),
            )
            .await;
        created_ids.push(proc["id"].as_str().unwrap().to_string());
    }
    provider
        .db()
        .execute(Statement::from_string(
            sea_orm::DatabaseBackend::Postgres,
            "UPDATE negotiation_agent_process SET created_at = '2026-06-01T12:00:00Z'::timestamptz"
                .to_string(),
        ))
        .await
        .expect("pin identical timestamps");

    // Page through with limit=2 via `nextCursor` and assert all 6 distinct IDs are visited once.
    let mut seen = HashSet::new();
    let mut cursor: Option<String> = None;
    loop {
        let path = match &cursor {
            Some(c) => format!(
                "/api/v1/negotiation-agent/negotiation-processes?limit=2&cursor={}",
                urlencoding::encode(c)
            ),
            None => "/api/v1/negotiation-agent/negotiation-processes?limit=2".to_string(),
        };
        let resp = http_client()
            .get(&provider.url(&path), Some(bearer_headers("owner").unwrap()))
            .await
            .unwrap();
        let body: Value = resp.json().await.unwrap();
        let next = body["nextCursor"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let items = body["items"].as_array().expect("items");
        for item in items {
            let id = item["id"].as_str().unwrap().to_string();
            assert!(seen.insert(id), "duplicate row returned across pages");
        }
        if items.len() < 2 || next.is_none() {
            break;
        }
        cursor = next;
    }
    for id in &created_ids {
        assert!(
            seen.contains(id),
            "missing tied row {id} during cursor walk"
        );
    }

    // Open a real DSP ContractRequestMessage, restart the participant on the same DB, and replay it.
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
                "title": {"en": "RestartDataset"},
                "inCatalog": main_cat["@id"]
            }),
        )
        .await;
    let _dist = provider
        .post(
            "/api/v1/catalog-agent/distributions",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Distribution",
                "title": {"en": "Dist"},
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

    let consumer_pid = format!("urn:uuid:{}", Uuid::new_v4());
    let req_msg = json!({
        "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
        "@type": "ContractRequestMessage",
        "consumerPid": consumer_pid,
        "offer": {
            "@type": "Offer",
            "@id": pol["id"],
            "target": ds["@id"],
            "permission": [{"action": "use"}]
        },
        "callbackAddress": "http://127.0.0.1:9/dsp/current"
    });
    let (s1, first_ack) = provider
        .post_dsp("/dsp/current/negotiations/request", TO_PROVIDER, &req_msg)
        .await;
    assert_eq!(s1, 201, "{first_ack}");

    let db = provider.into_database();
    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let restarted = Participant::start_on_database(
        PROVIDER_DID,
        "prov-cursor",
        listener2,
        auth,
        ParticipantOptions::default(),
        db,
    )
    .await;
    let (s2, replay_ack) = restarted
        .post_dsp("/dsp/current/negotiations/request", TO_PROVIDER, &req_msg)
        .await;
    assert_eq!(s2, 201, "{replay_ack}");
    assert_eq!(
        replay_ack["providerPid"], first_ack["providerPid"],
        "replayed ContractRequestMessage after restart must return the same providerPid"
    );
}

/// A template with instances and an instance in use by a transfer are not deleted (409); once the
/// transfer ends the instance is, also when its end was only told later.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn connectors_in_use_are_not_deleted() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let ds = Dataspace::start().await;
    let p = &ds.provider;

    let main_cat = p.get("/api/v1/catalog-agent/catalogs/main").await;
    let main_svc = p.get("/api/v1/catalog-agent/data-services/main").await;
    let dataset = p
        .post(
            "/api/v1/catalog-agent/datasets",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Dataset",
                "title": {"en": "GuardedDataset"},
                "inCatalog": main_cat["@id"]
            }),
        )
        .await;
    let dist = p
        .post(
            "/api/v1/catalog-agent/distributions",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Distribution",
                "title": {"en": "GuardedDist"},
                "accessService": [main_svc["@id"]],
                "ofDataset": dataset["@id"],
                "format": "http+pull"
            }),
        )
        .await;
    let pol = p
        .post(
            "/api/v1/catalog-agent/odrl-policies",
            json!({
                "odrlOffer": {
                    "@context": ODRL_CONTEXT_URL,
                    "@type": "Offer",
                    "permission": [{"action": "use"}]
                },
                "entityId": dataset["@id"],
                "entityType": "Dataset"
            }),
        )
        .await;

    p.post(
        "/api/v1/connector/templates",
        json!({
            "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
            "@type": "ConnectorTemplate",
            "name": "guarded-tpl",
            "version": "1.0",
            "authentication": {"type": "NO_AUTH"},
            "interaction": {
                "mode": "PULL",
                "dataAccess": {
                    "protocol": "HTTP",
                    "urlTemplate": "http://127.0.0.1:9/data",
                    "method": ["GET"]
                }
            },
            "parameters": []
        }),
    )
    .await;

    let inst = p
        .post(
            "/api/v1/connector/instances",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorInstance",
                "templateName": "guarded-tpl",
                "templateVersion": "1.0",
                "distributionId": dist["@id"],
                "parameters": {}
            }),
        )
        .await;
    let inst_id = inst["@id"]
        .as_str()
        .or_else(|| inst["id"].as_str())
        .expect("connector instance id");

    // 1. Deleting template while instance references it returns `409 Conflict`.
    let (del_tpl, _) = p
        .delete_raw("/api/v1/connector/templates/guarded-tpl/1.0")
        .await;
    assert_eq!(del_tpl, 409);

    // 2. Seed an agreement and open a transfer process so `dataplane_transfers` has an active row.
    let lid = format!("urn:uuid:{}", Uuid::new_v4());
    let rid = format!("urn:uuid:{}", Uuid::new_v4());
    let neg_proc = p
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
    let neg_msg = p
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
    let agr = p
        .post(
            "/api/v1/negotiation-agent/agreements",
            json!({
                "negotiationAgentProcessId": neg_proc["id"],
                "negotiationAgentMessageId": neg_msg["id"],
                "consumerParticipantId": CONSUMER_DID,
                "providerParticipantId": PROVIDER_DID,
                "target": dataset["@id"],
                "agreementContent": {
                    "uid": pol["id"],
                    "target": dataset["@id"],
                    "permission": [{"action": "use", "target": dataset["@id"]}]
                }
            }),
        )
        .await;
    p.activate_agreement(agr["id"].as_str().expect("agreement id"))
        .await;

    let (tp_status, tp_ack) = p
        .post_dsp(
            "/dsp/current/transfers/request",
            TO_PROVIDER,
            &json!({
                "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
                "@type": "TransferRequestMessage",
                "consumerPid": format!("urn:uuid:{}", Uuid::new_v4()),
                "agreementId": agr["id"],
                "format": "http+pull",
                "callbackAddress": ds.consumer.url("/dsp/current")
            }),
        )
        .await;
    assert_eq!(tp_status, 201, "{tp_ack}");

    // 3. Deleting the active connector instance is blocked with `409 Conflict`.
    let (del_inst, _) = p
        .delete_raw(&format!("/api/v1/connector/instances/{inst_id}"))
        .await;
    assert_eq!(del_inst, 409, "a transfer uses it");

    // 4. The end of the transfer is told at once; one that was not heard is told by the worker.
    let unheard = [
        format!("INSERT INTO connector_instance_uses VALUES ('{inst_id}', 'urn:lost:1', now())"),
        format!("INSERT INTO dataplane_connector_uses VALUES ('urn:lost:1', '{inst_id}')"),
    ];
    for sql in unheard {
        let sql = Statement::from_string(sea_orm::DatabaseBackend::Postgres, sql);
        p.db().execute(sql).await.expect("an end nobody heard");
    }
    let provider_pid = tp_ack["providerPid"].as_str().expect("providerPid");
    let (ended, body) = p
        .post_dsp(
            &format!("/dsp/current/transfers/{provider_pid}/termination"),
            TO_PROVIDER,
            &json!({
                "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
                "@type": "TransferTerminationMessage",
                "consumerPid": tp_ack["consumerPid"],
                "providerPid": provider_pid
            }),
        )
        .await;
    assert_eq!(ended, 200, "{body}");
    let mut deleted = 409;
    for _ in 0..60 {
        (deleted, _) = p
            .delete_raw(&format!("/api/v1/connector/instances/{inst_id}"))
            .await;
        if deleted != 409 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(deleted, 202, "nothing uses it any more");
}

/// Verifies `keystore` optimistic `VersionConflict -> 409` on parameters and `ymir-events`
/// `OutboxDispatcher` recovering undispatched (`dispatched_at IS NULL`) events from SQL.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn keystore_cas_409_and_events_transactional_outbox_pending_recovery() {
    let ds = Dataspace::start().await;
    let p = &ds.provider;

    // 1. Keystore parameter create -> duplicate 409 -> update v1 -> stale v1 update 409.
    let (c1, created) = p
        .post_raw(
            "/api/v1/keystore/parameters",
            &json!({"key": "/app/timeout_ms", "value": 1500}),
        )
        .await;
    assert_eq!(c1, 201, "{created}");

    let (dup, _) = p
        .post_raw(
            "/api/v1/keystore/parameters",
            &json!({"key": "/app/timeout_ms", "value": 2000}),
        )
        .await;
    assert_eq!(dup, 409, "duplicate parameter creation must return 409");

    let (u1, _) = p
        .put_raw(
            "/api/v1/keystore/parameters/app/timeout_ms",
            &json!({"value": 3000, "expectedVersion": 1}),
        )
        .await;
    assert_eq!(u1, 200);

    let (stale, _) = p
        .put_raw(
            "/api/v1/keystore/parameters/app/timeout_ms",
            &json!({"value": 4500, "expectedVersion": 1}),
        )
        .await;
    assert_eq!(stale, 409, "stale expectedVersion must return 409 Conflict");

    // 2. Outbox `Pending` recovery: reset `dispatched_at = NULL` on the latest keystore event and
    //    verify `OutboxDispatcher` claims and marks `dispatched_at IS NOT NULL` within its poll tick.
    p.db()
        .execute(Statement::from_string(
            sea_orm::DatabaseBackend::Postgres,
            "UPDATE events SET dispatched_at = NULL WHERE topic LIKE 'keystore_parameters:%'"
                .to_string(),
        ))
        .await
        .expect("mark events undispatched");

    let mut recovered = false;
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let row = p
            .db()
            .query_one(Statement::from_string(
                sea_orm::DatabaseBackend::Postgres,
                "SELECT COUNT(*)::bigint AS pending FROM events WHERE dispatched_at IS NULL"
                    .to_string(),
            ))
            .await
            .expect("query pending outbox count")
            .unwrap();
        let pending: i64 = row.try_get("", "pending").unwrap();
        if pending == 0 {
            recovered = true;
            break;
        }
    }
    assert!(
        recovered,
        "OutboxDispatcher must recover and mark all undispatched events"
    );
}
