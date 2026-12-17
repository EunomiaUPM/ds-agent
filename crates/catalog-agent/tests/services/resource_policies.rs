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

//! ResourcePoliciesService over a mocked catalog tree: where each policy comes from and which
//! datasets a catalog's policies affect.

use catalog_agent::data::repo::governance::MockGovernanceRepoTrait;
use catalog_agent::entities::governance::GovernancePolicy;
use catalog_agent::entities::resource_kind::ResourceKind;
use common::test_utils::scopes::TestUsers;
use serde_json::json;
use ymir_data::paginated_spec::Page;

use crate::support::builders::{dataset, id, urn};
use crate::support::context::TestContext;
use crate::support::tree::{only, Tree};

/// A dataset lists its own policies first and then each catalog's, with what it publishes.
#[tokio::test]
async fn policies_say_where_they_come_from() {
    let mut governance = MockGovernanceRepoTrait::new();
    governance.expect_of_resources().returning(|ids| {
        assert_eq!(ids.len(), 3);
        Ok(vec![GovernancePolicy {
            resource_id: id(ResourceKind::Catalog, 5),
            content: json!({"permission": [{"action": "eunomia:discover"}]}),
            version: 1,
            updated_at: chrono::Utc::now(),
        }])
    });
    let ctx = Tree::new()
        .offer(1, ResourceKind::Catalog, 1, &[])
        .offer(2, ResourceKind::Dataset, 6, &[])
        .clauses(1, json!({"constraint": [only("did:web:lab")]}))
        .context()
        .governance_repo(governance)
        .build();

    let policies = ctx
        .resource_policies()
        .of_resource(&TestUsers::alone("ana"), &urn(ResourceKind::Dataset, 6))
        .await
        .unwrap();

    let governance = policies.governance.unwrap();
    assert_eq!(governance[0].origin.id, id(ResourceKind::Catalog, 5));
    assert!(governance[0].origin.inherited);
    let origins: Vec<(String, bool)> = policies
        .offers
        .iter()
        .map(|o| (o.origin.id.clone(), o.origin.inherited))
        .collect();
    assert_eq!(
        origins,
        [
            (id(ResourceKind::Dataset, 6), false),
            (id(ResourceKind::Catalog, 1), true)
        ]
    );
    assert_eq!(policies.clauses.len(), 1);
    let effective = policies.effective.unwrap();
    assert_eq!(effective.len(), 2);
    assert_eq!(
        effective[1].inherited_from,
        Some(id(ResourceKind::Catalog, 1))
    );
}

/// A catalog's policies affect the datasets below it; those of the main one, every dataset.
#[tokio::test]
async fn dependents_are_the_datasets_below() {
    for (catalog, expected) in [(5, Some(id(ResourceKind::Catalog, 5))), (1, None)] {
        let (mut resources, _, _) = Tree::new().repos();
        let filtered = expected.clone();
        resources
            .expect_get_page()
            .withf(move |_, filter, _, _| filter.catalog_id == filtered)
            .returning(|_, _, _, _| Ok(vec![dataset(6, 5)]));
        resources
            .expect_count()
            .withf(move |_, filter| filter.catalog_id == expected)
            .returning(|_, _| Ok(12));
        let ctx = TestContext::new().resource_repo(resources).build();

        let dependents = ctx
            .resource_policies()
            .dependents(
                &TestUsers::alone("ana"),
                &urn(ResourceKind::Catalog, catalog),
                &Page::default(),
            )
            .await
            .unwrap();

        let body = serde_json::to_value(&dependents).unwrap();
        assert!(body.to_string().contains("12"), "{body}");
        assert!(body.to_string().contains(&id(ResourceKind::Dataset, 6)));
    }
}
