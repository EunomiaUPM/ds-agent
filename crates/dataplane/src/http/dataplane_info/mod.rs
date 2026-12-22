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

//! Process routes.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use common_dsp::routes::dataplane;
use ymir_core::errors::{AppResult, Errors};
use ymir_core::types::access::{RoleTrait, UserInfo};
use ymir_data::paginated_spec::{Paginated, Sort};
use ymir_data::query::QuerySpec;
use ymir_data::BatchRequests;
use ymir_http::extract::Extract;
use ymir_http::extract::ExtractedHeaders;

use crate::entities::dataplane_transfers::{
    DataplaneTransferDto, EditDataplaneTransferDto, InteractionMode, NewDataplaneTransferDto,
    TransferState,
};
use crate::entities::filters::DataplaneTransferFilter;
use crate::errors::DataplaneConflictErrors;
use crate::services::dataplane_transfers::DataplaneTransferServiceTrait;

/// Query string of the process listing.
pub type DataplaneTransferQuery = QuerySpec<DataplaneTransferFilter, Sort>;

/// Routes of dataplane processes: CRUD, batch, info and lookup by transfer process.
#[derive(Clone)]
pub struct DataPlaneProcessesRouter {
    service: Arc<dyn DataplaneTransferServiceTrait>,
    /// Public base URL of the agent; the proxy ingress URL is built from it, not from the
    /// request's `Host`, which behind a proxy is an internal address.
    public_base_url: String,
}

impl FromRef<DataPlaneProcessesRouter> for Arc<dyn DataplaneTransferServiceTrait> {
    fn from_ref(state: &DataPlaneProcessesRouter) -> Self {
        state.service.clone()
    }
}

impl DataPlaneProcessesRouter {
    pub fn new(service: Arc<dyn DataplaneTransferServiceTrait>, public_base_url: String) -> Self {
        Self {
            service,
            public_base_url,
        }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                dataplane::dataplane_processes::ROOT,
                get(Self::handle_get_all_dataplane_transfers),
            )
            .route(
                dataplane::dataplane_processes::ROOT,
                post(Self::handle_create_dataplane_transfer),
            )
            .route(
                dataplane::dataplane_processes::BATCH,
                post(Self::handle_get_batch_dataplane_transfers),
            )
            .route(
                dataplane::dataplane_processes::BY_ID,
                get(Self::handle_get_data_plane_by_id),
            )
            .route(
                dataplane::dataplane_processes::BY_ID,
                put(Self::handle_put_dataplane_transfer_by_id),
            )
            .route(
                dataplane::dataplane_processes::BY_ID,
                delete(Self::handle_delete_dataplane_transfer),
            )
            .route(
                dataplane::dataplane_processes::INFO,
                get(Self::handle_get_dataplane_info),
            )
            .route(
                dataplane::dataplane_processes::BY_TRANSFER_PROCESS,
                get(Self::handle_get_dataplane_transfer_by_process_id),
            )
            .with_state(self)
    }

    async fn handle_get_all_dataplane_transfers(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Query(q): Query<DataplaneTransferQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<DataplaneTransferDto>>)> {
        let QuerySpec { filter, page, sort } = q;
        let result = state.service.get_all(&user, &filter, &page, &sort).await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    async fn handle_get_data_plane_by_id(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(dataplane_id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<DataplaneTransferDto>)> {
        let data_plane_id = Extract::path_urn(&dataplane_id)?;
        let transfer = state.service.get_one(&user, &data_plane_id).await?;
        Ok((headers.response_headers(), Json(transfer)))
    }

    async fn handle_get_batch_dataplane_transfers(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<BatchRequests>, JsonRejection>,
    ) -> AppResult<(HeaderMap, Json<Vec<DataplaneTransferDto>>)> {
        let input = Extract::payload(payload)?;
        let transfers = state.service.batch(&user, &input).await?;
        let count = u64::try_from(transfers.len()).unwrap_or(u64::MAX);
        Ok((headers.response_headers_paged(Some(count)), Json(transfers)))
    }

    async fn handle_get_dataplane_transfer_by_process_id(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(transfer_process_id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<DataplaneTransferDto>)> {
        let process_urn = Extract::path_urn(&transfer_process_id)?;
        let transfer = state.service.get_by_process_id(&user, &process_urn).await?;
        Ok((headers.response_headers(), Json(transfer)))
    }

    async fn handle_create_dataplane_transfer(
        State(_state): State<Self>,
        user: UserInfo,
        _headers: ExtractedHeaders,
        _payload: Result<Json<NewDataplaneTransferDto>, JsonRejection>,
    ) -> AppResult<(StatusCode, HeaderMap, Json<DataplaneTransferDto>)> {
        user.require_root()?;
        Err(Errors::created_by_manager())
    }

    async fn handle_put_dataplane_transfer_by_id(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(dataplane_id): Path<String>,
        payload: Result<Json<EditDataplaneTransferDto>, JsonRejection>,
    ) -> AppResult<(HeaderMap, Json<DataplaneTransferDto>)> {
        user.require_root()?;
        let data_plane_id = Extract::path_urn(&dataplane_id)?;
        let edit_dataplane_transfer = Extract::payload(payload)?;
        if edit_dataplane_transfer.state.is_some()
            || edit_dataplane_transfer.flow_control.is_some()
            || edit_dataplane_transfer.ingress_config.is_some()
            || edit_dataplane_transfer.egress_config.is_some()
            || edit_dataplane_transfer.connector_instance_id.is_some()
        {
            return Err(Errors::managed_by_manager());
        }
        let transfer = state
            .service
            .edit(&user, &data_plane_id, &edit_dataplane_transfer)
            .await?;
        Ok((headers.response_headers(), Json(transfer)))
    }

    async fn handle_delete_dataplane_transfer(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(dataplane_id): Path<String>,
    ) -> AppResult<(StatusCode, HeaderMap)> {
        let data_plane_id = Extract::path_urn(&dataplane_id)?;
        let current = state.service.get_one(&user, &data_plane_id).await?;
        if current.inner.state != TransferState::Terminated {
            return Err(Errors::still_active(format!("{:?}", current.inner.state)));
        }
        state.service.delete(&user, &data_plane_id).await?;
        Ok((StatusCode::NO_CONTENT, headers.response_headers()))
    }

    /// Transfer summary; pull transfers also carry the public proxy URL peers must call.
    async fn handle_get_dataplane_info(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(dataplane_id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<DataplaneInfoResponse>)> {
        let data_plane_id = Extract::path_urn(&dataplane_id)?;
        let transfer = state.service.get_one(&user, &data_plane_id).await?;

        let ingress_url = (transfer.inner.interaction_mode == InteractionMode::Pull)
            .then(|| format!("{}/dataplane/proxy/{data_plane_id}", state.public_base_url));

        let response = DataplaneInfoResponse {
            id: transfer.inner.id,
            interaction_mode: transfer.inner.interaction_mode.to_string(),
            ingress_url,
        };
        Ok((headers.response_headers(), Json(response)))
    }
}

/// Interaction mode and ingress URL of a process.
#[derive(serde::Serialize)]
pub struct DataplaneInfoResponse {
    pub id: String,
    pub interaction_mode: String,
    pub ingress_url: Option<String>,
}
