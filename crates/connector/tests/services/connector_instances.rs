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

//! ConnectorInstanceService with mocked repositories and catalog facade: instantiation from a
//! template, owner isolation and role checks.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use catalog_api::{CatalogDistribution, MockCatalogFacadeTrait};
use common_test_utils::scopes::TestUsers;
use connector::data::entities::{
    connector_distro_relation, connector_instances, connector_templates,
};
use connector::data::factory_trait::MockConnectorRepoTrait;
use connector::data::repo_traits::connector_distro_relation_repo::{
    ConnectorDistroRelationRepoTrait, MockConnectorDistroRelationRepoTrait,
};
use connector::data::repo_traits::connector_instance_repo::MockConnectorInstanceRepoTrait;
use connector::data::repo_traits::connector_template_repo::{
    ConnectorTemplateRepoTrait, MockConnectorTemplateRepoTrait,
};
use connector::data::repo_traits::connector_use_repo::{
    ConnectorUseRepoTrait, MockConnectorUseRepoTrait,
};
use connector::entities::connector_instantiation::ConnectorInstantiationDto;
use connector::entities::connector_template::ConnectorTemplateDto;
use connector::services::connector_instance::service::ConnectorInstanceService;
use connector::{ConnectorInstanceRepoTrait, ConnectorInstanceServiceTrait};
use events::{EventCategory, EventEnvelope, EventOutcome, EventSeverity, EventSinkTrait};
use serde_json::json;
use urn::Urn;
use ymir_core::types::access::{RolePath, UserInfo, Visibility};
use ymir_oauth::{Owner, OwnerScope};

fn tenant_2() -> UserInfo {
    TestUsers::user("tenant-2", "/admin/tenant-2")
}

fn get_template_fixture_dto() -> ConnectorTemplateDto {
    let json_dto = json!({
        "authentication": {
            "type": "BASIC_AUTH",
            "username": "asd",
            "password": {
                "type": "PLAIN",
                "content": "{{__SYS_TOKEN__}}"
            }
        },
        "interaction": {
            "mode": "PULL",
            "dataAccess": {
                "protocol": "HTTP",
                "urlTemplate": "http://data-plane/{{__ACCESS_URL__}}",
                "method": ["GET", "{{__ACCESS_METHODS__}}"],
                "headers": {
                    "Content-Type": "application/json",
                    "__EXTRA__": "{{__HEADERS__}}"
                }
            }
        },
        "parameters": [
            { "paramType": "STRING",           "name": "ACCESS_URL",     "title": "Access url",     "required": true },
            { "paramType": "VEC<STRING>",       "name": "ACCESS_METHODS", "title": "Access methods", "required": true },
            { "paramType": "MAP<STRING,STRING>","name": "HEADERS",        "title": "Headers",        "required": true }
        ]
    });
    let dto: ConnectorTemplateDto = serde_json::from_value(json_dto).unwrap();
    dto
}

fn get_template_fixture_model() -> connector_templates::Model {
    connector_templates::Model {
        name: "template_name".to_string(),
        version: "1.0".to_string(),
        user_id: "system".to_string(),
        user_role: RolePath::root(),
        visibility: Visibility::Public,
        author: "admin".to_string(),
        created_at: chrono::Utc::now().into(),
        spec: serde_json::to_value(get_template_fixture_dto()).unwrap(),
    }
}

