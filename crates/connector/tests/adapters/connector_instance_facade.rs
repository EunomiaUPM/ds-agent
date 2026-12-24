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
//! against a fake service behind the real auth middleware.

use std::str::FromStr;
use std::sync::Arc;

use axum::Router;
use connector::entities::connector_instantiation::ConnectorInstantiationDto;
use connector::http::connector_instance::ConnectorInstanceRouter;
use connector::{ConnectorInstanceLocalFacade, ConnectorInstanceServiceTrait};
use connector_api::{
    AuthenticationConfig, ConnectorInstanceDto, ConnectorInstanceFacadeTrait,
    ConnectorInstanceRemoteFacade, ConnectorMetadata, HttpSpec, InteractionConfig, ProtocolSpec,
    PullLifecycle, TemplateVecString,
};
use urn::Urn;
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_core::errors::Outcome;
use ymir_core::types::access::{RolePath, UserInfo, Visibility};
use ymir_oauth::token_validator::{FixedUserValidator, OauthTokenValidatorTrait};
use ymir_oauth::OwnerScope;
use ymir_vault::FileVault;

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
        authentication_config: AuthenticationConfig::NoAuth,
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
}

impl FakeInstances {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            owner: TENANT_A.to_string(),
            instance: instance(),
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
}

/// Serves the catalog's connector API (its real router and auth middleware, with the static
/// identity provider acting as the root) and returns the remote facade pointed at it.
async fn remote_facade(svc: Arc<FakeInstances>) -> ConnectorInstanceRemoteFacade {
    let validator: Arc<dyn OauthTokenValidatorTrait> =
        Arc::new(FixedUserValidator::new(UserInfo::system()));
    let instances = ConnectorInstanceRouter::new(svc).router().route_layer(
        axum::middleware::from_fn_with_state(validator, ymir_oauth::OauthHttpMiddleware::run),
    );
    let app = Router::new().nest("/api/v1/connector/instances", instances);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let http = HostConfig {
        protocol: "http".to_string(),
        host: "127.0.0.1".to_string(),
        port: Some(port),
        internal_port: None,
    };
    let catalog = ApiAddress::new(HostSetConfig { http, grpc: None }, "v1");
    // A vault without the service token: the calls go without it.
    let vault = FileVault::new(std::env::temp_dir().join("connector-tests-empty-vault"));
    ConnectorInstanceRemoteFacade::new(&catalog, Arc::new(vault))
}

/// Finds by id and by distribution, and a missing instance is `None`.
async fn assert_contract(facade: &dyn ConnectorInstanceFacadeTrait) {
    let found = facade.get_instance_by_id(&instance_urn()).await.unwrap();
    assert_eq!(found.map(|i| i.id), Some(instance_urn()));

    let by_dist = facade
        .get_instance_by_distribution(&distribution_urn())
        .await
        .unwrap();
    assert_eq!(by_dist.map(|i| i.id), Some(instance_urn()));

    let missing = Urn::from_str("urn:connector-instance:missing").unwrap();
    assert!(facade.get_instance_by_id(&missing).await.unwrap().is_none());
}

/// The local facade finds by id and distribution whoever owns the instance: in-process flows
/// already know which one they want.
#[tokio::test]
async fn local_facade_honours_the_contract() {
    let facade = ConnectorInstanceLocalFacade::new(FakeInstances::new());
    assert_contract(&facade).await;
}

/// The HTTP facade gives the same answers as the local one.
#[tokio::test]
async fn remote_facade_honours_the_contract() {
    assert_contract(&remote_facade(FakeInstances::new()).await).await;
}
