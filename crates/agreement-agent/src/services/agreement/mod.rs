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

//! Agreement management service trait and submodule declarations.

pub mod service;
pub mod views;

use crate::entities::agreement::{EditAgreementDto, NewAgreementDto, PublishAgreementDto};
use crate::entities::filters::AgreementFilter;
use crate::services::agreement::views::AgreementView;
use chrono::{DateTime, Utc};
use policy_api::entities::CompiledPolicyGroup;
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::oauth::UserInfo;
use ymir_data::batch_requests::BatchRequests;
use ymir_data::paginated_spec::{Page, Paginated, Sort};

/// Management of agreements.
#[mockall::automock]
#[async_trait::async_trait]
pub trait AgreementServiceTrait: Send + Sync + 'static {
    /// Page of agreements visible to the caller.
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &AgreementFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<AgreementView>>;

    /// 404 when the agreement is not visible to the caller.
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<AgreementView>;
    /// The ODRL document with its `@context`, to anyone, of an ACTIVE agreement that is published.
    async fn public(&self, id: &Urn) -> Outcome<Option<Value>>;

    /// Persisted compiled policy group of `id`, when active or previously compiled.
    async fn compiled_group(&self, id: &Urn) -> Outcome<Option<CompiledPolicyGroup>>;

    /// Agreement reached in the process.
    async fn get_by_process(&self, user: &UserInfo, process_id: &Urn) -> Outcome<AgreementView>;

    /// Agreement carried by the message.
    async fn get_by_message(&self, user: &UserInfo, message_id: &Urn) -> Outcome<AgreementView>;

    /// Agreements where `assignee` is the consumer.
    async fn get_by_assignee(&self, user: &UserInfo, assignee: &str)
    -> Outcome<Vec<AgreementView>>;

    /// Agreements where `assigner` is the provider.
    async fn get_by_assigner(&self, user: &UserInfo, assigner: &str)
    -> Outcome<Vec<AgreementView>>;

    /// Agreements found among the requested ids.
    async fn batch(&self, user: &UserInfo, req: &BatchRequests) -> Outcome<Vec<AgreementView>>;

    async fn create(&self, user: &UserInfo, cmd: &NewAgreementDto) -> Outcome<AgreementView>;

    /// Moves the state: activating fixes the window, ending records why and notifies replicas.
    async fn edit(
        &self,
        user: &UserInfo,
        id: &Urn,
        cmd: &EditAgreementDto,
    ) -> Outcome<AgreementView>;

    /// Publishes the agreement at `/open` or withdraws it.
    async fn publish(
        &self,
        user: &UserInfo,
        id: &Urn,
        cmd: &PublishAgreementDto,
    ) -> Outcome<AgreementView>;

    /// Expires up to `limit` agreements due at `now`; how many.
    async fn expire_due(&self, now: DateTime<Utc>, limit: u64) -> Outcome<usize>;

    async fn delete(&self, user: &UserInfo, id: &Urn) -> Outcome<()>;
}
