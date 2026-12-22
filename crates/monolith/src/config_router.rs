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

//! The config the process booted with, read-only under `{api}/keystore/config` (root only). The
//! editable sections are ymir's (`{api}/keystore/live`).

use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use common_dsp::routes::keystore::config;
use serde_json::Value;
use ymir_core::errors::AppResult;
use ymir_core::types::access::{RoleTrait, UserInfo};
use ymir_keystore::EUNOMIA_KEYSTORE_CONTEXT_URL;

/// `GET {api}/keystore/config`: the config as a JSON-LD `ApplicationConfig`. No secrets: they live
/// in the vault.
#[derive(Clone)]
pub struct ConfigRouter {
    config: Arc<Value>,
}

impl ConfigRouter {
    /// The JSON-LD type of the answer.
    const TYPE: &str = "ApplicationConfig";

    /// `config` is the config as JSON, an object.
    pub fn new(config: Value) -> Self {
        let config = match config {
            Value::Object(mut object) => {
                object.insert("@context".into(), EUNOMIA_KEYSTORE_CONTEXT_URL.into());
                object.insert("@type".into(), Self::TYPE.into());
                Value::Object(object)
            }
            other => other,
        };
        Self {
            config: Arc::new(config),
        }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(config::ROOT, get(Self::get_config))
            .with_state(self)
    }

    async fn get_config(
        State(state): State<ConfigRouter>,
        user: UserInfo,
    ) -> AppResult<Json<Value>> {
        user.require_root()?;
        Ok(Json((*state.config).clone()))
    }
}
