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

//! Hand-written stubs.

use serde_json::{Map, Value};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::oauth::{RolePath, UserInfo};
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

/// Accepts `valid-jwt-token` and `pat_*` as root, and `tenant-token` as `/admin/orgA`.
pub struct StubTokenValidator;

#[async_trait::async_trait]
impl OauthTokenValidatorTrait for StubTokenValidator {
    async fn validate_token<'a>(&self, token: Option<&'a str>) -> Outcome<UserInfo> {
        let token = token.unwrap_or_default();
        if token == "valid-jwt-token" || token.starts_with("pat_") {
            Ok(UserInfo::new(
                "user-admin-123",
                Some("admin@eunomia.es".to_string()),
                RolePath::root(),
                Map::new(),
            ))
        } else if token == "tenant-token" {
            let mut extra = Map::new();
            extra.insert(
                "preferred_username".to_string(),
                Value::String("ana".to_string()),
            );
            Ok(UserInfo::new(
                "user-org-a",
                Some("ana@org-a.es".to_string()),
                "/admin/orgA".parse().expect("valid role"),
                extra,
            ))
        } else {
            Err(Errors::unauthorized("invalid token", None))
        }
    }
}