fn mock_service() -> ConnectorInstanceService {
    let mut connector_template_repo = MockConnectorTemplateRepoTrait::new();
    connector_template_repo
        .expect_get_template_by_name_and_version()
        .once()
        .returning(|_, _, _| Ok(Some(get_template_fixture_model())));
    let mut connector_instance_repo = MockConnectorInstanceRepoTrait::new();
    connector_instance_repo
        .expect_create_instance()
        .times(1)
        .returning(|model| {
            Ok(connector_instances::Model {
                id: "urn:connector-instance:fake".to_string(),
                user_id: model.owner.user_id.clone(),
                user_role: model.owner.role.clone(),
                visibility: model.owner.visibility.clone(),
                template_name: model.template_name.clone(),
                template_version: model.template_version.clone(),
                distribution_id: model.distribution_id.clone(),
                created_at: chrono::Utc::now().into(),
                metadata: model.metadata.clone(),
                configuration_parameters: model.configuration_parameters.clone(),
                authentication: model.authentication.clone(),
                interaction: model.interaction.clone(),
            })
        });
    let mut connector_distro_repo = MockConnectorDistroRelationRepoTrait::new();
    connector_distro_repo
        .expect_get_relation_by_distribution()
        .once()
        .returning(|_, _| Ok(None));
    connector_distro_repo
        .expect_create_relation()
        .once()
        .returning(|_, _, _| {
            Ok(connector_distro_relation::Model {
                distribution_id: "".to_string(),
                user_id: "system".to_string(),
                user_role: RolePath::root(),
                visibility: Visibility::Public,
                connector_instance_id: "".to_string(),
            })
        });

    let connector_template_repo: Arc<dyn ConnectorTemplateRepoTrait> =
        Arc::new(connector_template_repo);
    let connector_instance_repo: Arc<dyn ConnectorInstanceRepoTrait> =
        Arc::new(connector_instance_repo);
    let connector_distro_repo: Arc<dyn ConnectorDistroRelationRepoTrait> =
        Arc::new(connector_distro_repo);

    let mut connector_repo = MockConnectorRepoTrait::new();
    connector_repo
        .expect_get_templates_repo()
        .return_const(connector_template_repo);
    connector_repo
        .expect_get_instances_repo()
        .return_const(connector_instance_repo);
    connector_repo
        .expect_get_distro_relation_repo()
        .return_const(connector_distro_repo);
    let connector_repo = Arc::new(connector_repo);

    let mut distribution_facade = MockCatalogFacadeTrait::new();
    distribution_facade
        .expect_get_distribution()
        .once()
        .with(mockall::predicate::always(), mockall::predicate::always())
        .returning(|_, id| Ok(distribution(id)));
    let distribution_facade = Arc::new(distribution_facade);

    ConnectorInstanceService::new(
        connector_repo,
        distribution_facade,
        "http://localhost:8080".to_string(),
    )
}

/// The catalog's view of distribution `id`.
fn distribution(id: &urn::Urn) -> CatalogDistribution {
    CatalogDistribution {
        id: id.to_string(),
        dataset_id: "urn:dataset:1".into(),
        dct_format: Some("HttpData-PULL".into()),
        dcat_access_service: "urn:data-service:1".into(),
    }
}

/// An upsert resolves the template, checks the distribution, stores the instance and
/// links it to the distribution.
#[tokio::test]
async fn upsert_instantiates_the_template_and_links_the_distribution() {
    let service = mock_service();
    let result = service
        .upsert_instance(
            &TestUsers::user("tenant-1", "/admin/tenant-1"),
            &mut ConnectorInstantiationDto {
                template_name: "".to_string(),
                template_version: "".to_string(),
                distribution_id: Urn::from_str("urn:uuid:1").unwrap(),
                parameters: HashMap::from([
                    ("ACCESS_URL".to_string(), json!("value")),
                    ("ACCESS_METHODS".to_string(), json!(["value", "value"])),
                    (
                        "HEADERS".to_string(),
                        json!({
                            "value": "value",
                        }),
                    ),
                ]),
                metadata: None,
                dry_run: false,
                visibility: None,
            },
        )
        .await;
    assert!(result.is_ok());
}

fn build_service(
    template_repo: MockConnectorTemplateRepoTrait,
    instance_repo: MockConnectorInstanceRepoTrait,
    distro_repo: MockConnectorDistroRelationRepoTrait,
    distro_facade: MockCatalogFacadeTrait,
) -> ConnectorInstanceService {
    let uses = used_by(0);
    build_service_with_uses(
        template_repo,
        instance_repo,
        distro_repo,
        distro_facade,
        uses,
    )
}

/// Every instance is in use by `n` transfers.
fn used_by(n: u64) -> MockConnectorUseRepoTrait {
    let mut uses = MockConnectorUseRepoTrait::new();
    uses.expect_count().returning(move |_| Ok(n));
    uses
}

