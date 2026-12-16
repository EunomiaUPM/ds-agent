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

//! What catalogs pass down, over Postgres: an offer on the main catalog published on each dataset
//! under its derived id, with the catalog's clauses, and negotiated by that id to FINALIZED.

use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use serde_json::{json, Value};

use crate::negotiation::{
    agreement_of, process_id_by_consumer_pid, process_of, publish_offer, rpc,
};
use crate::support::dataspace::{Dataspace, CONSUMER_DID, PROVIDER_DID};

const CATALOG: &str = "/api/v1/catalog-agent";

fn only(participant: &str) -> Value {
    json!({"leftOperand": "eunomia:participant", "operator": "eq", "rightOperand": participant})
}

/// An offer on the main catalog reaches the peer on the dataset, with the base clauses, and the
/// agreement reached by its derived id carries them.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn inherited_offer_is_negotiated_by_its_derived_id() {
    let ds = Dataspace::start().await;
    let (provider, consumer) = (&ds.provider, &ds.consumer);
    let published = publish_offer(provider).await;
    let main = provider.get(&format!("{CATALOG}/catalogs/main")).await;
    let main = main["@id"].as_str().unwrap();
    let own = published.policy_id.as_str().unwrap();
    provider
        .delete_raw(&format!("{CATALOG}/odrl-policies/{own}"))
        .await;
    let on_catalog = provider
        .post(
            &format!("{CATALOG}/odrl-policies"),
            json!({
                "odrlOffer": {"@context": ODRL_CONTEXT_URL, "@type": "Offer",
                              "permission": [{"action": "use"}]},
                "entityId": main,
                "entityType": "Catalog"
            }),
        )
        .await;
    let (status, clauses) = provider
        .put_raw(
            &format!("{CATALOG}/clauses/{main}"),
            &json!({"constraint": [only(CONSUMER_DID)]}),
        )
        .await;
    assert_eq!(status, 200, "{clauses}");

    let catalog = consumer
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
    let dataset = &catalog["response"]["dataset"][0];
    let offers = dataset["hasPolicy"].as_array().unwrap();
    assert_eq!(offers.len(), 1, "{dataset}");
    let inherited = &offers[0];
    assert!(
        inherited["@id"].as_str().unwrap().starts_with("urn:uuid:"),
        "{inherited}"
    );
    assert_ne!(inherited["@id"], on_catalog["id"]);
    assert!(inherited.to_string().contains(CONSUMER_DID), "{inherited}");

    let version = consumer
        .get_unauthenticated("/.well-known/dspace-version/2025-1")
        .await;
    let init = consumer
        .post(
            "/dsp/current/negotiations/rpc/setup-request-init",
            rpc(
                "RequestInit",
                json!({
                    "associatedAgentPeer": PROVIDER_DID,
                    "providerAddress": catalog["response"]["service"][0]["endpointURL"],
                    "callbackAddress": consumer.url(version["path"].as_str().unwrap()),
                    "offer": {
                        "@id": inherited["@id"], "@type": "Offer", "target": dataset["@id"],
                        "permission": [{"action": "use", "constraint": [only(CONSUMER_DID)]}]
                    },
                }),
            ),
        )
        .await;
    let mine = process_of(&init)["id"].clone();
    let consumer_pid = &process_of(&init)["correlation"]["identifiers"]["consumerPid"];
    let theirs = process_id_by_consumer_pid(provider, consumer_pid).await;
    for (who, step, kind, id, expected) in [
        (provider, "setup-agreement", "Agreement", &theirs, "AGREED"),
        (
            consumer,
            "setup-verification",
            "Verification",
            &mine,
            "VERIFIED",
        ),
        (
            provider,
            "setup-finalization",
            "Finalization",
            &theirs,
            "FINALIZED",
        ),
    ] {
        let answer = who
            .post(
                &format!("/dsp/current/negotiations/rpc/{step}"),
                rpc(kind, json!({"@id": id})),
            )
            .await;
        assert_eq!(process_of(&answer)["state"], expected, "{step}: {answer}");
    }

    let agreement = agreement_of(provider, &theirs).await;
    assert_eq!(agreement["target"], published.dataset_id, "{agreement}");
    assert!(
        agreement.to_string().contains("eunomia:participant"),
        "{agreement}"
    );
}

/// Clauses that would break an offer below are refused naming it, and nothing is stored; the
/// dataset's policies say what comes from the catalog.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn clauses_never_break_an_offer_below() {
    let ds = Dataspace::start().await;
    let provider = &ds.provider;
    let published = publish_offer(provider).await;
    let dataset = published.dataset_id.as_str().unwrap();
    let main = provider.get(&format!("{CATALOG}/catalogs/main")).await;
    let main = main["@id"].as_str().unwrap();
    let path = format!("{CATALOG}/clauses/{main}");
    let narrow = provider
        .post(
            &format!("{CATALOG}/odrl-policies"),
            json!({
                "odrlOffer": {"@context": ODRL_CONTEXT_URL, "@type": "Offer",
                              "permission": [{"action": "use", "constraint": [only("did:web:one")]}]},
                "entityId": dataset,
                "entityType": "Dataset"
            }),
        )
        .await;

    let (status, refused) = provider
        .put_raw(&path, &json!({"constraint": [only("did:web:two")]}))
        .await;
    assert_eq!(status, 400, "{refused}");
    assert!(
        refused.to_string().contains(narrow["id"].as_str().unwrap()),
        "{refused}"
    );
    assert_eq!(provider.get_raw(&path).await.0, 404);

    for version in [1, 2] {
        let (status, stored) = provider
            .put_raw(&path, &json!({"constraint": [only("did:web:one")]}))
            .await;
        assert_eq!(status, 200, "{stored}");
        assert_eq!(stored["version"], version);
    }
    let policies = provider
        .get(&format!("{CATALOG}/resource-policies/{dataset}"))
        .await;
    assert_eq!(policies["clauses"][0]["origin"]["id"], main, "{policies}");
    assert_eq!(policies["clauses"][0]["origin"]["inherited"], true);
    assert_eq!(policies["offers"].as_array().unwrap().len(), 2);
    assert_eq!(policies["effective"][0]["clausesFrom"], json!([main]));
    let dependents = provider
        .get(&format!(
            "{CATALOG}/resource-policies/{main}/dependents?limit=10"
        ))
        .await;
    assert_eq!(dependents["total"], 1, "{dependents}");
    assert_eq!(dependents["items"][0]["id"], dataset);
    assert_eq!(provider.delete_raw(&path).await.0, 204);
}
