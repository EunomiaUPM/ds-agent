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

//! ConnectorInstanceFacadeTrait: the in-process facade and the HTTP facade answer alike,
//! against a fake service behind the real routes and the management door.

use std::collections::BTreeSet;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use axum::Router;
use common_dsp::routes::connector as routes;
use common_test_utils::contract::{SameAnswer, ServedAgent};
use connector::entities::connector_instantiation::ConnectorInstantiationDto;
use connector::http::connector_instance::ConnectorInstanceRouter;
use connector::{ConnectorInstanceLocalFacade, ConnectorInstanceServiceTrait};
use connector_api::{
    AuthenticationConfig, ConnectorInstanceDto, ConnectorInstanceFacadeTrait,
    ConnectorInstanceRemoteFacade, ConnectorMetadata, HttpSpec, InteractionConfig, ProtocolSpec,
    PullLifecycle, SecretSource, SecretString, TemplateVecString,
};
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::{RolePath, UserInfo, Visibility};
use ymir_oauth::OwnerScope;

const TENANT_A: &str = "tenant-a";

fn instance_urn() -> Urn {
    Urn::from_str("urn:connector-instance:1").unwrap()
}

fn distribution_urn() -> Urn {
    Urn::from_str("urn:distribution:1").unwrap()
}

fn instance() -> ConnectorInstanceDto {
    ConnectorInstanceDto {
        id: instance_urn(),
        user_id: "user-1".to_string(),
        metadata: ConnectorMetadata {
            name: Some("contract".to_string()),
            author: None,
            description: None,
            version: None,
            created_at: None,
        },
        authentication_config: AuthenticationConfig::BearerToken {
            token: SecretString {
                source: SecretSource::Plain("{{__RUNTIME_SECRET_/lab/token__}}".to_string()),
            },
        },
        interaction: InteractionConfig::Pull(PullLifecycle {
            lifetime: Default::default(),
            max_retries: None,
            policy_cache_ttl_secs: None,
            data_access: ProtocolSpec::Http(HttpSpec {
                url_template: "https://example.com/data".to_string(),
                method: TemplateVecString::Value(vec!["GET".to_string()]),
                headers: None,
                body_template: None,
            }),
        }),
        distribution_id: distribution_urn(),
    }
}

/// One private instance of `TENANT_A`; reads honour what the caller sees.
struct FakeInstances {
    owner: String,
    instance: ConnectorInstanceDto,
    uses: Mutex<BTreeSet<String>>,
}

impl FakeInstances {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            owner: TENANT_A.to_string(),
            instance: instance(),
            uses: Mutex::default(),
        })
    }

    fn visible(&self, user: &UserInfo, found: bool) -> Option<ConnectorInstanceDto> {
        let role: RolePath = "/admin/a".parse().unwrap();
        let seen = OwnerScope::seeing(user).admits(&self.owner, &role, &Visibility::Private);
        (found && seen).then(|| self.instance.clone())
    }
}

#[async_trait::async_trait]
impl ConnectorInstanceServiceTrait for FakeInstances {
    async fn get_instance_by_id(
        &self,
        user: &UserInfo,
        id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>> {
        Ok(self.visible(user, *id == self.instance.id))
    }

    async fn get_instance_by_distribution(
        &self,
        user: &UserInfo,
        distribution_id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>> {
        Ok(self.visible(user, *distribution_id == self.instance.distribution_id))
    }

    async fn upsert_instance(
        &self,
        _user: &UserInfo,
        _dto: &mut ConnectorInstantiationDto,
    ) -> Outcome<ConnectorInstanceDto> {
        unimplemented!("not part of the facade contract")
    }

    async fn delete_instance_by_id(&self, _user: &UserInfo, _id: &Urn) -> Outcome<()> {
        unimplemented!("not part of the facade contract")
    }

    async fn start_use(&self, user: &UserInfo, id: &Urn, transfer: &Urn) -> Outcome<()> {
        if self.visible(user, *id == self.instance.id).is_none() {
            return Err(Errors::missing_resource(id.to_string(), "no such instance"));
        }
        self.uses.lock().unwrap().insert(transfer.to_string());
        Ok(())
    }

    async fn end_use(&self, _user: &UserInfo, _id: &Urn, transfer: &Urn) -> Outcome<()> {
        self.uses.lock().unwrap().remove(transfer.as_str());
        Ok(())
    }
}

async fn facades(
    service: Arc<FakeInstances>,
) -> (ConnectorInstanceLocalFacade, ConnectorInstanceRemoteFacade) {
    let instances = ConnectorInstanceRouter::new(service.clone()).router();
    let app = Router::new().nest(routes::instances::PREFIX, instances);
    let served = ServedAgent::serve("/api/v1/connector", ServedAgent::guarded(app)).await;
    let remote = ConnectorInstanceRemoteFacade::new(&served.address, served.vault);
    (ConnectorInstanceLocalFacade::new(service), remote)
}

/// The instance as it is kept, secrets and all.
fn whole(answer: Outcome<Option<ConnectorInstanceDto>>) -> Outcome<Option<Value>> {
    answer.map(|found| found.map(|i| serde_json::to_value(i).unwrap()))
}

/// An instance is found whole by id and by distribution, whoever owns it; a missing one is
/// `None`.
#[tokio::test]
async fn an_instance_is_read_alike() {
    let (local, remote) = facades(FakeInstances::new()).await;
    let missing = Urn::from_str("urn:connector-instance:missing").unwrap();
    for (asked, some) in [(instance_urn(), true), (missing, false)] {
        let found = SameAnswer::of(
            whole(local.get_instance_by_id(&asked).await),
            whole(remote.get_instance_by_id(&asked).await),
        );
        assert_eq!(found.unwrap().is_some(), some, "{asked}");
    }
    let nowhere = Urn::from_str("urn:distribution:missing").unwrap();
    for (asked, some) in [(distribution_urn(), true), (nowhere, false)] {
        let found = SameAnswer::of(
            whole(local.get_instance_by_distribution(&asked).await),
            whole(remote.get_instance_by_distribution(&asked).await),
        );
        assert_eq!(found.unwrap().is_some(), some, "{asked}");
    }
}

/// A use is kept once however often it is said, ends once, and needs an instance.
#[tokio::test]
async fn uses_are_said_alike() {
    let service = FakeInstances::new();
    let (local, remote) = facades(service.clone()).await;
    let facades: [&dyn ConnectorInstanceFacadeTrait; 2] = [&local, &remote];
    let transfer = Urn::from_str("urn:dataplane-transfer:1").unwrap();
    for facade in facades {
        for _ in 0..2 {
            let started = facade.start_use(&instance_urn(), &transfer).await;
            started.unwrap();
        }
        assert_eq!(service.uses.lock().unwrap().len(), 1);
        for _ in 0..2 {
            facade.end_use(&instance_urn(), &transfer).await.unwrap();
        }
        assert!(service.uses.lock().unwrap().is_empty());
    }
    let missing = Urn::from_str("urn:connector-instance:missing").unwrap();
    let refused = SameAnswer::of(
        local.start_use(&missing, &transfer).await,
        remote.start_use(&missing, &transfer).await,
    );
    assert!(matches!(refused, Err(Errors::MissingResourceError { .. })));
}
