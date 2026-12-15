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

//! AgreementPublicResolver over the real AgreementService and a mocked agreement repository.

use std::str::FromStr;

use agreement_agent::data::repo::agreement::MockAgreementRepoTrait;
use agreement_agent::data::sea_orm::orm::agreement::Model as AgreementModel;
use agreement_agent::facades::AgreementPublicResolver;
use common::facades::agreement::AgreementState;
use common::public_refs::{PublicQuery, PublicResolverTrait};
use serde_json::{Value, json};
use urn::Urn;
use ymir_core::types::participants::Visibility;
use ymir_oauth::OwnerScope;

use crate::support::context::TestContext;
use crate::support::fixtures::{row, with_content};

const ID: &str = "urn:agreement:7f1c2b4e-1111-4222-8333-944444444444";

fn stored(content: Value, visibility: Visibility, state: AgreementState) -> AgreementModel {
    let mut model = with_content(row(ID, state), content);
    model.user_id = "ana".to_string();
    model.visibility = visibility;
    model
}

/// A repository holding one agreement, read with every owner in scope.
fn resolver_with(
    content: Value,
    visibility: Visibility,
    state: AgreementState,
) -> AgreementPublicResolver {
    let mut repo = MockAgreementRepoTrait::new();
    repo.expect_get_agreement_by_id()
        .withf(|scope, _| *scope == OwnerScope::All)
        .returning(move |_, id| {
            Ok((id.as_str() == ID).then(|| stored(content.clone(), visibility.clone(), state)))
        });
    AgreementPublicResolver::new(TestContext::new().agreement_repo(repo).service())
}

fn resolver(content: Value) -> AgreementPublicResolver {
    resolver_with(content, Visibility::Public, AgreementState::Active)
}

/// A public active agreement resolves as its ODRL document with the DSP context.
#[tokio::test]
async fn public_active_agreement_resolves_with_dsp_context() {
    let content = json!({ "@id": ID, "@type": "Agreement", "target": "urn:dataset:1" });
    let document = resolver(content)
        .resolve(&Urn::from_str(ID).unwrap(), &PublicQuery::default())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(document.media_type, "application/ld+json");
    assert_eq!(
        document.body["@context"],
        "https://w3id.org/dspace/2025/1/context.jsonld"
    );
    assert_eq!(document.body["@type"], "Agreement");
}

/// Private agreements are not exposed on the unauthenticated `/open/{urn}` endpoint.
#[tokio::test]
async fn private_agreement_is_not_publicly_resolved() {
    let content = json!({ "@id": ID, "@type": "Agreement", "target": "urn:dataset:1" });
    let document = resolver_with(content, Visibility::Private, AgreementState::Active)
        .resolve(&Urn::from_str(ID).unwrap(), &PublicQuery::default())
        .await
        .unwrap();

    assert!(document.is_none());
}

/// Unfinalized agreements are not exposed on `/open/{urn}` even when marked public.
#[tokio::test]
async fn unfinalized_agreement_is_not_publicly_resolved() {
    let content = json!({ "@id": ID, "@type": "Agreement", "target": "urn:dataset:1" });
    let document = resolver_with(content, Visibility::Public, AgreementState::Requested)
        .resolve(&Urn::from_str(ID).unwrap(), &PublicQuery::default())
        .await
        .unwrap();

    assert!(document.is_none());
}

/// A context the agreement already carries is kept as it is.
#[tokio::test]
async fn own_context_is_kept() {
    let content = json!({ "@context": ["https://example.org/ctx"], "@id": ID });
    let document = resolver(content.clone())
        .resolve(&Urn::from_str(ID).unwrap(), &PublicQuery::default())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(document.body, content);
}

/// A URN with no agreement behind it is absent.
#[tokio::test]
async fn unknown_agreement_is_absent() {
    let document = resolver(json!({}))
        .resolve(
            &Urn::from_str("urn:agreement:other").unwrap(),
            &PublicQuery::default(),
        )
        .await
        .unwrap();

    assert!(document.is_none());
}