fn build_service_with_uses(
    template_repo: MockConnectorTemplateRepoTrait,
    instance_repo: MockConnectorInstanceRepoTrait,
    distro_repo: MockConnectorDistroRelationRepoTrait,
    distro_facade: MockCatalogFacadeTrait,
    uses: MockConnectorUseRepoTrait,
) -> ConnectorInstanceService {
    let mut connector_repo = MockConnectorRepoTrait::new();
    connector_repo
        .expect_get_templates_repo()
        .return_const(Arc::new(template_repo) as Arc<dyn ConnectorTemplateRepoTrait>);
    connector_repo
        .expect_get_instances_repo()
        .return_const(Arc::new(instance_repo) as Arc<dyn ConnectorInstanceRepoTrait>);
    connector_repo
        .expect_get_distro_relation_repo()
        .return_const(Arc::new(distro_repo) as Arc<dyn ConnectorDistroRelationRepoTrait>);
    connector_repo
        .expect_get_uses_repo()
        .return_const(Arc::new(uses) as Arc<dyn ConnectorUseRepoTrait>);

    ConnectorInstanceService::new(
        Arc::new(connector_repo),
        Arc::new(distro_facade),
        "http://localhost:8080".to_string(),
    )
}

/// Reading an instance the caller does not see finds nothing.
#[tokio::test]
async fn get_instance_foreign_tenant_returns_none() {
    let template_repo = MockConnectorTemplateRepoTrait::new();
    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    let distro_repo = MockConnectorDistroRelationRepoTrait::new();
    let distro_facade = MockCatalogFacadeTrait::new();

    let urn = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let urn_str = urn.to_string();

    instance_repo
        .expect_get_instance_by_id()
        .withf(move |scope, id| *scope == OwnerScope::seeing(&tenant_2()) && *id == urn_str)
        .times(1)
        .returning(|_, _| Ok(None));

    let svc = build_service(template_repo, instance_repo, distro_repo, distro_facade);
    let res = svc.get_instance_by_id(&tenant_2(), &urn).await.unwrap();
    assert!(res.is_none());
}

/// Looking up by distribution among what the caller does not see finds nothing.
#[tokio::test]
async fn get_instance_by_distribution_foreign_tenant_returns_none() {
    let template_repo = MockConnectorTemplateRepoTrait::new();
    let instance_repo = MockConnectorInstanceRepoTrait::new();
    let mut distro_repo = MockConnectorDistroRelationRepoTrait::new();
    let distro_facade = MockCatalogFacadeTrait::new();

    let distro_urn = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let distro_str = distro_urn.to_string();

    distro_repo
        .expect_get_relation_by_distribution()
        .withf(move |scope, distro| {
            *scope == OwnerScope::seeing(&tenant_2()) && *distro == distro_str
        })
        .times(1)
        .returning(|_, _| Ok(None));

    let svc = build_service(template_repo, instance_repo, distro_repo, distro_facade);
    let res = svc
        .get_instance_by_distribution(&tenant_2(), &distro_urn)
        .await
        .unwrap();
    assert!(res.is_none());
}

/// Deleting an instance the caller does not act on is not found before touching relations or uses.
#[tokio::test]
async fn delete_instance_foreign_tenant_returns_not_found() {
    let template_repo = MockConnectorTemplateRepoTrait::new();
    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    let distro_repo = MockConnectorDistroRelationRepoTrait::new();
    let distro_facade = MockCatalogFacadeTrait::new();

    let urn = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let urn_str = urn.to_string();

    instance_repo
        .expect_get_instance_by_id()
        .withf(move |scope, id| *scope == OwnerScope::acting(&tenant_2()) && *id == urn_str)
        .times(1)
        .returning(|_, _| Ok(None));

    let uses = MockConnectorUseRepoTrait::new();
    let svc = build_service_with_uses(
        template_repo,
        instance_repo,
        distro_repo,
        distro_facade,
        uses,
    );
    let res = svc.delete_instance_by_id(&tenant_2(), &urn).await;
    assert!(matches!(
        res,
        Err(ymir_core::errors::Errors::MissingResourceError { .. })
    ));
}

