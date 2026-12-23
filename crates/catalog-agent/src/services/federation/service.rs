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

//! Federation service over the catalog's DID document and the user's peer token.

use std::sync::Arc;

use axum::http::StatusCode;
use common_access::facades::auth::grants::GrantsFacadeExt;
use serde_json::Value;
use ymir_client::http_client;
use ymir_client::ClientExt;
use ymir_core::errors::{BadFormat, Errors, Outcome, PetitionFailure};
use ymir_core::types::access::UserInfo;
use ymir_gnap::grant_request::access::{AccessNeed, AccessType, ResourceAccess};

use crate::config::FederationConfig;
use crate::services::federation::views::{FederatedCatalogView, FederationView};
use crate::services::federation::FederationServiceTrait;
use crate::setup::context::AppContext;

const ENROLLMENT: &str = "https://w3id.org/gnap4ds/enrollment";

pub struct FederationService {
    ctx: Arc<AppContext>,
}

impl FederationService {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    fn config(&self) -> Outcome<&FederationConfig> {
        self.ctx.config.federation().ok_or_else(|| {
            Errors::missing_resource("federation", "no federated catalog is configured")
        })
    }

    /// The view of the catalog that `document`, its DID document, describes.
    fn view(config: &FederationConfig, document: &Value) -> Outcome<FederationView> {
        let did = document
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| Self::bad("the catalog's DID document has no id"))?;
        if config
            .did
            .as_deref()
            .is_some_and(|expected| expected != did)
        {
            return Err(Self::bad(format!(
                "the catalog presents {did}, not the configured {}",
                config.did.as_deref().unwrap_or_default()
            )));
        }
        let gate = Self::service(document, "AuthorizationServer")?;
        let read_url = Self::service(document, "FederatedCatalog")?;
        let registry_url = Self::service(document, "ParticipantRegistry")?;
        Ok(FederationView {
            url: config.url.trim_end_matches('/').to_string(),
            did: did.to_string(),
            name: config.name.clone().unwrap_or_else(|| did.to_string()),
            access_url: format!("{}/access", gate.trim_end_matches('/')),
            enrollment_access: vec![Self::located(
                AccessType::Other(ENROLLMENT.to_string()),
                &registry_url,
            )],
            read_access: vec![ResourceAccess::catalog(read_url.clone())],
            read_url,
            registry_url,
        })
    }

    /// The endpoint of the document's service of `kind`.
    fn service(document: &Value, kind: &str) -> Outcome<String> {
        document
            .get("service")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|service| match service.get("type") {
                Some(Value::String(t)) => t == kind,
                Some(Value::Array(types)) => types.iter().any(|t| t.as_str() == Some(kind)),
                _ => false,
            })
            .and_then(|service| service.get("serviceEndpoint"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Self::bad(format!("the catalog's DID document lists no {kind}")))
    }

    fn located(r#type: AccessType, location: &str) -> ResourceAccess {
        ResourceAccess {
            r#type,
            actions: None,
            locations: Some(vec![location.to_string()]),
            datatypes: None,
            identifier: None,
            privileges: None,
        }
    }

    fn bad(reason: impl Into<String>) -> Errors {
        Errors::format(BadFormat::Sent, reason)
    }

    /// A token the catalog no longer takes means the read access is gone.
    fn rejected(error: Errors) -> Errors {
        match error {
            Errors::PetitionError {
                failure:
                    PetitionFailure::HttpStatus(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN),
                ..
            } => Errors::forbidden("the federated catalog refused the read access"),
            other => other,
        }
    }
}

#[async_trait::async_trait]
impl FederationServiceTrait for FederationService {
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn describe(&self) -> Outcome<FederationView> {
        let config = self.config()?;
        let url = format!("{}/.well-known/did.json", config.url.trim_end_matches('/'));
        let document: Value = http_client().get_json(&url, None).await?;
        Self::view(config, &document)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn read(&self, user: &UserInfo) -> Outcome<FederatedCatalogView> {
        let federation = self.describe().await?;
        let need = AccessNeed::Catalog {
            base: federation.read_url.clone(),
        };
        let url = federation.read_url.clone();
        self.ctx
            .ports
            .auth
            .grants
            .read_with_peer_token(user, &federation.did, &need, |headers| async move {
                http_client()
                    .get_json::<FederatedCatalogView>(&url, headers)
                    .await
                    .map_err(Self::rejected)
            })
            .await
    }
}
