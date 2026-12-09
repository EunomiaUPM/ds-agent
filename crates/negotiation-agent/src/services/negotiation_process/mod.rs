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

//! Negotiation process management service trait and submodule declarations.

pub mod service;
pub mod views;

use crate::entities::filters::NegotiationProcessFilter;
use crate::entities::negotiation_process::{EditNegotiationProcessDto, NewNegotiationProcessDto};
use crate::services::negotiation_process::views::NegotiationProcessView;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::oauth::UserInfo;
use ymir_data::batch_requests::BatchRequests;
use ymir_data::paginated_spec::{Page, Paginated, Sort};

/// Management of negotiation processes.
#[mockall::automock]
#[async_trait::async_trait]
pub trait NegotiationProcessServiceTrait: Send + Sync + 'static {
    /// Page of processes visible to the caller.
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &NegotiationProcessFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<NegotiationProcessView>>;

    /// 404 when the process is not visible to the caller.
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<NegotiationProcessView>;

    /// Process whose identifier under `key_id` equals `id`.
    async fn get_by_key_id(
        &self,
        user: &UserInfo,
        key_id: &str,
        id: &Urn,
    ) -> Outcome<NegotiationProcessView>;

    /// Process whose own id or any identifier equals `value`.
    async fn get_by_key_value(
        &self,
        user: &UserInfo,
        value: &str,
    ) -> Outcome<NegotiationProcessView>;

    /// Processes found among the requested ids.
    async fn batch(
        &self,
        user: &UserInfo,
        req: &BatchRequests,
    ) -> Outcome<Vec<NegotiationProcessView>>;

    /// Stores the process with its identifiers.
    async fn create(
        &self,
        user: &UserInfo,
        cmd: &NewNegotiationProcessDto,
    ) -> Outcome<NegotiationProcessView>;

    /// Changes the fields set in `cmd`.
    async fn edit(
        &self,
        user: &UserInfo,
        id: &Urn,
        cmd: &EditNegotiationProcessDto,
    ) -> Outcome<NegotiationProcessView>;

    async fn delete(&self, user: &UserInfo, id: &Urn) -> Outcome<()>;
}
