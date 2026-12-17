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

//! ClauseService over a mocked catalog tree and the real compiler: clauses are stored only if
//! every offer below still holds with them.

use catalog_agent::data::repo::clauses::MockClauseRepoTrait;
use catalog_agent::entities::clauses::CatalogClauses;
use catalog_agent::entities::resource_kind::ResourceKind;
use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use common::test_utils::scopes::TestUsers;
use serde_json::{json, Value};
use ymir_core::errors::Outcome;

use crate::support::builders::{id, offer, urn};
use crate::support::context::TestContext;
use crate::support::tree::{only, Tree};

/// Puts `content` on catalog `n` of `tree`; storing it returns it as version 1.
async fn put(tree: Tree, n: u32, content: Value) -> Outcome<CatalogClauses> {
    let (resources, offers, mut clauses) = tree.repos();
    clauses.expect_put().returning(|catalog, content| {
        Ok(CatalogClauses {
            catalog_id: catalog.to_string(),
            content: content.clone(),
            version: 1,
            updated_at: chrono::Utc::now(),
        })
    });
    TestContext::new()
        .resource_repo(resources)
        .offer_repo(offers)
        .clause_repo(clauses)
        .build()
        .clauses()
        .put(
            &TestUsers::alone("ana"),
            &urn(ResourceKind::Catalog, n),
            &content,
        )
        .await
}

/// Clauses that no offer contradicts are stored, with the ODRL context or without it.
#[tokio::test]
async fn clauses_that_break_nothing_are_stored() {
    let tree = Tree::new().offer(1, ResourceKind::Dataset, 6, &[]);
    let content = json!({
        "@context": ODRL_CONTEXT_URL,
        "constraint": [only("did:web:lab")],
        "prohibition": [{"action": "read"}]
    });

    let stored = put(tree, 5, content).await.unwrap();

    assert_eq!(stored.catalog_id, id(ResourceKind::Catalog, 5));
    assert_eq!(stored.content.constraint.len(), 1);
    assert_eq!(stored.content.prohibition.len(), 1);
}

/// Commitments are clauses too: a term the profile marks as declarative, in an obligation.
#[tokio::test]
async fn commitments_are_stored() {
    let tree = Tree::new().offer(1, ResourceKind::Dataset, 6, &[]);
    let purpose = json!({"leftOperand": "purpose", "operator": "eq",
                         "rightOperand": "eunomia:ResearchPurpose"});
    let content = json!({"obligation": [{"action": "use", "constraint": [purpose]}]});

    let stored = put(tree, 5, content.clone()).await.unwrap();

    assert_eq!(serde_json::to_value(stored.content).unwrap(), content);
}

/// A clause that contradicts an offer below is refused, naming the offer and its resource.
#[tokio::test]
async fn clause_that_breaks_an_offer_names_it() {
    let tree = Tree::new()
        .offer(1, ResourceKind::Dataset, 6, &[only("did:web:other")])
        .offer(2, ResourceKind::Dataset, 3, &[only("did:web:other")]);

    let refused = put(tree, 5, json!({"constraint": [only("did:web:lab")]}))
        .await
        .unwrap_err();

    let info = refused.info();
    assert_eq!(info.status_code.as_u16(), 400);
    let reasons = &info.reasons;
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    let broken = offer(1, &urn(ResourceKind::Dataset, 6)).id.to_string();
    assert_eq!(reasons[0].path, broken);
    assert!(reasons[0].message.contains("POLICY_CONTRADICTION"));
    assert!(reasons[0].message.contains(&id(ResourceKind::Dataset, 6)));
}

/// The main catalog's clauses reach the offers of every other catalog and its datasets.
#[tokio::test]
async fn base_clauses_reach_every_catalog() {
    let tree = Tree::new()
        .offer(1, ResourceKind::Dataset, 6, &[only("did:web:other")])
        .offer(2, ResourceKind::Catalog, 5, &[only("did:web:other")]);

    let refused = put(tree, 1, json!({"constraint": [only("did:web:lab")]}))
        .await
        .unwrap_err();

    assert_eq!(refused.info().reasons.len(), 2);
}

/// Clauses that do not compile, say nothing or carry another member are refused.
#[tokio::test]
async fn malformed_clauses_are_refused() {
    let unknown = json!({"leftOperand": "odrl:spatial", "operator": "eq", "rightOperand": "ES"});
    for (content, code) in [
        (json!({"constraint": [unknown]}), "POLICY_"),
        (json!({}), "POLICY_MALFORMED"),
        (
            json!({"permission": [{"action": "use"}]}),
            "POLICY_MALFORMED",
        ),
        (
            json!({"https://example.org/limit": [{"@value": "x"}]}),
            "POLICY_UNSUPPORTED",
        ),
        (
            json!({"obligation": [{"action": "use"}]}),
            "POLICY_UNSUPPORTED",
        ),
    ] {
        let refused = put(Tree::new(), 5, content).await.unwrap_err();
        assert_eq!(refused.info().status_code.as_u16(), 400);
        assert!(refused.info().reasons[0].message.contains(code));
    }
}

/// A dataset has no clauses: they are a catalog's.
#[tokio::test]
async fn only_catalogs_have_clauses() {
    let ctx = Tree::new()
        .context()
        .clause_repo(MockClauseRepoTrait::new())
        .build();

    let refused = ctx
        .clauses()
        .put(
            &TestUsers::alone("ana"),
            &urn(ResourceKind::Dataset, 3),
            &json!({"constraint": [only("did:web:lab")]}),
        )
        .await
        .unwrap_err();

    assert_eq!(refused.info().status_code.as_u16(), 404);
}
