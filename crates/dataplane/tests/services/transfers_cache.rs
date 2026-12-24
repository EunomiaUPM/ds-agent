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

//! DataplaneTransferService over a cache whose every call fails (e.g. Redis without RedisJSON):
//! reads must fall back to the mocked repositories instead of failing the request.

use std::str::FromStr;
use std::sync::Arc;

use chrono::Utc;
use common_test_utils::scopes::TestUsers;
use dataplane::data::factory_trait::MockDataplaneRepoTrait;
use dataplane::data::repo::dataplane_field::{
    DataplaneFieldRepoTrait, MockDataplaneFieldRepoTrait,
};
use dataplane::data::repo::dataplane_transfer::{
    DataplaneTransfersRepo, MockDataplaneTransfersRepo,
};
use dataplane::data::repo::dataplane_transfer_log::{
    DataplaneTransferLogsRepo, MockDataplaneTransferLogsRepo,
};
use dataplane::data::sea_orm::orm::dataplane_transfers::{
    DataplaneRole, InteractionMode, Model, TransferState,
};
use dataplane::entities::dataplane_transfers::DataplaneTransferDto;
use dataplane::services::connector_uses::MockConnectorUsesServiceTrait;
use dataplane::services::dataplane_transfers::{
    DataplaneTransferService, DataplaneTransferServiceTrait,
};
use urn::Urn;
use ymir_cache::entity::{EntityCacheTrait, LookupCacheTrait};
use ymir_core::errors::{Errors, Outcome};

fn test_urn(n: u32) -> Urn {
    Urn::from_str(&format!("urn:uuid:{n:08x}-0000-0000-0000-000000000000")).expect("valid URN")
}

fn started_transfer(tenant: &str) -> Model {
    Model {
        id: test_urn(1).to_string(),
        user_id: tenant.to_string(),
        user_role: ymir_core::types::access::RolePath::root(),
        visibility: ymir_core::types::access::Visibility::Private,
        transfer_process_id: test_urn(2).to_string(),
        role: DataplaneRole::Provider,
        interaction_mode: InteractionMode::Pull,
        state: TransferState::Started,
        connector_instance_id: None,
        ingress_config: serde_json::json!({}),
        egress_config: serde_json::json!({}),
        flow_control: None,
        created_at: Utc::now().into(),
        updated_at: None,
    }
}

fn broken() -> Errors {
    Errors::crazy("Redis cache operation failed")
}

/// Cache whose every operation fails, as Redis does when `JSON.*` commands are unknown.
struct BrokenCache;

#[async_trait::async_trait]
impl LookupCacheTrait<DataplaneTransferDto> for BrokenCache {
    async fn get_by_relation(
        &self,
        _parent_name: &str,
        _parent_id: &Urn,
        _limit: Option<u64>,
        _page: Option<u64>,
    ) -> Outcome<Vec<DataplaneTransferDto>> {
        Err(broken())
    }

    async fn add_to_relation(
        &self,
        _parent_name: &str,
        _parent_id: &Urn,
        _child_id: &Urn,
        _score: f64,
    ) -> Outcome<()> {
        Err(broken())
    }

    async fn remove_from_relation(
        &self,
        _parent_name: &str,
        _parent_id: &Urn,
        _child_id: &Urn,
    ) -> Outcome<()> {
        Err(broken())
    }
}

#[async_trait::async_trait]
impl EntityCacheTrait<DataplaneTransferDto> for BrokenCache {
    async fn get_single(&self, _id: &Urn) -> Outcome<Option<DataplaneTransferDto>> {
        Err(broken())
    }

    async fn set_single(&self, _id: &Urn, _model: &DataplaneTransferDto) -> Outcome<()> {
        Err(broken())
    }

    async fn delete_single(&self, _id: &Urn) -> Outcome<()> {
        Err(broken())
    }

    async fn get_main(&self, _key: &str) -> Outcome<Option<DataplaneTransferDto>> {
        Err(broken())
    }

    async fn set_main(&self, _key: &str, _id: &Urn, _model: &DataplaneTransferDto) -> Outcome<()> {
        Err(broken())
    }

    async fn delete_main(&self, _key: &str) -> Outcome<()> {
        Err(broken())
    }

    async fn get_collection(
        &self,
        _limit: Option<u64>,
        _page: Option<u64>,
    ) -> Outcome<Vec<DataplaneTransferDto>> {
        Err(broken())
    }

    async fn add_to_collection(&self, _id: &Urn, _score: f64) -> Outcome<()> {
        Err(broken())
    }

    async fn remove_from_collection(&self, _id: &Urn) -> Outcome<()> {
        Err(broken())
    }

    async fn get_batch(&self, _ids: &[Urn]) -> Outcome<Vec<DataplaneTransferDto>> {
        Err(broken())
    }
}

fn svc_over_broken_cache(transfer_repo: MockDataplaneTransfersRepo) -> DataplaneTransferService {
    let mut fields = MockDataplaneFieldRepoTrait::new();
    fields
        .expect_get_all_dataplane_fields_by_process_id()
        .returning(|_, _| Ok(vec![]));
    let mut logs = MockDataplaneTransferLogsRepo::new();
    logs.expect_get_transfer_logs_by_dataplane_process_id()
        .returning(|_, _| Ok(vec![]));

    let transfer_arc: Arc<dyn DataplaneTransfersRepo> = Arc::new(transfer_repo);
    let field_arc: Arc<dyn DataplaneFieldRepoTrait> = Arc::new(fields);
    let logs_arc: Arc<dyn DataplaneTransferLogsRepo> = Arc::new(logs);
    let mut factory = MockDataplaneRepoTrait::new();
    factory
        .expect_get_dataplane_transfers_repo()
        .return_const(transfer_arc);
    factory
        .expect_get_dataplane_fields_repo()
        .return_const(field_arc);
    factory
        .expect_get_dataplane_transfer_logs_repo()
        .return_const(logs_arc);

    let mut uses = MockConnectorUsesServiceTrait::new();
    uses.expect_end().returning(|_| ());
    DataplaneTransferService::new(Arc::new(factory), Arc::new(BrokenCache), Arc::new(uses))
}

/// A failing cache read on `get_one` falls back to the repository, on every call.
#[tokio::test]
async fn get_one_reads_the_repository_when_the_cache_fails() {
    let mut transfer_repo = MockDataplaneTransfersRepo::new();
    transfer_repo
        .expect_get_dataplane_transfers_by_id()
        .times(2)
        .returning(|_, _| Ok(Some(started_transfer("system"))));

    let svc = svc_over_broken_cache(transfer_repo);
    for _ in 0..2 {
        let dto = svc
            .get_one(&TestUsers::root(), &test_urn(1))
            .await
            .expect("cache failure must not fail the read");
        assert_eq!(dto.inner.state, TransferState::Started);
    }
}

/// A failing cache read on `get_by_process_id` falls back to the repository.
#[tokio::test]
async fn get_by_process_id_reads_the_repository_when_the_cache_fails() {
    let mut transfer_repo = MockDataplaneTransfersRepo::new();
    transfer_repo
        .expect_get_by_transfer_process_id()
        .times(1)
        .returning(|_, _| Ok(Some(started_transfer("system"))));

    let svc = svc_over_broken_cache(transfer_repo);
    let dto = svc
        .get_by_process_id(&TestUsers::root(), &test_urn(2))
        .await
        .expect("cache failure must not fail the read");
    assert_eq!(dto.inner.id, test_urn(1).to_string());
}
