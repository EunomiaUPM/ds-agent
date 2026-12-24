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

//! The calls to another agent's API: its address, the service token and its errors, given as the
//! local adapters give them.

mod refusal;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use ymir_client::{http_client, ClientExt, HttpBody};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostSetConfigTrait, Transport};
use ymir_core::errors::{Errors, Outcome, PetitionFailure};
use ymir_vault::VaultTrait;

use crate::facades::service_headers;

use refusal::AgentRefusal;

/// What the remote adapter of every contract calls its agent with.
pub struct AgentClient {
    base_url: String,
    /// Where the deployment's service token is read, at each call.
    vault: Arc<dyn VaultTrait>,
}

impl AgentClient {
    /// Calls under `prefix` (`/catalog-agent`) of the API of `agent`.
    pub fn new(agent: &ApiAddress, prefix: &str, vault: Arc<dyn VaultTrait>) -> Self {
        let host = agent.hosts().url(Transport::Http);
        Self {
            base_url: format!("{host}{}{prefix}", agent.api_path()),
            vault,
        }
    }

    /// GETs `path`; a 404 is the missing-resource error the local adapters give.
    pub async fn get<T: DeserializeOwned + Send>(&self, path: &str) -> Outcome<T> {
        let answer = http_client()
            .get_json(&self.url(path), service_headers(&*self.vault).await)
            .await;
        Self::as_local(answer, path)
    }

    /// GETs `path`; a 404 is `None`.
    pub async fn find<T: DeserializeOwned + Send>(&self, path: &str) -> Outcome<Option<T>> {
        match self.get(path).await {
            Ok(found) => Ok(Some(found)),
            Err(Errors::MissingResourceError { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// PUTs `body` to `path`; a 404 is a missing resource.
    pub async fn put<B: Serialize + Sync>(&self, path: &str, body: &B) -> Outcome<()> {
        let headers = service_headers(&*self.vault).await;
        let answer = http_client()
            .send_ok(Method::PUT, &self.url(path), headers, HttpBody::json(body)?)
            .await;
        Self::as_local(answer, path)
    }

    /// DELETEs `path`; a 404 is a missing resource.
    pub async fn delete(&self, path: &str) -> Outcome<()> {
        let headers = service_headers(&*self.vault).await;
        let answer = http_client()
            .send_ok(Method::DELETE, &self.url(path), headers, HttpBody::None)
            .await;
        Self::as_local(answer, path)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    /// A 404 is the missing resource it names and a refusal keeps its status and code.
    fn as_local<T>(answer: Outcome<T>, path: &str) -> Outcome<T> {
        answer.map_err(|e| {
            if Self::is_missing(&e) {
                return Errors::missing_resource(path, "not found in the agent asked");
            }
            match AgentRefusal::read(&e) {
                Some(refusal) => Errors::domain(refusal),
                None => e,
            }
        })
    }

    fn is_missing(error: &Errors) -> bool {
        matches!(
            error.failure(),
            Some(PetitionFailure::HttpStatus(StatusCode::NOT_FOUND))
        )
    }
}

#[cfg(test)]
mod tests;
