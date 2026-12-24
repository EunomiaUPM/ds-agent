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

//! The DSP negotiation routes end to end through the flow runner: real adapter, rules, loader,
//! handlers and persistence over an in-memory store, with the catalog and auth mocked.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use agreement_agent::services::agreement::MockAgreementServiceTrait;
use agreement_agent::services::agreement::views::AgreementView;
use auth_api::{MockGrantsFacadeTrait, MockParticipantsFacadeTrait, VerifiedPeer};
use axum::Router;
use axum::extract::Request;
use axum::response::Response;
use catalog_api::{Capability, CatalogGovernance, CatalogOffer, MockCatalogFacadeTrait};
use chrono::Utc;
use controlplane_spi::{DspMessage, Validator};
use http::StatusCode;
use negotiation_agent::data::repo::negotiation_process::MockNegotiationProcessRepoTrait;
use negotiation_agent::data::repo::negotiation_process_identifier::MockNegotiationIdentifierRepoTrait;
use negotiation_agent::data::repo::offer::MockOfferRepoTrait;
use negotiation_agent::data::sea_orm::orm::negotiation_process;
use negotiation_agent::protocols::dsp::http::dsp::DspRouter;
use negotiation_agent::protocols::dsp::setup::context::DspContext;
use negotiation_agent::services::negotiation_message::MockNegotiationMessageServiceTrait;
use negotiation_agent::services::negotiation_message::views::NegotiationMessageView;
use negotiation_agent::services::negotiation_process::MockNegotiationProcessServiceTrait;
use negotiation_agent::services::negotiation_process::views::NegotiationProcessView;
use negotiation_agent::services::offer::MockOfferServiceTrait;
use negotiation_agent::services::offer::views::OfferView;
use serde_json::{Value, json};
use tower::ServiceExt;
use ymir_core::errors::Errors;
use ymir_core::types::access::{RolePath, Visibility};

use crate::support::context::TestContext;
use crate::support::extensions::TestExtensions;
use crate::support::fixtures::{agreement_row, message_row, offer_row, process_row};

const PEER: &str = "did:web:consumer";
const OFFER: &str = "urn:offer:published";
const DATASET: &str = "urn:dataset:1";
const CONSUMER_PID: &str = "8e290e24-def3-4e24-8a6c-24a1a5c1e6af";

/// A stored process and its identifiers.
#[derive(Clone)]
struct Row {
    model: negotiation_process::Model,
    ids: HashMap<String, String>,
}

/// What the fake services write and the fake repos read back.
#[derive(Clone, Default)]
struct Store {
    processes: Arc<Mutex<Vec<Row>>>,
    agreements: Arc<Mutex<Vec<String>>>,
}

impl Store {
    /// A process we play as `role` in `state` with `peer`, under both pids.
    fn seed(&self, role: &str, state: &str, peer: &str) -> (String, String) {
        let n = u32::try_from(self.processes.lock().unwrap().len()).unwrap() + 1;
        let (consumer, provider) = (format!("urn:uuid:c{n}"), format!("urn:uuid:p{n}"));
        let mut model = process_row(n, role, state);
        model.associated_agent_peer = peer.into();
        let ids = HashMap::from([
            ("consumerPid".to_string(), consumer.clone()),
            ("providerPid".to_string(), provider.clone()),
        ]);
        self.processes.lock().unwrap().push(Row { model, ids });
        (consumer, provider)
    }