/// The caller owns what it instantiates, from a template it sees.
#[tokio::test]
async fn upsert_belongs_to_the_caller() {
    let mut template_repo = MockConnectorTemplateRepoTrait::new();
    template_repo
        .expect_get_template_by_name_and_version()
        .withf(|scope, name, ver| {
            *scope == OwnerScope::seeing(&tenant_2()) && name == "template_name" && ver == "1.0"
        })
        .times(1)
        .returning(|_, _, _| Ok(Some(get_template_fixture_model())));

    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    instance_repo
        .expect_create_instance()
        .withf(|m| m.owner == Owner::private(&tenant_2()))
        .times(1)
        .returning(|model| {
            Ok(connector_instances::Model {
                id: "urn:connector-instance:fake".to_string(),
                user_id: model.owner.user_id.clone(),
                user_role: model.owner.role.clone(),
                visibility: model.owner.visibility.clone(),
                template_name: model.template_name.clone(),
                template_version: model.template_version.clone(),
                distribution_id: model.distribution_id.clone(),
                created_at: chrono::Utc::now().into(),
                metadata: model.metadata.clone(),
                configuration_parameters: model.configuration_parameters.clone(),
                authentication: model.authentication.clone(),
                interaction: model.interaction.clone(),
            })
        });

    let mut distro_repo = MockConnectorDistroRelationRepoTrait::new();
    distro_repo
        .expect_get_relation_by_distribution()
        .withf(|scope, _| *scope == OwnerScope::acting(&tenant_2()))
        .times(1)
        .returning(|_, _| Ok(None));
    distro_repo
        .expect_create_relation()
        .withf(|owner, _, _| *owner == Owner::private(&tenant_2()))
        .times(1)
        .returning(|_, _, _| {
            Ok(connector_distro_relation::Model {
                distribution_id: "".to_string(),
                user_id: "tenant-2".to_string(),
                user_role: "/admin/tenant-2".parse().unwrap(),
                visibility: Visibility::Private,
                connector_instance_id: "".to_string(),
            })
        });

    let mut distro_facade = MockCatalogFacadeTrait::new();
    distro_facade
        .expect_get_distribution()
        .withf(|user, _| user.id() == "tenant-2")
        .times(1)
        .returning(|_, id| Ok(distribution(id)));

    let svc = build_service(template_repo, instance_repo, distro_repo, distro_facade);

    let mut dto = ConnectorInstantiationDto {
        template_name: "template_name".to_string(),
        template_version: "1.0".to_string(),
        distribution_id: Urn::from_str("urn:uuid:1").unwrap(),
        parameters: HashMap::from([
            ("ACCESS_URL".to_string(), json!("value")),
            ("ACCESS_METHODS".to_string(), json!(["value", "value"])),
            ("HEADERS".to_string(), json!({ "value": "value" })),
        ]),
        metadata: None,
        dry_run: false,
        visibility: None,
    };

    let result = svc.upsert_instance(&tenant_2(), &mut dto).await;
    assert_eq!(result.unwrap().user_id, "tenant-2");
}

/// A template the caller does not see is a 404.
#[tokio::test]
async fn upsert_with_template_not_visible_is_not_found() {
    let mut template_repo = MockConnectorTemplateRepoTrait::new();
    template_repo
        .expect_get_template_by_name_and_version()
        .withf(|scope, name, ver| {
            *scope == OwnerScope::seeing(&tenant_2()) && name == "template_name" && ver == "1.0"
        })
        .times(1)
        .returning(|_, _, _| Ok(None));

    let svc = build_service(
        template_repo,
        MockConnectorInstanceRepoTrait::new(),
        MockConnectorDistroRelationRepoTrait::new(),
        MockCatalogFacadeTrait::new(),
    );
    let err = svc
        .upsert_instance(
            &tenant_2(),
            &mut ConnectorInstantiationDto {
                template_name: "template_name".to_string(),
                template_version: "1.0".to_string(),
                distribution_id: Urn::from_str("urn:uuid:1").unwrap(),
                parameters: HashMap::new(),
                metadata: None,
                dry_run: false,
                visibility: None,
            },
        )
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        ymir_core::errors::Errors::MissingResourceError { .. }
    ));
}

