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

//! The deployment's service token as the bearer of the calls to the other agents.

use axum::http::HeaderMap;
use ymir_core::utils::bearer_headers;
use ymir_oauth::token_validator::SERVICE_TOKEN;
use ymir_vault::VaultTrait;

/// Bearer headers with the service token, read from `vault` at each call; `None` without one.
pub(crate) async fn service_headers(vault: &dyn VaultTrait) -> Option<HeaderMap> {
    let token = vault.read(&SERVICE_TOKEN).await.ok()?;
    bearer_headers(token.text()).ok()
}