    fn find(&self, pid: &str) -> Option<Row> {
        self.processes
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.ids.values().any(|v| v == pid))
            .cloned()
    }

    fn find_for_peer(&self, peer_id: &str, pid: &str) -> Option<Row> {
        self.processes
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.model.associated_agent_peer == peer_id && r.ids.values().any(|v| v == pid))
            .cloned()
    }

    fn state_of(&self, pid: &str) -> String {
        self.find(pid).unwrap().model.state
    }

    fn view(row: &Row) -> NegotiationProcessView {
        NegotiationProcessView::assemble(row.model.clone(), row.ids.clone())
    }

    fn repos(
        &self,
    ) -> (
        MockNegotiationProcessRepoTrait,
        MockNegotiationIdentifierRepoTrait,
    ) {
        let mut processes = MockNegotiationProcessRepoTrait::new();
        let s = self.clone();
        processes
            .expect_get_negotiation_process_by_key_value()
            .returning(move |_, pid| Ok(s.find(pid).map(|r| r.model)));
        let s = self.clone();
        processes
            .expect_get_negotiation_process_by_peer_and_key_value()
            .returning(move |_, peer_id, pid| Ok(s.find_for_peer(peer_id, pid).map(|r| r.model)));
        let mut identifiers = MockNegotiationIdentifierRepoTrait::new();
        let s = self.clone();
        identifiers
            .expect_get_identifiers_by_process_id()
            .returning(move |id| {
                let all = s.processes.lock().unwrap();
                let row = all.iter().find(|r| r.model.id == id.to_string()).unwrap();
                Ok(row
                    .ids
                    .iter()
                    .map(|(k, v)| crate::support::fixtures::identifier_row(1, k, v))
                    .collect())
            });
        (processes, identifiers)
    }

    fn process_service(&self) -> MockNegotiationProcessServiceTrait {
        let mut svc = MockNegotiationProcessServiceTrait::new();
        let s = self.clone();
        svc.expect_create().returning(move |_, cmd| {
            let mut all = s.processes.lock().unwrap();
            let mut model =
                process_row(u32::try_from(all.len()).unwrap() + 1, &cmd.role, &cmd.state);
            model.associated_agent_peer = cmd.associated_agent_peer.clone();
            model.callback_address = cmd.callback_address.clone();
            let row = Row {
                model,
                ids: cmd.identifiers.clone().unwrap_or_default(),
            };
            all.push(row.clone());
            Ok(Self::view(&row))
        });
        let s = self.clone();
        svc.expect_edit().returning(move |_, id, edit| {
            let mut all = s.processes.lock().unwrap();
            let row = all
                .iter_mut()
                .find(|r| r.model.id == id.to_string())
                .unwrap();
            if let Some(state) = &edit.state {
                row.model.state = state.clone();
            }
            row.model.version += 1;
            row.model.updated_at = Some(Utc::now().into());
            Ok(Self::view(row))
        });
        svc
    }

    fn agreement_service(&self) -> MockAgreementServiceTrait {
        let mut svc = MockAgreementServiceTrait::new();
        let s = self.clone();
        svc.expect_create().returning(move |_, cmd| {
            s.agreements
                .lock()
                .unwrap()
                .push(cmd.id.as_ref().map(ToString::to_string).unwrap_or_default());
            Ok(AgreementView::assemble(agreement_row(1)))
        });
        svc
    }
}

fn peer(id: &str) -> VerifiedPeer {
    VerifiedPeer {
        participant_id: id.into(),
        role: RolePath::root(),
        visibility: Visibility::Public,
    }
}

/// The DSP routes over `store`, with `OFFER` published on `DATASET`; a token is `as_peer`, or
/// rejected when there is none.
fn router(store: &Store, as_peer: Option<&str>) -> Router {
    router_governed(store, as_peer, None)
}

