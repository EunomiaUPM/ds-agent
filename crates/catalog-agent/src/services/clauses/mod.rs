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

//! The clauses a catalog adds to every offer below it; those of the main catalog are the
//! connector's base clauses.

pub mod service;

use serde_json::Value;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

use crate::entities::clauses::CatalogClauses;

#[mockall::automock]
#[async_trait::async_trait]
pub trait ClauseServiceTrait: Send + Sync {
    async fn get(&self, user: &UserInfo, catalog: &Urn) -> Outcome<CatalogClauses>;
    /// Stores the catalog's clauses, unless they would break an offer below it.
    async fn put(&self, user: &UserInfo, catalog: &Urn, content: &Value)
        -> Outcome<CatalogClauses>;
    async fn delete(&self, user: &UserInfo, catalog: &Urn) -> Outcome<()>;
}
