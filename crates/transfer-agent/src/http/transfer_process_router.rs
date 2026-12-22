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

use std::sync::Arc;

use crate::entities::commands::{EditTransferProcessCommand, NewTransferProcessCommand};
use crate::entities::filters::TransferProcessFilter;
use crate::services::transfer_process::TransferProcessServiceTrait;
use crate::services::transfer_process::views::TransferProcessView;
use crate::setup::context::AppContext;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use common_dsp::routes::transfer;
use ymir_core::errors::AppResult;
use ymir_core::types::access::UserInfo;
use ymir_data::BatchRequests;
use ymir_data::paginated_spec::{Paginated, Sort};
use ymir_data::query::QuerySpec;
use ymir_http::extract::Extract;
use ymir_http::extract::ExtractedHeaders;

#[derive(Clone)]
pub struct TransferProcessRouter {
    ctx: Arc<AppContext>,
}

impl FromRef<TransferProcessRouter> for Arc<dyn TransferProcessServiceTrait> {
    fn from_ref(state: &TransferProcessRouter) -> Self {
        state.ctx.processes().clone()
    }
}

impl TransferProcessRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                transfer::entity::ROOT,
                get(Self::handle_get_all).post(Self::handle_create),
            )
            .route(transfer::entity::BATCH, post(Self::handle_batch))
            .route(
                transfer::entity::BY_ID,
                get(Self::handle_get_one)
                    .put(Self::handle_edit)
                    .delete(Self::handle_delete),
            )
            .with_state(self)
    }

    async fn handle_get_all(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Query(q): Query<QuerySpec<TransferProcessFilter, Sort>>,
    ) -> AppResult<(HeaderMap, Json<Paginated<TransferProcessView>>)> {
        let QuerySpec { filter, page, sort } = q;
        let result = state
            .ctx
            .processes()
            .get_all(&user, &filter, &page, &sort)
            .await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    async fn handle_batch(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<BatchRequests>, JsonRejection>,
    ) -> AppResult<(HeaderMap, Json<Vec<TransferProcessView>>)> {
        let payload = Extract::payload(payload)?;
        let views = state.ctx.processes().batch(&user, &payload).await?;
        let count = u64::try_from(views.len()).unwrap_or(u64::MAX);
        Ok((headers.response_headers_paged(Some(count)), Json(views)))
    }

    async fn handle_get_one(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<TransferProcessView>)> {
        let urn = Extract::path_urn(&id)?;
        let view = state.ctx.processes().get_one(&user, &urn).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_create(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<NewTransferProcessCommand>, JsonRejection>,
    ) -> AppResult<(StatusCode, HeaderMap, Json<TransferProcessView>)> {
        let payload = Extract::payload(payload)?;
        let view = state.ctx.processes().create(&user, &payload).await?;
        let response_headers = headers.response_headers();
        Ok((StatusCode::CREATED, response_headers, Json(view)))
    }

    async fn handle_edit(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
        payload: Result<Json<EditTransferProcessCommand>, JsonRejection>,
    ) -> AppResult<(HeaderMap, Json<TransferProcessView>)> {
        let urn = Extract::path_urn(&id)?;
        let payload = Extract::payload(payload)?;
        let view = state.ctx.processes().edit(&user, &urn, &payload).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_delete(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(StatusCode, HeaderMap)> {
        let urn = Extract::path_urn(&id)?;
        state.ctx.processes().delete(&user, &urn).await?;
        Ok((StatusCode::NO_CONTENT, headers.response_headers()))
    }
}