fn owned_instance_model(id: &str) -> connector_instances::Model {
    let tpl = get_template_fixture_dto();
    connector_instances::Model {
        id: id.to_string(),
        user_id: "tenant-2".to_string(),
        user_role: RolePath::from_str("/admin/tenant-2").unwrap(),
        visibility: Visibility::Private,
        template_name: "tpl".to_string(),
        template_version: "1.0".to_string(),
        distribution_id: "urn:distribution:1".to_string(),
        created_at: chrono::Utc::now().into(),
        metadata: json!({}),
        configuration_parameters: json!({}),
        authentication: serde_json::to_value(tpl.authentication).unwrap(),
        interaction: serde_json::to_value(tpl.interaction).unwrap(),
    }
}

/// Deleting an instance while active transfers reference it returns 409 Conflict without deleting
/// the repositories.
#[tokio::test]
async fn delete_instance_with_active_transfers_returns_conflict() {
    let urn = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let expected_urn = urn.clone();
    let urn_str = urn.to_string();

    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    instance_repo
        .expect_get_instance_by_id()
        .withf(move |scope, id| *scope == OwnerScope::acting(&tenant_2()) && *id == urn.to_string())
        .times(1)
        .returning(move |_, _| Ok(Some(owned_instance_model(&urn_str))));

    let mut uses = MockConnectorUseRepoTrait::new();
    uses.expect_count()
        .withf(move |id| *id == expected_urn.to_string())
        .times(1)
        .returning(|_| Ok(2));

    let svc = build_service_with_uses(
        MockConnectorTemplateRepoTrait::new(),
        instance_repo,
        MockConnectorDistroRelationRepoTrait::new(),
        MockCatalogFacadeTrait::new(),
        uses,
    );

    let err = svc
        .delete_instance_by_id(
            &tenant_2(),
            &Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap(),
        )
        .await
        .unwrap_err();
    assert!(connector::ConnectorErrors::is_conflict(&err), "{err:?}");
}

/// Deleting an instance when all referencing transfers are terminated succeeds.
#[tokio::test]
async fn delete_instance_when_no_active_transfers_succeeds() {
    let urn = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let urn_str = urn.to_string();
    let urn_lookup = urn_str.clone();

    let mut distro_repo = MockConnectorDistroRelationRepoTrait::new();
    distro_repo
        .expect_delete_relation_by_instance()
        .times(1)
        .returning(|_, _| Ok(()));

    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    instance_repo
        .expect_get_instance_by_id()
        .times(1)
        .returning(move |_, _| Ok(Some(owned_instance_model(&urn_lookup))));
    instance_repo
        .expect_delete_instance_by_id()
        .withf(move |scope, id| *scope == OwnerScope::acting(&tenant_2()) && *id == urn_str)
        .times(1)
        .returning(|_, _| Ok(Owner::private(&tenant_2())));

    let svc = build_service(
        MockConnectorTemplateRepoTrait::new(),
        instance_repo,
        distro_repo,
        MockCatalogFacadeTrait::new(),
    );

    let res = svc.delete_instance_by_id(&tenant_2(), &urn).await;
    assert!(res.is_ok());
}

#[derive(Default)]
struct CaptureSink(Mutex<Vec<EventEnvelope>>);

#[async_trait]
impl EventSinkTrait for CaptureSink {
    async fn emit_envelope(&self, envelope: EventEnvelope) -> ymir_core::errors::Outcome<()> {
        self.0.lock().unwrap().push(envelope);
        Ok(())
    }
}