/// The same routes, with governance granting `limited.0` only `limited.1` over `DATASET`.
fn router_governed(
    store: &Store,
    as_peer: Option<&str>,
    limited: Option<(&str, Vec<Capability>)>,
) -> Router {
    let limited = limited.map(|(peer, caps)| (peer.to_string(), caps));
    let mut catalog = MockCatalogFacadeTrait::new();
    catalog.expect_get_offer().returning(|id, _| {
        if id.to_string() == OFFER {
            Ok(CatalogOffer {
                id: OFFER.into(),
                entity: DATASET.into(),
                entity_type: "Dataset".into(),
                odrl_offer: json!({"permission": [{"action": "use"}]}),
            })
        } else {
            Err(Errors::missing_resource(id.to_string(), "no such offer"))
        }
    });
    catalog.expect_governance().returning(move |_, peer| {
        Ok(match &limited {
            Some((who, caps)) if who == peer => CatalogGovernance {
                capabilities: caps.clone(),
                reasons: vec!["only for someone else".into()],
            },
            _ => CatalogGovernance::open(),
        })
    });
    let mut grants = MockGrantsFacadeTrait::new();
    match as_peer.map(str::to_string) {
        Some(id) => {
            grants
                .expect_verify_token()
                .returning(move |_| Ok(peer(&id)));
        }
        None => {
            grants
                .expect_verify_token()
                .returning(|_| Err(Errors::unauthorized("nope")));
        }
    }
    let mut mates = MockParticipantsFacadeTrait::new();
    mates
        .expect_get_by_id()
        .returning(|_, id| Err(Errors::missing_resource(id, "not a mate")));
    let mut messages = MockNegotiationMessageServiceTrait::new();
    messages
        .expect_create()
        .returning(|_, _| Ok(NegotiationMessageView::assemble(message_row(200))));
    let mut offers = MockOfferServiceTrait::new();
    offers
        .expect_create()
        .returning(|_, _| Ok(OfferView::assemble(offer_row(1))));
    let mut offer_repo = MockOfferRepoTrait::new();
    offer_repo
        .expect_get_offers_by_negotiation_process()
        .returning(|_, _| Ok(vec![opening_offer()]));
    let (processes, identifiers) = store.repos();
    let app = TestContext::new()
        .process_repo(processes)
        .identifier_repo(identifiers)
        .offer_repo(offer_repo)
        .processes(store.process_service())
        .messages(messages)
        .offers(offers)
        .agreements(store.agreement_service())
        .catalog(catalog)
        .grants(grants)
        .mates(mates)
        .build();
    let (ctx, _) = DspContext::build(app, &TestExtensions::frozen()).unwrap();
    DspRouter::new(ctx).router()
}

/// The offer a seeded process opened on, over `DATASET`.
fn opening_offer() -> negotiation_agent::data::sea_orm::orm::offer::Model {
    let mut offer = offer_row(1);
    offer.offer_content = json!({"permission": [], "target": DATASET});
    offer
}

fn post(uri: &str, body: Value) -> Request {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .header("authorization", "Bearer tok")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap()
}

