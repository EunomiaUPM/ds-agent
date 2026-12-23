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

//! Catalog over DSP: a consumer asks the provider's catalog through its own RPC endpoint.

use serde_json::json;

use crate::support::dataspace::{Dataspace, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::support::participant::Participant;

/// A fresh provider has a main catalog and data service, and the consumer reads them over DSP.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn consumer_reads_the_provider_catalog() {
    let ds = Dataspace::start().await;

    let main = ds.provider.get("/api/v1/catalog-agent/catalogs/main").await;
    assert!(main["@id"].is_string(), "{main}");
    assert_eq!(main["@type"], "Catalog", "{main}");

    let found = ds
        .consumer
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
    assert!(
        found["response"]["service"][0]["endpointURL"].is_string(),
        "{found}"
    );
    assert_eq!(found["@type"], "RpcCatalogResult", "{found}");
}

/// The DSP endpoint `participant` announces in its catalog to the peer that presents `token`.
async fn announced_endpoint(participant: &Participant, token: &str) -> String {
    let request = json!({
        "@context": ["https://w3id.org/dspace/2025/1/context.jsonld"],
        "@type": "CatalogRequestMessage"
    });
    let (status, catalog) = participant
        .post_dsp("/dsp/current/catalog/request", token, &request)
        .await;
    assert_eq!(status, 200, "{catalog}");
    catalog["service"][0]["endpointURL"]
        .as_str()
        .unwrap_or_else(|| panic!("no endpoint in {catalog}"))
        .to_string()
}

/// Both participants cache their catalog in the same Redis, and each one serves its own.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn agents_on_the_same_redis_serve_their_own_catalog() {
    let ds = Dataspace::start().await;

    // Twice, so the second round is served from the cache.
    for _ in 0..2 {
        let provider = announced_endpoint(&ds.provider, TO_PROVIDER).await;
        let consumer = announced_endpoint(&ds.consumer, TO_CONSUMER).await;
        assert!(provider.starts_with(&ds.provider.base_url), "{provider}");
        assert!(consumer.starts_with(&ds.consumer.base_url), "{consumer}");
    }
}

/// A published dataset reaches the consumer over DSP, and the provider's doctor and public
/// DCAT-AP route see the same resource.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn published_dataset_is_seen_by_every_profile() {
    let ds = Dataspace::start().await;
    let published = crate::negotiation::publish_offer(&ds.provider).await;
    let distribution = ds
        .provider
        .get(&format!(
            "/api/v1/catalog-agent/distributions/{}",
            published.distribution_id.as_str().unwrap()
        ))
        .await;
    let dataset = distribution["ofDataset"].as_str().unwrap().to_string();

    let report = ds
        .provider
        .get(&format!("/api/v1/catalog-agent/datasets/{dataset}/doctor"))
        .await;
    let dsp = report["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["profile"] == "dsp")
        .unwrap();
    assert_eq!(dsp["compliant"], true, "{report}");

    let found = ds
        .consumer
        .post(
            "/dsp/current/catalog/rpc/setup-dataset-request",
            json!({
                "@context": "https://w3id.org/eunomia/v1/context.jsonld",
                "@type": "RpcDatasetRequestMessage",
                "associatedAgentPeer": PROVIDER_DID,
                "dataset": dataset
            }),
        )
        .await;
    assert_eq!(
        found["response"]["distribution"][0]["format"], "http+pull",
        "{found}"
    );
}

/// A DCAT-AP document of the EDACCIT deployment is validated, imported in one go, projected
/// back in DCAT-AP and found conforming; importing it again updates the same resources.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn dcat_ap_document_is_imported_and_projected_back() {
    let ds = Dataspace::start().await;
    let document: serde_json::Value = serde_json::from_str(include_str!(
        "../../../catalog-agent/tests/fixtures/dcat-ap/fc-lastcycle-daily-palma.jsonld"
    ))
    .unwrap();

    let dry = ds
        .provider
        .post(
            "/api/v1/catalog-agent/catalogs/import?dryRun=true",
            document.clone(),
        )
        .await;
    assert_eq!(dry["conforms"], true, "{dry}");
    assert_eq!(dry["imported"], false, "{dry}");

    let report = ds
        .provider
        .post("/api/v1/catalog-agent/catalogs/import", document.clone())
        .await;
    assert_eq!(report["imported"], true, "{report}");
    assert_eq!(report["created"], 5, "{report}");
    let catalog = "urn:catalog:puertos-es-ocean-forecast";

    let projected = ds
        .provider
        .get(&format!(
            "/api/v1/catalog-agent/catalogs/{catalog}/profiles/dcat-ap"
        ))
        .await;
    let ids: Vec<&str> = projected["@graph"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["@id"].as_str())
        .collect();
    assert!(
        ids.contains(&"urn:dataset:fc-lastcycle-daily-palma"),
        "{projected}"
    );

    let doctor = ds
        .provider
        .get(&format!(
            "/api/v1/catalog-agent/catalogs/{catalog}/doctor?profile=dcat-ap&deep=true"
        ))
        .await;
    assert_eq!(doctor["profiles"][0]["compliant"], true, "{doctor}");

    let again = ds
        .provider
        .post("/api/v1/catalog-agent/catalogs/import", document)
        .await;
    assert_eq!(
        (again["created"].as_u64(), again["updated"].as_u64()),
        (Some(0), Some(5)),
        "{again}"
    );
}
