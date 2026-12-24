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

//! GovernanceService over mocked repositories and the real engine: what compiles as governance
//! is stored, the chain climbs to the main catalog, and each capability is decided over it.

use catalog_agent::data::repo::governance::MockGovernanceRepoTrait;
use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::governance::GovernancePolicy;
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_api::Capability;
use common_test_utils::scopes::TestUsers;
use policy_spi::entities::VerifiedCredential;
use policy_spi::services::credentials::MockPeerCredentialsTrait;
use serde_json::{json, Value};
use ymir_core::types::access::UserInfo;

use crate::support::builders::{catalog, dataset, distribution, id, main_catalog, urn};
use crate::support::context::TestContext;

/// Only `did:web:lab` may discover.
fn lab_only() -> Value {
    json!({"permission": [{"action": "eunomia:discover", "constraint": [
        {"leftOperand": "eunomia:participant", "operator": "eq", "rightOperand": "did:web:lab"}
    ]}]})
}

/// Only `did:web:lab` may negotiate, which includes discovering.
fn lab_negotiates() -> Value {
    json!({"permission": [{"action": "eunomia:negotiate", "constraint": [
        {"leftOperand": "eunomia:participant", "operator": "eq", "rightOperand": "did:web:lab"}
    ]}]})
}

fn policy(resource: &str, content: Value) -> GovernancePolicy {
    GovernancePolicy {
        resource_id: resource.to_string(),
        content,
        version: 1,
        updated_at: chrono::Utc::now(),
    }
}

fn seen_dataset() -> MockResourceRepoTrait {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(dataset(3, 1))));
    resources
}

/// A policy that compiles is stored over the resource.
#[tokio::test]
async fn a_compiling_policy_is_stored() {
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_put()
        .times(1)
        .returning(|resource, content| Ok(policy(resource, content.clone())));
    let ctx = TestContext::new()
        .resource_repo(seen_dataset())
        .governance_repo(repo)
        .build();

    let stored = ctx
        .governance()
        .put(
            &TestUsers::alone("ana"),
            &urn(ResourceKind::Dataset, 3),
            &lab_only(),
        )
        .await
        .unwrap();

    assert_eq!(stored.resource_id, id(ResourceKind::Dataset, 3));
}

/// A distribution follows its dataset: governing it is POLICY_TARGET_NOT_ALLOWED, unstored.
#[tokio::test]
async fn only_catalogs_and_datasets_are_governed() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(distribution(4, 3, 2, "http+pull"))));
    let ctx = TestContext::new()
        .resource_repo(resources)
        .governance_repo(MockGovernanceRepoTrait::new())
        .build();

    let refused = ctx
        .governance()
        .put(
            &TestUsers::alone("ana"),
            &urn(ResourceKind::Distribution, 4),
            &lab_only(),
        )
        .await
        .unwrap_err();

    assert!(format!("{refused:?}").contains("POLICY_TARGET_NOT_ALLOWED"));
}

/// A policy over a term nothing evaluates is refused unstored.
#[tokio::test]
async fn a_policy_that_does_not_compile_is_refused() {
    let ctx = TestContext::new()
        .resource_repo(seen_dataset())
        .governance_repo(MockGovernanceRepoTrait::new())
        .build();
    let content = json!({"permission": [{"action": "eunomia:discover", "constraint": [
        {"leftOperand": "odrl:spatial", "operator": "eq", "rightOperand": "ES"}
    ]}]});

    let refused = ctx
        .governance()
        .put(
            &TestUsers::alone("ana"),
            &urn(ResourceKind::Dataset, 3),
            &content,
        )
        .await
        .unwrap_err();

    assert_eq!(refused.info().status_code.as_u16(), 400);
}

/// A dataset's chain holds its own policy, its catalog's and the main catalog's.
#[tokio::test]
async fn the_chain_climbs_to_the_main_catalog() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(catalog(1))));
    resources
        .expect_get_main()
        .returning(|_| Ok(Some(main_catalog(0))));
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_of_resources()
        .withf(|ids| {
            ids == [
                id(ResourceKind::Dataset, 3),
                id(ResourceKind::Catalog, 1),
                id(ResourceKind::Catalog, 0),
            ]
        })
        .returning(|_| Ok(Vec::new()));
    let ctx = TestContext::new()
        .resource_repo(resources)
        .governance_repo(repo)
        .build();

    let chain = ctx.governance().chain(&dataset(3, 1)).await.unwrap();

    assert!(chain.is_empty());
}

/// A policy hides its resource from every peer it does not let discover it.
#[tokio::test]
async fn a_denying_policy_hides_its_resource() {
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_all()
        .returning(|| Ok(vec![policy(&id(ResourceKind::Dataset, 3), lab_only())]));
    let ctx = TestContext::new().governance_repo(repo).build();

    let from_other = ctx.governance().hidden("did:web:other").await.unwrap();
    let from_lab = ctx.governance().hidden("did:web:lab").await.unwrap();

    assert!(from_other.contains(&id(ResourceKind::Dataset, 3)));
    assert!(from_lab.is_empty());
}

/// The capabilities `peer` holds over dataset 3 when catalog 1 holds `content`.
async fn granted(content: Value, peer: &str) -> (Vec<Capability>, Vec<String>) {
    let mut resources = MockResourceRepoTrait::new();
    resources.expect_get_by_id().returning(|_, asked| {
        Ok(Some(if *asked == urn(ResourceKind::Dataset, 3) {
            dataset(3, 1)
        } else {
            catalog(1)
        }))
    });
    resources.expect_get_main().returning(|_| Ok(None));
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_of_resources().returning(move |ids| {
        assert_eq!(ids[1], id(ResourceKind::Catalog, 1));
        Ok(vec![policy(&ids[1], content.clone())])
    });
    let ctx = TestContext::new()
        .resource_repo(resources)
        .governance_repo(repo)
        .build();
    let admin = UserInfo::system();
    let answer = ctx
        .governance()
        .grants(&admin, &urn(ResourceKind::Dataset, 3), peer)
        .await
        .unwrap();
    (answer.capabilities, answer.reasons)
}

