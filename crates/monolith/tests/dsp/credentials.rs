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

//! Governance and offers that ask for verified credentials, between two participants. They wait
//! for auth to report them (T2): the stubbed auth then states the consumer holds `gx:Member`.

use serde_json::{json, Value};
use ymir_core::utils::encode_url_safe_no_pad;

use crate::negotiation::{negotiate_to_finalized_with, publish_offer};
use crate::support::dataspace::{Dataspace, CONSUMER_DID, PROVIDER_DID};
use crate::support::participant::Participant;

/// What the stubbed consumer holds, and a credential it does not.
const HELD: &str = "gx:Member";
const MISSING: &str = "eunomia:Iso27001";

fn holds(credential: &str) -> Value {
    json!({"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": credential})
}

/// The provider grants `capability` over `dataset` to holders of `credential`.
async fn govern(provider: &Participant, dataset: &str, capability: &str, credential: &str) {
    let policy = json!({"permission": [{"action": capability, "constraint": [holds(credential)]}]});
    let (status, body) = provider
        .put_raw(
            &format!("/api/v1/catalog-agent/governance/{dataset}"),
            &policy,
        )
        .await;
    assert_eq!(status, 200, "{body}");
}

/// The datasets the consumer gets when it asks the provider for its catalog.
async fn seen(consumer: &Participant) -> String {
    let answer = consumer
        .post(
            "/dsp/current/catalog/rpc/setup-catalog-request",
            json!({
                "@context": "https://w3id.org/eunomia/v1/context.jsonld",
                "@type": "RpcCatalogRequestMessage",
                "associatedAgentPeer": PROVIDER_DID,
                "noCache": true
            }),
        )
        .await;
    answer["response"]["dataset"].to_string()
}

/// A dataset shows up for the holder of its credential and does not exist for anyone else.
#[tokio::test]
#[ignore = "needs T2"]
async fn governance_by_credentials_decides_what_a_peer_sees() {
    let ds = Dataspace::start().await;
    let dataset = publish_offer(&ds.provider).await.dataset_id;
    let dataset = dataset.as_str().unwrap();

    govern(&ds.provider, dataset, "eunomia:discover", MISSING).await;
    assert!(!seen(&ds.consumer).await.contains(dataset));

    govern(&ds.provider, dataset, "eunomia:discover", HELD).await;
    assert!(seen(&ds.consumer).await.contains(dataset));

    let grants = ds
        .provider
        .get(&format!(
            "/api/v1/catalog-agent/governance/{dataset}/peers/{}",
            encode_url_safe_no_pad(CONSUMER_DID)
        ))
        .await;
    assert_eq!(grants["capabilities"], json!(["discover"]), "{grants}");
}

/// An offer that asks for a credential is negotiated to its end by a consumer that holds it.
#[tokio::test]
#[ignore = "needs T2"]
async fn an_offer_by_credentials_is_agreed_with_its_holder() {
    let ds = Dataspace::start().await;
    let permission = json!({"action": "use", "constraint": [holds(HELD)]});

    let negotiated = negotiate_to_finalized_with(&ds, permission).await;

    assert!(negotiated.agreement.to_string().contains(HELD));
}