#[tokio::test]
async fn delete_instance_guard_emits_policy_decisions() {
    let urn = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let urn_str = urn.to_string();
    let deny_urn_str = urn_str.clone();
    let permit_urn_str = urn_str.clone();

    let mut deny_instance_repo = MockConnectorInstanceRepoTrait::new();
    deny_instance_repo
        .expect_get_instance_by_id()
        .times(1)
        .returning(move |_, _| Ok(Some(owned_instance_model(&deny_urn_str))));

    let deny_sink = Arc::new(CaptureSink::default());
    let deny_svc = build_service_with_uses(
        MockConnectorTemplateRepoTrait::new(),
        deny_instance_repo,
        MockConnectorDistroRelationRepoTrait::new(),
        MockCatalogFacadeTrait::new(),
        used_by(1),
    )
    .with_event_sink(deny_sink.clone());

    assert!(deny_svc
        .delete_instance_by_id(&tenant_2(), &urn)
        .await
        .is_err());
    let deny_events = deny_sink.0.lock().unwrap().clone();
    assert_eq!(deny_events.len(), 1);
    assert_eq!(deny_events[0].event_type, EventCategory::UsageControl);
    assert_eq!(deny_events[0].outcome, Some(EventOutcome::Denied));
    assert_eq!(deny_events[0].severity, EventSeverity::Warn);
    assert_eq!(deny_events[0].topic.as_str(), "usage_control:pdp:evaluated");
    assert_eq!(deny_events[0].payload_type, "usage_control.decision.v1");

    let mut distro_repo = MockConnectorDistroRelationRepoTrait::new();
    distro_repo
        .expect_delete_relation_by_instance()
        .returning(|_, _| Ok(()));
    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    instance_repo
        .expect_get_instance_by_id()
        .times(1)
        .returning(move |_, _| Ok(Some(owned_instance_model(&permit_urn_str))));
    instance_repo
        .expect_delete_instance_by_id()
        .withf(move |_, id| *id == urn_str)
        .returning(|_, _| Ok(Owner::private(&tenant_2())));

    let permit_sink = Arc::new(CaptureSink::default());
    let permit_svc = build_service(
        MockConnectorTemplateRepoTrait::new(),
        instance_repo,
        distro_repo,
        MockCatalogFacadeTrait::new(),
    )
    .with_event_sink(permit_sink.clone());

    permit_svc
        .delete_instance_by_id(&tenant_2(), &urn)
        .await
        .unwrap();
    let permit_events = permit_sink.0.lock().unwrap().clone();
    assert_eq!(permit_events.len(), 2);
    assert_eq!(permit_events[0].event_type, EventCategory::UsageControl);
    assert_eq!(permit_events[0].outcome, Some(EventOutcome::Success));
    assert_eq!(
        permit_events[0].topic.as_str(),
        "usage_control:pdp:evaluated"
    );
    assert_eq!(
        permit_events[1].topic.as_str(),
        "connector_instances:deleted"
    );
}

/// `VAULT_REF` was removed in favour of keystore-backed `{{__RUNTIME_SECRET_{/key}__}}`
/// placeholders; attempting to deserialize it must fail cleanly.
#[test]
fn removed_vault_ref_secret_source_is_rejected() {
    let raw = json!({
        "type": "VAULT_REF",
        "content": { "path": "/secret", "key": "token" }
    });
    let res = serde_json::from_value::<connector_api::SecretString>(raw);
    assert!(res.is_err());
}

/// `get_instance_by_id` caches repeated lookups in L1 and evicts the entry on delete.
#[tokio::test]
async fn get_instance_by_id_caches_hits_and_evicts_on_delete() {
    let urn = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let urn_str = urn.to_string();
    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    let mut distro_repo = MockConnectorDistroRelationRepoTrait::new();

    let tpl = get_template_fixture_dto();
    let model = connector_instances::Model {
        id: urn_str.clone(),
        user_id: "tenant-2".to_string(),
        user_role: RolePath::from_str("/admin/tenant-2").unwrap(),
        visibility: Visibility::Private,
        template_name: "tpl".to_string(),
        template_version: "1.0".to_string(),
        distribution_id: "urn:distribution:1".to_string(),
        created_at: chrono::Utc::now().into(),
        metadata: json!({}),
        configuration_parameters: json!({}),
        authentication: serde_json::to_value(tpl.authentication).unwrap(),
        interaction: serde_json::to_value(tpl.interaction).unwrap(),
    };
    let model_ret = model.clone();
    instance_repo
        .expect_get_instance_by_id()
        .times(3)
        .returning(move |_, _| Ok(Some(model_ret.clone())));
    distro_repo
        .expect_delete_relation_by_instance()
        .times(1)
        .returning(|_, _| Ok(()));
    instance_repo
        .expect_delete_instance_by_id()
        .times(1)
        .returning(|_, _| Ok(Owner::private(&tenant_2())));

    let svc = build_service(
        MockConnectorTemplateRepoTrait::new(),
        instance_repo,
        distro_repo,
        MockCatalogFacadeTrait::new(),
    );

    assert!(svc
        .get_instance_by_id(&tenant_2(), &urn)
        .await
        .unwrap()
        .is_some());
    assert!(svc
        .get_instance_by_id(&tenant_2(), &urn)
        .await
        .unwrap()
        .is_some());

    svc.delete_instance_by_id(&tenant_2(), &urn).await.unwrap();

    // Delete invalidated L1 so the next read hits the repository again.
    assert!(svc
        .get_instance_by_id(&tenant_2(), &urn)
        .await
        .unwrap()
        .is_some());
}