async fn send(router: Router, request: Request) -> (StatusCode, Value) {
    let response: Response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn request(offer: &str, target: &str) -> Value {
    json!({
        "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
        "@type": "ContractRequestMessage",
        "consumerPid": CONSUMER_PID,
        "offer": {"@id": offer, "@type": "Offer", "target": target, "permission": [{"action": "use"}]},
        "callbackAddress": "http://consumer/dsp/current"
    })
}

fn pids_message(kind: &str, consumer: &str, provider: &str) -> Value {
    json!({
        "@context": "https://w3id.org/dspace/2025/1/context.jsonld",
        "@type": kind,
        "consumerPid": consumer,
        "providerPid": provider
    })
}

/// DSP 8.2.2: a request for a published offer opens the negotiation, 201 with its ACK.
#[tokio::test]
async fn a_request_for_a_published_offer_opens_a_negotiation() {
    let store = Store::default();
    let (status, ack) = send(
        router(&store, Some(PEER)),
        post("/request", request(OFFER, DATASET)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{ack}");
    assert_eq!(ack["@type"], "ContractNegotiation");
    assert_eq!(ack["state"], "REQUESTED");
    assert_eq!(ack["consumerPid"], CONSUMER_PID);
    let provider_pid = ack["providerPid"].as_str().unwrap();
    assert!(provider_pid.starts_with("urn:uuid:"), "{ack}");
    let row = store.find(provider_pid).unwrap();
    assert_eq!(row.model.role, "Provider");
    assert_eq!(row.model.associated_agent_peer, PEER);
}

/// A repeated request gets the first answer and opens nothing more.
#[tokio::test]
async fn a_repeated_request_replays_the_first_ack() {
    let store = Store::default();
    let app = router(&store, Some(PEER));
    let first = send(app.clone(), post("/request", request(OFFER, DATASET))).await;
    let second = send(app, post("/request", request(OFFER, DATASET))).await;
    assert_eq!(first, second);
    assert_eq!(store.processes.lock().unwrap().len(), 1);
}

/// H6: an offer the catalog does not publish, or on another target, is refused.
#[tokio::test]
async fn a_request_for_an_unpublished_offer_is_refused() {
    let store = Store::default();
    for body in [
        request("urn:offer:unknown", DATASET),
        request(OFFER, "urn:dataset:other"),
    ] {
        let (status, error) = send(router(&store, Some(PEER)), post("/request", body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
        assert_eq!(error["@type"], "ContractNegotiationError");
        assert_eq!(error["consumerPid"], CONSUMER_PID);
    }
    assert!(store.processes.lock().unwrap().is_empty());
}

/// A peer that may not discover the dataset gets the 404 of an offer that does not exist.
#[tokio::test]
async fn a_request_on_a_dataset_hidden_from_the_peer_is_404() {
    let store = Store::default();
    let router = router_governed(&store, Some(PEER), Some((PEER, vec![])));
    let (status, error) = send(router, post("/request", request(OFFER, DATASET))).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{error}");
    assert_eq!(error["@type"], "ContractNegotiationError");
    assert_eq!(error["reason"], json!(["offer not found"]));
    assert!(store.processes.lock().unwrap().is_empty());
}

/// A peer that sees the dataset but may not negotiate it gets a 403 without the policy.
#[tokio::test]
async fn a_request_without_negotiate_is_403_without_reasons() {
    let store = Store::default();
    let limited = Some((PEER, vec![Capability::Discover]));
    let router = router_governed(&store, Some(PEER), limited);
    let (status, error) = send(router, post("/request", request(OFFER, DATASET))).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    let reasons = error["reason"].to_string();
    assert!(reasons.contains("POLICY_NOT_GRANTED"), "{error}");
    assert!(!reasons.contains("someone else"), "{error}");
    assert!(store.processes.lock().unwrap().is_empty());
}

/// Another peer's limits do not touch this one.
#[tokio::test]
async fn a_grant_limited_for_another_peer_lets_this_one_negotiate() {
    let store = Store::default();
    let limited = Some(("did:web:someone-else", vec![]));
    let router = router_governed(&store, Some(PEER), limited);
    let (status, ack) = send(router, post("/request", request(OFFER, DATASET))).await;
    assert_eq!(status, StatusCode::CREATED, "{ack}");
}

/// A grant withdrawn halfway stops the next request of a negotiation under way.
#[tokio::test]
async fn a_counter_request_after_the_grant_is_withdrawn_is_refused() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Provider", "OFFERED", PEER);
    let mut body = request(OFFER, DATASET);
    body["consumerPid"] = json!(consumer);
    body["providerPid"] = json!(provider);
    let limited = Some((PEER, vec![Capability::Discover]));
    let (status, error) = send(
        router_governed(&store, Some(PEER), limited),
        post(&format!("/{provider}/request"), body),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{error}");
    assert_eq!(store.state_of(&provider), "OFFERED");
}

/// P1: a peer whose token is refused gets the 404 of a missing negotiation.
#[tokio::test]
async fn an_unknown_peer_gets_404() {
    let (status, _) = send(
        router(&Store::default(), None),
        post("/request", request(OFFER, DATASET)),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// A message for an unknown negotiation, or someone else's, is 404.
#[tokio::test]
async fn unknown_and_foreign_negotiations_are_404() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Provider", "AGREED", "did:web:someone-else");
    let verification = pids_message("ContractAgreementVerificationMessage", &consumer, &provider);
    let (status, _) = send(
        router(&store, Some(PEER)),
        post(&format!("/{provider}/agreement/verification"), verification),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let unknown = pids_message(
        "ContractAgreementVerificationMessage",
        "urn:uuid:x",
        "urn:uuid:y",
    );
    let (status, _) = send(
        router(&store, Some(PEER)),
        post("/urn:uuid:y/agreement/verification", unknown),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(store.state_of(&provider), "AGREED");
}

/// DSP 8.2.3: a consumer counters our offer with a request.
#[tokio::test]
async fn a_counter_request_moves_an_offered_negotiation_back() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Provider", "OFFERED", PEER);
    let mut body = request(OFFER, DATASET);
    body["consumerPid"] = json!(consumer);
    body["providerPid"] = json!(provider);
    let (status, ack) = send(
        router(&store, Some(PEER)),
        post(&format!("/{provider}/request"), body),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ack}");
    assert_eq!(ack["state"], "REQUESTED");
    assert_eq!(store.state_of(&provider), "REQUESTED");
}

/// Out of order messages are refused with the state they broke, and move nothing.
#[tokio::test]
async fn a_verification_before_the_agreement_is_refused() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Provider", "REQUESTED", PEER);
    let (status, error) = send(
        router(&store, Some(PEER)),
        post(
            &format!("/{provider}/agreement/verification"),
            pids_message("ContractAgreementVerificationMessage", &consumer, &provider),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert_eq!(store.state_of(&provider), "REQUESTED");
}

/// A provider does not take offers, whatever the state allows.
#[tokio::test]
async fn a_provider_refuses_an_offer() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Provider", "REQUESTED", PEER);
    let mut body = pids_message("ContractOfferMessage", &consumer, &provider);
    body["offer"] = json!({"@id": OFFER, "@type": "Offer", "target": DATASET});
    let (status, error) = send(
        router(&store, Some(PEER)),
        post(&format!("/{provider}/offers"), body),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
}

/// The route's pid must be ours.
#[tokio::test]
async fn the_route_must_carry_our_pid() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Provider", "AGREED", PEER);
    let (status, _) = send(
        router(&store, Some(PEER)),
        post(
            &format!("/{consumer}/agreement/verification"),
            pids_message("ContractAgreementVerificationMessage", &consumer, &provider),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// DSP 8.3.3: an offer opens a negotiation we consume, 201 with our new consumerPid.
#[tokio::test]
async fn an_initial_offer_opens_a_negotiation_we_consume() {
    let store = Store::default();
    let body = json!({
        "@context": "https://w3id.org/dspace/2025/1/context.jsonld",
        "@type": "ContractOfferMessage",
        "providerPid": "urn:uuid:their-pid",
        "offer": {"@id": "urn:offer:any", "@type": "Offer", "target": DATASET},
        "callbackAddress": "http://provider/dsp/current"
    });
    let (status, ack) = send(
        router(&store, Some("did:web:provider")),
        post("/offers", body),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{ack}");
    assert_eq!(ack["state"], "OFFERED");
    assert_eq!(ack["providerPid"], "urn:uuid:their-pid");
    assert_eq!(
        store.find("urn:uuid:their-pid").unwrap().model.role,
        "Consumer"
    );
}

/// DSP 8.2.4: the events route takes ACCEPTED on an offered negotiation we provide.
#[tokio::test]
async fn an_accepted_event_moves_an_offered_negotiation() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Provider", "OFFERED", PEER);
    let mut body = pids_message("ContractNegotiationEventMessage", &consumer, &provider);
    body["eventType"] = json!("ACCEPTED");
    let (status, ack) = send(
        router(&store, Some(PEER)),
        post(&format!("/{provider}/events"), body),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ack}");
    assert_eq!(store.state_of(&provider), "ACCEPTED");
}

/// A consumer does not take ACCEPTED: it is the one that sends it.
#[tokio::test]
async fn a_consumer_refuses_an_accepted_event() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Consumer", "OFFERED", "did:web:provider");
    let mut body = pids_message("ContractNegotiationEventMessage", &consumer, &provider);
    body["eventType"] = json!("ACCEPTED");
    let (status, _) = send(
        router(&store, Some("did:web:provider")),
        post(&format!("/{consumer}/events"), body),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// DSP 8.3.5: an agreement moves a negotiation we consume to AGREED and is stored; a UUID id,
/// as the TCK sends, is kept under `urn:agreement:`.
#[tokio::test]
async fn an_agreement_is_stored_on_the_consumer() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Consumer", "ACCEPTED", "did:web:provider");
    let mut body = pids_message("ContractAgreementMessage", &consumer, &provider);
    body["agreement"] = json!({
        "@id": "6c89f109-3c06-4586-b4d5-0b2dc924c967",
        "@type": "Agreement",
        "target": DATASET,
        "assigner": "did:web:provider",
        "assignee": "did:web:consumer",
        "permission": [{"action": "use"}]
    });
    let (status, ack) = send(
        router(&store, Some("did:web:provider")),
        post(&format!("/{consumer}/agreement"), body),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ack}");
    assert_eq!(store.state_of(&consumer), "AGREED");
    assert_eq!(
        *store.agreements.lock().unwrap(),
        ["urn:agreement:6c89f109-3c06-4586-b4d5-0b2dc924c967"]
    );
}

/// DSP 8.2.1: the negotiation as the peer knows it; someone else's is 404.
#[tokio::test]
async fn get_answers_the_ack_to_its_peer_only() {
    let store = Store::default();
    let (_, provider) = store.seed("Provider", "VERIFIED", PEER);
    let get = || {
        Request::builder()
            .uri(format!("/{provider}"))
            .header("authorization", "Bearer tok")
            .body(axum::body::Body::empty())
            .unwrap()
    };
    let (status, ack) = send(router(&store, Some(PEER)), get()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ack["state"], "VERIFIED");
    let (status, _) = send(router(&store, Some("did:web:other")), get()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Two distinct consumers using the same `consumerPid` negotiate independently without collision.
#[tokio::test]
async fn two_distinct_consumers_sharing_the_same_consumer_pid_do_not_collide() {
    let store = Store::default();
    let (status_a, ack_a) = send(
        router(&store, Some("did:web:consumer-a")),
        post("/request", request(OFFER, DATASET)),
    )
    .await;
    assert_eq!(status_a, StatusCode::CREATED, "{ack_a}");
    let provider_a = ack_a["providerPid"].as_str().unwrap().to_string();

    let (status_b, ack_b) = send(
        router(&store, Some("did:web:consumer-b")),
        post("/request", request(OFFER, DATASET)),
    )
    .await;
    assert_eq!(status_b, StatusCode::CREATED, "{ack_b}");
    let provider_b = ack_b["providerPid"].as_str().unwrap().to_string();

    assert_ne!(provider_a, provider_b);
    assert_eq!(store.processes.lock().unwrap().len(), 2);
}

/// An agreement whose assigner does not match the provider peer or injects unnegotiated obligations is refused.
#[tokio::test]
async fn an_agreement_mismatching_assigner_or_injecting_obligations_is_refused() {
    let store = Store::default();
    let (consumer, provider) = store.seed("Consumer", "ACCEPTED", "did:web:provider");

    let mut spoofed_assigner = pids_message("ContractAgreementMessage", &consumer, &provider);
    spoofed_assigner["agreement"] = json!({
        "@id": "urn:agreement:spoofed",
        "@type": "Agreement",
        "target": DATASET,
        "assigner": "did:web:evil-other",
        "assignee": "did:web:consumer",
        "permission": [{"action": "use"}]
    });
    let (status, _) = send(
        router(&store, Some("did:web:provider")),
        post(&format!("/{consumer}/agreement"), spoofed_assigner),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let mut sneaky_obligation = pids_message("ContractAgreementMessage", &consumer, &provider);
    sneaky_obligation["agreement"] = json!({
        "@id": "urn:agreement:sneaky",
        "@type": "Agreement",
        "target": DATASET,
        "assigner": "did:web:provider",
        "assignee": "did:web:consumer",
        "permission": [{"action": "use"}],
        "obligation": [{"action": "compensate"}]
    });
    let (status, _) = send(
        router(&store, Some("did:web:provider")),
        post(&format!("/{consumer}/agreement"), sneaky_obligation),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(store.state_of(&consumer), "ACCEPTED");
}

/// A rule as an extension package writes it, on every DSP message of this agent.
struct PackageRules;

#[controlplane_spi::rules]
impl PackageRules {
    /// Refuses a message that carries this term, whatever the peer calls it.
    #[rule("negotiation.dsp.*", stage = Profile)]
    fn refused() -> Validator<DspMessage> {
        Validator::new().ensure("message", "refused by the package", |m: &DspMessage| {
            !m.peer.is_empty()
                && !m
                    .expanded
                    .to_string()
                    .contains("https://example.org/refused")
        })
    }
}

/// A package's rule reads what the peer sent and its refusal is answered as any other.
#[tokio::test]
async fn a_package_rule_refuses_a_message() {
    let store = Store::default();
    let mut body = request(OFFER, DATASET);
    body["@context"] = json!([
        "https://w3id.org/dspace/2025/1/context.jsonld",
        {"no": "https://example.org/refused"}
    ]);
    body["no"] = json!(true);
    let (status, error) = send(router(&store, Some(PEER)), post("/request", body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert_eq!(error["@type"], "ContractNegotiationError");
    assert!(
        error["reason"]
            .to_string()
            .contains("refused by the package"),
        "{error}"
    );
    assert!(store.processes.lock().unwrap().is_empty());
}