/// A capability is granted only to who the policies of the chain grant it.
#[tokio::test]
async fn discover_is_granted_to_whom_the_chain_permits() {
    let (lab, _) = granted(lab_only(), "did:web:lab").await;
    let (other, reasons) = granted(lab_only(), "did:web:other").await;

    assert_eq!(lab, vec![Capability::Discover]);
    assert!(other.is_empty());
    assert!(!reasons.is_empty());
}

/// Granting negotiation also lets discover: negotiate includes discover.
#[tokio::test]
async fn negotiate_includes_discover() {
    let (lab, _) = granted(lab_negotiates(), "did:web:lab").await;

    assert_eq!(lab, vec![Capability::Discover, Capability::Negotiate]);
}

/// With no policy anywhere every capability is granted.
#[tokio::test]
async fn an_ungoverned_resource_grants_everything() {
    let mut resources = MockResourceRepoTrait::new();
    resources.expect_get_by_id().returning(|_, asked| {
        Ok(Some(if *asked == urn(ResourceKind::Dataset, 3) {
            dataset(3, 1)
        } else {
            catalog(1)
        }))
    });
    resources.expect_get_main().returning(|_| Ok(None));
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_of_resources().returning(|_| Ok(Vec::new()));
    let ctx = TestContext::new()
        .resource_repo(resources)
        .governance_repo(repo)
        .build();

    let answer = ctx
        .governance()
        .grants(
            &UserInfo::system(),
            &urn(ResourceKind::Dataset, 3),
            "did:web:anyone",
        )
        .await
        .unwrap();

    assert_eq!(answer.capabilities, Capability::ALL.to_vec());
}

/// Governance only grants: a prohibition or a contract action is refused unstored.
#[tokio::test]
async fn prohibitions_and_contract_actions_are_refused() {
    for content in [
        json!({"permission": [{"action": "use"}]}),
        json!({"prohibition": [{"action": "eunomia:discover"}]}),
    ] {
        let ctx = TestContext::new()
            .resource_repo(seen_dataset())
            .governance_repo(MockGovernanceRepoTrait::new())
            .build();
        let refused = ctx
            .governance()
            .put(
                &TestUsers::alone("ana"),
                &urn(ResourceKind::Dataset, 3),
                &content,
            )
            .await
            .unwrap_err();

        assert_eq!(refused.info().status_code.as_u16(), 400, "{content}");
    }
}

/// Members discover it; only certified members negotiate it.
fn by_credentials() -> Value {
    let holds = |credential: &str| json!({"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": credential});
    json!({"permission": [
        {"action": "eunomia:discover", "constraint": [holds("gx:Member")]},
        {"action": "eunomia:negotiate", "constraint": [holds("gx:Member"), holds("Iso27001")]}
    ]})
}

/// Auth verified a membership for `did:web:member` and nothing for anyone else.
fn one_member() -> MockPeerCredentialsTrait {
    let mut source = MockPeerCredentialsTrait::new();
    source.expect_credentials().returning(|peer| {
        Ok(if peer == "did:web:member" {
            vec![VerifiedCredential::of_type("gx:Member")]
        } else {
            Vec::new()
        })
    });
    source
}

/// With a source, governance by credentials is stored and decides on what each peer holds.
#[tokio::test]
async fn credentials_decide_each_capability() {
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_put()
        .returning(|resource, content| Ok(policy(resource, content.clone())));
    repo.expect_of_resources()
        .returning(|ids| Ok(vec![policy(&ids[0], by_credentials())]));
    repo.expect_all().returning(|| {
        Ok(vec![policy(
            &id(ResourceKind::Dataset, 3),
            by_credentials(),
        )])
    });
    let mut resources = seen_dataset();
    resources.expect_get_main().returning(|_| Ok(None));
    let ctx = TestContext::new()
        .resource_repo(resources)
        .governance_repo(repo)
        .credentials(one_member())
        .build();
    let admin = UserInfo::system();
    let dataset_urn = urn(ResourceKind::Dataset, 3);

    let governance = ctx.governance();
    governance
        .put(&admin, &dataset_urn, &by_credentials())
        .await
        .unwrap();
    let hidden_from_stranger = governance.hidden("did:web:stranger").await.unwrap();
    let hidden_from_member = governance.hidden("did:web:member").await.unwrap();

    assert!(hidden_from_stranger.contains(dataset_urn.as_str()));
    assert!(hidden_from_member.is_empty());
}

/// The check of a member without the certificate grants seeing and says why not negotiating.
#[tokio::test]
async fn the_check_reads_the_credentials_of_the_peer() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(catalog(1))));
    resources.expect_get_main().returning(|_| Ok(None));
    let mut repo = MockGovernanceRepoTrait::new();
    repo.expect_of_resources()
        .returning(|ids| Ok(vec![policy(&ids[0], by_credentials())]));
    let ctx = TestContext::new()
        .resource_repo(resources)
        .governance_repo(repo)
        .credentials(one_member())
        .build();

    let answer = ctx
        .governance()
        .grants(
            &UserInfo::system(),
            &urn(ResourceKind::Catalog, 1),
            "did:web:member",
        )
        .await
        .unwrap();

    assert_eq!(answer.capabilities, vec![Capability::Discover]);
    assert!(answer.reasons.iter().any(|r| r.contains("Iso27001")));
}