/// Required parameters with a `defaultValue` pass validation when omitted, and dry-run returns the spelled-right URN.
#[tokio::test]
async fn upsert_applies_defaults_to_required_parameters_and_returns_valid_dry_run_urn() {
    let tpl_json = json!({
        "authentication": { "type": "NO_AUTH" },
        "interaction": {
            "mode": "PULL",
            "dataAccess": {
                "protocol": "HTTP",
                "urlTemplate": "{{__ACCESS_URL__}}",
                "method": "{{__ALLOWED_METHODS__}}"
            }
        },
        "parameters": [
            { "paramType": "STRING", "name": "ACCESS_URL", "title": "Access URL", "required": true },
            { "paramType": "VEC<STRING>", "name": "ALLOWED_METHODS", "title": "Methods", "required": true, "defaultValue": "[\"GET\"]" }
        ]
    });
    let tpl_dto: ConnectorTemplateDto = serde_json::from_value(tpl_json).unwrap();
    let tpl_model = connector_templates::Model {
        name: "pull-default".into(),
        version: "1.0".into(),
        user_id: "system".into(),
        user_role: RolePath::root(),
        visibility: Visibility::Public,
        author: "admin".into(),
        created_at: chrono::Utc::now().into(),
        spec: serde_json::to_value(tpl_dto).unwrap(),
    };

    let mut template_repo = MockConnectorTemplateRepoTrait::new();
    template_repo
        .expect_get_template_by_name_and_version()
        .times(1)
        .returning(move |_, _, _| Ok(Some(tpl_model.clone())));
    let mut distro_facade = MockCatalogFacadeTrait::new();
    distro_facade
        .expect_get_distribution()
        .times(1)
        .returning(|_, id| Ok(distribution(id)));

    let svc = build_service(
        template_repo,
        MockConnectorInstanceRepoTrait::new(),
        MockConnectorDistroRelationRepoTrait::new(),
        distro_facade,
    );

    let dto = svc
        .upsert_instance(
            &tenant_2(),
            &mut ConnectorInstantiationDto {
                template_name: "pull-default".into(),
                template_version: "1.0".into(),
                distribution_id: Urn::from_str("urn:uuid:1").unwrap(),
                parameters: HashMap::from([(
                    "ACCESS_URL".into(),
                    json!("https://api.example.com/v1"),
                )]),
                metadata: None,
                dry_run: true,
                visibility: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(dto.id.to_string(), "urn:connector-instance:dry-run");
}

/// Re-binding a distribution deletes the previous orphan instance when no active transfers use it.
#[tokio::test]
async fn upsert_rebinding_distribution_removes_idle_previous_instance() {
    let mut template_repo = MockConnectorTemplateRepoTrait::new();
    template_repo
        .expect_get_template_by_name_and_version()
        .times(1)
        .returning(|_, _, _| Ok(Some(get_template_fixture_model())));

    let prev_id = "urn:uuid:00000000-0000-0000-0000-000000000001";
    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    instance_repo
        .expect_create_instance()
        .times(1)
        .returning(|model| {
            Ok(connector_instances::Model {
                id: "urn:uuid:00000000-0000-0000-0000-000000000002".to_string(),
                user_id: model.owner.user_id.clone(),
                user_role: model.owner.role.clone(),
                visibility: model.owner.visibility.clone(),
                template_name: model.template_name.clone(),
                template_version: model.template_version.clone(),
                distribution_id: model.distribution_id.clone(),
                created_at: chrono::Utc::now().into(),
                metadata: model.metadata.clone(),
                configuration_parameters: model.configuration_parameters.clone(),
                authentication: model.authentication.clone(),
                interaction: model.interaction.clone(),
            })
        });
    instance_repo
        .expect_delete_instance_by_id()
        .withf(move |_, id| id == prev_id)
        .times(1)
        .returning(|_, _| Ok(Owner::private(&tenant_2())));

    let mut distro_repo = MockConnectorDistroRelationRepoTrait::new();
    distro_repo
        .expect_get_relation_by_distribution()
        .times(1)
        .returning(move |_, distro| {
            Ok(Some(connector_distro_relation::Model {
                distribution_id: distro.to_string(),
                user_id: "tenant-2".into(),
                user_role: "/admin/tenant-2".parse().unwrap(),
                visibility: Visibility::Private,
                connector_instance_id: prev_id.to_string(),
            }))
        });
    distro_repo
        .expect_update_relation()
        .times(1)
        .returning(|_, distro, new_id| {
            Ok(connector_distro_relation::Model {
                distribution_id: distro.to_string(),
                user_id: "tenant-2".into(),
                user_role: "/admin/tenant-2".parse().unwrap(),
                visibility: Visibility::Private,
                connector_instance_id: new_id.to_string(),
            })
        });

    let mut distro_facade = MockCatalogFacadeTrait::new();
    distro_facade
        .expect_get_distribution()
        .times(1)
        .returning(|_, id| Ok(distribution(id)));

    let svc = build_service(template_repo, instance_repo, distro_repo, distro_facade);

    let updated = svc
        .upsert_instance(
            &tenant_2(),
            &mut ConnectorInstantiationDto {
                template_name: "template_name".into(),
                template_version: "1.0".into(),
                distribution_id: Urn::from_str("urn:uuid:1").unwrap(),
                parameters: HashMap::from([
                    ("ACCESS_URL".into(), json!("value")),
                    ("ACCESS_METHODS".into(), json!(["GET"])),
                    ("HEADERS".into(), json!({ "Accept": "application/json" })),
                ]),
                metadata: None,
                dry_run: false,
                visibility: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        updated.id.to_string(),
        "urn:uuid:00000000-0000-0000-0000-000000000002"
    );
}

/// A use is kept only on an instance the caller acts on, and ending one nobody has is fine.
#[tokio::test]
async fn uses_are_kept_on_instances_the_caller_acts_on() {
    let known = Urn::from_str("urn:uuid:f47ac10b-58cc-4372-a567-0e02b2c3d479").unwrap();
    let other = Urn::from_str("urn:uuid:00000000-0000-0000-0000-000000000009").unwrap();
    let transfer = Urn::from_str("urn:dataplane-transfer:1").unwrap();
    let id = known.to_string();
    let mut instance_repo = MockConnectorInstanceRepoTrait::new();
    instance_repo
        .expect_get_instance_by_id()
        .withf(|scope, _| *scope == OwnerScope::acting(&tenant_2()))
        .returning(move |_, asked| Ok((asked == id).then(|| owned_instance_model(&id))));
    let mut uses = MockConnectorUseRepoTrait::new();
    uses.expect_start().times(1).returning(|_, _| Ok(()));
    uses.expect_end().times(1).returning(|_, _| Ok(()));
    let svc = build_service_with_uses(
        MockConnectorTemplateRepoTrait::new(),
        instance_repo,
        MockConnectorDistroRelationRepoTrait::new(),
        MockCatalogFacadeTrait::new(),
        uses,
    );
    let caller = tenant_2();

    svc.start_use(&caller, &known, &transfer).await.unwrap();
    svc.end_use(&caller, &known, &transfer).await.unwrap();
    let refused = svc.start_use(&caller, &other, &transfer).await;
    assert!(matches!(
        refused,
        Err(ymir_core::errors::Errors::MissingResourceError { .. })
    ));
    svc.end_use(&caller, &other, &transfer).await.unwrap();
}
